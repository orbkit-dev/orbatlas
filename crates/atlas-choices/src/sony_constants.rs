// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The integer constants of Sony's own assemblies, read from the person's store at run time
//! (decision-25 amended 2027-01-01): what a `sony-constant` source of a name is held to, and what
//! a search finds a source in. They are the assemblies that the error codes are read from
//! ([`crate::error_codes::assemblies`]), which lie in the firmware's own directory: no game's and no
//! caller's is read.
//!
//! ⚠ As the error codes' table, this one lives only in the store and in memory. A search answers
//! with [`MOST`] constants at most and says how many there are, and it has no next page.

use std::collections::BTreeSet;
use std::path::Path;

use crate::cil::Constant;
use crate::error_codes::{assemblies, has_the_form_of_an_error, ErrorCodes};
use crate::names::{is_sonys, spelled_by_us};

/// How many constants a search answers with at most (owner, 2027-01-01).
pub const MOST: usize = 20;

/// The constants of one firmware, each assembly by its path below the firmware's directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SonyConstants {
    assemblies: Vec<(String, Vec<Constant>)>,
    /// Every name and every number that the error codes' table of these assemblies has.
    errors: (BTreeSet<String>, BTreeSet<u32>),
}

/// How many letters and digits a word has at least that a constant is found by.
pub const SHORTEST: usize = 3;

/// The words of a search, or of a name: what stands between the characters that are no letters or
/// digits.
pub fn words_of(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|w| !w.is_empty());
    words.map(String::from).collect()
}

/// Whether `word` asks for too much to find a constant by: a letter or two, and `sce`, which every
/// name has.
fn finds_too_much(word: &str) -> bool {
    word.chars().count() < SHORTEST || word.eq_ignore_ascii_case("sce")
}

/// What a search asks for: the words that the type or the field has, in their order, the number, or
/// both. A word that finds too much is left out of the search and orders the answers alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Search {
    pub words: Vec<String>,
    pub value: Option<i64>,
}

impl Search {
    /// The words that the search leaves out, each once.
    pub fn left_out(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for word in self.words.iter().filter(|w| finds_too_much(w)) {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(word)) {
                out.push(word.clone());
            }
        }
        out
    }

    /// Whether every word is one that the search leaves out.
    pub fn is_of_left_out_words(&self) -> bool {
        !self.words.is_empty() && self.words.iter().all(|w| finds_too_much(w))
    }
}

/// What a search found: at most [`MOST`], and how many there are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found<'a> {
    /// The assembly and the constant.
    pub constants: Vec<(&'a str, &'a Constant)>,
    pub total: usize,
}

impl SonyConstants {
    pub fn of(assemblies: Vec<(String, Vec<Constant>)>) -> SonyConstants {
        let table = ErrorCodes::of(&assemblies);
        let numbers = table.codes.keys().copied().collect();
        let names = table.codes.into_values();
        let errors =
            names.flat_map(|n| std::iter::once(n.name).chain(n.also.into_iter().map(|a| a.0)));
        SonyConstants {
            errors: (errors.collect(), numbers),
            assemblies,
        }
    }

    /// The constants of the firmware whose modules lie in `firmware`.
    pub fn read(firmware: &Path) -> SonyConstants {
        SonyConstants::of(assemblies(firmware))
    }

    pub fn is_empty(&self) -> bool {
        self.assemblies.iter().all(|(_, c)| c.is_empty())
    }

    /// Every constant of the field `field` of the type `ty` in the assembly `image`.
    pub fn of_field<'a>(
        &'a self,
        image: &'a str,
        ty: &'a str,
        field: &'a str,
    ) -> impl Iterator<Item = &'a Constant> {
        let at = self
            .assemblies
            .iter()
            .filter(move |(path, _)| path == image);
        at.flat_map(|(_, constants)| constants)
            .filter(move |c| c.name == field && c.path() == ty)
    }

    /// Whether `c` is an error code, whatever the type is called that it is of: its name is one that
    /// the error codes' table of this firmware has, or its number is and its name is none of Sony's
    /// for C, or it has the form of one ([`has_the_form_of_an_error`]), since the table does not have
    /// every code. A colour or a key may have the number of a code, and its name for C then says what
    /// it is.
    pub fn is_error(&self, c: &Constant) -> bool {
        let (names, numbers) = &self.errors;
        let numbered = || spelled_by_us(&c.name) && c.word().is_some_and(|w| numbers.contains(&w));
        names.contains(&c.name)
            || numbered()
            || has_the_form_of_an_error(&c.name, c.value, c.integer)
    }

    /// The constants that `search` asks for. First is the one whose whole name the words are, alone
    /// or after words of its type; then those with the most of the words that the search leaves out;
    /// then those whose field has every other word. One that a source may not cite is not among them:
    /// another vendor's ([`is_sonys`]), and an error code ([`Self::is_error`]), whose name is taken by
    /// its own way.
    pub fn find(&self, search: &Search) -> Found<'_> {
        let asked: Vec<String> = search.words.iter().map(|w| w.to_lowercase()).collect();
        let (left_out, words): (Vec<&String>, Vec<&String>) =
            asked.iter().partition(|w| finds_too_much(w));
        // The words are the end of the type and the name, and the whole name is among them.
        let exact = |ty: &str, name: &str| {
            let name = words_of(&name.to_lowercase());
            let whole = [words_of(&ty.to_lowercase()), name.clone()].concat();
            asked.len() >= name.len() && whole.ends_with(&asked)
        };
        let has = |text: &str| {
            let text = text.to_lowercase();
            words.iter().all(|w| text.contains(w.as_str()))
        };
        let mut found = Vec::new();
        for (image, constants) in &self.assemblies {
            for c in constants {
                if search.value.is_some_and(|v| !c.is(v)) || self.is_error(c) {
                    continue;
                }
                let ty = c.path();
                let whole = format!("{ty} {}", c.name);
                if !has(&whole) || !is_sonys(&ty, &c.name) {
                    continue;
                }
                let whole = whole.to_lowercase();
                let lacks = left_out.iter().filter(|w| !whole.contains(w.as_str()));
                let order = (
                    (!exact(&ty, &c.name), lacks.count(), !has(&c.name)),
                    c.name.len(),
                    ty.clone(),
                    c.name.as_str(),
                );
                found.push((order, image.as_str(), c));
            }
        }
        found.sort_by(|(a, x, _), (b, y, _)| (a, x).cmp(&(b, y)));
        // An assembly that has a copy of another's type says nothing more.
        let mut seen = BTreeSet::new();
        found.retain(|((_, _, ty, name), _, c)| {
            seen.insert((ty.clone(), name.to_string(), c.value, c.integer))
        });
        Found {
            total: found.len(),
            constants: found.iter().take(MOST).map(|(_, i, c)| (*i, *c)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(namespace: &str, ty: &str, name: &str, value: u64) -> Constant {
        Constant {
            namespace: namespace.into(),
            type_name: ty.into(),
            outer: String::new(),
            name: name.into(),
            value,
            integer: crate::cil::Integer::of_name("uint32_t").unwrap(),
        }
    }

    fn search(words: &[&str], value: Option<i64>) -> Search {
        let words = words.iter().map(|w| w.to_string()).collect();
        Search { words, value }
    }

    /// A search finds a constant by words of its type or field, in any case, and by its number. The
    /// controls are a word that nothing has and the same field at another number; another vendor's
    /// constant and an error code are never an answer, and a copy of a type is one.
    #[test]
    fn a_search_finds_by_words_and_by_number() {
        let pad = [
            constant("Sce.Tiny", "Buttons", "Cross", 0x80),
            constant("Sce.Tiny", "Buttons", "CrossOld", 0x81),
            constant("Sce.Tiny.Cross", "Other", "Left", 0x80),
            constant("System.Net", "Cross", "Cross", 0x80),
            constant("Sce.Tiny", "ErrorCode", "SCE_TINY_CROSS_LOST", 0x80ff_0001),
            // The same code in a type of another name, and one that only such a type has.
            constant("Sce.Tiny", "Codes", "SCE_TINY_CROSS_LOST", 0x80ff_0001),
            constant("Sce.Tiny", "Codes", "SCE_TINY_ERROR_CROSS", 0x80ff_0002),
            // A code by its number, and a colour that has the number of one.
            constant("Sce.Tiny", "ErrorCode", "SCE_TINY_RED_LOST", 0x80ff_0003),
            constant("Sce.Tiny", "Results", "RedGone", 0x80ff_0003),
            constant("Sce.Tiny", "Colours", "SCE_TINY_COLOUR_RED", 0x80ff_0003),
            // No codes, with the top bit or the word.
            constant("Sce.Tiny", "Keys", "SCE_TINY_KEY_CIRCLE", 0x8000_0001),
            constant("Sce.Tiny", "Keys", "SCE_TINY_CIRCLE_ERROR", 2),
        ];
        let table = SonyConstants::of(vec![
            ("a.dll.sprx".into(), pad.to_vec()),
            ("b.dll.sprx".into(), pad[..1].to_vec()),
        ]);
        let names = |s: &Search| -> Vec<(String, String)> {
            let found = table.find(s);
            assert_eq!(found.total, found.constants.len());
            let of = |(i, c): &(&str, &Constant)| (i.to_string(), c.name.clone());
            found.constants.iter().map(of).collect()
        };
        let a = |name: &str| ("a.dll.sprx".to_string(), name.to_string());
        let cross = search(&["cross"], None);
        assert_eq!(vec![a("Cross"), a("CrossOld"), a("Left")], names(&cross));
        assert_eq!(
            vec![a("Cross")],
            names(&search(&["BUTTONS", "cross"], Some(0x80)))
        );
        let circles = ["SCE_TINY_KEY_CIRCLE", "SCE_TINY_CIRCLE_ERROR"].map(a);
        assert_eq!(circles.to_vec(), names(&search(&["circle"], None)));
        assert!(names(&search(&["square"], None)).is_empty());
        assert!(names(&search(&["Cross"], Some(0x82))).is_empty());
        let red = search(&[], Some(0x80ff_0003));
        assert_eq!(vec![a("SCE_TINY_COLOUR_RED")], names(&red));
        for code in [0x80ff_0001, 0x80ff_0002] {
            assert!(names(&search(&[], Some(code))).is_empty());
        }
    }

    /// A whole name finds its constant first, though `sce` and a short word find nothing by
    /// themselves. The controls are the same search without the word, which has another order, and a
    /// word that is not left out.
    #[test]
    fn a_whole_name_is_found_first() {
        let table = SonyConstants::of(vec![(
            "a".into(),
            vec![
                constant("Sce.Tiny", "Pad", "ButtonLeftPad", 1),
                constant("Sce.Tiny", "Pad", "SCE_PAD_BUTTON_LEFT", 2),
                constant("Sce.Tiny", "Pad", "SCE_PAD_LEFT_BUTTON", 3),
                constant("Sce.Tiny", "Pad", "L2", 4),
                constant("Sce.Tiny", "Pad", "Up", 5),
                constant("Sce.Tiny", "Pad", "L1", 6),
                constant("Sce.Tiny.Old", "Pads", "Up", 7),
                constant("Sce.Tiny", "Inner", "PadUpL1", 8),
                constant("Sce.Tiny", "Inner", "PadOld", 9),
            ],
        )]);
        let first = |words: &str| {
            let words = words_of(words);
            let search = Search { words, value: None };
            let found = table.find(&search);
            let numbers: Vec<u64> = found.constants.iter().map(|(_, c)| c.value).collect();
            (numbers, search.left_out())
        };
        let left = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        // As the name stands, and its words in another order.
        assert_eq!(
            first("SCE_PAD_BUTTON_LEFT"),
            (vec![2, 1, 3], left(&["SCE"]))
        );
        assert_eq!(
            first("sce_pad_left_button"),
            (vec![3, 1, 2], left(&["sce"]))
        );
        assert_eq!(first("left pad button"), (vec![1, 2, 3], left(&[])));
        // The end of a name is not the whole of it.
        assert_eq!(first("button"), (vec![1, 2, 3], left(&[])));
        // After the words of its type, and a part of them.
        let all = |words| first(words).0;
        assert_eq!(all("Sce.Tiny.Old.Pads Up")[0], 7);
        assert_eq!(all("Sce.Tiny.Pad Up")[0], 5);
        assert_eq!(first("pads, Up"), (vec![7], left(&["Up"])));
        // A short word orders what the others find: first the whole name, then who has the word.
        assert_eq!(all("pad L1")[..3], [6, 8, 9]);
        assert_eq!(all("pad")[..2], [9, 8]);
        assert_eq!(all("pad L1").len(), all("pad").len());
        assert_eq!(first("pad l1 L1 sce").1, left(&["l1", "sce"]));
        assert!(all("pad L1 square").is_empty());
        let only = |words: &str| {
            let words = words_of(words);
            Search { words, value: None }.is_of_left_out_words()
        };
        assert_eq!(["sce l1", "sce pad", ""].map(only), [true, false, false]);
    }

    /// A search answers with 20 constants at most and says how many there are. The control is the
    /// one below that.
    #[test]
    fn a_search_has_a_limit() {
        let many = |n: u64| {
            let of = |i| constant("Sce.Tiny", "Many", &format!("Value{i}"), i);
            let table = SonyConstants::of(vec![("a".into(), (0..n).map(of).collect())]);
            let found = table.find(&search(&["value"], None));
            (found.constants.len(), found.total)
        };
        assert_eq!([(19, 19), (20, 20), (20, 21)], [19, 20, 21].map(many));
    }
}
