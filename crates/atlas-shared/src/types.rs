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

/// The words that spell C99's `restrict`, and the compilers' spellings of it.
const RESTRICT: &[&str] = &["restrict", "__restrict", "__restrict__"];

/// Whether `spelling` says `restrict` as a whole word: `struct stat * restrict`, FreeBSD 11's pages'.
pub fn spells_restrict(spelling: &str) -> bool {
    words(spelling).any(|w| RESTRICT.contains(&w))
}

/// `spelling` with `restrict` left out, as a names file spells it: `struct stat * restrict` is
/// `struct stat *`. ⚠ `restrict` qualifies the pointer and not what it points at, so the argument
/// is passed the same; it is C99's and no C++ keyword, and the generated headers are included from
/// C++ too, so names/ never spells it. Runs of whitespace are one space, none at either end.
pub fn without_restrict(spelling: &str) -> String {
    if !spells_restrict(spelling) {
        return spelling.to_string();
    }
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if RESTRICT.contains(&word.as_str()) {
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
    collapse(&out)
}

/// The identifier words of a spelling, in order.
fn words(spelling: &str) -> impl Iterator<Item = &str> {
    spelling
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
}

/// `base[count]`, when that is what `text` is: the base is words or another fixed-size array.
pub fn array(text: &str) -> Option<(&str, u64)> {
    let open = text.strip_suffix(']')?.rfind('[')?;
    let count = text[open + 1..text.len() - 1].trim();
    if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let base = text[..open].trim_end();
    let first = base.chars().next()?;
    let well_formed = array(base).is_some()
        || (first.is_ascii_alphabetic() || first == '_')
            && base
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' ');
    well_formed.then_some((base, count.parse().ok()?))
}

/// The types a names file declares, by their names, and the bytes each occupies: what sizes a
/// spelling beyond [`SIZES`]. A structure is an aggregate; an integer type is a constant set, a
/// typedef of its base (decision-24), passed as any integer is.
pub trait TypeSizes {
    /// The bytes of the structure named `name`, where the file declares one.
    fn structure(&self, name: &str) -> Option<u64>;
    /// The bytes of the integer type named `name` (a constant set, by its base), where the file
    /// declares one.
    fn integer(&self, _name: &str) -> Option<u64> {
        None
    }
}

/// Structures alone, by name: what sizes a structure of annotations/ or of a FreeBSD layout.
impl TypeSizes for BTreeMap<String, u64> {
    fn structure(&self, name: &str) -> Option<u64> {
        self.get(name).copied()
    }
}

/// A names file's types: its structures, by their measured size, and its constant sets, by their
/// base (decision-24).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sizes {
    pub structures: BTreeMap<String, u64>,
    pub integers: BTreeMap<String, u64>,
}

impl TypeSizes for Sizes {
    fn structure(&self, name: &str) -> Option<u64> {
        self.structures.get(name).copied()
    }
    fn integer(&self, name: &str) -> Option<u64> {
        self.integers.get(name).copied()
    }
}

/// The bytes a spelling occupies, or `None` when this tool cannot say. `None` is a result and the
/// caller decides: for a parameter it is a refusal, since an unsizeable parameter cannot be checked
/// against a measured width. `sizes` sizes a structure or a constant set a names file declares.
pub fn type_size(spelling: &str, sizes: &(impl TypeSizes + ?Sized)) -> Option<u64> {
    if is_pointer(spelling) {
        return Some(8);
    }
    let text = collapse(&without_qualifiers(spelling));
    if let Some((base, count)) = array(&text) {
        return type_size(base, sizes).and_then(|b| b.checked_mul(count));
    }
    if let Some((_, size)) = SIZES.iter().find(|(name, _)| *name == text) {
        return *size;
    }
    sizes.integer(&text).or_else(|| sizes.structure(&text))
}

/// What a field of this spelling aligns a structure to: a scalar to its size, an array as its
/// element. `None` for a structure, whose fields decide, and where [`type_size`] says nothing.
pub fn type_align(spelling: &str, sizes: &(impl TypeSizes + ?Sized)) -> Option<u64> {
    let text = collapse(&without_qualifiers(spelling));
    match array(&text) {
        Some((base, _)) if !is_pointer(spelling) => type_align(base, sizes),
        _ if sizes.structure(&text).is_some() => None,
        _ => type_size(spelling, sizes),
    }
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

    /// decision-24: a constant set of a names file is sized by its base, an array of it too. The
    /// control: the same name as a structure alone is a structure's size, and unknown elsewhere.
    #[test]
    fn a_constant_set_is_sized_by_its_base() {
        let mut sizes = Sizes::default();
        sizes.integers.insert("SceStatus".into(), 4);
        assert_eq!(Some(4), type_size("const SceStatus", &sizes));
        assert_eq!(Some(12), type_size("SceStatus[3]", &sizes));
        assert_eq!(None, size("SceStatus"));
        assert_eq!(None, sizes.structure("SceStatus"));
    }

    /// An array aligns as its element, and never as the whole; a structure says nothing here.
    #[test]
    fn a_spelling_aligns_as_its_scalar() {
        let mut sizes = Sizes::default();
        sizes.integers.insert("SceStatus".into(), 4);
        sizes.structures.insert("struct timespec".into(), 16);
        let align = |s: &str| type_align(s, &sizes);
        assert_eq!(Some(8), align("const uint64_t"));
        assert_eq!(Some(8), align("struct timespec *"));
        assert_eq!(Some(2), align("char16_t[8]"));
        assert_eq!(Some(1), align("uint8_t[2][8]"));
        assert_eq!(Some(4), align("SceStatus[3]"));
        assert_eq!(None, align("struct timespec"));
    }

    /// `restrict` is left out where it is a whole word, the pointer kept: what a take writes.
    #[test]
    fn restrict_is_left_out_of_a_spelling() {
        assert_eq!("struct stat *", without_restrict("struct stat * restrict"));
        assert_eq!("const char *", without_restrict("const char *restrict"));
        assert_eq!("char *", without_restrict("char * __restrict"));
        assert!(spells_restrict("struct stat * restrict"));
    }

    /// The control: a spelling with no `restrict`, or with it inside a longer word, is kept as it
    /// is, and is not said to spell it.
    #[test]
    fn control_a_spelling_without_restrict_is_kept() {
        assert_eq!("struct stat *", without_restrict("struct stat *"));
        assert_eq!("restricted_t *", without_restrict("restricted_t *"));
        assert!(!spells_restrict("restricted_t *"));
        assert!(!spells_restrict("struct stat *"));
    }

    #[test]
    fn an_array_is_a_well_formed_base_and_a_count() {
        assert_eq!(Some(("unsigned char", 3)), array("unsigned char[3]"));
        assert_eq!(Some(("uint32_t [2]", 3)), array("uint32_t [2][3]"));
        assert_eq!(Some(24), size("uint32_t [2][3]"));
        assert_eq!(None, array("uint32_t [x][3]"));
        assert_eq!(None, array("uint32_t [2]junk[3]"));
        assert_eq!(None, array("char[]"));
        assert_eq!(None, array("[3]"));
        assert_eq!(None, array("char[x]"));
    }
}
