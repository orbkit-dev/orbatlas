//! atl-107.56: a module that exports one NID at two addresses, as two of its libraries do. decomp
//! attaches a prototype by name, so the name both functions had kept a saved prototype from the C.
use super::*;

/// The export the person describes, of two parameters.
const DESCRIBED: &str = "sceTinyPassesComputed";
/// The export put under its NID too, and the one that calls it.
const OTHER: &str = "sceTinySdkGatedCallee";
const CALLS_OTHER: &str = "sceTinySdkViaCallee";

/// An export whose NID sorts after [`DESCRIBED`]'s.
const ALIAS: &str = "sceTinySdkUnreached";

fn project_exporting_twice() -> atlas_testkit::temp::TempDir {
    project_over(false, false, false, false, |raw| {
        atlas_testkit::sce::export_under(&raw, OTHER, DESCRIBED).unwrap()
    })
}

fn text(app: &App, function: &FunctionId) -> String {
    let c = app.function_c(app.revision(), function).unwrap();
    let line = |l: &CodeLine| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>();
    c.lines.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn prototype(app: &App, function: &FunctionId, text_type: &str) -> Vec<Edit> {
    let source = source(app, function);
    let mut edits = vec![
        Edit::FunctionName {
            function: function.clone(),
            name: DESCRIBED.into(),
        },
        Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: source.clone(),
            also: vec![],
        },
        Edit::Arity {
            function: function.clone(),
            arity: 2,
            source: source.clone(),
            also: vec![],
        },
    ];
    let params = [("first", "int32_t"), ("text", text_type)];
    for (index, (name, ty)) in params.into_iter().enumerate() {
        for (part, text) in [(Part::Name, name), (Part::Type, ty)] {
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
}

fn label(app: &App, function: &FunctionId, key: &str) -> String {
    let reading = app.reading(app.revision(), function).unwrap();
    let item = reading.items.iter().find(|i| i.key == key);
    item.unwrap_or_else(|| panic!("no {key}: {reading:?}"))
        .label
        .clone()
}

#[test]
fn a_prototype_of_an_export_at_two_addresses_passes_the_gate_and_reaches_the_c() {
    let dir = project_exporting_twice();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(DESCRIBED);
    let declared = "sceTinyPassesComputed(int32_t first,char *text)";
    let before = text(&app, &function);
    assert!(!before.contains(declared), "the control: {before}");
    let mut edits = prototype(&app, &function, "const char *");
    // What stays open once the prototype is chosen, left open with a reason.
    run(
        &mut app,
        Edit::Batch {
            edits: edits.clone(),
        },
    );
    let open = reasons(&app, &function, true);
    run(&mut app, Edit::Undo);
    edits.extend(open);
    submit(&mut app, &function, edits).unwrap();
    let after = text(&app, &function);
    assert!(after.contains(declared), "{after}");
    assert_eq!(label(&app, &function, "variable:text"), "text");
    run(&mut app, Edit::Undo);
    assert_eq!(text(&app, &function), before);
}

/// The first call of [`CALLS_OTHER`] in its C, and its card.
fn call_of_other(dir: &atlas_testkit::temp::TempDir) -> (Call, CallCard) {
    let app = tiny::open(dir, &support::settings()).unwrap();
    let caller = f(CALLS_OTHER);
    let c = app.function_c(app.revision(), &caller).unwrap();
    let (line, found) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| Some((i, l.calls.first()?.clone())))
        .expect("one call");
    let at = CallAt {
        function: caller,
        line,
        call: 0,
    };
    (found, app.call_card(app.revision(), &at).unwrap())
}

/// A function exported both under a NID measured at another address and under one of its own is
/// named, and followed, by its own. The control: without its own, as the test below has it.
#[test]
fn a_function_is_named_and_followed_by_the_nid_measured_there() {
    let dir = project_over(false, false, false, false, |raw| {
        let address = |raw: &[u8], name: &str| {
            let image = atlas_image::image::Image::read(raw.to_vec()).unwrap();
            image.export_address(&atlas_shared::nid(name)).unwrap()
        };
        let at = address(&raw, OTHER);
        let raw = atlas_testkit::sce::export_under(&raw, OTHER, DESCRIBED).unwrap();
        let raw = atlas_testkit::sce::move_symbols(&raw, address(&raw, ALIAS), at).unwrap();
        let image = atlas_image::image::Image::read(raw.clone()).unwrap();
        let both = [DESCRIBED, ALIAS].map(atlas_shared::nid);
        assert_eq!(image.exports()[&at], both, "the other's NID comes first");
        raw
    });
    let (found, card) = call_of_other(&dir);
    assert_eq!(found.name, atlas_shared::nid(ALIAS));
    assert_eq!(found.target, Some(f(ALIAS)));
    assert!(card.followable, "{card:?}");
    assert_eq!(card.callee, Some(f(ALIAS)));
}

/// The other function has a name of its own in the C, and following it does not open the one
/// described. The control: exported under its own NID, it is followed.
#[test]
fn a_call_of_the_other_address_is_not_followed_to_the_function_described() {
    let (found, card) = call_of_other(&project_exporting_twice());
    assert!(
        found
            .name
            .starts_with(&format!("{}_", atlas_shared::nid(DESCRIBED))),
        "{found:?}"
    );
    assert_eq!(found.target, None);
    assert!(!card.followable && card.callee.is_none(), "{card:?}");
    assert!(card.follow.contains("measures the function at"), "{card:?}");
    let (found, card) = call_of_other(&project());
    assert_eq!(found.name, atlas_shared::nid(OTHER));
    assert_eq!(found.target, Some(f(OTHER)));
    assert!(card.followable, "{card:?}");
}

/// The project with a prototype of [`DESCRIBED`] in names/, returning `returns`, its second
/// parameter a `text_type`.
fn saved(returns: &str, text_type: &str) -> (App, atlas_testkit::temp::TempDir) {
    let dir = project();
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let names = std::fs::read_to_string(&path).unwrap();
    let param = |name: &str, ty: &str| {
        format!(
            "  - {{\"name\": \"{name}\", \"type\": \"{ty}\", \"sources\": [{{\"for\": [\"name\", \
             \"type\"], \"kind\": \"reading\", \"image\": \"libSceTiny.sprx\", \"at\": \
             \"0x0\"}}]}}\n"
        )
    };
    let entry = format!(
        "functions:\n- function: \"{DESCRIBED}\"\n  returns: \"{returns}\"\n  params:\n{}{}  \
         sources:\n  - {{\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the \
         synthetic module's own source\"}}\n",
        param("first", "int32_t"),
        param("text", text_type),
    );
    assert_eq!(names.matches("functions:\n").count(), 1);
    std::fs::write(&path, names.replace("functions:\n", &entry)).unwrap();
    (tiny::open(&dir, &support::settings()).unwrap(), dir)
}

/// A prototype in names/ that decomp cannot be told is said beside each parameter the C names
/// itself, and a type it cannot be told beside its parameter. The control: the prototype it takes
/// leaves the bare names.
#[test]
fn the_reading_says_why_a_saved_prototype_is_not_applied() {
    let function = f(DESCRIBED);
    let (app, _dir) = saved("int32_t", "synthetic_missing_t");
    let said = label(&app, &function, "variable:param_1");
    assert!(
        said.starts_with("param_1 (not applied: the prototype `int32_t sceTinyPassesComputed(")
            && said.contains("synthetic_missing_t"),
        "{said}"
    );
    let (app, _dir) = saved("int32_t", "struct synthetic_missing *");
    let said = label(&app, &function, "variable:text");
    assert!(
        said.starts_with("text (not applied: the type of text in the prototype: "),
        "{said}"
    );
    assert_eq!(label(&app, &function, "variable:first"), "first");
    let (app, _dir) = saved("int32_t", "const char *");
    assert_eq!(label(&app, &function, "variable:text"), "text");
}

/// The C itself says what of a saved prototype is not applied, its return type too, which no
/// variable of the reading stands for. The controls: a prototype applied whole says nothing, and one
/// refused whole is said once, by the comment that says the prototype is a guess.
#[test]
fn the_c_says_which_type_of_a_saved_prototype_is_not_applied() {
    let function = f(DESCRIBED);
    // A comment is wrapped to the C's width.
    let said = |returns: &str, text_type: &str| {
        let (app, _dir) = saved(returns, text_type);
        let c = text(&app, &function);
        c.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let c = said("struct synthetic_missing *", "const char *");
    assert!(c.contains("prototype: ours, from names/"), "{c}");
    assert!(
        c.contains(
            "not applied: the type of the return in the prototype: struct synthetic_missing *"
        ),
        "{c}"
    );
    let c = said("int32_t", "struct synthetic_missing *");
    assert!(
        c.contains("not applied: the type of text in the prototype: struct synthetic_missing *"),
        "{c}"
    );
    let c = said("int32_t", "const char *");
    assert!(!c.contains("not applied"), "{c}");
    let c = said("int32_t", "synthetic_missing_t");
    assert!(!c.contains("not applied"), "{c}");
    assert_eq!(c.matches("declaration is not sent").count(), 1, "{c}");
}

/// Two names of one function share its saved reasons, and only the second one's form has the
/// argument: the reason is not gone while either has it. Control: the count taken back.
#[test]
fn a_step_s_reason_stays_while_one_of_the_function_s_names_has_the_step() {
    let dir = project_over(false, false, false, false, |raw| {
        let image = atlas_image::image::Image::read(raw.clone()).unwrap();
        let at = |name: &str| image.export_address(&atlas_shared::nid(name)).unwrap();
        let raw = atlas_testkit::sce::move_symbols(&raw, at(ALIAS), at(DESCRIBED)).unwrap();
        let image = atlas_image::image::Image::read(raw.clone()).unwrap();
        let both = [DESCRIBED, ALIAS].map(atlas_shared::nid);
        assert_eq!(image.exports()[&at(DESCRIBED)], both);
        raw
    });
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let [first, second] = [DESCRIBED, ALIAS].map(f);
    let source = source(&app, &second);
    let key = "step:param:3";
    let edits = vec![
        Edit::FunctionName {
            function: second.clone(),
            name: ALIAS.into(),
        },
        Edit::Arity {
            function: second.clone(),
            arity: 4,
            source: source.clone(),
            also: vec![],
        },
    ];
    run(&mut app, Edit::Batch { edits });
    let has = |app: &App, function: &FunctionId| {
        let steps = app.steps(app.revision(), function).unwrap().steps;
        steps.iter().any(|s| words::step_key(s) == key)
    };
    assert!(has(&app, &second) && !has(&app, &first));
    let reason = Edit::ReadingOpen {
        function: second.clone(),
        item: key.into(),
        reason: Some("Needs a synthetic caller".into()),
        source: source.clone(),
    };
    run(&mut app, reason);
    let gone = |app: &App, function: &FunctionId| {
        let items = app.reading(app.revision(), function).unwrap().items;
        items.iter().any(|i| i.key == key && i.stale.is_some())
    };
    for function in [&first, &second] {
        assert!(!gone(&app, function), "{function:?}");
    }
    let lower = Edit::Arity {
        function: second.clone(),
        arity: 2,
        source,
        also: vec![],
    };
    run(&mut app, lower);
    for function in [&first, &second] {
        assert!(gone(&app, function), "{function:?}");
    }
}
