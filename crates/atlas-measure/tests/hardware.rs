// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Console runs into `measured/hardware/` (ps4-abi ABI-23, decision-9): that ps4-abi's committed files
//! (atlas_testkit::reference) are what its committed klogs give, that every claim a run record makes is checked
//! against its log, and that the validator refuses what the schema forbids. That the names checker
//! and the generator refuse a console and an image that disagree is atlas-choices' and
//! atlas-generate's (their overlays of measured/hardware).
//!
//! ⚠ Every refusal below is paired with the unperturbed input passing, in this file: a check shown
//! only failing could be failing on anything.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_format::validate::hardware::validate;
use atlas_measure::hardware::{self, ingest};
use serde_json::{json, Value};

/// ps4-abi's committed hardware/, measured/ and external/ps4libdoc (atlas_testkit::reference), which the runs below
/// are read from.
fn root() -> PathBuf {
    atlas_testkit::reference::root().to_path_buf()
}

fn external() -> PathBuf {
    root().join("external/ps4libdoc")
}

/// The reference's hardware/, the user id masked (decision-14).
fn runs() -> PathBuf {
    root().join("hardware")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-hardware-{name}-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const RUN: &str = "2026-09-24-abi89b";

/// One committed run copied to a scratch hardware/ directory, with `edit` applied to its klog and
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
    let log = std::fs::read_to_string(dir.join(format!("{run}.klog"))).expect("committed");
    let record: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{run}.json"))).expect("committed"),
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

/// The reference's measured/hardware/<name>.
fn committed_text(name: &str) -> String {
    let path = root().join("measured/hardware").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// [`committed_text`], read.
fn committed(name: &str) -> Value {
    let text = committed_text(name);
    serde_json::from_str(&text).expect("JSON")
}

// --- the committed files -------------------------------------------------------------------------

#[test]
fn the_committed_files_are_exactly_what_the_klogs_give() {
    let files = ingest(&runs(), &external()).expect("ingests");
    let dir = root().join("measured/hardware");
    let on_disk: Vec<String> = std::fs::read_dir(&dir)
        .expect("measured/hardware exists")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".json"))
        .collect();
    assert_eq!(files.len(), on_disk.len(), "{on_disk:?}");
    for (name, text) in &files {
        assert_eq!(
            committed_text(name),
            *text,
            "{name} is stale: run `atlas-cli ingest-klog`"
        );
    }
    // The control: one run left out, what the rest give is not every committed file.
    let s = Scratch::new("one-run-less");
    for entry in std::fs::read_dir(runs()).expect("hardware/").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_file() && !name.starts_with(RUN) {
            std::fs::copy(entry.path(), s.0.join(&name)).expect("copied");
        }
    }
    let fewer = ingest(&s.0, &external()).expect("ingests");
    assert!(
        fewer
            .iter()
            .any(|(name, text)| committed_text(name) != *text),
        "the control: without {RUN}, the files are not the committed ones"
    );
}

#[test]
fn every_committed_file_is_valid() {
    for name in [
        "libkernel",
        "libScePad",
        "libSceImeDialog",
        "libSceKeyboard",
        "libSceUserService",
        "libSceVideoOut",
    ] {
        let faults = validate(&committed(&format!("{name}.json")));
        assert!(faults.is_empty(), "{name}: {faults:?}");
    }
}

/// ps4-abi ABI-23 AC4: what the runs were for, landed.
#[test]
fn the_abi8_extents_the_abi9_floor_and_the_void_pad_results_land() {
    let kernel = committed("libkernel.json");
    for key in ["libkernel:G-MYv5erXaU:arg1", "libkernel:rVjRvHJ0X6c:arg2"] {
        assert_eq!(kernel["structures"][key]["size"]["bytes"], 72, "{key}");
    }
    let flip = committed("libSceVideoOut.json");
    let flip = &flip["structures"]["libSceVideoOut:SbU3dwp80lQ:arg1"];
    assert_eq!(flip["size"]["bytes"], 60);
    assert_eq!(flip["holes"][0]["offset"], 40);
    assert_eq!(flip["holes"][0]["bytes"], 8);
    let kbd = committed("libSceKeyboard.json");
    assert_eq!(
        kbd["structures"]["libSceKeyboard:6HpE68bzX6M:arg1"]["size"]["bytes"],
        96
    );
    let users = committed("libSceUserService.json");
    assert_eq!(
        users["structures"]["libSceUserService:fPhymKNvK-A:arg0"]["size"]["bytes"],
        16
    );
    let pad = committed("libScePad.json");
    assert_eq!(
        pad["structures"]["libScePad:YndgXqQVV7c:arg1"]["size"]["bytes"],
        120
    );
    let ime = committed("libSceImeDialog.json");
    let floor = &ime["read_floors"]["libSceImeDialog:NUeBrN7hzf0:arg0"]["floor"];
    assert_eq!(floor["bytes"], 96);
    assert_eq!(
        floor["fills_agreeing"], 12,
        "three fills in each of four runs"
    );
    // The pad searches are void, with their reason, and carry no number.
    for key in ["libScePad:RR4novUEENY:arg1", "libScePad:yFVnOdGxvZY:arg1"] {
        let void = &pad["void"][key];
        assert!(
            void["runs"][0]["reason"]
                .as_str()
                .is_some_and(|r| r.contains("EDEADLK")),
            "{key}"
        );
        assert!(
            pad["read_floors"].get(key).is_none(),
            "{key} also has a floor"
        );
    }
    // The run whose control failed is listed and yielded nothing.
    assert_eq!(
        users["runs"]["2026-09-23-orb88a"]["control"]["passed"],
        false
    );
    let from_it = users
        .to_string()
        .matches("\"run\":\"2026-09-23-orb88a\"")
        .count();
    assert_eq!(from_it, 0, "an observation came from a failed control");
}

// --- the log is checked, not believed ------------------------------------------------------------

#[test]
fn the_unedited_run_ingests() {
    ingest_edited(|l| l, |r| r).expect("the control for every refusal below");
}

#[test]
fn a_dump_that_contradicts_its_extent_is_refused() {
    // appinfo's third row: bytes 72.. must read 0xAA, because nothing wrote them.
    refused(
        ingest_edited(
            |l| {
                l.replacen(
                    "sce.appinfo   0040: 00 00 00 00 00 00 00 00  aa",
                    "sce.appinfo   0040: 00 00 00 00 00 00 00 00  ab",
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
                    "fill 0x00: READ EXTENT FLOOR 96 bytes (faults at 95, returns at 96)",
                    "fill 0x00: READ EXTENT FLOOR 80 bytes (faults at 79, returns at 80)",
                    1,
                )
            },
            |r| r,
        ),
        "not what its probes show",
    );
}

/// ps4-abi ABI-93: a flat run is orbsdk's harness, and its floor keeps orbsdk's method, byte for byte (the
/// committed files above hold every byte of it). The control: the same run with a ps4-abi probe line
/// planted in its search is refused, so the method cannot follow a line a flat run does not print.
#[test]
fn a_flat_runs_floor_keeps_orbsdks_method_and_names_no_probe() {
    let ime = committed("libSceImeDialog.json");
    let floor = &ime["read_floors"]["libSceImeDialog:NUeBrN7hzf0:arg0"]["floor"];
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
                    "10:28:45.466 <118>sce.imeinit   fill 0x00 N=4096:",
                    "10:28:45.466 <118>sce.imeinit   fill 0x00: probe ps4abi_guard_probe\n\
                     10:28:45.466 <118>sce.imeinit   fill 0x00 N=4096:",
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
                r["corroboration"][1]["bytes"] = json!("0c 14 01 61");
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
    let mut doc = committed(file);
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
        |d| d["runs"]["2026-09-24-abi89b"]["control"]["passed"] = json!(false),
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
        |d| d["read_floors"]["libSceImeDialog:NUeBrN7hzf0:arg0"]["floor"]["bytes"] = json!(128),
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
        |d| d["runs"]["2026-09-24-abi89b"]["harness"] = Value::Null,
        "missing-provenance",
    );
}

#[test]
fn a_committed_hardware_file_is_found_by_path() {
    // `validate` dispatches on the schema, so the ordinary validator reads these files too.
    let scratch = Scratch::new("by-path");
    let path = scratch.0.join("measured/hardware/libScePad.json");
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&path, committed_text("libScePad.json")).expect("write");
    assert!(atlas_format::validate::check_file(Path::new(&path), None).is_empty());
}

// --- ps4-abi ABI-27: a run that stamps its own provenance ------------------------------------------------

const STAMPED: &str = "2026-09-24-orb91";

#[test]
fn a_stamp_that_agrees_with_its_record_is_kept() {
    let files = ingest_run_edited(STAMPED, |l| l, |r| r).expect("the control ingests");
    let kernel: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
    let stamp = &kernel["runs"][STAMPED]["stamp"];
    assert_eq!(stamp["commit"], "5e9cebc");
    assert_eq!(stamp["sw_version"], "0x11008001");
    // The console's file adds the deploy minute and date to the stem: a prefix match accepts it.
    ingest_run_edited(
        STAMPED,
        |l| l,
        |mut r| {
            r["package"] = json!("g1smoke-ORBS00007-orb91-1617-20260924.pkg");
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
        ingest_run_edited(STAMPED, |l| l, edit("commit", json!("85220cd"))),
        "the stamp says commit 5e9cebc",
    );
    refused(
        ingest_run_edited(
            STAMPED,
            |l| l,
            edit("package", json!("g1smoke-ORBS00007-orb90")),
        ),
        "does not begin with it",
    );
    refused(
        ingest_run_edited(STAMPED, |l| l, edit("title", json!("ORBS00008"))),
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
    assert_eq!(Ok("11.00"), firmware::of_stamp("11.008.001", "11008001"));
    // The controls: another version, and each field of the reference row alone.
    for (string, hex) in [
        ("11.508.001", "11508001"),
        ("11.001.000", "11001000"),
        ("11.008.001", "11008002"),
        ("11.008.002", "11008001"),
        ("11.008.001", "not hex"),
    ] {
        assert!(
            firmware::of_stamp(string, hex).is_err(),
            "{string} (0x{hex}) mapped to the reference"
        );
    }
    assert_eq!(Ok("11.00"), firmware::of_record(Some("11.00")));
    assert_eq!(Ok("11.00"), firmware::of_record(Some("11.008.001")));
    for named in [Some("11.50"), Some("11.0"), Some("11.508.001"), None] {
        assert!(firmware::of_record(named).is_err(), "{named:?}");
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
    let log =
        std::fs::read_to_string(root().join(format!("hardware/{STAMPED}.klog"))).expect("log");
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
    ingest_edited(|l| l, |r| r).expect("the control: abi89b, 11.00, ingests");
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

/// Every committed run carries the reference, and every stamp's SwVersion fields are marked a reading.
#[test]
fn every_committed_run_is_of_the_reference_and_every_stamp_a_reading() {
    let mut stamps = 0;
    for name in [
        "libkernel",
        "libScePad",
        "libSceImeDialog",
        "libSceKeyboard",
        "libSceUserService",
        "libSceVideoOut",
    ] {
        let doc = committed(&format!("{name}.json"));
        for (id, run) in doc["runs"].as_object().expect("runs") {
            assert_eq!("11.00", run["reference_firmware"], "{name} {id}");
            if run["stamp"].get("sw_version").is_some() {
                stamps += 1;
                assert!(
                    run["stamp"]["read_as"]["is"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("a reading, not a measurement")),
                    "{name} {id}"
                );
            }
        }
    }
    assert!(stamps > 0, "the check above saw a stamp");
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
    let pad = committed("libScePad.json");
    let lightbar = &pad["void"][LIGHTBAR];
    let runs: Vec<&str> = lightbar["runs"]
        .as_array()
        .expect("runs")
        .iter()
        .filter_map(|r| r["run"].as_str())
        .collect();
    assert_eq!(
        runs,
        [
            "2026-09-24-abi89b",
            STAMPED,
            "2026-09-24-orb93a",
            "2026-09-24-orb93b"
        ]
    );
    // Every newer fill's floor line carries the control's answer after the search.
    let ime = committed("libSceImeDialog.json");
    let stamped: Vec<&Value> = ime["read_floors"]["libSceImeDialog:NUeBrN7hzf0:arg0"]
        ["observations"]
        .as_array()
        .expect("observations")
        .iter()
        .filter(|o| o["run"] == STAMPED)
        .flat_map(|o| o["fills"].as_array().expect("fills"))
        .collect();
    assert_eq!(3, stamped.len());
    assert!(stamped
        .iter()
        .all(|f| f["post_control_rc"].is_string() && f["floor"] == 96));
}

#[test]
fn the_newer_line_forms_parse() {
    let lines = hardware::parse(
        "16:18:10.714 <118>stamp    commit 5e9cebc   package p   title T\n\
         16:18:12.918 <118>sce.imeinit   fill 0x01: READ EXTENT FLOOR 96 bytes (faults at 95, returns at 96), and the post-control still answers 0x80bc0011   <- prose\n\
         16:18:12.914 <118>sce.lightbar  fill 0x00: ⚠ VOID — the post-control at N=4096 answered rc 0x8002000b\n\
         16:18:12.914 <118>sce.vibrate   fill 0xff: no fault with 1 readable byte and the SAME rc 0x8002000b as the control\n",
    )
    .expect("parses");
    assert_eq!(lines[0].tag, "stamp");
    assert!(matches!(
        lines[1].entry,
        hardware::Entry::Floor {
            bytes: 96,
            post_rc: Some(0x80bc_0011),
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
        "16:18:12.918 <118>sce.imeinit   fill 0x01: READ EXTENT FLOOR 96 bytes (faults at 95, returns at 96), and something else\n"
    )
    .is_err());
}

// --- ps4-abi ABI-27 AC3: bytes the harness sets itself -----------------------------------------------------

const SWVER: &str = "2026-09-24-orb93a";
const SWVER_KEY: &str = "libkernel:Mv1zUObHvXI:arg0";

#[test]
fn an_input_the_harness_sets_is_recorded_as_not_written_and_gives_no_size() {
    let files = ingest_run_edited(SWVER, |l| l, |r| r).expect("the control ingests");
    let kernel: Value = serde_json::from_str(&files["libkernel.json"]).expect("JSON");
    let rec = &kernel["structures"][SWVER_KEY];
    assert!(
        rec.get("size").is_none(),
        "nothing measured the start: {rec}"
    );
    assert_eq!(rec["inputs"][0]["bytes"], 8);
    assert!(rec["not_established"]["size"]
        .as_str()
        .is_some_and(|s| s.contains("not the same as not measured")));
    // Without the declaration, the size field's bytes are an unexplained write outside the extent.
    refused(
        ingest_run_edited(
            SWVER,
            |l| l,
            |mut r| {
                for tag in ["swver", "swverbig"] {
                    r["targets"][tag]
                        .as_object_mut()
                        .expect("target")
                        .remove("input");
                }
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
        let line = format!("16:18:10.714 <118>stamp    sdk {v}, rc 0");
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
