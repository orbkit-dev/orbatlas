// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The declarations a names document needs, shared by Save's check and header generation.

use super::*;
use crate::described::{has_signature, spacing_fault, types_named};

/// Declarations before a library's types and prototypes. Standard types use their standard
/// headers; every other spelling uses the pinned catalog's verified include policy.
pub fn header_declarations(
    names: &Map<String, Value>,
    headers: &dyn HeaderMembers,
) -> Result<String, Vec<Fault>> {
    let mut defined: BTreeSet<&str> = items(names, "structures")
        .iter()
        .filter_map(|s| s["structure"].as_str())
        .collect();
    defined.extend(
        items(names, "constants")
            .iter()
            .filter_map(|s| s["set"].as_str())
            .filter(|s| !is_c_identifier(s) || !headers.declares_type(s)),
    );
    let mut declarations = BTreeSet::new();
    let mut faults = Vec::new();
    each_type(names, |at, spelling| {
        // A prototype alone may spell a function pointer, each type of its signature declared as
        // any other is (atl-107.71).
        let signature = has_signature(spelling);
        let declared = if let Some(why) = spelling_fault(spelling) {
            Err(why)
        } else if signature && !at.starts_with("functions.") {
            Err("a function pointer is declared in a prototype alone".to_string())
        } else if !signature && at.ends_with(".returns") && spelling.contains('[') {
            Err("an array cannot be a function return type".to_string())
        } else {
            types_named(spelling).and_then(|types| {
                types
                    .iter()
                    .map(|t| {
                        type_declaration(t, &defined, headers).map_err(|why| {
                            if signature {
                                format!("`{t}`: {why}")
                            } else {
                                why
                            }
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
        };
        match declared {
            Ok(texts) => declarations.extend(texts.into_iter().filter(|t| !t.is_empty())),
            Err(why) => faults.push(undeclared(at, spelling, &why)),
        }
    });
    if faults.is_empty() {
        let mut includes = BTreeSet::new();
        let mut out = String::new();
        for declaration in declarations {
            for line in declaration.lines() {
                if !line.starts_with("#include <") || includes.insert(line.to_string()) {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        Ok(out)
    } else {
        Err(faults)
    }
}

fn undeclared(at: String, spelling: &str, why: &str) -> Fault {
    Fault {
        arguments: None,
        at,
        code: "undeclared-type",
        message: format!("{spelling:?} cannot be declared in a generated C and C++ header: {why}"),
    }
}

/// Why `spelling` is no type as it is written, whatever declares its words (atl-107.75): the white
/// space and control characters of [`spacing_fault`], and beyond its words, stars and `[N]` a type
/// has nothing, as in annotations/. Text past those would be a declaration of its own in a header.
/// A function pointer's signature is held to its own reader.
pub(crate) fn spelling_fault(spelling: &str) -> Option<String> {
    if let Some(why) = spacing_fault(spelling) {
        return Some(why.to_string());
    }
    (!has_signature(spelling) && !crate::annotations::is_type_spelling(spelling))
        .then(|| "a type is its words and stars, and `[N]` after them for an array".to_string())
}

/// The faults of [`header_declarations`] that the spelling of a type alone shows: what the check
/// says first, since what else it finds of such a type follows from it.
pub(super) fn misspelled(names: &Map<String, Value>) -> Vec<Fault> {
    let mut faults = Vec::new();
    each_type(names, |at, spelling| {
        if let Some(why) = spelling_fault(spelling) {
            faults.push(undeclared(at, spelling, &why));
        }
    });
    faults
}

/// Each type `names` spells, with where.
fn each_type(names: &Map<String, Value>, mut each: impl FnMut(String, &str)) {
    let mut check = |at: String, spelling: &Value| {
        if let Some(spelling) = spelling.as_str().filter(|s| !s.trim().is_empty()) {
            each(at, spelling);
        }
    };
    for (i, entry) in items(names, "functions").iter().enumerate() {
        let name = entry["function"]
            .as_str()
            .map_or_else(|| format!("[{i}]"), str::to_string);
        check(format!("functions.{name}.returns"), &entry["returns"]);
        for (p, param) in entry["params"].as_array().into_iter().flatten().enumerate() {
            check(format!("functions.{name}.params[{p}].type"), &param["type"]);
        }
    }
    for (i, entry) in items(names, "structures").iter().enumerate() {
        let name = entry["structure"]
            .as_str()
            .map_or_else(|| format!("[{i}]"), str::to_string);
        for (p, field) in entry["fields"].as_array().into_iter().flatten().enumerate() {
            check(
                format!("structures.{name}.fields[{p}].type"),
                &field["type"],
            );
        }
    }
    for section in ["objects", "bindings"] {
        for (i, entry) in items(names, section).iter().enumerate() {
            check(format!("{section}[{i}].type"), &entry["type"]);
        }
    }
}

fn type_declaration(
    spelling: &str,
    defined: &BTreeSet<&str>,
    headers: &dyn HeaderMembers,
) -> Result<String, String> {
    let (base, stars, tagged) = crate::described::type_base(spelling)
        .ok_or("a function pointer is declared by the types of its signature")?;
    if defined.contains(base.as_str()) {
        return Ok(String::new());
    }
    let standard = match base.as_str() {
        "bool" => Some("#ifndef __cplusplus\n#include <stdbool.h>\n#endif\n"),
        "_Bool" => Some("#ifdef __cplusplus\ntypedef bool _Bool;\n#endif\n"),
        "char16_t" => Some("#ifndef __cplusplus\n#include <uchar.h>\n#endif\n"),
        "size_t" | "ptrdiff_t" | "intptr_t" | "uintptr_t" => Some(""),
        name if crate::described::SCALARS.iter().any(|(s, _)| *s == name)
            && (!name.contains('_')
                || name.strip_prefix('u').unwrap_or(name).starts_with("int")) =>
        {
            Some("")
        }
        _ => None,
    };
    if let (false, Some(text)) = (tagged, standard) {
        return Ok(text.to_string());
    }
    let name = if tagged {
        let tag = if crate::described::words(spelling).starts_with("union ") {
            "union"
        } else {
            "struct"
        };
        format!("{tag} {base}")
    } else {
        base
    };
    headers.type_declaration(&name).or_else(|why| {
        // An explicitly tagged opaque pointer needs only a file-scope forward declaration.
        // A bare unknown name cannot be made into a typedef by guessing its tag or width.
        if tagged && stars > 0 && name.split_whitespace().nth(1).is_some_and(is_ident) {
            Ok(format!("{name};\n"))
        } else {
            Err(why)
        }
    })
}
