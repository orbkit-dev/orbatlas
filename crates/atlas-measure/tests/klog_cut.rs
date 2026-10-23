// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The cut of a run's klog from its raw capture masks the console's user id (ps4-abi ABI-167,
//! docs/klog-cut.md): the decimal after `user id `, and each int32 of sceUserServiceGetLoginUserIdList's
//! list inside its written extent that is neither -1 nor a fill. Every other byte is the capture's.
//! Each rule is paired with its control: without the rule the id is there, and a value that is not a
//! user id (a handle, an rc, -1, a fill, a byte past the extent, another tag's dump) is kept.

use std::collections::BTreeSet;

use atlas_format::validate::hardware::validate;
use atlas_measure::hardware::{self, cut, extract, mask_user_ids, user_id_tags, USER_TOKEN};
use serde_json::json;
use serde_json::Value;

/// An invented capture in the shape the console's klog client saves (ATL-9.11): the shell's
/// lines around a run's, the id in both forms the harness prints it, and the same digits where
/// they are not a user id. 0x5eed1d00 (1592597760), like every value here, is invented.
const RAW: &str = "\
09:30:01.250 <118>[Theme/I] : ActiveUserChanged : From : [BLUE(userId = 5eed1d00)]
09:30:07.500 <118>sce.usinit  sceUserServiceInitialize rc 0x00000000   <- want 0x00000000
09:30:07.500 <118>sce.users     rc 0/0, wrote [0, 16) = 16 bytes; 0 hole(s) totalling 0 bytes; 0 byte(s) in the 0xAA run only, 0 in the 0x55 run only   <- want rc 0/0 and 16 bytes = 4 x int32
09:30:07.500 <118>sce.users     0000: 00 1d ed 5e ff ff ff ff  12 34 56 78 ff ff ff ff  00 1d ed 5e aa aa aa aa  aa aa aa aa aa aa aa aa
09:30:07.500 <118>sce.pad     scePadInit rc 0x00000000, user id 1592597760, handle 1592597760   <- want rc 0, a non-sentinel user id (not -1), and a handle > 0
09:30:07.500 <118>sce.pad2    scePadInit rc 0x00000000, user id -1, handle 50397184   <- want rc 0, a non-sentinel user id (not -1)
09:30:07.500 <118>sce.padstate  0000: 00 1d ed 5e 00 00 00 00  00 00 00 00 00 00 00 00  00 00 80 3f 00 00 00 00  00 00 00 00 00 00 00 00
09:30:08.000 <118>[Shell/I] : not the harness's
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
        "09:30:07.500 <118>sce.users     0000: <user> ff ff ff ff  <user> ff ff ff ff  00 1d ed 5e aa aa aa aa  aa aa aa aa aa aa aa aa",
        lines[2]
    );
    assert!(
        lines[3].starts_with(
            "09:30:07.500 <118>sce.pad     scePadInit rc 0x00000000, user id <user>, handle 1592597760   <- "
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

/// What is wrong with the runs under `dir` for decision-14: a record or a klog holding an id in a
/// form the text rules read, or a klog that is not its own mask; and how many klogs were read.
fn unmasked_runs(dir: &std::path::Path) -> (Vec<String>, usize) {
    let mut records = Vec::new();
    for entry in std::fs::read_dir(dir).expect("hardware/").flatten() {
        let path = entry.path();
        if path.join("run.json").is_file() {
            records.push(path.join("run.json"));
        } else if path.extension().is_some_and(|e| e == "json") {
            records.push(path);
        }
    }
    let mut wrong = Vec::new();
    let mut seen = 0;
    for path in records {
        let shown = path.display();
        let text = std::fs::read_to_string(&path).expect("a record");
        let record: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        if atlas_format::hardware::holds_user_id(&text) {
            wrong.push(format!("{shown}: the record holds a user id"));
        }
        let Some(log) = record["log"].as_str() else {
            continue;
        };
        let klog = std::fs::read_to_string(path.parent().expect("a dir").join(log)).expect("klog");
        seen += 1;
        if mask_user_ids(&klog, &user_id_tags(&record)) != klog {
            wrong.push(format!("{shown}: its klog is not its own mask"));
        }
        if atlas_format::hardware::holds_user_id(&klog) {
            wrong.push(format!("{shown}: its klog holds a user id"));
        }
    }
    (wrong, seen)
}

/// A rule over orbdata's committed klogs at its HEAD (cut with the rule, ATL-9.2; decision-22): each
/// is its own mask, and neither a record nor a klog holds an id in a form the text rules read. The
/// controls, over the synthetic run that measured the login list (atlas-testkit's
/// synthetic/hardware): it passes, and a planted broken copy of it with the id put back fails, the
/// id masked again only on the line that held it.
#[test]
fn no_user_id_is_left_in_the_references_klogs() {
    let (wrong, seen) = unmasked_runs(&atlas_testkit::reference::root().join("hardware"));
    assert_eq!(wrong, Vec::<String>::new());
    assert!(seen > 0, "no klog read");
    assert_eq!(
        unmasked_runs(&atlas_testkit::synthetic("hardware/runs")),
        (vec![], 3)
    );
    let (klog, record) = masked_run();
    let tags = user_id_tags(&serde_json::from_str(&record).expect("JSON"));
    let planted = klog.replacen(&format!("user id {USER_TOKEN}"), "user id 1592597760", 1);
    assert_ne!(planted, klog, "the plant took");
    let s = std::env::temp_dir().join(format!("atlas-measure-unmasked-{}", std::process::id()));
    std::fs::create_dir_all(&s).expect("mkdir");
    std::fs::write(s.join(format!("{LIST_RUN}.klog")), &planted).expect("write");
    std::fs::write(s.join(format!("{LIST_RUN}.json")), &record).expect("write");
    let (wrong, _) = unmasked_runs(&s);
    let _ = std::fs::remove_dir_all(&s);
    assert_eq!(wrong.len(), 2, "{wrong:#?}");
    let again = mask_user_ids(&planted, &tags);
    assert_eq!(again, klog);
    let changed = planted
        .lines()
        .zip(again.lines())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(1, changed);
}

// --- decision-14: a masked run ingests, and an unmasked id is refused ---------------------------

/// The synthetic run that measured the login list (atlas-testkit's synthetic/hardware, every value
/// invented), its klog and record masked (decision-14).
const LIST_RUN: &str = "2026-01-10-synth-a";

/// `LIST_RUN`'s klog and record as they are written.
fn masked_run() -> (String, String) {
    let dir = atlas_testkit::synthetic("hardware/runs");
    let read = |ext: &str| {
        std::fs::read_to_string(dir.join(format!("{LIST_RUN}.{ext}"))).expect("written")
    };
    (read("klog"), read("json"))
}

/// The run's two files in a scratch hardware/, ingested over the synthetic runs' ps4libdoc tables.
fn ingest_run(
    klog: &str,
    record: &str,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "atlas-measure-masked-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join(format!("{LIST_RUN}.klog")), klog).expect("write");
    std::fs::write(dir.join(format!("{LIST_RUN}.json")), record).expect("write");
    let got = hardware::ingest(&dir, &atlas_testkit::synthetic("hardware/ps4libdoc"));
    let _ = std::fs::remove_dir_all(&dir);
    got
}

fn refused(got: Result<std::collections::BTreeMap<String, String>, String>, want: &str) {
    match got {
        Ok(_) => panic!("accepted; wanted a refusal saying {want:?}"),
        Err(e) => assert!(e.contains(want), "refused, but for {e:?}, not {want:?}"),
    }
}

/// A masked group is four written bytes of unknown value: the extent, the size (16) and the
/// corroboration are what an unmasked run gives, `first_fill_dump` keeps `<user>`, and the file is valid with no id
/// in it. The control: the klog with the id put back is refused.
#[test]
fn a_masked_run_ingests_to_the_same_numbers_and_holds_no_id() {
    let (klog, record) = masked_run();
    let files = ingest_run(&klog, &record).expect("the masked run ingests");
    let text = &files["libSceUserService.json"];
    let doc: Value = serde_json::from_str(text).expect("JSON");
    let key = "libSceUserService:fPhymKNvK-A:arg0";
    assert_eq!(16, doc["structures"][key]["size"]["bytes"]);
    let obs = &doc["structures"][key]["observations"][0];
    assert_eq!(json!({"first": 0, "end": 16}), obs["written"]);
    assert!(
        obs["first_fill_dump"]
            .as_str()
            .is_some_and(|d| d.starts_with("<user> ff ff ff ff ff ff ff ff")),
        "{obs}"
    );
    let c = &doc["structures"][key]["corroboration"][0];
    assert_eq!(
        ("<user>", "user id <user>"),
        (
            c["bytes"].as_str().unwrap_or(""),
            c["reads_as"].as_str().unwrap_or("")
        )
    );
    assert_eq!(
        Vec::<String>::new(),
        validate(&doc)
            .into_iter()
            .map(|f| f.code.to_string())
            .collect::<Vec<_>>()
    );
    assert!(!atlas_format::hardware::holds_user_id(text), "{text}");
    refused(
        ingest_run(
            &klog.replace("user id <user>", "user id 1592597760"),
            &record,
        ),
        "its klog holds a user id",
    );
}

/// Each place an id could stay unmasked is refused, each beside the masked run passing above.
#[test]
fn an_unmasked_id_in_the_record_or_the_klog_is_refused() {
    let (klog, record) = masked_run();
    // The record's reads_as, as ps4-abi's record wrote it before decision-14.
    refused(
        ingest_run(
            &klog,
            &record.replace("user id <user>", "user id 0x5eed1d00"),
        ),
        "the record quotes a user id",
    );
    // The quoted shell line.
    refused(
        ingest_run(
            &klog,
            &record.replacen("userId = <user>", "userId = 5eed1d00", 1),
        ),
        "the record quotes a user id",
    );
    // The bytes, which no text rule reads: the masked dump does not hold them.
    refused(
        ingest_run(
            &klog,
            &record.replace("\"bytes\": \"<user>\"", "\"bytes\": \"00 1d ed 5e\""),
        ),
        "does not hold",
    );
    // The klog's decimal, and its list.
    refused(
        ingest_run(
            &klog.replace("user id <user>", "user id 1592597760"),
            &record,
        ),
        "its klog holds a user id",
    );
    refused(
        ingest_run(
            &klog.replacen("0000: <user>", "0000: 00 1d ed 5e", 1),
            &record,
        ),
        "its klog holds a user id",
    );
    // A masked group where no login list is: scePadReadState's dump.
    let elsewhere = klog.replacen(
        "sce.padstate  0000: 00 00 00 00",
        "sce.padstate  0000: <user>",
        1,
    );
    assert_ne!(klog, elsewhere);
    refused(ingest_run(&elsewhere, &record), "whose target is not");
}

/// The validator holds measured/hardware to decision-14: an id in any string, and a dump word that
/// is neither hex nor `<user>`, are refused; the ingested masked file, unperturbed, is valid.
#[test]
fn the_validator_refuses_an_id_and_any_other_token() {
    let (klog, record) = masked_run();
    let files = ingest_run(&klog, &record).expect("ingests");
    let doc: Value = serde_json::from_str(&files["libSceUserService.json"]).expect("JSON");
    let codes = |d: &Value| {
        validate(d)
            .into_iter()
            .map(|f| f.code.to_string())
            .collect::<Vec<_>>()
    };
    assert!(codes(&doc).is_empty());
    let key = "libSceUserService:fPhymKNvK-A:arg0";
    let mut planted = doc.clone();
    planted["structures"][key]["corroboration"][0]["reads_as"] = json!("user id 0x5eed1d00");
    assert_eq!(vec!["unmasked-user-id"], codes(&planted));
    let mut planted = doc.clone();
    planted["structures"][key]["corroboration"][0]["source"]["text"] =
        json!("[BLUE(userId = 5eed1d00)]");
    assert_eq!(vec!["unmasked-user-id"], codes(&planted));
    let mut planted = doc.clone();
    let dump = planted["structures"][key]["observations"][0]["first_fill_dump"]
        .as_str()
        .expect("a dump")
        .replacen(USER_TOKEN, "<usr>", 1);
    planted["structures"][key]["observations"][0]["first_fill_dump"] = json!(dump);
    assert_eq!(vec!["bad-dump"], codes(&planted));
    let mut planted = doc;
    planted["structures"][key]["corroboration"][0]["bytes"] = json!("00 1d zz 5e");
    assert_eq!(vec!["bad-dump"], codes(&planted));
}

/// `cut_from_raw` writes each klog as the cut makes it from its capture, which `verify_raw` then
/// accepts; a corroboration quotes the capture's line masked. The controls: the quote unmasked is
/// refused, and a capture of other bytes than the record's sha256 writes nothing.
#[test]
fn the_klogs_are_cut_again_from_their_captures_and_the_quotes_held_masked() {
    let dir = std::env::temp_dir().join(format!("atlas-measure-cut-from-{}", std::process::id()));
    let (hw, raw) = (dir.join("hardware"), dir.join("raw"));
    std::fs::create_dir_all(&hw).expect("mkdir");
    std::fs::create_dir_all(&raw).expect("mkdir");
    std::fs::write(raw.join("cap.log"), RAW).expect("write");
    let mut run = record();
    run["log"] = json!("r.klog");
    run["raw_capture"] =
        json!({"file": "cap.log", "sha256": atlas_shared::sha256(RAW.as_bytes()), "lines": [1, 9]});
    let quote = |text: &str| json!([{"source": {"raw_line": 1, "text": text}}]);
    run["corroboration"] =
        quote("09:30:01.250 <118>[Theme/I] : ActiveUserChanged : From : [BLUE(userId = <user>)]");
    std::fs::write(hw.join("r.json"), run.to_string()).expect("write");
    std::fs::write(hw.join("r.klog"), extract(RAW, 1, 9)).expect("write");
    assert_eq!(Ok(1), hardware::cut_from_raw(&hw, &raw));
    assert_eq!(
        cut(RAW, 1, 9, &run),
        std::fs::read_to_string(hw.join("r.klog")).expect("read")
    );
    assert_eq!(Ok(1), hardware::verify_raw(&hw, &raw));
    run["corroboration"] =
        quote("09:30:01.250 <118>[Theme/I] : ActiveUserChanged : From : [BLUE(userId = 5eed1d00)]");
    std::fs::write(hw.join("r.json"), run.to_string()).expect("write");
    let e = hardware::verify_raw(&hw, &raw).expect_err("the quote holds the id");
    assert!(e.contains("is not the text quoted"), "{e}");
    std::fs::write(hw.join("r.klog"), "kept\n").expect("write");
    std::fs::write(raw.join("cap.log"), format!("{RAW}more\n")).expect("write");
    let e = hardware::cut_from_raw(&hw, &raw).expect_err("another capture");
    assert!(e.contains("sha256 is not"), "{e}");
    assert_eq!(
        "kept\n",
        std::fs::read_to_string(hw.join("r.klog")).expect("read")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
