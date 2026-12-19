// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The declarations a names document needs, shared by Save's check and header generation.

use super::*;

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
            .filter(|s| !headers.declares_type(s)),
    );
    let mut declarations = BTreeSet::new();
    let mut faults = Vec::new();
    let mut check = |at: String, spelling: &Value| {
        let Some(spelling) = spelling.as_str().filter(|s| !s.trim().is_empty()) else {
            return;
        };
        let declaration = if at.ends_with(".returns") && spelling.contains('[') {
            Err("an array cannot be a function return type".to_string())
        } else {
            type_declaration(spelling, &defined, headers)
        };
        match declaration {
            Ok(text) if !text.is_empty() => {
                declarations.insert(text);
            }
            Ok(_) => (),
            Err(why) => faults.push(Fault {
                arguments: None,
                at,
                code: "undeclared-type",
                message: format!(
                    "{spelling:?} cannot be declared in a generated C and C++ header: {why}"
                ),
            }),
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

fn type_declaration(
    spelling: &str,
    defined: &BTreeSet<&str>,
    headers: &dyn HeaderMembers,
) -> Result<String, String> {
    let (base, stars, tagged) = crate::described::type_base(spelling)
        .ok_or("function pointer declarations are not supported")?;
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
