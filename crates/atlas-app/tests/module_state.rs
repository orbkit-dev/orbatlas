// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-136.9: module state as steps. Over tiny.c's module (built with a compiler, so its ranges are
//! known by construction): the measured candidate ranges list, a range that a function hands out
//! flagged API (control: one that does not is not), a range's steps, and a person reshaping a range
//! — a scalar over one value, a split refused inside an access, a merge refused for non-adjacency —
//! with the control that the unsplit candidate stays one structure. No console binary enters the
//! repository.

mod support;

use std::path::Path;

use atlas_app::steps::{Kind, State};
use atlas_app::workbench::{On, Shown, SourceWith, Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_shared::nid;
use serde_json::Value;

/// tiny.c built and measured, and a session over it with annotations/ under `dir`.
fn session(dir: &Path) -> (Session, Value) {
    session_with(dir, |_| {})
}

/// As [`session`], the measurement first changed by `change` (accesses the test adds, written here
/// in measured/'s shape so they are known by construction).
fn session_with(dir: &Path, change: impl FnOnce(&mut Value)) -> (Session, Value) {
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let module = support::sce_module::build(&dir.join("build"), &flags)
        .unwrap_or_else(|e| panic!("tiny.c builds: {e}"));
    let placed = dir.join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
        ..Default::default()
    };
    let mut measured = atlas_measure::ingest::ingest(&placed, &options).expect("tiny ingests");
    change(&mut measured);
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured.clone(), None)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    (session, measured)
}

/// tiny_state's candidate range, shared by sceTinyStateSet and sceTinyStateGet: three accesses at
/// +0, +4, +8, and no function returns a pointer into it — the control that is not API.
fn state_range(m: &Value) -> (u64, u64) {
    let set = m["functions"][nid("sceTinyStateSet")]["address"].clone();
    m["globals"]["candidates"]["ranges"]
        .as_array()
        .expect("candidates")
        .iter()
        .find(|r| r["functions"].as_array().is_some_and(|f| f.contains(&set)))
        .map(|r| {
            (
                atlas_choices::names::parse_address(r["start"].as_str().unwrap()).unwrap(),
                atlas_choices::names::parse_address(r["end"].as_str().unwrap()).unwrap(),
            )
        })
        .expect("tiny_state is a candidate range")
}

#[test]
fn a_handed_out_range_is_api_and_a_range_becomes_steps() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let (session, measured) = session(&dir);
    let (start, end) = state_range(&measured);

    // AC #1: the candidate ranges are listed, each with its counts.
    let ranges = session.module_ranges();
    assert!(ranges.len() >= 2, "tiny has candidate ranges: {ranges:?}");
    let state = ranges
        .iter()
        .find(|r| r.start == start)
        .expect("tiny_state is listed");
    assert!(state.addresses >= 2 && state.functions >= 2);

    // AC #4: a range a function hands out (returns a pointer into) is API; tiny_state, which no
    // function returns a pointer into, is not (the control). tiny's __error returns &tiny_errno_slot.
    assert!(
        !state.api,
        "tiny_state is not handed out: no function returns a pointer into it"
    );
    assert!(
        session.range_hands_out(&measured, start, end).is_none(),
        "tiny_state hands nothing out"
    );
    let api = ranges
        .iter()
        .find(|r| r.api)
        .expect("a range a function returns a pointer into is flagged API");
    assert!(session
        .range_hands_out(&measured, api.start, api.end)
        .is_some());

    // AC #3: the API range's steps — the range (measured, done), a bind step (it is API), the
    // structure to name, a field per access, done.
    let steps = atlas_app::steps::of_range(
        &session,
        &measured,
        api.start,
        api.end,
        session.range_hands_out(&measured, api.start, api.end),
    );
    assert_eq!(Kind::Range, steps.steps[0].kind);
    assert_eq!(State::Done, steps.steps[0].state);
    assert!(steps.steps.iter().any(|s| s.kind == Kind::Bind));
    // tiny_state's steps (not API) have no bind step, but do have a structure and fields.
    let plain = atlas_app::steps::of_range(&session, &measured, start, end, None);
    assert!(!plain.steps.iter().any(|s| s.kind == Kind::Bind));
    assert!(plain.steps.iter().any(|s| s.kind == Kind::Structure));
    assert!(plain.steps.iter().any(|s| s.kind == Kind::Field));
    assert!(plain.steps.iter().any(|s| s.kind == Kind::Done));
}

#[test]
fn a_person_reshapes_a_range_into_annotations() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let (session, measured) = session(&dir);
    let (start, end) = state_range(&measured);
    let mut wb = Workbench::new(session);
    // The code shown: any export of the image, whose data the globals lie in.
    let here = Shown::Export(wb.marks().rows[0].nid.clone());
    let on = On::Code(&here);

    // AC #6, the control: the unsplit candidate is named as one structure over the whole range.
    wb.commit(
        on,
        Target::Global {
            at: start,
            size: end - start,
        },
        "TinyState",
    )
    .expect("the whole range is one structure");
    assert_eq!(
        Some(("TinyState".to_string(), end - start)),
        wb.session.global(start)
    );

    // Remove the structure, then reshape into a scalar.
    wb.commit(
        on,
        Target::Global {
            at: start,
            size: end - start,
        },
        "",
    )
    .expect("removed the structure");
    // A scalar of 16 bytes would swallow the accesses at +4 and +8: refused as a structure.
    let refused = wb
        .commit(
            on,
            Target::GlobalScalar {
                at: start,
                size: 16,
                part: Part::Name,
            },
            "gTinyState",
        )
        .expect_err("a scalar over inner accesses is refused");
    assert!(refused.contains("access-inside-a-scalar"), "{refused}");
    // A scalar over the first byte's 4-byte value alone is accepted.
    let name = Target::GlobalScalar {
        at: start,
        size: 4,
        part: Part::Name,
    };
    let ty = Target::GlobalScalar {
        at: start,
        size: 4,
        part: Part::Type,
    };
    wb.commit(on, name, "gTinyStart")
        .expect("a scalar over one access");
    // Its type, then its source, which the commit asks for; the name stays (control: the type is
    // kept when the name changes).
    let (then, offered) = wb
        .commit(on, ty, "int32_t")
        .expect("typed")
        .then
        .expect("a source");
    wb.commit(on, then, &offered).expect("the type's source");
    assert_eq!("int32_t", wb.current(on, ty));
    wb.commit(on, name, "gTinyFirst").expect("renamed");
    assert_eq!("int32_t", wb.current(on, ty), "a rename keeps the type");
    wb.commit(on, name, "gTinyStart").expect("named back");
    assert_eq!(
        Some(("gTinyStart".to_string(), 4)),
        wb.session.global(start)
    );
    assert!(wb
        .session
        .module_ranges()
        .iter()
        .any(|r| r.start == start && r.structure.as_deref() == Some("gTinyStart")));

    // A split point inside an access is refused: a structure whose edge cuts the 4-byte access at
    // +0 (ending at +2) runs across the range's edge.
    let refused = wb
        .commit(on, Target::Global { at: start, size: 2 }, "Half")
        .expect_err("a split inside an access is refused");
    assert!(refused.contains("access-across-the-range"), "{refused}");

    // A merge of ranges that are not adjacent is refused before anything is written, naming the
    // boundary.
    let before = wb.session.global(start);
    let bad = wb
        .merge_ranges(&here, (start, start + 1, end), "Merged", &SourceWith::Read)
        .expect_err("start+1 is no candidate boundary");
    assert!(bad.message.contains("adjacent candidate ranges"), "{bad:?}");
    assert_eq!(bad.field.as_deref(), Some("middle"));
    assert_eq!(before, wb.session.global(start), "a refused merge wrote");
}

/// ATL-8: two adjacent candidate ranges merged into one structure over both, its source the
/// reading of the image; tiny_state's range measured as two, at its +4 access (the test's own
/// input). The control: the same merge over tiny_state measured as one range is refused.
#[test]
fn two_adjacent_ranges_merge_into_one_structure() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let (_, mut measured) = session(&dir);
    let (start, end) = state_range(&measured);
    let middle = start + 4;
    let ranges = measured["globals"]["candidates"]["ranges"]
        .as_array_mut()
        .expect("candidates");
    let i = ranges
        .iter()
        .position(|r| {
            r["start"]
                .as_str()
                .and_then(atlas_choices::names::parse_address)
                == Some(start)
        })
        .expect("tiny_state's range");
    let mut second = ranges[i].clone();
    ranges[i]["end"] = serde_json::json!(format!("{middle:#x}"));
    second["start"] = serde_json::json!(format!("{middle:#x}"));
    ranges.insert(i + 1, second);
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let split = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let code = atlas_app::code::Code::open(&dir, split.measured());
    let mut wb = Workbench::new(split).with_code(code);
    assert!(wb
        .session
        .module_ranges()
        .iter()
        .any(|r| (r.start, r.end) == (start, middle)));
    let here = Shown::Export(wb.marks().rows[0].nid.clone());
    let merged = wb
        .merge_ranges(&here, (start, middle, end), "TinyState", &SourceWith::Read)
        .unwrap_or_else(|e| panic!("merged: {e:?}"));
    assert!(merged.sourced.is_some(), "{merged:?}");
    assert_eq!(
        Some(("TinyState".to_string(), end - start)),
        wb.session.global(start)
    );

    // Control: tiny_state measured as one range has no boundary at +4.
    let (session, _) = session(&dir.join("one"));
    let mut wb = Workbench::new(session);
    let here = Shown::Export(wb.marks().rows[0].nid.clone());
    let refused = wb
        .merge_ranges(&here, (start, middle, end), "TinyState", &SourceWith::Read)
        .expect_err("one range");
    assert_eq!(refused.field.as_deref(), Some("middle"));
    assert_eq!(None, wb.session.global(start));
}

/// AC #2: an API structure's steps. sceTinyPassesField's arg0 layout, unnamed, has a Structure
/// step to do (every field hangs on it), a measured Size step, and Ready; naming the structure
/// makes the Structure step done — the control that the list follows what serve computes.
#[test]
fn an_api_structure_becomes_steps() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let (session, measured) = session(&dir);
    let key = format!("libSceTiny:{}:arg0", nid("sceTinyPassesField"));
    assert!(
        measured["structures"].get(&key).is_some(),
        "sceTinyPassesField's arg0 is a measured layout"
    );
    let mut wb = Workbench::new(session);
    assert!(
        wb.layouts().rows.iter().any(|r| r.key == key),
        "the layout is listed"
    );

    let steps = wb.layout_steps(&key).expect("the layout has steps");
    assert_eq!(Kind::Structure, steps.steps[0].kind);
    // Unnamed: the first step to do is the structure's name, so it is the current step.
    assert_eq!(State::Current, steps.steps[0].state, "unnamed: current");
    assert!(steps.steps.iter().any(|s| s.kind == Kind::Size));
    assert!(steps.steps.iter().any(|s| s.kind == Kind::Ready));

    // Name it, and the Structure step is no longer to do.
    wb.commit(On::Layout(&key), Target::StructureName, "TinyObject")
        .expect("named");
    let steps = wb.layout_steps(&key).expect("steps again");
    let structure = &steps.steps[0];
    assert_eq!(Kind::Structure, structure.kind);
    assert!(
        structure.text.contains("TinyObject"),
        "named: {structure:?}"
    );
    // Named but not yet sourced: what remains is the source (ps4-abi decision-18).
    assert!(structure.why.contains("source"), "{}", structure.why);
}

/// A variable covers the bytes its type's size gives, the range offered being its extent only
/// while it has no type: over two byte flags (a byte read at +0 and one at +1, added to tiny's
/// measurement past its own globals), a `uint8_t` offered the two bytes takes one and leaves the
/// next unnamed; retyped `uint16_t` it covers both and is refused for the read at +1; where a
/// 2-byte write begins, a `uint8_t` is refused naming that write. The control: the same two bytes
/// named with no type are refused, the read at +1 inside them.
#[test]
fn a_variable_covers_the_bytes_its_type_gives() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let mut flags = 0;
    let (mut session, measured) = session_with(&dir, |m| {
        let addresses = m["globals"]["addresses"].as_array_mut().expect("addresses");
        let last = addresses
            .iter()
            .filter_map(|a| atlas_choices::names::parse_address(a["address"].as_str()?))
            .max()
            .expect("tiny measures globals");
        flags = (last + 0x40) & !0xf;
        let access = |width: u64, access: &str, at: &str| {
            serde_json::json!({"width": width, "access": access, "at": at, "function": "0x1000",
                               "via": "rip"})
        };
        for (at, accesses) in [
            (flags, vec![access(1, "read", "0x1060")]),
            (flags + 1, vec![access(1, "read", "0x1064")]),
            (
                flags + 0x10,
                vec![access(1, "read", "0x1070"), access(2, "write", "0x1074")],
            ),
            (flags + 0x11, vec![access(1, "read", "0x1078")]),
        ] {
            addresses
                .push(serde_json::json!({"address": format!("{at:#x}"), "accesses": accesses}));
        }
    });

    // The control: the two bytes offered, with no type, hold the read at +1 inside them.
    let refused = session
        .set_global_scalar(flags, 2, "gFlag", None)
        .expect_err("two untyped bytes with a read at +1");
    assert!(
        refused.0.contains("access-inside-a-scalar"),
        "{}",
        refused.0
    );
    assert_eq!(None, session.global(flags));

    // uint8_t offered the two bytes: it covers its one, the next stays unnamed.
    assert!(session
        .set_global_scalar(flags, 2, "gFlag", Some("uint8_t"))
        .expect("a uint8_t over its one byte"));
    assert_eq!(Some(("gFlag".to_string(), 1)), session.global(flags));
    assert_eq!(None, session.global(flags + 1));
    // Array elements may start inside the offered range; taking away the array type is the
    // scalar control above. The editor uses the same check as persisted annotations.
    assert!(session
        .set_global_scalar(flags, 2, "gFlagArray", Some("uint8_t [2]"))
        .expect("both byte reads fit their array elements"));
    assert_eq!(Some(("gFlagArray".to_string(), 2)), session.global(flags));
    // Restore the single byte before checking scalar renames below.
    session
        .set_global_scalar(flags, 2, "gFlag", Some("uint8_t"))
        .unwrap();
    // A rename keeps the type's size, whatever range is offered.
    assert!(session
        .set_global_scalar_part(flags, 2, Part::Name, "gFlagA")
        .expect("renamed"));
    assert_eq!(Some(("gFlagA".to_string(), 1)), session.global(flags));
    // uint16_t covers both bytes: the read at +1 begins inside it, refused, nothing changed.
    let refused = session
        .set_global_scalar_part(flags, 1, Part::Type, "uint16_t")
        .expect_err("a uint16_t over a read at +1");
    assert!(
        refused.0.contains("access-inside-a-scalar") && refused.0.contains("0x1064"),
        "{}",
        refused.0
    );
    assert_eq!(Some(("gFlagA".to_string(), 1)), session.global(flags));

    // Where a 2-byte write begins, no one-byte value holds it: refused, naming the write.
    let refused = session
        .set_global_scalar(flags + 0x10, 2, "gFlagB", Some("uint8_t"))
        .expect_err("a uint8_t where a 2-byte write begins");
    assert!(
        refused.0.contains("access-across-the-range")
            && refused.0.contains("2-byte write")
            && refused.0.contains("0x1074"),
        "{}",
        refused.0
    );
    assert_eq!(None, session.global(flags + 0x10));
    let refused = session
        .set_global_scalar(flags + 0x10, 2, "gFlagArrayB", Some("uint8_t [2]"))
        .expect_err("a two-byte write cannot be one byte-array element");
    assert!(
        refused.0.contains("2-byte write")
            && refused.0.contains("uint8_t")
            && refused.0.contains("structure"),
        "{}",
        refused.0
    );
    let (state, _) = state_range(&measured);
    session
        .set_global_scalar(state, 8, "gWords", Some("uint32_t [2]"))
        .expect("aligned four-byte accesses fit the two-word array");
    assert_eq!(Some(("gWords".into(), 8)), session.global(state));
    session
        .set_global_scalar(state, 8, "gWords", Some("uint64_t"))
        .expect_err("the same interior read still refuses a scalar");
    assert_eq!(Some(("gWords".into(), 8)), session.global(state));
}
