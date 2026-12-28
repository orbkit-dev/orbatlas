// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An application's function reads an imported global before its call. Found on a real image, where
//! every probed caller faulted in an unmapped vendor segment before reaching its call. The real
//! platform's `LoadSpec` is tested where it is defined, in atlas-image.

use atlas_elftest::imports::{self, *};
use atlas_probe::{
    probe, to_json, Access, Arity, End, Evidence, Inputs, LoadSpec, Module, ProbeConfig,
    RelocTable, TableBase,
};

/// A vendor layout nobody ships: types in the OS-specific ranges, chosen for this test.
const LAYOUT: Layout = Layout {
    slots: 0x6abc_0001,
    table: 0x6abc_0002,
    rela: 0x6abc_0003,
    relasz: 0x6abc_0004,
};

fn vendor_spec() -> LoadSpec {
    LoadSpec {
        extra_load_types: vec![LAYOUT.slots],
        relocation_tables: vec![RelocTable {
            addr_tag: LAYOUT.rela,
            size_tag: LAYOUT.relasz,
            base: TableBase::SegmentFile(LAYOUT.table),
        }],
    }
}

fn check_reaches_its_call(module: &Module) {
    assert_eq!(module.relocations.len(), 2);
    let sig = probe(module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.arity, Arity::AtLeast(1));
    assert!(matches!(
        sig.ints[0].evidence[..],
        [Evidence::MovedBeforeCall { position: 2, .. }]
    ));
    // The read through the import is observed and named, not taken as data.
    assert_eq!(sig.imports.len(), 1, "{sig:#?}");
    let u = &sig.imports[0];
    assert_eq!(
        (u.symbol, u.offset, u.width, u.access),
        (SYMBOL, 0, 8, Access::Read)
    );
    assert_eq!(sig.relocations.relative, 1);
    assert_eq!(sig.relocations.imports, 1);
    assert_eq!(sig.relocations.unapplied, 0);
    // The relocated local pointer was followed: the call reached the module's own callee.
    assert_eq!(sig.calls.len(), 1);
    let r = to_json(&sig, &Inputs::default());
    assert_eq!(r["imports"][0]["symbol"], SYMBOL);
    assert_eq!(r["relocations"]["relative"], 1);
    assert_eq!(r["calls"][0]["positions"][2]["arg"], 0);
}

#[test]
fn a_standard_elf_with_relocations_reaches_its_call() {
    check_reaches_its_call(&Module::parse(&imports::standard()).unwrap());
}

#[test]
fn a_vendor_layout_needs_its_load_spec_and_reaches_its_call_with_it() {
    let elf = imports::vendor(&LAYOUT);
    // As a standard ELF: the slots' segment is not mapped and nothing is relocated, so the first
    // read of the import's slot faults, as it did on the real image.
    let plain = Module::parse(&elf).unwrap();
    assert!(plain.relocations.is_empty());
    let sig = probe(&plain, TEXT, &ProbeConfig::default()).unwrap();
    assert!(
        matches!(sig.end, End::Fault { addr, access: Access::Read, .. } if addr == IMPORT_SLOT),
        "{:?}",
        sig.end
    );
    check_reaches_its_call(&Module::parse_with(&elf, &vendor_spec()).unwrap());
}

#[test]
fn a_call_through_an_import_is_observed_and_returns_its_placeholder() {
    use iced_x86::code_asm::*;
    // call [slot] where the slot holds an import: observed as a call of the symbol, and the run goes on.
    // arg0 is kept in a callee-saved register across the call, as compiled code must: after a call
    // `rdi` is the callee's to destroy (ps4-abi decision-7).
    let mut a = CodeAssembler::new(64).unwrap();
    a.push(rbx).unwrap();
    a.mov(rbx, rdi).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.mov(qword_ptr(rbx), rax).unwrap();
    a.pop(rbx).unwrap();
    a.ret().unwrap();
    let text = a.assemble(TEXT).unwrap();
    let mut rela = IMPORT_SLOT.to_le_bytes().to_vec();
    rela.extend_from_slice(&(((SYMBOL as u64) << 32) | 7).to_le_bytes()); // JUMP_SLOT
    rela.extend_from_slice(&0i64.to_le_bytes());
    let mut data = vec![0u8; 16];
    data.extend(rela);
    let mut dynamic = Vec::new();
    for (t, v) in [(23u64, DATA + 16), (2, 24), (0, 0)] {
        dynamic.extend_from_slice(&t.to_le_bytes());
        dynamic.extend_from_slice(&v.to_le_bytes());
    }
    use atlas_elftest::elf::{build, Seg};
    let elf = build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic, 2),
        ],
        false,
    );
    let sig = probe(&Module::parse(&elf).unwrap(), TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert!(sig
        .imports
        .iter()
        .any(|u| u.symbol == SYMBOL && u.access == Access::Execute));
    // What came back in rax is the import's placeholder, stored through arg0: the store is observed,
    // and the value is not mistaken for an argument.
    assert_eq!(sig.arity, Arity::AtLeast(1));
    assert!(sig.ints[0]
        .evidence
        .iter()
        .all(|e| !matches!(e, Evidence::Stored { .. })));
}

/// Execution that leaves the module — a PLT jumping through a slot no relocation filled — faults
/// with no module address, rather than the guest address wrapped below the load base.
#[test]
fn a_jump_out_of_the_module_faults_without_a_module_address() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    // Linked at zero, as SCE images are, so the module is moved up and the slot's link-time value
    // points below it, at nothing.
    let mut a = CodeAssembler::new(64).unwrap();
    let mut slot = a.create_label();
    a.jmp(qword_ptr(slot)).unwrap();
    a.set_label(&mut slot).unwrap();
    a.dq(&[0x7f_5050]).unwrap();
    let elf = build(&[Seg::text(0x1000, a.assemble(0x1000).unwrap())], false);
    let sig = probe(
        &Module::parse(&elf).unwrap(),
        0x1000,
        &ProbeConfig::default(),
    )
    .unwrap();
    assert_eq!(
        sig.end,
        End::Fault {
            addr: 0x7f_5050,
            access: Access::Execute,
            at: None
        }
    );
}

/// A PLT stub jumping to an import's placeholder while rax already holds a placeholder: x86jit
/// fetched the trap region's backing as zero bytes and ran `add [rax], al` across it, observed as
/// 25 000 reads and writes of one symbol until the budget ran out (orbsdk's eboot run on 997a9c3).
/// Execution entering a trap region must stop as an execute there.
#[test]
fn execution_entering_an_import_placeholder_is_an_execute_not_a_sled() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    let mut plt = a.create_label();
    a.sub(rsp, 8).unwrap();
    a.mov(rax, qword_ptr(IMPORT_SLOT)).unwrap(); // rax = a placeholder
    a.call(plt).unwrap();
    a.add(rsp, 8).unwrap();
    a.ret().unwrap();
    a.set_label(&mut plt).unwrap();
    a.jmp(qword_ptr(IMPORT_SLOT + 8)).unwrap();
    let text = a.assemble(TEXT).unwrap();
    let mut data = vec![0u8; 16];
    let rela_at = DATA + data.len() as u64;
    for (slot, r_type) in [(IMPORT_SLOT, 1u64), (IMPORT_SLOT + 8, 7)] {
        data.extend_from_slice(&slot.to_le_bytes());
        data.extend_from_slice(&(((SYMBOL as u64) << 32) | r_type).to_le_bytes());
        data.extend_from_slice(&0i64.to_le_bytes());
    }
    let mut dynamic = Vec::new();
    for (t, v) in [(7u64, rela_at), (8, 48), (0, 0)] {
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
    let sig = probe(&Module::parse(&elf).unwrap(), TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{:?}", sig.end);
    let execs = sig
        .imports
        .iter()
        .filter(|u| u.access == Access::Execute)
        .count();
    assert_eq!(execs, 1, "{:#?}", sig.imports);
    assert!(
        sig.imports.len() <= 2,
        "{} import accesses",
        sig.imports.len()
    );
}

/// An SCE-style caller: 0 means success. The value a call through an import returns decides the
/// arm, and the report names which one was used.
#[test]
fn the_import_return_value_picks_the_arm_and_the_report_says_which() {
    use atlas_elftest::elf::{build, Seg};
    use atlas_probe::ImportReturn;
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    let mut fail = a.create_label();
    a.push(rbx).unwrap();
    a.mov(rbx, rdi).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.test(eax, eax).unwrap();
    a.jne(fail).unwrap();
    a.mov(dword_ptr(rbx + 8), 1).unwrap(); // the success arm writes through arg0
    a.set_label(&mut fail).unwrap();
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
    let module = Module::parse(&elf).unwrap();
    let run = |import_return| {
        let config = ProbeConfig {
            import_return,
            ..ProbeConfig::default()
        };
        probe(&module, TEXT, &config).unwrap()
    };
    let failure = run(ImportReturn::Placeholder);
    assert!(failure.fields.is_empty(), "{:#?}", failure.fields);
    assert_eq!(
        to_json(&failure, &Inputs::default())["assumptions"]["import_call_returns"],
        "placeholder"
    );
    let success = run(ImportReturn::Zero);
    assert_eq!(success.fields.len(), 1);
    assert_eq!((success.fields[0].offset, success.fields[0].width), (8, 4));
    assert_eq!(
        to_json(&success, &Inputs::default())["assumptions"]["import_call_returns"],
        "zero"
    );
}

/// ps4-abi decision-7: after a call the probe emulates, the argument registers hold the clobber marker, as a
/// SysV callee may leave them. At the next call, a register the function reloaded is `set`, and one
/// it left alone is `clobbered` — the positive evidence a ceiling needs. Forwarding stays visible:
/// the reloaded argument is still recognised as the function's own.
#[test]
fn after_an_emulated_call_untouched_argument_registers_are_clobbered() {
    use atlas_elftest::elf::{build, Seg};
    use atlas_probe::poison;
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.push(rbx).unwrap();
    a.mov(rbx, rdi).unwrap(); // keep arg0 across the first call
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // first call: nothing clobbered yet
    a.mov(rdi, rbx).unwrap(); // forward arg0 again
    a.mov(esi, 7).unwrap(); // a constant second argument
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // second call: rdx..r9 untouched since the clobber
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
    let module = Module::parse(&elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.calls.len(), 2, "{:#?}", sig.calls);
    let (first, second) = (&sig.calls[0], &sig.calls[1]);
    assert_eq!(
        first.clobbered, [false; 6],
        "nothing is clobbered before any call"
    );
    assert_eq!(second.clobbered, [false, false, true, true, true, true]);
    // arg0 reloaded whole into its own register: not `set`, not clobbered, and carried — a
    // forward after a clobber is visible, which is what makes a later call's ceiling sound.
    assert!(!second.set[0] && !second.clobbered[0]);
    assert_eq!(second.carried[0].map(|(i, _)| i), Some(0));
    assert!(second.set[1], "the constant in rsi");
    assert_eq!(
        to_json(&sig, &Inputs::default())["calls"][1]["positions"][2]["clobbered"],
        true
    );
    assert_ne!(poison::clobbered(2), poison::int(2));

    // The control: with the modelling off, the second call looks like the first.
    let off = ProbeConfig {
        clobber_argument_registers: false,
        ..ProbeConfig::default()
    };
    let sig = probe(&module, TEXT, &off).unwrap();
    assert_eq!(sig.calls[1].clobbered, [false; 6]);
    assert_eq!(
        to_json(&sig, &Inputs::default())["assumptions"]["call_clobbers_argument_registers"],
        false
    );
}

/// ps4-abi ABI-38: the vector argument registers get the same marker after an emulated call. At the next
/// call, one the function set is not clobbered and the rest are, which is what a float ceiling
/// needs. And the registers left untouched until the first call are reported forwarded: the import
/// may have read them, so the run says nothing about them.
#[test]
fn after_an_emulated_call_untouched_vector_registers_are_clobbered() {
    use atlas_elftest::elf::{build, Seg};
    use atlas_probe::poison;
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.push(rbx).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // first call: nothing clobbered yet
    a.movq(xmm1, rbx).unwrap(); // a value set in xmm1 for the second call
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // second call: every other xmm untouched since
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
    let module = Module::parse(&elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    let (first, second) = (&sig.calls[0], &sig.calls[1]);
    assert_eq!(first.xmm_clobbered, [false; 8]);
    assert_eq!(
        second.xmm_clobbered,
        [true, false, true, true, true, true, true, true]
    );
    assert_eq!(
        to_json(&sig, &Inputs::default())["calls"][1]["xmm_clobbered"][1],
        false
    );
    assert!(sig.floats.is_empty(), "{:#?}", sig.floats);
    assert_eq!(sig.floats_forwarded, (0..8).collect::<Vec<_>>());
    assert_ne!(poison::clobbered_float(0), poison::float(0));

    // The control: with the modelling off, nothing is clobbered at the second call either.
    let off = ProbeConfig {
        clobber_argument_registers: false,
        ..ProbeConfig::default()
    };
    let sig = probe(&module, TEXT, &off).unwrap();
    assert_eq!(sig.calls[1].xmm_clobbered, [false; 8]);
}

/// ps4-abi ABI-41: at a call, a register holding an address of the stack is marked an address, and one
/// holding zero is marked zero; a small constant is neither.
#[test]
fn a_call_site_marks_the_addresses_and_the_zeros_it_passes() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.sub(rsp, 0x18).unwrap();
    a.lea(rdi, qword_ptr(rsp + 8)).unwrap();
    a.mov(esi, 5).unwrap();
    a.xor(edx, edx).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.add(rsp, 0x18).unwrap();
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
    let module = Module::parse(&elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    let call = &sig.calls[0];
    assert_eq!(call.address, [true, false, false, false, false, false]);
    assert_eq!(call.zero, [false, false, true, false, false, false]);
    let json = to_json(&sig, &Inputs::default());
    assert_eq!(json["calls"][0]["positions"][0]["address"], true);
    assert_eq!(json["calls"][0]["positions"][2]["zero"], true);
}

/// ps4-abi ABI-31, the callee side: reads above the return address before any write are stack arguments,
/// by eightbyte. The controls: the return address itself is no argument, and a slot the function
/// wrote first and then read is its own scratch.
#[test]
fn reads_above_the_return_address_are_stack_arguments() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.mov(rax, qword_ptr(rsp + 8)).unwrap(); // slot 0, 64 bits
    a.add(eax, dword_ptr(rsp + 16)).unwrap(); // slot 1, 32 bits
    a.mov(rcx, qword_ptr(rsp)).unwrap(); // the return address: no argument
    a.mov(qword_ptr(rsp + 32), rcx).unwrap(); // slot 3 written first...
    a.add(rax, qword_ptr(rsp + 32)).unwrap(); // ...so this read is scratch
    a.ret().unwrap();
    let elf = build(&[Seg::text(TEXT, a.assemble(TEXT).unwrap())], false);
    let module = Module::parse(&elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(
        sig.stack_reads,
        vec![(0, 64), (1, 32)],
        "{:#?}",
        sig.stack_reads
    );
    let json = to_json(&sig, &Inputs::default());
    assert_eq!(json["stack_args"][1]["offset"], 16);
}

/// ps4-abi ABI-31, the caller side: at a call, the eightbytes above rsp the caller wrote since its previous
/// call, pushes included. The control: a second call with nothing written since the first gives 0.
#[test]
fn a_call_site_counts_the_stack_it_wrote_since_the_last_call() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.sub(rsp, 0x18).unwrap();
    a.mov(qword_ptr(rsp + 8), 7).unwrap(); // the second eightbyte
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // stack_written 2
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // nothing written since: 0
    a.push(5).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap(); // a push: 1
    a.add(rsp, 0x20).unwrap();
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
    let module = Module::parse(&elf).unwrap();
    let config = ProbeConfig {
        trace_calls: true,
        ..ProbeConfig::default()
    };
    let sig = probe(&module, TEXT, &config).unwrap();
    let written: Vec<usize> = sig.calls.iter().map(|c| c.stack_written).collect();
    assert_eq!(written, vec![2, 0, 1], "{:#?}", sig.calls);
}

/// ps4-abi ABI-40: a method that calls through its object's vtable and tests a field before calling out,
/// as game code does. With reads through the object returning 0, the virtual call jumps to 0x10 and
/// the run ends there, short of the call. With reads returning a pointer to another probe region,
/// the virtual call is answered like an import's, the field reads non-zero, and the call is reached.
#[test]
fn a_call_behind_a_virtual_call_and_a_field_test_is_reached_only_with_the_plant() {
    use atlas_elftest::elf::{build, Seg};
    use atlas_probe::sandbox::Sandbox;
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    let mut skip = a.create_label();
    a.push(rbx).unwrap();
    a.mov(rbx, rdi).unwrap();
    a.mov(rax, qword_ptr(rdi)).unwrap(); // the vtable
    a.call(qword_ptr(rax + 0x10)).unwrap(); // a virtual call
    a.cmp(qword_ptr(rbx + 8), 0).unwrap(); // this->ready
    a.je(skip).unwrap();
    a.call(qword_ptr(IMPORT_SLOT)).unwrap();
    a.set_label(&mut skip).unwrap();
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
    let module = Module::parse(&elf).unwrap();
    let import_calls = |config: &ProbeConfig| {
        let sig = probe(&module, TEXT, config).unwrap();
        sig.imports
            .iter()
            .filter(|u| u.access == Access::Execute)
            .count()
    };
    // The control: the ordinary run does not reach the import.
    assert_eq!(0, import_calls(&ProbeConfig::default()));
    let planted = ProbeConfig {
        probe_read_value: Sandbox::probe_pointer(7),
        ..ProbeConfig::default()
    };
    assert_eq!(1, import_calls(&planted));
}

/// ps4-abi ABI-34: a function that reads the thread pointer at fs:0 and a field at fs:0x10 before using its
/// arguments runs on to them, and the value it returns from the thread block is marked the
/// thread's. The control: with no thread block, the same run faults at the first fs: read and
/// establishes nothing.
#[test]
fn a_thread_block_behind_fs_lets_a_run_reach_its_arguments() {
    use atlas_elftest::elf::{build, Seg};
    use iced_x86::code_asm::*;
    let mut a = CodeAssembler::new(64).unwrap();
    a.mov(rax, qword_ptr(0).fs()).unwrap();
    a.mov(rcx, qword_ptr(0x10).fs()).unwrap();
    a.mov(qword_ptr(rdi), rsi).unwrap();
    a.mov(rax, rcx).unwrap();
    a.ret().unwrap();
    let elf = build(&[Seg::text(TEXT, a.assemble(TEXT).unwrap())], false);
    let module = Module::parse(&elf).unwrap();
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.arity, Arity::AtLeast(2));
    assert!(sig.returns.iter().all(|r| r.thread), "{:#?}", sig.returns);
    assert_eq!(
        to_json(&sig, &Inputs::default())["returns"][0]["thread"],
        true
    );

    let off = ProbeConfig {
        thread_block: false,
        ..ProbeConfig::default()
    };
    let sig = probe(&module, TEXT, &off).unwrap();
    assert!(matches!(sig.end, End::Fault { .. }), "{:?}", sig.end);
    assert_eq!(sig.arity, Arity::Unknown);
}

/// A module whose text is `body`, with one relocation of `r_type` at `IMPORT_SLOT`, as a standard
/// ELF's `DT_RELA` names it.
fn one_relocation(body: impl Fn(&mut iced_x86::code_asm::CodeAssembler), r_type: u64) -> Module {
    use atlas_elftest::elf::{build, Seg};
    let mut a = iced_x86::code_asm::CodeAssembler::new(64).unwrap();
    body(&mut a);
    let text = a.assemble(TEXT).unwrap();
    let mut data = vec![0u8; 16];
    let rela_at = DATA + data.len() as u64;
    data.extend_from_slice(&IMPORT_SLOT.to_le_bytes());
    data.extend_from_slice(&(((SYMBOL as u64) << 32) | r_type).to_le_bytes());
    data.extend_from_slice(&0i64.to_le_bytes());
    let mut dynamic = Vec::new();
    for (t, v) in [(7u64, rela_at), (8, 24), (0, 0)] {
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

/// ps4-abi ABI-95: a run that reads the word of a relocation the sandbox did not apply (type 16,
/// `R_X86_64_DTPMOD64`) says so, by the word's module address, whether the function's own code read
/// it or a callee of its own that ran. The controls: the same read of a relocation that was applied,
/// and the unapplied word's address taken but never read, report nothing.
#[test]
fn a_run_that_reads_an_unapplied_relocations_word_says_which() {
    use iced_x86::code_asm::*;
    let read = |a: &mut CodeAssembler| {
        a.mov(rax, qword_ptr(IMPORT_SLOT)).unwrap();
        a.ret().unwrap();
    };
    let module = one_relocation(read, 16);
    assert_eq!(1, module.relocations.len());
    let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.relocations.unapplied, 1);
    assert_eq!(vec![IMPORT_SLOT], sig.unapplied_reads);
    assert_eq!(
        serde_json::json!([format!("{IMPORT_SLOT:#x}")]),
        to_json(&sig, &Inputs::default())["relocations"]["unapplied_read"]
    );

    // A callee of the module's own reads it.
    let in_callee = |a: &mut CodeAssembler| {
        let mut callee = a.create_label();
        a.sub(rsp, 8).unwrap();
        a.call(callee).unwrap();
        a.add(rsp, 8).unwrap();
        a.ret().unwrap();
        a.set_label(&mut callee).unwrap();
        a.mov(rcx, qword_ptr(IMPORT_SLOT)).unwrap();
        a.ret().unwrap();
    };
    let sig = probe(
        &one_relocation(in_callee, 16),
        TEXT,
        &ProbeConfig {
            trace_calls: true,
            ..ProbeConfig::default()
        },
    )
    .unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(vec![IMPORT_SLOT], sig.unapplied_reads);

    // The controls. Applied (R_X86_64_64): the same read reports nothing.
    let sig = probe(&one_relocation(read, 1), TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.relocations.unapplied, 0);
    assert!(sig.unapplied_reads.is_empty(), "{:?}", sig.unapplied_reads);
    // Its address taken, never read.
    let lea = |a: &mut CodeAssembler| {
        a.lea(rax, qword_ptr(IMPORT_SLOT)).unwrap();
        a.ret().unwrap();
    };
    let sig = probe(&one_relocation(lea, 16), TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(sig.relocations.unapplied, 1);
    assert!(sig.unapplied_reads.is_empty(), "{:?}", sig.unapplied_reads);
    assert_eq!(
        serde_json::json!([]),
        to_json(&sig, &Inputs::default())["relocations"]["unapplied_read"]
    );
}

/// `module` with the word at `IMPORT_SLOT` holding `value` in the file.
fn holding(mut module: Module, value: u64) -> Module {
    let seg = module
        .segments
        .iter_mut()
        .find(|s| s.contains(IMPORT_SLOT))
        .unwrap();
    let at = (IMPORT_SLOT - seg.vaddr) as usize;
    seg.data[at..at + 8].copy_from_slice(&value.to_le_bytes());
    module
}

/// atl-107.79: asked to, a run ends before the instruction that reads the word of a relocation the
/// sandbox does not apply, so what it saw is the same whatever the file has there: here the word
/// decides a branch, one arm of which uses a second argument. What came before the read is kept.
/// The controls: the same runs not asked to stop go on over the file's bytes, and their floors
/// differ; the same read of a word a relocation filled does not stop.
#[test]
fn a_run_asked_to_ends_before_it_reads_an_unapplied_word() {
    use iced_x86::code_asm::*;
    let branches = |a: &mut CodeAssembler| {
        let mut zero = a.create_label();
        a.mov(dword_ptr(rdi + 8), 1).unwrap();
        a.mov(rax, qword_ptr(IMPORT_SLOT)).unwrap();
        a.test(rax, rax).unwrap();
        a.je(zero).unwrap();
        a.mov(dword_ptr(rsi), 1).unwrap();
        a.set_label(&mut zero).unwrap();
        a.ret().unwrap();
    };
    let run = |r_type, value, stop_at_unapplied| {
        let config = ProbeConfig {
            stop_at_unapplied,
            ..ProbeConfig::default()
        };
        probe(
            &holding(one_relocation(branches, r_type), value),
            TEXT,
            &config,
        )
        .unwrap()
    };
    let read_at = TEXT + 7;
    let stopped = run(16, 0, true);
    assert_eq!(
        stopped.end,
        End::UnappliedRead {
            addr: read_at,
            word: Some(IMPORT_SLOT)
        },
        "{stopped:#?}"
    );
    assert_eq!(stopped.arity, Arity::AtLeast(1));
    assert_eq!(stopped.fields.len(), 1);
    assert!(stopped.returns.is_empty(), "{:?}", stopped.returns);
    assert_eq!(vec![IMPORT_SLOT], stopped.unapplied_reads);
    assert_eq!(
        serde_json::json!({"kind": "unapplied_relocation_read",
            "at": format!("{read_at:#x}"), "word": format!("{IMPORT_SLOT:#x}")}),
        to_json(&stopped, &Inputs::default())["end"]
    );
    assert_eq!(stopped, run(16, 7, true));

    // Not asked to: the file's bytes choose the arm.
    let (zero, seven) = (run(16, 0, false), run(16, 7, false));
    assert_eq!((&zero.end, &seven.end), (&End::Returned, &End::Returned));
    assert_eq!(
        (zero.arity, seven.arity),
        (Arity::AtLeast(1), Arity::AtLeast(2))
    );
    // A word a relocation filled (R_X86_64_64) is read.
    let applied = run(1, 0, true);
    assert_eq!(applied.end, End::Returned, "{applied:#?}");
    assert_eq!(applied.arity, Arity::AtLeast(2));
}

/// The two ways code reaches a thread-local variable by the word: a callee of its own that reads it
/// ends the run inside that call, and `lea rdi, [word]; call` through a pointer, the word's address
/// given to what the probe does not run, goes on and returns what came back.
#[test]
fn a_callees_read_of_an_unapplied_word_ends_the_run_and_its_address_passed_on_does_not() {
    use iced_x86::code_asm::*;
    let config = ProbeConfig {
        stop_at_unapplied: true,
        ..ProbeConfig::default()
    };
    let in_callee = |a: &mut CodeAssembler| {
        let mut callee = a.create_label();
        a.sub(rsp, 8).unwrap();
        a.call(callee).unwrap();
        a.mov(dword_ptr(rdi), eax).unwrap();
        a.add(rsp, 8).unwrap();
        a.ret().unwrap();
        a.set_label(&mut callee).unwrap();
        a.mov(rax, qword_ptr(IMPORT_SLOT)).unwrap();
        a.ret().unwrap();
    };
    let sig = probe(&one_relocation(in_callee, 16), TEXT, &config).unwrap();
    assert!(
        matches!(
            sig.end,
            End::UnappliedRead {
                word: Some(IMPORT_SLOT),
                ..
            }
        ),
        "{sig:#?}"
    );
    assert_eq!(sig.ended_in_call.map(|c| c.at), Some(TEXT + 4));
    assert_eq!(sig.arity, Arity::Unknown);

    let passed = |a: &mut CodeAssembler| {
        a.mov(rax, rdi).unwrap();
        a.lea(rdi, qword_ptr(IMPORT_SLOT)).unwrap();
        a.sub(rsp, 8).unwrap();
        a.call(rax).unwrap();
        a.add(rsp, 8).unwrap();
        a.ret().unwrap();
    };
    let sig = probe(&one_relocation(passed, 16), TEXT, &config).unwrap();
    assert_eq!(sig.end, End::Returned, "{sig:#?}");
    assert_eq!(sig.arity, Arity::AtLeast(1));
    assert!(sig.unapplied_reads.is_empty(), "{:?}", sig.unapplied_reads);
}

/// atl-107.79: every read that overlaps the word ends the run before it, by the addresses the
/// instruction reads: a part of the word, a vector around it, a string instruction going down or
/// further than any buffer, a bit string's byte outside the operand, through `fs`, and code there.
/// The controls: the same instructions reading right beside the word, or nothing, run on.
#[test]
fn every_read_that_overlaps_the_word_ends_the_run_and_one_beside_it_does_not() {
    use atlas_probe::sandbox::{LOW_MODULE_BIAS, THREAD_POINTER};
    use iced_x86::code_asm::*;
    const W: u64 = IMPORT_SLOT;
    // The module lies above the guard, so that its addresses are the guest's.
    const { assert!(TEXT >= 0x1_0000 && LOW_MODULE_BIAS > 0) };
    type Body = Box<dyn Fn(&mut CodeAssembler) -> Result<(), iced_x86::IcedError>>;
    // `count` elements from `from`, down where `down`.
    fn string(
        from: u64,
        count: u64,
        down: bool,
        op: fn(&mut CodeAssembler) -> Result<(), iced_x86::IcedError>,
    ) -> Body {
        Box::new(move |a| {
            a.lea(rdi, qword_ptr(rsp - 0x800))?;
            a.mov(rsi, from)?;
            a.mov(rcx, count)?;
            if down {
                a.std()?;
            }
            op(a)?;
            a.cld()
        })
    }
    // Bit `bit` of the bit string at `base`.
    fn bits(
        base: u64,
        bit: i64,
        op: fn(&mut CodeAssembler) -> Result<(), iced_x86::IcedError>,
    ) -> Body {
        Box::new(move |a| {
            a.mov(rdx, base)?;
            a.mov(rcx, bit as u64)?;
            op(a)
        })
    }
    let load = |at: u64| -> Body { Box::new(move |a| a.movzx(eax, byte_ptr(at))) };
    let dword = |at: u64| -> Body { Box::new(move |a| a.mov(eax, dword_ptr(at))) };
    let vector = |at: u64| -> Body { Box::new(move |a| a.movups(xmm0, xmmword_ptr(at))) };
    let thread = |at: u64| -> Body {
        Box::new(move |a| {
            a.mov(rcx, at.wrapping_sub(THREAD_POINTER))?;
            a.mov(eax, dword_ptr(rcx).fs())
        })
    };
    let ends: Vec<(&str, Body)> = vec![
        ("its last byte", load(W + 7)),
        ("its upper half", dword(W + 4)),
        ("across its start", dword(W - 1)),
        ("across its end", dword(W + 7)),
        ("a vector around it", vector(W - 8)),
        ("a vector that ends in it", vector(W - 15)),
        ("movsb down", string(W + 15, 16, true, |a| a.rep().movsb())),
        ("movsq down", string(W + 16, 3, true, |a| a.rep().movsq())),
        ("movsb up", string(W - 3, 4, false, |a| a.rep().movsb())),
        (
            "movsb of 2 MiB",
            string(W - 0x1f_0000, 0x20_0000, false, |a| a.rep().movsb()),
        ),
        ("lodsd", string(W - 3, 9, false, |a| a.lodsd())),
        (
            "bt past the operand",
            bits(W - 0x100, 0x800 + 63, |a| a.bt(qword_ptr(rdx), rcx)),
        ),
        (
            "bt before the operand",
            bits(W + 0x100, -0x800, |a| a.bt(qword_ptr(rdx), rcx)),
        ),
        (
            "bts by a 32-bit index",
            bits(W + 0x100, 0xffff_f800, |a| a.bts(dword_ptr(rdx), ecx)),
        ),
        (
            "btr by a 16-bit index",
            bits(W + 0x100, 0xf800, |a| a.btr(word_ptr(rdx), cx)),
        ),
        (
            "btc by a register",
            bits(W - 0x10, 0x80, |a| a.btc(dword_ptr(rdx), ecx)),
        ),
        ("through fs", thread(W + 4)),
        ("code there", Box::new(|a| a.jmp(W))),
    ];
    let runs_on: Vec<(&str, Body)> = vec![
        ("the byte after", load(W + 8)),
        ("the dword before", dword(W - 4)),
        ("the vector after", vector(W + 8)),
        (
            "movsb down to right after it",
            string(W + 15, 8, true, |a| a.rep().movsb()),
        ),
        ("movsb of nothing", string(W, 0, false, |a| a.rep().movsb())),
        (
            "one lodsd, whatever rcx says",
            string(W - 4, 9, false, |a| a.lodsd()),
        ),
        (
            "a bit after the word",
            bits(W, 64, |a| a.bt(qword_ptr(rdx), rcx)),
        ),
        (
            "a bit before the word",
            bits(W, -1, |a| a.bt(dword_ptr(rdx), ecx)),
        ),
        ("a register's bit", Box::new(|a| a.bt(rdx, rcx))),
        ("through fs, beside it", thread(W + 8)),
        ("its address", Box::new(|a| a.lea(rax, qword_ptr(W)))),
    ];
    let sig = |body: &Body| {
        let module = one_relocation(
            |a| {
                body(a).unwrap();
                a.ret().unwrap();
            },
            16,
        );
        let config = ProbeConfig {
            stop_at_unapplied: true,
            ..ProbeConfig::default()
        };
        probe(&module, TEXT, &config).unwrap()
    };
    for (what, body) in &ends {
        let sig = sig(body);
        assert!(
            matches!(sig.end, End::UnappliedRead { word: Some(W), .. }),
            "{what}: {:?}",
            sig.end
        );
        assert_eq!(sig.unapplied_reads, [W], "{what}");
    }
    for (what, body) in &runs_on {
        let sig = sig(body);
        assert!(
            !matches!(sig.end, End::UnappliedRead { .. }),
            "{what}: {:?}",
            sig.end
        );
        assert!(sig.unapplied_reads.is_empty(), "{what}");
    }
}

/// atl-107.79: an instruction whose reads are not known (`xrstor`, whose size the processor's state
/// gives) ends a run asked to stop, naming no word. The controls: in an image whose every
/// relocation was applied it is run as before, and not asked to stop the run reports no word read,
/// the engine not knowing the instruction.
#[test]
fn an_instruction_whose_reads_are_not_known_ends_the_run_only_in_an_image_with_such_a_word() {
    use iced_x86::code_asm::*;
    let body = |a: &mut CodeAssembler| {
        a.xrstor(ptr(rsp - 0x800)).unwrap();
        a.ret().unwrap();
    };
    let run = |r_type, stop_at_unapplied| {
        let config = ProbeConfig {
            stop_at_unapplied,
            ..ProbeConfig::default()
        };
        probe(&one_relocation(body, r_type), TEXT, &config).unwrap()
    };
    let stopped = run(16, true);
    assert_eq!(
        stopped.end,
        End::UnappliedRead {
            addr: TEXT,
            word: None
        }
    );
    assert_eq!(
        serde_json::Value::Null,
        to_json(&stopped, &Inputs::default())["end"]["word"]
    );
    let applied = run(1, true);
    assert!(
        matches!(applied.end, End::UnknownInstruction { .. }),
        "{applied:#?}"
    );
    assert_eq!(applied, run(1, false));
    let went_on = run(16, false);
    assert_eq!(went_on.end, applied.end);
    assert!(went_on.unapplied_reads.is_empty());
}

/// atl-107.79: the text an argument points at is not read out of the word: `lea rdi, [word]; call`,
/// as `__tls_get_addr` is called. The control: the same call with the text right after the word.
#[test]
fn an_arguments_text_is_not_read_out_of_the_word() {
    use iced_x86::code_asm::*;
    let text = |at: u64| {
        let module = one_relocation(
            |a: &mut CodeAssembler| {
                a.mov(rax, rdi).unwrap();
                a.lea(rdi, qword_ptr(at)).unwrap();
                a.sub(rsp, 8).unwrap();
                a.call(rax).unwrap();
                a.add(rsp, 8).unwrap();
                a.ret().unwrap();
            },
            16,
        );
        let mut module = holding(module, u64::from_le_bytes(*b"ab%d cd\0"));
        let seg = module
            .segments
            .iter_mut()
            .find(|s| s.contains(IMPORT_SLOT))
            .unwrap();
        let after = (IMPORT_SLOT - seg.vaddr) as usize + 8;
        seg.data[after..after + 8].copy_from_slice(b"ab%d cd\0");
        let sig = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
        assert_eq!(1, sig.calls.len(), "{sig:#?}");
        sig.calls[0].strings[0].clone()
    };
    assert_eq!(None, text(IMPORT_SLOT));
    assert_eq!(None, text(IMPORT_SLOT + 3));
    assert_eq!(Some("ab%d cd".to_string()), text(IMPORT_SLOT + 8));
}
