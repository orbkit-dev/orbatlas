// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-100: a call records whether a call the probe emulated returned before it in the run, apart
//! from the clobber marker, which a function that writes every argument register again removes.

mod support;

use atlas_probe::{probe, End, Module, ProbeConfig};
use support::imports::*;

/// Calls the import, writes all six argument registers, and calls it again.
fn module() -> Module {
    module_with(&|a| a.call(qword_ptr(IMPORT_SLOT)))
}

use iced_x86::code_asm::*;

/// `first`, then all six argument registers written, then a call of the import.
fn module_with(first: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> Module {
    use support::elf::{build, Seg};
    let mut a = CodeAssembler::new(64).unwrap();
    a.push(rbx).unwrap();
    first(&mut a).unwrap();
    a.mov(edi, 1).unwrap();
    a.mov(esi, 2).unwrap();
    a.mov(edx, 3).unwrap();
    a.mov(ecx, 4).unwrap();
    a.mov(r8d, 5).unwrap();
    a.mov(r9d, 6).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.pop(rbx).unwrap();
    a.ret().unwrap();
    let text = a.assemble(TEXT).unwrap();
    let mut data = vec![0u8; 16];
    data.extend_from_slice(&IMPORT_SLOT.to_le_bytes());
    data.extend_from_slice(&(((SYMBOL as u64) << 32) | 7).to_le_bytes());
    data.extend_from_slice(&0i64.to_le_bytes());
    let mut dynamic = Vec::new();
    for (t, v) in [(23u64, DATA + 16), (2, 24), (0, 0)] {
        dynamic.extend_from_slice(&t.to_le_bytes());
        dynamic.extend_from_slice(&v.to_le_bytes());
    }
    let elf = build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic, 2),
        ],
        false,
    );
    Module::parse(&elf).unwrap()
}

#[test]
fn a_call_after_an_emulated_one_says_so_though_nothing_is_clobbered() {
    let module = module();
    for clobber in [true, false] {
        let config = ProbeConfig {
            clobber_argument_registers: clobber,
            ..ProbeConfig::default()
        };
        let sig = probe(&module, TEXT, &config).unwrap();
        assert_eq!(sig.end, End::Returned, "{sig:#?}");
        assert_eq!(sig.calls.len(), 2, "{:#?}", sig.calls);
        let (first, second) = (&sig.calls[0], &sig.calls[1]);
        // The control: the first call, before anything was emulated.
        assert!(!first.after_emulated);
        assert!(second.after_emulated, "clobber modelling {clobber}");
        // Every register written again: the clobber set says nothing at the second call.
        assert_eq!(second.clobbered, [false; 6]);
        assert_eq!(first.clobbered, second.clobbered);
    }
}

/// ps4-abi ABI-111: only a call the probe answered by returning counts, as the field's doc says. A value a
/// probe read answered steers the function too, and is not counted: the call after it is not
/// `after_emulated`. The control is the import call in the same place, which is.
#[test]
fn a_read_the_probe_answered_is_not_an_emulated_call() {
    let read = probe(
        &module_with(&|a| a.mov(rax, qword_ptr(rdi))),
        TEXT,
        &ProbeConfig::default(),
    )
    .unwrap();
    assert_eq!(read.end, End::Returned, "{read:#?}");
    assert_eq!(read.calls.len(), 1, "{:#?}", read.calls);
    assert!(!read.calls[0].after_emulated);
    assert!(!read.fields.is_empty(), "the read was answered: {read:#?}");

    let called = probe(&module(), TEXT, &ProbeConfig::default()).unwrap();
    assert!(called.calls[1].after_emulated);
}
