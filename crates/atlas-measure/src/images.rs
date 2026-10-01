// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library shipped as more than one image (ps4-abi ABI-149): libSceGnmDriverForNeoMode.sprx exports the
//! libraries libSceGnmDriver.sprx does, by the same NIDs. The header speaks for the base image; each
//! other image is measured beside it on every regeneration, and every fact compared, and recorded in
//! the base file under `other_images`. ⚠ A difference is recorded as one and never merged into the
//! base image's facts.
//!
//! Both sides are measured from the callee alone, with no caller corpus: what callers show is a fact
//! about the callers and the NID, not about either image, so it is not what differs between them.
//!
//! An other image has a [`Role`] (ps4-abi ABI-154): a variant, loaded in place of the base image in some
//! mode (the Neo driver), or a system image, loaded only by a system process (libkernel_sys.sprx).
//! What only a system image exports is declared in a header of its own
//! (ps4-abi's `roots::system_image`).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Map, Value};

pub const TASK: &str = "ABI-149";
const METHOD: &str = "each image ingested from the callee alone, with no caller corpus, and every \
    fact of each function (crate::facts::facts) and each layout accessed (crate::facts::layout) \
    compared between the two";
const ASSUMES: &str = "a fact only one image measured is no difference: a run that reached less \
    contradicts nothing. What callers show (ceilings, caller writes) is the callers' and the NID's, \
    measured once for the library, and not compared. The header declares the base image";

// What an other image is, and what a measured file records of it, read: atlas-format's
// (decision-8), which atlas-generate reads by.
use atlas_format::images::Role;

/// Lay over `doc`, the base image's measurement, what `there` — another image of the same library,
/// measured from the callee alone, of role `role` — shows against `here`, the base image measured
/// the same way. Refused where a record of either does not read as atlas-format's model, which
/// the facts compared are read through.
pub fn record(doc: &mut Value, here: &Value, there: &Value, role: Role) -> Result<(), String> {
    let unreadable: Vec<String> = [here, there]
        .iter()
        .flat_map(|d| atlas_format::measured::unreadable(d))
        .map(|(at, why)| format!("{at}: {why}"))
        .collect();
    if !unreadable.is_empty() {
        return Err(format!(
            "a record does not read as the model: {}",
            unreadable.join("; ")
        ));
    }
    let name = there["image"]["name"].as_str().unwrap_or("").to_string();
    let mut counts = BTreeMap::new();
    let nids: BTreeSet<String> = [here, there]
        .iter()
        .flat_map(|d| d["functions"].as_object().into_iter().flatten())
        .map(|(n, _)| n.clone())
        .collect();
    for nid in nids {
        let (a, b) = (&here["functions"][&nid], &there["functions"][&nid]);
        let verdict = match (a.is_object(), b.is_object()) {
            (true, true) => {
                let what = atlas_format::facts::differences(
                    &atlas_format::facts::facts(a),
                    &atlas_format::facts::facts(b),
                );
                if what.is_empty() {
                    ("same", json!({"equal": true}))
                } else {
                    ("differ", json!({"equal": false, "differs": what}))
                }
            }
            (true, false) => ("only_here", json!({"exported": false})),
            (false, true) => {
                // Only the other image exports it: its record, from that image, marked so.
                let mut record = b.clone();
                record["only_in"] = json!(name);
                doc["functions"][&nid] = record;
                *counts.entry("only_there").or_insert(0u64) += 1;
                continue;
            }
            (false, false) => continue,
        };
        *counts.entry(verdict.0).or_insert(0u64) += 1;
        if doc["functions"][&nid].is_object() {
            doc["functions"][&nid]["other_images"][&name] = verdict.1;
        }
    }
    let accessed = |d: &Value| -> BTreeSet<String> {
        d["structures"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, r)| r["accesses"].as_array().is_some_and(|a| !a.is_empty()))
            .map(|(k, _)| k.clone())
            .collect()
    };
    let (in_here, in_there) = (accessed(here), accessed(there));
    let mut layouts = BTreeMap::new();
    for key in in_here.union(&in_there) {
        let verdict = match (in_here.contains(key), in_there.contains(key)) {
            (true, true) => {
                let (fa, fb) = (
                    atlas_format::facts::layout(&here["structures"][key]),
                    atlas_format::facts::layout(&there["structures"][key]),
                );
                let what = atlas_format::facts::differences(&fa, &fb);
                if what.is_empty() {
                    ("same", json!({"equal": true}))
                } else {
                    ("differ", json!({"equal": false, "differs": what}))
                }
            }
            (true, false) => ("only_here", json!({"accessed": false})),
            _ => {
                if doc["structures"][key].is_object() {
                    doc["structures"][key]["other_images"][&name] = json!({"equal": false,
                        "differs": [format!("accessed only in {name}")]});
                } else {
                    let mut record = there["structures"][key].clone();
                    record["only_in"] = json!(name);
                    doc["structures"][key] = record;
                }
                *layouts.entry("only_there").or_insert(0u64) += 1;
                continue;
            }
        };
        *layouts.entry(verdict.0).or_insert(0u64) += 1;
        if doc["structures"][key].is_object() {
            doc["structures"][key]["other_images"][&name] = verdict.1;
        }
    }
    let image = &there["image"];
    let mut entry = Map::new();
    for key in ["name", "source_path", "sha256", "firmware"] {
        entry.insert(key.into(), image[key].clone());
    }
    entry.insert("module".into(), there["module"].clone());
    entry.insert("role".into(), json!(role.word()));
    entry.insert("functions".into(), json!(counts));
    entry.insert("layouts".into(), json!(layouts));
    entry.insert("method".into(), json!(METHOD));
    entry.insert("assumes".into(), json!(ASSUMES));
    entry.insert("task".into(), json!(TASK));
    doc["other_images"][&name] = Value::Object(entry);
    Ok(())
}

/// ps4-abi ABI-154: `doc` measured, in full, a library the base image does not export from `there`'s image,
/// an other image of role `role`. The file still speaks for the base image — `base` is its `image`
/// record, `module` its module — and every function and layout in it is recorded `only_in` the
/// image it was measured in.
pub fn elsewhere(doc: &mut Value, base: Value, module: &str, role: Role) {
    let name = doc["image"]["name"].as_str().unwrap_or("").to_string();
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    for (section, tally) in [("functions", "functions"), ("structures", "layouts")] {
        for (_, record) in doc[section].as_object_mut().into_iter().flatten() {
            record["only_in"] = json!(name);
            *counts.entry(tally).or_insert(0) += 1;
        }
    }
    let image = doc["image"].clone();
    let mut entry = Map::new();
    for key in ["name", "source_path", "sha256", "firmware"] {
        entry.insert(key.into(), image[key].clone());
    }
    entry.insert("module".into(), doc["module"].clone());
    entry.insert("role".into(), json!(role.word()));
    for tally in ["functions", "layouts"] {
        let value = match counts.get(tally) {
            Some(n) => json!({ "only_there": n }),
            None => json!({}),
        };
        entry.insert(tally.into(), value);
    }
    entry.insert("method".into(), json!(ELSEWHERE_METHOD));
    entry.insert("assumes".into(), json!(ELSEWHERE_ASSUMES));
    entry.insert("task".into(), json!("ABI-154"));
    doc["image"] = base;
    doc["module"] = json!(module);
    doc["other_images"] = json!({ name: Value::Object(entry) });
}

const ELSEWHERE_METHOD: &str = "the base image exports no function of the library, so the library \
    is ingested from this image in full, with every option given for the base, and every record is \
    this image's";
const ELSEWHERE_ASSUMES: &str = "nothing of the base image, which is named because a library's \
    file speaks for its base image, and which exports none of this library";
