// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-66.2: an image's param block, read as a dump is told apart by it: a module param, else a
//! process param, each held to its magic and its size. Over ELF headers built here, holding nothing
//! but the block; a module's is read in atlas-app's tests/dump.rs over tiny.c's.

use atlas_image::sce::{param, Param, MODULE_PARAM_MAGIC, PROCESS_PARAM_MAGIC};

/// An ELF with one program header of `kind` mapping a block of `size` bytes, `magic` at +8, version
/// 5 at +0xc and two words after it.
fn image(kind: u32, size: u64, magic: u32) -> Vec<u8> {
    let mut b = vec![0u8; 0x100];
    b[..4].copy_from_slice(b"\x7fELF");
    b[0x20..0x28].copy_from_slice(&64u64.to_le_bytes());
    b[0x36..0x38].copy_from_slice(&56u16.to_le_bytes());
    b[0x38..0x3a].copy_from_slice(&1u16.to_le_bytes());
    b[64..68].copy_from_slice(&kind.to_le_bytes());
    b[72..80].copy_from_slice(&0xc0u64.to_le_bytes());
    b[96..104].copy_from_slice(&size.to_le_bytes());
    b[0xc0..0xc8].copy_from_slice(&size.to_le_bytes());
    b[0xc8..0xcc].copy_from_slice(&magic.to_le_bytes());
    b[0xcc..0xd0].copy_from_slice(&5u32.to_le_bytes());
    b[0xd0..0xd4].copy_from_slice(&0x1111_2222u32.to_le_bytes());
    b[0xd4..0xd8].copy_from_slice(&0x3333_4444u32.to_le_bytes());
    b
}

#[test]
fn a_process_param_is_read_by_its_magic_and_as_far_as_its_size() {
    assert_eq!(
        Some(Param {
            process: true,
            version: 5,
            words: vec![(0x10, 0x1111_2222), (0x14, 0x3333_4444)],
        }),
        param(&image(0x6100_0001, 0x20, PROCESS_PARAM_MAGIC))
    );
    // A block of 0x14 bytes holds the first word only.
    assert_eq!(
        Some(vec![(0x10, 0x1111_2222)]),
        param(&image(0x6100_0001, 0x14, PROCESS_PARAM_MAGIC)).map(|p| p.words)
    );
    // Controls: the module param's magic in a process param, a block too short, no such header.
    assert_eq!(None, param(&image(0x6100_0001, 0x20, MODULE_PARAM_MAGIC)));
    assert_eq!(None, param(&image(0x6100_0001, 0x10, PROCESS_PARAM_MAGIC)));
    assert_eq!(None, param(&image(0x6100_0010, 0x20, PROCESS_PARAM_MAGIC)));
    // A module param, by its own magic.
    let module = param(&image(0x6100_0002, 0x20, MODULE_PARAM_MAGIC)).expect("a module param");
    assert!(!module.process);
}
