// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The provider answer. Confidence and evidence remain available beside the converted batch.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Answer {
    pub name: Choice<String>,
    pub signature: Choice<Signature>,
    pub parameters: Vec<Parameter>,
    pub locals: Vec<Local>,
    pub internal_functions: Vec<Internal>,
    pub globals: Vec<Global>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub open_items: Vec<OpenItem>,
}

impl Answer {
    /// A weak choice must not be hidden by stronger ones in the same atomic batch.
    pub fn confidence(&self) -> f64 {
        minimum(&serde_json::to_value(self).expect("typed answer serializes"))
    }
}

pub(super) fn minimum(value: &Value) -> f64 {
    match value {
        Value::Object(object) => object.values().map(minimum).fold(
            object
                .get("confidence")
                .and_then(Value::as_f64)
                .unwrap_or(1.0),
            f64::min,
        ),
        Value::Array(values) => values.iter().map(minimum).fold(1.0, f64::min),
        _ => 1.0,
    }
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(super) enum TypedAnswer {
    First(Answer),
    Doc(super::doc::Answer),
}

impl TypedAnswer {
    pub fn confidence(&self) -> f64 {
        match self {
            Self::First(answer) => answer.confidence(),
            Self::Doc(answer) => {
                minimum(&serde_json::to_value(answer).expect("doc answer serializes"))
            }
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OpenItem {
    pub item: String,
    pub reason: Choice<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choice<T> {
    pub value: T,
    pub confidence: f64,
    pub evidence: Vec<Evidence>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Evidence {
    pub address: u64,
    pub instruction: String,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Signature {
    pub return_type: String,
    pub parameter_types: Vec<String>,
    pub variadic: bool,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Parameter {
    pub position: usize,
    pub name: Choice<String>,
    pub ty: Choice<String>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Local {
    pub storage: atlas_api::Storage,
    pub name: Choice<String>,
    pub ty: Choice<String>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Internal {
    pub address: u64,
    pub parameter_names: Vec<Choice<String>>,
    pub name: Choice<String>,
    pub signature: Choice<Signature>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Global {
    pub address: u64,
    pub size: u64,
    pub name: Choice<String>,
    pub ty: Choice<String>,
}

pub(super) fn parse(text: &str, instructions: &BTreeMap<u64, String>) -> Result<Answer, String> {
    // Parse the typed value directly first: serde rejects duplicate fields. Its diagnostics
    // can include untrusted provider content, so only our schema's paths enter a refusal.
    let typed = serde_json::from_str::<Answer>(text);
    let value: Value = serde_json::from_str(text).map_err(|e| {
        format!(
            "malformed answer JSON at line {}, column {}",
            e.line(),
            e.column()
        )
    })?;
    let schema: Value = serde_json::from_str(super::SCHEMA).expect("fixed schema is JSON");
    validate(&value, &schema, &schema, "answer")?;
    let answer =
        typed.map_err(|_| "answer has duplicate fields or an invalid typed value".to_string())?;
    check_evidence(&value, instructions, "answer")?;
    let mut positions = BTreeSet::new();
    for parameter in &answer.parameters {
        if !positions.insert(parameter.position) {
            return Err("parameters repeat a position".into());
        }
        if answer
            .signature
            .value
            .parameter_types
            .get(parameter.position)
            != Some(&parameter.ty.value)
        {
            return Err("parameter type or position disagrees with signature".into());
        }
    }
    if positions.len() != answer.signature.value.parameter_types.len() {
        return Err("parameters must describe every signature parameter".into());
    }
    Ok(answer)
}

/// The small vocabulary used by the committed schema. Keeping validation and the prompt on
/// the same schema makes every required field and nested choice receive the same refusals.
pub(super) fn validate(
    value: &Value,
    schema: &Value,
    root: &Value,
    path: &str,
) -> Result<(), String> {
    if let Some(reference) = schema["$ref"].as_str() {
        return validate(
            value,
            root.pointer(reference.strip_prefix('#').expect("local schema reference"))
                .expect("schema reference exists"),
            root,
            path,
        );
    }
    if let Some(alternatives) = schema["oneOf"].as_array() {
        return if alternatives
            .iter()
            .filter(|s| validate(value, s, root, path).is_ok())
            .count()
            == 1
        {
            Ok(())
        } else {
            Err(format!(
                "{path}: expected one storage identity (register or stack)"
            ))
        };
    }
    match schema["type"].as_str().expect("schema node has a type") {
        "object" => {
            let object = value
                .as_object()
                .ok_or_else(|| format!("{path}: expected object"))?;
            let properties = schema["properties"].as_object().expect("object properties");
            for key in schema["required"].as_array().expect("required fields") {
                let key = key.as_str().expect("field name");
                if !object.contains_key(key) {
                    return Err(format!("{path}.{key}: missing field"));
                }
            }
            if object.keys().any(|key| !properties.contains_key(key)) {
                return Err(format!("{path}: unsupported field"));
            }
            for (key, child_schema) in properties {
                if let Some(child) = object.get(key) {
                    validate(child, child_schema, root, &format!("{path}.{key}"))?;
                }
            }
        }
        "array" => {
            let array = value
                .as_array()
                .ok_or_else(|| format!("{path}: expected array"))?;
            if array.len() < schema["minItems"].as_u64().unwrap_or(0) as usize {
                return Err(format!("{path}: evidence must not be empty"));
            }
            for (i, child) in array.iter().enumerate() {
                validate(child, &schema["items"], root, &format!("{path}[{i}]"))?;
            }
        }
        "string" => {
            if value.as_str().is_none_or(|s| s.trim().is_empty()) {
                return Err(format!("{path}: expected nonempty string"));
            }
        }
        "integer" => {
            if value
                .as_u64()
                .is_none_or(|n| n < schema["minimum"].as_u64().unwrap_or(0))
            {
                return Err(format!("{path}: integer is missing or below its minimum"));
            }
        }
        "number" => {
            if value
                .as_f64()
                .is_none_or(|n| !n.is_finite() || !(0.0..=1.0).contains(&n))
            {
                return Err(format!("{path}: confidence must be in [0,1]"));
            }
        }
        "boolean" => {
            if !value.is_boolean() {
                return Err(format!("{path}: expected boolean"));
            }
        }
        _ => unreachable!("fixed schema vocabulary"),
    }
    Ok(())
}

pub(super) fn check_evidence(
    value: &Value,
    instructions: &BTreeMap<u64, String>,
    path: &str,
) -> Result<(), String> {
    match value {
        Value::Object(object) => {
            if let Some(evidence) = object.get("evidence").and_then(Value::as_array) {
                for item in evidence {
                    let address = item["address"].as_u64().expect("schema validated address");
                    let printed = instructions.get(&address);
                    if printed.map(|text| atlas_app::reading::normalize_instruction(text))
                        != item["instruction"]
                            .as_str()
                            .map(atlas_app::reading::normalize_instruction)
                    {
                        let detail = match printed {
                            Some(text) => format!("the listing prints {text:?}"),
                            None => "the listing has no instruction there".into(),
                        };
                        return Err(format!("{path}.evidence: instruction does not match the assembly at 0x{address:x}: {detail}"));
                    }
                }
            }
            for (key, child) in object {
                check_evidence(child, instructions, &format!("{path}.{key}"))?;
            }
        }
        Value::Array(array) => {
            for (i, child) in array.iter().enumerate() {
                check_evidence(child, instructions, &format!("{path}[{i}]"))?;
            }
        }
        _ => {}
    }
    Ok(())
}
