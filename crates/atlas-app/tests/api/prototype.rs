use super::*;
use atlas_choices::described::{Carrier, HeaderTypes};
use atlas_decomp::c::{CLine, CToken, Said};
use atlas_external::freebsd_layout::Layout;
use serde_json::json;

/// A separate header declaration can carry an array's native element under an alias.
struct Headers;

impl HeaderTypes for Headers {
    fn canonical(&self, _: &str, names: &[String]) -> BTreeMap<String, Result<String, String>> {
        names
            .iter()
            .map(|name| (name.clone(), Ok(name.clone())))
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

fn issues_for(
    c: &Pseudo,
    ty: &str,
    internal: bool,
    aliases: &BTreeMap<String, String>,
) -> Vec<SubmitIssue> {
    let before = json!({"returns":"void *", "params":[{"type":"void *", "name":"input"}]});
    let mut entry = json!({"returns":ty, "params":[{"type":ty, "name":"input"}]});
    if internal {
        entry["address"] = json!("0x100");
    } else {
        entry["function"] = json!("synthetic_function");
    }
    let mut issues = Vec::new();
    check(
        c,
        (Some(&before), &entry),
        ("synthetic", "synthetic_function"),
        (aliases, &Enums::default()),
        &mut issues,
    );
    issues
}

#[test]
fn native_prototype_types_keep_precedence_over_other_header_aliases_with_mismatch_controls() {
    let mut carrier = Carrier::new(&Headers, Default::default(), BTreeSet::new());
    let carried = carrier
        .map("synthetic", "char [4]", &mut Vec::new(), &mut Vec::new())
        .unwrap();
    assert_eq!(carried, "struct_char *");
    let aliases = carrier.aliases();
    assert_eq!(aliases.get("char").map(String::as_str), Some("struct_char"));
    for internal in [false, true] {
        for requested in ["char *", "const char *", "char **"] {
            let c = declaration(requested, requested);
            // Removing the unrelated header declaration makes the old gate pass too.
            assert!(issues_for(&c, requested, internal, &BTreeMap::new()).is_empty());
            let issues = issues_for(&c, requested, internal, &aliases);
            assert!(issues.is_empty(), "{requested}: {issues:?}");
            for actual in ["int32_t *", "char"] {
                let issues =
                    issues_for(&declaration(actual, actual), requested, internal, &aliases);
                assert_eq!(issues.len(), 2, "{requested} versus {actual}: {issues:?}");
                assert!(issues.iter().all(|i| i.why.contains("no effect on the C")));
            }
        }
        // A single printed pointer cannot prove a requested second pointer level.
        assert_eq!(
            issues_for(
                &declaration("char *", "char *"),
                "char **",
                internal,
                &aliases
            )
            .len(),
            2
        );
        assert!(issues_for(
            &declaration("int32_t", "int32_t"),
            "int32_t",
            internal,
            &aliases
        )
        .is_empty());
    }
}

#[test]
fn header_aliases_still_require_the_declared_type_with_missing_alias_control() {
    let c = declaration("struct_SyntheticTag *", "struct_SyntheticTag *");
    let aliases = BTreeMap::from([("SyntheticTag".into(), "struct_SyntheticTag".into())]);
    assert!(issues_for(&c, "SyntheticTag *", false, &aliases).is_empty());
    assert_eq!(
        issues_for(&c, "SyntheticTag *", false, &BTreeMap::new()).len(),
        2
    );
    assert_eq!(
        issues_for(
            &declaration("int32_t *", "int32_t *"),
            "SyntheticTag *",
            false,
            &aliases
        )
        .len(),
        2
    );
}
