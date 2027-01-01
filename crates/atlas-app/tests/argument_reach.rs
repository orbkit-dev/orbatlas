// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the code was read doing through an argument (atl-107.87), where a person works with it: a
//! layout divided and named from it in a session, its header, `check` of the file it saves, and the
//! words each view says it with. Every measurement is written for the tests (support::ime); each
//! check's control is the same project without the reading.

mod support;

use std::path::Path;

use atlas_app::workbench::Workbench;
use atlas_app::{layouts, NamesPath, Part, Session, Sourced};
use atlas_format::reach::{
    self, Access, Argument, By, Copied, Counts, Direction, Function, Length, OwnCopy, Reach,
};
use atlas_shared::nid;
use serde_json::json;

/// A run cleared its 96 bytes and wrote 4 at 0 ([`support::ime::measured`]).
const PARAM: &str = "libSceIme:WmYDzdC4EHI:arg0";

fn scratch() -> atlas_testkit::temp::TempDir {
    atlas_testkit::temp::TempDir::new().expect("fixture directory")
}

/// sceImeClose's argument, which no run measured.
fn closed() -> String {
    format!("libSceIme:{}:arg0", nid("sceImeClose"))
}

fn write(offset: i64, width: u64, at: u64) -> Access {
    Access {
        offset,
        width,
        access: Direction::Write,
        at,
        function: 0x900,
        fill: None,
        steps: Vec::new(),
        through: vec![0x5b0, 0x812],
    }
}

/// A reading of the image's code: through sceImeParamInit's argument two writes in a callee and an
/// array of 8-byte elements inside, through sceImeClose's three writes.
fn reading() -> Reach {
    let function = |address, name: &str, lost: &[&str], accesses| Function {
        address,
        nids: vec![nid(name)],
        arguments: vec![Argument {
            arg: 0,
            lost: lost.iter().map(|l| l.to_string()).collect(),
            accesses,
            handed: Vec::new(),
            copies: Vec::new(),
            lengths: Vec::new(),
            own_copy: Vec::new(),
        }],
    };
    let inside = Access {
        steps: vec![8],
        ..write(0x28, 2, 0x930)
    };
    Reach {
        image: "libSceIme.sprx".into(),
        sha256: "1e".repeat(32),
        method: "the code read (written for the tests)".into(),
        assumes: "an invented image".into(),
        task: "atl-107.87".into(),
        counts: Counts {
            exports: 2,
            read: 2,
            no_extent: 0,
        },
        ceilings: Default::default(),
        functions: vec![
            function(
                0x590,
                "sceImeParamInit",
                &["stored"],
                vec![write(4, 1, 0x910), write(5, 1, 0x914), inside],
            ),
            function(
                0x2010,
                "sceImeClose",
                &[],
                vec![write(0, 4, 0x920), write(4, 2, 0x924), write(6, 2, 0x928)],
            ),
        ],
    }
}

fn lay(dir: &Path, reading: &Reach) {
    let file = dir.join("measured/ps4/libSceIme/reach.json");
    let text = reach::render("libSceIme", reading, &"0".repeat(64)).expect("renders");
    std::fs::write(file, text).expect("written");
}

/// The project of [`support::ime`] with no structure named, and `reading` beside its measurement.
fn session(dir: &Path, reading: Option<&Reach>) -> Session {
    support::ime::project(dir);
    if let Some(r) = reading {
        lay(dir, r);
    }
    let names = dir.join("names/libSceIme.yaml");
    let text = std::fs::read_to_string(&names).expect("the names file");
    let mut doc = atlas_choices::names::read(&text).expect("reads");
    doc["structures"] = json!([]);
    std::fs::write(&names, atlas_choices::names::write(&doc, "")).expect("written");
    Session::open(
        NamesPath::new(names).expect("a names path"),
        &dir.join("measured/ps4/libSceIme"),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
}

fn named(mut s: Session, key: &str, name: &str) -> Session {
    s.name_structure(key, name).expect("named");
    s.type_source(
        key,
        Sourced::Structure,
        &["structure"],
        "reading libSceIme.sprx 0x590",
    )
    .expect("sourced");
    s
}

/// The codes of what is refused of the structures: the functions' types name SceImeParam, which
/// the test may not declare.
fn codes(s: &Session) -> Vec<&'static str> {
    let faults = s.faults().into_iter();
    let of = faults.filter(|f| !f.at.starts_with("functions."));
    of.map(|f| f.code).collect()
}

/// A header's text with its lines, and the strings broken over them, joined.
fn joined(block: &[String]) -> String {
    let text = block.join("\n").replace("\"\n", "\n").replace(" \"", " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A read of the library's own copy divides the layout where the bytes came from, and the header, the
/// findings and the evidence name the instruction that copied them and the one that read. The control:
/// without it the same split is refused.
#[test]
fn a_layout_is_divided_where_the_library_reads_its_own_copy() {
    let with = |own_copy: Vec<OwnCopy>| {
        let mut read = reading();
        read.functions[0].arguments[0].own_copy = own_copy;
        let dir = scratch();
        let wb = Workbench::new(named(session(&dir, Some(&read)), PARAM, "SceImeParam"));
        (dir, wb)
    };
    let own = OwnCopy {
        offset: 8,
        width: 4,
        at: 0x940,
        function: 0x930,
        copied: vec![0x598, 0x59c],
        through: vec![0x5b0],
    };
    let (_dir, mut wb) = with(vec![own]);
    wb.split(PARAM, 8).expect("splits");
    wb.take_type(PARAM, 1, 1)
        .expect("typed from the read of the copy");
    let said =
        "read in the code at 0x940 (fn_930), through the call at 0x5b0, of the library's own \
                copy of the structure, copied at 0x598 and 0x59c; no run saw it, and it may be on a way \
                that no run takes";
    let block = joined(&wb.structure_block(PARAM));
    assert!(
        block.contains("begins, read in the code at 0x940"),
        "{block}"
    );
    assert!(block.contains(said), "{block}");
    let findings = wb.layout_findings(PARAM).into_iter().map(|i| i.text);
    let findings = findings.collect::<Vec<_>>().join("\n");
    assert!(findings.contains(said), "{findings}");
    let evidence = wb.session.structure_evidence(PARAM).join("\n");
    assert!(evidence.contains(said), "{evidence}");

    let (_dir, mut wb) = with(Vec::new());
    wb.split(PARAM, 8).expect_err("only a clear");
}

/// The bytes a callee writes divide the layout a run only cleared, and each view says where they
/// were read. An array inside is shown and splits nothing. The control: without the reading the
/// same split is refused, for only a clear reaches there.
#[test]
fn a_layout_is_divided_where_the_code_was_read_writing() {
    let dir = scratch();
    let mut wb = Workbench::new(named(session(&dir, Some(&reading())), PARAM, "SceImeParam"));
    let m = wb.layout_model(PARAM).expect("a layout");
    let offered: Vec<u64> = (0..96)
        .filter(|b| layouts::split_check(&m, *b).is_ok())
        .collect();
    assert_eq!(vec![4, 5, 6], offered);
    assert!(m.extent_said.is_none(), "the run's 96 bytes are the size");
    for at in [6, 5, 4] {
        wb.split(PARAM, at).expect("splits");
    }
    wb.take_type(PARAM, 1, 1)
        .expect("typed from the access read");
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));

    let said = "read in the code at 0x910 (fn_900), through the calls at 0x5b0 and 0x812; no run \
                saw it";
    let block = joined(&wb.structure_block(PARAM));
    assert!(block.contains(&format!("begins, {said}.")), "{block}");
    let findings: Vec<String> = wb
        .layout_findings(PARAM)
        .into_iter()
        .map(|i| i.text)
        .collect();
    let findings = findings.join("\n");
    assert!(findings.contains(said), "{findings}");
    assert!(findings.contains("in an array inside"), "{findings}");
    assert!(findings.contains("in steps of 0x8 bytes"), "{findings}");
    let evidence = wb.session.structure_evidence(PARAM).join("\n");
    assert!(evidence.contains(said), "{evidence}");
    assert!(evidence.contains("not followed in the code: stored"));
    let field = wb.session.field_evidence(PARAM, 4, Some(1));
    assert!(field.contains("write +4/1 (read in the code)"), "{field}");
    let first = wb.session.field_evidence(PARAM, 0, Some(4));
    assert!(!first.contains("read in the code"), "{first}");

    let control = scratch();
    let mut wb = Workbench::new(named(session(&control, None), PARAM, "SceImeParam"));
    let refused = wb.split(PARAM, 5).expect_err("only a clear");
    assert!(
        refused.contains("a clear is the evidence of an extent"),
        "{refused}"
    );
    assert!(!wb
        .session
        .structure_evidence(PARAM)
        .join("\n")
        .contains("in the code"));
}

/// A layout no run measured is listed, named, divided and typed, its size a lower bound by the
/// writes read, and `check` passes on the saved file without a store. The controls: without the
/// reading there is no such layout, and with the pointer not followed completely it is opaque.
#[test]
fn a_layout_no_run_measured_is_named_and_divided_from_the_code() {
    let dir = scratch();
    let key = closed();
    let mut wb = Workbench::new(named(session(&dir, Some(&reading())), &key, "SceImeClosed"));
    let m = wb.layout_model(&key).expect("a layout");
    assert_eq!((Some(8), true), (m.extent, m.extent_said.is_some()));
    wb.split(&key, 6).expect("splits");
    wb.split(&key, 4).expect("splits");
    for i in 0..3 {
        wb.take_type(&key, i, 1).expect("typed");
        let name = ["first", "second", "third"][i];
        wb.session
            .set_field(&key, i, Part::Name, name)
            .expect("named");
        wb.session
            .type_source(
                &key,
                Sourced::Field(i),
                &["name"],
                "reading libSceIme.sprx 0x920",
            )
            .expect("sourced");
    }
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));
    let block = wb.structure_block(&key).join("\n");
    assert!(block.contains("sizeof(SceImeClosed) == 8"), "{block}");
    let sizes = atlas_shared::types::Sizes::default();
    let entry = wb.session.names()["structures"][0].clone();
    let evidence = atlas_generate::generate::structure_evidence(
        &entry,
        wb.session.measured(),
        "names/libSceIme.yaml",
        &sizes,
    )
    .expect("evidence")
    .join("\n");
    let size = "at least 8 bytes, by the writes read in the code; no run measured it";
    assert!(evidence.contains(size), "{evidence}");
    let context = layouts::definition_context(&wb.session, &key).join(" · ");
    assert!(context.contains(size), "{context}");
    let shown = wb.session.structure_evidence(&key).join("\n");
    assert!(shown.contains(size), "{shown}");

    let control = scratch();
    let without = session(&control, None);
    assert!(without.structures().iter().all(|r| r.key != key));
    let lost = scratch();
    let mut stored = reading();
    stored.functions[1].arguments[0].lost = ["stored".to_string()].into();
    let mut opaque = session(&lost, Some(&stored));
    opaque.name_structure(&key, "SceImeClosed").expect("named");
    assert_eq!(true, opaque.names()["structures"][0]["opaque"]);
    assert!(opaque.toggle_opaque(&key).is_err(), "no size to fill");
}

/// A structure the library copies whole has the copy's length, though the pointer was not followed
/// completely: each view says which instructions copy it. The controls: the same two reads that are
/// no copy, and a read past the copy, give no size, and the second says why.
#[test]
fn a_copy_of_the_whole_structure_is_its_size_in_every_view() {
    let key = closed();
    let read = |offset: i64, at| Access {
        access: Direction::Read,
        ..write(offset, 32, at)
    };
    let copied = |copies: Vec<Copied>, more: Vec<Access>| {
        let mut r = reading();
        let argument = &mut r.functions[1].arguments[0];
        argument.lost = ["stored".to_string()].into();
        argument.accesses = vec![read(0, 0x920), read(0x20, 0x924)];
        argument.accesses.extend(more);
        argument.copies = copies;
        r
    };
    let copy = vec![Copied {
        offset: 0,
        bytes: 0x40,
        access: Direction::Read,
        by: By::Moves,
        at: vec![0x920, 0x926, 0x924],
        function: 0x900,
        steps: vec![],
        through: vec![0x5b0, 0x812],
    }];
    let said =
        "the library copies 0x40 bytes, read in the code at 0x920, 0x926, 0x924 (fn_900), through \
                the calls at 0x5b0 and 0x812; the pointer was not followed completely (stored), \
                so the structure may be longer; no run measured it";
    let dir = scratch();
    let inside = Access {
        width: 4,
        ..read(0x28, 0x928)
    };
    let whole = copied(copy.clone(), vec![read(0x10, 0x926), inside]);
    let wb = Workbench::new(named(session(&dir, Some(&whole)), &key, "SceImeClosed"));
    assert!(wb.session.names()["structures"][0]["opaque"].is_null());
    let m = wb.layout_model(&key).expect("a layout");
    assert_eq!(Some(0x40), m.extent);
    // Its load from +0x10 on begins no field; the control is the read of 4 bytes.
    let offered: Vec<u64> = (0..0x40)
        .filter(|b| layouts::split_check(&m, *b).is_ok())
        .collect();
    assert_eq!(vec![0x20, 0x28, 0x2c], offered);
    assert!(m.extent_said.expect("said").contains(said));
    let findings = wb.layout_findings(&key).into_iter().map(|i| i.text);
    let findings = findings.collect::<Vec<_>>().join("\n");
    assert!(findings.contains(said), "{findings}");
    let evidence = wb.session.structure_evidence(&key).join("\n");
    assert!(evidence.contains(said), "{evidence}");
    assert!(evidence.contains("the library copies 0x40 bytes of it"));
    let context = layouts::definition_context(&wb.session, &key).join(" · ");
    assert!(context.contains(said), "{context}");
    let block = joined(&wb.structure_block(&key));
    assert!(block.contains("sizeof(SceImeClosed) == 64"), "{block}");
    assert!(
        block.contains(&format!("SceImeClosed is at least 64 bytes: {said}.")),
        "{block}"
    );
    assert!(
        block.contains(&format!("inside is at least 64 bytes: {said}.")),
        "{block}"
    );

    let past = Access {
        width: 4,
        ..read(0x40, 0x930)
    };
    for (reading, why) in [
        (copied(Vec::new(), Vec::new()), None),
        (copied(copy, vec![past]), Some("outside them")),
    ] {
        let dir = scratch();
        let mut s = session(&dir, Some(&reading));
        s.name_structure(&key, "SceImeClosed").expect("named");
        assert_eq!(true, s.names()["structures"][0]["opaque"]);
        let evidence = s.structure_evidence(&key).join("\n");
        assert!(evidence.contains("size: none"), "{evidence}");
        let refused = evidence.contains("no size by a copy: ");
        assert_eq!(refused, why.is_some(), "{evidence}");
        assert!(evidence.contains(why.unwrap_or("")), "{evidence}");
    }
}

/// The size of a structure the code hands on with a constant number, by a reading that cites where
/// the number is set, in every view: whose word it is that the number is the length. The control
/// is the same without the source: every view shows the number, and none proposes it as the size.
#[test]
fn a_cited_length_is_the_size_in_every_view() {
    let key = closed();
    let mut r = reading();
    let argument = &mut r.functions[1].arguments[0];
    argument.lost = ["stored".to_string()].into();
    argument.accesses = vec![write(0, 4, 0x920)];
    argument.lengths = vec![Length {
        offset: 0,
        bytes: 0x10,
        parameter: 5,
        set: vec![0x924, 0x928],
        data: Some(0x3000),
        at: 0x930,
        function: 0x900,
        through: vec![0x5b0],
    }];
    // One of a place inside it is shown, and gives the whole no size.
    let mut inside = argument.lengths[0].clone();
    (inside.offset, inside.bytes) = (4, 0xa);
    argument.lengths.push(inside);
    let number = "the number 0x10 (set at 0x924 and 0x928, from the constant data at 0x3000)";
    let dir = scratch();
    let mut wb = Workbench::new(named(session(&dir, Some(&r)), &key, "SceImeClosed"));
    let views = |wb: &Workbench| {
        let findings = wb.layout_findings(&key).into_iter().map(|i| i.text);
        let findings = findings.collect::<Vec<_>>().join("\n");
        [findings, wb.session.structure_evidence(&key).join("\n")]
    };
    assert_eq!(true, wb.session.names()["structures"][0]["opaque"]);
    assert_eq!(None, wb.layout_model(&key).expect("a layout").extent);
    for view in views(&wb) {
        assert!(view.contains(number), "{view}");
        assert!(view.contains("gives no size unless"), "{view}");
    }
    let step = |wb: &Workbench| {
        let steps = wb.layout_steps(&key).expect("steps").steps;
        let size = steps.into_iter().find(|s| s.label == "size");
        let size = size.expect("a size step");
        (size.form, size.text, size.why)
    };
    let (form, _, why) = step(&wb);
    assert!(form && why.contains(number), "{why}");
    assert!(why.contains("waiting on a measurement"), "{why}");
    assert!(!why.contains("0xa"), "{why}");
    let evidence = wb.session.structure_evidence(&key).join("\n");
    assert!(evidence.contains("the pointer +0x4 together with the number 0xa"));

    let cited = json!({"for": ["size"], "kind": "reading", "image": "libSceIme.sprx",
                       "at": "0x928"});
    wb.session.size_structure(&key, 16, cited).expect("sized");
    let m = wb.layout_model(&key).expect("a layout");
    assert_eq!((Some(16), true), (m.extent, m.cited));
    let faults: Vec<_> = codes(&wb.session);
    assert_eq!(Vec::<&str>::new(), faults);
    let said = "the library hands on 0x10 bytes with the pointer: 0x10 (set at 0x924 and 0x928, \
                from the constant data at 0x3000), in a pair whose address is in an argument \
                register at the call at 0x930 (fn_900), through the call at 0x5b0. That the number \
                is the length is a person's reading, at 0x928 (fn_900); no run measured it";
    for view in views(&wb) {
        assert!(view.contains(said), "{view}");
    }
    let context = layouts::definition_context(&wb.session, &key).join(" · ");
    assert!(context.contains(said), "{context}");
    let block = joined(&wb.structure_block(&key));
    assert!(block.contains("sizeof(SceImeClosed) == 16"), "{block}");
    assert!(
        block.contains(&format!("SceImeClosed is 16 bytes: {said}.")),
        "{block}"
    );
    let (form, text, _) = step(&wb);
    assert!(!form && text.contains("as cited"), "{text}");
    // Fields that end before the length get filler for the rest.
    wb.split(&key, 4).expect("splits");
    let mut fields = wb.layout_model(&key).expect("a layout").fields;
    fields.truncate(1);
    wb.session.replace_fields(&key, fields).expect("replaced");
    assert!(codes(&wb.session).contains(&"size-not-the-length"));
    let again = json!({"for": ["size"], "kind": "reading", "image": "libSceIme.sprx",
                       "at": "0x924"});
    wb.session.size_structure(&key, 16, again).expect("sized");
    let entry = &wb.session.names()["structures"][0];
    assert_eq!("uint8_t[12]", entry["fields"][1]["type"]);
    let sizes = entry["sources"].as_array().expect("sources").iter();
    let sizes = sizes.filter(|s| s["for"] == json!(["size"]));
    assert_eq!(1, sizes.count(), "{entry}");
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));
    // Opaque again, nothing gives it a size.
    wb.session.toggle_opaque(&key).expect("opaque");
    assert!(!wb.session.names()["structures"][0]
        .to_string()
        .contains("size"));
    assert_eq!(Vec::<&str>::new(), codes(&wb.session));
}

/// A reading of another image is no reading of this one: the library does not open, and the refusal
/// says what to run. The control is the reading of its own image.
#[test]
fn a_reading_of_another_image_opens_nothing() {
    let dir = scratch();
    support::ime::project(&dir);
    let open = || {
        Session::open(
            NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path"),
            &dir.join("measured/ps4/libSceIme"),
        )
        .map(|_| ())
    };
    lay(&dir, &reading());
    open().expect("its own image");
    let mut other = reading();
    other.sha256 = "2f".repeat(32);
    lay(&dir, &other);
    let why = open().expect_err("another image");
    assert!(why.contains("measure --kind reach"), "{why}");
}
