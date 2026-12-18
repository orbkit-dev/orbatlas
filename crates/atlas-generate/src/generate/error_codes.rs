// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25: Sony's error codes a library's functions return, each named by Sony's image, as a
//! `#define` of its value in the library's header. Only a code an entry of this header's functions
//! holds with a name is written (never the table): by name, once, a code several functions return
//! naming each of them. The name's source is on its line, as a set's value's is. What would make
//! two definitions of one name (a name of two values, a value of two names, a name the header
//! writes already or a pinned FreeBSD header `#define`s) is refused by the check before this is
//! written (`error-name-conflict`, `freebsd-name`).

use super::*;

/// The section's heading.
const HEADING: &str =
    "/* --- error codes ------------------------------------------------------------- */";

/// The header's error codes: every named error of `functions` (the entries the header declares),
/// as a `#define` of its value, by name. Empty where none is named.
pub fn error_codes_section(functions: &[&Value], names_path: &str) -> Vec<String> {
    // name -> (value, the functions returning it, the source's words)
    let mut codes: BTreeMap<String, (u32, Vec<String>, String)> = BTreeMap::new();
    for entry in functions {
        let Some(function) = entry["function"].as_str() else {
            continue;
        };
        for e in entry["errors"].as_array().into_iter().flatten() {
            let (Some(name), Some(value)) = (
                e["name"].as_str(),
                e["code"].as_str().and_then(names::error_value),
            ) else {
                continue;
            };
            let said = e["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| {
                    s["for"]
                        .as_array()
                        .is_some_and(|parts| parts.iter().any(|p| p == "name"))
                })
                .map(names::describe_published_source)
                .collect::<Vec<_>>()
                .join("; ");
            let code = codes
                .entry(name.to_string())
                .or_insert_with(|| (value, Vec::new(), said));
            if !code.1.iter().any(|f| f == function) {
                code.1.push(function.to_string());
            }
        }
    }
    if codes.is_empty() {
        return Vec::new();
    }
    let mut out = vec![HEADING.to_string(), String::new()];
    out.extend(comment(&format!(
        "Sony's error codes the functions of {names_path} return, each by the name Sony's image \
         gives it, or a reading where its table has no code (decision-25 amended): only the codes an entry lists, never Sony's table."
    )));
    let width = codes.keys().map(String::len).max().unwrap_or(0);
    for (name, (value, functions, said)) in &codes {
        out.push(format!(
            "#define {name:width$} 0x{value:08x} /* {}; {said} */",
            functions.join(", ")
        ));
    }
    out.push(String::new());
    out
}
