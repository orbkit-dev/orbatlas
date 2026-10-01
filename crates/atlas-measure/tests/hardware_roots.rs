// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The firmware table routes a console's run to its root (ps4-abi ABI-116, decision-29 §6), on a
//! synthetic second row and ps4-abi's committed run 2026-09-24-orb91 (atlas_testkit::reference). Carried from
//! ps4-abi's tests/firmware_roots.rs; its roots of measurements (generate, check, progress over two
//! firmwares) are atlas-generate's and atlas-app's.

use std::path::PathBuf;

use atlas_format::firmware::{self, Row};
use atlas_measure::hardware;
use serde_json::{json, Value};

/// ps4-abi's committed hardware/, measured/ and external/ps4libdoc (atlas_testkit::reference).
fn root() -> PathBuf {
    atlas_testkit::reference::root().to_path_buf()
}

fn external() -> PathBuf {
    root().join("external/ps4libdoc")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-firmware-roots-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

// --- AC1: the firmware table routes a run to its root -----------------------------------------------

const STAMPED: &str = "2026-09-24-orb91";

/// A second, synthetic row, stamped as no console has been.
const NINE: Row = Row {
    platform: "ps4",
    firmware: "9.00",
    stamp: "9.008.001",
    value: 0x0900_8001,
    sdk: None,
};

/// The stamped flat run, copied, its stamp and its record moved to `stamp`/`record_fw`.
fn stamped_run(stamp: &str, value: &str, record_fw: &str) -> Scratch {
    let s = Scratch::new("hw");
    // The runs as orbdata holds them, the user id masked (decision-14).
    let dir = atlas_testkit::reference::masked_hardware().0.clone();
    let log = std::fs::read_to_string(dir.join(format!("{STAMPED}.klog"))).expect("committed");
    let edited = log.replace(
        "firmware 11.008.001 (0x11008001)",
        &format!("firmware {stamp} (0x{value})"),
    );
    if stamp != "11.008.001" {
        assert_ne!(log, edited, "the edit reaches the stamp");
    }
    std::fs::write(s.join(&format!("{STAMPED}.klog")), edited).expect("write");
    let mut record: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("{STAMPED}.json"))).expect("committed"),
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
    let roots = hardware::ingest_roots(&s.0, &external(), &rows).expect("ingests");
    assert_eq!(vec!["firmware/9.00"], roots.keys().collect::<Vec<_>>());
    let files = &roots["firmware/9.00"];
    let (name, text) = files.iter().next().expect("a file");
    let doc: Value = serde_json::from_str(text).expect("JSON");
    let run = &doc["runs"][STAMPED];
    assert_eq!("9.00", run["firmware_row"], "{name}");
    assert!(run.get("reference_firmware").is_none());
    assert!(
        atlas_format::validate::hardware::validate_at(&doc, "9.00").is_empty(),
        "{:?}",
        atlas_format::validate::hardware::validate_at(&doc, "9.00")
    );
    // The control: that file in the reference root is refused, as a reference-root run carrying the
    // second row.
    assert!(atlas_format::validate::hardware::validate(&doc)
        .iter()
        .any(|f| f.code == "off-reference-firmware"));
    // And the reference run in the other root is refused there.
    let reference = stamped_run("11.008.001", "11008001", "11.00");
    let roots = hardware::ingest_roots(&reference.0, &external(), &rows).expect("ingests");
    let doc: Value =
        serde_json::from_str(roots[""].values().next().expect("a file")).expect("JSON");
    assert!(atlas_format::validate::hardware::validate(&doc).is_empty());
    assert!(atlas_format::validate::hardware::validate_at(&doc, "9.00")
        .iter()
        .any(|f| f.code == "off-root-firmware"));
}

#[test]
fn a_stamp_no_row_states_or_another_rows_record_is_refused() {
    // Without the second row, the stamp matches no row of the stated table.
    let s = stamped_run("9.008.001", "09008001", "9.00");
    let e = hardware::ingest_roots(&s.0, &external(), firmware::ROWS).expect_err("refused");
    assert!(e.contains("nor any other row of the firmware table"), "{e}");
    let e = hardware::ingest(&s.0, &external()).expect_err("refused");
    assert!(e.contains("nor any other row"), "{e}");
    // With it, a record naming the reference row over a stamp of the second is refused.
    let rows = [firmware::ROWS[0], NINE];
    let mixed = stamped_run("9.008.001", "09008001", "11.00");
    let e = hardware::ingest_roots(&mixed.0, &external(), &rows).expect_err("refused");
    assert!(
        e.contains("the stamp says firmware 9.008.001, the row of 9.00, and the record names the row of 11.00"),
        "{e}"
    );
    // The stated table is the reference row alone, unchanged.
    assert_eq!(1, firmware::ROWS.len());
    assert_eq!(("11.008.001", 0x1100_8001), firmware::REFERENCE_STAMP);
}
