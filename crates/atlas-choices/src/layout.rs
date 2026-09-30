// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A FreeBSD structure, as the pinned clang lays it out ([`atlas_external::freebsd_layout`]), held
//! to a measured layout, and the fields names/ would hold for it (decision-20, decision-21).

use serde_json::{json, Value};

use atlas_external::freebsd_layout::Layout;

/// Every way the measured layout `record` (one of `measured/<lib>.json`'s structures) disagrees with
/// `layout`; empty when it agrees. It agrees when its extent is within the structure and ends
/// where a member ends or between members, and every access lies within one member: none runs past
/// the structure, lands between members, or straddles a member's boundary. A wide clear
/// ([`crate::names::is_wide_clear`]) is held only to the structure's end (decision-21's amendment).
pub fn disagreements(layout: &Layout, record: &Value) -> Vec<String> {
    let tag = &layout.tag;
    let mut out = Vec::new();
    if record["kind"] == "below_pointer" {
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
/// holds a layout measured without an extent to FreeBSD's structure as far as it goes (ABI-146).
pub fn access_disagreements(layout: &Layout, record: &Value) -> Vec<String> {
    let tag = &layout.tag;
    let mut out = Vec::new();
    for a in record["accesses"].as_array().into_iter().flatten() {
        let (Some(o), Some(w)) = (a["offset"].as_u64(), a["width"].as_u64()) else {
            continue;
        };
        let what = format!(
            "the {w}-byte {} at +{o}",
            a["access"].as_str().unwrap_or("access")
        );
        if o + w > layout.size {
            out.push(format!(
                "{what} runs past struct {tag}'s {} bytes",
                layout.size
            ));
            continue;
        }
        // A store of zero wider than 8 bytes is a clear: it may cross members and padding alike
        // (decision-21's amendment).
        if crate::names::is_wide_clear(a) {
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
fn touched(record: &Value, extent: u64) -> Vec<bool> {
    let mut out = vec![false; usize::try_from(extent).unwrap_or(0)];
    let mut mark = |from: u64, to: u64| {
        for b in from..to.min(extent) {
            if let Some(t) = out.get_mut(b as usize) {
                *t = true;
            }
        }
    };
    for a in record["accesses"].as_array().into_iter().flatten() {
        if let (Some(o), Some(w)) = (a["offset"].as_u64(), a["width"].as_u64()) {
            mark(o, o.saturating_add(w));
        }
    }
    for r in record["console_written"].as_array().into_iter().flatten() {
        if let (Some(from), Some(to)) = (r[0].as_u64(), r[1].as_u64()) {
            mark(from, to);
        }
    }
    out
}

/// The fields `names/` would hold for `layout` over the measured layout `record`: each member that
/// begins inside the extent, with a `freebsd` source at its line, and `uint8_t[N]` over the bytes no
/// member covers. ⚠ A member some byte of which no access reached keeps FreeBSD's name, and its type
/// is `uint8_t[N]` of its size: a type nothing measured is the one mistake `check` refuses. Held to
/// [`disagreements`] first.
pub fn fields(layout: &Layout, record: &Value) -> Vec<Value> {
    let extent = crate::names::sizing_extent(record).unwrap_or(0);
    let reached = touched(record, extent);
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
