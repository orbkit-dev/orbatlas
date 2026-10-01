// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Every hand-assembled fixture probed, and its answer compared with the one declared beside its
//! assembly. The expectations live in tests/support, which does not use this crate.

mod support;

use std::collections::BTreeMap;

use atlas_probe::{
    probe, Access, Arg, ArgClass, Arity, Evidence, FieldEvidence, Module, ProbeConfig,
};
use support::cases::{self, Class, Fixture, ADDR};

fn class_of(arg: &Arg) -> Class {
    match arg.class {
        ArgClass::Pointer => Class::Pointer,
        ArgClass::Int => Class::Int(arg.bits.expect("an Int has a width")),
        ArgClass::Float => Class::Float(arg.bits),
        ArgClass::Unknown => Class::Unknown(arg.bits),
    }
}

fn check(f: &Fixture) -> Result<(), String> {
    let module = Module::parse(&f.elf()).map_err(|e| e.to_string())?;
    let config = ProbeConfig {
        kernel_arity: f.kernel.iter().copied().collect::<BTreeMap<_, _>>(),
        ..ProbeConfig::default()
    };
    let sig = probe(&module, ADDR, &config).map_err(|e| e.to_string())?;
    let e = f.expect;

    let arity = match sig.arity {
        Arity::AtLeast(n) => Some(n),
        Arity::Unknown => None,
    };
    if arity != e.arity {
        return Err(format!("arity {arity:?}, expected {:?}\n{sig:#?}", e.arity));
    }

    // Observed integer arguments: exactly the declared ones. Implied ones carry only the ABI.
    let observed: Vec<(usize, Class)> = sig
        .ints
        .iter()
        .filter(|a| a.evidence != [Evidence::ImpliedByPosition])
        .map(|a| (a.index, class_of(a)))
        .collect();
    if observed != e.ints {
        return Err(format!(
            "ints {observed:?}, expected {:?}\n{sig:#?}",
            e.ints
        ));
    }
    for a in &sig.ints {
        if a.evidence.is_empty() {
            return Err(format!("argument {} carries no evidence", a.index));
        }
    }
    let floats: Vec<(usize, Class)> = sig.floats.iter().map(|a| (a.index, class_of(a))).collect();
    if floats != e.floats {
        return Err(format!(
            "floats {floats:?}, expected {:?}\n{sig:#?}",
            e.floats
        ));
    }

    let mut fields: Vec<(usize, i64, u8, bool)> = sig
        .fields
        .iter()
        .inspect(|f| assert_eq!(f.evidence, FieldEvidence::Observed))
        .map(|f| (f.arg, f.offset, f.width, f.access == Access::Write))
        .collect();
    let mut want: Vec<(usize, i64, u8, bool)> = e
        .fields
        .iter()
        .map(|f| (f.arg, f.offset, f.width, f.write))
        .collect();
    fields.sort();
    want.sort();
    if fields != want {
        return Err(format!("fields {fields:?}, expected {want:?}\n{sig:#?}"));
    }

    let sizes: Vec<(usize, u64, u8)> = sig
        .static_sizes
        .iter()
        .inspect(|s| assert_eq!(s.evidence, FieldEvidence::Static))
        .map(|s| (s.arg, s.size, s.width))
        .collect();
    if sizes != e.static_sizes {
        return Err(format!(
            "static sizes {sizes:?}, expected {:?}",
            e.static_sizes
        ));
    }
    Ok(())
}

#[test]
fn every_fixture_is_answered_as_declared() {
    let mut failures = Vec::new();
    for f in cases::all() {
        if let Err(why) = check(&f) {
            failures.push(format!("{} ({}): {why}", f.name, f.why));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n\n"));
}

/// The static prototype's answers, which must never come back (plan.md §2).
#[test]
fn the_prototypes_wrong_answers_do_not_come_back() {
    let arity = |name: &str| {
        let f = cases::all().into_iter().find(|f| f.name == name).unwrap();
        let module = Module::parse(&f.elf()).unwrap();
        let config = ProbeConfig {
            kernel_arity: f.kernel.iter().copied().collect(),
            ..ProbeConfig::default()
        };
        probe(&module, ADDR, &config).unwrap().arity
    };
    // sceKernelStat: 4 from a linear scan and 4 again bounded to the entry block.
    assert_ne!(arity("stat_thunk"), Arity::AtLeast(4));
    // Without the kernel's arity, a bare wrapper is unknown — never a count of arrivals.
    assert_eq!(arity("stat_thunk_no_kernel_table"), Arity::Unknown);
    // sceKernelDebugOutText: 1 once the scan was bounded.
    assert_ne!(arity("read_after_branch"), Arity::AtLeast(1));
    // sceKernelOpen: 6 from the unbounded scan.
    assert_ne!(arity("scratch_reuse"), Arity::AtLeast(6));
}

/// A function that reveals nothing reports Unknown, with no static guess filling the gap.
#[test]
fn a_function_that_reveals_nothing_is_unknown() {
    let f = cases::all()
        .into_iter()
        .find(|f| f.name == "reveals_nothing")
        .unwrap();
    let sig = probe(
        &Module::parse(&f.elf()).unwrap(),
        ADDR,
        &ProbeConfig::default(),
    )
    .unwrap();
    assert_eq!(sig.arity, Arity::Unknown);
    assert!(sig.ints.is_empty() && sig.floats.is_empty() && sig.fields.is_empty());
}

/// An out-parameter's writes bound its size; its reads do not.
#[test]
fn an_out_parameters_writes_bound_its_size() {
    let sig = |name: &str| {
        let f = cases::all().into_iter().find(|f| f.name == name).unwrap();
        probe(
            &Module::parse(&f.elf()).unwrap(),
            ADDR,
            &ProbeConfig::default(),
        )
        .unwrap()
    };
    assert_eq!(sig("out_param").written_extent(0), Some(0xd));
    assert_eq!(sig("struct_reads").written_extent(0), None);
    assert_eq!(sig("scratch_reuse").written_extent(1), Some(0x20));
    // An unrolled clear: every write zero, attributed to its own instruction, the extent its size.
    let wide = sig("wide_accesses");
    assert_eq!(wide.written_extent(0), Some(0x60));
    for f in wide.fields.iter().filter(|f| f.access == Access::Write) {
        assert_eq!(f.zero, Some(true), "{f:?}");
    }
    let ats: std::collections::BTreeSet<u64> = wide.fields.iter().map(|f| f.at).collect();
    assert_eq!(ats.len(), wide.fields.len(), "one access per instruction");
}

/// ps4-abi ABI-130: a read of a copy names the move that made it, and the width the argument was read at.
/// The control: a read of the register itself names no move.
#[test]
fn a_read_through_a_copy_names_the_move() {
    let sig = |name: &str| {
        let f = cases::all().into_iter().find(|f| f.name == name).unwrap();
        probe(
            &Module::parse(&f.elf()).unwrap(),
            ADDR,
            &ProbeConfig::default(),
        )
        .unwrap()
    };
    let read = |name: &str, index: usize| {
        sig(name)
            .ints
            .iter()
            .find(|a| a.index == index)
            .and_then(|a| {
                a.evidence.iter().find_map(|e| match *e {
                    Evidence::ReadAsOperand {
                        at,
                        bits,
                        copied_at,
                    } => Some((at, bits, copied_at)),
                    _ => None,
                })
            })
    };
    // mov r10, rcx (3 bytes) at ADDR, then imul r10, r10, 3.
    assert_eq!(read("copy_then_read", 3), Some((ADDR + 3, 64, Some(ADDR))));
    // sub rsp, 0x18 (4 bytes), mov eax, edi (2), then imul rax, rax, imm32: the argument's low 32 bits.
    assert_eq!(
        read("arithmetic_only", 0),
        Some((ADDR + 6, 32, Some(ADDR + 4)))
    );
    // test rdi, rdi at ADDR: its own register, no move.
    assert_eq!(read("read_after_branch", 0), Some((ADDR, 64, None)));
    assert_eq!(read("arithmetic_on_a_constant", 0), None);
}
