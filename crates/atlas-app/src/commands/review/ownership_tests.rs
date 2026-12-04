// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Ownership follows the format's entry identity through ordinary corrections, even when the
//! annotation directly describes a different function from the one that submitted it.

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
            Self::Structure => "structures",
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
            Self::Object => ChangeKind::Object,
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::Label | Self::Object => "names/libSynthetic.yaml",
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
            // Structures have no address or immutable ID in the format. A field rename
            // preserves the enclosing type identity; renaming the type awaits a schema decision.
            Self::Structure => json!({"name": format!("SyntheticType{index}"), "size": 4,
                "fields": [{"offset": 0, "size": 4, "name": name, "type": "int32_t"}]}),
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
fn renaming_an_owned_structure_field_invalidates_the_submitters_return() {
    correction(Entry::Structure);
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
    let dir = std::env::temp_dir().join(format!(
        "atlas-review-ownership-{entry:?}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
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
    let submit = |name| {
        run(&["add", "."]);
        run(&[
            "commit",
            "--quiet",
            "-m",
            &format!(
                "data: libSynthetic {}\n\nModel: synthetic/model\nPlatform: ps4\nFirmware: 11.00",
                atlas_shared::nid(name)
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
        let sides = git::fetch(&root, "batch", &cache, &mut |_| {}).unwrap();
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files);
        (functions(&root, &cache, &sides, &changes).unwrap(), changes)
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
