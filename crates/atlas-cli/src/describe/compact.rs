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

/// Collect only stated provenance, without GUI mark glyphs.
fn source_marks(context: &Context) -> Vec<Value> {
    let mut seen = BTreeSet::new();
    let mut marks = Vec::new();
    let mut add = |subject: Value, value: &str, said: Option<&Said>| {
        let mut mark = json!({"subject":subject,"value":value});
        if let Some(said) = said {
            mark["said"] = json!({"kind":said.kind,"words":said.words});
        }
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

/// An unmarked occurrence adds no origin when another names the same choice.
/// Apply this to every subject kind, independent of C/listing order. Distinct
/// explicitly stated origins remain visible rather than choosing between them.
fn marks(context: &Context) -> Vec<Value> {
    let mut marks = source_marks(context);
    let choice = |mark: &Value| json!([mark["subject"], mark["value"]]).to_string();
    let known: BTreeSet<_> = marks
        .iter()
        .filter(|mark| mark.get("said").is_some())
        .map(choice)
        .collect();
    marks.retain(|mark| mark.get("said").is_some() || !known.contains(&choice(mark)));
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
        "c":context.c.lines.iter().map(|line| atlas_app::api::code::model_c_line(line, &context.types)).collect::<Vec<_>>().join("\n"),
        "assembly":assembly(context),"choice_marks":marks(context),
        "declaration":context.declaration,"types":context.types,"layouts":context.layouts,
        "accepted_callees":context.accepted_callees,"unavailable_callees":context.unavailable_callees,
        "callers":context.callers,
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
    fn model_c_uses_c_types_with_unchanged_spelling_and_identifier_controls() {
        use atlas_api::{Token, TokenKind};

        let fake = Fake::tiny();
        let id = function(&fake, "fn_ba0");
        let mut context = super::super::context(&fake, &id).unwrap();
        let original = context.c.lines[0].clone();
        let base: atlas_api::TypeCard = serde_json::from_value(json!({
            "name":"", "shape":"base", "size":null, "fields":[], "chain":[],
            "base":null, "values":[], "from":"synthetic built-in", "why":null
        }))
        .unwrap();
        context.types = [
            "int1",
            "int2",
            "int4",
            "int8",
            "uint1",
            "uint2",
            "uint4",
            "uint8",
            "undefined1",
            "undefined2",
            "undefined4",
            "undefined8",
            "xunknown1",
            "xunknown2",
            "xunknown4",
            "xunknown8",
            "float4",
            "float8",
        ]
        .iter()
        .map(|name| atlas_api::TypeCard {
            name: (*name).into(),
            ..base.clone()
        })
        .collect();
        for (input, expected) in [
            ("int4", "int32_t"),
            ("uint8", "uint64_t"),
            ("undefined8", "uint64_t"),
            (
                "xunknown1 xunknown2 xunknown4 xunknown8",
                "uint8_t uint16_t uint32_t uint64_t",
            ),
            ("float4 float8", "float double"),
            ("struct undefined8 *", "struct undefined8 *"),
            ("float10 float16 code", "float10 float16 code"),
            ("const int4 *", "const int32_t *"),
            ("int1 int2 int8", "int8_t int16_t int64_t"),
            ("uint1 uint2 uint4", "uint8_t uint16_t uint32_t"),
            (
                "undefined1 undefined2 undefined4",
                "uint8_t uint16_t uint32_t",
            ),
            (
                "int32_t uint64_t bool char *",
                "int32_t uint64_t bool char *",
            ),
            ("InventedType int4_suffix", "InventedType int4_suffix"),
        ] {
            for kind in [TokenKind::Type, TokenKind::Variable, TokenKind::Comment] {
                context.c.lines = vec![atlas_api::CodeLine {
                    tokens: vec![Token {
                        text: input.into(),
                        kind,
                        subject: None,
                        value: None,
                        said: None,
                    }],
                    ..original.clone()
                }];
                let prompt = super::super::Prompt::new(&context);
                let sent: Value = serde_json::from_str(
                    prompt.function.strip_prefix("FUNCTION_CONTEXT\n").unwrap(),
                )
                .unwrap();
                assert_eq!(
                    sent["c"],
                    if kind == TokenKind::Type {
                        expected
                    } else {
                        input
                    }
                );
                assert_eq!(
                    text(&context.c.lines[0]),
                    input,
                    "rich API text stays intact"
                );
                if input != expected && kind == TokenKind::Type {
                    assert_ne!(
                        sent["c"], input,
                        "control: raw tokens retain the rejected spelling"
                    );
                }
            }
        }
        // A declared name must retain its identity even when it resembles a built-in.
        for shape in [
            atlas_api::TypeShape::Structure,
            atlas_api::TypeShape::Typedef,
        ] {
            context.c.lines[0].tokens[0].text = "undefined8 *".into();
            context.c.lines[0].tokens[0].kind = TokenKind::Type;
            let card = context
                .types
                .iter_mut()
                .find(|t| t.name == "undefined8")
                .unwrap();
            card.shape = shape;
            let sent = super::context(&context);
            assert_eq!(sent["c"], "undefined8 *");
            context
                .types
                .iter_mut()
                .find(|t| t.name == "undefined8")
                .unwrap()
                .shape = atlas_api::TypeShape::Base;
            assert_eq!(
                super::context(&context)["c"],
                "uint64_t *",
                "control: the same spelling as a built-in is mapped"
            );
        }
    }

    #[test]
    fn recorded_decompiler_unknown_return_is_rendered_with_raw_spelling_control() {
        let fake = Fake::tiny();
        let raw = fake
            .recording()
            .c
            .iter()
            .find(|c| {
                c.lines.first().is_some_and(|l| {
                    l.tokens.first().is_some_and(|t| {
                        t.kind == atlas_api::TokenKind::Type && t.text == "xunknown8"
                    })
                })
            })
            .expect("synthetic decompiler recording has an unknown-width return");
        let ctx = super::super::context(&fake, &raw.function).unwrap();
        let compact = super::context(&ctx);
        assert!(compact["c"]
            .as_str()
            .unwrap()
            .starts_with(&format!("uint64_t {}(", raw.name)));
        assert!(
            text(&raw.lines[0]).starts_with("xunknown8 "),
            "control: the recording retains the actual unsupported decompiler output"
        );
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
                .map(|line| atlas_app::api::code::model_c_line(line, &context.types))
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
    fn accepted_call_merges_c_and_listing_origins_with_unmerged_control() {
        let fake = Fake::tiny();
        let id = function(&fake, "sceTinyPassesSecond");
        let context = super::super::context(&fake, &id).unwrap();
        let callee_marks = |marks: Vec<Value>| {
            marks
                .into_iter()
                .filter(|m| m["value"] == "sceTinyTakesPath")
                .collect::<Vec<_>>()
        };
        let sent = serde_json::to_value(&context).unwrap();
        let merged = callee_marks(sent["choice_marks"].as_array().unwrap().clone());
        assert_eq!(merged.len(), 1, "{merged:?}");
        assert_eq!(merged[0]["said"]["kind"], "names");
        assert_eq!(merged[0]["said"]["words"], "ours, from names/");

        let mut unmerged = callee_marks(source_marks(&context));
        assert_eq!(unmerged.len(), 2, "control: C and listing name this choice");
        assert!(unmerged.iter().any(|m| m.get("said").is_none()));
        // Recreate the reviewed bug: the absent listing source became a claim.
        for mark in &mut unmerged {
            if mark.get("said").is_none() {
                mark["said"] = json!({"kind":"decompiler"});
            }
        }
        for origin in ["names", "decompiler"] {
            assert!(unmerged.iter().any(|m| m["said"]["kind"] == origin));
        }
    }

    #[test]
    fn listing_only_subject_has_unknown_origin_with_old_default_control() {
        let fake = Fake::tiny();
        let id = function(&fake, "sceTinyPassesSecond");
        let mut context = super::super::context(&fake, &id).unwrap();
        let mut token = context
            .c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .next()
            .unwrap()
            .clone();
        token.text = "invented_listing_only_global".into();
        token.subject = Some(Subject::Global { address: 0x1234 });
        token.said = None;
        token.value = None;
        context.assembly.lines[0].line.tokens.push(token);
        let sent = serde_json::to_value(&context).unwrap();
        let marks: Vec<_> = sent["choice_marks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["value"] == "invented_listing_only_global")
            .collect();
        assert_eq!(marks.len(), 1);
        let unknown = |mark: &Value| mark.get("said").is_none();
        assert!(unknown(marks[0]));
        let mut old = marks[0].clone();
        old["said"] = json!({"kind":"decompiler"});
        assert!(!unknown(&old), "control: the old default invents an origin");
    }

    #[test]
    fn every_subject_merges_unknown_occurrences_in_either_order_with_unmerged_controls() {
        use atlas_api::{Storage, Token, TokenKind};

        let fake = Fake::tiny();
        let id = function(&fake, "sceTinyPassesSecond");
        let storage = |register: &str| Storage::Register {
            register: register.into(),
            at: "0x1234".into(),
        };
        // Functions use the real call regression above. Parameters and locals
        // both use storage subjects; types and fields retain their own identities.
        let subjects = [
            (
                Subject::Local {
                    storage: storage("RDI"),
                },
                TokenKind::Parameter,
            ),
            (
                Subject::Local {
                    storage: storage("RAX"),
                },
                TokenKind::Variable,
            ),
            (Subject::Global { address: 0x1234 }, TokenKind::Global),
            (
                Subject::Type {
                    name: "InventedType".into(),
                },
                TokenKind::Type,
            ),
            (
                Subject::Field {
                    structure: "InventedType".into(),
                    offset: 8,
                },
                TokenKind::Variable,
            ),
        ];
        for known_in_c in [true, false] {
            let mut context = super::super::context(&fake, &id).unwrap();
            for (subject, kind) in &subjects {
                let mut known = Token {
                    text: "invented_shared_spelling".into(),
                    kind: *kind,
                    subject: Some(subject.clone()),
                    value: None,
                    said: Some(Said {
                        kind: "annotations".into(),
                        mark: "●".into(),
                        words: "synthetic annotation".into(),
                    }),
                };
                let mut unknown = known.clone();
                unknown.said = None;
                if !known_in_c {
                    std::mem::swap(&mut known, &mut unknown);
                }
                context.c.lines[0].tokens.push(known);
                context.assembly.lines[0].line.tokens.push(unknown);
            }
            for (subject, _) in &subjects {
                let choices = |marks: Vec<Value>| {
                    marks
                        .into_iter()
                        .filter(|m| {
                            m["subject"] == json!(subject)
                                && m["value"] == "invented_shared_spelling"
                        })
                        .collect::<Vec<_>>()
                };
                let merged = choices(marks(&context));
                assert_eq!(merged.len(), 1, "{subject:?}, known_in_c={known_in_c}");
                assert_eq!(merged[0]["said"]["kind"], "annotations");
                assert_eq!(
                    choices(source_marks(&context)).len(),
                    2,
                    "control: without merging"
                );
            }
        }
    }

    #[test]
    fn choice_marks_keep_explicit_names_and_decompiler_origins_with_removal_control() {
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
        default.said = Some(Said {
            kind: "decompiler".into(),
            mark: "○".into(),
            words: "Explicit synthetic decompiler default".into(),
        });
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
