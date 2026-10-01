// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A range of module state's steps (ps4-abi ABI-136.9).

use super::*;

/// The steps of the candidate range `[start, end)` of the image shown's module state (ps4-abi ABI-152):
/// the range as measured, whether it is API (a pointer into it a function returns, with a step to
/// bind it to a names/ structure), the structure a person names over it with decomp's alignment
/// warned about, a field per measured access, and done. Written to annotations/ (ps4-abi decision-38),
/// never a header. Each step's evidence is the measured accesses that bear on it, by their index in
/// the range's `accesses`. `hands_out` names the function where the range is API, else `None`.
pub fn of_range(
    session: &Session,
    measured: &serde_json::Value,
    start: u64,
    end: u64,
    hands_out: Option<String>,
) -> Steps {
    let size = end - start;
    let accesses = session.accesses_in(measured, start, end);
    let laid = session
        .shown_file()
        .and_then(|f| f.annotations().ok())
        .and_then(|a| a.globals.into_iter().find(|g| g.at == start));
    let functions: BTreeSet<String> = accesses.iter().map(|a| a.name.clone()).collect();
    let named = laid.is_some();
    // The person's entry as written, for its sources: the chips beside each name.
    let raw: serde_json::Value = session
        .shown_file()
        .and_then(|f| {
            f.list("globals")
                .iter()
                .find(|g| {
                    g["at"]
                        .as_str()
                        .and_then(atlas_choices::names::parse_address)
                        == Some(start)
                })
                .cloned()
        })
        .unwrap_or_default();
    let trees = session.freebsd_trees();
    let mut steps = Vec::new();

    // The range, as measured: nothing typed settles it.
    let mut range = step(
        Kind::Range,
        "range",
        format!(
            "{start:#x} .. {end:#x}, {} address(es), {} function(s) (measured)",
            accesses
                .iter()
                .map(|a| a.address)
                .collect::<BTreeSet<_>>()
                .len(),
            functions.len()
        ),
        State::Done,
    );
    range.offset = Some(start);
    range.size = Some(size);
    range.form = false;
    range.why =
        "measured (ABI-152): a candidate range, never a structure; a person names it".into();
    range.evidence = vec![Evidence::Candidates];
    range
        .evidence
        .extend((0..accesses.len()).map(|index| Evidence::Access { index }));
    steps.push(range);

    // API: a pointer into it is handed out, so it is one memory that also has a name at the caller.
    if let Some(function) = &hands_out {
        let mut bind = step(
            Kind::Bind,
            "handed out",
            format!("{function} returns a pointer into it: bind it to the names/ structure"),
            if named { State::Done } else { State::Todo },
        );
        bind.offset = Some(start);
        bind.why = "a function returns a pointer into this range (ABI-136.9): it is API too, so \
                    one memory has one name — bind it to the structure a caller's argument binds"
            .into();
        steps.push(bind);
    }

    // The structure over the range: a person's name, with decomp's alignment warned about.
    let mut structure = step(
        Kind::Structure,
        "structure",
        laid.as_ref()
            .map(|g| g.structure.clone())
            .unwrap_or_else(|| "a name for the range".into()),
        if named { State::Done } else { State::Todo },
    );
    structure.offset = Some(start);
    structure.size = Some(size);
    structure.why = match &laid {
        Some(g) => format!("{} laid over the range, in annotations/", g.structure),
        None => format!(
            "\u{26a0} decomp rounds a structure to its alignment: {size} B is laid only where it \
             is a multiple of the fields' alignment (docs/annotations-schema.md). Named in \
             annotations/, this image only \u{2014} never a header"
        ),
    };
    structure.evidence = (0..accesses.len())
        .map(|index| Evidence::Access { index })
        .collect();
    structure.cited = crate::cite::cited(&raw, trees);
    steps.push(structure);

    // A field per measured access-start: its address, and the person's name where they gave one.
    let mut seen = BTreeSet::new();
    for a in &accesses {
        if !seen.insert(a.offset) {
            continue;
        }
        let field = laid.as_ref().and_then(|g| g.field_at(a.address));
        let done = field.is_some();
        let taken = a.access == "address";
        let mut f = step(
            Kind::Field,
            format!("field {:#x}", a.address),
            match field {
                Some(fd) => format!(
                    "{}: {}",
                    fd.name,
                    fd.ty.clone().unwrap_or_else(|| "no type".into())
                ),
                None if taken => "its address is taken: a name for it".into(),
                None => "a name for it, from the accesses".into(),
            },
            if done { State::Done } else { State::Todo },
        );
        f.offset = Some(a.offset);
        f.size = a.width;
        f.cited = raw["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["offset"].as_u64() == Some(a.offset))
            .map(|x| crate::cite::cited(x, trees))
            .unwrap_or_default();
        f.why = match field {
            Some(_) => "named in annotations/".into(),
            None => format!(
                "+{} of the range, {} B, {} by {}",
                a.offset,
                a.width.unwrap_or(0),
                a.access,
                a.name
            ),
        };
        f.evidence = accesses
            .iter()
            .enumerate()
            .filter(|(_, x)| x.offset == a.offset)
            .map(|(i, _)| Evidence::Access { index: i })
            .collect();
        steps.push(f);
    }

    // Done: the person's judgement, when the fields are named.
    let unnamed = accesses
        .iter()
        .map(|a| a.offset)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|o| laid.as_ref().and_then(|g| g.field_at(start + o)).is_none())
        .count();
    let mut done = step(
        Kind::Done,
        "done",
        if named && unnamed == 0 {
            "every field named"
        } else {
            "when the fields are named"
        },
        if named && unnamed == 0 {
            State::Done
        } else {
            State::Todo
        },
    );
    done.form = false;
    done.why = if !named {
        "name the range first".into()
    } else if unnamed == 0 {
        "every measured access is named".into()
    } else {
        format!("{unnamed} access(es) not named yet")
    };
    steps.push(done);

    list(
        laid.map(|g| g.structure)
            .unwrap_or_else(|| format!("{start:#x}..{end:#x}")),
        if named {
            Group::InProgress
        } else {
            Group::Untouched
        },
        0.0,
        false,
        steps,
    )
}
