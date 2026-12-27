// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Ownership follows the format's entry identity through ordinary corrections, even when the
//! annotation directly describes a different function from the one that submitted it.

use super::history_tests::functions;
use super::*;
use atlas_api::{ChangeKind, MarkReview, ReviewFunction, ReviewMark, Revision};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug)]
enum Entry {
    Internal,
    Global,
    Register,
    Stack,
    Range,
    Reading,
    Structure,
    ApiStructure,
    Label,
    Object,
}

impl Entry {
    fn section(self) -> &'static str {
        match self {
            Self::Internal => "functions",
            Self::Global => "globals",
            Self::Register | Self::Stack | Self::Range => "locals",
            Self::Reading => "reading_open",
            Self::Structure | Self::ApiStructure => "structures",
            Self::Label => "labels",
            Self::Object => "objects",
        }
    }

    fn kind(self) -> ChangeKind {
        match self {
            Self::Internal | Self::Label => ChangeKind::InternalFunction,
            Self::Global => ChangeKind::Global,
            Self::Register | Self::Stack | Self::Range => ChangeKind::Local,
            Self::Reading => ChangeKind::ReadingOpen,
            Self::Structure => ChangeKind::ImageStructure,
            Self::ApiStructure => ChangeKind::Structure,
            Self::Object => ChangeKind::Object,
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::ApiStructure | Self::Label | Self::Object => "names/libSynthetic.yaml",
            _ => "annotations/ps4/11.00/libSynthetic.yaml",
        }
    }

    fn value(self, index: usize, version: u8) -> Value {
        let at = format!("{:#x}", 0x30 + index * 0x10);
        let function = format!("{:#x}", 0x10 + index * 0x10);
        // Both entries have the same displayed name after alpha's rename. The identities
        // must still keep beta's approval and head separate from alpha's correction.
        let name = if version == 2 || index == 1 {
            "shared"
        } else {
            "before"
        };
        let mut entry = match self {
            Self::Internal | Self::Label => json!({"address": at, "name": name}),
            Self::Global => json!({"at": at, "name": name, "size": 4, "type": "int32_t"}),
            Self::Register => {
                json!({"function": function, "register": "RAX", "at": at, "name": name})
            }
            Self::Stack => json!({"function": function, "stack": "-0x8", "name": name}),
            Self::Range => json!({"function": function, "stack": "-0x8", "from": at,
                "to": format!("{:#x}", 0x38 + index * 0x10), "name": name}),
            Self::Reading => json!({"function": function, "item": "global:0x50", "reason": name}),
            Self::Structure => json!({"id": format!("str_{}", atlas_shared::sha256(at.as_bytes())),
                "name": if version == 2 { format!("RenamedType{index}") } else { format!("SyntheticType{index}") }, "size": 4,
                "fields": [{"offset": 0, "size": 4, "name": "value", "type": "int32_t"}]}),
            Self::ApiStructure => {
                json!({"id": format!("str_{}", atlas_shared::sha256(at.as_bytes())),
                "structure": if version == 2 { format!("RenamedType{index}") } else { format!("SyntheticType{index}") }, "opaque": true})
            }
            Self::Object => json!({"nid": atlas_shared::nid(&format!("synthetic_object_{index}")),
                "library": "libSynthetic", "name": name}),
        };
        entry["note"] = json!(if version == 0 { "base" } else { "submitted" });
        entry
    }
}

#[test]
fn renaming_an_owned_internal_callee_invalidates_the_callers_return() {
    correction(Entry::Internal);
}

#[test]
fn renaming_an_owned_global_invalidates_the_submitters_return() {
    correction(Entry::Global);
}

#[test]
fn renaming_an_owned_register_local_invalidates_the_submitters_return() {
    correction(Entry::Register);
}

#[test]
fn renaming_an_owned_stack_local_invalidates_the_submitters_return() {
    correction(Entry::Stack);
}

#[test]
fn renaming_an_owned_stack_range_invalidates_the_submitters_return() {
    correction(Entry::Range);
}

#[test]
fn correcting_an_owned_reading_open_reason_invalidates_the_submitters_return() {
    correction(Entry::Reading);
}

#[test]
fn renaming_an_owned_structure_keeps_the_return_comment_in_history() {
    correction(Entry::Structure);
    correction(Entry::ApiStructure);
}

#[test]
fn renaming_an_owned_names_label_invalidates_the_callers_return() {
    correction(Entry::Label);
}

#[test]
fn renaming_an_owned_names_object_invalidates_the_submitters_return() {
    correction(Entry::Object);
}

fn correction(entry: Entry) {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let root = dir.join("repo");
    let cache = dir.join("review");
    std::fs::create_dir_all(&root).unwrap();
    let run = |args: &[&str]| {
        let output = atlas_shared::git::git()
            .current_dir(&root)
            .args([
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let write = |a, b| {
        let doc = json!({"schema": if entry.file().starts_with("names/") {
            atlas_choices::names::SCHEMA
        } else { atlas_choices::annotations::SCHEMA }, "library": "libSynthetic",
            (entry.section()): [entry.value(0, a), entry.value(1, b)]});
        let path = root.join(entry.file());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = if entry.file().starts_with("names/") {
            atlas_choices::names::write(doc.as_object().unwrap(), "")
        } else {
            atlas_choices::annotations::write(doc.as_object().unwrap(), "")
        };
        std::fs::write(path, text).unwrap();
    };
    // These measurements supply direct owners for locals and callees, distinct from their
    // submitting functions. Losing recorded ownership must not fall back to those owners.
    let doc = json!({"schema": atlas_format::schema::MEASURED, "library": "libSynthetic",
        "image": {"firmware": "11.00"}, "functions": {
            (atlas_shared::nid("alpha")): {"address": "0x10"},
            (atlas_shared::nid("beta")): {"address": "0x20"}}});
    atlas_format::layout::write(
        &root.join("measured/ps4/libSynthetic"),
        &doc,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap();
    run(&["init", "--quiet", "-b", "base"]);
    write(0, 0);
    run(&["add", "."]);
    run(&["commit", "--quiet", "-m", "initial synthetic data"]);
    run(&["checkout", "--quiet", "-b", "batch"]);
    let provenance = atlas_api::ModelRun {
        model: "synthetic/model".into(),
        escalations: vec![atlas_api::ModelEscalation {
            model: "synthetic/first".into(),
            reason: atlas_api::ModelEscalationReason::LowConfidence {
                confidence: "0.4".into(),
                threshold: "0.7".into(),
            },
        }],
    };
    let submit = |name| {
        let trailer = if name == "alpha" {
            crate::model_batch::model_run_trailer(&provenance).unwrap()
        } else {
            String::new()
        };
        run(&["add", "."]);
        run(&[
            "commit",
            "--quiet",
            "-m",
            &format!(
                "data: libSynthetic {}\n\nModel: synthetic/model\nPlatform: ps4\nFirmware: 11.00\n{trailer}",
                atlas_shared::nid(name),
            ),
        ]);
        run(&["rev-parse", "HEAD"])
    };
    write(1, 0);
    let first = submit("alpha");
    write(1, 1);
    let second = submit("beta");
    run(&["checkout", "--quiet", "base"]);
    let read = || {
        let sides = git::fetch(
            &root,
            "batch",
            &cache,
            &mut history_tests::no_host,
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
        .unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        (
            functions(&root, &cache, &sides, &changes, None).unwrap(),
            changes,
        )
    };
    let (before, original) = read();
    let find = |functions: &[ReviewFunction], name| {
        functions
            .iter()
            .find(|f| f.id.function.function == atlas_shared::nid(name))
            .unwrap()
            .clone()
    };
    let alpha = find(&before, "alpha");
    assert_eq!(alpha.model_run.as_ref(), Some(&provenance));
    assert!(
        find(&before, "beta")
            .model_run
            .unwrap()
            .escalations
            .is_empty(),
        "the other function's commit has no block and cannot inherit alpha's path"
    );
    assert_eq!(alpha.head, first);
    assert_eq!(find(&before, "beta").head, second);
    let identity = |changes: &entries::Changes, f: &ReviewFunction| {
        let change = f
            .changes
            .iter()
            .map(|id| &changes.changes[*id])
            .find(|c| c.kind == entry.kind())
            .unwrap();
        changes.key(change)
    };
    let original_key = identity(&original, &alpha);
    let path = marks::path(&cache, &root);
    let returned = ReviewMark::Returned {
        comment: "Recheck the chosen name.".into(),
    };
    for (name, mark) in [("alpha", returned.clone()), ("beta", ReviewMark::Ok)] {
        let f = find(&before, name);
        marks::set(
            &path,
            &MarkReview {
                against: Revision(0),
                pr: "batch".into(),
                function: f.id,
                head: f.head,
                mark,
            },
            before.clone(),
        )
        .unwrap();
    }
    // Control: before any correction, a fresh read still carries the return and comment.
    assert_eq!(
        find(&marks::get(&path, "batch", read().0).unwrap(), "alpha").mark,
        returned
    );
    run(&["checkout", "--quiet", "batch"]);
    write(2, 1);
    run(&["add", "."]);
    run(&[
        "commit",
        "--quiet",
        "-m",
        "Correct the submitted annotation",
    ]);
    let corrected = run(&["rev-parse", "HEAD"]);
    run(&["checkout", "--quiet", "base"]);
    let (after, changes) = read();
    let after = marks::get(&path, "batch", after).unwrap();
    assert_eq!(
        after.len(),
        2,
        "a callee must not become a separate submission"
    );
    let alpha = find(&after, "alpha");
    assert_eq!(
        alpha.model_run.as_ref(),
        Some(&provenance),
        "an ordinary correction keeps the latest model submission's provenance"
    );
    assert_eq!(alpha.head, corrected);
    assert_eq!(identity(&changes, &alpha), original_key);
    assert_eq!(alpha.mark, ReviewMark::Unread);
    assert_eq!(alpha.history[0].head, first);
    assert_eq!(alpha.history[0].mark, returned);
    assert_eq!(
        alpha
            .changes
            .iter()
            .filter(|id| changes.changes[**id].kind == entry.kind())
            .count(),
        1
    );
    // Control: a second entry in the same file, even with the same displayed name, stays OK.
    let beta = find(&after, "beta");
    assert_eq!(beta.head, second);
    assert_ne!(identity(&changes, &beta), original_key);
    assert_eq!(beta.mark, ReviewMark::Ok);
    assert_eq!(
        beta.changes
            .iter()
            .filter(|id| changes.changes[**id].kind == entry.kind())
            .count(),
        1
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[derive(Clone, Copy, Debug)]
enum Correction {
    Rename,
    Remove,
    Global,
    Structure,
}

#[test]
fn a_models_structure_rename_invalidates_the_previous_owners_approval() {
    shared_correction(Correction::Rename, true);
}

#[test]
fn a_models_structure_removal_invalidates_the_previous_owners_approval() {
    shared_correction(Correction::Remove, true);
}

#[test]
fn a_models_shared_global_correction_invalidates_every_owners_approval() {
    shared_correction(Correction::Global, true);
}

#[test]
fn an_ordinary_shared_global_correction_invalidates_every_owners_approval() {
    shared_correction(Correction::Global, false);
}

#[test]
fn a_models_shared_structure_correction_invalidates_every_owners_approval() {
    shared_correction(Correction::Structure, true);
}

#[test]
fn an_ordinary_shared_structure_correction_invalidates_every_owners_approval() {
    shared_correction(Correction::Structure, false);
}

#[test]
fn structure_id_keeps_ownership_across_model_and_ordinary_renames_with_replaced_id_control() {
    for model in [false, true] {
        shared_structure_correction(Correction::Rename, model, true);
        shared_structure_correction(Correction::Rename, model, false);
    }
}

fn shared_correction(correction: Correction, model: bool) {
    shared_structure_correction(correction, model, false);
}

fn shared_structure_correction(correction: Correction, model: bool, persistent: bool) {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let root = dir.join("repo");
    let cache = dir.join("review");
    let file = "annotations/ps4/11.00/libSynthetic.yaml";
    std::fs::create_dir_all(root.join("annotations/ps4/11.00")).unwrap();
    let run = |args: &[&str]| {
        let output = atlas_shared::git::git()
            .current_dir(&root)
            .args([
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let write = |doc: &Value| {
        std::fs::write(
            root.join(file),
            atlas_choices::annotations::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
    };
    let commit = |submitted: Option<&str>| {
        run(&["add", "."]);
        let message = match submitted {
            Some(name) => format!(
                "data: libSynthetic {}\n\nModel: synthetic/model\nPlatform: ps4\nFirmware: 11.00",
                atlas_shared::nid(name)
            ),
            None => "Correct shared annotation".into(),
        };
        run(&["commit", "--quiet", "-m", &message]);
        run(&["rev-parse", "HEAD"])
    };
    run(&["init", "--quiet", "-b", "base"]);
    let mut doc = json!({"schema": atlas_choices::annotations::SCHEMA,
        "library": "libSynthetic", "structures": [], "globals": []});
    write(&doc);
    commit(None);
    run(&["checkout", "--quiet", "-b", "batch"]);
    doc["structures"] = json!([{"id":"str_b8ed1605ade5bb4a69df3624b7d05d27672c32249108c63720aaad231781cb98", "name": "SyntheticS", "size": 4,
        "fields": [{"offset": 0, "size": 4, "type": "int32_t", "name": "value"}]}]);
    doc["structures"][0]["id"] = json!(format!("str_{}", "a".repeat(64)));
    doc["globals"] = json!([{"at": "0x30", "name": "shared_state", "size": 4,
        "type": "SyntheticS", "note": "alpha"}]);
    write(&doc);
    let first = commit(Some("alpha"));
    // For rename/removal, beta uses alpha's global without changing its entry. The
    // other cases have both functions submit the same global (and optionally structure).
    if matches!(correction, Correction::Rename | Correction::Remove) {
        doc["reading_open"] = json!([{"function": "0x20", "item": "global:0x30",
            "reason": "Beta uses the shared state; its role needs another reading."}]);
    } else {
        doc["globals"][0]["note"] = json!("alpha and beta");
    }
    if matches!(correction, Correction::Structure) {
        doc["structures"][0]["note"] = json!("alpha and beta");
    }
    write(&doc);
    let second = commit(Some("beta"));
    doc["globals"]
        .as_array_mut()
        .unwrap()
        .push(json!({"at": "0x50",
        "name": "unrelated_state", "size": 4, "type": "int32_t"}));
    write(&doc);
    let unrelated = commit(Some("gamma"));
    run(&["checkout", "--quiet", "base"]);
    let read = || {
        let sides = git::fetch(
            &root,
            "batch",
            &cache,
            &mut history_tests::no_host,
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
        .unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        (
            functions(&root, &cache, &sides, &changes, None).unwrap(),
            changes,
        )
    };
    let find = |functions: &[ReviewFunction], name| {
        functions
            .iter()
            .find(|f| f.id.function.function == atlas_shared::nid(name))
            .unwrap()
            .clone()
    };
    let path = marks::path(&cache, &root);
    let before = read().0;
    assert_eq!(before.len(), 3);
    // A changed shared global already advances alpha when beta first submits it;
    // beta merely using it leaves alpha's original head unchanged.
    assert_ne!(first, second);
    let approved = if matches!(correction, Correction::Rename | Correction::Remove) {
        first
    } else {
        second.clone()
    };
    assert_eq!(find(&before, "alpha").head, approved);
    assert_eq!(find(&before, "beta").head, second);
    for f in &before {
        marks::set(
            &path,
            &MarkReview {
                against: Revision(0),
                pr: "batch".into(),
                function: f.id.clone(),
                head: f.head.clone(),
                mark: ReviewMark::Ok,
            },
            before.clone(),
        )
        .unwrap();
    }
    let pull = |functions| atlas_api::PullRequestReview {
        pull_request: atlas_api::PullRequestHead {
            pr: "batch".into(),
            title: "Synthetic shared entries".into(),
            head: unrelated.clone(),
            base: String::new(),
            branch: String::new(),
        },
        functions,
        functions_pending: false,
        unread: None,
    };
    // Control: reopening unchanged submissions preserves all three approvals and permits merge.
    assert!(pull(marks::get(&path, "batch", read().0).unwrap()).all_ok());
    run(&["checkout", "--quiet", "batch"]);
    match correction {
        Correction::Rename => {
            if !persistent {
                doc["structures"][0]["id"] = json!(format!("str_{}", "b".repeat(64)));
            }
            doc["structures"][0]["name"] = json!("SyntheticT");
            doc["globals"][0]["type"] = json!("SyntheticT");
        }
        // Isolate removal of alpha's type from changes to the shared global.
        Correction::Remove => doc["structures"] = json!([]),
        Correction::Global => doc["globals"][0]["name"] = json!("corrected_state"),
        Correction::Structure => {
            doc["structures"][0]["fields"][0]["name"] = json!("corrected_value")
        }
    }
    write(&doc);
    let corrected = commit(model.then_some("beta"));
    run(&["checkout", "--quiet", "base"]);
    let (after, changes) = read();
    let after = marks::get(&path, "batch", after).unwrap();
    assert_eq!(after.len(), 3);
    let alpha = find(&after, "alpha");
    assert_eq!(alpha.head, corrected);
    assert_eq!(alpha.mark, ReviewMark::Unread);
    assert_eq!(alpha.history.len(), 1);
    assert_eq!(alpha.history[0].head, approved);
    assert_eq!(alpha.history[0].mark, ReviewMark::Ok);
    let beta = find(&after, "beta");
    if !model && matches!(correction, Correction::Rename | Correction::Remove) {
        assert_eq!(beta.head, second);
        assert_eq!(beta.mark, ReviewMark::Ok);
        assert_eq!(beta.history[0].head, second);
        assert_eq!(beta.history[0].mark, ReviewMark::Ok);
    } else {
        assert_eq!(beta.head, corrected);
        assert_eq!(beta.mark, ReviewMark::Unread);
        assert_eq!(beta.history[0].head, second);
        assert_eq!(beta.history[0].mark, ReviewMark::Ok);
    }
    // Control: touching the same file leaves an unrelated function's approval current.
    let gamma = find(&after, "gamma");
    assert_eq!(gamma.head, unrelated);
    assert_eq!(gamma.mark, ReviewMark::Ok);
    if matches!(correction, Correction::Global | Correction::Structure) {
        let kind = if matches!(correction, Correction::Global) {
            ChangeKind::Global
        } else {
            ChangeKind::ImageStructure
        };
        let shared = |f: &ReviewFunction| {
            f.changes
                .iter()
                .copied()
                .filter(|id| changes.changes[*id].kind == kind)
                .collect::<Vec<_>>()
        };
        assert!(!shared(&alpha).is_empty());
        assert_eq!(
            shared(&alpha),
            shared(&beta),
            "both owners review the shared entry"
        );
    }
    // Approving beta cannot make alpha's stale approval current or enable merge.
    marks::set(
        &path,
        &MarkReview {
            against: Revision(0),
            pr: "batch".into(),
            function: beta.id,
            head: beta.head,
            mark: ReviewMark::Ok,
        },
        after.clone(),
    )
    .unwrap();
    let after = marks::get(&path, "batch", read().0).unwrap();
    assert!(!pull(after.clone()).all_ok());
    assert_eq!(find(&after, "alpha").mark, ReviewMark::Unread);
    marks::set(
        &path,
        &MarkReview {
            against: Revision(0),
            pr: "batch".into(),
            function: alpha.id,
            head: alpha.head,
            mark: ReviewMark::Ok,
        },
        after,
    )
    .unwrap();
    // Control: accepting alpha's new head restores the merge offer.
    assert!(pull(marks::get(&path, "batch", read().0).unwrap()).all_ok());
    if matches!(correction, Correction::Rename) {
        // A further field correction retains alpha as an owner when the ID survived.
        // Control: dropping the ID makes T a new entry, owned only by a submitting beta.
        run(&["checkout", "--quiet", "batch"]);
        doc["structures"][0]["fields"][0]["name"] = json!("renamed_type_field");
        write(&doc);
        let type_correction = commit(None);
        run(&["checkout", "--quiet", "base"]);
        let after = marks::get(&path, "batch", read().0).unwrap();
        let alpha = find(&after, "alpha");
        assert_eq!(
            alpha.head,
            if persistent {
                type_correction.clone()
            } else {
                corrected
            }
        );
        assert_eq!(
            alpha.mark,
            if persistent {
                ReviewMark::Unread
            } else {
                ReviewMark::Ok
            }
        );
        assert_eq!(
            find(&after, "beta").head,
            if model { type_correction } else { second }
        );
        assert_eq!(
            find(&after, "beta").mark,
            if model {
                ReviewMark::Unread
            } else {
                ReviewMark::Ok
            }
        );
        assert_eq!(find(&after, "gamma").mark, ReviewMark::Ok);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_version_copy_keeps_its_submitters_review_with_fresh_id_control() {
    structure_lineage(false, false, true);
    structure_lineage(false, false, false);
}

#[test]
fn rerunning_migration_on_owned_structure_keeps_owners_with_replaced_id_control() {
    for annotations in [false, true] {
        structure_lineage(annotations, true, true);
        structure_lineage(annotations, true, false);
    }
}

#[test]
fn resize_then_rename_before_save_keeps_owners_with_rename_alone_and_wrong_seed_controls() {
    for resize in [false, true] {
        structure_lineage_edit(true, true, true, Some(resize));
        structure_lineage_edit(true, true, false, Some(resize));
    }
}

#[test]
fn public_cascade_then_rename_before_save_keeps_owners_with_no_cascade_control() {
    for cascade in [true, false] {
        for preserve in [true, false] {
            structure_lineage_run(false, true, preserve, None, Some(cascade));
        }
    }
}

/// Exercise real commit history, migration, review decisions and later ordinary corrections.
fn structure_lineage(annotations: bool, migrate: bool, preserve: bool) {
    structure_lineage_edit(annotations, migrate, preserve, None);
}

fn structure_lineage_edit(annotations: bool, migrate: bool, preserve: bool, rename: Option<bool>) {
    structure_lineage_run(annotations, migrate, preserve, rename, None);
}

fn structure_lineage_run(
    annotations: bool,
    migrate: bool,
    preserve: bool,
    rename: Option<bool>,
    cascade: Option<bool>,
) {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let root = dir.join("repo");
    let cache = dir.join("review");
    let file = if annotations {
        "annotations/ps4/11.00/libSynthetic.yaml"
    } else {
        "names/libSynthetic.yaml"
    };
    std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
    let run = |args: &[&str]| {
        let output = atlas_shared::git::git()
            .current_dir(&root)
            .args([
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let write = |doc: &Value| {
        let text = if annotations {
            atlas_choices::annotations::write(doc.as_object().unwrap(), "")
        } else {
            atlas_choices::names::write(doc.as_object().unwrap(), "")
        };
        std::fs::write(root.join(file), text).unwrap();
    };
    let commit = |message: &str| {
        run(&["add", "."]);
        run(&["commit", "--quiet", "-m", message]);
        run(&["rev-parse", "HEAD"])
    };
    run(&["init", "--quiet", "-b", "base"]);
    let mut doc = if annotations {
        json!(atlas_choices::annotations::empty(
            "libSynthetic",
            "/synthetic/libSynthetic.sprx",
            &"a".repeat(64)
        ))
    } else {
        json!({"schema":atlas_choices::names::SCHEMA,"library":"libSynthetic"})
    };
    doc["structures"] = json!([]);
    write(&doc);
    commit("Initial synthetic document");
    run(&["checkout", "--quiet", "-b", "batch"]);
    doc["structures"] = if annotations {
        json!([{"id":"str_15aa851dacf30e765ed180fcb27a1e59e6cedae23dec59e86c7bec851f068654", "name":"SyntheticType", "size":4, "fields":[{"offset":0,"name":"field","type":"int32_t","size":4}]}])
    } else {
        json!([{"id":"str_15aa851dacf30e765ed180fcb27a1e59e6cedae23dec59e86c7bec851f068654", "structure":"SyntheticType", "measured":"synthetic-layout", "fields":[{"offset":0,"name":"field","type":"int32_t"}]}])
    };
    if cascade.is_some() {
        doc["structures"][0]["fields"][0]["type"] = json!("Before *");
        doc["structures"].as_array_mut().unwrap().push(json!({
            "structure":"Before", "measured":"other-layout", "opaque":true,
            "id":format!("str_{}", "c".repeat(64))
        }));
    }
    write(&doc);
    commit(&format!(
        "data: libSynthetic {}\n\nModel: synthetic/model\nPlatform: ps4\nFirmware: 11.00",
        atlas_shared::nid("alpha")
    ));
    if let Some(resize) = rename {
        let measured = json!({"library":"libSynthetic", "image":{
            "name":"libSynthetic.sprx", "source_path":"/synthetic/libSynthetic.sprx", "sha256":"a".repeat(64)}});
        let mut editing =
            crate::annotations::File::open(&root.join("annotations"), "ps4", "11.00", &measured)
                .unwrap();
        let committed = doc["structures"][0].clone();
        let expected = committed["id"].clone();
        if resize {
            editing.set_structure("SyntheticType", Some(8)).unwrap();
            assert_eq!(editing.doc["structures"][0]["id"], expected);
        }
        editing
            .reshape(
                "SyntheticType",
                &crate::annotations::Reshape::Rename {
                    name: "RenamedType".into(),
                    source: None,
                },
            )
            .unwrap();
        doc = json!(*editing.doc);
        assert_eq!(doc["structures"][0]["id"], expected);
        assert!(atlas_choices::structure_id::same_entry(
            &committed,
            &doc["structures"][0],
            true,
            std::slice::from_ref(&committed)
        ));
        if !preserve {
            // Control: allocating from the resized/renamed entry cannot adopt its committed owner.
            let entry = &mut doc["structures"][0];
            entry.as_object_mut().unwrap().remove("id");
            atlas_choices::structure_id::assign(&[], entry);
            assert!(!atlas_choices::structure_id::adoption_in(
                &committed,
                entry,
                true,
                std::slice::from_ref(&committed)
            ));
        }
    } else if let Some(cascade) = cascade {
        let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
        let committed = doc["structures"][0].clone();
        let expected = committed["id"].clone();
        let mut editing = crate::Session::from_parts(
            crate::NamesPath::new(root.join(file)).unwrap(),
            json!({"library":"libSynthetic", "image":{"firmware":"11.00", "platform":"ps4"},
                "functions":{},"structures":{}}),
            Some(&text),
        )
        .unwrap();
        if cascade {
            editing.name_structure("other-layout", "After").unwrap();
            assert_eq!(
                editing.names()["structures"][0]["fields"][0]["type"],
                "After *"
            );
            assert_eq!(editing.names()["structures"][0]["id"], expected);
        }
        editing
            .name_structure("synthetic-layout", "RenamedType")
            .unwrap();
        doc = json!(editing.names());
        assert_eq!(doc["structures"][0]["id"], expected);
        assert!(atlas_choices::structure_id::same_entry(
            &committed,
            &doc["structures"][0],
            false,
            std::slice::from_ref(&committed)
        ));
        if !preserve {
            let entry = &mut doc["structures"][0];
            entry.as_object_mut().unwrap().remove("id");
            atlas_choices::structure_id::assign(&[], entry);
            assert!(!atlas_choices::structure_id::adoption_in(
                &committed,
                entry,
                false,
                std::slice::from_ref(&committed)
            ));
        }
    } else if migrate {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            crate::commands::structure_ids::migrate(
                &[root.join(file)],
                &mut crate::commands::Io {
                    out: &mut out,
                    err: &mut err
                }
            ),
            0,
            "{err:?}"
        );
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        doc = if annotations {
            json!(atlas_choices::annotations::read(&text).unwrap())
        } else {
            json!(atlas_choices::names::read(&text).unwrap())
        };
        if !preserve {
            // A replacement with a different ID cannot inherit owners merely by appearing
            // in the same commit.
            doc["structures"][0][if annotations { "name" } else { "structure" }] =
                json!("ReplacementType");
            doc["structures"][0]["id"] = json!(format!("str_{}", "b".repeat(64)));
        }
    } else {
        let mut copy = doc["structures"][0].clone();
        copy["when"] = json!({"firmware":["1.00"]});
        if !preserve {
            copy["id"] = json!(format!("str_{}", "b".repeat(64)));
        }
        doc["structures"].as_array_mut().unwrap().push(copy);
        if preserve {
            assert_eq!(doc["structures"][0]["id"], doc["structures"][1]["id"]);
        }
    }
    write(&doc);
    doc["note"] = json!("Structure identity verified");
    write(&doc);
    commit("Verify structure identity or copy its version");
    let read = || {
        let sides = git::fetch(
            &root,
            "batch",
            &cache,
            &mut history_tests::no_host,
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
        .unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        functions(&root, &cache, &sides, &changes, None).unwrap()
    };
    run(&["checkout", "--quiet", "base"]);
    let before = read();
    let alpha = before
        .iter()
        .find(|f| f.id.function.function == atlas_shared::nid("alpha"))
        .unwrap();
    let previous_head = alpha.head.clone();
    let returned = ReviewMark::Returned {
        comment: "Check this structure's field.".into(),
    };
    let path = marks::path(&cache, &root);
    marks::set(
        &path,
        &MarkReview {
            against: Revision(0),
            pr: "batch".into(),
            function: alpha.id.clone(),
            head: previous_head.clone(),
            mark: returned.clone(),
        },
        before,
    )
    .unwrap();
    run(&["checkout", "--quiet", "batch"]);
    let index = usize::from(!migrate);
    doc["structures"][index]["fields"][0]["name"] = json!("corrected");
    write(&doc);
    let corrected = commit("Correct the variant field through an ordinary edit");
    run(&["checkout", "--quiet", "base"]);
    let after = marks::get(&path, "batch", read()).unwrap();
    let alpha = after
        .iter()
        .find(|f| f.id.function.function == atlas_shared::nid("alpha"))
        .unwrap();
    if preserve {
        assert_eq!(alpha.head, corrected);
        assert_eq!(alpha.mark, ReviewMark::Unread);
        assert!(alpha
            .history
            .iter()
            .any(|h| h.head == previous_head && h.mark == returned));
    } else {
        assert_eq!(
            alpha.head, previous_head,
            "control: the disconnected copy has no owner"
        );
        assert_ne!(alpha.head, corrected);
        assert_eq!(alpha.mark, returned);
    }
}

#[test]
fn migrated_source_retake_moves_all_owners_and_returns_with_missing_association_and_equal_id_controls(
) {
    for first_edit in [false, true] {
        // Legacy target, independently migrated target, and target already sharing the source ID.
        for target in ["existing", "verified", "equal"] {
            for preserve in [true, false] {
                retake_lineage(first_edit, target, preserve);
            }
        }
    }
}

fn retake_lineage(first_edit: bool, target: &str, preserve: bool) {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let root = dir.join("repo");
    let cache = dir.join("review");
    let file = "names/ps5/libSynthetic.yaml";
    let source_file = "names/libSynthetic.yaml";
    let nid = atlas_shared::nid("synthetic");
    let layout = format!("libSynthetic:{nid}:arg0");
    for file in [file, source_file] {
        std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
    }
    let run = |args: &[&str]| {
        let output = atlas_shared::git::git()
            .current_dir(&root)
            .args([
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    };
    let write = |file: &str, doc: &Value| {
        std::fs::write(
            root.join(file),
            atlas_choices::names::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
    };
    let commit = |message: &str| {
        run(&["add", "."]);
        run(&["commit", "--quiet", "-m", message]);
        run(&["rev-parse", "HEAD"])
    };
    let migrate = |file: &str| {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(
            crate::commands::structure_ids::migrate(
                &[root.join(file)],
                &mut crate::commands::Io {
                    out: &mut out,
                    err: &mut err
                }
            ),
            0,
            "{err:?}"
        );
        json!(
            atlas_choices::names::read(&std::fs::read_to_string(root.join(file)).unwrap()).unwrap()
        )
    };
    let measured = json!({"library":"libSynthetic", "image":{"firmware":"1.00"}, "functions":{},"structures":{}});
    let mut source = json!({"schema":atlas_choices::names::SCHEMA,"library":"libSynthetic",
        "functions":[{"function":"synthetic","returns":"int32_t"}],
        "structures":[{"id":"str_ad2b36e95721a44bc0f6af73cec83d292f57faf05daf64c9d6b639d2655a3974", "structure":"S","measured":layout,
            "fields":[{"offset":0,"name":"field","type":"int32_t"}]}]});
    write(source_file, &source);
    let mut doc =
        json!({"schema":atlas_choices::names::SCHEMA,"library":"libSynthetic","structures":[]});
    write(file, &doc);
    run(&["init", "--quiet", "-b", "base"]);
    commit("Initial synthetic documents");
    run(&["checkout", "--quiet", "-b", "batch"]);
    let initial = crate::take::offer(
        &nid,
        "ps4",
        source.as_object().unwrap(),
        &measured,
        None,
        &[],
    )
    .unwrap();
    doc["structures"] = json!(initial.structures);
    for name in ["alpha", "beta"] {
        doc["structures"][0]["note"] = json!(name);
        write(file, &doc);
        commit(&format!(
            "data: libSynthetic {}\n\nModel: synthetic/model\nPlatform: ps5\nFirmware: 1.00",
            atlas_shared::nid(name)
        ));
    }
    if target == "verified" {
        doc = migrate(file);
        doc["structures"][0]["note"] = json!("Explicit target identity verified");
        write(file, &doc);
        commit("Verify the independently owned target identity");
    }
    if first_edit {
        let text = std::fs::read_to_string(root.join(source_file)).unwrap();
        let mut editing = crate::Session::from_parts(
            crate::NamesPath::new(root.join(source_file)).unwrap(),
            measured.clone(),
            Some(&text),
        )
        .unwrap();
        editing
            .set_field(&layout, 0, crate::Part::Name, "source_field")
            .unwrap();
        source = json!(editing.names());
        write(source_file, &source);
    } else {
        source = migrate(source_file);
    }
    if target == "equal" && !first_edit {
        source["structures"][0]["note"] = json!("Source already migrated");
        write(source_file, &source);
    }
    if target != "equal" {
        source["structures"][0]["id"] = json!(format!("str_{}", "b".repeat(64)));
    }
    source["structures"][0]["note"] = json!("Source identity verified");
    write(source_file, &source);
    commit("Verify the source ID through migration or edit");
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    let mut editing = crate::Session::from_parts(
        crate::NamesPath::new(root.join(file)).unwrap(),
        measured.clone(),
        Some(&text),
    )
    .unwrap();
    let offer = crate::take::offer(
        &nid,
        "ps4",
        source.as_object().unwrap(),
        &measured,
        None,
        doc["structures"].as_array().unwrap(),
    )
    .unwrap();
    editing.write_take(&nid, &offer).unwrap();
    let mut replacement = json!(editing.names());
    assert_eq!(
        replacement["structures"][0]["id"],
        source["structures"][0]["id"]
    );
    let repeat = crate::take::offer(
        &nid,
        "ps4",
        source.as_object().unwrap(),
        &measured,
        Some(&replacement["functions"][0]),
        replacement["structures"].as_array().unwrap(),
    )
    .unwrap();
    assert_eq!(repeat.there.here, atlas_api::HereHolds::Taken);
    editing.write_take(&nid, &repeat).unwrap();
    assert_eq!(
        json!(editing.names()),
        replacement,
        "retaking again records no duplicate association"
    );
    let associated = replacement["structures"][0].clone();
    if target == "equal" {
        assert!(
            associated.get("previous_ids").is_none(),
            "equal ID is unchanged"
        );
    } else {
        assert_eq!(associated["previous_ids"].as_array().unwrap().len(), 1);
    }
    if !preserve {
        // Control: reproduce the reviewed bug by discarding only the recorded association.
        replacement["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("previous_ids");
    }
    write(file, &replacement);
    let retaken = commit("Retake the source after its ID assignment");
    run(&["checkout", "--quiet", "base"]);
    let read = || {
        let sides = git::fetch(
            &root,
            "batch",
            &cache,
            &mut history_tests::no_host,
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
        .unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        (
            functions(&root, &cache, &sides, &changes, None).unwrap(),
            sides,
        )
    };
    let previous_owners = [atlas_shared::nid("alpha"), atlas_shared::nid("beta")];
    let (before, sides) = read();
    let before: Vec<_> = before
        .into_iter()
        .filter(|f| previous_owners.contains(&f.id.function.function))
        .collect();
    assert_eq!(before.len(), 2);
    let history = git::history(&root, &cache, &sides, None, &|| Ok(())).unwrap();
    let changed = &history
        .iter()
        .find(|(sha, _, _)| sha == &retaken)
        .unwrap()
        .2;
    let states: Vec<_> = changed
        .changes
        .iter()
        .filter(|c| c.kind == ChangeKind::Structure)
        .map(|c| c.state)
        .collect();
    let connected = preserve || target == "equal";
    assert_eq!(states.len(), if connected { 1 } else { 2 });
    if connected {
        assert_eq!(states[0], atlas_api::ChangeState::Changed);
    } else {
        assert!(states.contains(&atlas_api::ChangeState::Added));
        assert!(states.contains(&atlas_api::ChangeState::Removed));
    }
    let path = marks::path(&cache, &root);
    let returned = ReviewMark::Returned {
        comment: "Recheck the shared field.".into(),
    };
    for function in &before {
        marks::set(
            &path,
            &MarkReview {
                against: Revision(0),
                pr: "batch".into(),
                function: function.id.clone(),
                head: function.head.clone(),
                mark: returned.clone(),
            },
            before.clone(),
        )
        .unwrap();
    }
    run(&["checkout", "--quiet", "batch"]);
    let text = std::fs::read_to_string(root.join(file)).unwrap();
    let mut editing = crate::Session::from_parts(
        crate::NamesPath::new(root.join(file)).unwrap(),
        measured,
        Some(&text),
    )
    .unwrap();
    editing
        .set_field(&layout, 0, crate::Part::Name, "corrected_field")
        .unwrap();
    write(file, &json!(editing.names()));
    let corrected = commit("Correct the retaken structure field");
    run(&["checkout", "--quiet", "base"]);
    let after = marks::get(&path, "batch", read().0).unwrap();
    let after: Vec<_> = after
        .into_iter()
        .filter(|f| previous_owners.contains(&f.id.function.function))
        .collect();
    assert_eq!(after.len(), 2);
    for function in after {
        let previous = before.iter().find(|old| old.id == function.id).unwrap();
        if connected {
            assert_eq!(function.head, corrected);
            assert_eq!(function.mark, ReviewMark::Unread);
            assert!(function
                .history
                .iter()
                .any(|h| h.head == previous.head && h.mark == returned));
        } else {
            assert_eq!(
                function.head, previous.head,
                "without association the prior owner's head does not advance"
            );
            assert_eq!(function.mark, returned);
        }
    }
}

#[test]
fn a_details_choice_keeps_the_function_it_is_of_with_shared_and_ownerless_controls() {
    let id = |function: &str| atlas_api::ReviewFunctionId {
        platform: "ps4".into(),
        firmware: "11.00".into(),
        function: atlas_api::FunctionId::base("libSynthetic", function),
    };
    let change = |owner: Option<&str>, function: Option<&str>| atlas_api::ReviewChange {
        id: 0,
        library: "libSynthetic".into(),
        file: String::new(),
        kind: ChangeKind::Local,
        subject: String::new(),
        state: atlas_api::ChangeState::Added,
        function: function.map(|f| id(f).function),
        owner: owner.map(id),
        fields: vec![],
        sources: vec![],
        choices: vec![],
    };
    let own = id("fn_100");
    let of = |c: &atlas_api::ReviewChange| super::sides::choice_function(c, &own);
    assert_eq!(of(&change(Some("fn_200"), None)), Some(id("fn_200")));
    assert_eq!(of(&change(Some("fn_100"), None)), Some(own.clone()));
    // An entry of several firmwares has no one owner: the function it is of says whose it is.
    assert_eq!(of(&change(None, Some("fn_100"))), Some(own.clone()));
    assert_eq!(of(&change(None, Some("fn_200"))), Some(id("fn_200")));
    // Control: a global or a structure is of no one function.
    assert_eq!(of(&change(None, None)), None);
}
