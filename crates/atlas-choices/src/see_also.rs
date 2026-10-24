// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-33: each `see_also` of a names file names a function the headers declare or a page in a
//! pinned FreeBSD tree. The file alone holds the shape ([`crate::names`]); this holds the target.

use serde_json::{Map, Value};

use atlas_external::freebsd_doc::Docs;

use crate::names;

pub mod callers;

/// The manual section Sony's functions are declared in.
pub const SECTION: &str = "3";

/// Each `see_also` of `names_doc` that names neither a declared function (`declared`, in section 3)
/// nor a FreeBSD page in a pinned tree (`docs`), as a fault (ps4-abi decision-33).
pub fn see_also_faults(
    names_doc: &Map<String, Value>,
    declared: &dyn Fn(&str) -> bool,
    docs: &Docs,
) -> Vec<names::Fault> {
    let mut out = Vec::new();
    for entry in names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let function = entry["function"].as_str().unwrap_or("?");
        for (i, s) in entry["see_also"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some((name, section)) = s.as_str().and_then(atlas_external::page_ref) else {
                continue; // names::check reports the shape.
            };
            if let Some(message) =
                see_also_fault(name, section, declared, &|n, s| docs.has_page(n, s))
            {
                out.push(names::Fault {
                    arguments: None,
                    at: format!("functions.{function}.see_also[{i}]"),
                    code: "bad-see-also",
                    message,
                });
            }
        }
    }
    out
}

/// Why `name(section)` may not be a `see_also`, or `None`: it names a function the headers declare
/// (`declared`, in section 3) or a page in a pinned FreeBSD tree (`has_page`), ps4-abi decision-33. The one
/// rule [`see_also_faults`] holds a file to and abi-session holds an edit to.
pub fn see_also_fault(
    name: &str,
    section: &str,
    declared: &dyn Fn(&str) -> bool,
    has_page: &dyn Fn(&str, &str) -> bool,
) -> Option<String> {
    let ours = section == SECTION && declared(name);
    (!ours && !has_page(name, section)).then(|| {
        format!(
            "{name}({section}) is neither a function the headers declare nor a page in a FreeBSD \
             tree pins.toml pins (decision-33)"
        )
    })
}

/// Whether any function of `names_doc` has a `see_also`: only then does `check` read what one may
/// name (ps4-abi decision-33).
pub fn has_see_also(names_doc: &Map<String, Value>) -> bool {
    names_doc
        .get("functions")
        .and_then(Value::as_array)
        .is_some_and(|fs| fs.iter().any(|f| f.get("see_also").is_some()))
}

// ATL-63, docs/ui/redesign.md 12.11 (ps4-abi decision-33 amended): a name-start proposal needs a
// start longer than the prefix the library's functions share, up to a word boundary.

/// Whether `at` (a byte index into `name`) is a word boundary of `name`: the end of the name; just
/// before an underscore that follows a character other than an underscore; just before an ASCII
/// capital that follows an ASCII small letter or digit; just before an ASCII capital that follows
/// a capital and is followed by a small letter (`GPUMemory` splits before `M`). Never at 0, past
/// the end, or inside a character.
pub fn word_boundary(name: &str, at: usize) -> bool {
    if at == 0 || at > name.len() {
        return false;
    }
    if at == name.len() {
        return true;
    }
    if !name.is_char_boundary(at) {
        return false;
    }
    let b = name.as_bytes();
    let cur = b[at];
    let prev = b[at - 1];
    if cur == b'_' && prev != b'_' {
        return true;
    }
    if cur.is_ascii_uppercase() {
        if prev.is_ascii_lowercase() || prev.is_ascii_digit() {
            return true;
        }
        if prev.is_ascii_uppercase() && at + 1 < name.len() && b[at + 1].is_ascii_lowercase() {
            return true;
        }
    }
    false
}

/// The prefix of `own` the library's functions share: among the distinct names of `names`, with
/// `own` added, those that start with `own`'s first word (each at a word boundary of its own), the
/// longest start of `own` ending at a word boundary of `own` that more than half of them start
/// with at a word boundary of theirs. `own`'s first word is `own` up to its first word boundary.
pub fn library_prefix<'o>(own: &'o str, names: &[&str]) -> &'o str {
    if own.is_empty() {
        return own;
    }
    let first_end = (1..=own.len())
        .find(|&at| word_boundary(own, at))
        .unwrap_or(own.len());
    let first = &own[..first_end];

    let mut family: Vec<&str> = Vec::new();
    for &n in names {
        if !family.contains(&n) && has_start(n, first) {
            family.push(n);
        }
    }
    if !family.contains(&own) && has_start(own, first) {
        family.push(own);
    }

    let mut best = first;
    for at in (first_end..=own.len()).filter(|&at| word_boundary(own, at)) {
        let candidate = &own[..at];
        let count = family.iter().filter(|n| has_start(n, candidate)).count();
        if 2 * count > family.len() {
            best = candidate;
        }
    }
    best
}

/// The start `own` and `other` share, when it is longer than `prefix`: their longest common start
/// cut back to the last index that is a word boundary of `own` or of `other`. `None` when `other`
/// is `own`, or no such start is longer than `prefix`.
pub fn shared_start<'o>(own: &'o str, other: &str, prefix: &str) -> Option<&'o str> {
    if other == own {
        return None;
    }
    let common = own
        .bytes()
        .zip(other.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let end = (1..=common)
        .rev()
        .find(|&at| word_boundary(own, at) || word_boundary(other, at))?;
    if !own.is_char_boundary(end) {
        return None;
    }
    (end > prefix.len()).then(|| &own[..end])
}

/// The name-start proposals for `own` among the library's `names`: each distinct name other than
/// `own` that [`shared_start`] gives a start with, against [`library_prefix`] of `own` and `names`,
/// as `(name, start)`, the longest start first, then by name, at most `limit`.
pub fn name_start_proposals(own: &str, names: &[&str], limit: usize) -> Vec<(String, String)> {
    let prefix = library_prefix(own, names);
    let mut results: Vec<(String, String)> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for &n in names {
        if n == own || seen.contains(&n) {
            continue;
        }
        seen.push(n);
        if let Some(start) = shared_start(own, n, prefix) {
            results.push((n.to_string(), start.to_string()));
        }
    }
    results.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(&b.0)));
    results.truncate(limit);
    results
}

fn has_start(n: &str, p: &str) -> bool {
    n.starts_with(p) && word_boundary(n, p.len())
}
