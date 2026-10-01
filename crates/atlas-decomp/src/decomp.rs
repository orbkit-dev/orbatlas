// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Ghidra's console decompiler driven from atlas-decomp (ps4-abi's ABI-81 and decision-25, ATL-5.8): one `decomp` process per
//! image, kept warm across functions, fed [`BinaryImage`]'s XML and the caller's commands, and read
//! back as C and its tokens. Its output is a person's reading aid, never a fact: nothing here writes
//! anywhere but a scratch copy of the XML, and every failure (a timeout, a crash, an address decomp
//! refuses, its own error text) is a [`Failure`] for a person to read, never a panic.
//!
//! The output is cached in memory only, per image sha256 and function address, for the commands the
//! image was opened with. decomp answers in milliseconds, and the commands ABI-80 derives from
//! `names/` and `measured/` change the output whenever those files do, so an on-disk cache would
//! have to key on both and would buy little.
//!
//! Two debug aids, off unless set (ABI-155): `ATLAS_DECOMP_TRACE=<file>` appends every command
//! sent and decomp's answer to it (answers prefixed `#> `), and `ATLAS_DECOMP_KEEP_XML=<file>`
//! copies the image's XML there when a process starts, so that a session can be replayed by hand:
//! `load file <xml>`, then the traced commands, into `decomp` with `SLEIGHHOME` set.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_choices::annotations::{Register, Storage};
use atlas_image::ghidra_image::BinaryImage;

/// What decomp prints before it reads each command; it flushes its output there.
const PROMPT: &[u8] = b"[decomp]> ";

/// Where Ghidra's console decompiler is: its `decomp` binary, and the directory `SLEIGHHOME` names
/// for it, which holds the compiled languages. Passed in by the caller, never looked up here (the
/// tests take it from atlas-testkit, decision-2; the application from its own settings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decomp {
    pub binary: PathBuf,
    pub sleighhome: PathBuf,
    /// A debug aid (ABI-155): a file every command and its answer are appended to, to replay
    /// decomp by hand. The front end sets it (`ATLAS_DECOMP_TRACE`).
    pub trace: Option<PathBuf>,
    /// A debug aid: where the scratch XML of each image is copied before it is loaded. The front
    /// end sets it (`ATLAS_DECOMP_KEEP_XML`).
    pub keep_xml: Option<PathBuf>,
}

impl Decomp {
    /// A build laid out as `cargo xtask bootstrap` lays it: `<root>/bin/decomp` and
    /// `<root>/sleighhome`.
    pub fn at(root: &std::path::Path) -> Decomp {
        Decomp {
            binary: root.join("bin/decomp"),
            sleighhome: root.join("sleighhome"),
            trace: None,
            keep_xml: None,
        }
    }
}

/// How long one step (starting and loading the image, or one function) may take by default.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a function has no C: each is shown to a person as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// decomp could not be started, or its scratch XML not written.
    Start(String),
    /// `command` had no answer within `after`; the process was killed.
    Timeout { command: String, after: Duration },
    /// The process ended while `command` ran: its exit status and what it wrote on stderr.
    Died {
        command: String,
        status: String,
        stderr: String,
    },
    /// decomp answered `command` with an error: its own text.
    Refused { command: String, output: String },
    /// decomp's answer to `command` was not what it prints on success, nor a known error.
    Unexpected { command: String, output: String },
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Start(why) => write!(f, "decomp did not start: {why}"),
            Failure::Timeout { command, after } => {
                write!(f, "decomp timed out after {after:?} on `{command}`")
            }
            Failure::Died {
                command,
                status,
                stderr,
            } => {
                write!(f, "decomp died ({status}) on `{command}`")?;
                if !stderr.trim().is_empty() {
                    write!(f, ": {}", stderr.trim())?;
                }
                Ok(())
            }
            Failure::Refused { command, output } => {
                write!(f, "decomp refused `{command}`: {}", output.trim())
            }
            Failure::Unexpected { command, output } => {
                write!(
                    f,
                    "decomp answered `{command}` unexpectedly: {}",
                    output.trim()
                )
            }
        }
    }
}

impl std::error::Error for Failure {}

/// What a token of the C is, for colouring: Ghidra's `syntax_highlight` where it gives one, else
/// the kind of markup element it came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    Keyword,
    Comment,
    Type,
    Function,
    Variable,
    Constant,
    Parameter,
    Global,
    /// An operator (`*`, `=`, `+`, …) that Ghidra gives no colour.
    Operator,
    /// Punctuation and spacing: parentheses, commas, semicolons, blanks.
    Syntax,
    /// A warning or error state Ghidra marks in the text.
    Error,
    Special,
    /// Text Ghidra marks as uncoloured.
    Plain,
    /// A line break: a newline and the next line's indentation.
    Break,
}

impl TokenKind {
    fn of(color: Option<u32>, element: &str) -> TokenKind {
        match color {
            Some(0) => TokenKind::Keyword,
            Some(1) => TokenKind::Comment,
            Some(2) => TokenKind::Type,
            Some(3) => TokenKind::Function,
            Some(4) => TokenKind::Variable,
            Some(5) => TokenKind::Constant,
            Some(6) => TokenKind::Parameter,
            Some(7) => TokenKind::Global,
            Some(9) => TokenKind::Error,
            Some(10) => TokenKind::Special,
            Some(_) => TokenKind::Plain,
            None => match element {
                "op" => TokenKind::Operator,
                "syntax" => TokenKind::Syntax,
                "comment" => TokenKind::Comment,
                "funcname" => TokenKind::Function,
                "type" => TokenKind::Type,
                "variable" | "field" => TokenKind::Variable,
                _ => TokenKind::Plain,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    /// The varnode a variable's token prints, as `print C xml` refers to it (its `varref`, the
    /// `create=` of `print high`): which [`Value`] of a merged variable it is. `None` for any other
    /// token, and for a variable's declaration.
    pub varref: Option<u64>,
    /// The p-code op the token prints, as `print C xml` refers to it (its `opref`, the op's
    /// sequence number in `print raw`). `None` for a token of no op: a declaration, punctuation.
    pub op: Option<u64>,
    /// The address of the instruction that op was lifted from (ATL-5.8): the op's `opref` looked up
    /// in `print raw`'s listing of the function. What a line of the C is tied to the listing by.
    pub address: Option<u64>,
}

/// One function as decomp printed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decompiled {
    pub address: u64,
    /// The name decomp gave it: the XML's symbol at the address, else `func_0x<address>`.
    pub name: String,
    /// The C: every token's text, in order.
    pub c: String,
    pub tokens: Vec<Token>,
    /// True when the function was loaded by address (`load addr`) rather than by its name: its name
    /// is at several addresses, or at none. Commands that act on a function by name (a prototype, a
    /// noreturn) do not reach a function loaded this way.
    pub by_address: bool,
    /// decomp's warnings while loading and decompiling it, as it printed them.
    pub warnings: Vec<String>,
    /// Every symbol of the function's scope as `print map` lists it: what a name in the C is kept
    /// in, which is what keys a person's name for it (decision-38).
    pub locals: Vec<MapEntry>,
    /// The names of `renames` decomp took, as they now stand in the C.
    pub renamed: BTreeSet<String>,
    /// Those of them whose type decomp took too.
    pub retyped: BTreeSet<String>,
    /// Each rename that did not apply, and why, for a person to read.
    pub unapplied: Vec<String>,
    /// The values of each variable decomp merged from more than one (ABI-156): one per merge group
    /// of its `print high`, in the order decomp lists them. Empty where no variable is merged.
    pub values: Vec<Value>,
}

/// One value of a variable decomp merged from several (ABI-156), as `print high` lists its merge
/// group: what keys a person's name for that value alone, and where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    /// The variable, as `print map` names it.
    pub variable: String,
    /// The register and decomp's usepoint of the value: the address of the p-code op that defines
    /// a register varnode of it, which is what a symbol for it alone is keyed by. `None` where no
    /// register holds it.
    pub storage: Option<Storage>,
    /// The register as decomp names it at the value's width (`EAX`), and that width in bytes.
    pub register: Option<(String, u64)>,
    /// Its varnodes, by the `varref` the C's tokens carry.
    pub varrefs: BTreeSet<u64>,
    /// The addresses of the instructions whose p-code defines its varnodes.
    pub writes: BTreeSet<u64>,
}

/// One symbol of a function's scope, as `print map` prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapEntry {
    pub name: String,
    /// A register from its first write, or a stack slot; `None` for a value decomp keeps nowhere a
    /// person can name it by (a temporary, a register outside the general-purpose ones).
    pub storage: Option<Storage>,
    pub size: u64,
    /// Its type, in decomp's words.
    pub ty: String,
}

/// A person's name for the local at `storage` of one function, and its type in decomp's type
/// system where they gave one (ABI-153): applied after the function is first decompiled, by
/// `rename` and `retype` on the symbol `print map` lists there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub storage: Storage,
    pub name: String,
    pub ty: Option<String>,
    /// An array's count (ABI-166): the local is `ty name[count]`.
    pub array: Option<u64>,
}

impl Rename {
    /// `map addr s0x<offset> <type> <name>`: a typed stack local, given to decomp before the
    /// function is first decompiled, whether or not decomp would make a symbol there (ABI-166).
    /// `None` for a register's, or a local with no type.
    pub fn stack_map(&self) -> Option<String> {
        let (Storage::Stack { offset }, Some(ty)) = (self.storage, &self.ty) else {
            return None;
        };
        let count = self.array.map_or(String::new(), |n| format!("[{n}]"));
        Some(format!(
            "map addr s{:#x} {ty} {}{count}",
            offset as u64, self.name
        ))
    }
}

/// A person's structure over a range of the image's data (ABI-153), as the commands that lay it
/// there ([`crate::ghidra_facts::global_commands`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    pub structure: String,
    pub commands: Vec<String>,
}

/// What of annotations/ an image is opened with (decision-38): per function address the names of
/// its locals, and the structures laid over its data.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Annotated {
    pub renames: BTreeMap<u64, Vec<Rename>>,
    pub laid: Vec<Laid>,
}

/// The entries of `print map`'s answer: `name : <space><offset>:<size> <type> : <range>`.
pub fn map_entries(out: &str) -> Vec<MapEntry> {
    out.lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, " : ");
            let (name, middle, range) = (parts.next()?, parts.next()?, parts.next()?);
            let (at, ty) = middle.split_once(' ').unwrap_or((middle, ""));
            let (at, size) = at.rsplit_once(':')?;
            let size = size.parse().ok()?;
            let space = at.chars().next()?;
            let offset = u64::from_str_radix(at.get(1..)?.strip_prefix("0x")?, 16).ok()?;
            let first = range
                .trim()
                .strip_prefix("ram: ")
                .and_then(|r| r.split('-').next())
                .and_then(|h| u64::from_str_radix(h, 16).ok());
            let storage = match space {
                '%' => Register::at_offset(offset)
                    .zip(first)
                    .map(|(register, at)| Storage::Register { register, at }),
                // The stack space's offsets are 64-bit two's complement.
                's' => Some(Storage::Stack {
                    offset: offset as i64,
                }),
                _ => None,
            };
            Some(MapEntry {
                name: name.trim().to_string(),
                storage,
                size,
                ty: ty.trim().to_string(),
            })
        })
        .collect()
}

/// A running decomp: its stdin, and its stdout and stderr read by threads.
struct Process {
    child: Child,
    stdin: ChildStdin,
    out: Receiver<Vec<u8>>,
    pending: Vec<u8>,
    stderr: Arc<Mutex<Vec<u8>>>,
    /// [`Decomp::trace`].
    trace: Option<PathBuf>,
}

impl Process {
    fn spawn(decomp: &Decomp, deadline: Deadline) -> Result<Process, Failure> {
        let mut child = Command::new(&decomp.binary)
            .env("SLEIGHHOME", &decomp.sleighhome)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| Failure::Start(format!("{}: {e}", decomp.binary.display())))?;
        let (Some(stdin), Some(mut stdout), Some(mut err)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Failure::Start("no pipes to decomp".into()));
        };
        let (tx, out) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 1 << 16];
            while let Ok(n) = stdout.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&stderr);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 4096];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if let Ok(mut s) = sink.lock() {
                    s.extend_from_slice(&buf[..n]);
                }
            }
        });
        let mut p = Process {
            child,
            stdin,
            out,
            pending: Vec::new(),
            stderr,
            trace: decomp.trace.clone(),
        };
        p.answer("(start)", deadline)?;
        Ok(p)
    }

    /// Everything decomp prints up to its next prompt, or why nothing came.
    fn answer(&mut self, command: &str, deadline: Deadline) -> Result<String, Failure> {
        loop {
            if self.pending.ends_with(PROMPT) {
                let len = self.pending.len() - PROMPT.len();
                let text = String::from_utf8_lossy(&self.pending[..len]).into_owned();
                self.pending.clear();
                return Ok(text);
            }
            let left = deadline.at.saturating_duration_since(Instant::now());
            match self.out.recv_timeout(left) {
                Ok(chunk) => self.pending.extend_from_slice(&chunk),
                Err(RecvTimeoutError::Timeout) => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(Failure::Timeout {
                        command: command.into(),
                        after: deadline.budget,
                    });
                }
                Err(RecvTimeoutError::Disconnected) => return Err(self.died(command)),
            }
        }
    }

    /// The process is gone or going: its status, once it has one.
    fn died(&mut self, command: &str) -> Failure {
        let until = Instant::now() + Duration::from_secs(1);
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(s)) => break describe(s),
                Ok(None) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Ok(None) => {
                    let _ = self.child.kill();
                    break self
                        .child
                        .wait()
                        .map(describe)
                        .unwrap_or_else(|e| e.to_string());
                }
                Err(e) => break e.to_string(),
            }
        };
        // The stderr thread may still be draining what the process left.
        std::thread::sleep(Duration::from_millis(10));
        let stderr = self
            .stderr
            .lock()
            .map(|s| String::from_utf8_lossy(&s).into_owned())
            .unwrap_or_default();
        Failure::Died {
            command: command.into(),
            status,
            stderr,
        }
    }

    /// `command`'s output: what decomp printed after echoing it.
    fn run(&mut self, command: &str, deadline: Deadline) -> Result<String, Failure> {
        if writeln!(self.stdin, "{command}")
            .and_then(|()| self.stdin.flush())
            .is_err()
        {
            return Err(self.died(command));
        }
        let text = self.answer(command, deadline)?;
        // A debug aid (ABI-155): every command and its answer, to replay decomp by hand.
        if let Some(path) = &self.trace {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "{command}");
                let _ = writeln!(f, "#> {}", text.replace('\n', "\n#> "));
            }
        }
        Ok(match text.split_once('\n') {
            Some((echo, rest)) if echo.trim_end() == command.trim_end() => rest.to_string(),
            _ => text,
        })
    }

    fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// When a step must be answered by, and the budget it was given.
#[derive(Clone, Copy)]
struct Deadline {
    at: Instant,
    budget: Duration,
}

impl Deadline {
    fn new(budget: Duration) -> Deadline {
        Deadline {
            at: Instant::now() + budget,
            budget,
        }
    }
}

fn describe(s: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match (s.code(), s.signal()) {
        (Some(c), _) => format!("exit status {c}"),
        (None, Some(sig)) => format!("signal {sig}"),
        _ => s.to_string(),
    }
}

/// A line of decomp's output that reports an error rather than a warning.
fn is_error(line: &str) -> bool {
    let l = line.trim_start();
    l.contains("ERROR")
        || [
            "Execution error",
            "Command parsing error",
            "Unable to",
            "Could not",
            "Aborting",
        ]
        .iter()
        .any(|p| l.starts_with(p))
}

fn check(command: &str, output: String) -> Result<String, Failure> {
    if output.lines().any(is_error) {
        Err(Failure::Refused {
            command: command.into(),
            output,
        })
    } else {
        Ok(output)
    }
}

/// One image's decomp: the XML, the commands, the process when running, and what it has printed.
struct Session {
    xml: String,
    data_imports: BTreeMap<u64, String>,
    symbols: BTreeMap<u64, String>,
    commands: Vec<String>,
    process: Option<Process>,
    file: Option<PathBuf>,
    cache: HashMap<u64, Arc<Decompiled>>,
    /// The functions whose parameters decomp may recover from their own code when a caller is
    /// read, and lock for every later reading (ABI-131): Ghidra's guess, said so in the C.
    recover: BTreeSet<String>,
    /// Those this process has recovered and locked, or tried to.
    locked: BTreeSet<String>,
    /// A person's names for locals and structures over data (ABI-153).
    annotated: Annotated,
    /// Each structure of `annotated` decomp refused, in its words, since the process started.
    unlaid: Vec<String>,
    /// Whether [`PRINT_OPTIONS`] are sent.
    print_options: bool,
}

static SCRATCH: AtomicU64 = AtomicU64::new(0);

impl Session {
    fn new(image: BinaryImage, commands: Vec<String>, recover: BTreeSet<String>) -> Session {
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
    fn prelude(&self) -> Vec<String> {
        let mut out = vec!["option readonly on".to_string()];
        if self.print_options {
            out.extend(PRINT_OPTIONS.iter().map(|o| o.to_string()));
        }
        // ABI-166: the typedefs every type may name, before a person's structures use them; the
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

    fn start(&mut self, decomp: &Decomp, deadline: Deadline) -> Result<&mut Process, Failure> {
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
            // ABI-153: a person's structures over the data, each on its own; one decomp refuses
            // is said, and the image reads on without it. ⚠ Before the caller's commands: those
            // load functions, and `map addr` maps into the scope of the function loaded last.
            self.unlaid.clear();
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
                }
            }
            for c in callers.iter().filter(|c| !own.contains(c)) {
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

    fn decompile(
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

    fn decompile_uncached(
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
        // ABI-166: forced locals that overlap, or that decomp cannot keep, cost the whole C; it is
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

        // ABI-131: each callee whose parameters decomp may recover, decompiled on its own and its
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
            let said = format!(
                "/* Ghidra's guess: decomp recovered the parameters of {} from their own code \
                 (ABI-131) */",
                recovered.join(", ")
            );
            let head = [
                Token {
                    kind: TokenKind::Comment,
                    text: said,
                    varref: None,
                    op: None,
                    address: None,
                },
                Token {
                    kind: TokenKind::Break,
                    text: "\n".into(),
                    varref: None,
                    op: None,
                    address: None,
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

/// One reading of a function: what [`read`] gives.
struct Reading {
    name: String,
    by_address: bool,
    tokens: Vec<Token>,
    warnings: Vec<String>,
    locals: Vec<MapEntry>,
    renamed: BTreeSet<String>,
    retyped: BTreeSet<String>,
    unapplied: Vec<String>,
    values: Vec<Value>,
}

/// Each of `renames` given to the symbol `print map` lists at its storage, by `rename` and
/// `retype`, a register's then `isolate`d so that it takes no value merged with it (ABI-156); or,
/// for a register value with no symbol of its own, a symbol made at its usepoint by `type varnode`,
/// which splits it out of the variable decomp merged it into. Whether any command ran, and by name
/// decomp's own words for each it refused, or why none was sent. What stands is read from the map
/// and the C afterwards ([`outcome`]); a refusal is never a failure of the C.
fn apply(
    p: &mut Process,
    locals: &[MapEntry],
    values: &[Value],
    renames: &[Rename],
    deadline: Deadline,
) -> Result<(bool, BTreeMap<String, String>), Failure> {
    let (mut ran, mut refused) = (false, BTreeMap::new());
    for r in renames {
        let mut commands = Vec::new();
        match locals.iter().find(|e| e.storage == Some(r.storage)) {
            Some(e) => {
                if e.name != r.name {
                    commands.push(format!("rename {} {}", e.name, r.name));
                    if matches!(r.storage, Storage::Register { .. }) {
                        commands.push(format!("isolate {}", r.name));
                    }
                }
                if let Some(ty) = r.ty.as_ref().filter(|t| **t != e.ty) {
                    commands.push(format!("retype {} {ty}", r.name));
                }
            }
            None => match (r.storage, split_command(values, r)) {
                (_, Some(c)) => commands.push(c),
                (Storage::Register { .. }, None) => {
                    refused.insert(r.name.clone(), held(values, r.storage));
                }
                // ABI-166: never silent; a typed one was mapped before the first decompile.
                (Storage::Stack { .. }, None) => {
                    refused.insert(
                        r.name.clone(),
                        format!(
                            "print map lists no local at {}: give it a type, and it is mapped \
                             there before the function is decompiled",
                            r.storage
                        ),
                    );
                }
            },
        }
        for c in commands {
            ran = true;
            let out = p.run(&c, deadline)?;
            if out.lines().any(is_error) {
                refused.insert(
                    r.name.clone(),
                    format!("decomp refused `{c}`: {}", out.trim()),
                );
                break;
            }
        }
    }
    Ok((ran, refused))
}

/// `type varnode %<register>(r<usepoint>) <type> <name>` for the value of `values` keyed by `r`'s
/// storage: a type-locked, isolated symbol for it alone (ABI-155). With no type from the person,
/// `xunknownN` of its width, which is size-locked only: decomp still infers its type.
fn split_command(values: &[Value], r: &Rename) -> Option<String> {
    let v = values.iter().find(|v| v.storage == Some(r.storage))?;
    let (register, size) = v.register.as_ref()?;
    let Storage::Register { at, .. } = r.storage else {
        return None;
    };
    let ty = r.ty.clone().unwrap_or_else(|| format!("xunknown{size}"));
    Some(format!(
        "type varnode %{register}(r{at:#x}) {ty} {}",
        r.name
    ))
}

/// Why no symbol is made for a register value at `storage`: `print high` lists no value there.
/// The values it does list, which are the keys a name for one value can take.
fn held(values: &[Value], storage: Storage) -> String {
    let listed: Vec<String> = values
        .iter()
        .filter_map(|v| Some(format!("{} ({})", v.storage?, v.variable)))
        .collect();
    if listed.is_empty() {
        format!("print high lists no value in {storage}, and no variable merged from several")
    } else {
        format!(
            "print high lists no value in {storage}; the merged values are at {}",
            listed.join(", ")
        )
    }
}

/// What of `renames` stands in the map `locals` decomp keeps now and in the C `tokens`: the names
/// taken, those whose type was taken too, and why each other part did not apply. A name of a
/// register stands only where a token of the C holds a value of it: a symbol decomp took without
/// attaching it to any value is declared and never used (ABI-155), and names nothing.
fn outcome(
    locals: &[MapEntry],
    renames: &[Rename],
    refused: &BTreeMap<String, String>,
    tokens: &[Token],
) -> (BTreeSet<String>, BTreeSet<String>, Vec<String>) {
    let (mut named, mut typed, mut unapplied) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
    for r in renames {
        let why = |what: String| match refused.get(&r.name) {
            Some(words) => format!("{what}: {words}"),
            None => what,
        };
        let Some(e) = locals.iter().find(|e| e.storage == Some(r.storage)) else {
            unapplied.push(why(format!(
                "{}: decomp keeps no local at {} in this function",
                r.name, r.storage
            )));
            continue;
        };
        if e.name != r.name {
            unapplied.push(why(format!(
                "{}: decomp names the local at {} {}",
                r.name, r.storage, e.name
            )));
            continue;
        }
        if matches!(r.storage, Storage::Register { .. }) && !holds_a_value(tokens, &r.name) {
            unapplied.push(why(format!(
                "{}: decomp took the symbol at {} and attached it to no value: no token of the C \
                 holds it",
                r.name, r.storage
            )));
            continue;
        }
        named.insert(r.name.clone());
        match &r.ty {
            Some(ty) if *ty == e.ty => {
                typed.insert(r.name.clone());
            }
            Some(ty) => unapplied.push(why(format!(
                "the type of {}: decomp keeps its {} bytes as {}, not {ty}",
                r.name, e.size, e.ty
            ))),
            None => {}
        }
    }
    (named, typed, unapplied)
}

/// Whether a token of the C prints a value of the variable `name`: a use, not its declaration.
fn holds_a_value(tokens: &[Token], name: &str) -> bool {
    tokens.iter().any(|t| t.text == name && t.varref.is_some())
}

/// One varnode of `print high`'s answer: its merge group, where it is kept as decomp prints it
/// (`EAX`, `u0x00009000:4`), the op defining it (address and sequence number; `None` for an
/// input), and the `create=` index the C's `varref` names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
struct HighVarnode {
    group: u32,
    space: String,
    def: Option<(u64, u64)>,
    create: Option<u64>,
}

/// `EAX(0x00000814:6)` or `u0x00009000:4(0x00000829:6f)`: where it is kept, and its defining op.
fn varnode(text: &str) -> Option<(String, Option<(u64, u64)>)> {
    let open = text.rfind('(')?;
    let (space, def) = (&text[..open], text[open + 1..].strip_suffix(')')?);
    let def = def.split_once(':').and_then(|(a, s)| {
        Some((
            u64::from_str_radix(a.strip_prefix("0x")?, 16).ok()?,
            u64::from_str_radix(s, 16).ok()?,
        ))
    });
    Some((space.to_string(), def))
}

/// The varnodes of `print high <name>`'s answer: `<group>: <type> = <varnode> … (create=0x…)`.
fn high_varnodes(out: &str) -> Vec<HighVarnode> {
    out.lines()
        .filter_map(|l| {
            let (group, rest) = l.split_once(": ")?;
            let group = group.trim().parse().ok()?;
            let (_, rest) = rest.split_once(" = ")?;
            let (space, def) = varnode(rest.split(' ').next()?)?;
            let create = rest
                .split("(create=0x")
                .nth(1)
                .and_then(|c| c.split(')').next())
                .and_then(|h| u64::from_str_radix(h, 16).ok());
            Some(HighVarnode {
                group,
                space,
                def,
                create,
            })
        })
        .collect()
}

/// A register a copy writes, as `print raw` lists the op: `<op>:\t<REG>(<def>) = <varnode>`. The
/// register, its defining op, and the defining op of the varnode copied.
type Copy = (String, (u64, u64), (u64, u64));

fn register_copies(out: &str) -> Vec<Copy> {
    out.lines()
        .filter_map(|l| {
            let (_, op) = l.split_once('\t')?;
            let (to, from) = op.trim().split_once(" = ")?;
            if from.contains(' ') {
                return None;
            }
            let (register, to) = varnode(to)?;
            let (_, from) = varnode(from)?;
            sub_register(&register)?;
            Some((register, to?, from?))
        })
        .collect()
}

/// A general-purpose register as decomp names it at any width (`RAX`, `EAX`, `AX`, `AL`, `R8D`):
/// the register a name is keyed by, and the width in bytes.
fn sub_register(name: &str) -> Option<(Register, u64)> {
    let up = name.to_ascii_uppercase();
    if let Some(r) = Register::named(&up) {
        return Some((r, 8));
    }
    for (suffix, size) in [("D", 4), ("W", 2), ("B", 1)] {
        let numbered = up.strip_suffix(suffix).filter(|base| {
            base.len() > 1 && base.starts_with('R') && base[1..].bytes().all(|b| b.is_ascii_digit())
        });
        if let Some(base) = numbered {
            return Register::named(base).map(|r| (r, size));
        }
    }
    let wide = up
        .strip_prefix('E')
        .filter(|rest| rest.len() == 2)
        .and_then(|rest| Register::named(&format!("R{rest}")));
    if let Some(r) = wide {
        return Some((r, 4));
    }
    if up.len() == 2 {
        if let Some(r) = Register::named(&format!("R{up}")) {
            return Some((r, 2));
        }
    }
    let base = up.strip_suffix('L')?;
    let full = if base.len() == 1 {
        format!("R{base}X")
    } else {
        format!("R{base}")
    };
    Register::named(&full).map(|r| (r, 1))
}

/// The values of each variable of `locals` decomp merged from more than one (ABI-156): per merge
/// group of its `print high`, the register and usepoint a symbol for that value alone is keyed by
/// (a register varnode of the group, else a register `print raw` copies one of its varnodes to),
/// and where it is written.
fn merged_values(
    p: &mut Process,
    locals: &[MapEntry],
    deadline: Deadline,
) -> Result<Vec<Value>, Failure> {
    let mut out = Vec::new();
    let mut copies: Option<Vec<Copy>> = None;
    for e in locals {
        if matches!(e.storage, Some(Storage::Stack { .. })) {
            continue;
        }
        let answer = p.run(&format!("print high {}", e.name), deadline)?;
        if answer.lines().any(is_error) {
            continue;
        }
        let varnodes = high_varnodes(&answer);
        let groups: BTreeSet<u32> = varnodes.iter().map(|v| v.group).collect();
        if groups.len() < 2 {
            continue;
        }
        for g in groups {
            let mine: Vec<&HighVarnode> = varnodes.iter().filter(|v| v.group == g).collect();
            let defs: BTreeSet<(u64, u64)> = mine.iter().filter_map(|v| v.def).collect();
            let mut key = mine
                .iter()
                .filter(|v| sub_register(&v.space).is_some())
                .filter_map(|v| Some((v.space.clone(), v.def?.0)))
                .min_by_key(|(_, at)| *at);
            if key.is_none() {
                if copies.is_none() {
                    let raw = check("print raw", p.run("print raw", deadline)?)?;
                    copies = Some(register_copies(&raw));
                }
                key = copies
                    .iter()
                    .flatten()
                    .filter(|(_, _, from)| defs.contains(from))
                    .map(|(r, to, _)| (r.clone(), to.0))
                    .min_by_key(|(_, at)| *at);
            }
            let held = key.as_ref().and_then(|(r, at)| {
                let (register, size) = sub_register(r)?;
                Some((Storage::Register { register, at: *at }, (r.clone(), size)))
            });
            out.push(Value {
                variable: e.name.clone(),
                storage: held.as_ref().map(|(s, _)| *s),
                register: held.map(|(_, r)| r),
                varrefs: mine.iter().filter_map(|v| v.create).collect(),
                writes: defs.iter().map(|(at, _)| *at).collect(),
            });
        }
    }
    Ok(out)
}

/// The functions `tokens` call, other than `own`, in order and with repeats.
fn called<'a>(tokens: &'a [Token], own: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    tokens
        .iter()
        .filter(move |t| t.kind == TokenKind::Function && t.text != own)
        .map(|t| t.text.as_str())
}

/// Loads the function at `address`, by `symbol` when that name finds it, decompiles it and reads
/// its C: the name decomp gave it, whether it was loaded by address, its tokens and its warnings.
fn read(
    p: &mut Process,
    symbol: Option<&str>,
    address: u64,
    renames: &[Rename],
    deadline: Deadline,
) -> Result<Reading, Failure> {
    let name = symbol.map(str::to_string);
    let mut warnings = Vec::new();

    // By name when the name finds this address: commands on the name then apply.
    let mut loaded = None;
    if let Some(n) = &name {
        let command = format!("lo fu {n}");
        let out = p.run(&command, deadline)?;
        if !out.lines().any(is_error) && loaded_at(&out) == Some(address) {
            warnings.extend(warnings_in(&out));
            loaded = Some((n.clone(), false));
        }
    }
    let (name, by_address) = match loaded {
        Some(l) => l,
        None => {
            let command = match &name {
                Some(n) => format!("load addr {address:#x} {n}"),
                None => format!("load addr {address:#x}"),
            };
            let out = check(&command, p.run(&command, deadline)?)?;
            let Some(n) = loaded_name(&out) else {
                return Err(Failure::Unexpected {
                    command,
                    output: out,
                });
            };
            // Naming an address the XML already names is warned about; it is the point here.
            warnings.extend(
                warnings_in(&out).filter(|w| !w.starts_with("WARNING: Function  overlaps")),
            );
            (n, true)
        }
    };

    let decompile = |p: &mut Process, warnings: &mut Vec<String>| -> Result<(), Failure> {
        let out = check("decompile", p.run("decompile", deadline)?)?;
        if !out.contains("Decompilation complete") {
            return Err(Failure::Unexpected {
                command: "decompile".into(),
                output: out,
            });
        }
        warnings.extend(warnings_in(&out));
        Ok(())
    };
    // ABI-166: a typed stack local is mapped before the first decompile; one decomp refuses is
    // said, and named as any other after.
    let mut mapped = BTreeSet::new();
    let mut map_refused = BTreeMap::new();
    for r in renames {
        let Some(c) = r.stack_map() else { continue };
        let out = p.run(&c, deadline)?;
        if out.lines().any(is_error) {
            map_refused.insert(
                r.name.clone(),
                format!("decomp refused `{c}`: {}", out.trim()),
            );
        } else {
            mapped.insert(r.name.clone());
        }
    }
    let rest: Vec<Rename> = renames
        .iter()
        .filter(|r| !mapped.contains(&r.name))
        .cloned()
        .collect();
    let loaded = warnings.len();
    decompile(p, &mut warnings)?;
    let mut locals = map_entries(&check("print map", p.run("print map", deadline)?)?);
    let mut values = merged_values(p, &locals, deadline)?;
    // ABI-153: a person's names, on the symbols decomp made; then the function read again.
    let (ran, mut refused) = apply(p, &locals, &values, &rest, deadline)?;
    refused.extend(map_refused);
    if ran {
        warnings.truncate(loaded);
        decompile(p, &mut warnings)?;
        locals = map_entries(&check("print map", p.run("print map", deadline)?)?);
        values = merged_values(p, &locals, deadline)?;
    }
    // ATL-5.8: every op's instruction, so that each line of the C carries the addresses it prints.
    let ops = op_addresses(&check("print raw", p.run("print raw", deadline)?)?);
    let out = p.run("print C xml", deadline)?;
    let tokens = tokens_at(&out, &ops).ok_or_else(|| Failure::Unexpected {
        command: "print C xml".into(),
        output: out.clone(),
    })?;
    let (mut renamed, mut retyped, mut unapplied) = outcome(&locals, &rest, &refused, &tokens);
    for r in renames.iter().filter(|r| mapped.contains(&r.name)) {
        if locals.iter().any(|e| e.name == r.name) {
            renamed.insert(r.name.clone());
            retyped.insert(r.name.clone());
        } else {
            unapplied.push(format!(
                "{}: decomp took `map addr` at {} and keeps no local of that name",
                r.name, r.storage
            ));
        }
    }
    Ok(Reading {
        name,
        by_address,
        tokens,
        warnings,
        locals,
        renamed,
        retyped,
        unapplied,
        values,
    })
}

impl Drop for Session {
    fn drop(&mut self) {
        self.process = None;
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// `name` as a C identifier, which `map addr` parses it as: an unnamed import's NID holds `-` and
/// `+`, each written `_` (ABI-82).
fn identifier(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

fn warnings_in(out: &str) -> impl Iterator<Item = String> + '_ {
    out.lines()
        .filter(|l| l.starts_with("WARNING"))
        .map(str::to_string)
}

/// `Function <name>: 0x<address>`, as `lo fu` and `load addr` print it.
fn loaded(out: &str) -> Option<(String, u64)> {
    out.lines().find_map(|l| {
        let rest = l.strip_prefix("Function ")?;
        let (name, at) = rest.rsplit_once(": 0x")?;
        Some((name.to_string(), u64::from_str_radix(at.trim(), 16).ok()?))
    })
}

fn loaded_at(out: &str) -> Option<u64> {
    loaded(out).map(|(_, a)| a)
}

fn loaded_name(out: &str) -> Option<String> {
    loaded(out).map(|(n, _)| n)
}

/// Address → name of every `<symbol>` of the XML [`atlas_image::ghidra_image::binary_image`] writes.
fn symbols(xml: &str) -> BTreeMap<u64, String> {
    xml.lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("<symbol ")?;
            let at = rest.split("offset=\"0x").nth(1)?.split('"').next()?;
            let name = rest.split("name=\"").nth(1)?.split('"').next()?;
            Some((u64::from_str_radix(at, 16).ok()?, unescape(name)))
        })
        .collect()
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let entity = &rest[1..end];
        let c = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            e => e
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The tokens of `print C xml`'s markup: the text of every element holding only text, and a break
/// for every `<break>`, without the breaks before the first token and after the last. `None` when
/// the markup holds no `<function>`.
pub fn tokens(markup: &str) -> Option<Vec<Token>> {
    let start = markup.find("<function")?;
    let end = markup.rfind("</function>")?;
    let body = markup.get(start..end)?;
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let close = rest.find('>')?;
        let tag = &rest[..close];
        rest = &rest[close + 1..];
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let (element, attrs) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let element = element.trim_end_matches('/');
        if tag.ends_with('/') {
            if element == "break" {
                let indent = attribute(attrs, "indent")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                out.push(Token {
                    kind: TokenKind::Break,
                    text: format!("\n{}", " ".repeat(indent)),
                    varref: None,
                    op: None,
                    address: None,
                });
            }
            continue;
        }
        // An element holding only text is a token; any other is a container.
        let closing = format!("</{element}>");
        let Some(text_end) = rest.find('<') else {
            break;
        };
        if !rest[text_end..].starts_with(&closing) {
            continue;
        }
        let text = unescape(&rest[..text_end]);
        rest = &rest[text_end + closing.len()..];
        if text.is_empty() {
            continue;
        }
        let color = attribute(attrs, "color").and_then(|c| {
            c.strip_prefix("0x")
                .map_or_else(|| c.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
        });
        out.push(Token {
            kind: TokenKind::of(color, element),
            text,
            varref: attribute(attrs, "varref")
                .and_then(|v| u64::from_str_radix(v.strip_prefix("0x")?, 16).ok()),
            op: attribute(attrs, "opref")
                .and_then(|v| u64::from_str_radix(v.strip_prefix("0x")?, 16).ok()),
            address: None,
        });
    }
    let first = out.iter().position(|t| t.kind != TokenKind::Break)?;
    let last = out.iter().rposition(|t| t.kind != TokenKind::Break)?;
    Some(out.drain(first..=last).collect())
}

/// Each p-code op of `print raw`'s answer, by its sequence number: the address of the instruction it
/// was lifted from. A line `0x0000054b:f:\t<op>` is op `0xf` of the instruction at `0x54b`.
pub fn op_addresses(raw: &str) -> BTreeMap<u64, u64> {
    raw.lines()
        .filter_map(|l| {
            let (head, _) = l.split_once('\t')?;
            let (at, seq) = head.strip_suffix(':')?.split_once(':')?;
            Some((
                u64::from_str_radix(seq, 16).ok()?,
                u64::from_str_radix(at.strip_prefix("0x")?, 16).ok()?,
            ))
        })
        .collect()
}

/// [`tokens`], each token that prints an op given the address of its instruction from `ops`
/// ([`op_addresses`]). A token whose op `ops` does not list keeps no address: nothing is guessed.
pub fn tokens_at(markup: &str, ops: &BTreeMap<u64, u64>) -> Option<Vec<Token>> {
    let mut out = tokens(markup)?;
    for t in &mut out {
        t.address = t.op.and_then(|op| ops.get(&op).copied());
    }
    Some(out)
}

fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let at = attrs.find(&key)?;
    let rest = &attrs[at + key.len()..];
    rest.split('"').next()
}

/// Ghidra's decompiler over any number of images, one process each, kept warm across functions.
pub struct Decompiler {
    decomp: Decomp,
    timeout: Duration,
    sessions: HashMap<String, Session>,
    /// Whether [`PRINT_OPTIONS`] are sent: always, but for a test's control.
    print_options: bool,
}

/// decomp's print options sent to every image (ABI-166): NULL for a null pointer, and `x += y`
/// where decomp can say it. Neither loses anything the C said before.
pub const PRINT_OPTIONS: &[&str] = &["option nullprinting on", "option inplaceops on"];

impl Decompiler {
    pub fn new(decomp: Decomp) -> Decompiler {
        Decompiler {
            decomp,
            timeout: DEFAULT_TIMEOUT,
            sessions: HashMap::new(),
            print_options: true,
        }
    }

    /// Without [`PRINT_OPTIONS`]: the C as decomp prints it by its own defaults, a test's control.
    pub fn set_print_options(&mut self, on: bool) {
        self.print_options = on;
    }

    /// How long one step may take: starting decomp and loading an image, or one function.
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    /// Makes the image whose bytes hash to `sha256` decompilable, with `commands` run in order after
    /// it is loaded, before any function is decompiled (ABI-80 fills them: prototypes, types,
    /// noreturn, syscall fix-ups). Opening an open image with the same commands keeps its process
    /// and its cache; with other commands, both are replaced. decomp starts on the first function.
    pub fn open(&mut self, sha256: &str, image: BinaryImage, commands: Vec<String>) {
        self.open_recovering(sha256, image, commands, BTreeSet::new());
    }

    /// [`Decompiler::open`], and each function of `recover` that a function read calls is first
    /// decompiled on its own and the parameters decomp recovers for it locked (ABI-131). The C says
    /// which it recovered, as Ghidra's guess.
    pub fn open_recovering(
        &mut self,
        sha256: &str,
        image: BinaryImage,
        commands: Vec<String>,
        recover: BTreeSet<String>,
    ) {
        self.open_annotated(sha256, image, commands, recover, Annotated::default());
    }

    /// [`Decompiler::open_recovering`], and a person's names (ABI-153): per function address its
    /// locals, each given after the function is first decompiled to the symbol decomp keeps at its
    /// storage, the function then decompiled again over them; and the structures laid over the
    /// image's data, whose commands run once the image is loaded, a refused one said beside every
    /// function's C and never a failure of it.
    pub fn open_annotated(
        &mut self,
        sha256: &str,
        image: BinaryImage,
        commands: Vec<String>,
        recover: BTreeSet<String>,
        annotated: Annotated,
    ) {
        if self.sessions.get(sha256).is_some_and(|s| {
            s.commands == commands && s.recover == recover && s.annotated == annotated
        }) {
            return;
        }
        let mut session = Session::new(image, commands, recover);
        session.annotated = annotated;
        session.print_options = self.print_options;
        self.sessions.insert(sha256.to_string(), session);
    }

    /// Whether the image is open, with exactly `commands`.
    pub fn is_open(&self, sha256: &str, commands: &[String]) -> bool {
        self.sessions
            .get(sha256)
            .is_some_and(|s| s.commands == commands)
    }

    /// Stops the image's process and forgets its output.
    pub fn close(&mut self, sha256: &str) {
        self.sessions.remove(sha256);
    }

    /// The function at `address` of an open image, from the cache when decompiled before.
    pub fn decompile(&mut self, sha256: &str, address: u64) -> Result<Arc<Decompiled>, Failure> {
        let timeout = self.timeout;
        let session = self
            .sessions
            .get_mut(sha256)
            .ok_or_else(|| Failure::Start(format!("image {sha256} is not open")))?;
        session.decompile(&self.decomp, address, timeout)
    }

    /// The function at `address` when the cache holds it; decomp is not asked.
    pub fn cached(&self, sha256: &str, address: u64) -> Option<Arc<Decompiled>> {
        self.sessions
            .get(sha256)
            .and_then(|s| s.cache.get(&address).cloned())
    }

    /// The process id of the image's decomp while it runs.
    pub fn pid(&self, sha256: &str) -> Option<u32> {
        self.sessions
            .get(sha256)
            .and_then(|s| s.process.as_ref())
            .map(Process::pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_becomes_tokens_by_colour_and_element() {
        let markup =
            "\n<function>\n  <syntax></syntax>\n  <break indent=\"0\"/>\n  <funcproto>\n    \
            <type color=\"0x2\" id=\"1\">int4</type>\n    <syntax> </syntax>\n    \
            <funcname color=\"0x3\">f</funcname>\n    <syntax open=\"1\">(</syntax>\n    \
            <syntax close=\"1\">)</syntax>\n  </funcproto>\n  <break indent=\"0\"/>\n  \
            <syntax>{</syntax>\n  <break indent=\"2\"/>\n  <statement opref=\"0x1\">\n    \
            <op color=\"0x0\" opref=\"0x1\">return</op>\n    <syntax> </syntax>\n    \
            <variable color=\"0x6\">a</variable>\n    <op>&lt;</op>\n    \
            <variable color=\"0x5\">5</variable>\n  </statement>\n  <syntax>;</syntax>\n  \
            <break indent=\"0\"/>\n  <syntax>}</syntax>\n  <break indent=\"0\"/>\n</function>\n";
        let t = tokens(markup).expect("tokens");
        let c: String = t.iter().map(|t| t.text.as_str()).collect();
        assert_eq!("int4 f()\n{\n  return a<5;\n}", c);
        let kind = |text: &str| t.iter().find(|t| t.text == text).map(|t| t.kind);
        assert_eq!(Some(TokenKind::Type), kind("int4"));
        assert_eq!(Some(TokenKind::Function), kind("f"));
        assert_eq!(Some(TokenKind::Keyword), kind("return"));
        assert_eq!(Some(TokenKind::Parameter), kind("a"));
        assert_eq!(Some(TokenKind::Constant), kind("5"));
        assert_eq!(Some(TokenKind::Operator), kind("<"));
        assert_eq!(Some(TokenKind::Syntax), kind("{"));
        // The control: markup without a function is no C.
        assert_eq!(
            None,
            tokens("syntax error\nCould not create architecture\n")
        );
    }

    /// ATL-5.8: a token's `opref` is the sequence number `print raw` lists its op under, and the
    /// op's address is its instruction's. The controls: a token of no op, and an op `print raw`
    /// does not list, keep no address.
    #[test]
    fn a_tokens_op_reads_into_its_instructions_address() {
        let raw = "0\nBasic Block 0 0x00000540-0x00000558\n\
            0x0000054b:f:\tEAX(0x0000054b:f) = call fsceTinyTakesPath(free)(RSI(i))\n\
            0x00000550:12:\tEAX(0x00000550:12) = EAX(0x0000054b:f) + EDI(i)\n\
            0x00000558:2d:\treturn(#0x0) EAX(0x00000550:5b)\n";
        let ops = op_addresses(raw);
        assert_eq!(
            BTreeMap::from([(0xf, 0x54b), (0x12, 0x550), (0x2d, 0x558)]),
            ops
        );
        let markup = "<function>\n<statement opref=\"0x2d\">\n\
            <op color=\"0x0\" opref=\"0x2d\">return</op>\n<syntax> </syntax>\n\
            <variable color=\"0x4\" varref=\"0xef\" opref=\"0x12\">iVar1</variable>\n\
            <op opref=\"0x77\">+</op>\n<syntax>;</syntax>\n</statement>\n</function>\n";
        let t = tokens_at(markup, &ops).expect("tokens");
        let at = |text: &str| t.iter().find(|t| t.text == text).and_then(|t| t.address);
        assert_eq!(Some(0x558), at("return"));
        assert_eq!(Some(0x550), at("iVar1"));
        assert_eq!(None, at(";"), "no op");
        assert_eq!(None, at("+"), "an op print raw does not list");
        assert!(
            tokens_at(markup, &BTreeMap::new())
                .expect("tokens")
                .iter()
                .all(|t| t.address.is_none()),
            "the control: no listing, no address"
        );
    }

    /// An unnamed data import's NID is mapped under a name decomp parses (ABI-82). The control: a
    /// name that is an identifier already is mapped as it is.
    #[test]
    fn a_data_import_is_mapped_under_an_identifier() {
        let image = BinaryImage {
            xml: String::new(),
            extern_base: 0x1000,
            data_imports: BTreeMap::from([
                (0x1000, "vhETq-NiqJA".to_string()),
                (0x1008, "stdout".to_string()),
                (0x1010, "+0EDo7YzcoU".to_string()),
            ]),
            unapplied: Vec::new(),
        };
        let prelude = Session::new(image, Vec::new(), BTreeSet::new()).prelude();
        assert!(prelude.contains(&"map addr r0x1000 xunknown8 vhETq_NiqJA".to_string()));
        assert!(prelude.contains(&"map addr r0x1008 xunknown8 stdout".to_string()));
        assert!(prelude.contains(&"map addr r0x1010 xunknown8 _0EDo7YzcoU".to_string()));
        assert_eq!("_1abc", identifier("1abc"));
    }

    /// ABI-153: `print map`'s lines, as decomp printed them for libSceIme's fn_e810, read into
    /// storage a person's name is keyed by. The controls: a temporary and a register outside the
    /// general-purpose ones are kept nowhere a name can be keyed by.
    #[test]
    fn a_map_entry_reads_into_its_storage() {
        let out = "fn_e810\nstack: 8-1fb\nScope fn_e810\n\
                   cVar1 : u0x00023a00:1 char : ram: e960-e960\n\
                   uVar3 : %0x00000000:4 uint4 : ram: e863-e863\n\
                   param_5 : %0x00000080:8 int8 : ram: e80f-e80f\n\
                   fVar1 : %0x00001200:4 float4 : ram: e870-e870\n\
                   piStack_40 : s0xffffffffffffffc0:8 int8 * : all\n";
        let e = map_entries(out);
        let at = |name: &str| e.iter().find(|x| x.name == name).and_then(|x| x.storage);
        let rax = Register::named("rax").expect("RAX");
        assert_eq!(
            Some(Storage::Register {
                register: rax,
                at: 0xe863
            }),
            at("uVar3")
        );
        assert_eq!(
            Some(Storage::Register {
                register: Register::named("R8").expect("R8"),
                at: 0xe80f
            }),
            at("param_5")
        );
        assert_eq!(Some(Storage::Stack { offset: -0x40 }), at("piStack_40"));
        assert_eq!(
            "int8 *",
            e.iter()
                .find(|x| x.name == "piStack_40")
                .map_or("", |x| &x.ty)
        );
        assert_eq!((None, None), (at("cVar1"), at("fVar1")));
        assert_eq!(5, e.len(), "the scope's own lines are no entries");
    }

    /// ABI-156: `print high`'s varnodes by merge group, as decomp printed them for sceTinyMergedValues,
    /// and `print raw`'s copies into a register. The controls: the header lines, an input, a copy of
    /// a constant and an op with more than one input are none.
    #[test]
    fn print_high_and_print_raw_read_into_values() {
        let high = "Variable: iVar1\nType: int4\n\n\
            1: int4 = u0x00009000:4(0x00000829:6f) (consumed=0xffffffff) (internal=0x7b) (create=0x12e)\n\
            0: int4 = EAX(0x00000814:6) mapped (consumed=0xffffffff) (internal=0x7c) (create=0x13a)\n\
            0: int4 = EDI(i) (consumed=0xffffffff) (internal=0x7d) (create=0x2)\n";
        let v = high_varnodes(high);
        assert_eq!(3, v.len(), "{v:?}");
        assert_eq!(
            HighVarnode {
                group: 1,
                space: "u0x00009000:4".into(),
                def: Some((0x829, 0x6f)),
                create: Some(0x12e),
            },
            v[0]
        );
        assert_eq!(("EAX", Some((0x814, 6))), (&*v[1].space, v[1].def));
        assert_eq!(None, v[2].def, "an input has no defining op");

        let raw = "0x00000829:79:\tEAX(0x00000829:79) = u0x10000042:4(0x00000834:71)\n\
            0x00000834:7b:\tu0x10000048:4(0x00000834:7b) = #0x0:4\n\
            0x00000819:a:\tSF(0x00000819:a) = #0xffffffff:4 < EAX(0x00000814:6)\n\
            0x00000822:7c:\tRAX(0x00000822:7c) = (cast) u0x1000004c(0x00000822:1e)\n\
            0x0000081d:78:\tEAX(0x0000081d:78) = #0x5:4\n";
        assert_eq!(
            vec![("EAX".to_string(), (0x829, 0x79), (0x834, 0x71))],
            register_copies(raw)
        );
    }

    /// Every width decomp names a general-purpose register by, as the register a name is keyed by.
    /// The controls: a high byte and a flag are no such register.
    #[test]
    fn a_register_at_any_width_is_its_64_bit_register() {
        let r = |n: &str| Register::named(n).expect(n);
        for (name, register, size) in [
            ("RAX", "RAX", 8),
            ("EAX", "RAX", 4),
            ("AX", "RAX", 2),
            ("AL", "RAX", 1),
            ("ESI", "RSI", 4),
            ("SIL", "RSI", 1),
            ("DL", "RDX", 1),
            ("R8D", "R8", 4),
            ("R15W", "R15", 2),
            ("R10B", "R10", 1),
        ] {
            assert_eq!(Some((r(register), size)), sub_register(name), "{name}");
        }
        for name in ["AH", "SF", "XMM0_Da", "EFLAGS", "u0x00009000:4"] {
            assert_eq!(None, sub_register(name), "{name}");
        }
    }

    /// A person's name in a register stands only where the C uses it: a declaration alone, which is
    /// what a symbol decomp took and attached to no value prints (ABI-155), is reported. The
    /// control: the same name used once stands.
    #[test]
    fn a_name_declared_and_never_used_did_not_apply() {
        let rax = Register::named("RAX").expect("RAX");
        let storage = Storage::Register {
            register: rax,
            at: 0x834,
        };
        let locals = vec![MapEntry {
            name: "err".into(),
            storage: Some(storage),
            size: 4,
            ty: "xunknown4".into(),
        }];
        let renames = vec![Rename {
            storage,
            name: "err".into(),
            ty: None,
            array: None,
        }];
        let token = |varref| Token {
            kind: TokenKind::Variable,
            text: "err".into(),
            varref,
            op: None,
            address: None,
        };
        let declared = vec![token(None)];
        let (named, _, unapplied) = outcome(&locals, &renames, &BTreeMap::new(), &declared);
        assert!(named.is_empty());
        assert_eq!(
            vec![
                "err: decomp took the symbol at RAX from 0x834 and attached it to no value: no \
                  token of the C holds it"
                    .to_string()
            ],
            unapplied
        );
        let used = vec![token(None), token(Some(0x13d))];
        let (named, _, unapplied) = outcome(&locals, &renames, &BTreeMap::new(), &used);
        assert_eq!((1, 0), (named.len(), unapplied.len()));
    }

    #[test]
    fn errors_are_told_from_warnings() {
        for e in [
            "Low-level ERROR: Bytes at 0x00099999 are not mapped",
            "Execution error: No function selected",
            "Command parsing error: Bad option",
            "Could not create architecture",
        ] {
            assert!(is_error(e), "{e}");
        }
        for w in [
            "WARNING: Function  overlaps object: fnTwoArgs",
            "Decompilation complete",
            "Function fnTwoArgs: 0x00000030",
        ] {
            assert!(!is_error(w), "{w}");
        }
        assert_eq!(
            Some(("fnTwoArgs".to_string(), 0x30)),
            loaded("WARNING: x\nFunction fnTwoArgs: 0x00000030\n")
        );
    }
}
