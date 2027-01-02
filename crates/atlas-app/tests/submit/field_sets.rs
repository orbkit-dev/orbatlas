//! A set of constants as the type of a structure's field, its values read where another library
//! uses the field (atl-107.96). `sceTinyPassesField` is given `TinyObject`, a 32-bit field `mode`
//! at +4; libSceTinyUser (field_user.c) gives the structure to it and tests the field, and nothing
//! measures that library.
use super::*;
use serde_json::{json, Value};

const USER: &str = "libSceTinyUser.sprx";
/// The library whose function fills the structure.
const LIBRARY: &str = "libSceTiny";
const LIBRARIES: &str = "store/ps4/firmware/11.00/system/common/lib";
/// Where the user tests the field: the bytes of the instruction, and what it prints as.
const TEST_8: (&[u8], &str) = (&[0xf6, 0xc1, 8], "test cl, 8");
const TEST_100000: (&[u8], &str) = (&[0xf7, 0xc1, 0, 0, 0x10, 0], "test ecx, 0x100000");
const TEST_SIGN: (&[u8], &str) = (&[0x85, 0xc9, 0x78], "test ecx, ecx");
/// The same register shape on the field at +8, on the first argument's memory, and shifted.
const OTHER_FIELD: (&[u8], &str) = (&[0x41, 0xf6, 0x46, 8, 0x20], "test byte ptr [r14+8], 0x20");
const OTHER_BUFFER: (&[u8], &str) = (&[0xf6, 0x47, 4, 0x11], "test byte ptr [rdi+4], 0x11");
const SHIFTED: (&[u8], &str) = (&[0xa8, 2], "test al, 2");

struct Field {
    dir: atlas_testkit::temp::TempDir,
    app: App,
    function: FunctionId,
}

/// The project beside a user that gives the structure to `import`, its names file as `edit`
/// leaves it.
fn field_of(import: &str, from: &str, edit: impl Fn(String) -> String) -> Field {
    field_over(import, from, edit, None)
}

/// As [`field_of`], with `hardware` the console's runs of the library.
fn field_over(
    import: &str,
    from: &str,
    edit: impl Fn(String) -> String,
    hardware: Option<&Value>,
) -> Field {
    let dir = project_with_types(false, false, false, true);
    if let Some(hardware) = hardware {
        write_runs(&dir, hardware);
    }
    let built = atlas_testkit::sce::build_field_user(&dir.join("user"), import, from).unwrap();
    std::fs::copy(built, dir.join(LIBRARIES).join(USER)).unwrap();
    let names = std::fs::read_to_string(names_file(&dir)).unwrap();
    std::fs::write(names_file(&dir), edit(names)).unwrap();
    let other = second_layout();
    remeasured(&dir, |doc| {
        let one = doc["structures"][tiny::tiny_layout()].clone();
        assert!(one.is_object());
        doc["structures"][&other] = one;
    });
    let mut app = tiny::open(&dir, &support::settings()).unwrap();
    let function = f(tiny::TINY_LAYOUT_FUNCTION);
    for (name, ty) in [
        (tiny::TINY_LAYOUT_FUNCTION, "TinyObject *"),
        ("sceTinyStateSet", "int32_t"),
    ] {
        let function = f(name);
        let read = source(&app, &function);
        for edit in [
            Edit::FunctionName {
                function: function.clone(),
                name: name.into(),
            },
            Edit::Arity {
                function: function.clone(),
                arity: 1,
                source: read.clone(),
                also: vec![],
            },
            returns(&function, "int32_t", &read),
            param(&function, 0, ty, &read),
        ] {
            run(&mut app, edit);
        }
    }
    Field { dir, app, function }
}

/// The same layout, observed at the argument of another function.
fn second_layout() -> String {
    tiny::tiny_layout().replace(
        &atlas_shared::nid(tiny::TINY_LAYOUT_FUNCTION),
        &atlas_shared::nid("sceTinyStateSet"),
    )
}

fn field() -> Field {
    field_of(tiny::TINY_LAYOUT_FUNCTION, LIBRARY, |names| names)
}

impl Field {
    /// The one place of `sceTinyUserTests` that holds `bytes`, or its first.
    fn address(&self, bytes: &[u8]) -> u64 {
        let raw = std::fs::read(self.dir.join(LIBRARIES).join(USER)).unwrap();
        let elf = atlas_image::sce::unwrap_self(raw).unwrap();
        let image = atlas_image::image::Image::read(elf).unwrap();
        let start = image
            .export_address(&atlas_shared::nid("sceTinyUserTests"))
            .unwrap();
        let code = image.module().segments.iter().find(|s| s.executable);
        let code = code.unwrap();
        let from = (start - code.vaddr) as usize;
        let found = code.data[from..]
            .windows(bytes.len())
            .position(|w| w == bytes);
        start + found.unwrap() as u64
    }

    fn read_at(&self, (bytes, insn): (&[u8], &str)) -> Source {
        let mut read = source(&self.app, &self.function);
        if let Source::ModelReading {
            image, at, insn: i, ..
        } = &mut read
        {
            *image = USER.into();
            *at = format!("{:#x}", self.address(bytes));
            *i = insn.into();
        }
        read
    }

    /// A person's reading of the same place.
    fn person_at(&self, at: (&[u8], &str)) -> Source {
        let Source::ModelReading { image, at, .. } = self.read_at(at) else {
            panic!("a model's reading")
        };
        Source::Reading {
            corpus: None,
            image,
            at,
        }
    }

    /// The set as the field's type, with `rows`.
    fn own(&self, base: &str, rows: Vec<ValueRow>) -> Edit {
        Edit::ConstantOwn {
            library: tiny::TINY.into(),
            set: SET.into(),
            kind: SetKind::Flags,
            base: base.into(),
            note: None,
            rows,
            of: Some(OwnFor::Field {
                function: self.function.clone(),
                layout: tiny::tiny_layout(),
                index: 1,
            }),
            bind: None,
            source: Some(source(&self.app, &self.function)),
        }
    }

    fn flags(&self) -> Edit {
        self.own(
            "uint32_t",
            vec![
                row(8, "SCE_TINY_MODE_EIGHT", &self.read_at(TEST_8)),
                row(0x10_0000, "SCE_TINY_MODE_HIGH", &self.read_at(TEST_100000)),
            ],
        )
    }

    fn typed(&self, ty: &str) -> Edit {
        Edit::Field {
            layout: tiny::tiny_layout(),
            index: 1,
            part: Part::Type,
            text: ty.into(),
            source: source(&self.app, &self.function),
        }
    }

    fn accepted(&mut self, edits: Vec<Edit>) {
        let function = self.function.clone();
        accepted(&mut self.app, &function, edits);
    }

    fn refused(&mut self, edits: Vec<Edit>, says: &[&str]) {
        let function = self.function.clone();
        why(&refused(&mut self.app, &function, edits), says);
    }

    fn saved(&mut self) -> (i32, String) {
        run(&mut self.app, Edit::Save { confirmed: vec![] });
        check(&self.dir)
    }
}

/// The set is made with the field, its values from the other image; saved, it passes check, the
/// header compiles with the field as wide as it was, and the image is said where the set is shown.
#[test]
fn a_field_gets_a_set_whose_values_another_library_tests() {
    let mut t = field();
    let flags = t.flags();
    t.accepted(vec![flags]);
    let (code, said) = t.saved();
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("not verified"), "{said}");

    let kept = std::fs::read_to_string(names_file(&t.dir)).unwrap();
    assert!(kept.contains(USER), "{kept}");
    let now = "_Static_assert(sizeof(((TinyObject *)0)->mode) == 4, \"\");\n\
               _Static_assert(__builtin_offsetof(TinyObject, mode) == 4, \"\");\n\
               _Static_assert(sizeof(TinyObject) == 24, \"\");\n\
               SceTinyMode now(const TinyObject *o);\n\
               SceTinyMode now(const TinyObject *o) { return o->mode & SCE_TINY_MODE_HIGH; }";
    let cpp = now.replace("_Static_assert", "static_assert");
    assert!(compiles(&t.app, now)[0], "{}", header(&t.app));
    assert!(compiles(&t.app, &cpp)[1], "{}", header(&t.app));
    assert!(!compiles(&t.app, &now.replace("== 24", "== 32"))[0]);
    assert!(
        header(&t.app).contains("SceTinyMode mode;"),
        "{}",
        header(&t.app)
    );

    let set = t
        .app
        .constant_set(t.app.revision(), tiny::TINY, SET)
        .unwrap();
    let shown = format!("{set:?}");
    assert!(shown.contains(USER), "{shown}");
    let layout = t
        .app
        .layout(t.app.revision(), &tiny::tiny_layout())
        .unwrap();
    let field = &layout.fields[1];
    assert_eq!(field.ty, SET);
    let read: Vec<_> = field
        .cited
        .iter()
        .filter(|c| c.label.contains(USER))
        .collect();
    assert_eq!(read.len(), 2, "{:#?}", field.cited);
    assert!(
        read[0].label.starts_with("SCE_TINY_MODE_EIGHT: "),
        "{read:#?}"
    );
    assert!(read[0].text.contains("test cl, 8"), "{read:#?}");
    // Its own sources stay before them.
    assert!(!field.cited[0].label.contains(USER), "{:#?}", field.cited);
}

fn header(app: &App) -> String {
    let header = app.header(app.revision(), tiny::TINY).unwrap();
    assert_eq!(header.refused, None);
    header.files[0].text.clone()
}

/// Each thing that makes the reading no use of the field, beside `a_field_gets_a_set…`, whose
/// readings differ from these in that thing alone.
#[test]
fn a_value_read_elsewhere_than_at_the_field_is_refused() {
    let mut t = field();
    let one = |t: &Field, value: i64, at: (&[u8], &str)| {
        let read = t.read_at(at);
        vec![t.own("uint32_t", vec![row(value, "SCE_TINY_MODE_ONE", &read)])]
    };
    for (value, at, says) in [
        (0x20, OTHER_FIELD, "the field is 0x4 bytes at +0x4"),
        (0x11, OTHER_BUFFER, "not known to be of a structure"),
        (4, TEST_8, "with 0x8, and the value is"),
        (0x20, SHIFTED, "is not shown"),
    ] {
        let edits = one(&t, value, at);
        t.refused(edits, &[says]);
    }
    // The instruction quoted is not the one there.
    let edits = one(&t, 8, (TEST_8.0, "test cl, 9"));
    t.refused(edits, &["test cl, 8"]);
    // No image of that name.
    let mut nowhere = t.read_at(TEST_8);
    if let Source::ModelReading { image, .. } = &mut nowhere {
        *image = "libSceTinyNowhere.sprx".into();
    }
    let edits = vec![t.own("uint32_t", vec![row(8, "SCE_TINY_MODE_ONE", &nowhere)])];
    t.refused(edits, &["no system library of that name"]);
    // The same reading and value hold.
    let edits = one(&t, 8, TEST_8);
    t.accepted(edits);
}

/// The image is the one file of that name, by the letters it is listed with, among the firmware's
/// system libraries.
#[test]
fn an_image_is_the_one_file_of_its_name() {
    let mut t = field();
    let named = |t: &Field, name: &str| {
        let mut read = t.read_at(TEST_8);
        if let Source::ModelReading { image, .. } = &mut read {
            *image = name.into();
        }
        vec![t.own("uint32_t", vec![row(8, "SCE_TINY_MODE_ONE", &read)])]
    };
    for name in [
        "libSceTinyUser.SPRX",
        "../lib/libSceTinyUser.sprx",
        "libSceTinyUser",
    ] {
        let edits = named(&t, name);
        t.refused(edits, &["no system library of that name"]);
    }
    // Two files of the name that are one, and two that are not.
    for (import, same) in [
        (tiny::TINY_LAYOUT_FUNCTION, true),
        ("sceTinyTakesPath", false),
    ] {
        let mut t = field();
        let private = t.dir.join("store/ps4/firmware/11.00/system/priv/lib");
        std::fs::create_dir_all(&private).unwrap();
        let built =
            atlas_testkit::sce::build_field_user(&t.dir.join("other"), import, LIBRARY).unwrap();
        std::fs::copy(built, private.join(USER)).unwrap();
        let edits = named(&t, USER);
        match same {
            true => t.accepted(edits),
            false => t.refused(edits, &["the store has different images named"]),
        }
    }
}

/// A user of another function of the library gives no field of this structure.
#[test]
fn an_image_that_does_not_import_the_function_is_no_source() {
    for (import, from) in [
        ("sceTinyTakesPath", LIBRARY),
        (tiny::TINY_LAYOUT_FUNCTION, "libSceTinyOther"),
    ] {
        let mut t = field_of(import, from, |names| names);
        let flags = t.flags();
        let why = "imports no function that takes the structure";
        t.refused(vec![flags], &[why]);
    }
}

/// A set as wide as the field; and a value that the field cannot hold.
#[test]
fn a_set_of_another_width_and_a_value_too_wide_are_refused() {
    let mut t = field();
    let read = t.read_at(TEST_8);
    let edits = vec![t.own("uint16_t", vec![row(8, "SCE_TINY_MODE_ONE", &read)])];
    t.refused(edits, &["fields-leave-a-gap", "ends at 6"]);
    let high = t.read_at(TEST_SIGN);
    let wide = vec![t.own(
        "uint32_t",
        vec![row(0x1_8000_0000, "SCE_TINY_MODE_WIDE", &high)],
    )];
    t.refused(wide, &["uint32_t"]);
    let fits = vec![t.own(
        "uint32_t",
        vec![row(0x8000_0000, "SCE_TINY_MODE_WIDE", &high)],
    )];
    t.accepted(fits);
}

/// The other image is a source for a field's set alone: a set that the function returns, and a
/// field's name, stay with the function's own code.
#[test]
fn another_image_stays_no_source_for_anything_but_a_fields_value() {
    let mut t = field();
    let function = t.function.clone();
    let read = t.read_at(TEST_8);
    let mut returned = t.flags();
    if let Edit::ConstantOwn { of, .. } = &mut returned {
        *of = returns_of(&function);
    }
    t.refused(vec![returned], &[USER]);
    let name = Edit::Field {
        layout: tiny::tiny_layout(),
        index: 1,
        part: Part::Name,
        text: "flags".into(),
        source: read.clone(),
    };
    t.refused(vec![name], &[USER]);
    // The type itself, too.
    let mut flags = t.flags();
    if let Edit::ConstantOwn { source, .. } = &mut flags {
        *source = Some(read);
    }
    t.refused(vec![flags], &[USER]);
}

/// A set that a function returns does not get a value from the other image, also once it is there.
#[test]
fn a_set_of_a_return_takes_no_value_from_another_image() {
    let mut t = field();
    let second = f("sceTinyStateSet");
    let theirs = source(&t.app, &second);
    run(&mut t.app, own(&second, &theirs));
    let eight = value(8, "SCE_TINY_MODE_EIGHT", &t.read_at(TEST_8));
    let found = refused(&mut t.app, &second, vec![eight.clone()]);
    why(&found, &[USER]);
    // As the type of the field it does.
    let typed = t.typed(SET);
    t.accepted(vec![typed, eight]);
}

/// A value is added to the field's set later, and one of a set that another function uses too is
/// not changed.
#[test]
fn a_fields_set_that_another_function_uses_is_added_to_and_not_changed() {
    let mut t = field();
    let flags = t.flags();
    t.accepted(vec![flags]);
    let sign = value(0x8000_0000, "SCE_TINY_MODE_SIGN", &t.read_at(TEST_SIGN));
    t.accepted(vec![sign]);
    let mut renamed = value(8, "SCE_TINY_MODE_NAMED", &t.read_at(TEST_8));
    if let Edit::ConstantValue { was, .. } = &mut renamed {
        *was = Some(8);
    }
    // Nothing else uses it yet, so the renaming is this function's to make: the control.
    let second = f("sceTinyStateSet");
    let theirs = source(&t.app, &second);
    run(&mut t.app, param(&second, 0, SET, &theirs));
    t.refused(vec![renamed.clone()], &["sceTinyStateSet"]);
    run(&mut t.app, param(&second, 0, "int32_t", &theirs));
    t.accepted(vec![renamed]);
}

/// A structure laid over an argument of two functions: its field's set is used by both.
#[test]
fn a_structure_of_two_functions_makes_its_set_theirs() {
    let of_two = |names: String| {
        let own = format!("measured: \"{}\"", tiny::tiny_layout());
        let other = second_layout();
        let both = format!("measured: [\"{}\", \"{other}\"]", tiny::tiny_layout());
        assert!(names.contains(&own));
        // Each further layout has a source of its own.
        let first = "  sources:\n  - {\"for\": [\"structure\"],";
        assert!(names.contains(first));
        let bound = format!(
            "  sources:\n  - {{\"for\": [\"binding\"], \"key\": \"{other}\", \"kind\": \"reading\", \
             \"image\": \"libSceTiny.sprx\", \"at\": \"0x0\"}}\n  - {{\"for\": [\"structure\"],"
        );
        names.replace(&own, &both).replace(first, &bound)
    };
    for shared in [true, false] {
        let mut t = field_of(tiny::TINY_LAYOUT_FUNCTION, LIBRARY, |names| match shared {
            true => of_two(names),
            false => names,
        });
        let flags = t.flags();
        t.accepted(vec![flags]);
        let mut renamed = value(8, "SCE_TINY_MODE_NAMED", &t.read_at(TEST_8));
        if let Edit::ConstantValue { was, .. } = &mut renamed {
            *was = Some(8);
        }
        match shared {
            true => t.refused(vec![renamed], &["sceTinyStateSet"]),
            false => t.accepted(vec![renamed]),
        }
    }
}

/// What a person read and the tool does not follow is taken, and check says that it was not
/// verified; one that the code contradicts is refused in both places.
#[test]
fn a_persons_reading_that_is_not_followed_is_kept_and_said() {
    let mut t = field();
    let shifted = t.person_at(SHIFTED);
    let edit = t.own(
        "uint32_t",
        vec![row(0x20, "SCE_TINY_MODE_SHIFTED", &shifted)],
    );
    run(&mut t.app, edit);
    let followed = value(8, "SCE_TINY_MODE_EIGHT", &t.person_at(TEST_8));
    run(&mut t.app, followed);
    let against = t.app.revision();
    let edit = Edit::Save { confirmed: vec![] };
    let saved = t.app.command(atlas_api::Command { against, edit });
    let saved = saved.unwrap().message;
    let (code, said) = check(&t.dir);
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains(USER) && said.contains("reading-not-followed"),
        "{said}"
    );
    for said in [&saved, &said] {
        assert_eq!(said.matches("not verified by this tool").count(), 1);
        assert!(said.contains("is not shown"), "{said}");
    }
    assert!(saved.contains("SCE_TINY_MODE_SHIFTED, read at"), "{saved}");

    let other = t.person_at(OTHER_FIELD);
    let row = value(0x40, "SCE_TINY_MODE_OTHER", &other);
    let against = t.app.revision();
    let done = t.app.command(atlas_api::Command { against, edit: row });
    let why = format!("{:?}", done.unwrap_err());
    assert!(why.contains("the field is 0x4 bytes at +0x4"), "{why}");
}

/// Between the call and this test the structure's address is left in a register that is given to
/// `sceTinyTakesPath`: the project's measured ceiling of that function decides, where it is proved.
#[test]
fn a_measured_ceiling_says_what_an_import_between_is_given() {
    const PAIR: (&[u8], &str) = (
        &[0xf7, 0x44, 0x24, 4, 0x1e, 0x30, 0, 0],
        "test dword ptr [rsp+4], 0x301e",
    );
    let one = |t: &Field| {
        let read = t.read_at(PAIR);
        vec![t.own("uint32_t", vec![row(0x301e, "SCE_TINY_MODE_PAIR", &read)])]
    };
    // The file there is of no digest that code makes, and its ceiling of no method that proves one.
    let mut t = field();
    let edits = one(&t);
    t.refused(edits, &["to another import"]);

    use atlas_format::layout;
    use atlas_measure::reach::ceiling::{ASSUMES, METHOD};
    let base = t.dir.join(tiny::REPO).join("measured/ps4");
    let digest = atlas_measure::digests::kind_digest(layout::Family::Library, "core");
    let nid = atlas_shared::nid(tiny::TINY_PAGE);
    for library in layout::libraries(&base) {
        let path = layout::file(&layout::library_dir(&base, &library), "core");
        let doc = std::fs::read_to_string(&path).unwrap();
        let mut doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
        doc["digest"] = digest.clone().into();
        if library == LIBRARY {
            doc["methods"][METHOD] = "how".into();
            doc["methods"][ASSUMES] = "that".into();
            let bound = &mut doc["functions"][&nid]["arity"]["ceiling"];
            assert_eq!(bound["value"], 1);
            bound["method"] = METHOD.into();
            bound["assumes"] = ASSUMES.into();
        }
        std::fs::write(&path, doc.to_string()).unwrap();
    }
    let held = atlas_measure::reach::Ceilings::read(&base, "11.00").unwrap();
    assert_eq!(held.of(Some(LIBRARY), &nid), Some(1));
    t.app = tiny::open(&t.dir, &support::settings()).unwrap();
    let edits = one(&t);
    t.accepted(edits);
}

/// Check holds what is saved to the image again: another number, another instruction, and an image
/// that no longer imports the function.
#[test]
fn check_holds_a_saved_value_to_the_other_image() {
    let mut t = field();
    let flags = t.flags();
    t.accepted(vec![flags]);
    let (code, said) = t.saved();
    assert_eq!(code, 0, "{said}");
    let path = names_file(&t.dir);
    let good = std::fs::read_to_string(&path).unwrap();
    let broken = |from: &str, to: &str| {
        assert!(good.contains(from), "{from} in {good}");
        std::fs::write(&path, good.replace(from, to)).unwrap();
        let (code, said) = check(&t.dir);
        std::fs::write(&path, &good).unwrap();
        assert_ne!(code, 0, "{to}: {said}");
        said
    };
    let said = broken("test cl, 8", "test cl, 4");
    assert!(said.contains("test cl, 8"), "{said}");
    let (eight, other) = (t.address(TEST_8.0), t.address(TEST_SIGN.0));
    let said = broken(&format!("{eight:#x}"), &format!("{other:#x}"));
    assert!(said.contains("test ecx, ecx"), "{said}");
    let said = broken("\"value\": 8", "\"value\": 16");
    assert!(said.contains("field-value-mismatch"), "{said}");

    let other =
        atlas_testkit::sce::build_field_user(&t.dir.join("other"), "sceTinyTakesPath", LIBRARY);
    std::fs::copy(other.unwrap(), t.dir.join(LIBRARIES).join(USER)).unwrap();
    let (code, said) = check(&t.dir);
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("field-functions-not-imported"), "{said}");
    std::fs::remove_file(t.dir.join(LIBRARIES).join(USER)).unwrap();
    let (code, said) = check(&t.dir);
    assert_ne!(code, 0, "{said}");
    assert!(said.contains("reading-image-mismatch"), "{said}");
    // A store with none of the firmware's libraries does not say that the name is wrong.
    std::fs::remove_dir_all(t.dir.join("store/ps4/firmware/11.00")).unwrap();
    let (_, said) = check(&t.dir);
    assert!(!said.contains("reading-image-mismatch"), "{said}");
    assert!(
        said.lines()
            .any(|l| l.contains("reading-not-verified") && l.contains(USER)),
        "{said}"
    );
}

/// The console's runs of the library, in the project at `dir`.
fn write_runs(dir: &std::path::Path, hardware: &Value) {
    let at = dir.join(tiny::REPO).join("measured/ps4/hardware");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("libSceTiny.json"), hardware.to_string()).unwrap();
}

/// An invented run (atl-107.119) that printed the field `mode` beside the lamp a person turned on.
fn lamps() -> Value {
    use atlas_format::hardware::values::{judge, Observation, Person, Way};
    let seen = |tag: &str, values: &[&str]| Observation {
        run: "synth-a".into(),
        tag: tag.into(),
        group: "lamps".into(),
        offset: 4,
        bytes: 4,
        way: Way::Returned,
        word: "state".into(),
        person: Person::Did(format!("turned the {tag} lamp on")),
        heard: tag.to_uppercase(),
        values: values.iter().map(|v| v.to_string()).collect(),
        log_lines: vec![3],
        left_out: None,
        why_not: None,
    };
    let mut all = [
        seen("red", &["0x0"]),
        seen("green", &["0x10"]),
        seen("blue", &["0x2", "0x3"]),
        seen("broken", &["0x0"]),
    ];
    all[3].left_out = Some("the red lamp came on instead".into());
    judge(&mut all);
    json!({
        "schema": "orbatlas-hw/1", "library": tiny::TINY, "structures": {},
        "runs": {"synth-a": {"harness": {"commit": "abc"}, "firmware": "11.00",
                             "control": {"passed": true}}},
        "values": {tiny::tiny_layout(): {"observations": all}},
    })
}

fn by_run(run: &str, tag: &str) -> Source {
    Source::ModelRun {
        model: "synthetic/model".into(),
        run: run.into(),
        tag: tag.into(),
    }
}

/// atl-107.119: the values of the set by a run, and what the header says of them. Each refusal
/// changes one thing of the row that is accepted.
#[test]
fn a_value_takes_its_number_from_the_run_it_cites() {
    let hardware = lamps();
    let mut t = field_over(
        tiny::TINY_LAYOUT_FUNCTION,
        LIBRARY,
        |names| names,
        Some(&hardware),
    );
    let own = |t: &Field, value: i64, source: &Source| {
        let green = row(0x10, "SCE_TINY_MODE_GREEN", &by_run("synth-a", "green"));
        vec![t.own(
            "uint32_t",
            vec![row(value, "SCE_TINY_MODE_RED", source), green],
        )]
    };
    for (value, run, tag, says) in [
        (
            1,
            "synth-a",
            "red",
            "red of run synth-a shows 0x0, and the value is 1",
        ),
        (2, "synth-a", "blue", "2 different numbers go with it"),
        (0, "synth-a", "white", "has no observation \"white\""),
        (0, "synth-b", "red", "synth-b is no run of this library"),
    ] {
        let edits = own(&t, value, &by_run(run, tag));
        t.refused(edits, &[says]);
    }
    let another = Source::ModelRun {
        model: "another/model".into(),
        run: "synth-a".into(),
        tag: "red".into(),
    };
    let edits = own(&t, 0, &another);
    t.refused(edits, &["needs ModelReading with the submitted model's id"]);
    // A run backs the numbers, and not that the set is the field's type.
    let mut typed = own(&t, 0, &by_run("synth-a", "red"));
    if let Edit::ConstantOwn { source, .. } = &mut typed[0] {
        *source = Some(by_run("synth-a", "red"));
    }
    t.refused(typed, &["shows no field at +0x4"]);

    // What the record leaves out of the field is said, and is no refusal.
    let left = "SceTinyMode: the record of run synth-a leaves out broken (\"BROKEN\" in the log), \
                which gave 0x0, the number of SCE_TINY_MODE_RED: the red lamp came on instead";
    let edits = own(&t, 0, &by_run("synth-a", "red"));
    let function = t.function.clone();
    let shown = t
        .app
        .preview_submit_function(SubmitFunction {
            against: t.app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch {
                edits: whole(&t.app, &function, edits.clone()),
            },
        })
        .unwrap();
    assert!(shown.refusal.is_none(), "{:?}", shown.refusal);
    assert_eq!(shown.notes, [left]);
    let applied = send(&mut t.app, &function, edits).unwrap();
    assert!(applied.message.contains(left), "{}", applied.message);
    // A value added to the set is held to the run as well.
    let add = |tag: &str, number: i64| {
        vec![Edit::ConstantValue {
            library: tiny::TINY.into(),
            set: SET.into(),
            value: number,
            name: "SCE_TINY_MODE_MORE".into(),
            source: by_run("synth-a", tag),
            name_source: None,
            note: None,
            was: None,
        }]
    };
    t.refused(add("blue", 2), &["2 different numbers go with it"]);
    let (code, said) = t.saved();
    assert_eq!(code, 0, "{said}");
    let header = header(&t.app);
    let line = header.lines().find(|l| l.contains("SCE_TINY_MODE_RED"));
    let line = line.unwrap();
    assert!(
        line.contains("model-run synthetic/model synth-a red, the number from the run and its meaning from a person at the console; the run also gave 0x0 for broken, which its record does not count"),
        "{line}"
    );
    assert!(!header.contains("BROKEN"), "{line}");
    assert!(said.contains(left), "{said}");

    let set = t.app.constant_set(t.app.revision(), tiny::TINY, SET);
    let shown = format!("{:?}", set.unwrap());
    assert!(
        shown.contains("a model's: value: model-run synthetic/model synth-a red, the number"),
        "{shown}"
    );
    assert!(
        shown.contains("the person turned the red lamp on"),
        "{shown}"
    );
    assert!(
        shown.contains("the same number: the red lamp came on instead"),
        "{shown}"
    );

    // check holds what is recorded to the run, without its log.
    let green = |with: Value| {
        let mut hardware = hardware.clone();
        hardware["values"][tiny::tiny_layout()]["observations"][1]["values"] = with;
        write_runs(&t.dir, &hardware);
        check(&t.dir)
    };
    let (code, said) = green(json!(["0x20"]));
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("run-shows-no-number"), "{said}");
    assert!(said.contains("green of run synth-a shows 0x20"), "{said}");
    let (code, said) = green(json!(["0x10"]));
    assert_eq!(code, 0, "{said}");
    // The control of what is said: the run that leaves nothing out.
    let mut all = hardware.clone();
    let observations = &mut all["values"][tiny::tiny_layout()]["observations"];
    observations.as_array_mut().unwrap().truncate(3);
    write_runs(&t.dir, &all);
    let (code, said) = check(&t.dir);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("leaves out"), "{said}");
}

/// The same where the record lists the line as not read, in place of leaving it out. The control
/// has no such line.
#[test]
fn a_line_that_a_run_does_not_read_is_said_of_the_number() {
    let sent = |unread: bool| {
        let mut hardware = lamps();
        let of = &mut hardware["values"][tiny::tiny_layout()];
        of["observations"].as_array_mut().unwrap().truncate(3);
        if unread {
            of["unread"] = json!([{"run": "synth-a", "group": "lamps", "offset": 4,
                "log_lines": [6], "values": ["0x0"], "why": "the red lamp came on instead"}]);
        }
        let mut t = field_over(
            tiny::TINY_LAYOUT_FUNCTION,
            LIBRARY,
            |names| names,
            Some(&hardware),
        );
        let red = row(0, "SCE_TINY_MODE_RED", &by_run("synth-a", "red"));
        let green = row(0x10, "SCE_TINY_MODE_GREEN", &by_run("synth-a", "green"));
        let edits = vec![t.own("uint32_t", vec![red, green])];
        let function = t.function.clone();
        let shown = t
            .app
            .preview_submit_function(SubmitFunction {
                against: t.app.revision(),
                function: function.clone(),
                model: "synthetic/model".into(),
                batch: Edit::Batch {
                    edits: whole(&t.app, &function, edits.clone()),
                },
            })
            .unwrap();
        assert!(shown.refusal.is_none(), "{:?}", shown.refusal);
        let message = send(&mut t.app, &function, edits).unwrap().message;
        let (code, said) = t.saved();
        assert_eq!(code, 0, "{said}");
        let set = t.app.constant_set(t.app.revision(), tiny::TINY, SET);
        let set = format!("{:?}", set.unwrap());
        (shown.notes, message, said, header(&t.app), set)
    };
    let of = "the record of run synth-a does not compare line 6 of its log, which gave 0x0, the";
    let why = "the red lamp came on instead";
    let (notes, message, check, header, set) = sent(true);
    let line = format!("SceTinyMode: {of} number of SCE_TINY_MODE_RED: {why}");
    assert_eq!(notes, std::slice::from_ref(&line));
    assert!(message.contains(&line), "{message}");
    assert!(check.contains(&line), "{check}");
    assert!(set.contains(&format!("{of} same number: {why}")), "{set}");
    let in_header = "; the run also gave 0x0 in 1 line, which its record does not count";
    for (name, told) in [("SCE_TINY_MODE_RED", true), ("SCE_TINY_MODE_GREEN", false)] {
        let line = header.lines().find(|l| l.contains(name)).unwrap();
        assert_eq!(line.contains(in_header), told, "{line}");
    }
    assert!(!header.contains(why), "{header}");

    let (notes, message, check, header, set) = sent(false);
    assert_eq!(notes, Vec::<String>::new());
    for said in [&message, &check, &header, &set] {
        assert!(!said.contains("does not co") && !said.contains("also gave"));
    }
}
