// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Reject a `measured/<platform>/hardware/<lib>.json` that is not what `docs/hardware-schema.md` says: every
//! run with its provenance and control, every number from a run whose control passed, a stepped
//! record's changes recomputed from its dumps. Moved from atlas-measure's `hardware` (decision-8).

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::{is_sdk, padding_faults, Fault};
use crate::conventions::DEFAULT_PLATFORM;
use crate::firmware::base;
use crate::hardware::known::{known, Known};
use crate::hardware::values::{self, Observation, Unread};
use crate::hardware::{
    compare_steps, hex32, holds_user_id, is_console, parse_dump, parse_hex_string, run_platform,
    size_of, sizing, StepBytes, SCHEMA, USER_TOKEN,
};
use atlas_shared::nid;

const TOP: &[&str] = &[
    "schema",
    "library",
    "note",
    "runs",
    "structures",
    "read_floors",
    "void",
    "steps",
    values::SECTION,
];
const VALUE_REC_KEYS: &[&str] = &[
    "from",
    "task",
    "method",
    "assumes",
    "observations",
    "unread",
];
const VOID_KEYS: &[&str] = &["from", "task", "runs"];
/// A stepped record's keys, at each level (ps4-abi ABI-55). Anything else is a claim about what a byte is,
/// which is a person's (`field-named`).
const STEP_REC_KEYS: &[&str] = &[
    "from",
    "task",
    "method",
    "assumes",
    "observations",
    "not_established",
];
const STEP_OBS_KEYS: &[&str] = &[
    "run",
    "tag",
    "log_lines",
    "bytes",
    "reference",
    "controls_passed",
    "without_input",
    "steps",
];
const STEP_KEYS: &[&str] = &[
    "step",
    "kind",
    "text",
    "wait_ms",
    "waited_ms",
    "clock",
    "received_ms",
    "rc",
    "log_lines",
    "dump",
    "changed",
    "not_compared",
];
const CHANGE_KEYS: &[&str] = &["offset", "bytes", "control", "step", "xor", "without_input"];
const VOID_RUN_KEYS: &[&str] = &["run", "tag", "log_lines", "reason"];

fn fault(at: impl Into<String>, code: &'static str, message: impl Into<String>) -> Fault {
    Fault {
        at: at.into(),
        code,
        message: message.into(),
    }
}

/// Every fault in a `ps4-abi-hw/1` document of the reference root, PS4's. Empty means valid.
pub fn validate(doc: &Value) -> Vec<Fault> {
    validate_at(doc, DEFAULT_PLATFORM, crate::conventions::REFERENCE)
}

/// Every fault in the file `path` read as `doc`, held to the root that its path names
/// (`<platform>/hardware/`, `<platform>/firmware/<fw>/hardware/`), PS4's reference root where it
/// names none.
pub fn validate_file(doc: &Value, path: &std::path::Path) -> Vec<Fault> {
    let parts: Vec<&str> = path.iter().filter_map(|p| p.to_str()).collect();
    let stated = |p: &str| atlas_shared::platforms::is_platform(p).then(|| base(p));
    match parts.as_slice() {
        [.., platform, "firmware", firmware, "hardware", _] if stated(platform).is_some() => {
            validate_at(doc, platform, firmware)
        }
        [.., platform, "hardware", _] => match stated(platform).flatten() {
            Some(firmware) => validate_at(doc, platform, firmware),
            None => validate(doc),
        },
        _ => validate(doc),
    }
}

/// Every fault in a `ps4-abi-hw/1` document of the root of `platform`'s `firmware` (ps4-abi decision-29 §6):
/// every run in it is of that platform (absent means PS4, atl-107.120), a run in a platform's base
/// root carries `reference_firmware` and no `firmware_row`, and a run in another root
/// carries that root's `firmware_row` and no `reference_firmware`.
pub fn validate_at(doc: &Value, platform: &str, firmware: &str) -> Vec<Fault> {
    let mut f = Vec::new();
    let Some(map) = doc.as_object() else {
        return vec![fault("", "bad-type", "a hardware file is an object")];
    };
    if !map
        .get("schema")
        .and_then(Value::as_str)
        .is_some_and(|s| crate::schema::accepts(s, SCHEMA))
    {
        return vec![fault(
            "schema",
            "bad-schema-version",
            format!("not {SCHEMA}"),
        )];
    }
    for k in map.keys().filter(|k| !TOP.contains(&k.as_str())) {
        f.push(fault(
            k.as_str(),
            "unknown-key",
            format!("{SCHEMA} has no key {k:?}"),
        ));
    }
    let library = doc["library"].as_str().unwrap_or("");
    let runs = doc["runs"].as_object().cloned().unwrap_or_default();
    for (id, run) in &runs {
        validate_run(id, run, (platform, firmware), &mut f);
    }
    for (key, rec) in doc["structures"].as_object().into_iter().flatten() {
        let at = format!("structures.{key}");
        key_ok(&at, library, key, rec, &mut f);
        validate_structure(&at, rec, &runs, &mut f);
    }
    for (key, rec) in doc["read_floors"].as_object().into_iter().flatten() {
        let at = format!("read_floors.{key}");
        key_ok(&at, library, key, rec, &mut f);
        validate_read_floor(&at, rec, &runs, &mut f);
    }
    for (key, rec) in doc["void"].as_object().into_iter().flatten() {
        let at = format!("void.{key}");
        key_ok(&at, library, key, rec, &mut f);
        validate_void(&at, rec, &mut f);
    }
    for (key, rec) in doc["steps"].as_object().into_iter().flatten() {
        let at = format!("steps.{key}");
        key_ok(&at, library, key, rec, &mut f);
        validate_steps(&at, rec, &runs, &mut f);
    }
    validate_values(doc, library, &runs, &mut f);
    masked(doc, "", &mut f);
    f.extend(padding_faults(doc));
    f
}

/// decision-14: no user id in the file. Every string is its own mask under the cut's text rules,
/// and a dump an observation or a corroboration quotes is hex bytes, a masked id ([`USER_TOKEN`])
/// standing for four of them, and nothing else.
fn masked(v: &Value, at: &str, f: &mut Vec<Fault>) {
    let here = |k: &str| {
        if at.is_empty() {
            k.to_string()
        } else {
            format!("{at}.{k}")
        }
    };
    match v {
        Value::String(s) if holds_user_id(s) => f.push(fault(
            at,
            "unmasked-user-id",
            format!("a user id the cut masks as {USER_TOKEN} (decision-14, docs/klog-cut.md)"),
        )),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                masked(item, &format!("{at}[{i}]"), f);
            }
        }
        Value::Object(map) => {
            for (k, item) in map {
                let corroboration = at
                    .rsplit('.')
                    .next()
                    .is_some_and(|l| l.starts_with("corroboration["));
                let dump = k == "first_fill_dump" || (k == "bytes" && corroboration);
                if let (true, Some(s)) = (dump, item.as_str()) {
                    if parse_dump(s).is_none() {
                        f.push(fault(
                            here(k),
                            "bad-dump",
                            format!(
                                "a dump is hex bytes, with {USER_TOKEN} for four masked bytes of a \
                                 user id"
                            ),
                        ));
                    }
                }
                masked(item, &here(k), f);
            }
        }
        _ => {}
    }
}

/// A run's provenance, its controls, its platform and firmware against the root's, and its optional
/// values well formed.
fn validate_run(id: &str, run: &Value, (platform, firmware): (&str, &str), f: &mut Vec<Fault>) {
    for key in ["log", "log_sha256", "firmware", "harness", "custody"] {
        if run.get(key).is_none_or(Value::is_null) {
            f.push(fault(
                format!("runs.{id}.{key}"),
                "missing-provenance",
                "a run without its provenance is a number without a source",
            ));
        }
    }
    // A run states the control of each method it measures by: the two-fills control, or the
    // guard control of a run that only searches for floors (ps4-abi ABI-102). Neither is a run of nothing.
    let guarded = run.get("guard").is_some();
    // A stepped target's control steps are its control (ps4-abi ABI-55), each with its verdict.
    let stepped = run["stepped"]
        .as_object()
        .is_some_and(|s| !s.is_empty() && s.values().all(|v| v["passed"].as_bool().is_some()));
    if run["control"]["passed"].as_bool().is_none() && !guarded && !stepped {
        f.push(fault(
            format!("runs.{id}.control"),
            "missing-control",
            "every run states whether its control passed",
        ));
    }
    if guarded && run["guard"]["passed"].as_bool().is_none() {
        f.push(fault(
            format!("runs.{id}.guard"),
            "missing-control",
            "a guard control states whether it passed",
        ));
    }
    // ps4-abi ABI-90: every run of the reference root is of the reference firmware, and what the stamp
    // read is marked a reading. ps4-abi decision-29 §6: another root's runs are of its row.
    if base(platform) == Some(firmware) {
        if run["reference_firmware"] != firmware || run.get("firmware_row").is_some() {
            f.push(fault(
                format!("runs.{id}.reference_firmware"),
                "off-reference-firmware",
                format!(
                    "every run in {}'s reference root is of its reference firmware {firmware}, and \
                     carries no other row (decision-29 §6)",
                    platform.to_uppercase()
                ),
            ));
        }
    } else if run["firmware_row"] != firmware || run.get("reference_firmware").is_some() {
        f.push(fault(
            format!("runs.{id}.firmware_row"),
            "off-root-firmware",
            format!("every run in the root of firmware {firmware} is of that row"),
        ));
    }
    // ps4-abi decision-29 §6: absent means PS4, and a present one is well formed.
    let said = run.get("platform");
    if said.is_some_and(|v| !v.as_str().is_some_and(atlas_shared::platforms::is_platform)) {
        f.push(fault(
            format!("runs.{id}.platform"),
            "bad-value",
            format!(
                "a platform is one of {} (absent: {})",
                atlas_shared::platforms::PLATFORMS.join(", "),
                DEFAULT_PLATFORM
            ),
        ));
    } else if run_platform(run) != platform {
        f.push(fault(
            format!("runs.{id}.platform"),
            "run-of-another-platform",
            format!(
                "a run of {} in {}'s root: a run of one platform backs nothing of the other",
                run_platform(run).to_uppercase(),
                platform.to_uppercase()
            ),
        ));
    }
    if run
        .get("firmware_row")
        .is_some_and(|v| !v.as_str().is_some_and(crate::conventions::is_firmware))
    {
        f.push(fault(
            format!("runs.{id}.firmware_row"),
            "bad-format",
            "a firmware row is named as measured/ names a firmware, e.g. \"9.00\" (absent: the \
             reference row)",
        ));
    }
    if run
        .get("sdk")
        .is_some_and(|v| !v.as_str().is_some_and(is_sdk))
    {
        f.push(fault(
            format!("runs.{id}.sdk"),
            "bad-format",
            "an SDK value is 0x and eight lower-case hex digits",
        ));
    }
    if run
        .get("console")
        .is_some_and(|v| !v.as_str().is_some_and(is_console))
    {
        f.push(fault(
            format!("runs.{id}.console"),
            "bad-format",
            "a console model as a person names it, e.g. \"ps4-pro\"",
        ));
    }
    let stamp = &run["stamp"];
    if stamp.get("sw_version").is_some() && !stamp["read_as"]["is"].is_string() {
        f.push(fault(
            format!("runs.{id}.stamp.read_as"),
            "reading-unmarked",
            "the SwVersion layout the stamp was read with is a reading, and says so",
        ));
    }
}

/// Whether the run `r` names is listed and its control passed.
fn passed(runs: &Map<String, Value>, r: &Value) -> bool {
    r.as_str()
        .and_then(|id| runs.get(id))
        .is_some_and(|run| run["control"]["passed"] == true)
}

/// Whether the run `r` names is listed and the control its floors are gated by passed: its guard
/// control where it states one (ps4-abi ABI-102), else its control.
fn floor_passed(runs: &Map<String, Value>, r: &Value) -> bool {
    r.as_str()
        .and_then(|id| runs.get(id))
        .is_some_and(|run| match run.get("guard") {
            Some(g) => g["passed"] == true,
            None => run["control"]["passed"] == true,
        })
}

/// A record's `from`, and its key `<library>:<nid>:arg<N>` of what `from` names.
fn key_ok(at: &str, library: &str, key: &str, rec: &Value, f: &mut Vec<Fault>) {
    let from = &rec["from"];
    let (Some(function), Some(id), Some(arg)) = (
        from["function"].as_str(),
        from["function_nid"].as_str(),
        from["arg"].as_u64(),
    ) else {
        f.push(fault(
            at,
            "bad-from",
            "from is {function, function_nid, arg, exported}",
        ));
        return;
    };
    if nid(function) != id {
        f.push(fault(
            at,
            "name-does-not-hash",
            format!("{function} does not hash to {id}"),
        ));
    }
    if key != format!("{library}:{id}:arg{arg}") {
        f.push(fault(
            at,
            "bad-key",
            "the key is <library>:<nid>:arg<N> of what `from` names",
        ));
    }
}

/// A structure's observations, its size and holes against them, its corroboration and its inputs.
fn validate_structure(at: &str, rec: &Value, runs: &Map<String, Value>, f: &mut Vec<Fault>) {
    let obs = rec["observations"].as_array().cloned().unwrap_or_default();
    if obs.is_empty() {
        f.push(fault(
            at,
            "no-observations",
            "a structure record is its observations",
        ));
    }
    for (i, o) in obs.iter().enumerate() {
        if !passed(runs, &o["run"]) {
            f.push(fault(
                format!("{at}.observations[{i}]"),
                "from-a-failed-control",
                "an observation from a run whose control failed, or from no listed run: that \
                 run yields nothing",
            ));
        }
    }
    if let Some(size) = rec.get("size") {
        for k in ["bytes", "method", "assumes", "task", "runs"] {
            if size.get(k).is_none_or(Value::is_null) {
                f.push(fault(
                    format!("{at}.size.{k}"),
                    "missing-fact",
                    "a size says how, under what assumption, and from which task and runs",
                ));
            }
        }
        let bytes = size["bytes"].as_u64();
        for (i, o) in obs.iter().enumerate() {
            if sizing(o).map(|s| s.end) != bytes {
                f.push(fault(
                    format!("{at}.observations[{i}]"),
                    "size-disagrees-with-observation",
                    format!("the size is {bytes:?} and this observation is not a clean write of exactly that"),
                ));
            }
        }
        let input = size_of(&obs).and_then(|(_, input)| input);
        if size.get("input").cloned() != input.map(|i| json!(i)) {
            f.push(fault(
                format!("{at}.size.input"),
                "input-disagrees-with-observation",
                "the bytes the caller sets before what the call writes, and what the call did to \
                 them, are what the observations and their dumps show",
            ));
        }
        for (i, h) in rec["holes"].as_array().into_iter().flatten().enumerate() {
            let end = h["offset"]
                .as_u64()
                .zip(h["bytes"].as_u64())
                .map(|(o, n)| o + n);
            if end.is_none() || end > bytes {
                f.push(fault(
                    format!("{at}.holes[{i}]"),
                    "hole-outside-extent",
                    "a hole lies inside the written extent",
                ));
            }
        }
    } else if rec.get("holes").is_some() || rec.get("written").is_some() {
        f.push(fault(
            at,
            "holes-without-size",
            "holes and written ranges need an established extent",
        ));
    }
    for (i, c) in rec["corroboration"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        if c["source"].as_object().is_none_or(Map::is_empty)
            || c["matches"].as_str().is_none_or(str::is_empty)
        {
            f.push(fault(
                format!("{at}.corroboration[{i}]"),
                "unsourced-corroboration",
                "a corroborating value says what it matches and where that comes from",
            ));
        }
    }
    if rec.get("corroboration").is_none() && rec["not_established"]["corroboration"].is_null() {
        f.push(fault(
            at,
            "corroboration-unaccounted",
            "no corroboration, and no statement that there is none",
        ));
    }
    known_ok(at, rec, &obs, f);
    // An input is bytes the harness sets and the call did not write: one that overlaps what an
    // observation saw written contradicts itself.
    for (i, input) in rec["inputs"].as_array().into_iter().flatten().enumerate() {
        let (Some(o), Some(n), Some(_)) = (
            input["offset"].as_u64(),
            input["bytes"].as_u64(),
            input["why"].as_str(),
        ) else {
            f.push(fault(
                format!("{at}.inputs[{i}]"),
                "bad-input",
                "an input is {offset, bytes, why}",
            ));
            continue;
        };
        for ob in &obs {
            let (Some(first), Some(end)) = (
                ob["written"]["first"].as_u64(),
                ob["written"]["end"].as_u64(),
            ) else {
                continue;
            };
            if o < end && first < o + n {
                f.push(fault(
                    format!("{at}.inputs[{i}]"),
                    "input-written",
                    "an input the call is said not to write lies inside what it wrote",
                ));
            }
        }
    }
}

/// What was known of a structure's bytes without its dumps, computed again from the values and the
/// dumps: where each begins a field, or why not, and the widths that fit.
fn known_ok(at: &str, rec: &Value, obs: &[Value], f: &mut Vec<Fault>) {
    let Some(given) = rec.get("known") else {
        return;
    };
    let at = format!("{at}.known");
    let list: Vec<Known> = match Deserialize::deserialize(given) {
        Ok(list) => list,
        Err(e) => {
            f.push(fault(
                at,
                "bad-known",
                format!("not a list of known values: {e}"),
            ));
            return;
        }
    };
    let of = |k: &Known| {
        k.values
            .iter()
            .cloned()
            .map(|v| (k.offset, v))
            .collect::<Vec<_>>()
    };
    match known(obs, list.iter().flat_map(of).collect()) {
        Err(e) => f.push(fault(at, "known-not-in-the-dump", e)),
        Ok(again) if json!(again) != *given => f.push(fault(
            at,
            "known-disagrees-with-observation",
            "where a known value begins a field, or why it shows none, and the widths that fit are \
             what the values and the dumps give",
        )),
        Ok(_) => {}
    }
}

/// The numbers a run shows beside a person's part (atl-107.119): each observation of a run whose
/// control passed, under a tag of its own, and why it shows none computed again from its field.
fn validate_values(doc: &Value, library: &str, runs: &Map<String, Value>, f: &mut Vec<Fault>) {
    let mut tags: BTreeSet<(String, String)> = BTreeSet::new();
    for (key, rec) in doc[values::SECTION].as_object().into_iter().flatten() {
        let at = format!("{}.{key}", values::SECTION);
        key_ok(&at, library, key, rec, f);
        for k in rec.as_object().into_iter().flatten().map(|(k, _)| k) {
            if !VALUE_REC_KEYS.contains(&k.as_str()) {
                f.push(fault(
                    format!("{at}.{k}"),
                    "unknown-key",
                    format!("a record of values has no key {k:?}"),
                ));
            }
        }
        let list = rec["observations"].as_array().cloned().unwrap_or_default();
        if list.is_empty() {
            f.push(fault(
                &at,
                "no-observations",
                "a record of values is its observations",
            ));
        }
        unread_ok(&at, rec, runs, f);
        let mut all: Vec<(String, Observation)> = Vec::new();
        for (i, o) in list.iter().enumerate() {
            let here = format!("{at}.observations[{i}]");
            // Read and written again, so that a key nobody reads is no part of it either.
            let read = Observation::deserialize(o).ok().filter(|r| json!(r) == *o);
            let Some(read) = read.filter(well_formed) else {
                f.push(fault(
                    here,
                    "bad-value-observation",
                    "an observation is {run, tag, group, offset, bytes, way, word, person: {did} \
                     or {saw}, heard, values, log_lines}, with left_out or why_not where it shows \
                     no number",
                ));
                continue;
            };
            if !passed(runs, &o["run"]) {
                f.push(fault(
                    &here,
                    "from-a-failed-control",
                    "an observation from a run whose control failed, or from no listed run: that \
                     run yields nothing",
                ));
            }
            if !tags.insert((read.run.clone(), read.tag.clone())) {
                f.push(fault(
                    &here,
                    "tag-twice",
                    format!("{} of {} names two observations", read.tag, read.run),
                ));
            }
            all.push((here, read));
        }
        let (at, given): (Vec<String>, Vec<Observation>) = all.into_iter().unzip();
        let mut again = given.clone();
        values::judge(&mut again);
        for ((at, given), again) in at.iter().zip(&given).zip(&again) {
            if given != again {
                f.push(fault(
                    at,
                    "value-disagrees-with-observations",
                    "whether a number goes with this alone is what the other observations of its \
                     field show",
                ));
            }
        }
    }
}

/// The lines a record of values says were not compared: each of a run whose control passed, with
/// where they are and why.
fn unread_ok(at: &str, rec: &Value, runs: &Map<String, Value>, f: &mut Vec<Fault>) {
    let Some(list) = rec.get("unread") else {
        return;
    };
    let one = |u: &Value| {
        let read = Unread::deserialize(u).ok().filter(|r| json!(r) == *u);
        read.is_some_and(|r| {
            let words = [&r.run, &r.group, &r.why];
            words.iter().all(|w| !w.trim().is_empty())
                && !r.log_lines.is_empty()
                && r.values.iter().all(|v| written(v).is_some())
                && passed(runs, &u["run"])
        })
    };
    if !list
        .as_array()
        .is_some_and(|l| !l.is_empty() && l.iter().all(one))
    {
        f.push(fault(
            format!("{at}.unread"),
            "bad-unread",
            "what is not read is a list of {run, group, offset, log_lines, values, why}, each of a \
             run whose control passed",
        ));
    }
}

/// A number as an observation writes it: `0x` and hex digits, no more than it needs.
fn written(v: &str) -> Option<u64> {
    let number = v.strip_prefix("0x")?;
    let number = u64::from_str_radix(number, 16).ok()?;
    (format!("{number:#x}") == v).then_some(number)
}

/// What the shape of an [`Observation`] does not say: a field of an integer's width, numbers that
/// fit in it, and words for the person's part.
fn well_formed(o: &Observation) -> bool {
    let fits = |v: &String| written(v).is_some_and(|n| o.bytes == 8 || n >> (o.bytes * 8) == 0);
    let words = [&o.run, &o.tag, &o.group, &o.word, &o.heard];
    [1, 2, 4, 8].contains(&o.bytes)
        && o.values.iter().all(fits)
        && o.values.iter().collect::<BTreeSet<_>>().len() == o.values.len()
        && words.iter().all(|w| !w.trim().is_empty())
        && !o.person.words().trim().is_empty()
        && !o.log_lines.is_empty()
}

/// A read floor's observations, and the floor against them.
fn validate_read_floor(at: &str, rec: &Value, runs: &Map<String, Value>, f: &mut Vec<Fault>) {
    let obs = rec["observations"].as_array().cloned().unwrap_or_default();
    for (i, o) in obs.iter().enumerate() {
        if !floor_passed(runs, &o["run"]) {
            f.push(fault(
                format!("{at}.observations[{i}]"),
                "from-a-failed-control",
                "that run yields nothing: its guard control, or its control where it states \
                 no guard, failed",
            ));
        }
    }
    if let Some(fl) = rec.get("floor") {
        let max = obs
            .iter()
            .flat_map(|o| o["fills"].as_array().cloned().unwrap_or_default())
            .filter_map(|x| x["floor"].as_u64())
            .max();
        if fl["bytes"].as_u64() != max || max.is_none() {
            f.push(fault(
                format!("{at}.floor"),
                "floor-disagrees-with-observation",
                "the floor is the largest any fill found",
            ));
        }
        if rec.get("size").is_some() {
            f.push(fault(
                at,
                "floor-called-size",
                "a read floor is never a size",
            ));
        }
    }
}

/// A void result: its reason and where it is in the log, never a number.
fn validate_void(at: &str, rec: &Value, f: &mut Vec<Fault>) {
    for k in rec.as_object().into_iter().flatten().map(|(k, _)| k) {
        if !VOID_KEYS.contains(&k.as_str()) {
            f.push(fault(
                format!("{at}.{k}"),
                "void-carries-a-number",
                "a void result carries its reason and where it is in the log, never a number \
                 drawn from it",
            ));
        }
    }
    for (i, r) in rec["runs"].as_array().into_iter().flatten().enumerate() {
        for k in r.as_object().into_iter().flatten().map(|(k, _)| k) {
            if !VOID_RUN_KEYS.contains(&k.as_str()) {
                f.push(fault(
                    format!("{at}.runs[{i}].{k}"),
                    "void-carries-a-number",
                    "a void result carries no number",
                ));
            }
        }
        if r["reason"].as_str().is_none_or(str::is_empty) {
            f.push(fault(
                format!("{at}.runs[{i}]"),
                "void-without-reason",
                "void says why",
            ));
        }
    }
}

/// A stepped record (ps4-abi ABI-55): its keys, and its changes recomputed from its dumps. ⚠ It holds offsets,
/// bytes and steps, never what a byte is: any other key is refused as a field named.
fn validate_steps(at: &str, rec: &Value, runs: &Map<String, Value>, f: &mut Vec<Fault>) {
    let keys = |v: &Value, allowed: &[&str], here: &str, f: &mut Vec<Fault>| {
        for k in v.as_object().into_iter().flatten().map(|(k, _)| k) {
            if !allowed.contains(&k.as_str()) {
                f.push(fault(
                    format!("{here}.{k}"),
                    "field-named",
                    "a stepped record holds offsets, bytes and steps; what a byte is, and its \
                     name, are a person's, in names/",
                ));
            }
        }
    };
    keys(rec, STEP_REC_KEYS, at, f);
    let obs = rec["observations"].as_array().cloned().unwrap_or_default();
    if obs.is_empty() {
        f.push(fault(
            at,
            "no-observations",
            "a stepped record is its observations",
        ));
    }
    for (i, o) in obs.iter().enumerate() {
        let here = format!("{at}.observations[{i}]");
        keys(o, STEP_OBS_KEYS, &here, f);
        let run = o["run"].as_str().and_then(|r| runs.get(r));
        let tag = o["tag"].as_str().unwrap_or("");
        if run.is_none_or(|r| r["stepped"][tag]["passed"].as_bool().is_none()) {
            f.push(fault(
                &here,
                "from-a-failed-control",
                "an observation from no listed run, or from one that states no verdict for this \
                 tag's control steps",
            ));
        }
        let steps = o["steps"].as_array().cloned().unwrap_or_default();
        let mut bytes = Vec::new();
        for (j, s) in steps.iter().enumerate() {
            let there = format!("{here}.steps[{j}]");
            keys(s, STEP_KEYS, &there, f);
            for (k, c) in s["changed"].as_array().into_iter().flatten().enumerate() {
                keys(c, CHANGE_KEYS, &format!("{there}.changed[{k}]"), f);
            }
            // The wait is the payload's clock's, or none: never the host's batched receive time.
            let from_clock = match (s["clock"]["start"].as_u64(), s["clock"]["end"].as_u64()) {
                (Some(a), Some(b)) if b >= a => json!((b - a) / 1000),
                _ => Value::Null,
            };
            if s.get("waited_ms").is_some_and(|w| *w != from_clock) {
                f.push(fault(
                    format!("{there}.waited_ms"),
                    "wait-without-clock",
                    "a step's waited_ms is its clock's span in thousands, or null without a clock",
                ));
            }
            let dump = s["dump"].as_str().and_then(parse_hex_string);
            let rc = s["rc"]
                .as_str()
                .and_then(|r| r.strip_prefix("0x"))
                .and_then(hex32);
            match (dump, rc) {
                (Some(dump), Some(rc)) if Some(dump.len() as u64) == o["bytes"].as_u64() => bytes
                    .push(StepBytes {
                        control: s["kind"] == "control",
                        rc,
                        dump,
                    }),
                _ => f.push(fault(
                    &there,
                    "bad-step",
                    "a step is its rc, 0x and eight hex digits, and a dump of the observation's \
                     bytes",
                )),
            }
        }
        if bytes.len() != steps.len() || steps.first().is_none_or(|s| s["kind"] != "control") {
            if !steps.is_empty() && steps[0]["kind"] != "control" {
                f.push(fault(
                    &here,
                    "bad-step",
                    "the first step is a control, which every step is compared with",
                ));
            }
            continue;
        }
        let (without, changed) = compare_steps(&bytes);
        let agrees = o["without_input"] == json!(without)
            && steps
                .iter()
                .zip(&changed)
                .all(|(s, c)| s["changed"] == c.as_ref().map_or(Value::Null, |c| json!(c)));
        if !agrees {
            f.push(fault(
                &here,
                "changes-disagree-with-dumps",
                "the bytes a step changed, and those that changed with nothing done, are what its \
                 dump and the reference's show",
            ));
        }
    }
}
