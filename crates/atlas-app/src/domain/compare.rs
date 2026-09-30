// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Two versions side by side (decision-29 §7, ABI-120): what differs between two measurements of one
//! library, per function and per layout, and two listings or two readings of C aligned after what
//! only an address makes different is taken out. The workbench's compare shows these; nothing here is written.
//!
//! ⚠ The alignment is a reading aid, like the listing it aligns: a line it marks as differing is one
//! whose text, addresses aside, has no partner in the other version, never a claim about behaviour.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use atlas_decomp::listing::{Line, SpanKind};

/// Per NID, every way function `nid` differs between `a` and `b` (each a library's measurement,
/// named `a_is` and `b_is` in the text): exported in one only, or a fact
/// [`atlas_generate::roots::facts`] compares measured otherwise. Functions alike are left out.
pub fn functions(a: &Value, b: &Value, a_is: &str, b_is: &str) -> BTreeMap<String, Vec<String>> {
    let nids: BTreeSet<&String> = [a, b]
        .iter()
        .flat_map(|d| {
            d["functions"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(n, _)| n)
        })
        .collect();
    let mut out = BTreeMap::new();
    for nid in nids {
        let (ra, rb) = (&a["functions"][nid], &b["functions"][nid]);
        let mut what = Vec::new();
        match (ra.is_null(), rb.is_null()) {
            (false, true) => what.push(format!("exported at {a_is}, absent at {b_is}")),
            (true, false) => what.push(format!("absent at {a_is}, exported at {b_is}")),
            _ => {
                let (fa, fb) = (
                    atlas_generate::roots::facts(ra),
                    atlas_generate::roots::facts(rb),
                );
                // Only a fact both measured can differ (atlas_measure::gates::measured_differ).
                for (k, x) in &fa {
                    if let Some(y) = fb.get(k).filter(|y| *y != x) {
                        what.push(format!("{k}: {x} at {a_is}, {y} at {b_is}"));
                    }
                }
            }
        }
        if !what.is_empty() {
            out.insert(nid.clone(), what);
        }
    }
    out
}

/// Per layout key, every way it differs between `a` and `b`: measured in one only, or its size,
/// holes or extents otherwise.
pub fn layouts(a: &Value, b: &Value, a_is: &str, b_is: &str) -> BTreeMap<String, Vec<String>> {
    let keys: BTreeSet<&String> = [a, b]
        .iter()
        .flat_map(|d| {
            d["structures"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k)
        })
        .collect();
    let mut out = BTreeMap::new();
    for key in keys {
        let (la, lb) = (&a["structures"][key], &b["structures"][key]);
        let mut what = Vec::new();
        match (la.is_null(), lb.is_null()) {
            (false, true) => what.push(format!("measured at {a_is}, not at {b_is}")),
            (true, false) => what.push(format!("not measured at {a_is}, measured at {b_is}")),
            _ => {
                let (fa, fb) = (
                    atlas_shared::facts::layout(la),
                    atlas_shared::facts::layout(lb),
                );
                for (k, x) in &fa {
                    if let Some(y) = fb.get(k).filter(|y| *y != x) {
                        what.push(format!("{k}: {x} at {a_is}, {y} at {b_is}"));
                    }
                }
            }
        }
        if !what.is_empty() {
            out.insert(key.clone(), what);
        }
    }
    out
}

/// `text` with every hexadecimal run after `prefix` replaced by `f(value)`.
fn rewrite(text: &str, prefix: &str, f: &dyn Fn(u64) -> String) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(prefix) {
        out.push_str(&rest[..i]);
        let tail = &rest[i + prefix.len()..];
        let n = tail
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(tail.len());
        match u64::from_str_radix(&tail[..n], 16) {
            Ok(v) if n > 0 => out.push_str(&f(v)),
            _ => {
                out.push_str(prefix);
                out.push_str(&tail[..n]);
            }
        }
        rest = &tail[n..];
    }
    out.push_str(rest);
    out
}

/// One listing line as it is compared: its instruction without its own address or its comments, a
/// branch target or label inside `[start, end)` as an offset from `start`, an unexported function's
/// generated name without its address, and an address in brackets as `[addr]`. `None` for a line
/// that is only a comment.
pub fn normalized(line: &Line, start: u64, end: u64) -> Option<String> {
    let inside = |v: u64| (start..end).contains(&v);
    let offset = |v: u64| format!("+{:#x}", v - start);
    let mut out = String::new();
    let mut in_brackets = false;
    for (i, s) in line.spans.iter().enumerate() {
        match s.kind {
            SpanKind::Address if i == 0 && line.address.is_some() => continue,
            SpanKind::Comment => continue,
            SpanKind::Address | SpanKind::Immediate if in_brackets => out.push_str("addr"),
            SpanKind::Address => out.push_str(&rewrite(&s.text, "0x", &|v| {
                if inside(v) {
                    offset(v)
                } else {
                    "addr".into()
                }
            })),
            SpanKind::Label | SpanKind::Name => {
                let t = rewrite(&s.text, ".L", &|v| format!(".L{}", offset(v.max(start))));
                out.push_str(&rewrite(&t, "fn_", &|_| "fn_".into()));
            }
            _ => out.push_str(&s.text),
        }
        if s.kind == SpanKind::Text {
            in_brackets = match (s.text.rfind('['), s.text.rfind(']')) {
                (Some(o), Some(c)) => o > c,
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => in_brackets,
            };
        }
    }
    let t = out.trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// A line of Ghidra's C as it is compared: its generated names' addresses taken out (`FUN_00001234`
/// as `FUN_`, likewise `DAT_`, `LAB_`, `PTR_`, `fn_`), and its spaces as they are.
pub fn normalized_c(text: &str) -> String {
    let mut t = text.to_string();
    for p in ["FUN_", "DAT_", "LAB_", "PTR_", "fn_"] {
        t = rewrite(&t, p, &|_| p.to_string());
    }
    t.trim_end().to_string()
}

/// The two sequences aligned by their longest common subsequence: `(Some(i), Some(j))` for a line in
/// both, `(Some(i), None)` or `(None, Some(j))` for a line only one has, which differs.
pub fn align(a: &[String], b: &[String]) -> Vec<(Option<usize>, Option<usize>)> {
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            out.push((Some(i), Some(j)));
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            out.push((None, Some(j)));
            j += 1;
        } else {
            out.push((Some(i), None));
            i += 1;
        }
    }
    out
}

/// Two listings of one function aligned: each row the line of each side, and whether it differs.
/// `start` and `end` bound each side's function.
pub fn listings(
    a: &[Line],
    a_range: (u64, u64),
    b: &[Line],
    b_range: (u64, u64),
) -> Vec<(Option<usize>, Option<usize>, bool)> {
    let key = |lines: &[Line], (s, e): (u64, u64)| -> Vec<(usize, String)> {
        lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| normalized(l, s, e).map(|t| (i, t)))
            .collect()
    };
    let (ka, kb) = (key(a, a_range), key(b, b_range));
    let ta: Vec<String> = ka.iter().map(|(_, t)| t.clone()).collect();
    let tb: Vec<String> = kb.iter().map(|(_, t)| t.clone()).collect();
    align(&ta, &tb)
        .into_iter()
        .map(|(i, j)| {
            let differs = i.is_none() || j.is_none();
            (i.map(|i| ka[i].0), j.map(|j| kb[j].0), differs)
        })
        .collect()
}

/// A listing's function range: its first instruction's address and the address after its last.
pub fn range(lines: &[Line]) -> (u64, u64) {
    let addresses: Vec<u64> = lines.iter().filter_map(|l| l.address).collect();
    match (addresses.first(), addresses.last()) {
        (Some(s), Some(e)) => (*s, e + 16),
        _ => (0, 0),
    }
}

/// The lines of a gated function's listing (`record`'s) that hold one of its own gates' compare or
/// branch: what comparing its arms highlights (decision-29 §7).
pub fn gate_lines(lines: &[Line], record: &Value) -> Vec<usize> {
    let hex = |v: &Value| {
        v.as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|h| u64::from_str_radix(h, 16).ok())
    };
    let wanted: BTreeSet<u64> = record["sdk_gates"]["gates"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| [hex(&g["at"]), hex(&g["branch"])])
        .flatten()
        .collect();
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.address.is_some_and(|a| wanted.contains(&a)))
        .map(|(i, _)| i)
        .collect()
}
