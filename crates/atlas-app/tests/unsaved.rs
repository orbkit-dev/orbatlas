// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-136.8: what a front end marks while a person edits. The name check answered as a name is
//! typed is the one naming it makes: a name that hashes to the NID is said to, one that does not is
//! refused naming both hashes, and naming refuses it the same. The unsaved edits are each entry's
//! parts that differ from the file as read: an edit shows, an edit taken back does not, a save
//! and a discard leave none. The head carries each manual field with its sources. Each with a
//! control.

use std::path::PathBuf;

use atlas_app::workbench::{On, Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_shared::nid;
use serde_json::json;

mod support;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const NAMES: &str = "schema: \"ps4-abi-names/1\"\nlibrary: \"libX\"\n\nfunctions:\n\
                     - function: \"sceXOpen\"\n  returns: \"int32_t\"\n  sources:\n  \
                     - {\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"a test's\"}\n";

fn workbench(name: &str) -> (Scratch, PathBuf, Workbench) {
    let dir = std::env::temp_dir().join(format!(
        "ps4-abi-session-unsaved-{name}-{}",
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let file = dir.join("names/libX.yaml");
    std::fs::write(&file, NAMES).expect("writes");
    let measured = json!({
        "library": "libX",
        "functions": {
            nid("sceXOpen"): {"address": "0x10", "arity": {"floor": {"value": 1}}},
            nid("sceXClose"): {"address": "0x20"},
        },
    });
    let session = Session::from_parts(
        NamesPath::new(&file).expect("a names path"),
        measured,
        Some(NAMES),
    )
    .expect("opens")
    .with_tools(support::tools().clone());
    let wb = Workbench::new(session);
    let open = nid("sceXOpen");
    assert!(wb.marks().rows.iter().any(|r| r.nid == open), "listed");
    (Scratch(dir), file, wb)
}

#[test]
fn the_name_check_is_the_one_naming_makes() {
    let (_s, _f, mut wb) = workbench("check");
    let close = nid("sceXClose");
    let said = wb.session.name_check(&close, "sceXClose").expect("hashes");
    assert!(said.contains(&close), "{said}");
    let wrong = wb
        .session
        .name_check(&close, "sceXClosed")
        .expect_err("hashes elsewhere");
    assert!(
        wrong.0.contains(&nid("sceXClosed")) && wrong.0.contains(&close),
        "both hashes: {}",
        wrong.0
    );
    // Control: naming refuses what the check refuses, with the same sentence, and takes what it takes.
    let refused = wb
        .session
        .name_function(&close, "sceXClosed")
        .expect_err("refused");
    assert_eq!(wrong.0, refused.0);
    assert!(!wb.session.is_dirty());
    wb.session
        .name_function(&close, "sceXClose")
        .expect("named");
    assert!(wb.session.is_dirty());
}

#[test]
fn the_unsaved_edits_are_the_parts_that_differ_from_the_file() {
    let (_s, file, mut wb) = workbench("parts");
    let open = nid("sceXOpen");
    assert_eq!(0, wb.session.unsaved().edits, "nothing edited");

    wb.session.add_param(&open).expect("adds");
    wb.commit(
        On::Function(&open),
        Target::Param {
            index: 0,
            part: Part::Name,
        },
        "path",
    )
    .expect("names");
    wb.session
        .toggle_function_flag(&open, "unsure")
        .expect("flags");
    let u = wb.session.unsaved();
    assert_eq!(1, u.files.len());
    assert_eq!(file, u.files[0].path);
    let entry = &u.files[0].entries[0];
    assert_eq!(
        (entry.list.as_str(), entry.id.as_str()),
        ("functions", open.as_str())
    );
    assert_eq!(vec!["params.0", "unsure"], entry.parts);
    assert_eq!(2, u.edits);

    // An edit taken back is no edit, though the session saw one.
    wb.session
        .toggle_function_flag(&open, "unsure")
        .expect("flags");
    assert!(wb.session.is_dirty());
    assert_eq!(
        vec!["params.0"],
        wb.session.unsaved().files[0].entries[0].parts
    );

    // A new entry shows as its parts; a discard leaves none.
    let close = nid("sceXClose");
    wb.session
        .name_function(&close, "sceXClose")
        .expect("named");
    let u = wb.session.unsaved();
    let named = u.files[0]
        .entries
        .iter()
        .find(|e| e.id == close)
        .expect("the new entry");
    assert_eq!(vec!["function"], named.parts);
    wb.discard().expect("discards");
    assert_eq!(0, wb.session.unsaved().edits);
    assert!(wb.session.unsaved().files.is_empty());

    // Control: the file is what was read, so a change on disk behind the session is no edit of it.
    std::fs::write(&file, NAMES.replace("int32_t", "int64_t")).expect("writes");
    assert_eq!(0, wb.session.unsaved().edits);
}

#[test]
fn the_head_carries_each_manual_field_and_its_source() {
    let (_s, _f, mut wb) = workbench("head");
    let open = nid("sceXOpen");
    // Each set with its source in one edit (ps4-abi ABI-136.19); the line alone is refused, and nothing of
    // it is kept.
    assert!(wb
        .commit(
            On::Function(&open),
            Target::Error,
            "EINVAL the path is empty"
        )
        .is_err());
    let (head, _) = wb.parameters(&open);
    assert!(head.errors.is_empty(), "{:?}", head.errors);
    let reading =
        json!({"kind": "sony-string", "image": "libX.sprx", "at": "0x0", "text": "fixture"});
    let reading = reading.as_object().expect("a pick");
    wb.sourced(
        &open,
        Target::Error,
        "EINVAL the path is empty",
        reading,
        &[],
    )
    .expect("an error");
    wb.sourced(&open, Target::ReturnsDoc, "zero on success", reading, &[])
        .expect("a returns doc");
    let (head, _) = wb.parameters(&open);
    assert_eq!(
        vec![json!({"code": "EINVAL", "text": "the path is empty"})],
        head.errors
    );
    assert_eq!(Some("zero on success".into()), head.returns_doc);
    assert!(head.unsourced.is_empty(), "{:?}", head.unsourced);
    // A source dropped where its text changes: returns_doc typed again by the session, unsourced.
    wb.session
        .set_returns_doc(&open, "zero, on success")
        .expect("typed");
    let (head, _) = wb.parameters(&open);
    assert_eq!(vec!["returns_doc"], head.unsourced);
    assert_eq!(
        Some("returns: measurement a test's"),
        head.sourced.get("returns").map(|c| c.text.as_str()),
        "{:?}",
        head.sourced
    );
    // Control: the form's source for the returns_doc alone backs it, and nothing is unsourced.
    wb.sourced(
        &open,
        Target::Source {
            what: atlas_app::Sourced::Function,
            part: "returns_doc",
        },
        "",
        reading,
        &[],
    )
    .expect("a source");
    let (head, _) = wb.parameters(&open);
    assert!(head.unsourced.is_empty(), "{:?}", head.unsourced);
    let cited = &head.sourced.get("errors").expect("the error's source").text;
    assert!(
        cited.starts_with("errors: sony-string libX.sprx 0x0") && cited.contains("fixture"),
        "{cited}"
    );
}
