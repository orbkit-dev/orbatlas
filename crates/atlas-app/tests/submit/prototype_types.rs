//! Prototype acceptance is checked against synthetic decompiled declarations.
use super::*;

fn text(app: &App, function: &FunctionId) -> String {
    app.function_c(app.revision(), function)
        .unwrap()
        .lines
        .iter()
        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn callee(app: &App, export: &str) -> FunctionId {
    let c = app.function_c(app.revision(), &f(export)).unwrap();
    c.lines
        .iter()
        .flat_map(|l| &l.calls)
        .filter_map(|c| c.target.clone())
        .find(|f| f.function.starts_with("fn_"))
        .unwrap_or_else(|| panic!("one synthetic internal callee in {export}: {c:?}"))
}

fn label(app: &App, function: &FunctionId, returns: &str, params: Vec<Param>) -> Edit {
    Edit::Label {
        function: function.clone(),
        address: u64::from_str_radix(function.function.trim_start_matches("fn_"), 16).unwrap(),
        name: "synthetic_prototype".into(),
        prototype: Some(InternalPrototype {
            returns: returns.into(),
            params,
        }),
        description: None,
        source: source(app, function),
    }
}

#[test]
fn pid_return_reaches_c_with_removed_prototype_control() {
    posix_prototype("sceTinyPrototypePid", "pid_t", None);
}

#[test]
fn off_parameter_reaches_c_with_removed_prototype_control() {
    posix_prototype("sceTinyPrototypeOffset", "off_t", Some("off_t"));
}

fn posix_prototype(export: &str, returns: &str, param: Option<&str>) {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = callee(&app, export);
    let before = text(&app, &function);
    assert!(!before.contains(returns), "control: {before}");
    let mut edits = reasons(&app, &function, false);
    edits.push(label(
        &app,
        &function,
        returns,
        param
            .map(|ty| Param {
                name: "offset".into(),
                ty: ty.into(),
            })
            .into_iter()
            .collect(),
    ));
    submit(&mut app, &function, edits).unwrap();
    let after = text(&app, &function);
    assert!(
        after.contains(&format!("{returns} synthetic_prototype(")),
        "{after}"
    );
    if let Some(ty) = param {
        assert!(after.contains(&format!("{ty} offset")), "{after}");
    }
    run(&mut app, Edit::Undo);
    assert_eq!(
        text(&app, &function),
        before,
        "removing the prototype removes its C types"
    );
}

#[test]
fn same_batch_structure_return_reaches_c_in_either_order_with_omission_controls() {
    structure_return(false);
}

#[test]
fn saved_structure_return_reaches_c_after_reopening_with_omission_controls() {
    structure_return(true);
}

fn structure_return(earlier: bool) {
    let dir = project_with_types(false, false, false, true);
    for label_first in [false, true] {
        for spelling in ["SceSyntheticInfo *", "struct SceSyntheticInfo *"] {
            let mut app = tiny::open(&dir, &support::settings()).unwrap();
            let function = callee(&app, "sceTinyPrototypeInfo");
            // Establish the pointer before asking the C which datum it addresses.
            // The batch replaces this deliberately uninformative return type.
            let baseline = label(&app, &function, "void *", Vec::new());
            run(&mut app, baseline);
            let before = text(&app, &function);
            assert!(!before.contains("SceSyntheticInfo"), "control: {before}");
            let c = app.function_c(app.revision(), &function).unwrap();
            let at = c
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .find_map(|t| match t.subject {
                    Some(Subject::Global { address }) => Some(address),
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!("getter returns the synthetic global's address: {before}")
                });
            let structure = Edit::ImageStructure {
                function: function.clone(),
                name: "SceSyntheticInfo".into(),
                size: 8,
                source: source(&app, &function),
            };
            if earlier {
                run(&mut app, structure.clone());
                run(
                    &mut app,
                    Edit::Save {
                        confirmed: Vec::new(),
                    },
                );
                app = tiny::open(&dir, &support::settings()).unwrap();
            }
            let mut edits = reasons(&app, &function, false);
            let prototype = label(&app, &function, spelling, Vec::new());
            if !earlier && !label_first {
                edits.push(structure.clone());
            }
            edits.push(prototype);
            if !earlier && label_first {
                edits.push(structure.clone());
            }
            edits.push(Edit::GlobalInstance {
                function: function.clone(),
                at,
                structure: "SceSyntheticInfo".into(),
                name: "g_synthetic_info".into(),
                count: 1,
                source: source(&app, &function),
            });
            submit(&mut app, &function, edits).unwrap();
            let after = text(&app, &function);
            assert!(
                after.contains("SceSyntheticInfo * synthetic_prototype(")
                    || after.contains("SceSyntheticInfo *synthetic_prototype("),
                "{after}"
            );
            assert!(after.contains("g_synthetic_info"), "{after}");
            run(&mut app, Edit::Undo);
            assert!(
                !text(&app, &function).contains("SceSyntheticInfo"),
                "prototype control"
            );
        }
    }
}

#[test]
fn unknown_prototype_types_are_refused_per_choice_with_repaired_controls() {
    let dir = project_with_types(false, false, false, true);
    for (ty, parameter) in [
        ("SyntheticMissing", false),
        ("SyntheticMissing *", false),
        ("SyntheticMissing", true),
        ("SyntheticMissing *", true),
    ] {
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        let function = callee(&app, "sceTinyPrototypeOffset");
        let before = text(&app, &function);
        let revision = app.revision();
        let mut edits = reasons(&app, &function, false);
        edits.push(label(
            &app,
            &function,
            if parameter { "int64_t" } else { ty },
            vec![Param {
                name: "offset".into(),
                ty: if parameter { ty } else { "int64_t" }.into(),
            }],
        ));
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found
                .iter()
                .any(|issue| matches!(&issue.item, SubmitItem::Choice { key }
            if key.ends_with(if parameter { ":params[0]:type" } else { ":returns" }))
                    && issue.why.contains(ty)
                    && issue.why.contains("no effect on the C")
                    && issue.source.is_some()),
            "{found:?}"
        );
        assert_eq!(app.revision(), revision);
        assert_eq!(text(&app, &function), before);
        let mut repaired = reasons(&app, &function, false);
        repaired.push(label(
            &app,
            &function,
            "off_t",
            vec![Param {
                name: "offset".into(),
                ty: "off_t".into(),
            }],
        ));
        submit(&mut app, &function, repaired).unwrap();
        assert!(text(&app, &function).contains("off_t offset"));
    }
}

#[test]
fn public_prototype_type_refusal_names_the_choice_with_pid_return_control() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypePid");
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPrototypePid".into(),
        },
    );
    let build = |ty: &str| {
        let mut edits = reasons(&app, &function, true);
        edits.extend([
            Edit::Arity {
                function: function.clone(),
                arity: 0,
                source: source(&app, &function),
                also: vec![],
            },
            Edit::Returns {
                function: function.clone(),
                ty: ty.into(),
                source: source(&app, &function),
                also: vec![],
            },
        ]);
        edits
    };
    let bad = build("SyntheticMissing *");
    let repaired = build("pid_t");
    let found = issues(submit(&mut app, &function, bad));
    assert!(
        found
            .iter()
            .any(|issue| matches!(&issue.item, SubmitItem::Choice { key }
        if key.starts_with("names:functions:") && key.ends_with(":returns"))
                && issue.why.contains("SyntheticMissing *")
                && issue.source.is_some()),
        "{found:?}"
    );
    submit(&mut app, &function, repaired).unwrap();
    assert!(text(&app, &function).contains("pid_t sceTinyPrototypePid(void)"));
}
