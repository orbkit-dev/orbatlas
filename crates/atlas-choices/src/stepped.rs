// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What an array of a structure rests on where the code reaches it only at `base + index * step`
//! (atl-107.48): one rule for an edit, a submission, `check` and a review. measured/ lists the
//! accesses at a known address, so these are read from the image by who has it (atlas-app's
//! `global_index`), and handed to [`crate::annotations::check_with`].
//!
//! An access whose step is the element's size is held to the element's fields as one at a known
//! address is. An access of another step is no evidence of the array, and refuses it where nothing
//! else says the elements are of that size ([`conflict`]). What the count of elements rests on is
//! said ([`count_rests_on`]), and never as a measurement of the count.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use atlas_format::measured;
use serde_json::json;

use crate::annotations::Global;
use crate::reach::PIECE;

/// An access at `address + index * step` for an index the code computes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Access {
    /// Where it lands with every index 0.
    pub address: u64,
    /// The instruction.
    pub at: u64,
    pub function: u64,
    /// `read`, `write`, `read-write` or `address`, as measured/ spells them.
    pub access: &'static str,
    /// In bytes; `None` where only the address is taken.
    pub width: Option<u64>,
    /// The byte a store of more than one writes to each: what may be a clear, which neither begins a
    /// field nor crosses one ([`crate::names::is_clear`]).
    pub fill: Option<u8>,
    /// It is a piece of a copy in a function the element's address is given to, and not where the
    /// copy starts: it begins no field ([`crate::reach::is_piece`]).
    pub piece: bool,
    /// Every step it goes by, the largest first: an array inside the element has its own.
    pub steps: Vec<Step>,
    /// The calls to `function` from the one that computes the element's address, in order: none
    /// where that one makes the access itself (atl-107.84).
    pub through: Vec<u64>,
}

/// One index of an access.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Step {
    pub bytes: u64,
    pub bound: Option<Bound>,
}

/// The highest index the code lets through to the access.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bound {
    pub highest: u64,
    /// The comparison.
    pub at: u64,
    /// It ends a loop over the index; else it is a guard before the access.
    pub ends_a_loop: bool,
}

/// The image's indexed accesses of a range of its data.
pub enum Stepped<'a> {
    Read(&'a dyn Fn(Range<u64>) -> Vec<Access>),
    /// The image was not read, and why: what only its indexed accesses could support waits.
    Unread(&'a str),
}

impl Access {
    /// The access goes by the element of `g`.
    pub fn steps_by(&self, element: u64) -> bool {
        self.steps.iter().any(|s| s.bytes == element)
    }

    /// It as a layout's access is, for the rules of one, its offset the caller's to say.
    pub(crate) fn of_an_element(&self) -> measured::Access {
        let fill = self.fill.map(|byte| ("fill".to_string(), json!(byte)));
        let piece = self.piece.then(|| (PIECE.to_string(), json!(true)));
        measured::Access {
            access: self.access.to_string(),
            width: self.width.unwrap_or(0),
            at: Some(self.place()),
            zero: self.fill.map(|byte| Some(byte == 0)),
            rest: fill.into_iter().chain(piece).collect(),
            ..measured::Access::default()
        }
    }

    /// The instruction, and for one made through calls its function and each call, for a reader.
    pub fn place(&self) -> String {
        match self.through.as_slice() {
            [] => format!("{:#x}", self.at),
            calls => format!(
                "{:#x} in fn_{:x}, {}",
                self.at,
                self.function,
                through(calls)
            ),
        }
    }
}

/// The way to an access made in a function called, for a reader.
fn through(calls: &[u64]) -> String {
    let all: Vec<String> = calls.iter().map(|c| format!("{c:#x}")).collect();
    match all.as_slice() {
        [one] => format!("through the call at {one}"),
        _ => format!("through the calls at {}", all.join(", ")),
    }
}

/// The functions that reach `g` through an element's address they are given, each with the calls
/// that lead there; `None` where there is none. Said of the array, so that a reader sees which of
/// its evidence comes through a call.
pub fn through_calls(g: &Global, all: &[Access]) -> Option<String> {
    let ways: BTreeSet<(u64, &[u64])> = supporting(g, all)
        .into_iter()
        .filter(|a| !a.through.is_empty())
        .map(|a| (a.function, a.through.as_slice()))
        .collect();
    let said: Vec<String> = ways
        .iter()
        .take(SAID)
        .map(|(function, calls)| format!("fn_{function:x} {}", through(calls)))
        .collect();
    let more = match ways.len().saturating_sub(SAID) {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    (!said.is_empty()).then(|| {
        format!(
            "an element's address is handed to functions that reach its fields: {}{more}",
            said.join(", ")
        )
    })
}

/// How many functions [`through_calls`] names.
const SAID: usize = 6;

/// The accesses of `all` that support `g`: those that go by its element, and those of a loop that
/// goes by several of them a turn ([`unrolled`]).
pub fn supporting<'a>(g: &Global, all: &'a [Access]) -> Vec<&'a Access> {
    let element = g.element();
    let several = unrolled(g, all);
    all.iter()
        .filter(|a| {
            let turn = |s: &Step| several.contains(&s.bytes);
            a.steps_by(element) || (a.width.is_some() && a.steps.first().is_some_and(turn))
        })
        .collect()
}

/// An access as one of a turn: how far into the step, its kind and its width.
type Made<'a> = (u64, &'a str, u64);

/// How many different accesses of one step in one function are compared with each other at most.
const COMPARED: usize = 4096;

/// The steps, several elements of `g` each, whose accesses show the element in every function that
/// goes by them ([`repeats`]). One function whose accesses do not says the step is one element of
/// its own size, whatever the few accesses of another look like.
fn unrolled(g: &Global, all: &[Access]) -> BTreeSet<u64> {
    let element = g.element();
    let mut made: BTreeMap<u64, BTreeMap<u64, BTreeSet<Made<'_>>>> = BTreeMap::new();
    for a in all {
        let (Some(step), Some(width)) = (a.steps.first().map(|s| s.bytes), a.width) else {
            continue;
        };
        if element > 0 && step > element && step % element == 0 {
            let offset = a.address.wrapping_sub(g.at) % step;
            let of = made.entry(step).or_default().entry(a.function).or_default();
            of.insert((offset, a.access, width));
        }
    }
    made.retain(|step, functions| functions.values().all(|of| repeats(of, *step, element)));
    made.into_keys().collect()
}

/// Whether the accesses `of` one function show that its `step` is several elements: each one is
/// made again one element further, all the way round the step, and none of a smaller size says as
/// much. Where they repeat after less than `element`, or fill it with one value, nothing shows its
/// size; nor does one place an element where the step is two of them, which two equal fields half
/// a structure apart look like too.
fn repeats(of: &BTreeSet<Made<'_>>, step: u64, element: u64) -> bool {
    let again = |by: u64| {
        of.iter().all(|&(offset, access, width)| {
            let further = (u128::from(offset) + u128::from(by)) % u128::from(step);
            of.contains(&(further as u64, access, width))
        })
    };
    let Some(&(first, access, width)) = of.first() else {
        return false;
    };
    let smaller =
        |&&(offset, a, w): &&Made<'_>| (a, w) == (access, width) && (offset - first) % element != 0;
    let places: BTreeSet<u64> = of.iter().map(|(offset, ..)| offset % element).collect();
    of.len() <= COMPARED
        && (step / element > 2 || places.len() > 1)
        && of.iter().all(|(_, _, width)| *width < element)
        && again(element)
        && !of
            .iter()
            .filter(smaller)
            .any(|(offset, ..)| again(offset - first))
}

/// Why the steps the code goes by over `g` are not of its elements; `None` where one is, or where
/// they say nothing of them: a value after a value of its own width, or a step inside an element
/// that an access at a known address (`known`) supports.
pub fn conflict(g: &Global, all: &[Access], known: bool) -> Option<String> {
    let element = g.element();
    if g.count < 2 || !supporting(g, all).is_empty() {
        return None;
    }
    let (a, step) = all
        .iter()
        .filter_map(|a| Some((a, a.steps.first()?.bytes, a.width?)))
        .filter(|(_, step, width)| step != width)
        .filter(|(_, step, _)| !known || (*step > element && step % element != 0))
        .map(|(a, step, _)| (a, step))
        .max_by_key(|(_, step)| *step)?;
    Some(format!(
        "the code goes over the data at {:#x} in steps of {step:#x} bytes (fn_{:x}, instruction \
         {:#x}), and {} is {element:#x}: a step is one element, or several where the compiler \
         unrolled the loop, and then its accesses repeat after each. Nothing shows elements of \
         {element:#x} bytes. Give the structure {step:#x} bytes, or name a structure of that size; \
         for an unrolled loop, give it the bytes after which the accesses repeat",
        g.at, a.function, a.at, g.structure
    ))
}

/// What the count of `g`'s elements rests on, for its reader: the comparisons that bound the index
/// of an access to it, or that none was read. An index of the element's size or more that nothing
/// bounds leaves the access without one. The count itself is always a choice.
pub fn count_rests_on(g: &Global, all: &[Access]) -> String {
    let element = g.element();
    let bounds = supporting(g, all).into_iter().filter_map(|a| {
        // The access may begin in a later element than the first.
        let mut furthest = u128::from(a.address.checked_sub(g.at)?);
        let mut by = Vec::new();
        for step in a.steps.iter().filter(|s| s.bytes >= element) {
            let bound = step.bound.as_ref()?;
            let gone = u128::from(bound.highest).checked_mul(u128::from(step.bytes))?;
            furthest = furthest.checked_add(gone)?;
            if !by.contains(&bound) {
                by.push(bound);
            }
        }
        (!by.is_empty()).then(|| (furthest / u128::from(element) + 1, a, by))
    });
    // The furthest the code lets an index go says the most of the array.
    match bounds.max_by_key(|(n, a, _)| (*n, std::cmp::Reverse(a.at))) {
        Some((n, a, by)) => {
            let one = |bound: &&Bound| {
                let what = if bound.ends_a_loop {
                    "the end of a loop"
                } else {
                    "a guard"
                };
                format!(
                    "{what} in fn_{:x} (instruction {:#x})",
                    a.function, bound.at
                )
            };
            let what: Vec<String> = by.iter().map(one).collect();
            let agrees = if n == u128::from(g.count) {
                String::new()
            } else {
                format!(", not {}", g.count)
            };
            format!(
                "its count is a choice; {} let{} the code reach {n} element{}{agrees}",
                what.join(" and "),
                if by.len() == 1 { "s" } else { "" },
                if n == 1 { "" } else { "s" }
            )
        }
        None => "its count is a choice, and what it rests on is unknown: no loop or guard that \
                 bounds the code's index was read"
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn array(element: u64, count: u64) -> Global {
        Global {
            name: "g_slots".into(),
            structure: "SceSlot".into(),
            at: 0x1000,
            size: element * count,
            fields: Vec::new(),
            scalar: false,
            ty: None,
            count,
        }
    }

    fn access(address: u64, width: u64, steps: &[(u64, Option<Bound>)]) -> Access {
        Access {
            address,
            at: 0x40,
            function: 0x20,
            access: "read",
            width: Some(width),
            fill: None,
            piece: false,
            through: Vec::new(),
            steps: steps
                .iter()
                .cloned()
                .map(|(bytes, bound)| Step { bytes, bound })
                .collect(),
        }
    }

    #[test]
    fn a_step_of_another_size_is_a_conflict_and_the_element_s_is_none() {
        let by = |step| [access(0x1008, 4, &[(step, None)])];
        assert_eq!(conflict(&array(0x40, 4), &by(0x40), false), None);
        let why = conflict(&array(0x40, 4), &by(0x50), false).unwrap();
        assert!(why.contains("steps of 0x50") && why.contains("Give the structure 0x50"));
        assert!(conflict(&array(0x40, 4), &by(0x50), true).is_some());
        // One structure is no array, and its step may be one inside it.
        assert_eq!(conflict(&array(0x40, 1), &by(0x50), false), None);
        // A step inside the element says nothing beside an access at a known address.
        assert!(conflict(&array(0x40, 4), &by(8), false).is_some());
        assert_eq!(conflict(&array(0x40, 4), &by(8), true), None);
        // Values side by side are no elements.
        assert_eq!(conflict(&array(0x40, 4), &by(4), false), None);
    }

    #[test]
    fn only_a_function_called_is_said_to_be_given_the_element() {
        let own = access(0x1000, 4, &[(0x40, None)]);
        let given = Access {
            function: 0x99,
            through: vec![0x24, 0x28],
            ..own.clone()
        };
        let g = array(0x40, 4);
        assert_eq!(through_calls(&g, std::slice::from_ref(&own)), None);
        assert_eq!(
            through_calls(&g, &[own, given]).as_deref(),
            Some(
                "an element's address is handed to functions that reach its fields: fn_99 through \
                 the calls at 0x24, 0x28"
            )
        );
    }

    #[test]
    fn a_count_is_a_choice_with_its_bound_or_with_none() {
        let bound = |highest, ends_a_loop| Bound {
            highest,
            at: 0x30,
            ends_a_loop,
        };
        let said = |bound, count| {
            count_rests_on(&array(0x40, count), &[access(0x1008, 4, &[(0x40, bound)])])
        };
        let guard = said(Some(bound(3, false)), 4);
        assert!(guard.contains("a guard in fn_20 (instruction 0x30)"));
        assert!(guard.contains("reach 4 elements") && !guard.contains("not 4"));
        assert!(said(Some(bound(3, true)), 4).contains("the end of a loop"));
        assert!(said(Some(bound(7, false)), 4).contains("reach 8 elements, not 4"));
        assert!(said(None, 4).contains("unknown"));
        // A bound of an index of another step bounds nothing of the elements.
        let inner = [access(
            0x1008,
            4,
            &[(0x40, None), (4, Some(bound(3, false)))],
        )];
        assert!(count_rests_on(&array(0x40, 4), &inner).contains("unknown"));
    }

    #[test]
    fn an_index_nothing_bounds_leaves_the_count_unknown_and_two_bounds_add_up() {
        let bound = |highest| {
            Some(Bound {
                highest,
                at: 0x30 | (highest & 0xf),
                ends_a_loop: false,
            })
        };
        let said = |steps: &[(u64, Option<Bound>)]| {
            count_rests_on(&array(0x40, 16), &[access(0x1008, 4, steps)])
        };
        // table[i + j] and table[i][j], one of the two not bounded.
        assert!(said(&[(0x40, bound(3)), (0x40, None)]).contains("unknown"));
        assert!(said(&[(0x40, None), (0x40, bound(3))]).contains("unknown"));
        assert!(said(&[(0x100, None), (0x40, bound(3))]).contains("unknown"));
        // The controls: both bounded, and one inside the element that nothing bounds.
        let sum = said(&[(0x40, bound(3)), (0x40, bound(2))]);
        assert!(sum.contains("instruction 0x33") && sum.contains("instruction 0x32"));
        assert!(sum.contains("let the code reach 6 elements"), "{sum}");
        let rows = said(&[(0x100, bound(3)), (0x40, bound(3))]);
        assert!(
            rows.contains("reach 16 elements") && !rows.contains("not 16"),
            "{rows}"
        );
        assert!(said(&[(0x40, bound(3)), (8, None)]).contains("reach 4 elements"));
        // An access in a later element than the first reaches as much further.
        let later = [access(0x1088, 4, &[(0x40, bound(3))])];
        assert!(count_rests_on(&array(0x40, 16), &later).contains("reach 6 elements"));
        // An index the code can take past every address says nothing, and overflows nothing.
        let far = said(&[(1 << 63, bound(u64::MAX)), (0x40, bound(u64::MAX))]);
        assert!(far.contains("count is a choice"), "{far}");
    }

    /// A loop of eight elements a turn, the numbers of a real one: 0x11c bytes and 0x8e0 a turn.
    #[test]
    fn an_unrolled_loop_supports_the_element_its_accesses_repeat_after() {
        const ELEMENT: u64 = 0x11c;
        let turn = |of: &[(u64, u64)], element: u64, by: u64| -> Vec<Access> {
            let each = |k| {
                of.iter()
                    .map(move |(offset, width)| (k * element + offset, *width))
            };
            let bound = Some(Bound {
                highest: 1,
                at: 0x30,
                ends_a_loop: true,
            });
            (0..by)
                .flat_map(each)
                .map(|(at, width)| access(0x1000 + at, width, &[(element * by, bound.clone())]))
                .collect()
        };
        let pair = turn(&[(0, 4), (0x118, 4)], ELEMENT, 8);
        let right = array(ELEMENT, 16);
        assert_eq!(conflict(&right, &pair, false), None);
        assert_eq!(supporting(&right, &pair).len(), 16);
        assert!(count_rests_on(&right, &pair).contains("reach 16 elements"));
        // Another size, whether the step holds it a whole number of times or not.
        for wrong in [ELEMENT / 2, ELEMENT * 2, ELEMENT * 4, 0x100, 0x120] {
            let why = conflict(&array(wrong, 16), &pair, false);
            assert!(why
                .unwrap()
                .contains("the bytes after which the accesses repeat"));
        }
        // The control: one access of one element taken away, the step is an element of its own.
        for k in 0..pair.len() {
            let mut less = pair.clone();
            less.remove(k);
            assert!(conflict(&right, &less, false).is_some(), "{k}");
            assert!(supporting(&right, &less).is_empty());
        }
        // One made with another width or kind is not the same access.
        let mut other = pair.clone();
        other[3].width = Some(2);
        assert!(conflict(&right, &other, false).is_some());
        other = pair.clone();
        other[3].access = "write";
        assert!(conflict(&right, &other, false).is_some());
        // Four words that fill a structure of 0x20 bytes show no smaller one.
        let words = turn(&[(0, 8)], 8, 4);
        assert_eq!(words[0].steps[0].bytes, 0x20);
        for smaller in [8, 0x10] {
            assert!(conflict(&array(smaller, 16), &words, false).is_some());
        }
        assert_eq!(conflict(&array(0x20, 16), &words, false), None);
        // Two functions of one step each: a repeat is one function's own.
        let mut two = pair.clone();
        two[3].function = 0x99;
        assert!(supporting(&right, &two).is_empty());
    }

    /// Reads of 4 bytes by `function` at each of `offsets` of an element of `step`, 4 of them.
    fn reads(function: u64, step: u64, offsets: &[u64]) -> Vec<Access> {
        let guard = Bound {
            highest: 3,
            at: 0x30,
            ends_a_loop: false,
        };
        let steps = [(step, Some(guard))];
        let read = |offset| access(0x1000 + offset, 4, &steps);
        let mut all: Vec<Access> = offsets.iter().map(read).collect();
        all.iter_mut().for_each(|a| a.function = function);
        all
    }

    #[test]
    fn a_step_one_function_shows_to_be_an_element_is_unrolled_in_none() {
        // One function's accesses repeat half the step further, two places an element, and those
        // of another do not.
        let repeat = reads(0x10, 0x20, &[0, 4, 0x10, 0x14]);
        let other = reads(0x20, 0x20, &[0, 4, 0x10]);
        let (half, whole) = (array(0x10, 8), array(0x20, 4));
        for both in [
            [&repeat[..], &other].concat(),
            [&other[..], &repeat].concat(),
        ] {
            let why = conflict(&half, &both, false).unwrap();
            assert!(why.contains("in steps of 0x20 bytes"), "{why}");
            assert!(supporting(&half, &both).is_empty());
            assert!(count_rests_on(&half, &both).contains("unknown"));
            // The step's own size, with the number the guard lets through.
            assert_eq!(conflict(&whole, &both, false), None);
            assert!(count_rests_on(&whole, &both).contains("reach 4 elements"));
        }
        // The controls: the other function taken away, or one whose accesses repeat as well, or
        // one that goes by another step.
        let same = reads(0x20, 0x20, &[8, 0xc, 0x18, 0x1c]);
        let apart = reads(0x20, 0x44, &[0, 4]);
        for with in [&[][..], &same, &apart] {
            let all = [&repeat[..], with].concat();
            assert_eq!(conflict(&half, &all, false), None);
            let said = count_rests_on(&half, &all);
            assert!(said.contains("reach 8 elements"), "{said}");
        }
    }

    #[test]
    fn two_equal_fields_half_a_structure_apart_are_no_unrolled_loop() {
        // libScePigletv2VSH's shape: elements of 0x10, two functions; then one of them alone.
        let two = reads(0x10, 0x10, &[0, 8]);
        let three = reads(0x20, 0x10, &[0, 4, 8]);
        for all in [[&two[..], &three].concat(), two.clone()] {
            assert!(conflict(&array(8, 8), &all, false).is_some());
            assert!(count_rests_on(&array(8, 8), &all).contains("unknown"));
            assert_eq!(conflict(&array(0x10, 4), &all, false), None);
            assert!(count_rests_on(&array(0x10, 4), &all).contains("reach 4 elements"));
        }
        // One field read and written is one place still.
        let mut written = two.clone();
        written.iter_mut().for_each(|a| a.access = "write");
        let field = [&two[..], &written].concat();
        assert!(conflict(&array(8, 8), &field, false).is_some());
        // The controls: a second place in each half, and one place in each of three elements.
        let four = reads(0x10, 0x20, &[0, 4, 0x10, 0x14]);
        assert_eq!(conflict(&array(0x10, 8), &four, false), None);
        let turns = reads(0x10, 0x18, &[0, 8, 0x10]);
        assert_eq!(conflict(&array(8, 12), &turns, false), None);
        assert!(count_rests_on(&array(8, 12), &turns).contains("reach 12 elements"));
    }
}
