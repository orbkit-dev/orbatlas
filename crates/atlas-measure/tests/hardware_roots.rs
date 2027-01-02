// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The firmware table routes a console's run to its root (ps4-abi ABI-116, decision-29 §6), on a
//! synthetic second row and atlas-testkit's synthetic stamped run (synthetic/hardware, every value
//! invented). Carried from ps4-abi's tests/firmware_roots.rs; its roots of measurements (generate, check, progress over two
//! firmwares) are atlas-generate's and atlas-app's.

use std::path::PathBuf;

use atlas_format::firmware::{self, Root, Row};
use atlas_measure::hardware;
use serde_json::{json, Value};

/// The synthetic runs' ps4libdoc tables (atlas-testkit's synthetic/hardware).
fn external() -> PathBuf {
    atlas_testkit::synthetic("hardware/ps4libdoc")
}

/// No measured/: a PS4 run is held to ps4libdoc's lists, and reads nothing of it.
fn unmeasured() -> PathBuf {
    PathBuf::from("/nonexistent/measured")
}

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

// --- AC1: the firmware table routes a run to its root -----------------------------------------------

const STAMPED: &str = "2026-01-11-synth-b";

/// A second, synthetic row, stamped as no console has been.
const NINE: Row = Row {
    platform: "ps4",
    firmware: "9.00",
    stamp: Some(("9.008.001", 0x0900_8001)),
    sdk: None,
    carried: &[],
};

/// The stamped flat run, copied, its stamp and its record moved to `stamp`/`record_fw`.
fn stamped_run(stamp: &str, value: &str, record_fw: &str) -> Scratch {
    let s = Scratch::new("hw");
    // The synthetic runs, a user id written as the token (decision-14).
    let dir = atlas_testkit::synthetic("hardware/runs");
    let log = std::fs::read_to_string(dir.join(format!("{STAMPED}.klog"))).expect("written");
    let edited = log.replace(
        "firmware 11.008.001 (0x11008001)",
        &format!("firmware {stamp} (0x{value})"),
    );
    if stamp != "11.008.001" {
        assert_ne!(log, edited, "the edit reaches the stamp");
    }
    std::fs::write(s.join(&format!("{STAMPED}.klog")), edited).expect("write");
    let mut record: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{STAMPED}.json"))).expect("written"),
    )
    .expect("JSON");
    record["firmware"] = json!(record_fw);
    std::fs::write(s.join(&format!("{STAMPED}.json")), record.to_string()).expect("write");
    s
}

#[test]
fn a_run_stamped_with_a_second_row_lands_in_that_roots_hardware_file() {
    let rows = [firmware::ROWS[0], NINE];
    let s = stamped_run("9.008.001", "09008001", "9.00");
    let roots = hardware::ingest_roots(&s.0, &external(), &unmeasured(), &rows).expect("ingests");
    let dirs: Vec<String> = roots.keys().map(Root::dir).collect();
    assert_eq!(vec!["ps4/firmware/9.00"], dirs);
    let files = &roots[&Root::of(&NINE)];
    let (name, text) = files.iter().next().expect("a file");
    let doc: Value = serde_json::from_str(text).expect("JSON");
    let run = &doc["runs"][STAMPED];
    assert_eq!("9.00", run["firmware_row"], "{name}");
    assert!(run.get("reference_firmware").is_none());
    assert!(
        atlas_format::validate::hardware::validate_at(&doc, "ps4", "9.00").is_empty(),
        "{:?}",
        atlas_format::validate::hardware::validate_at(&doc, "ps4", "9.00")
    );
    // The control: that file in the reference root is refused, as a reference-root run carrying the
    // second row.
    assert!(atlas_format::validate::hardware::validate(&doc)
        .iter()
        .any(|f| f.code == "off-reference-firmware"));
    // And the reference run in the other root is refused there.
    let reference = stamped_run("11.008.001", "11008001", "11.00");
    let roots =
        hardware::ingest_roots(&reference.0, &external(), &unmeasured(), &rows).expect("ingests");
    let doc: Value =
        serde_json::from_str(roots[&Root::of(&rows[0])].values().next().expect("a file"))
            .expect("JSON");
    assert!(atlas_format::validate::hardware::validate(&doc).is_empty());
    assert!(
        atlas_format::validate::hardware::validate_at(&doc, "ps4", "9.00")
            .iter()
            .any(|f| f.code == "off-root-firmware")
    );
}

#[test]
fn a_stamp_no_row_states_or_another_rows_record_is_refused() {
    // Without the second row, the stamp matches no row of the stated table.
    let s = stamped_run("9.008.001", "09008001", "9.00");
    let e = hardware::ingest_roots(&s.0, &external(), &unmeasured(), firmware::ROWS)
        .expect_err("refused");
    assert!(e.contains("nor any other row of the firmware table"), "{e}");
    let e = hardware::ingest(&s.0, &external()).expect_err("refused");
    assert!(e.contains("nor any other row"), "{e}");
    // With it, a record naming the reference row over a stamp of the second is refused.
    let rows = [firmware::ROWS[0], NINE];
    let mixed = stamped_run("9.008.001", "09008001", "11.00");
    let e =
        hardware::ingest_roots(&mixed.0, &external(), &unmeasured(), &rows).expect_err("refused");
    assert!(
        e.contains("the stamp says firmware 9.008.001, the row of 9.00, and the record names the row of 11.00"),
        "{e}"
    );
    // The stated table: the reference row, unchanged, and both PS5 dumps (ATL-66.2, ATL-66.9).
    assert_eq!(
        vec![("ps4", "11.00"), ("ps5", "7.00"), ("ps5", "13.60")],
        firmware::ROWS
            .iter()
            .map(|r| (r.platform, r.firmware))
            .collect::<Vec<_>>()
    );
    assert_eq!(("11.008.001", 0x1100_8001), firmware::REFERENCE_STAMP);
}

/// ATL-66.2: a row no console run has stamped (PS5 7.00, read from a dump) is no run's row: a
/// record naming its firmware is refused. The control: the same row with a hypothetical stamp is
/// the record's.
#[test]
fn a_row_no_run_stamped_is_no_records_row() {
    let named = |rows: &[Row]| firmware::row_of_record(rows, "ps5", Some("7.00")).copied();
    let e = named(firmware::ROWS).expect_err("no stamp");
    assert!(e.contains("the record says firmware 7.00"), "{e}");
    assert!(e.contains("ps5 7.00 (no run stamped it)"), "{e}");
    let row = firmware::ROWS.iter().find(|r| r.firmware == "7.00");
    let stamped = Row {
        stamp: Some(("7.000.044", 0x0700_0044)),
        ..*row.expect("a stated dump row")
    };
    assert_eq!(Ok(stamped), named(&[firmware::ROWS[0], stamped]));
}
