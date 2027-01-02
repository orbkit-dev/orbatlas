// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Console runs into `measured/hardware/` (ps4-abi ABI-23, decision-9): that every claim a run record
//! makes is checked against its log, and that the validator refuses what the schema forbids, over
//! runs written for the tests (atlas-testkit's synthetic/hardware: three runs in the harness's shape,
//! every value invented, and the ps4libdoc tables of their functions). And, as rules over orbdata's
//! HEAD (decision-22), whatever it holds: its measured/hardware is what its hardware/ klogs give,
//! every file is valid, and every run is of the reference firmware with its stamp marked a reading.
//! That the names checker and the generator refuse a console and an image that disagree is
//! atlas-choices' and atlas-generate's (their overlays of measured/hardware).
//!
//! ⚠ Every refusal below is paired with the unperturbed input passing, in this file: a check shown
//! only failing could be failing on anything.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_format::layout::Entry;
use atlas_format::validate::hardware::{validate, validate_file};
use atlas_measure::hardware::{self, ingest};
use serde_json::{json, Value};

/// orbdata's committed hardware/, measured/ and external/ps4libdoc at its HEAD
/// (atlas_testkit::reference), which the rules below hold.
fn head() -> PathBuf {
    atlas_testkit::reference::root().to_path_buf()
}

/// The synthetic runs' ps4libdoc tables, which hold their functions' exports.
fn external() -> PathBuf {
    atlas_testkit::synthetic("hardware/ps4libdoc")
}

/// The synthetic runs, written for the tests: their klogs and records (decision-14's token where a
/// user id would stand).
fn runs() -> PathBuf {
    atlas_testkit::synthetic("hardware/runs")
}

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

/// The synthetic flat run of orbsdk's harness, unstamped: two-fill targets (the login-list control,
/// a structure, one with a hole, one corroborated), a page-boundary search with a floor in three
/// fills, and a void search.
const RUN: &str = "2026-01-10-synth-a";

/// One synthetic run copied to a scratch hardware/ directory, with `edit` applied to its klog and
/// its record, then ingested.
fn ingest_edited(
    edit_log: impl Fn(String) -> String,
    edit_record: impl Fn(Value) -> Value,
) -> Result<BTreeMap<String, String>, String> {
    ingest_run_edited(RUN, edit_log, edit_record)
}

/// As [`ingest_edited`], for the run named.
fn ingest_run_edited(
    run: &str,
    edit_log: impl Fn(String) -> String,
    edit_record: impl Fn(Value) -> Value,
) -> Result<BTreeMap<String, String>, String> {
    let scratch = Scratch::new("run");
    let dir = runs();
    let log = std::fs::read_to_string(dir.join(format!("{run}.klog"))).expect("written");
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{run}.json"))).expect("written"),
    )
    .expect("JSON");
    std::fs::write(scratch.0.join(format!("{run}.klog")), edit_log(log)).expect("write");
    std::fs::write(
        scratch.0.join(format!("{run}.json")),
        edit_record(record).to_string(),
    )
    .expect("write");
    ingest(&scratch.0, &external())
}

fn refused(result: Result<BTreeMap<String, String>, String>, want: &str) {
    match result {
        Ok(_) => panic!("accepted; wanted a refusal saying {want:?}"),
        Err(e) => assert!(e.contains(want), "refused, but for {e:?}, not {want:?}"),
    }
}

/// What the synthetic runs give, every one of them: `measured/hardware/<name>`'s text.
fn synthetic_text(name: &str) -> String {
    let files = ingest(&runs(), &external()).expect("the synthetic runs ingest");
    files
        .get(name)
        .unwrap_or_else(|| panic!("no {name} of {:?}", files.keys()))
        .clone()
}

/// [`synthetic_text`], read.
fn synthetic(name: &str) -> Value {
    serde_json::from_str(&synthetic_text(name)).expect("JSON")
}

/// Every console's file below `measured`, by its path there (`ps4/hardware/<lib>.json`).
fn console_files(measured: &Path) -> BTreeMap<String, String> {
    let of_a_console = |(_, entry): &(String, Entry)| *entry == Entry::Hardware;
    let text = |rel: &str| std::fs::read_to_string(measured.join(rel)).expect("read");
    atlas_format::layout::every(measured)
        .into_iter()
        .filter(of_a_console)
        .map(|(rel, _)| (rel.clone(), text(&rel)))
        .collect()
}

/// [`console_files`] of orbdata's HEAD, parsed.
fn head_files() -> BTreeMap<String, Value> {
    let files = console_files(&head().join("measured"));
    let parsed = |(rel, text): (String, String)| (rel, serde_json::from_str(&text).expect("JSON"));
    files.into_iter().map(parsed).collect()
}

// --- the rules over orbdata's HEAD ------------------------------------------------------------------

/// What the klogs under `runs` give, every platform's, that differs from the console's files of
/// `measured`: a file one has and the other not, or one they hold differently.
fn stale(runs: &Path, measured: &Path) -> Vec<String> {
    let external = head().join("external/ps4libdoc");
    let roots = hardware::ingest_roots(runs, &external, measured, atlas_format::firmware::ROWS);
    let files: BTreeMap<String, String> = roots
        .expect("ingests")
        .into_iter()
        .flat_map(|(root, files)| {
            let named = move |(n, t)| (format!("{}/hardware/{n}", root.dir()), t);
            files.into_iter().map(named)
        })
        .collect();
    let on_disk = console_files(measured);
    let mut out: Vec<String> = files
        .iter()
        .filter(|(n, t)| on_disk.get(*n) != Some(t))
        .map(|(n, _)| format!("{n}: not what the klogs give: run `atlas-cli ingest-klog`"))
        .collect();
    out.extend(
        on_disk
            .keys()
            .filter(|n| !files.contains_key(*n))
            .map(|n| format!("{n}: no run gives it")),
    );
    out
}

/// A rule over orbdata's HEAD: its measured/hardware is exactly what its hardware/ gives. The
/// control, a planted broken copy: the first run left out, what the rest give is not every
/// committed file.
#[test]
fn heads_measured_hardware_is_exactly_what_its_klogs_give() {
    let committed = head().join("measured");
    assert_eq!(
        stale(&head().join("hardware"), &committed),
        Vec::<String>::new()
    );
    let s = Scratch::new("one-run-less");
    let mut left_out = None;
    for entry in std::fs::read_dir(head().join("hardware"))
        .expect("hardware/")
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let first_record = left_out.is_none() && name.ends_with(".json") && entry.path().is_file();
        if first_record {
            left_out = Some(name.trim_end_matches(".json").to_string());
        }
        let skipped = left_out.as_deref().is_some_and(|r| name.starts_with(r));
        if entry.path().is_file() && !skipped {
            std::fs::copy(entry.path(), s.0.join(&name)).expect("copied");
        }
    }
    assert!(left_out.is_some(), "HEAD's hardware/ holds a flat run");
    assert_ne!(stale(&s.0, &committed), Vec::<String>::new());
}

/// A rule over orbdata's HEAD: every measured/hardware file is valid. The control: a planted broken
/// copy of one (a size its observations do not give) is refused.
#[test]
fn every_file_of_heads_measured_hardware_is_valid() {
    let files = head_files();
    assert!(!files.is_empty(), "HEAD's measured/hardware holds a file");
    for (name, doc) in &files {
        let faults = validate_file(doc, Path::new(name));
        assert!(faults.is_empty(), "{name}: {faults:?}");
    }
    let (name, mut doc) = files
        .into_iter()
        .find(|(_, d)| {
            d["structures"]
                .as_object()
                .is_some_and(|s| s.values().any(|r| r["size"]["bytes"].is_u64()))
        })
        .expect("a file with a sized structure");
    let sized = doc["structures"]
        .as_object_mut()
        .expect("structures")
        .values_mut()
        .find(|r| r["size"]["bytes"].is_u64())
        .expect("a size");
    sized["size"]["bytes"] = json!(sized["size"]["bytes"].as_u64().unwrap_or(0) + 4);
    let faults = validate_file(&doc, Path::new(&name));
    let codes: Vec<&str> = faults.into_iter().map(|f| f.code).collect();
    assert!(
        codes.contains(&"size-disagrees-with-observation"),
        "{name}: {codes:?}"
    );
}

/// ps4-abi ABI-23 AC4, over the synthetic runs: what the runs were for, landed. The extents
/// (padstate 48, appinfo 40 in two runs, flipstat 40 with its hole), the floor (72, three fills in
/// each of the two runs that search it) and the void pad search with its reason and no number.
#[test]
fn the_extents_the_floor_and_the_void_pad_result_land() {
    let pad = synthetic("libScePad.json");
    assert_eq!(pad["structures"][PAD_STATE]["size"]["bytes"], 48);
    let kernel = synthetic("libkernel.json");
    let appinfo = &kernel["structures"][APPINFO];
    assert_eq!(appinfo["size"]["bytes"], 40);
    assert_eq!(appinfo["size"]["runs"], json!([RUN, STAMPED]));
    let flip = synthetic("libSceVideoOut.json");
    let flip = &flip["structures"]["libSceVideoOut:SbU3dwp80lQ:arg1"];
    assert_eq!(flip["size"]["bytes"], 40);
    assert_eq!(flip["holes"][0]["offset"], 24);
    assert_eq!(flip["holes"][0]["bytes"], 8);
    let users = synthetic("libSceUserService.json");
    assert_eq!(
        users["structures"]["libSceUserService:fPhymKNvK-A:arg0"]["size"]["bytes"],
        16
    );
    let ime = synthetic("libSceImeDialog.json");
    let floor = &ime["read_floors"][IME_INIT]["floor"];
    assert_eq!(floor["bytes"], 72);
    assert_eq!(
        floor["fills_agreeing"], 6,
        "three fills in each of two runs"
    );
    // The pad search is void, with its reason, and carries no number.
    let void = &pad["void"][LIGHTBAR];
    assert!(
        void["runs"][0]["reason"]
            .as_str()
            .is_some_and(|r| r.contains("EDEADLK")),
        "{void}"
    );
    assert!(pad["read_floors"].get(LIGHTBAR).is_none(), "also a floor");
}

// --- the log is checked, not believed ------------------------------------------------------------

#[test]
fn the_unedited_run_ingests() {
    ingest_edited(|l| l, |r| r).expect("the control for every refusal below");
}

#[test]
fn a_dump_that_contradicts_its_extent_is_refused() {
    // appinfo's second row: bytes 40.. must read 0xAA, because nothing wrote them.
    refused(
        ingest_edited(
            |l| {
                l.replacen(
                    "sce.appinfo   0020: 00 00 00 00 03 00 00 00  aa",
                    "sce.appinfo   0020: 00 00 00 00 03 00 00 00  ab",
                    1,
                )
            },
            |r| r,
        ),
        "outside the stated extent",
    );
}

#[test]
fn a_floor_its_probes_do_not_show_is_refused() {
    refused(
        ingest_edited(
            |l| {
                l.replacen(
                    "fill 0x00: READ EXTENT FLOOR 72 bytes (faults at 71, returns at 72)",
                    "fill 0x00: READ EXTENT FLOOR 64 bytes (faults at 63, returns at 64)",
                    1,
                )
            },
            |r| r,
        ),
        "not what its probes show",
    );
}

/// ps4-abi ABI-93: a flat run is orbsdk's harness, and its floor keeps orbsdk's method, byte for byte (the
/// synthetic files above hold every byte of it). The control: the same run with a ps4-abi probe line
/// planted in its search is refused, so the method cannot follow a line a flat run does not print.
#[test]
fn a_flat_runs_floor_keeps_orbsdks_method_and_names_no_probe() {
    let ime = synthetic("libSceImeDialog.json");
    let floor = &ime["read_floors"][IME_INIT]["floor"];
    let method = floor["method"].as_str().expect("one method");
    assert!(
        method.contains("every call inside a SIGSEGV handler"),
        "{method}"
    );
    assert!(!method.contains("ps4abi_guard_probe"), "{method}");
    let files = ingest_edited(|l| l, |r| r).expect("the unedited run ingests");
    assert!(
        !files.values().any(|t| t.contains("\"probe\"")),
        "a flat run's fill names no probe"
    );
    refused(
        ingest_edited(
            |l| {
                let out = l.replacen(
                    "08:00:01.003 <118>sce.imeinit   fill 0x00 N=4096:",
                    "08:00:01.003 <118>sce.imeinit   fill 0x00: probe ps4abi_guard_probe\n\
                     08:00:01.003 <118>sce.imeinit   fill 0x00 N=4096:",
                    1,
                );
                assert_ne!(l, out, "the plant must change the log");
                out
            },
            |r| r,
        ),
        "a flat run is orbsdk's harness, which names none",
    );
}

#[test]
fn a_probe_sequence_that_is_not_monotonic_is_refused() {
    refused(
        ingest_edited(
            |l| {
                l.replacen(
                    "sce.imeinit   fill 0x00 N=512: returned",
                    "sce.imeinit   fill 0x00 N=512: FAULTED",
                    1,
                )
            },
            |r| r,
        ),
        "not monotonic",
    );
}

#[test]
fn a_failed_control_yields_nothing() {
    let files = ingest_edited(
        |l| l,
        |mut r| {
            r["control"]["bytes"] = json!(20);
            r
        },
    )
    .expect("a failed control is a result, not an error");
    let kernel: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
    assert_eq!(kernel["runs"][RUN]["control"]["passed"], false);
    assert_eq!(kernel["structures"], json!({}));
}

#[test]
fn a_corroboration_the_dump_does_not_hold_is_refused() {
    refused(
        ingest_edited(
            |l| l,
            |mut r| {
                r["corroboration"][1]["bytes"] = json!("2a 00 11 61");
                r
            },
        ),
        "does not hold",
    );
}

#[test]
fn a_function_the_named_library_does_not_export_is_refused() {
    refused(
        ingest_edited(
            |l| l,
            |mut r| {
                r["targets"]["appinfo"]["library"] = json!("libScePad");
                r["targets"]["appinfo"]["module"] = json!("/system/common/lib/libScePad.sprx");
                r
            },
        ),
        "is not an export of libScePad",
    );
}

#[test]
fn a_line_that_is_not_the_harnesss_is_refused() {
    refused(
        ingest_edited(|l| l + "10:28:45.999 <118>[mbus] onNewClient\n", |r| r),
        "not a <118>sce. line",
    );
}

#[test]
fn a_tag_nobody_declared_is_refused() {
    refused(
        ingest_edited(
            |l| l,
            |mut r| {
                r["context"] = json!(["usinit"]);
                r
            },
        ),
        "neither a target nor declared context",
    );
}

#[test]
fn extract_is_the_marked_lines_of_the_range() {
    let raw = "a\n1 <118>sce.x y\nb <118>other\n2 <118>sce.z w\n3 <118>sce.q r\n";
    assert_eq!(
        "1 <118>sce.x y\n2 <118>sce.z w\n",
        hardware::extract(raw, 2, 4)
    );
    assert_eq!("", hardware::extract(raw, 1, 1));
}

#[test]
fn the_raw_check_refuses_a_klog_that_is_not_its_range() {
    let scratch = Scratch::new("raw");
    let (hw, raw) = (scratch.0.join("hardware"), scratch.0.join("raw"));
    std::fs::create_dir_all(&hw).expect("mkdir");
    std::fs::create_dir_all(&raw).expect("mkdir");
    let capture = "x\n00:00:00.000 <118>sce.users rc 0/0\nnoise\n00:00:00.001 <118>sce.pad ok\n";
    std::fs::write(raw.join("cap.log"), capture).expect("write");
    let sha = atlas_shared::sha256(capture.as_bytes());
    let record = json!({"log": "r.klog", "raw_capture": {"file": "cap.log", "sha256": sha, "lines": [2, 4]}, "corroboration": []});
    std::fs::write(hw.join("r.json"), record.to_string()).expect("write");
    std::fs::write(hw.join("r.klog"), hardware::extract(capture, 2, 4)).expect("write");
    assert_eq!(Ok(1), hardware::verify_raw(&hw, &raw), "the control");
    std::fs::write(hw.join("r.klog"), hardware::extract(capture, 2, 2)).expect("write");
    assert!(hardware::verify_raw(&hw, &raw).is_err_and(|e| e.contains("is not lines 2-4")));
}

// --- the validator ---------------------------------------------------------------------------------

fn codes(doc: &Value) -> Vec<&'static str> {
    validate(doc).into_iter().map(|f| f.code).collect()
}

fn planted(file: &str, plant: impl Fn(&mut Value), code: &str) {
    let mut doc = synthetic(file);
    assert!(
        codes(&doc).is_empty(),
        "the control: {file} is valid unplanted"
    );
    plant(&mut doc);
    let got = codes(&doc);
    assert!(got.contains(&code), "wanted {code}, got {got:?}");
}

const PAD_STATE: &str = "libScePad:YndgXqQVV7c:arg1";
const LIGHTBAR: &str = "libScePad:RR4novUEENY:arg1";

#[test]
fn a_void_result_carrying_a_number_is_refused() {
    planted(
        "libScePad.json",
        |d| d["void"][LIGHTBAR]["bytes"] = json!(2),
        "void-carries-a-number",
    );
    planted(
        "libScePad.json",
        |d| d["void"][LIGHTBAR]["runs"][0]["floor"] = json!(2),
        "void-carries-a-number",
    );
}

#[test]
fn a_void_result_without_its_reason_is_refused() {
    planted(
        "libScePad.json",
        |d| d["void"][LIGHTBAR]["runs"][0]["reason"] = json!(""),
        "void-without-reason",
    );
}

#[test]
fn a_size_its_observations_do_not_give_is_refused() {
    planted(
        "libScePad.json",
        |d| d["structures"][PAD_STATE]["size"]["bytes"] = json!(128),
        "size-disagrees-with-observation",
    );
}

#[test]
fn an_observation_from_a_failed_control_is_refused() {
    planted(
        "libScePad.json",
        |d| d["runs"][RUN]["control"]["passed"] = json!(false),
        "from-a-failed-control",
    );
}

#[test]
fn a_hole_called_padding_is_refused() {
    planted(
        "libSceVideoOut.json",
        |d| {
            d["structures"]["libSceVideoOut:SbU3dwp80lQ:arg1"]["holes"][0]["note"] =
                json!("padding")
        },
        "padding-named",
    );
}

#[test]
fn missing_corroboration_must_be_said() {
    planted(
        "libScePad.json",
        |d| {
            d["structures"][PAD_STATE]["not_established"]
                .as_object_mut()
                .expect("an object")
                .remove("corroboration");
        },
        "corroboration-unaccounted",
    );
}

#[test]
fn a_floor_is_the_largest_any_fill_found() {
    planted(
        "libSceImeDialog.json",
        |d| d["read_floors"][IME_INIT]["floor"]["bytes"] = json!(128),
        "floor-disagrees-with-observation",
    );
}

#[test]
fn a_key_that_is_not_its_function_is_refused() {
    planted(
        "libScePad.json",
        |d| d["structures"][PAD_STATE]["from"]["arg"] = json!(0),
        "bad-key",
    );
}

#[test]
fn a_run_without_provenance_is_refused() {
    planted(
        "libScePad.json",
        |d| d["runs"][RUN]["harness"] = Value::Null,
        "missing-provenance",
    );
}

#[test]
fn a_hardware_file_is_found_by_path() {
    // `validate` dispatches on the schema, so the ordinary validator reads these files too.
    let scratch = Scratch::new("by-path");
    let path = scratch.0.join("measured/ps4/hardware/libScePad.json");
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&path, synthetic_text("libScePad.json")).expect("write");
    assert!(atlas_format::validate::check_file(Path::new(&path), None).is_empty());
}

// --- ps4-abi ABI-27: a run that stamps its own provenance ------------------------------------------------

/// The synthetic run that stamps its provenance: commit, package, title and firmware.
const STAMPED: &str = "2026-01-11-synth-b";
/// The synthetic runs' keys: sceKernelGetAppInfo's buffer and sceImeDialogInit's parameter block.
const APPINFO: &str = "libkernel:G-MYv5erXaU:arg1";
const IME_INIT: &str = "libSceImeDialog:NUeBrN7hzf0:arg0";

#[test]
fn a_stamp_that_agrees_with_its_record_is_kept() {
    let files = ingest_run_edited(STAMPED, |l| l, |r| r).expect("the control ingests");
    let kernel: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
    let stamp = &kernel["runs"][STAMPED]["stamp"];
    assert_eq!(stamp["commit"], "0a1b2c3");
    assert_eq!(stamp["sw_version"], "0x11008001");
    // The console's file adds the deploy minute and date to the stem: a prefix match accepts it.
    ingest_run_edited(
        STAMPED,
        |l| l,
        |mut r| {
            r["package"] = json!("synth-SYNT00001-b-0811-20260111.pkg");
            r
        },
    )
    .expect("a package name that begins with the stamped stem");
}

#[test]
fn a_stamp_that_disagrees_with_its_record_is_refused() {
    let edit = |key: &'static str, value: Value| {
        move |mut r: Value| {
            match key {
                "commit" => r["harness"]["commit"] = value.clone(),
                k => r[k] = value.clone(),
            }
            r
        }
    };
    refused(
        ingest_run_edited(STAMPED, |l| l, edit("commit", json!("0a1b2c4"))),
        "the stamp says commit 0a1b2c3",
    );
    refused(
        ingest_run_edited(STAMPED, |l| l, edit("package", json!("synth-SYNT00001-x"))),
        "does not begin with it",
    );
    refused(
        ingest_run_edited(STAMPED, |l| l, edit("title", json!("SYNT00002"))),
        "the stamp says title",
    );
    refused(
        ingest_run_edited(STAMPED, |l| l, edit("firmware", json!("12.00"))),
        "the record says firmware 12.00, which is not the reference firmware",
    );
}

// --- ps4-abi ABI-90: every run is held to the reference firmware --------------------------------------------

use atlas_format::firmware;

/// The mapping, stated: the reference row maps to 11.00, and nothing else maps to anything.
#[test]
fn the_reference_stamp_and_only_it_maps_to_11_00() {
    assert_eq!("11.00", atlas_format::conventions::REFERENCE);
    assert_eq!(("11.008.001", 0x1100_8001), firmware::REFERENCE_STAMP);
    assert_eq!(
        Ok("11.00"),
        firmware::of_stamp("ps4", "11.008.001", "11008001")
    );
    // The controls: another version, and each field of the reference row alone.
    for (string, hex) in [
        ("11.508.001", "11508001"),
        ("11.001.000", "11001000"),
        ("11.008.001", "11008002"),
        ("11.008.002", "11008001"),
        ("11.008.001", "not hex"),
    ] {
        assert!(
            firmware::of_stamp("ps4", string, hex).is_err(),
            "{string} (0x{hex}) mapped to the reference"
        );
    }
    assert_eq!(Ok("11.00"), firmware::of_record("ps4", Some("11.00")));
    assert_eq!(Ok("11.00"), firmware::of_record("ps4", Some("11.008.001")));
    for named in [Some("11.50"), Some("11.0"), Some("11.508.001"), None] {
        assert!(firmware::of_record("ps4", named).is_err(), "{named:?}");
    }
}

/// `edit` applied to the stamped run's firmware line.
fn stamped_firmware(line: &'static str) -> impl Fn(String) -> String {
    move |l: String| l.replace("firmware 11.008.001 (0x11008001), rc 0", line)
}

/// AC1: a stamp of another firmware is refused, although the record's "11.00" begins it. The control
/// is the unedited run, kept by `a_stamp_that_agrees_with_its_record_is_kept`, and the edit below
/// reaching the line at all.
#[test]
fn a_stamp_of_another_firmware_is_refused() {
    let log = std::fs::read_to_string(runs().join(format!("{STAMPED}.klog"))).expect("log");
    assert_ne!(
        log,
        stamped_firmware("x")(log.clone()),
        "the edit reaches the stamp"
    );
    for line in [
        "firmware 11.508.001 (0x11508001), rc 0",
        // The old prefix check took this one: "11.001.000" begins with the record's "11.00".
        "firmware 11.001.000 (0x11001000), rc 0",
        // The string alone is not the reference row.
        "firmware 11.008.001 (0x11508001), rc 0",
    ] {
        refused(
            ingest_run_edited(STAMPED, stamped_firmware(line), |r| r),
            "which is not the reference firmware 11.00",
        );
    }
    refused(
        ingest_run_edited(
            STAMPED,
            stamped_firmware("firmware UNKNOWN: rc 0x80020016"),
            |r| r,
        ),
        "the stamp could not read the firmware",
    );
}

/// AC1 for a run with no stamp: its record alone holds it to the reference.
#[test]
fn an_unstamped_run_is_held_to_the_reference_by_its_record() {
    ingest_edited(|l| l, |r| r).expect("the control: the unstamped run, 11.00, ingests");
    refused(
        ingest_edited(
            |l| l,
            |mut r| {
                r["firmware"] = json!("9.00");
                r
            },
        ),
        "the record says firmware 9.00",
    );
    refused(
        ingest_edited(
            |l| l,
            |mut r| {
                r["firmware"] = Value::Null;
                r
            },
        ),
        "the record names no firmware",
    );
}

/// What is wrong with a console's file's runs: one not of its platform's base firmware, or a stamp
/// whose SwVersion fields do not say they are a reading. And how many stamps were seen.
fn off_reference(name: &str, doc: &Value) -> (Vec<String>, usize) {
    let mut wrong = Vec::new();
    let mut stamps = 0;
    for (id, run) in doc["runs"].as_object().into_iter().flatten() {
        let platform = atlas_format::hardware::run_platform(run);
        let base = atlas_format::firmware::base(platform);
        if run["reference_firmware"].as_str() != base {
            wrong.push(format!("{name} {id}: not of the reference firmware"));
        }
        if run["stamp"].get("sw_version").is_some() {
            stamps += 1;
            let reading = run["stamp"]["read_as"]["is"]
                .as_str()
                .is_some_and(|s| s.starts_with("a reading, not a measurement"));
            if !reading {
                wrong.push(format!("{name} {id}: a stamp not marked a reading"));
            }
        }
    }
    (wrong, stamps)
}

/// A rule over orbdata's HEAD: every run carries the reference firmware, and every stamp's
/// SwVersion fields are marked a reading. The controls: the synthetic stamped run's file passes
/// with a stamp seen, and a planted broken copy of it (its run off the reference, its stamp's
/// reading unmarked) is refused, each.
#[test]
fn every_run_at_head_is_of_the_reference_and_every_stamp_a_reading() {
    for (name, doc) in head_files() {
        assert_eq!(off_reference(&name, &doc).0, Vec::<String>::new());
    }
    let kernel = synthetic("libkernel.json");
    assert_eq!(off_reference("libkernel.json", &kernel), (vec![], 1));
    let mut off = kernel.clone();
    off["runs"][STAMPED]["reference_firmware"] = json!("9.00");
    assert_eq!(off_reference("libkernel.json", &off).0.len(), 1);
    let mut unmarked = kernel;
    unmarked["runs"][STAMPED]["stamp"]
        .as_object_mut()
        .expect("a stamp")
        .remove("read_as");
    assert_eq!(off_reference("libkernel.json", &unmarked).0.len(), 1);
}

#[test]
fn a_run_off_the_reference_is_refused_by_the_validator() {
    planted(
        "libkernel.json",
        |d| d["runs"][STAMPED]["reference_firmware"] = json!("9.00"),
        "off-reference-firmware",
    );
    planted(
        "libkernel.json",
        |d| {
            d["runs"][STAMPED]
                .as_object_mut()
                .expect("run")
                .remove("reference_firmware");
        },
        "off-reference-firmware",
    );
}

/// AC3: a stamp's SwVersion fields that do not say they are a reading are refused.
#[test]
fn an_unmarked_sw_version_reading_is_refused() {
    planted(
        "libkernel.json",
        |d| {
            d["runs"][STAMPED]["stamp"]
                .as_object_mut()
                .expect("stamp")
                .remove("read_as");
        },
        "reading-unmarked",
    );
}

#[test]
fn the_harness_s_own_void_keeps_no_number() {
    let pad = synthetic("libScePad.json");
    let lightbar = &pad["void"][LIGHTBAR];
    let runs: Vec<&str> = lightbar["runs"]
        .as_array()
        .expect("runs")
        .iter()
        .filter_map(|r| r["run"].as_str())
        .collect();
    assert_eq!(runs, [RUN, STAMPED]);
    // Every newer fill's floor line carries the control's answer after the search.
    let ime = synthetic("libSceImeDialog.json");
    let stamped: Vec<&Value> = ime["read_floors"][IME_INIT]["observations"]
        .as_array()
        .expect("observations")
        .iter()
        .filter(|o| o["run"] == STAMPED)
        .flat_map(|o| o["fills"].as_array().expect("fills"))
        .collect();
    assert_eq!(3, stamped.len());
    assert!(stamped
        .iter()
        .all(|f| f["post_control_rc"].is_string() && f["floor"] == 72));
}

#[test]
fn the_newer_line_forms_parse() {
    let lines = hardware::parse(
        "09:41:00.105 <118>stamp    commit 0c0ffee   package p   title T\n\
         09:41:02.310 <118>sce.imeinit   fill 0x01: READ EXTENT FLOOR 96 bytes (faults at 95, returns at 96), and the post-control still answers 0x80ab00f1   <- prose\n\
         09:41:02.306 <118>sce.lightbar  fill 0x00: ⚠ VOID — the post-control at N=4096 answered rc 0x80cd0042\n\
         09:41:02.306 <118>sce.vibrate   fill 0xff: no fault with 1 readable byte and the SAME rc 0x80cd0042 as the control\n",
    )
    .expect("parses");
    assert_eq!(lines[0].tag, "stamp");
    assert!(matches!(
        lines[1].entry,
        hardware::Entry::Floor {
            bytes: 96,
            post_rc: Some(0x80ab_00f1),
            ..
        }
    ));
    assert!(matches!(
        lines[2].entry,
        hardware::Entry::VoidFill { fill: 0, .. }
    ));
    assert!(matches!(
        lines[3].entry,
        hardware::Entry::NoFault { fill: 0xff }
    ));
    // A post-control clause this tool does not know is refused, not dropped.
    assert!(hardware::parse(
        "09:41:02.310 <118>sce.imeinit   fill 0x01: READ EXTENT FLOOR 96 bytes (faults at 95, returns at 96), and something else\n"
    )
    .is_err());
}

// --- ps4-abi ABI-27 AC3: bytes the harness sets itself -----------------------------------------------------

/// The synthetic run whose target's first bytes are an input the harness sets.
const SWVER: &str = "2026-01-12-synth-c";
const SWVER_KEY: &str = "libkernel:Mv1zUObHvXI:arg0";

#[test]
fn an_input_the_harness_sets_is_of_the_size_and_said() {
    let kernel = |log: fn(String) -> String, input: Value| {
        let edit = |mut r: Value| {
            for (key, value) in input.as_object().expect("an object") {
                r["targets"]["swver"]["input"][key] = value.clone();
            }
            r
        };
        let files = ingest_run_edited(SWVER, log, edit).expect("ingests");
        let kernel: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
        assert_eq!(codes(&kernel), Vec::<&str>::new());
        kernel["structures"][SWVER_KEY].clone()
    };
    let rec = kernel(|l| l, json!({}));
    assert_eq!(rec["size"]["bytes"], 40);
    assert_eq!(rec["size"]["input"], json!({"bytes": 8}));
    assert_eq!(rec["written"], json!([[8, 40]]));
    assert_eq!(rec["inputs"][0]["bytes"], 8);
    let kept = kernel(|l| l, json!({"value": "28 00 00 00 00 00 00 00"}));
    assert_eq!(kept["size"]["input"], json!({"bytes": 8, "after": "kept"}));

    // One byte between the input and the first one written is of neither, so there is no size.
    let gap = kernel(
        |l| l.replace("28 00 00 00 00 00 00 00", "28 00 00 00 00 00 00 aa"),
        json!({"bytes": 7}),
    );
    assert!(gap.get("size").is_none(), "{gap}");
    assert!(gap["not_established"]["size"]
        .as_str()
        .is_some_and(|s| s.contains("a byte of neither is not measured")));
    // A value of another length than the input is refused.
    let short = |mut r: Value| {
        r["targets"]["swver"]["input"]["value"] = json!("28 00");
        r
    };
    refused(
        ingest_run_edited(SWVER, |l| l, short),
        "as many as the input has",
    );
    // Without the declaration, the size field's bytes are an unexplained write outside the extent.
    refused(
        ingest_run_edited(
            SWVER,
            |l| l,
            |mut r| {
                r["targets"]["swver"]
                    .as_object_mut()
                    .expect("target")
                    .remove("input");
                r
            },
        ),
        "outside the stated extent",
    );
}

#[test]
fn an_input_inside_what_was_written_is_refused() {
    planted(
        "libkernel.json",
        |d| d["structures"][SWVER_KEY]["inputs"][0]["bytes"] = json!(12),
        "input-written",
    );
}

/// The input a size counts is the observations': the control is the file as ingested.
#[test]
fn a_size_whose_input_its_observations_do_not_show_is_refused() {
    for plant in [json!({"bytes": 4}), json!({"bytes": 8, "after": "cleared"})] {
        planted(
            "libkernel.json",
            |d| d["structures"][SWVER_KEY]["size"]["input"] = plant.clone(),
            "input-disagrees-with-observation",
        );
    }
}

/// ps4-abi ABI-128: an SDK value has one shape, defined once (atlas-measure's `validate::is_sdk`), so a run's
/// stamp and the validator accept the same values: each value below is accepted by both or refused
/// by both, and both kinds occur. The control: a second definition planted beside the sources is
/// counted.
#[test]
fn the_sdk_shape_has_one_definition_that_the_runs_and_the_validator_share() {
    let values = [
        "0x11008001",
        "0x05000000",
        "0x1100800",
        "0x0000000111008001",
        "0x1100800A",
        "0x1100800g",
    ];
    let mut accepted = 0;
    for v in values {
        let line = format!("09:41:00.105 <118>stamp    sdk {v}, rc 0");
        let lines = hardware::parse(&line).expect("the line parses");
        let run = hardware::stamped_sdk(&lines);
        let schema = atlas_format::validate::is_sdk(v);
        assert_eq!(schema, run.is_ok(), "{v}: {run:?}");
        accepted += usize::from(schema);
    }
    assert_eq!(2, accepted);

    // Every crate's sources, so a copy in another crate is counted too.
    let mut sources = String::new();
    let crates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let dirs: Vec<PathBuf> = std::fs::read_dir(&crates)
        .expect("crates/")
        .flatten()
        .map(|e| e.path().join("src"))
        .filter(|d| d.is_dir())
        .collect();
    assert!(dirs.len() > 5, "{dirs:?}");
    for entry in dirs
        .iter()
        .flat_map(|d| std::fs::read_dir(d).expect("src").flatten())
    {
        if entry.path().extension().is_some_and(|e| e == "rs") {
            sources += &std::fs::read_to_string(entry.path()).expect("a source");
        }
    }
    let definitions = |text: &str| text.matches("fn is_sdk(").count();
    assert_eq!(1, definitions(&sources));
    let planted = format!("{sources}\npub fn is_sdk(s: &str) -> bool {{ s.len() == 10 }}\n");
    assert_eq!(2, definitions(&planted));
}
