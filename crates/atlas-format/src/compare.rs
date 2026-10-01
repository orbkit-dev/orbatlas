// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Two measurements of one library side by side (ps4-abi decision-29 §7, ABI-120; orbatlas decision-9): per function
//! and per layout, every fact atlas-shared's `facts` compares that differs between them. The
//! workbench's compare shows these; nothing here is written.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Per NID, every way function `nid` differs between `a` and `b` (each a library's measurement,
/// named `a_is` and `b_is` in the text): exported in one only, or a fact
/// [`atlas_shared::facts::facts`] compares measured otherwise. Functions alike are left out.
pub fn functions(a: &Value, b: &Value, a_is: &str, b_is: &str) -> BTreeMap<String, Vec<String>> {
    let nids: BTreeSet<&String> = [a, b]
        .iter()
        .flat_map(|d| {
            d["functions"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(n, _)| n)
        })
        .collect();
    let mut out = BTreeMap::new();
    for nid in nids {
        let (ra, rb) = (&a["functions"][nid], &b["functions"][nid]);
        let mut what = Vec::new();
        match (ra.is_null(), rb.is_null()) {
            (false, true) => what.push(format!("exported at {a_is}, absent at {b_is}")),
            (true, false) => what.push(format!("absent at {a_is}, exported at {b_is}")),
            _ => {
                let (fa, fb) = (
                    atlas_shared::facts::facts(ra),
                    atlas_shared::facts::facts(rb),
                );
                // Only a fact both measured can differ (atlas_measure::gates::measured_differ).
                for (k, x) in &fa {
                    if let Some(y) = fb.get(k).filter(|y| *y != x) {
                        what.push(format!("{k}: {x} at {a_is}, {y} at {b_is}"));
                    }
                }
            }
        }
        if !what.is_empty() {
            out.insert(nid.clone(), what);
        }
    }
    out
}

/// Per layout key, every way it differs between `a` and `b`: measured in one only, or its size,
/// holes or extents otherwise.
pub fn layouts(a: &Value, b: &Value, a_is: &str, b_is: &str) -> BTreeMap<String, Vec<String>> {
    let keys: BTreeSet<&String> = [a, b]
        .iter()
        .flat_map(|d| {
            d["structures"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k)
        })
        .collect();
    let mut out = BTreeMap::new();
    for key in keys {
        let (la, lb) = (&a["structures"][key], &b["structures"][key]);
        let mut what = Vec::new();
        match (la.is_null(), lb.is_null()) {
            (false, true) => what.push(format!("measured at {a_is}, not at {b_is}")),
            (true, false) => what.push(format!("not measured at {a_is}, measured at {b_is}")),
            _ => {
                let (fa, fb) = (
                    atlas_shared::facts::layout(la),
                    atlas_shared::facts::layout(lb),
                );
                for (k, x) in &fa {
                    if let Some(y) = fb.get(k).filter(|y| *y != x) {
                        what.push(format!("{k}: {x} at {a_is}, {y} at {b_is}"));
                    }
                }
            }
        }
        if !what.is_empty() {
            out.insert(key.clone(), what);
        }
    }
    out
}
