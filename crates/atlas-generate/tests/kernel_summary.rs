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
    summary("ps5", "7.00", files, &[], &BTreeMap::new())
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
    let s = summary("ps5", "7.00", &files, &[], &names);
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
    let s = summary("ps5", "7.00", &files, &[], &names);
    let want = json!({
      "schema": "orbatlas-kernel-summary/2", "platform": "ps5", "firmware": "7.00",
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
    let s = summary("ps5", "7.00", &files, &[], &BTreeMap::new());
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
fn every_tree_has_the_six_files_of_its_own_root() {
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
                kernel_summary::DEVICES_CSV,
                kernel_summary::JSON_FILE,
                kernel_summary::IOCTLS_CSV,
                kernel_summary::NOT_READ_CSV,
                kernel_summary::SYSCALLS_CSV,
                kernel_summary::SYSCTLS_CSV,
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
    assert_eq!(files.len(), 6);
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

// --- K2e: the images' kernel records joined (ATL-88 stage 2) -----------------------------------

use kernel_summary::{ImageHow, ImageReach};

const C: &str = "CCCCCCCCCCC";

/// A library's document of `image` with no function and the kernel record of `stubs` (address,
/// NIDs, number), `calls` (stub-call numbers) and `imports` (NID, calls, refs).
fn with_kernel(
    library: &str,
    image: &str,
    stubs: &[(&str, &[&str], u64)],
    calls: &[u64],
    imports: &[(&str, u64, u64)],
) -> (String, Value) {
    let found: Vec<Value> = stubs
        .iter()
        .map(|(a, nids, nr)| {
            let mut e = json!({"address": a, "nr": nr});
            if !nids.is_empty() {
                e["nids"] = json!(nids);
            }
            e
        })
        .collect();
    let functions: Vec<Value> = calls
        .iter()
        .map(|nr| json!({"function": "0x2000", "calls": [{"at": "0x2010", "stub": "0x1230", "nr": nr, "unchanged": []}]}))
        .collect();
    let uses: Vec<Value> = imports
        .iter()
        .map(|(nid, call, refs)| {
            json!({"nid": nid, "library": "libkernel", "call": call, "tail": 0, "indirect": 0, "ref": refs})
        })
        .collect();
    (
        library.to_string(),
        json!({
            "image": {"name": image},
            "functions": {},
            "kernel": {
                "image": image,
                "stubs": {"found": found},
                "stub_calls": {"functions": functions, "not_read": []},
                "imports": {"found": uses},
            },
        }),
    )
}

fn images_of(s: &Summary, nr: u64) -> Vec<ImageReach> {
    s.syscalls
        .iter()
        .find(|r| r.nr == nr)
        .map(|r| r.images.clone())
        .unwrap_or_default()
}

fn reach(image: &str, how: ImageHow, via: Option<&str>, from: Option<&str>) -> ImageReach {
    ImageReach {
        image: image.into(),
        how,
        via: via.map(str::to_string),
        from: from.map(str::to_string),
        conflict: false,
    }
}

#[test]
fn an_exported_stub_gives_its_image() {
    let s = of(&[with_kernel(
        "libkernel",
        "libkernel.sprx",
        &[("0x1230", &[B], 54), ("0x1250", &[], 4)],
        &[],
        &[],
    )]);
    assert_eq!(s.images_scanned, Some(1));
    assert_eq!(
        images_of(&s, 54),
        vec![reach("libkernel.sprx", ImageHow::Stub, Some(B), None)]
    );
    // An unexported stub is the image's, through no NID; no function of a library reaches it.
    assert_eq!(
        images_of(&s, 4),
        vec![reach("libkernel.sprx", ImageHow::Stub, None, None)]
    );
    assert!(s.syscalls.iter().all(|r| r.reached_by.is_empty()));
    // Control: a record with no stub gives no row.
    let s = of(&[with_kernel("libkernel", "libkernel.sprx", &[], &[], &[])]);
    assert!(s.syscalls.is_empty());
    assert_eq!(s.images_scanned, Some(1));
}

#[test]
fn a_stub_call_gives_its_image() {
    let s = of(&[with_kernel(
        "libSceTiny",
        "libSceTiny.sprx",
        &[],
        &[20],
        &[],
    )]);
    assert_eq!(
        images_of(&s, 20),
        vec![reach("libSceTiny.sprx", ImageHow::StubCall, None, None)]
    );
}

#[test]
fn an_import_of_a_stub_nid_reaches_its_number_through_the_exporting_image() {
    let kernel = with_kernel(
        "libkernel",
        "libkernel.sprx",
        &[("0x1230", &[B], 54)],
        &[],
        &[],
    );
    let s = of(&[
        kernel.clone(),
        with_kernel("libSceTiny", "libSceTiny.sprx", &[], &[], &[(B, 2, 0)]),
    ]);
    assert_eq!(s.images_scanned, Some(2));
    assert_eq!(
        images_of(&s, 54),
        vec![
            reach(
                "libSceTiny.sprx",
                ImageHow::ImportStub,
                Some(B),
                Some("libkernel.sprx")
            ),
            reach("libkernel.sprx", ImageHow::Stub, Some(B), None),
        ]
    );
    // Control: an import named only by a reference, and an import of a NID no image stubs, reach
    // nothing.
    let s = of(&[
        kernel,
        with_kernel(
            "libSceTiny",
            "libSceTiny.sprx",
            &[],
            &[],
            &[(B, 0, 3), (C, 5, 0)],
        ),
    ]);
    assert_eq!(
        images_of(&s, 54),
        vec![reach("libkernel.sprx", ImageHow::Stub, Some(B), None)]
    );
    assert_eq!(s.syscalls.len(), 1);
}

#[test]
fn a_nid_stubbed_with_two_numbers_is_a_conflict() {
    let s = of(&[
        with_kernel(
            "libkernel",
            "libkernel.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
        with_kernel(
            "libkernel_sys",
            "libkernel_sys.sprx",
            &[("0x1230", &[B], 55)],
            &[],
            &[],
        ),
        with_kernel("libSceTiny", "libSceTiny.sprx", &[], &[], &[(B, 1, 0)]),
    ]);
    for (nr, from) in [(54, "libkernel.sprx"), (55, "libkernel_sys.sprx")] {
        let got = images_of(&s, nr);
        assert!(got.iter().all(|r| r.conflict), "{nr}: {got:?}");
        assert!(
            got.contains(&ImageReach {
                conflict: true,
                ..reach("libSceTiny.sprx", ImageHow::ImportStub, Some(B), Some(from))
            }),
            "{nr}: {got:?}"
        );
    }
    // Control: one number, by two images, is no conflict.
    let s = of(&[
        with_kernel(
            "libkernel",
            "libkernel.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
        with_kernel(
            "libkernel_sys",
            "libkernel_sys.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
    ]);
    assert!(images_of(&s, 54).iter().all(|r| !r.conflict));
    assert_eq!(images_of(&s, 54).len(), 2);
}

#[test]
fn two_libraries_of_one_image_are_one_image() {
    let s = of(&[
        with_kernel(
            "libkernel",
            "libkernel.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
        with_kernel(
            "libkernel_sys",
            "libkernel.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
    ]);
    assert_eq!(s.images_scanned, Some(1));
    assert_eq!(images_of(&s, 54).len(), 1);
}

#[test]
fn no_kernel_file_keeps_stage_ones_json_byte_for_byte() {
    let files = [lib("libSceTiny", json!({A: {"syscalls": [{"nr": 54}]}}))];
    let text = kernel_summary::render_json(&of(&files));
    assert!(!text.contains("images"), "{text}");
    assert_eq!(
        text,
        "{\n  \"schema\": \"orbatlas-kernel-summary/2\",\n  \"platform\": \"ps5\",\n  \"firmware\": \"7.00\",\n  \"libraries\": [\n    \"libSceTiny\"\n  ],\n  \"syscalls\": [\n    {\n      \"nr\": 54,\n      \"reached_by\": [\n        {\n          \"library\": \"libSceTiny\",\n          \"nid\": \"AAAAAAAAAAA\",\n          \"how\": [\n            \"run\"\n          ]\n        }\n      ]\n    }\n  ],\n  \"ioctls\": []\n}\n"
    );
    // Control: with a kernel record the document says how many images it read, and reads back.
    let s = of(&[
        files[0].clone(),
        with_kernel(
            "libkernel",
            "libkernel.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
    ]);
    let text = kernel_summary::render_json(&s);
    assert!(text.contains("\"images_scanned\": 1"), "{text}");
    let back: Summary = serde_json::from_str(&text).expect("a summary");
    assert_eq!(back, s);
}

/// decision-22: over each platform's root of orbdata's HEAD, every stub of every library's kernel
/// record is listed under its number with its image. The control: a planted stub is found missing
/// from the summary made before it.
#[test]
fn heads_summary_lists_every_stub_of_every_image() {
    let root = support::root();
    for dir in ["measured/ps4", "measured/ps5"] {
        let roots = atlas_generate::roots::of_root(&root.join(dir)).expect("roots");
        let newest = roots.last().expect("a root");
        let mut files: Vec<(String, Value)> =
            atlas_generate::generate::measured_libraries(&newest.dir)
                .into_iter()
                .map(|l| {
                    let doc = atlas_generate::generate::image_for(&newest.dir, &l).expect("read");
                    (l, doc)
                })
                .collect();
        // And every image's record no library reads (ATL-88 stage 2).
        for image in atlas_format::image_kernel::images(&newest.dir) {
            let dir = atlas_format::image_kernel::dir(&newest.dir, &image);
            let doc = atlas_format::image_kernel::read(&dir).expect("an image's file reads");
            files.push((format!("images/{image}"), doc));
        }
        let s = kernel_summary::of_roots(&roots).expect("the summary");
        let missing = |files: &[(String, Value)]| -> Vec<String> {
            let mut out = Vec::new();
            for (_, doc) in files {
                let image = doc["kernel"]["image"].as_str().unwrap_or_default();
                for st in doc["kernel"]["stubs"]["found"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    let nr = st["nr"].as_u64().unwrap_or(u64::MAX);
                    if !images_of(&s, nr)
                        .iter()
                        .any(|r| r.image == image && r.how == ImageHow::Stub)
                    {
                        out.push(format!("{image}: stub {nr}"));
                    }
                }
            }
            out
        };
        assert!(
            s.images_scanned.is_some_and(|n| n > 0),
            "{dir}: no kernel record"
        );
        assert_eq!(missing(&files), Vec::<String>::new(), "{dir}");
        let mut planted = files.clone();
        planted[0].1["kernel"]["stubs"]["found"]
            .as_array_mut()
            .expect("found")
            .push(json!({"address": "0x1", "nr": 999_999}));
        assert_eq!(missing(&planted).len(), 1, "{dir}");
    }
}

/// A library measured from another of its images (its document naming its own image) holds the
/// record of the image read: the summary keys an image by the name its record gives. The control:
/// two libraries whose records name one image are one image.
#[test]
fn an_image_is_the_one_its_record_names() {
    let mut sys = with_kernel(
        "libkernel_sys",
        "libkernel_sys.sprx",
        &[("0x1230", &[B], 54)],
        &[],
        &[],
    );
    sys.1["image"]["name"] = json!("libkernel.sprx");
    let s = of(&[
        with_kernel(
            "libkernel",
            "libkernel.sprx",
            &[("0x1230", &[B], 54)],
            &[],
            &[],
        ),
        sys,
    ]);
    assert_eq!(s.images_scanned, Some(2));
    let images: Vec<String> = images_of(&s, 54).into_iter().map(|r| r.image).collect();
    assert_eq!(images, ["libkernel.sprx", "libkernel_sys.sprx"]);
}

/// ATL-88 stage 2: the kernel record of an image no library reads (its `images/<image>/kernel.json`)
/// is counted in `images_scanned` and listed under each number it reaches, as a library's record
/// is: its own stub, and an import of a NID another image exports as a stub. The control: without
/// it, the count is the libraries' images alone and its numbers are not listed.
#[test]
fn an_image_no_library_reads_is_counted_and_listed() {
    let files = [with_kernel(
        "libkernel",
        "libkernel.sprx",
        &[("0x1230", &[B], 54)],
        &[],
        &[],
    )];
    let image = with_kernel(
        "-",
        "libSceOther.sprx",
        &[("0x1300", &[], 77)],
        &[],
        &[(B, 1, 0)],
    )
    .1["kernel"]
        .clone();
    let s = summary("ps5", "7.00", &files, &[image], &BTreeMap::new());
    assert_eq!(s.images_scanned, Some(2));
    assert_eq!(s.libraries, ["libkernel"]);
    assert_eq!(
        images_of(&s, 54),
        vec![
            reach(
                "libSceOther.sprx",
                ImageHow::ImportStub,
                Some(B),
                Some("libkernel.sprx")
            ),
            reach("libkernel.sprx", ImageHow::Stub, Some(B), None),
        ]
    );
    assert_eq!(
        images_of(&s, 77),
        vec![reach("libSceOther.sprx", ImageHow::Stub, None, None)]
    );
    // The control.
    let s = summary("ps5", "7.00", &files, &[], &BTreeMap::new());
    assert_eq!(s.images_scanned, Some(1));
    assert!(images_of(&s, 77).is_empty());
}

/// The summary of a root reads its `images/` (atlas-format's image_kernel): an image's file written
/// beside a library is counted. The control: the same root without it counts the library's image
/// alone.
#[test]
fn the_summary_of_a_root_reads_its_images() {
    let d = support::Scratch::new("kernel-images");
    let root = d.join("measured/ps5");
    let mut doc = measured("ps5", "7.00", json!({}));
    doc["kernel"] = with_kernel(
        "libSceTiny",
        "libSceTiny.sprx",
        &[("0x1230", &[B], 54)],
        &[],
        &[],
    )
    .1["kernel"]
        .clone();
    support::write_library(&root, &doc);
    let summarised = || {
        let roots = atlas_generate::roots::of_root(&root).expect("roots");
        kernel_summary::of_roots(&roots).expect("the summary")
    };
    assert_eq!(summarised().images_scanned, Some(1));
    let record = json!({
        "image": "libSceOther.sprx", "sha256": "1".repeat(64),
        "stubs": {"method": "m", "assumes": "a", "task": "t",
                  "found": [{"address": "0x1300", "nr": 77}]},
        "stub_calls": {"method": "m", "assumes": "a", "task": "t", "functions": [], "not_read": []},
        "imports": {"method": "m", "assumes": "a", "task": "t", "found": []},
    });
    let dir = atlas_format::image_kernel::dir(&root, "libSceOther.sprx");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let text = atlas_format::image_kernel::render("libSceOther.sprx", &record, &"0".repeat(64))
        .expect("rendered");
    std::fs::write(dir.join("kernel.json"), text).expect("write");
    let s = summarised();
    assert_eq!(s.images_scanned, Some(2));
    assert_eq!(
        images_of(&s, 77),
        vec![reach("libSceOther.sprx", ImageHow::Stub, None, None)]
    );
    // The image's file is no library's.
    assert_eq!(s.libraries, ["libSceTiny"]);
}

// --- stage 3 (ATL-88.26, the plan's K3j) ---------------------------------------------------------

/// A watched site of `callee` in the function at `function`, its positions' values.
fn site(at: &str, function: &str, callee: &str, arguments: Value) -> Value {
    json!({"at": at, "class": "call", "function": function, "nids": [A],
           "callee": {"name": callee, "nid": atlas_shared::nid(callee), "library": "libkernel"},
           "paths": 1, "arguments": arguments})
}

fn string_at(position: u64, text: &str) -> Value {
    json!({"position": position, "reading": "string",
           "values": [{"string": text, "address": "0x8000", "paths": 1}], "not_established": []})
}

fn integer_at(position: u64, value: &str) -> Value {
    json!({"position": position, "reading": "integer",
           "values": [{"value": value, "bits": 32, "paths": 1}], "not_established": []})
}

fn reason_at(position: u64, reading: &str, reason: &str) -> Value {
    json!({"position": position, "reading": reading, "values": [],
           "not_established": [{"reason": reason, "paths": 1}]})
}

/// An image's kernel record of stage 2's empty sections and these stage 3 ones.
fn stage_3(
    image: &str,
    found: Vec<Value>,
    not_read: Vec<Value>,
    syscalls: Vec<Value>,
    strings: Vec<Value>,
) -> Value {
    json!({
        "image": image, "sha256": format!("{:0>64}", image.len()),
        "stubs": {"found": []}, "stub_calls": {"functions": [], "not_read": []},
        "imports": {"found": []},
        "calls": {"found": found, "not_read": not_read},
        "syscalls": {"found": syscalls, "not_read": []},
        "strings": {"prefixes": ["/dev/"], "found": strings},
    })
}

fn of_images(images: &[Value]) -> Summary {
    summary("ps5", "7.00", &[], images, &BTreeMap::new())
}

/// `open("/dev/tinydev0", 2)` at 0x2010, then `ioctl(fd, 0xc0084401)` at 0x2030 on its result.
fn open_then_ioctl(fd: Value) -> Vec<Value> {
    vec![
        site(
            "0x2010",
            "0x2000",
            "open",
            json!([string_at(0, "/dev/tinydev0"), integer_at(1, "0x2")]),
        ),
        site(
            "0x2030",
            "0x2000",
            "ioctl",
            json!([
            {"position": 0, "reading": "from-call", "values": [fd], "not_established": []},
            {"position": 1, "reading": "ioctl-command",
             "values": [{"value": "0xc0084401", "bits": 32, "paths": 1,
                         "decoded": {"direction": "in_out", "size": 8, "group": "0x44", "number": 1}}],
             "not_established": []}]),
        ),
    ]
}

#[test]
fn an_inline_syscall_reaches_its_number_through_the_image() {
    let k = stage_3(
        "libSceTiny.sprx",
        vec![],
        vec![],
        vec![json!({"at": "0x5010", "function": "0x5000", "paths": 1,
               "values": [{"nr": 20, "paths": 1}], "not_established": []})],
        vec![],
    );
    let s = of_images(&[k]);
    let row = s.syscalls.iter().find(|r| r.nr == 20).expect("20 listed");
    assert_eq!(row.images[0].how, kernel_summary::ImageHow::Inline);
    assert_eq!(row.images[0].image, "libSceTiny.sprx");
    // The control: a syscall whose number is not established adds no number.
    let k = stage_3(
        "libSceTiny.sprx",
        vec![],
        vec![],
        vec![
            json!({"at": "0x5010", "function": "0x5000", "paths": 1, "values": [],
               "not_established": [{"reason": "load", "about": "0x5008", "paths": 1}]}),
        ],
        vec![],
    );
    let s = of_images(&[k]);
    assert!(s.syscalls.is_empty());
    assert_eq!(s.not_read.expect("counted").numbers["load"], 1);
}

#[test]
fn an_opened_path_is_a_device_with_its_flags() {
    let k = stage_3(
        "libSceTiny.sprx",
        open_then_ioctl(json!({"value": "0x3", "bits": 32, "paths": 1})),
        vec![],
        vec![],
        vec![],
    );
    let s = of_images(&[k]);
    assert_eq!(s.devices.len(), 1);
    let d = &s.devices[0];
    assert_eq!(
        (d.path.as_str(), d.opened, d.sites),
        ("/dev/tinydev0", true, 1)
    );
    assert_eq!(d.via, vec!["open"]);
    assert_eq!(d.flags, vec!["0x2"]);
    assert_eq!(d.images, vec!["libSceTiny.sprx"]);
    assert_eq!(d.functions[0].function, "0x2000");
    assert_eq!(d.functions[0].nids, vec![A]);
    // Named through names/ by its export's NID.
    let names = BTreeMap::from([(A.to_string(), "sceTinyOpen".to_string())]);
    let s = kernel_summary::named(s, &names);
    assert_eq!(
        s.devices[0].functions[0].name.as_deref(),
        Some("sceTinyOpen")
    );
    // The control: a path not established opens no device.
    let k = stage_3(
        "libSceTiny.sprx",
        vec![site(
            "0x2010",
            "0x2000",
            "open",
            json!([reason_at(0, "string", "entry"), integer_at(1, "0x2")]),
        )],
        vec![],
        vec![],
        vec![],
    );
    assert!(of_images(&[k]).devices.is_empty());
    // decision-29 point 3: shm_open's name is a named object's, never a device's.
    let k = stage_3(
        "libSceTiny.sprx",
        vec![site(
            "0x2010",
            "0x2000",
            "shm_open",
            json!([string_at(0, "/tmp/tinyshm"), integer_at(1, "0x2")]),
        )],
        vec![],
        vec![],
        vec![],
    );
    let s = of_images(&[k]);
    assert!(s.devices.is_empty());
    assert_eq!(s.named[0].name, "/tmp/tinyshm");
    assert_eq!(s.console_strings(), vec!["/tmp/tinyshm".to_string()]);
}

#[test]
fn a_dev_string_no_call_opens_is_listed_as_not_opened() {
    let listed = vec![
        json!({"address": "0x8040", "text": "/dev/tinydev1", "refs": [{"at": "0x9010", "kind": "data"}]}),
    ];
    let s = of_images(&[stage_3(
        "libSceTiny.sprx",
        vec![],
        vec![],
        vec![],
        listed.clone(),
    )]);
    let d = &s.devices[0];
    assert_eq!(
        (d.path.as_str(), d.opened, d.sites),
        ("/dev/tinydev1", false, 0)
    );
    assert_eq!(d.images, vec!["libSceTiny.sprx"]);
    // The control: the same path opened is opened.
    let opened = vec![site(
        "0x2010",
        "0x2000",
        "open",
        json!([string_at(0, "/dev/tinydev1"), integer_at(1, "0x2")]),
    )];
    let s = of_images(&[stage_3("libSceTiny.sprx", opened, vec![], vec![], listed)]);
    assert_eq!(s.devices.len(), 1);
    assert!(s.devices[0].opened);
}

#[test]
fn an_ioctl_on_an_opens_fd_is_joined_to_that_path() {
    let fd = json!({"from_call": {"at": "0x2010", "nid": atlas_shared::nid("open"), "name": "open"}, "paths": 1});
    let s = of_images(&[stage_3(
        "libSceTiny.sprx",
        open_then_ioctl(fd),
        vec![],
        vec![],
        vec![],
    )]);
    let row = s
        .ioctls
        .iter()
        .find(|r| r.command == "0xc0084401")
        .expect("the command");
    assert_eq!(row.devices, vec!["/dev/tinydev0"]);
    assert_eq!(row.images[0].image, "libSceTiny.sprx");
    assert_eq!(row.direction, "in_out");
    // The control: an fd passed in joins no path, but the command is listed.
    let k = stage_3(
        "libSceTiny.sprx",
        open_then_ioctl(json!({"value": "0x3", "bits": 32, "paths": 1})),
        vec![],
        vec![],
        vec![],
    );
    let s = of_images(&[k]);
    let row = s
        .ioctls
        .iter()
        .find(|r| r.command == "0xc0084401")
        .expect("the command");
    assert!(row.devices.is_empty());
    assert_eq!(row.images.len(), 1);
}

#[test]
fn a_mib_and_a_name_are_listed_with_their_images() {
    let found = vec![
        site(
            "0x2010",
            "0x2000",
            "sysctl",
            json!([
            {"position": 0, "reading": "int-array",
             "values": [{"array": [1, 14], "width": 32, "where": "stack", "paths": 1}], "not_established": []},
            integer_at(1, "0x2")]),
        ),
        site(
            "0x2050",
            "0x2040",
            "sysctlbyname",
            json!([string_at(0, "kern.tinyname")]),
        ),
    ];
    let s = of_images(&[stage_3("libSceTiny.sprx", found, vec![], vec![], vec![])]);
    let x = s.sysctls.expect("sysctls");
    assert_eq!(x.mibs[0].mib, vec![1, 14]);
    assert_eq!(x.mibs[0].functions[0].image, "libSceTiny.sprx");
    assert_eq!(x.names[0].name, "kern.tinyname");
    assert_eq!(x.names[0].via, vec!["sysctlbyname"]);
    // The control: a MIB not established names no sysctl.
    let found = vec![site(
        "0x2010",
        "0x2000",
        "sysctl",
        json!([
            reason_at(0, "int-array", "count-not-constant"),
            integer_at(1, "0x2")
        ]),
    )];
    assert!(
        of_images(&[stage_3("libSceTiny.sprx", found, vec![], vec![], vec![])])
            .sysctls
            .is_none()
    );
}

#[test]
fn mmap_prot_and_flags_pairs_are_listed() {
    let mmap = |flags: Value| {
        site(
            "0x2010",
            "0x2000",
            "mmap",
            json!([integer_at(2, "0x3"), flags]),
        )
    };
    let s = of_images(&[stage_3(
        "libSceTiny.sprx",
        vec![mmap(integer_at(3, "0x1002"))],
        vec![],
        vec![],
        vec![],
    )]);
    assert_eq!(s.mmaps.len(), 1);
    assert_eq!(
        (s.mmaps[0].prot.as_deref(), s.mmaps[0].flags.as_deref()),
        (Some("0x3"), Some("0x1002"))
    );
    // The control: flags not established are absent, the prot kept.
    let s = of_images(&[stage_3(
        "libSceTiny.sprx",
        vec![mmap(reason_at(3, "integer", "load"))],
        vec![],
        vec![],
        vec![],
    )]);
    assert_eq!(
        (s.mmaps[0].prot.as_deref(), s.mmaps[0].flags.as_deref()),
        (Some("0x3"), None)
    );
}

#[test]
fn a_named_object_and_an_any_rows_strings_are_listed() {
    let any = |p: u64, text: &str| {
        json!({"position": p, "reading": "any",
        "values": [{"string": text, "address": "0x8010", "paths": 1}], "not_established": []})
    };
    let found = vec![
        site(
            "0x2010",
            "0x2000",
            "sem_open",
            json!([string_at(0, "/tinysem"), integer_at(1, "0x200")]),
        ),
        site(
            "0x2050",
            "0x2040",
            "sceKernelCreateSema",
            json!([any(1, "TinySema"), any(5, "TinyLate")]),
        ),
    ];
    let s = of_images(&[stage_3("libSceTiny.sprx", found, vec![], vec![], vec![])]);
    let rows: Vec<(&str, &str, u64, Option<bool>)> = s
        .named
        .iter()
        .map(|r| (r.callee.as_str(), r.name.as_str(), r.position, r.declared))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("sceKernelCreateSema", "TinySema", 1, Some(false)),
            ("sceKernelCreateSema", "TinyLate", 5, Some(false)),
            ("sem_open", "/tinysem", 0, None),
        ]
    );
    // names/ declaring three parameters cuts the any row to them (decision-28 point 7); the
    // control: one names/ does not declare keeps all six, marked so.
    let params = BTreeMap::from([(atlas_shared::nid("sceKernelCreateSema"), 3usize)]);
    let cut = kernel_summary::declared(s.clone(), &params);
    let rows: Vec<(&str, u64, Option<bool>)> = cut
        .named
        .iter()
        .map(|r| (r.name.as_str(), r.position, r.declared))
        .collect();
    assert_eq!(
        rows,
        vec![("TinySema", 1, Some(true)), ("/tinysem", 0, None)]
    );
    let kept = kernel_summary::declared(s, &BTreeMap::new());
    assert_eq!(kept.named.len(), 3);
}

#[test]
fn not_read_reasons_are_counted_per_section() {
    let callee = json!({"name": "open", "nid": atlas_shared::nid("open")});
    let not_read = vec![
        json!({"at": "0x4100", "callee": callee, "reason": "too-many-states", "limit": 512}),
        json!({"at": "0x4200", "callee": callee, "reason": "indirect-jump", "about": "0x41f0"}),
        json!({"at": "0x4300", "callee": callee, "reason": "indirect-jump", "about": "0x41f0"}),
    ];
    let found = vec![site(
        "0x2010",
        "0x2000",
        "open",
        json!([
            reason_at(0, "string", "stack"),
            reason_at(1, "integer", "entry")
        ]),
    )];
    let s = of_images(&[stage_3("libSceTiny.sprx", found, not_read, vec![], vec![])]);
    let n = s.not_read.expect("counted");
    assert_eq!(
        n.calls,
        BTreeMap::from([
            ("indirect-jump".to_string(), 2),
            ("too-many-states".to_string(), 1)
        ])
    );
    assert_eq!(
        n.positions,
        BTreeMap::from([("entry".to_string(), 1), ("stack".to_string(), 1)])
    );
    // The control: a record with nothing refused counts nothing.
    let s = of_images(&[stage_3("libSceTiny.sprx", vec![], vec![], vec![], vec![])]);
    assert!(s.not_read.is_none());
}

#[test]
fn no_stage_3_section_keeps_the_stage_2_summary() {
    let stage_2 = with_kernel(
        "libkernel",
        "libkernel.sprx",
        &[("0x1230", &[B], 54)],
        &[],
        &[],
    );
    let before = kernel_summary::render_json(&of(std::slice::from_ref(&stage_2)));
    // The same record with empty stage 3 sections gives the same document.
    let mut empty = stage_2.clone();
    let k = &mut empty.1["kernel"];
    k["calls"] = json!({"found": [], "not_read": []});
    k["syscalls"] = json!({"found": [], "not_read": []});
    k["strings"] = json!({"prefixes": ["/dev/"], "found": []});
    assert_eq!(kernel_summary::render_json(&of(&[empty.clone()])), before);
    for key in ["devices", "sysctls", "mmaps", "named", "not_read"] {
        assert!(!before.contains(&format!("\"{key}\"")), "{key}");
    }
    // The control: a stage 3 fact adds its table.
    empty.1["kernel"]["strings"]["found"] =
        json!([{"address": "0x8000", "text": "/dev/x", "refs": []}]);
    assert!(kernel_summary::render_json(&of(&[empty])).contains("\"devices\""));
}

#[test]
fn the_csvs_have_a_row_per_device_and_per_sysctl() {
    let fd = json!({"from_call": {"at": "0x2010", "nid": atlas_shared::nid("open"), "name": "open"}, "paths": 1});
    let mut found = open_then_ioctl(fd);
    found.push(site(
        "0x2050",
        "0x2040",
        "sysctlbyname",
        json!([string_at(0, "kern.tinyname")]),
    ));
    let listed = vec![json!({"address": "0x8040", "text": "/dev/tinydev1", "refs": []})];
    let s = of_images(&[stage_3("libSceTiny.sprx", found, vec![], vec![], listed)]);
    assert_eq!(
        kernel_summary::render_devices_csv(&s),
        "platform,firmware,path,opened,via,flags,sites,image,function,nid,name\n\
         ps5,7.00,/dev/tinydev0,true,open,0x2,1,libSceTiny.sprx,0x2000,AAAAAAAAAAA,\n\
         ps5,7.00,/dev/tinydev1,false,,,0,libSceTiny.sprx,,,\n"
    );
    assert_eq!(
        kernel_summary::render_sysctls_csv(&s),
        "platform,firmware,kind,sysctl,via,sites,image,function,nid,name\n\
         ps5,7.00,name,kern.tinyname,sysctlbyname,1,libSceTiny.sprx,0x2040,AAAAAAAAAAA,\n"
    );
    // The control: no stage 3 fact, the header alone.
    let empty = of_images(&[]);
    assert_eq!(
        kernel_summary::render_sysctls_csv(&empty).lines().count(),
        1
    );
    assert_eq!(
        kernel_summary::render_devices_csv(&empty).lines().count(),
        1
    );
}

// --- ATL-97: every site not read, listed ---------------------------------------------------------

/// What is wrong with `s`'s list of sites not read against `records` (each image's kernel record,
/// an image named twice read once): a `not_read` entry of a record's `calls` or `syscalls` the list
/// does not hold once with its image, sha256, function, callee and reason, an entry it holds that
/// no record has, or a count of `not_read` that is not the list's.
fn not_read_faults(s: &Summary, records: &[&Value]) -> Vec<String> {
    use std::collections::BTreeSet;
    type Key = (
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        String,
    );
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut want: BTreeMap<Key, u64> = BTreeMap::new();
    for k in records {
        let (image, sha) = (k["image"].as_str().unwrap(), k["sha256"].as_str().unwrap());
        if !seen.insert((image.to_string(), sha.to_string())) {
            continue;
        }
        for (section, kind) in [("calls", "call"), ("syscalls", "inline-syscall")] {
            for e in k[section]["not_read"].as_array().into_iter().flatten() {
                let key = (
                    image.to_string(),
                    sha.to_string(),
                    kind.to_string(),
                    e["at"].as_str().unwrap().to_string(),
                    e["function"].as_str().map(str::to_string),
                    e["callee"]["nid"].as_str().map(str::to_string),
                    e["reason"].as_str().unwrap().to_string(),
                );
                *want.entry(key).or_default() += 1;
            }
        }
    }
    let mut got: BTreeMap<Key, u64> = BTreeMap::new();
    for r in &s.not_read_sites {
        let key = (
            r.image.clone(),
            r.sha256.clone(),
            r.kind.clone(),
            r.at.clone(),
            r.function.clone(),
            r.callee.as_ref().map(|c| c.nid.clone()),
            r.reason.clone(),
        );
        *got.entry(key).or_default() += 1;
    }
    let mut out = Vec::new();
    for (k, n) in &want {
        if got.get(k) != Some(n) {
            out.push(format!("{k:?}: listed {:?} times, not {n}", got.get(k)));
        }
    }
    for k in got.keys().filter(|k| !want.contains_key(*k)) {
        out.push(format!("{k:?}: listed, in no record"));
    }
    let counted = |kind: &str| -> BTreeMap<String, u64> {
        let mut m: BTreeMap<String, u64> = BTreeMap::new();
        for r in s.not_read_sites.iter().filter(|r| r.kind == kind) {
            *m.entry(r.reason.clone()).or_default() += 1;
        }
        m
    };
    let (calls, syscalls) = s
        .not_read
        .as_ref()
        .map(|n| (n.calls.clone(), n.syscalls.clone()))
        .unwrap_or_default();
    if calls != counted("call") || syscalls != counted("inline-syscall") {
        out.push("the counts are not the list's".into());
    }
    out
}

/// A record of `image` whose watched calls and inline syscalls are not read, each as the scan
/// writes it.
fn refused_record(image: &str, sha: &str) -> Value {
    let open = json!({"name": "open", "nid": atlas_shared::nid("open"), "library": "libkernel"});
    let mut k = stage_3(
        image,
        vec![],
        vec![
            json!({"at": "0x4100", "function": "0x4000", "nids": [A], "callee": open,
                   "reason": "too-many-states", "limit": 512}),
            json!({"at": "0x4200", "function": "0x41f0", "callee": open,
                   "reason": "indirect-jump", "about": "0x41f8"}),
            json!({"at": "0x900", "callee": open, "reason": "no-function"}),
        ],
        vec![],
        vec![],
    );
    k["sha256"] = json!(sha);
    k["syscalls"]["not_read"] =
        json!([{"at": "0x6010", "function": "0x6000", "reason": "unreached"}]);
    k
}

#[test]
fn every_site_not_read_is_listed_once_with_its_function_callee_and_reason() {
    let one = refused_record("libSceTiny.sprx", &"1".repeat(64));
    let other = refused_record("libSceOther.sprx", &"2".repeat(64));
    // The same image twice (a library's record and its images/ file) is listed once.
    let records = [one.clone(), other.clone(), one.clone()];
    let names = BTreeMap::from([(A.to_string(), "sceTinyOpens".to_string())]);
    let s = summary("ps5", "7.00", &[], &records, &names);
    assert_eq!(
        not_read_faults(&s, &[&one, &other, &one]),
        Vec::<String>::new()
    );
    assert_eq!(s.not_read_sites.len(), 8);
    // Sorted by image, then kind, then address by its value (0x900 before 0x4100).
    let order: Vec<(&str, &str, &str)> = s
        .not_read_sites
        .iter()
        .map(|r| (r.image.as_str(), r.kind.as_str(), r.at.as_str()))
        .collect();
    assert_eq!(
        &order[..4],
        [
            ("libSceOther.sprx", "call", "0x900"),
            ("libSceOther.sprx", "call", "0x4100"),
            ("libSceOther.sprx", "call", "0x4200"),
            ("libSceOther.sprx", "inline-syscall", "0x6010"),
        ]
    );
    let first = &s.not_read_sites[1];
    assert_eq!(first.function.as_deref(), Some("0x4000"));
    assert_eq!(first.name.as_deref(), Some("sceTinyOpens"));
    assert_eq!(first.callee.as_ref().map(|c| c.name.as_str()), Some("open"));
    assert_eq!(
        (first.reason.as_str(), first.limit),
        ("too-many-states", Some(512))
    );
    assert_eq!(s.not_read_sites[0].function, None);
    assert_eq!(s.not_read_sites[3].callee, None);
    assert_eq!(
        kernel_summary::render_not_read_csv(&s).lines().take(5).collect::<Vec<_>>(),
        [
            "platform,firmware,image,sha256,kind,at,function,nid,name,callee,callee_nid,callee_library,reason,about,limit",
            &format!("ps5,7.00,libSceOther.sprx,{},call,0x900,,,,open,{},libkernel,no-function,,", "2".repeat(64), atlas_shared::nid("open")),
            &format!("ps5,7.00,libSceOther.sprx,{},call,0x4100,0x4000,{A},sceTinyOpens,open,{},libkernel,too-many-states,,512", "2".repeat(64), atlas_shared::nid("open")),
            &format!("ps5,7.00,libSceOther.sprx,{},call,0x4200,0x41f0,,,open,{},libkernel,indirect-jump,0x41f8,", "2".repeat(64), atlas_shared::nid("open")),
            &format!("ps5,7.00,libSceOther.sprx,{},inline-syscall,0x6010,0x6000,,,inline syscall,,,unreached,,", "2".repeat(64)),
        ]
    );
    // The controls: a site dropped from the list, and one listed twice, are found.
    let mut dropped = s.clone();
    dropped.not_read_sites.remove(2);
    assert!(!not_read_faults(&dropped, &[&one, &other]).is_empty());
    let mut twice = s.clone();
    twice.not_read_sites.push(twice.not_read_sites[0].clone());
    assert!(!not_read_faults(&twice, &[&one, &other]).is_empty());
    // No site not read: no list, and the stage 2 document keeps its bytes.
    let none = of_images(&[stage_3("libSceTiny.sprx", vec![], vec![], vec![], vec![])]);
    assert!(none.not_read_sites.is_empty());
    assert!(!kernel_summary::render_json(&none).contains("not_read_sites"));
}

/// decision-22: over each platform's root of orbdata's HEAD, every site not read of every kernel
/// record is listed once, with its image, function, callee and reason, and the counts are the
/// list's. The control: a site taken from the list is found missing.
#[test]
fn heads_summary_lists_every_site_not_read() {
    let root = support::root();
    for dir in ["measured/ps4", "measured/ps5"] {
        let roots = atlas_generate::roots::of_root(&root.join(dir)).expect("roots");
        let newest = roots.last().expect("a root");
        let mut records: Vec<Value> = Vec::new();
        for l in atlas_generate::generate::measured_libraries(&newest.dir) {
            let doc = atlas_generate::generate::image_for(&newest.dir, &l).expect("read");
            if let Some(k) = doc.get("kernel") {
                records.push(k.clone());
            }
        }
        for image in atlas_format::image_kernel::images(&newest.dir) {
            let mut doc = atlas_format::image_kernel::read(&atlas_format::image_kernel::dir(
                &newest.dir,
                &image,
            ))
            .expect("read");
            records.push(doc["kernel"].take());
        }
        let s = kernel_summary::of_roots(&roots).expect("the summary");
        let refs: Vec<&Value> = records.iter().collect();
        assert_eq!(not_read_faults(&s, &refs), Vec::<String>::new(), "{dir}");
        assert!(
            !s.not_read_sites.is_empty(),
            "{dir}: no site not read at all"
        );
        let mut dropped = s.clone();
        dropped.not_read_sites.pop();
        assert!(!not_read_faults(&dropped, &refs).is_empty(), "{dir}");
    }
}
