// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Test support shared by the abi-session integration tests.

#![allow(dead_code)]

use std::path::Path;

use serde_json::{json, Value};

/// libSceIme's functions whose names entries carry a fixed list resting on a floor alone.
pub const IME_FIXED: &[&str] = &["WmYDzdC4EHI", "RPydv-Jr1bc", "ziPDcIjO0Vk"];

/// The measured file at `path` rewritten with each of `nids`' integer ceiling at its floor, and its
/// float and stack ceilings at 0: bounds a test writes so a fixed list is exact rather than pending
/// (ps4-abi ABI-97, option D). ⚠ A scratch copy only, never under measured/.
pub fn plant_exact(path: &Path, nids: &[&str]) {
    let mut doc: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the measured copy"))
            .expect("JSON");
    for nid in nids {
        let record = &mut doc["functions"][*nid];
        let bound = |value: Value| {
            json!({"value": value, "callers": ["test.sprx:fn_0:0x0"],
                   "source": "a ceiling written for a test", "assumes": "nothing: a test wrote it",
                   "method": "written by hand", "task": "ABI-97"})
        };
        record["arity"]["ceiling"] = bound(record["arity"]["floor"]["value"].clone());
        record["float_arity"] = json!({"ceiling": bound(json!(0))});
        record["stack_arity"] = json!({"ceiling": bound(json!(0))});
    }
    std::fs::write(path, doc.to_string()).expect("write");
}

/// `<dir>/measured`: the repository's measured/ by links, but libSceIme.json a copy with
/// [`IME_FIXED`]'s bounds planted, so the test names document's fixed lists are exact. Every other
/// library opens as it is.
pub fn exact_measured(root: &Path, dir: &Path) -> std::path::PathBuf {
    let out = dir.join("measured");
    std::fs::create_dir_all(&out).expect("mkdir");
    for entry in std::fs::read_dir(root.join("measured"))
        .expect("measured/")
        .flatten()
    {
        let name = entry.file_name();
        if name == "libSceIme.json" {
            continue;
        }
        std::os::unix::fs::symlink(entry.path(), out.join(&name)).expect("link");
    }
    let ime = out.join("libSceIme.json");
    std::fs::copy(root.join("measured/libSceIme.json"), &ime).expect("copy");
    plant_exact(&ime, IME_FIXED);
    out
}
