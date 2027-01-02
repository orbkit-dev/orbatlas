//! A model takes the name of a value from a constant in a file of the system (decision-25 amended
//! 2027-01-01, atl-107.93). The assembly and its names are invented and written by the tests.
use super::*;
use atlas_app::constant_names::{NOT_IN_IMAGE, NOT_VERIFIED, OTHER_FIRMWARE, OTHER_PLATFORM};
use atlas_testkit::cil::{assembly_of, Member, TypeOf};

const MODEL: &str = "synthetic/model";
const FILE: &str = "Sce.Tiny.Modes.dll.sprx";
const NAME: &str = "SCE_TINY_MODE_ONE";

/// The synthetic assembly: `One` is the number that [`two`]'s functions name.
fn assembly() -> Vec<u8> {
    let modes = [
        Member::new("One", 37, 4),
        Member::new("Other", 38, 4),
        Member::signed("Byte", 37, 1),
    ];
    let inner = [Member::new("One", 36, 1)];
    let named = [Member::new("SCE_TINY_MODE_TWO", 37, 4)];
    let lost = Member::new("SCE_TINY_MODE_LOST", 0x80ff_0004, 4);
    let error = [lost, Member::new("SCE_TINY_ERROR_MODE", 0x80ff_0005, 4)];
    // Codes in a type of another name: one that the table of the error codes has, and one that only
    // this type has.
    let codes = [lost, Member::new("SCE_TINY_ERROR_MODES", 0x80ff_0006, 4)];
    let ty = |namespace, name, inside, members| TypeOf {
        namespace,
        name,
        inside,
        members,
    };
    assembly_of(&[
        ty("Sce.Tiny", "Modes", None, &modes),
        ty("", "Label", Some(0), &inner),
        ty("Tiny", "Codes", None, &named),
        ty("System.Tiny", "Modes", None, &modes),
        ty("Sce.Tiny", "ErrorCode", None, &error),
        ty("Sce.Tiny", "Codes", None, &codes),
    ])
}

fn with_assembly(platform: &str, firmware: &str, dir: &std::path::Path) {
    let to = dir.join(format!("store/{platform}/firmware/{firmware}"));
    let to = to.join(tiny::SHELL_DIR);
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(to.join(FILE), assembly()).unwrap();
}

/// [`two`], with the assembly in the store.
pub(super) fn two_named() -> Two {
    let dir = named();
    for firmware in ["11.00", "9.00"] {
        with_assembly("ps4", firmware, &dir);
    }
    two_of(dir)
}

/// The constant `field` of `ty`, taken by [`MODEL`].
fn constant(ty: &str, field: &str, value: &str) -> Source {
    Source::SonyConstant {
        image: format!("{}/{FILE}", tiny::SHELL_DIR),
        platform: "ps4".into(),
        firmware: "11.00".into(),
        of: ty.into(),
        field: field.into(),
        value: value.into(),
        integer: "uint32_t".into(),
        model: Some(MODEL.into()),
    }
}

pub(super) fn one() -> Source {
    constant("Sce.Tiny.Modes", "One", "0x25")
}

/// [`one`] with a key changed, or without it.
fn but(key: &str, value: Option<&str>) -> Source {
    let mut pick = one().pick();
    match value {
        Some(value) => pick.insert(key.into(), value.into()),
        None => pick.remove(key),
    };
    Source::from_pick(&pick).unwrap()
}

/// The set of one value, 37, that `function` returns, named `name` by `from`.
fn taken(function: &FunctionId, ours: &Source, name: &str, from: Source) -> Edit {
    let mut edit = own(function, ours);
    if let Edit::ConstantOwn { rows, .. } = &mut edit {
        let mut only = row(37, name, ours);
        only.name_source = Some(from);
        *rows = vec![only];
    }
    edit
}

fn noted(mut edit: Edit, text: &str) -> Edit {
    if let Edit::ConstantOwn { rows, .. } = &mut edit {
        rows[0].note = Some(text.into());
    }
    edit
}

/// The name is taken with the constant that the store shows, and what is saved, generated and
/// checked says it. Each control changes one thing of the same submission.
#[test]
fn a_model_takes_a_name_that_the_store_shows() {
    let Two {
        dir,
        mut app,
        first,
        ..
    } = two_named();
    let ours = source(&app, &first);
    let take = |name: &str, from: Source| vec![taken(&first, &ours, name, from)];
    let in_type = |ty: &str, field: &str, value: &str| constant(ty, field, value);
    let controls = [
        (
            "the field",
            NAME,
            but("field", Some("Two")),
            "has no constant Two",
        ),
        (
            "the type",
            NAME,
            but("type", Some("Sce.Tiny.Mode")),
            "of a type Sce.Tiny.Mode",
        ),
        (
            "the file",
            NAME,
            but("image", Some("system/common/lib/Sce.Other.dll.sprx")),
            "Sce.Other.dll.sprx of ps4 11.00 has no constant One",
        ),
        (
            "the number",
            NAME,
            but("value", Some("0x26")),
            "give the value a note",
        ),
        (
            "the type of the integer",
            NAME,
            but("integer", Some("int32_t")),
            "is 0x25 (uint32_t) in",
        ),
        (
            "a second type with the field",
            NAME,
            in_type("Sce.Tiny.Modes/Label", "One", "0x25"),
            "is 0x24 (uint8_t) in",
        ),
        (
            "the platform",
            NAME,
            but("platform", Some("ps5")),
            "this file is ps4's",
        ),
        (
            "another firmware, which has the same file",
            NAME,
            but("firmware", Some("9.00")),
            "is a constant of ps4 9.00, and this file is of ps4 11.00",
        ),
        (
            "a firmware that is a path",
            NAME,
            but("firmware", Some("../firmware/11.00")),
            "is no firmware's name",
        ),
        (
            "another vendor's type",
            NAME,
            in_type("System.Tiny.Modes", "One", "0x25"),
            "no constant of Sony's",
        ),
        (
            "a letter of Sony's name",
            "SCE_TINY_MODE_TWI",
            in_type("Tiny.Codes", "SCE_TINY_MODE_TWO", "0x25"),
            "Sony's name is SCE_TINY_MODE_TWO",
        ),
        (
            "no model",
            NAME,
            but("model", None),
            "SonyConstant with `model`",
        ),
        (
            "another model",
            NAME,
            but("model", Some("another/model")),
            "SonyConstant with `model`",
        ),
        (
            "another kind",
            NAME,
            ours.clone(),
            "is a constant in a file of the system",
        ),
    ];
    for (what, name, from, says) in controls {
        let found = refused(&mut app, &first, take(name, from));
        assert!(
            found.iter().any(|i| i.why.contains(says)),
            "{what}: {found:#?}"
        );
    }
    // An error code's name, with a note for its other number, whatever its type is called. The next
    // test takes another constant with such a note.
    for (ty, name, number) in [
        ("Sce.Tiny.ErrorCode", "SCE_TINY_ERROR_MODE", "0x80FF0005"),
        ("Sce.Tiny.Codes", "SCE_TINY_MODE_LOST", "0x80FF0004"),
        ("Sce.Tiny.Codes", "SCE_TINY_ERROR_MODES", "0x80FF0006"),
    ] {
        let code = in_type(ty, name, number);
        let edit = noted(taken(&first, &ours, name, code), "A note.");
        why(
            &refused(&mut app, &first, vec![edit]),
            &["is an error code"],
        );
    }
    // The constant is no source of the number.
    let mut swapped = take(NAME, one());
    if let Edit::ConstantOwn { rows, .. } = &mut swapped[0] {
        rows[0].source = rows[0].name_source.take();
    }
    why(&refused(&mut app, &first, swapped), &["needs ModelReading"]);

    accepted(
        &mut app,
        &first,
        take(
            "SCE_TINY_MODE_TWO",
            in_type("Tiny.Codes", "SCE_TINY_MODE_TWO", "0x25"),
        ),
    );
    run(&mut app, Edit::Undo);
    accepted(&mut app, &first, take(NAME, one()));
    let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    assert_eq!(set.values[0].name_source, Some(one()));
    assert_eq!(set.values[0].sources.len(), 1, "{:?}", set.values[0]);
    let define = set
        .header
        .iter()
        .find(|l| l.starts_with("#define"))
        .unwrap();
    for says in [
        "name: sony-constant ",
        "Sce.Tiny.Modes One 0x25 uint32_t, spelling ours taken by synthetic/model",
    ] {
        assert!(define.contains(says), "{says} in {define}");
    }
    assert!(!define.contains("Sony's number there"), "{define}");
    run(&mut app, Edit::Save { confirmed: vec![] });

    let (exit, said) = check(&dir);
    assert_eq!(exit, 0, "{said}");
    assert!(!said.contains(NOT_VERIFIED), "{said}");
    let by = "1 of its constants' names of Sony's files taken by model synthetic/model";
    assert!(said.contains(by), "{said}");
    // The file held to the store again, and to none.
    let text = std::fs::read_to_string(names_file(&dir)).unwrap();
    for (from, to, code) in [
        ("\"field\": \"One\"", "\"field\": \"Two\"", NOT_IN_IMAGE),
        (
            "\"platform\": \"ps4\"",
            "\"platform\": \"ps5\"",
            OTHER_PLATFORM,
        ),
        (
            "\"firmware\": \"11.00\"",
            "\"firmware\": \"9.00\"",
            OTHER_FIRMWARE,
        ),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from} in {text}");
        std::fs::write(names_file(&dir), text.replace(from, to)).unwrap();
        let (exit, said) = check(&dir);
        assert_eq!((exit, said.contains(code)), (1, true), "{code}: {said}");
    }
    std::fs::write(names_file(&dir), &text).unwrap();
    std::fs::rename(dir.join("store"), dir.join("store-away")).unwrap();
    let (_, said) = check(&dir);
    assert!(said.contains(&format!("pending: {NOT_VERIFIED}")), "{said}");
}

/// Another number there needs a note, and the header says both. The number generated is the one that
/// native code shows.
#[test]
fn another_number_there_needs_a_note_and_is_said() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two_named();
    let ours = source(&app, &first);
    // A signed byte of the same number needs none.
    let mut byte = constant("Sce.Tiny.Modes", "Byte", "0x25").pick();
    byte.insert("integer".into(), "int8_t".into());
    let byte = Source::from_pick(&byte).unwrap();
    accepted(&mut app, &first, vec![taken(&first, &ours, NAME, byte)]);
    run(&mut app, Edit::Undo);
    let other = || constant("Sce.Tiny.Modes", "Other", "0x26");
    let edit = || taken(&first, &ours, "SCE_TINY_MODE_OTHER", other());
    let found = refused(&mut app, &first, vec![edit()]);
    why(&found, &["is 0x26 there, and the value is 37", "a note"]);
    let note = "The file counts its modes from 1.";
    accepted(&mut app, &first, vec![noted(edit(), note)]);
    let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    let define = set
        .header
        .iter()
        .find(|l| l.starts_with("#define"))
        .unwrap();
    assert!(
        define.starts_with("#define SCE_TINY_MODE_OTHER 37 "),
        "{define}"
    );
    assert!(define.contains("Sony's number there: 0x26"), "{define}");
}

/// A value that is there gets the source of its name from a later submission, also where another
/// function uses the set. The controls: another name, another number's source, and a source
/// changed once it is there.
#[test]
fn a_recorded_name_gets_its_source_while_others_use_the_set() {
    let Two {
        dir: _dir,
        mut app,
        first,
        second,
    } = two_named();
    let (ours, theirs) = (source(&app, &first), source(&app, &second));
    accepted(&mut app, &first, vec![own(&first, &ours)]);
    accepted(&mut app, &second, vec![returns(&second, SET, &theirs)]);
    let give = |name: &str, from: Option<Source>, note: Option<&str>| {
        let mut edit = value(37, name, &ours);
        if let Edit::ConstantValue {
            name_source,
            note: of,
            ..
        } = &mut edit
        {
            *name_source = from;
            *of = note.map(String::from);
        }
        vec![edit]
    };
    let others = "is used by sceTinyStateSet too";
    for wrong in [
        give("SCE_TINY_MODE_BUSY", Some(one()), None),
        give(NAME, None, Some("A note alone.")),
    ] {
        why(&refused(&mut app, &first, wrong), &[others]);
    }
    accepted(&mut app, &first, give(NAME, Some(one()), None));
    let set = app.constant_set(app.revision(), tiny::TINY, SET).unwrap();
    let sources: Vec<_> = set.values.iter().map(|v| v.name_source.clone()).collect();
    assert_eq!(sources, [None, Some(one())]);
    // One that leaves the constant out keeps it, and so changes nothing.
    let found = refused(&mut app, &first, give(NAME, None, None));
    why(&found, &[NAME, "changes nothing"]);
    let another = give(
        NAME,
        Some(constant("Sce.Tiny.Modes", "Other", "0x26")),
        Some("The file counts its modes from 1."),
    );
    why(&refused(&mut app, &first, another), &[others]);
}

/// A search answers by words and by number with what a submission takes, and never with an error
/// code or another vendor's constant. The controls: nothing asked, and a store with no such file.
#[test]
fn a_search_answers_with_a_source_that_is_taken() {
    let Two {
        dir: _dir,
        mut app,
        first,
        ..
    } = two_named();
    let search = |app: &App, words: &str, value: Option<i64>| {
        let ask = atlas_api::ConstantSearch {
            words: words.into(),
            value,
        };
        app.sony_constants(app.revision(), tiny::TINY, &ask)
    };
    let fields = |found: &atlas_api::SonyConstants| -> Vec<String> {
        let of = |c: &atlas_api::SonyConstant| match &c.source {
            Source::SonyConstant {
                of, field, model, ..
            } => {
                assert_eq!(*model, None);
                format!("{of} {field}")
            }
            other => panic!("{other:?}"),
        };
        found.constants.iter().map(of).collect()
    };
    let found = search(&app, "modes, ONE", None).unwrap();
    assert_eq!(
        fields(&found),
        ["Sce.Tiny.Modes One", "Sce.Tiny.Modes/Label One"]
    );
    let found = search(&app, "", Some(37)).unwrap();
    assert_eq!(
        fields(&found),
        [
            "Sce.Tiny.Modes One",
            "Sce.Tiny.Modes Byte",
            "Tiny.Codes SCE_TINY_MODE_TWO"
        ]
    );
    let named: Vec<_> = found.constants.iter().map(|c| c.c_name).collect();
    assert_eq!((named, found.total), (vec![false, false, true], 3));
    for nothing in ["error", "lost", "system"] {
        assert_eq!(
            fields(&search(&app, nothing, None).unwrap()),
            Vec::<String>::new()
        );
    }
    for code in 0x80ff_0004..=0x80ff_0006 {
        assert_eq!(search(&app, "", Some(code)).unwrap().total, 0, "{code:#x}");
    }
    let why = search(&app, " .", None).unwrap_err().to_string();
    assert!(why.contains("give words"), "{why}");
    // A word that finds too much is left out beside another one, and orders the answers.
    for (words, left_out, first) in [
        ("sce. one", "sce", "Sce.Tiny.Modes One"),
        ("SCE_TINY_MODE_TWO", "SCE", "Tiny.Codes SCE_TINY_MODE_TWO"),
        ("modes, o", "o", "Sce.Tiny.Modes One"),
        (
            "Sce.Tiny.Modes/Label One",
            "Sce",
            "Sce.Tiny.Modes/Label One",
        ),
    ] {
        let found = search(&app, words, None).unwrap();
        assert_eq!(found.left_out, [left_out], "{words}");
        assert_eq!(fields(&found)[0], first, "{words}");
    }
    assert!(found.left_out.is_empty());
    // Alone it is refused, and beside a number.
    for (words, value) in [
        ("o", None),
        ("ne", None),
        ("SCE", None),
        ("sce. o", None),
        ("e", Some(37)),
    ] {
        let why = search(&app, words, value).unwrap_err().to_string();
        assert!(why.contains("finds too much"), "{words}: {why}");
    }

    let mut pick = found.constants[0].source.pick();
    pick.insert("model".into(), MODEL.into());
    let from = Source::from_pick(&pick).unwrap();
    let ours = source(&app, &first);
    accepted(&mut app, &first, vec![taken(&first, &ours, NAME, from)]);

    let bare = two();
    let why = search(&bare.app, "modes", None).unwrap_err().to_string();
    assert!(why.contains("holds no file with constants"), "{why}");
    // Nor does a model take a name there.
    let Two {
        mut app,
        first,
        dir: _bare,
        ..
    } = bare;
    let ours = source(&app, &first);
    let found = refused(&mut app, &first, vec![taken(&first, &ours, NAME, one())]);
    let says = "only where the store shows it";
    assert!(found.iter().any(|i| i.why.contains(says)), "{found:#?}");
}
