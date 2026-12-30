// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Known values in a console's dumps (atl-107.94): what somebody knew of a byte without reading the
//! dump that holds it, whether that shows where a field begins, and which widths the field may
//! have. The writer (atlas-measure's `hardware`) and the validator compute `known` of a
//! `measured/ps4/hardware/<lib>.json` by this one rule.
//!
//! A field begins at a known value where its place cannot be an accident, by one of two things:
//!
//! - two observations hold different known values there, and neither is 0. They are different where
//!   a byte that both hold differs: a number written with fewer bytes is the same value;
//! - two or more known values of one observation touch each other, and together have [`STRETCH`]
//!   bytes that are not 0. A value that is itself 0 ends such a stretch, and so does one that
//!   contradicts another.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{parse_dump, written};

/// The bytes that are not 0 that touching known values need together.
pub const STRETCH: usize = 3;

/// The widths of an integer.
const WIDTHS: [u64; 4] = [1, 2, 4, 8];

/// What a known value is, as whoever knew it wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Little-endian, of all its bytes.
    Integer,
    /// With its ending zero.
    Text,
    /// Bytes of no other meaning.
    Bytes,
}

/// One value known at an offset, in one observation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KnownValue {
    pub run: String,
    pub tag: String,
    pub kind: Kind,
    /// As a dump is written.
    pub bytes: String,
    /// The value as a reader reads it: `0x1a4000`, `"synth.bin"`.
    pub reads_as: String,
    /// What it is known from (docs/hardware-schema.md, "Known values").
    pub source: Value,
}

/// What shows that a field begins at an offset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proof {
    /// How many different values that are not 0 are known there, where more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub values: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stretch: Option<Stretch>,
}

/// Known values of one observation that touch each other, `[from, end)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stretch {
    pub from: u64,
    pub end: u64,
    /// How many of their bytes are not 0.
    pub not_zero: usize,
    /// The values that touch the next one only by the width the run's record gives them: each reads
    /// the same with fewer bytes, and without them nothing shows a field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given_widths: Vec<GivenWidth>,
}

/// The width a run's record gives the value at an offset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GivenWidth {
    pub offset: u64,
    pub bytes: u64,
}

/// The widths a field that begins at a known value may have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widths {
    /// An integer's, each of which reads as every value known there.
    Integer(Vec<u64>),
    /// Of text or bytes: the most bytes a value filled, and as many as may be of the field.
    Between(u64, u64),
}

impl Widths {
    pub fn allow(&self, width: u64) -> bool {
        match self {
            Widths::Integer(fit) => fit.contains(&width),
            Widths::Between(least, most) => (*least..=*most).contains(&width),
        }
    }

    /// The only one, where there is one: the width is then shown too.
    pub fn only(&self) -> Option<u64> {
        match self {
            Widths::Integer(fit) => fit.first().copied().filter(|_| fit.len() == 1),
            Widths::Between(least, most) => (least == most).then_some(*least),
        }
    }
}

/// What is known at one offset of a structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub offset: u64,
    /// By run, then tag.
    pub values: Vec<KnownValue>,
    /// `None` where the values do not show that a field begins there: see `why_not`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proved: Option<Proof>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
    /// Of the field, where one begins there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widths: Option<Widths>,
}

/// An observation's dump, and what the call wrote of it: `[from, end)`.
struct Dump {
    bytes: Vec<Option<u8>>,
    from: u64,
    end: u64,
}

/// The value of `bytes`, little-endian; `None` past eight of them.
pub fn integer(bytes: &[u8]) -> Option<u64> {
    let mut all = [0; 8];
    all.get_mut(..bytes.len())?.copy_from_slice(bytes);
    Some(u64::from_le_bytes(all))
}

/// The text of `bytes` that end with their one zero.
pub fn text(bytes: &[u8]) -> Option<&str> {
    let (zero, text) = bytes.split_last()?;
    let printable = |b: &u8| (0x20..0x7f).contains(b);
    let good = *zero == 0 && !text.is_empty() && text.iter().all(printable);
    good.then(|| std::str::from_utf8(text).ok()).flatten()
}

/// What `values` (the offset of each, and the value) show of the structure `observations` are of,
/// by offset. ⚠ A value whose observation is not listed, whose calls failed or were seen in one fill
/// only, or whose bytes are masked or not in the dump, is refused: it is no known value.
pub fn known(observations: &[Value], values: Vec<(u64, KnownValue)>) -> Result<Vec<Known>, String> {
    let mut dumps: Dumps = BTreeMap::new();
    for o in observations {
        let (Some(run), Some(tag)) = (o["run"].as_str(), o["tag"].as_str()) else {
            continue;
        };
        let bytes = o["first_fill_dump"].as_str().and_then(parse_dump);
        if let (Some(bytes), Some((from, end))) = (bytes, written(o)) {
            dumps.insert((run, tag), Dump { bytes, from, end });
        }
    }
    let mut at: BTreeMap<u64, Vec<(KnownValue, Vec<u8>)>> = BTreeMap::new();
    for (offset, value) in values {
        let here = format!("the value known at +{offset:#x} of {}", value.tag);
        let bytes = parse_dump(&value.bytes)
            .filter(|b| !b.is_empty())
            .ok_or_else(|| format!("{here} is hex bytes"))?;
        let bytes: Vec<u8> = bytes
            .into_iter()
            .collect::<Option<_>>()
            .ok_or_else(|| format!("{here} is masked, and a masked value is not known"))?;
        let fits = match value.kind {
            Kind::Integer => WIDTHS.contains(&(bytes.len() as u64)),
            Kind::Text => text(&bytes).is_some(),
            Kind::Bytes => true,
        };
        if !fits {
            return Err(format!("{here} is not {}", value.kind.what()));
        }
        let dump = dumps
            .get(&(value.run.as_str(), value.tag.as_str()))
            .ok_or_else(|| {
                format!(
                    "{here}: run {} has no observation of it whose two calls returned 0 and wrote \
                     the same bytes",
                    value.run
                )
            })?;
        if !dump.holds(offset, &bytes) {
            return Err(format!(
                "{here}: the dump does not hold {} there",
                value.bytes
            ));
        }
        at.entry(offset).or_default().push((value, bytes));
    }
    for values in at.values_mut() {
        values
            .sort_by(|(a, _), (b, _)| (&a.run, &a.tag, &a.bytes).cmp(&(&b.run, &b.tag, &b.bytes)));
        values.dedup_by(|(a, _), (b, _)| a == b);
    }
    let shown = shown(&at, &dumps);
    Ok(at
        .into_iter()
        .zip(shown)
        .map(|((offset, values), (_, shown))| {
            let (proved, widths, why_not) = match shown {
                Ok((proof, widths)) => (Some(proof), Some(widths), None),
                Err(why) => (None, None, Some(why)),
            };
            let values = values.into_iter().map(|(v, _)| v).collect();
            Known {
                offset,
                values,
                proved,
                why_not,
                widths,
            }
        })
        .collect())
}

/// What the values of each offset show, or why they show no field.
type Shown = BTreeMap<u64, Result<(Proof, Widths), String>>;

/// ⚠ Values that contradict each other are refused, and lend nothing to a stretch either. A
/// refusal can take another proof away, so all is looked at again until nothing more is refused.
fn shown(at: &At, dumps: &Dumps) -> Shown {
    let mut refused: BTreeMap<u64, String> = at
        .iter()
        .filter_map(|(offset, values)| Some((*offset, contradiction(*offset, values, at)?)))
        .collect();
    loop {
        let good = |o: &u64| !refused.contains_key(o);
        let by = by_observation(at.iter().filter(|(o, _)| good(o)));
        let (sure, all) = (stretches(&by, at, true), stretches(&by, at, false));
        let mut out = Shown::new();
        let mut next = None;
        // From the last: a field's width ends where the next one shown begins.
        for (offset, values) in at.iter().rev() {
            let shows = match refused.get(offset) {
                Some(why) => Err(why.clone()),
                None => proof(*offset, values, &sure, &all),
            };
            let shows = shows.map(|proof| (proof, widths(*offset, values, next, dumps)));
            if shows.is_ok() {
                next = Some(*offset);
            }
            out.insert(*offset, shows);
        }
        let none = |w: &Widths| matches!(w, Widths::Integer(fit) if fit.is_empty());
        let empty = out.iter().filter_map(|(offset, shows)| match shows {
            Ok((_, widths)) if none(widths) => Some(*offset),
            _ => None,
        });
        let empty: Vec<u64> = empty.collect();
        if empty.is_empty() {
            return out;
        }
        let why = "no width of an integer reads as every value known here, so they show no field";
        refused.extend(empty.into_iter().map(|offset| (offset, why.to_string())));
    }
}

/// By run, then tag.
type Dumps<'a> = BTreeMap<(&'a str, &'a str), Dump>;

impl Kind {
    fn what(self) -> &'static str {
        match self {
            Kind::Integer => "an integer of 1, 2, 4 or 8 bytes",
            Kind::Text => "printable text with its one ending zero",
            Kind::Bytes => "bytes",
        }
    }
}

impl Dump {
    fn byte(&self, at: u64) -> Option<u8> {
        *self.bytes.get(usize::try_from(at).ok()?)?
    }

    fn holds(&self, offset: u64, bytes: &[u8]) -> bool {
        let end = offset.checked_add(bytes.len() as u64);
        self.from <= offset
            && end.is_some_and(|e| e <= self.end)
            && (offset..)
                .zip(bytes)
                .all(|(at, b)| self.byte(at) == Some(*b))
    }
}

type At = BTreeMap<u64, Vec<(KnownValue, Vec<u8>)>>;

/// The longest value each observation has at each offset, with its kind.
type ByObservation<'a> = BTreeMap<(&'a str, &'a str), BTreeMap<u64, (Kind, &'a [u8])>>;

fn by_observation<'a>(
    at: impl Iterator<Item = (&'a u64, &'a Vec<(KnownValue, Vec<u8>)>)>,
) -> ByObservation<'a> {
    let mut by = ByObservation::new();
    for (offset, values) in at {
        for (v, bytes) in values {
            let of = by.entry((&v.run, &v.tag)).or_default();
            let longest = of.entry(*offset).or_insert((v.kind, bytes));
            if bytes.len() > longest.1.len() {
                *longest = (v.kind, bytes);
            }
        }
    }
    by
}

/// Whether the `width` of the integer at `offset` is the record's choice alone: every value known
/// there reads the same with fewer bytes.
fn given(at: &At, offset: u64, kind: Kind, width: u64) -> bool {
    let values = at.get(&offset).into_iter().flatten();
    let used = values.map(|(_, b)| trimmed(b).len() as u64).max();
    kind == Kind::Integer && WIDTHS.iter().any(|w| used <= Some(*w) && *w < width)
}

/// The stretches of known values: at least two that touch, none of them 0. `sure`: where they touch
/// whatever width a record gave ([`given`]).
fn stretches(by: &ByObservation, at: &At, sure: bool) -> Vec<Stretch> {
    let mut out = Vec::new();
    for values in by.values() {
        let mut open: Option<(Stretch, usize)> = None;
        // The value before, where its end is only where the record puts it.
        let mut before: Option<GivenWidth> = None;
        for (offset, (kind, bytes)) in values {
            let not_zero = bytes.iter().filter(|b| **b != 0).count();
            let end = offset + bytes.len() as u64;
            let touches = |s: &Stretch| s.end == *offset && !(sure && before.is_some());
            match &mut open {
                Some((s, values)) if not_zero > 0 && touches(s) => {
                    s.end = end;
                    s.not_zero += not_zero;
                    s.given_widths.extend(before.take());
                    *values += 1;
                }
                _ => {
                    let next = Stretch {
                        from: *offset,
                        end,
                        not_zero,
                        given_widths: Vec::new(),
                    };
                    let next = (not_zero > 0).then_some((next, 1));
                    out.extend(std::mem::replace(&mut open, next));
                }
            }
            let width = bytes.len() as u64;
            before = given(at, *offset, *kind, width).then_some(GivenWidth {
                offset: *offset,
                bytes: width,
            });
        }
        out.extend(open);
    }
    let enough = |(s, values): &(Stretch, usize)| *values > 1 && s.not_zero >= STRETCH;
    out.into_iter().filter(enough).map(|(s, _)| s).collect()
}

/// Why the values at `offset` contradict each other or one known beside them, where they do.
fn contradiction(offset: u64, values: &[(KnownValue, Vec<u8>)], at: &At) -> Option<String> {
    let end_of = |values: &[(KnownValue, Vec<u8>)]| {
        let longest = values.iter().map(|(_, b)| b.len()).max();
        longest.unwrap_or(0) as u64
    };
    // Two known values that share bytes and begin at two places cannot both be fields.
    let inside = at.range(offset + 1..offset + end_of(values)).next();
    if let Some((other, _)) = inside {
        return Some(format!(
            "the value known at +{other:#x} begins inside this one, so neither shows a field"
        ));
    }
    let around = at.range(..offset).find(|(o, v)| *o + end_of(v) > offset);
    if let Some((other, _)) = around {
        return Some(format!(
            "this value begins inside the one known at +{other:#x}, so neither shows a field"
        ));
    }
    let kinds: BTreeSet<Kind> = values.iter().map(|(v, _)| v.kind).collect();
    (kinds.len() > 1)
        .then(|| "the values known here are of two kinds, so they show no field".to_string())
}

/// What shows that a field begins at `offset`, or why nothing does, for a reader. A stretch that is
/// `sure` is taken before one of `all`.
fn proof(
    offset: u64,
    values: &[(KnownValue, Vec<u8>)],
    sure: &[Stretch],
    all: &[Stretch],
) -> Result<Proof, String> {
    let not_zero = values.iter().map(|(_, b)| b.as_slice());
    let not_zero: BTreeSet<&[u8]> = not_zero.filter(|b| !trimmed(b).is_empty()).collect();
    if not_zero.is_empty() {
        return Err("the only value known here is 0, and 0 proves nothing".into());
    }
    // Two values are different where a byte that both hold differs: one that another begins with is
    // that value, seen at another width.
    let longer = |b: &&&[u8]| !not_zero.iter().any(|o| o != *b && o.starts_with(b));
    let different = not_zero.iter().filter(longer).count();
    let covers = |stretches: &[Stretch]| {
        let here = stretches
            .iter()
            .filter(|s| s.from <= offset && offset < s.end);
        here.max_by_key(|s| s.not_zero).cloned()
    };
    let proof = Proof {
        values: (different > 1).then_some(different),
        stretch: covers(sure).or_else(|| covers(all)),
    };
    if proof == Proof::default() {
        return Err(format!(
            "one value is known here, and it does not touch another so that both have together \
             {STRETCH} bytes that are not 0: it may stand here by accident"
        ));
    }
    Ok(proof)
}

/// `bytes` without the zeros that end them.
fn trimmed(bytes: &[u8]) -> &[u8] {
    let used = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
    &bytes[..used]
}

fn dump_of<'a>(dumps: &'a Dumps<'a>, value: &'a KnownValue) -> Option<&'a Dump> {
    dumps.get(&(value.run.as_str(), value.tag.as_str()))
}

/// The widths of the field that begins at `offset`, the next one at `next`.
fn widths(
    offset: u64,
    values: &[(KnownValue, Vec<u8>)],
    next: Option<u64>,
    dumps: &Dumps,
) -> Widths {
    let end = dumps.values().map(|d| d.end).min().unwrap_or(offset);
    let room = next.unwrap_or(end).min(end).saturating_sub(offset);
    let used = |b: &[u8]| trimmed(b).len() as u64;
    // The bytes from `offset` on that are what `value` holds and zeros after them.
    let zeros = |dump: &Dump, from: u64| {
        (from..room)
            .find(|i| dump.byte(offset + i) != Some(0))
            .unwrap_or(room)
    };
    let kind = values.first().map(|(v, _)| v.kind);
    if kind == Some(Kind::Integer) {
        let fit = |w: &u64| {
            *w <= room
                && values.iter().all(|(v, b)| {
                    used(b) <= *w && dump_of(dumps, v).is_some_and(|d| zeros(d, used(b)) >= *w)
                })
        };
        return Widths::Integer(WIDTHS.into_iter().filter(fit).collect());
    }
    let mut least = values
        .iter()
        .map(|(_, b)| b.len() as u64)
        .max()
        .unwrap_or(0);
    let mut most = room;
    for (v, b) in values {
        most = most.min(dump_of(dumps, v).map_or(0, |d| zeros(d, b.len() as u64)));
    }
    if kind == Some(Kind::Text) {
        // Every call filled the field, whether its text was known before or not.
        for dump in dumps.values() {
            let of_text = |i: &u64| {
                let byte = dump.byte(offset + i);
                byte.is_some_and(|b| (0x20..0x7f).contains(&b))
            };
            let length = (0..room).find(|i| !of_text(i)).unwrap_or(room);
            if dump.byte(offset + length) == Some(0) && length < room {
                least = least.max(length + 1);
                most = most.min(zeros(dump, length));
            }
        }
    }
    Widths::Between(least, most.max(least))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An observation `tag` that wrote `[first, first + dump.len())`, of bytes 0xaa before it.
    fn wrote(tag: &str, first: usize, dump: &[u8]) -> Value {
        let whole = [vec![0xaa; first], dump.to_vec()].concat();
        json!({"run": "synth", "tag": tag, "rc": [0, 0],
               "written": {"first": first, "end": whole.len()},
               "one_fill_only": {"0xaa": 0, "0x55": 0},
               "first_fill_dump": super::super::hex_string(&whole)})
    }

    fn value(tag: &str, bytes: &[u8]) -> KnownValue {
        KnownValue {
            run: "synth".into(),
            tag: tag.into(),
            kind: Kind::Integer,
            bytes: super::super::hex_string(bytes),
            reads_as: "a test".into(),
            source: Value::Null,
        }
    }

    /// A byte the call did not write is of no value, though the dump holds it. The control lies
    /// one byte on.
    #[test]
    fn a_value_before_what_was_written_is_refused() {
        let wrote = [wrote("a", 4, &[1, 2, 3, 4])];
        let known = |at, bytes: &[u8]| known(&wrote, vec![(at, value("a", bytes))]);
        assert!(known(4, &[1]).is_ok());
        let refused = known(3, &[0xaa]).expect_err("refused");
        assert!(refused.contains("does not hold aa there"), "{refused}");
    }

    /// Of one place written at two widths, the longer value is the one that touches the next.
    #[test]
    fn the_longest_value_of_a_place_is_the_one_that_touches() {
        let wrote = [wrote("a", 0, &[1, 0, 0, 0, 2, 3])];
        let proved = |first: &[&[u8]]| {
            let mut values = vec![(4, value("a", &[2, 3]))];
            values.extend(first.iter().map(|b| (0, value("a", b))));
            let known = known(&wrote, values).expect("known");
            known.iter().all(|k| k.proved.is_some())
        };
        assert!(proved(&[&[1], &[1, 0, 0, 0]]));
        assert!(!proved(&[&[1]]));
    }

    /// A field ends where the call that wrote least ends, though nothing was known of that call. The
    /// control is the same without it.
    #[test]
    fn a_width_lies_in_what_every_call_wrote() {
        let widths = |more: Option<Value>| {
            let mut calls = vec![wrote("a", 0, &[1, 0, 0, 0]), wrote("b", 0, &[2, 0, 0, 0])];
            calls.extend(more);
            let values = vec![(0, value("a", &[1])), (0, value("b", &[2]))];
            known(&calls, values).expect("known")[0].widths.clone()
        };
        let short = wrote("c", 0, &[3, 0]);
        assert_eq!(widths(Some(short)), Some(Widths::Integer(vec![1, 2])));
        assert_eq!(widths(None), Some(Widths::Integer(vec![1, 2, 4])));
    }

    /// A given width is listed where the proof needs it: not of a place that values touch in
    /// without it, and not of a text, whose zero ends it.
    #[test]
    fn a_given_width_is_listed_only_where_the_proof_needs_it() {
        let given = |first: KnownValue| {
            let calls = [wrote("a", 0, &[0x41, 0, 2, 3, 4, 5])];
            let two = |at, b: &[u8]| (at, value("a", b));
            let values = vec![(0, first), two(2, &[2, 3]), two(4, &[4, 5])];
            let known = known(&calls, values).expect("known").into_iter();
            let stretch = known.map(|k| k.proved.expect("proved").stretch.expect("a stretch"));
            stretch
                .map(|s| (s.from, s.given_widths.len()))
                .collect::<Vec<_>>()
        };
        let number = value("a", &[0x41, 0]);
        assert_eq!(given(number.clone()), [(0, 1), (2, 0), (2, 0)]);
        let text = KnownValue {
            kind: Kind::Text,
            ..number
        };
        assert_eq!(given(text), [(0, 0), (0, 0), (0, 0)]);
    }
}
