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
    pub(super) process: Option<Process>,
    pub(super) file: Option<PathBuf>,
    pub(super) cache: HashMap<u64, Arc<Decompiled>>,
    /// The functions whose parameters decomp may recover from their own code when a caller is
    /// read, and lock for every later reading (ps4-abi ABI-131): Ghidra's guess, said so in the C.
    pub(super) recover: BTreeSet<String>,
    /// Those this process has recovered and locked, or tried to.
    pub(super) locked: BTreeSet<String>,
    /// A person's names for locals and structures over data (ps4-abi ABI-153).
    pub(super) annotated: Annotated,
    /// Each structure of `annotated` decomp refused, in its words, since the process started.
    pub(super) unlaid: Vec<String>,
    /// Whether [`PRINT_OPTIONS`] are sent.
    pub(super) print_options: bool,
}

pub(super) static SCRATCH: AtomicU64 = AtomicU64::new(0);

impl Session {
    pub(super) fn new(
        image: BinaryImage,
        commands: Vec<String>,
        recover: BTreeSet<String>,
    ) -> Session {
        Session {
            symbols: symbols(&image.xml),
            xml: image.xml,
            data_imports: image.data_imports,
            commands,
            process: None,
            file: None,
            cache: HashMap::new(),
            recover,
            locked: BTreeSet::new(),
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
                .commands
                .iter()
                .any(|c| c.starts_with("map addr") && c.contains(&target));
            if !typed {
                // Its type is unknown: `xunknown8` is Ghidra's word of no known type.
                out.push(format!("map addr r{at:#x} xunknown8 {}", identifier(name)));
            }
        }
        out.extend(self.commands.iter().cloned());
        out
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
                    std::fs::write(&file, &self.xml)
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
            let load = format!("load file {path}");
            let out = check(&load, p.run(&load, deadline)?)?;
            if !out.contains("successfully loaded") {
                return Err(Failure::Unexpected {
                    command: load,
                    output: out,
                });
            }
            let prelude = self.prelude();
            let (own, callers) = prelude.split_at(prelude.len() - self.commands.len());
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
            // A new process holds no lock, and the C cached from the last one rested on its locks.
            if !self.locked.is_empty() {
                self.locked.clear();
                self.cache.clear();
            }
            self.process = Some(p);
        }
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
                // A process that timed out or died is gone; the next call starts another.
                if matches!(f, Failure::Timeout { .. } | Failure::Died { .. }) {
                    self.process = None;
                }
                Err(f)
            }
        }
    }

    pub(super) fn decompile_uncached(
        &mut self,
        decomp: &Decomp,
        address: u64,
        budget: Duration,
    ) -> Result<Decompiled, Failure> {
        let deadline = Deadline::new(budget);
        let symbol = self.symbols.get(&address).cloned();
        let renames = self
            .annotated
            .renames
            .get(&address)
            .cloned()
            .unwrap_or_default();
        let p = self.start(decomp, deadline)?;
        let tried = read(
            p,
            symbol.as_deref(),
            address,
            &renames,
            Deadline::new(budget),
        );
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
                let p = self.start(decomp, deadline)?;
                let again = read(p, symbol.as_deref(), address, &kept, Deadline::new(budget))?;
                // The next function starts clean too: the process held the dropped maps.
                self.process = None;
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

        // ps4-abi ABI-131: each callee whose parameters decomp may recover, decompiled on its own and its
        // prototype locked; then this function is read again over them.
        let fresh: BTreeSet<String> = called(&tokens, &name)
            .filter(|c| self.recover.contains(*c) && !self.locked.contains(*c))
            .map(str::to_string)
            .collect();
        if !fresh.is_empty() {
            let p = self
                .process
                .as_mut()
                .ok_or_else(|| Failure::Start("no process".into()))?;
            for callee in &fresh {
                let deadline = Deadline::new(budget);
                let out = p.run(&format!("lo fu {callee}"), deadline)?;
                if out.lines().any(is_error) || loaded(&out).is_none() {
                    continue;
                }
                let out = p.run("decompile", deadline)?;
                if out.lines().any(is_error) || !out.contains("Decompilation complete") {
                    continue;
                }
                check("prototype lock", p.run("prototype lock", deadline)?)?;
            }
            self.locked.extend(fresh);
            // What was read before rested on the callees as they were.
            self.cache.clear();
            let p = self
                .process
                .as_mut()
                .ok_or_else(|| Failure::Start("no process".into()))?;
            let again = read(
                p,
                symbol.as_deref(),
                address,
                &renames,
                Deadline::new(budget),
            )?;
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
                .filter(|c| self.locked.contains(*c) && seen.insert(*c))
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
