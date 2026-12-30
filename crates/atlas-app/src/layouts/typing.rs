// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Typing (ps4-abi doc-5 §7.4).

use super::*;

use atlas_format::hardware::known::{Kind as IsKnown, Known};

/// A type the accesses under a field suggest, with the access it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypeSuggestion {
    pub rank: usize,
    pub ty: String,
    pub width: u64,
    /// The access, as [`Access::describe`] names it.
    pub why: String,
}

/// The types the accesses beginning at field `i` suggest: for each width, unsigned then signed.
/// ⚠ Nothing chooses a signedness, or `float` over an integer: the person does.
pub fn type_suggestions(m: &Model, i: usize) -> Vec<TypeSuggestion> {
    let Some((offset, end)) = m.fields.get(i).and_then(span) else {
        return Vec::new();
    };
    let mut out: Vec<TypeSuggestion> = Vec::new();
    let mut widths = BTreeSet::new();
    for a in m
        .accesses
        .iter()
        .filter(|a| a.offset == offset && a.is_boundary() && offset + a.width <= end)
    {
        let bits = match a.width {
            1 => "8",
            2 => "16",
            4 => "32",
            8 => "64",
            _ => continue,
        };
        if !widths.insert(a.width) {
            continue;
        }
        let why = a.describe(m);
        for ty in [format!("uint{bits}_t"), format!("int{bits}_t")] {
            out.push(TypeSuggestion {
                rank: 0,
                ty,
                width: a.width,
                why: why.clone(),
            });
        }
    }
    // What a console's dump shows of the value known there (atl-107.94).
    let here = |k: &&Known| k.offset == offset && k.proved.is_some();
    for known in m.known.iter().filter(here) {
        let kind = known.values.first().map(|v| v.kind);
        let fits = |w: u64| known.widths.as_ref().is_some_and(|k| k.allow(w));
        let types: Vec<(String, u64)> = match kind {
            Some(IsKnown::Integer) => [1, 2, 4, 8]
                .into_iter()
                .filter(|w| fits(*w) && offset + w <= end && widths.insert(*w))
                .flat_map(|w| ["uint", "int"].map(|sign| (format!("{sign}{}_t", w * 8), w)))
                .collect(),
            Some(IsKnown::Text) if fits(end - offset) => {
                vec![(format!("char[{}]", end - offset), end - offset)]
            }
            _ => Vec::new(),
        };
        out.extend(types.into_iter().map(|(ty, width)| TypeSuggestion {
            rank: 0,
            ty,
            width,
            why: known.said(),
        }));
    }
    out.truncate(9);
    for (n, s) in out.iter_mut().enumerate() {
        s.rank = n + 1;
    }
    out
}

/// [`type_suggestions`] with the address class of the field's contents: `void *` where a call passes
/// its 8 bytes to a parameter the callee's own measurement classes as a pointer (ps4-abi ABI-77).
pub fn all_type_suggestions(session: &Session, m: &Model, i: usize) -> Vec<TypeSuggestion> {
    let mut out = type_suggestions(m, i);
    let Some((offset, end)) = m.fields.get(i).and_then(span) else {
        return out;
    };
    if offset + 8 <= end {
        if let Some(why) = session.field_pointer(&m.keys, offset) {
            out.push(TypeSuggestion {
                rank: 0,
                ty: "void *".into(),
                width: 8,
                why,
            });
        }
    }
    out.truncate(9);
    for (n, s) in out.iter_mut().enumerate() {
        s.rank = n + 1;
    }
    out
}
