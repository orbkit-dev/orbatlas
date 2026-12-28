// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One image's decomp session: the XML and the commands it is given, and the process kept warm.

use super::*;

/// One image's decomp: the XML, the commands, the process when running, and what it has printed.
pub(super) struct Session {
    pub(super) xml: String,
    /// Where the image's imports are laid out from.
    extern_base: u64,
    /// The jumps to imports decomp reads as calls (atl-107.80).
    tail_imports: TailImports,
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
    scratch: Option<crate::scratch::TempDir>,
    pub(super) cache: HashMap<u64, Arc<Decompiled>>,
    /// The functions whose parameters decomp may recover from their own code when a caller is
    /// read, and lock while it is (ps4-abi ABI-131): Ghidra's guess, said so in the C.
    pub(super) recover: BTreeSet<String>,
    /// Those this process has decompiled for that, as each stands now: over which others it was
    /// decompiled, and whether decomp could. Locked only while a caller is read (ATL-107.54).
    pub(super) recovered: BTreeMap<String, (Recovery, bool)>,
    /// The number of each [`Recovery`] that can be had again: a function and the ones it was
    /// decompiled over, the image's data as told before and after.
    pub(super) recoveries: BTreeMap<(String, Vec<Recovery>), Recovery>,
    /// The number the next one gets.
    pub(super) next_recovery: Recovery,
    /// What each of them calls.
    pub(super) calls: BTreeMap<String, BTreeSet<String>>,
    /// The image's data as declared once it was loaded ([`globals`]).
    pub(super) globals: Globals,
    /// Whether a cleanup failed since the process started: it goes once the function is read.
    pub(super) dirty: bool,
    /// A person's names for locals and structures over data (ps4-abi ABI-153).
    pub(super) annotated: Annotated,
    /// Each structure of `annotated` decomp refused, in its words, since the process started.
    pub(super) unlaid: Vec<String>,
    /// Whether [`PRINT_OPTIONS`] are sent.
    pub(super) print_options: bool,
    /// The image's jump tables (atl-107.76); with none given, every reading is decomp's own.
    pub(super) tables: Option<Arc<Tables>>,
    /// What each function decomp read wrong is told of its jumps, by its address; nothing where
    /// nothing makes it better. It follows from the function's own reading, so a new process is told
    /// it again.
    pub(super) fixes: BTreeMap<u64, Fix>,
    /// Whether the last reading is to be made again in a new process: the function is to be told
    /// something of its jumps ([`Session::fixes`]), and this process is `dirty`.
    pub(super) again: bool,
}

/// A callee's prototype as decompiled over some of its caller's other callees: the same number, the
/// same prototype.
pub(super) type Recovery = usize;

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
        // A name of several words is none a command can give: its function is loaded by address.
        let mut symbols = symbols(&image.xml);
        symbols.retain(|_, name| one_word(name));
        // ATL-90: a type is in the saved state the image is loaded from ([`savefile`]).
        eager.retain(|c| !c.starts_with(atlas_choices::described::TYPE_COMMAND));
        Session {
            symbols,
            xml: image.xml,
            extern_base: image.extern_base,
            tail_imports: TailImports::default(),
            data_imports: image.data_imports,
            commands,
            eager,
            comments,
            commented: BTreeSet::new(),
            process: None,
            scratch: None,
            cache: HashMap::new(),
            recover,
            recovered: BTreeMap::new(),
            recoveries: BTreeMap::new(),
            next_recovery: 0,
            calls: BTreeMap::new(),
            globals: Globals::new(),
            dirty: false,
            annotated: Annotated::default(),
            unlaid: Vec::new(),
            print_options: true,
            tables: None,
            fixes: BTreeMap::new(),
            again: false,
        }
    }

    /// What the image's instructions say, before any process is started.
    pub(super) fn set_tables(&mut self, tables: Arc<Tables>) {
        self.tail_imports = TailImports::of(tables.image(), self.extern_base);
        self.tables = Some(tables);
        self.process = None;
        self.scratch = None;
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
            let file = match &self.scratch {
                Some(dir) => dir.path().join("image.xml"),
                None => {
                    let dir = crate::scratch::TempDir::new(crate::scratch::Kind::Decomp)
                        .map_err(|e| Failure::Start(format!("decomp scratch: {e}")))?;
                    let file = dir.path().join("image.xml");
                    std::fs::write(
                        &file,
                        savefile(&self.tail_imports.written(&self.xml), &self.commands),
                    )
                    .map_err(|e| Failure::Start(format!("{}: {e}", file.display())))?;
                    self.scratch = Some(dir);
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
            self.dirty = false;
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
        let mut result = self.decompile_uncached(decomp, address, budget);
        // The function's fix is known the second time, so once.
        if std::mem::take(&mut self.again) && result.is_ok() {
            self.process = None;
            result = self.decompile_uncached(decomp, address, budget);
        }
        if !matches!(result, Err(Failure::Timeout { .. } | Failure::Died { .. })) {
            self.forget_globals(budget);
        }
        if self.dirty {
            self.process = None;
        }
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
                }
                Err(f)
            }
        }
    }

    /// What the commands say of the function named `name`: its prototype, that it never returns.
    fn told(&self, name: &str) -> Vec<String> {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let declares = |c: &str| {
            let head = c.strip_prefix(PROTOTYPE).and_then(|c| c.split_once('('));
            head.and_then(|(head, _)| head.strip_suffix(name))
                .is_some_and(|before| !before.ends_with(word))
        };
        self.eager
            .iter()
            .filter(|c| declares(c) || c.strip_prefix("option noreturn ") == Some(name))
            .cloned()
            .collect()
    }

    /// [`forget_globals`] in the running process, which is `dirty` where it cannot. Only once a
    /// function is read whole: its second reading sees the types its first and its callees gave the
    /// data, as in a process that read nothing before.
    fn forget_globals(&mut self, budget: Duration) {
        if let Some(p) = self.process.as_mut().filter(|_| !self.dirty) {
            self.dirty = forget_globals(p, &self.globals, Deadline::new(budget)).is_err();
        }
    }

    /// [`Session::read_once`], and where that is wrong of a jump table once more with what makes it
    /// better (atl-107.76, [`Session::settle`]). The first reading stands unless the second is better
    /// by what the first was found wrong by. With `forget`, for a function read over nothing yet, the
    /// types the wrong reading gave the image's data are taken off before the next.
    fn read(
        &mut self,
        symbol: Option<&str>,
        address: u64,
        renames: &[Rename],
        (clean, forget): (bool, bool),
        budget: Duration,
    ) -> Result<Reading, Failure> {
        let first = self.read_once(symbol, address, renames, clean, budget);
        let Some(tables) = self.tables.clone() else {
            return first;
        };
        if self.fixes.contains_key(&address) {
            return first;
        }
        let (name, seen) = match &first {
            // A table read past its end can be why.
            Err(Failure::Refused { .. }) => (symbol.map(str::to_string), None),
            Err(_) => return first,
            Ok(r) => (Some(r.name.clone()), Some(r.ops.clone())),
        };
        let wrong = seen.as_ref().map(|s| tables.wrong(address, s));
        if wrong.as_ref().is_some_and(Wrong::is_empty) {
            return first;
        }
        let Some(name) = name else { return first };
        self.settle(&tables, address, &name, seen.as_ref(), budget);
        if !self.fixes.get(&address).is_some_and(Fix::tells) {
            return first;
        }
        if clean && self.dirty {
            self.again = first.is_ok();
            if self.again {
                return first;
            }
        }
        if forget {
            self.forget_globals(budget);
        }
        let second = self.read_once(symbol, address, renames, clean, budget);
        // Of one decomp refused, a case told that is not the table's is said so in the C.
        let more = self.fixes.get(&address).is_some_and(|f| f.more);
        let better = second.as_ref().is_ok_and(|r| {
            let now = tables.wrong(address, &r.ops);
            now.is_empty() || wrong.as_ref().map_or(more, |w| now.less_than(w))
        });
        if better {
            return second;
        }
        // decomp keeps what it was told of the function.
        self.dirty = true;
        let kept = wrong.zip(seen).map(|(wrong, seen)| {
            let jumps = tables.jumps(address, &seen);
            Fix::kept(&tables, &wrong, &tables.blamed(&jumps, &wrong))
        });
        let kept = kept.unwrap_or_default();
        self.fixes.insert(address, kept);
        first
    }

    /// Runs `f` without decomp's rule where `off`, and puts it back; the process is `dirty` where it
    /// cannot.
    pub(super) fn ruled<T>(
        &mut self,
        off: bool,
        budget: Duration,
        f: impl FnOnce(&mut Session) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        if !off {
            return f(self);
        }
        let set = |s: &mut Session, on: bool| -> Result<(), Failure> {
            let deadline = Deadline::new(budget);
            let p = s.running()?;
            for c in rule(on) {
                let out = check(&c, p.run(&c, deadline)?)?;
                if out.contains("Failed to") {
                    return Err(Failure::Unexpected {
                        command: c,
                        output: out,
                    });
                }
            }
            Ok(())
        };
        self.dirty |= set(self, false).is_err();
        let out = f(self);
        if !matches!(out, Err(Failure::Timeout { .. } | Failure::Died { .. })) {
            self.dirty |= set(self, true).is_err();
        }
        out
    }

    /// One reading over `renames`, after which the function is as it was before, or the process
    /// `dirty`: an answer decomp gave never fails for the cleanup. Without `clean` there is none.
    fn read_once(
        &mut self,
        symbol: Option<&str>,
        address: u64,
        renames: &[Rename],
        clean: bool,
        budget: Duration,
    ) -> Result<Reading, Failure> {
        let off = self.fixes.get(&address).is_some_and(|f| f.rule);
        self.ruled(off, budget, |s| {
            s.read_ruled(symbol, address, renames, clean, budget)
        })
    }

    fn read_ruled(
        &mut self,
        symbol: Option<&str>,
        address: u64,
        renames: &[Rename],
        clean: bool,
        budget: Duration,
    ) -> Result<Reading, Failure> {
        let told = symbol.map(|s| self.told(s)).unwrap_or_default();
        let p = self
            .process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))?;
        let deadline = Deadline::new(budget);
        let fix = self.fixes.get(&address);
        let mut reading = read(p, symbol, address, renames, &told, fix, clean, deadline);
        if let Ok(r) = &mut reading {
            let at = |a| self.tail_imports.instruction(a);
            for t in &mut r.tokens {
                t.address = t.address.map(at);
                // An import with no stub is no function decomp has a name for.
                let import = (t.kind == TokenKind::Function)
                    .then(|| t.text.strip_prefix("func_0x"))
                    .flatten()
                    .and_then(|hex| u64::from_str_radix(hex, 16).ok())
                    .and_then(|at| self.data_imports.get(&at));
                if let Some(name) = import {
                    t.text = identifier(name);
                }
            }
            r.ops = r.ops.iter().copied().map(at).collect();
        }
        self.dirty |= match &reading {
            Ok(r) => !r.clean,
            Err(Failure::Timeout { .. } | Failure::Died { .. }) => true,
            // What it failed over may have typed the prototype's parameters.
            Err(_) => tell(p, &told, Deadline::new(budget)).is_err(),
        };
        reading
    }

    /// ps4-abi ABI-131: the function, just read once, read again over `callees`, the prototype of
    /// each recovered from its own code and locked until the reading is done. In the order of their
    /// names, each is decompiled over those before it, so what is recovered depends on the caller
    /// alone; one is taken as it stands where it was last decompiled over the same recoveries of the
    /// ones it calls, and the image's data was as told then, before and after, and is now. `None`
    /// where decomp failed in what only serves that. Without `clean`, in a process that recovered
    /// nothing yet, none of it is asked, and the process is `dirty`.
    fn read_over(
        &mut self,
        callees: &BTreeSet<String>,
        symbol: Option<&str>,
        address: u64,
        renames: &[Rename],
        clean: bool,
        budget: Duration,
    ) -> Result<Option<Reading>, Failure> {
        let mut locked: Vec<(&String, Recovery)> = Vec::new();
        self.dirty |= !clean;
        // Once some of the data is typed it stays so until the function is read.
        let mut as_told = clean;
        if clean {
            let p = self
                .process
                .as_mut()
                .ok_or_else(|| Failure::Start("no process".into()))?;
            let Ok(now) = globals(p, Deadline::new(budget)) else {
                return Ok(None);
            };
            as_told = now == self.globals;
        }
        for callee in callees {
            if clean && !self.calls.contains_key(callee) {
                match self.flow_of(callee, budget) {
                    Ok(Some(flow)) => self.calls.insert(callee.clone(), flow.calls),
                    Ok(None) => continue,
                    Err(_) => return Ok(None),
                };
                // decomp was told of its jumps what does not stand: another process reads it, and is
                // told what every callee needs.
                if self.dirty {
                    for callee in callees {
                        self.flow_of(callee, budget)?;
                    }
                    return Ok(None);
                }
            }
            let over = |calls: Option<&BTreeSet<String>>| {
                let called = locked
                    .iter()
                    .filter(|(c, _)| calls.is_some_and(|calls| calls.contains(*c)));
                (callee.clone(), called.map(|(_, r)| *r).collect::<Vec<_>>())
            };
            let same = self.recoveries.get(&over(self.calls.get(callee)));
            let stands = self.recovered.get(callee).copied();
            let (recovery, done) = match stands {
                Some((r, done)) if as_told && same == Some(&r) => (r, done),
                _ => {
                    let deadline = Deadline::new(budget);
                    // By its own fix, as its flow was read ([`Session::flow_of`]).
                    let at = self.address_of(callee);
                    let fix = at.and_then(|at| self.fixes.get(&at)).cloned();
                    let off = fix.as_ref().is_some_and(|f| f.rule);
                    let tail_imports = self.tail_imports.clone();
                    let out = self.ruled(off, budget, |s| {
                        let p = s.running()?;
                        let load = format!("lo fu {callee}");
                        if p.run(&load, deadline)?.lines().any(is_error) {
                            return Ok(None);
                        }
                        // atl-107.80: one that ends in an import's jump had no reading to recover
                        // anything from, and decomp takes it for one that returns nothing: its
                        // callers' C stays as it was.
                        if !tail_imports.calls().is_empty() {
                            let raw = p.run("print raw", deadline)?;
                            if tail_imports.read_in(op_addresses(&raw).values()) {
                                return Ok(None);
                            }
                        }
                        // A process that read no flow of it was not told yet.
                        if let (Some(at), Some(fix)) = (at.filter(|_| !clean), &fix) {
                            tell_jumps(p, &load, at, fix, deadline)?;
                        }
                        p.run("decompile", deadline).map(Some)
                    })?;
                    let Some(out) = out else { continue };
                    let done = !out.lines().any(is_error) && out.contains("Decompilation complete");
                    let began_as_told = as_told;
                    if clean {
                        // The calls decomp found only now, through a constant pointer or a jump
                        // table.
                        let Ok(calls) = raw_calls(self.running()?, deadline) else {
                            return Ok(None);
                        };
                        self.calls.entry(callee.clone()).or_default().extend(calls);
                    }
                    if as_told {
                        let Ok(now) = globals(self.running()?, deadline) else {
                            return Ok(None);
                        };
                        as_told = now == self.globals;
                    }
                    let mut recovery = self.next_recovery;
                    if began_as_told && as_told {
                        let key = over(self.calls.get(callee));
                        recovery = *self.recoveries.entry(key).or_insert(recovery);
                    }
                    self.next_recovery += 1;
                    self.recovered.insert(callee.clone(), (recovery, done));
                    (recovery, done)
                }
            };
            if done {
                self.prototype(callee, "lock", budget)?;
                locked.push((callee, recovery));
            }
        }
        let again = self.read(symbol, address, renames, (clean, false), budget)?;
        if clean {
            for (callee, _) in locked {
                if self.prototype(callee, "unlock", budget).is_err() {
                    self.dirty = true;
                    break;
                }
            }
        }
        Ok(Some(again))
    }

    /// The running process.
    pub(super) fn running(&mut self) -> Result<&mut Process, Failure> {
        self.process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))
    }

    /// The address the image names `name`.
    fn address_of(&self, name: &str) -> Option<u64> {
        let named = self.symbols.iter().find(|(_, n)| *n == name);
        named.map(|(at, _)| *at)
    }

    /// The flow of the function named `name`, told of its jumps as a reading of its own is
    /// ([`Session::read`]), so what is recovered of it is from its own code. `None` where decomp
    /// cannot load it.
    fn flow_of(&mut self, name: &str, budget: Duration) -> Result<Option<Flow>, Failure> {
        let at = self.address_of(name);
        let known = at.and_then(|at| self.fixes.get(&at)).cloned();
        let flow = self.flow(name, known.as_ref(), budget)?;
        let (Some(at), Some(tables), None) = (at, self.tables.clone(), known) else {
            return Ok(flow);
        };
        if flow
            .as_ref()
            .is_some_and(|f| tables.wrong(at, &f.ops).is_empty())
        {
            return Ok(flow);
        }
        self.settle(&tables, at, name, flow.as_ref().map(|f| &f.ops), budget);
        let fix = self.fixes.get(&at).filter(|f| f.tells()).cloned();
        match fix {
            Some(fix) if !self.dirty => self.flow(name, Some(&fix), budget),
            _ => Ok(flow),
        }
    }

    /// The flow of the function named `name`, told `fix`.
    pub(super) fn flow(
        &mut self,
        name: &str,
        fix: Option<&Fix>,
        budget: Duration,
    ) -> Result<Option<Flow>, Failure> {
        let flow = self.ruled(fix.is_some_and(|f| f.rule), budget, |s| {
            flow_calls(s.running()?, name, fix, Deadline::new(budget))
        })?;
        Ok(flow.map(|f| Flow {
            ops: (f.ops.iter())
                .map(|a| self.tail_imports.instruction(*a))
                .collect(),
            ..f
        }))
    }

    /// Locks or unlocks the prototype of the function named `name`.
    fn prototype(&mut self, name: &str, lock: &str, budget: Duration) -> Result<(), Failure> {
        let p = self
            .process
            .as_mut()
            .ok_or_else(|| Failure::Start("no process".into()))?;
        let deadline = Deadline::new(budget);
        for c in [format!("lo fu {name}"), format!("prototype {lock}")] {
            check(&c, p.run(&c, deadline)?)?;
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
        let tried = self.read(symbol.as_deref(), address, &renames, (true, true), budget);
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
                let again = self.read(symbol.as_deref(), address, &kept, (true, true), budget)?;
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
            let symbol = symbol.as_deref();
            let mut again = None;
            if !self.dirty {
                again = self
                    .read_over(&callees, symbol, address, &renames, true, budget)
                    // Callees are left locked.
                    .inspect_err(|_| self.dirty = true)?;
            }
            // A cleanup failed before the function was read over them: both readings once more, in a
            // process of their own that is not cleaned. The first is for the types it gives the
            // data; it goes without the names, which would stay for the second.
            let again = match again {
                Some(again) => again,
                None => {
                    self.process = None;
                    let deadline = Deadline::new(start_budget(budget, self.xml.len()));
                    self.ready(decomp, deadline, symbol, budget)?;
                    self.read(symbol, address, &[], (false, false), budget)?;
                    self.read_over(&callees, symbol, address, &renames, false, budget)
                        .inspect_err(|_| self.dirty = true)?
                        .ok_or_else(|| Failure::Start("no process".into()))?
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
            tokens.splice(0..0, head(recovered_comment(&recovered)));
        }
        // atl-107.76: what the C could not be told in its own words of a jump table.
        let said: Vec<Token> = self
            .fixes
            .get(&address)
            .into_iter()
            .flat_map(|f| &f.said)
            .flat_map(|said| head(format!("/* {said} */")))
            .collect();
        tokens.splice(0..0, said);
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
        // Stop the reader before the scratch owner removes its XML.
        self.scratch = None;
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
mod scratch_tests;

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
