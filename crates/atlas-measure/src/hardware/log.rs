// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The log: a console run's klog lines, read into entries, with the stamps and the header that say
//! what ran.

use super::*;

/// One `sce.*` line, parsed. `Text` is a line whose data this tool does not read as a number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Extent {
        rc: [i64; 2],
        first: u64,
        end: u64,
        /// The buffer's size, which the line carries since ps4-abi ABI-102. `None` on an older line.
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
        /// Each byte; `None` for the four a masked user id stands for (decision-14).
        bytes: Vec<Option<u8>>,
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
    /// The probe a ps4-abi search ran with, the first line of each fill (ps4-abi ABI-93), and the input
    /// `[from, to)` the runtime set before arming the guard, when it set one (ps4-abi ABI-102).
    ProbeUsed {
        fill: u8,
        probe: String,
        input: Option<(u64, u64)>,
    },
    /// A stepped run's prompt, printed before the step's wait (ps4-abi ABI-55): the table's step as the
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

pub(super) fn num(s: &str) -> Option<u64> {
    s.trim().parse().ok()
}

pub(super) fn signed(s: &str) -> Option<i64> {
    s.trim().parse().ok()
}

/// The host process's SDK a run's stamp printed (`sdk 0x<hex>, rc <rc>`, ps4-abi decision-29 §5), when it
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

/// What a run's stamp said of `sceKernelIsNeoMode` (ps4-abi ABI-114 AC5).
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

    /// As `measured/<platform>/hardware` keeps it in a run's `stamp.neo`.
    pub fn shown(self) -> String {
        match self {
            Neo::Answer(v) => format!("0x{v:08x}"),
            Neo::Unresolved => "unresolved".into(),
        }
    }
}

/// The stamp's `neo 0x<hex>` or `neo unresolved` line, where the run printed one: `Ok(None)` for a
/// run from before it (ps4-abi ABI-114 AC5). More than one, or an answer that is not a hex word, is refused.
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

/// Which of a run's two headers its record's stamp is read from (ps4-abi ABI-126): the stamp lines after
/// `run.begin`, or the same lines again after `run.close`, just before `run.end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Header {
    Opening,
    Closing,
}

impl Header {
    /// As a directory run's record keeps it in `header`. Absent means opening: every run before
    /// ps4-abi ABI-126 had only that one.
    pub fn as_str(self) -> &'static str {
        match self {
            Header::Opening => "opening",
            Header::Closing => "closing",
        }
    }
}

/// A run's lines with the stamps of one header only (ps4-abi ABI-126), and which. Since ps4-abi ABI-126 the runtime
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

/// A run record's `sdk` against its stamp (ps4-abi decision-29 §5): both absent, or both the same value.
/// And its `console` against the stamp's `neo` line where it has one (ps4-abi ABI-114 AC5): the model that
/// answer names, which the record must carry. Without the line, `console` is the person's word.
pub(super) fn sdk_agrees(doc: &Value, lines: &[Line], platform: &str) -> Result<(), String> {
    // What the answer names is a model of PS4; a PS5 that gives one is none of them.
    if let Some(neo) = stamped_neo(lines)?.filter(|_| platform == DEFAULT_PLATFORM) {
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

pub(super) fn entry(data: &str) -> Result<Entry, String> {
    let bad = |what: &str| format!("{what} does not parse: {data:?}");
    // Since ps4-abi ABI-102 the line carries the buffer's size; the shape before it does not.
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
    // ps4-abi ABI-55: ps4abi.h's PS4ABI_STEP_PROMPT and PS4ABI_STEP_READ.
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
            let bytes =
                atlas_format::hardware::parse_dump(rest).ok_or_else(|| bad("a dump line"))?;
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
        if !is_clock(stamp) {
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
        out.push(line_of(number, &body)?);
    }
    Ok(out)
}

/// Every line of a run's klog, by what its record says of it: the program's own `mark`, or the
/// harness's as the log of its platform has it.
pub fn parse_of(record: &Value, text: &str) -> Result<Vec<Line>, String> {
    let ps5 = record["platform"] == "ps5";
    match record["mark"].as_str() {
        Some(mark) if ps5 => no_tag(text).and_then(|()| parse_marked(text, mark)),
        Some(mark) => parse_marked(text, mark),
        None if ps5 => parse_untagged(text),
        None => parse(text),
    }
}

/// [`parse`] of a PS5's klog, which has no tag before a program's line (atl-107.120): each line
/// begins with the harness's mark, a run's marker or the stamp, with or without the time. A line with
/// the tag `<118>` is refused: on a PS5 it stands before the lines of other processes.
pub fn parse_untagged(text: &str) -> Result<Vec<Line>, String> {
    no_tag(text)?;
    printed(text, UNTAGGED_MARK, &["stamp ", "run."])
}

/// Refuses a PS5's klog that has the tag `<118>` anywhere in a line. The line is not repeated, because
/// it may be another process's.
fn no_tag(text: &str) -> Result<(), String> {
    match text.lines().position(|l| l.contains("<118>")) {
        None => Ok(()),
        Some(at) => Err(format!(
            "line {}: it has the tag <118>, which a PS5's log puts before the lines of other processes",
            at + 1
        )),
    }
}

/// Every line of a program whose tags begin with `mark`, `ime.` for one (atl-107.119): its own lines
/// as it printed them, with or without the time and the level the console's log puts before each.
/// Such a log has text alone. A row of a dump is refused: the cut masks a user id in one by the
/// harness's own mark.
pub fn parse_marked(text: &str, mark: &str) -> Result<Vec<Line>, String> {
    let lines = printed(text, mark, &["stamp "])?;
    let text = |l: &&Line| matches!(l.entry, Entry::Text(_));
    match lines.iter().find(|l| !text(l)) {
        None => Ok(lines),
        Some(line) => Err(format!(
            "line {}: a log with a mark of its own holds text, and no dump or extent",
            line.number
        )),
    }
}

/// The lines of `text`, each of which begins with `mark`, which its tag lacks, or with one of `kept`,
/// after the time and the tag a console's log may put before it.
fn printed(text: &str, mark: &str, kept: &[&str]) -> Result<Vec<Line>, String> {
    let mut out = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let number = i + 1;
        let rest = match raw.split_once(' ') {
            Some((clock, rest)) if is_clock(clock) => rest,
            _ => raw,
        };
        let rest = rest.strip_prefix("<118>").unwrap_or(rest);
        let body = match rest.strip_prefix(mark) {
            Some(body) => body,
            None if kept.iter().any(|k| rest.starts_with(k)) => rest,
            None => return Err(format!("line {number}: not a {mark} line")),
        };
        out.push(line_of(number, body)?);
    }
    Ok(out)
}

/// Whether `mark` is what a program's tags may begin with: a word and a full stop, and none the
/// harness or a run's markers have.
pub(super) fn is_mark(mark: &str) -> bool {
    let word = mark.strip_suffix('.').unwrap_or("");
    !word.is_empty()
        && !["sce", "run"].contains(&word)
        && word
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn is_clock(s: &str) -> bool {
    let of_it = |b: u8| b.is_ascii_digit() || b == b':' || b == b'.';
    s.len() == 12 && s.bytes().all(of_it)
}

fn line_of(number: usize, body: &str) -> Result<Line, String> {
    let (tag, data) = body
        .split_once(' ')
        .ok_or_else(|| format!("line {number}: a tag with nothing after it"))?;
    let data = data.split(PROSE).next().unwrap_or("").trim();
    Ok(Line {
        number,
        tag: tag.to_string(),
        entry: entry(data).map_err(|e| format!("line {number}: {e}"))?,
    })
}
