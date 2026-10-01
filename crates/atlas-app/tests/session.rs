// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-136.2: the session a front end edits through. A save over a names file changed since it was
//! read is refused as a conflict, and every refusal is a sentence a front end can show, taken from
//! the code `check` runs where check has the rule. Each check has its control. Scratch copies only.

mod support;

use std::path::PathBuf;

use atlas_app::{NamesPath, SaveRefusal, Session, CHANGED_ON_DISK};
use atlas_choices::names;
use atlas_shared::nid;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// names/ and measured/ for libSceIme in a scratch directory of their own.
struct Tree {
    dir: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let dir =
            std::env::temp_dir().join(format!("ps4-abi-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["names", "measured"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        std::fs::copy(
            atlas_testkit::synthetic("libSceIme.names.yaml"),
            dir.join("names/libSceIme.yaml"),
        )
        .expect("copy");
        std::fs::copy(
            root().join("measured/libSceIme.json"),
            dir.join("measured/libSceIme.json"),
        )
        .expect("copy");
        Tree { dir }
    }

    fn names(&self) -> PathBuf {
        self.dir.join("names/libSceIme.yaml")
    }

    fn session(&self) -> Session {
        let path = NamesPath::new(self.names()).expect("a names path");
        Session::open(path, &self.dir.join("measured/libSceIme.json"))
            .expect("opens")
            .with_tools(support::tools().clone())
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// An edit `check` accepts.
fn edit(session: &mut Session) {
    session
        .toggle_function_flag(&nid("sceImeClose"), "unsure")
        .expect("an edit");
    assert!(session.is_dirty());
}

/// Another hand changed the file after the session read it: the save is refused as a conflict and
/// the other change stays. The control: the same edit over the file as it was read saves.
#[test]
fn a_save_over_a_file_changed_since_it_was_read_is_a_conflict() {
    let tree = Tree::new("conflict");
    let mut session = tree.session();
    edit(&mut session);
    let theirs = format!(
        "{}# somebody else's line\n",
        std::fs::read_to_string(tree.names()).expect("read")
    );
    std::fs::write(tree.names(), &theirs).expect("their change");
    let refused = session.save().expect_err("a conflict");
    assert!(refused.0.contains(CHANGED_ON_DISK), "{refused}");
    // Typed: what a caller tells apart from any other refusal.
    let saved = session.save_all();
    assert!(
        matches!(
            saved.as_slice(),
            [(_, Err(SaveRefusal::ChangedOnDisk { .. }))]
        ),
        "{saved:?}"
    );
    assert_eq!(theirs, std::fs::read_to_string(tree.names()).expect("read"));

    let control = Tree::new("unchanged");
    let mut session = control.session();
    edit(&mut session);
    assert_eq!(Ok(()), session.save());
    assert_eq!(
        session.render(),
        std::fs::read_to_string(control.names()).expect("read")
    );
    assert!(!session.is_dirty());
}

/// A name that does not hash to the NID is refused with both hashes, which is what a front end
/// shows. The control: the name that hashes to it is taken.
#[test]
fn a_name_that_does_not_hash_to_the_nid_is_refused_with_a_reason() {
    let tree = Tree::new("hash");
    let mut session = tree.session();
    let wanted = nid("sceImeClose");
    let refused = session
        .name_function(&wanted, "sceImeClos")
        .expect_err("another NID");
    assert!(
        refused.0.contains(&nid("sceImeClos")) && refused.0.contains(&wanted),
        "{refused}"
    );
    assert_eq!(Ok(()), session.name_function(&wanted, "sceImeClose"));
}

/// The session of `tree` with its annotations/ (ps4-abi decision-38).
fn annotated(tree: &Tree) -> Session {
    tree.session()
        .with_annotations(&tree.dir.join("annotations"))
        .expect("annotations/")
}

/// An edit is refused at typing by check's own rule and sentence: an unexported function's name at
/// an export's address is `label-at-an-export`, as `annotations::check` says of the file it would
/// make, and nothing is changed. The control: a name at an address no export has is taken.
#[test]
fn an_edit_is_refused_with_checks_own_code_and_sentence() {
    let tree = Tree::new("label");
    let mut session = annotated(&tree);
    let export = session
        .functions()
        .iter()
        .find(|r| r.nid == nid("sceImeClose"))
        .and_then(|r| names::parse_address(&r.address))
        .expect("an export");
    let refused = session
        .set_label(export, "close_it")
        .expect_err("an export");

    let image = &session.measured()["image"];
    let mut planted = atlas_choices::annotations::empty(
        "libSceIme",
        image["source_path"].as_str().expect("a path"),
        image["sha256"].as_str().expect("a sha256"),
    );
    planted.insert(
        "functions".into(),
        serde_json::json!([{"address": format!("{export:#x}"), "name": "close_it"}]),
    );
    let fault = atlas_choices::annotations::check(&planted, Some(session.measured()))
        .faults
        .into_iter()
        .find(|f| f.code != "missing-source")
        .expect("check refuses the planted name");
    assert_eq!(format!("{}: {}", fault.code, fault.message), refused.0);
    assert!(!session.any_dirty(), "the refused edit was taken back");

    assert_eq!(Ok(true), session.set_label(0x1, "a_helper"));
    assert!(
        session.any_dirty() && !session.is_dirty(),
        "names/ is not edited"
    );
}

/// ps4-abi decision-38: a file whose sha256 is not the image's is refused, and nothing of it applies —
/// no name, no edit — and the refusal says so. The control: the same file with the image's sha256
/// applies.
#[test]
fn an_annotations_file_for_another_image_is_refused_and_nothing_of_it_applies() {
    let tree = Tree::new("sha");
    let measured = tree.session().measured().clone();
    let image = &measured["image"];
    let right = image["sha256"].as_str().expect("a sha256").to_string();
    let write = |sha: &str| {
        let mut doc = atlas_choices::annotations::empty(
            "libSceIme",
            image["source_path"].as_str().expect("a path"),
            sha,
        );
        doc.insert(
            "functions".into(),
            serde_json::json!([{"address": "0x1", "name": "a_helper", "sources": [
                {"for": ["name"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x1"}]}]),
        );
        let path = tree.dir.join("annotations/ps4/11.00/libSceIme.yaml");
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).expect("write");
    };
    write(&"0".repeat(64));
    let mut session = annotated(&tree);
    let why = match session.annotations_for(&measured) {
        Some(Err(why)) => why,
        other => panic!("not refused: {other:?}"),
    };
    assert!(
        why.contains("is not this image's") && why.contains(&right),
        "{why}"
    );
    assert_eq!(None, session.label(0x1));
    assert!(session.labels_of(&measured).is_empty());
    let refused = session.set_label(0x2, "another").expect_err("refused");
    assert_eq!(why, refused.0);

    write(&right);
    let session = annotated(&tree);
    assert_eq!(Some("a_helper".to_string()), session.label(0x1));
    assert!(matches!(session.annotations_for(&measured), Some(Ok(_))));
}
