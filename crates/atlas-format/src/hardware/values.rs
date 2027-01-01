// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Numbers a run shows beside what a person at the console did or saw (atl-107.119): the program
//! printed the number of one field, and the person held the key it asked for, or answered what they
//! saw. The writer (atlas-measure's `hardware`) and the validator compute the `values` of a
//! `measured/ps4/hardware/<lib>.json` by this one rule, and `check` reads a constant's number there.
//!
//! An observation is one thing the person did or saw, with every number that went with it. It shows
//! its number where the two go together and with nothing else, over every observation of the same
//! field in the library's file, whatever group or run it is of: there is exactly one number, the
//! same thing has no other, no other thing has it, and another thing has a number.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The section of a hardware file that holds them, by the key a structure has.
pub const SECTION: &str = "values";

/// The key a measurement laid over with a console's runs has them under ([`alone`]), so that what
/// reads only the laid-over document holds a constant to them too.
pub const LAID: &str = "console_numbers";

/// Whose number it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// The call wrote it, and the program printed it.
    Returned,
    /// The program set it before the call.
    Given,
}

/// The person's part, in the words of the run's record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Person {
    Did(String),
    Saw(String),
}

impl Person {
    pub fn words(&self) -> &str {
        match self {
            Person::Did(words) | Person::Saw(words) => words,
        }
    }
}

/// One thing the person did or saw, and the numbers of the field that went with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    pub run: String,
    /// Its own in the run: what a source cites.
    pub tag: String,
    /// What the record reads from the same lines, by its name there. The numbers are compared over
    /// the field, not the group.
    pub group: String,
    /// The field of what the argument points to.
    pub offset: u64,
    pub bytes: u64,
    pub way: Way,
    /// The word of the log the number follows.
    pub word: String,
    pub person: Person,
    /// What the log has for the person's part.
    pub heard: String,
    /// Each once, `0x` and hex digits. None where no line gives one.
    pub values: Vec<String>,
    pub log_lines: Vec<u64>,
    /// Why the run's record does not count it. It shows nothing then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<String>,
    /// Why it shows no number ([`judge`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not: Option<String>,
}

impl Observation {
    /// The number it shows, or why it shows none, for a reader.
    pub fn number(&self) -> Result<u64, String> {
        if let Some(why) = &self.left_out {
            return Err(format!("the run's record leaves it out: {why}"));
        }
        if let Some(why) = &self.why_not {
            return Err(why.clone());
        }
        let one = self.values.first().and_then(|v| parsed(v));
        one.ok_or_else(|| NO_NUMBER.to_string())
    }

    /// Whether `value`, a constant's, is `number` in a field of `bytes`, read with a sign or
    /// without. The bytes a wider observation has beyond the field must be 0, and a narrower one
    /// shows a part of the field alone. The error is for a reader.
    pub fn holds(&self, number: u64, value: i64, bytes: u64) -> Result<bool, String> {
        if self.bytes < bytes {
            return Err(format!(
                "its {} byte(s) are a part of the field's {bytes}",
                self.bytes
            ));
        }
        let bits = bytes.saturating_mul(8).min(64);
        if bits == 64 {
            return Ok(value as u64 == number);
        }
        if number >> bits != 0 {
            return Err(format!(
                "its {} byte(s) hold {number:#x}, which does not fit in the field's {bytes}",
                self.bytes
            ));
        }
        let (least, past) = (-(1i128 << (bits - 1)), 1i128 << bits);
        let value = i128::from(value);
        Ok((least..past).contains(&value) && value.rem_euclid(past) == i128::from(number))
    }

    /// Whether `other` is of the same thing the person did or saw, by the log's words for it or by
    /// the record's. "RED" and "red" are one.
    fn same_part(&self, other: &Observation) -> bool {
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        same(&self.heard, &other.heard) || same(self.person.words(), other.person.words())
    }
}

/// Lines of a tag the record reads that have the field's word and are in none of its observations:
/// what was not compared, with the numbers each of them has (atl-107.119). Empty where the word is
/// there and no number follows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unread {
    pub run: String,
    /// The group that does not read them.
    pub group: String,
    pub offset: u64,
    pub log_lines: Vec<u64>,
    pub values: Vec<String>,
    /// The record's reason, or which groups read them for another field.
    pub why: String,
}

/// What a run's record does not count of a field: who accepts a number of it has to know of both,
/// whichever key of the record it stands under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Uncounted {
    LeftOut(Observation),
    Unread(Unread),
}

impl Uncounted {
    pub fn run(&self) -> &str {
        match self {
            Uncounted::LeftOut(o) => &o.run,
            Uncounted::Unread(u) => &u.run,
        }
    }

    pub fn values(&self) -> &[String] {
        match self {
            Uncounted::LeftOut(o) => &o.values,
            Uncounted::Unread(u) => &u.values,
        }
    }

    /// The record's reason.
    pub fn why(&self) -> &str {
        match self {
            Uncounted::LeftOut(o) => o.left_out.as_deref().unwrap_or_default(),
            Uncounted::Unread(u) => &u.why,
        }
    }

    /// Whether it gave a number that `seen` has.
    pub fn same_number(&self, seen: &Observation) -> bool {
        self.values().iter().any(|v| seen.values.contains(v))
    }

    /// What it is, for a reader: no more than the record and the log's words for it.
    pub fn words(&self) -> String {
        let what = match self {
            Uncounted::LeftOut(o) => format!("leaves out {} ({:?} in the log)", o.tag, o.heard),
            Uncounted::Unread(u) => format!("does not compare {} of its log", lines(&u.log_lines)),
        };
        let gave = given(self.values());
        format!("the record of run {} {what}, which gave {gave}", self.run())
    }
}

fn lines(numbers: &[u64]) -> String {
    let said: Vec<String> = numbers.iter().map(u64::to_string).collect();
    let many = if said.len() == 1 { "" } else { "s" };
    format!("line{many} {}", said.join(", "))
}

const NO_NUMBER: &str = "no line of the run gives a number for it";

fn parsed(value: &str) -> Option<u64> {
    u64::from_str_radix(value.strip_prefix("0x")?, 16).ok()
}

/// Write into each of `list`, every observation of one argument in a library's file, why it shows no
/// number, by the others of its field.
pub fn judge(list: &mut [Observation]) {
    let why: Vec<Option<String>> = list.iter().map(|o| why_not(o, list)).collect();
    for (o, why) in list.iter_mut().zip(why) {
        o.why_not = why;
    }
}

fn why_not(o: &Observation, list: &[Observation]) -> Option<String> {
    if o.left_out.is_some() {
        return None;
    }
    let value = match o.values.as_slice() {
        [] => return Some(NO_NUMBER.into()),
        [one] => one,
        many => {
            return Some(format!(
                "{} different numbers go with it ({}), so it shows none of them",
                many.len(),
                many.join(", ")
            ))
        }
    };
    let named = |found: Vec<&Observation>| -> String {
        let names = found.iter().map(|p| match p.run == o.run {
            true => p.tag.clone(),
            false => format!("{} of run {}", p.tag, p.run),
        });
        names.collect::<Vec<_>>().join(", ")
    };
    let (same, others): (Vec<&Observation>, Vec<&Observation>) = list
        .iter()
        .filter(|p| p.offset == o.offset && p.left_out.is_none())
        .filter(|p| (&p.run, &p.tag) != (&o.run, &o.tag))
        .partition(|p| o.same_part(p));
    let differ: Vec<&Observation> = same
        .into_iter()
        .filter(|p| p.values.iter().any(|v| v != value))
        .collect();
    if !differ.is_empty() {
        let values: BTreeSet<&str> = differ
            .iter()
            .flat_map(|p| p.values.iter().map(String::as_str))
            .filter(|v| v != value)
            .collect();
        return Some(format!(
            "the same thing gave {} in {}",
            values.into_iter().collect::<Vec<_>>().join(", "),
            named(differ)
        ));
    }
    let with_it = others.iter().filter(|p| p.values.contains(value));
    let with_it: Vec<&Observation> = with_it.copied().collect();
    if !with_it.is_empty() {
        return Some(format!("{value} goes with {} too", named(with_it)));
    }
    others.iter().all(|p| p.values.is_empty()).then(|| {
        "the field has no other number to compare it with, so nothing shows that the two go \
         together"
            .into()
    })
}

/// What the records do not count of the field that `seen` of `key` is of, in any run of `hardware`:
/// what they leave out, then what they do not read.
pub fn uncounted(hardware: &Value, key: &str, seen: &Observation) -> Vec<Uncounted> {
    let left = observations(hardware)
        .filter(|(k, o)| *k == key && o.offset == seen.offset && o.left_out.is_some())
        .map(|(_, o)| Uncounted::LeftOut(o));
    let unread = hardware[SECTION][key]["unread"].as_array();
    let unread = unread.into_iter().flatten();
    let unread = unread
        .filter_map(|u| Unread::deserialize(u).ok())
        .filter(|u| u.offset == seen.offset)
        .map(Uncounted::Unread);
    left.chain(unread).collect()
}

/// What `hardware`'s observations do not count, by run, a line for each: what a record leaves out,
/// and the lines with a field's word that it does not compare.
pub fn not_counted(hardware: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (key, o) in observations(hardware) {
        if let Some(why) = &o.left_out {
            let line = format!(
                "the record leaves out {} ({:?}) of {key} +{:#x}, which gave {}: {why}",
                o.tag,
                o.heard,
                o.offset,
                given(&o.values)
            );
            out.push((o.run.clone(), line));
        }
    }
    for (key, record) in hardware[SECTION].as_object().into_iter().flatten() {
        let list = record["unread"].as_array().into_iter().flatten();
        for u in list.filter_map(|u| Unread::deserialize(u).ok()) {
            let line = format!(
                "{} of {key} +{:#x} does not read {}, which gave {}: {}",
                u.group,
                u.offset,
                lines(&u.log_lines),
                given(&u.values),
                u.why
            );
            out.push((u.run, line));
        }
    }
    out
}

/// The numbers of an observation, for a reader.
pub fn given(values: &[String]) -> String {
    match values {
        [] => "no number".into(),
        values => values.join(" and "),
    }
}

/// `hardware` with its runs and these observations alone: what holds a constant to them, whatever
/// image its structures are of. `None` where it has no such observation.
pub fn alone(hardware: &Value) -> Option<Value> {
    hardware.get(SECTION)?;
    let kept = ["schema", "library", "runs", SECTION].into_iter();
    let kept = kept.filter_map(|key| Some((key.to_string(), hardware.get(key)?.clone())));
    Some(Value::Object(kept.collect()))
}

/// Every observation of `hardware`, a library's file, with the key of what the argument points to.
/// One that does not read is left out: the validator refuses it.
pub fn observations(hardware: &Value) -> impl Iterator<Item = (&str, Observation)> + '_ {
    let keys = hardware[SECTION].as_object().into_iter().flatten();
    keys.flat_map(|(key, record)| {
        let list = record["observations"].as_array().into_iter().flatten();
        list.filter_map(|o| Some((key.as_str(), Deserialize::deserialize(o).ok()?)))
    })
}

/// The observation `tag` of `run` in `hardware`, with its key. The error is for a reader.
pub fn cited<'h>(
    hardware: Option<&'h Value>,
    run: &str,
    tag: &str,
) -> Result<(&'h str, Observation), String> {
    let record = hardware.and_then(|h| h["runs"].get(run));
    let Some(record) = record else {
        let runs = hardware.and_then(|h| h["runs"].as_object());
        let runs: Vec<&str> = runs
            .into_iter()
            .flatten()
            .map(|(id, _)| id.as_str())
            .collect();
        return Err(format!(
            "{run} is no run of this library at this platform and firmware{}",
            match runs.as_slice() {
                [] => ", which has none".to_string(),
                runs => format!(": there are {}", runs.join(", ")),
            }
        ));
    };
    if record["control"]["passed"] != true {
        return Err(format!(
            "the control of run {run} did not pass, so it shows nothing"
        ));
    }
    let of_run = || {
        let all = hardware.into_iter().flat_map(observations);
        all.filter(|(_, o)| o.run == run)
    };
    of_run().find(|(_, o)| o.tag == tag).ok_or_else(|| {
        let tags: BTreeSet<String> = of_run().map(|(_, o)| o.tag).collect();
        let tags: Vec<String> = tags.into_iter().collect();
        format!(
            "run {run} has no observation {tag:?} that holds a number beside what a person did or \
             saw{}",
            match tags.as_slice() {
                [] => ": it has none of this library".to_string(),
                tags => format!(": it has {}", tags.join(", ")),
            }
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn seen(tag: &str, values: &[&str]) -> Observation {
        Observation {
            run: "synth".into(),
            tag: tag.into(),
            group: "lamps".into(),
            offset: 8,
            bytes: 4,
            way: Way::Returned,
            word: "state".into(),
            person: Person::Did(format!("turned the {tag} lamp on")),
            heard: tag.to_uppercase(),
            values: values.iter().map(|v| v.to_string()).collect(),
            log_lines: vec![3],
            left_out: None,
            why_not: None,
        }
    }

    fn said(mut list: Vec<Observation>) -> Vec<Result<u64, String>> {
        judge(&mut list);
        list.iter().map(Observation::number).collect()
    }

    /// A number belongs to what it goes with alone. Each control takes one thing away from a group
    /// that shows its numbers.
    #[test]
    fn a_number_is_shown_where_it_goes_with_one_thing_and_no_other() {
        let pair = vec![seen("red", &["0x0"]), seen("green", &["0x10"])];
        assert_eq!(said(pair.clone()), [Ok(0), Ok(16)]);

        let refused = |list: Vec<Observation>, at: usize, why: &str| {
            let got = said(list).swap_remove(at);
            assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}");
        };
        refused(pair[..1].to_vec(), 0, "no other number to compare it with");
        let beside_none = vec![pair[0].clone(), seen("blue", &[])];
        refused(beside_none.clone(), 0, "no other number to compare it with");
        refused(beside_none, 1, "no line of the run gives a number");
        let twice = vec![pair[0].clone(), pair[1].clone(), seen("blue", &["0x0"])];
        refused(twice.clone(), 0, "0x0 goes with blue too");
        refused(twice.clone(), 2, "0x0 goes with red too");
        assert_eq!(said(twice.clone())[1], Ok(16));
        let several = vec![seen("red", &["0x0", "0x1"]), pair[1].clone()];
        refused(several, 0, "2 different numbers go with it (0x0, 0x1)");

        // What the record leaves out shows nothing and takes nothing from the others.
        let mut left = twice.clone();
        left[2].left_out = Some("the lamp is broken".into());
        assert_eq!(said(left.clone())[0], Ok(0));
        refused(left, 2, "leaves it out: the lamp is broken");
        // Another group of the field and another run of it are compared, and another field is not.
        let mut apart = twice.clone();
        apart[2].group = "again".into();
        refused(apart, 0, "0x0 goes with blue too");
        let mut apart = twice.clone();
        apart[2].run = "another".into();
        refused(apart, 0, "0x0 goes with blue of run another too");
        let mut apart = twice;
        apart[2].offset = 12;
        assert_eq!(said(apart)[0], Ok(0));
    }

    /// One thing has one number, in whatever group or run it is done or seen again, and by the
    /// log's words for it or the record's. The control is the same number again.
    #[test]
    fn one_thing_has_one_number_over_the_field() {
        let pair = [seen("red", &["0x1"]), seen("green", &["0x0"])];
        let again = |values: &[&str], edit: &dyn Fn(&mut Observation)| {
            let mut o = seen("red2", values);
            (o.group, o.heard) = ("again".into(), "RED".into());
            edit(&mut o);
            said([pair.to_vec(), vec![o]].concat())
        };
        let refused = |got: Vec<Result<u64, String>>, first: &str, last: &str| {
            assert!(got[0].as_ref().is_err_and(|e| e == first), "{got:?}");
            assert!(got[2].as_ref().is_err_and(|e| e == last), "{got:?}");
            assert_eq!(got[1], Ok(0));
        };
        assert_eq!(again(&["0x1"], &|_| ()), [Ok(1), Ok(0), Ok(1)]);
        refused(
            again(&["0x4"], &|_| ()),
            "the same thing gave 0x4 in red2",
            "the same thing gave 0x1 in red",
        );
        refused(
            again(&["0x4"], &|o| o.run = "another".into()),
            "the same thing gave 0x4 in red2 of run another",
            "the same thing gave 0x1 in red of run synth",
        );
        // Case makes no other thing, in the log's words or the record's.
        refused(
            again(&["0x4"], &|o| o.heard = "Red".into()),
            "the same thing gave 0x4 in red2",
            "the same thing gave 0x1 in red",
        );
        refused(
            again(&["0x4"], &|o| {
                o.heard = "again".into();
                o.person = Person::Did("Turned the RED lamp on".into());
            }),
            "the same thing gave 0x4 in red2",
            "the same thing gave 0x1 in red",
        );
        // The log has other words for it, and the record the same.
        refused(
            again(&["0x4"], &|o| {
                o.heard = "the red one".into();
                o.person = Person::Did("turned the red lamp on".into());
            }),
            "the same thing gave 0x4 in red2",
            "the same thing gave 0x1 in red",
        );
        // Nothing else is there to compare it with.
        let mut alone = vec![pair[0].clone(), seen("red2", &["0x1"])];
        alone[1].heard = "RED".into();
        assert!(said(alone)[0]
            .as_ref()
            .is_err_and(|e| e.contains("no other number")));
    }

    /// The number is compared at the field's width, with a sign or without. An observation that
    /// is narrower shows none of it, and a wider one where the rest is 0.
    #[test]
    fn a_value_is_compared_at_the_width_of_the_field() {
        let o = seen("red", &["0xffffffff"]);
        let is = |o: &Observation, number, value, bytes| o.holds(number, value, bytes) == Ok(true);
        let not =
            |o: &Observation, number, value, bytes| o.holds(number, value, bytes) == Ok(false);
        assert!(is(&o, 0xffff_ffff, -1, 4) && is(&o, 0xffff_ffff, 0xffff_ffff, 4));
        assert!(not(&o, 0xffff_ffff, 0x1_ffff_ffff, 4) && not(&o, 1, 0x1_0000_0001, 4));
        assert!(not(&o, 1, -0xffff_ffff, 4));
        assert!(is(&o, 2, 2, 1) && is(&o, 0xfe, -2, 1) && not(&o, 2, 0x102, 1));
        let refused = |number, bytes, why: &str| {
            let got = o.holds(number, 2, bytes);
            assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}");
        };
        refused(
            0x102,
            1,
            "4 byte(s) hold 0x102, which does not fit in the field's 1",
        );
        refused(2, 8, "its 4 byte(s) are a part of the field's 8");
        let wide = Observation {
            bytes: 8,
            ..o.clone()
        };
        assert!(is(&wide, u64::MAX, -1, 8) && not(&wide, 0xffff_ffff, -1, 8));
    }

    /// A source names a run and an observation. Each control has one of the two wrong, or a run
    /// that holds nothing.
    #[test]
    fn an_observation_is_found_by_its_run_and_tag() {
        let doc = |passed: bool| {
            json!({"runs": {"synth": {"control": {"passed": passed}}, "other": {"control": {"passed": true}}},
                "values": {"libSynth:n:arg0": {"observations": [seen("red", &["0x0"])]}}})
        };
        let hardware = doc(true);
        let (key, o) = cited(Some(&hardware), "synth", "red").expect("found");
        assert_eq!((key, o.tag.as_str()), ("libSynth:n:arg0", "red"));
        let refused = |h: Option<&Value>, run: &str, tag: &str, why: &str| {
            let got = cited(h, run, tag);
            assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}");
        };
        refused(Some(&hardware), "nobody", "red", "no run of this library");
        refused(None, "synth", "red", "which has none");
        refused(Some(&hardware), "synth", "green", "it has red");
        refused(
            Some(&hardware),
            "other",
            "red",
            "it has none of this library",
        );
        refused(Some(&doc(false)), "synth", "red", "did not pass");
    }
}
