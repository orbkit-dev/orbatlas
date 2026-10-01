// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The cut of a run's klog from its raw capture masks the console's user id (ps4-abi ABI-167,
//! docs/klog-cut.md): the decimal after `user id `, and each int32 of sceUserServiceGetLoginUserIdList's
//! list inside its written extent that is neither -1 nor a fill. Every other byte is the capture's.
//! Each rule is paired with its control: without the rule the id is there, and a value that is not a
//! user id (a handle, an rc, -1, a fill, a byte past the extent, another tag's dump) is kept.

use std::collections::BTreeSet;

use atlas_measure::hardware::{self, cut, extract, mask_user_ids, user_id_tags, USER_TOKEN};
use serde_json::json;

/// A raw capture as the console's klog client saves it: the shell's lines around a run's, the id in
/// both forms the harness prints it, and the same digits where they are not a user id.
const RAW: &str = "\
23:12:04.187 <118>[Theme/I] : ActiveUserChanged : From : [BLUE(userId = 5eed1d00)]
23:12:10.185 <118>sce.usinit  sceUserServiceInitialize rc 0x00000000   <- want 0x00000000
23:12:10.185 <118>sce.users     rc 0/0, wrote [0, 16) = 16 bytes; 0 hole(s) totalling 0 bytes; 0 byte(s) in the 0xAA run only, 0 in the 0x55 run only   <- want rc 0/0 and 16 bytes = 4 x int32
23:12:10.185 <118>sce.users     0000: 00 1d ed 5e ff ff ff ff  12 34 56 78 ff ff ff ff  00 1d ed 5e aa aa aa aa  aa aa aa aa aa aa aa aa
23:12:10.185 <118>sce.pad     scePadInit rc 0x00000000, user id 1592597760, handle 1592597760   <- want rc 0, a real user id (not -1), and a handle > 0
23:12:10.185 <118>sce.pad2    scePadInit rc 0x00000000, user id -1, handle 62784768   <- want rc 0, a real user id (not -1)
23:12:10.185 <118>sce.padstate  0000: 00 1d ed 5e 00 00 00 00  00 00 00 00 00 00 00 00  00 00 80 3f 00 00 00 00  00 00 00 00 00 00 00 00
23:12:11.000 <118>[Shell/I] : not the harness's
";

/// The record of the run RAW holds: `users` is the list, `padstate` is not.
fn record() -> serde_json::Value {
    json!({"targets": {
        "users": {"function": "sceUserServiceGetLoginUserIdList"},
        "padstate": {"function": "scePadReadState"},
    }})
}

#[test]
fn the_cut_masks_both_forms_of_the_user_id() {
    let kept = cut(RAW, 1, 9, &record());
    let lines: Vec<&str> = kept.lines().collect();
    assert_eq!(6, lines.len(), "{kept}");
    assert_eq!(
        "23:12:10.185 <118>sce.users     0000: <user> ff ff ff ff  <user> ff ff ff ff  00 1d ed 5e aa aa aa aa  aa aa aa aa aa aa aa aa",
        lines[2]
    );
    assert!(
        lines[3].starts_with(
            "23:12:10.185 <118>sce.pad     scePadInit rc 0x00000000, user id <user>, handle 1592597760   <- "
        ),
        "{}",
        lines[3]
    );
    // The control: the same range without the rule holds the id in both forms.
    let bare = extract(RAW, 1, 9);
    assert!(bare.contains("user id 1592597760") && bare.contains("0000: 00 1d ed 5e"));
    assert_eq!(bare.lines().count(), lines.len());
}

/// Only a user id is masked: a handle with the same digits, an rc, -1, a fill, an int32 past the
/// written extent, another tag's dump with the same bytes, and the shell's own line (outside the cut)
/// are kept, byte for byte.
#[test]
fn nothing_that_is_not_a_user_id_is_masked() {
    let kept = cut(RAW, 1, 9, &record());
    let bare = extract(RAW, 1, 9);
    let changed: Vec<(&str, &str)> = bare
        .lines()
        .zip(kept.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(2, changed.len(), "{changed:#?}");
    assert!(kept.contains("handle 1592597760"), "the handle");
    assert!(kept.contains("rc 0x00000000"), "the rc");
    assert!(kept.contains("user id -1"), "no user");
    assert!(
        kept.contains("<118>sce.padstate  0000: 00 1d ed 5e"),
        "another tag's dump"
    );
    assert!(
        kept.contains("ff ff ff ff  00 1d ed 5e aa aa aa aa"),
        "the int32 at 16, past the extent [0, 16)"
    );
    // A dump with no extent before it masks every int32 but -1 and the fills.
    let unstated =
        "00:00:00.000 <118>sce.users     0000: 01 00 00 00 ff ff ff ff  aa aa aa aa 55 55 55 55\n";
    let tags: BTreeSet<String> = ["users".to_string()].into();
    assert_eq!(
        "00:00:00.000 <118>sce.users     0000: <user> ff ff ff ff  aa aa aa aa 55 55 55 55\n",
        mask_user_ids(unstated, &tags)
    );
    // And a run whose record names no list masks only the decimal form.
    let none = mask_user_ids(&bare, &BTreeSet::new());
    assert!(none.contains("0000: 00 1d ed 5e ff ff ff ff  12 34"));
    assert!(none.contains("user id <user>"));
}

/// A klog already masked is its own mask, so the gate's check can hold a masked klog to its raw
/// capture byte for byte.
#[test]
fn the_mask_is_idempotent_and_the_tags_are_the_records() {
    let tags = user_id_tags(&record());
    assert_eq!(BTreeSet::from(["users".to_string()]), tags);
    let once = mask_user_ids(&extract(RAW, 1, 9), &tags);
    assert_eq!(once, mask_user_ids(&once, &tags));
    assert!(once.contains(USER_TOKEN));
}

/// `verify_raw` holds a klog to its capture with the rule: the masked cut is accepted, and the klog
/// cut before the rule, byte for byte as ps4-abi cut it, is refused.
#[test]
fn the_raw_check_holds_a_klog_to_the_masked_cut() {
    let dir = std::env::temp_dir().join(format!("atlas-measure-klog-cut-{}", std::process::id()));
    let (hw, raw) = (dir.join("hardware"), dir.join("raw"));
    std::fs::create_dir_all(&hw).expect("mkdir");
    std::fs::create_dir_all(&raw).expect("mkdir");
    std::fs::write(raw.join("cap.log"), RAW).expect("write");
    let mut run = record();
    run["log"] = json!("r.klog");
    run["raw_capture"] =
        json!({"file": "cap.log", "sha256": atlas_shared::sha256(RAW.as_bytes()), "lines": [1, 9]});
    run["corroboration"] = json!([]);
    std::fs::write(hw.join("r.json"), run.to_string()).expect("write");
    std::fs::write(hw.join("r.klog"), cut(RAW, 1, 9, &run)).expect("write");
    assert_eq!(Ok(1), hardware::verify_raw(&hw, &raw));
    std::fs::write(hw.join("r.klog"), extract(RAW, 1, 9)).expect("write");
    let e = hardware::verify_raw(&hw, &raw).expect_err("the id is in the klog");
    assert!(e.contains("the user ids masked"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// ps4-abi's committed klogs (b2e04c4), which predate the rule: masked by their records, not one of
/// the owner's console's ids is left in either form, and only the lines that held it changed.
#[test]
fn no_user_id_is_left_in_ps4_abis_klogs_once_masked() {
    let dir = atlas_testkit::reference::root().join("hardware");
    let mut masked_runs = 0;
    let mut seen = 0;
    let mut records = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("hardware/").flatten() {
        let path = entry.path();
        if path.join("run.json").is_file() {
            records.push(path.join("run.json"));
        } else if path.extension().is_some_and(|e| e == "json") {
            records.push(path);
        }
    }
    for path in records {
        let record: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("a record")).expect("JSON");
        let Some(log) = record["log"].as_str() else {
            continue;
        };
        let text = std::fs::read_to_string(path.parent().expect("a dir").join(log)).expect("klog");
        let masked = mask_user_ids(&text, &user_id_tags(&record));
        seen += 1;
        for id in ["1592597760", "00 1d ed 5e"] {
            assert!(!masked.contains(id), "{}: {id}", path.display());
        }
        let changed = text
            .lines()
            .zip(masked.lines())
            .filter(|(a, b)| a != b)
            .count();
        let held = text
            .lines()
            .filter(|l| l.contains("1592597760") || l.contains("00 1d ed 5e"))
            .count();
        assert_eq!(held, changed, "{}", path.display());
        masked_runs += usize::from(changed > 0);
    }
    assert!(seen >= 15, "{seen} runs");
    // The control: the six runs ps4-abi cut with the id in them.
    assert_eq!(6, masked_runs);
}
