// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The PlayStation loader's additions to ELF: the SCE dynamic tables, read far enough to list a
//! module's exports with their addresses, and the `LoadSpec` that tells `atlas-probe` how to map and
//! relocate such an image. Platform knowledge, so it lives here and never in `atlas-probe`.
//!
//! Written from the same public description of the SCE dynamic tags that orbsdk's
//! `tools/nids/sceelf.py` is (orbsdk doc-18); the constants are that file's. Carried from ps4-abi's
//! `abi-core/src/sce.rs` (ATL-5.5).

use atlas_probe::sandbox::RelocSummary;
use atlas_probe::{LoadSpec, Module, RelocKind, RelocTable, Sandbox, TableBase};

const PT_DYNAMIC: u32 = 2;
const PT_SCE_DYNLIBDATA: u32 = 0x6100_0000;
const PT_SCE_RELRO: u32 = 0x6100_0010;

const DT_SCE_MODULE_INFO: u64 = 0x6100_000d;
const DT_SCE_EXPORT_LIB: u64 = 0x6100_0013;
const DT_SCE_IMPORT_LIB: u64 = 0x6100_0015;
const DT_SCE_STRTAB: u64 = 0x6100_0035;
const DT_SCE_STRSZ: u64 = 0x6100_0037;
const DT_SCE_SYMTAB: u64 = 0x6100_0039;
const DT_SCE_SYMTABSZ: u64 = 0x6100_003f;
const DT_SCE_RELA: u64 = 0x6100_002f;
const DT_SCE_RELASZ: u64 = 0x6100_0031;
const DT_SCE_JMPREL: u64 = 0x6100_0029;
const DT_SCE_PLTRELSZ: u64 = 0x6100_002d;

const STT_FUNC: u8 = 2;

/// Sony's base64 alphabet; the library and module ids in a symbol's `#lib#mod` suffix use it.
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-";

/// The SCE loader's `LoadSpec`: also map `PT_SCE_RELRO`, and apply the relocation tables that
/// `DT_SCE_RELA` and `DT_SCE_JMPREL` name inside `PT_SCE_DYNLIBDATA`.
pub fn load_spec() -> LoadSpec {
    let table = |addr_tag, size_tag| RelocTable {
        addr_tag,
        size_tag,
        base: TableBase::SegmentFile(PT_SCE_DYNLIBDATA),
    };
    LoadSpec {
        extra_load_types: vec![PT_SCE_RELRO],
        relocation_tables: vec![
            table(DT_SCE_RELA, DT_SCE_RELASZ),
            // All JUMP_SLOT on the measured eboot (2746 entries); same base as RELA (doc-3).
            table(DT_SCE_JMPREL, DT_SCE_PLTRELSZ),
        ],
    }
}

/// What applying `module`'s relocations did, or why the image is refused (ABI-91): a relocation of
/// a type atlas-probe does not apply (`R_X86_64_DTPMOD64` among them), or one applied nowhere. Either
/// means a run would read a word no loader left there; a wrong table base shows up as both.
pub fn check_relocations(module: &Module) -> Result<RelocSummary, String> {
    let gaps = relocation_gaps(module)?;
    if !gaps.unsupported.is_empty() {
        let listed: Vec<String> = gaps
            .unsupported
            .iter()
            .map(|(t, n)| format!("{n} of type {t}"))
            .collect();
        return Err(format!(
            "relocations atlas-probe does not apply: {}",
            listed.join(", ")
        ));
    }
    if gaps.nowhere > 0 {
        return Err(format!(
            "{} of {} relocations were applied nowhere",
            gaps.nowhere,
            module.relocations.len()
        ));
    }
    Ok(gaps.summary)
}

/// The relocations of an image that the sandbox leaves as the file had them (ABI-95).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelocGaps {
    pub summary: RelocSummary,
    /// Relocations of a type atlas-probe does not apply, by type: `R_X86_64_DTPMOD64` (16) among them.
    pub unsupported: std::collections::BTreeMap<u32, usize>,
    /// Relocations of a type it applies that were applied nowhere: a symbol past its import region,
    /// or a target nothing maps.
    pub nowhere: usize,
}

impl RelocGaps {
    pub fn complete(&self) -> bool {
        self.unsupported.is_empty() && self.nowhere == 0
    }
}

/// What mapping `module` leaves unapplied, and why.
pub fn relocation_gaps(module: &Module) -> Result<RelocGaps, String> {
    let mut unsupported: std::collections::BTreeMap<u32, usize> = Default::default();
    for r in &module.relocations {
        if let RelocKind::Other { r_type } = r.kind {
            *unsupported.entry(r_type).or_default() += 1;
        }
    }
    let summary = Sandbox::new(module, 0)
        .map_err(|e| format!("mapping the image: {e}"))?
        .relocations;
    let other: usize = unsupported.values().sum();
    Ok(RelocGaps {
        nowhere: summary.unapplied.saturating_sub(other),
        summary,
        unsupported,
    })
}

/// One entry of the SCE symbol table that the image itself defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub nid: String,
    pub library: String,
    pub address: u64,
    /// `st_size`; 0 when the table does not say.
    pub size: u64,
    pub is_function: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceImage {
    /// `DT_SCE_MODULE_INFO`'s name, when the image has one.
    pub module: Option<String>,
    /// The names of the libraries it exports, sorted.
    pub libraries: Vec<String>,
    /// Every defined, non-local symbol whose library the image names, in table order.
    pub exports: Vec<Export>,
    /// Every undefined symbol whose library the image names: what it calls into, as `(nid, library)`.
    pub imports: Vec<(String, String)>,
}

/// Why an image could not be read. Malformed input is the normal case for this tool, so none of
/// this panics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceError {
    NotElf,
    MissingSegment(&'static str),
    MissingTag(&'static str),
    OutOfBounds(&'static str),
}

impl std::fmt::Display for SceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SceError::NotElf => write!(f, "not an ELF (a SELF must be decrypted first)"),
            SceError::MissingSegment(what) => write!(f, "no {what}; not a Sony image"),
            SceError::MissingTag(what) => write!(f, "no {what} in the dynamic section"),
            SceError::OutOfBounds(what) => write!(f, "{what} lies outside the file"),
        }
    }
}

impl std::error::Error for SceError {}

fn slice<'a>(d: &'a [u8], at: u64, len: usize, what: &'static str) -> Result<&'a [u8], SceError> {
    usize::try_from(at)
        .ok()
        .and_then(|at| d.get(at..at.checked_add(len)?))
        .ok_or(SceError::OutOfBounds(what))
}

fn u16_at(d: &[u8], at: u64, what: &'static str) -> Result<u16, SceError> {
    let b = slice(d, at, 2, what)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], at: u64, what: &'static str) -> Result<u32, SceError> {
    let b = slice(d, at, 4, what)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(d: &[u8], at: u64, what: &'static str) -> Result<u64, SceError> {
    let b = slice(d, at, 8, what)?;
    let mut v = [0; 8];
    v.copy_from_slice(b);
    Ok(u64::from_le_bytes(v))
}

/// A Sony base64 id, or `None` for a character outside the alphabet.
pub fn decode_id(s: &str) -> Option<u64> {
    s.bytes().try_fold(0u64, |v, c| {
        let digit = ALPHABET.iter().position(|&a| a == c)?;
        v.checked_mul(64)?.checked_add(digit as u64)
    })
}

/// Appended to a name before hashing (orbsdk ORB-12, `tools/nids/nid.py`).
const NID_SUFFIX: [u8; 16] = [
    0x51, 0x8d, 0x64, 0xa6, 0x35, 0xde, 0xd8, 0xc1, 0xe6, 0xb0, 0x39, 0xb1, 0xc3, 0xe5, 0x52, 0x30,
];

/// A symbol's NID: the first 8 bytes of SHA-1(name + suffix), read little-endian, written as 11
/// characters of Sony's base64 alphabet — ten 6-bit digits from the top, then the low 4 bits
/// shifted into an eleventh.
pub fn nid(name: &str) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::new()
        .chain_update(name.as_bytes())
        .chain_update(NID_SUFFIX)
        .finalize();
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    let v = u64::from_le_bytes(first);
    let mut out: String = (0..10)
        .map(|i| char::from(ALPHABET[((v >> (58 - 6 * i)) & 63) as usize]))
        .collect();
    out.push(char::from(ALPHABET[((v & 15) << 2) as usize]));
    out
}

impl SceImage {
    pub fn parse(d: &[u8]) -> Result<SceImage, SceError> {
        if d.get(..4) != Some(b"\x7fELF".as_slice()) {
            return Err(SceError::NotElf);
        }
        let phoff = u64_at(d, 0x20, "the program header offset")?;
        let phentsize = u64::from(u16_at(d, 0x36, "the program header size")?);
        let phnum = u64::from(u16_at(d, 0x38, "the program header count")?);
        // (type, file offset, file size) of the first header of each kind asked for.
        let mut dynamic = None;
        let mut dynlib = None;
        for i in 0..phnum {
            let at = phoff + i * phentsize;
            let kind = u32_at(d, at, "a program header")?;
            let offset = u64_at(d, at + 8, "a program header")?;
            let filesz = u64_at(d, at + 32, "a program header")?;
            match kind {
                PT_DYNAMIC if dynamic.is_none() => dynamic = Some((offset, filesz)),
                PT_SCE_DYNLIBDATA if dynlib.is_none() => dynlib = Some(offset),
                _ => {}
            }
        }
        let (dynoff, dynsz) = dynamic.ok_or(SceError::MissingSegment("PT_DYNAMIC"))?;
        let base = dynlib.ok_or(SceError::MissingSegment("PT_SCE_DYNLIBDATA"))?;
        let mut tags = Vec::new();
        for i in 0..dynsz / 16 {
            let tag = u64_at(d, dynoff + i * 16, "the dynamic section")?;
            if tag == 0 {
                break;
            }
            tags.push((tag, u64_at(d, dynoff + i * 16 + 8, "the dynamic section")?));
        }
        let first = |want: u64, name: &'static str| {
            tags.iter()
                .find(|(t, _)| *t == want)
                .map(|(_, v)| *v)
                .ok_or(SceError::MissingTag(name))
        };
        let stroff = base + first(DT_SCE_STRTAB, "DT_SCE_STRTAB")?;
        let strsz = first(DT_SCE_STRSZ, "DT_SCE_STRSZ")?;
        let strtab = slice(
            d,
            stroff,
            usize::try_from(strsz).map_err(|_| SceError::OutOfBounds("the string table"))?,
            "the string table",
        )?;
        let string = |off: u64| -> Result<String, SceError> {
            let rest = usize::try_from(off)
                .ok()
                .and_then(|o| strtab.get(o..))
                .ok_or(SceError::OutOfBounds("a string"))?;
            let end = rest
                .iter()
                .position(|&b| b == 0)
                .ok_or(SceError::OutOfBounds("a string"))?;
            Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
        };

        let mut module = None;
        let mut libraries = std::collections::BTreeMap::new();
        let mut import_libraries = std::collections::BTreeMap::new();
        for &(tag, v) in &tags {
            match tag {
                DT_SCE_MODULE_INFO if module.is_none() => {
                    module = Some(string(v & 0xffff_ffff)?);
                }
                DT_SCE_EXPORT_LIB => {
                    libraries.insert(v >> 48, string(v & 0xffff_ffff)?);
                }
                DT_SCE_IMPORT_LIB => {
                    import_libraries.insert(v >> 48, string(v & 0xffff_ffff)?);
                }
                _ => {}
            }
        }

        let symoff = base + first(DT_SCE_SYMTAB, "DT_SCE_SYMTAB")?;
        let symsz = first(DT_SCE_SYMTABSZ, "DT_SCE_SYMTABSZ")?;
        let mut exports = Vec::new();
        let mut imports = Vec::new();
        for i in 0..symsz / 24 {
            let at = symoff + i * 24;
            let st_name = u32_at(d, at, "a symbol")?;
            let st_info = slice(d, at + 4, 1, "a symbol")?[0];
            let st_shndx = u16_at(d, at + 6, "a symbol")?;
            let st_value = u64_at(d, at + 8, "a symbol")?;
            let st_size = u64_at(d, at + 16, "a symbol")?;
            let name = string(u64::from(st_name))?;
            let parts: Vec<&str> = name.split('#').collect();
            let [nid, lib, _module] = parts.as_slice() else {
                continue;
            };
            if st_shndx == 0 {
                if let Some(library) = decode_id(lib).and_then(|id| import_libraries.get(&id)) {
                    imports.push(((*nid).to_string(), library.clone()));
                }
                continue;
            }
            // Defined, and not local: what orbsdk's reader calls an export.
            if st_info >> 4 == 0 {
                continue;
            }
            let Some(library) = decode_id(lib).and_then(|id| libraries.get(&id)) else {
                continue;
            };
            exports.push(Export {
                nid: (*nid).to_string(),
                library: library.clone(),
                address: st_value,
                size: st_size,
                is_function: st_info & 0xf == STT_FUNC,
            });
        }
        let mut names: Vec<String> = libraries.into_values().collect();
        names.sort();
        Ok(SceImage {
            module,
            libraries: names,
            exports,
            imports,
        })
    }
}

/// `0x4F 0x15 0x3D 0x1D`, little-endian: the SCE container a console executable ships in.
const SELF_MAGIC: u32 = 0x1d3d_154f;
const ELF_MAGIC: u32 = 0x464c_457f;
/// The SCE header and each entry of the SELF's segment table are 0x20 bytes.
const SELF_HEADER: usize = 0x20;
const SELF_ENTRY: usize = 0x20;
/// A table entry whose flags carry bit 11 holds a program header's file image; `flags >> 20` names
/// which program header (ABI-35, the layout unemups4's loader reads, by the same author).
const SELF_BLOCKED: u64 = 1 << 11;

fn le64(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

fn le16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

/// The ELF inside a **decrypted** SELF, rebuilt from the container's segment table; a plain ELF
/// comes back as it is (ABI-35). ⚠ Nothing here decrypts: a SELF whose inner ELF header is not
/// plaintext is refused, as is a compressed segment.
pub fn unwrap_self(raw: Vec<u8>) -> Result<Vec<u8>, String> {
    let magic = raw
        .get(..4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or("shorter than 4 bytes")?;
    if magic == ELF_MAGIC {
        return Ok(raw);
    }
    if magic != SELF_MAGIC {
        return Err(format!("neither an ELF nor a SELF (magic {magic:#010x})"));
    }
    let count = usize::from(le16(&raw, 0x18).ok_or("the SELF header is truncated")?);
    if count == 0 {
        return Err("a SELF with no segments".into());
    }
    let base = SELF_HEADER + count * SELF_ENTRY;
    if raw.get(base..base + 4) != Some(b"\x7fELF".as_slice()) {
        return Err("the SELF's inner ELF header is not plaintext: decrypt it first".into());
    }
    let ehdr = raw
        .get(base..base + 0x40)
        .ok_or("the inner ELF header is truncated")?;
    let phoff = le64(ehdr, 0x20).ok_or("e_phoff")? as usize;
    let phentsize = usize::from(le16(ehdr, 0x36).ok_or("e_phentsize")?);
    let phnum = usize::from(le16(ehdr, 0x38).ok_or("e_phnum")?);
    if phentsize < 0x38 {
        return Err(format!("e_phentsize {phentsize:#x} is too small"));
    }
    let headers_end = phoff
        .checked_add(phnum.checked_mul(phentsize).ok_or("phdr table overflow")?)
        .ok_or("phdr table overflow")?;
    let mut phdrs = Vec::with_capacity(phnum);
    for i in 0..phnum {
        let at = base + phoff + i * phentsize;
        let offset = le64(&raw, at + 0x08).ok_or("a program header is truncated")?;
        let filesz = le64(&raw, at + 0x20).ok_or("a program header is truncated")?;
        if filesz > raw.len() as u64 {
            return Err(format!(
                "a program header's size {filesz:#x} exceeds the file"
            ));
        }
        phdrs.push((offset, filesz));
    }
    let size = phdrs
        .iter()
        .map(|(o, n)| o.saturating_add(*n) as usize)
        .chain([headers_end, 0x40])
        .max()
        .unwrap_or(0x40);
    if size > raw.len().saturating_mul(4) {
        return Err(format!("the rebuilt image would be {size:#x} bytes"));
    }
    let mut out = vec![0u8; size];
    out[..headers_end.max(0x40)].copy_from_slice(
        raw.get(base..base + headers_end.max(0x40))
            .ok_or("the inner ELF headers are truncated")?,
    );
    for i in 0..count {
        let at = SELF_HEADER + i * SELF_ENTRY;
        let flags = le64(&raw, at).ok_or("a segment entry is truncated")?;
        if flags & SELF_BLOCKED == 0 {
            continue;
        }
        let offset = le64(&raw, at + 8).ok_or("a segment entry is truncated")? as usize;
        let compressed = le64(&raw, at + 16).ok_or("a segment entry is truncated")?;
        let plain = le64(&raw, at + 24).ok_or("a segment entry is truncated")?;
        if compressed != plain {
            return Err(format!("SELF segment {i} is compressed, which is not read"));
        }
        let id = ((flags >> 20) & 0xfff) as usize;
        let &(dest, filesz) = phdrs
            .get(id)
            .ok_or_else(|| format!("SELF segment {i} names program header {id}, out of range"))?;
        let len = plain.min(filesz) as usize;
        let src = raw
            .get(offset..offset + len)
            .ok_or_else(|| format!("SELF segment {i} lies outside the file"))?;
        let dst = out
            .get_mut(dest as usize..dest as usize + len)
            .ok_or_else(|| format!("SELF segment {i} lies outside the rebuilt image"))?;
        dst.copy_from_slice(src);
    }
    Ok(out)
}
