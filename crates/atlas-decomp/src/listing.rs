// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The code behind the evidence (ps4-abi ABI-46, doc-5 §3.3): one function's disassembly from the user's own
//! image, as structured lines a terminal only has to draw. Every address that can be named is named:
//! an export of the image, an import through its PLT entry or GOT slot, a syscall by its number and
//! FreeBSD's name, a string in the module by its text, and the errno template's parts. What the
//! measurement says is laid over it: the argument registers under their current names, where each
//! argument went at a call (`flows`), and the instructions the run tied to an argument or to the
//! return value.
//!
//! ⚠ Built at run time from the user's files and never written anywhere: nothing of Sony's code
//! enters the repository or `names/`. The listing is how a person reads the image, not a record.
//!
//! Carried from ps4-abi's abi-core/src/listing.rs (ATL-5.8). The image it reads and what names its
//! symbols are atlas-image's ([`Image`], [`atlas_image::image::Naming`]); the listing's [`Naming`]
//! wraps that and adds FreeBSD's syscall tables, the arguments' names, and the errno template's
//! recogniser, which is the measurement's (atlas-measure) and reaches the listing as a function.

use std::collections::{BTreeMap, BTreeSet};

use crate::tables::{Data, Listed, Tables};
use atlas_external::freebsd::Syscall;
use atlas_format::measured::{self as model, Argument, FunctionRecord, Gate, Gates, Structure};
pub use atlas_image::image::Jump;
use atlas_image::image::{self, Image};
use iced_x86::{
    FlowControl, Formatter, FormatterOutput, FormatterTextKind, Instruction, IntelFormatter,
    Mnemonic, OpKind, Register, SymbolResolver, SymbolResult,
};
use serde_json::Value;

/// The instructions a listing decodes at most before it gives up on reaching an end.
pub(crate) const LIMIT: usize = 4000;
/// The longest string shown for an address, and the shortest that counts as one.
const STRING_MAX: usize = 160;
const STRING_MIN: usize = 4;
/// The integer argument registers of the System V AMD64 convention, in argument order.
pub const INT_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];

/// What a piece of a line is, for colouring. A terminal maps these to its own colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanKind {
    /// The instruction's own address, at the start of the line.
    Address,
    /// A label line: the function's name, a branch target inside it.
    Label,
    Mnemonic,
    Register,
    Immediate,
    /// Anything named: an export, an import, a syscall, a string's text, a local label.
    Name,
    Comment,
    /// Punctuation and keywords (`qword ptr`, brackets, commas).
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Span {
    pub kind: SpanKind,
    pub text: String,
}

/// What the measurement says about one instruction.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mark {
    /// The run tied the instruction to the argument in `register`: `how` as `uses` says it.
    Use { register: String, how: String },
    /// The instruction last wrote `rax` before a `ret` the run left by.
    ReturnWritten,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The instruction's address; `None` for a label or a comment line.
    pub address: Option<u64>,
    pub spans: Vec<Span>,
    pub jump: Option<Jump>,
    pub marks: Vec<Mark>,
    /// ATL-59.16: the span the line's notes start at (what the tool read of the instruction, after
    /// its own text), and each note's text without the `; ` that sets it off. A comment line is
    /// one note from its first span.
    pub note_at: Option<usize>,
    pub notes: Vec<String>,
}

impl Line {
    /// The line as plain text, spans joined.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// The text of every span of `kind`.
    pub fn of(&self, kind: SpanKind) -> Vec<&str> {
        self.spans
            .iter()
            .filter(|s| s.kind == kind)
            .map(|s| s.text.as_str())
            .collect()
    }

    fn plain(address: Option<u64>, spans: Vec<Span>) -> Line {
        Line {
            address,
            spans,
            jump: None,
            marks: Vec::new(),
            note_at: None,
            notes: Vec::new(),
        }
    }

    /// A line that is one note, set off by `lead`: the note's text is `text`.
    fn note(lead: &str, text: String) -> Line {
        Line {
            note_at: Some(0),
            notes: vec![text.clone()],
            ..Line::plain(
                None,
                vec![span(SpanKind::Comment, lead), span(SpanKind::Comment, text)],
            )
        }
    }
}

fn span(kind: SpanKind, text: impl Into<String>) -> Span {
    Span {
        kind,
        text: text.into(),
    }
}

/// Where the errno template's failure path reads errno (ps4-abi's `wrappers::recognise`, ABI-43):
/// the address of the function it calls for it, for the function at the address given; `None` where
/// the function is no errno template. The measurement's rule, which atlas-app passes in.
pub type ErrnoTemplate = fn(&Image, u64) -> Option<u64>;

/// What the caller knows that names things: none of it is in the image. What names the image's
/// own symbols is atlas-image's [`image::Naming`], which this derefs to.
#[derive(Debug, Clone, Default)]
pub struct Naming<'a> {
    /// The names of the image's functions and imports, and a person's labels.
    pub image: image::Naming<'a>,
    /// FreeBSD's syscall tables, labelled, in `pins.toml`'s order. The first that has a number
    /// names it; a number that any of them lacks, or has only as a compatibility entry, is marked.
    pub syscalls: &'a [(String, BTreeMap<u64, Syscall>)],
    /// The current name of each argument position, from `names/`; `None` where it has none.
    pub args: Vec<Option<String>>,
    /// The errno template's recogniser; `None` labels no part of one.
    pub errno: Option<ErrnoTemplate>,
    /// The image's jump tables: where one of them leads on past the end the branches give a function,
    /// its listing goes on too (atl-107.86). `None` lists what the branches give.
    pub tables: Option<&'a Tables>,
}

impl<'a> std::ops::Deref for Naming<'a> {
    type Target = image::Naming<'a>;

    fn deref(&self) -> &image::Naming<'a> {
        &self.image
    }
}

impl Naming<'_> {
    fn arg(&self, position: usize) -> String {
        match self.args.get(position).and_then(Option::as_deref) {
            Some(name) => format!("arg{position}/{name}"),
            None => format!("arg{position}"),
        }
    }

    /// FreeBSD's name for syscall `nr`, and the mark a number Sony reused gets.
    pub fn syscall(&self, nr: u64) -> (Option<String>, Option<String>) {
        let name = self
            .syscalls
            .iter()
            .find_map(|(_, t)| t.get(&nr))
            .and_then(|s| s.prototype.split('(').next())
            .and_then(|head| head.split_whitespace().last())
            .map(|n| n.trim_start_matches('*').to_string());
        let odd: Vec<String> = self
            .syscalls
            .iter()
            .filter_map(|(label, t)| match t.get(&nr) {
                None => Some(format!("not in {label}")),
                Some(s) if s.kind.contains("COMPAT") => Some(format!("{} in {label}", s.kind)),
                Some(_) => None,
            })
            .collect();
        let mark = (!odd.is_empty() && !self.syscalls.is_empty())
            .then(|| format!("⚠ a number Sony reused or added: {}", odd.join(", ")));
        (name, mark)
    }
}

/// Resolves only branch targets and rip-relative memory operands: an immediate that happens to
/// equal an address stays a number.
struct Resolver {
    symbols: BTreeMap<u64, (String, FormatterTextKind)>,
}

impl SymbolResolver for Resolver {
    fn symbol(
        &mut self,
        instruction: &Instruction,
        _operand: u32,
        instruction_operand: Option<u32>,
        address: u64,
        _address_size: u32,
    ) -> Option<SymbolResult<'_>> {
        match instruction.op_kind(instruction_operand?) {
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {}
            OpKind::Memory if instruction.is_ip_rel_memory_operand() => {}
            _ => return None,
        }
        let (name, kind) = self.symbols.get(&address)?;
        Some(SymbolResult::with_str_kind(address, name.as_str(), *kind))
    }
}

struct Output(Vec<Span>);

impl FormatterOutput for Output {
    fn write(&mut self, text: &str, kind: FormatterTextKind) {
        let kind = match kind {
            FormatterTextKind::Mnemonic | FormatterTextKind::Prefix => SpanKind::Mnemonic,
            FormatterTextKind::Register => SpanKind::Register,
            FormatterTextKind::Number => SpanKind::Immediate,
            FormatterTextKind::LabelAddress | FormatterTextKind::FunctionAddress => {
                SpanKind::Address
            }
            FormatterTextKind::Label | FormatterTextKind::Function | FormatterTextKind::Data => {
                SpanKind::Name
            }
            _ => SpanKind::Text,
        };
        match self.0.last_mut() {
            Some(last) if last.kind == kind && kind == SpanKind::Text => last.text.push_str(text),
            _ => self.0.push(span(kind, text)),
        }
    }
}

use atlas_format::conventions::address;

/// [`address`] of an optional one.
fn at(s: &Option<String>) -> Option<u64> {
    s.as_deref().and_then(address)
}

/// The direct target of a branch or call, if it has one.
pub(crate) fn direct_target(insn: &Instruction) -> Option<u64> {
    matches!(
        insn.op0_kind(),
        OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
    )
    .then(|| insn.near_branch_target())
}

/// The printable, NUL-terminated text at `address` in the image, when there is one. Its bytes are
/// borrowed ([`range_bytes`]), at most a string's longest: copying the segment from `address` to its
/// end for each `lea` made a function's summary of a large image (a title's eboot.bin, whose every
/// function the summary reads, ATL-84) take minutes.
pub(crate) fn string_at(image: &Image, address: u64) -> Option<String> {
    let bytes = range_bytes(
        image,
        address,
        address.saturating_add(STRING_MAX as u64 + 1),
    )
    .ok()?;
    let end = bytes.iter().position(|&b| b == 0)?;
    let text = &bytes[..end];
    let printable = |b: &u8| (0x20..0x7f).contains(b) || matches!(b, b'\n' | b'\t');
    (text.len() >= STRING_MIN && text.iter().all(printable))
        .then(|| String::from_utf8_lossy(text).escape_debug().to_string())
}

/// The syscall number the instruction stream loads into `eax` before the `syscall` at `index`,
/// looking back no further than a branch, a call or a branch target.
fn static_syscall(insns: &[Instruction], index: usize, targets: &BTreeSet<u64>) -> Option<u64> {
    for insn in insns[..index].iter().rev() {
        if matches!(
            insn.flow_control(),
            FlowControl::Call
                | FlowControl::IndirectCall
                | FlowControl::ConditionalBranch
                | FlowControl::UnconditionalBranch
                | FlowControl::IndirectBranch
                | FlowControl::Return
        ) {
            return None;
        }
        if insn.op_count() >= 1
            && insn.op0_kind() == OpKind::Register
            && matches!(insn.op0_register(), Register::EAX | Register::RAX)
        {
            let loads = insn.mnemonic() == Mnemonic::Mov
                && matches!(
                    insn.op1_kind(),
                    OpKind::Immediate32 | OpKind::Immediate32to64 | OpKind::Immediate64
                );
            return loads.then(|| insn.immediate(1));
        }
        if targets.contains(&insn.ip()) {
            return None;
        }
    }
    None
}

/// Every syscall number the instruction stream of `image` loads into `eax` before a `syscall`, read
/// as a listing reads it, over every export and every function start `.eh_frame` lists (ps4-abi ABI-80).
pub fn syscall_numbers(image: &Image) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    let ranges = image.exports().keys().map(|a| (*a, None)).chain(
        image
            .unexported_starts()
            .filter_map(|start| Some((start, Some(image.unexported(start)?.0)))),
    );
    for (start, end) in ranges {
        let insns = match end {
            Some(end) => decode_range(image, start, end).ok(),
            None => image.decode(start, LIMIT).ok(),
        };
        let Some(insns) = insns else { continue };
        let targets: BTreeSet<u64> = insns.iter().filter_map(direct_target).collect();
        for (index, insn) in insns.iter().enumerate() {
            if insn.mnemonic() == Mnemonic::Syscall {
                out.extend(static_syscall(&insns, index, &targets));
            }
        }
    }
    out
}

/// The SDK version a raw value is commonly read as, for display only (ps4-abi decision-29 §5: no rule from
/// a value to a version is claimed): `0x05000000` → `5.00`.
pub fn sdk_display(raw: &str) -> Option<String> {
    let v = u32::from_str_radix(raw.strip_prefix("0x")?, 16).ok()?;
    Some(format!("{:x}.{:02x}", v >> 24, (v >> 16) & 0xff))
}

/// A gate's condition in words: the arm its branch takes, by the raw threshold.
pub fn gate_words(gate: &Gate) -> Option<String> {
    let t = gate.threshold.as_str();
    let shown = sdk_display(t).map_or_else(String::new, |s| format!(" (SDK {s}, display only)"));
    let taken = match gate.condition.as_deref()? {
        "jae" | "ja" => ">=",
        _ => "<",
    };
    Some(format!(
        "SDK gate: branch taken when sdk {taken} {t}{shown}"
    ))
}

/// Per instruction of the function at `address`, what the SDK gates in it say (ps4-abi ABI-112): the call
/// that asks for the SDK, the compare and the branch. Gates are read from every measured function's
/// record, since a gate in a callee is recorded on its caller.
fn gate_notes(measured: &Value, address: u64) -> BTreeMap<u64, String> {
    let mut out = BTreeMap::new();
    for g in gates(measured) {
        {
            if self::address(&g.within) != Some(address) {
                continue;
            }
            let (Some(call), Some(at_), Some(branch), Some(words)) = (
                at(&g.call),
                self::address(&g.at),
                at(&g.branch),
                gate_words(&g),
            ) else {
                continue;
            };
            out.insert(
                call,
                "SDK gate: the calling process's compiled SDK".to_string(),
            );
            out.insert(
                at_,
                format!(
                    "SDK gate: compared with {}",
                    g.constant.as_deref().unwrap_or("?")
                ),
            );
            out.insert(branch, words);
        }
    }
    out
}

/// Every SDK gate any function of `measured` records: a gate in a callee is recorded on its caller.
pub fn gates(measured: &Value) -> Vec<Gate> {
    measured["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(_, r)| model::read::<Gates>(&r["sdk_gates"]))
        .flat_map(|g| g.gates)
        .collect()
}

/// The listing of the function `nid` of `measured` (a whole `measured/<lib>.json`) from `image`.
pub fn list(
    image: &Image,
    nid: &str,
    measured: &Value,
    naming: &Naming,
) -> Result<Vec<Line>, String> {
    list_to(image, nid, measured, naming, None)
}

/// The listing of the function `[start, end)` of `image`, one nothing measured: every instruction
/// in the range, decoded linearly, as `.eh_frame` bounds it (ps4-abi ABI-65, a caller's code at a call). It
/// is labelled `fn_<start>` unless the image exports it.
pub fn list_range(
    image: &Image,
    start: u64,
    end: u64,
    naming: &Naming,
) -> Result<Vec<Line>, String> {
    let key = format!("fn_{start:x}");
    let measured = serde_json::json!({"functions": {&key: {"address": format!("{start:#x}")}}});
    list_to(image, &key, &measured, naming, Some(end))
}

/// A bounded prefix of the same range listing, stopping before undecodable bytes.
/// The caller establishes `start`; this never searches for a new alignment after bad bytes.
pub fn list_range_prefix(
    image: &Image,
    start: u64,
    end: u64,
    naming: &Naming,
    count: usize,
) -> Result<Vec<Line>, String> {
    let key = format!("fn_{start:x}");
    let measured = serde_json::json!({"functions": {&key: {"address": format!("{start:#x}")}}});
    list_to_count(image, &key, &measured, naming, Some(end), Some(count))
}

/// The listing of the function the image exports as `nid`, found by its own export table: the code
/// of a library nothing measures (ps4-abi ABI-136.22), so no mark of a measurement is drawn.
pub fn list_export(image: &Image, nid: &str, naming: &Naming) -> Result<Vec<Line>, String> {
    let address = exported(image, nid)?;
    let measured = serde_json::json!({"functions": {nid: {"address": format!("{address:#x}")}}});
    list_to(image, nid, &measured, naming, None)
}

/// A listing's instructions as the image alone decides them: which addresses start one. The names
/// are laid over the one instruction whose text is asked ([`Self::text`]), so a check of many
/// sources never writes a function's lines for each. [`list_range`], [`list_range_prefix`] and
/// [`list_export`] list exactly these instructions, with exactly this text. With [`Naming::tables`]
/// they leave out the tables that lie among them, as [`Decoded::code`] does, and [`list_export`] lists
/// what follows them in the function too.
pub struct Decoded {
    /// The function's start, which no label names.
    address: u64,
    insns: Vec<Instruction>,
    /// The tables passed over, each with where the instructions go on.
    passed: Vec<(Data, u64)>,
    /// A bounded prefix has no local labels.
    prefix: bool,
}

impl Decoded {
    /// What [`list_range`] lists.
    pub fn range(image: &Image, start: u64, end: u64) -> Result<Decoded, String> {
        Self::read(image, "", start, Some(end), None, &Listed::default())
    }

    /// The code of `[start, end)`, its first `count` instructions where one is given, without the bytes
    /// of the tables of `tables` that lie there.
    pub fn code(
        tables: &Tables,
        start: u64,
        end: u64,
        count: Option<usize>,
    ) -> Result<Decoded, String> {
        let listed = in_range(tables, start, end, count);
        Self::read(tables.image(), "", start, Some(end), count, &listed)
    }

    /// What [`list_range_prefix`] lists.
    pub fn range_prefix(
        image: &Image,
        start: u64,
        end: u64,
        count: usize,
    ) -> Result<Decoded, String> {
        Self::read(image, "", start, Some(end), Some(count), &Listed::default())
    }

    /// What [`list_export`] lists.
    pub fn export(image: &Image, nid: &str) -> Result<Decoded, String> {
        Self::read(
            image,
            nid,
            exported(image, nid)?,
            None,
            None,
            &Listed::default(),
        )
    }

    fn read(
        image: &Image,
        nid: &str,
        address: u64,
        end: Option<u64>,
        prefix: Option<usize>,
        listed: &Listed,
    ) -> Result<Decoded, String> {
        let (insns, passed) = match end {
            Some(end) => decode_around(image, address, end, prefix, &listed.data)?,
            None => {
                let decoded = image
                    .decode(address, LIMIT)
                    .map_err(|e| format!("{nid} at {address:#x}: {e}"));
                let cases = listed.end.filter(|_| listed.cases);
                // The branches alone may run into a table and read no instruction there.
                let stop = match (&decoded, cases) {
                    (Err(_), Some(_)) if !listed.data.is_empty() => None,
                    _ => decoded.as_ref()?.last().map(Instruction::next_ip),
                };
                match stop.max(cases) {
                    Some(to) if cases.is_some() || !listed.data.is_empty() => {
                        decode_around(image, address, to, Some(LIMIT), &listed.data)?
                    }
                    _ => (decoded?, Vec::new()),
                }
            }
        };
        Ok(Decoded {
            address,
            insns,
            passed,
            prefix: prefix.is_some(),
        })
    }

    /// The instruction that starts at `address`: they are decoded one after another, in order.
    fn at(&self, address: u64) -> Option<&Instruction> {
        let i = self
            .insns
            .binary_search_by_key(&address, Instruction::ip)
            .ok()?;
        self.insns.get(i)
    }

    /// Whether an instruction of the listing starts at `address`.
    pub fn starts(&self, address: u64) -> bool {
        self.at(address).is_some()
    }

    /// Whether an instruction of the listing reads, writes or takes the address `address` as its
    /// rip-relative operand.
    pub fn refers_to(&self, address: u64) -> bool {
        self.insns
            .iter()
            .any(|i| i.is_ip_rel_memory_operand() && i.ip_rel_memory_address() == address)
    }

    /// The first and the last instruction's address; `None` where the listing has none.
    pub fn bounds(&self) -> Option<(u64, u64)> {
        Some((self.insns.first()?.ip(), self.insns.last()?.ip()))
    }

    /// Whether `target`, a branch of the listing's own, gets a label in it.
    fn labelled(&self, target: u64) -> bool {
        !self.prefix && target != self.address && self.starts(target)
    }

    /// The instruction at `address` as its line prints it, without the address and the notes;
    /// `None` where none starts there.
    pub fn text(&self, image: &Image, naming: &Naming, address: u64) -> Option<String> {
        let insn = self.at(address)?;
        let mut symbols = symbols(image, naming, std::slice::from_ref(insn));
        for t in named_addresses(insn) {
            // A data operand takes a label too, where a branch of the function gives the address one.
            if !symbols.contains_key(&t)
                && self.labelled(t)
                && self.insns.iter().any(|i| direct_target(i) == Some(t))
            {
                let failure = failure_path(image, naming, self.address, &self.insns);
                symbols.insert(t, (local_label(t, failure), FormatterTextKind::Label));
            }
        }
        let mut output = Output(Vec::new());
        formatter(symbols).format(insn, &mut output);
        Some(output.0.into_iter().map(|s| s.text).collect())
    }
}

/// A local label's text: the errno template's failure path by what it is.
fn local_label(target: u64, failure: Option<u64>) -> String {
    if Some(target) == failure {
        ".errno_failure".to_string()
    } else {
        format!(".L{target:x}")
    }
}

/// Where the errno template's failure path of seven instructions starts (ps4-abi ABI-43); `None`
/// where the function at `address` is no errno template.
fn failure_path(
    image: &Image,
    naming: &Naming,
    address: u64,
    insns: &[Instruction],
) -> Option<u64> {
    naming
        .errno
        .and_then(|recognise| recognise(image, address))?;
    match insns.get(4).map(Instruction::mnemonic) {
        Some(Mnemonic::Js) => insns.get(4).and_then(direct_target),
        Some(Mnemonic::Je) => insns.get(5).map(Instruction::ip),
        _ => None,
    }
}

/// Where the image exports `nid`, by its own export table.
fn exported(image: &Image, nid: &str) -> Result<u64, String> {
    image
        .export_address(nid)
        .ok_or_else(|| format!("the image exports no function {nid}"))
}

/// The bytes of `[start, end)` as [`Image::bytes_from`] reads them (its segment's, zero past the
/// file's bytes, never past the segment), borrowed where the file holds them all: copying the
/// segment from `start` to its end for each function made reading every function of a large image
/// (a title's eboot.bin, ATL-84) quadratic in its size.
pub fn range_bytes(
    image: &Image,
    start: u64,
    end: u64,
) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    let seg = image
        .module()
        .segment_at(start)
        .map_err(|e| format!("{start:#x}: {e}"))?;
    let off = usize::try_from(start - seg.vaddr).unwrap_or(usize::MAX);
    let room = usize::try_from(seg.memsz - (start - seg.vaddr)).unwrap_or(usize::MAX);
    let len = usize::try_from(end.saturating_sub(start))
        .unwrap_or(usize::MAX)
        .min(room);
    let held = seg.data.get(off..).unwrap_or_default();
    if held.len() >= len {
        return Ok(std::borrow::Cow::Borrowed(&held[..len]));
    }
    let mut out = held.to_vec();
    out.resize(len, 0);
    Ok(std::borrow::Cow::Owned(out))
}

/// The tables a listing of `[start, end)`, or of its first `count` instructions, passes over.
fn in_range(tables: &Tables, start: u64, end: u64, count: Option<usize>) -> Listed {
    let most = count.unwrap_or(LIMIT).min(LIMIT) as u64 * 15;
    Listed {
        data: tables.data(start, end.min(start.saturating_add(most))),
        ..Default::default()
    }
}

/// [`decode_range_count`] without the bytes of the tables `data`, which are in order: the code goes on
/// behind each, and behind one whose end is not known at the first address the function leads to. With
/// them the tables passed over, each with where the code goes on.
#[allow(clippy::type_complexity)]
fn decode_around(
    image: &Image,
    start: u64,
    end: u64,
    prefix: Option<usize>,
    data: &[Data],
) -> Result<(Vec<Instruction>, Vec<(Data, u64)>), String> {
    let count = prefix.unwrap_or(LIMIT).min(LIMIT);
    let (mut insns, mut passed) = (Vec::new(), Vec::new());
    let mut at = start;
    for d in data.iter().filter(|d| d.from < end && start < d.to) {
        if at < d.from {
            let part = decode_range_count(image, at, d.from, Some(count - insns.len()))?;
            let stop = part.last().map_or(at, Instruction::next_ip);
            insns.extend(part);
            if insns.len() >= count {
                return Ok((insns, passed));
            }
            // The last bytes before a table can be padding that is no whole instruction.
            if stop + 15 <= d.from {
                if prefix.is_some() {
                    return Ok((insns, passed));
                }
                return Err(format!("{stop:#x}: not an instruction"));
            }
        }
        let mut on = d.to;
        if d.open {
            on = d.next.unwrap_or(end).min(end);
        }
        at = at.max(on);
        passed.push((d.clone(), at));
    }
    let left = count - insns.len();
    if at < end && left > 0 {
        let left = prefix.map(|_| left);
        insns.extend(decode_range_count(image, at, end, left)?);
        insns.truncate(count);
    }
    Ok((insns, passed))
}

/// Every instruction of `[start, end)`, decoded linearly.
pub(crate) fn decode_range(
    image: &Image,
    start: u64,
    end: u64,
) -> Result<Vec<Instruction>, String> {
    decode_range_count(image, start, end, None)
}

fn decode_range_count(
    image: &Image,
    start: u64,
    end: u64,
    prefix: Option<usize>,
) -> Result<Vec<Instruction>, String> {
    let count = prefix.unwrap_or(LIMIT).min(LIMIT);
    let end = end.min(start.saturating_add(count as u64 * 15));
    let bytes = range_bytes(image, start, end)?;
    let mut decoder = iced_x86::Decoder::with_ip(64, &bytes, start, iced_x86::DecoderOptions::NONE);
    let mut out = Vec::new();
    while decoder.can_decode() && out.len() < count {
        let insn = decoder.decode();
        if insn.is_invalid() {
            if prefix.is_some() {
                break;
            }
            return Err(format!("{:#x}: not an instruction", insn.ip()));
        }
        out.push(insn);
    }
    Ok(out)
}

fn list_to(
    image: &Image,
    nid: &str,
    measured: &Value,
    naming: &Naming,
    end: Option<u64>,
) -> Result<Vec<Line>, String> {
    list_to_count(image, nid, measured, naming, end, None)
}

fn list_to_count(
    image: &Image,
    nid: &str,
    measured: &Value,
    naming: &Naming,
    end: Option<u64>,
    prefix: Option<usize>,
) -> Result<Vec<Line>, String> {
    let record = measured["functions"][nid].function();
    let address = at(&record.address).ok_or_else(|| format!("{nid}: no measured address"))?;
    let mut listed = match naming.tables.filter(|_| prefix.is_none()) {
        Some(tables) => tables.listed(address),
        None => Listed::default(),
    };
    if let (Some(tables), Some(end)) = (naming.tables, end) {
        listed.data = in_range(tables, address, end, prefix).data;
    }
    let decoded = Decoded::read(image, nid, address, end, prefix, &listed)?;
    let insns = &decoded.insns;

    // The errno template (ps4-abi ABI-43): its callee's call, and its failure path.
    let errno = naming.errno.and_then(|recognise| recognise(image, address));
    let failure = failure_path(image, naming, address, insns);

    let mut symbols = symbols(image, naming, insns);
    let locals: BTreeSet<u64> = insns
        .iter()
        .filter_map(direct_target)
        .filter(|t| decoded.labelled(*t))
        .collect();
    for t in &locals {
        symbols
            .entry(*t)
            .or_insert_with(|| (local_label(*t, failure), FormatterTextKind::Label));
    }

    let mut formatter = formatter(symbols);

    let mut marks = marks(&record, measured, nid);
    let measured_nr: BTreeMap<u64, u64> = record
        .syscalls
        .iter()
        .flatten()
        .filter_map(|s| Some((at(&s.at)?, s.nr)))
        .collect();
    let gate_notes = gate_notes(measured, address);
    let mut flows: BTreeMap<u64, Vec<&model::Edge>> = BTreeMap::new();
    for e in record.flows.iter().flat_map(|f| &f.edges) {
        if let Some(at) = at(&e.at) {
            flows.entry(at).or_default().push(e);
        }
    }

    let (mut out, positions) = heading(image, naming, nid, address, &record);

    let failure_at = failure.and_then(|f| insns.iter().position(|i| i.ip() == f));
    let mut passed = decoded.passed.iter().peekable();
    for (index, insn) in insns.iter().enumerate() {
        let ip = insn.ip();
        while let Some(table) = passed.next_if(|(d, _)| d.from < ip) {
            out.push(passed_over(table));
        }
        if locals.contains(&ip) {
            out.push(Line::plain(
                None,
                vec![span(
                    SpanKind::Label,
                    format!("{}:", local_label(ip, failure)),
                )],
            ));
        }
        let mut output = Output(vec![span(SpanKind::Address, format!("{ip:>8x}  "))]);
        formatter.format(insn, &mut output);
        let mut noted = Noted {
            spans: output.0,
            note_at: None,
            notes: Vec::new(),
        };
        let said = |text: String| vec![span(SpanKind::Comment, text)];

        // A syscall, by its number and FreeBSD's name.
        if insn.mnemonic() == Mnemonic::Syscall {
            let nr = match measured_nr.get(&ip) {
                Some(nr) => Some((*nr, "")),
                None => static_syscall(insns, index, &locals)
                    .map(|nr| (nr, " (read from the instruction stream)")),
            };
            if let Some((nr, how)) = nr {
                noted.note(syscall_note(naming, nr, how));
            }
        }
        // A string in the module, by its text.
        if insn.mnemonic() == Mnemonic::Lea && insn.is_ip_rel_memory_operand() {
            let at = insn.ip_rel_memory_address();
            let known = image.exports().contains_key(&at)
                || image.plt().contains_key(&at)
                || image.got().contains_key(&at)
                || image.unexported(at).is_some();
            if let Some(text) = (!known).then(|| string_at(image, at)).flatten() {
                noted.note(vec![span(SpanKind::Name, format!("\"{text}\""))]);
            }
        }
        // An SDK gate's parts (ps4-abi ABI-112).
        if let Some(text) = gate_notes.get(&ip) {
            noted.note(said(text.clone()));
        }
        // The errno template's parts.
        if let Some(errno_function) = errno {
            for part in errno_parts(errno_function, index, failure_at) {
                noted.note(said(part));
            }
        }

        if let Some(text) = listed.said.get(&ip) {
            noted.note(said(text.clone()));
        }

        let jump = jump(image, insn, &locals, &mut |text| noted.note(said(text)));
        out.push(Line {
            address: Some(ip),
            spans: noted.spans,
            jump,
            marks: marks.remove(&ip).into_iter().flatten().collect(),
            note_at: noted.note_at,
            notes: noted.notes,
        });

        // Where each argument went at this call (ps4-abi ABI-53).
        if let Some(line) = flows.get(&ip).and_then(|e| flow_line(e, naming, positions)) {
            out.push(line);
        }
    }
    out.extend(passed.map(passed_over));
    let stop = insns.last().map(Instruction::next_ip);
    let stop = stop.max(decoded.passed.last().map(|(_, on)| *on));
    if let (None, Some(stop), Some(to)) = (end, stop, listed.end) {
        if stop < to {
            let text = format!("the listing stops at {stop:#x}, the function at {to:#x}");
            out.push(Line::note("; ", text));
        }
    }
    Ok(out)
}

/// What the line that stands for a table's bytes says they are.
pub const NO_CODE: &str = "a jump table, no code";

/// The line that stands for a table's bytes.
fn passed_over((d, on): &(Data, u64)) -> Line {
    let (from, entries) = (d.from, d.entries);
    let text = if d.open {
        format!("{from:#x}: {NO_CODE}: {entries} of its words are read, its end is not known, and nothing is listed up to {on:#x}")
    } else {
        format!("{from:#x} to {:#x}: {NO_CODE}: {entries} entries", d.to)
    };
    Line::note("; ", text)
}

/// The addresses `insn` may print a name for: its branch target, or its rip-relative operand.
fn named_addresses(insn: &Instruction) -> impl Iterator<Item = u64> {
    direct_target(insn).into_iter().chain(
        insn.is_ip_rel_memory_operand()
            .then(|| insn.ip_rel_memory_address()),
    )
}

/// The name the image gives the function at `address`: an import through its GOT slot or PLT entry,
/// an export, or the start of an unexported function; `None` where nothing there is named.
fn symbol(image: &Image, naming: &Naming, address: u64) -> Option<String> {
    if let Some((import, _)) = image
        .got()
        .get(&address)
        .or_else(|| image.plt().get(&address))
    {
        return Some(naming.function(import));
    }
    if let Some(nids) = image.exports().get(&address) {
        return Some(
            nids.iter()
                .find_map(|n| naming.name(n))
                .unwrap_or_else(|| nids.join("/")),
        );
    }
    image
        .unexported(address)
        .map(|_| naming.unexported(address))
}

/// The names of what `insns` refer to, by address. Only those: a name for every function of the
/// image, made for each listing, cost more than the listing.
fn symbols(
    image: &Image,
    naming: &Naming,
    insns: &[Instruction],
) -> BTreeMap<u64, (String, FormatterTextKind)> {
    let mut symbols = BTreeMap::new();
    for at in insns.iter().flat_map(named_addresses) {
        if let std::collections::btree_map::Entry::Vacant(entry) = symbols.entry(at) {
            if let Some(name) = symbol(image, naming, at) {
                entry.insert((name, FormatterTextKind::Function));
            }
        }
    }
    symbols
}

/// The listing's formatter: Intel syntax, lowercase hex, every address resolved by `symbols`.
fn formatter(symbols: BTreeMap<u64, (String, FormatterTextKind)>) -> IntelFormatter {
    let mut formatter = IntelFormatter::with_options(Some(Box::new(Resolver { symbols })), None);
    let o = formatter.options_mut();
    o.set_hex_prefix("0x");
    o.set_hex_suffix("");
    o.set_uppercase_hex(false);
    o.set_branch_leading_zeros(false);
    o.set_rip_relative_addresses(false);
    o.set_space_after_operand_separator(true);
    o.set_first_operand_char_index(7);
    o.set_show_branch_size(false);
    formatter
}

/// What the measurement says about each instruction of the function `nid`: its uses, the accesses
/// of its layouts, and the instructions that wrote its return value.
fn marks(record: &model::Function, measured: &Value, nid: &str) -> BTreeMap<u64, BTreeSet<Mark>> {
    let mut marks: BTreeMap<u64, BTreeSet<Mark>> = BTreeMap::new();
    for s in record.uses.iter().flat_map(|u| &u.sites) {
        if let (Some(at), Some(register), Some(how)) = (at(&s.at), &s.register, &s.how) {
            marks.entry(at).or_default().insert(Mark::Use {
                register: register.to_string(),
                how: how.to_string(),
            });
        }
    }
    // The layouts carry the same accesses, for a file measured before `uses` existed.
    for (_, layout) in measured["structures"].as_object().into_iter().flatten() {
        let Some(from) = model::read::<Argument>(&layout["from"]).filter(|f| f.function_nid == nid)
        else {
            continue;
        };
        let Some(register) = from.arg.and_then(|a| INT_REGS.get(a as usize)) else {
            continue;
        };
        let layout = model::read::<Structure>(layout).unwrap_or_default();
        for a in &layout.accesses {
            if let Some(at) = at(&a.at) {
                let how = if a.access == "write" {
                    "written through"
                } else {
                    "read through"
                };
                marks.entry(at).or_default().insert(Mark::Use {
                    register: register.to_string(),
                    how: how.to_string(),
                });
            }
        }
    }
    for r in record.returns.iter().flatten() {
        if r.by == "instruction" {
            if let Some(at) = at(&r.at) {
                marks.entry(at).or_default().insert(Mark::ReturnWritten);
            }
        }
    }
    marks
}

/// The listing's first lines: the function's name, and its argument registers under their names;
/// with how many argument positions are shown.
fn heading(
    image: &Image,
    naming: &Naming,
    nid: &str,
    address: u64,
    record: &model::Function,
) -> (Vec<Line>, usize) {
    let mut out = Vec::new();
    let own = image
        .exports()
        .get(&address)
        .and_then(|nids| nids.iter().find_map(|n| naming.name(n)))
        .or_else(|| naming.labels.get(&address).cloned())
        .unwrap_or_else(|| naming.function(nid));
    out.push(Line::plain(
        None,
        vec![span(SpanKind::Label, format!("{own}:"))],
    ));
    let positions = positions(record, naming);
    if positions > 0 {
        let regs: Vec<String> = (0..positions)
            .map(|p| format!("{} = {}", INT_REGS[p], naming.arg(p)))
            .collect();
        out.push(Line::note("; ", regs.join(" · ")));
    }
    (out, positions)
}

/// A syscall's note: its number, FreeBSD's name for it and its mark, and `how` it was read.
fn syscall_note(naming: &Naming, nr: u64, how: &str) -> Vec<Span> {
    let mut spans = vec![span(SpanKind::Immediate, nr.to_string())];
    let (name, mark) = naming.syscall(nr);
    match name {
        Some(name) => {
            spans.push(span(SpanKind::Comment, " "));
            spans.push(span(SpanKind::Name, name));
        }
        None if naming.syscalls.is_empty() => {
            spans.push(span(SpanKind::Comment, " (no syscall table given)"));
        }
        None => {}
    }
    if let Some(mark) = mark {
        spans.push(span(SpanKind::Comment, format!(" {mark}")));
    }
    if !how.is_empty() {
        spans.push(span(SpanKind::Comment, how));
    }
    spans
}

/// An instruction's line as it is made: its spans, and where its notes start and what each says
/// (ATL-59.16), each set off by `  ; `.
struct Noted {
    spans: Vec<Span>,
    note_at: Option<usize>,
    notes: Vec<String>,
}

impl Noted {
    fn note(&mut self, parts: Vec<Span>) {
        self.note_at.get_or_insert(self.spans.len());
        self.spans.push(span(SpanKind::Comment, "  ; "));
        self.notes
            .push(parts.iter().map(|s| s.text.as_str()).collect::<String>());
        self.spans.extend(parts);
    }
}

/// The errno template's parts at the instruction `index`, its failure path starting at
/// `failure_at`.
fn errno_parts(errno_function: u64, index: usize, failure_at: Option<usize>) -> Vec<String> {
    let mut out = Vec::new();
    if index == 2 {
        out.push("errno template: every argument passed on untouched".into());
    }
    if let Some(f) = failure_at {
        let part = match index.checked_sub(f) {
            Some(0) => Some(format!(
                "errno template: {errno_function:#x} returns &errno"
            )),
            Some(1) => Some("errno template: ecx = errno".into()),
            Some(2) => Some("errno template: 0x80020000 | errno".into()),
            Some(4) => Some("errno template: errno 0 returns 0".into()),
            _ => None,
        };
        out.extend(part);
    }
    out
}

/// Where a direct call or jump to `t` leads, by the image alone: an export, an import through
/// its PLT entry, a function start `.eh_frame` lists that the image does not export, else a bare
/// address. The one classification a call of the listing and an address typed (ATL-103) share.
pub fn target(image: &Image, t: u64) -> Jump {
    match (image.exports().get(&t), image.plt().get(&t)) {
        (Some(nids), _) => Jump::Export {
            address: t,
            nids: nids.clone(),
        },
        (None, Some((nid, library))) => Jump::Import {
            nid: nid.clone(),
            library: library.clone(),
        },
        (None, None) => match image.unexported(t) {
            Some((end, callers)) => Jump::Function {
                address: t,
                end,
                callers,
            },
            None => Jump::Address(t),
        },
    }
}

/// Where `insn` leads, if anywhere: a local label, an export, an import, an unexported function
/// (said in a `comment`) or a bare address.
pub(crate) fn jump(
    image: &Image,
    insn: &Instruction,
    locals: &BTreeSet<u64>,
    comment: &mut dyn FnMut(String),
) -> Option<Jump> {
    match direct_target(insn) {
        Some(t) if locals.contains(&t) => Some(Jump::Local(t)),
        Some(t) => {
            let to = target(image, t);
            if let Jump::Function { callers, .. } = &to {
                comment(format!(
                    "not exported · {callers} site(s) of the image call it"
                ));
            }
            Some(to)
        }
        None if insn.is_ip_rel_memory_operand() => image
            .got()
            .get(&insn.ip_rel_memory_address())
            .map(|(nid, library)| Jump::Import {
                nid: nid.clone(),
                library: library.clone(),
            }),
        None => None,
    }
}

/// How many argument positions a listing shows: the most of the measured floor, the callers'
/// ceiling and the arguments named, at most the six registers.
fn positions(record: &model::Function, naming: &Naming) -> usize {
    let arity = record.arity.as_ref();
    [
        arity.and_then(|a| a.floor.as_ref()).map(|f| f.value),
        arity.and_then(|a| a.ceiling.as_ref()).map(|c| c.value),
        Some(naming.args.len() as u64),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(0)
    .min(INT_REGS.len() as u64) as usize
}

/// What an edge reaches, named: a syscall by FreeBSD's name, an import, a function of the image.
fn callee_name(e: &model::Edge, naming: &Naming) -> String {
    match e.to.as_deref() {
        Some("syscall") => {
            let nr = e.nr.unwrap_or(0);
            naming
                .syscall(nr)
                .0
                .unwrap_or_else(|| format!("syscall {nr}"))
        }
        Some("import") => naming.function(e.nid.as_deref().unwrap_or("?")),
        _ => e
            .nids
            .as_ref()
            .and_then(|n| n.first())
            .map(|n| naming.function(n))
            .or_else(|| at(&e.target).and_then(|t| naming.labels.get(&t).cloned()))
            .unwrap_or_else(|| e.target.as_deref().unwrap_or("an address").to_string()),
    }
}

/// ATL-59.15: an argument register the function hands on untouched, above the arguments a person
/// settled: its position, where and to what it went (the callee's name, its argument).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passed {
    pub position: usize,
    pub settled: usize,
    pub at: u64,
    pub callee: String,
    pub callee_position: u64,
}

/// The argument registers of the function `nid` of `measured` that are passed along and no argument
/// (ATL-59.15), above `settled`, the count a person settled, up to the positions its listing shows
/// (the measured floor, the callers' ceiling): each one the run saw reach a call or a syscall
/// unmoved (`flows`, ps4-abi ABI-53), with no use of its own (`uses`, ABI-46: read, written
/// through, read as an operand, moved) and below no floor a choice is held to
/// ([`floor_of`](atlas_choices::names::floor_of)); where it reaches more than one, the first in the
/// function's own code. Measured facts on the path the run took; never a guess at another.
pub fn passed_along(
    image: &Image,
    measured: &Value,
    nid: &str,
    naming: &Naming,
    settled: usize,
) -> Vec<Passed> {
    let record = measured["functions"][nid].function();
    // The function's own instructions: where it hands a register on comes first, before where a
    // callee the run followed into does.
    let own_code: BTreeSet<u64> = at(&record.address)
        .and_then(|a| {
            let listed = naming.tables.map(|t| t.listed(a)).unwrap_or_default();
            Decoded::read(image, nid, a, None, None, &listed).ok()
        })
        .map(|code| code.insns.iter().map(Instruction::ip).collect())
        .unwrap_or_default();
    let floor = atlas_choices::names::floor_of(&record, "arity").unwrap_or(0) as usize;
    let own = |register: &str| {
        record.uses.iter().flat_map(|u| &u.sites).any(|s| {
            s.register.as_deref() == Some(register) && s.how.as_deref() != Some("reached a syscall")
        })
    };
    (settled.max(floor)..positions(&record, naming))
        .filter(|p| !own(INT_REGS[*p]))
        .filter_map(|p| {
            let e = record
                .flows
                .iter()
                .flat_map(|f| &f.edges)
                .filter(|e| {
                    e.position == Some(p as u64)
                        && e.moved == Some(false)
                        && e.callee_position == Some(p as u64)
                })
                .min_by_key(|e| (!at(&e.at).is_some_and(|a| own_code.contains(&a)), at(&e.at)))?;
            Some(Passed {
                position: p,
                settled,
                at: at(&e.at)?,
                callee: callee_name(e, naming),
                callee_position: p as u64,
            })
        })
        .collect()
}

/// The line under a call saying where each argument went (ps4-abi ABI-53), if any is shown. An
/// unmoved value is shown only below the arity, `positions`: above it, a register the function
/// never touched reaches every callee.
fn flow_line(edges: &[&model::Edge], naming: &Naming, positions: usize) -> Option<Line> {
    let parts: Vec<String> = edges
        .iter()
        .filter(|e| e.moved == Some(true) || e.position.is_some_and(|p| (p as usize) < positions))
        .map(|e| {
            let from = naming.arg(e.position.unwrap_or(0) as usize);
            let at_ = e.callee_position.unwrap_or(0);
            let callee = callee_name(e, naming);
            let unmoved = if e.moved == Some(true) {
                ""
            } else {
                " (unmoved)"
            };
            format!("{from} → {callee}#{at_}{unmoved}")
        })
        .collect();
    (!parts.is_empty()).then(|| Line::note("          ; ", parts.join(" · ")))
}
