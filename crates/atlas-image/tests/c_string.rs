// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A C string and a run of words read out of an image (ATL-88.19, the plan's K3d):
//! `atlas_image::strings` over a module built here with a read-only and a writable segment of
//! chosen bytes. Each rule with its control: the same read where the rule does not apply. Every
//! text is invented.

use atlas_image::strings::{NoString, Strings, STRING_MAX};
use atlas_probe::{Module, Reloc, RelocKind, Segment};

const RO: u64 = 0x8000;
const RW: u64 = 0x2_0000;

fn c_string(module: &Module, address: u64) -> Result<String, NoString> {
    Strings::new(module).c_string(address)
}

fn words(module: &Module, address: u64, count: usize, width: u8) -> Result<Vec<u64>, NoString> {
    Strings::new(module).words(address, count, width)
}

fn all(module: &Module) -> Vec<(u64, String)> {
    Strings::new(module).all()
}

/// A module of a read-only segment at [`RO`] holding `ro` (and 0x100 zero-filled bytes past it)
/// and a writable one at [`RW`] holding `rw`.
fn module(ro: &[u8], rw: &[u8]) -> Module {
    Module {
        segments: vec![
            Segment {
                vaddr: RO,
                memsz: ro.len() as u64 + 0x100,
                data: ro.to_vec(),
                executable: false,
                writable: false,
            },
            Segment {
                vaddr: RW,
                memsz: rw.len() as u64,
                data: rw.to_vec(),
                executable: false,
                writable: true,
            },
        ],
        relocations: Vec::new(),
    }
}

#[test]
fn a_printable_text_ended_by_nul_is_read() {
    let m = module(b"xx/dev/tinydev0\0/dev/tinydev1\0", b"");
    assert_eq!(c_string(&m, RO + 2), Ok("/dev/tinydev0".to_string()));
    assert_eq!(c_string(&m, RO + 16), Ok("/dev/tinydev1".to_string()));
    // From the middle of a text, its tail.
    assert_eq!(c_string(&m, RO + 7), Ok("tinydev0".to_string()));
}

#[test]
fn control_a_text_in_a_writable_segment_is_writable() {
    let m = module(b"", b"/dev/tinydev0\0");
    assert_eq!(c_string(&m, RW), Err(NoString::Writable));
    // The control: the same bytes read-only are read.
    let m = module(b"/dev/tinydev0\0", b"");
    assert_eq!(c_string(&m, RO), Ok("/dev/tinydev0".to_string()));
}

#[test]
fn an_address_in_no_segment_is_outside() {
    let m = module(b"abc\0", b"def\0");
    assert_eq!(c_string(&m, 0x100), Err(NoString::OutsideImage));
    // Past the file bytes, where a loader zero-fills, is outside too.
    assert_eq!(c_string(&m, RO + 4), Err(NoString::OutsideImage));
    assert_eq!(c_string(&m, RO + 0x80), Err(NoString::OutsideImage));
    // The control: the last file byte's segment is read.
    assert_eq!(c_string(&m, RO), Ok("abc".to_string()));
}

#[test]
fn a_byte_outside_printable_ascii_is_not_a_string() {
    for bad in [b'\t', b'\n', 0x7f, 0x80, 0xff, 0x1f] {
        let mut bytes = b"/dev/x".to_vec();
        bytes.push(bad);
        bytes.extend(b"y\0");
        assert_eq!(
            c_string(&module(&bytes, b""), RO),
            Err(NoString::NotAString),
            "{bad:#x}"
        );
    }
    // The control: the edges of printable ASCII, a space and a tilde.
    assert_eq!(c_string(&module(b" ~\0", b""), RO), Ok(" ~".to_string()));
}

#[test]
fn an_empty_string_is_not_a_string() {
    let m = module(b"\0abc\0", b"");
    assert_eq!(c_string(&m, RO), Err(NoString::NotAString));
    assert_eq!(c_string(&m, RO + 1), Ok("abc".to_string()));
}

#[test]
fn a_text_of_257_bytes_is_not_a_string() {
    let mut long = vec![b'a'; STRING_MAX + 1];
    long.push(0);
    assert_eq!(c_string(&module(&long, b""), RO), Err(NoString::NotAString));
    // The control: 256 is.
    let mut most = vec![b'a'; STRING_MAX];
    most.push(0);
    assert_eq!(
        c_string(&module(&most, b""), RO).map(|s| s.len()),
        Ok(STRING_MAX)
    );
}

#[test]
fn a_text_that_runs_to_the_end_of_the_file_bytes_is_not_a_string() {
    // No NUL in the file bytes: the zero fill past them is not read.
    assert_eq!(
        c_string(&module(b"/dev/tinydev0", b""), RO),
        Err(NoString::NotAString)
    );
    assert_eq!(
        c_string(&module(b"/dev/tinydev0\0", b""), RO),
        Ok("/dev/tinydev0".to_string())
    );
}

#[test]
fn words_are_read_little_endian() {
    let bytes = [
        1, 0, 0, 0, 14, 0, 0, 0, 0x78, 0x56, 0x34, 0x12, 0xff, 0xff, 0xff, 0xff,
    ];
    let m = module(&bytes, b"");
    assert_eq!(words(&m, RO, 2, 32), Ok(vec![1, 14]));
    assert_eq!(words(&m, RO + 8, 2, 32), Ok(vec![0x1234_5678, 0xffff_ffff]));
    assert_eq!(
        words(&m, RO, 2, 64),
        Ok(vec![0x0000_000e_0000_0001, 0xffff_ffff_1234_5678])
    );
    assert_eq!(words(&m, RO, 0, 32), Ok(vec![]));
    // A width other than 32 or 64 is refused.
    assert_eq!(words(&m, RO, 1, 16), Err(NoString::NotAString));
    // So is a writable segment.
    let m = module(b"", &bytes);
    assert_eq!(words(&m, RW, 2, 32), Err(NoString::Writable));
}

#[test]
fn control_words_running_past_the_file_bytes_are_outside() {
    let m = module(&[1, 0, 0, 0, 2, 0, 0, 0], b"");
    assert_eq!(words(&m, RO, 2, 32), Ok(vec![1, 2]));
    assert_eq!(words(&m, RO, 3, 32), Err(NoString::OutsideImage));
    assert_eq!(words(&m, RO + 4, 1, 64), Err(NoString::OutsideImage));
    assert_eq!(words(&m, RO, usize::MAX, 64), Err(NoString::OutsideImage));
    assert_eq!(words(&m, 0x10, 1, 32), Err(NoString::OutsideImage));
}

/// ATL-88.25 (K3i): every string of the read-only segments, from where each starts.
#[test]
fn all_lists_each_string_once_from_its_start() {
    let m = module(b"/dev/tinydev0\0y/dev/tinydev1\0\x01ab\0\0zz", b"");
    assert_eq!(
        all(&m),
        vec![
            (RO, "/dev/tinydev0".to_string()),
            (RO + 14, "y/dev/tinydev1".to_string()),
        ]
    );
    // The control: the text inside another reads as a string where it is asked for, but `all`
    // does not list it; nor bytes that are no string, an empty one, or the last with no NUL.
    assert_eq!(c_string(&m, RO + 15), Ok("/dev/tinydev1".to_string()));
    // Each listed text reads as c_string reads it.
    for (a, t) in all(&m) {
        assert_eq!(c_string(&m, a), Ok(t));
    }
    // A text of 257 bytes is none; of 256, one.
    let long = [vec![b'a'; 257], vec![0], vec![b'b'; 256], vec![0]].concat();
    let m = module(&long, b"");
    assert_eq!(all(&m), vec![(RO + 258, "b".repeat(256))]);
}

#[test]
fn all_skips_writable_segments() {
    let m = module(b"", b"/dev/tinydev2\0");
    assert_eq!(all(&m), vec![]);
    // The control: the same bytes read-only are listed.
    let m = module(b"/dev/tinydev2\0", b"");
    assert_eq!(all(&m), vec![(RO, "/dev/tinydev2".to_string())]);
}

/// atl-107.79: the bytes the file has at a word only the loader knows (`R_X86_64_DTPMOD64`) are no
/// values, whole or in part. The controls: the words on either side of it, and the same words with
/// no such relocation.
#[test]
fn a_word_only_the_loader_knows_is_not_read() {
    let clean = module(&[1; 32], b"");
    let mut m = clean.clone();
    m.relocations.push(Reloc {
        offset: RO + 8,
        kind: RelocKind::Other { r_type: 16 },
    });
    for (at, count, width) in [(RO, 2, 64), (RO + 8, 1, 64), (RO + 12, 1, 32)] {
        assert_eq!(words(&m, at, count, width), Err(NoString::Writable));
        assert!(words(&clean, at, count, width).is_ok());
    }
    assert!(words(&m, RO, 1, 64).is_ok());
    assert!(words(&m, RO + 16, 2, 64).is_ok());

    // A text whose NUL is the first byte of the word; the control, one whose NUL lies before it.
    let clean = module(b"abcdefgh\0\0\0\0\0\0\0\0", b"");
    let relocations = m.relocations;
    let m = Module {
        relocations: relocations.clone(),
        ..clean.clone()
    };
    assert_eq!(c_string(&clean, RO), Ok("abcdefgh".to_string()));
    assert_eq!(c_string(&m, RO), Err(NoString::Writable));
    let m = Module {
        relocations,
        ..module(b"abcdefg\0\0\0\0\0\0\0\0\0", b"")
    };
    assert_eq!(c_string(&m, RO), Ok("abcdefg".to_string()));
}

/// atl-107.79: the list of every string leaves out the text whose bytes are the loader's, as
/// [`Strings::c_string`] does at its address. The control: the same bytes with no such relocation.
#[test]
fn the_list_of_strings_leaves_out_a_text_in_a_word_only_the_loader_knows() {
    let clean = module(b"/dev/a\0\0/dev/x\0\0/dev/b\0", b"");
    let mut m = clean.clone();
    m.relocations.push(Reloc {
        offset: RO + 8,
        kind: RelocKind::Other { r_type: 16 },
    });
    let texts = |m: &Module| -> Vec<String> { all(m).into_iter().map(|(_, t)| t).collect() };
    assert_eq!(texts(&clean), ["/dev/a", "/dev/x", "/dev/b"]);
    assert_eq!(texts(&m), ["/dev/a", "/dev/b"]);
    assert_eq!(c_string(&m, RO + 8), Err(NoString::Writable));
}

/// atl-107.79: the words are found once per reader, not at each string: 20,000 reads of an image
/// of 100,000 relocations take less time than finding its words 100 times. The control on the
/// measure is that finding them is what costs: found at each read, the reads are 200 times that.
#[test]
fn an_images_words_are_found_once_and_not_at_each_string() {
    let mut m = module(b"/dev/x\0", b"");
    m.relocations = (0..100_000)
        .map(|i| Reloc {
            offset: RW + 8 * i,
            kind: RelocKind::Relative { addend: 0 },
        })
        .collect();
    let timed = |f: &dyn Fn()| {
        let start = std::time::Instant::now();
        f();
        start.elapsed()
    };
    let strings = Strings::new(&m);
    let reads = timed(&|| {
        for _ in 0..20_000 {
            assert!(std::hint::black_box(strings.c_string(RO)).is_ok());
        }
    });
    let found = timed(&|| {
        for _ in 0..100 {
            std::hint::black_box(atlas_image::sce::loader_words(&m));
        }
    });
    assert!(reads < found, "{reads:?} against {found:?}");
}
