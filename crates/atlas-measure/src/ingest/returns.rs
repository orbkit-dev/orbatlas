// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The return: who last wrote rax at the ret that left the function (ps4-abi ABI-18).

use super::*;

/// The report's `returns` as records (ps4-abi ABI-18): only a `ret` inside the export's own extent is the
/// function's, since a jump into another function that then returns is a tail call. What was left
/// out, and why, is said in `not_established`.
pub(super) fn return_facts(record: &mut Value, report: &Value, address: u64, size: u64) {
    let parse = |v: &Value| v.as_str().and_then(atlas_format::conventions::address);
    let seen = report["returns"].as_array().cloned().unwrap_or_default();
    let mut kept = Vec::new();
    let mut outside = Vec::new();
    for r in &seen {
        let ret_at = &r["at"];
        let inside = parse(ret_at).is_some_and(|a| a >= address && a - address < size);
        if !inside {
            outside.push(ret_at.as_str().unwrap_or("?").to_string());
            continue;
        }
        let w = &r["writer"];
        let mut fact = match w["by"].as_str() {
            None => json!({"by": "none"}),
            Some("instruction") => json!({
                "by": "instruction", "at": w["at"], "bits": w["bits"], "source_bits": w["source_bits"],
            }),
            Some(by @ ("callee" | "emulated_call")) => json!({"by": by, "call_at": w["call_at"]}),
            Some(by) => json!({"by": by, "at": w["at"]}),
        };
        fact["ret_at"] = ret_at.clone();
        fact["import_value"] = json!(r["import"] == true);
        fact["thread_value"] = json!(r["thread"] == true);
        fact["method"] = json!(M_RETURN);
        fact["assumes"] = json!(A_RETURN);
        fact["task"] = json!(TASK_RETURN);
        kept.push(fact);
    }
    let returned = report["end"]["kind"] == "returned";
    let why = if !kept.is_empty() {
        None
    } else if !outside.is_empty() && size == 0 {
        Some(format!(
            "the run returned by the ret at {}, and the export's st_size is 0, so nothing bounds the \
             function to say whether that ret is its own or a tail callee's: no return is recorded",
            outside.join(", ")
        ))
    } else if !outside.is_empty() {
        Some(format!(
            "the run returned by the ret at {}, outside the export's st_size of {size:#x} bytes: the \
             function reached it by a tail call, and the value is the tail callee's",
            outside.join(", ")
        ))
    } else if returned {
        Some(
            "the run left the function by a jump to something the probe does not run, which it \
             answered as a call: a tail call, whose value is the tail callee's"
                .to_string(),
        )
    } else {
        Some(
            "the run did not return (see end), so no ret was reached and nothing was seen of what \
             the function returns"
                .to_string(),
        )
    };
    let width = kept.iter().any(|f| f["by"] == "instruction");
    if !kept.is_empty() {
        record["returns"] = Value::Array(kept);
    }
    match why {
        Some(why) => record["not_established"]["returns"] = json!(why),
        None if !width => {
            record["not_established"]["return_width"] = json!(
                "on the path the run took, the function's own code did not write rax after the \
                 last call, syscall or entry: what it returns is passed through or nothing, and \
                 its width is not measured"
            )
        }
        None => {}
    }
}
