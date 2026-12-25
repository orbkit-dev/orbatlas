//! The model gate: trial the ordinary requests, inspect the resulting steps and reading,
//! validate its complete state difference, then adopt that exact state as one history entry.
mod difference;
pub(crate) mod naming;
mod prototype;
mod target;

use super::*;
use atlas_api::{StepState, SubmitFunction, SubmitIssue, SubmitItem, SubmitRefusal, SubmitResult};

struct CheckedSubmission {
    before: Edits,
    after: Edits,
    message: String,
    items: Vec<SubmitIssue>,
    preview: Option<atlas_api::SubmitPreview>,
}

impl App {
    pub(crate) fn submit(&mut self, submission: SubmitFunction) -> SubmitResult {
        let checked = self.check_submission(submission, false)?;
        if !checked.items.is_empty() {
            return Err(SubmitRefusal::Items {
                items: checked.items,
            });
        }
        // Adopt the validated snapshot, without resolving the input batch a second time.
        self.restore(checked.after.clone())?;
        self.history
            .edited(checked.before, checked.after, checked.message.clone());
        Ok(self.applied(checked.message)?)
    }

    pub(crate) fn preview_submission(
        &self,
        submission: SubmitFunction,
    ) -> atlas_api::SubmitPreviewResult {
        let checked = self.check_submission(submission, true)?;
        Ok(checked.preview.expect("preview requested"))
    }

    fn check_submission(
        &self,
        submission: SubmitFunction,
        preview: bool,
    ) -> Result<CheckedSubmission, SubmitRefusal> {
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
        self.on_edit_shown(&function, |_, _| Ok(()))?;
        let library = &function.library;
        let targets_before = self.references_of(&function)?;
        let before = self.edits_of(library)?;
        self.with_pending_trial(library, |app| {
            let mut issues = Vec::new();
            // A variable's key means what the resulting C says it means, as its preview shows it,
            // so those reasons come after every other edit, wherever the batch holds them.
            let (mut messages, mut target_hints) = (Vec::new(), Vec::new());
            for last in [false, true] {
                let (said, hints) = app.submit_edits(
                    &function,
                    &model,
                    &batch,
                    last,
                    &mut Vec::new(),
                    &mut issues,
                )?;
                messages.extend(said);
                target_hints.extend(hints);
            }
            // A newly created type may first be assigned to a local later in the batch.
            app.submit_created_types(&function, &batch, &mut Vec::new(), &mut target_hints)?;
            let has_public_measurement = app.on_edit_shown(&function, |wb, _| {
                Ok(wb.session.shown_measured().map_err(unread)?["functions"]
                    .get(&function.function)
                    .is_some())
            })?;
            if !function.function.starts_with("fn_") && has_public_measurement {
                let steps = app.steps(against, &function)?;
                let reasons = app.step_open_reasons(&function)?;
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
            let reading = app.reading_of(&function)?;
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
                            why: [
                                atlas_api::words::reading_needs(item),
                                item.stale
                                    .as_ref()
                                    .and_then(|_| atlas_api::words::reading_reason(item)),
                            ]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(". "),
                            source: None,
                        });
                    }
                }
            }
            let targets_after = app.references_of(&function)?;
            app.on_edit_shown(&function, |wb, _| {
                // Public provenance applies only where this image measures the public
                // function. An annotation-only shared export never borrows the base's entry.
                let selected = has_public_measurement
                    .then(|| {
                        wb.session
                            .function_entry(&function.function)
                            .map(|index| &wb.session.list("functions")[index])
                    })
                    .flatten();
                // The difference checker below still validates every changed names entry.
                let mut names = wb.session.names().clone();
                for (section, entries) in &mut names {
                    if let Some(entries) = entries.as_array_mut() {
                        entries.retain(|entry| section == "functions" && selected == Some(entry));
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
                            targets_after.contains(&function, true, section, entry)
                        });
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
            let after = app.edits_of(library)?;
            app.submit_difference(
                &function,
                [&before, &after],
                [&targets_before, &targets_after],
                &mut issues,
            )?;
            app.submit_sources(&function, &after, &mut issues)?;
            // Run Save's full file preflight, outside the projected editing image.
            // A reason for an open step cannot excuse an unpersistable document.
            // Keep existing repair diagnostics for a trial already refused. Only a trial
            // eligible for adoption can reach Save, and needs its complete file preflight.
            if issues.is_empty() {
                app.on(library, |wb| {
                    let mut preflight = wb.session.preflight_save(&[]);
                    for (path, refusal) in preflight.refused {
                        let file = path.display().to_string();
                        let faults = preflight.faults.remove(&path).unwrap_or_default();
                        if faults.is_empty() {
                            issues.push(SubmitIssue {
                                item: SubmitItem::Choice { key: file.clone() },
                                label: file,
                                why: refusal.to_string(),
                                source: None,
                            });
                        } else {
                            for fault in faults {
                                issues.push(SubmitIssue {
                                    item: SubmitItem::Choice {
                                        key: format!("{file}:{}", fault.at),
                                    },
                                    label: format!("{file}: {}", fault.at),
                                    why: format!("{}: {}", fault.code, fault.message),
                                    source: None,
                                });
                            }
                        }
                    }
                    Ok(())
                })?;
            }
            // Legacy nested paths help clients repair a refused request. They never decide
            // acceptance: only request/source failures, completeness and the actual difference do.
            if !issues.is_empty() {
                issues.extend(target_hints);
            }
            let preview = if preview {
                let steps = if has_public_measurement && !function.function.starts_with("fn_") {
                    Some(app.steps(against, &function)?)
                } else {
                    None
                };
                // reading_of above populated the C cache: this renders that same decompilation.
                let c = app.c_of(&function)?;
                Some(atlas_api::SubmitPreview {
                    refusal: (!issues.is_empty()).then(|| SubmitRefusal::Items {
                        items: issues.clone(),
                    }),
                    c: code::model_c(app, against, &c)?,
                    steps,
                    reading,
                })
            } else {
                None
            };
            Ok(CheckedSubmission {
                before,
                after,
                message: messages.join(" · "),
                items: issues,
                preview,
            })
        })
        .map_err(Into::into)
    }

    fn submit_edits(
        &self,
        function: &FunctionId,
        model: &str,
        edit: &Edit,
        last: bool,
        path: &mut Vec<usize>,
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(Vec<String>, Vec<SubmitIssue>), Refusal> {
        let mut messages = Vec::new();
        let mut target_hints = Vec::new();
        if let Edit::Batch { edits } = edit {
            if edits.is_empty() && !last {
                issues.push(edit_issue(path, edit, refused("an edit of nothing"), None));
            }
            for (index, edit) in edits.iter().enumerate() {
                path.push(index);
                let (next_messages, next_hints) =
                    self.submit_edits(function, model, edit, last, path, issues)?;
                messages.extend(next_messages);
                target_hints.extend(next_hints);
                path.pop();
            }
            return Ok((messages, target_hints));
        }
        let of_variable =
            matches!(edit, Edit::ReadingOpen { item, .. } if item.starts_with("variable:"));
        if of_variable != last {
            return Ok((messages, target_hints));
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
            return Ok((messages, target_hints));
        }
        if !submission_matches(edit, function) {
            issues.push(edit_issue(
                path,
                edit,
                refused("one submission changes only its function's choices"),
                None,
            ));
            return Ok((messages, target_hints));
        }
        if !matches!(edit, Edit::ImageStructure { .. }) {
            if let Err(refusal) = self.submit_target(function, edit) {
                // Diagnostic only: a later edit may restore this target or introduce its
                // reference. Acceptance is decided by the final difference, never this hint.
                target_hints.push(edit_issue(path, edit, refusal, None));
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
        }
        if issues.len() != start {
            return Ok((messages, target_hints));
        }
        let requests = match self.requests_in(edit, Some(function)) {
            Ok(requests) if !requests.is_empty() => requests,
            Ok(_) => {
                issues.push(edit_issue(
                    path,
                    edit,
                    refused("a submission cannot save, discard, undo or redo"),
                    None,
                ));
                return Ok((messages, target_hints));
            }
            Err(r) => {
                issues.push(edit_issue(path, edit, r, None));
                return Ok((messages, target_hints));
            }
        };
        let point = self.on(&function.library, |wb| Ok(wb.session.trial_point()))?;
        for request in &requests {
            let applied = self.run(request);
            self.reads.borrow_mut().take();
            match applied {
                Ok(message) => messages.push(message),
                Err(r) => {
                    self.on(&function.library, |wb| {
                        wb.session.back_to(point).map_err(refused)
                    })?;
                    let sources = sources(edit)?;
                    if sources.is_empty() {
                        issues.push(edit_issue(path, edit, r, None));
                    } else {
                        for source in sources {
                            issues.push(edit_issue(path, edit, r.clone(), Some(source)));
                        }
                    }
                    return Ok((messages, target_hints));
                }
            }
        }
        Ok((messages, target_hints))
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

fn submission_matches(edit: &Edit, submitted: &FunctionId) -> bool {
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
        | Edit::ErrorName { function, .. } => function == submitted,
        Edit::Local(local) => &local.local.function == submitted,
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
            function::layout_subject(layout).is_some_and(|(library, nid)| {
                library == submitted.library && nid == submitted.function
            })
        }
        Edit::FunctionName { function, .. }
        | Edit::Param { function, .. }
        | Edit::Returns { function, .. }
        | Edit::Doc { function, .. }
        | Edit::ReturnsDoc { function, .. }
        | Edit::Error { function, .. }
        | Edit::FreebsdPage { function, .. }
        | Edit::Arity { function, .. }
        | Edit::NoArguments { function }
        | Edit::Carry { function, .. }
        | Edit::Paragraph { function, .. }
        | Edit::SeeAlso { function, .. }
        | Edit::Ready { function, .. }
        | Edit::Note { function, .. }
        | Edit::TakeSuggestion { function, .. }
        | Edit::AcceptFlow { function, .. } => function == submitted,
        Edit::ConstantValue { .. }
        | Edit::ConstantNew { .. }
        | Edit::ConstantKind { .. }
        | Edit::ConstantBase { .. }
        | Edit::ConstantFrom { .. }
        | Edit::ConstantRemoveValue { .. }
        | Edit::ConstantBind { .. }
        | Edit::ConstantUnbind { .. }
        | Edit::ConstantRemove { .. }
        | Edit::ConstantRename { .. }
        | Edit::ConstantMake { .. }
        | Edit::ConstantOwn { .. }
        | Edit::StructureReady { .. }
        | Edit::Take { .. }
        | Edit::TakeThere { .. }
        | Edit::Save { .. }
        | Edit::Undo
        | Edit::Redo
        | Edit::Discard
        | Edit::Batch { .. } => false,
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
