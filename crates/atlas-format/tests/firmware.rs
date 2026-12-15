// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Stated dump words name a firmware, never an inferred stamp or SDK (ATL-66.9).

use atlas_format::firmware::{row_of_dump, row_of_record, row_of_stamp, ROWS};

#[test]
fn ps5_dump_words_distinguish_the_base_firmware_from_the_older_dump() {
    let words = [(0x10, 0x1359_0001), (0x14, 0x1360_0007)];
    let row = row_of_dump(ROWS, "ps5", &words).expect("13.60 is stated");
    assert_eq!((row.platform, row.firmware), ("ps5", "13.60"));
    assert_eq!(row.carried, words);
    assert_eq!(row.stamp, None);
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

    // A dump row gives no console stamp: guessed stamps and run records remain refused.
    assert!(row_of_stamp(ROWS, "13.600.007", "13600007").is_err());
    assert!(row_of_record(ROWS, Some("13.60")).is_err());
    assert_eq!(
        row_of_record(ROWS, Some("11.00")).unwrap().firmware,
        "11.00"
    );
    assert_eq!(
        row_of_stamp(ROWS, "11.008.001", "11008001")
            .unwrap()
            .firmware,
        "11.00"
    );
}
