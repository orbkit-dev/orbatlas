// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A FreeBSD structure, as the pinned clang lays it out ([`atlas_external::freebsd_layout`]), held
//! to a measured layout, and the fields names/ would hold for it (ps4-abi decision-20, decision-21).

use serde_json::{json, Value};

use atlas_external::freebsd_layout::Layout;
use atlas_format::measured::{Structure, StructureRecord};

/// Every way the measured layout `record` (one of a measurement's structures) disagrees with
/// `layout`; empty when it agrees. It agrees when its extent is within the structure and ends
/// where a member ends or between members, and every access lies within one member: none runs past
/// the structure, lands between members, or straddles a member's boundary. A clear
/// ([`crate::names::is_clear`]) is held only to the structure's end (ps4-abi decision-21's amendment).
pub fn disagreements(layout: &Layout, record: &impl StructureRecord) -> Vec<String> {
    let record = record.structure();
    let record = record.as_ref();
    let tag = &layout.tag;
    let mut out = Vec::new();
    if record.kind.as_deref() == Some("below_pointer") {
        out.push("the argument was accessed below the pointer: no structure begins there".into());
        return out;
    }
    let Some(extent) = crate::names::sizing_extent(record) else {
        out.push("no extent was measured, so nothing holds the layout to the measurement".into());
        return out;
    };
    if extent > layout.size {
        out.push(format!(
            "the measured extent, {extent} bytes, is past struct {tag}'s {} bytes",
            layout.size
        ));
    }
    if let Some(m) = layout
        .members
        .iter()
        .find(|m| m.offset < extent && extent < m.offset + m.size)
    {
        out.push(format!(
            "the measured extent, {extent} bytes, ends inside {} (+{}, {} bytes): the fields could \
             not end where the extent does",
            m.name, m.offset, m.size
        ));
    }
    out.extend(access_disagreements(layout, record));
    out
}

/// The part of [`disagreements`] that needs no extent: every access of the measured layout
/// `record` that runs past `layout`, lands between its members or straddles a member's end. What
/// holds a layout measured without an extent to FreeBSD's structure as far as it goes (ps4-abi ABI-146).
pub fn access_disagreements(layout: &Layout, record: &impl StructureRecord) -> Vec<String> {
    let tag = &layout.tag;
    let mut out = Vec::new();
    let members: Vec<(u64, u64)> = layout
        .members
        .iter()
        .map(|m| (m.offset, m.offset + m.size))
        .collect();
    for a in &record.structure().accesses {
        let (Ok(o), w) = (u64::try_from(a.offset), a.width) else {
            continue;
        };
        let what = format!("the {w}-byte {} at +{o}", a.access);
        if o + w > layout.size {
            out.push(format!(
                "{what} runs past struct {tag}'s {} bytes",
                layout.size
            ));
            continue;
        }
        // A clear may cross members and padding alike (ps4-abi decision-21's amendment).
        if crate::names::is_clear(a, &members) {
            continue;
        }
        match layout
            .members
            .iter()
            .find(|m| m.offset <= o && o < m.offset + m.size)
        {
            None => out.push(format!("{what} lands between the members of struct {tag}")),
            Some(m) if o + w > m.offset + m.size => out.push(format!(
                "{what} straddles the end of {} (+{}, {} bytes)",
                m.name, m.offset, m.size
            )),
            Some(_) => {}
        }
    }
    out
}

/// The bytes of `record` some access or a console run reached, as `names::check` counts them.
fn touched(record: &Structure, extent: u64) -> Vec<bool> {
    let mut out = vec![false; usize::try_from(extent).unwrap_or(0)];
    let mut mark = |from: u64, to: u64| {
        for b in from..to.min(extent) {
            if let Some(t) = out.get_mut(b as usize) {
                *t = true;
            }
        }
    };
    for a in &record.accesses {
        if let Ok(o) = u64::try_from(a.offset) {
            mark(o, o.saturating_add(a.width));
        }
    }
    for [from, to] in atlas_format::hardware::console_ranges(record) {
        mark(from, to);
    }
    out
}

/// The fields `names/` would hold for `layout` over the measured layout `record`: each member that
/// begins inside the extent, with a `freebsd` source at its line, and `uint8_t[N]` over the bytes no
/// member covers. ⚠ A member some byte of which no access reached keeps FreeBSD's name, and its type
/// is `uint8_t[N]` of its size: a type nothing measured is the one mistake `check` refuses. Held to
/// [`disagreements`] first.
pub fn fields(layout: &Layout, record: &impl StructureRecord) -> Vec<Value> {
    let record = record.structure();
    let extent = crate::names::sizing_extent(record.as_ref()).unwrap_or(0);
    let reached = touched(&record, extent);
    let source = |line: usize| {
        json!([{"for": ["name", "type"], "kind": "freebsd", "commit": layout.commit,
                "at": layout.at(line)}])
    };
    let gap = |from: u64, to: u64| {
        json!({"offset": from, "name": format!("unmeasured{from}"),
               "type": format!("uint8_t[{}]", to - from), "sources": source(layout.line),
               "note": format!("bytes {from}..{} no member of FreeBSD's struct {} covers",
                               to - 1, layout.tag)})
    };
    let mut out = Vec::new();
    let mut end = 0;
    for m in layout.members.iter().filter(|m| m.offset < extent) {
        if m.offset > end {
            out.push(gap(end, m.offset));
        }
        let measured =
            (m.offset..m.offset + m.size).all(|b| reached.get(b as usize) == Some(&true));
        let spelling = if measured {
            m.spelling.clone()
        } else {
            format!("uint8_t[{}]", m.size)
        };
        let mut field = json!({"offset": m.offset, "name": m.name, "type": spelling,
                               "sources": source(m.line)});
        if spelling != m.freebsd {
            field["note"] = json!(format!(
                "FreeBSD declares `{} {}`{}{}",
                m.freebsd,
                m.name,
                if m.canonical != m.freebsd {
                    format!(", which is `{}` on amd64", m.canonical)
                } else {
                    String::new()
                },
                if measured || m.spelling.starts_with("uint8_t[") {
                    String::new()
                } else {
                    format!(
                        "; no access reached all of it, so its type stays bytes, not `{}`",
                        m.spelling
                    )
                }
            ));
        }
        out.push(field);
        end = m.offset + m.size;
    }
    if end < extent {
        out.push(gap(end, extent));
    }
    out
}
