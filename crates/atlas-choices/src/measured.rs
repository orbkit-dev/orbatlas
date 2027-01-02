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

use atlas_format::callers::{CallerStructure, Callers};
use atlas_format::hardware::{self, Run, Size};
use atlas_format::measured::{read, Floor, Function, FunctionRecord, Return, ReturnUse, Structure};
use serde_json::{json, Value};

use crate::names;

/// The pending code of a names entry an older version contradicts (ps4-abi decision-29 §2).
pub const DIFFERS: &str = "differs-in-older-version";

// decision-3 (amended, ATL-5.7): the conventions atlas-measure writes measured/ by, one copy.
use atlas_format::conventions::rank;

const CODE: &str = "corpus-contradicts-measured";

/// Every disagreement between the callee's measured file and one corpus's file, as where, a code
/// and a sentence: the corpus was measured against another image, or it records a ceiling below the
/// callee's floor. A floor from a run that answered calls (ps4-abi ABI-144) has its own code,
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
/// its `source` (ps4-abi decision-10). `corpora` in any order.
pub fn corpus_overlay(measured: &Value, corpora: &[Value]) -> Value {
    let mut doc = measured.clone();
    let mut ordered: Vec<&Value> = corpora.iter().collect();
    ordered.sort_by_key(|c| rank(c["corpus"]["id"].as_str().unwrap_or("")));
    let platform = measured["image"]["platform"]
        .as_str()
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    for corpus in ordered {
        let file = format!(
            "measured/{platform}/callers/{}/{}/",
            corpus["corpus"]["id"].as_str().unwrap_or(""),
            corpus["library"].as_str().unwrap_or("")
        );
        // A source as the overlaid document gives it: the corpus's, naming its file.
        let sourced = |source: Option<&String>| {
            Some(format!("{} ({file})", source.map_or("", String::as_str)))
        };
        for (nid, record) in corpus["functions"].as_object().into_iter().flatten() {
            let target = &mut doc["functions"][nid];
            let Some(record) = read::<Callers>(record).filter(|_| target.is_object()) else {
                continue;
            };
            // Each fact the callee's file lacks, from the strongest corpus that has it (ps4-abi ABI-38 and
            // ps4-abi ABI-39 added the float ceiling and the callers' use of the return value).
            for (key, bounds) in [
                ("arity", &record.arity),
                ("float_arity", &record.float_arity),
                ("stack_arity", &record.stack_arity),
            ] {
                let Some(ceiling) = bounds.as_ref().and_then(|b| b.ceiling.as_ref()) else {
                    continue;
                };
                if !target[key]["ceiling"].is_null() {
                    continue;
                }
                let mut ceiling = ceiling.clone();
                ceiling.basis.source = sourced(ceiling.basis.source.as_ref());
                target[key]["ceiling"] = json!(ceiling);
            }
            if let Some(classes) = &record.caller_classes {
                if target["caller_classes"].is_null() {
                    let mut classes = classes.clone();
                    for c in &mut classes {
                        c.basis.source = sourced(c.basis.source.as_ref());
                    }
                    target["caller_classes"] = json!(classes);
                }
            }
            // ps4-abi ABI-54: the usage protocol is kept per corpus, never merged into the callee's: each
            // corpus's is listed beside it, strongest first, naming its file.
            if let Some(usage) = &record.usage {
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
            // atl-107.55: a summary above hides every weaker corpus's, so the callers that read
            // the result are listed for each corpus.
            let readers = readers_in(record.rest.get("callers"), record.return_use.as_ref());
            if !readers.is_empty() {
                if !target[READ_BY_CORPUS].is_array() {
                    target[READ_BY_CORPUS] = json!([]);
                }
                if let Some(list) = target[READ_BY_CORPUS].as_array_mut() {
                    list.push(json!({"corpus": corpus["corpus"]["id"], "callers": readers}));
                }
            }
            if let Some(uses) = &record.return_use {
                if target["return_use"].is_null() {
                    let mut uses = uses.clone();
                    uses.source = sourced(uses.source.as_ref());
                    target["return_use"] = json!(uses);
                }
            }
        }
        // ps4-abi ABI-48: a pair of layouts one object was passed to, which the callee's file lacks, from
        // the strongest corpus that shows it, naming its file.
        for (key, record) in corpus["structures"].as_object().into_iter().flatten() {
            let Some(shared) = read::<CallerStructure>(record).and_then(|r| r.shared_objects)
            else {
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
                let basis = |k: &str| shared.rest.get(k).cloned().unwrap_or(Value::Null);
                target["shared_objects"] = json!({"with": [], "method": basis("method"),
                                                  "assumes": basis("assumes"),
                                                  "task": basis("task")});
            }
            for w in &shared.with {
                let list = &mut target["shared_objects"]["with"];
                let known = list
                    .as_array()
                    .is_some_and(|l| l.iter().any(|x| x["key"] == w.key.as_str()));
                if let (false, Some(list)) = (known, list.as_array_mut()) {
                    let mut w = w.clone();
                    w.corpus = Some(file.clone());
                    list.push(json!(w));
                }
            }
        }
    }
    doc
}

// --- a console's run (ps4-abi decision-9) ---------------------------------------------------------------

/// The code of an image's measurement the console's run contradicts.
pub const HARDWARE_CODE: &str = "hardware-contradicts-measured";

/// The code of an image's write below the pointer, which the console's extent, counted from the
/// pointer, cannot hold.
pub const BELOW_THE_POINTER: &str = "write-below-the-pointer";

/// The code of a console's file whose runs are of another platform than the image (atl-107.120).
pub const ANOTHER_PLATFORM: &str = "run-of-another-platform";

/// Whether the console's runs of `hardware` are of another platform than `measured`'s image: then
/// they back nothing of it.
fn of_another_platform<'h>(measured: &Value, hardware: &'h Value) -> Option<&'h str> {
    let here = measured["image"]["platform"]
        .as_str()
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    hardware::platform_of(hardware).filter(|p| *p != here)
}

/// Every disagreement between an image's measurement and a console's, for the structures both have,
/// as the structure's key, a code and a sentence. Runs of another platform are one disagreement,
/// with the library as its key, and no number of theirs is compared.
/// ⚠ The image's extent is a lower bound and the console's is exact for its call, so the image
/// writing PAST the console's extent is the contradiction; the image stopping short is not. A write
/// at a negative offset is reported on its own ([`BELOW_THE_POINTER`]), never counted from 0.
pub fn hardware_contradictions(
    measured: &Value,
    hardware: &Value,
) -> Vec<(String, &'static str, String)> {
    let mut out = Vec::new();
    if let Some(platform) = of_another_platform(measured, hardware) {
        let library = hardware["library"].as_str().unwrap_or("").to_string();
        let why = format!(
            "the console's runs are of {} and the image is not: a run of one platform backs nothing \
             of the other",
            platform.to_uppercase()
        );
        return vec![(library, ANOTHER_PLATFORM, why)];
    }
    for (key, hw) in hardware["structures"].as_object().into_iter().flatten() {
        let (Some(rec), Some(size)) = (
            measured["structures"].get(key).and_then(read::<Structure>),
            read::<Size>(&hw["size"]),
        ) else {
            continue;
        };
        let size = size.bytes;
        if let Some(extent) = rec.write_extent.map(|e| e.bytes).filter(|e| *e > size) {
            out.push((
                key.clone(),
                HARDWARE_CODE,
                format!(
                    "the image's write extent is {extent} bytes and the console wrote {size}: the \
                     image was seen writing past where the console stopped"
                ),
            ));
        }
        for a in rec.accesses {
            if a.access != "write" {
                continue;
            }
            let at = a.at.as_deref().unwrap_or("an unknown address");
            let Ok(offset) = u64::try_from(a.offset) else {
                out.push((
                    key.clone(),
                    BELOW_THE_POINTER,
                    format!(
                        "the image wrote {} bytes at offset {} at {at}, below the pointer, and the \
                         console wrote {size} bytes from it",
                        a.width, a.offset
                    ),
                ));
                continue;
            };
            let end = offset + a.width;
            if end > size {
                out.push((
                    key.clone(),
                    HARDWARE_CODE,
                    format!(
                        "the image wrote bytes up to {end} at {} and the console wrote {size}",
                        a.at.map_or(Value::Null, Value::from)
                    ),
                ));
            }
        }
    }
    out
}

/// The measured document as the names checker and the generator read it: a structure the console
/// sized takes its size from there, with the run's provenance and the bytes the console wrote.
/// `measured` may be absent, for a library only a console run has measured. Runs of another platform
/// than the image's are left out ([`hardware_contradictions`] says so).
pub fn hardware_overlay(measured: Option<&Value>, hardware: Option<&Value>) -> Value {
    let mut doc = measured.cloned().unwrap_or_else(|| {
        json!({
            "library": hardware.map_or(Value::Null, |h| h["library"].clone()),
            "functions": {},
            "structures": {},
        })
    });
    let other = |h: &&Value| measured.is_some_and(|m| of_another_platform(m, h).is_some());
    let Some(hardware) = hardware.filter(|h| !other(h)) else {
        return doc;
    };
    if let Some(numbers) = hardware::values::alone(hardware) {
        doc[hardware::values::LAID] = numbers;
    }
    for (key, hw) in hardware["structures"].as_object().into_iter().flatten() {
        let Some(sized) = read::<hardware::Sized>(hw) else {
            continue;
        };
        let Some(size) = &sized.size else {
            continue;
        };
        let from = &sized.from;
        if !doc["structures"][key].is_object() {
            doc["structures"][key] = json!({
                "from": {"function_nid": from["function_nid"], "arg": from["arg"]},
                "accesses": [],
                "holes": [],
            });
        }
        // A run ps4-abi recorded is known by its binary's sha256 (ps4-abi decision-26).
        let cited = |runs: &[&str]| {
            let runs = runs
                .iter()
                .map(|r| match read::<Run>(&hardware["runs"][r]) {
                    Some(run) => run.shown(r),
                    None => format!("{r} (orbsdk ?, firmware ?)"),
                });
            format!(
                "measured/{}/hardware/{}.json, console run(s) {}",
                hardware::platform_of(hardware)
                    .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM),
                hardware["library"].as_str().unwrap_or(""),
                runs.collect::<Vec<_>>().join(", ")
            )
        };
        let sized_by: Vec<&str> = size.runs.iter().map(|r| r.as_ref()).collect();
        let console = cited(&sized_by);
        let mut size = json!(size);
        size["console"] = json!(console);
        let rec = &mut doc["structures"][key];
        // The image's own write extent stays beside the console's exact one, so both can be shown
        // (ps4-abi doc-5 §7.3). The image's access extent stays as it is: another measurement (ps4-abi ABI-151).
        if rec["write_extent"].is_object() {
            rec["image_write_extent"] = rec["write_extent"].clone();
        }
        rec["write_extent"] = size;
        rec["console_written"] = json!(sized.written.unwrap_or_default());
        if !sized.known.is_empty() {
            // Each by the runs that returned its values, which need not be all that sized it.
            let known = sized.known.iter().cloned().map(|mut known| {
                let mut runs: Vec<&str> = known.values.iter().map(|v| v.run.as_str()).collect();
                runs.dedup();
                known.console = Some(cited(&runs));
                known
            });
            rec[hardware::KNOWN] = json!(known.collect::<Vec<_>>());
        }
        if let Some(c) = &sized.corroboration {
            rec["corroboration"] = json!(c);
        }
    }
    // A console's read floor, beside the layout the image measured: a floor on what the call reads,
    // never a size, so nothing checks against it; it is shown (ps4-abi doc-5 §7.3).
    for (key, hw) in hardware["read_floors"].as_object().into_iter().flatten() {
        if let Some(rec) = doc["structures"]
            .get_mut(key)
            .and_then(Value::as_object_mut)
        {
            if let Some(floor) = read::<hardware::ReadFloor>(hw).and_then(|r| r.floor) {
                rec.insert("console_read_floor".into(), json!(floor));
            }
        }
    }
    doc
}

/// The integer floor of `record` as FreeBSD's syscall table corroborates it (ps4-abi ABI-89, decision-28),
/// by atlas-format's rule.
pub fn corroborated_floor(record: &Function) -> Option<u64> {
    corroborated(record.arity.as_ref()?.floor.as_ref())
}

/// [`corroborated_floor`] of an integer floor read on its own.
pub fn corroborated(floor: Option<&Floor>) -> Option<u64> {
    Some(atlas_format::conventions::corroborated_floor(floor?))
}

// --- the return a measurement establishes (ps4-abi ABI-18, ABI-28, ABI-43) ------------------------------

/// The return the generator declares (atlas-generate), as a width or an address, and what it rests
/// on: the rule a names entry's return type is held to as well (ps4-abi ABI-97).
pub fn measured_return(record: &impl FunctionRecord) -> Option<(names::MeasuredReturn, String)> {
    use names::MeasuredReturn::{Address, Bits};
    let record = record.function();
    // The errno-wrapper template returns eax: its callee's result, or 0x80020000 | errno (ps4-abi ABI-43).
    if let Some(w) = record.errno_wrapper.clone() {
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
    let uses = record.return_use.as_ref();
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
        .and_then(|u| u.source.clone())
        .unwrap_or_else(|| "null".to_string());
    let returns = record.returns.as_ref();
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
    if uses.is_some_and(|u| u.address.saturating_mul(2) > total) {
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
        ([], Some(w)) => {
            // The summary is the strongest corpus's: another corpus's caller may read rax, and no
            // width is taken from it here.
            let readers = result_readers(&*record).len();
            let callers = match readers {
                0 => "no caller read rax".to_string(),
                n => format!(
                    "the callers whose use of rax is summed up did not read it, {n} call site(s) \
                     of another corpus did"
                ),
            };
            Some((
                Bits(w),
                format!(
                    "{callers}, and every ret the run reached follows a {w}-bit write by the \
                     function's own code (ABI-18)"
                ),
            ))
        }
        _ => None,
    }
}

/// ⚠ Laid over by [`corpus_overlay`], never in a measured/ file: per caller corpus, strongest
/// first, the call sites that read a function's result (atl-107.55), `{corpus, callers}`.
const READ_BY_CORPUS: &str = "result_read_by_corpus";

/// The call sites of `callers` whose first use of the result is a read of it (ps4-abi ABI-28), by
/// id; where `uses` counts reads and no site is listed with one, the summary's source instead, so a
/// read counted is never lost.
fn readers_in(callers: Option<&Value>, uses: Option<&ReturnUse>) -> Vec<String> {
    let sites: Vec<String> = callers
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|c| c["result_use"]["by"] == "read")
        .map(|c| c["id"].as_str().unwrap_or("an unnamed site").to_string())
        .collect();
    let counted = uses.is_some_and(|u| u.address > 0 || u.reads.values().any(|n| *n > 0));
    if sites.is_empty() && counted {
        let source = uses.and_then(|u| u.source.as_deref());
        return vec![source
            .unwrap_or("a caller the summary does not name")
            .into()];
    }
    sites
}

/// Every measured call site that reads the function's result after the call (ps4-abi ABI-28): the
/// system modules', then each caller corpus's laid over `record` ([`corpus_overlay`]), with its
/// corpus. ⚠ Empty says that no measured caller reads it, which is also so where none was measured.
pub fn result_readers(record: &impl FunctionRecord) -> Vec<String> {
    let record = record.function();
    let mut out: Vec<String> = Vec::new();
    let by_corpus = record.rest.get(READ_BY_CORPUS).and_then(Value::as_array);
    for c in by_corpus.into_iter().flatten() {
        let corpus = c["corpus"].as_str().unwrap_or("?");
        let sites = c["callers"].as_array().into_iter().flatten();
        out.extend(
            sites
                .filter_map(Value::as_str)
                .map(|s| format!("{s} (corpus {corpus})")),
        );
    }
    let callers = record.callers.clone().map(Value::Array);
    // A summary laid over from a corpus is that corpus's, listed above already.
    let uses = record.return_use.as_ref().filter(|_| out.is_empty());
    let mut own = readers_in(callers.as_ref(), uses);
    own.append(&mut out);
    own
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
