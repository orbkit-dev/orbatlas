// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Declarations: a names/ declaration as a decomp prototype line.

use super::*;

/// The decomp line for `d` under the name decomp knows the function by, and what was substituted.
pub(super) fn prototype_line(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    enums: &Enums,
) -> Result<(String, Vec<String>), String> {
    prototype_line_as(d, name, structs, enums, true)
}

/// A names/ declaration's decomp line, with no constant set bound, by the type mapping of today
/// (`keep`) or of before ps4-abi ABI-166: what a test holds the two to, so that no function loses a
/// prototype it had (ps4-abi ABI-166's "never worse").
pub fn names_prototype(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    keep: bool,
) -> Result<(String, Vec<String>), String> {
    let enums = Enums {
        bindings: Vec::new(),
        names: Vec::new(),
        commands: BTreeMap::new(),
        values: BTreeMap::new(),
    };
    prototype_line_as(d, name, structs, &enums, keep)
}

pub(super) fn prototype_line_as(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    enums: &Enums,
    keep: bool,
) -> Result<(String, Vec<String>), String> {
    if !names::is_c_identifier(name) {
        return Err(format!(
            "decomp knows it as {name}, which its C parser cannot read"
        ));
    }
    let p = d
        .signature
        .clone()
        .ok_or_else(|| format!("`{}` could not be read back", d.text))?;
    let Some(params) = p.params else {
        return Err(format!(
            "`{}` leaves its arguments unspecified, and so says nothing decomp can use",
            d.text
        ));
    };
    let mut substituted = Vec::new();
    let mut map = |spelling: &str| -> Result<String, String> {
        let m = decomp_type_as(spelling, structs, keep)?;
        substituted.extend(m.substituted);
        Ok(m.text)
    };
    // ps4-abi ABI-165: a set bound to the return, where it is 4 bytes, as decomp's enums are.
    let returns = map(&p.returns)?;
    let returns = match enums.returns(name, &p.returns) {
        Some(e) if matches!(returns.as_str(), "int4" | "uint4" | "int32_t" | "uint32_t") => {
            e.to_string()
        }
        _ => returns,
    };
    let mut list = Vec::new();
    for (spelling, pname) in &enums.params(name, &params) {
        let ty = map(spelling)?;
        let pname = pname.as_deref().filter(|n| usable_name(n, structs));
        list.push(declare(&ty, pname));
    }
    if p.variadic {
        list.push("...".into());
    }
    if list.is_empty() {
        list.push("void".into());
    }
    Ok((
        format!("parse line extern {};", {
            let head = declare(&returns, Some(name));
            format!("{head}({})", list.join(", "))
        }),
        substituted,
    ))
}
