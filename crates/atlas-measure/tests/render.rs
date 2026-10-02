// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-96: how measured/ is written, and the proof that writing it smaller changed no fact.

use atlas_measure::ingest::{render, SHORT_ARRAY};
use serde_json::{json, Value};

use atlas_testkit::reference::git;

fn pretty(doc: &Value) -> String {
    serde_json::to_string_pretty(doc).expect("renders") + "\n"
}

fn sha256(text: &str) -> String {
    atlas_shared::sha256(text.as_bytes())
}

/// An array of scalars goes on one line; an array holding an object or an array, and a long one,
/// stay one element per line, and everything else is serde_json's pretty form. The controls: the
/// same document with no short array is byte for byte what serde_json writes, and one byte past
/// `SHORT_ARRAY` puts an array back on its own lines.
#[test]
fn a_short_array_of_scalars_is_one_line_and_nothing_else_moves() {
    let doc = json!({
        "b": [null, null, null, null, null, null],
        "a": {"mixed": [1, {"x": "y"}], "empty": [], "none": {}, "flags": [true, false]},
        "long": ["x".repeat(40), "x".repeat(40), "x".repeat(40)],
    });
    let text = render(&doc);
    assert_eq!(
        text,
        "{\n  \"a\": {\n    \"empty\": [],\n    \"flags\": [true, false],\n    \"mixed\": [\n      1,\n      \
         {\n        \"x\": \"y\"\n      }\n    ],\n    \"none\": {}\n  },\n  \"b\": [null, null, null, null, null, \
         null],\n  \"long\": [\n    \"{x}\",\n    \"{x}\",\n    \"{x}\"\n  ]\n}\n"
            .replace("{x}", &"x".repeat(40))
    );
    assert_eq!(doc, serde_json::from_str::<Value>(&text).expect("parses"));

    let no_short = json!({"a": {"mixed": [1, {"x": "y"}], "empty": [], "none": {}}, "n": 3});
    assert_eq!(pretty(&no_short), render(&no_short));
    assert_ne!(pretty(&doc), text, "the control: the short arrays differ");

    // `[1, "…"]`: exactly SHORT_ARRAY bytes, then one more.
    let fits = |extra: usize| {
        let s = "y".repeat(SHORT_ARRAY - 7 + extra);
        (json!({ "k": [1, s] }), format!("[1, \"{s}\"]"))
    };
    let (at_limit, line) = fits(0);
    assert_eq!(SHORT_ARRAY, line.len());
    assert!(render(&at_limit).contains(&line), "{}", render(&at_limit));
    let (past, line) = fits(1);
    assert_eq!(SHORT_ARRAY + 1, line.len());
    assert_eq!(pretty(&past), render(&past));
}

/// Keys are sorted, every scalar is written as serde_json writes it, and a document read back is
/// the document. The control: keys given out of order come back sorted.
#[test]
fn scalars_and_keys_are_written_as_serde_json_writes_them() {
    let doc = json!({
        "z": "⚠ \"quoted\" \\ back\tslash\n\u{1}",
        "a": [-1, 18446744073709551615u64, 0.5, "é", null],
        "m": {"b": 1, "a": 2},
    });
    let text = render(&doc);
    assert_eq!(doc, serde_json::from_str::<Value>(&text).expect("parses"));
    let scalars = json!({"z": doc["z"], "m": doc["m"]});
    assert_eq!(pretty(&scalars), render(&scalars));
    assert!(
        text.find("\"a\":") < text.find("\"m\":") && text.find("\"m\":") < text.find("\"z\":"),
        "{text}"
    );
    assert!(
        text.contains("[-1, 18446744073709551615, 0.5, \"é\", null]"),
        "{text}"
    );
}

/// Every file under ps4-abi's measured/ at b2e04c4 (a library's, a corpus's and the hardware's) is
/// what `render` writes of it, so every writer of measured/ writes one form. The control: serde_json's
/// own pretty form is not that form for any file that holds a short array of scalars, which `render`
/// puts on one line (a small corpus file may hold none, and then the two forms agree).
#[test]
fn every_measured_file_is_what_render_writes() {
    let files: Vec<String> = atlas_testkit::reference::listed("measured")
        .into_iter()
        .filter(|f| f.ends_with(".json"))
        .collect();
    for dir in ["callers", "hardware"] {
        assert!(
            files.iter().any(|f| f.contains(&format!("/{dir}/"))),
            "no file under measured/{dir}"
        );
    }
    let mut with_short = 0;
    for file in &files {
        let text = atlas_testkit::reference::text(file);
        let doc: Value = serde_json::from_str(&text).expect("parses");
        assert!(render(&doc) == text, "{file}: not what render writes");
        if has_short_array(&doc) {
            with_short += 1;
            assert_ne!(
                pretty(&doc),
                text,
                "{file}: holds a short array, yet is serde_json's pretty form"
            );
        }
    }
    assert!(
        with_short > 0,
        "no file under measured/ holds a short array"
    );
}

// --- the regeneration (ps4-abi ABI-96) -------------------------------------------------------------------

/// The last commit whose measured/ was written before ps4-abi ABI-96: ps4-abi/3, ps4-abi-callers/1.
/// orbdata's, the reference's history (ps4-abi's e6ab860 as git filter-repo rewrote it, ATL-9.1
/// and ATL-9.11: the same measured/ tree).
const BEFORE: &str = "9091f2106387b5b6e9054e6d56d2b9be1401664e";
/// The measuring digests before and after ps4-abi ABI-96: the regeneration's only other difference.
const BEFORE_DIGEST: &str =
    "sha256:998bf7cb0fa1aed3cb089f59b0efb164310cc023afad2e476dde8cec21c4de96";
const AFTER_DIGEST: &str =
    "sha256:ef81c55250464e9f3bf436554fbaed29fff9f5f02cf1bdf74f1cd5f1fe37d330";

/// The sha256 of every file ps4-abi ABI-96's regeneration wrote, at AFTER_DIGEST (recorded in its notes).
/// measured/hardware/libSceUserService.json's is the file as ATL-9.11's rewrite of orbdata masked it.
const AFTER: &[(&str, &str)] = &[
    (
        "measured/callers/cusa-03173/libkernel.json",
        "e0e744489541982598eb05ac268a40db1b99c490212ef82a56c9b95414c14f80",
    ),
    (
        "measured/callers/cusa-03173/libSceIme.json",
        "e0c2b1ba8979a0f09c456a6a51c81c776ab3672b0154bb00f1144d54a18880bf",
    ),
    (
        "measured/callers/cusa-03173/libSceImeDialog.json",
        "b827b3e84d1b5f529ba149c5f3894f8067ccf767583a2c9f355ea5625eece86c",
    ),
    (
        "measured/callers/cusa-03173/libSceKeyboard.json",
        "ad10c27f15eff17946094f1bfc76c7a6638403bc4c5534f28606abf02c1c563c",
    ),
    (
        "measured/callers/cusa-03173/libScePad.json",
        "5a87c506d1b984831840614cc04a72c58cb7a42b14c859df21c18c0a87f0b309",
    ),
    (
        "measured/callers/cusa-03173/libSceRandom.json",
        "71636974022fb5460a9db1c959c79fe78ee2b185528f1e7371ce437a83108b2a",
    ),
    (
        "measured/callers/cusa-03173/libSceSysmodule.json",
        "02e324cd177e5dc780c8f8bd7b1a92023d571aa8dfdb07e25edb31d63b8e9294",
    ),
    (
        "measured/callers/cusa-03173/libSceUserService.json",
        "55c6af2e13caa8880603d22ae39492613f127beac846d8d6da24fdd12dcee011",
    ),
    (
        "measured/callers/cusa-03173/libSceVideoOut.json",
        "682a9adcf7de73a3a5049755b1cf2fded2faa420eea79e0ffb5f524a0d25c80c",
    ),
    (
        "measured/callers/cusa-05952/libkernel.json",
        "2e1eb0118373e3d5b6aaa598853e492ef7520f9dc3aca1e3e64d3813329728ae",
    ),
    (
        "measured/callers/cusa-05952/libSceIme.json",
        "6bdf0672544537773105d8454355f1ade64d3ae0e661f68e962e59567a92af7e",
    ),
    (
        "measured/callers/cusa-05952/libSceImeDialog.json",
        "eb1836bab9119d3cf667bf501a7fa498656e6a802856ea2eff2b085070dab449",
    ),
    (
        "measured/callers/cusa-05952/libSceKeyboard.json",
        "d5deb632cf9916f1a90ffdfa79f3ec1bce7dda165bb6d9a01e28d25ccecb267f",
    ),
    (
        "measured/callers/cusa-05952/libScePad.json",
        "4c8f5427ef2109759605a7b0e37f13a30611fea1a867d2efa7eb832ab5a33e6f",
    ),
    (
        "measured/callers/cusa-05952/libSceRandom.json",
        "b7053a5d9af9dcc8fd38dcf77a1bad1104a5f31673461b9bc9ad7ff91ea00a26",
    ),
    (
        "measured/callers/cusa-05952/libSceSysmodule.json",
        "6ef2b791df1a948ffb5591ac31c0f5df13a96c08db7aaf582d8ec565bb0076a5",
    ),
    (
        "measured/callers/cusa-05952/libSceUserService.json",
        "05374b7b49bd513135b5a1dfb13984de7b076fd5587f0fa9ef46cf5b08b2d583",
    ),
    (
        "measured/callers/cusa-05952/libSceVideoOut.json",
        "636d07715f6f366acaefd2f1c8e3dd94622fcb7f0c438f4087f9b910441626a2",
    ),
    (
        "measured/callers/npxs/libkernel.json",
        "c2e4d8c20350ab10b1d39470c8ece7011f61e2b5800433e9f4d5d22d72fb333c",
    ),
    (
        "measured/callers/npxs/libSceIme.json",
        "e18166cacef62ec3f32b5e82e1515c91173249318f290bda56f63d785d525f57",
    ),
    (
        "measured/callers/npxs/libSceImeDialog.json",
        "50672d0c53fd3dbed30a3928ec6e8633ee4b41c94b4000678316eeb579b72a72",
    ),
    (
        "measured/callers/npxs/libSceKeyboard.json",
        "4478bb26af7eb031a613032b957deefa810c2016829cad0f74a392650ad5adb9",
    ),
    (
        "measured/callers/npxs/libScePad.json",
        "6a046dd8927eeee5afb07849ff9707e0a8e17e5cfa6b34ef58d17771d19cc8bc",
    ),
    (
        "measured/callers/npxs/libSceRandom.json",
        "387ecacfc29e806324b1540e55a4d74b99f30465cb3a5a3ae31ab937f33fcf17",
    ),
    (
        "measured/callers/npxs/libSceSysmodule.json",
        "2b64fa1093e3b4418344dbb5a365916762b6b029745ceecf9786f7937540bc4c",
    ),
    (
        "measured/callers/npxs/libSceUserService.json",
        "d0ddb95fb100b4f9838df60fac13c2e2e0165818451c7688bbfd955228c7abc4",
    ),
    (
        "measured/callers/npxs/libSceVideoOut.json",
        "bdb62e94f0d2721cc68b3327afc13ad286c94cb786d8f12b1093052935e01420",
    ),
    (
        "measured/hardware/libkernel.json",
        "a367771f85416903d0f2664a64b3c41ff7a67351ecbdc35a7bb843b38d8961a6",
    ),
    (
        "measured/hardware/libSceImeDialog.json",
        "7dfa2ba0edfc6479bd9ac4e459824445ccb217877e75371b326f95c5a22f9266",
    ),
    (
        "measured/hardware/libSceKeyboard.json",
        "71d4345c42b9e4d6a566fe718ce320c955e0dc5c7fd2fddd4237545bc9d7464e",
    ),
    (
        "measured/hardware/libScePad.json",
        "15a5cffbc30fd010ca2cc490dc8cb815243e5315fcf45fde96f935256448efdc",
    ),
    (
        "measured/hardware/libSceUserService.json",
        "80eeb24d5ab6e95db257d629ce52130877fe83d815ce1aab9d00d1a2bd44f331",
    ),
    (
        "measured/hardware/libSceVideoOut.json",
        "160aa592dab317dc3ee4bea397dd952b6aa730681db399fb3c68da2adb1013d1",
    ),
    (
        "measured/libkernel.json",
        "8386cb8ebd27a76db178cf09506605762e99184f99bb4efd9092635bbd28a808",
    ),
    (
        "measured/libSceIme.json",
        "a218c6b703d7ae0de6f1b666a01595d597cfd40612ed4331c87d41e7002f686e",
    ),
    (
        "measured/libSceImeDialog.json",
        "4a4f80d8f146c21f2ed50c554829558d3b6cfd3591bcd0084421378d8293d13b",
    ),
    (
        "measured/libSceKeyboard.json",
        "d83b4677f5052fdf8b409c74f53ffbfaf0c0d9038b88624543df617d98891f3a",
    ),
    (
        "measured/libScePad.json",
        "99ee5485c621c51c3401b664dc5d7e5e5b2ff72b777ac46451b962d798d3255f",
    ),
    (
        "measured/libSceRandom.json",
        "0a56734ee9ef1cf13397217f7d7d52138219c3fb0dccbd8dd580aaf2ac3725b2",
    ),
    (
        "measured/libSceSysmodule.json",
        "c20956d8b0dce3bc6cfa8bed7a248b832598ce22e6ca5ad612251d9355070227",
    ),
    (
        "measured/libSceUserService.json",
        "db966c445bb8e5159e4fcca3d60bcda893a7ff8f54f1d14c8805a0a72e670919",
    ),
    (
        "measured/libSceVideoOut.json",
        "0b1dd165ef4e8d4288b5fd70654532fa5b024488213f6e8f1e00792e7820d7bd",
    ),
];

/// A measured/ document of BEFORE, as ps4-abi ABI-96 writes it: the schema versions bumped, the measuring
/// digest the new one, and the dropped keys gone. ⚠ A caller's image, function and address are
/// dropped only where they are its id's parts, so nothing but a repetition is lost; anything else
/// is refused.
fn upgrade(mut doc: Value) -> Result<Value, String> {
    let schema = match doc["schema"].as_str() {
        Some("ps4-abi/3") => "ps4-abi/4",
        Some("ps4-abi-callers/1") => "ps4-abi-callers/2",
        Some("ps4-abi-hw/1") => "ps4-abi-hw/1",
        other => return Err(format!("schema {other:?}")),
    };
    doc["schema"] = json!(schema);
    for tool in doc
        .get_mut("tools")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if tool["revision"] == BEFORE_DIGEST {
            tool["revision"] = json!(AFTER_DIGEST);
        }
    }
    for (nid, f) in doc
        .get_mut("functions")
        .and_then(Value::as_object_mut)
        .into_iter()
        .flatten()
    {
        for c in f
            .get_mut("callers")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let c = c.as_object_mut().ok_or("a caller")?;
            let parts: Vec<String> = ["image", "function", "at"]
                .iter()
                .map(|k| c.remove(*k).and_then(|v| v.as_str().map(str::to_string)))
                .collect::<Option<_>>()
                .ok_or(format!("{nid}: a caller without image, function or at"))?;
            let id = c.get("id").and_then(Value::as_str);
            if Some(parts.join(":").as_str()) != id {
                return Err(format!("{nid}: {parts:?} is not the id {id:?}"));
            }
        }
        for s in f
            .get_mut("syscalls")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let s = s.as_object_mut().ok_or("a syscall")?;
            if !s.remove("moved").is_some_and(|m| m.is_boolean()) {
                return Err(format!("{nid}: a syscall without moved"));
            }
        }
    }
    Ok(doc)
}

/// ⚠ The claim of ps4-abi ABI-96 AC3: regenerating measured/ with the ps4-abi ABI-96 tool changed no fact. Every file
/// of BEFORE, parsed, with the dropped keys taken away (`upgrade`) and written by `render`, is the
/// file the regeneration wrote, byte for byte by its sha256; and that text parses back to the same
/// document. So the regenerated document is the old one minus the dropped keys, and nothing else.
/// The controls: one fact changed in a document of BEFORE gives another file, and a caller whose
/// address is not its id's is refused rather than dropped.
#[test]
fn the_abi_96_regeneration_kept_every_fact() {
    let listed = String::from_utf8(git(&[
        "ls-tree",
        "-r",
        "--name-only",
        BEFORE,
        "--",
        "measured",
    ]))
    .expect("utf-8");
    let before: Vec<&str> = listed.lines().filter(|p| p.ends_with(".json")).collect();
    let mut recorded: Vec<&str> = AFTER.iter().map(|(p, _)| *p).collect();
    recorded.sort_unstable();
    let mut sorted = before.clone();
    sorted.sort_unstable();
    assert_eq!(
        recorded, sorted,
        "the files of BEFORE are the files regenerated"
    );

    let mut random = None;
    for (path, sha) in AFTER {
        let text = git(&["show", &format!("{BEFORE}:{path}")]);
        let doc: Value = serde_json::from_slice(&text).expect("parses");
        let after = upgrade(doc.clone()).unwrap_or_else(|e| panic!("{path}: {e}"));
        let written = render(&after);
        assert_eq!(*sha, sha256(&written), "{path}: a fact differs");
        assert_eq!(
            after,
            serde_json::from_str::<Value>(&written).expect("parses")
        );
        if *path == "measured/libSceRandom.json" {
            random = Some(doc);
        }
    }

    let random = random.expect("libSceRandom");
    let sha = AFTER
        .iter()
        .find(|(p, _)| *p == "measured/libSceRandom.json")
        .map(|(_, s)| *s)
        .expect("recorded");
    let mut changed = random.clone();
    let nid = random["functions"]
        .as_object()
        .and_then(|m| m.keys().next().cloned())
        .expect("a function");
    let nid = nid.as_str();
    changed["functions"][nid]["address"] = json!("0x151");
    assert_ne!(sha, sha256(&render(&upgrade(changed).expect("upgrades"))));
    let mut moved = random.clone();
    moved["functions"][nid]["callers"][0]["at"] = json!("0x1");
    assert!(
        upgrade(moved).is_err(),
        "an address not the id's is dropped"
    );
    let mut kept = random;
    kept["functions"][nid]["callers"][0]
        .as_object_mut()
        .expect("a caller")
        .remove("function");
    assert!(upgrade(kept).is_err(), "a caller missing its function");
}

/// Whether `doc` holds a non-empty array of scalars short enough for `render` to write on one line.
fn has_short_array(doc: &Value) -> bool {
    match doc {
        Value::Array(a) => {
            (!a.is_empty()
                && a.iter().all(|v| !v.is_array() && !v.is_object())
                && serde_json::to_string(doc)
                    .is_ok_and(|t| t.len() <= atlas_measure::ingest::SHORT_ARRAY))
                || a.iter().any(has_short_array)
        }
        Value::Object(o) => o.values().any(has_short_array),
        _ => false,
    }
}
