// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The size of the ELF a SELF rebuilds, from its program headers (ATL-68). The headers are written
//! here by hand: two of them have the shape of a title's sce_sys/about/right.sprx, PS5's and PS4's,
//! its program headers' offsets and sizes only, no byte of the file. Every rule is held on several
//! inputs, each with a control: the same headers one byte further, or the file one byte shorter.

use atlas_image::self_size::{rebuilt_size, FileRange, ELF_HEADER, MAX_GAP};

fn r(offset: u64, filesz: u64) -> FileRange {
    FileRange { offset, filesz }
}

/// PS5's right.sprx: 13 program headers (e_phoff 0x40, 0x38 each, so the table ends at 0x318),
/// loadable segments 16 KiB apart, in a 12,512-byte SELF.
fn ps5_right() -> Vec<FileRange> {
    vec![
        r(0x4000, 0x1008),
        r(0x8000, 0x10f0),
        r(0xc000, 0x60),
        r(0xc000, 0x60),
        r(0x10000, 0x4),
        r(0xc040, 0x20),
        r(0x10298, 0x1b0),
        r(0, 0),
        r(0x9094, 0x5c),
        r(0x10020, 0x428),
        r(0x10450, 0x40),
        r(0, 0),
        r(0x10270, 0x24),
    ]
}
const PS5_RIGHT_HEADERS: u64 = 0x40 + 13 * 0x38;
const PS5_RIGHT_FILE: u64 = 12_512;
/// The bytes its headers claim: the header region and every range, each byte once.
const PS5_RIGHT_CLAIMED: u64 = 0x28dc;

/// PS4's right.sprx: 8 program headers, in a 16,025-byte SELF.
fn ps4_right() -> Vec<FileRange> {
    vec![
        r(0x4000, 0x30d0),
        r(0x8000, 0x40),
        r(0x82f8, 0x230),
        r(0, 0),
        r(0x7064, 0x6c),
        r(0x8040, 0x4e8),
        r(0x8530, 0x44),
        r(0, 0),
    ]
}
const PS4_RIGHT_HEADERS: u64 = 0x40 + 8 * 0x38;
const PS4_RIGHT_FILE: u64 = 16_025;
const PS4_RIGHT_CLAIMED: u64 = 0x383c;

#[test]
fn the_constants_are_the_elf_header_and_a_16k_page() {
    assert_eq!(ELF_HEADER, 0x40);
    assert_eq!(MAX_GAP, 0x4000);
}

#[test]
fn ps5_right_sprx_rebuilds_to_its_furthest_segment() {
    let size = rebuilt_size(&ps5_right(), PS5_RIGHT_HEADERS, PS5_RIGHT_FILE);
    assert_eq!(size, Ok(66_704));
    // What the 4x guard refused: more than four times the file.
    const { assert!(66_704 > 4 * PS5_RIGHT_FILE) };
}

#[test]
fn ps4_right_sprx_rebuilds_to_its_furthest_segment() {
    let size = rebuilt_size(&ps4_right(), PS4_RIGHT_HEADERS, PS4_RIGHT_FILE);
    assert_eq!(size, Ok(0x8574));
}

#[test]
fn the_order_of_the_headers_does_not_matter() {
    for phdrs in [ps5_right(), ps4_right()] {
        let (headers, file) = if phdrs.len() == 13 {
            (PS5_RIGHT_HEADERS, PS5_RIGHT_FILE)
        } else {
            (PS4_RIGHT_HEADERS, PS4_RIGHT_FILE)
        };
        let want = rebuilt_size(&phdrs, headers, file);
        assert!(want.is_ok());
        let mut reversed = phdrs.clone();
        reversed.reverse();
        assert_eq!(rebuilt_size(&reversed, headers, file), want);
        for k in 1..phdrs.len() {
            let mut rotated = phdrs.clone();
            rotated.rotate_left(k);
            assert_eq!(
                rebuilt_size(&rotated, headers, file),
                want,
                "rotated by {k}"
            );
        }
    }
}

#[test]
fn the_file_must_hold_the_bytes_the_headers_claim() {
    // Exactly the claimed bytes: accepted. One byte fewer: refused. The gaps between segments are
    // not claimed.
    assert_eq!(
        rebuilt_size(&ps5_right(), PS5_RIGHT_HEADERS, PS5_RIGHT_CLAIMED),
        Ok(66_704)
    );
    assert!(rebuilt_size(&ps5_right(), PS5_RIGHT_HEADERS, PS5_RIGHT_CLAIMED - 1).is_err());
    assert_eq!(
        rebuilt_size(&ps4_right(), PS4_RIGHT_HEADERS, PS4_RIGHT_CLAIMED),
        Ok(0x8574)
    );
    assert!(rebuilt_size(&ps4_right(), PS4_RIGHT_HEADERS, PS4_RIGHT_CLAIMED - 1).is_err());
}

#[test]
fn overlapping_ranges_are_claimed_once() {
    // 0x40..0x140 and 0x80..0x180 over the header 0..0x40: 0x180 bytes, not 0x240.
    let phdrs = [r(0x40, 0x100), r(0x80, 0x100)];
    assert_eq!(rebuilt_size(&phdrs, 0x40, 0x180), Ok(0x180));
    assert!(rebuilt_size(&phdrs, 0x40, 0x17f).is_err());
    // A range inside another, and one inside the header region, claim nothing more.
    let phdrs = [r(0x1000, 0x800), r(0x1100, 0x10), r(0, 0x40), r(0x10, 0x8)];
    assert_eq!(rebuilt_size(&phdrs, 0x78, 0x78 + 0x800), Ok(0x1800));
    assert!(rebuilt_size(&phdrs, 0x78, 0x78 + 0x7ff).is_err());
    // The same range twice.
    let phdrs = [r(0x2000, 0x100), r(0x2000, 0x100)];
    assert_eq!(rebuilt_size(&phdrs, 0x40, 0x140), Ok(0x2100));
    assert!(rebuilt_size(&phdrs, 0x40, 0x13f).is_err());
}

#[test]
fn a_range_reaching_into_the_header_region_claims_only_past_it() {
    // 0x20..0x100 over the header 0..0x78: 0x100 bytes in all.
    let phdrs = [r(0x20, 0xe0)];
    assert_eq!(rebuilt_size(&phdrs, 0x78, 0x100), Ok(0x100));
    assert!(rebuilt_size(&phdrs, 0x78, 0xff).is_err());
}

#[test]
fn with_no_bytes_in_any_header_the_size_is_the_header_region() {
    assert_eq!(rebuilt_size(&[], 0x78, 0x1000), Ok(0x78));
    assert_eq!(rebuilt_size(&[], 0x318, 0x318), Ok(0x318));
    assert_eq!(rebuilt_size(&[r(0, 0), r(0x9000, 0)], 0x78, 0x78), Ok(0x78));
    // Never less than the ELF header.
    assert_eq!(rebuilt_size(&[], 0, 0x40), Ok(0x40));
    assert_eq!(rebuilt_size(&[], 0x10, 0x1000), Ok(0x40));
}

#[test]
fn the_header_region_must_fit_in_the_file() {
    assert!(rebuilt_size(&[], 0x1000, 0x800).is_err());
    assert!(rebuilt_size(&[], 0x318, 0x317).is_err());
    // The ELF header counts even when the table ends before it.
    assert!(rebuilt_size(&[], 0x10, 0x3f).is_err());
    assert!(rebuilt_size(&[], 0, 0).is_err());
    // Control.
    assert_eq!(rebuilt_size(&[], 0x10, 0x40), Ok(0x40));
}

#[test]
fn a_header_with_no_bytes_is_skipped_wherever_it_points() {
    for far in [u64::MAX, 1 << 40, 0x10_0000, MAX_GAP * 3] {
        let mut phdrs = ps5_right();
        phdrs.push(r(far, 0));
        phdrs.insert(0, r(far, 0));
        assert_eq!(
            rebuilt_size(&phdrs, PS5_RIGHT_HEADERS, PS5_RIGHT_FILE),
            Ok(66_704),
            "{far:#x}"
        );
    }
}

#[test]
fn a_gap_shorter_than_a_page_is_padding_and_a_page_is_refused() {
    let file = 0x10_0000;
    // From the header region's end, 0x40.
    let at = 0x40 + MAX_GAP - 1;
    assert_eq!(rebuilt_size(&[r(at, 0x10)], 0x40, file), Ok(at + 0x10));
    assert!(rebuilt_size(&[r(at + 1, 0x10)], 0x40, file).is_err());
    // From the end of the range before it.
    let phdrs = |gap: u64| [r(0x1000, 0x100), r(0x1100 + gap, 0x8)];
    assert_eq!(
        rebuilt_size(&phdrs(MAX_GAP - 1), 0x40, file),
        Ok(0x1100 + MAX_GAP - 1 + 0x8)
    );
    assert!(rebuilt_size(&phdrs(MAX_GAP), 0x40, file).is_err());
    assert!(rebuilt_size(&phdrs(MAX_GAP * 16), 0x40, file).is_err());
    // A range right at the end, or overlapping it, has no gap.
    assert_eq!(rebuilt_size(&phdrs(0), 0x40, file), Ok(0x1108), "adjacent");
}

#[test]
fn the_first_gap_is_counted_from_the_header_regions_end() {
    let file = 0x10_0000;
    // The table ends at 0x318: a range at 0x318 + 0x3fff is padded, not 0x4317 bytes from 0.
    let at = 0x318 + MAX_GAP - 1;
    assert_eq!(rebuilt_size(&[r(at, 0x20)], 0x318, file), Ok(at + 0x20));
    assert!(rebuilt_size(&[r(at + 1, 0x20)], 0x318, file).is_err());
    // The table ends before the ELF header does: the region ends at 0x40, not at 0x10.
    let at = 0x40 + MAX_GAP - 1;
    assert_eq!(rebuilt_size(&[r(at, 0x20)], 0x10, file), Ok(at + 0x20));
    assert!(rebuilt_size(&[r(at + 1, 0x20)], 0x10, file).is_err());
}

#[test]
fn a_gap_is_counted_from_the_furthest_end_reached() {
    let file = 0x10_0000;
    // 0x1000..0x7000 holds 0x2000..0x2010; 0x8000 is 0x1000 past 0x7000, not 0x5ff0 past 0x2010.
    let phdrs = [r(0x1000, 0x6000), r(0x2000, 0x10), r(0x8000, 0x10)];
    assert_eq!(rebuilt_size(&phdrs, 0x40, file), Ok(0x8010));
    let mut shuffled = phdrs;
    shuffled.swap(0, 2);
    assert_eq!(rebuilt_size(&shuffled, 0x40, file), Ok(0x8010));
    // Control: past 0x7000 by a page.
    let phdrs = [
        r(0x1000, 0x6000),
        r(0x2000, 0x10),
        r(0x7000 + MAX_GAP, 0x10),
    ];
    assert!(rebuilt_size(&phdrs, 0x40, file).is_err());
    // The furthest end reached, not the end of the range with the largest offset so far.
    let phdrs = [
        r(0x100, 0x9000),
        r(0x200, 0x10),
        r(0x9100 + MAX_GAP - 1, 0x10),
    ];
    assert_eq!(
        rebuilt_size(&phdrs, 0x40, file),
        Ok(0x9100 + MAX_GAP - 1 + 0x10)
    );
}

#[test]
fn the_gaps_are_held_in_offset_order_not_table_order() {
    let file = 0x10_0000;
    // In table order 0x40 -> 0x9000 would be a gap of more than a page; by offset every gap is
    // less than one.
    let phdrs = [r(0x9000, 0x10), r(0x5000, 0x10), r(0x1000, 0x10)];
    assert_eq!(rebuilt_size(&phdrs, 0x40, file), Ok(0x9010));
    // Control: the middle one taken away leaves a gap of 0x7ff0.
    let phdrs = [r(0x9000, 0x10), r(0x1000, 0x10)];
    assert!(rebuilt_size(&phdrs, 0x40, file).is_err());
}

#[test]
fn a_chain_of_segments_a_page_apart_is_accepted_whatever_its_ratio_to_the_file() {
    for n in 1..=24u64 {
        let headers = 0x40 + n * 0x38;
        let phdrs: Vec<FileRange> = (1..=n)
            .map(|k| r(k * 0x4000, (k * 0x37) % 0x3000 + 1))
            .collect();
        let want = phdrs.iter().map(|p| p.offset + p.filesz).max().unwrap();
        let claimed = headers + phdrs.iter().map(|p| p.filesz).sum::<u64>();
        assert_eq!(rebuilt_size(&phdrs, headers, claimed), Ok(want), "{n}");
        assert!(rebuilt_size(&phdrs, headers, claimed - 1).is_err(), "{n}");
    }
}

#[test]
fn the_guard_is_no_ratio_to_the_file() {
    // Under four times the file and refused: its one range claims more than the file holds.
    assert!(rebuilt_size(&[r(0x40, 0x1000)], 0x40, 0x800).is_err());
    // Over four times the file and accepted: right.sprx.
    assert_eq!(
        rebuilt_size(&ps5_right(), PS5_RIGHT_HEADERS, PS5_RIGHT_FILE),
        Ok(66_704)
    );
    // Over a hundred times: ten small segments, each a page from the last.
    let phdrs: Vec<FileRange> = (1..=10).map(|k| r(k * 0x3ff0, 0x10)).collect();
    let claimed = 0x40 + 10 * 0x10;
    assert_eq!(rebuilt_size(&phdrs, 0x40, claimed), Ok(10 * 0x3ff0 + 0x10));
    assert!(10 * 0x3ff0 + 0x10 > 100 * claimed);
}

#[test]
fn a_far_or_overflowing_range_is_refused_without_panicking() {
    let file = u64::MAX;
    for phdrs in [
        vec![r(u64::MAX, 1)],
        vec![r(u64::MAX - 1, 4)],
        vec![r(1, u64::MAX)],
        vec![r(u64::MAX - 4, 4)],
        vec![r(1 << 40, 0x10)],
        vec![r(0x4000, 0x10), r(1 << 40, 0x10)],
    ] {
        assert!(rebuilt_size(&phdrs, 0x40, file).is_err(), "{phdrs:?}");
    }
    // A range that ends at u64::MAX without overflowing claims more than a real file holds.
    assert!(rebuilt_size(&[r(0, u64::MAX)], 0x40, 0x10_0000).is_err());
    // Control: the same file with a near range.
    assert_eq!(rebuilt_size(&[r(0x4000, 0x10)], 0x40, file), Ok(0x4010));
}
