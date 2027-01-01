// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The reach kind's model and file (atl-107.87): a record is the library writer's file of a kind,
//! read back by the library loader, valid and the same; every rule of the validator refuses a
//! planted broken copy, the record as it is the control; and a library's directory reads the same
//! with or without the file, and is valid where the file is. Every value is invented.

use atlas_format::layout::{self, Family};
use atlas_format::reach::{
    self, Access, Argument, By, Copied, Counts, Direction, Function, Handed, Length, OwnCopy, Reach,
};
use atlas_format::validate::{check_file, check_reach_file, Fault};
use serde_json::{json, Value};

const DIGEST: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn access(offset: i64, at: u64) -> Access {
    Access {
        offset,
        width: 4,
        access: Direction::Write,
        at,
        function: 0x1000,
        fill: None,
        steps: vec![],
        through: vec![],
    }
}

fn record() -> Reach {
    Reach {
        image: "libSceExample.sprx".into(),
        sha256: "2".repeat(64),
        method: "how each access was found".into(),
        assumes: "what each access assumes".into(),
        task: "atl-107.87".into(),
        counts: Counts {
            exports: 3,
            read: 2,
            no_extent: 1,
        },
        ceilings: [
            ("libSceOther", "CCCCCCCCCCC", 2),
            ("libSceThird", "DDDDDDDDDDD", 0),
        ]
        .map(|(library, nid, most)| (library.into(), [(nid.into(), most)].into()))
        .into(),
        functions: vec![Function {
            address: 0x1000,
            nids: vec!["AAAAAAAAAAA".into(), "BBBBBBBBBBB".into()],
            arguments: vec![
                Argument {
                    arg: 0,
                    lost: ["stored".to_string(), "unknown-index".into()].into(),
                    accesses: vec![
                        access(-8, 0x1010),
                        Access {
                            width: 32,
                            fill: Some(0),
                            ..access(0, 0x1014)
                        },
                        Access {
                            function: 0x2000,
                            steps: vec![120, 128],
                            through: vec![0x1020, 0x3004],
                            ..access(5, 0x2004)
                        },
                    ],
                    handed: vec![],
                    copies: vec![],
                    lengths: vec![],
                    own_copy: vec![],
                },
                Argument {
                    arg: 2,
                    lost: Default::default(),
                    accesses: vec![
                        Access {
                            width: 16,
                            access: Direction::Read,
                            ..access(0, 0x1034)
                        },
                        Access {
                            access: Direction::Read,
                            ..access(16, 0x1038)
                        },
                        access(16, 0x103c),
                    ],
                    handed: vec![Handed {
                        offset: 8,
                        nid: "CCCCCCCCCCC".into(),
                        library: Some("libSceOther".into()),
                        parameter: 1,
                        at: 0x1030,
                        function: 0x1000,
                        steps: vec![],
                        through: vec![],
                    }],
                    copies: vec![
                        Copied {
                            offset: 0,
                            bytes: 20,
                            access: Direction::Read,
                            by: By::Moves,
                            at: vec![0x1034, 0x1038],
                            function: 0x1000,
                            steps: vec![],
                            through: vec![],
                        },
                        Copied {
                            offset: 8,
                            bytes: 96,
                            access: Direction::Read,
                            by: By::Import,
                            at: vec![0x1030],
                            function: 0x1000,
                            steps: vec![],
                            through: vec![],
                        },
                    ],
                    lengths: vec![
                        Length {
                            offset: 0,
                            bytes: 24,
                            parameter: 5,
                            set: vec![0x1040, 0x1048],
                            data: Some(0x9000),
                            at: 0x1050,
                            function: 0x1000,
                            through: vec![],
                        },
                        Length {
                            offset: 0,
                            bytes: 24,
                            parameter: 5,
                            set: vec![0x2010],
                            data: None,
                            at: 0x2014,
                            function: 0x2000,
                            through: vec![0x1060],
                        },
                    ],
                    own_copy: vec![
                        OwnCopy {
                            offset: 0,
                            width: 4,
                            at: 0x1060,
                            function: 0x1000,
                            copied: vec![0x1034, 0x1054],
                            through: vec![],
                        },
                        OwnCopy {
                            offset: 16,
                            width: 8,
                            at: 0x2020,
                            function: 0x2000,
                            copied: vec![0x1030],
                            through: vec![0x1064],
                        },
                    ],
                },
            ],
        }],
    }
}

fn read_back(text: &str) -> Value {
    reach::assemble(&serde_json::from_str(text).expect("JSON")).expect("reads back")
}

#[test]
fn a_record_is_written_as_a_kinds_file_and_read_back() {
    let text = reach::render("libSceExample", &record(), DIGEST).expect("renders");
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["schema"], Family::Library.file_schema());
    assert_eq!(file["kind"], "reach");
    assert_eq!(file["library"], "libSceExample");
    assert_eq!(file["digest"], DIGEST);
    // The method's text once, in the file's table.
    let id = file["reach"]["method"].as_str().unwrap();
    assert_eq!(file["methods"][id], "how each access was found");
    let accesses = &file["reach"]["functions"][0]["arguments"][0]["accesses"];
    assert_eq!(
        accesses[1],
        json!({"offset": 0, "width": 32, "access": "write", "at": "0x1014",
               "function": "0x1000", "fill": 0})
    );
    let doc = read_back(&text);
    assert_eq!(doc["schema"], reach::SCHEMA);
    assert_eq!(Reach::of(&doc["reach"]).expect("typed"), record());
    assert_eq!(check_reach_file(&doc), Vec::<Fault>::new());
}

/// Followed completely: nothing lost, and nothing handed to an import.
#[test]
fn an_argument_lost_or_handed_on_is_not_whole() {
    let [lost, handed] = &record().functions[0].arguments[..] else {
        panic!("two arguments")
    };
    assert!(!lost.is_whole() && !handed.is_whole());
    let whole = Argument {
        lost: Default::default(),
        ..lost.clone()
    };
    assert!(whole.is_whole());
}

const COPY_BYTES: &str = "/reach/functions/0/arguments/1/copies/0/bytes";

/// Each rule, by a record that breaks it alone.
#[test]
fn a_planted_broken_copy_is_refused() {
    let good = read_back(&reach::render("libSceExample", &record(), DIGEST).unwrap());
    let plant = |edit: &dyn Fn(&mut Value)| {
        let mut doc = good.clone();
        edit(&mut doc);
        check_reach_file(&doc)
    };
    assert_eq!(plant(&|_| {}), Vec::<Fault>::new());
    let cases: [(&str, &str, Value); 54] = [
        ("/schema", "bad-schema-version", json!("orbatlas-reach/2")),
        ("/library", "empty-string", json!("")),
        ("/reach/sha256", "bad-format", json!("12")),
        ("/reach/counts/read", "contradiction", json!(3)),
        (
            "/reach/counts",
            "contradiction",
            json!({"exports": 1, "read": 0, "no_extent": 1}),
        ),
        ("/reach/functions/0/address", "bad-format", json!("1000")),
        (
            "/reach/functions/0/nids",
            "bad-order",
            json!(["BBBBBBBBBBB", "AAAAAAAAAAA"]),
        ),
        ("/reach/functions/0/nids", "empty-array", json!([])),
        ("/reach/functions/0/arguments", "empty-array", json!([])),
        ("/reach/functions/0/arguments/1/arg", "bad-value", json!(6)),
        ("/reach/functions/0/arguments/1/arg", "bad-order", json!(0)),
        (
            "/reach/functions/0/arguments/0/lost",
            "bad-value",
            json!(["mislaid"]),
        ),
        (
            "/reach/functions/0/arguments/0/lost",
            "bad-order",
            json!(["unknown-index", "stored"]),
        ),
        (
            "/reach/functions/0/arguments/0",
            "missing-key",
            json!({"arg": 0, "lost": ["stored"]}),
        ),
        (
            "/reach/functions/0/arguments/0/accesses",
            "empty-array",
            json!([]),
        ),
        // An import handed a pointer in a register past its ceiling.
        (
            "/reach/ceilings/libSceOther/CCCCCCCCCCC",
            "contradiction",
            json!(1),
        ),
        (
            "/reach/ceilings/libSceOther/CCCCCCCCCCC",
            "bad-value",
            json!(6),
        ),
        ("/reach/ceilings/libSceOther", "bad-value", json!({})),
        ("/reach/ceilings", "bad-value", json!({})),
        ("/reach/ceilings", "bad-value", json!([1])),
        (
            "/reach/functions/0/arguments/0",
            "unknown-key",
            json!({"arg": 0, "accesses": [], "note": "x"}),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/0/width",
            "bad-value",
            json!(0),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/0/offset",
            "bad-type",
            json!("8"),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/0/offset",
            "bad-order",
            json!(64),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/0/access",
            "bad-value",
            json!("execute"),
        ),
        // Before the function that holds it.
        (
            "/reach/functions/0/arguments/0/accesses/0/at",
            "contradiction",
            json!("0xfff"),
        ),
        // The export's own instruction, and another function's reached through no call.
        (
            "/reach/functions/0/arguments/0/accesses/2/function",
            "contradiction",
            json!("0x1000"),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/0/function",
            "contradiction",
            json!("0x900"),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/2/through",
            "empty-array",
            json!([]),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/1/fill",
            "bad-value",
            json!(256),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/1/access",
            "contradiction",
            json!("read"),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/2/steps",
            "bad-value",
            json!([8, 16]),
        ),
        (
            "/reach/functions/0/arguments/0/accesses/2/steps",
            "bad-value",
            json!([1]),
        ),
        (
            "/reach/functions/0/arguments/1/handed/0/parameter",
            "bad-value",
            json!(6),
        ),
        // A copy longer than its pieces, shorter, from elsewhere, the other way, by one instruction,
        // of a piece that is none, in another function, and by an import never handed it.
        (COPY_BYTES, "contradiction", json!(24)),
        (COPY_BYTES, "contradiction", json!(16)),
        (COPY_BYTES, "bad-value", json!(0)),
        (
            "/reach/functions/0/arguments/1/copies/0/offset",
            "contradiction",
            json!(-4),
        ),
        (
            "/reach/functions/0/arguments/1/copies/0/access",
            "contradiction",
            json!("write"),
        ),
        (
            "/reach/functions/0/arguments/1/copies/0/by",
            "contradiction",
            json!("string"),
        ),
        (
            "/reach/functions/0/arguments/1/copies/0/by",
            "bad-value",
            json!("hand"),
        ),
        (
            "/reach/functions/0/arguments/1/copies/0/at",
            "contradiction",
            json!(["0x1034", "0x103c"]),
        ),
        (
            "/reach/functions/0/arguments/1/copies/0/at",
            "empty-array",
            json!([]),
        ),
        (
            "/reach/functions/0/arguments/1/copies/0/function",
            "contradiction",
            json!("0x2000"),
        ),
        // Narrow pieces alone.
        (
            "/reach/functions/0/arguments/1/accesses/0/width",
            "contradiction",
            json!(8),
        ),
        (
            "/reach/functions/0/arguments/1/copies/1/at",
            "contradiction",
            json!(["0x1034"]),
        ),
        (
            "/reach/functions/0/arguments/1/copies/1/access",
            "contradiction",
            json!("write"),
        ),
        (
            "/reach/functions/0/arguments/1/copies/1/offset",
            "bad-order",
            json!(-1),
        ),
        (
            "/reach/functions/0/arguments/1/copies",
            "empty-array",
            json!([]),
        ),
        (
            "/reach/functions/0/arguments/1/lengths",
            "empty-array",
            json!([]),
        ),
        (
            "/reach/functions/0/arguments/1/lengths/0/parameter",
            "bad-value",
            json!(6),
        ),
        (
            "/reach/functions/0/arguments/1/lengths/0/set",
            "empty-array",
            json!([]),
        ),
        (
            "/reach/functions/0/arguments/1/lengths/0/set",
            "bad-order",
            json!(["0x1048", "0x1040"]),
        ),
        (
            "/reach/functions/0/arguments/1/lengths/0/data",
            "bad-format",
            json!("9000"),
        ),
    ];
    for (at, code, value) in cases {
        let faults = plant(&|d| *d.pointer_mut(at).expect("there") = value.clone());
        assert!(
            faults.iter().any(|f| f.code == code),
            "{at} as {value}: {faults:?}"
        );
    }
    // Of an element, all its pieces and it by the same steps.
    let at_an_index = |doc: &mut Value, bytes: Value| {
        let argument = &mut doc["reach"]["functions"][0]["arguments"][1];
        for (list, i) in [("accesses", 0), ("accesses", 1), ("copies", 0)] {
            argument[list][i]["steps"] = json!([64]);
        }
        argument["copies"][0]["bytes"] = bytes;
    };
    assert_eq!(plant(&|d| at_an_index(d, json!(20))), Vec::<Fault>::new());
    let longer = plant(&|d| at_an_index(d, json!(24)));
    assert!(
        longer.iter().any(|f| f.code == "contradiction"),
        "{longer:?}"
    );
    // By one string instruction it is of no element.
    let string = |steps: Value| {
        let faults = plant(&|d| {
            let argument = &mut d["reach"]["functions"][0]["arguments"][1];
            argument["copies"][0]["by"] = json!("string");
            argument["copies"][0]["at"] = json!(["0x1034"]);
            argument["copies"][0]["bytes"] = json!(16);
            if !steps.is_null() {
                argument["copies"][0]["steps"] = steps.clone();
                argument["accesses"][0]["steps"] = steps.clone();
            }
        });
        faults.into_iter().map(|f| f.code).collect::<Vec<_>>()
    };
    assert_eq!(string(Value::Null), Vec::<&str>::new());
    assert_eq!(string(json!([64])), ["contradiction"]);
    // A copy that is wrong in one way only: of pieces no wider than a field, with a gap, from after
    // its first piece, of a piece at an index, at an index its pieces are not at, or at steps that
    // are none; and of a pointer handed at another offset, or at an index.
    type Edit = ((&'static str, usize, &'static str), Value);
    let edits: [&[Edit]; 8] = [
        &[
            (("accesses", 0, "width"), json!(8)),
            (("accesses", 1, "offset"), json!(8)),
            (("copies", 0, "bytes"), json!(12)),
        ],
        &[
            (("accesses", 1, "offset"), json!(20)),
            (("accesses", 2, "offset"), json!(20)),
            (("copies", 0, "bytes"), json!(24)),
        ],
        &[
            (("copies", 0, "offset"), json!(4)),
            (("copies", 0, "bytes"), json!(16)),
        ],
        &[(("accesses", 1, "steps"), json!([64]))],
        &[(("copies", 0, "steps"), json!([64]))],
        &[
            (("accesses", 0, "steps"), json!([64])),
            (("accesses", 1, "steps"), json!([64])),
            (("copies", 0, "steps"), json!([32])),
        ],
        &[(("copies", 1, "offset"), json!(9))],
        &[
            (("copies", 1, "steps"), json!([64])),
            (("handed", 0, "steps"), json!([64])),
        ],
    ];
    for edit in edits {
        let faults = plant(&|d| {
            for ((list, at, key), value) in edit {
                d["reach"]["functions"][0]["arguments"][1][list][at][key] = value.clone();
            }
        });
        let codes: Vec<_> = faults.iter().map(|f| f.code).collect();
        assert_eq!(codes, ["contradiction"], "{edit:?}: {faults:?}");
    }
    // Each word there is.
    for word in reach::LOST {
        let lost = json!([word]);
        let at = "/reach/functions/0/arguments/0/lost";
        let faults = plant(&|d| *d.pointer_mut(at).expect("there") = lost.clone());
        assert_eq!(faults, Vec::<Fault>::new(), "{word}");
    }
    // The numbers in another order, one twice, and one that is none.
    let lengths = "/reach/functions/0/arguments/1/lengths";
    let order = |edit: &dyn Fn(&mut Vec<Value>)| {
        let faults = plant(&|d| {
            let list = d.pointer_mut(lengths).and_then(Value::as_array_mut);
            edit(list.expect("a list"));
        });
        faults.into_iter().map(|f| f.code).collect::<Vec<_>>()
    };
    assert_eq!(order(&|l| l.swap(0, 1)), ["bad-order"]);
    assert_eq!(order(&|l| l.insert(0, l[0].clone())), ["bad-order"]);
    assert!(!order(&|l| l[0]["bytes"] = json!(0)).is_empty());
    // A read of the library's copy: wider than a field, of nothing, made by nothing, and its
    // instructions in another order.
    let own = "/reach/functions/0/arguments/1/own_copy";
    let of_own = |edit: &dyn Fn(&mut Vec<Value>)| {
        let faults = plant(&|d| {
            let list = d.pointer_mut(own).and_then(Value::as_array_mut);
            edit(list.expect("a list"));
        });
        faults.into_iter().map(|f| f.code).collect::<Vec<_>>()
    };
    assert_eq!(of_own(&|_| ()), Vec::<&str>::new());
    assert_eq!(of_own(&|l| l.swap(0, 1)), ["bad-order"]);
    assert_eq!(of_own(&|l| l[1]["width"] = json!(16)), ["bad-value"]);
    assert_eq!(
        of_own(&|l| l[0]["copied"] = json!(["0x1054", "0x1034"])),
        ["bad-order"]
    );
    for (key, value) in [
        ("width", json!(0)),
        ("copied", json!([])),
        ("at", json!(4096)),
        ("function", json!("?")),
        ("through", json!(["?"])),
        ("steps", json!([8])),
    ] {
        assert!(!of_own(&|l| l[0][key] = value.clone()).is_empty(), "{key}");
    }
    // An argument only an import copies has a read of the copy and no access; one with neither has no
    // place in the file.
    let bare = |own: bool| {
        let faults = plant(&|d| {
            let argument = &mut d["reach"]["functions"][0]["arguments"][1];
            argument["accesses"] = json!([]);
            argument.as_object_mut().unwrap().remove("copies");
            if !own {
                argument.as_object_mut().unwrap().remove("own_copy");
            }
        });
        faults.into_iter().map(|f| f.code).collect::<Vec<_>>()
    };
    assert_eq!((bare(true), bare(false)), (vec![], vec!["empty-array"]));
    // The same function twice.
    let faults = plant(&|d| {
        let functions = d["reach"]["functions"].as_array_mut().unwrap();
        functions.push(functions[0].clone());
    });
    assert!(faults.iter().any(|f| f.code == "bad-order"), "{faults:?}");
}

/// A file that is no reach file of a library is refused before its record is read.
#[test]
fn a_file_of_another_envelope_is_refused() {
    let good: Value =
        serde_json::from_str(&reach::render("libSceExample", &record(), DIGEST).unwrap()).unwrap();
    assert!(reach::assemble(&good).is_ok());
    for (key, value) in [
        ("kind", json!("identity")),
        ("schema", json!("orbatlas-image/2")),
        ("library", Value::Null),
        ("kernel", json!({})),
        ("extra", json!({})),
        ("digest", json!("1")),
        ("methods", json!({})),
    ] {
        let mut file = good.clone();
        file[key] = value;
        assert!(reach::assemble(&file).is_err(), "{key}");
    }
}

/// The kind is beside a library's kinds, not one of them: the control is the file itself held.
#[test]
fn a_librarys_directory_reads_the_same_with_or_without_its_reach_file() {
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/measured-schema-example.json");
    let mut doc: Value = serde_json::from_str(&std::fs::read_to_string(example).unwrap()).unwrap();
    doc["schema"] = json!(Family::Library.schema());
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let root = scratch.join("ps4");
    let dir = layout::library_dir(&root, "libSceExample");
    layout::write(&dir, &doc, Family::Library, &layout::unmeasured, None).expect("written");
    let before = layout::read_library(&dir).expect("reads");
    assert!(reach::every(&root).is_empty());

    let path = reach::library_file(&root, "libSceExample");
    let write = |record: &Reach| {
        let text = reach::render("libSceExample", record, DIGEST).unwrap();
        std::fs::write(&path, text).unwrap();
    };
    write(&record());
    assert_eq!(layout::read_library(&dir).expect("reads"), before);
    assert_eq!(check_file(&dir, Some(false)), Vec::<Fault>::new());
    assert_eq!(check_file(&path, Some(false)), Vec::<Fault>::new());
    assert_eq!(layout::libraries(&root), ["libSceExample"]);
    assert_eq!(reach::every(&root), ["libSceExample/reach.json"]);

    let mut broken = record();
    broken.counts.exports = 7;
    write(&broken);
    assert_eq!(
        check_file(&path, Some(false))[0].code,
        "contradiction",
        "the file is held on its own"
    );
    // Its directory reads the same, and is no valid one.
    assert_eq!(layout::read_library(&dir).expect("reads"), before);
    let faults = check_file(&dir, Some(false));
    assert_eq!(faults, check_file(&path, Some(false)));
    std::fs::write(&path, "{").unwrap();
    assert_eq!(check_file(&dir, Some(false))[0].code, "bad-files");
    std::fs::remove_file(&path).unwrap();
    assert_eq!(check_file(&dir, Some(false)), Vec::<Fault>::new());
}
