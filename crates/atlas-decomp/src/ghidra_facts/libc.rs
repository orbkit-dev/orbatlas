// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! libc's prototypes (ps4-abi ABI-159): a page's declaration carried as decomp's, its types resolved in
//! the pinned trees by [`Carrier`] ([`atlas_choices::described`]).

use super::*;

/// The decomp line for libc's declaration `d` under `name` ([`Carrier::line`]), the commands it
/// needs first, and what was substituted.
pub(super) fn libc_line(
    d: &LibcDeclaration,
    name: &str,
    carrier: &mut Carrier,
) -> Result<(String, Vec<String>, Vec<String>), String> {
    let returns = d
        .returns
        .as_deref()
        .ok_or("the page gives no return type")?;
    let params = carrier.enums.params(name, &d.params);
    // ps4-abi ABI-165: a set bound to what it returns, where that is a 4-byte int, as decomp's enums are.
    let returns = match carrier.enums.returns(name, returns) {
        Some(e) if matches!(returns, "int" | "int32_t" | "unsigned int" | "uint32_t") => {
            e.to_string()
        }
        _ => returns.to_string(),
    };
    carrier.line(&d.tree, name, &returns, &params, d.variadic, false)
}

/// libc's declaration of the first of `nids` any library measures, as libc-report's verdict gives it
/// ([`LibcPages::declared`]); `None` for a function no pinned page makes libc's.
pub(super) fn libc_of(
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    name: &str,
    pages: &dyn LibcPages,
) -> Option<LibcDeclared> {
    nids.iter().find_map(|nid| {
        let record = libraries
            .iter()
            .find_map(|lib| lib.measured["functions"].get(nid))?;
        let export = naming.name(nid).unwrap_or_else(|| name.to_string());
        pages.declared(&export, record)
    })
}
