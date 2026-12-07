//! Hold edit targets to the same C and proposals the function's editors use.
use super::*;
use atlas_api::Storage;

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
                return self.on_image(&function.library, function.image.as_deref(), |wb| {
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
        let targets = self.references_of(function)?;
        self.on_edit_shown(function, |wb, shown| {
            let global = |at: u64| targets.globals.contains(&at);
            let local = |storage: &Storage, split: bool| {
                if split {
                    targets.values.contains(storage)
                } else {
                    targets.locals.contains(storage)
                }
            };
            let absent = |target: String| {
                refused(format!(
                    "target {target} is not referenced by function {}",
                    function.function
                ))
            };
            match edit {
                Edit::Label { address, .. } => {
                    if targets.functions.contains(address) {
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
                    if targets.objects.contains(&(nid.clone(), library.clone())) {
                        Ok(())
                    } else {
                        Err(absent(format!("object {library:?}:{nid}")))
                    }
                }
                Edit::Restructure { structure, .. } => {
                    if targets.types.contains(structure) {
                        Ok(())
                    } else {
                        Err(absent(format!("type {structure}")))
                    }
                }
                Edit::ImageStructure { name, .. } => {
                    if targets.types.contains(name) {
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
