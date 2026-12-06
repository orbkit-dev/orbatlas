// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Documentation choices over a committed reference, never over a model's branch.
use std::collections::{BTreeMap, BTreeSet};

use atlas_api::{Edit, FunctionId, Step, StepState};
use atlas_app::annotations::normalize_reading_open_reason;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::answer::{Choice, OpenItem, TypedAnswer};
use super::{batch, Context};

pub(super) const PREFIX: &str = include_str!("doc-prefix.txt");
pub(super) const SCHEMA: &str = include_str!("doc-answer.schema.json");
pub(super) const REFUSAL: &str =
    "documentation pass edits only deferred documentation and replaces its old open reasons";

/// Eligibility and write authority come from the same shared manual-section definition.
pub(super) fn items(steps: &[Step]) -> Result<Vec<String>, String> {
    for kind in ["name", "arity", "returns"] {
        if !steps
            .iter()
            .any(|s| s.kind == kind && s.state == StepState::Done)
        {
            return Err(format!("{kind} is not done in the accepted reference"));
        }
    }
    if steps
        .iter()
        .any(|s| s.kind == "param" && s.state != StepState::Done)
    {
        return Err("parameters are not done in the accepted reference".into());
    }
    let items: Vec<_> = steps
        .iter()
        .filter(|s| atlas_api::words::documentation(&s.kind) && s.state != StepState::Done)
        .filter(|s| {
            s.notes
                .contains(&atlas_api::words::left_open("documentation pass"))
        })
        .map(atlas_api::words::step_key)
        .collect();
    if items.is_empty() {
        return Err("no documentation step is open with exactly documentation pass in the accepted reference".into());
    }
    Ok(items)
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answer {
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<Choice<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    returns: Option<Choice<String>>,
    parameters: Vec<Parameter>,
    errors: Vec<Choice<Error>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    open_items: Vec<OpenItem>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Parameter {
    position: usize,
    description: Choice<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Error {
    code: String,
    description: String,
}

pub(super) fn parse(text: &str, instructions: &BTreeMap<u64, String>) -> Result<Answer, String> {
    let typed = serde_json::from_str::<Answer>(text);
    let value: Value = serde_json::from_str(text).map_err(|_| "malformed documentation JSON")?;
    let schema: Value = serde_json::from_str(SCHEMA).expect("fixed documentation schema is JSON");
    super::answer::validate(&value, &schema, &schema, "answer")?;
    let answer = typed.map_err(|_| "duplicate fields or invalid documentation answer")?;
    let mut positions = BTreeSet::new();
    if answer
        .parameters
        .iter()
        .any(|parameter| !positions.insert(parameter.position))
    {
        return Err("documentation parameters repeat a position".into());
    }
    super::answer::check_evidence(&value, instructions, "answer")?;
    Ok(answer)
}

fn key(section: &str) -> Option<String> {
    atlas_api::words::manual_sections()
        .iter()
        .find(|(title, _)| *title == section)
        .and_then(|(_, by)| by.map(|kind| format!("step:{kind}")))
}

/// Conservative inverse of first_pass: no whole-entry copies, label rewrites or
/// declaration edits. The allow-list also protects a person's open documentation.
/// Both rungs must explicitly clear or replace every inherited deferral before the gate.
pub(super) fn allowed(context: &Context, batch: &Edit) -> bool {
    let Some(items) = context.documentation_items.as_ref() else {
        return false;
    };
    let mut replaced = BTreeSet::new();
    fn walk(
        context: &Context,
        items: &[String],
        replaced: &mut BTreeSet<String>,
        edit: &Edit,
    ) -> bool {
        let section = match edit {
            Edit::Batch { edits } => {
                return edits
                    .iter()
                    .all(|edit| walk(context, items, replaced, edit))
            }
            Edit::ReadingOpen {
                function,
                item,
                reason,
                ..
            } => {
                if function != &context.function
                    || !items.contains(item)
                    || reason.as_ref().is_some_and(|r| {
                        let reason = normalize_reading_open_reason(r);
                        reason.is_empty() || reason == "documentation pass"
                    })
                {
                    return false;
                }
                replaced.insert(item.clone());
                return true;
            }
            Edit::Doc { function, also, .. }
                if function == &context.function && also.is_empty() =>
            {
                "DESCRIPTION"
            }
            Edit::ReturnsDoc { function, also, .. }
                if function == &context.function && also.is_empty() =>
            {
                "RETURN VALUES"
            }
            Edit::Error { function, also, .. }
                if function == &context.function && also.is_empty() =>
            {
                "ERRORS"
            }
            Edit::SeeAlso { function, .. } if function == &context.function => "SEE ALSO",
            Edit::Carry {
                function, section, ..
            }
            | Edit::Paragraph {
                function, section, ..
            } if function == &context.function => match section {
                atlas_api::CarrySection::Description => "DESCRIPTION",
                atlas_api::CarrySection::ReturnValues => "RETURN VALUES",
                atlas_api::CarrySection::Errors => "ERRORS",
            },
            _ => return false,
        };
        key(section).is_some_and(|key| items.contains(&key))
    }
    walk(context, items, &mut replaced, batch) && items.iter().all(|item| replaced.contains(item))
}

pub(super) fn convert(
    answer: Answer,
    context: &Context,
    model: &str,
) -> Result<batch::Proposal, String> {
    let reading = batch::Reading {
        model,
        image: context
            .c
            .image
            .as_deref()
            .ok_or("documentation needs an image")?,
    };
    let function: &FunctionId = &context.function;
    let mut edits = Vec::new();
    let mut reason_source = None;
    for (param, choice) in answer.description.iter().map(|c| (None, c)).chain(
        answer
            .parameters
            .iter()
            .map(|p| (Some(p.position), &p.description)),
    ) {
        let source = reading.source(choice)?;
        reason_source.get_or_insert(source.clone());
        edits.push(Edit::Doc {
            function: function.clone(),
            param,
            text: choice.value.clone(),
            source,
            also: vec![],
        });
    }
    if let Some(choice) = &answer.returns {
        let source = reading.source(choice)?;
        reason_source.get_or_insert(source.clone());
        edits.push(Edit::ReturnsDoc {
            function: function.clone(),
            text: choice.value.clone(),
            source,
            also: vec![],
        });
    }
    for choice in &answer.errors {
        let source = reading.source(choice)?;
        reason_source.get_or_insert(source.clone());
        edits.push(Edit::Error {
            function: function.clone(),
            code: choice.value.code.clone(),
            text: choice.value.description.clone(),
            source,
            also: vec![],
        });
    }
    let mut reasons = BTreeMap::new();
    for open in &answer.open_items {
        if reasons
            .insert(
                open.item.clone(),
                (
                    Some(open.reason.value.clone()),
                    reading.source(&open.reason)?,
                ),
            )
            .is_some()
        {
            return Err("documentation reasons repeat an item".into());
        }
        reason_source.get_or_insert(reading.source(&open.reason)?);
    }
    let source =
        reason_source.ok_or("documentation answer needs prose or a sourced open reason")?;
    for item in context.documentation_items.as_ref().ok_or(REFUSAL)? {
        reasons
            .entry(item.clone())
            .or_insert((None, source.clone()));
    }
    edits.extend(
        reasons
            .into_iter()
            .map(|(item, (reason, source))| Edit::ReadingOpen {
                function: function.clone(),
                item,
                reason,
                source,
            }),
    );
    let batch = Edit::Batch { edits };
    if !super::batch::allowed(context, super::Pass::Doc, &batch) {
        return Err(REFUSAL.into());
    }
    Ok(batch::Proposal {
        answer: TypedAnswer::Doc(answer),
        batch,
    })
}
