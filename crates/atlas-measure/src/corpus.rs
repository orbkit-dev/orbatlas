// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Caller corpora beyond the system modules, each in its own file (ps4-abi decision-10, ABI-25):
//! `measured/callers/<id>/<lib>.json`, schema `ps4-abi-callers/2`.
//!
//! The callee is measured once, in `measured/<lib>.json`, with the system modules as its callers.
//! Another corpus adds only what its own callers show: call sites, ceilings, register writers and
//! caller writes, computed from it alone. The file is never merged into another; the names checker
//! and the generator read it beside the others.

use std::collections::BTreeSet;

use atlas_probe::ProbeConfig;
use serde_json::{json, Map, Value};

use crate::ceilings::Corpus;

pub const SCHEMA: &str = "ps4-abi-callers/2";

/// The decision that admits PS4 retail titles as a class; every retail corpus file names it.
pub const RETAIL_DECISION: &str = "decision-13";

/// Whether `id` names a corpus the way ps4-abi decision-10 lays them out: lower-case letters, digits and
/// dashes. A retail title's corpus is `cusa-<titleid>`.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// Whether a corpus is a retail title's, and how strong its evidence is: atlas-shared's (decision-3).
pub use atlas_shared::measured::{is_retail, rank};

/// Refuse a title by its path when it is neither Sony's application (`NPXS`) nor a PS4 retail
/// title (`CUSA`, ps4-abi decision-13): a component that is a title id with any other prefix, alone or
/// followed by a dash (`PPSA01341-app0`). Carried from ps4-abi's `callsites::check_scope`: which
/// titles a corpus may hold is the measurement's rule, not a fact of an image.
pub fn check_scope(path: &std::path::Path) -> Result<(), String> {
    for part in path.components() {
        let p = part.as_os_str().to_string_lossy();
        let b = p.as_bytes();
        let title = (b.len() == 9 || b.get(9) == Some(&b'-'))
            && b[..4].iter().all(u8::is_ascii_uppercase)
            && b[4..9].iter().all(u8::is_ascii_digit);
        if title && !matches!(&p[..4], "NPXS" | "CUSA") {
            return Err(format!(
                "{}: {p} is neither Sony's application (NPXS) nor a PS4 retail title (CUSA, \
                 decision-13); PS5 titles wait on ABI-36",
                path.display()
            ));
        }
    }
    Ok(())
}

/// What an ingest of one corpus needs beyond the images.
pub struct Request<'a> {
    pub id: &'a str,
    pub corpus: &'a Corpus,
    pub budget: Option<u64>,
}

/// `measured/callers/<id>/<lib>.json` for the callee measured in `measured`.
pub fn ingest(measured: &Value, request: &Request) -> Result<Value, String> {
    let id = request.id;
    if !valid_id(id) {
        return Err(format!(
            "{id:?} is not a corpus id: lower-case letters, digits and dashes"
        ));
    }
    let library = measured["library"]
        .as_str()
        .ok_or("the callee's measured file names no library")?;
    let mut functions = Map::new();
    for (nid, record) in measured["functions"].as_object().into_iter().flatten() {
        // Only what the caller facts read of the callee: its floors, for a ceiling below one and
        // the positions a caller class is read at, and its classes, for a caller class against
        // them (ps4-abi ABI-100).
        let mut r = json!({"not_established": {}, "assumptions": {}});
        if let Some(classes) = record.get("classes") {
            r["classes"] = classes.clone();
        }
        if let Some(floor) = record["arity"].get("floor") {
            r["arity"] = json!({"floor": floor});
        }
        if let Some(floor) = record["float_arity"].get("floor") {
            r["float_arity"] = json!({"floor": floor});
        }
        if let Some(floor) = record["stack_arity"].get("floor") {
            r["stack_arity"] = json!({"floor": floor});
        }
        functions.insert(nid.clone(), r);
    }
    let targets: BTreeSet<String> = functions.keys().cloned().collect();
    let mut base = ProbeConfig::default();
    if let Some(budget) = request.budget {
        base.budget = budget;
    }
    let crate::ceilings::Swept {
        sites,
        problems,
        incomplete,
    } = crate::ceilings::sweep(library, &targets, request.corpus, &base);
    // ps4-abi ABI-121: each caller image's SDK, from its process param; at a gated function a site counts
    // only toward the arm its image's SDK selects, and the record's own ceilings are the declared
    // arm's.
    let labels: BTreeSet<&str> = sites.iter().map(|s| s.image.as_str()).collect();
    let sdks = crate::ingest::image_sdks(request.corpus, &labels);
    let sdk_of: std::collections::BTreeMap<String, Value> = sites
        .iter()
        .map(|s| {
            let sdk = sdks.get(&s.image).copied().flatten();
            (
                s.id(),
                json!(sdk.map_or_else(|| "unknown".to_string(), atlas_shared::measured::hex32)),
            )
        })
        .collect();
    let gated = crate::ingest::gated_arms(measured["functions"].as_object().unwrap_or(&Map::new()));
    let split = crate::ingest::split_by_arm(&sites, &gated, &sdks);
    let sites = split.declared.clone();
    crate::ingest::apply_ceilings(&mut functions, &sites, request.corpus);
    crate::ingest::apply_call_constants(&mut functions, crate::ingest::swept_constants(&sites));
    crate::ingest::apply_other_arms(&mut functions, &split, request.corpus);
    crate::ingest::apply_all_caller_classes(&mut functions, &sites, request.corpus);
    let mut structures = Map::new();
    crate::ingest::apply_caller_writes(&mut structures, &sites, library, request.corpus);
    crate::ingest::apply_shared_objects(
        &mut structures,
        &functions,
        &sites,
        library,
        request.corpus,
    );

    // Keep a function only where this corpus reached a call site; strip what was the callee's.
    let mut kept = Map::new();
    for (nid, mut r) in functions {
        if r.get("callers").is_none() && r.get("sdk_arms").is_none() {
            continue;
        }
        if r.get("callers").is_none() {
            r["callers"] = json!([]);
        }
        // ps4-abi ABI-121: every caller entry names its image's SDK, or "unknown" where it has no param.
        for c in r["callers"].as_array_mut().into_iter().flatten() {
            let id = c["id"].as_str().unwrap_or("");
            c["sdk"] = sdk_of.get(id).cloned().unwrap_or_else(|| json!("unknown"));
        }
        let o = r.as_object_mut().ok_or("a record")?;
        o.remove("classes");
        for key in ["arity", "float_arity", "stack_arity"] {
            if let Some(arity) = o.get_mut(key).and_then(Value::as_object_mut) {
                arity.remove("floor");
                if arity.is_empty() {
                    o.remove(key);
                }
            }
        }
        kept.insert(nid, r);
    }
    // A structure record here is what its callers show and nothing of the callee's: their writes,
    // and the objects they passed on to another function (ps4-abi ABI-48).
    for record in structures.values_mut() {
        if let Some(o) = record.as_object_mut() {
            o.retain(|k, _| matches!(k.as_str(), "from" | "caller_writes" | "shared_objects"));
        }
    }
    let unreadable: Vec<String> = problems;
    let mut corpus = json!({
        "id": id,
        "name": request.corpus.name,
        "images": request.corpus.images.len(),
        "unreadable": unreadable,
        "relocations": crate::ceilings::incomplete_record(&incomplete),
    });
    if is_retail(id) {
        corpus["decision"] = json!(RETAIL_DECISION);
    }
    Ok(json!({
        "schema": SCHEMA,
        "library": library,
        "corpus": corpus,
        "callee": {
            "measured": format!("measured/{library}.json"),
            "image_sha256": measured["image"]["sha256"],
            "firmware": measured["image"]["firmware"],
        },
        "tools": [{"name": "ps4-abi", "revision": format!("sha256:{}", crate::ingest::MEASURING_DIGEST)}],
        "budget": base.budget,
        "functions": kept,
        "structures": structures,
    }))
}

// Held against the callee's measurement (contradictions, overlay) by atlas-choices' `measured`,
// the reading half, never here.
