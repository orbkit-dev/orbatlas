// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.2, ATL-59.26: a firmware dump read before it is copied, as `store add-firmware`, the
//! add-firmware job and the dialog's "Read from the dump" read it: the platform its images are
//! laid out for, and the firmware a row of the firmware table states for the words their param
//! blocks carry. Over tiny.c built as a PS4 and as a PS5 module (atlas-testkit), their module params
//! given the words a test needs; never a console's file. Each check with its control.

mod support;

use std::path::PathBuf;

use atlas_app::commands::store::{read_dump, read_dump_in};
use atlas_format::firmware::Row;
use atlas_project::Store;

/// The modules, built once for every test of the binary: tiny.c as a PS4 and as a PS5 module.
fn modules() -> &'static (Vec<u8>, Vec<u8>) {
    static M: std::sync::OnceLock<(Vec<u8>, Vec<u8>)> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let out = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let ps4 = support::sce_module::build(&out.join("ps4"), &[]).expect("tiny.c builds");
        let ps5 = support::sce_module::build_ps5(&out.join("ps5"), &[]).expect("tiny.c, PS5");
        let read = |p: PathBuf| std::fs::read(p).expect("built");
        (read(ps4), read(ps5))
    })
}

/// `module` with `words` written into its module param, at their offsets.
fn carrying(module: &[u8], words: &[(u32, u32)]) -> Vec<u8> {
    let mut m = module.to_vec();
    let u16_at = |m: &[u8], at: usize| usize::from(u16::from_le_bytes([m[at], m[at + 1]]));
    let u64_at = |m: &[u8], at: usize| u64::from_le_bytes(m[at..at + 8].try_into().unwrap());
    let (phoff, size, count) = (
        u64_at(&m, 0x20) as usize,
        u16_at(&m, 0x36),
        u16_at(&m, 0x38),
    );
    let param = (0..count)
        .map(|i| phoff + i * size)
        .find(|&at| m[at..at + 4] == 0x6100_0002u32.to_le_bytes())
        .map(|at| u64_at(&m, at + 8) as usize)
        .expect("a module param");
    for (at, word) in words {
        let at = param + *at as usize;
        m[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    m
}

/// A dump of `files` (name, bytes) below `system/common/lib`, in a directory of its own.
struct Dump(atlas_testkit::temp::TempDir);

impl Dump {
    fn new(_name: &str, files: &[(&str, Vec<u8>)]) -> Dump {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let lib = dir.join("system/common/lib");
        std::fs::create_dir_all(&lib).expect("mkdir");
        for (file, bytes) in files {
            std::fs::write(lib.join(file), bytes).expect("written");
        }
        Dump(dir)
    }

    fn keep(&self) -> Vec<PathBuf> {
        Store::select(&self.0, false).expect("selected").0
    }

    fn read(&self) -> Result<atlas_project::Dumped, String> {
        read_dump(&self.0, &self.keep())
    }
}

const PS4_11: &[(u32, u32)] = &[(0x10, 0x1100_8001)];
const PS5_7: &[(u32, u32)] = &[(0x10, 0x1059_0001), (0x14, 0x0700_0044)];
const PS5_13_60: &[(u32, u32)] = &[(0x10, 0x1359_0001), (0x14, 0x1360_0007)];

#[test]
fn a_dump_says_its_platform_and_the_firmware_a_row_states_for_what_it_carries() {
    let (ps4, ps5) = modules();
    let d = Dump::new("ps4", &[("libSceTiny.sprx", carrying(ps4, PS4_11))]);
    let read = d.read().expect("read");
    assert_eq!(
        ("ps4", Some("11.00")),
        (read.platform.as_str(), read.firmware.as_deref())
    );
    assert!(read.notes.is_empty(), "{:?}", read.notes);
    for (firmware, words) in [("13.60", PS5_13_60), ("7.00", PS5_7)] {
        let d = Dump::new("ps5", &[("libSceTiny.sprx", carrying(ps5, words))]);
        let read = d.read().expect("read");
        assert_eq!(
            ("ps5", Some(firmware)),
            (read.platform.as_str(), read.firmware.as_deref())
        );
        assert!(read.notes.is_empty(), "{:?}", read.notes);
        // Taking away the table takes away the reading, even with the same images.
        assert_eq!(
            read_dump_in(&[], &d.0, &d.keep()).expect("read").firmware,
            None
        );
    }
    // Controls: the PS4 words in a PS5 module, and one of the two PS5 words alone, are no row's.
    for (name, module, words) in [
        ("ps5-ps4s", ps5, PS4_11),
        (
            "ps5-unstated",
            ps5,
            &[(0x10, 0x1359_0001), (0x14, 0x1360_0006)][..],
        ),
        (
            "ps5-half",
            ps5,
            &[(0x10, 0x1059_0001), (0x14, 0x0700_0038)][..],
        ),
    ] {
        let d = Dump::new(name, &[("libSceTiny.sprx", carrying(module, words))]);
        let read = d.read().expect("read");
        assert_eq!(
            ("ps5", None),
            (read.platform.as_str(), read.firmware.as_deref())
        );
        assert!(
            read.notes[0].contains("which no row of the firmware table states for ps5"),
            "{:?}",
            read.notes
        );
    }
    // As built, tiny.c carries what no row states: the firmware given stands.
    let d = Dump::new("as-built", &[("libSceTiny.sprx", ps4.clone())]);
    let read = d.read().expect("read");
    assert_eq!(None, read.firmware);
    assert!(
        read.notes[0].contains("0x01000051 at +0x10"),
        "{:?}",
        read.notes
    );
    // And against a table of its own, the same words are that table's row.
    let row = Row {
        platform: "ps4",
        firmware: "1.00",
        stamp: None,
        sdk: None,
        carried: &[(0x10, 0x0100_0051)],
    };
    let read = read_dump_in(&[row], &d.0, &d.keep()).expect("read");
    assert_eq!(Some("1.00"), read.firmware.as_deref());
}

#[test]
fn the_words_most_images_carry_decide_and_the_platform_most_are_laid_out_for() {
    let (ps4, ps5) = modules();
    // Swapping the majority between the base and older dump swaps the firmware read.
    for (firmware, most, minority) in [("13.60", PS5_13_60, PS5_7), ("7.00", PS5_7, PS5_13_60)] {
        let d = Dump::new(
            "most",
            &[
                ("a.sprx", carrying(ps5, most)),
                ("b.sprx", carrying(ps5, most)),
                ("c.sprx", carrying(ps5, minority)),
                ("store.prx", carrying(ps4, PS4_11)),
            ],
        );
        let read = d.read().expect("read");
        assert_eq!(
            ("ps5", Some(firmware)),
            (read.platform.as_str(), read.firmware.as_deref())
        );
        assert!(
            read.notes.iter().any(|n| n.contains(
                "1 of its image(s) are laid out for ps4, not ps5 (system/common/lib/store.prx"
            )),
            "{:?}",
            read.notes
        );
    }
    // Controls: as many of each platform says nothing; with the older words most, no row.
    let tie = Dump::new(
        "tie",
        &[
            ("a.sprx", carrying(ps5, PS5_7)),
            ("b.sprx", carrying(ps4, PS4_11)),
        ],
    );
    let e = tie.read().expect_err("a tie");
    assert!(e.contains("as many of its images are laid out for"), "{e}");
    let older = &[(0x10, 0x1059_0001), (0x14, 0x0700_0002)][..];
    let d = Dump::new(
        "older-most",
        &[
            ("a.sprx", carrying(ps5, PS5_7)),
            ("b.sprx", carrying(ps5, older)),
            ("c.sprx", carrying(ps5, older)),
        ],
    );
    assert_eq!(None, d.read().expect("read").firmware);
}

#[test]
fn an_image_that_does_not_read_is_named_and_a_dump_of_none_is_refused() {
    let (ps4, _) = modules();
    let mut garbled = b"\x7fELF".to_vec();
    garbled.resize(64, 0);
    let d = Dump::new(
        "unread",
        &[
            ("libSceTiny.sprx", carrying(ps4, PS4_11)),
            ("libBad.sprx", garbled.clone()),
        ],
    );
    let read = d.read().expect("read");
    assert_eq!(Some("11.00"), read.firmware.as_deref());
    assert!(
        read.notes[0].starts_with(
            "1 image(s) do not read and are copied unread: system/common/lib/libBad.sprx ("
        ),
        "{:?}",
        read.notes
    );
    let none = Dump::new("none", &[("libBad.sprx", garbled)]);
    let e = none.read().expect_err("nothing reads");
    assert!(
        e.contains("no image of it reads, so nothing says its platform"),
        "{e}"
    );
}

/// `store add-firmware`'s path: the store refuses the firmware given where the dump says another,
/// naming both, and adds it where they agree.
#[test]
fn the_store_refuses_a_dump_that_says_another_firmware() {
    let (_, ps5) = modules();
    for (firmware, words, wrong) in [("13.60", PS5_13_60, "7.00"), ("7.00", PS5_7, "13.60")] {
        let d = Dump::new("store", &[("libSceTiny.sprx", carrying(ps5, words))]);
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let at = root.join("store");
        let store = Store::init(&at).expect("a store");
        let manifest = std::fs::read(at.join("MANIFEST.tsv")).unwrap();
        let e = store
            .add_firmware(&d.0, "ps5", wrong, &read_dump)
            .expect_err("another firmware");
        assert!(
            e.0.contains(&format!(
                "states of ps5 {firmware}, and the firmware given is {wrong}"
            )),
            "{e}"
        );
        let e = store
            .add_firmware(&d.0, "ps4", firmware, &read_dump)
            .expect_err("another platform");
        assert!(
            e.0.contains("laid out for ps5, and the platform given is ps4"),
            "{e}"
        );
        assert_eq!(std::fs::read(at.join("MANIFEST.tsv")).unwrap(), manifest);
        assert!(!at.join("ps5").exists());
        assert!(!at.join("ps4").exists());
        // Control: the matching platform and firmware are accepted with the same reading.
        let added = store
            .add_firmware(&d.0, "ps5", firmware, &read_dump)
            .expect("added");
        assert_eq!(at.join(format!("ps5/firmware/{firmware}")), added.dest);
    }

    // Control: unstated words still allow the firmware given, with a note saying it was not read.
    let words = &[(0x10, 0x1359_0001), (0x14, 0x1360_0006)];
    let d = Dump::new("unstated", &[("libSceTiny.sprx", carrying(ps5, words))]);
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let store = Store::init(&root.join("store")).expect("a store");
    assert_eq!(d.read().unwrap().firmware, None);
    let added = store
        .add_firmware(&d.0, "ps5", "7.00", &read_dump)
        .expect("the firmware given stands");
    assert!(added.notes.iter().any(|n| n.contains("which no row")));
}
