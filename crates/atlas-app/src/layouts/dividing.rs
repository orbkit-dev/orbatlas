// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Dividing (ps4-abi doc-5 §7.4, decision-21).

use super::*;

use atlas_format::hardware::known::Widths;

/// Where a split is offered: where an access that is neither a clear nor a piece of a copy begins or
/// ends, where a run a console saw written begins or ends, and where a value known without a
/// console's dump shows that a field begins, or ends because one width alone fits it. A named field
/// begins where `check` lets it ([`atlas_choices::begins`]); the part a split leaves behind is
/// filler, which may begin anywhere, and it ends where an access did.
pub fn split_points(m: &Model) -> BTreeSet<u64> {
    let mut out = reached(m);
    for known in m.known.iter().filter(|k| k.proved.is_some()) {
        out.insert(known.offset);
        let width = known.widths.as_ref().and_then(Widths::only);
        out.extend(width.map(|w| known.offset + w));
    }
    out.retain(|p| *p > 0 && *p < m.bytes);
    out
}

/// Where an access that is no clear and no piece of a copy, or a run a console saw written, begins
/// or ends.
fn reached(m: &Model) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    for a in m.accesses.iter().filter(|a| a.is_boundary()) {
        out.insert(a.offset);
        out.insert(a.end());
    }
    for (s, e) in &m.written {
        out.insert(*s);
        out.insert(*e);
    }
    out
}

/// Whether a split at `at` splits a field, and which; else why not, in a sentence.
pub fn split_check(m: &Model, at: u64) -> Result<usize, String> {
    if m.bound.is_none() {
        return Err("name the structure first: a split divides its fields".into());
    }
    let i = field_at(m, at).ok_or_else(|| format!("no field covers byte +{at:#x}"))?;
    let (offset, _) = span(&m.fields[i]).unwrap_or((0, 0));
    if offset == at {
        return Err(format!("a field begins at +{at:#x} already"));
    }
    if !is_filler(&m.fields[i]) {
        return Err(format!(
            "{} is {}, one value: merging it into filler lets it be divided",
            m.fields[i]["name"].as_str().unwrap_or("?"),
            m.fields[i]["type"].as_str().unwrap_or("?")
        ));
    }
    if split_points(m).contains(&at) || ends_a_known_value(m, at) {
        return Ok(i);
    }
    if let Some(known) = m.known.iter().find(|k| k.offset == at) {
        // One that shows a field is a split point, so this is one that does not.
        let why = known.why_not.as_deref().unwrap_or("it shows no field");
        return Err(format!("no split at +{at:#x}: {why}"));
    }
    let clear = m
        .accesses
        .iter()
        .find(|a| a.clear && a.offset <= at && at < a.end());
    Err(match clear {
        Some(c) => format!(
            "no split at +{at:#x}: only the {}-byte clear at +{} ({}) reaches it, and a clear is \
             the evidence of an extent, not a boundary (decision-21)",
            c.width, c.offset, c.at
        ),
        None if m
            .accesses
            .iter()
            .any(|a| a.piece && (a.offset == at || a.end() == at)) =>
        {
            format!(
                "no split at +{at:#x}: only a piece of a copy begins or ends there, and where the \
                 compiler cuts a copy says nothing of the fields"
            )
        }
        None => format!(
            "no split at +{at:#x}: no access begins or ends there, and a named field begins where \
             an access began (decision-21)"
        ),
    })
}

/// Whether a field that begins at a known value may end at `at`: a width that fits what is known.
/// Where more than one fits, none is offered ([`split_points`]), and the person chooses.
fn ends_a_known_value(m: &Model, at: u64) -> bool {
    m.known.iter().any(|k| {
        let width = at.checked_sub(k.offset).filter(|w| *w > 0);
        let widths = k.widths.as_ref();
        width.is_some_and(|w| widths.is_some_and(|fit| fit.allow(w)))
    })
}

/// The fields with the one under `at` split there, into two runs of filler.
pub fn split(m: &Model, at: u64) -> Result<Vec<Value>, String> {
    let i = split_check(m, at)?;
    let (offset, end) = span(&m.fields[i]).unwrap_or((0, 0));
    let mut fields = m.fields.clone();
    let by = if reached(m).contains(&at) {
        "an access begins or ends"
    } else {
        "a field at a known value begins or ends"
    };
    let mut left = fields[i].clone();
    left["type"] = json!(format!("uint8_t[{}]", at - offset));
    fields[i] = left;
    fields.insert(
        i + 1,
        filler(
            at,
            end - at,
            format!(
                "bytes {at}..{} split off where {by}; no type measured for them",
                end - 1
            ),
        ),
    );
    Ok(fields)
}

/// The fields with field `i` and the next merged into one run of filler.
pub fn merge(m: &Model, i: usize) -> Result<Vec<Value>, String> {
    let (Some((offset, _)), Some((_, end))) = (
        m.fields.get(i).and_then(span),
        m.fields.get(i + 1).and_then(span),
    ) else {
        return Err("a merge joins a field with the next, and this one has none after it".into());
    };
    let mut fields = m.fields.clone();
    fields.splice(
        i..i + 2,
        [filler(
            offset,
            end - offset,
            format!(
                "bytes {offset}..{} merged: no type chosen for them",
                end - 1
            ),
        )],
    );
    Ok(fields)
}
