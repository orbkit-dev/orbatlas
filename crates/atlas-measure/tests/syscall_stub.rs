// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The number of a syscall stub from a function's bytes (ATL-68). The bytes are built here by hand,
//! in the one shape every stub of PS5 7.00's and PS4 11.00's libkernel has (ATL-66.4: mov rax,
//! imm32; mov r10, rcx; syscall); no console's byte is in this file. Every rule is held on several
//! inputs, each with a control: the same bytes with one thing changed are no stub.

use atlas_measure::syscall_stub::{syscall_stub, STUB_LEN};

const MOV_RAX: [u8; 3] = [0x48, 0xc7, 0xc0];
const MOV_R10_RCX: [u8; 3] = [0x49, 0x89, 0xca];
const SYSCALL: [u8; 2] = [0x0f, 0x05];
/// jb +1; ret: what follows most stubs, and is not read.
const JB_RET: [u8; 3] = [0x72, 0x01, 0xc3];

/// The twelve bytes of a stub loading `imm`.
fn stub(imm: u32) -> Vec<u8> {
    let mut b = MOV_RAX.to_vec();
    b.extend_from_slice(&imm.to_le_bytes());
    b.extend_from_slice(&MOV_R10_RCX);
    b.extend_from_slice(&SYSCALL);
    b
}

/// A stub loading `imm` and what follows it.
fn stub_then(imm: u32, rest: &[u8]) -> Vec<u8> {
    let mut b = stub(imm);
    b.extend_from_slice(rest);
    b
}

#[test]
fn a_stub_is_twelve_bytes() {
    assert_eq!(STUB_LEN, 12);
    assert_eq!(stub(1).len(), STUB_LEN);
}

#[test]
fn a_stub_gives_its_number() {
    for n in [1u32, 4, 5, 0x3b, 0x154, 0x1c6, 0x2d8] {
        assert_eq!(syscall_stub(&stub(n)), Some(n), "{n:#x}");
    }
    // Control: the bytes of no stub give nothing.
    assert_eq!(syscall_stub(&[0x55, 0x48, 0x89, 0xe5, 0x5d, 0xc3]), None);
}

#[test]
fn every_number_in_the_surveyed_range_is_read() {
    for n in 0x1..=0x2d8u32 {
        assert_eq!(syscall_stub(&stub_then(n, &JB_RET)), Some(n), "{n:#x}");
    }
}

#[test]
fn the_immediate_is_little_endian() {
    // 0x0201: a big-endian read would give 0x0102_0000.
    let b = [
        MOV_RAX.as_slice(),
        &[0x01, 0x02, 0, 0],
        &MOV_R10_RCX,
        &SYSCALL,
    ]
    .concat();
    assert_eq!(syscall_stub(&b), Some(0x0201));
    let b = [
        MOV_RAX.as_slice(),
        &[0xd8, 0x02, 0, 0],
        &MOV_R10_RCX,
        &SYSCALL,
    ]
    .concat();
    assert_eq!(syscall_stub(&b), Some(0x2d8));
    let b = [
        MOV_RAX.as_slice(),
        &[0x78, 0x56, 0x34, 0x12],
        &MOV_R10_RCX,
        &SYSCALL,
    ]
    .concat();
    assert_eq!(syscall_stub(&b), Some(0x1234_5678));
}

#[test]
fn zero_and_the_largest_positive_immediate_are_numbers() {
    assert_eq!(syscall_stub(&stub(0)), Some(0));
    assert_eq!(syscall_stub(&stub(0x7fff_ffff)), Some(0x7fff_ffff));
    assert_eq!(syscall_stub(&stub(0x10000)), Some(0x10000));
}

#[test]
fn a_negative_rax_is_no_number() {
    // mov rax, imm32 sign-extends: these put a negative value in rax.
    for n in [
        0x8000_0000u32,
        0x8000_0001,
        0xffff_fffe,
        0xffff_ffff,
        0xdead_beef,
    ] {
        assert_eq!(syscall_stub(&stub(n)), None, "{n:#x}");
    }
    // Control: one below the sign bit still is.
    assert_eq!(syscall_stub(&stub(0x7fff_ffff)), Some(0x7fff_ffff));
}

#[test]
fn what_follows_the_stub_is_not_read() {
    for rest in [
        &JB_RET[..],
        &[0x72, 0x0d, 0x89, 0x07, 0x89, 0x57, 0x04],
        &[0x72, 0x02, 0xff, 0xe6],
        &[0xc3, 0xcc, 0xcc],
        &[0x41, 0x5c, 0x5b],
        &[0x0f, 0x05],
        &[0x00; 64],
        &[0xff; 5],
    ] {
        assert_eq!(
            syscall_stub(&stub_then(0x14, rest)),
            Some(0x14),
            "{rest:02x?}"
        );
    }
    // A second stub after the first: the first one's number.
    assert_eq!(syscall_stub(&stub_then(7, &stub(9))), Some(7));
}

#[test]
fn fewer_than_twelve_bytes_are_no_stub() {
    let whole = stub(0x14);
    for len in 0..STUB_LEN {
        assert_eq!(syscall_stub(&whole[..len]), None, "{len} bytes");
    }
    // Control: all twelve are.
    assert_eq!(syscall_stub(&whole), Some(0x14));
}

#[test]
fn any_fixed_byte_changed_is_no_stub() {
    let whole = stub_then(0x14, &JB_RET);
    // The eight fixed bytes: 0..3 and 7..12; 3..7 is the immediate.
    for at in (0..3).chain(7..12) {
        for delta in [1u8, 0x10, 0x80, 0xff] {
            let mut b = whole.clone();
            b[at] = b[at].wrapping_add(delta);
            assert_eq!(
                syscall_stub(&b),
                None,
                "byte {at} changed to {:#04x}",
                b[at]
            );
        }
    }
    // Control: unchanged, it is a stub.
    assert_eq!(syscall_stub(&whole), Some(0x14));
}

#[test]
fn other_encodings_of_the_three_instructions_are_no_stub() {
    // mov eax, imm32 (b8): it zero-extends to rax, but no stub of the survey has it.
    let b = [&[0xb8, 0x14, 0, 0, 0][..], &MOV_R10_RCX, &SYSCALL].concat();
    assert_eq!(syscall_stub(&b), None);
    // mov r10, rcx as 4c 8b d1.
    let b = [
        MOV_RAX.as_slice(),
        &[0x14, 0, 0, 0],
        &[0x4c, 0x8b, 0xd1],
        &SYSCALL,
    ]
    .concat();
    assert_eq!(syscall_stub(&b), None);
    // mov rax, imm64 (48 b8 imm64).
    let b = [
        &[0x48, 0xb8, 0x14, 0, 0, 0, 0, 0, 0, 0][..],
        &MOV_R10_RCX,
        &SYSCALL,
    ]
    .concat();
    assert_eq!(syscall_stub(&b), None);
    // Control: the encoding the survey saw.
    assert_eq!(syscall_stub(&stub(0x14)), Some(0x14));
}

#[test]
fn another_register_or_instruction_is_no_stub() {
    // mov rcx, imm32 (48 c7 c1) and mov r8, imm32 (49 c7 c0).
    for head in [[0x48, 0xc7, 0xc1], [0x49, 0xc7, 0xc0], [0x48, 0xc7, 0xc2]] {
        let b = [head.as_slice(), &[0x14, 0, 0, 0], &MOV_R10_RCX, &SYSCALL].concat();
        assert_eq!(syscall_stub(&b), None, "{head:02x?}");
    }
    // mov r10, rdx (49 89 d2) and mov r9, rcx (49 89 c9).
    for mov in [[0x49, 0x89, 0xd2], [0x49, 0x89, 0xc9]] {
        let b = [MOV_RAX.as_slice(), &[0x14, 0, 0, 0], &mov, &SYSCALL].concat();
        assert_eq!(syscall_stub(&b), None, "{mov:02x?}");
    }
    // sysenter (0f 34) and int 0x80 (cd 80) in place of syscall.
    for trap in [[0x0f, 0x34], [0xcd, 0x80]] {
        let b = [MOV_RAX.as_slice(), &[0x14, 0, 0, 0], &MOV_R10_RCX, &trap].concat();
        assert_eq!(syscall_stub(&b), None, "{trap:02x?}");
    }
    // Control.
    assert_eq!(syscall_stub(&stub(0x14)), Some(0x14));
}

#[test]
fn the_instructions_in_another_order_are_no_stub() {
    let b = [
        MOV_R10_RCX.as_slice(),
        MOV_RAX.as_slice(),
        &[0x14, 0, 0, 0],
        &SYSCALL,
    ]
    .concat();
    assert_eq!(syscall_stub(&b), None);
    let b = [MOV_RAX.as_slice(), &[0x14, 0, 0, 0], &SYSCALL, &MOV_R10_RCX].concat();
    assert_eq!(syscall_stub(&b), None);
    // Control.
    assert_eq!(syscall_stub(&stub(0x14)), Some(0x14));
}

#[test]
fn a_stub_that_does_not_start_the_code_is_none() {
    // A push, a nop, a pop rsi (as before one libkernel_sys stub), an endbr64: the code does not
    // start with the stub.
    for head in [
        &[0x55][..],
        &[0x90],
        &[0x5e],
        &[0xf3, 0x0f, 0x1e, 0xfa],
        &[0x66, 0x90],
    ] {
        let b = [head, stub_then(0x42, &JB_RET).as_slice()].concat();
        assert_eq!(syscall_stub(&b), None, "{head:02x?}");
    }
    // A stub somewhere inside a function.
    let mut b = vec![0x48, 0x83, 0xec, 0x08];
    b.extend(stub(0x42));
    b.extend_from_slice(&[0x48, 0x83, 0xc4, 0x08, 0xc3]);
    assert_eq!(syscall_stub(&b), None);
    // Control: the stub alone.
    assert_eq!(syscall_stub(&stub_then(0x42, &JB_RET)), Some(0x42));
}

#[test]
fn a_constant_holding_the_bytes_is_no_stub() {
    // movabs rax, imm64 whose immediate holds c7 c0 ...: the same bytes, one byte later.
    let b = [
        &[0x48, 0xb8][..],
        &[0xc7, 0xc0, 0xa1, 0x01, 0, 0],
        &[0x0f, 0x05],
    ]
    .concat();
    assert_eq!(syscall_stub(&b), None);
    let b = [&[0x48][..], stub(0x1a1).as_slice()].concat();
    assert_eq!(syscall_stub(&b), None);
}
