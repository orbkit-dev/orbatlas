// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-33: each `see_also` of a names file names a function the headers declare or a page in a
//! pinned FreeBSD tree. The file alone holds the shape ([`crate::names`]); this holds the target.

use serde_json::{Map, Value};

use atlas_external::freebsd_doc::Docs;

use crate::names;

/// The manual section Sony's functions are declared in.
pub const SECTION: &str = "3";

/// Each `see_also` of `names_doc` that names neither a declared function (`declared`, in section 3)
/// nor a FreeBSD page in a pinned tree (`docs`), as a fault (ps4-abi decision-33).
pub fn see_also_faults(
    names_doc: &Map<String, Value>,
    declared: &dyn Fn(&str) -> bool,
    docs: &Docs,
) -> Vec<names::Fault> {
    let mut out = Vec::new();
    for entry in names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let function = entry["function"].as_str().unwrap_or("?");
        for (i, s) in entry["see_also"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            let Some((name, section)) = s.as_str().and_then(atlas_external::page_ref) else {
                continue; // names::check reports the shape.
            };
            if let Some(message) =
                see_also_fault(name, section, declared, &|n, s| docs.has_page(n, s))
            {
                out.push(names::Fault {
                    at: format!("functions.{function}.see_also[{i}]"),
                    code: "bad-see-also",
                    message,
                });
            }
        }
    }
    out
}

/// Why `name(section)` may not be a `see_also`, or `None`: it names a function the headers declare
/// (`declared`, in section 3) or a page in a pinned FreeBSD tree (`has_page`), ps4-abi decision-33. The one
/// rule [`see_also_faults`] holds a file to and abi-session holds an edit to.
pub fn see_also_fault(
    name: &str,
    section: &str,
    declared: &dyn Fn(&str) -> bool,
    has_page: &dyn Fn(&str, &str) -> bool,
) -> Option<String> {
    let ours = section == SECTION && declared(name);
    (!ours && !has_page(name, section)).then(|| {
        format!(
            "{name}({section}) is neither a function the headers declare nor a page in a FreeBSD \
             tree pins.toml pins (decision-33)"
        )
    })
}

/// Whether any function of `names_doc` has a `see_also`: only then does `check` read what one may
/// name (ps4-abi decision-33).
pub fn has_see_also(names_doc: &Map<String, Value>) -> bool {
    names_doc
        .get("functions")
        .and_then(Value::as_array)
        .is_some_and(|fs| fs.iter().any(|f| f.get("see_also").is_some()))
}
