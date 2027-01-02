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

fn alternate_source(app: &App, function: &FunctionId) -> Source {
    let listing = app.listing(app.revision(), function).unwrap();
    let line = listing
        .lines
        .iter()
        .filter(|l| l.address.is_some())
        .nth(1)
        .unwrap();
    Source::ModelReading {
        model: "synthetic/model".into(),
        image: listing.image.unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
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
    let edits = of_the_resulting_c(&app, &function, edits);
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
fn image_size_t_rename_reaches_the_gate_with_native_pointer_and_undo_controls() {
    let dir = project_with_types(false, false, false, true);
    for collision in [false, true] {
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        let function = callee(&app, "sceTinyPrototypeInfo");
        let baseline = label(&app, &function, "void *", Vec::new());
        run(&mut app, baseline);
        let c = app.function_c(app.revision(), &function).unwrap();
        let at = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find_map(|t| match t.subject {
                Some(Subject::Global { address }) => Some(address),
                _ => None,
            })
            .expect("the synthetic getter returns a global's address");
        if collision {
            // Existing image names are the person's choices, outside this submission.
            for edit in [
                Edit::ImageStructure {
                    function: function.clone(),
                    name: "size_t".into(),
                    size: 8,
                    source: source(&app, &function),
                },
                Edit::GlobalInstance {
                    function: function.clone(),
                    at,
                    structure: "size_t".into(),
                    name: "size_t".into(),
                    count: 1,
                    source: source(&app, &function),
                },
            ] {
                run(&mut app, edit);
            }
        }
        let before = text(&app, &function);
        let mut edits = reasons(&app, &function, false);
        edits.push(label(
            &app,
            &function,
            "size_t *",
            vec![Param {
                name: "input".into(),
                ty: "size_t *".into(),
            }],
        ));
        submit(&mut app, &function, edits).unwrap();
        let after = text(&app, &function);
        let expected = if collision { "size_t_t" } else { "size_t" };
        assert!(
            after.contains(&format!("{expected} * synthetic_prototype("))
                || after.contains(&format!("{expected} *synthetic_prototype(")),
            "{after}"
        );
        assert!(after.contains(&format!("{expected} *input")), "{after}");
        run(&mut app, Edit::Undo);
        assert_eq!(text(&app, &function), before);
    }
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
        let repaired = of_the_resulting_c(&app, &function, repaired);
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
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    assert!(!saved.written.is_empty());
}

/// atl-107.55: a model that read the code submits `void` over a measured 32-bit write of rax: the
/// gate accepts it, the C shows it and Save writes it. The control: `void` of a function whose
/// synthetic caller reads the result is refused by the same gate, naming the call site, and its
/// measured width is accepted. A pointer over the same writes (atl-107.81) is accepted and refused
/// alike.
#[test]
fn void_read_in_the_code_reaches_the_c_with_a_read_result_control() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let submit_as = |app: &mut App, name: &str, ty: &str| {
        let function = f(name);
        run(
            app,
            Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
        );
        let mut edits = reasons(app, &function, true);
        for edit in [
            Edit::Arity {
                function: function.clone(),
                arity: 0,
                source: source(app, &function),
                also: vec![],
            },
            Edit::Returns {
                function: function.clone(),
                ty: ty.into(),
                source: source(app, &function),
                also: vec![],
            },
        ] {
            edits.push(edit);
        }
        let edits = of_the_resulting_c(app, &function, edits);
        let result = submit(app, &function, edits);
        (result, text(app, &function))
    };
    let found = issues(submit_as(&mut app, "sceTinyStateGet", "void").0);
    assert!(
        found
            .iter()
            .any(|i| i.why.contains("returns-not-the-measured-width")
                && i.why.contains("read rax after the call")
                && i.why.contains("libSceTinyCaller.sprx:fn_")),
        "{found:?}"
    );
    let found = issues(submit_as(&mut app, "sceTinyStateGet", "void *").0);
    assert!(
        found
            .iter()
            .any(|i| i.why.contains("returns-not-the-measured-width")
                && i.why.contains("callers read rax at 32 bits")),
        "{found:?}"
    );
    let (accepted, c) = submit_as(&mut app, "sceTinyStateGet", "int32_t");
    accepted.unwrap();
    assert!(c.contains("int32_t sceTinyStateGet(void)"), "{c}");
    let (accepted, c) = submit_as(&mut app, "sceTinyPrototypePid", "void");
    accepted.unwrap();
    assert!(c.contains("void sceTinyPrototypePid(void)"), "{c}");
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    assert!(!saved.written.is_empty());
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let (accepted, c) = submit_as(&mut app, "sceTinyPrototypePid", "void *");
    accepted.unwrap();
    assert!(
        c.contains("sceTinyPrototypePid(void)") && c.contains("void *"),
        "{c}"
    );
    // A set of one's own for the return is offered at the width read, resting on no measurement.
    // The control: the function a caller reads, at the width measured.
    let offered = |app: &App, name: &str| {
        let function = f(name);
        let steps = app.steps(app.revision(), &function).unwrap().steps;
        let step = steps.iter().position(|s| s.kind == "returns").unwrap();
        let at = atlas_api::StepAt { function, step };
        let own = app.fill_in(app.revision(), &at).unwrap().own.unwrap();
        (own.base, own.source.is_some())
    };
    assert_eq!(
        offered(&app, "sceTinyPrototypePid"),
        (Some("int64_t".into()), false)
    );
    assert_eq!(
        offered(&app, "sceTinyStateGet"),
        (Some("int32_t".into()), true)
    );
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
}

/// atl-107.57: a model that read the code submits seven parameters of an export whose record
/// bounds neither its registers from above nor its stack: the gate accepts the count and the
/// seventh parameter, the C the decompiler gives declares all seven, and Save writes them. The
/// controls: the same batch with the count 6 refuses the seventh parameter, and a count past what
/// the measurement can see of the stack is refused.
#[test]
fn seven_parameters_reach_the_c_with_a_count_of_six_control() {
    const NAMES: [&str; 7] = ["offset", "a", "b", "c", "d", "e", "alignment"];
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypeOffset");
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPrototypeOffset".into(),
        },
    );
    let build = |app: &App, arity: u32| {
        let source = source(app, &function);
        let mut edits = reasons(app, &function, true);
        edits.push(Edit::Arity {
            function: function.clone(),
            arity,
            source: source.clone(),
            also: vec![],
        });
        edits.push(Edit::Returns {
            function: function.clone(),
            ty: "int64_t".into(),
            source: source.clone(),
            also: vec![],
        });
        for (index, name) in NAMES.iter().enumerate() {
            for (part, text) in [(Part::Type, "int64_t"), (Part::Name, name)] {
                edits.push(Edit::Param {
                    function: function.clone(),
                    index,
                    part,
                    text: text.into(),
                    source: source.clone(),
                    also: vec![],
                });
            }
        }
        edits
    };
    let six = build(&app, 6);
    let found = issues(submit(&mut app, &function, six));
    assert!(
        found
            .iter()
            .any(|i| i.why.contains("the arity chosen is 6")),
        "{found:?}"
    );
    let many = build(&app, 23);
    let found = issues(submit(&mut app, &function, many));
    assert!(found.iter().any(|i| i.why.contains("0 to 22")), "{found:?}");
    let seven = build(&app, 7);
    let seven = of_the_resulting_c(&app, &function, seven);
    submit(&mut app, &function, seven).unwrap();
    let c = text(&app, &function);
    // The declaration is wrapped where it is long.
    let flat: String = c.split_whitespace().collect();
    let list: Vec<String> = NAMES.iter().map(|n| format!("int64_t{n}")).collect();
    assert!(
        flat.contains(&format!("sceTinyPrototypeOffset({})", list.join(","))),
        "{c}"
    );
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    assert!(!saved.written.is_empty());
}

/// atl-107.57: once seven are chosen the seventh argument's card has its name and its type to fill
/// in, and what they send is the parameter's place. The controls: six chosen give no such step, and
/// the count unsourced by anything measured adds no row past itself.
#[test]
fn the_seventh_argument_s_card_takes_its_name_and_type() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypeOffset");
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPrototypeOffset".into(),
        },
    );
    let source = source(&app, &function);
    let choose = |app: &mut App, arity: u32| {
        run(
            app,
            Edit::Arity {
                function: function.clone(),
                arity,
                source: source.clone(),
                also: vec![],
            },
        );
    };
    let card = |app: &App, argument: usize| {
        let steps = app.steps(app.revision(), &function).unwrap();
        let step = steps
            .steps
            .iter()
            .position(|s| s.kind == "param" && s.position == Some(argument))?;
        let at = StepAt {
            function: function.clone(),
            step,
        };
        Some(app.fill_in(app.revision(), &at).unwrap())
    };
    choose(&mut app, 6);
    assert!(card(&app, 5).is_some());
    assert!(card(&app, 6).is_none(), "six have no seventh");
    choose(&mut app, 7);
    let seventh = card(&app, 6).expect("the seventh's step");
    assert!(card(&app, 7).is_none(), "seven have no eighth");
    assert_eq!(Vec::<String>::new(), seventh.notes);
    let fields: Vec<_> = seventh.fields.iter().map(|x| x.of.clone()).collect();
    let of = |part| FieldOf::Param { index: 6, part };
    assert_eq!(vec![of(Part::Name), of(Part::Type)], fields);
    for (field, text) in [(of(Part::Type), "int64_t"), (of(Part::Name), "alignment")] {
        let form = FormFor::Part {
            function: function.clone(),
            part: field.part(),
        };
        app.source_form(app.revision(), &form)
            .expect("its source is asked");
        let edit = field
            .edit(&function, &[text.into()], Some(source.clone()), vec![])
            .unwrap();
        run(&mut app, edit);
    }
    let steps = app.steps(app.revision(), &function).unwrap();
    let held = steps
        .steps
        .iter()
        .find(|s| s.kind == "param" && s.position == Some(6))
        .and_then(|s| s.held.clone());
    assert_eq!(
        Some(Held::Param {
            name: Some("alignment".into()),
            ty: Some("int64_t".into())
        }),
        held
    );
}

#[test]
fn bound_sets_prototype_is_accepted_with_unbound_control() {
    // As in bound_sets, a return binding also determines its C type. This
    // synthetic 64-bit function exercises a positional parameter binding too.
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypeOffset");
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPrototypeOffset".into(),
        },
    );
    let edit = Edit::Arity {
        function: function.clone(),
        arity: 1,
        source: source(&app, &function),
        also: vec![],
    };
    run(&mut app, edit);
    let edit = Edit::Param {
        function: function.clone(),
        index: 0,
        part: Part::Type,
        text: "long".into(),
        source: source(&app, &function),
        also: vec![],
    };
    run(&mut app, edit);
    run(
        &mut app,
        Edit::ConstantNew {
            library: tiny::TINY.into(),
            set: "tiny_status".into(),
            kind: SetKind::Enum,
            base: Some("int64_t".into()),
        },
    );
    let edit = Edit::ConstantValue {
        library: tiny::TINY.into(),
        set: "tiny_status".into(),
        value: 22,
        name: "TINY_EINVAL".into(),
        source: source(&app, &function),
        name_source: None,
        note: None,
        was: None,
    };
    run(&mut app, edit);
    for target in [
        BindTarget::Returns {
            function: function.clone(),
        },
        BindTarget::Param {
            function: function.clone(),
            param: 0,
        },
    ] {
        let edit = Edit::ConstantBind {
            library: tiny::TINY.into(),
            set: "tiny_status".into(),
            target,
            source: source(&app, &function),
        };
        run(&mut app, edit);
    }
    let mut edits = reasons(&app, &function, true);
    edits.extend([
        Edit::Returns {
            function: function.clone(),
            ty: "int64_t".into(),
            source: source(&app, &function),
            also: vec![],
        },
        Edit::Param {
            function: function.clone(),
            index: 0,
            part: Part::Type,
            text: "int64_t".into(),
            source: source(&app, &function),
            also: vec![],
        },
        Edit::Param {
            function: function.clone(),
            index: 0,
            part: Part::Name,
            text: "status".into(),
            source: source(&app, &function),
            also: vec![],
        },
    ]);
    let edits = of_the_resulting_c(&app, &function, edits);
    submit(&mut app, &function, edits).unwrap();
    let c = text(&app, &function);
    assert!(
        c.contains("tiny_status sceTinyPrototypeOffset(tiny_status status)"),
        "{c}"
    );
    for target in [
        BindTarget::Returns {
            function: function.clone(),
        },
        BindTarget::Param {
            function: function.clone(),
            param: 0,
        },
    ] {
        run(
            &mut app,
            Edit::ConstantUnbind {
                library: tiny::TINY.into(),
                set: "tiny_status".into(),
                target,
            },
        );
    }
    let c = text(&app, &function);
    assert!(
        c.contains("int64_t sceTinyPrototypeOffset(int64_t status)"),
        "unbound control: {c}"
    );
}

#[test]
fn array_return_is_refused_with_pointer_and_parameter_array_controls() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = callee(&app, "sceTinyPrototypeOffset");
    let before = text(&app, &function);
    let revision = app.revision();
    let mut edits = reasons(&app, &function, false);
    edits.push(label(
        &app,
        &function,
        "uint8_t [4]",
        vec![Param {
            name: "bytes".into(),
            ty: "uint8_t [4]".into(),
        }],
    ));
    let found = issues(submit(&mut app, &function, edits));
    assert!(
        found.iter().any(
            |i| matches!(&i.item, SubmitItem::Choice { key } if key.ends_with(":returns"))
                && i.why.contains("uint8_t [4]")
                && i.why.contains("array")
                && i.source.is_some()
        ),
        "{found:?}"
    );
    assert_eq!(app.revision(), revision);
    assert_eq!(text(&app, &function), before);
    let mut edits = reasons(&app, &function, false);
    edits.push(label(
        &app,
        &function,
        "uint8_t *",
        vec![Param {
            name: "bytes".into(),
            ty: "uint8_t [4]".into(),
        }],
    ));
    let edits = of_the_resulting_c(&app, &function, edits);
    submit(&mut app, &function, edits).unwrap();
    let c = text(&app, &function);
    assert!(
        c.contains("uint8_t * synthetic_prototype(uint8_t *bytes)")
            || c.contains("uint8_t *synthetic_prototype(uint8_t *bytes)"),
        "{c}"
    );
}

#[test]
fn header_catalog_types_reach_annotation_c_with_unknown_pointer_control() {
    let dir = project_with_types(false, false, false, true);
    // Header types and tags are public ABI vocabulary; the declarations and bodies
    // here are invented independently of reference data.
    for ty in [
        "sigset_t *",
        "const sigset_t *",
        "struct sigaction *",
        "const struct sigaction *",
        "const timespec *",
        "timeval *",
        "struct stat *",
    ] {
        let mut inputs = tiny::inputs(&support::settings());
        inputs.root = dir.join(tiny::REPO);
        inputs.pinned_pages = true;
        let mut app = App::open(
            inputs,
            Some("../store".into()),
            tiny::TINY,
            "tiny with headers",
        )
        .unwrap();
        let function = callee(&app, "sceTinyPrototypeOffset");
        let before = text(&app, &function);
        let mut edits = reasons(&app, &function, false);
        edits.push(label(
            &app,
            &function,
            "int64_t",
            vec![Param {
                name: "input".into(),
                ty: ty.into(),
            }],
        ));
        let edits = of_the_resulting_c(&app, &function, edits);
        let accepted = edits.clone();
        submit(&mut app, &function, edits).unwrap();
        let c = text(&app, &function);
        let base = ty
            .trim_start_matches("const ")
            .trim_start_matches("struct ");
        assert!(c.contains(&format!("{}input", base)), "{ty}: {c}");
        run(&mut app, Edit::Undo);
        assert_eq!(text(&app, &function), before);
        let mut edits = reasons(&app, &function, false);
        edits.push(label(
            &app,
            &function,
            "int64_t",
            vec![Param {
                name: "input".into(),
                ty: "SyntheticNoHeader *".into(),
            }],
        ));
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found.iter().any(|i| i.why.contains("SyntheticNoHeader *")),
            "{found:?}"
        );
        submit(&mut app, &function, accepted).unwrap();
        let saved = app.save_submission(app.revision()).unwrap();
        assert!(saved.save.refused.is_empty(), "{ty}: {saved:?}");
        assert!(!saved.written.is_empty());
    }
}

#[test]
fn unchanged_annotation_types_survive_metadata_edits_with_changed_type_controls() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = callee(&app, "sceTinyPrototypeOffset");
    let baseline = label(
        &app,
        &function,
        "SyntheticOldReturn *",
        vec![Param {
            name: "input".into(),
            ty: "SyntheticOldParam *".into(),
        }],
    );
    run(&mut app, baseline);
    for (i, name) in ["renamed_input", "renamed_input"].into_iter().enumerate() {
        let mut edits = reasons(&app, &function, false);
        // Replacing the label also replaces the prototype source. The first edit
        // changes a parameter name, the second changes only its source quotation.
        let mut edit = label(
            &app,
            &function,
            "SyntheticOldReturn *",
            vec![Param {
                name: name.into(),
                ty: "SyntheticOldParam *".into(),
            }],
        );
        if i == 1 {
            if let Edit::Label { source, .. } = &mut edit {
                *source = alternate_source(&app, &function);
            }
        }
        edits.push(edit);
        submit(&mut app, &function, edits).unwrap();
    }
    // Changing only one position enforces that position, leaving the other legacy type alone.
    for (returns, param, bad) in [
        ("SyntheticNewReturn *", "SyntheticOldParam *", true),
        ("int64_t", "SyntheticOldParam *", false),
        ("int64_t", "SyntheticNewParam *", true),
        ("int64_t", "off_t", false),
    ] {
        let mut edits = reasons(&app, &function, false);
        edits.push(label(
            &app,
            &function,
            returns,
            vec![Param {
                name: "renamed_input".into(),
                ty: param.into(),
            }],
        ));
        let result = submit(&mut app, &function, edits);
        if bad {
            let found = issues(result);
            assert!(
                found
                    .iter()
                    .any(|i| i.why.contains(if returns.starts_with("SyntheticNew") {
                        returns
                    } else {
                        param
                    })),
                "{found:?}"
            );
        } else {
            result.unwrap();
        }
    }
}

#[test]
fn unchanged_public_types_survive_metadata_edits_with_position_controls() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypeOffset");
    // These tags remain opaque to decomp, but have honest C forward declarations.
    let evidence = source(&app, &function);
    for edit in [
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPrototypeOffset".into(),
        },
        Edit::Arity {
            function: function.clone(),
            arity: 1,
            source: evidence.clone(),
            also: vec![],
        },
        Edit::Returns {
            function: function.clone(),
            ty: "struct SyntheticOldReturn *".into(),
            source: evidence.clone(),
            also: vec![],
        },
        Edit::Param {
            function: function.clone(),
            index: 0,
            part: Part::Type,
            text: "struct SyntheticOldParam *".into(),
            source: evidence.clone(),
            also: vec![],
        },
    ] {
        run(&mut app, edit);
    }
    let mut edits = reasons(&app, &function, true);
    edits.push(Edit::Param {
        function: function.clone(),
        index: 0,
        part: Part::Name,
        text: "input".into(),
        source: evidence.clone(),
        also: vec![],
    });
    let edits = of_the_resulting_c(&app, &function, edits);
    submit(&mut app, &function, edits).unwrap();
    let changed_source = alternate_source(&app, &function);
    let mut edits = reasons(&app, &function, true);
    edits.push(Edit::Param {
        function: function.clone(),
        index: 0,
        part: Part::Type,
        text: "struct SyntheticOldParam *".into(),
        source: changed_source,
        also: vec![],
    });
    submit(&mut app, &function, edits).unwrap();
    for (part, ty, bad) in [
        (None, "SyntheticChangedReturn *", true),
        (None, "int64_t", false),
        (Some(0), "SyntheticChangedParam *", true),
        (Some(0), "off_t", false),
    ] {
        let mut edits = reasons(&app, &function, true);
        edits.push(match part {
            None => Edit::Returns {
                function: function.clone(),
                ty: ty.into(),
                source: evidence.clone(),
                also: vec![],
            },
            Some(index) => Edit::Param {
                function: function.clone(),
                index,
                part: Part::Type,
                text: ty.into(),
                source: evidence.clone(),
                also: vec![],
            },
        });
        let result = submit(&mut app, &function, edits);
        if bad {
            let found = issues(result);
            assert!(found.iter().any(|i| i.why.contains(ty)), "{found:?}");
        } else {
            result.unwrap();
        }
    }
}

#[test]
fn header_alias_reaches_c_when_function_owns_the_type_name_with_unknown_control() {
    let dir = project_with_types(false, false, false, true);
    let mut inputs = tiny::inputs(&support::settings());
    inputs.root = dir.join(tiny::REPO);
    inputs.pinned_pages = true;
    let mut app = App::open(
        inputs,
        Some(tiny::STORE.into()),
        tiny::TINY,
        "tiny with headers",
    )
    .unwrap();
    let function = callee(&app, "sceTinyPrototypeOffset");
    let before = text(&app, &function);
    let prototype = |ty: &str| {
        let mut edit = label(
            &app,
            &function,
            "int64_t",
            vec![Param {
                name: "input".into(),
                ty: ty.into(),
            }],
        );
        if let Edit::Label { name, .. } = &mut edit {
            *name = "sigaction".into();
        }
        edit
    };
    let mut bad = reasons(&app, &function, false);
    bad.push(prototype("struct SyntheticNoHeader *"));
    let good: Vec<_> = ["sigaction *", "struct sigaction *"]
        .map(|ty| {
            let mut edits = reasons(&app, &function, false);
            edits.push(prototype(ty));
            edits
        })
        .into();
    let found = issues(submit(&mut app, &function, bad));
    assert!(
        found
            .iter()
            .any(|i| i.why.contains("struct SyntheticNoHeader *")),
        "{found:?}"
    );
    for edits in good {
        let edits = of_the_resulting_c(&app, &function, edits);
        submit(&mut app, &function, edits).unwrap();
        let c = text(&app, &function);
        assert!(c.contains("sigaction(struct_sigaction *input)"), "{c}");
        run(&mut app, Edit::Undo);
        assert_eq!(text(&app, &function), before);
    }
}

#[test]
fn header_union_is_refused_per_choice_with_struct_control() {
    let dir = project_with_types(false, false, false, true);
    let mut inputs = tiny::inputs(&support::settings());
    inputs.root = dir.join(tiny::REPO);
    inputs.pinned_pages = true;
    let mut app = App::open(
        inputs,
        Some(tiny::STORE.into()),
        tiny::TINY,
        "tiny with headers",
    )
    .unwrap();
    let function = callee(&app, "sceTinyPrototypeOffset");
    let before = text(&app, &function);
    let revision = app.revision();
    for types in [
        vec!["union timespec *"],
        vec!["struct timespec *", "union timespec *"],
        vec!["union timespec *", "struct timespec *"],
    ] {
        let index = types.iter().position(|t| t.starts_with("union ")).unwrap();
        let mut edits = reasons(&app, &function, false);
        edits.push(label(
            &app,
            &function,
            "int64_t",
            types
                .iter()
                .enumerate()
                .map(|(i, ty)| Param {
                    name: format!("input{i}"),
                    ty: (*ty).into(),
                })
                .collect(),
        ));
        let found = issues(submit(&mut app, &function, edits));
        assert!(
            found
                .iter()
                .any(|issue| matches!(&issue.item, SubmitItem::Choice { key }
                if key.ends_with(&format!(":params[{index}]:type")))
                    && issue.why.contains("union timespec *")
                    && issue.source.is_some()),
            "{found:?}"
        );
        assert_eq!(app.revision(), revision);
        assert_eq!(text(&app, &function), before);
    }
    let mut repaired = reasons(&app, &function, false);
    repaired.push(label(
        &app,
        &function,
        "int64_t",
        vec![Param {
            name: "input".into(),
            ty: "struct timespec *".into(),
        }],
    ));
    let repaired = of_the_resulting_c(&app, &function, repaired);
    submit(&mut app, &function, repaired).unwrap();
    let c = text(&app, &function);
    assert!(c.contains("synthetic_prototype(timespec *input)"), "{c}");
    run(&mut app, Edit::Undo);
    assert_eq!(text(&app, &function), before);
}

#[test]
fn header_catalog_returns_pass_save_with_unknown_prototype_control() {
    let dir = project_with_types(false, false, false, true);
    for ty in [
        "sigset_t *",
        "const sigset_t *",
        "struct sigaction *",
        "const struct sigaction *",
        "const timespec *",
        "timeval *",
        "struct stat *",
    ] {
        let mut inputs = tiny::inputs(&support::settings());
        inputs.root = dir.join(tiny::REPO);
        inputs.pinned_pages = true;
        let mut app = App::open(
            inputs,
            Some(tiny::STORE.into()),
            tiny::TINY,
            "tiny with headers",
        )
        .unwrap();
        let function = f("sceTinyPrototypeInfo");
        run(
            &mut app,
            Edit::FunctionName {
                function: function.clone(),
                name: "sceTinyPrototypeInfo".into(),
            },
        );
        let build = |app: &mut App, ty: &str| {
            let mut declaration = vec![
                Edit::Arity {
                    function: function.clone(),
                    arity: 0,
                    source: source(app, &function),
                    also: vec![],
                },
                Edit::Returns {
                    function: function.clone(),
                    ty: ty.into(),
                    source: source(app, &function),
                    also: vec![],
                },
            ];
            // A typed return can introduce a local. Collect its reading from
            // the candidate C, then remove the trial before submitting it.
            run(
                app,
                Edit::Batch {
                    edits: declaration.clone(),
                },
            );
            let open = reasons(app, &function, true);
            run(app, Edit::Undo);
            declaration.extend(open);
            declaration
        };
        let bad = build(&mut app, "SyntheticNoHeader *");
        let good = build(&mut app, ty);
        let found = issues(submit(&mut app, &function, bad));
        assert!(
            found.iter().any(|i| i.why.contains("SyntheticNoHeader *")),
            "{found:?}"
        );
        // The catalog can lay out `struct stat`, but a bare `stat` typedef collides with
        // libc's function. Save must refuse this even though decomp can carry its tag.
        if ty == "struct stat *" {
            let undeclarable = build(&mut app, "stat *");
            let found = issues(submit(&mut app, &function, undeclarable.clone()));
            assert!(
                found.iter().any(|i| i.why.contains("cannot be declared")),
                "{found:?}"
            );
            run(
                &mut app,
                Edit::Batch {
                    edits: undeclarable,
                },
            );
            let saved = app.save_submission(app.revision()).unwrap();
            assert!(!saved.save.refused.is_empty(), "{saved:?}");
            assert!(saved.written.is_empty(), "{saved:?}");
        }
        submit(&mut app, &function, good).unwrap();
        let c = text(&app, &function);
        let base = ty
            .trim_start_matches("const ")
            .trim_start_matches("struct ")
            .trim_end_matches(" *");
        assert!(
            c.contains(&format!("{base} *sceTinyPrototypeInfo("))
                || c.contains(&format!("{base} * sceTinyPrototypeInfo(")),
            "{ty}: {c}"
        );
        let saved = app.save_submission(app.revision()).unwrap();
        assert!(saved.save.refused.is_empty(), "{ty}: {saved:?}");
        assert!(!saved.written.is_empty());
    }
}

/// atl-107.71: a function pointer in an unexported function's prototype is told as `code *`, passes
/// the gate and Save, and is read back with its signature. The controls: a malformed signature, a type
/// inside that nothing declares, and `void *`, which is told as itself.
#[test]
fn a_function_pointer_reaches_the_c_and_annotations_with_malformed_and_undeclared_controls() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = callee(&app, "sceTinyPrototypeOffset");
    let edits = |app: &App, ty: &str| {
        let mut edits = reasons(app, &function, false);
        edits.push(label(
            app,
            &function,
            "int64_t",
            vec![Param {
                name: "start".into(),
                ty: ty.into(),
            }],
        ));
        edits
    };
    let before = text(&app, &function);
    for (ty, said) in [
        ("void *(*)(void", "`)` is missing"),
        ("void (*)()", "`(void)`"),
        ("void (*)(SyntheticMissing *)", "`SyntheticMissing *`"),
        // atl-107.75: a line break and what follows it; the control is `void *` below.
        ("void *\necho planted", "control character"),
        ("void *(*)(void *)\necho planted", "control character"),
        // A declaration of its own before the type.
        ("int evil; int *", "int evil; int *"),
    ] {
        let batch = edits(&app, ty);
        let refused = format!("{:?}", submit(&mut app, &function, batch).unwrap_err());
        assert!(refused.contains(said), "{ty}: {refused}");
        // The type is shown on one line, its line break written out: escaped once by the refusal and
        // once more by this test's `{:?}`.
        assert!(!refused.contains(")\\necho"), "{ty}: {refused}");
        assert!(!refused.contains("*\\necho"), "{ty}: {refused}");
        assert_eq!(before, text(&app, &function));
    }
    for (ty, shown) in [
        ("void *", "void *start"),
        ("void *(*)(void *)", "code *start"),
    ] {
        let batch = edits(&app, ty);
        let batch = of_the_resulting_c(&app, &function, batch);
        submit(&mut app, &function, batch).unwrap();
        let c = text(&app, &function);
        assert!(c.contains(shown), "{ty}: {c}");
        assert!(!c.contains("not applied"), "{ty}: {c}");
        if ty == "void *" {
            run(&mut app, Edit::Undo);
        }
    }
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    let reopened = tiny::open(&dir, &support::settings()).unwrap();
    assert!(text(&reopened, &function).contains("code *start"));
    let kept = saved.written.iter().any(|p| {
        std::fs::read_to_string(dir.join(tiny::REPO).join(p))
            .is_ok_and(|t| t.contains("void *(*)(void *)"))
    });
    assert!(kept, "{saved:?}");
}

/// atl-107.71: an export's returned function pointer passes the names check, the gate and Save. The
/// control: a type of its signature that no header declares is refused.
#[test]
fn a_returned_function_pointer_passes_save_with_an_undeclared_type_control() {
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypeInfo");
    run(
        &mut app,
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyPrototypeInfo".into(),
        },
    );
    let build = |app: &mut App, ty: &str| {
        let mut declaration = vec![
            Edit::Arity {
                function: function.clone(),
                arity: 0,
                source: source(app, &function),
                also: vec![],
            },
            Edit::Returns {
                function: function.clone(),
                ty: ty.into(),
                source: source(app, &function),
                also: vec![],
            },
        ];
        run(
            app,
            Edit::Batch {
                edits: declaration.clone(),
            },
        );
        let open = reasons(app, &function, true);
        run(app, Edit::Undo);
        declaration.extend(open);
        declaration
    };
    for (ty, said) in [
        ("void (*)(SyntheticMissing *)", "SyntheticMissing *"),
        // atl-107.75: the control is the same type with no line break, below.
        ("void (*)(int32_t)\necho planted", "control character"),
        ("int evil; int *", "int evil; int *"),
    ] {
        let bad = build(&mut app, ty);
        let refused = format!("{:?}", submit(&mut app, &function, bad).unwrap_err());
        assert!(refused.contains(said), "{refused}");
    }
    let good = build(&mut app, "void (*)(int32_t)");
    submit(&mut app, &function, good).unwrap();
    let c = text(&app, &function);
    assert!(c.contains("code * sceTinyPrototypeInfo(void)"), "{c}");
    let shown: String = app
        .declaration(app.revision(), &function)
        .unwrap()
        .parts
        .iter()
        .map(|p| p.text.as_str())
        .collect();
    assert!(
        shown.starts_with("void (*sceTinyPrototypeInfo(") && shown.ends_with("))(int32_t);"),
        "{shown}"
    );
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    assert!(!saved.written.is_empty());
}

/// atl-107.71, the case of a thread's start routine: a submission gives an export's parameter a
/// function pointer, and its C, its declaration, Save and a second opening have the type and the name.
/// A space around the name's place changes nothing. The controls: `void *` is told as itself, and a
/// spelling the names check refuses is refused here with the same reason.
#[test]
fn a_function_pointer_parameter_of_an_export_reaches_the_c_save_and_reopening_with_controls() {
    let function = f("sceTinyPrototypeOffset");
    let build = |app: &App, ty: &str| {
        let source = source(app, &function);
        let mut edits = reasons(app, &function, true);
        edits.push(Edit::Arity {
            function: function.clone(),
            arity: 2,
            source: source.clone(),
            also: vec![],
        });
        edits.push(Edit::Returns {
            function: function.clone(),
            ty: "int64_t".into(),
            source: source.clone(),
            also: vec![],
        });
        for (index, name, ty) in [(0, "start", ty), (1, "count", "int64_t")] {
            for (part, text) in [(Part::Type, ty), (Part::Name, name)] {
                edits.push(Edit::Param {
                    function: function.clone(),
                    index,
                    part,
                    text: text.into(),
                    source: source.clone(),
                    also: vec![],
                });
            }
        }
        of_the_resulting_c(app, &function, edits)
    };
    for (ty, in_c, declared) in [
        ("void *", "void *start", "(void * start, "),
        (
            "void *(*)(void *)",
            "code *start",
            "(void *(*start)(void *), ",
        ),
        (
            "void *( * )(void *)",
            "code *start",
            "(void *( *start)(void *), ",
        ),
        (
            "void *(* const )(void *)",
            "code *start",
            "(void *(* const start)(void *), ",
        ),
    ] {
        let dir = project_with_types(false, false, false, true);
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        run(
            &mut app,
            Edit::FunctionName {
                function: function.clone(),
                name: "sceTinyPrototypeOffset".into(),
            },
        );
        for (bad, said) in [
            ("void *(*\t)(void *)", "write a space"),
            ("void *(*)(uint8_t[08])", "spell it `8`"),
            ("void *(*)(void", "`)` is missing"),
        ] {
            let batch = build(&app, bad);
            let refused = format!("{:?}", submit(&mut app, &function, batch).unwrap_err());
            assert!(refused.contains(said), "{refused}");
        }
        let batch = build(&app, ty);
        submit(&mut app, &function, batch).unwrap_or_else(|e| panic!("{ty}: {e:?}"));
        let shown = |app: &App| {
            let c = text(app, &function);
            assert!(c.contains(in_c), "{ty}: {c}");
            assert!(!c.contains("not applied"), "{ty}: {c}");
            let line: String = app
                .declaration(app.revision(), &function)
                .unwrap()
                .parts
                .iter()
                .map(|p| p.text.as_str())
                .collect();
            assert!(line.contains(declared), "{ty}: {line}");
        };
        shown(&app);
        let saved = app.save_submission(app.revision()).unwrap();
        assert!(saved.save.refused.is_empty(), "{ty}: {saved:?}");
        assert!(!saved.written.is_empty(), "{ty}");
        shown(&tiny::open(&dir, &support::settings()).unwrap());
    }
}

/// atl-107.89: one batch names the structure an argument points to, opaque, and types the
/// parameter as a pointer to it: a dry run and a submission take it, the C declares the pointer by
/// its name, and Save writes it. Another function of the library, which has no layout of it, takes
/// the name too, and a pointer to such a pointer. Its fields, given later, reach the C of the first
/// function with no other edit of it. The controls: the type by value and a name nothing declares
/// are refused, and while the structure is opaque no access through the pointer is shown as a
/// field's.
#[test]
fn an_opaque_structure_types_parameters_across_the_library_with_layout_controls() {
    const DEVICE: &str = "SceSyntheticDevice";
    let dir = project_with_types(false, false, false, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let first = f("sceTinyPassesField");
    let other = f("sceTinyPrototypeOffset");
    let layout = format!("{}:{}:arg0", tiny::TINY, first.function);
    let param = |app: &App, function: &FunctionId, part, text: &str| Edit::Param {
        function: function.clone(),
        index: 0,
        part,
        text: text.into(),
        source: source(app, function),
        also: vec![],
    };
    // names/ takes the function with one parameter, a pointer to nothing known.
    let entered = |app: &mut App, function: &FunctionId, name: &str, returns: &str| {
        let evidence = source(app, function);
        for edit in [
            Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
            Edit::Arity {
                function: function.clone(),
                arity: 1,
                source: evidence.clone(),
                also: vec![],
            },
            Edit::Returns {
                function: function.clone(),
                ty: returns.into(),
                source: evidence.clone(),
                also: vec![],
            },
            param(app, function, Part::Name, "device"),
            param(app, function, Part::Type, "void *"),
        ] {
            run(app, edit);
        }
    };
    entered(&mut app, &first, "sceTinyPassesField", "int32_t");
    // The function's batch: what is open, `more` and the parameter's type.
    let batch = |app: &App, function: &FunctionId, ty: &str, more: Vec<Edit>| {
        let mut edits = reasons(app, function, true);
        edits.extend(more);
        edits.push(param(app, function, Part::Type, ty));
        edits
    };
    let opaque = |on| Edit::Opaque {
        layout: layout.clone(),
        opaque: on,
    };
    let structure = vec![
        Edit::Structure {
            layout: layout.clone(),
            name: DEVICE.into(),
            source: source(&app, &first),
        },
        opaque(true),
    ];
    let refused = |app: &mut App, function: &FunctionId, ty: &str, more: Vec<Edit>| {
        let edits = batch(app, function, ty, more);
        let found = issues(submit(app, function, edits));
        let item = |i: &SubmitIssue| matches!(&i.item, SubmitItem::Choice { key } if key.ends_with(":params[0]:type"));
        assert!(
            found
                .iter()
                .any(|i| item(i) && i.why.contains(ty) && i.why.contains("no effect on the C")),
            "{ty}: {found:?}"
        );
    };
    let pointer = format!("{DEVICE} *");
    // Without the structure the name is unknown; with it, by value and another name are refused.
    refused(&mut app, &first, &pointer, vec![]);
    refused(&mut app, &first, DEVICE, structure.clone());
    let unknown = "SceSyntheticDevise *";
    refused(&mut app, &first, unknown, structure.clone());

    let declared = format!("int32_t sceTinyPassesField({DEVICE} *device)");
    let edits = batch(&app, &first, &pointer, structure);
    let edits = of_the_resulting_c(&app, &first, edits);
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: app.revision(),
            function: first.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: edits.clone(),
            },
        })
        .unwrap();
    assert!(preview.refusal.is_none(), "{:?}", preview.refusal);
    assert!(preview.c.contains(&declared), "{}", preview.c);
    submit(&mut app, &first, edits).unwrap();
    assert!(app.layout(app.revision(), &layout).unwrap().opaque);
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    app = tiny::open(&dir, &support::settings()).unwrap();
    let c = text(&app, &first);
    assert!(c.contains(&declared), "{c}");
    assert!(!c.contains("->") && !c.contains("not applied"), "{c}");

    entered(&mut app, &other, "sceTinyPrototypeOffset", "int64_t");
    for stars in ["*", "**"] {
        let edits = batch(&app, &other, &format!("{DEVICE} {stars}"), vec![]);
        let edits = of_the_resulting_c(&app, &other, edits);
        submit(&mut app, &other, edits).unwrap();
        let c = text(&app, &other);
        let declared = format!("sceTinyPrototypeOffset({DEVICE} {stars}device)");
        assert!(c.contains(&declared), "{c}");
        assert!(!c.contains("->") && !c.contains("not applied"), "{c}");
    }
    refused(&mut app, &other, DEVICE, vec![]);

    // The image's own layout of the name, in annotations/, is what its C shows, and taken back,
    // the type is incomplete again.
    let own = Edit::ImageStructure {
        function: first.clone(),
        name: DEVICE.into(),
        size: 8,
        source: source(&app, &first),
    };
    run(&mut app, own);
    let c = text(&app, &first);
    assert!(c.contains(&declared) && c.contains("device->"), "{c}");
    run(&mut app, Edit::Undo);
    let c = text(&app, &first);
    assert!(c.contains(&declared) && !c.contains("device->"), "{c}");

    // Laid out, by an edit of the structure alone.
    run(&mut app, opaque(false));
    let named = Edit::Field {
        layout: layout.clone(),
        index: 0,
        part: Part::Name,
        text: "state".into(),
        source: source(&app, &first),
    };
    run(&mut app, named);
    let c = text(&app, &first);
    assert!(c.contains(&declared) && c.contains("device->"), "{c}");
}
