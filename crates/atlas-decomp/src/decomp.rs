// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Ghidra's console decompiler driven from atlas-decomp (ps4-abi's ABI-81 and decision-25, ATL-5.8): one `decomp` process per
//! image, kept warm across functions, fed [`BinaryImage`]'s XML and the caller's commands (each
//! function's comments when it is first read, the rest when the image is loaded), and read
//! back as C and its tokens. Its output is a person's reading aid, never a fact: nothing here writes
//! anywhere but a scratch copy of the XML, and every failure (a timeout, a crash, an address decomp
//! refuses, its own error text) is a [`Failure`] for a person to read, never a panic.
//!
//! The output is cached in memory only, per image sha256 and function address, for the commands the
//! image was opened with. decomp answers in milliseconds, and the commands ps4-abi ABI-80 derives from
//! `names/` and `measured/` change the output whenever those files do, so an on-disk cache would
//! have to key on both and would buy little.
//!
//! Two debug aids, off unless set (ps4-abi ABI-155): `ATLAS_DECOMP_TRACE=<file>` appends every command
//! sent and decomp's answer to it (answers prefixed `#> `), and `ATLAS_DECOMP_KEEP_XML=<file>`
//! copies the image's XML there when a process starts, so that a session can be replayed by hand:
//! [`load_commands`] of it (`restore <xml>`, `read symbols`), then the traced commands, into
//! `decomp` with `SLEIGHHOME` set.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atlas_choices::annotations::{Register, Storage};
use atlas_image::ghidra_image::BinaryImage;

use crate::tables::{Tables, Wrong};
use crate::tail_imports::TailImports;

/// What decomp prints, at the start of a line, before it reads each command; it flushes its output
/// there.
const PROMPT: &[u8] = b"[decomp]> ";
/// [`PROMPT`]'s words: no text of the data brings them into a command (atl-107.75).
const PROMPT_WORDS: &str = "[decomp]>";

/// Where Ghidra's console decompiler is: its `decomp` binary, and the directory `SLEIGHHOME` names
/// for it, which holds the compiled languages. Passed in by the caller, never looked up here (the
/// tests take it from atlas-testkit, decision-2; the application from its own settings).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decomp {
    pub binary: PathBuf,
    pub sleighhome: PathBuf,
    /// A debug aid (ps4-abi ABI-155): a file every command and its answer are appended to, to replay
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

/// ATL-90: what decomp loads an image from, one path for every caller: the image's XML wrapped as
/// a saved state (`xml_savefile`), whose `typegrp` holds each type a command of `commands` gives
/// as [`atlas_choices::described::TYPE_COMMAND`], what decomp's own C parser cannot say: an enum
/// of a size of its own (`parse line enum` makes every enum the size of a pointer on this target,
/// 8 bytes). Such a command is a comment to decomp, so sent it changes nothing.
pub fn savefile(xml: &str, commands: &[String]) -> String {
    let mut out = String::with_capacity(xml.len() + 256);
    out.push_str("<xml_savefile name=\"image\" target=\"default\" adjustvma=\"0\">\n");
    out.push_str(xml);
    if !xml.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("<save_state><typegrp>\n");
    for c in commands {
        if let Some(t) = c.strip_prefix(atlas_choices::described::TYPE_COMMAND) {
            out.push_str(t);
            out.push('\n');
        }
    }
    out.push_str("</typegrp></save_state>\n</xml_savefile>\n");
    out
}

/// The commands that load the [`savefile`] at `path`: `restore` it, then read its symbols, which
/// `load file` reads by itself.
pub fn load_commands(path: &str) -> [String; 2] {
    [format!("restore {path}"), "read symbols".to_string()]
}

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
    /// `command` holds a line break or another control character, which the console would take for
    /// the end of a command or an edit of it, or the console's own prompt: nothing of it was sent.
    NotOneLine { command: String },
    /// decomp's answer to `command` was not what it prints on success, nor a known error.
    Unexpected { command: String, output: String },
}

/// How each [`Failure`] is said, by its first words.
const DID_NOT_START: &str = "decomp did not start";
pub const TIMED_OUT: &str = "decomp timed out";
const DIED: &str = "decomp died";
const REFUSED: &str = "decomp refused";
const ANSWERED: &str = "decomp answered";
const NOT_SENT: &str = "decomp was sent nothing of";

/// Whether `said`, why a function has no C, is a [`Failure`] of decomp's: the function may have
/// one, and it is not known.
pub fn failed(said: &str) -> bool {
    [DID_NOT_START, TIMED_OUT, DIED, REFUSED, ANSWERED, NOT_SENT]
        .iter()
        .any(|words| said.contains(words))
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Start(why) => write!(f, "{DID_NOT_START}: {why}"),
            Failure::Timeout { command, after } => {
                write!(f, "{TIMED_OUT} after {after:?} on `{command}`")
            }
            Failure::Died {
                command,
                status,
                stderr,
            } => {
                write!(f, "{DIED} ({status}) on `{command}`")?;
                if !stderr.trim().is_empty() {
                    write!(f, ": {}", stderr.trim())?;
                }
                Ok(())
            }
            Failure::Refused { command, output } => {
                write!(f, "{REFUSED} `{command}`: {}", output.trim())
            }
            Failure::NotOneLine { command } => {
                write!(
                    f,
                    "{NOT_SENT} {command:?}: a command is one line, and this holds a line break, \
                     another control character or the console's prompt"
                )
            }
            Failure::Unexpected { command, output } => {
                write!(f, "{ANSWERED} `{command}` unexpectedly: {}", output.trim())
            }
        }
    }
}

impl std::error::Error for Failure {}

/// What a token of the C is, for colouring: Ghidra's `syntax_highlight` where it gives one, else
/// the kind of markup element it came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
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
    /// For a field after `.` or `->`, the structure decomp printed it of and its offset there, as
    /// the markup's `<field name=… off=…>` says (ATL-23). `None` for any other token.
    pub field: Option<(String, u64)>,
    /// The address the token's op takes (ATL-25): where `print raw` lists that op as the address of
    /// a place of the image, a `PTRSUB` of the null base (`#0x0 -> #0x16ff0`), which is how decomp
    /// prints a function or a datum used by its address rather than called or read. `None` for any
    /// other token.
    pub taken: Option<u64>,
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
    /// in, which is what keys a person's name for it (ps4-abi decision-38).
    pub locals: Vec<MapEntry>,
    /// The names of `renames` decomp took, as they now stand in the C.
    pub renamed: BTreeSet<String>,
    /// Those of them whose type decomp took too.
    pub retyped: BTreeSet<String>,
    /// Each rename that did not apply, and why, for a person to read.
    pub unapplied: Vec<String>,
    /// The values of each variable decomp merged from more than one (ps4-abi ABI-156): one per merge group
    /// of its `print high`, in the order decomp lists them. Empty where no variable is merged.
    pub values: Vec<Value>,
}

/// One value of a variable decomp merged from several (ps4-abi ABI-156), as `print high` lists its merge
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
    /// Kept in decomp's temporary space (`print map`'s `u`): a value of its own p-code, with no
    /// register or stack slot to key a person's name by (decomp's own `u0x…` offset is no key).
    pub temporary: bool,
    pub size: u64,
    /// Its type, in decomp's words.
    pub ty: String,
}

/// A person's name for the local at `storage` of one function, and its type in decomp's type
/// system where they gave one (ps4-abi ABI-153): applied after the function is first decompiled, by
/// `rename` and `retype` on the symbol `print map` lists there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    pub storage: Storage,
    pub name: String,
    pub ty: Option<String>,
    /// An array's count (ps4-abi ABI-166): the local is `ty name[count]`.
    pub array: Option<u64>,
}

impl Rename {
    /// `map addr s0x<offset> <type> <name>`: a typed stack local, given to decomp before the
    /// function is first decompiled, whether or not decomp would make a symbol there (ps4-abi ABI-166).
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

/// A person's structure over a range of the image's data (ps4-abi ABI-153), as the commands that lay it
/// there ([`crate::ghidra_facts::global_commands`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    pub structure: String,
    pub commands: Vec<String>,
}

/// What of annotations/ an image is opened with (ps4-abi decision-38): per function address the names of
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
                temporary: space == 'u',
                size,
                ty: ty.trim().to_string(),
            })
        })
        .collect()
}

/// The comment above a function's C naming the callees whose parameters decomp recovered from
/// their own code (ps4-abi ABI-131).
pub fn recovered_comment(names: &[&str]) -> String {
    format!("{RECOVERED_HEAD}{}{RECOVERED_TAIL}", names.join(", "))
}

const RECOVERED_HEAD: &str = "/* Ghidra's guess: decomp recovered the parameters of ";
const RECOVERED_TAIL: &str = " from their own code (ABI-131) */";

/// The callees a [`recovered_comment`] names, read back from it; `None` for any other text.
pub fn recovered_names(comment: &str) -> Option<Vec<&str>> {
    let names = comment
        .trim()
        .strip_prefix(RECOVERED_HEAD)?
        .strip_suffix(RECOVERED_TAIL)?;
    Some(names.split(", ").collect())
}

// --- the parts, a module each: the process, an image's session, one reading of a function, and
// the markup decomp prints -------------------------------------------------------------------------

mod markup;
mod process;
mod reading;
mod session;
mod switches;
pub use markup::*;
use process::*;
pub(crate) use process::{on_one_line, one_word};
use reading::*;
use session::*;
use switches::*;

/// What a command that gives a function its prototype starts with.
const PROTOTYPE: &str = "parse line extern ";

/// Ghidra's decompiler over any number of images, one process each, kept warm across functions.
pub struct Decompiler {
    decomp: Decomp,
    timeout: Duration,
    sessions: HashMap<String, Session>,
    /// Whether [`PRINT_OPTIONS`] are sent: always, but for a test's control.
    print_options: bool,
    /// Whether each function's comments wait until it is read: always, but for a test's control.
    defer_comments: bool,
}

/// What opens and closes the comments [`crate::ghidra_facts::facts`] gives each function (its
/// prototype's, its enums', its noreturn's): the instruction comments made between are not of the
/// `warning` type, which decomp deletes whenever a function's analysis restarts.
pub const COMMENTS_OPEN: &str = "option commentinstruction warning off";
pub const COMMENTS_CLOSE: &str = "option commentinstruction warning on";

/// decomp's print options sent to every image (ps4-abi ABI-166): NULL for a null pointer, and `x += y`
/// where decomp can say it. Neither loses anything the C said before.
pub const PRINT_OPTIONS: &[&str] = &["option nullprinting on", "option inplaceops on"];

impl Decompiler {
    pub fn new(decomp: Decomp) -> Decompiler {
        Decompiler {
            decomp,
            timeout: DEFAULT_TIMEOUT,
            sessions: HashMap::new(),
            print_options: true,
            defer_comments: true,
        }
    }

    /// With each function's comments sent when the image is loaded, as they come in the commands,
    /// rather than when the function is first read: a test's control. Takes effect on the next
    /// [`Decompiler::open`].
    pub fn set_defer_comments(&mut self, on: bool) {
        self.defer_comments = on;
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
    /// it is loaded, before any function is decompiled (ps4-abi ABI-80 fills them: prototypes, types,
    /// noreturn, syscall fix-ups). Opening an open image with the same commands keeps its process
    /// and its cache; with other commands, both are replaced. decomp starts on the first function.
    pub fn open(&mut self, sha256: &str, image: BinaryImage, commands: Vec<String>) {
        self.open_recovering(sha256, image, commands, BTreeSet::new());
    }

    /// [`Decompiler::open`], and each function of `recover` that a function read calls is first
    /// decompiled on its own and the parameters decomp recovers for it locked (ps4-abi ABI-131). The C says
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

    /// [`Decompiler::open_recovering`], and a person's names (ps4-abi ABI-153): per function address its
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
        if !self.defer_comments {
            session.eager = session.commands.clone();
            session.comments.clear();
        }
        self.sessions.insert(sha256.to_string(), session);
    }

    /// The jump tables of an open image (atl-107.76): a function whose table decomp reads past its end
    /// is read again with that end. With them too, a jump to an import is a call of it whatever the
    /// image's size ([`crate::tail_imports`]). Without them its C is decomp's own. Stops the image's
    /// process: given once the image is open.
    pub fn set_tables(&mut self, sha256: &str, tables: Arc<Tables>) {
        if let Some(s) = self.sessions.get_mut(sha256) {
            s.set_tables(tables);
        }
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

    /// Forgets the C of the function at `address`, so that the running process reads it again: for
    /// a test, as the C is the same (ATL-107.54).
    pub fn forget(&mut self, sha256: &str, address: u64) {
        if let Some(s) = self.sessions.get_mut(sha256) {
            s.cache.remove(&address);
        }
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

    /// atl-107.56: any name is written as an attribute holds it and read back as given. The control:
    /// the symbol not named again keeps its line.
    #[test]
    fn every_failure_is_told_from_a_function_that_is_not_there() {
        let (command, output) = (String::from("decompile"), String::from("synthetic"));
        let failures = [
            Failure::Start("synthetic".into()),
            Failure::Timeout {
                command: command.clone(),
                after: DEFAULT_TIMEOUT,
            },
            Failure::Died {
                command: command.clone(),
                status: "1".into(),
                stderr: String::new(),
            },
            Failure::Refused {
                command: command.clone(),
                output: output.clone(),
            },
            Failure::NotOneLine {
                command: command.clone(),
            },
            Failure::Unexpected { command, output },
        ];
        for failure in failures {
            assert!(failed(&format!("the C: {failure}")), "{failure}");
        }
        // Control: what is said of a function a side does not have.
        assert!(!failed("not found in its base image: no function"));
    }

    #[test]
    fn a_renamed_symbol_reads_back_as_it_was_given() {
        let line = |at: u64, name: &str| {
            format!("<symbol space=\"ram\" offset=\"{at:#x}\" name=\"{name}\"/>\n")
        };
        let xml = format!("{}{}", line(0x10, "old"), line(0x20, "a&amp;b"));
        let new = "operator<\"&'>".to_string();
        let out = rename_symbols(&xml, &BTreeMap::from([(0x10, new.clone())]));
        assert!(out.ends_with(&line(0x20, "a&amp;b")), "{out}");
        let read = symbols(&out);
        assert_eq!(read, BTreeMap::from([(0x10, new), (0x20, "a&b".into())]));
    }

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

    /// ATL-23: a field after `.` names the structure decomp printed it of and its offset there, as
    /// the markup's `<field>` says. The controls: a variable before it, and a field element with
    /// no structure, name none.
    #[test]
    fn a_field_names_its_structure_and_offset() {
        let markup = "<function>\n  <variable color=\"0x4\" varref=\"0x2\">ts</variable>\n  \
            <op>.</op>\n  <field color=\"0x4\" name=\"timespec\" id=\"0x9\" off=\"8\" \
            opref=\"0x3\">tv_nsec</field>\n  <field color=\"0x4\">bare</field>\n</function>\n";
        let t = tokens(markup).expect("tokens");
        let field = |text: &str| t.iter().find(|t| t.text == text).map(|t| t.field.clone());
        assert_eq!(Some(Some(("timespec".to_string(), 8))), field("tv_nsec"));
        assert_eq!(Some(None), field("ts"));
        assert_eq!(Some(None), field("bare"));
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

    /// ATL-25: a name printed for an op `print raw` lists as the address of a place (a `PTRSUB` of
    /// the null base, as libkernel's sceKernelGetDirectMemorySize passes fn_16ff0 to
    /// pthread_once) is told that address. The controls: the call's own name, an operator of the
    /// same op, a `PTRSUB` of another base (a field) and a copy of a constant take none, and the
    /// same markup with no listing gives none.
    #[test]
    fn a_name_printed_for_an_address_taken_is_told_the_address() {
        let raw = "0\nBasic Block 0 0x00016fd0-0x00016fef\n\
            0x00016fe2:1f:\tu0x10000019(0x00016fe2:1f) = #0x0 -> #0x16ff0\n\
            0x00016fe2:20:\tu0x1000001a(0x00016fe2:20) = RDI(i) -> #0x8\n\
            0x00016fe2:21:\tRSI(0x00016fe2:21) = #0x16ff0\n\
            0x00016fe2:8:\tcall fpthread_once(free)(#0x61568,u0x10000019(0x00016fe2:1f))\n";
        assert_eq!(BTreeMap::from([(0x1f, 0x16ff0)]), op_references(raw));
        let markup = "<function>\n<statement opref=\"0x8\">\n\
            <funcname color=\"0x3\" opref=\"0x8\">pthread_once</funcname>\n\
            <syntax open=\"25\">(</syntax>\n\
            <variable color=\"0x5\" varref=\"0x4c\" opref=\"0x8\">0x61568</variable>\n\
            <op opref=\"0x8\">,</op>\n\
            <variable color=\"0x7\" opref=\"0x1f\">fn_16ff0</variable>\n\
            <op opref=\"0x1f\">&amp;</op>\n\
            <variable color=\"0x4\" opref=\"0x20\">field</variable>\n\
            <variable color=\"0x5\" opref=\"0x21\">0x16ff0</variable>\n\
            <syntax close=\"25\">)</syntax>\n</statement>\n</function>\n";
        let t = tokens_of(markup, raw).expect("tokens");
        let token = |text: &str| t.iter().find(|t| t.text == text).expect(text);
        assert_eq!(Some(0x16ff0), token("fn_16ff0").taken);
        assert_eq!(Some(0x16fe2), token("fn_16ff0").address);
        for none in ["pthread_once", "&", "field", "0x16ff0", "0x61568"] {
            assert_eq!(None, token(none).taken, "{none}");
        }
        assert!(
            tokens_of(markup, "")
                .expect("tokens")
                .iter()
                .all(|t| t.taken.is_none()),
            "the control: no listing, nothing taken"
        );
    }

    /// An unnamed data import's NID is mapped under a name decomp parses (ps4-abi ABI-82). The control: a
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

    /// ps4-abi ABI-153: `print map`'s lines, as decomp printed them for libSceIme's fn_e810, read into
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
        // The one in decomp's temporary space is said to be a temporary; the register
        // outside the general-purpose ones, and those keyed, are not.
        let temporaries: Vec<&str> = e
            .iter()
            .filter(|x| x.temporary)
            .map(|x| x.name.as_str())
            .collect();
        assert_eq!(vec!["cVar1"], temporaries);
    }

    /// ps4-abi ABI-156: `print high`'s varnodes by merge group, as decomp printed them for sceTinyMergedValues,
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
    /// what a symbol decomp took and attached to no value prints (ps4-abi ABI-155), is reported. The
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
            temporary: false,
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
            field: None,
            taken: None,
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

    /// The comments of each function are kept off the load, by name, in their order; a run of
    /// them with any other command in it, and one never closed, are sent at the load as they come.
    #[test]
    fn a_functions_comments_are_kept_for_its_reading() {
        let s = |l: &[&str]| l.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        let commands = s(&[
            "option readonly on",
            COMMENTS_OPEN,
            "lo fu a",
            "comment instruction r0x10 one",
            "comment instruction r0x10 two",
            "lo fu b",
            "comment instruction r0x20 three",
            COMMENTS_CLOSE,
            "map addr r0x30 int4 x",
        ]);
        let (eager, by_name) = comments(&commands);
        assert_eq!(s(&["option readonly on", "map addr r0x30 int4 x"]), eager);
        assert_eq!(
            BTreeMap::from([
                (
                    "a".to_string(),
                    s(&[
                        "lo fu a",
                        "comment instruction r0x10 one",
                        "comment instruction r0x10 two"
                    ])
                ),
                (
                    "b".to_string(),
                    s(&["lo fu b", "comment instruction r0x20 three"])
                ),
            ]),
            by_name
        );
        // The controls: another command in the run, a comment before any function, no close.
        for odd in [
            s(&[
                COMMENTS_OPEN,
                "lo fu a",
                "option noreturn a",
                COMMENTS_CLOSE,
            ]),
            s(&[
                COMMENTS_OPEN,
                "comment instruction r0x10 one",
                COMMENTS_CLOSE,
            ]),
            s(&[COMMENTS_OPEN, "lo fu a", "comment instruction r0x10 one"]),
        ] {
            assert_eq!((odd.clone(), BTreeMap::new()), comments(&odd), "{odd:?}");
        }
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
