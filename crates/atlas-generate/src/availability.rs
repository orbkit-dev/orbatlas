// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `include/orbis/availability.json` (ps4-abi ABI-118, decision-29 §4): per export, the lowest measured
//! firmware that has it, the lowest from which every root agrees with what the header declares, and
//! the SDK gates on its run with whether their arms differ. Generated with the headers from the
//! platform's roots; docs/availability-schema.md is the specification, the minimum rule included.
//! ⚠ This repository emits the data; a program's minimum is orbsdk's to compute.

use std::collections::BTreeMap;
use std::path::Path;

use atlas_external::known::List;
use atlas_format::measured::{read, Gate, Gates, Image};
use serde_json::{json, Map, Value};

use crate::roots::{self, Root};

pub const SCHEMA: &str = "orbatlas-availability/1";

/// Where the file lies beside a platform's headers.
pub const FILE: &str = "availability.json";

use atlas_format::schema::ARM_FACTS;

/// One gate of a record's `sdk_gates`, as the file writes it: its threshold, where, and whether the
/// arms on either side of the threshold differ in any of [`ARM_FACTS`], with what differs.
pub fn gate(sdk_gates: &Gates, g: &Gate) -> Value {
    let threshold = Some(Some(g.threshold.clone()));
    let below = sdk_gates.arms.iter().find(|a| a.sdk.below == threshold);
    let above = sdk_gates.arms.iter().find(|a| a.sdk.from == threshold);
    let mut what = Vec::new();
    if let (Some(b), Some(a)) = (below, above) {
        // Each arm's facts compared by the one rule for a difference, and worded as the file
        // writes them.
        for key in ARM_FACTS {
            if atlas_format::schema::arm_differs(b, a, key) {
                let (bj, aj) = (json!(b), json!(a));
                what.push(Value::from(format!(
                    "{key} {} below {}, {} from it",
                    bj[*key], g.threshold, aj[*key]
                )));
            }
        }
    }
    let mut out = Map::new();
    out.insert("threshold".into(), Value::from(g.threshold.as_str()));
    out.insert("at".into(), Value::from(g.at.as_str()));
    out.insert("in".into(), Value::from(g.within.as_str()));
    out.insert("arms_differ".into(), Value::Bool(!what.is_empty()));
    if !what.is_empty() {
        out.insert("what".into(), Value::Array(what));
    }
    Value::Object(out)
}

/// One export's availability over `docs`, each root and its measurement of the library where it has
/// one, oldest first, the last the declared (newest) root, which has `nid`.
fn export(
    nid: &str,
    library: &str,
    docs: &[(&Root, Option<&Value>)],
    rows: &[atlas_format::firmware::Row],
    platform: &str,
    known: &BTreeMap<String, atlas_external::known::Known>,
) -> Value {
    let record_in = |doc: Option<&Value>| -> Option<Value> {
        doc.and_then(|d| d["functions"].get(nid))
            .filter(|r| r.is_object())
            .cloned()
    };
    let Some(((newest, _), older)) = docs.split_last() else {
        return Value::Null;
    };
    let declared = record_in(docs.last().and_then(|(_, d)| *d)).unwrap_or(Value::Null);
    let here = atlas_format::facts::facts(&declared);
    let exists = docs
        .iter()
        .find(|(_, d)| record_in(*d).is_some())
        .map_or(*newest, |(r, _)| *r);
    let absent: Vec<&str> = older
        .iter()
        .filter(|(_, d)| record_in(*d).is_none())
        .map(|(r, _)| r.firmware.as_str())
        .collect();
    let mut differs = Vec::new();
    let mut agrees = BTreeMap::new();
    for (root, doc) in older {
        if let Some(old) = record_in(*doc) {
            let whats = atlas_format::facts::differences(&here, &atlas_format::facts::facts(&old));
            agrees.insert(root.firmware.clone(), whats.is_empty());
            for what in whats {
                differs.push(json!({"firmware": root.firmware, "what": what}));
            }
        }
    }
    // Down from the newest, as long as every root has the export and agrees.
    let mut as_declared = newest.firmware.clone();
    for (root, _) in older.iter().rev() {
        if agrees.get(&root.firmware) != Some(&true) {
            break;
        }
        as_declared = root.firmware.clone();
    }
    let sdk_since = rows
        .iter()
        .find(|r| r.platform == platform && r.firmware == exists.firmware)
        .and_then(|r| r.sdk)
        .map_or(Value::Null, |v| {
            Value::from(atlas_format::conventions::hex32(v))
        });
    let sdk_gates = read::<Gates>(&declared["sdk_gates"]);
    let gates: Vec<Value> = sdk_gates
        .iter()
        .flat_map(|s| s.gates.iter().map(move |g| gate(s, g)))
        .collect();
    // A key per list, so neither is said to name what the other does (atl-107.78).
    let (ps4libdoc, ps5rs) = match known.get(nid) {
        None => (Value::Null, None),
        Some(k) => match &k.list {
            List::Ps4libdoc => (json!({"name": k.name, "firmware": k.firmware}), None),
            List::Ps5rs { .. } => (Value::Null, Some(json!({"name": k.name}))),
        },
    };
    let mut out = Map::new();
    out.insert(
        "exists_since".into(),
        json!({"firmware": exists.firmware, "image": exists.file(library)}),
    );
    if !absent.is_empty() {
        out.insert("absent_in".into(), json!(absent));
    }
    out.insert("sdk_since".into(), sdk_since);
    out.insert("as_declared_since".into(), Value::from(as_declared));
    out.insert("differs".into(), Value::Array(differs));
    out.insert("gates".into(), Value::Array(gates));
    out.insert("ps4libdoc".into(), ps4libdoc);
    if let Some(ps5rs) = ps5rs {
        out.insert("ps5rs".into(), ps5rs);
    }
    Value::Object(out)
}

/// The availability of every export of `libraries` the newest of `roots` (oldest first) measures,
/// as the document the file holds. `external` is ps4libdoc's transposition, whose names and ranges
/// sit in their own key, as a name of ps5rs's does; `rows` the firmware table.
pub fn availability(
    roots: &[Root],
    libraries: &[String],
    external: Option<&Path>,
    rows: &[atlas_format::firmware::Row],
    platform: &str,
) -> Result<Value, String> {
    let Some(newest) = roots.last() else {
        return Err("no root to take availability from".into());
    };
    let mut libs = Map::new();
    for library in libraries {
        let mut docs = Vec::new();
        for root in roots {
            docs.push(roots::measured_in(root, library)?);
        }
        let Some(Some(declared)) = docs.last() else {
            continue;
        };
        let known = match external {
            Some(e) => atlas_external::known::known_names_of(library, declared, e)?,
            None => BTreeMap::new(),
        };
        let pairs: Vec<(&Root, Option<&Value>)> =
            roots.iter().zip(docs.iter().map(Option::as_ref)).collect();
        let mut images = Map::new();
        for (root, doc) in &pairs {
            if let Some(d) = doc {
                let image = read::<Image>(&d["image"]).unwrap_or_default();
                images.insert(
                    root.firmware.clone(),
                    json!({
                        "file": root.file(library),
                        "name": image.name,
                        "source_path": image.source_path,
                        "sha256": image.sha256,
                    }),
                );
            }
        }
        let mut exports = Map::new();
        for nid in declared["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(n, _)| n)
        {
            exports.insert(
                nid.clone(),
                export(nid, library, &pairs, rows, platform, &known),
            );
        }
        libs.insert(
            library.clone(),
            json!({"images": images, "exports": exports}),
        );
    }
    let lowest = roots.first().map_or("", |r| r.firmware.as_str());
    Ok(json!({
        "schema": SCHEMA,
        "platform": platform,
        "generated_by": "atlas-cli generate (ABI-118): do not edit",
        "declared": newest.firmware,
        "roots": roots.iter().map(|r| json!({
            "firmware": r.firmware,
            "root": r.shown,
            "sdk": rows.iter()
                .find(|row| row.platform == platform && row.firmware == r.firmware)
                .and_then(|row| row.sdk)
                .map(atlas_format::conventions::hex32),
        })).collect::<Vec<_>>(),
        "lowest_measured": lowest,
        "libraries": libs,
    }))
}

/// The document as the file writes it: an object per line down to each export, whose record is one
/// line, so a diff shows which export changed.
pub fn render(doc: &Value) -> String {
    fn line(v: &Value) -> String {
        serde_json::to_string(v).unwrap_or_else(|_| "null".into())
    }
    fn object(out: &mut String, map: &Map<String, Value>, indent: usize, depth: usize) {
        if map.is_empty() {
            out.push_str("{}");
            return;
        }
        out.push_str("{\n");
        let pad = " ".repeat(indent + 2);
        let n = map.len();
        for (i, (k, v)) in map.iter().enumerate() {
            out.push_str(&format!("{pad}{}: ", line(&Value::from(k.as_str()))));
            match v.as_object() {
                Some(inner) if depth > 0 => object(out, inner, indent + 2, depth - 1),
                _ => out.push_str(&line(v)),
            }
            out.push_str(if i + 1 < n { ",\n" } else { "\n" });
        }
        out.push_str(&" ".repeat(indent));
        out.push('}');
    }
    let mut out = String::new();
    match doc.as_object() {
        // top → libraries → <library> → exports → <nid> on one line.
        Some(map) => object(&mut out, map, 0, 3),
        None => out.push_str(&line(doc)),
    }
    out.push('\n');
    out
}
