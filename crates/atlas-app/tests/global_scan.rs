// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-107.67: how far a loop goes over a global, from synthetic instructions only. Each loop the
//! walk accepts is paired with one a byte or two away that establishes no size.

use atlas_app::global_scan::{scan, Scan};

const START: u64 = 0x1000;
const GLOBAL: u64 = 0x8000;

/// `lea rcx,[rip + to]` at `at`.
fn lea(at: u64, to: u64) -> Vec<u8> {
    let mut bytes = vec![0x48, 0x8d, 0x0d];
    let from = i32::try_from(to as i64 - (at + 7) as i64).unwrap();
    bytes.extend_from_slice(&from.to_le_bytes());
    bytes
}

/// A search for `edi` in `turns` entries of 0x20 bytes, `compare` its first comparison of an
/// entry: `cmp [rcx+rax], edi`, three bytes.
fn search(turns: u8, compare: [u8; 3]) -> Vec<u8> {
    let mut code = lea(START, GLOBAL);
    // xor eax,eax; jmp to the comparison
    code.extend_from_slice(&[0x31, 0xc0, 0xeb, 0x0c]);
    // add rax,0x20; cmp rax,turns*0x20; je to the end
    code.extend_from_slice(&[0x48, 0x83, 0xc0, 0x20, 0x48, 0x3d]);
    code.extend_from_slice(&(u32::from(turns) * 0x20).to_le_bytes());
    code.extend_from_slice(&[0x74, 0x0b]);
    code.extend_from_slice(&compare);
    // jne to the add; mov eax,1; ret; xor eax,eax; ret
    code.extend_from_slice(&[0x75, 0xef]);
    code.extend_from_slice(&[0xb8, 1, 0, 0, 0, 0xc3, 0x31, 0xc0, 0xc3]);
    code
}

const CMP_EDI: [u8; 3] = [0x39, 0x3c, 0x01];

#[test]
fn a_search_to_a_constant_end_gives_the_bytes_it_goes_over() {
    let code = search(5, CMP_EDI);
    let found = scan(&code, START, GLOBAL).expect("a loop");
    assert_eq!(
        found,
        Scan {
            function: START,
            at: START + 0x17,
            turns: 5,
            step: 0x20,
            reaches: 4 * 0x20 + 4,
        }
    );
    // Controls: the constant decides it, and another address is not this global's.
    assert_eq!(scan(&search(7, CMP_EDI), START, GLOBAL).unwrap().turns, 7);
    assert_eq!(scan(&code, START, GLOBAL + 0x20), None);
    // `mov rcx,[g]` for the lea: a pointer's bytes are not the global's.
    let mut pointer = code.clone();
    pointer[1] = 0x8b;
    assert_eq!(scan(&pointer, START, GLOBAL), None);
}

#[test]
fn an_end_in_a_register_or_a_terminator_in_the_data_is_no_size() {
    let code = search(5, CMP_EDI);
    // `cmp rax,rsi` for the constant.
    let mut unknown = code.clone();
    unknown[0x0f..0x15].copy_from_slice(&[0x48, 0x39, 0xf0, 0x90, 0x90, 0x90]);
    assert_eq!(scan(&unknown, START, GLOBAL), None);
    // `cmp byte [rcx+rax],0`, left where an entry is 0: `je` out, `jmp` back.
    let sentinel = |compare: &[u8]| {
        let mut code = lea(START, GLOBAL);
        code.extend_from_slice(&[0x31, 0xc0]);
        // the comparison; je to the end; add rax,0x20; cmp rax,0xa0; jne back; ret
        let top = code.len();
        code.extend_from_slice(compare);
        code.extend_from_slice(&[0x74, 0x0c, 0x48, 0x83, 0xc0, 0x20]);
        code.extend_from_slice(&[0x48, 0x3d, 0xa0, 0, 0, 0]);
        let back = top as i64 - (code.len() as i64 + 2);
        code.extend_from_slice(&[0x75, back as i8 as u8, 0xc3]);
        code
    };
    assert_eq!(
        scan(&sentinel(&[0x80, 0x3c, 0x01, 0x00]), START, GLOBAL),
        None
    );
    // The control: the same loop, left where an entry is what the caller asks for.
    let asked = scan(&sentinel(&[0x40, 0x38, 0x3c, 0x01]), START, GLOBAL).expect("a loop");
    assert_eq!((asked.turns, asked.step, asked.reaches), (5, 0x20, 0x81));
}

#[test]
fn a_pointer_that_moves_with_a_count_beside_it_is_followed() {
    // lea rcx,[g]; xor eax,eax; cmp [rcx],edi; je +13; inc rax; add rcx,0x10; cmp rax,6; jne -18
    let moving = |start: &[u8]| {
        let mut code = lea(START, GLOBAL);
        code.extend_from_slice(start);
        code.extend_from_slice(&[
            0x31, 0xc0, 0x39, 0x39, 0x74, 0x0d, 0x48, 0xff, 0xc0, 0x48, 0x83, 0xc1, 0x10, 0x48,
            0x83, 0xf8, 0x06, 0x75, 0xef, 0xc3,
        ]);
        code
    };
    let found = scan(&moving(&[]), START, GLOBAL).expect("a loop");
    assert_eq!((found.turns, found.step, found.reaches), (6, 0x10, 0x54));
    // Controls: begun 8 bytes in, or 8 before, the address may be a neighbour's.
    assert_eq!(scan(&moving(&[0x48, 0x83, 0xc1, 8]), START, GLOBAL), None);
    assert_eq!(scan(&moving(&[0x48, 0x83, 0xe9, 8]), START, GLOBAL), None);
}

#[test]
fn a_call_loses_the_registers_it_may_write() {
    // lea rcx,[g]; xor eax,eax; call next; mov edx,[rcx+rax]; add rax,8; cmp rax,0x40; jne; ret
    let with = |call: &[u8]| {
        let mut code = lea(START, GLOBAL);
        code.extend_from_slice(&[0x31, 0xc0]);
        code.extend_from_slice(call);
        code.extend_from_slice(&[
            0x8b, 0x14, 0x01, 0x48, 0x83, 0xc0, 8, 0x48, 0x83, 0xf8, 0x40, 0x75, 0xf3, 0xc3,
        ]);
        code
    };
    assert_eq!(scan(&with(&[0xe8, 0, 0, 0, 0]), START, GLOBAL), None);
    let found = scan(&with(&[0x90; 5]), START, GLOBAL).expect("the control: no call");
    assert_eq!((found.turns, found.step), (8, 8));
}

/// lea rcx,[g]; xor eax,eax; `body`, which goes round to itself by a jne to its first byte.
fn round(body: &[u8]) -> Vec<u8> {
    let mut code = lea(START, GLOBAL);
    code.extend_from_slice(&[0x31, 0xc0]);
    code.extend_from_slice(body);
    let back = -(body.len() as i64 + 2);
    code.extend_from_slice(&[0x75, back as i8 as u8, 0xc3]);
    code
}

/// mov edx,[rcx+rax*4]; and inc rax; cmp rax,64.
const READ: [u8; 3] = [0x8b, 0x14, 0x81];
const COUNT: [u8; 7] = [0x48, 0xff, 0xc0, 0x48, 0x83, 0xf8, 0x40];

#[test]
fn two_paths_to_one_access_are_no_loop_over_it() {
    // lea rcx,[g]; test edi,edi; je +7; mov eax,1; jmp +5; mov eax,2; mov edx,[rcx+rax*8]; ret,
    // and the same with 0 for 1: the offsets are evenly spaced and are of no loop.
    for first in [0, 1] {
        let mut code = lea(START, GLOBAL);
        code.extend_from_slice(&[0x85, 0xff, 0x74, 0x07, 0xb8, first, 0, 0, 0, 0xeb, 0x05]);
        code.extend_from_slice(&[0xb8, first + 1, 0, 0, 0, 0x8b, 0x14, 0xc1, 0xc3]);
        assert_eq!(scan(&code, START, GLOBAL), None);
    }
    // Nor are they in a loop entered with either, which ends at a constant.
    let entered = |second: u8| {
        let mut code = lea(START, GLOBAL);
        code.extend_from_slice(&[0x31, 0xc0, 0x85, 0xff, 0x74, 0x05]);
        code.extend_from_slice(&[0xb8, second, 0, 0, 0]);
        code.extend_from_slice(&READ);
        code.extend_from_slice(&COUNT);
        code.extend_from_slice(&[0x75, 0xf4, 0xc3]);
        scan(&code, START, GLOBAL)
    };
    assert_eq!(entered(8), None);
    // The control: both paths enter it with 0.
    let found = entered(0).expect("a loop");
    assert_eq!((found.turns, found.step, found.reaches), (64, 4, 0x100));
}

#[test]
fn an_access_a_turn_may_go_round_is_no_size() {
    let found = scan(&round(&[&READ[..], &COUNT].concat()), START, GLOBAL).expect("the control");
    assert_eq!((found.turns, found.step, found.reaches), (64, 4, 0x100));
    // cmp rax,rsi; jae over the read: for i < 64, if i < n.
    let guarded = [&[0x48, 0x39, 0xf0, 0x73, 0x03][..], &READ, &COUNT].concat();
    assert_eq!(scan(&round(&guarded), START, GLOBAL), None);
    // test edi,edi; je over the read: a branch on what no count is in.
    let asked = [&[0x85, 0xff, 0x74, 0x03][..], &READ, &COUNT].concat();
    assert_eq!(scan(&round(&asked), START, GLOBAL), None);
    // The control: the same branch over a nop, the read after it.
    let beside = [
        &[0x85, 0xff, 0x74, 0x03, 0x0f, 0x1f, 0x00][..],
        &READ,
        &COUNT,
    ]
    .concat();
    assert!(scan(&round(&beside), START, GLOBAL).is_some());
}

#[test]
fn a_loop_other_data_can_end_is_no_size() {
    // `compare`; je to the ret, 12 bytes on; the read; the count.
    let ended = |compare: &[u8]| {
        let body = [compare, &[0x74, 0x0c], &READ, &COUNT].concat();
        scan(&round(&body), START, GLOBAL)
    };
    // cmp dword [rsi+rax*4],0: a zero in another table; cmp edx,[rsi+rax*4]; test edi,edi.
    assert_eq!(ended(&[0x83, 0x3c, 0x86, 0x00]), None);
    assert_eq!(ended(&[0x3b, 0x14, 0x86]), None);
    assert_eq!(ended(&[0x85, 0xff]), None);
    // The control: the global's own entry equal to what the caller asks for.
    assert!(ended(&[0x39, 0x3c, 0x81]).is_some());
}

#[test]
fn an_access_below_the_global_means_no_extent() {
    // The loop from the global's first byte, and mov edx,[rcx+at] before it.
    let beside = |at: u8| {
        let mut code = lea(START, GLOBAL);
        code.extend_from_slice(&[0x8b, 0x51, at, 0x31, 0xc0]);
        code.extend_from_slice(&READ);
        code.extend_from_slice(&COUNT);
        code.extend_from_slice(&[0x75, 0xf4, 0xc3]);
        scan(&code, START, GLOBAL)
    };
    assert_eq!(beside(0xf8), None);
    // The control: the same read 8 bytes above.
    assert_eq!(beside(8).expect("a loop").turns, 64);
}

#[test]
fn a_function_with_a_switch_is_not_followed() {
    let mut code = round(&[&READ[..], &COUNT].concat());
    assert!(scan(&code, START, GLOBAL).is_some());
    // jmp rax for the ret: where it leads is not seen, nor what enters the loop there.
    code.pop();
    code.extend_from_slice(&[0xff, 0xe0]);
    assert_eq!(scan(&code, START, GLOBAL), None);
}
