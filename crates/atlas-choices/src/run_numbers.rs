// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A constant's number by a console's run (atl-107.119): a model cites the observation that shows
//! the number beside what a person did or saw ([`atlas_format::hardware::values`]). The number is
//! held to the observation, and the observation to the set: it is of a field the set is the type of.
//! What the number means is the person's at the console, which nothing here can hold. What the run's
//! record leaves out of the field is no fault, and every text that names the source says it.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use atlas_format::hardware::values::{self, cited, Observation, Person, Uncounted, Way};

use crate::constant_sets::{self as sets, value_words, Found, Integer};
use crate::names::{bound_keys, describe_published_source, describe_source, MODEL_RUN};

/// The code of a number that the run it cites does not show.
pub const SHOWS_NO_NUMBER: &str = "run-shows-no-number";

fn items<'v>(v: &'v Value, key: &str) -> impl Iterator<Item = &'v Value> {
    v[key].as_array().into_iter().flatten()
}

/// Each value of a set of `names` whose source cites an observation of `hardware`, the runs of its
/// library, that does not show its number there.
pub fn faults(names: &Map<String, Value>, hardware: Option<&Value>) -> Vec<Found> {
    let mut out = Vec::new();
    let sets = names.get("constants").and_then(Value::as_array);
    for (i, set) in sets.into_iter().flatten().enumerate() {
        let name = set["set"].as_str().unwrap_or("");
        for (j, value) in items(set, "values").enumerate() {
            for source in items(value, "sources").filter(|s| s["kind"] == MODEL_RUN) {
                let (Some(run), Some(tag), Some(number)) = (
                    source["run"].as_str(),
                    source["tag"].as_str(),
                    value["value"].as_i64(),
                ) else {
                    continue; // `constant_sets::check` says what is missing.
                };
                if let Err(why) = shown(names, hardware, name, number, (run, tag)) {
                    let at = format!("constants[{i}].values[{j}].sources");
                    out.push((at, SHOWS_NO_NUMBER, why));
                }
            }
        }
    }
    out
}

/// Whether the observation `tag` of `run` shows that a value of `set` is `value`.
fn shown(
    names: &Map<String, Value>,
    hardware: Option<&Value>,
    set: &str,
    value: i64,
    (run, tag): (&str, &str),
) -> Result<(), String> {
    let (key, seen) = cited(hardware, run, tag)?;
    let here = format!("{tag} of run {run}");
    let number = seen
        .number()
        .map_err(|why| format!("{here} shows no number: {why}"))?;
    let fields = fields(names, key, &seen, set);
    if fields.is_empty() {
        let way = match seen.way {
            Way::Returned => "returned",
            Way::Given => "was given",
        };
        return Err(format!(
            "{here} shows a number that the call {way} at +{:#x} of {key}, and no field there has \
             {set} as its type: a number of another place proves no value of the set",
            seen.offset
        ));
    }
    for bytes in fields {
        let bytes = bytes.ok_or_else(|| {
            format!(
                "{here} shows a number of {} byte(s), and how wide the field of {set} is, is not \
                 known here",
                seen.bytes
            )
        })?;
        let holds = seen.holds(number, value, bytes);
        if !holds.map_err(|why| format!("{here} shows no number of this field: {why}"))? {
            return Err(format!(
                "{here} shows {number:#x}, and the value is {}",
                value_words(value)
            ));
        }
    }
    Ok(())
}

/// The observation a source cites for a number, with what the runs do not count of its field.
fn citation(source: &Value, hardware: Option<&Value>) -> Option<(Observation, Vec<Uncounted>)> {
    if source["kind"] != MODEL_RUN || !items(source, "for").any(|part| part == "value") {
        return None;
    }
    let hardware = hardware?;
    let (run, tag) = (source["run"].as_str()?, source["tag"].as_str()?);
    let (key, seen) = cited(Some(hardware), run, tag).ok()?;
    let left = values::uncounted(hardware, key, &seen);
    Some((seen, left))
}

/// [`describe_source`], and for a number by a run what the person did or saw, in the record's words
/// and the log's, and what the record does not count of that field: who accepts the number has to
/// know what speaks against it (atl-107.119). Lines that are not read and gave other numbers are
/// counted here, and [`left_out`] names each.
pub fn describe(source: &Value, hardware: Option<&Value>) -> String {
    let mut said = describe_source(source);
    let Some((seen, left)) = citation(source, hardware) else {
        return said;
    };
    let part = match &seen.person {
        Person::Did(words) => format!("the person {words}"),
        Person::Saw(words) => format!("the person saw: {words}"),
    };
    said += &format!("; {part} ({:?} in the log)", seen.heard);
    let named = |o: &&Uncounted| matches!(o, Uncounted::LeftOut(_)) || may_be(o, &seen);
    for o in left.iter().filter(named) {
        let same = match o.same_number(&seen) {
            true => ", the same number",
            false => "",
        };
        said += &format!("; {}{same}: {}", o.words(), o.why());
    }
    let other: Vec<&Uncounted> = left.iter().filter(|o| !named(o)).collect();
    if !other.is_empty() {
        let values: BTreeSet<&str> = other
            .iter()
            .flat_map(|o| o.values())
            .map(String::as_str)
            .collect();
        let values: Vec<&str> = values.into_iter().collect();
        said += &format!(
            "; {} that the record does not compare gave {}",
            count(lines_of(other.into_iter())),
            values.join(", ")
        );
    }
    said
}

/// [`describe_published_source`], with what the runs gave of the same number and do not count. No
/// words of a log are published, and what is no matter of this number is not said at it.
pub fn describe_published(source: &Value, hardware: Option<&Value>) -> String {
    let mut said = describe_published_source(source);
    let Some((seen, left)) = citation(source, hardware) else {
        return said;
    };
    let here: Vec<&Uncounted> = left.iter().filter(|o| may_be(o, &seen)).collect();
    let runs: BTreeSet<&str> = here.iter().map(|o| o.run()).collect();
    for run in runs {
        let who = match run == seen.run {
            true => "the run".to_string(),
            false => format!("run {run}"),
        };
        let of_run = || here.iter().copied().filter(|o| o.run() == run);
        let tags: Vec<&str> = of_run()
            .filter_map(|o| match o {
                Uncounted::LeftOut(o) => Some(o.tag.as_str()),
                Uncounted::Unread(_) => None,
            })
            .collect();
        let unread = |same: bool| {
            let unread = of_run().filter(|o| matches!(o, Uncounted::Unread(_)));
            lines_of(unread.filter(|o| o.same_number(&seen) == same))
        };
        let mut also = Vec::new();
        if !tags.is_empty() {
            also.push(format!("for {}", tags.join(" and ")));
        }
        if unread(true) > 0 {
            also.push(format!("in {}", count(unread(true))));
        }
        let mut text = String::new();
        if !also.is_empty() {
            text += &format!(
                "; {who} also gave {} {}, which its record does not count",
                values::given(&seen.values),
                also.join(" and ")
            );
        }
        if unread(false) > 0 {
            text += &format!(
                "; {who} names the field in {} without a number that can be read, which its \
                 record does not count",
                count(unread(false))
            );
        }
        said += &text.replace("*/", "* /");
    }
    said
}

/// Whether what is not counted may speak of the number that `seen` shows: it gave the same one, or
/// lines that are not read have the field's word and no number that is known.
fn may_be(o: &Uncounted, seen: &Observation) -> bool {
    o.same_number(seen) || (matches!(o, Uncounted::Unread(_)) && o.values().is_empty())
}

/// How many lines of the logs `unread` are: two groups of one field name the same line.
fn lines_of<'u>(unread: impl Iterator<Item = &'u Uncounted>) -> usize {
    let lines = unread.flat_map(|o| {
        let lines = match o {
            Uncounted::LeftOut(o) => &o.log_lines,
            Uncounted::Unread(u) => &u.log_lines,
        };
        lines.iter().map(|n| (o.run(), *n))
    });
    lines.collect::<BTreeSet<_>>().len()
}

fn count(lines: usize) -> String {
    match lines {
        1 => "1 line".into(),
        n => format!("{n} lines"),
    }
}

/// What the runs do not count of the fields that the numbers of `names`' sets are of, whether the
/// record leaves it out or does not read it: the set and a line for each, with the values that have
/// the same number.
pub fn left_out(names: &Map<String, Value>, hardware: Option<&Value>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let sets = names.get("constants").and_then(Value::as_array);
    for set in sets.into_iter().flatten() {
        let name = set["set"].as_str().unwrap_or("");
        let mut found: Vec<(Uncounted, Vec<&str>)> = Vec::new();
        for value in items(set, "values") {
            for source in items(value, "sources") {
                let Some((seen, left)) = citation(source, hardware) else {
                    continue;
                };
                for o in left {
                    let same = o.same_number(&seen);
                    let at = found.iter().position(|(p, _)| *p == o).unwrap_or_else(|| {
                        found.push((o, Vec::new()));
                        found.len() - 1
                    });
                    let named = value["name"].as_str().filter(|_| same);
                    found[at].1.extend(named);
                }
            }
        }
        for (o, same) in found {
            let same = match same.as_slice() {
                [] => String::new(),
                names => format!(", the number of {}", names.join(", ")),
            };
            let line = format!("{name}: {}{same}: {}", o.words(), o.why());
            out.push((name.to_string(), line));
        }
    }
    out
}

/// The bytes of each field that `seen` is of and that has `set` as its type or its binding: of a
/// structure laid over the argument `key`, or of the structure the function's parameter points to.
/// `None` for a field whose type has no width known here.
fn fields(
    names: &Map<String, Value>,
    key: &str,
    seen: &Observation,
    set: &str,
) -> Vec<Option<u64>> {
    let bindings = sets::with_own_types(names);
    let list = |section: &str| {
        let list = names.get(section).and_then(Value::as_array);
        list.into_iter().flatten()
    };
    let mut parts = key.split(':').skip(1);
    let (nid, arg) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let arg = arg
        .strip_prefix("arg")
        .and_then(|a| a.parse::<usize>().ok());
    let pointed = list("functions")
        .filter(|f| {
            f["function"]
                .as_str()
                .is_some_and(|f| atlas_shared::nid(f) == nid)
        })
        .filter_map(|f| {
            f["params"].get(arg?)?["type"]
                .as_str()?
                .trim_end()
                .strip_suffix('*')
        })
        .filter_map(sets::bare_type)
        .collect::<Vec<_>>();
    let base = list("constants").find(|s| s["set"] == set);
    let base = base.and_then(|s| s["base"].as_str());
    let bytes = |ty: &str| {
        let ty = match sets::bare_type(ty).is_some_and(|t| t == set) {
            true => base?,
            false => ty,
        };
        Integer::of(ty).map(|i| u64::from(i.bits / 8))
    };
    let mut out = Vec::new();
    for s in list("structures") {
        let name = s["structure"].as_str().unwrap_or("");
        if !bound_keys(s).contains(&key) && !pointed.iter().any(|p| p == name) {
            continue;
        }
        for f in items(s, "fields").filter(|f| f["offset"].as_u64() == Some(seen.offset)) {
            let ty = f["type"].as_str();
            let bound = sets::bound_to_field(&bindings, name, seen.offset, ty);
            if bound.is_some_and(|b| b.set == set) {
                out.push(ty.and_then(bytes));
            }
        }
    }
    out
}
