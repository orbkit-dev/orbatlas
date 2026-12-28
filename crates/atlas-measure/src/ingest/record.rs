// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's record, and an image's place in the store.

use super::*;

/// The firmware and the console path of an image in the store, from its place (ps4-abi decision-32):
/// `.../ps4/firmware/11.00/system/common/lib/libkernel.sprx` is firmware `11.00` and
/// `/system/common/lib/libkernel.sprx`. Anywhere else, neither. Only what lies below the platform
/// is read, so where the store is never reaches a measurement.
pub fn placement(path: &Path) -> (Option<String>, Option<String>) {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let Some(at) = parts
        .windows(2)
        .rposition(|w| (w[0] == "ps4" || w[0] == "ps5") && w[1] == "firmware")
        .map(|at| at + 1)
    else {
        return (None, None);
    };
    let Some(firmware) = parts.get(at + 1).filter(|f| {
        f.split('.').count() == 2
            && f.split('.')
                .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    }) else {
        return (None, None);
    };
    let rest = &parts[at + 2..];
    if rest.is_empty() {
        return (None, None);
    }
    (Some(firmware.clone()), Some(format!("/{}", rest.join("/"))))
}

const M_LOADER_WORDS: &str =
    "the image's R_X86_64_DTPMOD64 relocations: at each address the loader \
    writes the number it gave the module, the first word of the pair __tls_get_addr finds a \
    thread-local variable by. No image says that number, so it is not applied: a run of a function \
    is ended before the instruction that reads such a word, and not_established.end says so. A \
    function that only passes the word's address to __tls_get_addr, an import, runs on, and what \
    comes back is the import's";

/// The words of the image only the loader knows (atl-107.79); `None` where there are none.
pub(super) fn loader_words_record(module: &Module) -> Option<Value> {
    let words = atlas_image::sce::loader_words(module);
    (!words.is_empty()).then(|| {
        json!({
            "addresses": words.iter().map(|w| format!("{w:#x}")).collect::<Vec<_>>(),
            "method": M_LOADER_WORDS,
            "task": "atl-107.79",
        })
    })
}

pub(super) fn function_record(
    nid: &str,
    library: &str,
    address: u64,
    report: &Value,
    import_return: &str,
    verdict: Option<&variadic::Scan>,
) -> Value {
    let mut ne = Map::new();
    ne.insert("ceiling".into(), json!(NE_CEILING));
    ne.insert("fields".into(), json!(NE_FIELDS));
    ne.insert(
        "import_return_modes".into(),
        json!(format!(
            "only import_call_returns={import_return} was run, so nothing here has been diffed \
             across the other mode. A value that depends on which arm a call through an import \
             returned is not distinguished from one that does not"
        )),
    );
    let unseen = &report["not_established"]["int_registers_unseen"];
    if unseen.as_array().is_some_and(|u| !u.is_empty()) {
        ne.insert("int_registers_unseen".into(), unseen.clone());
        ne.insert(
            "note_registers".into(),
            report["not_established"]["note_registers"].clone(),
        );
    }
    let float_highest = report["floats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a["index"].as_u64())
        .max();
    let float_arity = float_highest.map(|h| {
        json!({"floor": {
            "value": h + 1,
            "source": format!("the callee itself at {address:#x}"),
            "assumes": A_FLOAT_FLOOR,
            "method": M_FLOAT_FLOOR,
            "task": TASK_FLOATS,
        }})
    });
    if float_highest.is_none() {
        ne.insert("float_arguments".into(), json!(NE_FLOATS));
    }
    let forwarded = &report["floats_forwarded"];
    if forwarded.as_array().is_some_and(|f| !f.is_empty()) {
        ne.insert("float_registers_forwarded".into(), forwarded.clone());
        ne.insert("note_float_forwarded".into(), json!(NE_FLOATS_FORWARDED));
    }
    ne.insert("float_ceiling".into(), json!(NE_FLOAT_CEILING));
    let end = &report["end"];
    if end["kind"] == "unapplied_relocation_read" {
        let reads = match end["word"].as_str() {
            Some(word) => format!("which reads the word at {word}"),
            None => "whose reads are not known, so that it may read a word of image.loader_words"
                .to_string(),
        };
        ne.insert(
            "end".into(),
            json!(format!(
                "the run was ended before the instruction at {}, {reads}: the \
                 loader writes there the number it gave the module, by which __tls_get_addr finds \
                 its thread-local variables, and no image says it (R_X86_64_DTPMOD64). Nothing past \
                 that point was reached, so every absence below is also bounded by where the run \
                 stopped, and nothing here rests on that word",
                end["at"].as_str().unwrap_or("?"),
            )),
        );
    } else if end["kind"] != "returned" {
        let at = [&end["at"], &end["addr"]]
            .into_iter()
            .find_map(|v| v.as_str())
            .unwrap_or("an address the report names");
        ne.insert(
            "end".into(),
            json!(format!(
                "the run did not return: it ended {} at {at}. Nothing past that point was \
                 reached, so every absence below is also bounded by where the run stopped",
                end["kind"].as_str().unwrap_or("somewhere")
            )),
        );
    }
    let sizes = report["static_sizes"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !sizes.is_empty() {
        let listed: Vec<String> = sizes
            .iter()
            .map(|s| {
                format!(
                    "arg{} size {} width {} at {}",
                    s["arg"],
                    s["size"],
                    s["width"],
                    s["at"].as_str().unwrap_or("?")
                )
            })
            .collect();
        ne.insert(
            "static_size_pattern".into(),
            json!(format!(
                "sigprobe reported a size read out of the instruction stream rather than watched \
                 happening ({}). This schema carries observed extents only, and plan.md records \
                 that a callee validating a size field is not how this API is built: 0 of 56 in \
                 libSceIme",
                listed.join("; ")
            )),
        );
    }

    let mut record = Map::new();
    if let Some(f) = float_arity {
        record.insert("float_arity".into(), f);
    }
    record.insert("nid".into(), json!(nid));
    record.insert("library".into(), json!(library));
    record.insert("address".into(), json!(format!("{address:#x}")));
    // No ceiling is taken here at all, so the question of a first call does not arise.
    record.insert(
        "assumptions".into(),
        json!({"import_call_returns": import_return, "ceiling_from_first_call": null}),
    );
    match verdict {
        None => {
            ne.insert("variadic".into(), json!(NE_VARIADIC));
        }
        Some(scan) => {
            let (mut v, limits) = variadic::measured_record(scan);
            v.insert("task".into(), json!(TASK_VARIADIC));
            record.insert("variadic".into(), Value::Object(v));
            for (key, text) in limits {
                ne.insert(key.into(), json!(text));
            }
        }
    }
    let via_syscall = report["ints"].as_array().into_iter().flatten().any(|a| {
        a["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["kind"] == "passed_to_syscall")
    });
    if report["arity"]["kind"] == "at_least" {
        let mut floor = json!({
            "value": report["arity"]["value"],
            "source": format!("the callee itself at {address:#x}"),
            "assumes": if via_syscall { A_FLOOR_KERNEL } else { A_FLOOR },
            "method": M_FLOOR,
            "task": TASK,
        });
        if let Some(table) = kernel_table_fact(report) {
            floor["kernel_table"] = table;
        }
        if let Some(memory) = through_memory_fact(report, 0) {
            floor["through_memory"] = memory;
        }
        if let Some(operands) = through_operands_fact(report, 0) {
            floor["through_operands"] = operands;
        }
        record.insert("arity".into(), json!({ "floor": floor }));
    } else {
        ne.insert("arity".into(), json!(NE_ARITY));
    }

    let ints = report["ints"].as_array().cloned().unwrap_or_default();
    let observed = || ints.iter().filter(|a| a["observed"] == true);
    let mut widths: Vec<&Value> = observed().filter(|a| !a["bits"].is_null()).collect();
    widths.sort_by_key(|a| a["index"].as_u64());
    let widths: Vec<Value> = widths
        .into_iter()
        .map(
            |a| json!({"position": a["index"], "bits": a["bits"], "method": M_WIDTH, "task": TASK}),
        )
        .collect();
    if !widths.is_empty() {
        record.insert("widths".into(), Value::Array(widths));
    }
    let mut classes: Vec<&Value> = observed().filter(|a| a["class"] != "unknown").collect();
    classes.sort_by_key(|a| a["index"].as_u64());
    let classes: Vec<Value> = classes
        .into_iter()
        .map(|a| {
            json!({"position": a["index"], "class": a["class"], "method": M_CLASS, "task": TASK})
        })
        .collect();
    if !classes.is_empty() {
        record.insert("classes".into(), Value::Array(classes));
    }
    stack_floor(&mut record, &mut ne, report, address);
    record.insert("not_established".into(), Value::Object(ne));
    Value::Object(record)
}
