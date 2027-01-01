// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Declarations: a names/ declaration as a decomp prototype line.

use super::*;
use atlas_choices::described::{
    array_of_incomplete, has_signature, spaced, types_named, FunctionPointer,
};

/// A chosen declaration after the prototype generator's complete type mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPrototype {
    pub line: Result<String, String>,
    pub substituted: Vec<String>,
    pub types: PrototypeTypes,
}

/// The decomp line for `d` under the name decomp knows the function by, and what was substituted.
pub(super) fn prototype_line(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    enums: &Enums,
) -> Result<ResolvedPrototype, String> {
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
    let resolved = prototype_line_as(d, name, structs, &enums, keep)?;
    Ok((resolved.line?, resolved.substituted))
}

pub(super) fn prototype_line_as(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    enums: &Enums,
    keep: bool,
) -> Result<ResolvedPrototype, String> {
    if !names::is_c_identifier(name) {
        return Err(format!(
            "decomp knows it as {name}, which its C parser cannot read"
        ));
    }
    let p = d
        .signature
        .clone()
        .ok_or_else(|| format!("`{}` could not be read back", d.text))?;
    if !has_signature(&p.returns) && p.returns.contains('[') {
        return Err(format!(
            "`{}` is an array, which cannot be a function return type",
            p.returns
        ));
    }
    let mut substituted = Vec::new();
    let mut map = |spelling: &str, parameter: bool| {
        let m = decomp_type_as(spelling, structs, keep)?;
        substituted.extend(m.substituted.clone());
        // Array decay is expected for a parameter. Retain the element's mapping too,
        // so an unknown element's fallback cannot be mistaken for an applied type.
        let array = spelling
            .split_once('[')
            .filter(|_| parameter && !has_signature(spelling))
            .filter(|_| !array_of_incomplete(spelling, structs));
        if let Some((base, _)) = array {
            decomp_type_as(&format!("{base} *"), structs, keep)
        } else {
            Ok(m)
        }
    };
    // ps4-abi ABI-165: a set bound to the return, where it is as wide as the enum (ATL-90).
    let mut returns = map(&p.returns, false)?;
    if let Some(e) = enums
        .returns(name, &p.returns)
        .filter(|e| enums.fits(e, &p.returns))
    {
        returns.text = e.to_string();
    }
    let mut list = Vec::new();
    let mut mapped_params = Vec::new();
    for (spelling, pname) in &enums.params(name, p.params.as_deref().unwrap_or_default()) {
        let ty = map(spelling, true)?;
        let pname = pname.as_deref().filter(|n| usable_name(n, structs));
        list.push(declare(&ty.text, pname));
        mapped_params.push(ty);
    }
    if p.variadic {
        list.push("...".into());
    }
    if list.is_empty() {
        list.push("void".into());
    }
    Ok(ResolvedPrototype {
        line: if p.params.is_some() {
            Ok(format!("parse line extern {};", {
                let head = declare(&returns.text, Some(name));
                format!("{head}({})", list.join(", "))
            }))
        } else {
            Err(format!(
                "`{}` leaves its arguments unspecified, and so says nothing decomp can use",
                d.text
            ))
        },
        substituted,
        types: PrototypeTypes {
            returns,
            params: mapped_params,
        },
    })
}

/// Whether decomp knows `ty` with no header's help.
fn told_as_it_is(ty: &str, known: &BTreeSet<String>) -> bool {
    decomp_type_as(ty, known, true).is_ok_and(|m| m.unknown.is_none())
}

/// A chosen declaration uses the same pinned header catalog as libc's types. Only a
/// successfully resolved type is added: an unknown pointer keeps the mapper's explicit
/// substitution, so submission can refuse it. The original declaration stays untouched.
pub fn resolve_prototype(
    d: &Declared,
    name: &str,
    structs: &BTreeSet<String>,
    carrier: &mut Carrier<'_>,
    naming: &Naming<'_>,
) -> Result<(ResolvedPrototype, Vec<String>), String> {
    let mut mapped = d.clone();
    let known = structs;
    let mut structs = known.clone();
    let mut commands = Vec::new();
    // The types inside function pointers the headers give: decomp keeps no signature, so nothing
    // of them is sent, and each is only told from one nobody declares.
    let mut inner: BTreeSet<String> = BTreeSet::new();
    if let Some(signature) = &mut mapped.signature {
        // Before a header is asked for it by its words: a bad spelling is answered as one.
        let params = signature.params.iter().flatten().map(|(ty, _)| ty);
        for ty in std::iter::once(&signature.returns).chain(params) {
            spaced(ty)?;
        }
        if !has_signature(&signature.returns) && signature.returns.contains('[') {
            return Err(format!(
                "`{}` is an array, which cannot be a function return type",
                signature.returns
            ));
        }
        for (tree, _) in naming.syscalls {
            let named: Vec<String> = std::iter::once(&signature.returns)
                .chain(signature.params.iter().flatten().map(|(ty, _)| ty))
                .flat_map(|ty| types_named(ty).unwrap_or_default())
                .collect();
            carrier.prefetch(tree, named.iter().map(String::as_str));
        }
        for spelling in std::iter::once(&mut signature.returns)
            .chain(signature.params.iter_mut().flatten().map(|(ty, _)| ty))
        {
            if has_signature(spelling) {
                for ty in types_named(spelling).unwrap_or_default() {
                    let mut trees = naming.syscalls.iter();
                    if !told_as_it_is(&ty, known)
                        && trees.any(|(tree, _)| carrier.resolve(tree, &ty).is_ok())
                    {
                        inner.insert(ty);
                    }
                }
                continue;
            }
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
    let mut resolved = prototype_line(&mapped, name, &structs, &carrier.enums)?;
    if let Some(signature) = &mapped.signature {
        let params = signature.params.iter().flatten().map(|(ty, _)| ty);
        for (ty, told) in std::iter::once(&signature.returns)
            .chain(params)
            .zip(std::iter::once(&mut resolved.types.returns).chain(&mut resolved.types.params))
        {
            if let Ok(f) = FunctionPointer::read(ty) {
                // A type carried for another position proves nothing here either.
                told.unknown = f
                    .types
                    .into_iter()
                    .find(|t| !inner.contains(t) && !told_as_it_is(t, known));
            }
        }
    }
    Ok((resolved, commands))
}
