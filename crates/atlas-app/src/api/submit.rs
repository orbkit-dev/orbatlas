//! The model gate: trial the ordinary requests, inspect the resulting steps and reading,
//! restore everything, then accept through the person's one Edit::Batch path.
mod target;

use super::*;
use atlas_api::{StepState, SubmitFunction, SubmitIssue, SubmitItem, SubmitRefusal, SubmitResult};

impl App {
    pub(crate) fn submit(&mut self, submission: SubmitFunction) -> SubmitResult {
        self.at(submission.against)?;
        let SubmitFunction {
            against,
            function,
            model,
            batch,
        } = submission;
        if model.trim().is_empty() {
            return Err(refused("a submission needs the model's id").into());
        }
        if !matches!(&batch, Edit::Batch { edits } if !edits.is_empty()) {
            return Err(refused("a submission needs one nonempty Edit::Batch").into());
        }
        self.on(&function.library, |wb| {
            let measured = wb.session.shown_measured().map_err(unread)?;
            if measured["functions"].get(&function.function).is_some_and(|record| {
                crate::code::record_image(measured, record)
                    != crate::code::record_image(measured, &Value::Null)
            }) {
                return Err(refused("image identity: this function is measured in an alternate image, but reads, writes, source validation and opening resolve in the library's base image"));
            }
            show(wb, &function.library, &function.function)?;
            Ok(())
        })?;
        let library = &function.library;
        let (point, kept, reader, names_before, annotations_before) = self.on(library, |wb| {
            Ok((
                wb.session.trial_point(),
                wb.kept(),
                wb.code.as_ref().map(|c| c.trial_reader()),
                wb.session.names().clone(),
                wb.session
                    .shown_file()
                    .map(|f| f.doc.clone())
                    .unwrap_or_default(),
            ))
        })?;
        let preview = self.preview.borrow_mut().kept(library);
        let reads = self.reads.borrow_mut().take();
        let checked = (|| -> Result<Vec<SubmitIssue>, Refusal> {
            let mut issues = Vec::new();
            self.submit_edits(&function, &model, &batch, &mut Vec::new(), &mut issues)?;
            // A newly created type may first be assigned to a local later in the batch.
            self.submit_created_types(&function, &batch, &mut Vec::new(), &mut issues)?;
            if !function.function.starts_with("fn_") {
                let steps = self.steps(against, &function)?;
                let reasons = self.step_open_reasons(&function)?;
                for step in steps.steps {
                    if step.kind == "ready" || step.state == StepState::Done {
                        continue;
                    }
                    if step.state == StepState::Unsourced
                        || matches!(step.reason, atlas_api::Reason::Unsourced { .. })
                        || (step.form
                            && step.state != StepState::Waiting
                            && !reasons.contains_key(&atlas_api::words::step_key(&step)))
                    {
                        issues.push(SubmitIssue {
                            item: SubmitItem::Step {
                                kind: step.kind.clone(),
                                position: step.position,
                            },
                            label: atlas_api::words::step(&step),
                            why: format!(
                                "{}: {}",
                                atlas_api::words::step_row_value(&step, step.state),
                                atlas_api::words::plain(&step.why)
                            ),
                            source: None,
                        });
                    }
                }
            }
            let reading = self.reading_of(&function)?;
            if !reading.may_submit() {
                for item in &reading.items {
                    if !item.settled()
                        && item.left_open.as_ref().is_none_or(|r| r.trim().is_empty())
                    {
                        issues.push(SubmitIssue {
                            item: SubmitItem::Reading {
                                key: item.key.clone(),
                            },
                            label: atlas_api::words::reading_label(item),
                            why: atlas_api::words::reading_needs(item).unwrap_or_default(),
                            source: None,
                        });
                    }
                }
            }
            self.on_shown(&function.library, &function.function, |wb, shown| {
                if let Some(index) = wb.session.function_entry(&function.function) {
                    held_sources(
                        wb,
                        shown,
                        crate::reading::ReadingAbout::Code,
                        &wb.session.list("functions")[index],
                        "names",
                        &function.function,
                        &mut issues,
                    );
                }
                // Provenance is independent of form/reading state and open reasons. Check the
                // whole submitted function, plus every other entry this batch actually changed.
                let selected = wb
                    .session
                    .function_entry(&function.function)
                    .map(|index| &wb.session.list("functions")[index]);
                let mut names = wb.session.names().clone();
                for (section, entries) in &mut names {
                    if let Some(entries) = entries.as_array_mut() {
                        entries.retain(|entry| {
                            (section == "functions" && selected == Some(entry))
                                || changed_entry(&names_before, section, entry)
                        });
                    }
                }
                for fault in atlas_choices::names::document_faults(
                    &names,
                    wb.session.shown_measured().map_err(unread)?,
                ) {
                    missing_source_issue(fault, None, &mut issues);
                }
                if let Some(file) = wb.session.shown_file() {
                    let mut doc = file.doc.clone();
                    for (section, entries) in &mut doc {
                        let Some(entries) = entries.as_array_mut() else {
                            continue;
                        };
                        entries.retain(|entry| {
                            changed_entry(&annotations_before, section, entry)
                                || match section.as_str() {
                                    "locals" | "reading_open" => {
                                        entry["function"]
                                            .as_str()
                                            .and_then(atlas_format::conventions::address)
                                            == Some(reading.address)
                                    }
                                    "functions" => entry["address"]
                                        .as_str()
                                        .and_then(atlas_format::conventions::address)
                                        .is_some_and(|at| {
                                            reading
                                                .items
                                                .iter()
                                                .any(|i| i.key == format!("function:{at:#x}"))
                                        }),
                                    "globals" => entry["at"]
                                        .as_str()
                                        .and_then(atlas_format::conventions::address)
                                        .is_some_and(|at| {
                                            reading
                                                .items
                                                .iter()
                                                .any(|i| i.key == format!("global:{at:#x}"))
                                        }),
                                    _ => false,
                                }
                        });
                    }
                    for (section, entries) in &doc {
                        for entry in entries.as_array().into_iter().flatten() {
                            let address = entry["address"]
                                .as_str()
                                .and_then(atlas_format::conventions::address);
                            let subject = if section == "functions" {
                                address.map(|start| Shown::Unexported { start, end: start })
                            } else {
                                None
                            };
                            let about = if section == "globals"
                                || section == "structures"
                                || (section == "reading_open"
                                    && entry["item"]
                                        .as_str()
                                        .is_some_and(|s| s.starts_with("global:")))
                            {
                                crate::reading::ReadingAbout::Data
                            } else {
                                crate::reading::ReadingAbout::Code
                            };
                            let key = format!(
                                "annotations:{section}:{}",
                                entry
                                    .get("address")
                                    .or_else(|| entry.get("at"))
                                    .or_else(|| entry.get("function"))
                                    .unwrap_or(&Value::Null)
                            );
                            let label = entry["name"].as_str().unwrap_or(section);
                            held_sources(
                                wb,
                                subject.as_ref().unwrap_or(shown),
                                about,
                                entry,
                                &key,
                                label,
                                &mut issues,
                            );
                        }
                    }
                    for fault in atlas_choices::annotations::check(&doc, None).faults {
                        let label = fault.at.split_once('[').and_then(|(section, rest)| {
                            let index = rest.split_once(']')?.0.parse::<usize>().ok()?;
                            let entry = doc.get(section)?.as_array()?.get(index)?;
                            entry["name"].as_str().map(str::to_string).or_else(|| {
                                let key = entry["item"].as_str()?;
                                reading
                                    .items
                                    .iter()
                                    .find(|i| i.key == key)
                                    .map(atlas_api::words::reading_label)
                            })
                        });
                        missing_source_issue(fault, label, &mut issues);
                    }
                }
                Ok(())
            })?;
            Ok(issues)
        })();
        // A refused trial must also restore decompiler names and progress caches. Its revision
        // never escaped into history, and nothing was saved to disk.
        self.on(library, |wb| {
            wb.session.back_to(point).map_err(refused)?;
            if let (Some(code), Some(reader)) = (&wb.code, reader) {
                code.restore_reader(reader);
            }
            wb.put_back(kept);
            Ok(())
        })?;
        self.preview.borrow_mut().put_back(preview);
        *self.reads.borrow_mut() = reads;
        let items = checked?;
        if !items.is_empty() {
            return Err(SubmitRefusal::Items { items });
        }
        Ok(self.command(Command {
            against,
            edit: batch,
        })?)
    }

    fn submit_edits(
        &self,
        function: &FunctionId,
        model: &str,
        edit: &Edit,
        path: &mut Vec<usize>,
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        if let Edit::Batch { edits } = edit {
            if edits.is_empty() {
                issues.push(edit_issue(path, edit, refused("an edit of nothing"), None));
            }
            for (index, edit) in edits.iter().enumerate() {
                path.push(index);
                self.submit_edits(function, model, edit, path, issues)?;
                path.pop();
            }
            return Ok(());
        }
        // Keep this typed: a model can edit this function's public choices and the annotations
        // visible from its C. Cross-platform copies can carry ready indirectly and are refused.
        if matches!(
            edit,
            Edit::Ready { .. } | Edit::StructureReady { .. } | Edit::TakeThere { .. }
        ) {
            issues.push(edit_issue(
                path,
                edit,
                refused("a model never sets ready"),
                None,
            ));
            return Ok(());
        }
        if submission_function(edit).as_ref() != Some(function) {
            issues.push(edit_issue(
                path,
                edit,
                refused("one submission changes only its function's choices"),
                None,
            ));
            return Ok(());
        }
        if !matches!(edit, Edit::ImageStructure { .. }) {
            if let Err(refusal) = self.submit_target(function, edit) {
                issues.push(edit_issue(path, edit, refusal, None));
                return Ok(());
            }
        }
        let start = issues.len();
        for source in sources(edit)? {
            if !matches!(&source, Source::ModelReading { model: id, .. } if id == model) {
                issues.push(edit_issue(
                    path,
                    edit,
                    refused("a model's choice needs ModelReading with the submitted model's id"),
                    Some(source),
                ));
                continue;
            }
            let refusal = self.on_shown(&function.library, &function.function, |wb, shown| {
                let subject = match edit {
                    Edit::Label { address, .. } => Shown::Unexported {
                        start: *address,
                        end: *address,
                    },
                    _ => shown.clone(),
                };
                Ok(wb.source_refusal(
                    &Value::Object(pick_map(&source)),
                    Some(&subject),
                    match edit {
                        Edit::Global { .. }
                        | Edit::GlobalScalar { .. }
                        | Edit::GlobalVariable { .. }
                        | Edit::GlobalInstance { .. }
                        | Edit::GlobalField { .. }
                        | Edit::Object { .. }
                        | Edit::ImageStructure { .. }
                        | Edit::Restructure { .. }
                        | Edit::MergeRanges { .. } => crate::reading::ReadingAbout::Data,
                        Edit::ReadingOpen { item, .. } if item.starts_with("global:") => {
                            crate::reading::ReadingAbout::Data
                        }
                        _ => crate::reading::ReadingAbout::Code,
                    },
                ))
            })?;
            if let Some(r) = refusal {
                issues.push(edit_issue(path, edit, field_refused(r), Some(source)));
            }
        }
        if issues.len() != start {
            return Ok(());
        }
        let requests = match self.requests(edit) {
            Ok(requests) if !requests.is_empty() => requests,
            Ok(_) => {
                issues.push(edit_issue(
                    path,
                    edit,
                    refused("a submission cannot save, discard, undo or redo"),
                    None,
                ));
                return Ok(());
            }
            Err(r) => {
                issues.push(edit_issue(path, edit, r, None));
                return Ok(());
            }
        };
        let (point, before) = self.on(&function.library, |wb| {
            Ok((wb.session.trial_point(), wb.session.edits()))
        })?;
        for request in &requests {
            let applied = self.run(request);
            self.reads.borrow_mut().take();
            if let Err(r) = applied {
                self.on(&function.library, |wb| {
                    wb.session.back_to(point).map_err(refused)
                })?;
                issues.push(edit_issue(path, edit, r, None));
                return Ok(());
            }
        }
        let after = self.edits_of(&function.library)?;
        if ready_values(&before.names) != ready_values(&after.names)
            || before
                .across
                .iter()
                .map(|(p, n, _)| (p.clone(), ready_values(n)))
                .collect::<BTreeMap<_, _>>()
                != after
                    .across
                    .iter()
                    .map(|(p, n, _)| (p.clone(), ready_values(n)))
                    .collect::<BTreeMap<_, _>>()
        {
            self.on(&function.library, |wb| {
                wb.session.back_to(point).map_err(refused)
            })?;
            issues.push(edit_issue(
                path,
                edit,
                refused("a model never sets ready, including through a copied entry"),
                None,
            ));
        }
        Ok(())
    }
}

fn edit_issue(
    path: &[usize],
    edit: &Edit,
    refusal: Refusal,
    source: Option<Source>,
) -> SubmitIssue {
    let (field, why) = match refusal {
        Refusal::Refused { field, why } => (field, why),
        other => (None, other.to_string()),
    };
    SubmitIssue {
        item: SubmitItem::Edit {
            path: path.to_vec(),
            field,
        },
        label: match edit {
            Edit::Doc { param: None, .. } => atlas_api::words::step_label("doc", None, "doc"),
            Edit::Arity { .. } => atlas_api::words::step_label("arity", None, "arity"),
            Edit::Param { index, .. } => atlas_api::words::argument(*index),
            Edit::ReturnsDoc { .. } | Edit::Error { .. } | Edit::ErrorName { .. } => {
                "errors".into()
            }
            _ => atlas_api::words::plain(&edit.family().replace('_', " ")),
        },
        why,
        source,
    }
}

fn submission_function(edit: &Edit) -> Option<FunctionId> {
    match edit {
        Edit::ReadingOpen { function, .. }
        | Edit::Label { function, .. }
        | Edit::Value { function, .. }
        | Edit::SplitLocal { function, .. }
        | Edit::ImageStructure { function, .. }
        | Edit::Global { function, .. }
        | Edit::GlobalScalar { function, .. }
        | Edit::GlobalVariable { function, .. }
        | Edit::GlobalInstance { function, .. }
        | Edit::GlobalField { function, .. }
        | Edit::Object { function, .. }
        | Edit::Restructure { function, .. }
        | Edit::MergeRanges { function, .. }
        | Edit::ErrorName { function, .. } => Some(function.clone()),
        Edit::Local(local) => Some(local.local.function.clone()),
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
        | Edit::MoveToStructures { layout, .. } => function::layout_function(layout),
        _ => edit.function().cloned(),
    }
}

/// Traverse the API wire representation so nested sources (structure changes and error
/// evidence included) cannot bypass the model identity and evidence checks. Source's tagged
/// representation is the same one its public parser accepts; no source kind is guessed.
fn sources(edit: &Edit) -> Result<Vec<Source>, Refusal> {
    let value = serde_json::to_value(edit).map_err(|e| unread(e.to_string()))?;
    Ok(raw_sources(&value))
}

fn raw_sources(value: &Value) -> Vec<Source> {
    let mut out = Vec::new();
    match value {
        Value::Object(object) => {
            if object.contains_key("kind") {
                if let Ok(source) = serde_json::from_value::<Source>(value.clone()) {
                    return vec![source];
                }
            }
            for value in object.values() {
                out.extend(raw_sources(value));
            }
        }
        Value::Array(values) => {
            for value in values {
                out.extend(raw_sources(value));
            }
        }
        _ => {}
    }
    out
}

fn held_sources(
    wb: &Workbench,
    shown: &Shown,
    about: crate::reading::ReadingAbout,
    entry: &Value,
    key: &str,
    label: &str,
    issues: &mut Vec<SubmitIssue>,
) {
    for source in raw_sources(entry) {
        if let Some(refusal) =
            wb.source_refusal(&Value::Object(pick_map(&source)), Some(shown), about)
        {
            issues.push(SubmitIssue {
                item: SubmitItem::Choice { key: key.into() },
                label: atlas_api::words::plain(label),
                why: atlas_api::words::plain(&refusal.message),
                source: Some(source),
            });
        }
    }
}

// Compare ready by entry identity, rather than index: adding an earlier entry cannot hide a
// copied ready flag. An omitted flag and false both mean it is not judged ready.
fn ready_values(doc: &Map<String, Value>) -> BTreeSet<(String, String)> {
    doc.iter()
        .filter_map(|(section, value)| value.as_array().map(|a| (section, a)))
        .flat_map(|(section, entries)| {
            entries
                .iter()
                .filter(|e| e["ready"].as_bool() == Some(true))
                .map(move |e| {
                    (
                        section.clone(),
                        e.get("function")
                            .or_else(|| e.get("structure"))
                            .unwrap_or(&Value::Null)
                            .to_string(),
                    )
                })
        })
        .collect()
}

// Compare values rather than array positions: inserting an entry must not hide a changed choice.
fn changed_entry(before: &Map<String, Value>, section: &str, entry: &Value) -> bool {
    !before
        .get(section)
        .and_then(Value::as_array)
        .is_some_and(|entries| entries.contains(entry))
}

fn missing_source_issue(
    fault: atlas_choices::names::Fault,
    label: Option<String>,
    issues: &mut Vec<SubmitIssue>,
) {
    if fault.code == "missing-source" {
        issues.push(SubmitIssue {
            item: SubmitItem::Choice {
                key: fault.at.clone(),
            },
            label: label.unwrap_or_else(|| atlas_api::words::plain(&fault.at)),
            why: atlas_api::words::plain(&fault.message),
            source: None,
        });
    }
}
