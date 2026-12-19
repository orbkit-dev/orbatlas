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
    let enums = Enums::default();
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
    if p.returns.contains('[') {
        return Err(format!(
            "`{}` is an array, which cannot be a function return type",
            p.returns
        ));
    }
    let mut substituted = Vec::new();
    let mut map = |spelling: &str| -> Result<String, String> {
        let m = decomp_type_as(spelling, structs, keep)?;
        substituted.extend(m.substituted);
        Ok(m.text)
    };
    // ps4-abi ABI-165: a set bound to the return, where it is as wide as the enum (ATL-90).
    let returns = map(&p.returns)?;
    let returns = match enums.returns(name, &p.returns) {
        Some(e) if enums.fits(e, &p.returns) => e.to_string(),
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

/// A chosen declaration uses the same pinned header catalog as libc's types. Only a
/// successfully resolved type is added: an unknown pointer keeps the mapper's explicit
/// substitution, so submission can refuse it. The original declaration stays untouched.
pub(super) fn prototype_with_headers(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    carrier: &mut Carrier<'_>,
    naming: &Naming<'_>,
) -> Result<(String, Vec<String>, Vec<String>), String> {
    let mut mapped = d.clone();
    let known = structs;
    let mut structs = known.clone();
    let mut commands = Vec::new();
    if let Some(signature) = &mut mapped.signature {
        if signature.returns.contains('[') {
            return Err(format!(
                "`{}` is an array, which cannot be a function return type",
                signature.returns
            ));
        }
        for (tree, _) in naming.syscalls {
            carrier.prefetch(
                tree,
                std::iter::once(signature.returns.as_str())
                    .chain(signature.params.iter().flatten().map(|(ty, _)| ty.as_str())),
            );
        }
        for spelling in std::iter::once(&mut signature.returns)
            .chain(signature.params.iter_mut().flatten().map(|(ty, _)| ty))
        {
            // Only parameters can be arrays; resolve their decayed element pointer.
            let decayed = spelling
                .split_once('[')
                .map(|(base, _)| format!("{base} *"));
            let lookup = decayed.as_deref().unwrap_or(spelling);
            // A header type carried for another position does not prove this tag kind.
            if decomp_type_as(lookup, known, true).is_ok_and(|m| m.substituted.is_none()) {
                continue;
            }
            let mut unresolved = None;
            for (tree, _) in naming.syscalls {
                match carrier.resolve(tree, lookup) {
                    Ok((ty, lines, _)) => {
                        if let Some((base, _, _)) = atlas_choices::described::type_base(&ty) {
                            structs.insert(base);
                        }
                        commands.extend(lines);
                        *spelling = ty;
                        unresolved = None;
                        break;
                    }
                    Err(why) => unresolved = Some(why),
                }
            }
            if let Some(why) = unresolved
                .filter(|_| atlas_choices::described::words(spelling).starts_with("union "))
            {
                return Err(why);
            }
        }
    }
    let (line, substituted) = prototype_line(&mapped, name, &structs, &carrier.enums)?;
    Ok((line, commands, substituted))
}
