// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An ELF read through its program headers, which is all a loader reads.
//!
//! Section headers are never consulted: the modules this exists for carry none that matter, and a
//! function's bytes are wherever a `PT_LOAD` segment puts them.

use std::fmt;

use object::elf::{
    FileHeader64, ProgramHeader64, PF_W, PF_X, PT_DYNAMIC, PT_LOAD, R_X86_64_64, R_X86_64_GLOB_DAT,
    R_X86_64_JUMP_SLOT, R_X86_64_RELATIVE,
};
use object::read::elf::{FileHeader, ProgramHeader};
use object::{Endian, Endianness};

/// The largest size in memory a segment may claim: the sandbox's whole address space, which no
/// segment larger could be placed in. A header claiming more is malformed, and is refused before
/// anything is allocated for it.
pub const MAX_SEGMENT: u64 = crate::sandbox::SPACE;

/// One `PT_LOAD` segment: the bytes a loader would place at `vaddr`.
#[derive(Debug, Clone)]
pub struct Segment {
    pub vaddr: u64,
    /// Size in memory. Bytes past `data.len()` are zero-filled, as a loader leaves them.
    pub memsz: u64,
    pub data: Vec<u8>,
    pub executable: bool,
    pub writable: bool,
}

impl Segment {
    pub fn contains(&self, addr: u64) -> bool {
        addr >= self.vaddr && addr - self.vaddr < self.memsz
    }
}

/// An ELF64 x86-64 image, as its loadable segments and the relocations a loader would apply.
#[derive(Debug, Clone)]
pub struct Module {
    pub segments: Vec<Segment>,
    pub relocations: Vec<Reloc>,
}

/// One relocation, by what applying it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocKind {
    /// `R_X86_64_RELATIVE`: the load base plus `addend`. Needs nothing but the image.
    Relative { addend: i64 },
    /// `R_X86_64_64`, `GLOB_DAT`, `JUMP_SLOT`: the address of symbol `symbol`, plus `addend` —
    /// something another module defines, as far as this image is concerned.
    Symbol { symbol: u32, addend: i64 },
    /// Any other type: not applied, and listed so that a reader knows.
    Other { r_type: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reloc {
    /// Module address of the 8 bytes to patch.
    pub offset: u64,
    pub kind: RelocKind,
}

/// Where a relocation table's address, as its dynamic tag gives it, is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableBase {
    /// A virtual address, as in a standard ELF.
    Vaddr,
    /// A file offset within the segment of this `p_type`.
    SegmentFile(u32),
}

/// A relocation table named by a pair of dynamic tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelocTable {
    pub addr_tag: u64,
    pub size_tag: u64,
    pub base: TableBase,
}

/// What a loader for this kind of image maps and applies beyond standard ELF. Supplied by the
/// caller: this crate carries no platform's constants (CLAUDE.md), and the CLI holds presets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadSpec {
    /// Program header types mapped like `PT_LOAD`.
    pub extra_load_types: Vec<u32>,
    pub relocation_tables: Vec<RelocTable>,
}

impl Default for LoadSpec {
    /// Standard ELF: `PT_LOAD` only, and `DT_RELA`/`DT_RELASZ` and `DT_JMPREL`/`DT_PLTRELSZ`.
    fn default() -> Self {
        LoadSpec {
            extra_load_types: Vec::new(),
            relocation_tables: vec![
                RelocTable {
                    addr_tag: 7,
                    size_tag: 8,
                    base: TableBase::Vaddr,
                },
                RelocTable {
                    addr_tag: 23,
                    size_tag: 2,
                    base: TableBase::Vaddr,
                },
            ],
        }
    }
}

/// Why a file could not be read as a module. Distinct from anything a run can observe: this is
/// "could not read the input", never "read it and saw nothing".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleError {
    /// Not an ELF64 file, or its header or program headers are malformed.
    Malformed(String),
    /// An ELF, but not little-endian x86-64.
    NotX86_64 { machine: u16 },
    /// A `PT_LOAD` whose file range lies outside the file.
    SegmentOutOfFile { vaddr: u64 },
    /// A segment whose size in memory no address space holds: its end wraps, or it is larger than
    /// [`MAX_SEGMENT`].
    SegmentTooLarge { vaddr: u64, memsz: u64 },
    /// A relocation table a dynamic tag names lies outside what it is measured from.
    RelocationsOutOfRange { tag: u64 },
    /// No segment is mapped at the address asked about.
    Unmapped { addr: u64 },
}

impl fmt::Display for ModuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModuleError::Malformed(why) => write!(f, "not a readable ELF64 file: {why}"),
            ModuleError::NotX86_64 { machine } => {
                write!(f, "not a little-endian x86-64 ELF (e_machine {machine:#x})")
            }
            ModuleError::SegmentOutOfFile { vaddr } => {
                write!(f, "segment at {vaddr:#x} lies outside the file")
            }
            ModuleError::SegmentTooLarge { vaddr, memsz } => {
                write!(f, "segment at {vaddr:#x} claims {memsz:#x} bytes in memory")
            }
            ModuleError::Unmapped { addr } => write!(f, "no segment is loaded at {addr:#x}"),
            ModuleError::RelocationsOutOfRange { tag } => {
                write!(
                    f,
                    "relocation table of dynamic tag {tag:#x} is out of range"
                )
            }
        }
    }
}

impl std::error::Error for ModuleError {}

/// Whether one of the `len` bytes at `at` is of one of `words`, 8 bytes each, sorted by address:
/// words a relocation leaves unknown.
pub fn word_in(words: &[u64], at: u64, len: u64) -> bool {
    let end = at.saturating_add(len);
    // The last word that starts before the end reaches furthest: no other can reach in where it
    // does not.
    let before = words.partition_point(|w| *w < end);
    words[..before]
        .last()
        .is_some_and(|w| w.saturating_add(8) > at)
}

impl Module {
    /// Parse as a standard ELF.
    pub fn parse(bytes: &[u8]) -> Result<Module, ModuleError> {
        Self::parse_with(bytes, &LoadSpec::default())
    }

    pub fn parse_with(bytes: &[u8], spec: &LoadSpec) -> Result<Module, ModuleError> {
        let header = FileHeader64::<Endianness>::parse(bytes)
            .map_err(|e| ModuleError::Malformed(e.to_string()))?;
        let endian = header
            .endian()
            .map_err(|e| ModuleError::Malformed(e.to_string()))?;
        let machine = header.e_machine(endian);
        if !endian.is_little_endian() || machine != object::elf::EM_X86_64 {
            return Err(ModuleError::NotX86_64 { machine });
        }
        let phdrs = header
            .program_headers(endian, bytes)
            .map_err(|e| ModuleError::Malformed(e.to_string()))?;

        let mut segments = Vec::new();
        for ph in phdrs {
            let t = ph.p_type(endian);
            if t == PT_LOAD || spec.extra_load_types.contains(&t) {
                segments.push(segment(ph, endian, bytes)?);
            }
        }
        let mut module = Module {
            segments,
            relocations: Vec::new(),
        };
        let dynamic = phdrs.iter().find(|ph| ph.p_type(endian) == PT_DYNAMIC);
        if let Some(dynamic) = dynamic {
            let entries = dynamic
                .data(endian, bytes)
                .map_err(|()| ModuleError::Malformed("PT_DYNAMIC lies outside the file".into()))?;
            let tag = |want: u64| -> Option<u64> {
                entries.chunks_exact(16).find_map(|e| {
                    let t = u64::from_le_bytes(e[..8].try_into().ok()?);
                    (t == want).then(|| u64::from_le_bytes(e[8..].try_into().unwrap_or_default()))
                })
            };
            for table in &spec.relocation_tables {
                let (Some(addr), Some(size)) = (tag(table.addr_tag), tag(table.size_tag)) else {
                    continue;
                };
                let raw = match table.base {
                    TableBase::Vaddr => module.bytes_at(addr, size),
                    TableBase::SegmentFile(p_type) => phdrs
                        .iter()
                        .find(|ph| ph.p_type(endian) == p_type)
                        .and_then(|ph| {
                            let start = ph.p_offset(endian).checked_add(addr)? as usize;
                            bytes
                                .get(start..start.checked_add(size as usize)?)
                                .map(<[u8]>::to_vec)
                        }),
                };
                let raw = raw.ok_or(ModuleError::RelocationsOutOfRange {
                    tag: table.addr_tag,
                })?;
                module.relocations.extend(raw.chunks_exact(24).map(rela));
            }
        }
        Ok(module)
    }

    pub fn segment_at(&self, addr: u64) -> Result<&Segment, ModuleError> {
        self.segments
            .iter()
            .find(|s| s.contains(addr))
            .ok_or(ModuleError::Unmapped { addr })
    }

    /// The `len` loaded bytes at `addr`, zero fill included, when they lie in one segment.
    fn bytes_at(&self, addr: u64, len: u64) -> Option<Vec<u8>> {
        let seg = self.segment_at(addr).ok()?;
        let start = addr - seg.vaddr;
        if len > seg.memsz - start {
            return None;
        }
        let (start, len) = (usize::try_from(start).ok()?, usize::try_from(len).ok()?);
        let mut out = vec![0u8; len];
        if let Some(have) = seg.data.get(start..) {
            let n = have.len().min(len);
            out[..n].copy_from_slice(&have[..n]);
        }
        Some(out)
    }

    /// The loaded bytes from `addr` to the end of its segment, zero fill included.
    pub fn bytes_from(&self, addr: u64) -> Result<Vec<u8>, ModuleError> {
        let seg = self.segment_at(addr)?;
        let start = (addr - seg.vaddr) as usize;
        let mut out = seg.data.get(start..).unwrap_or_default().to_vec();
        out.resize((seg.memsz - (addr - seg.vaddr)) as usize, 0);
        Ok(out)
    }
}

/// One `Elf64_Rela`: offset, info (symbol << 32 | type), addend.
fn rela(e: &[u8]) -> Reloc {
    let word = |i: usize| {
        let mut b = [0u8; 8];
        b.copy_from_slice(&e[i * 8..i * 8 + 8]);
        u64::from_le_bytes(b)
    };
    let (offset, info, addend) = (word(0), word(1), word(2) as i64);
    let (symbol, r_type) = ((info >> 32) as u32, info as u32);
    let kind = match r_type {
        R_X86_64_RELATIVE => RelocKind::Relative { addend },
        R_X86_64_64 | R_X86_64_GLOB_DAT | R_X86_64_JUMP_SLOT => {
            RelocKind::Symbol { symbol, addend }
        }
        _ => RelocKind::Other { r_type },
    };
    Reloc { offset, kind }
}

fn segment(
    ph: &ProgramHeader64<Endianness>,
    endian: Endianness,
    bytes: &[u8],
) -> Result<Segment, ModuleError> {
    let vaddr = ph.p_vaddr(endian);
    let data = ph
        .data(endian, bytes)
        .map_err(|_| ModuleError::SegmentOutOfFile { vaddr })?
        .to_vec();
    let flags = ph.p_flags(endian);
    let memsz = ph.p_memsz(endian).max(data.len() as u64);
    if memsz > MAX_SEGMENT || vaddr.checked_add(memsz).is_none() {
        return Err(ModuleError::SegmentTooLarge { vaddr, memsz });
    }
    Ok(Segment {
        vaddr,
        memsz,
        data,
        executable: flags & PF_X != 0,
        writable: flags & PF_W != 0,
    })
}
