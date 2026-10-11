// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An imported symbol → the GOT slot and PLT entry the module reaches it through → every place the
//! module's code refers to it, each with the function it sits in. ps4-abi ABI-19: a port of orbsdk's
//! `tools/orbis-callsites.py` (ORB-85), so the chain has no Python and no objdump in it.
//!
//! ⚠ THIS REPORTS ADDRESSES AND NOTHING ELSE. It never reads the argument set-up at a call site:
//! inferring an arity from a backward scan was checked against known tables and was wrong 3 of 3
//! and 32 of 40 times. The set-up is read by running to the call (atlas-probe), not by scanning.
//!
//! Carried from ps4-abi's `abi-core/src/callsites.rs` (ATL-5.5), all but `check_scope`: which
//! titles a corpus may hold is the measurement's rule (ps4-abi decision-10, -13), not a fact of an image,
//! and moves with the corpora (atlas-measure).

use crate::sce::SceError;
use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, OpKind};

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PF_X: u32 = 1;
const PT_GNU_EH_FRAME: u32 = 0x6474_e550;

const DT_PLTRELSZ: u64 = 2;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_JMPREL: u64 = 23;

const R_X86_64_64: u32 = 1;
const R_X86_64_GLOB_DAT: u32 = 6;
const R_X86_64_JUMP_SLOT: u32 = 7;

/// How a site refers to an import. The fourth is the honest one: a pointer being taken, whose use
/// is not decided here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// A direct call to the PLT entry.
    Call,
    /// A direct jmp to it: a call whose return is the caller's.
    Tail,
    /// A call or jmp through the GOT slot, or through a data word the loader fills with the address.
    Indirect,
    /// Any other rip-relative reference to one of those addresses.
    Ref,
}

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Call => "call",
            Class::Tail => "tail",
            Class::Indirect => "indirect",
            Class::Ref => "ref",
        }
    }
}

/// One undefined symbol and every place the image names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub index: usize,
    /// The symbol's name as the table spells it: `<nid>#<lib>#<mod>` on a console image.
    pub raw: String,
    pub nid: String,
    pub library: Option<String>,
    pub module: Option<String>,
    /// GOT slots `JMPREL` writes for it.
    pub slots: Vec<u64>,
    /// Data words `RELA` fills with its address.
    pub data: Vec<u64>,
}

/// One reference to an import in the module's code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub at: u64,
    pub class: Class,
    /// Index into [`Image::imports`].
    pub import: usize,
    /// The function the site lies in, `[start, end)`, from `.eh_frame`.
    pub function: Option<(u64, u64)>,
}

/// One reference to an address of the image's own, found by [`Image::sites_and_direct`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Direct {
    pub at: u64,
    pub class: Class,
    /// The address referred to.
    pub target: u64,
    /// The function the site lies in, `[start, end)`, from `.eh_frame`.
    pub function: Option<(u64, u64)>,
}

/// Where an image's string, symbol and relocation tables lie in the file, and the tags that name
/// its imported libraries and needed modules (none on a plain ELF).
struct Tables {
    stroff: usize,
    symoff: usize,
    symsz: usize,
    jmprel: Option<usize>,
    pltrelsz: usize,
    rela: Option<usize>,
    relasz: usize,
    names: Option<(u64, u64)>,
}

struct Phdr {
    kind: u32,
    flags: u32,
    offset: u64,
    vaddr: u64,
    filesz: u64,
}

/// A decrypted PS4 or PS5 image, or a plain ELF built here, read far enough to find its call sites.
pub struct Image<'a> {
    data: &'a [u8],
    phdrs: Vec<Phdr>,
    pub imports: Vec<Import>,
    /// Symbol index → `st_value` of every symbol the image defines itself: what a relocation naming
    /// one of them resolves to at load base 0.
    pub defined: BTreeMap<usize, u64>,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}
fn i32_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}
fn u64_at(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

fn decode_id(s: &str) -> Option<u64> {
    crate::sce::decode_id(s)
}

impl<'a> Image<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Image<'a>, String> {
        let bad = |what: &str| format!("malformed image: {what}");
        if data.get(..4) != Some(b"\x7fELF".as_slice()) {
            return Err("not an ELF: a SELF has to be decrypted first".into());
        }
        if data.get(4) != Some(&2) || data.get(5) != Some(&1) {
            return Err("not a little-endian 64-bit ELF".into());
        }
        let phoff = u64_at(data, 0x20).ok_or_else(|| bad("header"))? as usize;
        let phentsize = u16_at(data, 0x36).ok_or_else(|| bad("header"))? as usize;
        let phnum = u16_at(data, 0x38).ok_or_else(|| bad("header"))? as usize;
        let mut phdrs = Vec::new();
        for i in 0..phnum {
            let at = phoff + i * phentsize;
            phdrs.push(Phdr {
                kind: u32_at(data, at).ok_or_else(|| bad("program header"))?,
                flags: u32_at(data, at + 4).ok_or_else(|| bad("program header"))?,
                offset: u64_at(data, at + 8).ok_or_else(|| bad("program header"))?,
                vaddr: u64_at(data, at + 16).ok_or_else(|| bad("program header"))?,
                filesz: u64_at(data, at + 32).ok_or_else(|| bad("program header"))?,
            });
        }
        let mut image = Image {
            data,
            phdrs,
            imports: Vec::new(),
            defined: BTreeMap::new(),
        };
        if !image
            .phdrs
            .iter()
            .any(|p| p.kind == PT_LOAD && p.flags & PF_X != 0)
        {
            return Err("no executable PT_LOAD".into());
        }
        let dynamic = image
            .phdrs
            .iter()
            .find(|p| p.kind == PT_DYNAMIC)
            .ok_or("no PT_DYNAMIC, so it imports nothing")?;
        // A console image's tables as sce.rs reads them, PS4's or PS5's (one reading for both); a
        // plain ELF's from its standard tags, whose values are addresses.
        let (tables, tags) = match crate::sce::tables(data) {
            Ok(t) => {
                let named = t.platform.tags();
                let at = |v: u64| usize::try_from(v).map_err(|_| bad("a table"));
                let table = |o: Option<(u64, u64)>| -> Result<(Option<usize>, usize), String> {
                    match o {
                        Some((off, size)) => Ok((Some(at(off)?), at(size)?)),
                        None => Ok((None, 0)),
                    }
                };
                let (jmprel, pltrelsz) = table(t.jmprel)?;
                let (rela, relasz) = table(t.rela)?;
                (
                    Tables {
                        stroff: at(t.strtab.0)?,
                        symoff: at(t.symtab.0)?,
                        symsz: at(t.symtab.1)?,
                        jmprel,
                        pltrelsz,
                        rela,
                        relasz,
                        names: Some((named.import_lib, named.needed_module)),
                    },
                    t.tags,
                )
            }
            Err(SceError::NotSce) => {
                let mut tags = Vec::new();
                for i in 0..(dynamic.filesz / 16) as usize {
                    let at = dynamic.offset as usize + i * 16;
                    let t = u64_at(data, at).ok_or_else(|| bad("dynamic"))?;
                    if t == 0 {
                        break;
                    }
                    tags.push((t, u64_at(data, at + 8).ok_or_else(|| bad("dynamic"))?));
                }
                let tag = |want: u64| tags.iter().find(|(t, _)| *t == want).map(|(_, v)| *v);
                let table = |want: u64| tag(want).and_then(|v| image.offset(v));
                let stroff = table(DT_STRTAB).ok_or("no string table")?;
                let symoff = table(DT_SYMTAB).ok_or("no symbol table")?;
                (
                    Tables {
                        stroff,
                        symoff,
                        // A plain ELF has no symbol table size: it ends where the string table
                        // begins.
                        symsz: stroff.saturating_sub(symoff),
                        jmprel: table(DT_JMPREL),
                        pltrelsz: tag(DT_PLTRELSZ).unwrap_or(0) as usize,
                        rela: table(DT_RELA),
                        relasz: tag(DT_RELASZ).unwrap_or(0) as usize,
                        names: None,
                    },
                    tags,
                )
            }
            Err(e) => return Err(bad(&e.to_string())),
        };
        let Tables {
            stroff,
            symoff,
            symsz,
            jmprel,
            pltrelsz,
            rela,
            relasz,
            names,
        } = tables;

        let string = |off: u32| -> String {
            let start = stroff + off as usize;
            let rest = data.get(start..).unwrap_or(&[]);
            let end = rest.iter().position(|&b| b == 0).unwrap_or(0);
            String::from_utf8_lossy(&rest[..end]).into_owned()
        };
        // ⚠ An import's `#lib#mod` ids name what the image imports: the import library and needed
        // module tags (PS4's DT_SCE_IMPORT_LIB and DT_SCE_NEEDED_MODULE, PS5's own). The ids of what
        // it exports and of itself are another numbering, so they are not read into these maps; an
        // import naming only one of those resolves to none (ps4-abi ABI-91).
        let mut libs = BTreeMap::new();
        let mut mods = BTreeMap::new();
        if let Some((import_lib, needed_module)) = names {
            for &(t, v) in &tags {
                let (name, id) = ((v & 0xffff_ffff) as u32, v >> 48);
                if t == import_lib {
                    libs.insert(id, string(name));
                } else if t == needed_module {
                    mods.insert(id, string(name));
                }
            }
        }

        // Every undefined, named, non-local symbol, by its index: a relocation names a symbol by
        // index, so the table is read unfiltered.
        let mut by_index: BTreeMap<usize, Import> = BTreeMap::new();
        for i in 0..symsz / 24 {
            let at = symoff + i * 24;
            let (Some(st_name), Some(info), Some(shndx)) = (
                u32_at(data, at),
                data.get(at + 4).copied(),
                u16_at(data, at + 6),
            ) else {
                break;
            };
            if shndx != 0 {
                if let Some(value) = u64_at(data, at + 8) {
                    image.defined.insert(i, value);
                }
                continue;
            }
            let raw = string(st_name);
            if raw.is_empty() || info >> 4 == 0 {
                continue;
            }
            let parts: Vec<&str> = raw.split('#').collect();
            let (nid, library, module) = match parts.as_slice() {
                [nid, lib, module] => (
                    nid.to_string(),
                    decode_id(lib).and_then(|id| libs.get(&id).cloned()),
                    decode_id(module).and_then(|id| mods.get(&id).cloned()),
                ),
                _ => (raw.clone(), None, None),
            };
            by_index.insert(
                i,
                Import {
                    index: i,
                    raw,
                    nid,
                    library,
                    module,
                    slots: Vec::new(),
                    data: Vec::new(),
                },
            );
        }
        for (base, size, slots) in [(jmprel, pltrelsz, true), (rela, relasz, false)] {
            let Some(base) = base else { continue };
            for i in 0..size / 24 {
                let at = base + i * 24;
                let (Some(r_off), Some(r_info)) = (u64_at(data, at), u64_at(data, at + 8)) else {
                    break;
                };
                let (rtype, index) = ((r_info & 0xffff_ffff) as u32, (r_info >> 32) as usize);
                let Some(entry) = by_index.get_mut(&index) else {
                    continue;
                };
                match (slots, rtype) {
                    (true, R_X86_64_JUMP_SLOT) => entry.slots.push(r_off),
                    (false, R_X86_64_64 | R_X86_64_GLOB_DAT) => entry.data.push(r_off),
                    _ => {}
                }
            }
        }
        image.imports = by_index.into_values().collect();
        Ok(image)
    }

    fn offset(&self, vaddr: u64) -> Option<usize> {
        self.phdrs
            .iter()
            .find(|p| p.kind == PT_LOAD && p.vaddr <= vaddr && vaddr < p.vaddr + p.filesz)
            .map(|p| (p.offset + (vaddr - p.vaddr)) as usize)
    }

    fn exec(&self) -> impl Iterator<Item = &Phdr> {
        self.phdrs
            .iter()
            .filter(|p| p.kind == PT_LOAD && p.flags & PF_X != 0)
    }

    /// GOT slot → the PLT entries that jump through it: `jmp *disp32(%rip)` in the executable
    /// segments whose target is a slot. Found by scanning, because nothing points at the PLT and a
    /// console image has no section headers. An `endbr64` in front moves the entry back 4 bytes.
    pub fn plt_entries(&self) -> BTreeMap<u64, Vec<u64>> {
        let slots: BTreeSet<u64> = self
            .imports
            .iter()
            .flat_map(|e| e.slots.iter().copied())
            .collect();
        let mut out: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for p in self.exec() {
            let start = p.offset as usize;
            let Some(blob) = self.data.get(start..start + p.filesz as usize) else {
                continue;
            };
            for i in 0..blob.len().saturating_sub(5) {
                if blob[i] != 0xff || blob[i + 1] != 0x25 {
                    continue;
                }
                let Some(disp) = i32_at(blob, i + 2) else {
                    continue;
                };
                let at = p.vaddr + i as u64;
                let target = (at as i64 + 6 + disp as i64) as u64;
                if slots.contains(&target) {
                    let entry = if i >= 4 && blob[i - 4..i] == [0xf3, 0x0f, 0x1e, 0xfa] {
                        at - 4
                    } else {
                        at
                    };
                    out.entry(target).or_default().push(entry);
                }
            }
        }
        out
    }

    /// `[start, end)` of every function `.eh_frame_hdr`'s search table lists, sorted: the only
    /// account of function boundaries a stripped console image carries. Empty when the table's
    /// encoding is not the measured version 1, `datarel|sdata4`.
    pub fn functions(&self) -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        let Some(eh) = self.phdrs.iter().find(|p| p.kind == PT_GNU_EH_FRAME) else {
            return out;
        };
        let (off, va) = (eh.offset as usize, eh.vaddr);
        let d = self.data;
        if d.get(off) != Some(&1) || d.get(off + 3) != Some(&0x3b) {
            return out;
        }
        let Some(count) = u32_at(d, off + 8) else {
            return out;
        };
        for i in 0..count as usize {
            let Some(fde) = i32_at(d, off + 12 + i * 8 + 4) else {
                break;
            };
            let fde_va = (va as i64 + fde as i64) as u64;
            let Some(fo) = self.offset(fde_va) else {
                continue;
            };
            let (Some(pcbeg), Some(pcrange)) = (i32_at(d, fo + 8), u32_at(d, fo + 12)) else {
                continue;
            };
            let start = (fde_va as i64 + 8 + pcbeg as i64) as u64;
            out.push((start, start + pcrange as u64));
        }
        out.sort_unstable();
        out
    }

    /// Every site referring to one of `wanted` (indices into [`Image::imports`]), in address order.
    ///
    /// ⚠ The code is decoded linearly from each executable segment's first byte, as a linear
    /// disassembler does: data inside the text desynchronises the stream, and a site inside a region
    /// decoded wrongly is a false positive this cannot rule out.
    pub fn sites(&self, wanted: &BTreeSet<usize>) -> Vec<Site> {
        self.scan(wanted, &BTreeSet::new()).0
    }

    /// [`Self::sites`], and in the same pass every reference to one of `own`, addresses in this
    /// image (its exports): a direct call or jmp to one, or a rip-relative operand naming one
    /// (ps4-abi ABI-65). A jmp that stays inside the function it lies in is a branch, not a reference.
    pub fn sites_and_direct(
        &self,
        wanted: &BTreeSet<usize>,
        own: &BTreeSet<u64>,
    ) -> (Vec<Site>, Vec<Direct>) {
        self.scan(wanted, own)
    }

    fn scan(&self, wanted: &BTreeSet<usize>, own: &BTreeSet<u64>) -> (Vec<Site>, Vec<Direct>) {
        let mut direct_out = Vec::new();
        let plt = self.plt_entries();
        // address → (kind, import): a PLT entry, a GOT slot, or a data word.
        #[derive(Clone, Copy, PartialEq)]
        enum Kind {
            Plt,
            Got,
            Data,
        }
        let mut targets: BTreeMap<u64, (Kind, usize)> = BTreeMap::new();
        for (i, e) in self.imports.iter().enumerate() {
            if !wanted.contains(&i) {
                continue;
            }
            for slot in &e.slots {
                targets.insert(*slot, (Kind::Got, i));
                for entry in plt.get(slot).into_iter().flatten() {
                    targets.insert(*entry, (Kind::Plt, i));
                }
            }
            for word in &e.data {
                targets.insert(*word, (Kind::Data, i));
            }
        }
        // The PLT stubs' own jumps through their slots are how an import is reached, not uses of it.
        let stubs: BTreeSet<u64> = plt
            .values()
            .flatten()
            .flat_map(|&entry| [entry, entry + 4])
            .collect();
        let functions = self.functions();
        let containing = |at: u64| {
            let i = functions.partition_point(|f| f.0 <= at);
            i.checked_sub(1).map(|i| functions[i]).filter(|f| at < f.1)
        };
        let mut out = Vec::new();
        for p in self.exec() {
            let start = p.offset as usize;
            let Some(code) = self.data.get(start..start + p.filesz as usize) else {
                continue;
            };
            let mut decoder = Decoder::with_ip(64, code, p.vaddr, DecoderOptions::NONE);
            let mut insn = Instruction::default();
            while decoder.can_decode() {
                decoder.decode_out(&mut insn);
                if insn.is_invalid() {
                    continue;
                }
                let branch = matches!(
                    insn.flow_control(),
                    FlowControl::Call
                        | FlowControl::UnconditionalBranch
                        | FlowControl::IndirectCall
                        | FlowControl::IndirectBranch
                );
                let is_call = matches!(
                    insn.flow_control(),
                    FlowControl::Call | FlowControl::IndirectCall
                );
                let direct = (branch && insn.op_count() == 1)
                    .then(|| match insn.op0_kind() {
                        OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {
                            Some(insn.near_branch_target())
                        }
                        _ => None,
                    })
                    .flatten()
                    .and_then(|t| targets.get(&t).copied());
                let memory = insn
                    .is_ip_rel_memory_operand()
                    .then(|| insn.ip_rel_memory_address())
                    .and_then(|a| targets.get(&a).copied());
                let class = match (direct, memory) {
                    (Some((Kind::Plt, i)), _) if branch => {
                        Some((if is_call { Class::Call } else { Class::Tail }, i))
                    }
                    (_, Some((Kind::Got | Kind::Data, i))) if branch => Some((Class::Indirect, i)),
                    (Some((_, i)), _) | (_, Some((_, i))) => Some((Class::Ref, i)),
                    _ => None,
                };
                if let Some((class, import)) = class.filter(|_| !stubs.contains(&insn.ip())) {
                    out.push(Site {
                        at: insn.ip(),
                        class,
                        import,
                        function: containing(insn.ip()),
                    });
                    continue;
                }
                if own.is_empty() {
                    continue;
                }
                let target = (branch && insn.op_count() == 1)
                    .then(|| match insn.op0_kind() {
                        OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {
                            Some(insn.near_branch_target())
                        }
                        _ => None,
                    })
                    .flatten()
                    .filter(|t| own.contains(t));
                let function = containing(insn.ip());
                let found = match target {
                    Some(t) if is_call => Some((Class::Call, t)),
                    Some(t) if function.is_some_and(|f| f.0 <= t && t < f.1) => None,
                    Some(t) => Some((Class::Tail, t)),
                    None => insn
                        .is_ip_rel_memory_operand()
                        .then(|| insn.ip_rel_memory_address())
                        .filter(|a| own.contains(a))
                        .map(|a| (Class::Ref, a)),
                };
                if let Some((class, target)) = found {
                    direct_out.push(Direct {
                        at: insn.ip(),
                        class,
                        target,
                        function,
                    });
                }
            }
        }
        out.sort_by_key(|s| (s.at, s.import));
        direct_out.sort_by_key(|d| (d.at, d.target));
        (out, direct_out)
    }
}
