// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An application-shaped caller: it reads an imported global through a relocated slot before its
//! call, which every caller of a libkernel import in a real eboot was measured to do (47 of 47).
//! Built as standard ELF, or with a vendor's layout the caller names, so the loader rules for each
//! are exercised without a vendor's file. No platform's constants live here: whoever knows a
//! platform's layout passes it in a [`Layout`].
//!
//! ps4-abi's probe-fixtures `imports`; atlas-probe's own copy (`tests/support/imports.rs`) is held
//! equal to this one by `tests/probe_fixtures.rs`.

use iced_x86::code_asm::*;
use iced_x86::BlockEncoderOptions;

use crate::elf::{build, Seg};

pub const TEXT: u64 = 0x40_1000;
pub const DATA: u64 = 0x40_2000;
/// The slot the imported symbol's address is written into.
pub const IMPORT_SLOT: u64 = DATA;
/// The slot holding a pointer to a function in this module, by `R_X86_64_RELATIVE`.
pub const LOCAL_SLOT: u64 = DATA + 8;
/// The symbol index the import relocation names.
pub const SYMBOL: u32 = 2537;

/// A vendor's layout: the slots in a segment of type `slots`, which a standard loader does not map,
/// and the RELA table in a segment of type `table`, which the dynamic tags `rela` and `relasz` name
/// by file offset within it.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub slots: u32,
    pub table: u32,
    pub rela: u64,
    pub relasz: u64,
}

/// `fn(a)`: loads the import's slot, reads through it, moves `a` to `rdx`, puts 4 in `rdi`, and
/// calls a function of its own through a relocated pointer.
pub fn code() -> (Vec<u8>, u64) {
    let mut a = CodeAssembler::new(64).expect("64-bit assembler");
    let mut callee = a.create_label();
    let asm = |a: &mut CodeAssembler, callee: &mut CodeLabel| -> Result<(), IcedError> {
        a.push(rbp)?;
        a.mov(rbp, rsp)?;
        a.mov(rbx, qword_ptr(IMPORT_SLOT))?;
        a.mov(rax, qword_ptr(rbx))?;
        a.mov(rdx, rdi)?;
        a.mov(edi, 4)?;
        a.call(qword_ptr(LOCAL_SLOT))?;
        a.pop(rbp)?;
        a.ret()?;
        a.set_label(callee)?;
        a.ret()
    };
    asm(&mut a, &mut callee).expect("assembles");
    let result = a
        .assemble_options(TEXT, BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS)
        .expect("assembles");
    let callee_ip = result.label_ip(&callee).expect("callee placed");
    (result.inner.code_buffer, callee_ip)
}

fn rela(offset: u64, symbol: u32, r_type: u32, addend: i64) -> Vec<u8> {
    let mut e = offset.to_le_bytes().to_vec();
    e.extend_from_slice(&(((symbol as u64) << 32) | r_type as u64).to_le_bytes());
    e.extend_from_slice(&addend.to_le_bytes());
    e
}

fn table(callee: u64) -> Vec<u8> {
    let mut t = rela(IMPORT_SLOT, SYMBOL, 1, 0); // R_X86_64_64
    t.extend(rela(LOCAL_SLOT, 0, 8, callee as i64)); // R_X86_64_RELATIVE
    t
}

fn dynamic(entries: &[(u64, u64)]) -> Vec<u8> {
    let mut d = Vec::new();
    for (t, v) in entries.iter().chain(&[(0, 0)]) {
        d.extend_from_slice(&t.to_le_bytes());
        d.extend_from_slice(&v.to_le_bytes());
    }
    d
}

/// Standard ELF: slots and the RELA table in one `PT_LOAD`, `DT_RELA` as a virtual address.
pub fn standard() -> Vec<u8> {
    let (text, callee) = code();
    let mut data = vec![0u8; 16];
    let rela_at = DATA + data.len() as u64;
    let t = table(callee);
    let size = t.len() as u64;
    data.extend(t);
    build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, data, 1),
            Seg::data(0x40_4000, dynamic(&[(7, rela_at), (8, size)]), 2),
        ],
        false,
    )
}

/// The same code in `layout`.
pub fn vendor(layout: &Layout) -> Vec<u8> {
    let (text, callee) = code();
    let t = table(callee);
    let size = t.len() as u64;
    build(
        &[
            Seg::text(TEXT, text),
            Seg::data(DATA, vec![0u8; 16], layout.slots),
            Seg::data(0x40_5000, t, layout.table),
            Seg::data(
                0x40_4000,
                dynamic(&[(layout.rela, 0), (layout.relasz, size)]),
                2,
            ),
        ],
        false,
    )
}
