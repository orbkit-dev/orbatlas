// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! measured/ as the checker reads it (ps4-abi's corpus, hardware, ingest and generate, the reading
//! half): a caller corpus and a console's run laid over the image's measurement, each disagreement
//! between them reported, the floor that rests on the function's own code, the return a
//! measurement establishes, and the conventions the files are written in.
//!
//! ⚠ Nothing here writes measured/: that is atlas-measure's. What both sides need is atlas-shared's
//! (decision-3, amended in ATL-5.7), re-exported here, never a copy.

use std::collections::BTreeSet;

use atlas_format::callers::Callers;
use atlas_format::hardware::Size;
use atlas_format::measured::{read, Access, ErrnoWrapper, Extent, Floor, Return, ReturnUse};
use serde_json::{json, Value};

use crate::names;

/// The pending code of a names entry an older version contradicts (decision-29 §2).
pub const DIFFERS: &str = "differs-in-older-version";

// decision-3 (amended, ATL-5.7): the conventions atlas-measure writes measured/ by, one copy.
use atlas_shared::measured::rank;

const CODE: &str = "corpus-contradicts-measured";

/// Every disagreement between the callee's measured file and one corpus's file, as where, a code
/// and a sentence: the corpus was measured against another image, or it records a ceiling below the
/// callee's floor. A floor from a run that answered calls (ABI-144) has its own code,
/// `answered-floor-above-ceiling`; every other is `corpus-contradicts-measured`.
pub fn corpus_contradictions(
    measured: &Value,
    corpus: &Value,
) -> Vec<(String, &'static str, String)> {
    let id = corpus["corpus"]["id"].as_str().unwrap_or("?");
    let mut out = Vec::new();
    if corpus["library"] != measured["library"] {
        out.push((
            format!("callers/{id}"),
            CODE,
            format!(
                "is of {} and the callee is {}",
                corpus["library"], measured["library"]
            ),
        ));
        return out;
    }
    if corpus["callee"]["image_sha256"] != measured["image"]["sha256"] {
        out.push((
            format!("callers/{id}"),
            CODE,
            format!(
                "was measured against the image {} and the callee file is of {}: regenerate the \
                 corpus file",
                corpus["callee"]["image_sha256"], measured["image"]["sha256"]
            ),
        ));
    }
    for (nid, record) in corpus["functions"].as_object().into_iter().flatten() {
        let Some(callers) = read::<Callers>(record) else {
            continue;
        };
        let callee = &measured["functions"][nid];
        for (bounds, key, what) in [
            (&callers.arity, "arity", "the arity"),
            (&callers.float_arity, "float_arity", "the float arguments"),
            (&callers.stack_arity, "stack_arity", "the stack arguments"),
        ] {
            let (Some(ceiling), Some(floor)) = (
                bounds.as_ref().and_then(|b| b.ceiling.as_ref()),
                read::<Floor>(&callee[key]["floor"]),
            ) else {
                continue;
            };
            let (ceiling, answered) = (ceiling.value, floor.answered_calls.is_some());
            let floor = floor.value;
            if ceiling < floor {
                out.push((
                    format!("callers/{id}.functions.{nid}"),
                    if answered {
                        "answered-floor-above-ceiling"
                    } else {
                        CODE
                    },
                    format!(
                        "its callers bound {what} at {ceiling}, below the callee's floor of \
                         {floor}{}",
                        if answered {
                            ", from a run that answered calls instead of running them (ABI-144)"
                        } else {
                            ""
                        }
                    ),
                ));
            }
        }
    }
    out
}

/// The measured document as the checker and the generator read it, with every corpus beside it:
/// a function with no ceiling of its own takes the strongest corpus's, which names its corpus in
/// its `source` (decision-10). `corpora` in any order.
pub fn corpus_overlay(measured: &Value, corpora: &[Value]) -> Value {
    let mut doc = measured.clone();
    let mut ordered: Vec<&Value> = corpora.iter().collect();
    ordered.sort_by_key(|c| rank(c["corpus"]["id"].as_str().unwrap_or("")));
    for corpus in ordered {
        let file = format!(
            "measured/callers/{}/{}.json",
            corpus["corpus"]["id"].as_str().unwrap_or(""),
            corpus["library"].as_str().unwrap_or("")
        );
        for (nid, record) in corpus["functions"].as_object().into_iter().flatten() {
            let target = &mut doc["functions"][nid];
            if !target.is_object() {
                continue;
            }
            // Each fact the callee's file lacks, from the strongest corpus that has it (ABI-38 and
            // ABI-39 added the float ceiling and the callers' use of the return value).
            for key in ["arity", "float_arity", "stack_arity"] {
                let Some(ceiling) = record[key].get("ceiling") else {
                    continue;
                };
                if !target[key]["ceiling"].is_null() {
                    continue;
                }
                let mut ceiling = ceiling.clone();
                ceiling["source"] = json!(format!(
                    "{} ({file})",
                    ceiling["source"].as_str().unwrap_or("")
                ));
                target[key]["ceiling"] = ceiling;
            }
            if let Some(classes) = record.get("caller_classes") {
                if target["caller_classes"].is_null() {
                    let mut classes = classes.clone();
                    for c in classes.as_array_mut().into_iter().flatten() {
                        c["source"] =
                            json!(format!("{} ({file})", c["source"].as_str().unwrap_or("")));
                    }
                    target["caller_classes"] = classes;
                }
            }
            // ABI-54: the usage protocol is kept per corpus, never merged into the callee's: each
            // corpus's is listed beside it, strongest first, naming its file.
            if let Some(usage) = record.get("usage") {
                if !target["usage_by_corpus"].is_array() {
                    target["usage_by_corpus"] = json!([]);
                }
                if let Some(list) = target["usage_by_corpus"].as_array_mut() {
                    list.push(json!({
                        "corpus": corpus["corpus"]["id"],
                        "file": file,
                        "usage": usage,
                    }));
                }
            }
            if let Some(uses) = record.get("return_use") {
                if target["return_use"].is_null() {
                    let mut uses = uses.clone();
                    uses["source"] = json!(format!(
                        "{} ({file})",
                        uses["source"].as_str().unwrap_or("")
                    ));
                    target["return_use"] = uses;
                }
            }
        }
        // ABI-48: a pair of layouts one object was passed to, which the callee's file lacks, from
        // the strongest corpus that shows it, naming its file.
        for (key, record) in corpus["structures"].as_object().into_iter().flatten() {
            let Some(shared) = record.get("shared_objects") else {
                continue;
            };
            if !doc["structures"].is_object() {
                doc["structures"] = json!({});
            }
            let target = &mut doc["structures"][key];
            if !target.is_object() {
                *target = json!({"from": record["from"], "accesses": [], "holes": [],
                                 "not_established": {"size": "no access through this argument \
                                                              was seen in the callee"}});
            }
            if !target["shared_objects"].is_object() {
                target["shared_objects"] = json!({"with": [], "method": shared["method"],
                                                  "assumes": shared["assumes"],
                                                  "task": shared["task"]});
            }
            for w in shared["with"].as_array().into_iter().flatten() {
                let list = &mut target["shared_objects"]["with"];
                let known = list
                    .as_array()
                    .is_some_and(|l| l.iter().any(|x| x["key"] == w["key"]));
                if let (false, Some(list)) = (known, list.as_array_mut()) {
                    let mut w = w.clone();
                    w["corpus"] = json!(file);
                    list.push(w);
                }
            }
        }
    }
    doc
}

// --- a console's run (decision-9) ---------------------------------------------------------------

/// Every disagreement between an image's measurement and a console's, for the structures both have.
/// ⚠ The image's extent is a lower bound and the console's is exact for its call, so the image
/// writing PAST the console's extent is the contradiction; the image stopping short is not.
pub fn hardware_contradictions(measured: &Value, hardware: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (key, hw) in hardware["structures"].as_object().into_iter().flatten() {
        let (Some(rec), Some(size)) = (measured["structures"].get(key), read::<Size>(&hw["size"]))
        else {
            continue;
        };
        let size = size.bytes;
        if let Some(extent) = read::<Extent>(&rec["write_extent"])
            .map(|e| e.bytes)
            .filter(|e| *e > size)
        {
            out.push((
                key.clone(),
                format!(
                    "the image's write extent is {extent} bytes and the console wrote {size}: the \
                     image was seen writing past where the console stopped"
                ),
            ));
        }
        let accesses = rec["accesses"].as_array().into_iter().flatten();
        for a in accesses.filter_map(read::<Access>) {
            if a.access != "write" {
                continue;
            }
            // A negative offset counts from 0 here, as it did before the typed model (ATL-7.5's
            // notes): the image's reach below the pointer is not compared.
            let end = u64::try_from(a.offset).unwrap_or(0) + a.width;
            if end > size {
                out.push((
                    key.clone(),
                    format!(
                        "the image wrote bytes up to {end} at {} and the console wrote {size}",
                        Value::from(a.at)
                    ),
                ));
            }
        }
    }
    out
}

/// The measured document as the names checker and the generator read it: a structure the console
/// sized takes its size from there, with the run's provenance and the bytes the console wrote.
/// `measured` may be absent, for a library only a console run has measured.
pub fn hardware_overlay(measured: Option<&Value>, hardware: Option<&Value>) -> Value {
    let mut doc = measured.cloned().unwrap_or_else(|| {
        json!({
            "library": hardware.map_or(Value::Null, |h| h["library"].clone()),
            "functions": {},
            "structures": {},
        })
    });
    let Some(hardware) = hardware else {
        return doc;
    };
    for (key, hw) in hardware["structures"].as_object().into_iter().flatten() {
        let Some(size) = hw.get("size") else {
            continue;
        };
        let from = &hw["from"];
        if !doc["structures"][key].is_object() {
            doc["structures"][key] = json!({
                "from": {"function_nid": from["function_nid"], "arg": from["arg"]},
                "accesses": [],
                "holes": [],
            });
        }
        let runs: Vec<String> = size["runs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|r| {
                let run = &hardware["runs"][r];
                let harness = &run["harness"];
                // A run ps4-abi recorded is known by its binary's sha256 (decision-26).
                let by = match harness["binary_sha256"].as_str() {
                    Some(sha) => format!("ps4-abi binary {}", &sha[..sha.len().min(12)]),
                    None => format!("orbsdk {}", harness["commit"].as_str().unwrap_or("?")),
                };
                format!(
                    "{r} ({by}, firmware {})",
                    run["firmware"].as_str().unwrap_or("?")
                )
            })
            .collect();
        let mut size = size.clone();
        size["console"] = json!(format!(
            "measured/hardware/{}.json, console run(s) {}",
            hardware["library"].as_str().unwrap_or(""),
            runs.join(", ")
        ));
        let rec = &mut doc["structures"][key];
        // The image's own write extent stays beside the console's exact one, so both can be shown
        // (doc-5 §7.3). The image's access extent stays as it is: another measurement (ABI-151).
        if rec["write_extent"].is_object() {
            rec["image_write_extent"] = rec["write_extent"].clone();
        }
        rec["write_extent"] = size;
        rec["console_written"] = hw.get("written").cloned().unwrap_or(json!([]));
        if let Some(c) = hw.get("corroboration") {
            rec["corroboration"] = c.clone();
        }
    }
    // A console's read floor, beside the layout the image measured: a floor on what the call reads,
    // never a size, so nothing checks against it; it is shown (doc-5 §7.3).
    for (key, hw) in hardware["read_floors"].as_object().into_iter().flatten() {
        if let Some(rec) = doc["structures"]
            .get_mut(key)
            .and_then(Value::as_object_mut)
        {
            if let Some(floor) = hw.get("floor") {
                rec.insert("console_read_floor".into(), floor.clone());
            }
        }
    }
    doc
}

// --- the return a measurement establishes (ABI-18, ABI-28, ABI-43) ------------------------------

/// The return the generator declares (atlas-generate), as a width or an address, and what it rests
/// on: the rule a names entry's return type is held to as well (ABI-97).
pub fn measured_return(record: &Value) -> Option<(names::MeasuredReturn, String)> {
    use names::MeasuredReturn::{Address, Bits};
    // The errno-wrapper template returns eax: its callee's result, or 0x80020000 | errno (ABI-43).
    if let Some(w) = read::<ErrnoWrapper>(&record["errno_wrapper"]) {
        let shown = |s: Option<String>| s.unwrap_or_else(|| "null".to_string());
        return Some((
            Bits(32),
            format!(
                "the errno-wrapper template returns eax: on success {}, else 0x80020000 | errno \
                 read through __error, NID {} (ABI-43, ABI-92; every argument goes to the \
                 function at {})",
                shown(w.success),
                shown(w.errno_function_nid),
                shown(w.callee)
            ),
        ));
    }
    let uses = read::<ReturnUse>(&record["return_use"]);
    let reads: Vec<(u64, u64)> = uses
        .iter()
        .flat_map(|u| &u.reads)
        .filter_map(|(bits, n)| Some((bits.parse().ok()?, *n)))
        .collect();
    let top = reads.iter().map(|r| r.1).max();
    let most: Vec<u64> = reads
        .iter()
        .filter(|r| Some(r.1) == top)
        .map(|r| r.0)
        .collect();
    let total = reads.iter().fold(0u64, |t, r| t.saturating_add(r.1));
    let source = uses
        .as_ref()
        .and_then(|u| u.source.clone())
        .unwrap_or_else(|| "null".to_string());
    let returns = read::<Vec<Return>>(&record["returns"]);
    let written: Option<BTreeSet<u64>> = returns.as_ref().and_then(|rs| {
        rs.iter()
            .filter(|r| r.by_own_instruction())
            .map(|r| r.bits)
            .collect()
    });
    let callee = match written
        .as_ref()
        .map(|w| w.iter().copied().collect::<Vec<_>>())
    {
        Some(w) if w.len() == 1 => Some(w[0]),
        _ => None,
    };
    let only_instructions = returns
        .as_ref()
        .is_some_and(|rs| !rs.is_empty() && rs.iter().all(Return::by_own_instruction));
    if uses
        .as_ref()
        .is_some_and(|u| u.address.saturating_mul(2) > total)
    {
        return Some((
            Address,
            format!("most callers used the value as an address ({source}, ABI-28)"),
        ));
    }
    match (most.as_slice(), callee.filter(|_| only_instructions)) {
        ([bits], Some(w)) if *bits == w => Some((
            Bits(*bits),
            format!(
                "most callers read rax at {bits} bits ({source}, ABI-28), and every ret the run \
                 reached follows a {bits}-bit write by the function's own code (ABI-18)"
            ),
        )),
        ([_], Some(_)) => None,
        ([bits], None) => Some((
            Bits(*bits),
            format!("most callers read rax at {bits} bits ({source}, ABI-28)"),
        )),
        ([], Some(w)) => Some((
            Bits(w),
            format!(
                "no caller read rax, and every ret the run reached follows a {w}-bit write by the \
                 function's own code (ABI-18)"
            ),
        )),
        _ => None,
    }
}

/// A value as prose writes it: a string as it is, a list quoted, anything else as JSON. The one
/// rule, which atlas-generate's headers write by too.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(|i| format!("'{}'", text(i))).collect();
            format!("[{}]", inner.join(", "))
        }
        other => other.to_string(),
    }
}
