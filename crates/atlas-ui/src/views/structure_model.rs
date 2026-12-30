//! ATL-55.9: what the Structures and Module state workspaces draw of a structure, made from
//! atlas-api's answers: its byte map's cells and its field table's rows (what the code does at
//! each field, in words), its steps' labels, rows, questions and evidence, and the result's lines
//! with what is folded on screen. Pure functions of plain data, so each rule is tested apart from
//! egui.

use std::collections::BTreeSet;

use atlas_api::{
    FieldGoes, FieldUse, Layout, LayoutAccess, Origin, StepItem, StepKind, StepList, StepState,
};

use crate::atoms::Mark;
use crate::blocks::{ByteCell, CellMark, EvidenceItem, FieldRow, RowMark, RowState, StepRow};
use crate::theme::SourceKind;

/// A span of bytes, `[start, end)`.
pub type Span = (u64, u64);

/// The bytes a structure's fields take: each field from its offset to the next one's (the last to
/// the structure's size), in offset order.
pub fn spans(offsets: &[u64], size: u64) -> Vec<Span> {
    let mut sorted: Vec<u64> = offsets.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
        .iter()
        .enumerate()
        .map(|(k, o)| (*o, sorted.get(k + 1).copied().unwrap_or(size.max(*o))))
        .collect()
}

/// How many bytes an API structure's map holds: the grid's cells that are bytes (its last row is
/// padded with blanks).
pub fn layout_size(l: &Layout) -> u64 {
    l.grid
        .iter()
        .flat_map(|r| &r.cells)
        .filter(|c| !c.symbol.trim().is_empty())
        .count() as u64
}

/// The fields' spans of an API structure.
pub fn layout_spans(l: &Layout) -> Vec<Span> {
    let offsets: Vec<u64> = l.fields.iter().map(|f| f.offset).collect();
    spans(&offsets, layout_size(l))
}

fn touches(a: &LayoutAccess, (s, e): Span) -> bool {
    a.offset < e && a.offset + a.width.max(1) > s
}

/// Whether any measured access touches `span`.
pub fn touched(accesses: &[LayoutAccess], span: Span) -> bool {
    accesses.iter().any(|a| touches(a, span))
}

/// A byte's offset as a map labels it: `+4`, or `+c` in hex.
pub fn offset_label(o: u64, hex: bool) -> String {
    if hex {
        format!("+{o:x}")
    } else {
        format!("+{o}")
    }
}

/// The cells of a map of `size` bytes: each byte's mark from `symbol` (`R`, `W`, `0`, `·`), its
/// field by `spans`, untouched where no access touches its field; `step` outlined, `changed`
/// green.
pub fn cells(
    size: u64,
    symbol: impl Fn(u64) -> char,
    spans: &[Span],
    accesses: &[LayoutAccess],
    step: Option<Span>,
    changed: &[Span],
    hex: bool,
) -> Vec<ByteCell> {
    let inside = |b: u64, (s, e): Span| s <= b && b < e;
    (0..size)
        .map(|b| {
            let field = spans.iter().position(|s| inside(b, *s)).unwrap_or(0);
            let untouched = spans.get(field).is_none_or(|s| !touched(accesses, *s));
            let mark = if changed.iter().any(|s| inside(b, *s)) {
                CellMark::Changed
            } else if step.is_some_and(|s| inside(b, s)) {
                CellMark::Outlined
            } else {
                CellMark::Plain
            };
            ByteCell {
                label: offset_label(b, hex),
                ch: symbol(b),
                field,
                untouched,
                mark,
            }
        })
        .collect()
}

/// An API structure's map.
pub fn layout_cells(l: &Layout, step: Option<Span>, changed: &[Span]) -> Vec<ByteCell> {
    let symbols: Vec<char> = l
        .grid
        .iter()
        .flat_map(|r| &r.cells)
        .map(|c| c.symbol.chars().next().unwrap_or(' '))
        .collect();
    cells(
        layout_size(l),
        |b| symbols.get(b as usize).copied().unwrap_or('·'),
        &layout_spans(l),
        &l.accesses,
        step,
        changed,
        false,
    )
}

fn verb(access: &str) -> &'static str {
    match access {
        "read" => "read",
        "zero" => "zeroed",
        "clear" => "cleared",
        _ => "written",
    }
}

/// What the code does at `span`, in words (board `Structures`): `read as 4 bytes`, `read as 8 bytes
/// at +8, written as 8 bytes at +16`, with where its value goes (`passed to sceTinyTakesMode`); a
/// span nothing touches is filler, or a gap no code touches.
pub fn does(span: Span, accesses: &[LayoutAccess], uses: &[FieldUse], filler: bool) -> String {
    let inside: Vec<&LayoutAccess> = accesses.iter().filter(|a| touches(a, span)).collect();
    if inside.is_empty() {
        return if filler {
            "nothing: filler".into()
        } else {
            "no code touches it".into()
        };
    }
    let mut seen: Vec<(String, u64, u64)> = Vec::new();
    let taken = inside.iter().any(|a| a.access == "address");
    let inside: Vec<&&LayoutAccess> = inside.iter().filter(|a| a.access != "address").collect();
    if inside.is_empty() {
        return "its address is taken".into();
    }
    for a in &inside {
        let k = (verb(&a.access).to_string(), a.width, a.offset);
        if !seen.contains(&k) {
            seen.push(k);
        }
    }
    let one_place = seen.iter().all(|(_, _, o)| *o == span.0);
    let mut parts: Vec<String> = seen
        .iter()
        .map(|(v, w, o)| {
            if one_place {
                format!("{v} as {w} bytes")
            } else {
                format!("{v} as {w} bytes at +{o}")
            }
        })
        .collect();
    parts.dedup();
    if taken {
        parts.push("its address taken".into());
    }
    let mut out = parts.join(", ");
    if inside.iter().all(|a| a.read.is_some()) {
        out.push_str(" in the code; no run saw it");
    }
    let mut to: Vec<String> = Vec::new();
    for u in uses
        .iter()
        .filter(|u| span.0 <= u.offset && u.offset < span.1)
    {
        if let FieldGoes::Passed { function, .. } = &u.goes {
            if !to.contains(function) {
                to.push(function.clone());
            }
        }
    }
    if !to.is_empty() {
        out.push_str(&format!(", passed to {}", to.join(" and ")));
    }
    out
}

/// An API structure's field table: each field at its offset, its bytes to the next, its
/// declaration as the header writes it (an array `uint8_t unmeasured0[4]`), what the code does
/// there; `step` the row outlined, `changed` those green.
pub fn layout_rows(l: &Layout, step: Option<Span>, changed: &[Span]) -> Vec<FieldRow> {
    let spans = layout_spans(l);
    let mut fields = l.fields.clone();
    fields.sort_by_key(|f| f.offset);
    fields
        .iter()
        .zip(&spans)
        .map(|(f, span)| FieldRow {
            offset: hex_offset(f.offset),
            bytes: (span.1 - span.0).to_string(),
            decl: declaration(&f.ty, &f.name),
            dim: false,
            note: does(*span, &l.accesses, &l.uses, f.filler),
            mark: if changed.contains(span) {
                RowMark::New
            } else if step.is_some_and(|s| s.0 <= span.0 && span.1 <= s.1) {
                RowMark::Now
            } else {
                RowMark::Plain
            },
        })
        .collect()
}

/// A field as C declares it: `uint8_t unmeasured0[4]` of the type `uint8_t[4]` (or `int [11]`),
/// else `int32_t mode`.
pub fn declaration(ty: &str, name: &str) -> String {
    match ty.split_once('[') {
        Some((base, count)) => format!("{} {name}[{}", base.trim(), count.trim()),
        None if ty.is_empty() => name.to_string(),
        None => format!("{ty} {name}"),
    }
}

/// The offset words of a table's row: `+0x04`.
pub fn hex_offset(o: u64) -> String {
    format!("+0x{o:02x}")
}

/// A step's span of bytes, where it is about some.
pub fn step_span(s: &StepItem) -> Option<Span> {
    let o = s.offset?;
    Some((o, o + s.size.unwrap_or(1).max(1)))
}

/// A step's label as the step list says it (board `Structures`): `Name`, `Size`, `Bytes +0 to +4`,
/// `Field +4`, `Ready`.
pub fn step_label(s: &StepItem) -> String {
    match s.kind {
        StepKind::Structure => "Name".into(),
        StepKind::Size => "Size".into(),
        StepKind::Filler => match step_span(s) {
            Some((a, b)) => format!("Bytes +{a} to +{b}"),
            None => "Bytes".into(),
        },
        StepKind::Field => match s.offset {
            Some(o) => format!("Field +{o}"),
            None => "Field".into(),
        },
        StepKind::Same => "Same layout elsewhere".into(),
        StepKind::Ready => "Ready".into(),
        StepKind::Range => "Range".into(),
        StepKind::Bind => "Handed out".into(),
        StepKind::Done => "Done".into(),
        _ => crate::words::plain(&s.label),
    }
}

/// The question a step asks, in plain words (rule 3).
pub fn question(s: &StepItem) -> String {
    match s.kind {
        StepKind::Structure => "What is this structure called?".into(),
        StepKind::Size => "How many bytes is it?".into(),
        StepKind::Field => match s.offset {
            Some(o) => format!("What is the field at +{o}?"),
            None => "What is this field?".into(),
        },
        StepKind::Filler => match step_span(s) {
            Some((a, b)) if s.proposal.is_some() => {
                format!("Bytes +{a} to +{b}: one field or two?")
            }
            Some((a, b)) => format!("What are bytes +{a} to +{b}?"),
            None => "What are these bytes?".into(),
        },
        StepKind::Same => "Is it one structure with these?".into(),
        StepKind::Ready => "Is it ready?".into(),
        _ => format!("{}?", step_label(s)),
    }
}

/// The step list's key of a structure's step, as the viewer's own state keeps a skip: its
/// subject, kind and offset.
pub fn step_key(subject: &str, s: &StepItem) -> String {
    format!(
        "structure:{subject}:{:?}:{}",
        s.kind,
        s.offset.unwrap_or(u64::MAX)
    )
}

/// Whether a step is still to do.
pub fn open(s: &StepItem) -> bool {
    s.state != StepState::Done
}

/// The next step (rule 3): the current where it is open, not skipped and not waiting; else the
/// first such; else ready while it is open; else the first waiting.
pub fn next_step(list: &StepList, subject: &str, skipped: &BTreeSet<String>) -> Option<usize> {
    let mine = |s: &StepItem| {
        open(s)
            && s.state != StepState::Waiting
            && s.kind != StepKind::Ready
            && !skipped.contains(&step_key(subject, s))
    };
    if let Some(c) = list
        .current
        .filter(|c| list.steps.get(*c).is_some_and(mine))
    {
        return Some(c);
    }
    list.steps
        .iter()
        .position(mine)
        .or_else(|| {
            list.steps
                .iter()
                .position(|s| s.kind == StepKind::Ready && open(s))
        })
        .or_else(|| list.steps.iter().position(open))
}

/// Who says what a done step holds: its first source's kind; the size and a filler no code
/// touches are measured, ready is the person's.
pub fn done_kind(s: &StepItem) -> Option<SourceKind> {
    match s.kind {
        StepKind::Size => Some(SourceKind::Measured),
        StepKind::Ready | StepKind::Done => Some(SourceKind::You),
        _ => s
            .cited
            .first()
            .map(|c| super::step_model::kind_of(Origin::of_kind(&c.kind))),
    }
}

/// What a step's row says it holds, done: the name, `24 bytes`, `int32_t mode`, `filler`.
pub fn done_value(s: &StepItem, untouched: bool) -> String {
    match s.kind {
        StepKind::Size => match s.text.split_whitespace().next() {
            Some(n) if n.parse::<u64>().is_ok() => format!("{n} bytes"),
            _ => crate::words::plain(&s.text),
        },
        StepKind::Field => match s.text.split_once(": ") {
            Some((name, ty)) => declaration(ty, name),
            None => crate::words::plain(&s.text),
        },
        StepKind::Filler if untouched => "filler, no code touches them".into(),
        StepKind::Filler => "filler".into(),
        StepKind::Ready => "yes".into(),
        _ => crate::words::plain(&s.text),
    }
}

/// The step list's rows: each step's label, what it holds or where it stands, who says so.
pub fn rows(
    list: &StepList,
    subject: &str,
    shown: Option<usize>,
    skipped: &BTreeSet<String>,
    accesses: &[LayoutAccess],
) -> Vec<(String, String, RowState, Option<SourceKind>)> {
    list.steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let state = if Some(i) == shown {
                RowState::Now
            } else {
                match s.state {
                    StepState::Done => RowState::Done,
                    _ if skipped.contains(&step_key(subject, s)) => RowState::Skipped,
                    StepState::Waiting => RowState::Waiting,
                    StepState::Unsourced => RowState::Unsourced,
                    _ => RowState::Todo,
                }
            };
            let untouched = step_span(s).is_some_and(|sp| !touched(accesses, sp));
            let value = match state {
                RowState::Done => done_value(s, untouched),
                RowState::Now => "now".into(),
                RowState::Skipped => "skipped by you · go to it".into(),
                RowState::Waiting if s.kind == StepKind::Size => {
                    format!("{} · a console run would say", done_value(s, false))
                }
                RowState::Waiting => "waiting for a measurement".into(),
                RowState::Unsourced => "written, no source yet: a save refuses it".into(),
                RowState::Todo => "not yet".into(),
            };
            let kind = (state == RowState::Done).then(|| done_kind(s)).flatten();
            (step_label(s), value, state, kind)
        })
        .collect()
}

/// The rows as the StepList block takes them.
pub fn step_rows(rows: &[(String, String, RowState, Option<SourceKind>)]) -> Vec<StepRow<'_>> {
    rows.iter()
        .map(|(label, value, state, kind)| StepRow {
            label,
            value,
            state: *state,
            kind: *kind,
        })
        .collect()
}

/// An access in a sentence (board `Structures`): `A 4-byte read at +4.`; where only the code was
/// read making it, with where and through which calls.
pub fn access_sentence(a: &LayoutAccess) -> String {
    let what = match a.access.as_str() {
        "read" => "read",
        "zero" => "write of zero",
        "clear" => "clear",
        _ => "write",
    };
    let article = if a.width == 8 || a.width == 11 || a.width == 18 {
        "An"
    } else {
        "A"
    };
    let read = a.read.as_ref().map(|r| format!(", {r}"));
    let read = read.unwrap_or_default();
    format!("{article} {}-byte {what} at +{}{read}.", a.width, a.offset)
}

/// Where an access is seen: the image, and the instruction.
pub fn place(image: &str, at: Option<u64>) -> String {
    match at {
        Some(at) if !image.is_empty() => format!("{image}, {at:#x}"),
        Some(at) => format!("{at:#x}"),
        None => image.to_string(),
    }
}

/// What bears on a step of an API structure (board `Structures`): each access to its bytes, where
/// each value goes, the log strings printing it, and the other types that fit as well.
pub fn evidence(l: &Layout, s: &StepItem) -> Vec<EvidenceItem> {
    let measured = Some(SourceKind::Measured);
    let mut out = Vec::new();
    let Some(span) = step_span(s) else {
        return match s.kind {
            StepKind::Ready => vec![EvidenceItem {
                kind: Some(SourceKind::You),
                text: "Ready is a judgement, so the evidence is the checklist.".into(),
                ..EvidenceItem::default()
            }],
            StepKind::Size => l
                .accesses
                .iter()
                .max_by_key(|a| a.offset + a.width)
                .map(|a| EvidenceItem {
                    kind: measured,
                    text: format!(
                        "{} is the furthest byte any code touches{}. A larger real size cannot \
                         be ruled out.",
                        a.offset + a.width,
                        a.read
                            .as_ref()
                            .map(|r| format!(", {r}"))
                            .unwrap_or_default()
                    ),
                    place: "an extent, not a sizeof".into(),
                    ..EvidenceItem::default()
                })
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
    };
    for a in l.accesses.iter().filter(|a| touches(a, span)) {
        out.push(EvidenceItem {
            kind: measured,
            text: access_sentence(a),
            place: place(&l.image, a.at),
            jump: a.at.is_some() && l.of.is_some(),
            hover: None,
        });
    }
    for u in l
        .uses
        .iter()
        .filter(|u| span.0 <= u.offset && u.offset < span.1)
    {
        let text = match &u.goes {
            FieldGoes::Passed { function, argument } => format!(
                "The value read goes to {} of {function}.",
                crate::words::argument(*argument)
            ),
            FieldGoes::Printed { word, .. } if !word.is_empty() => {
                format!("A log string of the image calls it {word}.")
            }
            FieldGoes::Printed { .. } => "A log string of the image prints it.".into(),
        };
        let place = match &u.goes {
            FieldGoes::Printed { .. } => format!("a string in {}", l.image),
            _ => place(&l.image, u.at),
        };
        out.push(EvidenceItem {
            kind: measured,
            text,
            place,
            jump: false,
            hover: match &u.goes {
                FieldGoes::Printed { text, .. } => Some(text.clone()),
                _ => None,
            },
        });
    }
    if let Some(p) = &s.proposal {
        for ty in &p.also {
            out.push(EvidenceItem {
                kind: measured,
                text: format!("{ty} fits the access as well."),
                place: "an access does not show the sign".into(),
                ..EvidenceItem::default()
            });
        }
    }
    if out.is_empty() && s.kind == StepKind::Filler {
        out.push(EvidenceItem {
            kind: measured,
            text: "No code touches these bytes.".into(),
            place: format!("every access in {}", l.image),
            ..EvidenceItem::default()
        });
    }
    out
}

/// Why a step stands where it does, in the card's words (board `Structures`): what the accesses
/// show of it.
pub fn reason(l: &Layout, s: &StepItem) -> String {
    let Some(span) = step_span(s) else {
        return match s.kind {
            StepKind::Ready => "Every field is named or left as filler. You can name a filler \
                                later without moving anything: the layout is already right."
                .into(),
            _ => crate::words::plain(&s.why),
        };
    };
    let inside: Vec<&LayoutAccess> = l.accesses.iter().filter(|a| touches(a, span)).collect();
    match s.kind {
        StepKind::Filler if !inside.is_empty() => {
            let each: Vec<String> = inside
                .iter()
                .map(|a| {
                    format!(
                        "{} {} bytes at +{}",
                        match a.access.as_str() {
                            "read" => "one access reads",
                            _ => "one writes",
                        },
                        a.width,
                        a.offset
                    )
                })
                .collect();
            let whole = inside
                .iter()
                .any(|a| a.offset <= span.0 && a.offset + a.width >= span.1);
            let mut out = capitalise(&each.join(", "));
            out.push('.');
            if !whole {
                out.push_str(&format!(
                    " No code touches all {} as one block.",
                    span.1 - span.0
                ));
            }
            out
        }
        StepKind::Field => {
            let mut out: Vec<String> = inside
                .iter()
                .map(|a| access_sentence(a).trim_end_matches('.').to_string())
                .collect();
            for u in l
                .uses
                .iter()
                .filter(|u| span.0 <= u.offset && u.offset < span.1)
            {
                if let FieldGoes::Passed { function, argument } = &u.goes {
                    out.push(format!(
                        "it flows into {} of {function}",
                        crate::words::argument(*argument)
                    ));
                }
            }
            let mut text = capitalise(&out.join(", and "));
            if !text.is_empty() {
                text.push('.');
            }
            if let Some(p) = &s.proposal {
                for ty in &p.also {
                    text.push_str(&format!(
                        " {ty} also fits: the access alone does not show the sign."
                    ));
                }
            }
            text
        }
        _ => crate::words::plain(&s.why),
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The note under a filler's proposal and its button (board `Structures`): `Two fields, split at
/// +16`.
pub fn split_words(at: &str) -> String {
    format!("Two fields, split at {at}")
}

/// What the result folds on screen (board `Structures`): the `_Static_assert` lines, all of them
/// in the file.
pub const ASSERTS_FOLDED: &str =
    "the _Static_assert lines for size and offsets are folded on screen, all of them in the file";

/// An API structure's definition as the result panel shows it: every line of the header's but the
/// `_Static_assert`s, which are folded into one line saying so; a line not in `before` marked
/// changed, one the step's `trial` takes away marked as about to change.
pub fn result_lines(
    block: &[String],
    before: Option<&[String]>,
    trial: Option<&[atlas_api::DiffLine]>,
) -> Vec<(Mark, String)> {
    let marked = super::step_model::result_lines(block, before, trial, None);
    let mut out = Vec::new();
    let mut folded = false;
    let mut in_assert = false;
    for (mark, line) in marked {
        if line.starts_with("_Static_assert") {
            in_assert = true;
        }
        if in_assert {
            if !folded {
                out.push((Mark::Folded, ASSERTS_FOLDED.to_string()));
                folded = true;
            }
            if line.trim_end().ends_with(");") {
                in_assert = false;
            }
            continue;
        }
        if line.is_empty()
            && out
                .last()
                .is_some_and(|(_, l): &(Mark, String)| l.starts_with("typedef"))
        {
            continue;
        }
        out.push((mark, line));
    }
    out
}

/// What the after-preview shows of a trial: the lines taken away and put in, the `_Static_assert`s
/// left out (the definition's own lines are what the step changes).
pub fn trial_lines(lines: &[atlas_api::DiffLine]) -> Vec<(Mark, String)> {
    use atlas_api::DiffKind;
    lines
        .iter()
        .filter(|l| !l.text.trim_start().starts_with("_Static_assert"))
        .filter(|l| !l.text.trim_start().starts_with('"'))
        .filter_map(|l| match l.kind {
            DiffKind::Removed => Some((Mark::Removed, l.text.replace('\t', "    "))),
            DiffKind::Added => Some((Mark::Added, l.text.replace('\t', "    "))),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn access(offset: u64, width: u64, access: &str) -> LayoutAccess {
        LayoutAccess {
            offset,
            width,
            access: access.into(),
            at: Some(0x64a),
            read: None,
        }
    }

    /// Each field's bytes run to the next one's; the last to the size. The control: an offset
    /// given twice is one field.
    #[test]
    fn a_field_runs_to_the_next() {
        assert_eq!(spans(&[0, 4, 8], 24), vec![(0, 4), (4, 8), (8, 24)]);
        assert_eq!(spans(&[8, 0, 8], 16), vec![(0, 8), (8, 16)]);
    }

    /// An access only the code was read making says so, and through which call, in its sentence and
    /// in its field's row. The control: a run's access, alone and beside it, says nothing of it.
    #[test]
    fn an_access_read_in_the_code_says_so() {
        let said = "read in the code at 0x11 (fn_10), through the call at 0x2; no run saw it";
        let read = LayoutAccess {
            read: Some(said.into()),
            ..access(4, 4, "write")
        };
        let row = |a: &[LayoutAccess]| does((4, 8), a, &[], false);
        assert_eq!(
            access_sentence(&read),
            format!("A 4-byte write at +4, {said}.")
        );
        assert_eq!(
            access_sentence(&access(4, 4, "write")),
            "A 4-byte write at +4."
        );
        let alone = row(std::slice::from_ref(&read));
        assert_eq!(alone, "written as 4 bytes in the code; no run saw it");
        assert_eq!(row(&[access(4, 4, "write"), read]), "written as 4 bytes");
    }

    /// What the code does at a field (board `Structures`): one access as its width, several by
    /// where each is, where the value goes; a span nothing touches is filler. The control: an
    /// access outside the span is not said.
    #[test]
    fn what_the_code_does_is_said_as_the_board_says_it() {
        let a = [
            access(4, 4, "read"),
            access(8, 8, "read"),
            access(16, 8, "write"),
        ];
        assert_eq!("read as 4 bytes", does((4, 8), &a, &[], false));
        assert_eq!(
            "read as 8 bytes at +8, written as 8 bytes at +16",
            does((8, 24), &a, &[], true)
        );
        assert_eq!("nothing: filler", does((0, 4), &a, &[], true));
        let passed = FieldUse {
            offset: 4,
            width: 4,
            at: Some(0x662),
            goes: FieldGoes::Passed {
                function: "sceTinyTakesMode".into(),
                argument: 0,
            },
        };
        assert_eq!(
            "read as 4 bytes, passed to sceTinyTakesMode",
            does((4, 8), &a, &[passed], false)
        );
        assert_eq!(
            "no code touches it",
            does((24, 28), &a, &[], false),
            "control"
        );
    }

    /// A filler's split is asked as one field or two, the accesses inside it said and that none
    /// takes the whole. The control: an access over the whole span does not say so.
    #[test]
    fn a_filler_is_asked_as_one_field_or_two() {
        let l = |accesses: Vec<LayoutAccess>| Layout {
            key: "k".into(),
            name: None,
            block: vec![],
            grid: vec![],
            fields: vec![],
            opaque: false,
            candidates: vec![],
            ready: false,
            unsure: false,
            freebsd: None,
            accesses,
            uses: vec![],
            of: None,
            image: "libSceTiny.sprx".into(),
        };
        let s = StepItem {
            kind: StepKind::Filler,
            label: "bytes +8..+24".into(),
            text: String::new(),
            state: StepState::Current,
            why: String::new(),
            cited: vec![],
            evidence: vec![],
            open: vec![],
            form: true,
            offset: Some(8),
            size: Some(16),
            proposal: None,
        };
        let split = l(vec![access(8, 8, "read"), access(16, 8, "write")]);
        assert_eq!(
            "One access reads 8 bytes at +8, one writes 8 bytes at +16. No code touches all 16 \
             as one block.",
            reason(&split, &s)
        );
        let whole = l(vec![access(8, 16, "read")]);
        assert!(!reason(&whole, &s).contains("No code touches"), "control");
        assert_eq!("Bytes +8 to +24", step_label(&s));
    }

    /// The result folds the `_Static_assert`s into one line saying so, and keeps the rest. The
    /// control: a block with none folds nothing.
    #[test]
    fn the_result_folds_the_asserts() {
        let block: Vec<String> = [
            "struct TinyObject {",
            "\tint32_t mode;  /* +0x04 */",
            "};",
            "typedef struct TinyObject TinyObject;",
            "",
            "_Static_assert(sizeof(TinyObject) == 24,",
            "               \"TinyObject is 24 bytes.\");",
            "_Static_assert(offsetof(TinyObject, mode) == 4,",
            "               \"at 4.\");",
        ]
        .map(String::from)
        .into();
        let lines = result_lines(&block, None, None);
        assert_eq!(5, lines.len(), "{lines:?}");
        assert_eq!((Mark::Folded, ASSERTS_FOLDED.to_string()), lines[4]);
        assert_eq!(4, result_lines(&block[..4], None, None).len(), "control");
    }

    /// A map marks the step's bytes and the last edit's apart, and a field nothing touches is
    /// untouched. The control: no step, nothing outlined.
    #[test]
    fn a_map_marks_the_step_and_the_change() {
        let a = [access(4, 4, "read")];
        let spans = spans(&[0, 4], 8);
        let c = cells(
            8,
            |b| if b < 4 { '·' } else { 'R' },
            &spans,
            &a,
            Some((4, 8)),
            &[],
            false,
        );
        assert!(c[0].untouched && !c[4].untouched);
        assert_eq!(CellMark::Outlined, c[5].mark);
        assert_eq!(CellMark::Plain, c[1].mark);
        let changed = cells(8, |_| 'R', &spans, &a, None, &[(0, 4)], true);
        assert_eq!(CellMark::Changed, changed[2].mark);
        assert_eq!("+2", changed[2].label);
        let none = cells(8, |_| 'R', &spans, &a, None, &[], false);
        assert!(none.iter().all(|x| x.mark == CellMark::Plain), "control");
    }

    /// What is left of an API structure, in the queue's words (board `Structures`). The control:
    /// nothing left says so.
    #[test]
    fn what_is_left_of_a_structure_is_worded() {
        use atlas_api::Left;
        let l = |kind: &str, position: Option<usize>, state: StepState| Left {
            kind: kind.into(),
            position,
            state,
            console: false,
        };
        let tiny = [
            l("size", None, StepState::Waiting),
            l("field", Some(8), StepState::Todo),
            l("field", Some(16), StepState::Todo),
            l("ready", None, StepState::Todo),
        ];
        assert_eq!(
            "left: field +8, field +16, your OK · waits for a measurement: its size",
            crate::words::structure_left(&tiny)
        );
        let unnamed = [
            l("name", None, StepState::Todo),
            l("field", Some(0), StepState::Todo),
            l("field", Some(8), StepState::Todo),
            l("ready", None, StepState::Todo),
        ];
        assert_eq!(
            "left: a name, 2 fields, your OK",
            crate::words::structure_left(&unnamed)
        );
        assert_eq!(
            "left: your OK",
            crate::words::structure_left(&[l("ready", None, StepState::Todo)])
        );
        assert_eq!("nothing left", crate::words::structure_left(&[]), "control");
    }
}
