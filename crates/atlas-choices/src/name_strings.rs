// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A name for an unnamed export from its image's strings (ATL-59.5, docs/ui/differences.md B5):
//! every string of the image that looks like an identifier is hashed, and one whose NID is an
//! unnamed export's is proposed as its name, with where the string lies. The bytes are taken as
//! given: nothing here reads an ELF. ⚠ It lives outside atlas-image, which the measuring digest
//! hashes whole (crates/atlas-measure/build.rs): a proposal is not a measurement.

/// The shortest candidate, in bytes.
pub const MIN_LEN: usize = 3;
/// The longest candidate, in bytes: a longer run of identifier bytes is no candidate at all.
pub const MAX_LEN: usize = 1024;

/// A name found for an unnamed export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringName {
    /// The export's NID, `atlas_shared::nid(&name)`.
    pub nid: String,
    /// The string that hashes to it.
    pub name: String,
    /// Where the name's first byte lies in the bytes searched.
    pub offset: usize,
}

/// The candidate names in `bytes`, each with its offset, by offset. A run is a maximal run of the
/// bytes `A-Z a-z 0-9 _`; its leading digits are dropped. What is left, when it is `MIN_LEN` to
/// `MAX_LEN` bytes long, is a candidate; and when it starts with underscores, so is the rest after
/// all of them, when that starts with a letter and is at least `MIN_LEN` long. A run longer than
/// `MAX_LEN` (counted after its leading digits) gives none.
pub fn candidates(bytes: &[u8]) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        let start = i;
        while i < len && is_ident_byte(bytes[i]) {
            i += 1;
        }
        let end = i;
        if end == start {
            i += 1;
            continue;
        }
        let run_len = end - start;
        let mut digits = 0;
        while digits < run_len && is_digit(bytes[start + digits]) {
            digits += 1;
        }
        let full_start = start + digits;
        let full_len = end - full_start;
        if !(MIN_LEN..=MAX_LEN).contains(&full_len) {
            continue;
        }
        let full = std::str::from_utf8(&bytes[full_start..end]).unwrap();
        out.push((full_start, full));
        if bytes[full_start] == b'_' {
            let mut us = 0;
            while us < full_len && bytes[full_start + us] == b'_' {
                us += 1;
            }
            let rest_start = full_start + us;
            let rest_len = full_len - us;
            if (MIN_LEN..=MAX_LEN).contains(&rest_len) && bytes[rest_start].is_ascii_alphabetic() {
                let rest = std::str::from_utf8(&bytes[rest_start..end]).unwrap();
                out.push((rest_start, rest));
            }
        }
    }
    out
}

/// The names `bytes` holds for the NIDs of `unnamed`: each candidate whose NID is one of them, once
/// per name at its first offset, by offset.
pub fn names_from_strings(bytes: &[u8], unnamed: &[&str]) -> Vec<StringName> {
    if unnamed.is_empty() {
        return Vec::new();
    }
    let target: std::collections::HashSet<&str> = unnamed.iter().copied().collect();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (offset, name) in candidates(bytes) {
        if !seen.insert(name) {
            continue;
        }
        let nid = atlas_shared::nid(name);
        if target.contains(nid.as_str()) {
            out.push(StringName {
                nid,
                name: name.into(),
                offset,
            });
        }
    }
    out
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_digit(b: u8) -> bool {
    b.is_ascii_digit()
}
