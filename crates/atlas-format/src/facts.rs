// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What is compared of one function, or of one layout, between two measurements of it, and how a
//! difference is worded: two firmwares' roots (ps4-abi decision-29 §3), two versions side by side
//! (atlas-generate's compare), two images of one library (ps4-abi ABI-149, atlas-measure's images). One rule
//! for all of them, in atlas-format because atlas-choices and atlas-measure both hold to it
//! (decision-8).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use crate::measured::{FunctionRecord, StructureRecord};

/// What is compared of one function between two versions: each measured fact, without the method and
/// provenance that travel with it, as JSON writes it. Only a fact both versions measured can differ,
/// so a class or a width is keyed by its position: a run that saw fewer positions contradicts
/// nothing.
pub fn facts(record: &impl FunctionRecord) -> BTreeMap<String, String> {
    let record = record.function();
    let mut out = BTreeMap::new();
    let mut put = |key: &str, v: Value| {
        if !v.is_null() {
            out.insert(key.to_string(), v.to_string());
        }
    };
    let floor = |b: &Option<crate::measured::Bounds>| {
        json!(b.as_ref().and_then(|b| b.floor.as_ref()).map(|f| f.value))
    };
    let ceiling = |b: &Option<crate::measured::Bounds>| {
        json!(b.as_ref().and_then(|b| b.ceiling.as_ref()).map(|c| c.value))
    };
    put("arity floor", floor(&record.arity));
    put("arity ceiling", ceiling(&record.arity));
    put("float arity floor", floor(&record.float_arity));
    put("float arity ceiling", ceiling(&record.float_arity));
    put("variadic", json!(record.variadic.as_ref().map(|v| v.value)));
    for c in record.classes.iter().flatten() {
        put(&format!("classes[{}]", c.position), json!(c.class));
    }
    for w in record.widths.iter().flatten() {
        put(&format!("widths[{}]", w.position), json!(w.bits));
    }
    // A return's class is no typed field; where a file writes one, it is compared as written.
    put(
        "returns",
        json!(record.returns.as_ref().map(|rs| rs
            .iter()
            .map(|r| json!([r.bits, r.rest.get("class")]))
            .collect::<Vec<_>>())),
    );
    put(
        "syscalls",
        json!(record
            .syscalls
            .as_ref()
            .map(|ss| ss.iter().map(|s| json!([s.nr])).collect::<Vec<_>>())),
    );
    put(
        "stub calls",
        json!(record
            .stub_calls
            .as_ref()
            .map(|s| s.calls.iter().map(|c| c.nr).collect::<Vec<_>>())),
    );
    put(
        "syscall stub",
        json!(record.syscall_stub.as_ref().map(|s| s.nr)),
    );
    // The SDK gates on the run, by threshold (ps4-abi ABI-112): whether gates differ between firmwares is
    // open (ps4-abi decision-29 §9), and a difference is recorded, not assumed away.
    put(
        "sdk gates",
        json!(record.sdk_gates.as_ref().map(|g| g
            .gates
            .iter()
            .map(|g| g.threshold.as_str())
            .collect::<Vec<_>>())),
    );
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
pub fn layout(layout: &impl StructureRecord) -> BTreeMap<String, String> {
    let layout = layout.structure();
    let mut out = BTreeMap::new();
    for (extent, e) in [
        ("write_extent", &layout.write_extent),
        ("access_extent", &layout.access_extent),
    ] {
        if let Some(e) = e {
            out.insert(extent.to_string(), e.bytes.to_string());
        }
    }
    let holes: Vec<String> = layout
        .holes
        .iter()
        .map(|h| format!("+{}..{} bytes", h.offset, h.bytes))
        .collect();
    out.insert("holes".to_string(), format!("[{}]", holes.join(", ")));
    let extents: BTreeSet<String> = layout
        .accesses
        .iter()
        .map(|x| format!("+{} {} bytes", x.offset, x.width))
        .collect();
    out.insert(
        "extents".to_string(),
        format!("[{}]", extents.into_iter().collect::<Vec<_>>().join(", ")),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stub(nr: Option<u64>) -> Value {
        match nr {
            Some(nr) => json!({"syscall_stub": {"nr": nr, "method": "read", "task": "ATL-68"}}),
            None => json!({}),
        }
    }

    /// ATL-68: two measurements whose stubs make different syscalls differ, and say so. The
    /// controls: the same number is no difference, nor is a stub one side did not read.
    #[test]
    fn a_syscall_stub_of_another_number_is_a_difference() {
        let differ = |a, b| differences(&facts(&stub(a)), &facts(&stub(b)));
        assert_eq!(
            vec!["syscall stub 21 (declared: 20)".to_string()],
            differ(Some(20), Some(21))
        );
        assert!(differ(Some(20), Some(20)).is_empty());
        assert!(differ(Some(20), None).is_empty());
        assert!(differ(None, Some(20)).is_empty());
    }
}
