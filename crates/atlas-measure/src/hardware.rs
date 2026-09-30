// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Console runs, turned into `measured/hardware/<lib>.json` (schema `ps4-abi-hw/1`). ABI-23,
//! decision-9; the format is `docs/hardware-schema.md`.
//!
//! A run is two files under `hardware/`: `<run>.klog`, the `sce.*` lines the harness printed, byte for
//! byte, and `<run>.json`, a person's record of how the run happened (harness commit, chain of custody,
//! which tag called which function) and of what cannot be read from the numbers (a void result and its
//! reason, a value that matches something the console logged elsewhere). Every number comes from the
//! log; the record only says what the numbers are of, and every claim in it that can be checked
//! against the log is.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::validate::{is_sdk, Fault};
use atlas_shared::nid;

pub const SCHEMA: &str = "ps4-abi-hw/1";
pub use atlas_shared::runs::{
    manifests, run_calls, run_ids, Layout, Manifest, RunCall, MARK, PROSE, RUN_DIR_SCHEMA, RUN_LOG,
    RUN_RECORD, RUN_SCHEMA,
};

/// What the harness fills the buffer with before the first call and the second. A byte untouched in
/// both runs reads as these.
const FILL_A: u8 = 0xAA;
/// The provenance stamp a run prints before anything else (orbsdk ORB-91): which build wrote the log.
const STAMP: &str = "<118>stamp ";
/// A run's own markers and declarations (`run.begin`, `run.call`, `run.end`; decision-26), which a
/// program built by ps4-abi prints. docs/hardware-schema.md.
pub const RUN_MARK: &str = "<118>run.";

const RUN_KEYS: &[&str] = &[
    "schema",
    "run",
    "log",
    "firmware",
    "title",
    "package",
    "harness",
    "custody",
    "raw_capture",
    "control",
    "targets",
    "void",
    "context",
    "corroboration",
];
/// A directory run's record: a flat one's keys, the calls it made that measure nothing, the
/// guard-catch control that gates its floors (ABI-102), and, where recorded, the host process's SDK
/// and the console model (decision-29 §6; absent means not recorded).
/// `platform` (decision-29 §6): absent means ps4, and a record under `hardware/ps5/` must say ps5.
/// `header` (ABI-126): which header the stamp was read from, `"opening"` or `"closing"`; absent is
/// the opening one. `transport` (ABI-127): `"klog"` or `"server"`; absent is the console's log.
const RUN_DIR_KEYS: &[&str] = &[
    "calls",
    "guard",
    "sdk",
    "console",
    "platform",
    "header",
    "transport",
];
const CALL_KEYS: &[&str] = &["function", "library", "module"];
const TARGET_KEYS: &[&str] = &[
    "function", "library", "module", "arg", "method", "call", "task", "input", "steps",
];
const CORROBORATION_KEYS: &[&str] = &["tag", "offset", "bytes", "reads_as", "matches", "source"];

const SIZE_METHOD: &str = "console, two fills: the buffer filled with 0xAA and the call made, then \
    filled with 0x55 and the call made again; the extent is one past the last byte either call \
    changed. A deterministic value cannot equal both fills, so a byte unchanged in both was not written";
const SIZE_ASSUMES: &str = "the object begins at the pointer the function was given, and the call \
    writes every field of what it fills. A trailing field the call had no value for would not be \
    written and would leave the extent short, so this is exact for the call as made and a lower bound \
    on the type";
const FLOOR_METHOD: &str = "console, page-boundary search: the structure placed so that only its \
    first N bytes are readable, a PROT_NONE page after them, every call inside a SIGSEGV handler; the \
    floor is the smallest N at which the call returned instead of faulting";
/// A ps4-abi run's search made by the runtime's guarded probe (ABI-87), which its first line names.
const GUARD_FLOOR_METHOD: &str = "console, page-boundary search by the ps4-abi runtime's guarded \
    probe (ps4abi_guard_probe): the structure placed so that only its first N bytes are readable, at \
    the end of a page mapped by raw mmap (477) whose next page raw mprotect (74) made PROT_NONE; a \
    SIGSEGV and SIGBUS handler installed through libkernel's sigaction export; a fault there caught \
    by the handler, which restores a context saved before the call (ps4abi_setjmp/ps4abi_longjmp, \
    no sigreturn), after which the probe unblocks both signals through libkernel's sigprocmask \
    export; the floor is the smallest N at which the call returned instead of faulting";
/// A ps4-abi run's search whose probe the experiment supplied: the runtime cannot say what it did.
const OWN_FLOOR_METHOD: &str = "console, page-boundary search by the ps4-abi runtime with a probe \
    the experiment supplied: how the readable prefix, the unreadable page and the catch were made is \
    the experiment's source (the run's harness.source), not the runtime's; the floor is the smallest \
    N at which the call returned instead of faulting";
/// What a ps4-abi search's first line names as its probe (ps4abi.h's PS4ABI_PROBE_GUARD and
/// PS4ABI_PROBE_OWN), and the method each stands for.
const PROBES: &[(&str, &str)] = &[
    ("ps4abi_guard_probe", GUARD_FLOOR_METHOD),
    ("supplied by the experiment", OWN_FLOOR_METHOD),
];
const FLOOR_ASSUMES: &str = "the call reads a prefix of the structure on the path its values select. \
    A different value set may take a path that reads further, so this is a floor on the read extent \
    and never the structure's size";
/// A stepped run (ABI-55): docs/hardware-schema.md, "Stepped runs".
const STEP_METHOD: &str = "console, stepped: each step of the experiment's table prompted in the \
    console's log, then waited for; at the end of the wait the buffer filled with 0xAA and the call \
    made once, and the whole buffer dumped. Each step's bytes are compared with the first step's, a \
    control, and the bytes a later control step changed with nothing done are listed apart. \
    waited_ms is the payload's own clock (sceKernelGetProcessTime) from the prompt to the read, \
    divided by 1000; received_ms is the same span as the host received the lines, which the \
    console's log delivers in batches, so it may be 0 or far off";
const STEP_ASSUMES: &str =
    "the person did what each prompt asked, during its wait, and held it until \
    the read; nothing else changed between steps except what the control steps show changing by \
    themselves. A byte that changed is a byte: which field it belongs to, what it means and what \
    type it has is a person's reading, which cites this run. That sceKernelGetProcessTime counts \
    microseconds is not measured: a waited_ms close to each stated wait_ms supports it and \
    sceKernelUsleep's unit together";
const STEP_FIELDS: &str = "no field is named here: a changed byte says where the call's output \
    followed the step, and the name a person gives it lives in names/ and cites the run";

// --- the log -----------------------------------------------------------------------------------------

/// One `sce.*` line, parsed. `Text` is a line whose data this tool does not read as a number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Extent {
        rc: [i64; 2],
        first: u64,
        end: u64,
        /// The buffer's size, which the line carries since ABI-102. `None` on an older line.
        buffer: Option<u64>,
        holes: u64,
        hole_bytes: u64,
        only_aa: u64,
        only_55: u64,
    },
    Nothing {
        rc: [i64; 2],
    },
    Dump {
        offset: u64,
        bytes: Vec<u8>,
    },
    Unstable(String),
    Probe {
        fill: u8,
        n: u64,
        faulted: bool,
        rc: u32,
    },
    Floor {
        fill: u8,
        bytes: u64,
        faults_at: u64,
        returns_at: u64,
        /// What the control at the maximum answered after the search, when the line says.
        post_rc: Option<u32>,
    },
    NoFault {
        fill: u8,
    },
    /// The harness judged a fill's search void itself, and says why.
    VoidFill {
        fill: u8,
        why: String,
    },
    /// The probe a ps4-abi search ran with, the first line of each fill (ABI-93), and the input
    /// `[from, to)` the runtime set before arming the guard, when it set one (ABI-102).
    ProbeUsed {
        fill: u8,
        probe: String,
        input: Option<(u64, u64)>,
    },
    /// A stepped run's prompt, printed before the step's wait (ABI-55): the table's step as the
    /// runtime compiled it in.
    Step {
        id: String,
        kind: String,
        wait_ms: u64,
        text: String,
    },
    /// What the call gave at the end of the step's wait; the whole buffer's dump follows.
    StepRead {
        id: String,
        rc: u32,
        bytes: u64,
        /// The payload's clock at the prompt and at the read, where the runtime had one.
        clock: Option<(u64, u64)>,
    },
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// 1-based, in the klog file.
    pub number: usize,
    pub tag: String,
    pub entry: Entry,
}

/// Match `text` against `pattern`, where each `{}` captures up to the next literal part (or the
/// end). The literal parts must match exactly.
pub(crate) fn scan<'t>(text: &'t str, pattern: &str) -> Option<Vec<&'t str>> {
    let parts: Vec<&str> = pattern.split("{}").collect();
    let mut rest = text.strip_prefix(parts[0])?;
    let mut out = Vec::new();
    for (i, lit) in parts.iter().enumerate().skip(1) {
        if lit.is_empty() {
            if i != parts.len() - 1 {
                return None;
            }
            out.push(rest);
            rest = "";
        } else {
            let at = rest.find(lit)?;
            out.push(&rest[..at]);
            rest = &rest[at + lit.len()..];
        }
    }
    rest.is_empty().then_some(out)
}

fn num(s: &str) -> Option<u64> {
    s.trim().parse().ok()
}

fn signed(s: &str) -> Option<i64> {
    s.trim().parse().ok()
}

fn hex32(s: &str) -> Option<u32> {
    let s = s.trim();
    (s.len() == 8).then(|| u32::from_str_radix(s, 16).ok())?
}

fn hex8(s: &str) -> Option<u8> {
    let s = s.trim();
    (s.len() == 2).then(|| u8::from_str_radix(s, 16).ok())?
}

/// A console model as a person states it in the settings file (decision-29 §6), e.g. `ps4-pro` or
/// `ps4`: lower-case letters and digits in words joined by `-`. Nothing is read from it.
pub fn is_console(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// The host process's SDK a run's stamp printed (`sdk 0x<hex>, rc <rc>`, decision-29 §5), when it
/// printed one and the call succeeded: `Ok(None)` for a run without the line, or whose call failed,
/// which records no SDK. More than one such line, or a value that is not a 32-bit word, is refused.
pub fn stamped_sdk(lines: &[Line]) -> Result<Option<String>, String> {
    let mut found: Option<(usize, Option<String>)> = None;
    for line in lines.iter().filter(|l| l.tag == "stamp") {
        let Entry::Text(text) = &line.entry else {
            continue;
        };
        let Some(v) = scan(text, "sdk 0x{}, rc {}") else {
            continue;
        };
        if let Some((first, _)) = found {
            return Err(format!(
                "line {}: a second sdk stamp, after the one at line {first}",
                line.number
            ));
        }
        let (hex, rc) = (v[0].trim(), v[1].trim());
        let value = format!("0x{hex}");
        if !is_sdk(&value) {
            return Err(format!(
                "line {}: the stamp's sdk 0x{hex} is not a 32-bit word of eight lower-case hex digits",
                line.number
            ));
        }
        let rc = signed(rc).ok_or_else(|| {
            format!(
                "line {}: the sdk stamp's rc {rc:?} is not a number",
                line.number
            )
        })?;
        found = Some((line.number, (rc == 0).then_some(value)));
    }
    Ok(found.and_then(|(_, v)| v))
}

/// What a run's stamp said of `sceKernelIsNeoMode` (ABI-114 AC5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neo {
    /// Its raw answer, the whole of rax.
    Answer(u64),
    /// It did not resolve.
    Unresolved,
}

impl Neo {
    /// The console model the answer names (owner, 2026-09-27: "neo" is trusted as PS4 Pro):
    /// nonzero is `ps4-pro`; zero is `ps4`; unresolved is `ps4`, since ps4libdoc lists the export
    /// only from 3.55 and no Pro ran a firmware without it.
    pub fn console(self) -> &'static str {
        match self {
            Neo::Answer(0) | Neo::Unresolved => "ps4",
            Neo::Answer(_) => "ps4-pro",
        }
    }

    /// As `measured/hardware` keeps it in a run's `stamp.neo`.
    pub fn shown(self) -> String {
        match self {
            Neo::Answer(v) => format!("0x{v:08x}"),
            Neo::Unresolved => "unresolved".into(),
        }
    }
}

/// The stamp's `neo 0x<hex>` or `neo unresolved` line, where the run printed one: `Ok(None)` for a
/// run from before it (ABI-114 AC5). More than one, or an answer that is not a hex word, is refused.
pub fn stamped_neo(lines: &[Line]) -> Result<Option<Neo>, String> {
    let mut found: Option<(usize, Neo)> = None;
    for line in lines.iter().filter(|l| l.tag == "stamp") {
        let Entry::Text(text) = &line.entry else {
            continue;
        };
        let neo = if text == "neo unresolved" {
            Neo::Unresolved
        } else if let Some(v) = scan(text, "neo 0x{}") {
            let hex = v[0].trim();
            let ok = (8..=16).contains(&hex.len())
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            match u64::from_str_radix(hex, 16) {
                Ok(v) if ok => Neo::Answer(v),
                _ => {
                    return Err(format!(
                        "line {}: the stamp's neo 0x{hex} is not a word of 8 to 16 lower-case hex \
                         digits",
                        line.number
                    ))
                }
            }
        } else {
            continue;
        };
        if let Some((first, _)) = found {
            return Err(format!(
                "line {}: a second neo stamp, after the one at line {first}",
                line.number
            ));
        }
        found = Some((line.number, neo));
    }
    Ok(found.map(|(_, n)| n))
}

/// Which of a run's two headers its record's stamp is read from (ABI-126): the stamp lines after
/// `run.begin`, or the same lines again after `run.close`, just before `run.end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Header {
    Opening,
    Closing,
}

impl Header {
    /// As a directory run's record keeps it in `header`. Absent means opening: every run before
    /// ABI-126 had only that one.
    pub fn as_str(self) -> &'static str {
        match self {
            Header::Opening => "opening",
            Header::Closing => "closing",
        }
    }
}

/// A run's lines with the stamps of one header only (ABI-126), and which. Since ABI-126 the runtime
/// prints its stamp lines twice, after `run.begin` and after `run.close`; every line from
/// `run.close` to `run.end` is one of them. With its `run.begin` the run's header is the opening
/// one, and the closing one must be the same lines. Without it the console's log lost the run's
/// first lines, the header is the closing one, and any opening stamp line that did arrive must be
/// one of its lines. A run with no `run.close` is returned whole, its header the opening one.
pub fn one_header(lines: &[Line]) -> Result<(Vec<Line>, Header), String> {
    let Some(close) = lines.iter().position(|l| l.tag == "run.close") else {
        return Ok((lines.to_vec(), Header::Opening));
    };
    let at = lines[close].number;
    if let Some(l) = lines[close + 1..].iter().find(|l| l.tag == "run.close") {
        return Err(format!(
            "line {}: a second run.close, after the one at line {at}",
            l.number
        ));
    }
    let after = &lines[close + 1..];
    let span = after
        .iter()
        .position(|l| l.tag == "run.end")
        .unwrap_or(after.len());
    if let Some(l) = after[..span].iter().find(|l| l.tag != "stamp") {
        return Err(format!(
            "line {}: a {} line inside the closing header that begins at line {at}",
            l.number, l.tag
        ));
    }
    let closing: Vec<&Entry> = after[..span].iter().map(|l| &l.entry).collect();
    if closing.is_empty() {
        return Err(format!("line {at}: a run.close with no stamp after it"));
    }
    let opening: Vec<&Line> = lines[..close].iter().filter(|l| l.tag == "stamp").collect();
    let begun = lines[..close].iter().any(|l| l.tag == "run.begin");
    let closing_numbers: BTreeSet<usize> = after[..span].iter().map(|l| l.number).collect();
    if begun {
        if opening.iter().map(|l| &l.entry).collect::<Vec<_>>() != closing {
            return Err(format!(
                "the closing header at line {at} is not the opening header's stamp lines"
            ));
        }
        let kept = lines
            .iter()
            .filter(|l| !closing_numbers.contains(&l.number))
            .cloned()
            .collect();
        return Ok((kept, Header::Opening));
    }
    if let Some(l) = opening.iter().find(|l| !closing.contains(&&l.entry)) {
        return Err(format!(
            "line {}: a stamp line before the closing header at line {at} that it does not carry",
            l.number
        ));
    }
    let lost: BTreeSet<usize> = opening.iter().map(|l| l.number).collect();
    let kept = lines
        .iter()
        .filter(|l| !lost.contains(&l.number))
        .cloned()
        .collect();
    Ok((kept, Header::Closing))
}

/// A run record's `sdk` against its stamp (decision-29 §5): both absent, or both the same value.
/// And its `console` against the stamp's `neo` line where it has one (ABI-114 AC5): the model that
/// answer names, which the record must carry. Without the line, `console` is the person's word.
fn sdk_agrees(doc: &Value, lines: &[Line]) -> Result<(), String> {
    if let Some(neo) = stamped_neo(lines)? {
        let derived = neo.console();
        if doc["console"].as_str() != Some(derived) {
            return Err(format!(
                "the stamp's sceKernelIsNeoMode answer {} names console {derived}, and the record \
                 says {}",
                neo.shown(),
                doc.get("console")
                    .map_or("nothing".into(), Value::to_string)
            ));
        }
    }
    let stamped = stamped_sdk(lines)?;
    let recorded = match doc.get("sdk") {
        None => None,
        Some(Value::String(s)) if is_sdk(s) => Some(s.clone()),
        Some(other) => {
            return Err(format!(
                "sdk {other} is not 0x and eight lower-case hex digits"
            ))
        }
    };
    if stamped != recorded {
        return Err(format!(
            "the record says sdk {} and the stamp says {}",
            recorded.as_deref().unwrap_or("nothing"),
            stamped.as_deref().unwrap_or("nothing")
        ));
    }
    match doc.get("console") {
        None => Ok(()),
        Some(Value::String(c)) if is_console(c) => Ok(()),
        Some(other) => Err(format!(
            "console {other} is not a model as a person names it, e.g. \"ps4-pro\""
        )),
    }
}

fn entry(data: &str) -> Result<Entry, String> {
    let bad = |what: &str| format!("{what} does not parse: {data:?}");
    // Since ABI-102 the line carries the buffer's size; the shape before it does not.
    let sized = scan(
        data,
        "rc {}/{}, wrote [{}, {}) = {} bytes of a {}-byte buffer; {} hole(s) totalling {} bytes; {} \
         byte(s) in the 0xAA run only, {} in the 0x55 run only",
    );
    let before_abi102 = || {
        scan(
            data,
            "rc {}/{}, wrote [{}, {}) = {} bytes; {} hole(s) totalling {} bytes; {} byte(s) in the \
             0xAA run only, {} in the 0x55 run only",
        )
    };
    let extent = match sized {
        Some(mut v) => {
            let buffer = v.remove(5);
            Some((v, Some(buffer)))
        }
        None => before_abi102().map(|v| (v, None)),
    };
    if let Some((v, buffer)) = extent {
        let n = |i: usize| num(v[i]).ok_or_else(|| bad("an extent line"));
        let (first, end) = (n(2)?, n(3)?);
        if end < first || n(4)? != end - first {
            return Err(bad("an extent whose length is not its end minus its start"));
        }
        let buffer = match buffer {
            None => None,
            Some(b) => Some(num(b).ok_or_else(|| bad("a buffer's size"))?),
        };
        return Ok(Entry::Extent {
            rc: [
                signed(v[0]).ok_or_else(|| bad("rc"))?,
                signed(v[1]).ok_or_else(|| bad("rc"))?,
            ],
            first,
            end,
            buffer,
            holes: n(5)?,
            hole_bytes: n(6)?,
            only_aa: n(7)?,
            only_55: n(8)?,
        });
    }
    if let Some(v) = scan(data, "rc {}/{}, NOTHING written in {} bytes") {
        return Ok(Entry::Nothing {
            rc: [
                signed(v[0]).ok_or_else(|| bad("rc"))?,
                signed(v[1]).ok_or_else(|| bad("rc"))?,
            ],
        });
    }
    if let Some(v) = scan(
        data,
        "fill 0x{}: READ EXTENT FLOOR {} bytes (faults at {}, returns at {}){}",
    ) {
        // Since orbsdk 5e9cebc the line also says what the control answered after the search.
        let post_rc = match v[4] {
            "" => None,
            rest => Some(
                scan(rest, ", and the post-control still answers 0x{}")
                    .and_then(|p| hex32(p[0]))
                    .ok_or_else(|| bad("a floor's post-control"))?,
            ),
        };
        return Ok(Entry::Floor {
            fill: hex8(v[0]).ok_or_else(|| bad("a fill"))?,
            bytes: num(v[1]).ok_or_else(|| bad("a floor"))?,
            faults_at: num(v[2]).ok_or_else(|| bad("a floor"))?,
            returns_at: num(v[3]).ok_or_else(|| bad("a floor"))?,
            post_rc,
        });
    }
    if let Some(v) = scan(data, "fill 0x{}: probe {}") {
        let (probe, input) = match scan(v[1], "{}, input [{}, {})") {
            Some(i) => {
                let (from, to) = (
                    num(i[1]).ok_or_else(|| bad("an input"))?,
                    num(i[2]).ok_or_else(|| bad("an input"))?,
                );
                if to <= from {
                    return Err(bad("an input that is empty"));
                }
                (i[0], Some((from, to)))
            }
            None => (v[1], None),
        };
        return Ok(Entry::ProbeUsed {
            fill: hex8(v[0]).ok_or_else(|| bad("a fill"))?,
            probe: probe.to_string(),
            input,
        });
    }
    if let Some(v) = scan(data, "fill 0x{}: ⚠ VOID — {}") {
        return Ok(Entry::VoidFill {
            fill: hex8(v[0]).ok_or_else(|| bad("a fill"))?,
            why: v[1].to_string(),
        });
    }
    if let Some(v) = scan(data, "fill 0x{}: no fault {} 1 readable byte{}") {
        return Ok(Entry::NoFault {
            fill: hex8(v[0]).ok_or_else(|| bad("a fill"))?,
        });
    }
    if let Some(v) = scan(data, "fill 0x{} N={}: {} rc 0x{}") {
        let faulted = match v[2] {
            "FAULTED" => true,
            "returned" => false,
            _ => return Err(bad("a probe")),
        };
        // The control's line ends " at " when it faulted, with nothing after it.
        return Ok(Entry::Probe {
            fill: hex8(v[0]).ok_or_else(|| bad("a fill"))?,
            n: num(v[1]).ok_or_else(|| bad("a probe"))?,
            faulted,
            rc: hex32(v[3].trim_end_matches(" at")).ok_or_else(|| bad("a probe's rc"))?,
        });
    }
    if let Some(v) = scan(data, "unstable at:{}") {
        return Ok(Entry::Unstable(v[0].trim().to_string()));
    }
    // ABI-55: ps4abi.h's PS4ABI_STEP_PROMPT and PS4ABI_STEP_READ.
    if let Some(v) = scan(data, "step {} {}, wait {} ms: {}") {
        if !v[0].contains(' ') && !v[1].contains(' ') {
            return Ok(Entry::Step {
                id: v[0].to_string(),
                kind: v[1].to_string(),
                wait_ms: num(v[2]).ok_or_else(|| bad("a step's wait"))?,
                text: v[3].to_string(),
            });
        }
    }
    if let Some(v) = scan(data, "step {} rc 0x{}, {} bytes{}") {
        if !v[0].contains(' ') {
            // Since the runtime has ps4abi_clock the line carries the payload's clock.
            let clock = match v[3] {
                "" => None,
                rest => {
                    let c = scan(rest, ", clock {} to {}").ok_or_else(|| bad("a step's clock"))?;
                    let (a, b) = (
                        num(c[0]).ok_or_else(|| bad("a clock"))?,
                        num(c[1]).ok_or_else(|| bad("a clock"))?,
                    );
                    if b < a {
                        return Err(bad("a clock that runs backwards"));
                    }
                    Some((a, b))
                }
            };
            return Ok(Entry::StepRead {
                id: v[0].to_string(),
                rc: hex32(v[1]).ok_or_else(|| bad("a step's rc"))?,
                bytes: num(v[2]).ok_or_else(|| bad("a step's size"))?,
                clock,
            });
        }
    }
    if let Some((offset, rest)) = data.split_once(": ") {
        if offset.len() == 4 && offset.bytes().all(|b| b.is_ascii_hexdigit()) {
            let bytes = rest
                .split_whitespace()
                .map(hex8)
                .collect::<Option<Vec<u8>>>()
                .ok_or_else(|| bad("a dump line"))?;
            return Ok(Entry::Dump {
                offset: u64::from_str_radix(offset, 16).map_err(|_| bad("a dump offset"))?,
                bytes,
            });
        }
    }
    Ok(Entry::Text(data.to_string()))
}

/// Every line of a klog. ⚠ A line that is not the harness's own is an error, not skipped: the file is
/// kept as the harness's output and nothing else, and a stray line means it is not.
pub fn parse(text: &str) -> Result<Vec<Line>, String> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let number = i + 1;
        let (stamp, rest) = raw
            .split_once(' ')
            .ok_or_else(|| format!("line {number}: no timestamp"))?;
        if stamp.len() != 12
            || !stamp
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b':' || b == b'.')
        {
            return Err(format!("line {number}: {stamp:?} is not a klog timestamp"));
        }
        let body = match (rest.strip_prefix(MARK), rest.strip_prefix(STAMP)) {
            (Some(body), _) => body.to_string(),
            (None, Some(body)) => format!("stamp {body}"),
            // A run's marker keeps its `run.` in the tag, so it cannot be taken for a harness tag.
            _ => match rest.strip_prefix("<118>").filter(|b| b.starts_with("run.")) {
                Some(body) => body.to_string(),
                None => return Err(format!("line {number}: not a {MARK} line")),
            },
        };
        let (tag, data) = body
            .split_once(' ')
            .ok_or_else(|| format!("line {number}: a tag with nothing after it"))?;
        let data = data.split(PROSE).next().unwrap_or("").trim();
        out.push(Line {
            number,
            tag: tag.to_string(),
            entry: entry(data).map_err(|e| format!("line {number}: {e}"))?,
        });
    }
    Ok(out)
}

// --- the console's user id, masked in the cut (ps4-abi ABI-167, docs/klog-cut.md) ----------------

/// What a user id the harness printed is written as in a cut klog.
pub const USER_TOKEN: &str = "<user>";

/// The call whose buffer is a list of int32 login user ids, -1 where no user is logged in.
pub const LOGIN_USER_LIST: &str = "sceUserServiceGetLoginUserIdList";

/// The tags of a run's record whose target is [`LOGIN_USER_LIST`]: the dumps the second rule of
/// [`mask_user_ids`] reads as user ids.
pub fn user_id_tags(record: &Value) -> BTreeSet<String> {
    record["targets"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, t)| t["function"] == LOGIN_USER_LIST)
        .map(|(tag, _)| tag.clone())
        .collect()
}

/// `klog` with every user id the harness printed replaced by [`USER_TOKEN`], by two rules and
/// nothing else (docs/klog-cut.md):
///
/// 1. the decimal number right after the words `user id ` (scePadInit's line). A negative number
///    (-1, no user) is not one, and neither is any other number on the line (a handle, an rc).
/// 2. in a dump row (`<4 hex digits>: <bytes>`) of a tag in `list_tags`, each int32 at an offset
///    that is a multiple of 4, inside the extent the tag's last `wrote [first, end)` line states (the
///    whole row where none was stated), and neither `ff ff ff ff` (-1) nor a fill (`aa aa aa aa`,
///    `55 55 55 55`): the four bytes are replaced by the token.
///
/// Every other byte of the klog is kept, so a klog already masked is its own mask.
pub fn mask_user_ids(klog: &str, list_tags: &BTreeSet<String>) -> String {
    let mut out = String::with_capacity(klog.len());
    let mut extents: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for line in klog.split_inclusive('\n') {
        let mut line = mask_decimal(line);
        if let Some((tag, data)) = line
            .split_once(MARK)
            .and_then(|(_, body)| body.split_once(' '))
            .map(|(t, d)| (t.to_string(), d.to_string()))
        {
            if let Some(extent) = stated_extent(&data) {
                extents.insert(tag.clone(), extent);
            } else if list_tags.contains(&tag) {
                let head = line.len() - data.len();
                if let Some(masked) = mask_row(&data, extents.get(&tag).copied()) {
                    line = format!("{}{masked}", &line[..head]);
                }
            }
        }
        out.push_str(&line);
    }
    out
}

/// Rule 1 of [`mask_user_ids`] over one line.
fn mask_decimal(line: &str) -> String {
    const WORDS: &str = "user id ";
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(WORDS) {
        let after = &rest[i + WORDS.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        out.push_str(&rest[..i + WORDS.len()]);
        if digits > 0 {
            out.push_str(USER_TOKEN);
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

/// The `[first, end)` of a `wrote [first, end)` line.
fn stated_extent(data: &str) -> Option<(u64, u64)> {
    let (_, rest) = data.split_once("wrote [")?;
    let (range, _) = rest.split_once(')')?;
    let (a, b) = range.split_once(", ")?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// Rule 2 of [`mask_user_ids`] over one line's data, or `None` when it is not a dump row.
fn mask_row(data: &str, extent: Option<(u64, u64)>) -> Option<String> {
    let lead = data.len() - data.trim_start().len();
    let (offset, rest) = data[lead..].split_once(": ")?;
    if offset.len() != 4 || !offset.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let base = u64::from_str_radix(offset, 16).ok()?;
    // Each byte of the row: where it is in `data`, its offset in the buffer, and its value. A group
    // already masked stands for four bytes.
    let mut bytes: Vec<(usize, u64, u8)> = Vec::new();
    let (mut at, mut index) = (lead + offset.len() + 2, base);
    for word in rest.trim_end_matches(['\n', '\r']).split(' ') {
        if word.len() == 2 {
            bytes.push((at, index, hex8(word)?));
            index += 1;
        } else if word == USER_TOKEN {
            index += 4;
        } else if !word.is_empty() {
            return None;
        }
        at += word.len() + 1;
    }
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let group = &bytes[i..i + 4];
        let (from, first) = (group[0].0, group[0].1);
        let whole = first % 4 == 0 && group[3].1 == first + 3;
        if !whole {
            i += 1;
            continue;
        }
        let values = [group[0].2, group[1].2, group[2].2, group[3].2];
        let inside = extent.is_none_or(|(a, b)| first >= a && first + 4 <= b);
        let empty = [[0xff; 4], [FILL_A; 4], [0x55; 4]].contains(&values);
        if inside && !empty {
            out.push_str(&data[copied..from]);
            out.push_str(USER_TOKEN);
            copied = group[3].0 + 2;
        }
        i += 4;
    }
    out.push_str(&data[copied..]);
    Some(out)
}

/// A run's klog as the cut makes it from a raw capture: [`extract`], then [`mask_user_ids`] with the
/// list tags of the run's record.
pub fn cut(raw: &str, first: usize, last: usize, record: &Value) -> String {
    mask_user_ids(&extract(raw, first, last), &user_id_tags(record))
}

/// The lines `first..=last` (1-based) of a raw capture that carry the harness's mark: what a run's
/// klog is, by definition, and what `--raw` checks it against.
pub fn extract(raw: &str, first: usize, last: usize) -> String {
    let mut out = String::new();
    for line in raw
        .lines()
        .enumerate()
        .filter(|(i, _)| (first..=last).contains(&(i + 1)))
        .map(|(_, l)| l)
        .filter(|l| l.contains(MARK) || l.contains(STAMP) || l.contains(RUN_MARK))
    {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Whether `nonce` is one a build could have drawn (ps4-abi's `run::fresh_nonce`): sixteen
/// lower-case hex digits.
pub fn is_nonce(nonce: &str) -> bool {
    nonce.len() == 16
        && nonce
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Lower-case hex, as the run records write it.
pub fn sha256(bytes: &[u8]) -> String {
    atlas_shared::sha256(bytes)
}

fn hex_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_hex_string(s: &str) -> Option<Vec<u8>> {
    s.split_whitespace().map(hex8).collect()
}

// --- one run ------------------------------------------------------------------------------------------

/// A target's observation in one run, and the key it belongs under.
struct Observed {
    key: String,
    library: String,
    kind: Kind,
    from: Value,
    task: String,
    value: Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Structure,
    Floor,
    Void,
    /// A stepped run's per-step bytes (ABI-55).
    Stepped,
}

struct Run {
    id: String,
    /// The root its facts go to (decision-29 §6): `""` for the reference, `firmware/<fw>` else.
    root: String,
    record: Value,
    observed: Vec<Observed>,
    /// Libraries the run's targets belong to, so a run that yielded nothing is still listed in them.
    libraries: BTreeSet<String>,
}

fn strings<'a>(v: &'a Value, what: &str) -> Result<&'a str, String> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("{what} is a non-empty string"))
}

fn unknown_keys(map: &Map<String, Value>, known: &[&str], at: &str) -> Result<(), String> {
    match map.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!("{at}: no key {k:?} in {RUN_SCHEMA}")),
        None => Ok(()),
    }
}

/// The span of klog lines a tag occupies, for a reader to find it.
fn span(lines: &[&Line]) -> String {
    match (lines.first(), lines.last()) {
        (Some(a), Some(b)) if a.number == b.number => format!("{}", a.number),
        (Some(a), Some(b)) => format!("{}-{}", a.number, b.number),
        _ => String::new(),
    }
}

/// The first fill's bytes as the harness dumped them, which must be contiguous from 0.
fn dumped(lines: &[&Line]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for line in lines {
        if let Entry::Dump { offset, bytes } = &line.entry {
            if *offset != out.len() as u64 {
                return Err(format!(
                    "line {}: a dump row at 0x{offset:x} where 0x{:x} was next",
                    line.number,
                    out.len()
                ));
            }
            out.extend_from_slice(bytes);
        }
    }
    Ok(out)
}

/// One `two_fills` target: its extent, with every claim the line makes checked against its dump.
/// `input`: bytes the harness set itself and left out of the fills, which the dump shows as they were
/// set rather than as 0xAA. `nonce`: a run of a binary that carries its build's nonce (ABI-102),
/// whose runtime prints the buffer's size, so its extent line must carry it.
fn two_fills(
    tag: &str,
    lines: &[&Line],
    input: Option<(u64, u64)>,
    nonce: bool,
) -> Result<Value, String> {
    let at = |what: String| format!("{tag}: {what}");
    let heads: Vec<&&Line> = lines
        .iter()
        .filter(|l| matches!(l.entry, Entry::Extent { .. } | Entry::Nothing { .. }))
        .collect();
    let [head] = heads.as_slice() else {
        return Err(at(format!(
            "{} extent lines where one was expected",
            heads.len()
        )));
    };
    if let Some(l) = lines.iter().find(|l| {
        !matches!(
            l.entry,
            Entry::Extent { .. } | Entry::Nothing { .. } | Entry::Dump { .. } | Entry::Unstable(_)
        )
    }) {
        return Err(at(format!(
            "line {}: not a line a two-fill measurement prints",
            l.number
        )));
    }
    let dump = dumped(lines).map_err(at)?;
    // The runtime dumps the 0xAA run from 0 to the extent's end, rounded up to a row: a dump that
    // stops short of the end is a log with rows missing, and its extent is not checked by its dump.
    if let Some(Entry::Extent { end, .. }) = lines
        .iter()
        .map(|l| &l.entry)
        .find(|e| matches!(e, Entry::Extent { .. }))
    {
        if (dump.len() as u64) < *end {
            return Err(at(format!(
                "the dump holds {} byte(s), short of the extent's end {end}: rows are missing, so \
                 the extent is not held to its dump",
                dump.len()
            )));
        }
    }
    let mut obs = Map::new();
    obs.insert("log_lines".into(), json!(span(lines)));
    let (rc, first, end, buffer, holes, hole_bytes, only_aa, only_55) = match &head.entry {
        Entry::Nothing { rc } => {
            obs.insert("rc".into(), json!(rc));
            obs.insert("written".into(), Value::Null);
            return Ok(Value::Object(obs));
        }
        Entry::Extent {
            rc,
            first,
            end,
            buffer,
            holes,
            hole_bytes,
            only_aa,
            only_55,
        } => (
            rc,
            *first,
            *end,
            *buffer,
            *holes,
            *hole_bytes,
            *only_aa,
            *only_55,
        ),
        _ => unreachable!("filtered above"),
    };
    // ⚠ An extent that reaches the end of its buffer is not a size: a call that wrote further wrote
    // past the buffer, over the payload's own stack, and the extent was cut off where the buffer
    // stopped. Nothing of such a run can be trusted, so it is refused (ABI-102).
    match buffer {
        Some(b) if end >= b => {
            return Err(at(format!(
                "line {}: wrote [{first}, {end}) of a {b}-byte buffer, which reaches its end: the \
                 call may have written past it, over the payload's stack, so the extent is not its \
                 size and nothing after it can be trusted. Measure with a larger buffer",
                head.number
            )))
        }
        None if nonce => {
            return Err(at(format!(
                "line {}: the extent line of a run with a nonce names no buffer size",
                head.number
            )))
        }
        _ => {}
    }
    obs.insert("rc".into(), json!(rc));
    obs.insert("written".into(), json!({"first": first, "end": end}));
    // ⚠ The dump is the 0xAA run only. A byte outside the stated extent was untouched in both runs,
    // so it must read 0xAA there; one that does not means the line and the dump disagree.
    for (i, b) in dump.iter().enumerate() {
        let i = i as u64;
        let set_by_harness = input.is_some_and(|(o, n)| (o..o + n).contains(&i));
        if (i < first || i >= end) && *b != FILL_A && !set_by_harness {
            return Err(at(format!(
                "the dump has 0x{b:02x} at {i}, outside the stated extent [{first}, {end})"
            )));
        }
    }
    // Where the holes are. A hole reads 0xAA in the 0xAA run, so the holes lie among the 0xAA bytes
    // inside the extent; when there are exactly as many of those as hole bytes, in exactly as many
    // runs as holes, they ARE the holes. Otherwise a written byte happened to be 0xAA and the log
    // gives no way to tell which, so only the count is recorded.
    let covered = dump.len() as u64 >= end;
    let mut runs: Vec<(u64, u64)> = Vec::new();
    if covered {
        for i in first..end {
            if dump[i as usize] == FILL_A {
                match runs.last_mut() {
                    Some((s, n)) if *s + *n == i => *n += 1,
                    _ => runs.push((i, 1)),
                }
            }
        }
    }
    let located = covered
        && runs.len() as u64 == holes
        && runs.iter().map(|r| r.1).sum::<u64>() == hole_bytes;
    let at_list = located.then(|| {
        runs.iter()
            .map(|(o, n)| json!({"offset": o, "bytes": n}))
            .collect::<Vec<_>>()
    });
    obs.insert(
        "holes".into(),
        json!({"count": holes, "bytes": hole_bytes, "at": at_list}),
    );
    obs.insert(
        "one_fill_only".into(),
        json!({"0xaa": only_aa, "0x55": only_55}),
    );
    let unstable: Vec<&str> = lines
        .iter()
        .filter_map(|l| match &l.entry {
            Entry::Unstable(s) => Some(s.as_str()),
            _ => None,
        })
        .collect();
    if (only_aa + only_55 > 0) == unstable.is_empty() {
        return Err(at(
            "the extent line's count of bytes written in one fill only and the unstable lines \
             disagree"
                .into(),
        ));
    }
    if !unstable.is_empty() {
        obs.insert("unstable_at".into(), json!(unstable.join(" ")));
    }
    obs.insert(
        "first_fill_dump".into(),
        if dump.is_empty() {
            Value::Null
        } else {
            json!(hex_string(&dump))
        },
    );
    Ok(Value::Object(obs))
}

/// One `read_extent_over_fills` target: per fill, the control, every probe, and the floor, with the
/// floor recomputed from the probes and required to be what the line says. A ps4-abi run's fill names
/// its probe in its first line and a flat run's names none (ABI-93): that line, not the record, is
/// what says which method the floor is of.
///
/// `input`: the `[from, to)` the table says the runtime set before arming the guard (ABI-102). Every
/// fill must name exactly that input on its probe line, and a target without one must name none.
fn read_extent(
    tag: &str,
    lines: &[&Line],
    layout: Layout,
    input: Option<(u64, u64)>,
) -> Result<Value, String> {
    let at = |what: String| format!("{tag}: {what}");
    let mut fills: Vec<(u8, Vec<&Line>)> = Vec::new();
    for line in lines {
        let fill = match &line.entry {
            Entry::Probe { fill, .. }
            | Entry::Floor { fill, .. }
            | Entry::NoFault { fill }
            | Entry::VoidFill { fill, .. }
            | Entry::ProbeUsed { fill, .. } => *fill,
            _ => {
                return Err(at(format!(
                    "line {}: not a line a page-boundary search prints",
                    line.number
                )))
            }
        };
        // A probe line begins a fill, even one searched with the same value as the one before.
        let begins = matches!(line.entry, Entry::ProbeUsed { .. });
        match fills.last_mut() {
            Some((f, v)) if *f == fill && !begins => v.push(line),
            _ => fills.push((fill, vec![line])),
        }
    }
    let mut out = Vec::new();
    for (fill, lines) in fills {
        let here = |what: String| at(format!("fill 0x{fill:02x}: {what}"));
        let named: Vec<(usize, &str)> = lines
            .iter()
            .filter_map(|l| match &l.entry {
                Entry::ProbeUsed { probe, .. } => Some((l.number, probe.as_str())),
                _ => None,
            })
            .collect();
        let set: Vec<Option<(u64, u64)>> = lines
            .iter()
            .filter_map(|l| match &l.entry {
                Entry::ProbeUsed { input, .. } => Some(*input),
                _ => None,
            })
            .collect();
        if set.iter().any(|s| *s != input) {
            return Err(here(format!(
                "the runtime set input {:?} and the table says {input:?}: the bytes the call was \
                 given are not the ones the record describes",
                set.iter().find(|s| **s != input).copied().flatten()
            )));
        }
        // ⚠ The method is the run's own statement: a ps4-abi run's runtime names its probe first in
        // every fill, and orbsdk's harness, which a flat run is, names none.
        let probe = match (layout, named.as_slice()) {
            (Layout::Flat, []) => None,
            (Layout::Flat, [(number, _), ..]) => {
                return Err(here(format!(
                    "line {number}: names a probe, and a flat run is orbsdk's harness, which names none"
                )))
            }
            (Layout::Dir, [(number, name)]) if *number == lines[0].number => {
                if floor_method(Some(name)).is_none() {
                    return Err(here(format!("line {number}: no probe {name:?} in the runtime")));
                }
                Some(*name)
            }
            (Layout::Dir, _) => {
                return Err(here(
                    "a ps4-abi run's search names its probe once, in its first line, and this one \
                     does not, so its method is unknown"
                        .into(),
                ))
            }
        };
        let probes: Vec<(u64, bool, u32)> = lines
            .iter()
            .filter_map(|l| match l.entry {
                Entry::Probe { n, faulted, rc, .. } => Some((n, faulted, rc)),
                _ => None,
            })
            .collect();
        let Some(&(control_n, control_faulted, control_rc)) = probes.first() else {
            // A fill voided before its control answered — a stray fault in the control, or a guard
            // an earlier stray fault broke — has its first line and its VOID line and nothing else,
            // and keeps no number. Only that fill is void; the run goes on (ABI-111).
            let rest: Vec<&&Line> = lines
                .iter()
                .filter(|l| !matches!(l.entry, Entry::ProbeUsed { .. }))
                .collect();
            let [void] = rest.as_slice() else {
                return Err(here("no control probe".into()));
            };
            let Entry::VoidFill { why, .. } = &void.entry else {
                return Err(here("no control probe".into()));
            };
            let mut obs = json!({
                "fill": format!("0x{fill:02x}"),
                "log_lines": span(&lines),
                "control": Value::Null,
                "probes": [],
                "floor": Value::Null,
                "read_at_most": Value::Null,
                "void": why,
            });
            if let Some(name) = probe {
                obs["probe"] = json!(name);
            }
            out.push(obs);
            continue;
        };
        let search = &probes[1..];
        let returned: Vec<u64> = search.iter().filter(|p| !p.1).map(|p| p.0).collect();
        let faulted: Vec<u64> = search.iter().filter(|p| p.1).map(|p| p.0).collect();
        // ⚠ Faulting has to be monotonic in N, or the fault is not about the boundary at all.
        if let (Some(hi), Some(lo)) = (faulted.iter().max(), returned.iter().min()) {
            if hi >= lo {
                return Err(here(format!(
                    "faulted at {hi} but returned at {lo}: not monotonic, so not a boundary"
                )));
            }
        }
        let mut obs = json!({
            "fill": format!("0x{fill:02x}"),
            "log_lines": span(&lines),
            "control": {"n": control_n, "faulted": control_faulted, "rc": format!("0x{control_rc:08x}")},
            "probes": search.iter().map(|(n, f, rc)| json!([n, if *f {"faulted"} else {"returned"}, format!("0x{rc:08x}")])).collect::<Vec<_>>(),
            "floor": Value::Null,
            "read_at_most": Value::Null,
        });
        if let Some(name) = probe {
            obs["probe"] = json!(name);
        }
        for l in &lines {
            match &l.entry {
                &Entry::Floor {
                    bytes,
                    faults_at,
                    returns_at,
                    post_rc,
                    ..
                } => {
                    let good = returned.iter().copied().chain([control_n]).min();
                    let bad = faulted.iter().max().copied();
                    if control_faulted
                        || Some(returns_at) != good
                        || Some(faults_at) != bad
                        || bytes != returns_at
                        || faults_at + 1 != returns_at
                    {
                        return Err(here(format!(
                            "line {}: the floor it states is not what its probes show",
                            l.number
                        )));
                    }
                    // The runtime prints a floor only when the control answered after the search as it
                    // did before; a floor line saying otherwise contradicts itself (ABI-102).
                    if post_rc.is_some_and(|rc| rc != control_rc) {
                        return Err(here(format!(
                            "line {}: the post-control answered {post_rc:x?} and the control \
                             0x{control_rc:08x}, and the line still states a floor",
                            l.number
                        )));
                    }
                    obs["floor"] = json!(bytes);
                    if let Some(rc) = post_rc {
                        obs["post_control_rc"] = json!(format!("0x{rc:08x}"));
                    }
                }
                Entry::NoFault { .. } => {
                    if search.len() != 1 || search[0].0 != 1 || search[0].1 {
                        return Err(here(format!(
                            "line {}: says no fault at N=1, and its probes do not",
                            l.number
                        )));
                    }
                    obs["read_at_most"] = json!(1);
                }
                Entry::VoidFill { why, .. } => {
                    // The harness judged it itself: no number is kept from this fill.
                    obs["floor"] = Value::Null;
                    obs["void"] = json!(why);
                }
                _ => {}
            }
        }
        out.push(obs);
    }
    Ok(json!(out))
}

/// The time of receipt a klog line begins with, `HH:MM:SS.mmm`, in milliseconds since midnight.
fn received_ms(log: &str, number: usize) -> Option<u64> {
    let stamp = log.lines().nth(number.checked_sub(1)?)?.get(..12)?;
    let (h, rest) = stamp.split_once(':')?;
    let (m, rest) = rest.split_once(':')?;
    let (s, ms) = rest.split_once('.')?;
    let n = |t: &str| t.parse::<u64>().ok();
    Some(((n(h)? * 60 + n(m)?) * 60 + n(s)?) * 1000 + n(ms)?)
}

/// One step of a stepped observation, as [`compare_steps`] reads it.
struct StepBytes {
    control: bool,
    rc: u32,
    dump: Vec<u8>,
}

/// What a stepped observation's steps show against its first, the reference control (ABI-55): the
/// bytes a later control step changed with nothing done, as `[{offset, bytes}]`, and per step the
/// runs of bytes that differ from the reference, `[{offset, bytes, control, step, xor,
/// without_input}]`. A step whose call did not return 0 is not compared (`None`), and no step is when
/// a control step's did not: the reference, or what changes by itself, is then unknown.
fn compare_steps(steps: &[StepBytes]) -> (Vec<Value>, Vec<Option<Vec<Value>>>) {
    let controls_ok = steps.iter().filter(|s| s.control).all(|s| s.rc == 0);
    let Some(reference) = steps.first().filter(|_| controls_ok) else {
        return (Vec::new(), steps.iter().map(|_| None).collect());
    };
    let differs = |s: &StepBytes| -> Vec<usize> {
        (0..s.dump.len().max(reference.dump.len()))
            .filter(|i| s.dump.get(*i) != reference.dump.get(*i))
            .collect()
    };
    let runs = |at: &[usize]| -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for &i in at {
            match out.last_mut() {
                Some((o, n)) if *o + *n == i => *n += 1,
                _ => out.push((i, 1)),
            }
        }
        out
    };
    let without: BTreeSet<usize> = steps[1..]
        .iter()
        .filter(|s| s.control)
        .flat_map(differs)
        .collect();
    let without_list: Vec<usize> = without.iter().copied().collect();
    let without_ranges = runs(&without_list)
        .into_iter()
        .map(|(o, n)| json!({"offset": o, "bytes": n}))
        .collect();
    let hex = |d: &[u8], o: usize, n: usize| hex_string(d.get(o..o + n).unwrap_or_default());
    let changed = steps
        .iter()
        .map(|s| {
            (s.rc == 0).then(|| {
                runs(&differs(s))
                    .into_iter()
                    .map(|(o, n)| {
                        let xor: Vec<u8> = (o..o + n)
                            .map(|i| {
                                s.dump.get(i).copied().unwrap_or(0)
                                    ^ reference.dump.get(i).copied().unwrap_or(0)
                            })
                            .collect();
                        json!({
                            "offset": o,
                            "bytes": n,
                            "control": hex(&reference.dump, o, n),
                            "step": hex(&s.dump, o, n),
                            "xor": hex_string(&xor),
                            "without_input": (o..o + n).filter(|i| without.contains(i)).count(),
                        })
                    })
                    .collect()
            })
        })
        .collect();
    (without_ranges, changed)
}

/// One `stepped` target (ABI-55): per step of the table, the prompt the runtime printed, the rc and
/// the whole buffer's dump, held to the table's steps in order, and each step's bytes compared with
/// the first step's. `log` is the klog's text, whose receive times say how long each wait was.
fn stepped(tag: &str, lines: &[&Line], table: &Value, log: &str) -> Result<Value, String> {
    let at = |what: String| format!("{tag}: {what}");
    let want = table
        .as_array()
        .ok_or_else(|| at("a stepped target without its steps".into()))?;
    let mut groups: Vec<(&Line, Vec<&Line>)> = Vec::new();
    for line in lines {
        match &line.entry {
            Entry::Step { .. } => groups.push((line, Vec::new())),
            Entry::StepRead { .. } | Entry::Dump { .. } => match groups.last_mut() {
                Some((_, rest)) => rest.push(line),
                None => {
                    return Err(at(format!(
                        "line {}: comes before any step's prompt",
                        line.number
                    )))
                }
            },
            _ => {
                return Err(at(format!(
                    "line {}: not a line a stepped run prints",
                    line.number
                )))
            }
        }
    }
    if groups.len() != want.len() {
        return Err(at(format!(
            "the log has {} step(s) and the table {}: the run is not the table's",
            groups.len(),
            want.len()
        )));
    }
    let mut size: Option<u64> = None;
    let mut read: Vec<(StepBytes, Value)> = Vec::new();
    for ((prompt, rest), w) in groups.iter().zip(want) {
        let Entry::Step {
            id,
            kind,
            wait_ms,
            text,
        } = &prompt.entry
        else {
            return Err(at(format!("line {}: not a step's prompt", prompt.number)));
        };
        // ⚠ The prompt the person read is the one the record describes, or the run is of nothing.
        if w["step"] != id.as_str()
            || w["kind"] != kind.as_str()
            || w["wait_ms"] != *wait_ms
            || w["text"] != text.as_str()
        {
            return Err(at(format!(
                "line {}: the log's step is {id} {kind}, {wait_ms} ms, {text:?}, and the table's \
                 is {} {}, {} ms, {}",
                prompt.number, w["step"], w["kind"], w["wait_ms"], w["text"]
            )));
        }
        let Some((first, dump_lines)) = rest.split_first() else {
            return Err(at(format!(
                "line {}: step {id} has no rc line",
                prompt.number
            )));
        };
        let Entry::StepRead {
            id: rid,
            rc,
            bytes,
            clock,
        } = &first.entry
        else {
            return Err(at(format!(
                "line {}: step {id}'s rc line comes first after its prompt",
                first.number
            )));
        };
        if rid != id
            || dump_lines
                .iter()
                .any(|l| !matches!(l.entry, Entry::Dump { .. }))
        {
            return Err(at(format!(
                "line {}: step {id} reads once, as step {id}, and then dumps",
                first.number
            )));
        }
        if size.is_some_and(|s| s != *bytes) {
            return Err(at(format!(
                "line {}: step {id} reads {bytes} bytes, and an earlier step {size:?}",
                first.number
            )));
        }
        size = Some(*bytes);
        let dump = dumped(dump_lines).map_err(at)?;
        if dump.len() as u64 != *bytes {
            return Err(at(format!(
                "line {}: step {id} dumps {} of the {bytes} bytes it read: rows are missing",
                first.number,
                dump.len()
            )));
        }
        // How long the wait was by the payload's own clock, read as microseconds (STEP_CLOCK), and
        // apart from it, as the host received the lines, which the console's log batches.
        let (clock, waited) = match clock {
            Some((a, b)) => (json!({"start": a, "end": b}), json!((b - a) / 1000)),
            None => (Value::Null, Value::Null),
        };
        let received = match (
            received_ms(log, prompt.number),
            received_ms(log, first.number),
        ) {
            (Some(a), Some(b)) => json!((b + 86_400_000 - a) % 86_400_000),
            _ => Value::Null,
        };
        let mut all = vec![*prompt];
        all.extend(rest.iter().copied());
        read.push((
            StepBytes {
                control: kind == "control",
                rc: *rc,
                dump: dump.clone(),
            },
            json!({
                "step": id,
                "kind": kind,
                "text": text,
                "wait_ms": wait_ms,
                "waited_ms": waited,
                "clock": clock,
                "received_ms": received,
                "rc": format!("0x{rc:08x}"),
                "log_lines": span(&all),
                "dump": hex_string(&dump),
            }),
        ));
    }
    let bytes: Vec<StepBytes> = read
        .iter()
        .map(|(b, _)| StepBytes {
            control: b.control,
            rc: b.rc,
            dump: b.dump.clone(),
        })
        .collect();
    let (without, changed) = compare_steps(&bytes);
    let controls_passed = bytes.iter().filter(|s| s.control).all(|s| s.rc == 0);
    let steps: Vec<Value> = read
        .into_iter()
        .zip(changed)
        .map(|((b, mut v), c)| {
            match c {
                Some(c) => v["changed"] = json!(c),
                None => {
                    v["changed"] = Value::Null;
                    v["not_compared"] = json!(if controls_passed {
                        format!(
                            "the call returned rc 0x{:08x} at this step, so its bytes are not its \
                             output",
                            b.rc
                        )
                    } else {
                        "a control step's call did not return 0, so what the steps are compared \
                         with, or what changes by itself, is unknown"
                            .to_string()
                    });
                }
            }
            v
        })
        .collect();
    Ok(json!({
        "log_lines": span(lines),
        "bytes": size,
        "reference": want.first().map_or(Value::Null, |s| s["step"].clone()),
        "controls_passed": controls_passed,
        "without_input": without,
        "steps": steps,
    }))
}

/// The guard-catch control's verdict (ABI-102): the runtime's own read of `bytes`, searched with the
/// guarded probe, must bisect to exactly `bytes` in every fill. It is what shows the catch worked in
/// this run, on this console, before any floor of the run is kept.
fn guard(
    g: &Value,
    by_tag: &BTreeMap<&str, Vec<&Line>>,
    targets: &Map<String, Value>,
    context: &BTreeSet<&str>,
) -> Result<Value, String> {
    let tag = strings(&g["tag"], "guard.tag")?;
    let expected = g["bytes"].as_u64().ok_or("guard.bytes is a number")?;
    strings(&g["why"], "guard.why")?;
    if targets.contains_key(tag) || context.contains(tag) {
        return Err(format!(
            "the guard control {tag} is also a target or context"
        ));
    }
    let lines = by_tag.get(tag).cloned().unwrap_or_default();
    let fills = read_extent(tag, &lines, Layout::Dir, None)?;
    let fills = fills.as_array().cloned().unwrap_or_default();
    let floors: Vec<Value> = fills.iter().map(|f| f["floor"].clone()).collect();
    let passed = !fills.is_empty()
        && fills.iter().all(|f| {
            f["floor"].as_u64() == Some(expected)
                && f["probe"] == "ps4abi_guard_probe"
                && f.get("void").is_none()
        });
    Ok(json!({
        "tag": tag,
        "expected_bytes": expected,
        "why": g["why"],
        "observed": format!("floors {}", json!(floors)),
        "passed": passed,
    }))
}

fn read_run(
    manifest: &Manifest,
    external: &Path,
    rows: &[atlas_shared::firmware::Row],
) -> Result<Run, String> {
    let dir = manifest.dir.as_path();
    let shown = manifest.path.display().to_string();
    let text = std::fs::read_to_string(&manifest.path).map_err(|e| format!("{shown}: {e}"))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;
    let m = doc
        .as_object()
        .ok_or_else(|| format!("{shown}: not an object"))?;
    let run = |r: Result<(), String>| r.map_err(|e| format!("{shown}: {e}"));
    let (schema, keys, place) = match manifest.layout {
        Layout::Flat => (RUN_SCHEMA, RUN_KEYS.to_vec(), "the file's name"),
        Layout::Dir => (
            RUN_DIR_SCHEMA,
            [RUN_KEYS, RUN_DIR_KEYS].concat(),
            "the directory's name",
        ),
    };
    run(unknown_keys(m, &keys, "the run"))?;
    if m.get("schema").and_then(Value::as_str) != Some(schema) {
        return Err(format!("{shown}: schema is not {schema}"));
    }
    let id = strings(&doc["run"], "run").map_err(|e| format!("{shown}: {e}"))?;
    if manifest.id != id {
        return Err(format!("{shown}: run {id:?} is not {place}"));
    }
    let log_name = strings(&doc["log"], "log").map_err(|e| format!("{shown}: {e}"))?;
    let log_bytes = std::fs::read(dir.join(log_name)).map_err(|e| format!("{log_name}: {e}"))?;
    let log_text = String::from_utf8(log_bytes.clone()).map_err(|e| format!("{log_name}: {e}"))?;
    let lines = parse(&log_text).map_err(|e| format!("{log_name}: {e}"))?;
    let e = |what: String| format!("{shown}: {what}");

    let targets = doc["targets"]
        .as_object()
        .ok_or_else(|| e("targets is an object".into()))?;
    let no_calls = Map::new();
    let calls = match manifest.layout {
        Layout::Flat => &no_calls,
        Layout::Dir => doc["calls"]
            .as_object()
            .ok_or_else(|| e("calls is an object".into()))?,
    };
    if manifest.layout == Layout::Dir {
        dir_run(&doc, &lines, calls, dir, external).map_err(e)?;
    }
    // ABI-126: one header's stamps, the other held to it; the record says which it read.
    let (lines, header) = one_header(&lines).map_err(|w| e(format!("{log_name}: {w}")))?;
    if header == Header::Closing && doc.get("header").and_then(Value::as_str) != Some("closing") {
        return Err(e(
            "the log has no run.begin before its closing header, and the record does not say it \
             read the closing one"
                .into(),
        ));
    }
    // decision-29 §5: the record's sdk is its stamp's, or neither has one; a flat record has none.
    sdk_agrees(&doc, &lines).map_err(e)?;
    // decision-29 §6: a run here is a PS4 run, and a PS5 run is recorded under hardware/ps5/.
    match doc.get("platform") {
        None => {}
        Some(p) if p == atlas_shared::measured::DEFAULT_PLATFORM => {}
        Some(p) => {
            return Err(e(format!(
                "platform {p}: a run under hardware/ is a PS4 run, and a PS5 run is recorded \
                 under hardware/ps5/"
            )))
        }
    }
    let context: BTreeSet<&str> = doc["context"]
        .as_array()
        .ok_or_else(|| e("context is a list of tags".into()))?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let void = doc.get("void").and_then(Value::as_object);
    let mut by_tag: BTreeMap<&str, Vec<&Line>> = BTreeMap::new();
    for line in &lines {
        // A directory run's own markers were checked above; a call that measures nothing is context.
        let marker = manifest.layout == Layout::Dir
            && (line.tag.starts_with("run.")
                || calls.contains_key(&line.tag)
                || doc["guard"]["tag"].as_str() == Some(line.tag.as_str()));
        if line.tag != "stamp"
            && !marker
            && !targets.contains_key(&line.tag)
            && !context.contains(line.tag.as_str())
        {
            return Err(e(format!(
                "{log_name}:{}: tag {:?} is neither a target nor declared context",
                line.number, line.tag
            )));
        }
        by_tag.entry(line.tag.as_str()).or_default().push(line);
    }
    // A directory run that measured nothing (its calls only) is in no measured/hardware file.
    if manifest.layout == Layout::Dir && targets.is_empty() {
        return Ok(Run {
            id: id.to_string(),
            root: String::new(),
            record: Value::Null,
            observed: Vec::new(),
            libraries: BTreeSet::new(),
        });
    }

    // A run of a binary that carries its build's nonce (ABI-102): what its runtime prints, and the
    // controls it must state, are held to the runtime of that task. An older run is read as it was.
    let nonce = doc["harness"]["nonce"].is_string();
    let measures = |method: &str| {
        targets
            .values()
            .any(|t| t["method"].as_str() == Some(method))
    };

    // The controls first. A run whose control fails yields nothing of what that control gates, and
    // says so: two fills are gated by the two-fills control, a page-boundary search by the guard
    // control when the run states one (ABI-102), and by the two-fills control in a run from before.
    let control = &doc["control"];
    let control_verdict = if control.is_null() && (manifest.layout == Layout::Dir) {
        if measures("two-fills") {
            return Err(e(
                "the run measures by two fills and states no control".into()
            ));
        }
        None
    } else {
        let control_tag = strings(&control["tag"], "control.tag").map_err(e)?;
        let expected = control["bytes"]
            .as_u64()
            .ok_or_else(|| e("control.bytes is a number".into()))?;
        let control_lines = by_tag.get(control_tag).cloned().unwrap_or_default();
        let control_obs = two_fills(control_tag, &control_lines, None, nonce).map_err(e)?;
        let passed = control_obs["rc"] == json!([0, 0])
            && control_obs["written"] == json!({"first": 0, "end": expected})
            && control_obs["one_fill_only"] == json!({"0xaa": 0, "0x55": 0});
        let observed_text = match &control_obs["written"] {
            Value::Null => format!("rc {}, nothing written", control_obs["rc"]),
            w => format!(
                "rc {}, wrote [{}, {})",
                control_obs["rc"], w["first"], w["end"]
            ),
        };
        Some(json!({
            "tag": control_tag,
            "expected_bytes": expected,
            "why": control["why"],
            "observed": observed_text,
            "passed": passed,
        }))
    };
    let guard_verdict =
        match doc.get("guard") {
            None if nonce && measures("read-extent-search") => return Err(e(
                "the run searches for read floors and states no guard control, which a run with a \
                 nonce must (ABI-102)"
                    .into(),
            )),
            None => None,
            Some(g) => Some(guard(g, &by_tag, targets, &context).map_err(e)?),
        };
    let control_passed = control_verdict
        .as_ref()
        .is_some_and(|c| c["passed"] == true);
    let floors_passed = match &guard_verdict {
        Some(g) => g["passed"] == true,
        None => control_passed,
    };

    let mut record = Map::new();
    record.insert("log".into(), json!(manifest.shown(log_name)));
    record.insert("log_sha256".into(), json!(sha256(&log_bytes)));
    record.insert(
        "record".into(),
        json!(manifest.shown(
            manifest
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
        )),
    );
    for key in [
        "firmware",
        "title",
        "package",
        "harness",
        "custody",
        "raw_capture",
    ] {
        record.insert(key.into(), doc[key].clone());
    }
    // Every run that measures is held to a row of the firmware table (ABI-90, decision-29 §6): by
    // its record, and by its stamp where it has one. The row decides the root its facts go to.
    let row = atlas_shared::firmware::row_of_record(rows, doc["firmware"].as_str()).map_err(e)?;
    if row.platform != atlas_shared::measured::DEFAULT_PLATFORM {
        return Err(e(format!(
            "the record's firmware is the {} row {}, and a run under hardware/ is a PS4 run",
            row.platform, row.firmware
        )));
    }
    let root = if row.firmware == atlas_shared::measured::REFERENCE {
        record.insert("reference_firmware".into(), json!(row.firmware));
        String::new()
    } else {
        record.insert("firmware_row".into(), json!(row.firmware));
        format!("firmware/{}", row.firmware)
    };
    // decision-29 §6: only where recorded. A committed run has none, and absent means not recorded
    // (and, for platform, ps4).
    for key in ["sdk", "console", "platform"] {
        if let Some(v) = doc.get(key) {
            record.insert(key.into(), v.clone());
        }
    }
    if let Some(lines) = by_tag.get("stamp") {
        record.insert("stamp".into(), stamp(lines, &doc, rows, row).map_err(e)?);
    }
    record.insert(
        "control".into(),
        control_verdict.clone().unwrap_or(Value::Null),
    );
    if let Some(g) = &guard_verdict {
        record.insert("guard".into(), g.clone());
    }

    let mut observed = Vec::new();
    let mut libraries = BTreeSet::new();
    // Tag → a stepped target's control verdict (ABI-55), kept in the run's entry.
    let mut stepped_verdicts = Map::new();
    let mut known_cache: BTreeMap<
        (String, String),
        BTreeMap<String, atlas_external::ps4libdoc::Known>,
    > = BTreeMap::new();
    for (tag, target) in targets {
        let t = target
            .as_object()
            .ok_or_else(|| e(format!("targets.{tag} is an object")))?;
        run(unknown_keys(t, TARGET_KEYS, &format!("targets.{tag}")))?;
        let function = strings(&t["function"], "function").map_err(e)?.to_string();
        let library = strings(&t["library"], "library").map_err(e)?.to_string();
        let module = strings(&t["module"], "module").map_err(e)?.to_string();
        let arg = t["arg"]
            .as_u64()
            .ok_or_else(|| e(format!("targets.{tag}.arg is a number")))?;
        let task = strings(&t["task"], "task").map_err(e)?.to_string();
        // ⚠ The library is not taken on trust: the function's name has to hash to a NID the module
        // exports under that library, per ps4libdoc's dump of it.
        let id = nid(&function);
        let known = match known_cache.get(&(library.clone(), module.clone())) {
            Some(k) => k,
            None => {
                let k = atlas_external::ps4libdoc::known_names(&library, &module, external)?;
                known_cache
                    .entry((library.clone(), module.clone()))
                    .or_insert(k)
            }
        };
        let since = known
            .get(&id)
            .filter(|k| k.name == function)
            .and_then(|k| k.firmware.clone())
            .ok_or_else(|| {
                e(format!(
                    "targets.{tag}: {function} ({id}) is not an export of {library} in {module} \
                     according to external/"
                ))
            })?;
        libraries.insert(library.clone());
        // A stepped target is gated by its own control steps, whose verdict the run keeps (ABI-55):
        // what a refused call answered is a result, so its steps are kept with their rc.
        let gated = match t["method"].as_str() {
            Some("read-extent-search") => floors_passed,
            Some("stepped") => true,
            _ => control_passed,
        };
        if !gated {
            continue;
        }
        let key = format!("{library}:{id}:arg{arg}");
        let from = json!({"function": function, "function_nid": id, "arg": arg, "exported": since});
        let lines = by_tag.get(tag.as_str()).cloned().unwrap_or_default();
        if lines.is_empty() {
            return Err(e(format!(
                "targets.{tag}: the log has no line with this tag"
            )));
        }
        if let Some(reason) = void.and_then(|v| v.get(tag)) {
            let reason = strings(reason, "a void reason").map_err(e)?;
            observed.push(Observed {
                key,
                library,
                kind: Kind::Void,
                from,
                task,
                value: json!({"run": id_of(&doc), "tag": tag, "log_lines": span(&lines), "reason": reason}),
            });
            continue;
        }
        // A target the harness reports it skipped is a line of text and nothing else. A stepped one
        // still states its verdict: none of its control steps was read.
        if lines.iter().all(|l| matches!(l.entry, Entry::Text(_))) {
            if t["method"] == "stepped" {
                stepped_verdicts.insert(
                    tag.clone(),
                    json!({"control_steps": [], "passed": false, "why": "not stepped: the run printed text only"}),
                );
            }
            continue;
        }
        let method = strings(&t["method"], "method").map_err(e)?;
        let (kind, mut value) = match method {
            "two-fills" => {
                let input = t
                    .get("input")
                    .and_then(|i| Some((i["offset"].as_u64()?, i["bytes"].as_u64()?)));
                (
                    Kind::Structure,
                    two_fills(tag, &lines, input, nonce).map_err(e)?,
                )
            }
            "read-extent-search" => {
                // The table's input is `{offset, bytes}`; the runtime names it `[from, to)`.
                let input = t
                    .get("input")
                    .and_then(|i| Some((i["offset"].as_u64()?, i["bytes"].as_u64()?)))
                    .map(|(o, n)| (o, o + n));
                (
                    Kind::Floor,
                    json!({"fills": read_extent(tag, &lines, manifest.layout, input).map_err(e)?}),
                )
            }
            // ABI-55: a directory run's only, since its table's steps are compiled into the payload.
            "stepped" if manifest.layout == Layout::Dir => {
                let obs = stepped(tag, &lines, &t["steps"], &log_text).map_err(e)?;
                let controls: Vec<Value> = obs["steps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|s| s["kind"] == "control")
                    .map(|s| json!({"step": s["step"], "rc": s["rc"]}))
                    .collect();
                stepped_verdicts.insert(
                    tag.clone(),
                    json!({"control_steps": controls, "passed": obs["controls_passed"]}),
                );
                (Kind::Stepped, obs)
            }
            other => return Err(e(format!("targets.{tag}: no method {other:?}"))),
        };
        value["run"] = json!(id_of(&doc));
        value["tag"] = json!(tag);
        // A generated record has no prose for the call: the source beside it is the call.
        if let Some(call) = t.get("call") {
            value["call"] = call.clone();
        }
        // Bytes the harness sets itself before the call (an in-parameter such as a size field):
        // excluded from the fill, and said so, so that "not written" is not read as "not measured".
        if let Some(input) = t.get("input") {
            let ok = input["offset"].as_u64().is_some()
                && input["bytes"].as_u64().is_some_and(|b| b > 0)
                && input["why"].as_str().is_some_and(|w| !w.trim().is_empty());
            if !ok {
                return Err(e(format!("targets.{tag}.input is {{offset, bytes, why}}")));
            }
            value["input"] = input.clone();
        }
        observed.push(Observed {
            key,
            library,
            kind,
            from,
            task,
            value,
        });
    }
    if let Some(void) = void {
        if let Some(tag) = void.keys().find(|t| !targets.contains_key(*t)) {
            return Err(e(format!("void.{tag} is not a target")));
        }
    }
    if !stepped_verdicts.is_empty() {
        record.insert("stepped".into(), Value::Object(stepped_verdicts));
    }

    // Corroboration: each claimed value has to be in the dump where it is claimed to be. A run whose
    // control failed has no dump to hold it, and yields nothing to corroborate.
    let claimed = doc["corroboration"]
        .as_array()
        .ok_or_else(|| e("corroboration is a list".into()))?;
    for (i, c) in claimed.iter().enumerate().filter(|_| control_passed) {
        let here = format!("corroboration[{i}]");
        let cm = c
            .as_object()
            .ok_or_else(|| e(format!("{here} is an object")))?;
        run(unknown_keys(cm, CORROBORATION_KEYS, &here))?;
        for key in ["reads_as", "matches"] {
            strings(&c[key], &format!("{here}.{key}")).map_err(e)?;
        }
        let tag = strings(&c["tag"], "tag").map_err(e)?;
        let offset = c["offset"]
            .as_u64()
            .ok_or_else(|| e(format!("{here}.offset is a number")))? as usize;
        let want = c["bytes"]
            .as_str()
            .and_then(parse_hex_string)
            .filter(|b| !b.is_empty())
            .ok_or_else(|| e(format!("{here}.bytes is hex bytes")))?;
        let source = c["source"]
            .as_object()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                e(format!(
                    "{here}.source says where the matching value comes from"
                ))
            })?;
        if !(source.contains_key("raw_line") && source.contains_key("text")
            || source.contains_key("harness"))
        {
            return Err(e(format!(
                "{here}.source is {{raw_line, text}} or {{harness}}"
            )));
        }
        let Some(obs) = observed
            .iter_mut()
            .find(|o| o.kind == Kind::Structure && o.value["tag"] == tag)
        else {
            return Err(e(format!("{here}: no two-fill observation tagged {tag}")));
        };
        let dump = obs.value["first_fill_dump"]
            .as_str()
            .and_then(parse_hex_string)
            .unwrap_or_default();
        if dump.get(offset..offset + want.len()) != Some(want.as_slice()) {
            return Err(e(format!(
                "{here}: the dump of {tag} does not hold {} at {offset}",
                hex_string(&want)
            )));
        }
        let mut entry = c.clone();
        entry["run"] = json!(id_of(&doc));
        if let Some(list) = obs.value["corroboration"].as_array_mut() {
            list.push(entry);
        } else {
            obs.value["corroboration"] = json!([entry]);
        }
    }

    Ok(Run {
        id: id.to_string(),
        root,
        record: Value::Object(record),
        observed,
        libraries,
    })
}

/// What a directory run's record claims beyond a flat one's, checked against its log and its
/// directory: the log is one run from `run.begin` to `run.end` of the experiment the record names,
/// every function the record says a tag called is the one the log's `run.call` names for it (both
/// ways), a call that names its library is an export of it, and the source it names is beside it.
fn dir_run(
    doc: &Value,
    lines: &[Line],
    calls: &Map<String, Value>,
    dir: &Path,
    external: &Path,
) -> Result<(), String> {
    let markers = declared_calls(lines)?;
    let experiment = strings(&doc["harness"]["experiment"], "harness.experiment")?;
    // ABI-126: which header the record's stamp was read from. Absent is the opening one.
    let header = match doc.get("header") {
        None => Header::Opening,
        Some(h) if h == "opening" => Header::Opening,
        Some(h) if h == "closing" => Header::Closing,
        Some(h) => return Err(format!("header {h} is neither \"opening\" nor \"closing\"")),
    };
    // ABI-127: how the run reached the host. Absent is the console's log, every run before.
    match doc.get("transport") {
        None => {}
        Some(t) if t == "klog" || t == "server" => {}
        Some(t) => return Err(format!("transport {t} is neither \"klog\" nor \"server\"")),
    }
    let nonce = doc["harness"]["nonce"].as_str();
    let Some((last, end)) = &markers.end else {
        return Err("the log is not one run: it has no run.end line".into());
    };
    match (&markers.begin, header) {
        (Some((first, begin)), Header::Opening) => {
            if *first != 1 || begin != experiment {
                return Err(format!(
                    "the log is not one run of {experiment}: run.begin {begin} at line {first}"
                ));
            }
        }
        // The console's log lost the run's first lines: the closing header stands for them, and
        // only a run with a nonce prints one.
        (None, Header::Closing) => match (&markers.close, nonce) {
            (Some((_, name)), Some(_)) if name == experiment => {}
            (Some((at, name)), _) => {
                return Err(format!(
                    "the closing header at line {at} is {name}'s, in a record of {experiment} \
                     with nonce {nonce:?}"
                ))
            }
            (None, _) => {
                return Err(
                    "the record reads its stamp from the closing header, and the log has no \
                     run.close"
                        .into(),
                )
            }
        },
        (Some(_), Header::Closing) => {
            return Err(
                "the record reads its stamp from the closing header, and the log has its \
                 run.begin"
                    .into(),
            )
        }
        (None, Header::Opening) => {
            return Err(
                "the log is not one run: it has no run.begin, and the record does not say its \
                 stamp is the closing header's"
                    .into(),
            )
        }
    }
    if *last != lines.len() || end != experiment {
        return Err(format!(
            "the log is not one run of {experiment}: run.end {end} at line {last} of {}",
            lines.len()
        ));
    }
    // The nonce ties the log to the binary (ABI-102): every marker carries the one the record read
    // out of the binary, or, in a run from before, neither marker and the record carry one.
    let (b, en, c) = (
        markers.begin_nonce.as_deref(),
        markers.end_nonce.as_deref(),
        markers.close_nonce.as_deref(),
    );
    if (markers.begin.is_some() && b != nonce)
        || en != nonce
        || (markers.close.is_some() && c != nonce)
    {
        return Err(format!(
            "the record's nonce is {nonce:?}, and the log's run.begin carries {b:?}, its run.close \
             {c:?} and its run.end {en:?}: the log is not of the binary the record names"
        ));
    }
    if let Some(n) = nonce {
        if !is_nonce(n) {
            return Err(format!("harness.nonce {n:?} is not a nonce"));
        }
        // And the stamp's commit is the build's, which record checked against the binary.
        let commit = strings(&doc["harness"]["commit"], "harness.commit")?;
        let stamped = lines.iter().find_map(|l| match &l.entry {
            Entry::Text(t) if l.tag == "stamp" => {
                scan(t, "commit {}   package {}   title {}").map(|v| v[0].trim().to_string())
            }
            _ => None,
        });
        if stamped.as_deref() != Some(commit) {
            return Err(format!(
                "a run with a nonce is stamped with its build's commit {commit}, and this log's \
                 stamp says {stamped:?}"
            ));
        }
    }
    match &doc["harness"]["source"] {
        Value::Null => {}
        Value::String(s) if !s.contains('/') && s != RUN_RECORD && s != RUN_LOG => {
            if !dir.join(s).is_file() {
                return Err(format!("harness.source {s} is not in the run's directory"));
            }
        }
        other => return Err(format!("harness.source {other} is not a file name")),
    }
    let sha = strings(&doc["harness"]["binary_sha256"], "harness.binary_sha256")?;
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("harness.binary_sha256 {sha:?} is not a sha256"));
    }
    let targets = doc["targets"].as_object().cloned().unwrap_or_default();
    for (tag, t) in targets.iter().chain(calls) {
        let function = strings(&t["function"], &format!("{tag}.function"))?;
        match markers.calls.get(tag) {
            Some(logged) if logged == function => {}
            Some(logged) => {
                return Err(format!(
                    "{tag}: the record names {function} and the log's run.call names {logged}"
                ))
            }
            None => {
                return Err(format!(
                    "{tag}: the record names {function} and the log has no run.call for {tag}"
                ))
            }
        }
    }
    if let Some(tag) = markers
        .calls
        .keys()
        .find(|t| !targets.contains_key(*t) && !calls.contains_key(*t))
    {
        return Err(format!(
            "the log's run.call for {tag} is in neither the record's targets nor its calls"
        ));
    }
    for (tag, c) in calls {
        let c = c
            .as_object()
            .ok_or_else(|| format!("calls.{tag} is an object"))?;
        unknown_keys(c, CALL_KEYS, &format!("calls.{tag}"))?;
        match (c.get("library"), c.get("module")) {
            (None, None) => {}
            (Some(library), Some(module)) => {
                let (library, module) = (strings(library, "library")?, strings(module, "module")?);
                let function = c["function"].as_str().unwrap_or("");
                let known = atlas_external::ps4libdoc::known_names(library, module, external)?;
                if known.get(&nid(function)).is_none_or(|k| k.name != function) {
                    return Err(format!(
                        "calls.{tag}: {function} is not an export of {library} in {module} \
                         according to external/"
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "calls.{tag}: a library without its module, or the reverse"
                ))
            }
        }
    }
    Ok(())
}

fn id_of(doc: &Value) -> String {
    doc["run"].as_str().unwrap_or("").to_string()
}

/// Check a run's klog against the raw capture it was cut from, and every corroborating line against
/// the capture too. `raw_dir` holds the captures by file name.
pub fn verify_raw(dir: &Path, raw_dir: &Path) -> Result<usize, String> {
    let mut checked = 0;
    for manifest in manifests(dir)? {
        let shown = manifest.path.display().to_string();
        let doc: Value = serde_json::from_str(
            &std::fs::read_to_string(&manifest.path).map_err(|e| format!("{shown}: {e}"))?,
        )
        .map_err(|e| format!("{shown}: {e}"))?;
        let raw = &doc["raw_capture"];
        let (Some(file), Some(want), Some([first, last])) = (
            raw["file"].as_str(),
            raw["sha256"].as_str(),
            raw["lines"].as_array().map(Vec::as_slice),
        ) else {
            return Err(format!(
                "{shown}: raw_capture is {{file, sha256, lines: [first, last]}}"
            ));
        };
        let path = raw_dir.join(file);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if sha256(&bytes) != want {
            return Err(format!("{}: sha256 is not {want}", path.display()));
        }
        let text = String::from_utf8_lossy(&bytes);
        let (first, last) = (
            first.as_u64().unwrap_or(0) as usize,
            last.as_u64().unwrap_or(0) as usize,
        );
        let log = doc["log"].as_str().unwrap_or("");
        let kept =
            std::fs::read_to_string(manifest.dir.join(log)).map_err(|e| format!("{log}: {e}"))?;
        if cut(&text, first, last, &doc) != kept {
            return Err(format!(
                "{log} is not lines {first}-{last} of {file} filtered to {MARK:?}, the user ids \
                 masked (docs/klog-cut.md)"
            ));
        }
        let raw_lines: Vec<&str> = text.lines().collect();
        for c in doc["corroboration"].as_array().into_iter().flatten() {
            let Some(n) = c["source"]["raw_line"].as_u64() else {
                continue;
            };
            if raw_lines.get(n as usize - 1).copied() != c["source"]["text"].as_str() {
                return Err(format!(
                    "{shown}: line {n} of {file} is not the text quoted"
                ));
            }
        }
        checked += 1;
    }
    Ok(checked)
}

// How a run lies under `hardware/` and every run found there, and what the generator reads of
// them for display, are atlas-shared's `runs` (decision-3).

/// A run's declarations in its klog (decision-26): the `run.begin` and `run.end` names and, per
/// `run.call <tag> <function>` line, the function the program called under that tag.
pub fn declared_calls(lines: &[Line]) -> Result<RunMarkers, String> {
    let mut out = RunMarkers::default();
    for line in lines {
        let Entry::Text(data) = &line.entry else {
            if line.tag.starts_with("run.") {
                return Err(format!(
                    "line {}: a {} line of no known shape",
                    line.number, line.tag
                ));
            }
            continue;
        };
        let words: Vec<&str> = data.split_whitespace().collect();
        match (line.tag.as_str(), words.as_slice()) {
            ("run.begin", [name, rest @ ..]) if out.begin.is_none() && rest.len() < 2 => {
                out.begin = Some((line.number, name.to_string()));
                out.begin_nonce = rest.first().map(|n| n.to_string());
            }
            ("run.end", [name, rest @ ..]) if out.end.is_none() && rest.len() < 2 => {
                out.end = Some((line.number, name.to_string()));
                out.end_nonce = rest.first().map(|n| n.to_string());
            }
            // ABI-126: the closing header, which only a runtime with a nonce prints.
            ("run.close", [name, nonce]) if out.close.is_none() => {
                out.close = Some((line.number, name.to_string()));
                out.close_nonce = Some(nonce.to_string());
            }
            ("run.call", [tag, function]) => {
                let second = out
                    .calls
                    .insert(tag.to_string(), function.to_string())
                    .is_some();
                if second {
                    return Err(format!(
                        "line {}: a second run.call for tag {tag}",
                        line.number
                    ));
                }
            }
            (t, _) if t.starts_with("run.") => {
                return Err(format!(
                    "line {}: {t} {data:?} is not a run marker this tool knows",
                    line.number
                ))
            }
            _ => {}
        }
    }
    Ok(out)
}

/// What [`declared_calls`] reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunMarkers {
    /// The line and the name of `run.begin` and of `run.end`.
    pub begin: Option<(usize, String)>,
    pub end: Option<(usize, String)>,
    /// The build's nonce each marker carries, since ABI-102; `None` on a marker from before.
    pub begin_nonce: Option<String>,
    pub end_nonce: Option<String>,
    /// The line and the name of `run.close`, and its nonce (ABI-126): the closing header's marker.
    pub close: Option<(usize, String)>,
    pub close_nonce: Option<String>,
    /// Tag → the function `run.call` names.
    pub calls: BTreeMap<String, String>,
}

// --- every run, per library -----------------------------------------------------------------------

const NOTE: &str = "Generated by `ps4-abi ingest-klog` from hardware/*.klog and hardware/*.json; never \
    hand-edited (decision-9). Every number is read from a klog; the run records under hardware/ say \
    what each number is of. docs/hardware-schema.md";

/// Every run record under `dir/ps5/` (decision-29 §6): each must say `platform: "ps5"`. PS5 runs
/// are read by the PS5 task (ABI-124); until then this holds their records to the key and ingests
/// none of them into a PS4 file. A missing `ps5/` has none.
pub fn ps5_records(dir: &Path) -> Result<usize, String> {
    let ps5 = dir.join("ps5");
    let Ok(entries) = std::fs::read_dir(&ps5) else {
        return Ok(0);
    };
    let mut n = 0;
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let record = path.join(RUN_RECORD);
        if !record.is_file() {
            continue;
        }
        let shown = record.display();
        let text = std::fs::read_to_string(&record).map_err(|e| format!("{shown}: {e}"))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;
        if doc["platform"] != "ps5" {
            return Err(format!(
                "{shown}: a run under hardware/ps5/ says platform: \"ps5\" (decision-29 §6), and \
                 this one says {}",
                doc.get("platform")
                    .map_or("nothing".into(), Value::to_string)
            ));
        }
        n += 1;
    }
    Ok(n)
}

/// `measured/hardware/<lib>.json` for every library any run under `dir` has a target in, as
/// file name → text. A run on another row of the firmware table is refused here: its facts belong
/// to another root, which [`ingest_roots`] writes.
pub fn ingest(dir: &Path, external: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut roots = ingest_roots(dir, external, atlas_shared::firmware::ROWS)?;
    let reference = roots.remove("").unwrap_or_default();
    match roots.keys().next() {
        Some(other) => Err(format!(
            "a run on another firmware belongs to measured/{other}/hardware/, which \
             ingest_roots writes"
        )),
        None => Ok(reference),
    }
}

/// Every root's `hardware/<lib>.json` (decision-29 §6): root (`""` for the reference, `firmware/<fw>`
/// for another row of `rows`) → file name → text. A root no run reaches is absent.
pub fn ingest_roots(
    dir: &Path,
    external: &Path,
    rows: &[atlas_shared::firmware::Row],
) -> Result<BTreeMap<String, BTreeMap<String, String>>, String> {
    ps5_records(dir)?;
    let runs: Vec<Run> = manifests(dir)?
        .iter()
        .map(|m| read_run(m, external, rows))
        .collect::<Result<_, _>>()?;
    let mut by_root: BTreeMap<&str, Vec<&Run>> = BTreeMap::new();
    for run in runs.iter().filter(|r| !r.libraries.is_empty()) {
        by_root.entry(run.root.as_str()).or_default().push(run);
    }
    by_root
        .into_iter()
        .map(|(root, runs)| Ok((root.to_string(), root_files(&runs)?)))
        .collect()
}

/// One root's `hardware/<lib>.json` files, from the runs whose facts go there.
fn root_files(runs: &[&Run]) -> Result<BTreeMap<String, String>, String> {
    let libraries: BTreeSet<&String> = runs.iter().flat_map(|r| &r.libraries).collect();
    let mut out = BTreeMap::new();
    for library in libraries {
        let mut doc = json!({
            "schema": SCHEMA,
            "library": library,
            "note": NOTE,
            "runs": {},
            "structures": {},
            "read_floors": {},
            "void": {},
        });
        for run in runs.iter().filter(|r| r.libraries.contains(library)) {
            doc["runs"][&run.id] = run.record.clone();
        }
        let mut grouped: BTreeMap<(String, u8), Vec<&Observed>> = BTreeMap::new();
        for o in runs
            .iter()
            .flat_map(|r| &r.observed)
            .filter(|o| &o.library == library)
        {
            let k = match o.kind {
                Kind::Structure => 0,
                Kind::Floor => 1,
                Kind::Void => 2,
                Kind::Stepped => 3,
            };
            grouped.entry((o.key.clone(), k)).or_default().push(o);
        }
        for ((key, kind), list) in grouped {
            let from = list[0].from.clone();
            let task = list[0].task.clone();
            if list.iter().any(|o| o.from != from) {
                return Err(format!("{key}: runs disagree about which function this is"));
            }
            let (section, value) = match kind {
                0 => ("structures", structure(&from, &task, &list)),
                1 => ("read_floors", floor(&from, &task, &list)),
                // ABI-55: present only in a file some stepped run reaches.
                3 => (
                    "steps",
                    json!({
                        "from": from,
                        "task": task,
                        "method": STEP_METHOD,
                        "assumes": STEP_ASSUMES,
                        "observations": list.iter().map(|o| o.value.clone()).collect::<Vec<_>>(),
                        "not_established": {"fields": STEP_FIELDS},
                    }),
                ),
                _ => (
                    "void",
                    json!({
                        "from": from,
                        "task": task,
                        "runs": list.iter().map(|o| o.value.clone()).collect::<Vec<_>>(),
                    }),
                ),
            };
            doc[section][&key] = value;
        }
        out.insert(format!("{library}.json"), crate::ingest::render(&doc));
    }
    Ok(out)
}

fn structure(from: &Value, task: &str, list: &[&Observed]) -> Value {
    let mut observations: Vec<Value> = list.iter().map(|o| o.value.clone()).collect();
    let mut corroboration = Vec::new();
    for o in &mut observations {
        if let Some(Value::Array(c)) = o.as_object_mut().and_then(|m| m.remove("corroboration")) {
            corroboration.extend(c);
        }
    }
    // The inputs every observation declared, once each.
    let mut inputs: Vec<Value> = Vec::new();
    for o in &observations {
        if let Some(i) = o.get("input").filter(|i| !inputs.contains(i)) {
            inputs.push(i.clone());
        }
    }
    let mut not_established = Map::new();
    let clean = |o: &Value| {
        o["rc"] == json!([0, 0])
            && o["written"]["first"] == 0
            && o["one_fill_only"] == json!({"0xaa": 0, "0x55": 0})
    };
    let ends: BTreeSet<u64> = observations
        .iter()
        .filter_map(|o| o["written"]["end"].as_u64())
        .collect();
    let mut rec = json!({"from": from, "observations": observations});
    let runs: BTreeSet<&str> = list
        .iter()
        .filter_map(|o| o.value["run"].as_str())
        .collect();
    if observations_all(&rec, clean) && ends.len() == 1 {
        let bytes = *ends.iter().next().unwrap_or(&0);
        rec["size"] = json!({
            "bytes": bytes,
            "method": SIZE_METHOD,
            "assumes": SIZE_ASSUMES,
            "task": task,
            "runs": runs.iter().collect::<Vec<_>>(),
        });
        // Holes, when every observation located them and they agree.
        let located: BTreeSet<String> = rec["observations"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| o["holes"]["at"].to_string())
            .collect();
        match (located.len(), rec["observations"][0]["holes"]["at"].clone()) {
            (1, Value::Array(at)) => {
                let written = written_ranges(bytes, &at);
                rec["holes"] = json!(at
                    .iter()
                    .map(|h| json!({"offset": h["offset"], "bytes": h["bytes"], "note": "untouched by both fills inside the extent: a field the call had no value for, or bytes nothing uses; nothing here tells which"}))
                    .collect::<Vec<_>>());
                rec["written"] = json!(written);
            }
            _ => {
                not_established.insert(
                    "holes".into(),
                    json!("where the holes are: the runs disagree, or a written byte read 0xAA in the only dump there is"),
                );
            }
        }
    } else if ends.is_empty() {
        not_established.insert(
            "size".into(),
            json!("nothing was written through this argument in any run, so there is no extent"),
        );
    } else {
        not_established.insert(
            "size".into(),
            json!(if inputs.is_empty() {
                "the observations disagree, or one of them failed or wrote from past the start".to_string()
            } else {
                "the call wrote from past the start, and the bytes before it are an input the harness sets (see inputs): not written by the call, which is not the same as not measured, and still leaves the object's start unmeasured, so no size".to_string()
            }),
        );
    }
    if corroboration.is_empty() {
        not_established.insert(
            "corroboration".into(),
            json!("no value in any dump was matched against something the console reported independently, so the extent stands on the method alone"),
        );
    } else {
        rec["corroboration"] = json!(corroboration);
    }
    not_established.insert(
        "types".into(),
        json!(
            "a written byte is a byte: nothing here says where a field begins or what its type is"
        ),
    );
    if !inputs.is_empty() {
        rec["inputs"] = json!(inputs);
    }
    rec["not_established"] = Value::Object(not_established);
    rec
}

fn observations_all(rec: &Value, f: impl Fn(&Value) -> bool) -> bool {
    rec["observations"]
        .as_array()
        .is_some_and(|v| !v.is_empty() && v.iter().all(f))
}

/// `[0, size)` without the holes, as `[[start, end], ...]`.
fn written_ranges(size: u64, holes: &[Value]) -> Vec<[u64; 2]> {
    let mut out = Vec::new();
    let mut at = 0;
    for h in holes {
        let (o, n) = (
            h["offset"].as_u64().unwrap_or(0),
            h["bytes"].as_u64().unwrap_or(0),
        );
        if o > at {
            out.push([at, o]);
        }
        at = o + n;
    }
    if size > at {
        out.push([at, size]);
    }
    out
}

/// The method a fill's search is of, from the probe its first line named (ABI-93). None named is
/// orbsdk's harness, whose flat runs name none.
fn floor_method(probe: Option<&str>) -> Option<&'static str> {
    match probe {
        None => Some(FLOOR_METHOD),
        Some(p) => PROBES.iter().find(|(name, _)| *name == p).map(|(_, m)| *m),
    }
}

fn floor(from: &Value, task: &str, list: &[&Observed]) -> Value {
    let observations: Vec<Value> = list.iter().map(|o| o.value.clone()).collect();
    let fills: Vec<Value> = observations
        .iter()
        .flat_map(|o| o["fills"].as_array().cloned().unwrap_or_default())
        .collect();
    let floors: Vec<u64> = fills.iter().filter_map(|f| f["floor"].as_u64()).collect();
    let mut rec = json!({"from": from, "observations": observations});
    match floors.iter().max() {
        Some(max) => {
            // The method of the fills that found the floor. Where they differ, each is kept.
            let mut methods: Vec<&str> = Vec::new();
            for m in fills
                .iter()
                .filter(|f| f["floor"].as_u64() == Some(*max))
                .filter_map(|f| floor_method(f["probe"].as_str()))
            {
                if !methods.contains(&m) {
                    methods.push(m);
                }
            }
            let method = match methods.as_slice() {
                [one] => json!(one),
                many => json!(many),
            };
            rec["floor"] = json!({
                "bytes": max,
                "method": method,
                "assumes": FLOOR_ASSUMES,
                "task": task,
                "fills_agreeing": floors.iter().filter(|f| *f == max).count(),
                "fills": floors.len(),
            });
        }
        None => {
            rec["not_established"] = json!({"floor": "no fill's search found a boundary"});
        }
    }
    rec
}

// --- the validator ----------------------------------------------------------------------------------

const TOP: &[&str] = &[
    "schema",
    "library",
    "note",
    "runs",
    "structures",
    "read_floors",
    "void",
    "steps",
];
const VOID_KEYS: &[&str] = &["from", "task", "runs"];
/// A stepped record's keys, at each level (ABI-55). Anything else is a claim about what a byte is,
/// which is a person's (`field-named`).
const STEP_REC_KEYS: &[&str] = &[
    "from",
    "task",
    "method",
    "assumes",
    "observations",
    "not_established",
];
const STEP_OBS_KEYS: &[&str] = &[
    "run",
    "tag",
    "log_lines",
    "bytes",
    "reference",
    "controls_passed",
    "without_input",
    "steps",
];
const STEP_KEYS: &[&str] = &[
    "step",
    "kind",
    "text",
    "wait_ms",
    "waited_ms",
    "clock",
    "received_ms",
    "rc",
    "log_lines",
    "dump",
    "changed",
    "not_compared",
];
const CHANGE_KEYS: &[&str] = &["offset", "bytes", "control", "step", "xor", "without_input"];
const VOID_RUN_KEYS: &[&str] = &["run", "tag", "log_lines", "reason"];

fn fault(at: impl Into<String>, code: &'static str, message: impl Into<String>) -> Fault {
    Fault {
        at: at.into(),
        code,
        message: message.into(),
    }
}

/// Every fault in a `ps4-abi-hw/1` document of the reference root. Empty means valid.
pub fn validate(doc: &Value) -> Vec<Fault> {
    validate_at(doc, atlas_shared::measured::REFERENCE)
}

/// Every fault in a `ps4-abi-hw/1` document of the root of `firmware` (decision-29 §6): a run in the
/// reference root carries `reference_firmware` and no `firmware_row`, and a run in another root
/// carries that root's `firmware_row` and no `reference_firmware`.
pub fn validate_at(doc: &Value, firmware: &str) -> Vec<Fault> {
    let mut f = Vec::new();
    let Some(map) = doc.as_object() else {
        return vec![fault("", "bad-type", "a hardware file is an object")];
    };
    if map.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        return vec![fault(
            "schema",
            "bad-schema-version",
            format!("not {SCHEMA}"),
        )];
    }
    for k in map.keys().filter(|k| !TOP.contains(&k.as_str())) {
        f.push(fault(
            k.as_str(),
            "unknown-key",
            format!("{SCHEMA} has no key {k:?}"),
        ));
    }
    let library = doc["library"].as_str().unwrap_or("");
    let runs = doc["runs"].as_object().cloned().unwrap_or_default();
    for (id, run) in &runs {
        for key in ["log", "log_sha256", "firmware", "harness", "custody"] {
            if run.get(key).is_none_or(Value::is_null) {
                f.push(fault(
                    format!("runs.{id}.{key}"),
                    "missing-provenance",
                    "a run without its provenance is a number without a source",
                ));
            }
        }
        // A run states the control of each method it measures by: the two-fills control, or the
        // guard control of a run that only searches for floors (ABI-102). Neither is a run of nothing.
        let guarded = run.get("guard").is_some();
        // A stepped target's control steps are its control (ABI-55), each with its verdict.
        let stepped = run["stepped"]
            .as_object()
            .is_some_and(|s| !s.is_empty() && s.values().all(|v| v["passed"].as_bool().is_some()));
        if run["control"]["passed"].as_bool().is_none() && !guarded && !stepped {
            f.push(fault(
                format!("runs.{id}.control"),
                "missing-control",
                "every run states whether its control passed",
            ));
        }
        if guarded && run["guard"]["passed"].as_bool().is_none() {
            f.push(fault(
                format!("runs.{id}.guard"),
                "missing-control",
                "a guard control states whether it passed",
            ));
        }
        // ABI-90: every run of the reference root is of the reference firmware, and what the stamp
        // read is marked a reading. decision-29 §6: another root's runs are of its row.
        if firmware == atlas_shared::measured::REFERENCE {
            if run["reference_firmware"] != atlas_shared::measured::REFERENCE
                || run.get("firmware_row").is_some()
            {
                f.push(fault(
                    format!("runs.{id}.reference_firmware"),
                    "off-reference-firmware",
                    "every run in the reference root is of the reference firmware, and carries no \
                     other row (decision-29 §6)",
                ));
            }
        } else if run["firmware_row"] != firmware || run.get("reference_firmware").is_some() {
            f.push(fault(
                format!("runs.{id}.firmware_row"),
                "off-root-firmware",
                format!("every run in the root of firmware {firmware} is of that row"),
            ));
        }
        // decision-29 §6: optional, and a present one is well formed.
        if run
            .get("platform")
            .is_some_and(|v| !v.as_str().is_some_and(atlas_shared::roots::is_platform))
        {
            f.push(fault(
                format!("runs.{id}.platform"),
                "bad-value",
                format!(
                    "a platform is one of {} (absent: {})",
                    atlas_shared::roots::PLATFORMS.join(", "),
                    atlas_shared::measured::DEFAULT_PLATFORM
                ),
            ));
        }
        if run
            .get("firmware_row")
            .is_some_and(|v| !v.as_str().is_some_and(atlas_shared::measured::is_firmware))
        {
            f.push(fault(
                format!("runs.{id}.firmware_row"),
                "bad-format",
                "a firmware row is named as measured/ names a firmware, e.g. \"9.00\" (absent: the \
                 reference row)",
            ));
        }
        if run
            .get("sdk")
            .is_some_and(|v| !v.as_str().is_some_and(is_sdk))
        {
            f.push(fault(
                format!("runs.{id}.sdk"),
                "bad-format",
                "an SDK value is 0x and eight lower-case hex digits",
            ));
        }
        if run
            .get("console")
            .is_some_and(|v| !v.as_str().is_some_and(is_console))
        {
            f.push(fault(
                format!("runs.{id}.console"),
                "bad-format",
                "a console model as a person names it, e.g. \"ps4-pro\"",
            ));
        }
        let stamp = &run["stamp"];
        if stamp.get("sw_version").is_some() && !stamp["read_as"]["is"].is_string() {
            f.push(fault(
                format!("runs.{id}.stamp.read_as"),
                "reading-unmarked",
                "the SwVersion layout the stamp was read with is a reading, and says so",
            ));
        }
    }
    let passed = |r: &Value| {
        r.as_str()
            .and_then(|id| runs.get(id))
            .is_some_and(|run| run["control"]["passed"] == true)
    };
    // A floor is gated by the run's guard control where it states one (ABI-102), else by its control.
    let floor_passed = |r: &Value| {
        r.as_str()
            .and_then(|id| runs.get(id))
            .is_some_and(|run| match run.get("guard") {
                Some(g) => g["passed"] == true,
                None => run["control"]["passed"] == true,
            })
    };
    let key_ok = |at: &str, key: &str, rec: &Value, f: &mut Vec<Fault>| {
        let from = &rec["from"];
        let (Some(function), Some(id), Some(arg)) = (
            from["function"].as_str(),
            from["function_nid"].as_str(),
            from["arg"].as_u64(),
        ) else {
            f.push(fault(
                at,
                "bad-from",
                "from is {function, function_nid, arg, exported}",
            ));
            return;
        };
        if nid(function) != id {
            f.push(fault(
                at,
                "name-does-not-hash",
                format!("{function} does not hash to {id}"),
            ));
        }
        if key != format!("{library}:{id}:arg{arg}") {
            f.push(fault(
                at,
                "bad-key",
                "the key is <library>:<nid>:arg<N> of what `from` names",
            ));
        }
    };
    for (key, rec) in doc["structures"].as_object().into_iter().flatten() {
        let at = format!("structures.{key}");
        key_ok(&at, key, rec, &mut f);
        let obs = rec["observations"].as_array().cloned().unwrap_or_default();
        if obs.is_empty() {
            f.push(fault(
                &at,
                "no-observations",
                "a structure record is its observations",
            ));
        }
        for (i, o) in obs.iter().enumerate() {
            if !passed(&o["run"]) {
                f.push(fault(
                    format!("{at}.observations[{i}]"),
                    "from-a-failed-control",
                    "an observation from a run whose control failed, or from no listed run: that \
                     run yields nothing",
                ));
            }
        }
        if let Some(size) = rec.get("size") {
            for k in ["bytes", "method", "assumes", "task", "runs"] {
                if size.get(k).is_none_or(Value::is_null) {
                    f.push(fault(
                        format!("{at}.size.{k}"),
                        "missing-fact",
                        "a size says how, under what assumption, and from which task and runs",
                    ));
                }
            }
            let bytes = size["bytes"].as_u64();
            for (i, o) in obs.iter().enumerate() {
                let agrees = o["rc"] == json!([0, 0])
                    && o["written"]["first"] == 0
                    && o["written"]["end"].as_u64() == bytes
                    && o["one_fill_only"] == json!({"0xaa": 0, "0x55": 0});
                if !agrees {
                    f.push(fault(
                        format!("{at}.observations[{i}]"),
                        "size-disagrees-with-observation",
                        format!("the size is {bytes:?} and this observation is not a clean write of exactly that"),
                    ));
                }
            }
            for (i, h) in rec["holes"].as_array().into_iter().flatten().enumerate() {
                let end = h["offset"]
                    .as_u64()
                    .zip(h["bytes"].as_u64())
                    .map(|(o, n)| o + n);
                if end.is_none() || end > bytes {
                    f.push(fault(
                        format!("{at}.holes[{i}]"),
                        "hole-outside-extent",
                        "a hole lies inside the written extent",
                    ));
                }
            }
        } else if rec.get("holes").is_some() || rec.get("written").is_some() {
            f.push(fault(
                &at,
                "holes-without-size",
                "holes and written ranges need an established extent",
            ));
        }
        for (i, c) in rec["corroboration"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if c["source"].as_object().is_none_or(Map::is_empty)
                || c["matches"].as_str().is_none_or(str::is_empty)
            {
                f.push(fault(
                    format!("{at}.corroboration[{i}]"),
                    "unsourced-corroboration",
                    "a corroborating value says what it matches and where that comes from",
                ));
            }
        }
        if rec.get("corroboration").is_none() && rec["not_established"]["corroboration"].is_null() {
            f.push(fault(
                &at,
                "corroboration-unaccounted",
                "no corroboration, and no statement that there is none",
            ));
        }
        // An input is bytes the harness sets and the call did not write: one that overlaps what an
        // observation saw written contradicts itself.
        for (i, input) in rec["inputs"].as_array().into_iter().flatten().enumerate() {
            let (Some(o), Some(n), Some(_)) = (
                input["offset"].as_u64(),
                input["bytes"].as_u64(),
                input["why"].as_str(),
            ) else {
                f.push(fault(
                    format!("{at}.inputs[{i}]"),
                    "bad-input",
                    "an input is {offset, bytes, why}",
                ));
                continue;
            };
            for ob in &obs {
                let (Some(first), Some(end)) = (
                    ob["written"]["first"].as_u64(),
                    ob["written"]["end"].as_u64(),
                ) else {
                    continue;
                };
                if o < end && first < o + n {
                    f.push(fault(
                        format!("{at}.inputs[{i}]"),
                        "input-written",
                        "an input the call is said not to write lies inside what it wrote",
                    ));
                }
            }
        }
    }
    for (key, rec) in doc["read_floors"].as_object().into_iter().flatten() {
        let at = format!("read_floors.{key}");
        key_ok(&at, key, rec, &mut f);
        let obs = rec["observations"].as_array().cloned().unwrap_or_default();
        for (i, o) in obs.iter().enumerate() {
            if !floor_passed(&o["run"]) {
                f.push(fault(
                    format!("{at}.observations[{i}]"),
                    "from-a-failed-control",
                    "that run yields nothing: its guard control, or its control where it states \
                     no guard, failed",
                ));
            }
        }
        if let Some(fl) = rec.get("floor") {
            let max = obs
                .iter()
                .flat_map(|o| o["fills"].as_array().cloned().unwrap_or_default())
                .filter_map(|x| x["floor"].as_u64())
                .max();
            if fl["bytes"].as_u64() != max || max.is_none() {
                f.push(fault(
                    format!("{at}.floor"),
                    "floor-disagrees-with-observation",
                    "the floor is the largest any fill found",
                ));
            }
            if rec.get("size").is_some() {
                f.push(fault(
                    &at,
                    "floor-called-size",
                    "a read floor is never a size",
                ));
            }
        }
    }
    for (key, rec) in doc["void"].as_object().into_iter().flatten() {
        let at = format!("void.{key}");
        key_ok(&at, key, rec, &mut f);
        for k in rec.as_object().into_iter().flatten().map(|(k, _)| k) {
            if !VOID_KEYS.contains(&k.as_str()) {
                f.push(fault(
                    format!("{at}.{k}"),
                    "void-carries-a-number",
                    "a void result carries its reason and where it is in the log, never a number \
                     drawn from it",
                ));
            }
        }
        for (i, r) in rec["runs"].as_array().into_iter().flatten().enumerate() {
            for k in r.as_object().into_iter().flatten().map(|(k, _)| k) {
                if !VOID_RUN_KEYS.contains(&k.as_str()) {
                    f.push(fault(
                        format!("{at}.runs[{i}].{k}"),
                        "void-carries-a-number",
                        "a void result carries no number",
                    ));
                }
            }
            if r["reason"].as_str().is_none_or(str::is_empty) {
                f.push(fault(
                    format!("{at}.runs[{i}]"),
                    "void-without-reason",
                    "void says why",
                ));
            }
        }
    }
    for (key, rec) in doc["steps"].as_object().into_iter().flatten() {
        let at = format!("steps.{key}");
        key_ok(&at, key, rec, &mut f);
        validate_steps(&at, rec, &runs, &mut f);
    }
    f.extend(crate::validate::padding_faults(doc));
    f
}

/// A stepped record (ABI-55): its keys, and its changes recomputed from its dumps. ⚠ It holds offsets,
/// bytes and steps, never what a byte is: any other key is refused as a field named.
fn validate_steps(at: &str, rec: &Value, runs: &Map<String, Value>, f: &mut Vec<Fault>) {
    let keys = |v: &Value, allowed: &[&str], here: &str, f: &mut Vec<Fault>| {
        for k in v.as_object().into_iter().flatten().map(|(k, _)| k) {
            if !allowed.contains(&k.as_str()) {
                f.push(fault(
                    format!("{here}.{k}"),
                    "field-named",
                    "a stepped record holds offsets, bytes and steps; what a byte is, and its \
                     name, are a person's, in names/",
                ));
            }
        }
    };
    keys(rec, STEP_REC_KEYS, at, f);
    let obs = rec["observations"].as_array().cloned().unwrap_or_default();
    if obs.is_empty() {
        f.push(fault(
            at,
            "no-observations",
            "a stepped record is its observations",
        ));
    }
    for (i, o) in obs.iter().enumerate() {
        let here = format!("{at}.observations[{i}]");
        keys(o, STEP_OBS_KEYS, &here, f);
        let run = o["run"].as_str().and_then(|r| runs.get(r));
        let tag = o["tag"].as_str().unwrap_or("");
        if run.is_none_or(|r| r["stepped"][tag]["passed"].as_bool().is_none()) {
            f.push(fault(
                &here,
                "from-a-failed-control",
                "an observation from no listed run, or from one that states no verdict for this \
                 tag's control steps",
            ));
        }
        let steps = o["steps"].as_array().cloned().unwrap_or_default();
        let mut bytes = Vec::new();
        for (j, s) in steps.iter().enumerate() {
            let there = format!("{here}.steps[{j}]");
            keys(s, STEP_KEYS, &there, f);
            for (k, c) in s["changed"].as_array().into_iter().flatten().enumerate() {
                keys(c, CHANGE_KEYS, &format!("{there}.changed[{k}]"), f);
            }
            // The wait is the payload's clock's, or none: never the host's batched receive time.
            let from_clock = match (s["clock"]["start"].as_u64(), s["clock"]["end"].as_u64()) {
                (Some(a), Some(b)) if b >= a => json!((b - a) / 1000),
                _ => Value::Null,
            };
            if s.get("waited_ms").is_some_and(|w| *w != from_clock) {
                f.push(fault(
                    format!("{there}.waited_ms"),
                    "wait-without-clock",
                    "a step's waited_ms is its clock's span in thousands, or null without a clock",
                ));
            }
            let dump = s["dump"].as_str().and_then(parse_hex_string);
            let rc = s["rc"]
                .as_str()
                .and_then(|r| r.strip_prefix("0x"))
                .and_then(hex32);
            match (dump, rc) {
                (Some(dump), Some(rc)) if Some(dump.len() as u64) == o["bytes"].as_u64() => bytes
                    .push(StepBytes {
                        control: s["kind"] == "control",
                        rc,
                        dump,
                    }),
                _ => f.push(fault(
                    &there,
                    "bad-step",
                    "a step is its rc, 0x and eight hex digits, and a dump of the observation's \
                     bytes",
                )),
            }
        }
        if bytes.len() != steps.len() || steps.first().is_none_or(|s| s["kind"] != "control") {
            if !steps.is_empty() && steps[0]["kind"] != "control" {
                f.push(fault(
                    &here,
                    "bad-step",
                    "the first step is a control, which every step is compared with",
                ));
            }
            continue;
        }
        let (without, changed) = compare_steps(&bytes);
        let agrees = o["without_input"] == json!(without)
            && steps
                .iter()
                .zip(&changed)
                .all(|(s, c)| s["changed"] == c.as_ref().map_or(Value::Null, |c| json!(c)));
        if !agrees {
            f.push(fault(
                &here,
                "changes-disagree-with-dumps",
                "the bytes a step changed, and those that changed with nothing done, are what its \
                 dump and the reference's show",
            ));
        }
    }
}

// What the names checker and the generator see of a console's run (contradictions, overlay) is
// atlas-choices' `measured`, the reading half, never here.

/// A run's own provenance stamp (orbsdk ORB-91), checked against its record: the harness commit,
/// the package and the title must be what the record says, and the firmware must be the reference
/// firmware's row (`crate::firmware`). ⚠ The stamp names the package STEM; the file on the console adds the deploy minute and
/// date, so the record's package must begin with it rather than equal it.
fn stamp(
    lines: &[&Line],
    record: &Value,
    rows: &[atlas_shared::firmware::Row],
    row: &atlas_shared::firmware::Row,
) -> Result<Value, String> {
    let mut out = Map::new();
    for line in lines {
        let Entry::Text(text) = &line.entry else {
            return Err(format!("line {}: not a stamp", line.number));
        };
        if let Some(v) = scan(text, "commit {}   package {}   title {}") {
            let (commit, package, title) = (v[0].trim(), v[1].trim(), v[2].trim());
            let named = record["harness"]["commit"].as_str().unwrap_or("");
            // A dirty build is not its commit: the record says `-dirty` too, or they disagree.
            if commit != named {
                return Err(format!(
                    "the stamp says commit {commit} and the record says {named}"
                ));
            }
            let package_named = record["package"].as_str().unwrap_or("");
            if !package_named.starts_with(package) {
                return Err(format!(
                    "the stamp says package {package} and the record's {package_named:?} does not \
                     begin with it"
                ));
            }
            if record["title"].as_str() != Some(title) {
                return Err(format!(
                    "the stamp says title {title} and the record says {}",
                    record["title"]
                ));
            }
            out.insert("commit".into(), json!(commit));
            out.insert("package".into(), json!(package));
            out.insert("title".into(), json!(title));
        } else if let Some(v) = scan(text, "firmware {} (0x{}), rc {}") {
            // ⚠ Held to the reference row, not to the record: a directory run's record copies its
            // firmware from this very line. The record is held to the reference by the caller, so
            // the two agree once both pass (ABI-90).
            let firmware = v[0].trim();
            let stamped = atlas_shared::firmware::row_of_stamp(rows, firmware, v[1].trim())?;
            if stamped != row {
                return Err(format!(
                    "the stamp says firmware {firmware}, the row of {}, and the record names the \
                     row of {}",
                    stamped.firmware, row.firmware
                ));
            }
            out.insert("firmware".into(), json!(firmware));
            out.insert("sw_version".into(), json!(format!("0x{}", v[1].trim())));
            out.insert("rc".into(), json!(v[2].trim()));
            out.insert(
                "read_as".into(),
                atlas_shared::firmware::sw_version_reading(),
            );
        } else if scan(text, "sdk 0x{}, rc {}").is_some() {
            // decision-29 §5: held to the record's `sdk` by `sdk_agrees`, and kept as `runs[].sdk`.
        } else if let Some(neo) = stamped_neo(&[(*line).clone()])? {
            // ABI-114 AC5: the record's `console` is held to it by `sdk_agrees`; the answer is kept.
            out.insert("neo".into(), json!(neo.shown()));
        } else if let Some(v) = scan(text, "firmware UNKNOWN: {}") {
            return Err(format!(
                "the stamp could not read the firmware ({}), so nothing holds the run to the \
                 reference firmware {} (decision-23)",
                v[0].trim(),
                atlas_shared::measured::REFERENCE
            ));
        } else {
            return Err(format!(
                "line {}: a stamp line this tool does not know",
                line.number
            ));
        }
    }
    if !out.contains_key("commit") {
        return Err("a stamp without its commit line".into());
    }
    Ok(Value::Object(out))
}
