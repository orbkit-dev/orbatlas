// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One image's decomp session: the XML and the commands it is given, and the process kept warm.

use super::*;

/// One image's decomp: the XML, the commands, the process when running, and what it has printed.
pub(super) struct Session {
    pub(super) xml: String,
    pub(super) data_imports: BTreeMap<u64, String>,
    pub(super) symbols: BTreeMap<u64, String>,
    pub(super) commands: Vec<String>,
    /// Those of `commands` sent when the process starts: all but `comments`.
    pub(super) eager: Vec<String>,
    /// The commands that only comment one function, by its name: sent when it is first read, not
    /// when the image is loaded ([`comments`]).
    pub(super) comments: BTreeMap<String, Vec<String>>,
    /// The functions this process has been sent the comments of.
    pub(super) commented: BTreeSet<String>,
    pub(super) process: Option<Process>,
    pub(super) file: Option<PathBuf>,
    pub(super) cache: HashMap<u64, Arc<Decompiled>>,
    /// The functions whose parameters decomp may recover from their own code when a caller is
    /// read, and lock while it is (ps4-abi ABI-131): Ghidra's guess, said so in the C.
    pub(super) recover: BTreeSet<String>,
    /// Those this process has decompiled for that, and whether decomp could. Each is decompiled
    /// with no other locked, and locked only while a caller is read: so what it recovers, and the
    /// C of whatever is read next, do not depend on what was read before (ATL-107.54).
    pub(super) recovered: BTreeMap<String, bool>,
    /// The image's data as declared once it was loaded ([`globals`]).
    pub(super) globals: BTreeMap<String, String>,
    /// A person's names for locals and structures over data (ps4-abi ABI-153).
    pub(super) annotated: Annotated,
    /// Each structure of `annotated` decomp refused, in its words, since the process started.
    pub(super) unlaid: Vec<String>,
    /// Whether [`PRINT_OPTIONS`] are sent.
    pub(super) print_options: bool,
}

pub(super) static SCRATCH: AtomicU64 = AtomicU64::new(0);

/// How many bytes of an image's XML one `budget` is for: decomp loads an image in time that grows
/// with it, a library's in well under a second, a title's eboot.bin (ATL-84: 150 MB of XML) in
/// seconds.
pub(super) const XML_PER_BUDGET: usize = 32 << 20;

/// How long decomp may take to start on an image of `xml` bytes and load it: `budget` for each
/// [`XML_PER_BUDGET`] it holds, begun, so a library's image keeps `budget` and a title's large
/// image is not cut off while it loads (ATL-84). Reading a function keeps `budget`.
pub(super) fn start_budget(budget: Duration, xml: usize) -> Duration {
    let parts = u32::try_from(xml.div_ceil(XML_PER_BUDGET).max(1)).unwrap_or(u32::MAX);
    budget.saturating_mul(parts)
}

impl Session {
    pub(super) fn new(
        image: BinaryImage,
        commands: Vec<String>,
        recover: BTreeSet<String>,
    ) -> Session {
        let (mut eager, comments) = comments(&commands);
        // ATL-90: a type is in the saved state the image is loaded from ([`savefile`]).
        eager.retain(|c| !c.starts_with(atlas_choices::described::TYPE_COMMAND));
        Session {
            symbols: symbols(&image.xml),
            xml: image.xml,
            data_imports: image.data_imports,
            commands,
            eager,
            comments,
            commented: BTreeSet::new(),
            process: None,
            file: None,
            cache: HashMap::new(),
            recover,
            recovered: BTreeMap::new(),
            globals: BTreeMap::new(),
            annotated: Annotated::default(),
            unlaid: Vec::new(),
            print_options: true,
        }
    }

    /// The prelude every process runs: the image, constants read from read-only memory, a name for
    /// each import only data refers to, then the caller's commands in their order.
    pub(super) fn prelude(&self) -> Vec<String> {
        let mut out = vec!["option readonly on".to_string()];
        if self.print_options {
            out.extend(PRINT_OPTIONS.iter().map(|o| o.to_string()));
        }
        // ps4-abi ABI-166: the typedefs every type may name, before a person's structures use them; the
        // caller's copy of each is not sent again.
        out.extend(crate::ghidra_facts::kept_typedefs());
        for (at, name) in &self.data_imports {
            let target = format!("r{at:#x} ");
            // A caller that types the import itself is not second-guessed.
            let typed = self
                .eager
                .iter()
                .any(|c| c.starts_with("map addr") && c.contains(&target));
            if !typed {
                // Its type is unknown: `xunknown8` is Ghidra's word of no known type.
                out.push(format!("map addr r{at:#x} xunknown8 {}", identifier(name)));
            }
        }
        out.extend(self.eager.iter().cloned());
        out
    }

    /// The comments of the function named `name`, each once per process: off the image's load,
    /// where commenting every function would load each ([`comments`]).
    pub(super) fn comment(
        &mut self,
        name: Option<&str>,
        deadline: Deadline,
    ) -> Result<(), Failure> {
        let Some((name, commands)) = name.and_then(|n| self.comments.get_key_value(n)) else {
            return Ok(());
        };
        if self.commented.contains(name) {
            return Ok(());
        }
        let p = self
            .process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))?;
        for c in [COMMENTS_OPEN]
            .into_iter()
            .chain(commands.iter().map(String::as_str))
            .chain([COMMENTS_CLOSE])
        {
            check(c, p.run(c, deadline)?)?;
        }
        self.commented.insert(name.clone());
        Ok(())
    }

    pub(super) fn start(
        &mut self,
        decomp: &Decomp,
        deadline: Deadline,
    ) -> Result<&mut Process, Failure> {
        if self.process.is_none() {
            let file = match &self.file {
                Some(f) => f.clone(),
                None => {
                    let dir =
                        std::env::temp_dir().join(format!("atlas-decomp-{}", std::process::id()));
                    std::fs::create_dir_all(&dir)
                        .map_err(|e| Failure::Start(format!("{}: {e}", dir.display())))?;
                    let n = SCRATCH.fetch_add(1, Ordering::Relaxed);
                    let file = dir.join(format!("image-{n}.xml"));
                    std::fs::write(&file, savefile(&self.xml, &self.commands))
                        .map_err(|e| Failure::Start(format!("{}: {e}", file.display())))?;
                    self.file = Some(file.clone());
                    file
                }
            };
            let path = file.to_string_lossy().into_owned();
            if path.chars().any(char::is_whitespace) {
                return Err(Failure::Start(format!(
                    "{path}: decomp reads a path up to its first blank"
                )));
            }
            let mut p = Process::spawn(decomp, deadline)?;
            if let Some(keep) = &decomp.keep_xml {
                let _ = std::fs::copy(&file, keep);
            }
            let [load, symbols] = load_commands(&path);
            let out = check(&load, p.run(&load, deadline)?)?;
            if !out.contains("successfully loaded") {
                return Err(Failure::Unexpected {
                    command: load,
                    output: out,
                });
            }
            check(&symbols, p.run(&symbols, deadline)?)?;
            let prelude = self.prelude();
            let (own, callers) = prelude.split_at(prelude.len() - self.eager.len());
            for c in own {
                check(c, p.run(c, deadline)?)?;
            }
            // ps4-abi ABI-153: a person's structures over the data, each on its own; one decomp refuses
            // is said, and the image reads on without it. ⚠ Before the caller's commands: those
            // load functions, and `map addr` maps into the scope of the function loaded last.
            self.unlaid.clear();
            // ATL-48: a type a person's scalar is laid as, told before it, is not sent again.
            let mut ran: BTreeSet<&String> = BTreeSet::new();
            for laid in &self.annotated.laid {
                for c in &laid.commands {
                    let out = p.run(c, deadline)?;
                    if out.lines().any(is_error) {
                        self.unlaid.push(format!(
                            "{}: decomp refused `{c}`: {}",
                            laid.structure,
                            out.trim()
                        ));
                        break;
                    }
                    ran.insert(c);
                }
            }
            for c in callers
                .iter()
                .filter(|c| !own.contains(c) && !ran.contains(c))
            {
                check(c, p.run(c, deadline)?)?;
            }
            // Nor any function's comments.
            self.commented.clear();
            // A new process has recovered nothing; the C cached from the last one stands.
            self.recovered.clear();
            self.globals = globals(&mut p, deadline)?;
            self.process = Some(p);
        }
        self.process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))
    }

    /// The process, started by `deadline`, told the comments of the function named `symbol` in
    /// `budget`: what reads it next.
    pub(super) fn ready(
        &mut self,
        decomp: &Decomp,
        deadline: Deadline,
        symbol: Option<&str>,
        budget: Duration,
    ) -> Result<&mut Process, Failure> {
        self.start(decomp, deadline)?;
        self.comment(symbol, Deadline::new(budget))?;
        self.process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))
    }

    pub(super) fn decompile(
        &mut self,
        decomp: &Decomp,
        address: u64,
        budget: Duration,
    ) -> Result<Arc<Decompiled>, Failure> {
        if let Some(hit) = self.cache.get(&address) {
            return Ok(Arc::clone(hit));
        }
        let result = self.decompile_uncached(decomp, address, budget);
        match result {
            Ok(d) => {
                let d = Arc::new(d);
                self.cache.insert(address, Arc::clone(&d));
                Ok(d)
            }
            Err(f) => {
                // A process that timed out or died is gone; the next call starts another. So
                // does one an annotated reading failed in: it holds the names.
                let gone = matches!(f, Failure::Timeout { .. } | Failure::Died { .. });
                if gone || self.annotated.renames.contains_key(&address) {
                    self.process = None;
                } else {
                    self.forget_globals(budget);
                }
                Err(f)
            }
        }
    }

    /// The prototype command of the function named `name`, if the commands give one.
    fn prototype(&self, name: &str) -> Option<String> {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let declares = |c: &&String| {
            c.starts_with("parse line extern ")
                && c.split_once('(').is_some_and(|(head, _)| {
                    head.strip_suffix(name)
                        .is_some_and(|before| !before.ends_with(word))
                })
        };
        self.eager.iter().rev().find(declares).cloned()
    }

    /// [`forget_globals`] in the running process, which is dropped if it cannot.
    fn forget_globals(&mut self, budget: Duration) {
        if let Some(p) = &mut self.process {
            if forget_globals(p, &self.globals, Deadline::new(budget)).is_err() {
                self.process = None;
            }
        }
    }

    /// One reading over `renames`, after which the process is as it was before, or dropped: an
    /// answer decomp gave never fails for the cleanup.
    fn read(
        &mut self,
        symbol: Option<&str>,
        address: u64,
        renames: &[Rename],
        budget: Duration,
    ) -> Result<Reading, Failure> {
        let prototype = symbol.and_then(|s| self.prototype(s));
        let p = self
            .process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))?;
        let reading = read(
            p,
            symbol,
            address,
            renames,
            prototype.as_deref(),
            Deadline::new(budget),
        );
        let reading = match reading {
            Ok(reading) => reading,
            Err(f) => {
                // What it failed over may have typed the prototype's parameters. A process that
                // is gone fails here too, and `f` says why.
                if let Some(c) = &prototype {
                    let _ = p.run(c, Deadline::new(budget));
                }
                return Err(f);
            }
        };
        if reading.clean {
            self.forget_globals(budget);
        } else {
            self.process = None;
        }
        Ok(reading)
    }

    /// ps4-abi ABI-131: the function read again over `callees`, each decompiled on its own unless this
    /// process has, and its prototype locked until the reading is done.
    fn read_over(
        &mut self,
        callees: &BTreeSet<String>,
        symbol: Option<&str>,
        address: u64,
        renames: &[Rename],
        budget: Duration,
    ) -> Result<Reading, Failure> {
        for callee in callees {
            if self.recovered.contains_key(callee) {
                continue;
            }
            let p = self
                .process
                .as_mut()
                .ok_or_else(|| Failure::Start("no process".into()))?;
            let deadline = Deadline::new(budget);
            let out = p.run(&format!("lo fu {callee}"), deadline)?;
            let mut done = !out.lines().any(is_error) && loaded(&out).is_some();
            if done {
                let out = p.run("decompile", deadline)?;
                done = !out.lines().any(is_error) && out.contains("Decompilation complete");
            }
            forget_globals(p, &self.globals, deadline)?;
            self.recovered.insert(callee.clone(), done);
        }
        self.lock(callees, "prototype lock", budget)?;
        let again = self.read(symbol, address, renames, budget)?;
        if self.process.is_some() && self.lock(callees, "prototype unlock", budget).is_err() {
            self.process = None;
        }
        Ok(again)
    }

    /// `command`, which locks or unlocks a prototype, for each of `callees` that was recovered.
    fn lock(
        &mut self,
        callees: &BTreeSet<String>,
        command: &str,
        budget: Duration,
    ) -> Result<(), Failure> {
        let p = self
            .process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))?;
        let deadline = Deadline::new(budget);
        for callee in callees
            .iter()
            .filter(|c| self.recovered.get(*c) == Some(&true))
        {
            for c in [&format!("lo fu {callee}"), command] {
                check(c, p.run(c, deadline)?)?;
            }
        }
        Ok(())
    }

    pub(super) fn decompile_uncached(
        &mut self,
        decomp: &Decomp,
        address: u64,
        budget: Duration,
    ) -> Result<Decompiled, Failure> {
        let deadline = Deadline::new(start_budget(budget, self.xml.len()));
        let symbol = self.symbols.get(&address).cloned();
        let renames = self
            .annotated
            .renames
            .get(&address)
            .cloned()
            .unwrap_or_default();
        self.ready(decomp, deadline, symbol.as_deref(), budget)?;
        // It is no longer what a caller recovered of it.
        if let Some(name) = &symbol {
            self.recovered.remove(name);
        }
        let tried = self.read(symbol.as_deref(), address, &renames, budget);
        // ps4-abi ABI-166: forced locals that overlap, or that decomp cannot keep, cost the whole C; it is
        // read again, in a fresh process, without them, and they are reported against themselves.
        let mut lost = Vec::new();
        let (first, renames) = match tried {
            Err(Failure::Refused { command, output } | Failure::Unexpected { command, output })
                if renames.iter().any(|r| r.stack_map().is_some()) =>
            {
                let (dropped, kept): (Vec<Rename>, Vec<Rename>) =
                    renames.into_iter().partition(|r| r.stack_map().is_some());
                lost.push(format!(
                    "{}: decomp gave no C with them mapped (`{command}`: {}); the C is read \
                     without them",
                    dropped
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    output
                        .lines()
                        .find(|l| is_error(l))
                        .unwrap_or(output.trim())
                ));
                self.process = None;
                self.ready(decomp, deadline, symbol.as_deref(), budget)?;
                let again = self.read(symbol.as_deref(), address, &kept, budget)?;
                (again, kept)
            }
            other => (other?, renames),
        };
        let (name, by_address, mut tokens, mut warnings) =
            (first.name, first.by_address, first.tokens, first.warnings);
        let (mut locals, mut renamed, mut retyped, mut unapplied, mut values) = (
            first.locals,
            first.renamed,
            first.retyped,
            first.unapplied,
            first.values,
        );

        // ps4-abi ABI-131: the callees whose parameters decomp may recover; this function is read
        // again over them.
        let callees: BTreeSet<String> = called(&tokens, &name)
            .filter(|c| self.recover.contains(*c))
            .map(str::to_string)
            .collect();
        if !callees.is_empty() {
            let deadline = Deadline::new(start_budget(budget, self.xml.len()));
            self.ready(decomp, deadline, symbol.as_deref(), budget)?;
            let again = match self.read_over(&callees, symbol.as_deref(), address, &renames, budget)
            {
                Ok(again) => again,
                Err(f) => {
                    // Callees are left locked.
                    self.process = None;
                    return Err(f);
                }
            };
            tokens = again.tokens;
            warnings = again.warnings;
            locals = again.locals;
            renamed = again.renamed;
            retyped = again.retyped;
            unapplied = again.unapplied;
            values = again.values;
        }
        let recovered: Vec<&str> = {
            let mut seen = BTreeSet::new();
            called(&tokens, &name)
                .filter(|c| callees.contains(*c) && seen.insert(*c))
                .collect()
        };
        if !recovered.is_empty() {
            let said = recovered_comment(&recovered);
            let head = [
                Token {
                    kind: TokenKind::Comment,
                    text: said,
                    varref: None,
                    op: None,
                    address: None,
                    field: None,
                    taken: None,
                },
                Token {
                    kind: TokenKind::Break,
                    text: "\n".into(),
                    varref: None,
                    op: None,
                    address: None,
                    field: None,
                    taken: None,
                },
            ];
            tokens.splice(0..0, head);
        }
        unapplied.extend(self.unlaid.iter().cloned());
        unapplied.extend(lost);
        Ok(Decompiled {
            address,
            name,
            c: tokens.iter().map(|t| t.text.as_str()).collect(),
            tokens,
            by_address,
            warnings,
            locals,
            renamed,
            retyped,
            unapplied,
            values,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.process = None;
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// `commands` split into those sent when the image is loaded and, by function name, those that only
/// comment one function: each run of `lo fu <name>` and the `comment instruction`s after it, between
/// [`COMMENTS_OPEN`] and [`COMMENTS_CLOSE`]. Sent at the load, they load every function of the image
/// to comment it, which is most of the load's work (libSceIme's 270 functions: nine tenths of its load,
/// ten times its first function's reading, and past decomp's budget on a loaded machine); a comment shows in its own function's C
/// alone, so it is sent when that function is first read. A run with any other command in it is
/// sent at the load, as it comes.
pub(super) fn comments(commands: &[String]) -> (Vec<String>, BTreeMap<String, Vec<String>>) {
    let mut eager = Vec::new();
    let mut deferred: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut rest = commands;
    while let Some(open) = rest.iter().position(|c| c == COMMENTS_OPEN) {
        eager.extend(rest[..open].iter().cloned());
        let after = &rest[open + 1..];
        let Some(close) = after.iter().position(|c| c == COMMENTS_CLOSE) else {
            eager.extend(rest[open..].iter().cloned());
            rest = &[];
            break;
        };
        let inner = &after[..close];
        let mut runs: Vec<(&str, Vec<String>)> = Vec::new();
        let mut clean = true;
        for c in inner {
            if let Some(name) = c.strip_prefix("lo fu ") {
                runs.push((name, vec![c.clone()]));
            } else if let (true, Some((_, run))) =
                (c.starts_with("comment instruction "), runs.last_mut())
            {
                run.push(c.clone());
            } else {
                clean = false;
                break;
            }
        }
        if clean {
            for (name, run) in runs {
                deferred.entry(name.to_string()).or_default().extend(run);
            }
        } else {
            eager.extend(rest[open..open + close + 2].iter().cloned());
        }
        rest = &after[close + 1..];
    }
    eager.extend(rest.iter().cloned());
    (eager, deferred)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ATL-84: a library's image starts within the budget, a title's large one within a budget
    /// for each 32 MiB of its XML. The control: an image of exactly one part keeps the budget.
    #[test]
    fn a_large_image_has_a_budget_for_each_part_of_its_xml() {
        let b = Duration::from_secs(10);
        assert_eq!(b, start_budget(b, 0));
        assert_eq!(b, start_budget(b, 2 << 20));
        assert_eq!(b, start_budget(b, XML_PER_BUDGET));
        assert_eq!(b * 2, start_budget(b, XML_PER_BUDGET + 1));
        assert_eq!(b * 5, start_budget(b, 150 << 20));
    }
}
