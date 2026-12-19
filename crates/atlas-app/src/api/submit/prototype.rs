//! A stored prototype must reach the declaration printed by the decompiler.
use super::*;
use atlas_choices::described::{decomp_type, words, Enums};
use atlas_decomp::{c::Pseudo, decomp::TokenKind};

pub(super) fn check(
    c: &Pseudo,
    (before, entry): (Option<&Value>, &Value),
    (key, label): (&str, &str),
    (told, enums): (&BTreeMap<String, String>, &Enums),
    issues: &mut Vec<SubmitIssue>,
) {
    let printed = signature(c);
    let structs = c
        .lines
        .iter()
        .flat_map(|line| &line.tokens)
        .filter(|t| t.kind == TokenKind::Type)
        .map(|t| t.text.clone())
        .collect();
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
    let params = entry["params"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            (
                p["type"].as_str().unwrap_or("").to_string(),
                p["name"].as_str().map(str::to_string),
            )
        })
        .collect::<Vec<_>>();
    let params = enums.params(&c.name, &params);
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
        let bound = match index {
            None => enums
                .returns(&c.name, ty)
                .filter(|e| enums.fits(e, ty))
                .unwrap_or(ty),
            Some(i) => &params[i].0,
        };
        // A parameter array decays to a pointer. Map that pointer directly so an
        // unknown array element cannot hide behind the array-decay substitution.
        let expected = if index.is_none() && ty.contains('[') {
            Err("an array cannot be a function return type".to_string())
        } else {
            let spelling = bound
                .split_once('[')
                .map_or_else(|| bound.to_string(), |(base, _)| format!("{base} *"));
            let native = decomp_type(&spelling, &structs);
            // Match prototype generation: a known type wins before header lookup.
            // An alias carried for another declaration (e.g. char [n]) must not
            // rewrite native char pointers in this declaration.
            if native.as_ref().is_ok_and(|m| m.substituted.is_none()) {
                native
            } else {
                decomp_type(
                    &atlas_decomp::ghidra_facts::told_spelling(&spelling, told),
                    &structs,
                )
            }
        };
        let applied = expected.as_ref().is_ok_and(|mapped| {
            // Unknown pointer and function-pointer fallbacks are not the requested type.
            mapped.substituted.is_none()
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
            let detail = match expected {
                Err(why) => why,
                Ok(_) => format!("the final C declares {}", actual.unwrap_or("no type here")),
            };
            issues.push(SubmitIssue {
                item: SubmitItem::Choice {
                    key: format!("{key}:{part}"),
                },
                label: label.to_string(),
                why: format!("prototype type `{ty}` has no effect on the C: {detail}"),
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
