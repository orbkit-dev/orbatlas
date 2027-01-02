// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Stated dump words name a firmware, never an inferred stamp or SDK (ATL-66.9), and a stamp is its
//! platform's alone (atl-107.120).

use atlas_format::firmware::{base, row_of_dump, row_of_record, row_of_stamp, Root, Row, ROWS};

#[test]
fn ps5_dump_words_distinguish_the_base_firmware_from_the_older_dump() {
    let words = [(0x10, 0x1359_0001), (0x14, 0x1360_0007)];
    let row = row_of_dump(ROWS, "ps5", &words).expect("13.60 is stated");
    assert_eq!((row.platform, row.firmware), ("ps5", "13.60"));
    assert_eq!(row.carried, words);
    assert_eq!(row.stamp, Some(("13.590.001", 0x1359_0001)));
    assert_eq!(row.sdk, None);

    // Controls: the older words still name 7.00; unstated, partial and foreign words name none.
    let older = [(0x10, 0x1059_0001), (0x14, 0x0700_0044)];
    assert_eq!(row_of_dump(ROWS, "ps5", &older).unwrap().firmware, "7.00");
    let unknown = [(0x10, 0x1359_0001), (0x14, 0x1360_0006)];
    for words in [&unknown[..], &words[..1], &[]] {
        assert_eq!(row_of_dump(ROWS, "ps5", words), None);
    }
    assert_eq!(row_of_dump(ROWS, "ps4", &words), None);
    let without_base: Vec<_> = ROWS.iter().copied().filter(|r| r != row).collect();
    assert_eq!(row_of_dump(&without_base, "ps5", &words), None);

    // A dump's words give no console stamp: one guessed from them, and a run of a firmware that no
    // run has stamped, are refused.
    assert!(row_of_stamp(ROWS, "ps5", "13.600.007", "13600007").is_err());
    assert!(row_of_record(ROWS, "ps5", Some("7.00")).is_err());
}

/// A run's firmware is looked up on the platform it ran on: what names PS4's row is no PS5 run's,
/// the other way round, and where both have a firmware of one name each run gets its own.
#[test]
fn a_stamp_and_a_record_name_a_row_of_their_own_platform_alone() {
    for (platform, other, firmware, stamp, hex) in [
        ("ps4", "ps5", "11.00", "11.008.001", "11008001"),
        ("ps5", "ps4", "13.60", "13.590.001", "13590001"),
    ] {
        let row = row_of_stamp(ROWS, platform, stamp, hex).expect("its own");
        assert_eq!((row.platform, row.firmware), (platform, firmware));
        for named in [firmware, stamp] {
            assert_eq!(row_of_record(ROWS, platform, Some(named)), Ok(row));
            let e = row_of_record(ROWS, other, Some(named)).expect_err("the other's");
            assert!(
                e.contains(&format!("the {} row", platform.to_uppercase())),
                "{e}"
            );
        }
        let e = row_of_stamp(ROWS, other, stamp, hex).expect_err("the other's");
        assert!(e.contains("is never the other's"), "{e}");
        // Half a stamp is none.
        assert!(row_of_stamp(ROWS, platform, stamp, "13590002").is_err());
    }
    let nine = |platform, stamp| Row {
        platform,
        firmware: "9.00",
        stamp: Some((stamp, 0x0900_0001)),
        sdk: None,
        carried: &[],
    };
    let rows = [nine("ps4", "9.000.001"), nine("ps5", "9.000.002")];
    for (i, platform) in ["ps4", "ps5"].into_iter().enumerate() {
        assert_eq!(row_of_record(&rows, platform, Some("9.00")), Ok(&rows[i]));
    }
}

#[test]
fn a_platforms_base_firmware_has_its_own_root_and_another_lies_below_it() {
    assert_eq!(
        (base("ps4"), base("ps5"), base("ps3")),
        (Some("11.00"), Some("13.60"), None)
    );
    let dir = |platform, firmware| Root { platform, firmware }.dir();
    assert_eq!(dir("ps5", "13.60"), "ps5");
    assert_eq!(dir("ps5", "7.00"), "ps5/firmware/7.00");
    assert_eq!(dir("ps4", "11.00"), "ps4");
    // The control: PS4's reference firmware is no base of PS5's.
    assert_eq!(dir("ps5", "11.00"), "ps5/firmware/11.00");
    // Every base is a stated row.
    for p in atlas_shared::platforms::PLATFORMS {
        assert!(
            ROWS.iter()
                .any(|r| r.platform == *p && Some(r.firmware) == base(p)),
            "{p}"
        );
    }
}
