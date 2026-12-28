// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.78: ps5rs's list, over synthetic lists only. What is written holds a measured export's
//! name that ps4libdoc does not give, and nothing else; what is read comes after ps4libdoc's, says
//! its list, and is hashed again. Every refusal beside a name that is taken.

mod support;

use std::collections::BTreeSet;
use std::path::Path;

use atlas_external::known::{self, Known, List};
use atlas_external::ps5rs::{self, At, Counts};
use atlas_shared::nid;

const COMMIT: &str = "9550000000000000000000000000000000000000";
const HEADER: &str = "nid,nid_hex,name,library,derived,sources";

fn at(file: &Path, text: &str) -> At {
    At {
        file: file.to_path_buf(),
        commit: COMMIT.into(),
        path: "data/nids.csv".into(),
        sha256: atlas_shared::sha256(text.as_bytes()),
    }
}

fn row(id: &str, name: &str) -> String {
    format!("{id},0x0,{name},libElsewhere,0,invented")
}

fn list(rows: &[String]) -> String {
    format!("{HEADER}\n{}\n", rows.join("\n"))
}

fn ids(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| nid(n)).collect()
}

/// The names written from `text`, with `named` ps4libdoc's among `exported`.
fn made(
    text: &str,
    exported: &[&str],
    named: &[&str],
) -> (serde_json::Map<String, serde_json::Value>, Counts) {
    let exported = ids(exported);
    let unnamed = exported.difference(&ids(named)).cloned().collect();
    let (files, counts) =
        ps5rs::written(&at(Path::new("list.csv"), text), text, &exported, &unnamed)
            .expect("written");
    let doc: serde_json::Value = serde_json::from_str(&files[ps5rs::FILE]).expect("JSON");
    assert_eq!(doc["commit"], COMMIT);
    assert_eq!(doc["source"], ps5rs::URL);
    let credit = &files["README.md"];
    assert!(credit.contains("Thank you, claimore22") && credit.contains("SharpEmu"));
    (doc["names"].as_object().expect("names").clone(), counts)
}

#[test]
fn only_a_measured_exports_name_that_ps4libdoc_lacks_is_written() {
    let text = list(&[
        row(&nid("sceOnlyHere"), "sceOnlyHere"),
        row(&nid("sceInBoth"), "sceInBoth"),
        row(&nid("sceOther"), "sceNotItsHash"),
        row(&nid("sceNotMeasured"), "sceNotMeasured"),
        row(&nid("_ZN3sce1AC1Ev"), "_ZN3sce1AC1Ev"),
    ]);
    let exports = ["sceOnlyHere", "sceInBoth", "sceOther", "_ZN3sce1AC1Ev"];
    let (names, counts) = made(&text, &exports, &["sceInBoth"]);
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(names[&nid("sceOnlyHere")], "sceOnlyHere");
    assert_eq!(names[&nid("_ZN3sce1AC1Ev")], "_ZN3sce1AC1Ev");
    assert_eq!(
        counts,
        Counts {
            lines: 5,
            other_hash: 1,
            not_exported: 1,
            ps4libdoc: 1,
            kept: 2,
            ..Counts::default()
        }
    );
    // The controls: each name left out is written once what kept it out is gone.
    let (names, _) = made(&text, &exports, &[]);
    assert!(names.contains_key(&nid("sceInBoth")));
    let (names, _) = made(&text, &["sceNotMeasured"], &[]);
    assert_eq!(names[&nid("sceNotMeasured")], "sceNotMeasured");
    let right = text.replace("sceNotItsHash", "sceOther");
    let (names, _) = made(&right, &exports, &[]);
    assert_eq!(names[&nid("sceOther")], "sceOther");
}

/// A stranger's text: a line of other columns, and a name that hashes to its NID and could not be
/// written as it is into C or a path, are left out and counted. The same line made right is taken.
#[test]
fn a_line_of_other_columns_and_an_odd_name_are_left_out_and_counted() {
    let odd = ["sce/../x", "sce x", "sce\";x", "9sce", "sce\u{e9}", ""];
    let mut rows: Vec<String> = odd.iter().map(|n| row(&nid(n), n)).collect();
    rows.push(format!("{},sceFine,0", nid("sceFine")));
    rows.push(format!("{},7", row(&nid("sceFine"), "sceFine")));
    let mut exported = odd.to_vec();
    exported.push("sceFine");
    let (names, counts) = made(&list(&rows), &exported, &[]);
    assert!(names.is_empty(), "{names:?}");
    assert_eq!((counts.unread, counts.not_identifiers), (2, odd.len()));
    rows.push(row(&nid("sceFine"), "sceFine"));
    let (names, counts) = made(&list(&rows), &exported, &[]);
    assert_eq!((names.len(), counts.kept), (1, 1));
}

/// The same name listed twice is one name.
#[test]
fn a_name_listed_twice_is_written_once() {
    let one = row(&nid("sceTwice"), "sceTwice");
    let (names, counts) = made(&list(&[one.clone(), one]), &["sceTwice"], &[]);
    assert_eq!((names.len(), counts.kept, counts.ambiguous), (1, 1, 0));
}

#[test]
fn a_list_of_other_columns_or_another_digest_is_refused() {
    let dir = support::Scratch::new("ps5rs-list");
    let path = dir.0.join("nids.csv");
    let text = list(&[row(&nid("sceOnlyHere"), "sceOnlyHere")]);
    std::fs::write(&path, &text).expect("written");
    let pinned = at(&path, &text);
    assert_eq!(pinned.read().expect("the pinned list"), text);
    std::fs::write(&path, format!("{text}\n")).expect("changed");
    assert!(pinned.read().expect_err("changed").contains("pins.toml"));
    std::fs::remove_file(&path).expect("removed");
    assert!(pinned.read().expect_err("missing").contains("bootstrap"));

    let none = BTreeSet::new();
    let moved = text.replace("nid,nid_hex,name", "name,nid_hex,nid");
    assert!(ps5rs::written(&pinned, &moved, &none, &none)
        .expect_err("refused")
        .contains("first line"));
    assert!(ps5rs::written(&pinned, &text, &none, &none).is_ok());
}

/// external/ of a project: ps4libdoc naming sceInBoth, and ps5rs's file as `names`.
fn external(names: &[(String, &str)], commit: &str) -> support::Scratch {
    let dir = support::Scratch::new("ps5rs-external");
    let ours = dir.0.join("ps4libdoc");
    std::fs::create_dir_all(ours.join("system")).expect("mkdir");
    std::fs::create_dir_all(ours.join("system_ex")).expect("mkdir");
    let both = nid("sceInBoth");
    std::fs::write(
        ours.join("known-names.json"),
        serde_json::json!({"names": {both: "sceInBoth"}}).to_string(),
    )
    .expect("written");
    let names: serde_json::Map<String, serde_json::Value> = names
        .iter()
        .map(|(id, name)| (id.clone(), (*name).into()))
        .collect();
    std::fs::create_dir_all(dir.0.join("ps5rs")).expect("mkdir");
    std::fs::write(
        dir.0.join("ps5rs").join(ps5rs::FILE),
        serde_json::json!({"commit": commit, "names": names}).to_string(),
    )
    .expect("written");
    dir
}

fn known_in(dir: &support::Scratch) -> std::collections::BTreeMap<String, Known> {
    known::known_names(
        "libX",
        "/system/common/lib/libX.sprx",
        &dir.0.join("ps4libdoc"),
    )
    .expect("reads")
}

#[test]
fn ps4libdocs_name_stands_and_ps5rs_names_the_rest_saying_so() {
    let dir = external(
        &[
            (nid("sceInBoth"), "sceInBoth"),
            (nid("sceOnlyHere"), "sceOnlyHere"),
        ],
        COMMIT,
    );
    let all = known_in(&dir);
    assert_eq!(all[&nid("sceInBoth")].list, List::Ps4libdoc);
    let only = &all[&nid("sceOnlyHere")];
    assert_eq!(only.name, "sceOnlyHere");
    assert_eq!(only.firmware, None);
    assert_eq!(only.list.said(), "ps5rs at 955000000000");
    // The control: without ps5rs's directory the name is gone, and ps4libdoc's is as it was.
    let both = all[&nid("sceInBoth")].clone();
    std::fs::remove_dir_all(dir.0.join("ps5rs")).expect("removed");
    let without = known_in(&dir);
    assert_eq!(without.into_values().collect::<Vec<_>>(), [both]);
}

/// The index of the module tables names a NID a table lists without a name by ps5rs's, and leaves
/// ps4libdoc's own. The control: without ps5rs's file that NID is listed and has no name.
#[test]
fn the_export_index_takes_ps5rs_name_for_a_listed_nid_without_one() {
    let dir = external(&[(nid("sceOnlyHere"), "sceOnlyHere")], COMMIT);
    let ours = dir.0.join("ps4libdoc");
    std::fs::write(
        ours.join("system/libX.sprx.json"),
        serde_json::json!({"libraries": [{"module": "libX", "library": "libX", "export": true,
            "symbols": [[nid("sceOnlyHere"), "9.00", null], [nid("sceInBoth"), "9.00", null]]}]})
        .to_string(),
    )
    .expect("written");
    let load = || atlas_external::ps4libdoc::ExportIndex::load(&ours).expect("loads");
    let index = load();
    let name = |i: &atlas_external::ps4libdoc::ExportIndex, n: &str| {
        let (_, name) = i.exporters(&nid(n)).expect("listed");
        name.map(str::to_string)
    };
    assert_eq!(name(&index, "sceOnlyHere").as_deref(), Some("sceOnlyHere"));
    assert_eq!(name(&index, "sceInBoth").as_deref(), Some("sceInBoth"));
    std::fs::remove_dir_all(dir.0.join("ps5rs")).expect("removed");
    let without = load();
    assert_eq!(name(&without, "sceOnlyHere"), None);
    assert_eq!(name(&without, "sceInBoth").as_deref(), Some("sceInBoth"));
}

/// A hand-edited file cannot slip a name through: another hash and a name that is no identifier
/// are not read, beside one that is; a commit that is none is refused.
#[test]
fn a_hand_edited_name_is_not_read() {
    let dir = external(
        &[
            (nid("sceOther"), "sceNotItsHash"),
            (nid("sce x"), "sce x"),
            (nid("sceOnlyHere"), "sceOnlyHere"),
        ],
        COMMIT,
    );
    let all = known_in(&dir);
    assert!(all.contains_key(&nid("sceOnlyHere")));
    assert_eq!(all.len(), 2, "{all:?}");
    let short = external(&[], "955");
    assert!(known::known_names("", "", &short.0.join("ps4libdoc"))
        .expect_err("refused")
        .contains("40 hex"));
}
