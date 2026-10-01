// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-101's review findings, each with its control: an access far from its pointer, a segment
//! claiming more memory than exists, an immediate compared at its width, and the clobber after a
//! call into a planted value.

mod support;

use atlas_probe::{
    probe, Access, Arity, FieldCarried, Module, ModuleError, ProbeConfig, Signature,
};
use iced_x86::code_asm::*;
use support::elf::{build, Seg};

const TEXT: u64 = 0x40_1000;

fn assembled(body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> Module {
    let mut a = CodeAssembler::new(64).unwrap();
    body(&mut a).unwrap();
    Module::parse(&build(&[Seg::text(TEXT, a.assemble(TEXT).unwrap())], false)).unwrap()
}

fn probed(body: impl Fn(&mut CodeAssembler) -> Result<(), IcedError>) -> Signature {
    probe(&assembled(body), TEXT, &ProbeConfig::default()).unwrap()
}

fn fields(sig: &Signature) -> Vec<(usize, i64, Access)> {
    sig.fields
        .iter()
        .map(|f| (f.arg, f.offset, f.access))
        .collect()
}

/// 9 MB past the first argument's pointer is inside the second argument's probe region. By the
/// address alone it was credited to the second argument and raised the floor to 2; it is nobody's.
#[test]
fn an_access_beyond_half_a_region_raises_no_floor() {
    let sig = probed(|a| {
        a.mov(eax, dword_ptr(rdi))?;
        a.mov(eax, dword_ptr(rdi + 0x90_0000))?;
        a.ret()
    });
    assert_eq!(sig.arity, Arity::AtLeast(1), "{sig:#?}");
    assert_eq!(fields(&sig), [(0, 0, Access::Read)]);
}

/// The controls: the same address reached from the second argument's own pointer is its field, and
/// a pointer derived near the first's still credits the first.
#[test]
fn an_access_from_its_own_or_a_derived_pointer_is_credited() {
    let sig = probed(|a| {
        a.mov(eax, dword_ptr(rdi))?;
        a.mov(eax, dword_ptr(rsi))?;
        a.mov(eax, dword_ptr(rsi - 0x70_0000))?;
        a.ret()
    });
    assert_eq!(sig.arity, Arity::AtLeast(2), "{sig:#?}");
    assert_eq!(
        fields(&sig),
        [
            (0, 0, Access::Read),
            (1, 0, Access::Read),
            (1, -0x70_0000, Access::Read)
        ]
    );
    let sig = probed(|a| {
        a.lea(rax, qword_ptr(rdi + 0x10))?;
        a.mov(ecx, dword_ptr(rax + 8))?;
        a.mov(edx, dword_ptr(rcx + rdi))?;
        a.ret()
    });
    assert_eq!(
        fields(&sig),
        [(0, 0x18, Access::Read), (0, 0, Access::Read)],
        "{sig:#?}"
    );
}

/// The sixth argument's far access lands in a region no argument owns; it was already dropped
/// there, so the check is that nothing else but its own field is reported.
#[test]
fn an_access_past_the_last_arguments_region_is_no_argument_and_no_panic() {
    let sig = probed(|a| {
        a.mov(rax, qword_ptr(r9))?;
        a.mov(rax, qword_ptr(r9 + 0x90_0000))?;
        a.ret()
    });
    assert_eq!(fields(&sig), [(5, 0, Access::Read)]);
}

/// A value a far load put in an argument register is no argument's field at the call; a near one's
/// is (the control).
#[test]
fn a_far_load_carried_to_a_call_is_no_field() {
    let carried = |disp: i64| -> Option<FieldCarried> {
        let sig = probed(|a| {
            let mut callee = a.create_label();
            a.mov(rax, qword_ptr(rdi))?;
            a.mov(rsi, qword_ptr(rdi + disp))?;
            a.call(callee)?;
            a.ret()?;
            a.set_label(&mut callee)?;
            a.ret()
        });
        sig.calls.first().expect("a call").fields[1]
    };
    assert_eq!(carried(0x90_0000), None);
    let near = carried(8).expect("the field");
    assert_eq!((near.arg, near.offset, near.width), (0, 8, 8));
}

fn with_bss(extra: u64, rela_size: u64) -> Vec<u8> {
    let mut data = Seg::data(0x40_4000, vec![0u8; 16], 1);
    data.extra = extra;
    let mut dynamic = Vec::new();
    for (t, v) in [(7u64, 0x40_4000u64), (8, rela_size), (0, 0)] {
        dynamic.extend_from_slice(&t.to_le_bytes());
        dynamic.extend_from_slice(&v.to_le_bytes());
    }
    build(
        &[
            Seg::text(TEXT, vec![0xc3]),
            data,
            Seg::data(0x40_2000, dynamic, 2),
        ],
        false,
    )
}

/// A `p_memsz` of a terabyte, with `DT_RELA` naming a table inside it, used to abort on the
/// allocation. It is a typed error. The control: the same image with a page of `.bss` parses, and
/// its table is read out of the zero fill.
#[test]
fn a_segment_larger_than_any_address_space_is_a_typed_error() {
    let huge = 1u64 << 40;
    assert_eq!(
        Module::parse(&with_bss(huge, huge)).unwrap_err(),
        ModuleError::SegmentTooLarge {
            vaddr: 0x40_4000,
            memsz: huge + 16
        }
    );
    let fine = Module::parse(&with_bss(0x1000, 48)).unwrap();
    assert_eq!(fine.relocations.len(), 2);
    // And a table running past its segment's end is refused as such.
    assert_eq!(
        Module::parse(&with_bss(0x1000, 0x2000)).unwrap_err(),
        ModuleError::RelocationsOutOfRange { tag: 7 }
    );
}

/// `cmp byte [rdi], 0x90`: the size compared is 0x90, not the immediate sign-extended to
/// 2^64 - 112. The controls: a positive immediate, and a 32-bit -1, which is 0xffff_ffff at its
/// width.
#[test]
fn a_compared_immediate_is_zero_extended_at_its_width() {
    let size = |body: &dyn Fn(&mut CodeAssembler) -> Result<(), IcedError>| {
        let sig = probed(|a| {
            body(a)?;
            a.ret()
        });
        let s = sig.static_sizes.first().expect("a size check");
        (s.size, s.width)
    };
    assert_eq!(size(&|a| a.cmp(byte_ptr(rdi), 0x90u32 as i32)), (0x90, 1));
    assert_eq!(size(&|a| a.cmp(byte_ptr(rdi), 0x10)), (0x10, 1));
    assert_eq!(size(&|a| a.cmp(dword_ptr(rdi), -1)), (0xffff_ffff, 4));
    assert_eq!(
        size(&|a| a.cmp(word_ptr(rdi), 0x8000u32 as i32)),
        (0x8000, 2)
    );
}

/// A called planted value returns as if the callee ran, and a SysV callee may overwrite every
/// argument register (ps4-abi decision-7): the second argument's register, returned afterwards, is not the
/// second argument. The control: with the clobber off, it is, and the floor is 2.
#[test]
fn a_call_into_a_planted_value_clobbers_like_any_other() {
    let module = assembled(|a| {
        a.call(rdi)?;
        a.mov(rax, rsi)?;
        a.ret()
    });
    let on = probe(&module, TEXT, &ProbeConfig::default()).unwrap();
    assert_eq!(on.arity, Arity::AtLeast(1), "{on:#?}");
    let off = ProbeConfig {
        clobber_argument_registers: false,
        ..ProbeConfig::default()
    };
    assert_eq!(probe(&module, TEXT, &off).unwrap().arity, Arity::AtLeast(2));
}
