// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.74: iced-x86 takes an instruction's length as the difference of the low 32 bits of two
//! pointers, which wraps, rightly, where the instruction's bytes lie across a 4 GiB address. The
//! root Cargo.toml turns its overflow checks off, so a test build reads such code as a release
//! build does, where it panicked.

use iced_x86::{Code, Decoder, DecoderOptions};

const FOUR_GIB: usize = 1 << 32;
/// The most bytes a case puts on one side of the address.
const SIDE: usize = 16;
const IP: u64 = 0x1000;

/// What the decoder answers for the one instruction at the start of `code`: its code, its length,
/// where the next one starts, the address it reads, and where its constants are.
fn decoded(code: &[u8]) -> (Code, usize, u64, u64, [usize; 2]) {
    let mut decoder = Decoder::with_ip(64, code, IP, DecoderOptions::NONE);
    let insn = decoder.decode();
    let at = decoder.get_constant_offsets(&insn);
    assert_eq!(decoder.position(), insn.len());
    (
        insn.code(),
        insn.len(),
        insn.next_ip(),
        insn.memory_displacement64(),
        [at.displacement_offset(), at.immediate_offset()],
    )
}

/// The difference of the low 32 bits of the addresses where `code` ends and starts, by the
/// decoder's own subtraction, in a crate that keeps its overflow checks.
fn low_length(code: &[u8]) -> u32 {
    let ends = code.as_ptr_range();
    ends.end as u32 - ends.start as u32
}

#[test]
fn an_instruction_across_a_4_gib_address_has_its_length() {
    // Longer than 4 GiB, so one such address lies in it wherever it is, with SIDE bytes or more on
    // each side. It is zeroed by the system on first use, so only the pages written take memory.
    let mut space = vec![0u8; FOUR_GIB + 2 * SIDE];
    let start = space.as_ptr() as usize;
    let boundary = (start + SIDE).next_multiple_of(FOUR_GIB) - start;
    assert!((SIDE..=space.len() - SIDE).contains(&boundary));

    // The bytes, their code and the length of the instruction they are.
    let cases: [(&[u8], Code); 4] = [
        // mov rax, 0x8877665544332211
        (
            &[0x48, 0xb8, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88],
            Code::Mov_r64_imm64,
        ),
        // mov dword ptr [rip + 0x20], 1: the address read follows from the length.
        (
            &[0xc7, 0x05, 0x20, 0, 0, 0, 1, 0, 0, 0],
            Code::Mov_rm32_imm32,
        ),
        // Two bytes of no instruction, and one cut short: their length is taken in a second place.
        (&[0x66, 0x06], Code::INVALID),
        (&[0x48, 0xb8, 0x11, 0x22], Code::INVALID),
    ];
    for (bytes, code) in cases {
        let elsewhere = decoded(bytes);
        assert_eq!((elsewhere.0, elsewhere.1), (code, bytes.len()));
        // `before` bytes of it below the address. At 0 it only starts there; at its whole length it
        // ends there, and the low half of its end is 0, so that wraps too.
        for before in 0..=bytes.len() {
            let from = boundary - before;
            let placed = &mut space[from..from + bytes.len()];
            placed.copy_from_slice(bytes);
            assert_eq!(decoded(placed), elsewhere, "{bytes:x?}, {before} below");
            // Control: the place is across the address, since the same subtraction overflows here,
            // where the checks are on.
            if cfg!(debug_assertions) {
                let checked =
                    std::panic::catch_unwind(|| low_length(&space[from..][..bytes.len()]));
                assert_eq!(checked.is_err(), before > 0, "{bytes:x?}, {before} below");
            }
        }
    }
}
