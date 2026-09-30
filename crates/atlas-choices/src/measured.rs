// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! measured/ as the checker reads it (ps4-abi's corpus, hardware, ingest and generate, the reading
//! half): a caller corpus and a console's run laid over the image's measurement, each disagreement
//! between them reported, the floor that rests on the function's own code, the return a
//! measurement establishes, and the conventions the files are written in.
//!
//! ⚠ Nothing here writes measured/: that is atlas-measure's (ATL-5.7). What both sides need moves to
//! atlas-shared when atlas-measure arrives (decision-3), never as a copy.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::names;

/// The firmware everything in `measured/` itself describes, as `measured/` and the module cache
/// name it. Another row's facts go to `measured/firmware/<fw>/`.
pub const REFERENCE: &str = "11.00";

/// What an absent `platform` means, wherever the key is optional.
pub const DEFAULT_PLATFORM: &str = "ps4";

/// The pending code of a names entry an older version contradicts (decision-29 §2).
pub const DIFFERS: &str = "differs-in-older-version";

/// Whether `s` is a firmware as `measured/` and the module cache name one: `<major>.<two digits>`,
/// e.g. `11.00` or `9.00`.
pub fn is_firmware(s: &str) -> bool {
    s.split_once('.').is_some_and(|(major, minor)| {
        !major.is_empty()
            && major.len() <= 2
            && major.bytes().all(|b| b.is_ascii_digit())
            && minor.len() == 2
            && minor.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The one rule for a difference between two versions of a fact (owner, 2026-09-27): both sides
/// measured a value and the values differ. A null on either side is missing coverage, not a
/// behaviour difference, and never counts as one.
pub fn measured_differ(a: &Value, b: &Value) -> bool {
    !a.is_null() && !b.is_null() && a != b
}

/// The raw value as the files write it: `0x` and eight hex digits.
pub fn hex32(v: u32) -> String {
    format!("{v:#010x}")
}

/// The floor that rests on nothing but the function's own code and syscall numbers an export
/// corroborates (ABI-89, decision-28): the floor itself where FreeBSD's table raised none of it.
pub fn corroborated_floor(floor: &Value) -> Option<u64> {
    let value = floor["value"].as_u64()?;
    let Some(table) = floor.get("kernel_table").filter(|t| t.is_object()) else {
        return Some(value);
    };
    let own = table["own_floor"].as_u64().unwrap_or(0);
    let corroborated = table["syscalls"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["corroborated_by"].is_string())
        .flat_map(|s| s["arguments"].as_array().cloned().unwrap_or_default())
        .filter_map(|a| a.as_u64())
        .map(|a| a + 1)
        .max()
        .unwrap_or(0);
    Some(own.max(corroborated).min(value))
}

// --- caller corpora (decision-10) -----------------------------------------------------------------

/// Whether a corpus is a retail title's, `cusa-<titleid>` (decision-13).
pub fn is_retail(id: &str) -> bool {
    id.starts_with("cusa-")
}

/// How strong a corpus's evidence is, for choosing between files that both have a fact: Sony's
/// applications before retail titles (decision-10). Lower is stronger.
pub fn rank(id: &str) -> (u8, String) {
    (u8::from(is_retail(id)), id.to_string())
}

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
        for (key, what) in [
            ("arity", "the arity"),
            ("float_arity", "the float arguments"),
            ("stack_arity", "the stack arguments"),
        ] {
            let (Some(ceiling), Some(floor)) = (
                record[key]["ceiling"]["value"].as_u64(),
                measured["functions"][nid][key]["floor"]["value"].as_u64(),
            ) else {
                continue;
            };
            if ceiling < floor {
                let answered =
                    measured["functions"][nid][key]["floor"]["answered_calls"].is_array();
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
        let (Some(rec), Some(size)) = (
            measured["structures"].get(key),
            hw["size"]["bytes"].as_u64(),
        ) else {
            continue;
        };
        if let Some(extent) = rec["write_extent"]["bytes"].as_u64().filter(|e| *e > size) {
            out.push((
                key.clone(),
                format!(
                    "the image's write extent is {extent} bytes and the console wrote {size}: the \
                     image was seen writing past where the console stopped"
                ),
            ));
        }
        for a in rec["accesses"].as_array().into_iter().flatten() {
            if a["access"] != "write" {
                continue;
            }
            let end = a["offset"].as_u64().unwrap_or(0) + a["width"].as_u64().unwrap_or(0);
            if end > size {
                out.push((
                    key.clone(),
                    format!(
                        "the image wrote bytes up to {end} at {} and the console wrote {size}",
                        a["at"]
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
    if let Some(w) = record["errno_wrapper"].as_object() {
        return Some((
            Bits(32),
            format!(
                "the errno-wrapper template returns eax: on success {}, else 0x80020000 | errno \
                 read through __error, NID {} (ABI-43, ABI-92; every argument goes to the \
                 function at {})",
                text(&w["success"]),
                text(&w["errno_function_nid"]),
                text(&w["callee"])
            ),
        ));
    }
    let uses = &record["return_use"];
    let reads: Vec<(u64, u64)> = uses["reads"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(bits, n)| Some((bits.parse().ok()?, n.as_u64()?)))
        .collect();
    let top = reads.iter().map(|r| r.1).max();
    let most: Vec<u64> = reads
        .iter()
        .filter(|r| Some(r.1) == top)
        .map(|r| r.0)
        .collect();
    let total = reads.iter().fold(0u64, |t, r| t.saturating_add(r.1));
    let source = text(&uses["source"]);
    let written: Option<BTreeSet<u64>> = record["returns"].as_array().and_then(|rs| {
        rs.iter()
            .filter(|r| {
                r["by"] == "instruction" && r["import_value"] != true && r["thread_value"] != true
            })
            .map(|r| r["bits"].as_u64())
            .collect()
    });
    let callee = match written
        .as_ref()
        .map(|w| w.iter().copied().collect::<Vec<_>>())
    {
        Some(w) if w.len() == 1 => Some(w[0]),
        _ => None,
    };
    let only_instructions = record["returns"].as_array().is_some_and(|rs| {
        !rs.is_empty()
            && rs.iter().all(|r| {
                r["by"] == "instruction" && r["import_value"] != true && r["thread_value"] != true
            })
    });
    if uses["address"]
        .as_u64()
        .is_some_and(|a| a.saturating_mul(2) > total)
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

/// A value as prose writes it: a string as it is, a list quoted, anything else as JSON.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(|i| format!("'{}'", text(i))).collect();
            format!("[{}]", inner.join(", "))
        }
        other => other.to_string(),
    }
}
