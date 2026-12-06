// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Pure translation only: submission and the application gate belong to submit_function.
use atlas_api::{
    CustomizeLocal, Edit, FunctionId, InternalPrototype, LocalId, Param, Part, Source,
};
use serde::Serialize;

use super::answer::{Answer, Choice};

#[derive(Debug, Serialize)]
pub(super) struct Proposal {
    pub answer: Answer,
    pub batch: Edit,
}

struct Reading<'a> {
    model: &'a str,
    image: &'a str,
}

impl Reading<'_> {
    fn source<T>(&self, choice: &Choice<T>) -> Result<Source, String> {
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
        return Err("the edit API cannot set a variadic signature".into());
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
    if answer.signature.value.variadic {
        return Err("the edit API cannot set a variadic signature".into());
    }
    let reading = Reading { model, image };
    reading.source(&answer.name)?;
    let mut edits = Vec::new();
    let mut description = answer.description.value.clone();
    let doc_source = reading.source(&answer.description)?;
    for effect in &answer.side_effects {
        reading.shared(&doc_source, effect)?;
        description.push_str(&format!(" Side effect: {}", effect.value));
    }
    if let Some(address) = function.function.strip_prefix("fn_") {
        let address = u64::from_str_radix(address, 16)
            .map_err(|_| "internal function identity needs a hexadecimal address")?;
        reading.shared(&doc_source, &answer.name)?;
        reading.shared(&doc_source, &answer.signature)?;
        reading.shared(&doc_source, &answer.returns)?;
        description.push_str(&format!(" Return: {}", answer.returns.value));
        let mut names = vec![String::new(); answer.parameters.len()];
        for parameter in &answer.parameters {
            reading.shared(&doc_source, &parameter.name)?;
            reading.shared(&doc_source, &parameter.ty)?;
            reading.shared(&doc_source, &parameter.description)?;
            names[parameter.position] = parameter.name.value.clone();
            description.push_str(&format!(
                " {}: {}",
                parameter.name.value, parameter.description.value
            ));
        }
        for error in &answer.errors {
            reading.shared(&doc_source, error)?;
            description.push_str(&format!(
                " Error {}: {}",
                error.value.code, error.value.description
            ));
        }
        edits.push(Edit::Label {
            function: function.clone(),
            address,
            name: answer.name.value.clone(),
            source: doc_source,
            prototype: Some(prototype(&answer.signature.value, &names)?),
            description: Some(description),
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
        if arity == 0 && !answer.parameters.is_empty() {
            // The application's Arity(0) means no arguments of any ABI class.
            return Err("batch conversion cannot choose zero integer arity for a nonempty parameter list: the edit API declares no arguments".into());
        }
        // Arity(0) writes params: [] itself; a following NoArguments would refuse it as redundant.
        edits.push(Edit::Arity {
            function: function.clone(),
            arity,
            source: signature_source.clone(),
            also: vec![],
        });
        edits.push(Edit::Returns {
            function: function.clone(),
            ty: answer.signature.value.return_type.clone(),
            source: signature_source,
            also: vec![],
        });
        edits.push(Edit::Doc {
            function: function.clone(),
            param: None,
            text: description,
            source: doc_source,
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
            edits.push(Edit::Doc {
                function: function.clone(),
                param: Some(parameter.position),
                text: parameter.description.value.clone(),
                source: reading.source(&parameter.description)?,
                also: vec![],
            });
        }
        edits.push(Edit::ReturnsDoc {
            function: function.clone(),
            text: answer.returns.value.clone(),
            source: reading.source(&answer.returns)?,
            also: vec![],
        });
        for error in &answer.errors {
            edits.push(Edit::Error {
                function: function.clone(),
                code: error.value.code.clone(),
                text: error.value.description.clone(),
                source: reading.source(error)?,
                also: vec![],
            });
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
        reading.shared(&source, &internal.description)?;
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
            description: Some(internal.description.value.clone()),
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
        if open.item.trim().is_empty() || open.reason.value.trim().is_empty() {
            return Err("open items need a key and a nonempty reason".into());
        }
        edits.push(Edit::ReadingOpen {
            function: function.clone(),
            item: open.item.clone(),
            reason: Some(open.reason.value.clone()),
            source: reading.source(&open.reason)?,
        });
    }
    Ok(Proposal {
        answer,
        batch: Edit::Batch { edits },
    })
}
