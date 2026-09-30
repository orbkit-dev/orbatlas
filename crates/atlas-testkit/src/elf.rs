// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The smallest ELF64 x86-64 executable a loader accepts: a header, program headers, and the
//! segments. Section headers are optional, because the input sigprobe exists for has none that
//! matter, and `llvm-objdump -d` wants them.
//!
//! ps4-abi's probe-fixtures `elf`, the one copy for every crate above atlas-probe. atlas-probe may
//! not depend on this crate (decision-2) and keeps its own in `tests/support/elf.rs`;
//! `tests/probe_fixtures.rs` holds the two equal.

/// One loadable segment.
#[derive(Debug, Clone)]
pub struct Seg {
    pub vaddr: u64,
    pub data: Vec<u8>,
    /// Zero-filled bytes past `data`, as `.bss`.
    pub extra: u64,
    pub exec: bool,
    pub write: bool,
    /// `PT_LOAD` (1) for anything a loader maps; another type for `PT_DYNAMIC` and the like.
    pub p_type: u32,
}

impl Seg {
    pub fn text(vaddr: u64, data: Vec<u8>) -> Seg {
        Seg {
            vaddr,
            data,
            extra: 0,
            exec: true,
            write: false,
            p_type: 1,
        }
    }

    /// Writable data, as a segment of type `p_type`.
    pub fn data(vaddr: u64, data: Vec<u8>, p_type: u32) -> Seg {
        Seg {
            vaddr,
            data,
            extra: 0,
            exec: false,
            write: true,
            p_type,
        }
    }
}

const EHDR: u64 = 64;
const PHDR: u64 = 56;
const SHDR: u64 = 64;
const PAGE: u64 = 0x1000;

/// Lay the segments out one page each (or more), file offset congruent to vaddr modulo a page.
/// With `sections`, the first executable segment is also described as `.text`.
pub fn build(segs: &[Seg], sections: bool) -> Vec<u8> {
    let mut out = vec![0u8; PAGE as usize];
    let mut offsets = Vec::new();
    for s in segs {
        let off = align_up(out.len() as u64, PAGE) + (s.vaddr % PAGE);
        out.resize(off as usize, 0);
        offsets.push(off);
        out.extend_from_slice(&s.data);
    }

    // Section headers: null, .text, .shstrtab.
    let mut shoff = 0u64;
    let mut shnum = 0u16;
    let mut shstrndx = 0u16;
    if sections {
        let strtab = b"\0.text\0.shstrtab\0";
        let str_off = out.len() as u64;
        out.extend_from_slice(strtab);
        shoff = align_up(out.len() as u64, 8);
        out.resize(shoff as usize, 0);
        out.extend_from_slice(&[0u8; SHDR as usize]);
        let (i, t) = segs
            .iter()
            .enumerate()
            .find(|(_, s)| s.exec)
            .expect("a fixture with sections has an executable segment");
        shdr(
            &mut out,
            1,
            1,
            0x6,
            t.vaddr,
            offsets[i],
            t.data.len() as u64,
            16,
        );
        shdr(&mut out, 7, 3, 0, 0, str_off, strtab.len() as u64, 1);
        shnum = 3;
        shstrndx = 2;
    }

    // ELF header.
    let mut h = Vec::with_capacity(EHDR as usize);
    h.extend_from_slice(b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0");
    h.extend_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    h.extend_from_slice(&0x3eu16.to_le_bytes()); // EM_X86_64
    h.extend_from_slice(&1u32.to_le_bytes());
    h.extend_from_slice(&segs.first().map_or(0, |s| s.vaddr).to_le_bytes());
    h.extend_from_slice(&EHDR.to_le_bytes()); // e_phoff
    h.extend_from_slice(&shoff.to_le_bytes());
    h.extend_from_slice(&0u32.to_le_bytes());
    h.extend_from_slice(&(EHDR as u16).to_le_bytes());
    h.extend_from_slice(&(PHDR as u16).to_le_bytes());
    h.extend_from_slice(&(segs.len() as u16).to_le_bytes());
    h.extend_from_slice(&(SHDR as u16).to_le_bytes());
    h.extend_from_slice(&shnum.to_le_bytes());
    h.extend_from_slice(&shstrndx.to_le_bytes());
    out[..EHDR as usize].copy_from_slice(&h);

    // Program headers.
    assert!(EHDR + PHDR * segs.len() as u64 <= PAGE, "too many segments");
    for (i, s) in segs.iter().enumerate() {
        let flags = 4 | if s.write { 2 } else { 0 } | if s.exec { 1 } else { 0 };
        let mut p = Vec::with_capacity(PHDR as usize);
        p.extend_from_slice(&s.p_type.to_le_bytes());
        p.extend_from_slice(&(flags as u32).to_le_bytes());
        p.extend_from_slice(&offsets[i].to_le_bytes());
        p.extend_from_slice(&s.vaddr.to_le_bytes());
        p.extend_from_slice(&s.vaddr.to_le_bytes());
        p.extend_from_slice(&(s.data.len() as u64).to_le_bytes());
        p.extend_from_slice(&(s.data.len() as u64 + s.extra).to_le_bytes());
        p.extend_from_slice(&PAGE.to_le_bytes());
        let at = (EHDR + PHDR * i as u64) as usize;
        out[at..at + PHDR as usize].copy_from_slice(&p);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn shdr(
    out: &mut Vec<u8>,
    name: u32,
    ty: u32,
    flags: u64,
    addr: u64,
    off: u64,
    size: u64,
    align: u64,
) {
    out.extend_from_slice(&name.to_le_bytes());
    out.extend_from_slice(&ty.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&addr.to_le_bytes());
    out.extend_from_slice(&off.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // link
    out.extend_from_slice(&0u32.to_le_bytes()); // info
    out.extend_from_slice(&align.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes()); // entsize
}

fn align_up(v: u64, a: u64) -> u64 {
    v.div_ceil(a) * a
}
