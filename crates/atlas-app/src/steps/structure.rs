// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An API structure's steps (ps4-abi ABI-136.9).

use super::*;

/// The field progress element at `offset` of a layout: `field name at +0x…`.
pub(crate) fn field_element(what: &str) -> Option<u64> {
    let hex = what.strip_prefix("field name at +0x")?;
    u64::from_str_radix(hex, 16).ok()
}

/// The findings lines of a layout in `parts`, about a byte of `[start, end)` where given, as the
/// Evidence tab shows them: by their index in `GET .../layouts/{key}`.
pub(crate) fn items_on(
    items: &[crate::layouts::Item],
    parts: &[crate::layouts::Part],
    span: Option<(u64, u64)>,
) -> Vec<Evidence> {
    items
        .iter()
        .enumerate()
        .filter(|(_, i)| parts.contains(&i.part))
        .filter(|(_, i)| match (span, i.offset) {
            (None, _) => true,
            (Some((s, e)), Some(o)) => s <= o && o < e,
            (Some(_), None) => false,
        })
        .map(|(index, _)| Evidence::Item { index })
        .collect()
}

/// The steps of the layout `m` (an argument's structure, named in names/ and reaching the headers):
/// its structure's name, its measured size, each field, each run of filler to split, the same layout
/// elsewhere to bind, ready. Each rests on the layout's progress elements where progress counts it
/// ([`atlas_generate::progress`], as the site reads it); `items` are its findings as `GET
/// .../layouts/{key}` serves them, and `fields` its field rows.
pub fn of_layout(
    session: &Session,
    marks: &crate::marks::Marks,
    m: &crate::layouts::Model,
    items: &[crate::layouts::Item],
    fields: &[crate::layouts::FieldRow],
) -> Steps {
    let key = &m.keys[0];
    let entry = marks.layout_progress(key, m.bound.as_deref());
    let elements: Vec<&Element> = entry
        .map(|e| e.row.progress.elements.iter().collect())
        .unwrap_or_default();
    let mut steps = vec![name_step(session, m, items), size_step(m, &elements, items)];
    // Each field, and each run of filler, in offset order.
    let points = crate::layouts::split_points(m);
    steps.extend(
        fields
            .iter()
            .map(|row| field_step(m, row, &points, &elements, items)),
    );
    steps.extend(same_step(session, m, items));
    let ready = entry.is_some_and(|e| e.row.ready);
    steps.push(ready_step(entry, items));
    let (group, percent) = entry.map_or((Group::Untouched, 0.0), |e| {
        (e.group, e.row.progress.percent())
    });
    list(
        m.bound.clone().unwrap_or_else(|| key.clone()),
        group,
        percent,
        ready,
        steps,
    )
}

/// The structure's name: every other choice hangs on it.
fn name_step(session: &Session, m: &crate::layouts::Model, items: &[crate::layouts::Item]) -> Step {
    use crate::layouts::Part as P;
    let names_entry = session
        .structure_entry(&m.keys[0])
        .map(|i| &session.names()["structures"][i]);
    let sourced = names_entry.is_some_and(|e| crate::layouts::structure_status(e) == '●');
    let mut name = step(
        Kind::Structure,
        "structure",
        m.bound.clone().unwrap_or_else(|| "a name for it".into()),
        match (&m.bound, sourced) {
            (Some(_), true) => State::Done,
            _ => State::Todo,
        },
    );
    name.why = match (&m.bound, sourced) {
        (None, _) => {
            "no structure is bound to this layout: every field hangs on its name, written \
                      into names/ with its source"
                .into()
        }
        (Some(_), false) => "no source backs the structure's name (decision-18)".into(),
        (Some(n), true) => format!("{n}, sourced, in names/"),
    };
    name.evidence = items_on(items, &[P::CarriedOn, P::Same], None);
    name.cited = names_entry
        .map(|e| crate::cite::cited(e, session.freebsd_trees()))
        .unwrap_or_default();
    name
}

/// The size: a measurement settles it. Where none gives one, a reading that cites the length the
/// library hands on with the pointer does (atl-107.95), and nothing else typed.
fn size_step(
    m: &crate::layouts::Model,
    elements: &[&Element],
    items: &[crate::layouts::Item],
) -> Step {
    use crate::layouts::Part as P;
    let sizes: Vec<&Element> = elements
        .iter()
        .copied()
        .filter(|e| e.what == "size" || e.what == "console size")
        .collect();
    let open: Vec<Open> = sizes
        .iter()
        .filter(|e| !e.established)
        .map(|e| open_of(e))
        .collect();
    let text = match m.extent {
        Some(b) if m.cited => format!("{b} B (the length handed on with the pointer, as cited)"),
        Some(b) => format!("{b} B (measured)"),
        None => "no extent measured".into(),
    };
    let form = m.extent.is_none() && !m.lengths.is_empty();
    let can = if form {
        "Whoever reads a number handed on with the pointer as its length may cite where it is set"
    } else {
        "Nothing a person types settles it: the structure is declared to what is measured"
    };
    let (state, _, why, _, _) = from_elements(&open, false, false, text.clone(), can);
    let mut size = step(Kind::Size, "size", text, state);
    size.why = why;
    size.form = form;
    if form {
        // A number says nothing of itself: the step stands as it did without one.
        size.why = format!("{}; {}", size.why, m.lengths.join("; "));
    }
    size.elements = sizes.iter().map(|e| e.what.clone()).collect();
    size.open = open;
    size.evidence = items_on(items, &[P::Extent, P::Callers], None);
    size
}

/// A field's step, or a run of filler's, with the split `points` inside it.
fn field_step(
    m: &crate::layouts::Model,
    row: &crate::layouts::FieldRow,
    points: &std::collections::BTreeSet<u64>,
    elements: &[&Element],
    items: &[crate::layouts::Item],
) -> Step {
    use crate::layouts::Part as P;
    let (offset, end) = m
        .fields
        .get(row.index)
        .and_then(crate::layouts::span)
        .unwrap_or((row.offset, row.offset + 1));
    let inside: Vec<&Element> = elements
        .iter()
        .copied()
        .filter(|e| field_element(&e.what).is_some_and(|o| offset <= o && o < end))
        .collect();
    let open: Vec<Open> = inside
        .iter()
        .filter(|e| !e.established)
        .map(|e| open_of(e))
        .collect();
    let mut s = if row.filler {
        filler_step(row, points, &m.known, offset, end)
    } else {
        let named = row.name_status == '●' && row.type_status != '✗';
        let mut s = step(
            Kind::Field,
            format!("field +{offset}"),
            format!("{}: {}", row.name, row.ty),
            if named && open.is_empty() && row.faults.is_empty() {
                State::Done
            } else {
                State::Todo
            },
        );
        s.why = if !row.faults.is_empty() {
            format!("check refuses it: {}", row.faults.join(", "))
        } else if named && open.is_empty() {
            "named, typed and sourced".into()
        } else if row.name_status != '●' {
            "a name for it, with its source".into()
        } else {
            "a source for its type".into()
        };
        s
    };
    s.offset = Some(offset);
    s.size = Some(end - offset);
    s.cited = row.cited.clone();
    s.elements = inside.iter().map(|e| e.what.clone()).collect();
    s.open = open;
    s.evidence = items_on(
        items,
        &[P::Accesses, P::Contents, P::Callers, P::Freebsd],
        Some((offset, end)),
    );
    s
}

/// A run of filler `[offset, end)`: to split where an access begins or ends inside it.
fn filler_step(
    row: &crate::layouts::FieldRow,
    points: &std::collections::BTreeSet<u64>,
    known: &[atlas_format::hardware::known::Known],
    offset: u64,
    end: u64,
) -> Step {
    let splits: Vec<String> = points
        .iter()
        .filter(|p| offset < **p && **p < end)
        .map(|p| format!("+{p}"))
        .collect();
    let mut s = step(
        Kind::Filler,
        format!("bytes +{offset}..+{end}"),
        format!("filler {}", row.ty),
        if splits.is_empty() {
            State::Done
        } else {
            State::Todo
        },
    );
    s.why = if splits.is_empty() {
        "no access begins or ends inside: nothing to split until evidence appears".into()
    } else {
        let by = |k: &&atlas_format::hardware::known::Known| {
            k.proved.is_some() && offset < k.offset && k.offset < end
        };
        let known: Vec<String> = known.iter().filter(by).map(|k| k.said()).collect();
        let what = if known.is_empty() {
            "an access begins or ends"
        } else {
            "an access or a known value begins or ends"
        };
        let why = format!(
            "{what} at {}: split there, and name the field",
            splits.join(", ")
        );
        match known.is_empty() {
            true => why,
            false => format!("{why}. {}", known.join(" ")),
        }
    };
    s
}

/// The same layout elsewhere: one object with it, and not bound to its structure yet.
fn same_step(
    session: &Session,
    m: &crate::layouts::Model,
    items: &[crate::layouts::Item],
) -> Option<Step> {
    use crate::layouts::Part as P;
    let record = &session.measured()["structures"][&m.keys[0]];
    let others: Vec<&str> = record["shared_objects"]["with"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w["key"].as_str())
        .filter(|k| !m.keys.iter().any(|b| b == k))
        .collect();
    if m.keys.len() <= 1 && others.is_empty() {
        return None;
    }
    let mut s = step(
        Kind::Same,
        "same layout elsewhere",
        if others.is_empty() {
            format!("bound: {}", m.keys[1..].join(", "))
        } else {
            format!("{}: bind them", others.join(", "))
        },
        if others.is_empty() {
            State::Done
        } else {
            State::Todo
        },
    );
    s.why = if others.is_empty() {
        "every layout one object reaches with it is bound to its structure (decision-22)".into()
    } else {
        "one object reaches these layouts too: a structure bound to them all is one name for \
         one memory (decision-22)"
            .into()
    };
    s.evidence = items_on(items, &[P::Same], None);
    Some(s)
}

/// Ready: the person's judgement, when the rest is done.
fn ready_step(entry: Option<&Entry>, items: &[crate::layouts::Item]) -> Step {
    use crate::layouts::Part as P;
    let ready = entry.is_some_and(|e| e.row.ready);
    let missing: Vec<String> = entry
        .map(|e| e.row.progress.missing().map(|x| x.what.clone()).collect())
        .unwrap_or_default();
    let mut r = step(
        Kind::Ready,
        "ready",
        if ready {
            "marked ready"
        } else {
            "when the rest is done"
        },
        if ready { State::Done } else { State::Todo },
    );
    r.why = if missing.is_empty() {
        "nothing progress counts is open".into()
    } else {
        format!("still open: {}", missing.join(", "))
    };
    r.evidence = items_on(items, &[P::Progress], None);
    r
}
