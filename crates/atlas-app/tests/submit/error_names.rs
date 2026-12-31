//! A model takes Sony's names of a function's error codes (decision-25 amended 2026-12-31,
//! atl-107.111), through the submission gate. The table and its names are invented: tiny's shell.
use super::*;

const MODEL: &str = "synthetic/model";
const LISTED: &str = "0x80FF0001";
/// In the table, and in no function's errors.
const UNLISTED: &str = "0x80FF0009";

fn opened(shells: bool) -> (atlas_testkit::temp::TempDir, App) {
    let dir = project_with_shells(shells);
    let app = tiny::open(&dir, &support::settings()).unwrap();
    (dir, app)
}

/// The name's source as Sony's image gives it, taken by [`MODEL`].
fn sony(code: &str) -> Source {
    let (space, name) = tiny::TINY_SHELL_ENUM;
    Source::SonyName {
        image: format!("{}/{}", tiny::SHELL_DIR, tiny::TINY_SHELL_FILE),
        platform: "ps4".into(),
        firmware: "11.00".into(),
        value: code.into(),
        of: format!("{space}.{name}"),
        model: Some(MODEL.into()),
    }
}

/// `source` with one field changed.
fn but(mut source: Source, change: impl Fn(&mut Pick)) -> Source {
    let mut pick = source.pick();
    change(&mut pick);
    source = Source::from_pick(&pick).unwrap();
    source
}

fn named(code: &str, name: &str, source: Source, returned: Option<Source>) -> Edit {
    Edit::ErrorName {
        function: f(tiny::TINY_ERRORS),
        code: code.into(),
        name: name.into(),
        source,
        returned,
    }
}

fn batch(app: &App, mut edits: Vec<Edit>) -> Vec<Edit> {
    let function = f(tiny::TINY_ERRORS);
    edits.extend(reasons(app, &function, true));
    of_the_resulting_c(app, &function, edits)
}

/// What the dry run refuses of `edits`, given reasons for all that the function leaves open; empty
/// where it accepts them.
fn refused(app: &App, edits: Vec<Edit>) -> String {
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: app.revision(),
            function: f(tiny::TINY_ERRORS),
            model: MODEL.into(),
            batch: Edit::Batch {
                edits: batch(app, edits),
            },
        })
        .unwrap();
    match preview.refusal {
        None => String::new(),
        Some(SubmitRefusal::Items { items }) => {
            let said = items.into_iter().map(|i| i.why);
            said.collect::<Vec<_>>().join("\n")
        }
        other => panic!("{other:?}"),
    }
}

fn header(app: &App) -> String {
    let header = app.header(app.revision(), tiny::TINY).unwrap();
    header.files.iter().map(|f| f.text.as_str()).collect()
}

fn saved(dir: &std::path::Path) -> String {
    let path = dir.join(tiny::REPO).join("names/libSceTiny.yaml");
    std::fs::read_to_string(path).unwrap()
}

/// The table's own name of a code the errors list holds is taken, and what the entry, the header
/// and the file then say names the model. Each control changes one thing of the same edit.
#[test]
fn a_model_takes_the_tables_name_of_a_listed_code_and_nothing_else() {
    let (dir, mut app) = opened(true);
    let one = tiny::TINY_ERROR_ONE.0;
    let take = |name: &str, source: Source| vec![named(LISTED, name, source, None)];
    assert_eq!("", refused(&app, take(one, sony(LISTED))));

    let set = |key: &'static str, value: &'static str| {
        but(sony(LISTED), move |p| {
            p.insert(key.into(), value.into());
        })
    };
    let controls = [
        ("a letter", "SCE_TINY_ERROR_ONF", sony(LISTED), one),
        (
            "the other platform's name",
            tiny::TINY_SHELL_PS5[0].0,
            sony(LISTED),
            one,
        ),
        (
            "the other platform's image",
            one,
            set("platform", "ps5"),
            "each platform's header names a code by its own image",
        ),
        ("the enum", one, set("enum", "Sce.Tiny.Other"), one),
        ("the assembly", one, set("image", "lib/Sce.Other.dll"), one),
        (
            "a firmware of no table",
            one,
            set("firmware", "99.99"),
            "only where the store shows it",
        ),
        (
            "no model",
            one,
            but(sony(LISTED), |p| {
                p.remove("model");
            }),
            "SonyName with `model`",
        ),
        (
            "another model",
            one,
            set("model", "another/model"),
            "SonyName with `model`",
        ),
    ];
    for (what, name, source, why) in controls {
        let said = refused(&app, take(name, source));
        assert!(said.contains(why), "{what}: {said:?}");
    }
    // The kind backs a code's name and nothing else a model may give.
    let doc = Edit::Doc {
        function: f(tiny::TINY_ERRORS),
        param: None,
        text: "Takes a buffer.".into(),
        source: sony(LISTED),
        also: vec![],
    };
    assert!(refused(&app, vec![doc]).contains("needs ModelReading"));

    assert!(!header(&app).contains(one));
    let edits = batch(&app, take(one, sony(LISTED)));
    submit(&mut app, &f(tiny::TINY_ERRORS), edits).unwrap();
    let text = header(&app);
    let define = format!("#define {one} 0x80ff0001");
    assert_eq!(1, text.matches(&define).count(), "{text}");
    assert!(
        text.contains(&format!("ErrorCode taken by {MODEL}")),
        "{text}"
    );
    run(&mut app, Edit::Save { confirmed: vec![] });
    let text = saved(&dir);
    assert!(text.contains("\"kind\": \"sony-name\""), "{text}");
    assert!(text.contains(&format!("\"model\": \"{MODEL}\"")), "{text}");
}

/// The source's firmware is a name and no path: a text that would lead elsewhere in the store, to the
/// other platform's table or by a detour to its own, is refused alike in a dry run and in the
/// submission, and nothing changes. The control is the plain name.
#[test]
fn a_firmware_that_is_a_path_reads_no_table() {
    let dir = project_with_shells(true);
    // What the paths lead to is there: the other platform's table, with a name of a value that this
    // platform's table does not name.
    let (code, name) = ("0x80FF0002", "SCE_TINY_PS5_ERROR_TWO");
    let (space, of) = tiny::TINY_SHELL_ENUM;
    let members: [(&str, u32); 1] = [(name, 0x80FF_0002)];
    let shell = atlas_testkit::cil::assembly_file(&dir, "two", &[(space, of, &members)]).unwrap();
    let root = dir.join("store/ps4/firmware");
    let other = dir.join("store/ps5/firmware/13.60").join(tiny::SHELL_DIR);
    std::fs::create_dir_all(&other).unwrap();
    std::fs::copy(shell, other.join(tiny::TINY_SHELL_FILE)).unwrap();
    for way in ["../../ps5/firmware/13.60", "11.00/", "./11.00"] {
        assert!(root.join(way).is_dir(), "{way}");
    }
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let one = tiny::TINY_ERROR_ONE.0;
    let paths = [
        "../../ps5/firmware/13.60",
        "../firmware/11.00",
        "11.00/",
        "11.00/.",
        "./11.00",
        "11.00//",
        ".",
        "..",
        "/11.00",
        "",
    ];
    for path in paths {
        for (code, name) in [(LISTED, one), (code, name)] {
            let source = but(sony(code), |p| {
                p.insert("firmware".into(), path.into());
            });
            let tie = (code != LISTED).then(|| super::source(&app, &f(tiny::TINY_ERRORS)));
            let edits = vec![named(code, name, source, tie)];
            let why = "is no firmware's name";
            let dry = refused(&app, edits.clone());
            assert!(dry.contains(why), "{path:?} {code}: {dry:?}");
            let edits = batch(&app, edits);
            let before = app.revision();
            let said = submit(&mut app, &f(tiny::TINY_ERRORS), edits).unwrap_err();
            assert!(format!("{said:?}").contains(why), "{path:?}: {said:?}");
            assert_eq!(before, app.revision());
        }
    }
    let edits = batch(&app, vec![named(LISTED, one, sony(LISTED), None)]);
    submit(&mut app, &f(tiny::TINY_ERRORS), edits).unwrap();
}

/// A code the errors do not hold is taken only with its own source; one the table does not name has
/// no name of Sony's at all.
#[test]
fn a_name_ties_no_code_to_a_function() {
    let (_dir, app) = opened(true);
    let unused = tiny::TINY_ERROR_UNUSED.0;
    let alone = refused(&app, vec![named(UNLISTED, unused, sony(UNLISTED), None)]);
    assert!(
        alone.contains("is not among its errors: list it first, or give `returned`"),
        "{alone}"
    );
    let read = source(&app, &f(tiny::TINY_ERRORS));
    let tied = vec![named(UNLISTED, unused, sony(UNLISTED), Some(read.clone()))];
    assert_eq!("", refused(&app, tied));
    // The tie is the model's own reading, as any other choice is.
    let Source::ModelReading { image, at, .. } = read.clone() else {
        panic!("{read:?}")
    };
    let persons = Source::Reading {
        corpus: None,
        image,
        at,
    };
    let said = refused(
        &app,
        vec![named(UNLISTED, unused, sony(UNLISTED), Some(persons))],
    );
    assert!(said.contains("needs ModelReading"), "{said}");
    let absent = "0x80FF0002";
    let said = refused(
        &app,
        vec![named(
            absent,
            "SCE_TINY_ERROR_TWO",
            sony(absent),
            Some(read),
        )],
    );
    assert!(said.contains("names 0x80FF0002"), "{said}");
}

/// Without a store's table the name is refused, where a person's edit is left for `check` to say it
/// is not verified. The control is the same edit over a store with the table (above).
#[test]
fn without_a_table_a_models_name_is_refused_and_not_left_unverified() {
    let (_dir, mut app) = opened(false);
    let one = tiny::TINY_ERROR_ONE.0;
    let said = refused(&app, vec![named(LISTED, one, sony(LISTED), None)]);
    assert!(said.contains("only where the store shows it"), "{said}");
    let person = but(sony(LISTED), |p| {
        p.remove("model");
    });
    run(&mut app, named(LISTED, one, person, None));
}

/// A person's name stays: neither its source replaced by a model's, nor the code taken out of the
/// list. The controls: a name that a model took is taken again and removed.
#[test]
fn a_model_neither_replaces_nor_removes_a_persons_name() {
    let one = tiny::TINY_ERROR_ONE.0;
    for by_a_person in [true, false] {
        let (_dir, mut app) = opened(true);
        let given = but(sony(LISTED), |p| {
            if by_a_person {
                p.remove("model");
            } else {
                p.insert("model".into(), "earlier/model".into());
            }
        });
        run(&mut app, named(LISTED, one, given, None));
        let again = refused(&app, vec![named(LISTED, one, sony(LISTED), None)]);
        let removal = Edit::Error {
            function: f(tiny::TINY_ERRORS),
            code: LISTED.into(),
            text: String::new(),
            source: source(&app, &f(tiny::TINY_ERRORS)),
            also: vec![],
        };
        let removed = refused(&app, vec![removal]);
        for said in [again, removed] {
            let kept = said.contains("neither replaces nor removes a person's name");
            assert_eq!(by_a_person, kept, "{said:?}");
        }
    }
}
