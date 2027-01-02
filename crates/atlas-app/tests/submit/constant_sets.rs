//! The constants of a function recorded with it (atl-107.88), over synthetic modules.
//! `sceTinyPrototypePid` returns an `int32_t` and calls one internal function; `sceTinyStateSet`
//! takes one and returns one, and is no callee of it.
use super::*;

#[path = "constant_names.rs"]
mod constant_names;
#[path = "constant_sources.rs"]
mod constant_sources;

const SET: &str = "SceTinyMode";

struct Two {
    dir: atlas_testkit::temp::TempDir,
    app: App,
    /// The function whose submissions are tried.
    first: FunctionId,
    /// Another one, which `first` does not call.
    second: FunctionId,
}

fn two() -> Two {
    two_of(named())
}

/// The library whose two functions name the numbers of the sets here, each by one instruction.
fn named() -> atlas_testkit::temp::TempDir {
    let flags = ["-DTINY_PROTOTYPE_TYPES", "-DTINY_NUMBERS"];
    let also = [
        "sceTinyPrototypePid",
        "sceTinyPrototypeOffset",
        "sceTinyPrototypeInfo",
    ];
    project_built(false, &flags, &also, |raw| raw)
}

/// The library as measured, changed by `edit`.
fn remeasured(dir: &std::path::Path, edit: impl Fn(&mut serde_json::Value)) {
    use atlas_format::layout;
    let path = dir.join(tiny::REPO).join("measured/ps4").join(tiny::TINY);
    let mut doc = layout::read_library(&path).unwrap();
    edit(&mut doc);
    layout::write(
        &path,
        &doc,
        layout::Family::Library,
        &layout::unmeasured,
        None,
    )
    .unwrap();
}

/// [`two`], where callers pass `second`'s parameter `values`, each a register loaded at so many bits.
fn two_passed(values: &[(&str, u64)]) -> Two {
    let dir = named();
    let sites = |bits: u64| {
        serde_json::json!([{"id": "libSceTiny.sprx:fn_0:0x10", "internal": true,
            "image_sha256": "0".repeat(64), "bits": bits, "load": "0x10"}])
    };
    let values: Vec<_> = values
        .iter()
        .map(|(value, bits)| serde_json::json!({"value": value, "sites": sites(*bits)}))
        .collect();
    remeasured(&dir, |doc| {
        doc["functions"][atlas_shared::nid("sceTinyStateSet")]["call_constants"] = serde_json::json!({
            "arguments": [{"position": 0, "values": values}],
            "method": "written by the test", "assumes": "the test", "task": "ABI-160"});
    });
    two_of(dir)
}

fn two_of(dir: atlas_testkit::temp::TempDir) -> Two {
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let [first, second] = ["sceTinyPrototypePid", "sceTinyStateSet"].map(|name| {
        let function = f(name);
        let edit = Edit::FunctionName {
            function: function.clone(),
            name: name.into(),
        };
        run(&mut app, edit);
        function
    });
    // What is declared before any set is there: `int32_t` everywhere.
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    for edit in [
        Edit::Arity {
            function: first.clone(),
            arity: 0,
            source: ours.clone(),
            also: vec![],
        },
        returns(&first, "int32_t", &ours),
        Edit::Arity {
            function: second.clone(),
            arity: 1,
            source: theirs.clone(),
            also: vec![],
        },
        returns(&second, "int32_t", &theirs),
        param(&second, 0, "int32_t", &theirs),
    ] {
        run(&mut app, edit);
    }
    Two {
        dir,
        app,
        first,
        second,
    }
}

fn row(value: i64, name: &str, source: &Source) -> ValueRow {
    ValueRow {
        value: value.to_string(),
        name: name.into(),
        source: Some(source.clone()),
        name_source: None,
        note: None,
    }
}

fn returns_of(function: &FunctionId) -> Option<OwnFor> {
    Some(OwnFor::Returns {
        function: function.clone(),
    })
}

/// A set of two values that `function` returns.
fn own(function: &FunctionId, source: &Source) -> Edit {
    Edit::ConstantOwn {
        library: tiny::TINY.into(),
        set: SET.into(),
        kind: SetKind::Enum,
        base: "int32_t".into(),
        note: None,
        rows: vec![
            row(0, "SCE_TINY_MODE_NONE", source),
            row(37, "SCE_TINY_MODE_ONE", source),
        ],
        of: returns_of(function),
        bind: None,
        source: Some(source.clone()),
    }
}

fn returns(function: &FunctionId, ty: &str, source: &Source) -> Edit {
    Edit::Returns {
        function: function.clone(),
        ty: ty.into(),
        source: source.clone(),
        also: vec![],
    }
}

fn param(function: &FunctionId, index: usize, ty: &str, source: &Source) -> Edit {
    Edit::Param {
        function: function.clone(),
        index,
        part: Part::Type,
        text: ty.into(),
        source: source.clone(),
        also: vec![],
    }
}

fn value(value: i64, name: &str, source: &Source) -> Edit {
    Edit::ConstantValue {
        library: tiny::TINY.into(),
        set: SET.into(),
        value,
        name: name.into(),
        source: source.clone(),
        name_source: None,
        note: None,
        was: None,
    }
}

/// The reading of the first instruction of `function` that names `number` as the tests' functions do:
/// a compare of the parameter, or the `mov` of what is returned.
fn naming(app: &App, function: &FunctionId, number: i64, parameter: bool) -> Option<Source> {
    let Source::ModelReading { model, image, .. } = source(app, function) else {
        panic!("a model's reading");
    };
    let number = match number as u32 {
        n @ 0..=9 => n.to_string(),
        n => format!("{n:#x}"),
    };
    let word = if parameter { "cmp" } else { "mov" };
    let listing = app.listing(app.revision(), function).unwrap();
    let mut lines = listing.lines.iter().filter_map(|l| {
        let tokens = l.line.tokens.iter().map(|t| t.text.as_str());
        let insn = atlas_app::reading::instruction_text(l.address, l.note_at, tokens);
        Some((l.address?, insn))
    });
    let named = |insn: &str| insn.starts_with(word) && insn.ends_with(&format!(", {number}"));
    let (at, insn) = lines.find(|(_, insn)| named(insn))?;
    Some(Source::ModelReading {
        model,
        image,
        at: format!("{at:#x}"),
        insn,
    })
}

/// `edits`, where a value that cites the first instruction of `function` cites the one that names it.
fn citing(app: &App, function: &FunctionId, mut edits: Vec<Edit>) -> Vec<Edit> {
    let first = source(app, function);
    let of_parameter = |bind: &Option<BindTarget>| matches!(bind, Some(BindTarget::Param { .. }));
    for edit in &mut edits {
        match edit {
            Edit::ConstantOwn { rows, bind, of, .. } => {
                let parameter = of_parameter(bind) || matches!(of, Some(OwnFor::Param { .. }));
                for row in rows
                    .iter_mut()
                    .filter(|r| r.source.as_ref() == Some(&first))
                {
                    let (minus, digits) = match row.value.strip_prefix('-') {
                        Some(digits) => (-1, digits),
                        None => (1, row.value.as_str()),
                    };
                    let value = match digits.strip_prefix("0x") {
                        Some(hex) => i64::from_str_radix(hex, 16).ok(),
                        None => digits.parse().ok(),
                    };
                    let value = value.map(|v: i64| minus * v);
                    let found = value.and_then(|v| naming(app, function, v, parameter));
                    row.source = found.or(row.source.take());
                }
            }
            Edit::ConstantValue { value, source, .. } if *source == first => {
                *source = naming(app, function, *value, false).unwrap_or(first.clone());
            }
            Edit::ConstantMake {
                values,
                source,
                bind,
                ..
            } if source.as_ref() == Some(&first) => {
                let value = values.first().map(|v| v.value);
                let found = value.and_then(|v| naming(app, function, v, of_parameter(bind)));
                *source = found.or(source.take());
            }
            _ => {}
        }
    }
    edits
}

/// `edits` beside a reason for everything else that is open.
fn whole(app: &App, function: &FunctionId, edits: Vec<Edit>) -> Vec<Edit> {
    let edits = citing(app, function, edits);
    let mut edits = [reasons(app, function, true), edits].concat();
    edits = of_the_resulting_c(app, function, edits);
    // A local that only the resulting C has needs its reason too.
    let preview = app.preview_submit_function(SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch {
            edits: edits.clone(),
        },
    });
    let items = preview.map(|p| p.reading.items).unwrap_or_default();
    let new = items
        .into_iter()
        .filter(|i| !i.settled() && i.key.starts_with("local:"));
    let first = source(app, function);
    edits.extend(new.map(|item| Edit::ReadingOpen {
        function: function.clone(),
        item: item.key,
        reason: Some("Needs a caller that shows the meaning".into()),
        source: first.clone(),
    }));
    edits
}

fn send(app: &mut App, function: &FunctionId, edits: Vec<Edit>) -> SubmitResult {
    let edits = whole(app, function, edits);
    submit(app, function, edits)
}

/// Submit `edits`, which are refused, and hold that nothing is changed by it.
fn refused(app: &mut App, function: &FunctionId, edits: Vec<Edit>) -> Vec<SubmitIssue> {
    let before = app.revision();
    let found = issues(send(app, function, edits));
    assert_eq!(app.revision(), before, "a refusal changes nothing");
    found
}

/// The one issue of `found` that is about a set, or about an edit of one.
fn why(found: &[SubmitIssue], says: &[&str]) {
    assert!(
        found
            .iter()
            .any(|i| says.iter().all(|part| i.why.contains(part))),
        "{says:?} in {found:#?}"
    );
}

fn accepted(app: &mut App, function: &FunctionId, edits: Vec<Edit>) {
    send(app, function, edits).unwrap_or_else(|r| panic!("{r:#?}"));
}

/// The synthetic internal function `function` calls.
fn callee(app: &App, function: &FunctionId) -> FunctionId {
    let c = app.function_c(app.revision(), function).unwrap();
    c.lines
        .iter()
        .flat_map(|l| &l.calls)
        .filter_map(|c| c.target.clone())
        .find(|f| f.function.starts_with("fn_"))
        .expect("an internal callee")
}

fn c_text(app: &App, function: &FunctionId) -> String {
    let c = app.function_c(app.revision(), function).unwrap();
    c.lines
        .iter()
        .flat_map(|l| l.tokens.iter().map(|t| t.text.as_str()).chain(["\n"]))
        .collect()
}

fn names_file(dir: &std::path::Path) -> std::path::PathBuf {
    dir.join(tiny::REPO).join("names/libSceTiny.yaml")
}

/// `check` of the saved names file, with the store: what it says but for the fixture's own set.
fn check(dir: &std::path::Path) -> (i32, String) {
    let check = atlas_app::commands::check::Check {
        positional: vec![
            names_file(dir).display().to_string(),
            dir.join(tiny::REPO)
                .join(format!("measured/ps4/{}", tiny::TINY))
                .display()
                .to_string(),
        ],
        store: Some(dir.join("store")),
        ..Default::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut io = atlas_app::commands::Io {
        out: &mut out,
        err: &mut err,
    };
    let code = atlas_app::commands::check::check(&check, &support::settings(), &mut io);
    let said = String::from_utf8([out, err].concat()).unwrap();
    // The fixture has a set of its own, whose one value is a person's reading.
    let lines = said.lines().filter(|l| !l.contains("clockid: "));
    (code, lines.map(|l| format!("{l}\n")).collect())
}

/// Whether the library's header, as generated now, compiles for the console in C and in C++ with
/// `after` behind its include.
fn compiles(app: &App, after: &str) -> [bool; 2] {
    let header = app.header(app.revision(), tiny::TINY).unwrap();
    assert_eq!(header.refused, None);
    let scratch = atlas_testkit::temp::TempDir::new().unwrap();
    let orbis = scratch.join("orbis");
    std::fs::create_dir_all(&orbis).unwrap();
    std::fs::write(orbis.join("libSceTiny.h"), &header.files[0].text).unwrap();
    std::fs::write(orbis.join("types.h"), atlas_generate::generate::TYPES_H).unwrap();
    let settings = support::settings();
    let tree = settings.trees.iter().find(|t| t.name == "11").unwrap();
    let sysroot = scratch.join("sysroot");
    atlas_external::freebsd_layout::sysroot(&tree.dir, &sysroot.join("usr/include")).unwrap();
    [
        ("clang", "only.c", "-std=c11"),
        ("clang++", "only.cc", "-std=c++17"),
    ]
    .map(|(compiler, name, standard)| {
        let file = scratch.join(name);
        std::fs::write(&file, format!("#include <orbis/libSceTiny.h>\n{after}\n")).unwrap();
        std::process::Command::new(settings.bin.join(compiler))
            .args([
                "--target=x86_64-unknown-freebsd11",
                standard,
                "-nostdlibinc",
            ])
            .args(["-Wall", "-Wextra", "-Werror", "-fsyntax-only", "--sysroot"])
            .arg(&sysroot)
            .arg("-isystem")
            .arg(sysroot.join("usr/include"))
            .arg("-isystem")
            .arg(tree.dir.join("include"))
            .arg("-I")
            .arg(&*scratch)
            .arg(&file)
            .output()
            .unwrap()
            .status
            .success()
    })
}

/// A set comes with the function that returns it, a second function takes it by its name, and
/// what is saved passes check and compiles. The control: the second function's submission before
/// the set is there.
#[test]
fn a_set_is_recorded_with_its_function_and_another_one_uses_it_by_name() {
    let Two {
        dir,
        mut app,
        first,
        second,
    } = two();
    let theirs = source(&app, &second);
    let uses = vec![param(&second, 0, SET, &theirs)];
    why(
        &refused(&mut app, &second, uses.clone()),
        &["do not declare SceTinyMode"],
    );

    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    assert!(
        c_text(&app, &first).contains("SceTinyMode sceTinyPrototypePid"),
        "{}",
        c_text(&app, &first)
    );
    accepted(&mut app, &second, uses);
    let c = c_text(&app, &second);
    assert!(c.contains("int32_t sceTinyStateSet(SceTinyMode"), "{c}");

    run(&mut app, Edit::Save { confirmed: vec![] });
    let (code, said) = check(&dir);
    assert_eq!(code, 0, "{said}");
    let now = "SceTinyMode now(void);\nSceTinyMode now(void) { return SCE_TINY_MODE_ONE; }";
    assert_eq!(compiles(&app, now), [true, true]);
    assert_eq!(
        compiles(&app, "SceTinyModes now(void);"),
        [false, false],
        "the control: a type that is not there"
    );
    let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    let used: Vec<_> = set.used_by.iter().map(|u| u.label.as_str()).collect();
    assert_eq!(
        used,
        [
            "what sceTinyPrototypePid returns",
            "sceTinyStateSet · arg 0"
        ]
    );
}

/// A binding names the submitted function in place of its type, for a parameter as for the return.
/// The control: the same set that a later edit of the batch leaves without a use.
#[test]
fn a_set_is_bound_to_a_parameter_of_the_submitted_function_and_one_left_unused_is_refused() {
    let Two {
        dir: _dir,
        mut app,
        second,
        ..
    } = two();
    let source = source(&app, &second);
    let plain = |ty: &str| param(&second, 0, ty, &source);
    let bound = |of: Option<OwnFor>, bind: Option<BindTarget>| {
        let mut edit = own(&second, &source);
        if let Edit::ConstantOwn { of: o, bind: b, .. } = &mut edit {
            (*o, *b) = (of, bind);
        }
        edit
    };
    let of = OwnFor::Param {
        function: second.clone(),
        index: 0,
    };
    let unused = vec![bound(Some(of), None), plain("int32_t")];
    why(
        &refused(&mut app, &second, unused),
        &["no parameter and no return", "uses the set SceTinyMode"],
    );
    let nobody = vec![bound(None, None), plain(SET)];
    why(
        &refused(&mut app, &second, nobody),
        &["only for a parameter or the return of its own function"],
    );
    let ty = Some(BindTarget::Type {
        ty: "int32_t".into(),
    });
    why(
        &refused(&mut app, &second, vec![plain("int32_t"), bound(None, ty)]),
        &["only for a parameter or the return of its own function"],
    );

    let target = BindTarget::Param {
        function: second.clone(),
        param: 0,
    };
    accepted(
        &mut app,
        &second,
        vec![plain("int32_t"), bound(None, Some(target))],
    );
    let c = c_text(&app, &second);
    assert!(c.contains("sceTinyStateSet(SceTinyMode "), "{c}");
}

/// What makes the set another function's, or a row's name no reading of this one. Each control is
/// the same batch with that one thing put right.
#[test]
fn a_set_of_another_function_and_a_row_read_elsewhere_are_refused() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let ours = source(&app, &first);
    let theirs = source(&app, &second);
    let called = callee(&app, &first);
    let called = naming(&app, &called, 37, false).unwrap();

    why(
        &refused(&mut app, &first, vec![own(&second, &ours)]),
        &[
            &format!("is for {}", second.function),
            &format!("this submission is of {}", first.function),
            "A set of another function comes with that function",
        ],
    );
    let bind = Some(BindTarget::Returns {
        function: second.clone(),
    });
    let mut both = own(&first, &ours);
    if let Edit::ConstantOwn { bind: b, .. } = &mut both {
        *b = bind;
    }
    why(
        &refused(&mut app, &first, vec![both]),
        &[&format!("is for {}", second.function)],
    );

    let with_row = |source: Option<&Source>| {
        let mut edit = own(&first, &ours);
        if let Edit::ConstantOwn { rows, .. } = &mut edit {
            rows[1].source = source.cloned();
        }
        vec![edit]
    };
    let found = refused(&mut app, &first, with_row(None));
    why(
        &found,
        &["37 (SCE_TINY_MODE_ONE) has no source", "give each row"],
    );
    assert!(
        found.iter().any(|i| matches!(&i.item,
            SubmitItem::Edit { field: Some(field), .. } if field == "rows[1].source")),
        "{found:#?}"
    );
    let found = refused(&mut app, &first, with_row(Some(&theirs)));
    why(
        &found,
        &[
            "the source of the value 37 (SCE_TINY_MODE_ONE) does not hold",
            "is outside function",
            &format!("Cite an instruction of {}", first.function),
        ],
    );
    let about: Vec<_> = found.iter().filter(|i| i.source.is_some()).collect();
    assert_eq!(about.len(), 1, "the other row's source holds: {found:#?}");
    assert_eq!(about[0].source.as_ref(), Some(&theirs));

    accepted(&mut app, &first, with_row(Some(&called)));
}

/// Where another function uses the set, its values can be added to and no more. The control: the
/// same change and removal while the submitted function alone uses it.
#[test]
fn a_value_of_a_shared_set_is_added_and_never_changed_or_removed() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let ours = source(&app, &first);
    let theirs = source(&app, &second);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let removed = || Edit::ConstantRemoveValue {
        library: tiny::TINY.into(),
        set: SET.into(),
        value: 37,
    };
    let renamed = || value(37, "SCE_TINY_MODE_BUSY", &ours);
    for change in [renamed(), removed()] {
        accepted(&mut app, &first, vec![change]);
        run(&mut app, Edit::Undo);
    }

    // A set the function does not use takes no value from it.
    let unused = refused(
        &mut app,
        &second,
        vec![value(5, "SCE_TINY_MODE_FIVE", &theirs)],
    );
    why(
        &unused,
        &["uses the set SceTinyMode (used by sceTinyPrototypePid)"],
    );
    accepted(&mut app, &second, vec![returns(&second, SET, &theirs)]);
    for (change, what) in [(renamed(), "changed"), (removed(), "removed")] {
        let found = refused(&mut app, &first, vec![change]);
        why(
            &found,
            &[
                &format!("37 (SCE_TINY_MODE_ONE) is {what}"),
                "is used by sceTinyStateSet too",
                "Leave this value as it is",
            ],
        );
    }
    let added = vec![value(5, "SCE_TINY_MODE_FIVE", &ours)];
    accepted(&mut app, &first, added);
    let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    let names: Vec<_> = set.values.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "SCE_TINY_MODE_NONE",
            "SCE_TINY_MODE_ONE",
            "SCE_TINY_MODE_FIVE"
        ]
    );
}

/// A set of a FreeBSD header's names, bound to the submitted function's parameter. The control: a
/// prefix that the header does not define.
#[test]
fn a_set_of_a_freebsd_family_is_bound_to_a_parameter() {
    let Two {
        dir,
        mut app,
        second,
        ..
    } = two();
    let source = source(&app, &second);
    let make = |prefix: &str| {
        let edit = Edit::ConstantMake {
            library: tiny::TINY.into(),
            set: "SceTinySync".into(),
            kind: SetKind::Flags,
            base: Some("int32_t".into()),
            from: Some(Family {
                tree: "11".into(),
                header: "sys/sys/mman.h".into(),
                prefix: prefix.into(),
            }),
            values: vec![],
            bind: Some(BindTarget::Param {
                function: second.clone(),
                param: 0,
            }),
            source: Some(source.clone()),
        };
        vec![param(&second, 0, "int32_t", &source), edit]
    };
    why(
        &refused(&mut app, &second, make("NO_SUCH_")),
        &["defines no integer constant named NO_SUCH_*"],
    );
    accepted(&mut app, &second, make("MS_"));
    let c = c_text(&app, &second);
    assert!(c.contains("sceTinyStateSet(SceTinySync"), "{c}");
    run(&mut app, Edit::Save { confirmed: vec![] });
    let (code, said) = check(&dir);
    assert_eq!(code, 0, "{said}");
    let now = "int sync_flags(void);\nint sync_flags(void) { return MS_INVALIDATE; }";
    assert_eq!(compiles(&app, now), [true, true]);
}

/// A submission that names its image names it in the set's edit too, as in every other. The
/// control: the edit names the function alone.
#[test]
fn a_set_is_recorded_with_a_function_named_in_its_image() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let source = source(&app, &first);
    let imaged = FunctionId {
        image: Some("libSceTiny.sprx".into()),
        ..first.clone()
    };
    why(
        &refused(&mut app, &imaged, vec![own(&first, &source)]),
        &[&format!(
            "this submission is of {} in libSceTiny.sprx",
            first.function
        )],
    );
    accepted(&mut app, &imaged, vec![own(&imaged, &source)]);
    let made = |app: &App| app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    let in_image = made(&app);
    run(&mut app, Edit::Undo);
    accepted(&mut app, &first, vec![own(&first, &source)]);
    assert_eq!(in_image, made(&app), "one set, whichever way it is named");
    let mut bound = own(&imaged, &source);
    if let Edit::ConstantOwn { of, bind, .. } = &mut bound {
        *of = None;
        *bind = Some(BindTarget::Returns {
            function: imaged.clone(),
        });
    }
    run(&mut app, Edit::Undo);
    accepted(&mut app, &imaged, vec![bound]);
    let set = made(&app);
    assert_eq!(set.bindings.len(), 1);
    assert_eq!(set.bindings[0].label, "what sceTinyPrototypePid returns");
}

/// Every other edit of a set is refused, even of a set the submitted function alone uses. The
/// control: each of them is taken from the owner.
#[test]
fn no_other_edit_of_a_set_is_submitted() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let source = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &source)]);
    let library = || tiny::TINY.to_string();
    let set = || SET.to_string();
    let target = || BindTarget::Returns {
        function: first.clone(),
    };
    let edits = [
        Edit::ConstantNew {
            library: library(),
            set: "SceTinyNobody".into(),
            kind: SetKind::Enum,
            base: Some("int32_t".into()),
        },
        Edit::ConstantKind {
            library: library(),
            set: set(),
            kind: SetKind::Flags,
        },
        Edit::ConstantBase {
            library: library(),
            set: set(),
            base: "int32_t".into(),
            source: source.clone(),
        },
        Edit::ConstantFrom {
            library: library(),
            set: set(),
            from: None,
        },
        Edit::ConstantBind {
            library: library(),
            set: set(),
            target: target(),
            source: source.clone(),
        },
        Edit::ConstantUnbind {
            library: library(),
            set: set(),
            target: target(),
        },
        Edit::ConstantRename {
            library: library(),
            set: set(),
            to: "SceTinyState".into(),
        },
        Edit::ConstantRemove {
            library: library(),
            set: set(),
        },
    ];
    for edit in edits {
        let family = edit.family();
        let found = refused(&mut app, &first, vec![edit.clone()]);
        why(&found, &[&format!("takes no `{family}`"), "`constant_own`"]);
        run(&mut app, edit);
        run(&mut app, Edit::Undo);
    }
    let mut elsewhere = value(5, "SCE_TINY_MODE_FIVE", &source);
    if let Edit::ConstantValue { library, .. } = &mut elsewhere {
        *library = tiny::TINY_CALLER.into();
    }
    why(
        &refused(&mut app, &first, vec![elsewhere]),
        &["only the sets of its function's library"],
    );
    // The control: the same value in the function's own library.
    accepted(
        &mut app,
        &first,
        vec![value(5, "SCE_TINY_MODE_FIVE", &source)],
    );
}

/// The type and the binding come in one batch, with nothing recorded before them. The control:
/// the same type without the set.
#[test]
fn a_set_is_bound_in_the_batch_that_first_gives_the_type() {
    let dir = named();
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyPrototypePid");
    let source = source(&app, &function);
    let name = Edit::FunctionName {
        function: function.clone(),
        name: "sceTinyPrototypePid".into(),
    };
    let arity = Edit::Arity {
        function: function.clone(),
        arity: 0,
        source: source.clone(),
        also: vec![],
    };
    let typed = vec![name, arity, returns(&function, "int32_t", &source)];
    let mut bound = own(&function, &source);
    if let Edit::ConstantOwn { of, bind, .. } = &mut bound {
        *of = None;
        *bind = Some(BindTarget::Returns {
            function: function.clone(),
        });
    }
    accepted(&mut app, &function, typed.clone());
    assert!(c_text(&app, &function).contains("int32_t sceTinyPrototypePid"));
    run(&mut app, Edit::Undo);
    accepted(&mut app, &function, [typed, vec![bound]].concat());
    let c = c_text(&app, &function);
    assert!(c.contains("SceTinyMode sceTinyPrototypePid"), "{c}");
}

/// `edit`, which makes a set whole, with another name for the set.
fn called(mut edit: Edit, name: &str) -> Edit {
    if let Edit::ConstantOwn { set, .. } | Edit::ConstantMake { set, .. } = &mut edit {
        *set = name.into();
    }
    edit
}

/// `function`, an internal one, returning `returns`, as its owner says.
fn labelled(app: &App, function: &FunctionId, returns: &str) -> Edit {
    let at = function.function.trim_start_matches("fn_");
    Edit::Label {
        function: function.clone(),
        address: u64::from_str_radix(at, 16).unwrap(),
        name: "synthetic_mode".into(),
        prototype: Some(InternalPrototype {
            returns: returns.into(),
            params: vec![],
        }),
        description: None,
        source: source(app, function),
    }
}

/// A set is a type of its name, so a new one takes no name that something else had as a type: a
/// public function, or an internal one. Each control is the same set under a name of its own, and
/// a name that the submitted function alone had.
#[test]
fn a_new_set_takes_no_name_that_another_function_has_as_a_type() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    let inside = callee(&app, &first);
    let label = labelled(&app, &inside, SET);
    let taken = |app: &mut App, name: &str| {
        let c = c_text(app, &second);
        let found = refused(app, &first, vec![own(&first, &ours)]);
        let says = ["the name SceTinyMode is a type already", name];
        why(&found, &[says[0], says[1], "Give the set a name"]);
        assert_eq!(c_text(app, &second), c);
    };
    run(&mut app, returns(&second, SET, &theirs));
    taken(&mut app, "sceTinyStateSet");
    run(&mut app, Edit::Undo);
    run(&mut app, label);
    taken(&mut app, "(synthetic_mode)");
    let elsewhere = called(own(&first, &ours), "SceTinyOwn");
    accepted(&mut app, &first, vec![elsewhere]);
    run(&mut app, Edit::Undo);
    run(&mut app, Edit::Undo);
    run(&mut app, returns(&first, SET, &ours));
    accepted(&mut app, &first, vec![own(&first, &ours)]);
}

/// A name FreeBSD's headers declare is no set of a function's, whichever edit makes it.
#[test]
fn a_new_set_takes_no_name_of_a_freebsd_type_or_of_the_library() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let theirs = source(&app, &second);
    let make = |name: &str, base: Option<&str>| Edit::ConstantMake {
        library: tiny::TINY.into(),
        set: name.into(),
        kind: SetKind::Flags,
        base: base.map(String::from),
        from: None,
        values: vec![NamedValue {
            value: 511,
            name: "SCE_TINY_ALL".into(),
        }],
        bind: Some(BindTarget::Returns {
            function: second.clone(),
        }),
        source: Some(theirs.clone()),
    };
    for (edit, name, is) in [
        (make("mode_t", None), "mode_t", "a type that FreeBSD's"),
        (
            make("pid_t", Some("int32_t")),
            "pid_t",
            "a type that FreeBSD's",
        ),
        (
            called(own(&second, &theirs), "pid_t"),
            "pid_t",
            "a type that FreeBSD's",
        ),
        (make("while", Some("int32_t")), "while", "a word of C"),
        (
            make("sceTinyPrototypePid", Some("int32_t")),
            "sceTinyPrototypePid",
            "a function of the library",
        ),
    ] {
        let found = refused(&mut app, &second, vec![edit]);
        why(
            &found,
            &[&format!("the set {name} takes a name in use"), is],
        );
    }
    let ours = source(&app, &first);
    run(&mut app, returns(&first, "pid_t", &ours));
    let found = refused(&mut app, &second, vec![make("pid_t", None)]);
    why(&found, &["pid_t is a type already, of sceTinyPrototypePid"]);
    accepted(
        &mut app,
        &second,
        vec![make("SceTinyFlags", Some("int32_t"))],
    );
}

/// A structure made in the batch takes no name of a set, which is a type already. The control: a
/// name of its own.
#[test]
fn a_new_structure_takes_no_name_of_a_set() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let make = |name: &str| Edit::ImageStructure {
        function: first.clone(),
        name: name.into(),
        size: 8,
        source: ours.clone(),
    };
    let takes = "takes a name in use: SceTinyMode is a set of constants";
    let found = refused(&mut app, &first, vec![make(SET)]);
    why(&found, &["the structure SceTinyMode", takes]);
    let own_name = refused(&mut app, &first, vec![make("SceTinyRecord")]);
    assert!(
        own_name
            .iter()
            .all(|i| !i.why.contains("takes a name in use")),
        "{own_name:#?}"
    );
}

/// A value fits its set's base, whichever edit brings it. Each control is the largest that does.
#[test]
fn a_value_that_the_base_of_its_set_does_not_hold_is_refused() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let big = |v: i64| vec![value(v, "SCE_TINY_MODE_BIG", &ours)];
    let found = refused(&mut app, &first, big(1 << 32));
    why(&found, &["4294967296 does not fit int32_t"]);
    accepted(&mut app, &first, big((1 << 31) - 1));
    let make = |v: i64| Edit::ConstantMake {
        library: tiny::TINY.into(),
        set: "SceTinyLevel".into(),
        kind: SetKind::Enum,
        base: Some("int32_t".into()),
        from: None,
        values: vec![NamedValue {
            value: v,
            name: "SCE_TINY_LEVEL_TOP".into(),
        }],
        bind: Some(BindTarget::Param {
            function: second.clone(),
            param: 0,
        }),
        source: Some(theirs.clone()),
    };
    let found = refused(&mut app, &second, vec![make(1 << 31)]);
    why(&found, &["2147483648 does not fit int32_t"]);
    accepted(&mut app, &second, vec![make(-(1 << 31))]);
}

/// The header writes each name once: a value takes none that something else has, but for a value of
/// another set with the same number. The control is a name of its own.
#[test]
fn a_value_takes_no_name_that_the_header_or_c_has() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let other = |value: i64, name: &str| {
        let mut edit = called(own(&second, &theirs), "SceTinyOther");
        if let Edit::ConstantOwn { rows, .. } = &mut edit {
            *rows = vec![row(value, name, &theirs)];
        }
        vec![edit]
    };
    for (name, is) in [
        ("SCE_TINY_MODE_ONE", "a value of the set SceTinyMode, 37"),
        ("SceTinyMode", "a set of the library"),
        ("SceTinyOther", "the name of its own set"),
        ("sceTinyPrototypePid", "a function of the library"),
        ("int", "a word of C"),
        ("typename", "a word of C"),
        ("pid_t", "a type that FreeBSD's"),
    ] {
        let found = refused(&mut app, &second, other(7, name));
        why(&found, &[name, is]);
    }
    accepted(&mut app, &second, other(37, "SCE_TINY_MODE_ONE"));
    run(&mut app, Edit::Undo);
    accepted(&mut app, &second, other(7, "SCE_TINY_OTHER_SEVEN"));
    // The same for one value, and for a value that is there and gets another name.
    let mut added = value(8, "SCE_TINY_OTHER_SEVEN", &ours);
    why(
        &refused(&mut app, &first, vec![added.clone()]),
        &["a value of the set SceTinyOther, 7"],
    );
    if let Edit::ConstantValue { value, .. } = &mut added {
        *value = 37;
    }
    why(
        &refused(&mut app, &first, vec![added]),
        &["a value of the set SceTinyOther, 7"],
    );
}

/// What an internal function of the image has as its type holds a set as a public one does. The
/// control: the same change before the function has the type.
#[test]
fn a_value_of_a_set_that_an_internal_function_returns_is_not_changed() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let renamed = || vec![value(37, "SCE_TINY_MODE_BUSY", &ours)];
    accepted(&mut app, &first, renamed());
    run(&mut app, Edit::Undo);
    let inside = callee(&app, &first);
    let label = labelled(&app, &inside, SET);
    run(&mut app, label);
    let found = refused(&mut app, &first, renamed());
    why(
        &found,
        &["37 (SCE_TINY_MODE_ONE) is changed", &inside.function],
    );
}

/// The source of a value that is there and changes is read in the function too. The control: the
/// same name on a source of the function.
#[test]
fn the_source_of_a_changed_value_is_read_in_the_function() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let renamed = |source: &Source| vec![value(37, "SCE_TINY_MODE_BUSY", source)];
    let found = refused(&mut app, &first, renamed(&theirs));
    why(
        &found,
        &["the source of the value 37 (SCE_TINY_MODE_BUSY) does not hold"],
    );
    accepted(&mut app, &first, renamed(&ours));
}

/// A value the set does not record is not removed. The control: one it does.
#[test]
fn an_absent_value_is_not_removed() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let remove = |value: i64| Edit::ConstantRemoveValue {
        library: tiny::TINY.into(),
        set: SET.into(),
        value,
    };
    let found = refused(&mut app, &first, vec![remove(99)]);
    why(&found, &["SceTinyMode has no value 99 of yours"]);
    accepted(&mut app, &first, vec![remove(37)]);
}

/// One refusal of a set made whole is said once, not once for each source of its rows. The control:
/// a refusal of one row, shown with that row's source.
#[test]
fn a_refusal_of_a_set_is_said_once() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    let found = refused(&mut app, &first, vec![own(&first, &ours)]);
    let said: Vec<_> = found.iter().filter(|i| i.why.contains("already")).collect();
    assert_eq!(said.len(), 1, "{found:#?}");
    assert_eq!(said[0].source, None);
    let mut twice = called(own(&first, &ours), "SceTinyOther");
    if let Edit::ConstantOwn { rows, .. } = &mut twice {
        rows[1].value = "0".into();
    }
    let sent = naming(&app, &first, 0, false);
    let found = refused(&mut app, &first, vec![twice]);
    let said: Vec<_> = found
        .iter()
        .filter(|i| i.why.contains("given already"))
        .collect();
    assert_eq!(said.len(), 1, "{found:#?}");
    assert_eq!(said[0].source, sent);
}

/// The project measured on both platforms, on PS4, with a function that calls an internal one.
fn on_both() -> (atlas_testkit::temp::TempDir, App, FunctionId) {
    let flags = ["-DTINY_READONLY_GLOBAL", "-DTINY_NUMBERS"];
    let dir = project_built(true, &flags, &["sceTinyReadsReadonly"], |raw| raw);
    let root = tiny::both(&dir).unwrap();
    let mut app = tiny::open_both(&root, &support::settings()).unwrap();
    let function = f("sceTinyReadsReadonly");
    declare(&mut app, &function);
    (dir, app, function)
}

/// The function that `sceTinyReadsReadonly` calls, in the build `so`.
fn worker(dir: &std::path::Path, so: &str) -> FunctionId {
    let at = support::sce_module::functions(&dir.join(so)).unwrap()["tiny_readonly_worker"];
    FunctionId::base(tiny::TINY, format!("fn_{at:x}"))
}

/// What a set needs of `sceTinyReadsReadonly`: its name, its parameter and an integer return.
fn declare(app: &mut App, function: &FunctionId) {
    let source = source(app, function);
    for edit in [
        Edit::FunctionName {
            function: function.clone(),
            name: "sceTinyReadsReadonly".into(),
        },
        Edit::Arity {
            function: function.clone(),
            arity: 1,
            source: source.clone(),
            also: vec![],
        },
        returns(function, "int32_t", &source),
        param(function, 0, "int32_t", &source),
    ] {
        run(app, edit);
    }
}

fn on_platform(app: &mut App, platform: &str) {
    app.select(Select {
        against: app.revision(),
        selection: Selection {
            platform: platform.into(),
        },
    })
    .unwrap();
}

/// The one address of data that the listing of `function` names in an operand.
fn operand(app: &App, function: &FunctionId) -> u64 {
    let listing = app.listing(app.revision(), function).unwrap();
    let text: Vec<String> = listing
        .lines
        .iter()
        .map(|l| l.line.tokens.iter().map(|t| t.text.as_str()).collect())
        .collect();
    let found = text
        .iter()
        .filter_map(|line| line.split_once("[0x"))
        .find_map(|(_, rest)| u64::from_str_radix(rest.split_once(']')?.0, 16).ok());
    found.unwrap_or_else(|| panic!("no operand of data in {text:#?}"))
}

/// Data that a row cites is data that the function or one it calls directly refers to, quoted by its
/// bytes from there on: other bytes, no bytes, an address inside the same data and data of another
/// function are refused. So are its own bytes, where the code does not take them for a number of the
/// set (atl-107.93); [`a_row_of_a_table_is_cited_by_its_bytes`] has the ones it does.
#[test]
fn a_row_cites_no_data_that_the_function_and_its_callees_do_not_refer_to() {
    let dir = project_with_types(false, false, true, true);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let info = f("sceTinyPrototypeInfo");
    let divides = f("sceTinyLocalDivisor");
    for (function, name, arity) in [
        (&info, "sceTinyPrototypeInfo", 0),
        (&divides, "sceTinyLocalDivisor", 2),
    ] {
        let source = source(&app, function);
        for edit in [
            Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
            Edit::Arity {
                function: function.clone(),
                arity,
                source: source.clone(),
                also: vec![],
            },
            returns(function, "int64_t", &source),
        ] {
            run(&mut app, edit);
        }
        for index in 0..arity as usize {
            let ty = ["uint64_t", "uint64_t *"][index];
            run(&mut app, param(function, index, ty, &source));
        }
    }
    let inside = callee(&app, &info);
    let theirs = operand(&app, &inside);
    let divisor = operand(&app, &divides);
    let data = |at: u64, bytes: &str| Source::ModelReading {
        model: "synthetic/model".into(),
        image: "libSceTiny.sprx".into(),
        at: format!("{at:#x}"),
        insn: bytes.into(),
    };
    let with = |app: &App, function: &FunctionId, value: i64, read: &Source| {
        let mut edit = own(function, &source(app, function));
        if let Edit::ConstantOwn { rows, base: b, .. } = &mut edit {
            *rows = vec![row(value, "SCE_TINY_MODE_READ", read)];
            *b = "int64_t".into();
        }
        vec![edit]
    };
    let unreferred = "that no instruction of function";
    for (read, says) in [
        (
            data(theirs, "26 00 00 00"),
            "is not what the image has there",
        ),
        (data(theirs, "this is no instruction"), "quote its bytes"),
        (data(theirs, "\"text\""), "is not what the image has there"),
        (data(theirs + 4, "00 00 00 00"), unreferred),
        (data(divisor, "00 10 00 00"), unreferred),
    ] {
        let edits = with(&app, &info, 37, &read);
        let found = refused(&mut app, &info, edits);
        let whose = "(SCE_TINY_MODE_READ) does not hold";
        why(&found, &[whose, says, "or data that one of them refers to"]);
    }
    let read = data(theirs, "25 00 00 00 00 00 00 00");
    let edits = with(&app, &info, 37, &read);
    let unread = "no code that was followed takes these bytes";
    why(&refused(&mut app, &info, edits), &[unread]);
    let edits = with(&app, &divides, 4096, &read);
    why(&refused(&mut app, &divides, edits), &[unreferred]);
    let edits = with(&app, &divides, 4096, &data(divisor, "00 10 00 00"));
    why(&refused(&mut app, &divides, edits), &[unread]);
}

/// The set is what the parameter of `function` has as its type, with one value.
fn of_parameter(function: &FunctionId, value: i64, read: &Source, signature: &Source) -> Edit {
    let mut edit = own(function, signature);
    if let Edit::ConstantOwn { rows, of, bind, .. } = &mut edit {
        *rows = vec![row(value, "SCE_TINY_MODE_READ", read)];
        *of = None;
        *bind = Some(BindTarget::Param {
            function: function.clone(),
            param: 0,
        });
    }
    edit
}

/// A function that compares its parameter with the rows of a table, and a word of the library's own
/// with other numbers.
fn searches() -> (atlas_testkit::temp::TempDir, App, FunctionId) {
    let flags = [
        "-DTINY_READONLY_GLOBAL",
        "-DTINY_NUMBERS",
        "-DTINY_NUMBERS_TABLE",
    ];
    let dir = project_built(false, &flags, &["sceTinyReadsReadonly"], |raw| raw);
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f("sceTinyReadsReadonly");
    declare(&mut app, &function);
    (dir, app, function)
}

/// The rows of a table that the function searches for its parameter are cited by their bytes. The
/// controls: a number of the column beside them, and one that the quoted rows do not have.
#[test]
fn a_row_of_a_table_is_cited_by_its_bytes() {
    let (_dir, mut app, function) = searches();
    let signature = source(&app, &function);
    let table = in_listing(&app, &function, |line| line.starts_with("lea "));
    let (_, at) = table.1.split_once("[0x").unwrap();
    let (at, _) = at.split_once(']').unwrap();
    let Source::ModelReading { model, image, .. } = &signature else {
        panic!("{signature:?}");
    };
    let data = |bytes: &str| Source::ModelReading {
        model: model.clone(),
        image: image.clone(),
        at: format!("0x{at}"),
        insn: bytes.into(),
    };
    let all = data("25 10 00 00 d1 72 00 00 26 10 00 00");
    for (value, read, says) in [
        (0x72d1, &all, "none has the number"),
        (0x1026, &data("25 10 00 00"), "none has the number"),
    ] {
        let edits = vec![of_parameter(&function, value, read, &signature)];
        why(
            &refused(&mut app, &function, edits),
            &[says, "by their bytes"],
        );
    }
    for value in [0x1025, 0x1026] {
        let edits = vec![of_parameter(&function, value, &all, &signature)];
        accepted(&mut app, &function, edits);
        run(&mut app, Edit::Undo);
    }
}

/// The instruction of `function` whose text `is` says, with its address.
fn in_listing(app: &App, function: &FunctionId, is: impl Fn(&str) -> bool) -> (u64, String) {
    let listing = app.listing(app.revision(), function).unwrap();
    let lines = listing.lines.iter().filter_map(|l| {
        let tokens = l.line.tokens.iter().map(|t| t.text.as_str());
        let text = atlas_app::reading::instruction_text(l.address, l.note_at, tokens);
        Some((l.address?, text))
    });
    let mut found = lines.filter(|(_, text)| is(text));
    found.next().expect("an instruction")
}

/// A model's number is refused where its instruction asks it of something that is not followed to
/// the parameter (atl-107.93): a word of the library's own here. The control: the number that the
/// parameter itself is held to.
#[test]
fn a_compare_of_something_else_is_refused_for_a_model() {
    let (dir, mut app, function) = searches();
    let signature = source(&app, &function);
    let at = in_listing(&app, &function, |line| {
        line.starts_with("cmp ") && line.ends_with(", 0x25")
    });
    let Source::ModelReading { model, image, .. } = &signature else {
        panic!("{signature:?}");
    };
    let read = Source::ModelReading {
        model: model.clone(),
        image: image.clone(),
        at: format!("{:#x}", at.0),
        insn: at.1.clone(),
    };
    let edits = vec![of_parameter(&function, 37, &read, &signature)];
    why(
        &refused(&mut app, &function, edits),
        &[
            "it compares with 0x25",
            "was not followed to what the set is the type of",
        ],
    );
    // A person records it, and check says so; that of a model, recorded before, stays pending.
    let person = Source::Reading {
        corpus: None,
        image: image.clone(),
        at: format!("{:#x}", at.0),
    };
    run(&mut app, of_parameter(&function, 37, &person, &signature));
    run(&mut app, Edit::Save { confirmed: vec![] });
    let pending = |says: &str| {
        let (exit, said) = check(&dir);
        let mut lines = said.lines().filter(|l| l.contains("number-not-shown"));
        let line = lines.next().unwrap_or_else(|| panic!("{said}"));
        assert!(exit == 0 && line.contains(says), "{said}");
    };
    pending("a person's reading, not verified");
    let text = std::fs::read_to_string(names_file(&dir)).unwrap();
    let recorded = text.lines().map(|line| {
        if !line.contains("SCE_TINY_MODE_READ") {
            return line.to_string();
        }
        let mut doc: serde_json::Value =
            serde_json::from_str(line.trim().trim_start_matches("- ")).unwrap();
        doc["sources"][0]["kind"] = serde_json::json!("model-reading");
        doc["sources"][0]["model"] = serde_json::json!(model);
        doc["sources"][0]["insn"] = serde_json::json!(at.1);
        format!("  - {doc}")
    });
    let recorded = recorded.collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(names_file(&dir), recorded).unwrap();
    pending("was not followed");
}

/// A name that a function of the other platform's image, or an internal one there, has as a type is
/// in use too. The control: where that platform has a set of the name, its types mean that set.
#[test]
fn a_new_set_takes_no_name_that_the_other_platform_has_as_a_type() {
    let (dir, mut app, function) = on_both();
    let here = source(&app, &function);
    run(&mut app, Edit::Save { confirmed: vec![] });
    on_platform(&mut app, "ps5");
    declare(&mut app, &function);
    let ps5 = source(&app, &function);
    let worker = worker(&dir, "build/ps5/tiny.so");
    let label = labelled(&app, &worker, SET);
    run(&mut app, label);
    run(&mut app, Edit::Save { confirmed: vec![] });
    on_platform(&mut app, "ps4");
    let found = refused(&mut app, &function, vec![own(&function, &here)]);
    why(&found, &["is a type already", &worker.function, "ps5"]);
    accepted(
        &mut app,
        &function,
        vec![called(own(&function, &here), "SceTinyOwn")],
    );
    run(&mut app, Edit::Undo);

    on_platform(&mut app, "ps5");
    run(&mut app, own(&function, &ps5));
    run(&mut app, Edit::Save { confirmed: vec![] });
    on_platform(&mut app, "ps4");
    accepted(&mut app, &function, vec![own(&function, &here)]);
}

/// What the header names in another way than by an entry of a function: an export that nothing names
/// yet, an object, and an error. The controls: the object's name before it has one, and a name that nothing
/// has.
#[test]
fn a_value_takes_no_name_of_an_unnamed_export_an_object_or_an_error() {
    let dir = named();
    let path = names_file(&dir);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut names = atlas_choices::names::read(&text).unwrap();
    let reads = |what: &str| {
        serde_json::json!([{"for": [what], "kind": "reading", "image": "libSceTiny.sprx",
            "at": "0x0"}])
    };
    let entry = &mut names["functions"][0];
    entry["errors"] = serde_json::json!([{"code": "0x80AB0001", "text": "Synthetic failure",
        "name": "SCE_TINY_ERROR_BUSY", "sources": reads("name")}]);
    let sources = entry["sources"].as_array_mut().unwrap();
    sources.push(reads("errors")[0].clone());
    std::fs::write(&path, atlas_choices::names::write(&names, "")).unwrap();
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two_of(dir);
    let ours = source(&app, &first);
    let unnamed = "sceTinyPrototypeOffset";
    assert!(!text.contains(unnamed));
    let of = |value: i64, name: &str| {
        let mut edit = own(&first, &ours);
        if let Edit::ConstantOwn { rows, .. } = &mut edit {
            *rows = vec![row(value, name, &ours)];
        }
        vec![edit]
    };
    let reader = f(tiny::TINY_OBJECT_READER);
    let object = Edit::Object {
        function: reader.clone(),
        nid: atlas_shared::nid(tiny::TINY_OBJECT),
        library: None,
        name: "synthetic_counter".into(),
        ty: Some("int32_t".into()),
        structure: None,
        source: source(&app, &reader),
    };
    accepted(&mut app, &first, of(7, "synthetic_counter"));
    run(&mut app, Edit::Undo);
    run(&mut app, object);
    for (name, is) in [
        (unnamed, "a function of the library"),
        ("synthetic_counter", "an object of the library"),
        ("SCE_TINY_ERROR_BUSY", "an error of"),
    ] {
        why(&refused(&mut app, &first, of(7, name)), &[name, is]);
    }
    // Its own number is no exception, as in check.
    let number = i64::from(0x80AB_0001u32 as i32);
    let found = refused(&mut app, &first, of(number, "SCE_TINY_ERROR_BUSY"));
    why(&found, &["an error of sceTinyTakesPath, 0x80ab0001"]);
    accepted(&mut app, &first, of(7, "SCE_TINY_MODE_SEVEN"));
}

/// A structure of an image is a type of its name too, which its annotations hold. The control: the
/// same set before the structure is there.
#[test]
fn a_new_set_takes_no_name_of_a_structure_of_an_image() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    run(&mut app, Edit::Undo);
    run(
        &mut app,
        Edit::ImageStructure {
            function: first.clone(),
            name: SET.into(),
            size: 8,
            source: ours.clone(),
        },
    );
    let found = refused(&mut app, &first, vec![own(&first, &ours)]);
    why(
        &found,
        &["is a type already", "the structure SceTinyMode of"],
    );
}

/// A name that was there before the submission is not its doing, though the gate would refuse it
/// now. The control: the same name brought by the submission.
#[test]
fn a_name_that_was_there_before_the_submission_is_let_through() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two();
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    let mut other = called(own(&second, &theirs), "SceTinyOther");
    if let Edit::ConstantOwn { rows, .. } = &mut other {
        *rows = vec![row(7, "SCE_TINY_SEVEN", &theirs)];
    }
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    accepted(&mut app, &second, vec![other]);
    let taken = value(8, "SCE_TINY_SEVEN", &ours);
    let found = refused(&mut app, &first, vec![taken.clone()]);
    why(&found, &["a value of the set SceTinyOther, 7"]);
    run(&mut app, taken);
    accepted(
        &mut app,
        &first,
        vec![value(9, "SCE_TINY_MODE_NINE", &ours)],
    );
}

/// An entry taken to the other platform is a user there before it is saved. The control: without it
/// the user is this platform's alone.
#[test]
fn an_unsaved_entry_of_the_other_platform_uses_the_name_of_a_set() {
    let (_dir, mut app, function) = on_both();
    let here = source(&app, &function);
    let other = f("sceTinyLogs");
    let theirs = source(&app, &other);
    run(
        &mut app,
        Edit::FunctionName {
            function: other.clone(),
            name: "sceTinyLogs".into(),
        },
    );
    run(&mut app, returns(&other, "pid_t", &theirs));
    let users = |app: &mut App| {
        let found = refused(app, &function, vec![called(own(&function, &here), "pid_t")]);
        let taken = found.iter().find(|i| i.why.contains("is a type already"));
        taken.unwrap_or_else(|| panic!("{found:#?}")).why.clone()
    };
    let alone = users(&mut app);
    assert!(alone.contains("sceTinyLogs"), "{alone}");
    assert!(!alone.contains("on ps5"), "{alone}");
    run(
        &mut app,
        Edit::TakeThere {
            function: other,
            to: "ps5".into(),
        },
    );
    let both = users(&mut app);
    assert!(both.contains("sceTinyLogs on ps5"), "{both}");
}

/// What callers pass is read as the base of the set reads it, so the number that the gate asks a name
/// for is the one that it takes: with and without a sign, at 32 and at 64 bits.
#[test]
fn a_value_callers_pass_is_asked_for_as_the_base_of_the_set_takes_it() {
    let set = |second: &FunctionId, source: &Source, base: &str, rows: &[(&str, &str)]| {
        let mut edit = called(own(second, source), "SceTinyFormat");
        if let Edit::ConstantOwn {
            rows: all,
            of,
            base: b,
            ..
        } = &mut edit
        {
            *b = base.into();
            *of = Some(OwnFor::Param {
                function: second.clone(),
                index: 0,
            });
            *all = rows
                .iter()
                .map(|(v, name)| ValueRow {
                    value: (*v).into(),
                    name: (*name).into(),
                    source: Some(source.clone()),
                    name_source: None,
                    note: None,
                })
                .collect();
        }
        vec![edit]
    };
    let open = |app: &App, function: &FunctionId| {
        let steps = app.steps(app.revision(), function).unwrap().steps;
        let of = steps.into_iter().find(|s| s.kind == "param").unwrap();
        of.why
    };
    let one = [("0x80002200", 32)];
    let wide = [("0xffffffffffffffff", 64)];
    for (passed, ty, base, asked) in [
        (one, "uint32_t", "uint32_t", "0x80002200"),
        (one, "int32_t", "int32_t", "-0x7fffde00"),
        (one, "uint64_t", "uint64_t", "0x80002200"),
        ([("0xffffffff", 32)], "int32_t", "int32_t", "-1"),
        (wide, "int64_t", "int64_t", "-1"),
    ] {
        let Two {
            dir: _dir,
            mut app,
            second,
            ..
        } = two_passed(&passed);
        let theirs = source(&app, &second);
        run(&mut app, param(&second, 0, ty, &theirs));
        // The code compares 32 bits: no instruction of it shows a number of 64.
        let give = |app: &mut App, mut edits: Vec<Edit>| match base.ends_with("64_t") {
            true => run(app, edits.remove(0)),
            false => {
                accepted(app, &second, edits);
            }
        };
        let short = set(&second, &theirs, base, &[("7", "SCE_TINY_FORMAT_SEVEN")]);
        give(&mut app, short);
        assert!(open(&app, &second).contains(&format!("does not name: {asked}")));
        run(&mut app, Edit::Undo);
        let named = [(asked, "SCE_TINY_FORMAT_PASSED")];
        give(&mut app, set(&second, &theirs, base, &named));
        assert!(!open(&app, &second).contains("does not name"));
    }
    // No set records a number above i64::MAX, and none is asked for: the step says so.
    let Two {
        dir: _dir,
        mut app,
        second,
        ..
    } = two_passed(&wide);
    let theirs = source(&app, &second);
    run(&mut app, param(&second, 0, "uint64_t", &theirs));
    let seven = [("7", "SCE_TINY_FORMAT_SEVEN")];
    run(
        &mut app,
        set(&second, &theirs, "uint64_t", &seven).remove(0),
    );
    let said = "callers pass 0xffffffffffffffff, and names/ records no value above";
    assert!(open(&app, &second).contains(said));
}

/// atl-107.98: a family that names one number twice is taken: the C is written with the first name,
/// the set lists both, and a program may use either, in C and in C++. The control: two families
/// under one prefix are refused, with how to go on.
#[test]
fn a_family_with_two_names_for_a_number_is_bound() {
    let Two {
        dir,
        mut app,
        second,
        ..
    } = two_passed(&[("0x2", 32), ("0x1002", 32)]);
    let source = source(&app, &second);
    let make = |header: &str, prefix: &str| {
        let edit = Edit::ConstantMake {
            library: tiny::TINY.into(),
            set: "SceTinyMap".into(),
            kind: SetKind::Flags,
            base: Some("int32_t".into()),
            from: Some(Family {
                tree: "11".into(),
                header: header.into(),
                prefix: prefix.into(),
            }),
            values: vec![],
            bind: Some(BindTarget::Param {
                function: second.clone(),
                param: 0,
            }),
            source: Some(source.clone()),
        };
        vec![param(&second, 0, "int32_t", &source), edit]
    };
    why(
        &refused(
            &mut app,
            &second,
            make("include/pthread.h", "PTHREAD_CANCEL_"),
        ),
        &[
            "0 is named PTHREAD_CANCEL_ENABLE and PTHREAD_CANCEL_DEFERRED",
            "make a set of your own values, with names that are not FreeBSD's",
        ],
    );
    accepted(&mut app, &second, make("sys/sys/fcntl.h", "O_"));
    run(&mut app, Edit::Undo);
    accepted(&mut app, &second, make("sys/sys/mman.h", "MAP_"));
    let set = app
        .constant_set(app.revision(), tiny::TINY, "SceTinyMap")
        .unwrap();
    let two: Vec<&str> = set
        .values
        .iter()
        .filter(|v| v.value == 2)
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(two, ["MAP_PRIVATE", "MAP_COPY"]);
    assert!(
        set.preview
            .iter()
            .any(|l| l.contains("sceTinyStateSet(MAP_PRIVATE")),
        "{:?}",
        set.preview
    );
    assert!(set.gaps.is_empty(), "{:?}", set.gaps);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let (code, said) = check(&dir);
    assert_eq!(code, 0, "{said}");
    let now = "int map_flags(void);\nint map_flags(void) { return MAP_PRIVATE | MAP_COPY; }";
    assert_eq!(compiles(&app, now), [true, true]);
}
#[path = "field_sets.rs"]
mod field_sets;

/// A model's value cites an instruction that names its number (atl-107.93). The controls: the same
/// instruction for another number, one that names none, and a compare for what is returned.
#[test]
fn a_value_cites_the_instruction_that_names_its_number() {
    let Two {
        dir: _dir,
        mut app,
        second,
        ..
    } = two();
    let theirs = source(&app, &second);
    let named = |app: &App, value: i64, parameter: bool| {
        let mut edit = own(&second, &theirs);
        if let Edit::ConstantOwn { rows, bind, .. } = &mut edit {
            *rows = vec![row(value, "SCE_TINY_MODE_ONE", &theirs)];
            *bind = parameter.then(|| BindTarget::Param {
                function: second.clone(),
                param: 0,
            });
        }
        let Some(Edit::ConstantOwn { rows, .. }) = citing(app, &second, vec![edit]).pop() else {
            panic!("one edit");
        };
        rows[0].source.clone().unwrap()
    };
    let (compare, made) = (named(&app, 37, true), named(&app, 37, false));
    assert!(compare != made && compare != theirs && made != theirs);
    let of = |value: i64, source: &Source, parameter: bool| {
        let mut edit = own(&second, &theirs);
        if let Edit::ConstantOwn { rows, bind, of, .. } = &mut edit {
            *rows = vec![row(value, "SCE_TINY_MODE_ONE", source)];
            if parameter {
                *of = None;
                *bind = Some(BindTarget::Param {
                    function: second.clone(),
                    param: 0,
                });
            }
        }
        vec![edit]
    };
    for (value, source, parameter, says) in [
        (7, &compare, true, "it compares with 0x25"),
        (7, &made, false, "it makes 0x25"),
        (37, &made, true, "is not shown"),
        (
            37,
            &compare,
            false,
            "which is not what the set is the type of",
        ),
    ] {
        let found = refused(&mut app, &second, of(value, source, parameter));
        why(
            &found,
            &["does not show this number", says, "Cite the instruction"],
        );
    }
    // What names none: `citing` finds nothing for a number that the code does not have.
    let found = refused(&mut app, &second, of(1234, &theirs, true));
    why(&found, &["it names no number"]);
    accepted(&mut app, &second, of(37, &compare, true));
    run(&mut app, Edit::Undo);
    accepted(&mut app, &second, of(37, &made, false));
}

/// Recorded values stay: what no instruction shows is said in one line for the set, a person's
/// reading apart, and only a number that the instruction contradicts is a fault.
#[test]
fn check_says_once_for_a_set_which_of_its_numbers_are_not_shown() {
    let Two {
        dir,
        mut app,
        first,
        ..
    } = two();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    run(&mut app, Edit::Save { confirmed: vec![] });
    let text = std::fs::read_to_string(names_file(&dir)).unwrap();
    let lines = |said: &str| -> Vec<String> {
        let lines = said.lines().filter(|l| l.contains("number-"));
        lines.map(str::to_string).collect()
    };
    let (exit, said) = check(&dir);
    assert_eq!((exit, lines(&said)), (0, vec![]), "{said}");
    let Source::ModelReading { at, insn, .. } = &ours else {
        panic!("{ours:?}");
    };
    // Each value cites the first instruction instead.
    let moved = |line: &str| {
        let mut doc: serde_json::Value =
            serde_json::from_str(line.trim_start_matches("- ")).unwrap();
        doc["sources"][0]["at"] = serde_json::json!(at);
        doc["sources"][0]["insn"] = serde_json::json!(insn);
        format!("  - {doc}")
    };
    let edited = |edit: &dyn Fn(&str) -> String| -> String {
        let lines = text.lines().map(|line| {
            let of_set = line.contains("\"value\"") && line.contains("\"SCE_TINY_MODE_");
            if of_set {
                edit(line.trim())
            } else {
                line.to_string()
            }
        });
        lines.collect::<Vec<_>>().join("\n") + "\n"
    };
    std::fs::write(names_file(&dir), edited(&moved)).unwrap();
    let (exit, said) = check(&dir);
    let found = lines(&said);
    assert_eq!((exit, found.len()), (0, 1), "{said}");
    assert!(
        found[0].contains("SceTinyMode: 2 of its 2 numbers are not shown"),
        "{said}"
    );
    let person = |line: &str| {
        let line = moved(line).replace("model-reading", "reading");
        line.replace(",\"model\":\"synthetic/model\"", "")
    };
    std::fs::write(names_file(&dir), edited(&person)).unwrap();
    let (exit, said) = check(&dir);
    let found = lines(&said);
    assert_eq!((exit, found.len()), (0, 1), "{said}");
    assert!(
        found[0].contains("2 of its 2 numbers are a person's reading, not verified"),
        "{said}"
    );
    let wrong = |line: &str| format!("  {line}").replace("\"value\": 37", "\"value\": 36");
    std::fs::write(names_file(&dir), edited(&wrong)).unwrap();
    let (exit, said) = check(&dir);
    let found = lines(&said);
    assert_eq!((exit, found.len()), (1, 1), "{said}");
    assert!(
        found[0].contains("number-mismatch") && found[0].contains("it makes 0x25"),
        "{said}"
    );
}
