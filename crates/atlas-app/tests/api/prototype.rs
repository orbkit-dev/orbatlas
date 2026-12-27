use super::*;
use atlas_choices::described::{Carrier, HeaderTypes};
use atlas_decomp::c::{CLine, CToken, Said};
use atlas_decomp::ghidra_facts::{resolve_prototype, ChosenPrototype, Declared, From, Signature};
use atlas_decomp::listing::Naming;
use atlas_external::freebsd_layout::Layout;
use serde_json::json;

/// A separate header declaration can carry an array's native element under an alias.
struct Headers;

impl HeaderTypes for Headers {
    fn canonical(&self, _: &str, names: &[String]) -> BTreeMap<String, Result<String, String>> {
        names
            .iter()
            .map(|name| {
                let canonical = if name == "SyntheticTag" {
                    "uint64_t".into()
                } else {
                    name.clone()
                };
                (name.clone(), Ok(canonical))
            })
            .collect()
    }

    fn layout(&self, _: &str, tag: &str) -> Result<Layout, String> {
        Err(format!("no synthetic layout for {tag}"))
    }
}

fn token(kind: TokenKind, text: &str) -> CToken {
    CToken {
        kind,
        text: text.into(),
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

fn declaration(returns: &str, param: &str) -> Pseudo {
    let typed = |ty: &str| {
        let at = ty.find('*').unwrap_or(ty.len());
        vec![
            token(TokenKind::Type, ty[..at].trim()),
            token(TokenKind::Syntax, &ty[at..]),
        ]
    };
    let mut tokens = typed(returns);
    tokens.extend([
        token(TokenKind::Syntax, " "),
        token(TokenKind::Function, "synthetic_function"),
        token(TokenKind::Syntax, "("),
    ]);
    tokens.extend(typed(param));
    tokens.extend([
        token(TokenKind::Syntax, " "),
        token(TokenKind::Variable, "input"),
        token(TokenKind::Syntax, ")"),
    ]);
    Pseudo {
        address: 0x100,
        name: "synthetic_function".into(),
        said: Said::Annotations,
        lines: vec![CLine {
            tokens,
            ..Default::default()
        }],
        warnings: vec![],
        annotations: vec![],
        values: vec![],
        folds: vec![],
    }
}

fn issues_for(c: &Pseudo, ty: &str, internal: bool, with_headers: bool) -> Vec<SubmitIssue> {
    issues_for_mapping(c, (ty, ty), internal, with_headers)
}

fn issues_for_mapping(
    c: &Pseudo,
    (ty, generated): (&str, &str),
    internal: bool,
    with_headers: bool,
) -> Vec<SubmitIssue> {
    issues_for_signature(c, (ty, generated), internal, with_headers, true)
}

fn issues_for_signature(
    c: &Pseudo,
    (ty, generated): (&str, &str),
    internal: bool,
    with_headers: bool,
    specified: bool,
) -> Vec<SubmitIssue> {
    let before = json!({"returns":"void *", "params":[{"type":"void *", "name":"input"}]});
    // Arrays can only appear in the parameter position; a function pointer's own can in both.
    let array = |ty: &str| ty.contains('[') && !ty.contains('(');
    let returns = if array(ty) { "void" } else { ty };
    let generated_returns = if array(generated) { "void" } else { generated };
    let mut entry = json!({"returns":returns, "params":[{"type":ty, "name":"input"}]});
    if internal {
        entry["address"] = json!("0x100");
    } else {
        entry["function"] = json!("synthetic_function");
    }
    if !specified {
        entry.as_object_mut().unwrap().remove("params");
    }
    let d = Declared {
        text: if specified {
            format!("{generated_returns} synthetic_function({generated} input)")
        } else {
            format!("{generated_returns} synthetic_function()")
        },
        signature: Some(Signature {
            returns: generated_returns.into(),
            params: specified.then(|| vec![(generated.into(), Some("input".into()))]),
            variadic: false,
        }),
    };
    let mut carrier = Carrier::new(
        &Headers,
        Default::default(),
        BTreeSet::from(["SyntheticTag".into()]),
    );
    if with_headers {
        let carried = carrier
            .map("synthetic", "char [4]", &mut Vec::new(), &mut Vec::new())
            .unwrap();
        assert_eq!(carried, "struct_char *");
        assert_eq!(carrier.aliases().get("char").unwrap(), "struct_char");
    }
    let tables = [("synthetic".into(), BTreeMap::new())];
    let naming = Naming {
        syscalls: if with_headers { &tables } else { &[] },
        ..Default::default()
    };
    let (prototype, chosen) =
        match resolve_prototype(&d, &c.name, &BTreeSet::new(), &mut carrier, &naming) {
            Ok((resolved, _)) => {
                let chosen = d.signature.clone().map(|signature| ChosenPrototype {
                    signature,
                    types: resolved.types,
                });
                let prototype = match resolved.line {
                    Ok(line) => Prototype::Ours {
                        from: if internal {
                            From::Annotations
                        } else {
                            From::Names
                        },
                        line,
                        declaration: d,
                        substituted: resolved.substituted,
                    },
                    Err(why) => Prototype::Guess { why },
                };
                (prototype, chosen)
            }
            Err(why) => (Prototype::Guess { why }, None),
        };
    if !specified {
        assert!(matches!(prototype, Prototype::Guess { .. }));
    }
    let function = DeclaredFunction {
        name: c.name.clone(),
        prototype,
        chosen,
        noreturn: None,
    };
    let mut issues = Vec::new();
    check(
        c,
        (Some(&before), &entry),
        ("synthetic", "synthetic_function"),
        Some(&function),
        &mut issues,
    );
    issues
}

#[test]
fn native_prototype_types_keep_precedence_over_other_header_aliases_with_mismatch_controls() {
    for internal in [false, true] {
        for requested in ["char *", "const char *", "char **"] {
            let c = declaration(requested, requested);
            // Removing the unrelated header declaration makes the old gate pass too.
            assert!(issues_for(&c, requested, internal, false).is_empty());
            let issues = issues_for(&c, requested, internal, true);
            assert!(issues.is_empty(), "{requested}: {issues:?}");
            for actual in ["int32_t *", "char"] {
                let issues = issues_for(&declaration(actual, actual), requested, internal, true);
                assert_eq!(issues.len(), 2, "{requested} versus {actual}: {issues:?}");
                assert!(issues.iter().all(|i| i.why.contains("no effect on the C")));
            }
        }
        // A single printed pointer cannot prove a requested second pointer level.
        assert_eq!(
            issues_for(&declaration("char *", "char *"), "char **", internal, true).len(),
            2
        );
        assert!(issues_for(
            &declaration("int32_t", "int32_t"),
            "int32_t",
            internal,
            true
        )
        .is_empty());
    }
}

#[test]
fn header_aliases_still_require_the_declared_type_with_missing_alias_control() {
    let c = declaration("struct_SyntheticTag *", "struct_SyntheticTag *");
    assert!(issues_for(&c, "SyntheticTag *", false, true).is_empty());
    assert_eq!(issues_for(&c, "SyntheticTag *", false, false).len(), 2);
    assert_eq!(
        issues_for(
            &declaration("int32_t *", "int32_t *"),
            "SyntheticTag *",
            false,
            true
        )
        .len(),
        2
    );
}

#[test]
fn another_generated_type_cannot_prove_a_changed_choice_with_matching_control() {
    let c = declaration("int32_t *", "int32_t *");
    for internal in [false, true] {
        assert_eq!(
            issues_for_mapping(&c, ("char *", "int32_t *"), internal, true).len(),
            2
        );
        assert!(issues_for(&c, "int32_t *", internal, true).is_empty());
    }
}

#[test]
fn generated_array_spelling_keeps_its_choice_with_element_mismatch_control() {
    let c = declaration("void", "uint8_t *");
    for internal in [false, true] {
        let issues = issues_for_mapping(&c, ("uint8_t [ 004 ]", "uint8_t[4]"), internal, false);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(
            issues_for_mapping(&c, ("char [4]", "uint8_t[4]"), internal, false).len(),
            1
        );
    }
}

#[test]
fn unspecified_parameters_keep_the_return_mapping_with_mismatch_control() {
    assert!(issues_for_signature(
        &declaration("int32_t", "char *"),
        ("int32_t", "int32_t"),
        false,
        false,
        false,
    )
    .is_empty());
    assert_eq!(
        issues_for_signature(
            &declaration("char *", "char *"),
            ("int32_t", "int32_t"),
            false,
            false,
            false,
        )
        .len(),
        1
    );
}

/// atl-107.71: decomp's one form of a function pointer, `code *`, is the asked type, where the C
/// shows it. The controls: a C that shows `void *` or another depth, and a type of the signature that
/// no header gives.
#[test]
fn a_function_pointer_is_applied_as_code_with_plain_pointer_and_unknown_type_controls() {
    let code = declaration("code *", "code *");
    for internal in [false, true] {
        for ty in [
            "void *(*)(void *)",
            "int32_t (*)(const char *format, ...)",
            "void (*)(uint8_t[4])",
        ] {
            let issues = issues_for(&code, ty, internal, false);
            assert!(issues.is_empty(), "{ty}: {issues:?}");
            for shown in ["void *", "code **", "int32_t *"] {
                let issues = issues_for(&declaration(shown, shown), ty, internal, false);
                assert_eq!(issues.len(), 2, "{ty} versus {shown}: {issues:?}");
                assert!(issues.iter().all(|i| i.why.contains("no effect on the C")));
            }
        }
        let twice = declaration("code **", "code **");
        assert!(issues_for(&twice, "void (**)(int32_t)", internal, false).is_empty());
        // The same type inside, declared by a header and by none.
        let inner = "void (*)(SyntheticTag *)";
        assert!(issues_for(&code, inner, internal, true).is_empty());
        let issues = issues_for(&code, inner, internal, false);
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(issues
            .iter()
            .all(|i| i.why.contains("nothing declares the type `SyntheticTag *`")));
        // `code *` proves no other pointer, and a malformed signature is no type.
        assert_eq!(issues_for(&code, "char *", internal, false).len(), 2);
        let issues = issues_for(&code, "void *(*)(void", internal, false);
        assert_eq!(issues.len(), 2);
        assert!(issues.iter().all(|i| i.why.contains("`)` is missing")));
    }
}

/// atl-107.75: a refusal shows the type on one line. The control: an ordinary type, as it is spelled.
#[test]
fn a_refused_type_with_a_line_break_is_shown_on_one_line() {
    let c = declaration("void *", "void *");
    for (ty, shown) in [
        ("int *\nplanted", "prototype type `int *\\nplanted` has"),
        ("char *", "prototype type `char *` has"),
    ] {
        let issues = issues_for_mapping(&c, (ty, "void *"), true, false);
        assert_eq!(2, issues.len(), "{issues:?}");
        for issue in issues {
            assert!(issue.why.starts_with(shown), "{}", issue.why);
            assert!(!issue.why.contains('\n'), "{}", issue.why);
        }
    }
}
