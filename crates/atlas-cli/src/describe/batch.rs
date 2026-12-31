// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Pure translation only: submission and the application gate belong to submit_function.
use atlas_api::{
    Atlas, CustomizeLocal, Edit, FunctionId, InternalPrototype, LocalId, Param, Part,
    ReadingOpenStatus, Source, SubmitFunction,
};
use atlas_app::annotations::normalize_reading_open_reason;
use serde::Serialize;

use super::answer::{Answer, Choice};

#[derive(Debug, Serialize)]
pub(super) struct Proposal {
    pub answer: super::answer::TypedAnswer,
    pub batch: Edit,
}

pub(super) struct Reading<'a> {
    pub model: &'a str,
    pub image: &'a str,
}

impl Reading<'_> {
    pub fn source<T>(&self, choice: &Choice<T>) -> Result<Source, String> {
        // The API's edits take one source. Refuse rather than discard additional evidence.
        let [evidence] = choice.evidence.as_slice() else {
            return Err("batch conversion needs exactly one instruction per choice".into());
        };
        Ok(Source::ModelReading {
            model: self.model.into(),
            image: self.image.into(),
            at: format!("{:#x}", evidence.address),
            insn: evidence.instruction.clone(),
        })
    }

    fn shared<T>(&self, source: &Source, choice: &Choice<T>) -> Result<(), String> {
        if *source != self.source(choice)? {
            return Err("choices combined in one edit must cite the same instruction".into());
        }
        Ok(())
    }
}

fn prototype(
    signature: &super::answer::Signature,
    names: &[String],
) -> Result<InternalPrototype, String> {
    if signature.variadic {
        return Err(
            "an internal function's prototype in annotations/ holds no variadic list".into(),
        );
    }
    if names.len() != signature.parameter_types.len() {
        return Err("internal parameter names must match the signature's parameter count".into());
    }
    Ok(InternalPrototype {
        returns: signature.return_type.clone(),
        params: names
            .iter()
            .zip(&signature.parameter_types)
            .map(|(name, ty)| Param {
                name: name.clone(),
                ty: ty.clone(),
            })
            .collect(),
    })
}

pub(super) fn convert(
    answer: Answer,
    function: &FunctionId,
    model: &str,
    image: &str,
) -> Result<Proposal, String> {
    if model.trim().is_empty() || image.trim().is_empty() {
        return Err("batch conversion needs a model and image".into());
    }
    let reading = Reading { model, image };
    reading.source(&answer.name)?;
    let mut edits = Vec::new();
    if let Some(address) = function.function.strip_prefix("fn_") {
        let address = u64::from_str_radix(address, 16)
            .map_err(|_| "internal function identity needs a hexadecimal address")?;
        let source = reading.source(&answer.name)?;
        reading.shared(&source, &answer.signature)?;
        let mut names = vec![String::new(); answer.parameters.len()];
        for parameter in &answer.parameters {
            reading.shared(&source, &parameter.name)?;
            reading.shared(&source, &parameter.ty)?;
            names[parameter.position] = parameter.name.value.clone();
        }
        edits.push(Edit::Label {
            function: function.clone(),
            address,
            name: answer.name.value.clone(),
            source,
            prototype: Some(prototype(&answer.signature.value, &names)?),
            description: None,
        });
    } else {
        // FunctionName deliberately has no source: the ordinary gate checks its NID.
        edits.push(Edit::FunctionName {
            function: function.clone(),
            name: answer.name.value.clone(),
        });
        let signature_source = reading.source(&answer.signature)?;
        let arity =
            atlas_app::api::function::integer_arity(&answer.signature.value.parameter_types)?;
        let variadic = answer.signature.value.variadic;
        if variadic && answer.parameters.is_empty() {
            return Err(
                "a variadic signature needs the fixed parameters before its variable list".into(),
            );
        }
        if !variadic && arity == 0 && !answer.parameters.is_empty() {
            // The application's Arity(0) means no arguments of any ABI class.
            return Err("batch conversion cannot choose zero integer arity for a nonempty parameter list: the edit API declares no arguments".into());
        }
        // Arity(0) writes params: [] itself; a following NoArguments would refuse it as redundant.
        // A variadic function has no fixed count: the parameters listed are those before the `...`.
        edits.push(if variadic {
            Edit::Variadic {
                function: function.clone(),
                source: signature_source.clone(),
                also: vec![],
            }
        } else {
            Edit::Arity {
                function: function.clone(),
                arity,
                source: signature_source.clone(),
                also: vec![],
            }
        });
        edits.push(Edit::Returns {
            function: function.clone(),
            ty: answer.signature.value.return_type.clone(),
            source: signature_source,
            also: vec![],
        });
        let mut parameters: Vec<_> = answer.parameters.iter().collect();
        parameters.sort_by_key(|parameter| parameter.position);
        for parameter in parameters {
            // A missing slot is added in its type's ABI class before its name is set.
            for (part, choice) in [(Part::Type, &parameter.ty), (Part::Name, &parameter.name)] {
                edits.push(Edit::Param {
                    function: function.clone(),
                    index: parameter.position,
                    part,
                    text: choice.value.clone(),
                    source: reading.source(choice)?,
                    also: vec![],
                });
            }
        }
    }
    for local in &answer.locals {
        let source = reading.source(&local.name)?;
        reading.shared(&source, &local.ty)?;
        edits.push(Edit::Local(CustomizeLocal {
            local: LocalId {
                function: function.clone(),
                storage: local.storage.clone(),
            },
            name: local.name.value.clone(),
            ty: local.ty.value.clone(),
            array: None,
            source,
        }));
    }
    for internal in &answer.internal_functions {
        let source = reading.source(&internal.name)?;
        reading.shared(&source, &internal.signature)?;
        let mut names = Vec::new();
        for name in &internal.parameter_names {
            reading.shared(&source, name)?;
            names.push(name.value.clone());
        }
        edits.push(Edit::Label {
            function: function.clone(),
            address: internal.address,
            name: internal.name.value.clone(),
            source,
            prototype: Some(prototype(&internal.signature.value, &names)?),
            description: None,
        });
    }
    for global in &answer.globals {
        let source = reading.source(&global.name)?;
        reading.shared(&source, &global.ty)?;
        edits.push(Edit::GlobalVariable {
            function: function.clone(),
            at: global.address,
            size: global.size,
            name: global.name.value.clone(),
            ty: Some(global.ty.value.clone()),
            source,
            structure: None,
        });
    }
    for open in &answer.open_items {
        if open.item.trim().is_empty()
            || normalize_reading_open_reason(&open.reason.value).is_empty()
        {
            return Err("open items need a key and a nonempty reason".into());
        }
        edits.push(Edit::ReadingOpen {
            function: function.clone(),
            item: open.item.clone(),
            reason: Some(open.reason.value.clone()),
            source: reading.source(&open.reason)?,
        });
    }
    let batch = Edit::Batch { edits };
    if !first_pass(&batch) {
        return Err(FIRST_PASS_REFUSAL.into());
    }
    Ok(Proposal {
        answer: super::answer::TypedAnswer::First(answer),
        batch,
    })
}

/// A typed answer gives reasons but cannot remove one. The application's own preview of the batch
/// says which saved reasons are of something the function no longer has, or of a key that is another
/// variable now. Their removals go first, so a reason the answer gives under such a key is a new
/// one. A preview costs seconds, so only a function that has a reason saved gets one. An item left
/// without a reason is still refused by the gate. An unverified reason is not removed: the answer
/// confirms it by giving it again.
pub(super) fn remove_stale_reasons(
    atlas: &dyn Atlas,
    reading: &atlas_api::Reading,
    model: &str,
    proposal: &mut Proposal,
) -> Result<(), String> {
    if !reading.may_go_stale() {
        return Ok(());
    }
    let super::answer::TypedAnswer::First(answer) = &proposal.answer else {
        return Ok(());
    };
    // A removal keeps no source; the edit still names the model's reading, as each of its edits.
    let source = Reading {
        model,
        image: &reading.image,
    }
    .source(&answer.name)?;
    // A batch that cannot be previewed gets the same refusal when it is submitted.
    let Ok(preview) = atlas.preview_submit_function(SubmitFunction {
        against: atlas.revision(),
        function: reading.function.clone(),
        model: model.into(),
        batch: proposal.batch.clone(),
    }) else {
        return Ok(());
    };
    let Edit::Batch { edits } = &mut proposal.batch else {
        return Ok(());
    };
    let removals = preview
        .reading
        .items
        .iter()
        .filter(|i| {
            i.stale.as_ref().is_some_and(|s| {
                matches!(
                    s.status,
                    ReadingOpenStatus::Orphan | ReadingOpenStatus::Moved
                )
            })
        })
        .map(|i| Edit::ReadingOpen {
            function: reading.function.clone(),
            item: i.key.clone(),
            reason: None,
            source: source.clone(),
        });
    edits.splice(0..0, removals);
    Ok(())
}

/// Both conversation rungs use this policy before the ordinary submission gate.
pub(super) fn allowed(context: &super::Context, pass: super::Pass, edit: &Edit) -> bool {
    match pass {
        super::Pass::First => first_pass(edit),
        super::Pass::Doc => super::doc::allowed(context, edit),
    }
}

pub(super) const FIRST_PASS_REFUSAL: &str =
    "first pass leaves documentation open with reason documentation pass";

/// One policy for converted typed answers and native tool submissions. Missing reasons
/// still reach the ordinary completeness gate; explicit documentation reasons must be exact.
/// See docs/describe.md for the generator fields audited here. Keep this match exhaustive
/// so adding an edit requires deciding whether it can write documentation.
pub(super) fn first_pass(edit: &Edit) -> bool {
    match edit {
        Edit::Batch { edits } => edits.iter().all(first_pass),
        Edit::ReadingOpen {
            item,
            reason: Some(reason),
            ..
        } if item
            .strip_prefix("step:")
            .map(|key| key.split(':').next().unwrap_or(key))
            .is_some_and(atlas_api::words::documentation)
            || item.starts_with("function:") =>
        {
            normalize_reading_open_reason(reason) == "documentation pass"
        }
        Edit::Doc { .. }
        | Edit::ReturnsDoc { .. }
        | Edit::Error { .. }
        | Edit::ErrorName { .. }
        | Edit::FreebsdPage { .. }
        | Edit::Carry { .. }
        | Edit::Paragraph { .. }
        | Edit::SeeAlso { .. }
        | Edit::Take { .. }
        | Edit::TakeThere { .. }
        | Edit::Label {
            description: Some(_),
            ..
        } => false,
        Edit::ReadingOpen { .. }
        | Edit::FunctionName { .. }
        | Edit::Param { .. }
        | Edit::Returns { .. }
        | Edit::Arity { .. }
        | Edit::Variadic { .. }
        | Edit::NoArguments { .. }
        | Edit::Structure { .. }
        | Edit::Field { .. }
        | Edit::Split { .. }
        | Edit::Merge { .. }
        | Edit::Local(_)
        | Edit::Value { .. }
        | Edit::SplitLocal { .. }
        | Edit::ImageStructure { .. }
        | Edit::Label {
            description: None, ..
        }
        | Edit::Global { .. }
        | Edit::GlobalScalar { .. }
        | Edit::GlobalVariable { .. }
        | Edit::Object { .. }
        | Edit::GlobalInstance { .. }
        | Edit::GlobalField { .. }
        | Edit::Restructure { .. }
        | Edit::ConstantValue { .. }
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
        | Edit::Ready { .. }
        | Edit::Note { .. }
        | Edit::TakeSuggestion { .. }
        | Edit::AcceptFlow { .. }
        | Edit::BindStructure { .. }
        | Edit::AddField { .. }
        | Edit::Opaque { .. }
        | Edit::StructureSize { .. }
        | Edit::StructureReady { .. }
        | Edit::StructureUnsure { .. }
        | Edit::RemoveField { .. }
        | Edit::TakeFreebsd { .. }
        | Edit::MergeRanges { .. }
        | Edit::MoveToStructures { .. }
        | Edit::Save { .. }
        | Edit::Undo
        | Edit::Redo
        | Edit::Discard => true,
    }
}
