// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-125: a planted argument the function stores into memory whose address it then passes to a
//! syscall or a call is used, and recorded as such under its own evidence, never as a use in a
//! register. Every function is assembled here, so what reaches where is known by construction; each
//! control takes one part away — the pointer, the value, the function's own store, the contiguity
//! of the object — and the use must go with it.

mod support;

use atlas_probe::{
    probe, to_json, ArgClass, Arity, End, Evidence, Inputs, Module, ProbeConfig, Receiver,
};
use iced_x86::code_asm::*;
use support::elf::{build, Seg};
use support::imports::{DATA, IMPORT_SLOT, SYMBOL, TEXT};

const NANOSLEEP: u64 = 240;

/// A module whose one import slot, at [`IMPORT_SLOT`], is relocated to [`SYMBOL`].
fn elf(text: Vec<u8>) -> Vec<u8> {
    let mut data = vec![0u8; 16];
    data.extend_from_slice(&IMPORT_SLOT.to_le_bytes());
    data.extend_from_slice(&(((SYMBOL as u64) << 32) | 7).to_le_bytes());
    data.extend_from_slice(&0i64.to_le_bytes());
    let mut dynamic = Vec::new();
    for (t, v) in [(23u64, DATA + 16), (2, 24), (0, 0)] {
        dynamic.extend_from_slice(&t.to_le_bytes());
        dynamic.extend_from_slice(&v.to_le_bytes());
    }
    build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic, 2),
        ],
        false,
    )
}

fn assemble(body: impl FnOnce(&mut CodeAssembler)) -> Vec<u8> {
    let mut a = CodeAssembler::new(64).unwrap();
    body(&mut a);
    elf(a.assemble(TEXT).unwrap())
}

fn run(module: &[u8]) -> atlas_probe::Signature {
    let module = Module::parse(module).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    sig
}

/// What a sleep does: the low 32 bits of `edi`, moved through another register, stored whole into
/// the first eightbyte of a 16-byte object on the stack, zero into the second, and the object's
/// address passed in `rdi`. `store_arg` false stores 5 instead; `pass` is the offset from `rsp` the
/// pointer is given at.
fn sleep_like(a: &mut CodeAssembler, store_arg: bool, pass: i32, via: Via) {
    a.push(rbx).unwrap();
    a.sub(rsp, 0x40).unwrap();
    a.mov(ebx, edi).unwrap();
    if store_arg {
        a.mov(eax, ebx).unwrap();
        a.mov(qword_ptr(rsp), rax).unwrap();
    } else {
        a.mov(qword_ptr(rsp), 5i32).unwrap();
    }
    a.mov(qword_ptr(rsp + 8), 0i32).unwrap();
    a.lea(rdi, qword_ptr(rsp + pass)).unwrap();
    a.xor(esi, esi).unwrap();
    match via {
        Via::Syscall => {
            a.mov(eax, NANOSLEEP as i32).unwrap();
            a.syscall().unwrap();
        }
        Via::Import => {
            a.call(qword_ptr(IMPORT_SLOT)).unwrap();
        }
    }
    a.add(rsp, 0x40).unwrap();
    a.pop(rbx).unwrap();
    a.xor(eax, eax).unwrap();
    a.ret().unwrap();
}

#[derive(Clone, Copy)]
enum Via {
    Syscall,
    Import,
}

fn through_memory(sig: &atlas_probe::Signature, index: usize) -> Vec<Evidence> {
    sig.ints
        .get(index)
        .map(|a| {
            a.evidence
                .iter()
                .copied()
                .filter(|e| matches!(e, Evidence::StoredAndPassed { .. }))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_value_stored_and_passed_to_a_syscall_is_used_with_its_offset_and_receiver() {
    let sig = run(&assemble(|a| sleep_like(a, true, 0, Via::Syscall)));
    // No kernel table: the syscall alone would establish nothing (ps4-abi decision-4, sigprobe's decision-1).
    assert_eq!(sig.arity, Arity::AtLeast(1), "{sig:#?}");
    let e = through_memory(&sig, 0);
    assert_eq!(e.len(), 1, "{sig:#?}");
    let Evidence::StoredAndPassed {
        offset,
        position,
        bits,
        to,
        ..
    } = e[0]
    else {
        unreachable!()
    };
    assert_eq!((offset, position, bits), (0, 0, 32));
    assert!(
        matches!(to, Receiver::Syscall { nr: NANOSLEEP, .. }),
        "{to:?}"
    );
    // Its own evidence, and no other: no width, no class, nothing in a register.
    assert_eq!(sig.ints[0].evidence.len(), 1, "{sig:#?}");
    assert_eq!(sig.ints[0].class, ArgClass::Unknown);
    assert_eq!(sig.ints[0].bits, None);
    let r = to_json(&sig, &Inputs::default());
    let ev = &r["ints"][0]["evidence"][0];
    assert_eq!(ev["kind"], "stored_and_passed");
    assert_eq!(ev["offset"], 0);
    assert_eq!(ev["position"], 0);
    assert_eq!(ev["bits"], 32);
    assert_eq!(ev["to"]["syscall"], NANOSLEEP);
    assert_eq!(r["ints"][0]["observed"], true);
}

#[test]
fn a_value_stored_and_passed_to_an_import_is_used() {
    let sig = run(&assemble(|a| sleep_like(a, true, 0, Via::Import)));
    assert_eq!(sig.arity, Arity::AtLeast(1), "{sig:#?}");
    let e = through_memory(&sig, 0);
    assert_eq!(e.len(), 1, "{sig:#?}");
    assert!(
        matches!(
            e[0],
            Evidence::StoredAndPassed {
                offset: 0,
                position: 0,
                bits: 32,
                to: Receiver::Call { target: None, .. },
                ..
            }
        ),
        "{:?}",
        e[0]
    );
}

#[test]
fn an_offset_inside_the_object_is_reported() {
    // An eightbyte of zero at the pointer, then the second argument's low 32 bits: offset 8.
    let sig = run(&assemble(|a| {
        a.sub(rsp, 0x40).unwrap();
        a.mov(qword_ptr(rsp + 8), 0i32).unwrap();
        a.mov(dword_ptr(rsp + 0x10), esi).unwrap();
        a.lea(rdi, qword_ptr(rsp + 8)).unwrap();
        a.mov(eax, NANOSLEEP as i32).unwrap();
        a.syscall().unwrap();
        a.add(rsp, 0x40).unwrap();
        a.ret().unwrap();
    }));
    assert_eq!(sig.arity, Arity::AtLeast(2), "{sig:#?}");
    assert!(
        matches!(
            through_memory(&sig, 1)[..],
            [Evidence::StoredAndPassed {
                offset: 8,
                position: 0,
                bits: 32,
                ..
            }]
        ),
        "{sig:#?}"
    );
}

#[test]
fn control_the_store_not_passed_on_is_no_use() {
    // The object is built, but the pointer passed is past it: nothing the function wrote is there.
    let sig = run(&assemble(|a| sleep_like(a, true, 0x20, Via::Syscall)));
    assert_eq!(sig.arity, Arity::Unknown, "{sig:#?}");
    let sig = run(&assemble(|a| sleep_like(a, true, 0x20, Via::Import)));
    assert_eq!(sig.arity, Arity::Unknown, "{sig:#?}");
}

#[test]
fn control_a_different_value_stored_is_no_use() {
    let sig = run(&assemble(|a| sleep_like(a, false, 0, Via::Syscall)));
    assert_eq!(sig.arity, Arity::Unknown, "{sig:#?}");
    let sig = run(&assemble(|a| sleep_like(a, false, 0, Via::Import)));
    assert_eq!(sig.arity, Arity::Unknown, "{sig:#?}");
}

#[test]
fn control_a_store_beyond_a_gap_in_the_object_is_no_use() {
    // Two eightbytes written from the pointer, then eight nobody wrote, then the argument: a spill
    // further up the frame, not a field of what was passed.
    let build = |gap: bool| {
        assemble(move |a| {
            a.sub(rsp, 0x40).unwrap();
            a.mov(qword_ptr(rsp), 0i32).unwrap();
            a.mov(qword_ptr(rsp + 8), 0i32).unwrap();
            if !gap {
                a.mov(qword_ptr(rsp + 0x10), 0i32).unwrap();
            }
            a.mov(qword_ptr(rsp + 0x18), rdi).unwrap();
            a.mov(rdi, rsp).unwrap();
            a.mov(eax, NANOSLEEP as i32).unwrap();
            a.syscall().unwrap();
            a.add(rsp, 0x40).unwrap();
            a.ret().unwrap();
        })
    };
    let sig = run(&build(true));
    assert_eq!(sig.arity, Arity::Unknown, "{sig:#?}");
    // Without the gap the same store is inside the object, and is found.
    let sig = run(&build(false));
    assert!(
        matches!(
            through_memory(&sig, 0)[..],
            [Evidence::StoredAndPassed {
                offset: 0x18,
                bits: 64,
                ..
            }]
        ),
        "{sig:#?}"
    );
}

#[test]
fn control_a_store_by_a_callee_is_not_the_functions() {
    // The function hands its callee rdi untouched and a pointer to its frame; the callee stores the
    // value and issues the syscall. The function never read rdi, so nothing is its use.
    let build = |own: bool| {
        let mut a = CodeAssembler::new(64).unwrap();
        let mut helper = a.create_label();
        a.sub(rsp, 0x28).unwrap();
        a.mov(qword_ptr(rsp + 8), 0i32).unwrap();
        if own {
            a.mov(qword_ptr(rsp), rdi).unwrap();
        }
        a.mov(rsi, rsp).unwrap();
        a.call(helper).unwrap();
        a.add(rsp, 0x28).unwrap();
        a.ret().unwrap();
        a.set_label(&mut helper).unwrap();
        if !own {
            a.mov(qword_ptr(rsi), rdi).unwrap();
        }
        a.mov(rdi, rsi).unwrap();
        a.mov(eax, NANOSLEEP as i32).unwrap();
        a.syscall().unwrap();
        a.ret().unwrap();
        elf(a.assemble(TEXT).unwrap())
    };
    let sig = run(&build(false));
    assert!(through_memory(&sig, 0).is_empty(), "{sig:#?}");
    assert_eq!(sig.arity, Arity::Unknown, "{sig:#?}");
    // The function's own store instead: found at the call (position 1) and at the callee's syscall.
    let sig = run(&build(true));
    let e = through_memory(&sig, 0);
    assert!(
        e.iter().any(|e| matches!(
            e,
            Evidence::StoredAndPassed {
                offset: 0,
                position: 1,
                bits: 64,
                to: Receiver::Call {
                    target: Some(_),
                    ..
                },
                ..
            }
        )),
        "{sig:#?}"
    );
    assert!(
        e.iter().any(|e| matches!(
            e,
            Evidence::StoredAndPassed {
                position: 0,
                to: Receiver::Syscall { nr: NANOSLEEP, .. },
                ..
            }
        )),
        "{sig:#?}"
    );
}
