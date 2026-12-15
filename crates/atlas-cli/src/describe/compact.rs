// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Describe's wire projection. Keep the API's rich values for editing and evidence.
use atlas_api::{Call, CodeLine, Said, Subject};
use serde_json::{json, Map, Value};

use super::{instructions, Context};
use std::collections::BTreeSet;

fn text(line: &CodeLine) -> String {
    line.tokens.iter().map(|t| t.text.as_str()).collect()
}

fn call_subject(call: &Call) -> Value {
    let mut subject = json!({"call":call.name,"passed":call.passed});
    if let Some(target) = &call.target {
        subject["target"] = json!(target);
    }
    subject
}

/// Keep semantic provenance once per subject/value/origin, without GUI mark glyphs.
fn marks(context: &Context) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    let mut marks = Vec::new();
    let mut add = |subject: Value, value: &str, said: Option<&Said>| {
        let said = said.map_or_else(
            || json!({"kind":"decompiler"}),
            |s| json!({"kind":s.kind,"words":s.words}),
        );
        let mark = json!({"subject":subject,"value":value,"said":said});
        if seen.insert(mark.to_string()) {
            marks.push(mark);
        }
    };
    add(
        json!({"function":context.function}),
        &context.c.name,
        context.c.said.as_ref(),
    );
    for line in context
        .c
        .lines
        .iter()
        .chain(context.assembly.lines.iter().map(|l| &l.line))
    {
        for token in &line.tokens {
            if token.subject.is_none() && token.said.is_none() {
                continue;
            }
            let mut subject = match &token.subject {
                Some(Subject::Call { call }) => line
                    .calls
                    .get(*call)
                    .map(call_subject)
                    .unwrap_or_else(|| json!({"call":token.text})),
                Some(subject) => json!(subject),
                None => json!({"token_kind":token.kind}),
            };
            if let Some(value) = token.value {
                subject = json!({"subject":subject,"merged_value":value});
            }
            add(subject, &token.text, token.said.as_ref());
        }
        for call in &line.calls {
            add(call_subject(call), &call.name, call.said.as_ref());
        }
    }
    marks
}

fn assembly(context: &Context) -> String {
    let instructions = instructions(&context.assembly);
    let mut lines = Vec::new();
    for line in &context.assembly.lines {
        if let Some(address) = line.address {
            // Exactly the gate's renderer, including operand spacing; notes are separate.
            lines.push(format!("{address:#x}  {}", instructions[&address]));
            let inline: String = line.note_at.map_or_else(String::new, |at| {
                line.line
                    .tokens
                    .iter()
                    .skip(at)
                    .map(|t| t.text.as_str())
                    .collect()
            });
            if !inline.is_empty() {
                lines.push(format!("; {inline}"));
            }
            lines.extend(
                line.notes
                    .iter()
                    .filter(|note| !inline.contains(note.as_str()))
                    .map(|note| format!("; {note}")),
            );
        } else {
            lines.push(text(&line.line));
            // Some API producers keep notes separately from comment tokens.
            for note in &line.notes {
                if !lines.last().is_some_and(|s| s.contains(note)) {
                    lines.push(format!("; {note}"));
                }
            }
        }
    }
    lines.join("\n")
}

pub(super) fn context(context: &Context) -> Value {
    let mut details = Map::new();
    for (key, value) in [
        ("warnings", json!(context.c.warnings)),
        ("c_banner", json!(context.c.banner)),
        ("assembly_banner", json!(context.assembly.banner)),
        ("merged_values", json!(context.c.values)),
        ("passed_along", json!(context.assembly.passed_along)),
        (
            "c_instructions",
            json!(context
                .c
                .lines
                .iter()
                .enumerate()
                .filter(|(_, l)| !l.addresses.is_empty())
                .map(|(line, l)| json!({"line":line,"addresses":l.addresses}))
                .collect::<Vec<_>>()),
        ),
    ] {
        if !value.is_null() && !value.as_array().is_some_and(Vec::is_empty) {
            details.insert(key.into(), value);
        }
    }
    let mut value = json!({
        "function":context.function,"nids":context.nids,
        "image":context.c.image,"address":context.c.address,
        "c":context.c.lines.iter().map(text).collect::<Vec<_>>().join("\n"),
        "assembly":assembly(context),"choice_marks":marks(context),
        "declaration":context.declaration,"types":context.types,"layouts":context.layouts,
        "accepted_callees":context.accepted_callees,"unavailable_callees":context.unavailable_callees,
        "reading":context.reading,"steps":context.steps,
    });
    if !details.is_empty() {
        value["code_details"] = Value::Object(details);
    }
    if let Some(items) = &context.documentation_items {
        value["documentation_items"] = json!(items);
    }
    value
}

#[cfg(test)]
mod tests {
    use atlas_api::Atlas;
    use atlas_fake::Fake;

    use super::*;

    fn function(fake: &Fake, name: &str) -> atlas_api::FunctionId {
        fake.recording()
            .c
            .iter()
            .find(|c| c.name == name)
            .unwrap()
            .function
            .clone()
    }

    #[test]
    fn synthetic_context_budget_with_old_token_encoding_control() {
        let fake = Fake::tiny();
        let id = function(&fake, "fn_ba0");
        let context = super::super::context(&fake, &id).unwrap();
        let compact = serde_json::to_value(&context).unwrap();
        // Recreate the previous Context from the very same API values, only here.
        let mut old = compact.clone();
        for field in ["image", "address", "choice_marks", "code_details"] {
            old.as_object_mut().unwrap().remove(field);
        }
        old["c"] = json!(context.c);
        old["assembly"] = json!(context.assembly);
        let (small, large) = (compact.to_string().len(), old.to_string().len());
        eprintln!("synthetic context: compact={small} old={large} bytes");
        const BUDGET: usize = 16 * 1024;
        const FACTOR: usize = 4;
        assert!(small < BUDGET, "{small} >= {BUDGET}");
        assert!(
            large > BUDGET,
            "control: old encoding must exceed budget: {large}"
        );
        assert!(
            small * FACTOR <= large,
            "{small} is not {FACTOR} times smaller than {large}"
        );
        assert_eq!(
            compact["c"],
            context
                .c
                .lines
                .iter()
                .map(text)
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(compact["assembly"].is_string());
        assert_eq!(compact["reading"], json!(context.reading));
        assert_eq!(compact["steps"], json!(context.steps));
        for (field, expected) in [
            ("reading", json!(context.reading)),
            ("steps", json!(context.steps)),
        ] {
            let mut dropped = compact.clone();
            dropped.as_object_mut().unwrap().remove(field);
            assert_ne!(
                dropped[field], expected,
                "control: {field} identifies unresolved work"
            );
        }
    }

    #[test]
    fn choice_marks_keep_names_and_decompiler_origins_with_removal_control() {
        let fake = Fake::tiny();
        let id = function(&fake, "sceTinyErrnoWrapper");
        let mut context = super::super::context(&fake, &id).unwrap();
        // This is the actual names/ origin, not a declaration guessed from C.
        assert_eq!(context.c.said.as_ref().unwrap().kind, "names");
        // Use the identical spelling as a default too: text alone cannot tell them apart.
        let mut default = context
            .c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find(|t| t.subject.is_some())
            .unwrap()
            .clone();
        default.text.clone_from(&context.c.name);
        default.said = None;
        context.c.lines[0].tokens.push(default.clone());
        context.c.lines[0].tokens.push(default);
        let sent = serde_json::to_value(&context).unwrap();
        let distinguishes = |value: &Value| {
            let marks = value["choice_marks"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            ["names", "decompiler"].iter().all(|kind| {
                marks
                    .iter()
                    .any(|m| m["value"] == context.c.name && m["said"]["kind"] == *kind)
            })
        };
        assert!(distinguishes(&sent));
        let marks = sent["choice_marks"].as_array().unwrap();
        assert_eq!(
            marks
                .iter()
                .filter(|m| m["value"] == context.c.name && m["said"]["kind"] == "decompiler")
                .count(),
            1
        );
        let mut dropped = sent;
        dropped.as_object_mut().unwrap().remove("choice_marks");
        assert!(
            !distinguishes(&dropped),
            "control: identical plain spellings lose their origins"
        );
    }

    #[test]
    fn semantic_notes_and_metadata_survive_without_gui_tokens_with_removal_control() {
        let fake = Fake::tiny();
        let id = function(&fake, "sceTinyPassesSecond");
        let mut context = super::super::context(&fake, &id).unwrap();
        let line = context
            .assembly
            .lines
            .iter_mut()
            .find(|l| l.address.is_some())
            .unwrap();
        line.notes
            .push("invented SDK gate and rdi argument note".into());
        let original = instructions(&context.assembly);
        let sent = serde_json::to_value(&context).unwrap();
        assert!(sent["assembly"]
            .as_str()
            .unwrap()
            .contains("; invented SDK gate and rdi argument note"));
        assert_eq!(instructions(&context.assembly), original);
        if !context.assembly.passed_along.is_empty() {
            assert_eq!(
                sent["code_details"]["passed_along"],
                json!(context.assembly.passed_along)
            );
        }
        for (address, instruction) in original {
            assert!(sent["assembly"]
                .as_str()
                .unwrap()
                .lines()
                .any(|l| l == format!("{address:#x}  {instruction}")));
        }
        for line in &mut context.assembly.lines {
            line.notes.retain(|n| !n.contains("invented SDK"));
        }
        assert!(!serde_json::to_value(&context).unwrap()["assembly"]
            .as_str()
            .unwrap()
            .contains("invented SDK"));
        // Controls for the retained stable item identities live in reading/steps,
        // independently of the presentation marks above.
        assert_eq!(fake.reading(fake.revision(), &id).unwrap(), context.reading);
    }
}
