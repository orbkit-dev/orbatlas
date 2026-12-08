//! References resolved once from the same C, measured bindings and editor proposals.
use super::*;
use atlas_api::{Storage, Subject};

impl App {
    pub(super) fn references_of(&self, function: &FunctionId) -> Result<References, Refusal> {
        let c = self.c_of(function)?;
        self.on_edit_shown(function, |wb, shown| {
            let tokens = || c.lines.iter().flat_map(|l| &l.tokens);
            let globals = tokens()
                .filter_map(|t| match t.subject {
                    Some(Subject::Global { address }) => Some(address),
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            // A token can address a field inside an existing global. The global editor resolves
            // it to its instance/range start; use that resolution rather than trusting edit.at.
            let proposals = if shown.measured(&wb.session).map_err(unread)?["globals"].is_null() {
                // Missing measurements cannot supply an editable global proposal, but do not
                // prevent naming the function or its locals. Global edits still use the domain gate.
                Vec::new()
            } else {
                globals
                    .iter()
                    .map(|at| wb.global_at(shown, *at).map_err(unread))
                    .collect::<Result<Vec<_>, _>>()?
            };
            let mut locals = std::collections::HashSet::new();
            let mut values = std::collections::HashSet::new();
            for (line, row) in c.lines.iter().enumerate() {
                for token in 0..row.tokens.len() {
                    if let Ok((_, storage)) = wb.local_target(shown, line, token) {
                        locals.insert(code::storage(&storage));
                    }
                    for (_, storage) in [
                        wb.value_target(shown, line, token),
                        wb.split_here_target(shown, line, token),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        values.insert(code::storage(&storage));
                    }
                }
            }
            let mut types = tokens()
                .filter_map(|t| match &t.subject {
                    Some(Subject::Type { name }) => atlas_api::type_link(name),
                    Some(Subject::Field { structure, .. }) => Some(structure.clone()),
                    _ => None,
                })
                .chain(
                    tokens()
                        .filter(|t| t.kind == atlas_api::TokenKind::Type)
                        .filter_map(|t| atlas_api::type_link(&t.text)),
                )
                .collect::<BTreeSet<_>>();
            types.extend(wb.session.structures_of_function(&function.function));
            // Some chosen local types are not printed by the decompiler at every use. The
            // local editor still offers that type for the storage actually present in this C.
            if let Some(file) = wb.session.shown_file() {
                let annotations = file.annotations().map_err(unread)?;
                for value in annotations.locals_of(c.address) {
                    if locals.contains(&code::storage(&value.storage)) {
                        types.extend(value.ty.as_deref().and_then(atlas_api::type_link));
                    }
                }
            }
            for p in &proposals {
                types.extend(p.structure.iter().cloned());
                types.extend(
                    p.scalar
                        .as_ref()
                        .and_then(|(_, ty)| ty.as_deref())
                        .and_then(atlas_api::type_link),
                );
            }
            // Follow the same field-type links as the type card, including nested image types.
            if let Some(file) = wb.session.shown_file() {
                loop {
                    let before = types.len();
                    for entry in file.list("structures") {
                        if entry["name"].as_str().is_some_and(|n| types.contains(n)) {
                            for field in entry["fields"].as_array().into_iter().flatten() {
                                types.extend(field["type"].as_str().and_then(atlas_api::type_link));
                            }
                        }
                    }
                    if types.len() == before {
                        break;
                    }
                }
            }
            let mut addresses = globals.clone();
            for p in &proposals {
                addresses.insert(p.start);
                addresses.extend(p.instance.as_ref().map(|i| i.at));
                addresses.extend(p.candidate.map(|(at, _)| at));
            }
            let functions = function_addresses(wb.decompile(shown).map_err(unread)?.as_ref());
            let objects = proposals
                .iter()
                .filter_map(|p| p.object.as_ref())
                .map(|o| (o.nid.clone(), o.imported_from.clone()))
                .collect();
            let mut structure_ids = BTreeSet::new();
            for entry in wb.session.list("structures") {
                if entry["structure"]
                    .as_str()
                    .is_some_and(|n| types.contains(n))
                {
                    if let Some(id) = entry["id"].as_str() {
                        structure_ids.insert((false, id.to_string()));
                    }
                }
            }
            if let Some(file) = wb.session.shown_file() {
                for entry in file.list("structures") {
                    if entry["name"].as_str().is_some_and(|n| types.contains(n)) {
                        if let Some(id) = entry["id"].as_str() {
                            structure_ids.insert((true, id.to_string()));
                        }
                    }
                }
            }
            Ok(References {
                address: c.address,
                globals: addresses,
                locals,
                values,
                types,
                functions,
                objects,
                structure_ids,
            })
        })
    }
}

/// The function itself and its same-library internal callees, shared by reading and editing.
pub(super) fn function_addresses(c: &crate::code::Pseudo) -> BTreeSet<u64> {
    // Use measured C references, independent of whether the front end can navigate a target.
    std::iter::once(c.address)
        .chain(
            c.lines
                .iter()
                .flat_map(|l| &l.calls)
                .filter_map(|call| match call.jump {
                    Some(atlas_decomp::listing::Jump::Function { address, .. }) => Some(address),
                    _ => None,
                }),
        )
        .collect()
}

/// The function editor's actual references, captured on both sides of a trial. In particular a
/// deleted type remains in the before set, but does not confer ownership of all its instances.
#[derive(Default)]
pub(super) struct References {
    address: u64,
    pub(super) globals: BTreeSet<u64>,
    pub(super) locals: std::collections::HashSet<Storage>,
    pub(super) values: std::collections::HashSet<Storage>,
    pub(super) types: BTreeSet<String>,
    pub(super) structure_ids: BTreeSet<(bool, String)>,
    pub(super) functions: BTreeSet<u64>,
    pub(super) objects: BTreeSet<(String, Option<String>)>,
}

impl References {
    pub(super) fn contains(
        &self,
        function: &FunctionId,
        annotations: bool,
        section: &str,
        entry: &Value,
    ) -> bool {
        let address = |key: &str| {
            entry[key]
                .as_str()
                .and_then(atlas_format::conventions::address)
        };
        if section == "structures" {
            if let Some(id) = entry["id"].as_str() {
                return self.structure_ids.contains(&(annotations, id.to_string()));
            }
        }
        if annotations {
            match section {
                "globals" => address("at").is_some_and(|at| self.globals.contains(&at)),
                "structures" => entry["name"]
                    .as_str()
                    .is_some_and(|n| self.types.contains(n)),
                "functions" => address("address").is_some_and(|at| self.functions.contains(&at)),
                "locals" => {
                    address("function") == Some(self.address)
                        && entry
                            .as_object()
                            .and_then(|o| atlas_choices::annotations::Storage::of(o).ok())
                            .is_some_and(|s| {
                                self.locals.contains(&code::storage(&s))
                                    || self.values.contains(&code::storage(&s))
                            })
                }
                "reading_open" => address("function") == Some(self.address),
                _ => false,
            }
        } else {
            match section {
                "functions" => entry["function"]
                    .as_str()
                    .is_some_and(|n| atlas_shared::nid(n) == function.function),
                "structures" => entry["structure"]
                    .as_str()
                    .is_some_and(|key| self.types.contains(key)),
                "labels" => address("address").is_some_and(|at| self.functions.contains(&at)),
                "objects" => entry["nid"].as_str().is_some_and(|nid| {
                    self.objects
                        .contains(&(nid.into(), entry["library"].as_str().map(str::to_string)))
                }),
                "bindings" => {
                    entry["function"]
                        .as_str()
                        .is_some_and(|n| atlas_shared::nid(n) == function.function)
                        || entry["structure"]
                            .as_str()
                            .is_some_and(|n| self.types.contains(n))
                }
                // No function editor writes a library-wide constant family or document metadata.
                _ => false,
            }
        }
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn captured_structure_references_follow_id_with_dropped_id_control() {
        let function = FunctionId::base("Synthetic", "invented");
        for annotations in [false, true] {
            let name_key = if annotations { "name" } else { "structure" };
            let id = format!("str_{}", "a".repeat(64));
            let mut reference = References::default();
            reference.types.insert("Before".into());
            reference.structure_ids.insert((annotations, id.clone()));
            let mut entry = json!({(name_key): "After", "id": id});
            assert!(reference.contains(&function, annotations, "structures", &entry));
            entry.as_object_mut().unwrap().remove("id");
            assert!(!reference.contains(&function, annotations, "structures", &entry));
            entry[name_key] = json!("Before");
            assert!(reference.contains(&function, annotations, "structures", &entry));
            entry["id"] = json!(format!("str_{}", "b".repeat(64)));
            assert!(
                !reference.contains(&function, annotations, "structures", &entry),
                "a name cannot steal another ID's scope"
            );
        }
    }
}
