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
            let file = wb.session.read_annotations_file(measured).map_err(unread)?;
            let locals = file.as_deref().map_or(&[][..], |f| f.list("locals"));
            // The type card supplies the resolved declaration's origin. Look up its persistent
            // ID there; a same-named type from another origin cannot lend its identity.
            let mut structures = BTreeMap::new();
            for row in &c.lines {
                for token in &row.tokens {
                    let name = match &token.subject {
                        Some(Subject::Type { name }) => name,
                        Some(Subject::Field { structure, .. }) => structure,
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
                        atlas_choices::described::Source::Annotations => find(
                            file.as_deref().map_or(&[], |f| f.list("structures")),
                            "name",
                        ),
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
            }
            Ok(identifier_subjects(c, &p, locals, &structures))
        })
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
                .map(|(token, subject)| {
                    let mut out = Vec::new();
                    match subject {
                        Some(code::CodeSubject::Action(Subject::Local { storage })) => {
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
                                {
                                    out.push(IdentifierSubject::Local(
                                        crate::commands::review::choices::local_key(
                                            c.address, &place, range,
                                        ),
                                    ));
                                }
                            }
                        }
                        Some(code::CodeSubject::Action(Subject::Global { address })) => {
                            out.push(IdentifierSubject::Global(*address))
                        }
                        Some(code::CodeSubject::Action(Subject::Type { name })) => {
                            if let Some((id, _)) = structures.get(name) {
                                out.push(IdentifierSubject::Structure(id.clone()));
                            }
                        }
                        Some(code::CodeSubject::Action(Subject::Field { structure, offset })) => {
                            if let Some((id, union)) = structures.get(structure) {
                                out.push(IdentifierSubject::Field {
                                    structure: id.clone(),
                                    offset: *offset,
                                    member: union.then(|| p.lines[line].tokens[token].text.clone()),
                                });
                            }
                        }
                        Some(code::CodeSubject::Action(Subject::Call { call })) => {
                            let address = match p.lines[line].calls[*call].jump {
                                Some(atlas_decomp::listing::Jump::Function { address, .. }) => {
                                    Some(address)
                                }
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
                            out.push(IdentifierSubject::Function { address, nid });
                        }
                        Some(code::CodeSubject::Function) => {
                            out.push(IdentifierSubject::Function {
                                address: Some(c.address),
                                nid: Some(c.function.function.clone()),
                            })
                        }
                        Some(code::CodeSubject::Parameter(position)) => {
                            out.push(IdentifierSubject::Parameter {
                                address: c.address,
                                nid: c.function.function.clone(),
                                position: *position,
                            })
                        }
                        _ => {}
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
}
