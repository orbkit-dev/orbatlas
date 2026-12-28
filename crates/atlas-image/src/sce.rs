// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The PlayStation loader's additions to ELF: the SCE dynamic tables, read far enough to list a
//! module's exports with their addresses, and the `LoadSpec` that tells `atlas-probe` how to map and
//! relocate such an image. Platform knowledge, so it lives here and never in `atlas-probe`.
//!
//! Written from the same public description of the SCE dynamic tags that orbsdk's
//! `tools/nids/sceelf.py` is (orbsdk doc-18); the constants are that file's. Carried from ps4-abi's
//! `abi-core/src/sce.rs` (ATL-5.5).
//!
//! PS5 (ATL-66.1) is a variant beside PS4 (ps4-abi decision-29 §6b), told apart by what the image
//! carries ([`Platform`]): its images keep the standard string, symbol and relocation tables and name
//! their module and libraries with tags of their own (`DT_PS5_*` in atlas-shared, read from the 7.00
//! dump). Both are read by one path, [`tables`] then [`SceImage::parse`]; the call-site reader reads
//! the same tables.

use atlas_probe::sandbox::RelocSummary;
use atlas_probe::{LoadSpec, Module, RelocKind, RelocTable, Sandbox, Segment, TableBase};
use atlas_shared::sce::{
    DT_PS5_EXPORT_LIB, DT_PS5_IMPORT_LIB, DT_PS5_MODULE_INFO, DT_PS5_NEEDED_MODULE,
    DT_SCE_EXPORT_LIB, DT_SCE_IMPORT_LIB, DT_SCE_JMPREL, DT_SCE_MODULE_INFO, DT_SCE_NEEDED_MODULE,
    DT_SCE_PLTRELSZ, DT_SCE_RELA, DT_SCE_RELASZ, DT_SCE_STRSZ, DT_SCE_STRTAB, DT_SCE_SYMTAB,
    DT_SCE_SYMTABSZ, PT_SCE_DYNLIBDATA, PT_SCE_MODULEPARAM, PT_SCE_PROCPARAM, PT_SCE_RELRO,
};

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;

const DT_PLTRELSZ: u64 = 2;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_STRSZ: u64 = 10;
const DT_JMPREL: u64 = 23;

const STT_FUNC: u8 = 2;

/// Sony's base64 alphabet; the library and module ids in a symbol's `#lib#mod` suffix use it.
use atlas_shared::SCE_ALPHABET as ALPHABET;

use crate::self_size::{rebuilt_size, FileRange, ELF_HEADER};

/// The PS4 loader's `LoadSpec` ([`Platform::load_spec`] is either platform's): also map `PT_SCE_RELRO`, and apply the relocation tables that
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
            // All JUMP_SLOT on the measured eboot (2746 entries); same base as RELA (ps4-abi doc-3).
            table(DT_SCE_JMPREL, DT_SCE_PLTRELSZ),
        ],
    }
}

/// `R_X86_64_DTPMOD64`: the loader writes the number it gave the module here, the first word of the
/// pair `__tls_get_addr` finds a thread-local variable by. No image says it.
pub const R_X86_64_DTPMOD64: u32 = 16;

/// Each word of `module` that only the loader's own number fills ([`R_X86_64_DTPMOD64`]), sorted:
/// the file's bytes there are no value of the image. Read through every relocation: a reader of many
/// addresses keeps the list ([`crate::image::Image::loader_words`], [`crate::strings::Strings`]).
/// The sandbox leaves them, and a run of the
/// ingest ends before the instruction that reads one (atl-107.79).
pub fn loader_words(module: &Module) -> Vec<u64> {
    let mut out: Vec<u64> = module
        .relocations
        .iter()
        .filter(|r| {
            r.kind
                == RelocKind::Other {
                    r_type: R_X86_64_DTPMOD64,
                }
        })
        .map(|r| r.offset)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether the 8 bytes at `at` all lie in `segment`, as it is in memory.
fn holds_word(segment: &Segment, at: u64) -> bool {
    at.checked_sub(segment.vaddr)
        .and_then(|from| from.checked_add(8))
        .is_some_and(|end| end <= segment.memsz)
}

/// What applying `module`'s relocations did, or why the image is refused (ps4-abi ABI-91): a relocation of
/// a type atlas-probe does not apply, or one applied nowhere. Either means a run would read a word
/// no loader left there; a wrong table base shows up as both. [`R_X86_64_DTPMOD64`] alone is let
/// through, not applied: what it leaves unknown is known to be one word ([`loader_words`]).
pub fn check_relocations(module: &Module) -> Result<RelocSummary, String> {
    let gaps = relocation_gaps(module)?;
    let refused: Vec<_> = gaps
        .unsupported
        .iter()
        .filter(|(t, _)| **t != R_X86_64_DTPMOD64)
        .collect();
    if !refused.is_empty() {
        let listed: Vec<String> = refused
            .iter()
            .map(|(t, n)| format!("{n} of type {t}"))
            .collect();
        return Err(format!(
            "relocations atlas-probe does not apply: {}",
            listed.join(", ")
        ));
    }
    // A word half outside its segment is no word: part of it is what nothing maps.
    let outside = loader_words(module)
        .iter()
        .filter(|at| !module.segments.iter().any(|s| holds_word(s, **at)))
        .count();
    if gaps.nowhere + outside > 0 {
        return Err(format!(
            "{} of {} relocations were applied nowhere",
            gaps.nowhere + outside,
            module.relocations.len()
        ));
    }
    Ok(gaps.summary)
}

/// The relocations of an image that the sandbox leaves as the file had them (ps4-abi ABI-95).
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

/// Which console's loader an image's tables are laid out for, read from what the image carries,
/// never guessed (ps4-abi decision-29 §6b: a PS5 variant beside PS4's, no generic layer; ATL-66.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Platform {
    /// `PT_SCE_DYNLIBDATA`, with the SCE string, symbol and relocation tables as offsets into it.
    Ps4,
    /// No `PT_SCE_DYNLIBDATA`: the standard `DT_STRTAB`, `DT_SYMTAB`, `DT_RELA` and `DT_JMPREL`, and
    /// PS5's module and library tags (`DT_PS5_MODULE_INFO` among them).
    Ps5,
}

/// The tags that name a platform's own module, the modules it needs and the libraries it exports
/// and imports.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tags {
    pub module_info: u64,
    pub needed_module: u64,
    pub export_lib: u64,
    pub import_lib: u64,
}

impl Platform {
    /// Its name as the store and a measured file write it (`atlas_shared::platforms`).
    pub fn name(self) -> &'static str {
        match self {
            Platform::Ps4 => "ps4",
            Platform::Ps5 => "ps5",
        }
    }

    /// The platform the store and a measured file name `name`, if any.
    pub fn named(name: &str) -> Option<Platform> {
        [Platform::Ps4, Platform::Ps5]
            .into_iter()
            .find(|p| p.name() == name)
    }

    /// How atlas-probe maps and relocates an image of this platform: PS4's [`load_spec`], and on
    /// PS5 the standard one, `PT_LOAD` and the relocation tables `DT_RELA` and `DT_JMPREL` name by
    /// address, which is what its images carry.
    pub fn load_spec(self) -> LoadSpec {
        match self {
            Platform::Ps4 => load_spec(),
            Platform::Ps5 => LoadSpec::default(),
        }
    }

    pub(crate) fn tags(self) -> Tags {
        match self {
            Platform::Ps4 => Tags {
                module_info: DT_SCE_MODULE_INFO,
                needed_module: DT_SCE_NEEDED_MODULE,
                export_lib: DT_SCE_EXPORT_LIB,
                import_lib: DT_SCE_IMPORT_LIB,
            },
            Platform::Ps5 => Tags {
                module_info: DT_PS5_MODULE_INFO,
                needed_module: DT_PS5_NEEDED_MODULE,
                export_lib: DT_PS5_EXPORT_LIB,
                import_lib: DT_PS5_IMPORT_LIB,
            },
        }
    }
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
    /// The loader the image's tables are laid out for.
    pub platform: Platform,
    /// The module info's name (`DT_SCE_MODULE_INFO`, PS5's `DT_PS5_MODULE_INFO`), when the image has
    /// one.
    pub module: Option<String>,
    /// The names of the libraries it exports, sorted.
    pub libraries: Vec<String>,
    /// The names of the modules it needs, sorted.
    pub needed_modules: Vec<String>,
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
    /// An ELF with neither PS4's `PT_SCE_DYNLIBDATA` nor PS5's module info tag.
    NotSce,
    /// An ELF with both, which no loader's image of either console is.
    BothPlatforms,
}

impl std::fmt::Display for SceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SceError::NotElf => write!(f, "not an ELF (a SELF must be decrypted first)"),
            SceError::MissingSegment(what) => write!(f, "no {what}; not a Sony image"),
            SceError::MissingTag(what) => write!(f, "no {what} in the dynamic section"),
            SceError::OutOfBounds(what) => write!(f, "{what} lies outside the file"),
            SceError::NotSce => write!(
                f,
                "neither PT_SCE_DYNLIBDATA (PS4) nor the module info tag {DT_PS5_MODULE_INFO:#x} \
                 (PS5); not a Sony image"
            ),
            SceError::BothPlatforms => write!(
                f,
                "both PT_SCE_DYNLIBDATA (PS4) and the module info tag {DT_PS5_MODULE_INFO:#x} (PS5): \
                 the image is laid out for neither loader"
            ),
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

/// A symbol's NID (decision-3: atlas-shared's, the one copy).
pub use atlas_shared::nid;

/// Where an image's string, symbol and relocation tables lie in the file, as `(offset, size)`, and
/// its dynamic tags: what [`SceImage::parse`] and [`crate::callsites`] read an image by, one reading
/// for both.
#[derive(Debug, Clone)]
pub(crate) struct Tables {
    pub platform: Platform,
    pub tags: Vec<(u64, u64)>,
    pub strtab: (u64, u64),
    pub symtab: (u64, u64),
    /// `None` when the image names no such table.
    pub jmprel: Option<(u64, u64)>,
    pub rela: Option<(u64, u64)>,
}

impl Tables {
    /// The value of the first `want` tag.
    pub fn tag(&self, want: u64) -> Option<u64> {
        self.tags.iter().find(|(t, _)| *t == want).map(|(_, v)| *v)
    }

    fn required(&self, want: u64, name: &'static str) -> Result<u64, SceError> {
        self.tag(want).ok_or(SceError::MissingTag(name))
    }
}

/// What the program headers and the dynamic section of `d` say, read once: by [`tables`] for the
/// tables, by [`platform`] alone for a dump read before it is copied (ATL-66.2).
struct Layout {
    platform: Platform,
    tags: Vec<(u64, u64)>,
    dynlib: Option<u64>,
    /// (vaddr, file offset, file size) of every PT_LOAD: where an address lies in the file.
    loads: Vec<(u64, u64, u64)>,
}

fn layout(d: &[u8]) -> Result<Layout, SceError> {
    if d.get(..4) != Some(b"\x7fELF".as_slice()) {
        return Err(SceError::NotElf);
    }
    let phoff = u64_at(d, 0x20, "the program header offset")?;
    let phentsize = u64::from(u16_at(d, 0x36, "the program header size")?);
    let phnum = u64::from(u16_at(d, 0x38, "the program header count")?);
    let mut dynamic = None;
    let mut dynlib = None;
    let mut loads = Vec::new();
    for i in 0..phnum {
        let at = phoff + i * phentsize;
        let kind = u32_at(d, at, "a program header")?;
        let offset = u64_at(d, at + 8, "a program header")?;
        let vaddr = u64_at(d, at + 16, "a program header")?;
        let filesz = u64_at(d, at + 32, "a program header")?;
        match kind {
            PT_LOAD => loads.push((vaddr, offset, filesz)),
            PT_DYNAMIC if dynamic.is_none() => dynamic = Some((offset, filesz)),
            PT_SCE_DYNLIBDATA if dynlib.is_none() => dynlib = Some(offset),
            _ => {}
        }
    }
    let (dynoff, dynsz) = dynamic.ok_or(SceError::MissingSegment("PT_DYNAMIC"))?;
    let mut tags = Vec::new();
    for i in 0..dynsz / 16 {
        let tag = u64_at(d, dynoff + i * 16, "the dynamic section")?;
        if tag == 0 {
            break;
        }
        tags.push((tag, u64_at(d, dynoff + i * 16 + 8, "the dynamic section")?));
    }
    let ps5 = tags.iter().any(|(t, _)| *t == DT_PS5_MODULE_INFO);
    let platform = match (dynlib, ps5) {
        (Some(_), false) => Platform::Ps4,
        (None, true) => Platform::Ps5,
        (Some(_), true) => return Err(SceError::BothPlatforms),
        (None, false) => return Err(SceError::NotSce),
    };
    Ok(Layout {
        platform,
        tags,
        dynlib,
        loads,
    })
}

/// The platform of the image in `d`, read from what it carries as [`tables`] reads it, and nothing
/// more of the image: `PT_SCE_DYNLIBDATA` is PS4's, the module info tag `DT_PS5_MODULE_INFO` PS5's.
pub fn platform(d: &[u8]) -> Result<Platform, SceError> {
    layout(d).map(|l| l.platform)
}

/// The magic a module param carries at +8.
pub const MODULE_PARAM_MAGIC: u32 = 0x3C13_F4BF;
/// The magic a process param carries at +8, `ORBI`.
pub const PROCESS_PARAM_MAGIC: u32 = 0x4942_524F;

/// The param block an image carries, read as far as a dump is told apart by it (ATL-66.2): a
/// module's module param (`PT_SCE_MODULEPARAM`, [`MODULE_PARAM_MAGIC`] at +8) or an executable's
/// process param (`PT_SCE_PROCPARAM`, [`PROCESS_PARAM_MAGIC`] at +8), a u64 size at +0. What the
/// words mean is not claimed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    /// A process param rather than a module param.
    pub process: bool,
    /// The u32 at +0xc.
    pub version: u32,
    /// `(offset, u32)` at +0x10 and +0x14, each where the block's size reaches past it.
    pub words: Vec<(u32, u32)>,
}

/// The param block of the image in `d` ([`Param`]): its module param, else its process param;
/// `None` for an image with neither, or a block that lies outside the file, is shorter than 0x14
/// bytes or lacks its magic.
pub fn param(d: &[u8]) -> Option<Param> {
    if d.get(..4) != Some(b"\x7fELF".as_slice()) {
        return None;
    }
    let phoff = u64_at(d, 0x20, "").ok()?;
    let phentsize = u64::from(u16_at(d, 0x36, "").ok()?);
    let phnum = u64::from(u16_at(d, 0x38, "").ok()?);
    let block = |want: u32| {
        (0..phnum).find_map(|i| {
            let at = phoff + i * phentsize;
            (u32_at(d, at, "").ok()? == want)
                .then(|| Some((u64_at(d, at + 8, "").ok()?, u64_at(d, at + 32, "").ok()?)))?
        })
    };
    let read = |(offset, filesz): (u64, u64), magic: u32, process: bool| -> Option<Param> {
        let size = u64_at(d, offset, "").ok()?.min(filesz);
        if size < 0x14 || u32_at(d, offset + 8, "").ok()? != magic {
            return None;
        }
        let words = [0x10u32, 0x14]
            .into_iter()
            .filter(|w| u64::from(*w) + 4 <= size)
            .map(|w| Some((w, u32_at(d, offset + u64::from(w), "").ok()?)))
            .collect::<Option<Vec<_>>>()?;
        Some(Param {
            process,
            version: u32_at(d, offset + 0xc, "").ok()?,
            words,
        })
    };
    match block(PT_SCE_MODULEPARAM) {
        Some(b) => read(b, MODULE_PARAM_MAGIC, false),
        None => read(block(PT_SCE_PROCPARAM)?, PROCESS_PARAM_MAGIC, true),
    }
}

/// The tables of `d`, its platform read from what it carries: `PT_SCE_DYNLIBDATA` is PS4's, the
/// module info tag `DT_PS5_MODULE_INFO` PS5's; neither is [`SceError::NotSce`], both
/// [`SceError::BothPlatforms`].
pub(crate) fn tables(d: &[u8]) -> Result<Tables, SceError> {
    let Layout {
        platform,
        tags,
        dynlib,
        loads,
    } = layout(d)?;
    let mut t = Tables {
        platform,
        tags,
        strtab: (0, 0),
        symtab: (0, 0),
        jmprel: None,
        rela: None,
    };
    match (platform, dynlib) {
        (Platform::Ps4, Some(base)) => {
            let at = |v: u64| base.checked_add(v).ok_or(SceError::OutOfBounds("a table"));
            t.strtab = (
                at(t.required(DT_SCE_STRTAB, "DT_SCE_STRTAB")?)?,
                t.required(DT_SCE_STRSZ, "DT_SCE_STRSZ")?,
            );
            t.symtab = (
                at(t.required(DT_SCE_SYMTAB, "DT_SCE_SYMTAB")?)?,
                t.required(DT_SCE_SYMTABSZ, "DT_SCE_SYMTABSZ")?,
            );
            t.jmprel = match t.tag(DT_SCE_JMPREL) {
                Some(v) => Some((at(v)?, t.tag(DT_SCE_PLTRELSZ).unwrap_or(0))),
                None => None,
            };
            t.rela = match t.tag(DT_SCE_RELA) {
                Some(v) => Some((at(v)?, t.tag(DT_SCE_RELASZ).unwrap_or(0))),
                None => None,
            };
        }
        _ => {
            // An address, as a standard ELF's tags give it, at its place in the file.
            let file = |v: u64, what: &'static str| {
                loads
                    .iter()
                    .find(|(vaddr, _, filesz)| *vaddr <= v && v - vaddr < *filesz)
                    .map(|(vaddr, offset, _)| offset + (v - vaddr))
                    .ok_or(SceError::OutOfBounds(what))
            };
            t.strtab = (
                file(t.required(DT_STRTAB, "DT_STRTAB")?, "the string table")?,
                t.required(DT_STRSZ, "DT_STRSZ")?,
            );
            // The standard tags give no symbol table size; PS5's images carry PS4's tag for it.
            t.symtab = (
                file(t.required(DT_SYMTAB, "DT_SYMTAB")?, "the symbol table")?,
                t.required(DT_SCE_SYMTABSZ, "DT_SCE_SYMTABSZ")?,
            );
            t.jmprel = match t.tag(DT_JMPREL) {
                Some(v) => Some((
                    file(v, "the PLT relocations")?,
                    t.tag(DT_PLTRELSZ).unwrap_or(0),
                )),
                None => None,
            };
            t.rela = match t.tag(DT_RELA) {
                Some(v) => Some((file(v, "the relocations")?, t.tag(DT_RELASZ).unwrap_or(0))),
                None => None,
            };
        }
    }
    Ok(t)
}

impl SceImage {
    /// The image in `d`, a PS4 or a PS5 one, as [`tables`] tells them apart.
    pub fn parse(d: &[u8]) -> Result<SceImage, SceError> {
        let t = tables(d)?;
        let strtab = slice(
            d,
            t.strtab.0,
            usize::try_from(t.strtab.1).map_err(|_| SceError::OutOfBounds("the string table"))?,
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

        let tags = t.platform.tags();
        let mut module = None;
        let mut libraries = std::collections::BTreeMap::new();
        let mut import_libraries = std::collections::BTreeMap::new();
        let mut needed = std::collections::BTreeSet::new();
        for &(tag, v) in &t.tags {
            let name = || string(v & 0xffff_ffff);
            if tag == tags.module_info {
                if module.is_none() {
                    module = Some(name()?);
                }
            } else if tag == tags.export_lib {
                libraries.insert(v >> 48, name()?);
            } else if tag == tags.import_lib {
                import_libraries.insert(v >> 48, name()?);
            } else if tag == tags.needed_module {
                needed.insert(name()?);
            }
        }

        let (symoff, symsz) = t.symtab;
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
            platform: t.platform,
            module,
            libraries: names,
            needed_modules: needed.into_iter().collect(),
            exports,
            imports,
        })
    }

    /// How atlas-probe maps and relocates this image: its platform's [`Platform::load_spec`].
    pub fn load_spec(&self) -> LoadSpec {
        self.platform.load_spec()
    }
}

/// `0x4F 0x15 0x3D 0x1D`, little-endian: the SCE container a console executable ships in.
const SELF_MAGIC: u32 = 0x1d3d_154f;
const ELF_MAGIC: u32 = 0x464c_457f;
/// The SCE header and each entry of the SELF's segment table are 0x20 bytes.
const SELF_HEADER: usize = 0x20;
const SELF_ENTRY: usize = 0x20;
/// A table entry whose flags carry bit 11 holds a program header's file image; `flags >> 20` names
/// which program header (ps4-abi ABI-35, the layout unemups4's loader reads, by the same author).
const SELF_BLOCKED: u64 = 1 << 11;

fn le64(d: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

fn le16(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

/// The ELF inside a **decrypted** SELF, rebuilt from the container's segment table; a plain ELF
/// comes back as it is (ps4-abi ABI-35). ⚠ Nothing here decrypts: a SELF whose inner ELF header is not
/// plaintext is refused, as is a compressed segment.
/// The rebuilt image is as long as the furthest bytes its program headers place, and is refused
/// only where they do not account for it ([`crate::self_size::rebuilt_size`], ATL-68).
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
        let at = base
            .checked_add(phoff + i * phentsize)
            .ok_or("phdr table overflow")?;
        let offset = le64(&raw, at + 0x08).ok_or("a program header is truncated")?;
        let filesz = le64(&raw, at + 0x20).ok_or("a program header is truncated")?;
        phdrs.push(FileRange { offset, filesz });
    }
    // ATL-68: as long as the furthest bytes the headers place, refused only where they do not
    // account for it (crate::self_size), never by a ratio to the file.
    let size = rebuilt_size(&phdrs, headers_end as u64, raw.len() as u64)?;
    let size = usize::try_from(size).map_err(|_| format!("the rebuilt image {size:#x} bytes"))?;
    let head = headers_end.max(ELF_HEADER as usize);
    let mut out = vec![0u8; size];
    out[..head].copy_from_slice(
        raw.get(base..base + head)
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
        let &FileRange {
            offset: dest,
            filesz,
        } = phdrs
            .get(id)
            .ok_or_else(|| format!("SELF segment {i} names program header {id}, out of range"))?;
        let len = plain.min(filesz) as usize;
        let src = offset
            .checked_add(len)
            .and_then(|end| raw.get(offset..end))
            .ok_or_else(|| format!("SELF segment {i} lies outside the file"))?;
        let dest = dest as usize;
        let dst = dest
            .checked_add(len)
            .and_then(|end| out.get_mut(dest..end))
            .ok_or_else(|| format!("SELF segment {i} lies outside the rebuilt image"))?;
        dst.copy_from_slice(src);
    }
    Ok(out)
}

/// The sha256 a SELF records of the ELF it was made from, in hex: the 32 bytes at +0x20 of the
/// 0x40-byte block that follows the inner ELF's program headers, aligned to 16 (ATL-69: in each of
/// PPSA01341's four SELFs these are the sha256 of the `.esbak` beside it, whose bytes it holds).
/// `None` for a file that is not a SELF or is too short to hold the block. Read beside
/// [`unwrap_self`], from the same header (ATL-68); the store's add reads it to say what a `.esbak`
/// is.
pub fn self_digest(raw: &[u8]) -> Option<String> {
    let magic = u32::from_le_bytes(raw.get(..4)?.try_into().ok()?);
    if magic != SELF_MAGIC {
        return None;
    }
    let base = SELF_HEADER + usize::from(le16(raw, 0x18)?) * SELF_ENTRY;
    if raw.get(base..base + 4) != Some(b"\x7fELF".as_slice()) {
        return None;
    }
    let phoff = usize::try_from(le64(raw, base + 0x20)?).ok()?;
    let (phentsize, phnum) = (
        usize::from(le16(raw, base + 0x36)?),
        usize::from(le16(raw, base + 0x38)?),
    );
    let end = base
        .checked_add(phoff)?
        .checked_add(phentsize.checked_mul(phnum)?)?;
    let block = end.checked_add(15)? & !15;
    let digest = raw.get(block.checked_add(0x20)?..block.checked_add(0x40)?)?;
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}
