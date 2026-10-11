// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! libSceIme's measurement WRITTEN FOR THE TESTS (decision-22: a test about one entry reads no
//! entry of orbdata's): atlas-testkit's synthetic libSceIme.measured.json, the facts the test names
//! document's notes state with every address and sha256 invented, floors alone.
#![allow(dead_code)]

use serde_json::{json, Value};

/// The measurement, with each access named by the task that measured it and each extent's method
/// worded as the measuring code writes them: the generator prints both, and the file, written for
/// the names checker, leaves them short.
pub fn measured() -> Value {
    let path = atlas_testkit::synthetic("libSceIme.measured.json");
    let text = std::fs::read_to_string(&path).expect("the synthetic measurement");
    let mut doc: Value = serde_json::from_str(&text).expect("JSON");
    for s in doc["structures"]
        .as_object_mut()
        .expect("structures")
        .values_mut()
    {
        for (key, what) in [("write_extent", "written"), ("access_extent", "accessed")] {
            if s.get(key).is_some() {
                s[key]["method"] = json!(format!(
                    "{key} of the accesses above: the highest offset {what} plus the width of \
                     that access. An extent, not a sizeof"
                ));
            }
        }
        for a in s["accesses"].as_array_mut().into_iter().flatten() {
            if a.get("task").is_none() {
                a["task"] = json!("ABI-1");
            }
        }
    }
    doc
}
