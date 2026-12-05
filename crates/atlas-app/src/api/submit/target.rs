//! Hold edit targets to the same C and proposals the function's editors use.
use super::*;
use atlas_api::{Storage, Subject};

impl App {
    pub(super) fn submit_created_types(
        &self,
        function: &FunctionId,
        edit: &Edit,
        path: &mut Vec<usize>,
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        match edit {
            Edit::Batch { edits } => {
                for (index, edit) in edits.iter().enumerate() {
                    path.push(index);
                    self.submit_created_types(function, edit, path, issues)?;
                    path.pop();
                }
            }
            Edit::ImageStructure { .. } => {
                if let Err(refusal) = self.submit_target(function, edit) {
                    issues.push(edit_issue(path, edit, refusal, None));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn submit_target(&self, function: &FunctionId, edit: &Edit) -> Result<(), Refusal> {
        match edit {
            Edit::Structure { layout, .. }
            | Edit::Field { layout, .. }
            | Edit::Split { layout, .. }
            | Edit::Merge { layout, .. }
            | Edit::BindStructure { layout, .. }
            | Edit::AddField { layout, .. }
            | Edit::Opaque { layout, .. }
            | Edit::StructureUnsure { layout, .. }
            | Edit::RemoveField { layout, .. }
            | Edit::TakeFreebsd { layout, .. }
            | Edit::MoveToStructures { layout, .. } => {
                // The parsed context alone is insufficient: this exact measured layout must exist.
                return self.on(&function.library, |wb| {
                    layout_of(wb, &function.library, layout)
                });
            }
            Edit::Label { .. }
            | Edit::Local(_)
            | Edit::Value { .. }
            | Edit::SplitLocal { .. }
            | Edit::ImageStructure { .. }
            | Edit::Global { .. }
            | Edit::GlobalScalar { .. }
            | Edit::GlobalVariable { .. }
            | Edit::GlobalInstance { .. }
            | Edit::GlobalField { .. }
            | Edit::Object { .. }
            | Edit::Restructure { .. }
            | Edit::MergeRanges { .. } => {}
            _ => return Ok(()),
        }
        let c = self.c_of(function)?;
        self.on_shown(&function.library, &function.function, |wb, shown| {
            let tokens = || c.lines.iter().flat_map(|l| &l.tokens);
            let globals = tokens()
                .filter_map(|t| match t.subject {
                    Some(Subject::Global { address }) => Some(address),
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            // A token can address a field inside an existing global. The global editor resolves
            // it to its instance/range start; use that resolution rather than trusting edit.at.
            let proposals = globals
                .iter()
                .map(|at| wb.global_at(shown, *at).map_err(unread))
                .collect::<Result<Vec<_>, _>>()?;
            let global = |at: u64| {
                globals.contains(&at)
                    || proposals.iter().any(|p| {
                        p.start == at
                            || p.instance.as_ref().is_some_and(|i| i.at == at)
                            || p.candidate.is_some_and(|(start, _)| start == at)
                    })
            };
            let local = |storage: &Storage, split: bool| {
                for (line, row) in c.lines.iter().enumerate() {
                    for token in 0..row.tokens.len() {
                        let target = if split {
                            wb.split_here_target(shown, line, token)
                        } else {
                            wb.local_target(shown, line, token)
                        };
                        if target.is_ok_and(|(_, s)| code::storage(&s) == *storage)
                            || (split
                                && wb
                                    .value_target(shown, line, token)
                                    .is_ok_and(|(_, s)| code::storage(&s) == *storage))
                        {
                            return true;
                        }
                    }
                }
                false
            };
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
            // Some chosen local types are not printed by the decompiler at every use. The
            // local editor still offers that type for the storage actually present in this C.
            if let Some(file) = wb.session.shown_file() {
                let annotations = file.annotations().map_err(unread)?;
                for value in annotations.locals_of(c.address) {
                    if local(&code::storage(&value.storage), false) {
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
            let absent = |target: String| {
                refused(format!(
                    "target {target} is not referenced by function {}",
                    function.function
                ))
            };
            match edit {
                Edit::Label { address, .. } => {
                    let target = format!("fn_{address:x}");
                    if *address == c.address
                        || c.lines.iter().flat_map(|l| &l.calls).any(|call| {
                            call.target.as_ref().is_some_and(|f| {
                                f.library == function.library && f.function == target
                            })
                        })
                    {
                        Ok(())
                    } else {
                        Err(absent(format!("function {address:#x}")))
                    }
                }
                Edit::Local(value) => {
                    if local(&value.local.storage, false) {
                        Ok(())
                    } else {
                        Err(absent(format!("local {}", value.local.storage.words())))
                    }
                }
                Edit::Value { storage, .. } => {
                    if local(storage, true) {
                        Ok(())
                    } else {
                        Err(absent(format!("local value {}", storage.words())))
                    }
                }
                Edit::SplitLocal { parts, .. } => {
                    for part in parts {
                        let valid = if let Some((from, to)) = part.range {
                            local(&part.storage, false)
                                && wb
                                    .split_panel(
                                        shown,
                                        code::storage_of(&part.storage).map_err(refused)?,
                                    )
                                    .is_ok_and(|(p, _)| {
                                        p.ranges.iter().any(|r| r.from == from && r.to == to)
                                    })
                        } else {
                            local(&part.storage, true)
                        };
                        if !valid {
                            return Err(absent(format!(
                                "local {} {:?}",
                                part.storage.words(),
                                part.range
                            )));
                        }
                    }
                    Ok(())
                }
                Edit::Global { at, .. }
                | Edit::GlobalScalar { at, .. }
                | Edit::GlobalVariable { at, .. }
                | Edit::GlobalInstance { at, .. }
                | Edit::GlobalField { at, .. } => {
                    if global(*at) {
                        Ok(())
                    } else {
                        Err(absent(format!("global {at:#x}")))
                    }
                }
                Edit::MergeRanges { start, middle, .. } => {
                    for at in [start, middle] {
                        if !global(*at) {
                            return Err(absent(format!("global {at:#x}")));
                        }
                    }
                    Ok(())
                }
                Edit::Object { nid, library, .. } => {
                    if proposals
                        .iter()
                        .filter_map(|p| p.object.as_ref())
                        .any(|o| o.nid == *nid && o.imported_from == *library)
                    {
                        Ok(())
                    } else {
                        Err(absent(format!("object {library:?}:{nid}")))
                    }
                }
                Edit::Restructure { structure, .. } => {
                    if types.contains(structure) {
                        Ok(())
                    } else {
                        Err(absent(format!("type {structure}")))
                    }
                }
                Edit::ImageStructure { name, .. } => {
                    if types.contains(name) {
                        Ok(())
                    } else {
                        Err(absent(format!("type {name}")))
                    }
                }
                _ => unreachable!("only target-bearing edits reach the C check"),
            }
        })
    }
}
