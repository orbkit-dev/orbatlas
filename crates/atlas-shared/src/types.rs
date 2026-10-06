// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The bytes a C spelling occupies on this platform (decision-3; carried from ps4-abi's names.rs): what a names
//! file's types are held to and what atlas-external's FreeBSD layouts are spelled with, one table.

use std::collections::BTreeMap;

/// The widths of the spellings a names file may use, on this platform. A size here is a fact about
/// the C type system and the target, and atlas-choices' tests hold every row to the pinned clang's
/// `sizeof` for `x86_64-unknown-freebsd`, the target the console build uses. A pointer is 8 bytes
/// (LP64). `wchar_t` is that target's 4 bytes, the owner's choice on 2026-09-26: the headers are
/// consumed by orbsdk, which compiles for `x86_64-unknown-freebsd11` with a 32-bit `wchar_t`.
/// ⚠ Sony's own wide characters are 16-bit; a names file spells those `char16_t` (C11's `<uchar.h>`,
/// C++11's keyword), and the checker refuses `wchar_t` in names/ (ATL-43): the row is here for
/// what the size of a FreeBSD spelling is, not for Sony's API.
pub const SIZES: &[(&str, Option<u64>)] = &[
    ("void", None),
    ("bool", Some(1)),
    ("char", Some(1)),
    ("signed char", Some(1)),
    ("unsigned char", Some(1)),
    ("int8_t", Some(1)),
    ("uint8_t", Some(1)),
    ("int16_t", Some(2)),
    ("uint16_t", Some(2)),
    ("short", Some(2)),
    ("unsigned short", Some(2)),
    ("char16_t", Some(2)),
    ("wchar_t", Some(4)),
    ("int32_t", Some(4)),
    ("uint32_t", Some(4)),
    ("int", Some(4)),
    ("unsigned int", Some(4)),
    ("unsigned", Some(4)),
    ("float", Some(4)),
    ("int64_t", Some(8)),
    ("uint64_t", Some(8)),
    ("long", Some(8)),
    ("unsigned long", Some(8)),
    ("long long", Some(8)),
    ("unsigned long long", Some(8)),
    ("double", Some(8)),
    ("size_t", Some(8)),
    ("ssize_t", Some(8)),
    ("intptr_t", Some(8)),
    ("uintptr_t", Some(8)),
    ("ptrdiff_t", Some(8)),
    ("off_t", Some(8)),
];

/// Every spelling [`type_size`] sizes by the table, with its size: what a compile can hold it to.
pub fn sized_spellings() -> impl Iterator<Item = (&'static str, u64)> {
    SIZES
        .iter()
        .filter_map(|(name, size)| Some((*name, (*size)?)))
}

/// Whether a spelling is a pointer: it ends in `*`.
pub fn is_pointer(spelling: &str) -> bool {
    spelling.trim().ends_with('*')
}

/// Runs of whitespace as one space, none at either end.
pub fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `const` and `volatile` removed where they are whole words, each leaving a space.
pub fn without_qualifiers(spelling: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word == "const" || word == "volatile" {
            out.push(' ');
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in spelling.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// `base[count]`, when that is what `text` is: the base an identifier possibly with spaces.
pub fn array(text: &str) -> Option<(&str, u64)> {
    let open = text.strip_suffix(']')?.rfind('[')?;
    let count = text[open + 1..text.len() - 1].trim();
    if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let base = text[..open].trim_end();
    let first = base.chars().next()?;
    let well_formed = (first.is_ascii_alphabetic() || first == '_')
        && base
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' ');
    well_formed.then_some((base, count.parse().ok()?))
}

/// The bytes a spelling occupies, or `None` when this tool cannot say. `None` is a result and the
/// caller decides: for a parameter it is a refusal, since an unsizeable parameter cannot be checked
/// against a measured width. `structures` sizes a structure a names file declares.
pub fn type_size(spelling: &str, structures: &BTreeMap<String, u64>) -> Option<u64> {
    if is_pointer(spelling) {
        return Some(8);
    }
    let text = collapse(&without_qualifiers(spelling));
    if let Some((base, count)) = array(&text) {
        return type_size(base, structures).and_then(|b| b.checked_mul(count));
    }
    if let Some((_, size)) = SIZES.iter().find(|(name, _)| *name == text) {
        return *size;
    }
    structures.get(&text).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(s: &str) -> Option<u64> {
        type_size(s, &BTreeMap::new())
    }

    /// A pointer, a table row, an array of either, qualifiers and spacing dropped.
    #[test]
    fn a_spelling_is_sized_by_the_table() {
        assert_eq!(Some(8), size("void *"));
        assert_eq!(Some(4), size("const  uint32_t"));
        assert_eq!(Some(48), size("uint64_t[6]"));
        assert_eq!(Some(16), size("uint32_t [4]"));
        assert_eq!(None, size("void"));
    }

    /// The control: a spelling nobody wrote here is not sized unless the caller sizes it, and an
    /// array is its element's times its count.
    #[test]
    fn control_a_spelling_outside_the_table_has_no_size() {
        assert_eq!(None, size("struct timespec"));
        assert_eq!(None, size("uint128_t"));
        assert_ne!(size("uint32_t[4]"), size("uint32_t[5]"));
        let mut structures = BTreeMap::new();
        structures.insert("struct timespec".to_string(), 16);
        assert_eq!(Some(32), type_size("struct timespec[2]", &structures));
        assert_eq!(None, size(&format!("uint16_t[{}]", u64::MAX)));
    }

    #[test]
    fn an_array_is_a_well_formed_base_and_a_count() {
        assert_eq!(Some(("unsigned char", 3)), array("unsigned char[3]"));
        assert_eq!(None, array("char[]"));
        assert_eq!(None, array("[3]"));
        assert_eq!(None, array("char[x]"));
    }
}
