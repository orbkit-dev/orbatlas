//! Reading completeness over atlas_app::tiny. Every rule is exercised both with and without
//! the choice it requires; all inputs are synthetic.
mod support;
use atlas_api::{
    Atlas, Command, CustomizeLocal, Edit, FunctionId, InternalPrototype, Listing, LocalId, Part,
    Reading, ReadingNeed as Need, Source, Subject,
};
use atlas_app::{api::App, tiny};

fn project() -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let modules = tiny::Modules {
        copy: None,
        shells: Vec::new(),
        ps5: None,
        tiny: support::sce_module::build_exporting(&out, &flags, &also).unwrap(),
        caller: support::sce_module::build_caller(&out).unwrap(),
        unmeasured: support::sce_module::build_exporting_as(
            &apart,
            &[],
            &[],
            tiny::TINY_UNMEASURED,
        )
        .unwrap(),
        outer: support::sce_module::build_caller_as(
            &apart,
            tiny::TINY_OUTER,
            tiny::TINY_UNMEASURED,
        )
        .unwrap(),
    };
    tiny::build(&dir, &modules, &support::settings()).unwrap();
    dir
}
fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
}
fn reading(app: &App, f: &FunctionId) -> Reading {
    app.reading(app.revision(), f).unwrap()
}
fn run(app: &mut App, edit: Edit) {
    app.command(Command {
        against: app.revision(),
        edit,
    })
    .unwrap();
}
fn source(listing: &Listing, model: bool) -> Source {
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    let image = listing.image.clone().unwrap();
    let at = format!("{:#x}", line.address.unwrap());
    if model {
        Source::ModelReading {
            model: "synthetic/model".into(),
            image,
            at,
            insn: atlas_app::reading::instruction_text(
                line.address,
                line.note_at,
                line.line.tokens.iter().map(|t| t.text.as_str()),
            ),
        }
    } else {
        Source::Reading {
            corpus: None,
            image,
            at,
        }
    }
}
fn has(r: &Reading, key: &str, need: Need) -> bool {
    r.items
        .iter()
        .find(|i| i.key == key)
        .unwrap()
        .needs
        .contains(&need)
}

#[test]
fn libc_parameters_use_the_displayed_declaration_and_names_choices_win() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_LIBC_PARAMS);
    let c = app.function_c(app.revision(), &function).unwrap();
    assert_eq!(
        c.said.as_ref().map(|s| s.kind.as_str()),
        Some("libc"),
        "{:?}",
        c.said
    );
    let parameters: Vec<_> = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.kind == atlas_api::TokenKind::Parameter)
        .collect();
    assert!(parameters.iter().any(|t| t.text == "scp"), "{c:?}");
    let before = reading(&app, &function);
    assert!(before.complete(), "{before:?}");
    let item = before
        .items
        .iter()
        .find(|i| i.label.starts_with("scp (libc's `"))
        .expect("the parameter names its declaration as source");
    assert!(item.settled(), "{item:?}");
    assert!(item.label.contains("int sigreturn(void *scp)"), "{item:?}");
    assert!(item.label.contains("sigreturn.2:"), "{item:?}");
    // A names/ parameter replaces libc's spelling, and keeps its ordinary reading label.
    let listing = app.listing(app.revision(), &function).unwrap();
    run(
        &mut app,
        Edit::Batch {
            edits: vec![
                Edit::FunctionName {
                    function: function.clone(),
                    name: tiny::TINY_LIBC_PARAMS.into(),
                },
                Edit::Returns {
                    function: function.clone(),
                    ty: "int".into(),
                    source: source(&listing, false),
                    also: vec![],
                },
                Edit::Param {
                    function: function.clone(),
                    index: 0,
                    part: Part::Type,
                    text: "void *".into(),
                    source: source(&listing, false),
                    also: vec![],
                },
                Edit::Param {
                    function: function.clone(),
                    index: 0,
                    part: Part::Name,
                    text: "saved_context".into(),
                    source: source(&listing, false),
                    also: vec![],
                },
            ],
        },
    );
    let chosen_c = app.function_c(app.revision(), &function).unwrap();
    assert!(
        chosen_c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.kind == atlas_api::TokenKind::Parameter && t.text == "saved_context"),
        "{chosen_c:?}"
    );
    let named = reading(&app, &function);
    assert!(
        named
            .items
            .iter()
            .any(|i| i.label == "saved_context" && i.settled()),
        "{named:?}"
    );
    assert!(
        !named
            .items
            .iter()
            .any(|i| i.label.starts_with("scp (libc's")),
        "{named:?}"
    );
    run(&mut app, Edit::Undo);
    assert_eq!(reading(&app, &function), before);

    // Control: remove only the synthetic libc page, keeping the same export and image.
    let ordinary = f(tiny::TINY_MERGED);
    let ordinary_before = reading(&app, &ordinary);
    let internal = reading(&app, &f(tiny::TINY_ERRNO))
        .items
        .into_iter()
        .find(|i| i.key.starts_with("function:"))
        .unwrap();
    let internal_id = FunctionId::base(
        tiny::TINY,
        format!("fn_{}", internal.key.trim_start_matches("function:0x")),
    );
    let internal_before = reading(&app, &internal_id);
    std::fs::remove_file(dir.join("freebsd/lib/libc/sys/sigreturn.2")).unwrap();
    let without = tiny::open(&dir, &support::settings()).unwrap();
    let without_c = without.function_c(without.revision(), &function).unwrap();
    assert_ne!(
        without_c.said.as_ref().map(|s| s.kind.as_str()),
        Some("libc")
    );
    let open = reading(&without, &function);
    assert!(
        open.items.iter().any(|i| i.needs.contains(&Need::Name)),
        "{open:?}"
    );
    assert!(
        !open.items.iter().any(|i| i.label.contains("libc's")),
        "{open:?}"
    );
    assert_eq!(reading(&without, &ordinary), ordinary_before);
    assert_eq!(reading(&without, &internal_id), internal_before);
}

#[test]
fn locals_and_parameters_need_chosen_names_and_defaults_do_not_settle_them() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_MERGED);
    let c = app.function_c(app.revision(), &function).unwrap();
    let storage = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => Some(storage.clone()),
            _ => None,
        })
        .expect("tiny has a local");
    let local = LocalId {
        function: function.clone(),
        storage,
    };
    let form = app.customize_form(app.revision(), &local).unwrap();
    let listing = app.listing(app.revision(), &function).unwrap();
    let missing = FunctionId::base(function.library.clone(), "fn_ffffffff");
    assert!(
        app.reading(app.revision(), &missing).is_err(),
        "missing C is never a complete reading"
    );
    let edit = |name: &str, model| {
        Edit::Local(CustomizeLocal {
            local: local.clone(),
            name: name.into(),
            ty: form.ty.clone(),
            array: form.array,
            source: source(&listing, model),
        })
    };
    for (name, model, settled) in [
        ("named_value", false, true),
        ("uVar3", false, false),
        ("named_value", true, true),
    ] {
        run(&mut app, edit(name, model));
        let now = reading(&app, &function);
        assert_eq!(
            now.items
                .iter()
                .find(|i| i.label == name)
                .unwrap()
                .settled(),
            settled,
            "{now:?}"
        );
    }
    // Parameters use the same local gate, including decompiler param_N spellings.
    let function = f(tiny::TINY_PAGE);
    let listing = app.listing(app.revision(), &function).unwrap();
    run(
        &mut app,
        Edit::Param {
            function: function.clone(),
            index: 0,
            part: Part::Name,
            text: "param_2".into(),
            source: source(&listing, false),
            also: vec![],
        },
    );
    assert!(reading(&app, &function)
        .items
        .iter()
        .any(|i| i.label == "param_2" && !i.settled()));
    run(
        &mut app,
        Edit::Param {
            function: function.clone(),
            index: 0,
            part: Part::Name,
            text: "path".into(),
            source: source(&listing, true),
            also: vec![],
        },
    );
    let now = reading(&app, &function);
    assert!(
        now.items.iter().any(|i| i.label == "path" && i.settled()),
        "{now:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn called_and_passed_internal_functions_and_their_own_reading_need_all_three_choices() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    for function in [f(tiny::TINY_PASSES), f(tiny::TINY_ERRNO)] {
        let before = reading(&app, &function);
        let item = before
            .items
            .iter()
            .find(|i| i.key.starts_with("function:"))
            .expect("internal used by tiny");
        assert_eq!(
            item.needs,
            vec![Need::Name, Need::Prototype, Need::Description]
        );
        let address = u64::from_str_radix(item.key.trim_start_matches("function:0x"), 16).unwrap();
        let own = FunctionId::base(function.library.clone(), format!("fn_{address:x}"));
        // A passed function address is not a direct call: cite the internal function itself.
        let listing = app.listing(app.revision(), &own).unwrap();
        let label = |name: &str, prototype, description, model| Edit::Label {
            function: function.clone(),
            address,
            name: name.into(),
            prototype,
            description,
            source: source(&listing, model),
        };
        let proto = || {
            Some(InternalPrototype {
                returns: "void".into(),
                params: vec![],
            })
        };
        // Each missing part stays open independently; a model takes the same path.
        run(
            &mut app,
            label(
                "tiny_reader",
                proto(),
                Some("Initializes the synthetic state.".into()),
                true,
            ),
        );
        assert!(!has(&reading(&app, &function), &item.key, Need::Name));
        assert!(!has(&reading(&app, &function), &item.key, Need::Prototype));
        assert!(!has(
            &reading(&app, &function),
            &item.key,
            Need::Description
        ));
        assert!(reading(&app, &own)
            .items
            .iter()
            .find(|i| i.key == item.key)
            .unwrap()
            .settled());
        run(
            &mut app,
            label(
                "tiny_reader",
                Some(InternalPrototype {
                    returns: String::new(),
                    params: vec![],
                }),
                None,
                false,
            ),
        );
        assert!(has(&reading(&app, &function), &item.key, Need::Prototype));
        run(
            &mut app,
            label("tiny_reader", proto(), Some(String::new()), false),
        );
        assert!(has(&reading(&app, &own), &item.key, Need::Description));
        run(
            &mut app,
            label(
                "",
                None,
                Some("Initializes the synthetic state.".into()),
                false,
            ),
        );
        assert!(has(&reading(&app, &own), &item.key, Need::Name));
        run(&mut app, Edit::Undo);
        run(&mut app, Edit::Undo);
        run(&mut app, Edit::Undo);
        run(&mut app, Edit::Undo);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn globals_need_a_name_and_type_and_reasons_remain_open_saved_reviewed_and_undoable() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_DEVICE);
    let before = reading(&app, &function);
    let listing = app.listing(app.revision(), &function).unwrap();
    let item = before
        .items
        .iter()
        .find(|i| i.key.starts_with("global:"))
        .expect("tiny touches globals");
    let address = u64::from_str_radix(item.key.trim_start_matches("global:0x"), 16).unwrap();
    assert!(has(&before, &item.key, Need::Name));
    assert!(has(&before, &item.key, Need::Type));
    let c = app.function_c(app.revision(), &function).unwrap();
    let (line, token) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.subject == Some(Subject::Global { address }))
                .map(|j| (i, j))
        })
        .unwrap();
    let proposal = app
        .global_proposal(
            app.revision(),
            &atlas_api::TokenAt {
                function: function.clone(),
                line,
                token,
            },
        )
        .unwrap();
    let size = proposal
        .here
        .iter()
        .filter(|a| a.address == proposal.address)
        .filter_map(|a| a.width)
        .max()
        .unwrap_or(8);
    let edit = |ty| Edit::GlobalVariable {
        function: function.clone(),
        at: proposal.address,
        size,
        name: "synthetic_state".into(),
        ty,
        source: source(&listing, true),
        structure: None,
    };
    run(
        &mut app,
        edit(Some(if size == 8 { "uint64_t" } else { "uint32_t" }.into())),
    );
    let now = reading(&app, &function);
    assert!(now
        .items
        .iter()
        .find(|i| i.key == item.key)
        .unwrap()
        .settled());
    run(&mut app, edit(None));
    assert!(has(&reading(&app, &function), &item.key, Need::Type));
    run(&mut app, Edit::Undo);
    run(&mut app, Edit::Undo);
    let stale = app.revision();
    let open = reading(&app, &function);
    assert!(!open.complete());
    assert!(!open.may_submit());
    let edits = open
        .items
        .iter()
        .filter(|i| !i.settled())
        .map(|i| Edit::ReadingOpen {
            function: function.clone(),
            item: i.key.clone(),
            reason: Some("Needs a caller that shows the meaning".into()),
            source: source(&listing, true),
        })
        .collect();
    run(&mut app, Edit::Batch { edits });
    let reasoned = reading(&app, &function);
    assert_eq!(reasoned.open(), open.open());
    assert!(!reasoned.complete());
    assert!(reasoned.may_submit());
    assert!(
        app.reading(stale, &function).is_err(),
        "stale query refused"
    );
    let blank = Edit::ReadingOpen {
        function: function.clone(),
        item: item.key.clone(),
        reason: Some("  ".into()),
        source: source(&listing, false),
    };
    assert!(app
        .command(Command {
            against: app.revision(),
            edit: blank
        })
        .is_err());
    run(&mut app, Edit::Undo);
    assert!(
        !reading(&app, &function).may_submit(),
        "control: reasons taken away"
    );
    run(&mut app, Edit::Redo);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let reopened = tiny::open(&dir, &support::settings()).unwrap();
    assert_eq!(reading(&reopened, &function), reasoned);
    let yaml = std::fs::read_to_string(
        dir.join(tiny::REPO)
            .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY)),
    )
    .unwrap();
    assert!(yaml.contains("synthetic/model") && yaml.contains("model-reading"));
    let mut unsourced = atlas_choices::annotations::read(&yaml).unwrap();
    unsourced.get_mut("reading_open").unwrap()[0]["sources"] = serde_json::json!([]);
    std::fs::write(
        dir.join(tiny::REPO)
            .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY)),
        atlas_choices::annotations::write(&unsourced, ""),
    )
    .unwrap();
    let unsourced = tiny::open(&dir, &support::settings()).unwrap();
    assert!(
        !reading(&unsourced, &function).may_submit(),
        "control: an unsourced reason grants no submission"
    );

    // The review parser must expose the reason and preserve its function ownership.
    // Its focused synthetic diff control lives in the review module tests.
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_stack_range_named_by_the_display_is_a_separate_settled_item() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let wrapper = f(tiny::TINY_SPLIT_SLOT);
    let wrapper = app.function_c(app.revision(), &wrapper).unwrap();
    let function = wrapper
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .filter_map(|c| c.target.clone())
        .find(|f| f.function.starts_with("fn_"))
        .expect("the wrapper calls the stack-slot function");
    let c = app.function_c(app.revision(), &function).unwrap();
    let panel = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => app
                .split_panel(
                    app.revision(),
                    &LocalId {
                        function: function.clone(),
                        storage: storage.clone(),
                    },
                )
                .ok(),
            _ => None,
        })
        .find(|p| p.ranges.iter().any(|r| !r.tokens.is_empty()))
        .expect("tiny has a stack range");
    let range = panel.ranges.iter().find(|r| !r.tokens.is_empty()).unwrap();
    let listing = app.listing(app.revision(), &function).unwrap();
    let name = "display_chosen_value";
    run(
        &mut app,
        Edit::SplitLocal {
            function: function.clone(),
            parts: vec![atlas_api::SplitPart {
                storage: panel.local.storage.clone(),
                range: Some((range.from, range.to)),
                name: name.into(),
                ty: None,
            }],
            source: source(&listing, true),
        },
    );
    let after = reading(&app, &function);
    assert!(
        after
            .items
            .iter()
            .any(|i| i.label == name && i.settled() && i.key.contains(":from:")),
        "{after:?}"
    );
    run(&mut app, Edit::Undo);
    assert!(
        !reading(&app, &function)
            .items
            .iter()
            .any(|i| i.label == name && i.settled()),
        "control: the name is taken away"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn exported_objects_settle_globals_only_with_both_a_chosen_name_and_type() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_OBJECT_READER);
    let before = reading(&app, &function);
    let listing = app.listing(app.revision(), &function).unwrap();
    let c = app.function_c(app.revision(), &function).unwrap();
    let address = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| {
            if t.text == atlas_shared::nid(tiny::TINY_OBJECT) {
                match t.subject {
                    Some(Subject::Global { address }) => Some(address),
                    _ => None,
                }
            } else {
                None
            }
        })
        .expect("tiny's exported object is a global");
    let key = format!("global:{address:#x}");
    assert!(has(&before, &key, Need::Name));
    assert!(has(&before, &key, Need::Type));
    let edit = |name: &str, ty: Option<&str>| Edit::Object {
        function: function.clone(),
        nid: atlas_shared::nid(tiny::TINY_OBJECT),
        structure: None,
        library: None,
        name: name.into(),
        ty: ty.map(str::to_string),
        source: source(&listing, true),
    };
    run(&mut app, edit("atlas_object", Some("uint32_t")));
    let now = reading(&app, &function);
    assert!(
        now.items.iter().find(|i| i.key == key).unwrap().settled(),
        "{now:?}"
    );
    // Each removed choice independently reopens its need.
    run(&mut app, edit("atlas_object", None));
    assert!(has(&reading(&app, &function), &key, Need::Type));
    assert!(!has(&reading(&app, &function), &key, Need::Name));
    run(&mut app, Edit::Undo);
    run(&mut app, edit("", Some("uint32_t")));
    assert!(has(&reading(&app, &function), &key, Need::Name));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn null_is_a_constant_but_storage_less_unnamed_variables_still_need_names() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyTakesBuffer");
    let c = app.function_c(app.revision(), &function).unwrap();
    assert!(
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.text == "NULL"),
        "tiny exercises the null constant"
    );
    let now = reading(&app, &function);
    assert!(
        !now.items.iter().any(|i| i.key == "variable:NULL"),
        "{now:?}"
    );
    assert!(
        now.complete(),
        "the buffer parameter is already named: {now:?}"
    );
    // Control: a real variable with no storage must not disappear along with the constant.
    let now = reading(&app, &f(tiny::TINY_PASSES));
    assert!(
        now.items
            .iter()
            .any(|i| i.key.starts_with("variable:") && i.needs == [Need::Name]),
        "{now:?}"
    );
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    let c = app.function_c(app.revision(), &function).unwrap();
    let temporary = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.subject == Some(Subject::Temporary))
        .expect("tiny has a storage-less temporary");
    let now = reading(&app, &function);
    assert!(
        now.items
            .iter()
            .any(|i| i.label == temporary.text && !i.settled()),
        "a temporary still needs a chosen name: {now:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn queue_selectors_skip_justified_open_readings_with_removed_reason_controls() {
    use atlas_api::NextFunctionSelection;
    let dir = project();
    for selection in [
        NextFunctionSelection::Libraries(vec![tiny::TINY.into()]),
        NextFunctionSelection::Set(tiny::SET.into()),
        NextFunctionSelection::Functions(vec![f(tiny::TINY_FUNCTION)]),
    ] {
        let mut app = tiny::open(&dir, &support::settings()).unwrap();
        let query = |app: &App| {
            app.next_function_selected(app.revision(), &selection, &[])
                .unwrap()
        };
        let first = query(&app);
        assert!(!first.functions.is_empty(), "{selection:?}");
        let mut edits = Vec::new();
        for item in &first.functions {
            let function = &item.id.function;
            let read = reading(&app, function);
            assert!(!read.may_submit(), "unjustified work stays queued");
            let listing = app.listing(app.revision(), function).unwrap();
            edits.extend(
                read.items
                    .iter()
                    .filter(|i| !i.settled())
                    .map(|i| Edit::ReadingOpen {
                        function: function.clone(),
                        item: i.key.clone(),
                        reason: Some("Needs a synthetic caller observation".into()),
                        source: source(&listing, true),
                    }),
            );
        }
        assert_eq!(query(&app), first, "no attempted cursor is needed");
        run(&mut app, Edit::Batch { edits });
        for item in &first.functions {
            let read = reading(&app, &item.id.function);
            assert!(!read.complete(), "reasons leave reading needs open");
            assert!(read.may_submit());
        }
        let next = query(&app);
        assert!(next
            .functions
            .iter()
            .all(|f| !first.functions.iter().any(|old| old.id == f.id)));
        run(&mut app, Edit::Undo);
        assert_eq!(
            query(&app),
            first,
            "control: removing reasons restores work"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn next_function_uses_tinys_internal_leaves_and_keeps_identity_after_a_name_choice() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let scope = vec![tiny::TINY.into()];
    let first = app.next_function(app.revision(), &scope).unwrap();
    assert!(!first.functions.is_empty());
    let caller = app
        .next_function(app.revision(), &[tiny::TINY_CALLER.into()])
        .unwrap();
    assert!(caller
        .functions
        .iter()
        .all(|f| f.id.function.library == tiny::TINY_CALLER));
    let set = vec![tiny::TINY_CALLER.into(), tiny::TINY.into()];
    let combined = app.next_function(app.revision(), &set).unwrap();
    assert_eq!(combined.functions, caller.functions);
    assert_eq!(combined.not_answerable, caller.not_answerable);
    assert_eq!(combined.unavailable_images, caller.unavailable_images);
    assert_eq!(
        combined.counts.total,
        first.counts.total + caller.counts.total,
        "the wider selection counts both libraries while preserving its first group"
    );
    assert_eq!(
        app.next_function(
            app.revision(),
            &[tiny::TINY.into(), tiny::TINY_CALLER.into()]
        )
        .unwrap(),
        combined
    );
    let function = &first.functions[0].id.function;
    assert!(
        function.function.starts_with("fn_"),
        "internal work precedes exports: {first:?}"
    );
    let c = app.function_c(app.revision(), function).unwrap();
    assert!(
        c.lines.iter().flat_map(|l| &l.calls).all(|call| call
            .target
            .as_ref()
            .is_none_or(|t| t.library != tiny::TINY || !t.function.starts_with("fn_"))),
        "the first internal function is a leaf"
    );
    let listing = app.listing(app.revision(), function).unwrap();
    let label = Edit::Label {
        function: function.clone(),
        address: c.address,
        name: "synthetic_leaf".into(),
        prototype: None,
        description: None,
        source: source(&listing, true),
    };
    run(&mut app, label);
    assert_eq!(
        app.next_function(app.revision(), &scope).unwrap(),
        first,
        "a chosen label never replaces an address identity"
    );
    // Control: the image's reading gate still has the missing prototype and description.
    let read = reading(&app, function);
    assert!(!read.complete());
    assert!(read
        .items
        .iter()
        .any(|i| i.needs.contains(&Need::Prototype)));
    assert!(app
        .next_function(app.revision(), &["absent".into()])
        .is_err());
    assert!(app.next_function(app.revision(), &[]).is_err());
    let stale = app.revision();
    run(&mut app, Edit::Undo);
    assert!(matches!(
        app.next_function(stale, &scope),
        Err(atlas_api::Refusal::Stale { .. })
    ));
    std::fs::remove_dir_all(dir).unwrap();
}

#[path = "completeness/follow.rs"]
mod follow;
#[path = "completeness/gone.rs"]
mod gone;
#[path = "completeness/stale.rs"]
mod stale;
