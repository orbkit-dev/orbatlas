//! A stored prototype must reach the declaration printed by the decompiler.
use super::*;
use atlas_choices::described::words;
use atlas_decomp::{
    c::Pseudo,
    decomp::TokenKind,
    ghidra_facts::{Function as DeclaredFunction, Prototype},
};

pub(super) fn check(
    c: &Pseudo,
    (before, entry): (Option<&Value>, &Value),
    (key, label): (&str, &str),
    function: Option<&DeclaredFunction>,
    issues: &mut Vec<SubmitIssue>,
) {
    let printed = signature(c);
    let parts = entry["returns"]
        .as_str()
        .map(|ty| (None, "returns".to_string(), ty, entry))
        .into_iter()
        .chain(
            entry["params"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, p)| {
                    Some((Some(i), format!("params[{i}]:type"), p["type"].as_str()?, p))
                }),
        );
    for (index, part, ty, provenance) in parts {
        if !type_changed(before, entry, index) {
            continue;
        }
        let actual = match index {
            None => printed.as_ref().map(|s| s.0.as_str()),
            Some(index) => printed
                .as_ref()
                .and_then(|s| s.1.get(index))
                .map(String::as_str),
        };
        // Read the generator's per-position result. Its image renames, header
        // resolution and enum bindings are already applied by prototype generation.
        let expected = match function {
            Some(DeclaredFunction {
                chosen: Some(chosen),
                ..
            }) => {
                let declared = match index {
                    None => Some(chosen.signature.returns.as_str()),
                    Some(i) => chosen
                        .signature
                        .params
                        .as_ref()
                        .and_then(|p| p.get(i))
                        .map(|p| p.0.as_str()),
                };
                if declared.is_some_and(|declared| source_type(declared) == source_type(ty)) {
                    match index {
                        None => Some(&chosen.types.returns),
                        Some(i) => chosen.types.params.get(i),
                    }
                    .ok_or("no type was sent here")
                } else {
                    Err("the requested type is absent from the chosen declaration")
                }
            }
            Some(DeclaredFunction {
                prototype: Prototype::Guess { why },
                ..
            }) => Err(why.as_str()),
            _ => Err("no chosen prototype was resolved"),
        };
        let applied = expected.as_ref().is_ok_and(|mapped| {
            // An unknown pointer's fallback is not the requested type. A function pointer's one
            // form is `code *`, as libc's is, where each type of its signature is known.
            (mapped.substituted.is_none()
                || atlas_choices::described::has_signature(ty) && mapped.unknown.is_none())
                && actual.is_some_and(|actual| canonical(actual) == canonical(&mapped.text))
        });
        if !applied {
            let source_part = if entry.get("address").is_some() {
                "prototype"
            } else if index.is_some() {
                "type"
            } else {
                "returns"
            };
            let malformed = atlas_choices::described::has_signature(ty)
                .then(|| atlas_choices::described::FunctionPointer::read(ty).err())
                .flatten();
            let detail = match expected {
                // The reason the names check and Save give, whatever the C fell back to.
                _ if malformed.is_some() => {
                    format!("no function pointer, {}", malformed.unwrap_or_default())
                }
                Err(why) => why.to_string(),
                Ok(mapped) => {
                    let shown =
                        format!("the final C declares {}", actual.unwrap_or("no type here"));
                    match &mapped.unknown {
                        Some(t)
                            if t != ty.trim() && atlas_choices::described::has_signature(ty) =>
                        {
                            format!(
                                "{shown}, and nothing declares the type `{t}` its signature names"
                            )
                        }
                        _ => shown,
                    }
                }
            };
            issues.push(SubmitIssue {
                item: SubmitItem::Choice {
                    key: format!("{key}:{part}"),
                },
                label: label.to_string(),
                why: format!(
                    "prototype type `{}` has no effect on the C: {detail}",
                    ty.escape_debug()
                ),
                source: provenance["sources"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .chain(entry["sources"].as_array().into_iter().flatten())
                    .filter(|s| {
                        s["for"]
                            .as_array()
                            .is_some_and(|parts| parts.iter().any(|part| part == source_part))
                    })
                    .find_map(|s| serde_json::from_value(s.clone()).ok()),
            });
        }
    }
}

fn type_changed(before: Option<&Value>, after: &Value, index: Option<usize>) -> bool {
    match index {
        None => before.and_then(|e| e.get("returns")) != after.get("returns"),
        Some(i) => {
            before.and_then(|e| e.get("params")?.get(i)?.get("type"))
                != after
                    .get("params")
                    .and_then(|p| p.get(i))
                    .and_then(|p| p.get("type"))
        }
    }
}

pub(super) fn changed(before: Option<&Value>, after: &Value) -> bool {
    type_changed(before, after, None)
        || after["params"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .any(|(i, _)| type_changed(before, after, Some(i)))
}

fn canonical(ty: &str) -> String {
    let ty = words(ty);
    let ty = ty
        .strip_prefix("struct ")
        .or_else(|| ty.strip_prefix("union "))
        .unwrap_or(&ty);
    // Compare the C the model sees. Only native built-ins are respelled;
    // pid_t, off_t and other chosen typedef names must still appear themselves.
    atlas_choices::constant_sets::respell_many(ty, code::MODEL_C_TYPES)
}

/// The generator reads array bounds back without their original spacing or leading zeros.
fn source_type(ty: &str) -> String {
    // The reader's own spelling: a declaration leaves out the spaces around the name's place.
    if let Ok(f) = atlas_choices::described::FunctionPointer::read(ty) {
        return words(&f.spelling());
    }
    match atlas_shared::types::array(ty.trim()) {
        Some((base, count)) => format!("{}[{count}]", source_type(base)),
        None => words(ty),
    }
}

/// Read only the function's declaration. A type in a cast, local or call cannot prove
/// that a requested return or parameter type was applied, nor can another parameter.
fn signature(c: &Pseudo) -> Option<(String, Vec<String>)> {
    let tokens: Vec<_> = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.kind != TokenKind::Comment)
        .take_while(|t| !t.text.contains('{'))
        .collect();
    let own = tokens
        .iter()
        .position(|t| t.kind == TokenKind::Function && t.text == c.name)?;
    let returns = tokens[..own]
        .iter()
        .map(|t| t.text.as_str())
        .collect::<String>();
    let tail = tokens[own + 1..]
        .iter()
        .map(|t| t.text.as_str())
        .collect::<String>();
    let open = tail.find('(')?;
    let close = tail.rfind(')')?;
    let params = tail[open + 1..close].trim();
    let params = if params == "void" || params.is_empty() {
        Vec::new()
    } else {
        params
            .split(',')
            .map(|p| atlas_external::freebsd_man::split_param(p).ty)
            .collect()
    };
    Some((returns, params))
}

#[cfg(test)]
#[path = "../../../tests/api/prototype.rs"]
mod tests;
