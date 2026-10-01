// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One run's observations: two fills that size a structure, and a page-boundary search that
//! floors what a call reads.

use super::*;

pub(super) fn strings<'a>(v: &'a Value, what: &str) -> Result<&'a str, String> {
    v.as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("{what} is a non-empty string"))
}

pub(super) fn unknown_keys(
    map: &Map<String, Value>,
    known: &[&str],
    at: &str,
) -> Result<(), String> {
    match map.keys().find(|k| !known.contains(&k.as_str())) {
        Some(k) => Err(format!("{at}: no key {k:?} in {RUN_SCHEMA}")),
        None => Ok(()),
    }
}

/// The span of klog lines a tag occupies, for a reader to find it.
pub(super) fn span(lines: &[&Line]) -> String {
    match (lines.first(), lines.last()) {
        (Some(a), Some(b)) if a.number == b.number => format!("{}", a.number),
        (Some(a), Some(b)) => format!("{}-{}", a.number, b.number),
        _ => String::new(),
    }
}

/// The first fill's bytes as the harness dumped them, which must be contiguous from 0; `None` for a
/// masked user id's (decision-14).
pub(super) fn dumped(lines: &[&Line]) -> Result<Vec<Option<u8>>, String> {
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
/// set rather than as 0xAA. `nonce`: a run of a binary that carries its build's nonce (ps4-abi ABI-102),
/// whose runtime prints the buffer's size, so its extent line must carry it.
pub(super) fn two_fills(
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
    // stopped. Nothing of such a run can be trusted, so it is refused (ps4-abi ABI-102).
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
        // A masked byte is equal only to a masked byte (decision-14): never to the fill.
        if (i < first || i >= end) && *b != Some(FILL_A) && !set_by_harness {
            let shown = b.map_or_else(|| USER_TOKEN.to_string(), |b| format!("0x{b:02x}"));
            return Err(at(format!(
                "the dump has {shown} at {i}, outside the stated extent [{first}, {end})"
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
            if dump[i as usize] == Some(FILL_A) {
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
            json!(atlas_format::hardware::dump_string(&dump))
        },
    );
    Ok(Value::Object(obs))
}

/// One `read_extent_over_fills` target: per fill, the control, every probe, and the floor, with the
/// floor recomputed from the probes and required to be what the line says. A ps4-abi run's fill names
/// its probe in its first line and a flat run's names none (ps4-abi ABI-93): that line, not the record, is
/// what says which method the floor is of.
///
/// `input`: the `[from, to)` the table says the runtime set before arming the guard (ps4-abi ABI-102). Every
/// fill must name exactly that input on its probe line, and a target without one must name none.
pub(super) fn read_extent(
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
            // and keeps no number. Only that fill is void; the run goes on (ps4-abi ABI-111).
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
                    // did before; a floor line saying otherwise contradicts itself (ps4-abi ABI-102).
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
