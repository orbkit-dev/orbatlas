// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What is compared of one function, or of one layout, between two measurements of it, and how a
//! difference is worded: two firmwares' roots (ps4-abi decision-29 §3), two versions side by side
//! (atlas-generate's compare), two images of one library (ps4-abi ABI-149, atlas-measure's images). One rule
//! for all of them, in atlas-format because atlas-choices and atlas-measure both hold to it
//! (decision-8).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// What is compared of one function between two versions: each measured fact, without the method and
/// provenance that travel with it. Only a fact both versions measured can differ, so a class or a
/// width is keyed by its position: a run that saw fewer positions contradicts nothing.
pub fn facts(record: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut put = |key: &str, v: &Value| {
        if !v.is_null() {
            out.insert(key.to_string(), v.to_string());
        }
    };
    put("arity floor", &record["arity"]["floor"]["value"]);
    put("arity ceiling", &record["arity"]["ceiling"]["value"]);
    put(
        "float arity floor",
        &record["float_arity"]["floor"]["value"],
    );
    put(
        "float arity ceiling",
        &record["float_arity"]["ceiling"]["value"],
    );
    put("variadic", &record["variadic"]["value"]);
    let list = |key: &str, fields: &[&str]| -> Value {
        match record[key].as_array() {
            Some(items) => Value::Array(
                items
                    .iter()
                    .map(|i| Value::Array(fields.iter().map(|f| i[*f].clone()).collect()))
                    .collect(),
            ),
            None => Value::Null,
        }
    };
    for (key, field) in [("classes", "class"), ("widths", "bits")] {
        for item in record[key].as_array().into_iter().flatten() {
            let at = item["position"].to_string();
            put(&format!("{key}[{at}]"), &item[field]);
        }
    }
    put("returns", &list("returns", &["bits", "class"]));
    put("syscalls", &list("syscalls", &["nr"]));
    let stubs = match record["stub_calls"]["calls"].as_array() {
        Some(calls) => Value::Array(calls.iter().map(|c| c["nr"].clone()).collect()),
        None => Value::Null,
    };
    put("stub calls", &stubs);
    // The SDK gates on the run, by threshold (ps4-abi ABI-112): whether gates differ between firmwares is
    // open (ps4-abi decision-29 §9), and a difference is recorded, not assumed away.
    let gates = match record["sdk_gates"]["gates"].as_array() {
        Some(gates) => Value::Array(gates.iter().map(|g| g["threshold"].clone()).collect()),
        None => Value::Null,
    };
    put("sdk gates", &gates);
    out
}

/// Each fact both versions measured and `then` measured otherwise than `here`, the declared
/// version's, as `<fact> <then> (declared: <here>)`. [`facts`] leaves a null out, so a fact one side
/// did not measure is never a difference (crate::conventions::measured_differ).
pub fn differences(
    here: &BTreeMap<String, String>,
    then: &BTreeMap<String, String>,
) -> Vec<String> {
    here.iter()
        .filter_map(|(key, now)| {
            then.get(key)
                .filter(|was| *was != now)
                .map(|was| format!("{key} {was} (declared: {now})"))
        })
        .collect()
}

/// What is compared of one layout: its two extents (ps4-abi ABI-151), its holes, and the extent of every
/// access.
pub fn layout(layout: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for extent in ["write_extent", "access_extent"] {
        if !layout[extent]["bytes"].is_null() {
            out.insert(extent.to_string(), layout[extent]["bytes"].to_string());
        }
    }
    let holes: Vec<String> = layout["holes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| format!("+{}..{} bytes", h["offset"], h["bytes"]))
        .collect();
    out.insert("holes".to_string(), format!("[{}]", holes.join(", ")));
    let extents: BTreeSet<String> = layout["accesses"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| format!("+{} {} bytes", x["offset"], x["width"]))
        .collect();
    out.insert(
        "extents".to_string(),
        format!("[{}]", extents.into_iter().collect::<Vec<_>>().join(", ")),
    );
    out
}
