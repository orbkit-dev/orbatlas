// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-88 stage 1 (K1a, K1c): the summary of one platform's library files, the syscall numbers its
//! functions reach and the ioctl commands their runs stored into, over hand-written measured
//! documents (synthetic: every NID, number and name invented), each check with its control; the
//! three files beside each platform's headers; and, over orbdata's HEAD (decision-22), a rule:
//! every number and command a library file names is listed, with the functions that name it, and
//! nothing else, its control a planted record.

mod support;

use std::collections::BTreeMap;

use atlas_generate::kernel_summary::{self, summary, How, Summary};
use serde_json::{json, Value};

const A: &str = "AAAAAAAAAAA";
const B: &str = "BBBBBBBBBBB";

/// One library's document of `functions` (NID → record).
fn lib(name: &str, functions: Value) -> (String, Value) {
    (name.to_string(), json!({ "functions": functions }))
}

fn of(files: &[(String, Value)]) -> Summary {
    summary("ps5", "7.00", files, &BTreeMap::new())
}

/// The `how` of `nid` under `nr`, empty where it is not listed there.
fn how(s: &Summary, nr: u64, nid: &str) -> Vec<How> {
    s.syscalls
        .iter()
        .find(|r| r.nr == nr)
        .and_then(|r| r.reached_by.iter().find(|x| x.function.nid == nid))
        .map(|x| x.how.clone())
        .unwrap_or_default()
}

#[test]
fn a_run_syscall_is_listed_under_its_number() {
    let s = of(&[lib("libSceTiny", json!({A: {"syscalls": [{"nr": 54}]}}))]);
    assert_eq!(s.syscalls.len(), 1);
    assert_eq!(s.syscalls[0].nr, 54);
    assert_eq!(s.syscalls[0].reached_by[0].function.library, "libSceTiny");
    assert_eq!(how(&s, 54, A), vec![How::Run]);
    // Control: a record with no syscalls gives no row.
    let s = of(&[lib("libSceTiny", json!({A: {"arity": 1}}))]);
    assert!(s.syscalls.is_empty());
}

#[test]
fn every_field_that_names_a_number_is_read_with_its_how() {
    let full = json!({
        "syscalls": [{"nr": 4}],
        "stub_calls": {"calls": [{"nr": 4}]},
        "syscall_stub": {"nr": 4},
        "sdk_gates": {"arms": [{"syscalls": [4]}]},
    });
    let s = of(&[lib("libX", json!({ A: full.clone() }))]);
    assert_eq!(s.syscalls.len(), 1);
    assert_eq!(
        how(&s, 4, A),
        vec![How::Run, How::StubCall, How::Stub, How::GateArm]
    );
    // Control: each field taken away takes exactly its how.
    for (key, gone) in [
        ("syscalls", How::Run),
        ("stub_calls", How::StubCall),
        ("syscall_stub", How::Stub),
        ("sdk_gates", How::GateArm),
    ] {
        let mut record = full.clone();
        record.as_object_mut().expect("an object").remove(key);
        let s = of(&[lib("libX", json!({ A: record }))]);
        let mut want = vec![How::Run, How::StubCall, How::Stub, How::GateArm];
        want.retain(|h| *h != gone);
        assert_eq!(how(&s, 4, A), want, "{key} taken away");
    }
    // An arm's stub calls count as its run's.
    let s = of(&[lib(
        "libX",
        json!({A: {"sdk_gates": {"arms": [{"stub_calls": [9]}]}}}),
    )]);
    assert_eq!(how(&s, 9, A), vec![How::GateArm]);
}

#[test]
fn a_function_counts_once_per_number() {
    let s = of(&[lib(
        "libX",
        json!({A: {"syscalls": [{"nr": 20}, {"nr": 20}]}}),
    )]);
    assert_eq!(s.syscalls[0].reached_by.len(), 1);
    // Control: two functions are two reaches.
    let s = of(&[lib(
        "libX",
        json!({A: {"syscalls": [{"nr": 20}]}, B: {"syscalls": [{"nr": 20}]}}),
    )]);
    assert_eq!(s.syscalls[0].reached_by.len(), 2);
}

#[test]
fn numbers_and_functions_are_sorted() {
    let files = vec![
        lib(
            "libZ",
            json!({B: {"syscalls": [{"nr": 601}, {"nr": 4}]}, A: {"syscalls": [{"nr": 601}]},
                   "CCCCCCCCCCC": {"ioctl_fields": {"fields": [
                       {"position": 1, "offset": 8, "bits": 32, "command": "0xc0084401"},
                       {"position": 0, "offset": 0, "bits": 64, "command": "0xc0084401"},
                       {"position": 0, "offset": 0, "bits": 32, "command": "0x20004401"}]}}}),
        ),
        lib("libA", json!({B: {"syscalls": [{"nr": 601}]}})),
    ];
    let s = of(&files);
    assert_eq!(s.libraries, ["libA", "libZ"]);
    let nrs: Vec<u64> = s.syscalls.iter().map(|r| r.nr).collect();
    assert_eq!(nrs, [4, 601]);
    let by: Vec<(&str, &str)> = s.syscalls[1]
        .reached_by
        .iter()
        .map(|x| (x.function.library.as_str(), x.function.nid.as_str()))
        .collect();
    assert_eq!(by, [("libA", B), ("libZ", A), ("libZ", B)]);
    let commands: Vec<&str> = s.ioctls.iter().map(|r| r.command.as_str()).collect();
    assert_eq!(commands, ["0x20004401", "0xc0084401"]);
    let offsets: Vec<(u64, u64)> = s.ioctls[1]
        .uses
        .iter()
        .map(|u| (u.position, u.offset))
        .collect();
    assert_eq!(offsets, [(0, 0), (1, 8)]);
    // Control: the input reversed, the same output.
    let reversed: Vec<(String, Value)> = files.iter().rev().cloned().collect();
    assert_eq!(of(&reversed), s);
}

#[test]
fn a_name_comes_from_names_only() {
    let files = [lib("libX", json!({A: {"syscalls": [{"nr": 54}]}}))];
    let names = BTreeMap::from([(A.to_string(), "sceTinyIoctl".to_string())]);
    let s = summary("ps5", "7.00", &files, &names);
    assert_eq!(
        s.syscalls[0].reached_by[0].function.name.as_deref(),
        Some("sceTinyIoctl")
    );
    let text = kernel_summary::render_json(&s);
    assert!(text.contains("\"name\": \"sceTinyIoctl\""), "{text}");
    // Control: no names, no name key, though the record names one of its own.
    let files = [lib(
        "libX",
        json!({A: {"syscalls": [{"nr": 54}], "name": "sceTinyIoctl"}}),
    )];
    let s = of(&files);
    assert_eq!(s.syscalls[0].reached_by[0].function.name, None);
    assert!(!kernel_summary::render_json(&s).contains("\"name\""));
}

/// The ioctl row of one field of `command`.
fn ioctl(command: &str) -> Vec<kernel_summary::IoctlRow> {
    of(&[lib(
        "libX",
        json!({A: {"ioctl_fields": {"fields": [
            {"position": 1, "offset": 0, "bits": 32, "command": command}]}}}),
    )])
    .ioctls
}

#[test]
fn an_ioctl_command_is_decoded_by_ioccom() {
    let rows = ioctl("0xc0084401");
    let r = &rows[0];
    assert_eq!(
        (
            r.command.as_str(),
            r.direction.as_str(),
            r.size,
            r.group.as_str(),
            r.group_char,
            r.number
        ),
        ("0xc0084401", "in_out", 8, "0x44", Some('D'), 1)
    );
    assert_eq!(
        (r.uses[0].position, r.uses[0].offset, r.uses[0].bits),
        (1, 0, Some(32))
    );
    // Control: another command decodes otherwise; a group that is no printable character has none.
    let rows = ioctl("0x20004401");
    assert_eq!((rows[0].direction.as_str(), rows[0].size), ("void", 0));
    let rows = ioctl("0xc0108e1f");
    assert_eq!((rows[0].group.as_str(), rows[0].group_char), ("0x8e", None));
}

#[test]
fn an_ioctl_command_that_does_not_read_is_left_out() {
    assert!(ioctl("12").is_empty());
    assert!(ioctl("0x1000000c").is_empty(), "no direction of ioccom.h");
    // Control: a command that reads is listed, as eight digits.
    let rows = ioctl("0x2000000c");
    assert_eq!(rows[0].command, "0x2000000c");
}

#[test]
fn uses_of_one_command_collapse() {
    let field = json!({"position": 1, "offset": 0, "bits": 32, "command": "0xc0084401"});
    let s = of(&[lib(
        "libX",
        json!({A: {"ioctl_fields": {"fields": [field.clone(), field.clone()]}}}),
    )]);
    assert_eq!(s.ioctls[0].uses.len(), 1);
    // Control: another offset is another use.
    let mut other = field.clone();
    other["offset"] = json!(4);
    let s = of(&[lib(
        "libX",
        json!({A: {"ioctl_fields": {"fields": [field, other]}}}),
    )]);
    assert_eq!(s.ioctls[0].uses.len(), 2);
}

#[test]
fn a_gate_arms_numbers_count_as_gate_arm() {
    let s = of(&[lib(
        "libX",
        json!({A: {"sdk_gates": {"arms": [{"syscalls": [20]}]}}}),
    )]);
    assert_eq!(how(&s, 20, A), vec![How::GateArm]);
    // Control: an arm without syscalls gives nothing.
    let s = of(&[lib(
        "libX",
        json!({A: {"sdk_gates": {"arms": [{"end": "returned"}]}}}),
    )]);
    assert!(s.syscalls.is_empty());
}

#[test]
fn an_empty_root_gives_empty_lists() {
    let s = of(&[]);
    assert!(s.libraries.is_empty() && s.syscalls.is_empty() && s.ioctls.is_empty());
    assert_eq!(s.schema, kernel_summary::SCHEMA);
    // Control: one file is listed, whatever it holds.
    let s = of(&[lib("libX", json!({}))]);
    assert_eq!(s.libraries, ["libX"]);
}

/// The plan's worked example (K1a): the JSON of docs/kernel-summary-schema.md.
#[test]
fn the_worked_example_gives_the_documented_document() {
    let files = [
        lib(
            "libSceTiny",
            json!({A: {"syscalls": [{"nr": 54}], "stub_calls": {"calls": [{"nr": 54}]},
                   "ioctl_fields": {"fields": [{"position": 1, "offset": 0, "bits": 32,
                                                "command": "0xc0084401"}]}}}),
        ),
        lib("libkernel", json!({B: {"syscall_stub": {"nr": 54}}})),
    ];
    let names = BTreeMap::from([(A.to_string(), "sceTinyIoctl".to_string())]);
    let s = summary("ps5", "7.00", &files, &names);
    let want = json!({
      "schema": "orbatlas-kernel-summary/1", "platform": "ps5", "firmware": "7.00",
      "libraries": ["libSceTiny", "libkernel"],
      "syscalls": [{"nr": 54, "reached_by": [
          {"library": "libSceTiny", "nid": A, "name": "sceTinyIoctl", "how": ["run", "stub_call"]},
          {"library": "libkernel", "nid": B, "how": ["stub"]}]}],
      "ioctls": [{"command": "0xc0084401", "direction": "in_out", "size": 8, "group": "0x44",
                  "group_char": "D", "number": 1,
                  "uses": [{"library": "libSceTiny", "nid": A, "name": "sceTinyIoctl",
                            "position": 1, "offset": 0, "bits": 32}]}]
    });
    let got: Value = serde_json::from_str(&kernel_summary::render_json(&s)).expect("JSON");
    assert_eq!(got, want);
    // It reads back as the summary it was written from, as the site reads it.
    let back: Summary = serde_json::from_value(got).expect("a summary");
    assert_eq!(back, s);
    // Control: a name dropped is a different document.
    let s = summary("ps5", "7.00", &files, &BTreeMap::new());
    let got: Value = serde_json::from_str(&kernel_summary::render_json(&s)).expect("JSON");
    assert_ne!(got, want);
}

// --- K1c: beside each platform's headers ---------------------------------------------------------

/// A measured document of one library, of `platform` at `firmware`, with `functions`.
fn measured(platform: &str, firmware: &str, functions: Value) -> Value {
    json!({
        "library": "libSceTiny",
        "image": {"name": "libSceTiny.sprx", "platform": platform, "firmware": firmware,
                  "sha256": "0".repeat(64)},
        "functions": functions,
    })
}

/// A names file declaring `function`.
fn names_file(library: &str, function: &str) -> String {
    let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": library,
                     "functions": [{"function": function}]});
    atlas_choices::names::write(doc.as_object().expect("an object"), "")
}

/// The kernel files of the platform whose trees are `measured` and `names`.
fn kernel_files(measured: &std::path::Path, names: &std::path::Path) -> BTreeMap<String, String> {
    let roots = atlas_generate::roots::of_root(measured).expect("roots");
    atlas_generate::outputs::kernel_files(&roots, atlas_generate::names_dir::NamesDir::from(names))
        .expect("the kernel files")
}

#[test]
fn every_tree_has_the_three_files_of_its_own_root() {
    let d = support::Scratch::new("kernel-files");
    let name = "sceTinyIoctl";
    let nid = atlas_shared::nid(name);
    let write = |path: &str, text: String| {
        let p = d.join(path);
        std::fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
        std::fs::write(p, text).expect("write");
    };
    support::write_library(
        &d.join("measured/ps4"),
        &measured("ps4", "11.00", json!({&nid: {"syscalls": [{"nr": 54}]}})),
    );
    support::write_library(
        &d.join("measured/ps5"),
        &measured("ps5", "7.00", json!({&nid: {"syscall_stub": {"nr": 601}}})),
    );
    write("names/ps5/libSceTiny.yaml", names_file("libSceTiny", name));
    let ps4 = kernel_files(&d.join("measured/ps4"), &d.join("names"));
    let ps5 = kernel_files(&d.join("measured/ps5"), &d.join("names/ps5"));
    for files in [&ps4, &ps5] {
        let keys: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                kernel_summary::JSON_FILE,
                kernel_summary::IOCTLS_CSV,
                kernel_summary::SYSCALLS_CSV
            ]
        );
    }
    let read = |f: &BTreeMap<String, String>| -> Summary {
        serde_json::from_str(&f[kernel_summary::JSON_FILE]).expect("a summary")
    };
    let (s4, s5) = (read(&ps4), read(&ps5));
    assert_eq!(
        (s4.platform.as_str(), s4.firmware.as_str()),
        ("ps4", "11.00")
    );
    assert_eq!(
        (s5.platform.as_str(), s5.firmware.as_str()),
        ("ps5", "7.00")
    );
    // Each tree its own root's numbers, and its own names/: PS4's names nothing.
    assert_eq!(s4.numbers().into_iter().collect::<Vec<_>>(), [54]);
    assert_eq!(s5.numbers().into_iter().collect::<Vec<_>>(), [601]);
    assert_eq!(s4.syscalls[0].reached_by[0].function.name, None);
    assert_eq!(
        s5.syscalls[0].reached_by[0].function.name.as_deref(),
        Some(name)
    );
    assert!(ps5[kernel_summary::SYSCALLS_CSV]
        .contains(&format!("ps5,7.00,601,libSceTiny,{nid},{name},stub\n")));
    // The same twice.
    assert_eq!(
        kernel_files(&d.join("measured/ps5"), &d.join("names/ps5")),
        ps5
    );

    // Control: a root with no library file writes the files with empty lists, never no file.
    let empty = support::Scratch::new("kernel-files-empty");
    std::fs::create_dir_all(empty.join("measured/ps4")).expect("mkdir");
    let files = kernel_files(&empty.join("measured/ps4"), &empty.join("names"));
    assert_eq!(files.len(), 3);
    let s = read(&files);
    assert!(s.libraries.is_empty() && s.syscalls.is_empty() && s.ioctls.is_empty());
    assert_eq!(
        files[kernel_summary::SYSCALLS_CSV],
        "platform,firmware,nr,library,nid,name,how\n"
    );
}

// --- decision-22: a rule over orbdata's HEAD ----------------------------------------------------

/// What is wrong with `s` against `files`: a number or a command a record names that `s` does not
/// list under that function, or a function `s` lists under one that no record names it of.
fn faults(s: &Summary, files: &[(String, Value)]) -> Vec<String> {
    use std::collections::BTreeSet;
    let mut named: BTreeSet<(String, String, String)> = BTreeSet::new();
    for (library, doc) in files {
        for (nid, r) in doc["functions"].as_object().into_iter().flatten() {
            let mut put = |what: String| {
                named.insert((library.clone(), nid.clone(), what));
            };
            let nrs = r["syscalls"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| &x["nr"])
                .chain(
                    r["stub_calls"]["calls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|x| &x["nr"]),
                )
                .chain(std::iter::once(&r["syscall_stub"]["nr"]))
                .chain(
                    r["sdk_gates"]["arms"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|a| {
                            a["syscalls"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .chain(a["stub_calls"].as_array().into_iter().flatten())
                        }),
                );
            for nr in nrs.filter_map(Value::as_u64) {
                put(format!("nr {nr}"));
            }
            for f in r["ioctl_fields"]["fields"].as_array().into_iter().flatten() {
                if let Some(c) = f["command"]
                    .as_str()
                    .and_then(atlas_format::conventions::address)
                    .filter(|c| atlas_shared::ioccom::decode(*c).is_some())
                {
                    put(format!("command {c:#010x}"));
                }
            }
        }
    }
    let mut listed: BTreeSet<(String, String, String)> = BTreeSet::new();
    for r in &s.syscalls {
        for x in &r.reached_by {
            listed.insert((
                x.function.library.clone(),
                x.function.nid.clone(),
                format!("nr {}", r.nr),
            ));
        }
    }
    for r in &s.ioctls {
        for u in &r.uses {
            listed.insert((
                u.function.library.clone(),
                u.function.nid.clone(),
                format!("command {}", r.command),
            ));
        }
    }
    let mut out: Vec<String> = named
        .difference(&listed)
        .map(|(l, n, w)| format!("{l} {n}: {w} not listed"))
        .collect();
    out.extend(
        listed
            .difference(&named)
            .map(|(l, n, w)| format!("{l} {n}: {w} listed, named by no record")),
    );
    out
}

/// decision-22: over each platform's root of orbdata's HEAD, the summary lists every number and
/// command its library files name, under the function that names it, and nothing else; every
/// library file is listed. The controls: a planted number and a planted command are found missing
/// from the summary of the files before the plant, and a summary of a file taken away is found
/// to list what no record names.
#[test]
fn heads_summary_lists_every_number_and_command_its_files_name() {
    let root = support::root();
    for (dir, platform) in [("measured/ps4", "ps4"), ("measured/ps5", "ps5")] {
        let measured = root.join(dir);
        let roots = atlas_generate::roots::of_root(&measured).expect("roots");
        let newest = roots.last().expect("a root");
        let files: Vec<(String, Value)> = atlas_generate::generate::measured_libraries(&newest.dir)
            .into_iter()
            .map(|l| {
                let doc = atlas_generate::generate::image_for(&newest.dir, &l).expect("read");
                (l, doc)
            })
            .collect();
        assert!(!files.is_empty(), "{dir}: no library file");
        let s = kernel_summary::of_roots(&roots).expect("the summary");
        assert_eq!(s.platform, platform);
        assert_eq!(s.firmware, newest.firmware);
        let libraries: Vec<String> = files.iter().map(|(l, _)| l.clone()).collect();
        assert_eq!(s.libraries, libraries, "{dir}");
        assert!(!s.syscalls.is_empty(), "{dir}: no number at all");
        assert_eq!(faults(&s, &files), Vec::<String>::new(), "{dir}");

        // Controls: a planted number and command, missing from the summary made before them.
        let mut planted = files.clone();
        planted[0].1["functions"]["ZZZZZZZZZZZ"] = json!({
            "syscalls": [{"nr": 999_999}],
            "ioctl_fields": {"fields": [{"position": 0, "offset": 0, "command": "0x2000ffff"}]},
        });
        let found = faults(&s, &planted);
        assert!(
            found.iter().any(|f| f.contains("nr 999999 not listed"))
                && found
                    .iter()
                    .any(|f| f.contains("command 0x2000ffff not listed")),
            "{found:?}"
        );
        // A file taken away: what the summary lists of it, no record names.
        let fewer: Vec<(String, Value)> = files
            .iter()
            .filter(|(l, _)| {
                s.syscalls
                    .iter()
                    .all(|r| r.reached_by.iter().all(|x| x.function.library != *l))
            })
            .cloned()
            .collect();
        assert!(
            faults(&s, &fewer)
                .iter()
                .any(|f| f.contains("named by no record")),
            "{dir}"
        );
    }
}
