//! Review uses the code view's resolved token subjects in the exact opened image.
use super::*;
use crate::commands::review::choices::IdentifierSubject;
use atlas_api::Subject;

impl App {
    pub(crate) fn review_choice_subjects(
        &self,
        c: &FunctionC,
    ) -> Result<Vec<Vec<Vec<IdentifierSubject>>>, Refusal> {
        self.on_shown_function(&c.function, |wb, shown| {
            let p = wb.decompile(shown).map_err(unread)?;
            let measured = shown.measured(&wb.session).map_err(unread)?;
            // The type card supplies the resolved declaration's origin. Look up its persistent
            // ID there; a same-named type from another origin cannot lend its identity.
            let mut structures = BTreeMap::new();
            for subject in code::code_subjects(&p).iter().flatten().flatten() {
                let name = match subject {
                    code::CodeSubject::Action(Subject::Type { name }) => name,
                    code::CodeSubject::Action(Subject::Field { structure, .. }) => structure,
                    _ => continue,
                };
                if structures.contains_key(name) {
                    continue;
                }
                let Some(described) = wb.type_described(shown, name).map_err(unread)? else {
                    continue;
                };
                let find = |entries: &[Value], field: &str| {
                    let ids: BTreeSet<_> = entries
                        .iter()
                        .filter(|e| e[field].as_str() == Some(name))
                        .filter_map(|e| e["id"].as_str().map(str::to_string))
                        .collect();
                    (ids.len() == 1).then(|| ids.into_iter().next().unwrap())
                };
                let id = match described.source {
                    // Held for this lookup alone: describing the next type can load a library,
                    // which registers its documents.
                    atlas_choices::described::Source::Annotations => wb
                        .session
                        .read_annotations_file(measured)
                        .map_err(unread)?
                        .and_then(|f| find(f.list("structures"), "name")),
                    atlas_choices::described::Source::Names { library } => wb
                        .session
                        .with_library(&library, |l| {
                            find(
                                l.names["structures"].as_array().map_or(&[], Vec::as_slice),
                                "structure",
                            )
                        })
                        .flatten(),
                    _ => None,
                };
                if let Some(id) = id {
                    structures.insert(
                        name.clone(),
                        (
                            id,
                            matches!(
                                described.shape,
                                atlas_choices::described::Shape::Union { .. }
                            ),
                        ),
                    );
                }
            }
            let file = wb.session.read_annotations_file(measured).map_err(unread)?;
            let locals = file.as_deref().map_or(&[][..], |f| f.list("locals"));
            Ok(identifier_subjects(c, &p, locals, &structures))
        })
    }

    /// The base side's subjects for review's decompiler guesses: those of
    /// `review_choice_subjects`, and every local by its own storage as well, whether the base's
    /// annotations name it or not (a local named first by the pull request has no base entry,
    /// but the same storage).
    pub(crate) fn review_base_subjects(
        &self,
        c: &FunctionC,
    ) -> Result<Vec<Vec<Vec<IdentifierSubject>>>, Refusal> {
        let mut subjects = self.review_choice_subjects(c)?;
        self.on_shown_function(&c.function, |wb, shown| {
            let p = wb.decompile(shown).map_err(unread)?;
            every_local(c, &p, &mut subjects);
            Ok(())
        })?;
        Ok(subjects)
    }
}

/// A local token no annotation entry names keeps its storage's key, as the entry would key it.
fn every_local(
    c: &FunctionC,
    p: &crate::code::Pseudo,
    subjects: &mut [Vec<Vec<IdentifierSubject>>],
) {
    for (line, row) in code::code_subjects(p).iter().enumerate() {
        for (token, found) in row.iter().enumerate() {
            let Some(out) = subjects.get_mut(line).and_then(|l| l.get_mut(token)) else {
                continue;
            };
            if out.iter().any(|s| matches!(s, IdentifierSubject::Local(_))) {
                continue;
            }
            for subject in found {
                if let code::CodeSubject::Local { storage, range } = subject {
                    if let Ok(place) = code::storage_of(storage) {
                        out.push(IdentifierSubject::Local(
                            crate::commands::review::choices::local_key(c.address, &place, *range),
                        ));
                    }
                }
            }
        }
    }
}

fn identifier_subjects(
    c: &FunctionC,
    p: &crate::code::Pseudo,
    locals: &[Value],
    structures: &BTreeMap<String, (String, bool)>,
) -> Vec<Vec<Vec<IdentifierSubject>>> {
    let subjects = code::code_subjects(p);
    subjects
        .iter()
        .enumerate()
        .map(|(line, row)| {
            row.iter()
                .enumerate()
                .map(|(token, subjects)| {
                    let mut out = Vec::new();
                    for subject in subjects {
                        match subject {
                            code::CodeSubject::Local {
                                storage,
                                range: selected_range,
                            } => {
                                for entry in locals {
                                    let Some(object) = entry.as_object() else {
                                        continue;
                                    };
                                    let Ok(place) = atlas_choices::annotations::Storage::of(object)
                                    else {
                                        continue;
                                    };
                                    let range = atlas_choices::annotations::Local::range_of(object);
                                    if entry["function"]
                                        .as_str()
                                        .and_then(atlas_format::conventions::address)
                                        == Some(c.address)
                                        && code::storage(&place) == *storage
                                        && range == *selected_range
                                    {
                                        out.push(IdentifierSubject::Local(
                                            crate::commands::review::choices::local_key(
                                                c.address, &place, range,
                                            ),
                                        ));
                                    }
                                }
                            }
                            code::CodeSubject::Action(Subject::Global { address }) => {
                                out.push(IdentifierSubject::Global(*address))
                            }
                            code::CodeSubject::Action(Subject::Type { name }) => {
                                if let Some((id, _)) = structures.get(name) {
                                    out.push(IdentifierSubject::Structure(id.clone()));
                                }
                            }
                            code::CodeSubject::Action(Subject::Field { structure, offset }) => {
                                if let Some((id, union)) = structures.get(structure) {
                                    out.push(IdentifierSubject::Field {
                                        structure: id.clone(),
                                        offset: *offset,
                                        member: union
                                            .then(|| p.lines[line].tokens[token].text.clone()),
                                    });
                                }
                            }
                            code::CodeSubject::Action(Subject::Call { call }) => {
                                let address = match p.lines[line].calls[*call].jump {
                                    Some(atlas_decomp::listing::Jump::Function {
                                        address, ..
                                    }) => Some(address),
                                    _ => None,
                                };
                                let nid = c.lines[line].calls[*call]
                                    .target
                                    .as_ref()
                                    .filter(|target| {
                                        target.library == c.function.library
                                            && target.image == c.function.image
                                    })
                                    .map(|target| target.function.clone());
                                out.push(IdentifierSubject::Function {
                                    address,
                                    nid,
                                    declaration: false,
                                });
                            }
                            code::CodeSubject::Function => out.push(IdentifierSubject::Function {
                                address: Some(c.address),
                                nid: Some(c.function.function.clone()),
                                declaration: true,
                            }),
                            code::CodeSubject::Parameter(position) => {
                                out.push(IdentifierSubject::Parameter {
                                    address: c.address,
                                    nid: c.function.function.clone(),
                                    position: *position,
                                })
                            }
                            _ => {}
                        }
                    }
                    out
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::review::choices;
    use atlas_choices::annotations::Storage;
    use atlas_decomp::decomp::TokenKind as K;
    use serde_json::json;

    fn token(text: &str, kind: K) -> crate::code::CToken {
        crate::code::CToken {
            text: text.into(),
            kind,
            said: None,
            local: None,
            local_range: None,
            temporary: false,
            global: None,
            person: false,
            value: None,
            address: None,
            field: None,
            passed: None,
            reading: None,
            display: None,
        }
    }

    fn row(tokens: Vec<crate::code::CToken>) -> crate::code::CLine {
        crate::code::CLine {
            tokens,
            calls: vec![],
            addresses: vec![],
        }
    }

    #[test]
    fn code_view_subjects_keep_same_spelling_local_field_global_and_parameter_separate() {
        let storage = Storage::Stack { offset: -8 };
        let mut local = token("count", K::Variable);
        local.local = Some(storage);
        let mut field = local.clone();
        field.field = Some(("Synthetic".into(), 4));
        let mut other_local = local.clone();
        other_local.local = Some(Storage::Stack { offset: -16 });
        let mut global = local.clone();
        global.global = Some(0x200);
        let mut p = crate::code::Pseudo {
            name: "synthetic".into(),
            address: 0x100,
            said: crate::code::Said::Guess("synthetic fixture".into()),
            lines: vec![
                row(vec![
                    token("synthetic", K::Function),
                    token("count", K::Parameter),
                    token("other", K::Parameter),
                    token("{", K::Syntax),
                ]),
                row(vec![local]),
                row(vec![
                    token("obj", K::Variable),
                    token("->", K::Operator),
                    field,
                ]),
                row(vec![other_local]),
                row(vec![global]),
                row(vec![token("count", K::Parameter)]),
                row(vec![token("count", K::Comment)]),
                // An unresolved body token cannot borrow the declaration's address by spelling.
                row(vec![token("synthetic", K::Function)]),
            ],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        // The field and local have the same spelling on one assignment line.
        p.lines.push(row(vec![
            p.lines[2].tokens[2].clone(),
            p.lines[1].tokens[0].clone(),
        ]));
        let function = FunctionId::base("libSynthetic", "fn_100");
        let locals = vec![json!({"function":"0x100", "stack":"-0x8", "name":"count"})];
        let mut choices = choices::of(
            true,
            "locals",
            &choices::local_key(0x100, &storage, None),
            None,
            Some(&locals[0]),
        );
        choices.extend(choices::of(true, "functions", "0x100", None, Some(&json!({"address":"0x100", "name":"synthetic", "params":[{"name":"count"}, {"name":"other"}]}))));
        choices.extend(choices::of(
            true,
            "globals",
            "0x200",
            None,
            Some(&json!({"at":"0x200", "name":"count"})),
        ));
        choices.extend(choices::of(true, "structures", "synthetic-id", None, Some(&json!({"id":"synthetic-id", "name":"Synthetic", "fields":[{"offset":4,"name":"count"}]}))));
        let c = code::function_c(&function, &p).unwrap();
        let structures = BTreeMap::from([("Synthetic".into(), ("synthetic-id".into(), false))]);
        let subjects = identifier_subjects(&c, &p, &locals, &structures);
        choices::locate(&mut choices, None, &c.lines, &subjects);
        let local_choice = choices
            .iter()
            .find(|c| {
                matches!(c.kind, atlas_api::ReviewChoiceKind::Local { .. }) && c.field == "name"
            })
            .unwrap();
        assert_eq!(local_choice.identifier_lines, [1, 8]);
        assert_eq!(local_choice.identifier_tokens, [(1, 0), (8, 1)]);
        let global_choice = choices
            .iter()
            .find(|c| {
                matches!(c.kind, atlas_api::ReviewChoiceKind::Global { .. }) && c.field == "name"
            })
            .unwrap();
        assert_eq!(global_choice.identifier_lines, [4]);
        let field_choice = choices
            .iter()
            .find(|c| {
                matches!(c.kind, atlas_api::ReviewChoiceKind::Field { .. })
                    && c.field.ends_with(".name")
            })
            .unwrap();
        assert_eq!(field_choice.identifier_lines, [2, 8]);
        assert_eq!(field_choice.identifier_tokens, [(2, 2), (8, 0)]);
        let function_choice = choices
            .iter()
            .find(|c| c.kind == atlas_api::ReviewChoiceKind::Name)
            .unwrap();
        assert_eq!(function_choice.identifier_lines, [0]);
        let param = |position| {
            choices
                .iter()
                .find(|c| {
                    c.kind == atlas_api::ReviewChoiceKind::Parameter { position }
                        && c.field.ends_with(".name")
                })
                .unwrap()
        };
        assert_eq!(param(0).identifier_lines, [0, 5]);
        assert_eq!(param(1).identifier_lines, [0]);
        // Control: keep the exact C spelling but remove its resolved storage.
        p.lines[1].tokens[0].local = None;
        p.lines[8].tokens[1].local = None;
        let c = code::function_c(&function, &p).unwrap();
        let subjects = identifier_subjects(&c, &p, &locals, &structures);
        choices::locate(&mut choices, None, &c.lines, &subjects);
        assert!(choices
            .iter()
            .filter(|c| matches!(c.kind, atlas_api::ReviewChoiceKind::Local { .. }))
            .all(|c| c.identifier_lines.is_empty()));
    }

    #[test]
    fn split_local_choices_follow_the_display_selected_range() {
        let storage = Storage::Stack { offset: -8 };
        let mut slot = token("slot", K::Variable);
        slot.local = Some(storage);
        let use_at = |address| {
            let mut t = slot.clone();
            t.address = Some(address);
            let mut line = row(vec![t]);
            line.addresses = vec![address];
            line
        };
        let mut p = crate::code::Pseudo {
            name: "synthetic".into(),
            address: 0x100,
            said: crate::code::Said::Guess("synthetic fixture".into()),
            lines: vec![
                row(vec![slot.clone(), token(";", K::Syntax)]),
                use_at(0x110),
                // The display keeps the first value past its last recorded instruction,
                // until the next range starts. Review must use that exact selection.
                use_at(0x120),
                use_at(0x130),
                use_at(0x100),
            ],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let ranges = [(0x110, 0x114), (0x130, 0x134)];
        let given = atlas_decomp::c::Given {
            ranges: ranges
                .iter()
                .enumerate()
                .map(|(i, range)| atlas_choices::annotations::Local {
                    function: 0x100,
                    storage,
                    name: format!("value_{i}"),
                    ty: Some("int".into()),
                    range: Some(*range),
                })
                .collect(),
            ..Default::default()
        };
        atlas_decomp::split::show(
            &mut p,
            None,
            &atlas_decomp::ghidra_facts::Facts::default(),
            &given,
        );
        let locals: Vec<_> = ranges
            .iter()
            .enumerate()
            .map(|(i, (from, to))| {
                json!({"function":"0x100", "stack":"-0x8", "from":format!("{from:#x}"),
                "to":format!("{to:#x}"), "name":format!("value_{i}")})
            })
            .chain([json!({"function":"0x100", "stack":"-0x8", "name":"slot"})])
            .collect();
        let mut choices: Vec<_> = locals
            .iter()
            .flat_map(|entry| {
                let range = atlas_choices::annotations::Local::range_of(entry.as_object().unwrap());
                choices::of(
                    true,
                    "locals",
                    &choices::local_key(0x100, &storage, range),
                    None,
                    Some(entry),
                )
            })
            .collect();
        let function = FunctionId::base("libSynthetic", "fn_100");
        let locate = |p: &crate::code::Pseudo, choices: &mut [atlas_api::ReviewChoice]| {
            let c = code::function_c(&function, p).unwrap();
            let subjects = identifier_subjects(&c, p, &locals, &BTreeMap::new());
            choices::locate(choices, None, &c.lines, &subjects);
        };
        let tokens_for = |choices: &[atlas_api::ReviewChoice], name: &str| {
            choices
                .iter()
                .find(|c| c.field == "name" && c.after.as_deref() == Some(name))
                .unwrap()
                .identifier_tokens
                .clone()
        };
        locate(&p, &mut choices);
        assert_eq!(tokens_for(&choices, "value_0"), [(1, 2), (3, 0), (4, 0)]);
        assert_eq!(tokens_for(&choices, "value_1"), [(2, 2), (5, 0)]);
        assert_eq!(tokens_for(&choices, "slot"), [(0, 0), (6, 0)]);
        // Control: keep text, storage and instruction addresses, removing only the
        // display-selected identities. Neither ranged choice may borrow the whole slot.
        for t in p.lines.iter_mut().flat_map(|l| &mut l.tokens) {
            t.local_range = None;
        }
        locate(&p, &mut choices);
        assert!(tokens_for(&choices, "value_0").is_empty());
        assert!(tokens_for(&choices, "value_1").is_empty());
    }

    #[test]
    fn global_instance_fields_keep_review_locations_alongside_global_navigation() {
        let mut global = token("g_context", K::Global);
        global.global = Some(0x200);
        let mut field = token("member", K::Variable);
        field.global = Some(0x204);
        field.field = Some(("SyntheticContext".into(), 4));
        let mut p = crate::code::Pseudo {
            name: "synthetic".into(),
            address: 0x100,
            said: crate::code::Said::Guess("synthetic fixture".into()),
            lines: vec![row(vec![global, token(".", K::Operator), field])],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let structures = BTreeMap::from([(
            "SyntheticContext".into(),
            ("synthetic-context".into(), false),
        )]);
        let mut choices = choices::of(
            true,
            "structures",
            "synthetic-context",
            Some(&json!({"id":"synthetic-context", "name":"SyntheticContext",
                "fields":[{"offset":4,"name":"old_member"}]})),
            Some(&json!({"id":"synthetic-context", "name":"SyntheticContext",
                "fields":[{"offset":4,"name":"member"}]})),
        );
        let function = FunctionId::base("libSynthetic", "fn_100");
        let locate = |p: &crate::code::Pseudo, choices: &mut [atlas_api::ReviewChoice]| {
            let c = code::function_c(&function, p).unwrap();
            assert_eq!(
                c.lines[0].tokens[2].subject,
                Some(Subject::Global { address: 0x204 })
            );
            let subjects = identifier_subjects(&c, p, &[], &structures);
            assert!(subjects[0][2]
                .iter()
                .any(|subject| matches!(subject, IdentifierSubject::Global(0x204))));
            choices::locate(choices, None, &c.lines, &subjects);
        };
        let field_choice = |choices: &[atlas_api::ReviewChoice]| {
            choices
                .iter()
                .find(|c| {
                    matches!(c.kind, atlas_api::ReviewChoiceKind::Field { .. })
                        && c.field.ends_with(".name")
                })
                .unwrap()
                .clone()
        };
        locate(&p, &mut choices);
        assert_eq!(field_choice(&choices).identifier_lines, [0]);
        assert_eq!(field_choice(&choices).identifier_tokens, [(0, 2)]);
        // Control: the same spelling and global address without the resolved field
        // identity cannot locate a field choice.
        p.lines[0].tokens[2].field = None;
        locate(&p, &mut choices);
        assert!(field_choice(&choices).identifier_lines.is_empty());
        assert!(field_choice(&choices).identifier_tokens.is_empty());
    }

    /// The Before column's decompiler guesses come from the base side's C by resolved identity:
    /// the function's own name, its return type, each parameter's name and declared type, a
    /// local's name and declared type, a global's name. The controls take the identities away
    /// (no guess, though every spelling stays), keep a stored value (it is the before, not a
    /// guess), and give a local only a statement to be found in (no type from it).
    #[test]
    fn base_decompiler_guesses_follow_resolved_identities_with_controls() {
        let storage = Storage::Stack { offset: -0x10 };
        let mut local = token("uVar3", K::Variable);
        local.local = Some(storage);
        let mut global = token("DAT_00000200", K::Global);
        global.global = Some(0x200);
        let p = |local: crate::code::CToken, declared: bool| crate::code::Pseudo {
            name: "fn_100".into(),
            address: 0x100,
            said: crate::code::Said::Guess("synthetic fixture".into()),
            lines: vec![
                row(vec![
                    token("int32_t", K::Type),
                    token(" ", K::Syntax),
                    token("fn_100", K::Function),
                    token("(", K::Syntax),
                    token("uint8_t", K::Type),
                    token(" ", K::Syntax),
                    token("param_1", K::Parameter),
                    token(",", K::Syntax),
                    token("xunknown1", K::Type),
                    token(" (*", K::Syntax),
                    token("param_2", K::Parameter),
                    token(") [32]", K::Syntax),
                    token(")", K::Syntax),
                ]),
                row(vec![token("{", K::Syntax)]),
                if declared {
                    row(vec![
                        token("  ", K::Syntax),
                        token("uint32_t", K::Type),
                        token(" ", K::Syntax),
                        local.clone(),
                        token(";", K::Syntax),
                    ])
                } else {
                    row(vec![token("  ", K::Syntax)])
                },
                row(vec![
                    token("  ", K::Syntax),
                    local,
                    token(" = ", K::Syntax),
                    global.clone(),
                    token(";", K::Syntax),
                ]),
            ],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let function = FunctionId::base("libSynthetic", "fn_100");
        let key = choices::local_key(0x100, &storage, None);
        let made = || {
            let mut choices = choices::of(
                true,
                "functions",
                "0x100",
                None,
                Some(
                    &json!({"address":"0x100", "name":"read_port", "returns":"int",
                    "params":[{"name":"port","type":"uint8_t"}, {"name":"data","type":"void *"}]}),
                ),
            );
            choices.extend(choices::of(
                true,
                "locals",
                &key,
                None,
                Some(&json!({"function":"0x100", "stack":"-0x10", "name":"status", "type":"int"})),
            ));
            choices.extend(choices::of(
                true,
                "globals",
                "0x200",
                None,
                Some(&json!({"at":"0x200", "name":"g_ready", "size":4})),
            ));
            choices
        };
        let guessed = |p: &crate::code::Pseudo, choices: &mut Vec<atlas_api::ReviewChoice>| {
            let c = code::function_c(&function, p).unwrap();
            // The base's annotations name no local: its storage alone keys it.
            let mut subjects = identifier_subjects(&c, p, &[], &BTreeMap::new());
            every_local(&c, p, &mut subjects);
            choices::guess(choices, &c.lines, &subjects);
            let of = |field: &str, kind: fn(&atlas_api::ReviewChoiceKind) -> bool| {
                choices
                    .iter()
                    .find(|c| c.field == field && kind(&c.kind))
                    .and_then(|c| c.guess.clone())
            };
            [
                of("name", |k| *k == atlas_api::ReviewChoiceKind::Name),
                of("returns", |k| *k == atlas_api::ReviewChoiceKind::Returns),
                of("params.0.name", |_| true),
                of("params.0.type", |_| true),
                of("params.1.name", |_| true),
                of("params.1.type", |_| true),
                of("name", |k| {
                    matches!(k, atlas_api::ReviewChoiceKind::Local { .. })
                }),
                of("type", |k| {
                    matches!(k, atlas_api::ReviewChoiceKind::Local { .. })
                }),
                of("name", |k| {
                    matches!(k, atlas_api::ReviewChoiceKind::Global { .. })
                }),
            ]
        };
        let mut choices = made();
        let s = |v: &str| Some(v.to_string());
        assert_eq!(
            guessed(&p(local.clone(), true), &mut choices),
            [
                s("fn_100"),
                s("int32_t"),
                s("param_1"),
                s("uint8_t"),
                s("param_2"),
                s("xunknown1 (*) [32]"),
                s("uVar3"),
                s("uint32_t"),
                s("DAT_00000200"),
            ]
        );
        // Control: the local found only in a statement keeps its name, never a type from it.
        let found = guessed(&p(local.clone(), false), &mut choices);
        assert_eq!((found[6].clone(), found[7].clone()), (s("uVar3"), None));
        // Control: without its storage the same spelling is not the local's.
        let mut unresolved = local.clone();
        unresolved.local = None;
        let found = guessed(&p(unresolved, true), &mut choices);
        assert_eq!((found[6].clone(), found[7].clone()), (None, None));
        // Control: a value the base's files store is the before itself, not a guess.
        for choice in &mut choices {
            choice.before = Some("stored".into());
        }
        assert!(guessed(&p(local, true), &mut choices)
            .iter()
            .all(Option::is_none));
    }

    #[test]
    fn a_return_type_is_guessed_from_the_declaration_only_with_the_callees_name_control() {
        let mut local = token("uVar3", K::Variable);
        let storage = Storage::Stack { offset: -0x10 };
        local.local = Some(storage);
        let mut called = row(vec![
            token("  ", K::Syntax),
            token("return", K::Keyword),
            token(" ", K::Syntax),
            token("fn_200", K::Function),
            token("();", K::Syntax),
        ]);
        called.calls.push(crate::code::Call {
            name: "fn_200".into(),
            said: crate::code::Said::Guess("synthetic fixture".into()),
            jump: Some(atlas_decomp::listing::Jump::Function {
                address: 0x200,
                end: 0x210,
                callers: 1,
            }),
            passed: None,
        });
        let p = crate::code::Pseudo {
            name: "fn_100".into(),
            address: 0x100,
            said: crate::code::Said::Guess("synthetic fixture".into()),
            lines: vec![
                row(vec![
                    token("uint8_t", K::Type),
                    token(" ", K::Syntax),
                    token("fn_100", K::Function),
                    token("(void)", K::Syntax),
                ]),
                row(vec![token("{", K::Syntax)]),
                called,
                row(vec![
                    token("  ", K::Syntax),
                    token("return", K::Keyword),
                    token(" ", K::Syntax),
                    local,
                    token(";", K::Syntax),
                ]),
            ],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let c = code::function_c(&FunctionId::base("libSynthetic", "fn_100"), &p).unwrap();
        let mut subjects = identifier_subjects(&c, &p, &[], &BTreeMap::new());
        every_local(&c, &p, &mut subjects);
        let guess = |address: &str, kind: atlas_api::ReviewChoiceKind| {
            let entry = json!({"address": address, "name": "read_child", "returns": "int"});
            let mut choices = choices::of(true, "functions", address, None, Some(&entry));
            choices::guess(&mut choices, &c.lines, &subjects);
            choices.into_iter().find(|c| c.kind == kind).unwrap().guess
        };
        use atlas_api::ReviewChoiceKind::{Name, Returns};
        assert_eq!(guess("0x200", Returns), None);
        // Controls: the call does resolve to the callee, whose base name it says; and the shown
        // function's own declaration still gives its return type.
        assert_eq!(guess("0x200", Name).as_deref(), Some("fn_200"));
        assert_eq!(guess("0x100", Returns).as_deref(), Some("uint8_t"));
        // A local returned and never declared has a name there, and no type.
        let key = choices::local_key(0x100, &storage, None);
        let entry = json!({"function":"0x100", "stack":"-0x10", "name":"status", "type":"int"});
        let mut found = choices::of(true, "locals", &key, None, Some(&entry));
        choices::guess(&mut found, &c.lines, &subjects);
        let of = |field: &str| {
            found
                .iter()
                .find(|c| c.field == field)
                .unwrap()
                .guess
                .clone()
        };
        assert_eq!((of("name").as_deref(), of("type")), (Some("uVar3"), None));
    }
}
