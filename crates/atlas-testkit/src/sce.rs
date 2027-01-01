//! A synthetic C source (`synthetic/tiny.c` and its siblings) built into a real SCE module
//! (`.oelf`), so a test has an input whose arities and layouts it chose itself. ⚠ No console binary
//! is involved, here or anywhere. The compiler is the clang pins.toml pins, and everything after it
//! is this file. Carried from ps4-abi's `abi-core/tests/support/sce_module.rs` (ps4-abi ABI-20 there).
//!
//! It writes what orbsdk's `orbis-elf.py build --prx` writes for a module, from the same public
//! description of the SCE dynamic tables (orbsdk doc-22), and only as much of it as a module needs:
//! the program headers the loader wants, the SCE string and symbol tables, the relocations copied
//! with their symbol indices moved, the hash table, and the dynamic array in its measured order. The
//! SELF container is not written: a decrypted module is a bare ELF.
//!
//! The link is orbsdk's own: `sce.ld`, `-shared -Bsymbolic --no-rosegment`, and no `-z now`. Three
//! facts learned the hard way, each of which the transformation refuses an image over:
//! - three `PT_LOAD`s are required (text, RELRO, data), which needs a `.data` section, so tiny.c has
//!   one;
//! - `DT_PLTGOT` must be in the data segment, so `.got.plt` must fall outside `PT_GNU_RELRO`. That is
//!   what dropping `-z now` does, and with `-z now` the build fails;
//! - `.got` must be non-empty for `.got.plt` to start a page of its own, which is why tiny.c reads an
//!   external variable through the GOT.

use atlas_shared::sce::{
    DT_PS5_EXPORT_LIB, DT_PS5_IMPORT_LIB, DT_PS5_MODULE_INFO, DT_PS5_NEEDED_MODULE,
    DT_PS5_ORIGINAL_FILENAME, DT_SCE_EXPORT_LIB, DT_SCE_EXPORT_LIB_ATTR, DT_SCE_FINGERPRINT,
    DT_SCE_HASH, DT_SCE_HASHSZ, DT_SCE_IMPORT_LIB, DT_SCE_IMPORT_LIB_ATTR, DT_SCE_JMPREL,
    DT_SCE_MODULE_ATTR, DT_SCE_MODULE_INFO, DT_SCE_NEEDED_MODULE, DT_SCE_ORIGINAL_FILENAME,
    DT_SCE_PLTGOT, DT_SCE_PLTREL, DT_SCE_PLTRELSZ, DT_SCE_RELA, DT_SCE_RELAENT, DT_SCE_RELASZ,
    DT_SCE_STRSZ, DT_SCE_STRTAB, DT_SCE_SYMENT, DT_SCE_SYMTAB, DT_SCE_SYMTABSZ, ET_SCE_DYNAMIC,
    PT_SCE_DYNLIBDATA, PT_SCE_MODULEPARAM, PT_SCE_RELRO,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What tiny.c publishes, in the order `build.sh` named them.
pub const EXPORTS: &[&str] = &[
    "fnTwoArgs",
    "fnNoGapArg",
    "fnThreeArgs",
    "fnNoArgs",
    "fnBumps",
    "fnReadsExternal",
    "fnVariadic",
    "fnFixedTwoNoVa",
    "fnFlagsGate",
    "fnMixedDouble",
    "fnMixedInt",
    "fnSevenArgs",
    "fnEightArgs",
    "fnSixArgs",
    "sceTinyTakesPath",
    "sceTinyPassesSecond",
    "sceTinyPassesComputed",
    "sceTinyLogs",
    "sceTinySyscalls",
    "sceTinyErrnoWrapper",
    "sceTinyTakesMode",
    "sceTinyTakesBuffer",
    "sceTinyPassesField",
    "sceTinyPassesFieldComputed",
    "sceTinyStubRestores",
    "sceTinyStubMoved",
    "sceTinyStubClobbered",
    "sceTinyStubNotAStub",
    "sceKernelGetCompiledSdkVersion",
    "sceTinySdkGate",
    "sceTinySdkGateLoad",
    "sceTinySdkGatedCallee",
    "sceTinySdkViaCallee",
    "sceTinySdkOtherCallee",
    "sceTinySdkCmpRegister",
    "sceTinySdkNoBranch",
    "sceTinySdkUnreached",
    "sceTinyScales",
    "sceTinyScalesConstant",
    "__error",
    "sceTinyConvertsErrno",
    "sceTinyErrnoUnconverted",
    "sceTinyErrnoConstant",
    "sceTinyReadsPastWrite",
    "sceTinyStateSet",
    "sceTinyStateGet",
    "sceTinyLoneA",
    "sceTinyLoneB",
    "sceTinyTakesPair",
    "sceTinyKeepsAcross",
    "sceTinyKeepsAcrossTrap",
    "sceTinyKeepsUnused",
    "sceTinyKeepsUnusedTrap",
    "sceTinyIoctlPair",
    "sceTinyStoresPair",
];
const MODULE: &str = "libSceTiny";

/// What tiny_caller.c publishes (ps4-abi ABI-65).
const CALLER_EXPORTS: &[&str] = &[
    "sceTinyCallerOne",
    "sceTinyCallerTwo",
    "sceTinyCallerGated",
    "sceTinyCallerNone",
    "sceTinyCallerRetries",
];
const CALLER_MODULE: &str = "libSceTinyCaller";

/// One module to build: its source, its name, what it exports, and the library its undefined
/// symbols are imported from, by NID, when they are (tiny.c's keep their plain names).
struct Spec<'a> {
    source: &'a str,
    stem: &'a str,
    module: &'a str,
    exports: &'a [&'a str],
    imports_from: Option<&'a str>,
}

const PAGE: u64 = 0x4000;
const ET_DYN: u16 = 3;
const EM_X86_64: u16 = 62;
const SCE_ABIVERSION: u8 = 9;
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_TLS: u32 = 7;
const PT_GNU_EH_FRAME: u32 = 0x6474_E550;
const PT_GNU_RELRO: u32 = 0x6474_E552;
const SHT_NOBITS: u32 = 8;
const SHF_ALLOC: u64 = 0x2;
const SHF_TLS: u64 = 0x400;
const MODULEPARAM_MAGIC: u32 = 0x3C13_F4BF;
/// The vendor brand at the start of `PT_SCE_DYNLIBDATA`: 24 bytes that push the string table off
/// zero. Nothing points at it.
const BRAND: &[u8] = b"ORBSDK-ORB26";

const DT_INIT: u64 = 12;
const DT_FINI: u64 = 13;
const DT_PLTGOT: u64 = 3;
const DT_PLTRELSZ: u64 = 2;
const DT_RELA: u64 = 7;
const DT_RELASZ: u64 = 8;
const DT_PLTREL: u64 = 20;
const DT_DEBUG: u64 = 21;
const DT_JMPREL: u64 = 23;
const DT_INIT_ARRAY: u64 = 25;
const DT_FINI_ARRAY: u64 = 26;
const DT_INIT_ARRAYSZ: u64 = 27;
const DT_FINI_ARRAYSZ: u64 = 28;
const DT_FLAGS: u64 = 30;

use crate::SCE_ALPHABET;

fn align(v: u64, a: u64) -> u64 {
    (v + a - 1) & !(a - 1)
}

/// A module or library id in Sony's base64 alphabet: 0 is "A", 1 is "B", 64 is "BA".
fn sce_id(mut v: u64) -> String {
    if v == 0 {
        return "A".into();
    }
    let mut out = Vec::new();
    while v > 0 {
        out.push(SCE_ALPHABET[(v & 63) as usize]);
        v >>= 6;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

// --- reading the ELF the linker wrote --------------------------------------------------------------

fn u16_at(d: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([d[at], d[at + 1]])
}
fn u32_at(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap_or([0; 4]))
}
fn u64_at(d: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(d[at..at + 8].try_into().unwrap_or([0; 8]))
}

#[derive(Debug, Clone, Copy)]
struct Phdr {
    kind: u32,
    flags: u32,
    offset: u64,
    vaddr: u64,
    paddr: u64,
    filesz: u64,
    memsz: u64,
    align: u64,
}

impl Phdr {
    fn pack(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(56);
        v.extend(self.kind.to_le_bytes());
        v.extend(self.flags.to_le_bytes());
        for x in [
            self.offset,
            self.vaddr,
            self.paddr,
            self.filesz,
            self.memsz,
            self.align,
        ] {
            v.extend(x.to_le_bytes());
        }
        v
    }
}

struct Shdr {
    name: String,
    kind: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    index: usize,
}

#[derive(Debug, Clone)]
struct Sym {
    idx: usize,
    name: String,
    info: u8,
    other: u8,
    shndx: u16,
    value: u64,
    size: u64,
}

impl Sym {
    fn defined(&self) -> bool {
        self.shndx != 0
    }
    fn bind(&self) -> u8 {
        self.info >> 4
    }
}

struct Elf {
    data: Vec<u8>,
    phoff: usize,
    phentsize: usize,
    shoff: usize,
    shentsize: usize,
    phdrs: Vec<Phdr>,
    shdrs: Vec<Shdr>,
    dynamic: Vec<(u64, u64)>,
    dynsym: Vec<Sym>,
    symtab: Vec<Sym>,
}

fn cstr(d: &[u8], at: usize) -> String {
    let end = d[at..]
        .iter()
        .position(|&b| b == 0)
        .map_or(d.len(), |e| at + e);
    String::from_utf8_lossy(&d[at..end]).into_owned()
}

impl Elf {
    fn read(data: Vec<u8>) -> Result<Elf, String> {
        if data.get(..4) != Some(b"\x7fELF".as_slice()) {
            return Err("not an ELF".into());
        }
        if u16_at(&data, 0x10) != ET_DYN || u16_at(&data, 0x12) != EM_X86_64 {
            return Err("not an x86-64 ET_DYN; link with -shared".into());
        }
        let phoff = u64_at(&data, 0x20) as usize;
        let shoff = u64_at(&data, 0x28) as usize;
        let phentsize = u16_at(&data, 0x36) as usize;
        let phnum = u16_at(&data, 0x38) as usize;
        let shentsize = u16_at(&data, 0x3a) as usize;
        let shnum = u16_at(&data, 0x3c) as usize;
        let shstrndx = u16_at(&data, 0x3e) as usize;
        let phdrs = (0..phnum)
            .map(|i| {
                let at = phoff + i * phentsize;
                Phdr {
                    kind: u32_at(&data, at),
                    flags: u32_at(&data, at + 4),
                    offset: u64_at(&data, at + 8),
                    vaddr: u64_at(&data, at + 16),
                    paddr: u64_at(&data, at + 24),
                    filesz: u64_at(&data, at + 32),
                    memsz: u64_at(&data, at + 40),
                    align: u64_at(&data, at + 48),
                }
            })
            .collect::<Vec<_>>();
        let raw: Vec<(u32, u32, u64, u64, u64, u64, u32)> = (0..shnum)
            .map(|i| {
                let at = shoff + i * shentsize;
                (
                    u32_at(&data, at),
                    u32_at(&data, at + 4),
                    u64_at(&data, at + 8),
                    u64_at(&data, at + 16),
                    u64_at(&data, at + 24),
                    u64_at(&data, at + 32),
                    u32_at(&data, at + 40),
                )
            })
            .collect();
        let names_at = raw
            .get(shstrndx)
            .map(|s| s.4 as usize)
            .ok_or("no section names")?;
        let shdrs: Vec<Shdr> = raw
            .iter()
            .enumerate()
            .map(|(index, s)| Shdr {
                name: cstr(&data, names_at + s.0 as usize),
                kind: s.1,
                flags: s.2,
                addr: s.3,
                offset: s.4,
                size: s.5,
                link: s.6,
                index,
            })
            .collect();
        let dynseg = phdrs
            .iter()
            .find(|p| p.kind == PT_DYNAMIC)
            .ok_or("no PT_DYNAMIC")?;
        let mut dynamic = Vec::new();
        for i in 0..(dynseg.filesz / 16) as usize {
            let at = dynseg.offset as usize + i * 16;
            let tag = u64_at(&data, at);
            if tag == 0 {
                break;
            }
            dynamic.push((tag, u64_at(&data, at + 8)));
        }
        let symbols = |name: &str| -> Vec<Sym> {
            let Some(tab) = shdrs.iter().find(|s| s.name == name) else {
                return Vec::new();
            };
            let strtab = &shdrs[tab.link as usize];
            (0..(tab.size / 24) as usize)
                .map(|i| {
                    let at = tab.offset as usize + i * 24;
                    Sym {
                        idx: i,
                        name: cstr(&data, strtab.offset as usize + u32_at(&data, at) as usize),
                        info: data[at + 4],
                        other: data[at + 5],
                        shndx: u16_at(&data, at + 6),
                        value: u64_at(&data, at + 8),
                        size: u64_at(&data, at + 16),
                    }
                })
                .collect()
        };
        let dynsym = symbols(".dynsym");
        let symtab = symbols(".symtab");
        Ok(Elf {
            data,
            phoff,
            phentsize,
            shoff,
            shentsize,
            phdrs,
            shdrs,
            dynamic,
            dynsym,
            symtab,
        })
    }

    fn dynval(&self, tag: u64) -> Option<u64> {
        self.dynamic
            .iter()
            .find(|(t, _)| *t == tag)
            .map(|(_, v)| *v)
    }

    fn file_offset(&self, vaddr: u64) -> Result<usize, String> {
        self.phdrs
            .iter()
            .find(|p| p.kind == PT_LOAD && p.vaddr <= vaddr && vaddr < p.vaddr + p.filesz)
            .map(|p| (p.offset + vaddr - p.vaddr) as usize)
            .ok_or_else(|| format!("0x{vaddr:x} is in no PT_LOAD"))
    }
}

// --- the SCE tables -------------------------------------------------------------------------------

#[derive(Default)]
struct Strtab {
    buf: Vec<u8>,
    off: BTreeMap<String, u64>,
}

impl Strtab {
    fn new() -> Strtab {
        let mut s = Strtab {
            buf: vec![0],
            ..Strtab::default()
        };
        s.off.insert(String::new(), 0);
        s
    }

    fn add(&mut self, s: &str) -> u64 {
        if let Some(&o) = self.off.get(s) {
            return o;
        }
        let o = self.buf.len() as u64;
        self.buf.extend(s.as_bytes());
        self.buf.push(0);
        self.off.insert(s.to_string(), o);
        o
    }
}

/// One bucket and one linear chain over every symbol: what every image that has run carries, which
/// the loader accepts although it is no working ELF hash (orbsdk doc-22 §2).
fn sce_hash(nsym: u32) -> Vec<u8> {
    let mut words = vec![1, nsym, 1, 0];
    words.extend(2..nsym);
    words.push(0);
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The symbol table: the imports (none resolve here, so they keep their plain names), then the
/// exports named `<nid>#A#A`, then the two entry-point names every module carries.
fn build_symbols(
    elf: &Elf,
    exports: &[Sym],
    original: &str,
    spec: &Spec,
) -> (Strtab, Vec<u8>, u32, BTreeMap<usize, u64>) {
    let mut st = Strtab::new();
    st.add(spec.module);
    st.add(spec.module);
    st.add(original);
    if let Some(lib) = spec.imports_from {
        st.add(lib);
    }
    let mut syms: Vec<(u64, u8, u8, u16, u64, u64)> =
        vec![(0, 0, 0, 0, 0, 0), (0, 0x03, 0, 0, 0, 0)];
    let mut index = BTreeMap::new();
    index.insert(0, 1u64);
    for s in &elf.dynsym {
        if s.idx == 0 || s.defined() || !matches!(s.bind(), 1 | 2) {
            continue;
        }
        // tiny.c's imports exist to force a PLT and a GOT, not to be resolved: no database names
        // them, so they keep their plain name, which is what --allow-unresolved did.
        index.insert(s.idx, syms.len() as u64);
        // A caller's imports are named as a console module names Sony's: `<nid>#B#B`, library and
        // module 1, which the dynamic table names.
        let name = match spec.imports_from {
            Some(_) => st.add(&format!(
                "{}#{}#{}",
                crate::nid(&s.name),
                sce_id(1),
                sce_id(1)
            )),
            None => st.add(&s.name),
        };
        syms.push((name, s.info, 0, 0, 0, 0));
    }
    let by_name: BTreeMap<&str, usize> = elf
        .dynsym
        .iter()
        .filter(|s| s.defined())
        .map(|s| (s.name.as_str(), s.idx))
        .collect();
    for s in exports {
        let name = format!("{}#{}#{}", crate::nid(&s.name), sce_id(0), sce_id(0));
        if let Some(&idx) = by_name.get(s.name.as_str()) {
            index.entry(idx).or_insert(syms.len() as u64);
        }
        let off = st.add(&name);
        syms.push((off, s.info, s.other, s.shndx, s.value, s.size));
    }
    for extra in ["module_stop", "module_start"] {
        let off = st.add(extra);
        syms.push((off, 0x20, 0, 0, 0, 0));
    }
    let mut table = Vec::new();
    for (name, info, other, shndx, value, size) in &syms {
        table.extend((*name as u32).to_le_bytes());
        table.push(*info);
        table.push(*other);
        table.extend(shndx.to_le_bytes());
        table.extend(value.to_le_bytes());
        table.extend(size.to_le_bytes());
    }
    (st, table, syms.len() as u32, index)
}

/// A relocation table copied entry for entry, with only the symbol index moved.
fn relocate(
    elf: &Elf,
    base: Option<u64>,
    size: Option<u64>,
    index: &BTreeMap<usize, u64>,
) -> Result<Vec<u8>, String> {
    let (Some(base), Some(size)) = (base.filter(|b| *b != 0), size.filter(|s| *s != 0)) else {
        return Ok(Vec::new());
    };
    let off = elf.file_offset(base)?;
    let mut out = Vec::new();
    for i in 0..(size / 24) as usize {
        let at = off + i * 24;
        let (r_off, r_info, r_add) = (
            u64_at(&elf.data, at),
            u64_at(&elf.data, at + 8),
            u64_at(&elf.data, at + 16),
        );
        let sym = (r_info >> 32) as usize;
        let new = index.get(&sym).ok_or_else(|| {
            format!("relocation {i} names .dynsym symbol {sym}, which is in neither table")
        })?;
        out.extend(r_off.to_le_bytes());
        out.extend(((new << 32) | (r_info & 0xFFFF_FFFF)).to_le_bytes());
        out.extend(r_add.to_le_bytes());
    }
    Ok(out)
}

fn build_dynamic(
    elf: &Elf,
    off: &BTreeMap<&str, u64>,
    sizes: &BTreeMap<&str, u64>,
    st: &Strtab,
    original: &str,
    spec: &Spec,
) -> Vec<u8> {
    // The order is measured, not decoration: the loader reads the SCE offsets before it has a
    // string table, so every offset tag precedes the tables it names.
    let mut t: Vec<(u64, u64)> = vec![
        (DT_SCE_HASH, off["hash"]),
        (DT_SCE_HASHSZ, sizes["hash"]),
        (DT_SCE_STRTAB, off["strtab"]),
        (DT_SCE_STRSZ, sizes["strtab"]),
        (DT_SCE_SYMTAB, off["symtab"]),
        (DT_SCE_SYMTABSZ, sizes["symtab"]),
        (DT_SCE_SYMENT, 24),
        (DT_SCE_RELA, off["rela"]),
        (DT_SCE_RELASZ, sizes["rela"]),
        (DT_SCE_RELAENT, 24),
        // ⚠ A virtual address, the only tag here that is not an offset into PT_SCE_DYNLIBDATA.
        (DT_SCE_PLTGOT, elf.dynval(DT_PLTGOT).unwrap_or(0)),
        (DT_SCE_JMPREL, off["jmprel"]),
        (DT_SCE_PLTRELSZ, sizes["jmprel"]),
        (DT_SCE_PLTREL, elf.dynval(DT_PLTREL).unwrap_or(DT_RELA)),
        (DT_INIT_ARRAY, elf.dynval(DT_INIT_ARRAY).unwrap_or(0)),
        (DT_INIT_ARRAYSZ, elf.dynval(DT_INIT_ARRAYSZ).unwrap_or(0)),
    ];
    if let Some(v) = elf.dynval(DT_INIT) {
        t.push((DT_INIT, v));
    }
    t.push((DT_FINI_ARRAY, elf.dynval(DT_FINI_ARRAY).unwrap_or(0)));
    t.push((DT_FINI_ARRAYSZ, elf.dynval(DT_FINI_ARRAYSZ).unwrap_or(0)));
    if let Some(v) = elf.dynval(DT_FINI) {
        t.push((DT_FINI, v));
    }
    t.push((DT_DEBUG, 0));
    t.push((DT_FLAGS, 0));
    let lib = st.off[spec.module];
    t.push((DT_SCE_EXPORT_LIB, (1 << 32) | lib));
    t.push((DT_SCE_EXPORT_LIB_ATTR, 0x1));
    if let Some(from) = spec.imports_from {
        // Library and module 1, in the id's top 16 bits, version 1.
        t.push((DT_SCE_NEEDED_MODULE, (1 << 48) | (1 << 32) | st.off[from]));
        t.push((DT_SCE_IMPORT_LIB, (1 << 48) | (1 << 32) | st.off[from]));
    } else {
        // tiny.c's callers may name its own exports as imports, `<nid>#A#A`: id 0 is then also what
        // it imports, which an import resolves through and never through the export's id (ps4-abi ABI-91).
        t.push((DT_SCE_NEEDED_MODULE, (1 << 32) | lib));
        t.push((DT_SCE_IMPORT_LIB, (1 << 32) | lib));
    }
    t.push((DT_SCE_FINGERPRINT, 0));
    t.push((DT_SCE_ORIGINAL_FILENAME, st.off[original]));
    t.push((
        DT_SCE_MODULE_INFO,
        (1 << 40) | (1 << 32) | st.off[spec.module],
    ));
    t.push((DT_SCE_MODULE_ATTR, 0));
    t.push((0, 0));
    t.iter()
        .flat_map(|(a, b)| a.to_le_bytes().into_iter().chain(b.to_le_bytes()))
        .collect()
}

/// The `.oelf` of a module: the input's bytes with new program headers, two bytes of the ELF header,
/// the `.dynamic` section header moved, and `PT_SCE_DYNLIBDATA` appended. Not a re-link.
fn make_oelf(elf: &Elf, exports: &[Sym], original: &str, spec: &Spec) -> Result<Vec<u8>, String> {
    let loads: Vec<Phdr> = elf
        .phdrs
        .iter()
        .copied()
        .filter(|p| p.kind == PT_LOAD)
        .collect();
    let [text, load_relro, data] = loads.as_slice() else {
        return Err(format!(
            "{} PT_LOAD segments, expected 3 from orbis.ld",
            loads.len()
        ));
    };
    let relro = *elf
        .phdrs
        .iter()
        .find(|p| p.kind == PT_GNU_RELRO)
        .ok_or("no PT_GNU_RELRO")?;
    let interp = elf.phdrs.iter().find(|p| p.kind == PT_INTERP).copied();
    let pltgot = elf.dynval(DT_PLTGOT).ok_or("no DT_PLTGOT")?;
    // PT_SCE_RELRO swallows the page the GOT sits on, and the data segment starts after it.
    let relro_end = (pltgot & !(PAGE - 1)) + PAGE;
    if load_relro.vaddr != relro.vaddr || load_relro.filesz != relro.filesz {
        return Err("the second PT_LOAD is not PT_GNU_RELRO's range".into());
    }
    if !(data.vaddr <= pltgot && pltgot < data.vaddr + data.filesz) {
        return Err(format!("DT_PLTGOT 0x{pltgot:x} is not in the data segment"));
    }
    let shift = relro_end
        .checked_sub(data.vaddr)
        .filter(|s| *s > 0 && s % PAGE == 0)
        .ok_or("the GOT page is not a whole page ahead of the data segment")?;
    let bss: u64 = elf
        .shdrs
        .iter()
        .filter(|s| s.kind == SHT_NOBITS && s.flags & SHF_ALLOC != 0 && s.flags & SHF_TLS == 0)
        .filter(|s| data.vaddr <= s.addr && s.addr < data.vaddr + data.memsz)
        .map(|s| s.size)
        .sum();

    let mut out_text = *text;
    out_text.filesz = align(text.filesz, PAGE);
    out_text.memsz = out_text.filesz;
    let out_relro = Phdr {
        kind: PT_SCE_RELRO,
        flags: 0x4,
        offset: relro.offset,
        vaddr: relro.vaddr,
        paddr: relro.paddr,
        filesz: relro_end - relro.vaddr,
        memsz: relro_end - relro.vaddr,
        align: PAGE,
    };
    let mut out_data = *data;
    out_data.offset += shift;
    out_data.vaddr += shift;
    out_data.paddr += shift;
    out_data.filesz -= shift;
    out_data.memsz = out_data.filesz + align(bss, 16);

    let param_at = out_data.offset as usize;
    let param_size = u64_at(&elf.data, param_at);
    if param_size < 0x18 || u32_at(&elf.data, param_at + 8) != MODULEPARAM_MAGIC {
        return Err("no module parameter block at the start of the data segment".into());
    }
    let out_param = Phdr {
        kind: PT_SCE_MODULEPARAM,
        flags: 0x4,
        offset: out_data.offset,
        vaddr: out_data.vaddr,
        paddr: out_data.paddr,
        filesz: param_size,
        memsz: param_size,
        align: 8,
    };

    let (st, symtab, nsym, index) = build_symbols(elf, exports, original, spec);
    let hashtab = sce_hash(nsym);
    let jmprel = relocate(elf, elf.dynval(DT_JMPREL), elf.dynval(DT_PLTRELSZ), &index)?;
    let rela = relocate(elf, elf.dynval(DT_RELA), elf.dynval(DT_RELASZ), &index)?;

    let mut blob = BRAND.to_vec();
    blob.resize(0x18, 0);
    let mut off = BTreeMap::new();
    let mut sizes = BTreeMap::new();
    for (name, payload, al) in [
        ("strtab", &st.buf, 1),
        ("symtab", &symtab, 8),
        ("jmprel", &jmprel, 8),
        ("rela", &rela, 8),
        ("hash", &hashtab, 8),
    ] {
        let at = align(blob.len() as u64, al);
        blob.resize(at as usize, 0);
        off.insert(name, at);
        sizes.insert(name, payload.len() as u64);
        blob.extend(payload);
    }
    // PT_DYNAMIC lives inside PT_SCE_DYNLIBDATA, and its p_vaddr is its p_offset.
    let dyn_rel = align(blob.len() as u64, 16);
    let dynlib_offset = elf.data.len() as u64;
    let dynamic = build_dynamic(elf, &off, &sizes, &st, original, spec);
    let dyn_off = dynlib_offset + dyn_rel;
    blob.resize(dyn_rel as usize, 0);
    blob.extend(&dynamic);
    let dynlen = dynamic.len() as u64;
    let out_dynamic = Phdr {
        kind: PT_DYNAMIC,
        flags: 0x6,
        offset: dyn_off,
        vaddr: dyn_off,
        paddr: dyn_off,
        filesz: dynlen,
        memsz: dynlen,
        align: 8,
    };
    let out_dynlib = Phdr {
        kind: PT_SCE_DYNLIBDATA,
        flags: 0x4,
        offset: dynlib_offset,
        vaddr: 0,
        paddr: 0,
        filesz: blob.len() as u64,
        memsz: 0,
        align: 0x10,
    };

    let mut phdrs = vec![out_text, out_relro, out_data, out_param, out_dynamic];
    phdrs.extend(interp);
    phdrs.extend(elf.phdrs.iter().copied().filter(|p| p.kind == PT_TLS));
    phdrs.extend(
        elf.phdrs
            .iter()
            .copied()
            .filter(|p| p.kind == PT_GNU_EH_FRAME),
    );
    phdrs.push(out_dynlib);

    let mut out = elf.data.clone();
    out[7] = SCE_ABIVERSION;
    out[16..18].copy_from_slice(&ET_SCE_DYNAMIC.to_le_bytes());
    out[0x38..0x3a].copy_from_slice(&(phdrs.len() as u16).to_le_bytes());
    let need = elf.phoff + phdrs.len() * elf.phentsize;
    let first = elf
        .phdrs
        .iter()
        .filter(|p| p.kind == PT_LOAD)
        .map(|p| p.offset)
        .min()
        .unwrap_or(0);
    if need as u64 > first {
        return Err(format!(
            "{} program headers do not fit before the first segment",
            phdrs.len()
        ));
    }
    for (i, p) in phdrs.iter().enumerate() {
        let at = elf.phoff + i * elf.phentsize;
        out[at..at + 56].copy_from_slice(&p.pack());
    }
    // The .dynamic section header follows its segment into the new blob.
    if let Some(sd) = elf.shdrs.iter().find(|s| s.name == ".dynamic") {
        let base = elf.shoff + sd.index * elf.shentsize;
        for (k, v) in [dyn_off, dyn_off, dynlen].into_iter().enumerate() {
            out[base + 0x10 + k * 8..base + 0x18 + k * 8].copy_from_slice(&v.to_le_bytes());
        }
    }
    out.extend(blob);
    Ok(out)
}

// --- PS5 ------------------------------------------------------------------------------------------

/// The ELF tags a PS5 module is given anew; every other tag lld wrote is kept as it is.
const DT_NEEDED: u64 = 1;
const DT_HASH: u64 = 4;
const DT_STRTAB: u64 = 5;
const DT_SYMTAB: u64 = 6;
const DT_STRSZ: u64 = 10;
const DT_SYMENT: u64 = 11;
const DT_SONAME: u64 = 14;
const DT_GNU_HASH: u64 = 0x6FFF_FEF5;

/// The layout of a PS5 module (ATL-66.1), as the 7.00 dump's modules are laid out and as
/// atlas-shared names their tags, and nothing of their bytes: lld's output with its own
/// relocations, PLT and GOT where lld put them; a new string and symbol table, the symbols in
/// lld's `.dynsym` order (so no relocation moves) and named `<nid>#<lib>#<mod>`; one-bucket
/// `DT_HASH`; a new dynamic array with the standard tables by address and PS5's module and library
/// tags, the whole in a `PT_LOAD` of no access at the end, as the dump's are; the module param as
/// `PT_SCE_MODULEPARAM`; no `PT_SCE_DYNLIBDATA` and no section headers.
///
/// The ids, as the dump's: the module itself 0, the library it exports 1 (`<nid>#B#A`), and, when
/// it imports, the library 0 of the needed module 1 (`<nid>#A#B`), distinct from those.
fn make_ps5(elf: &Elf, exports: &[Sym], original: &str, spec: &Spec) -> Result<Vec<u8>, String> {
    let exported: BTreeMap<&str, ()> = exports.iter().map(|s| (s.name.as_str(), ())).collect();
    let mut st = Strtab::new();
    let module = st.add(spec.module);
    let soname = st.add(&format!("{}.prx", spec.module));
    let file = st.add(original);
    let from = spec
        .imports_from
        .map(|lib| (st.add(lib), st.add(&format!("{lib}.prx"))));
    let mut syms: Vec<(u64, u8, u8, u16, u64, u64)> = Vec::new();
    let mut named = BTreeMap::new();
    for s in &elf.dynsym {
        let name = if s.idx == 0 {
            String::new()
        } else if !s.defined() && matches!(s.bind(), 1 | 2) && spec.imports_from.is_some() {
            format!("{}#{}#{}", crate::nid(&s.name), sce_id(0), sce_id(1))
        } else if s.defined() && exported.contains_key(s.name.as_str()) {
            named.insert(s.name.as_str(), ());
            format!("{}#{}#{}", crate::nid(&s.name), sce_id(1), sce_id(0))
        } else {
            s.name.clone()
        };
        syms.push((st.add(&name), s.info, s.other, s.shndx, s.value, s.size));
    }
    // An export lld kept out of `.dynsym` goes after it, where no relocation names it.
    for s in exports
        .iter()
        .filter(|s| !named.contains_key(s.name.as_str()))
    {
        let name = format!("{}#{}#{}", crate::nid(&s.name), sce_id(1), sce_id(0));
        syms.push((st.add(&name), s.info, s.other, s.shndx, s.value, s.size));
    }
    let mut symtab = Vec::new();
    for (name, info, other, shndx, value, size) in &syms {
        symtab.extend((*name as u32).to_le_bytes());
        symtab.push(*info);
        symtab.push(*other);
        symtab.extend(shndx.to_le_bytes());
        symtab.extend(value.to_le_bytes());
        symtab.extend(size.to_le_bytes());
    }
    let hash = sce_hash(syms.len() as u32);

    let loads: Vec<&Phdr> = elf.phdrs.iter().filter(|p| p.kind == PT_LOAD).collect();
    let end = loads
        .iter()
        .map(|p| p.vaddr + p.memsz)
        .max()
        .ok_or("no PT_LOAD")?;
    let vaddr = align(end, PAGE);
    let offset = align(elf.data.len() as u64, PAGE);
    let mut blob = Vec::new();
    let mut place = |payload: &[u8], al: u64| {
        let at = align(blob.len() as u64, al);
        blob.resize(at as usize, 0);
        blob.extend(payload);
        vaddr + at
    };
    let strtab_at = place(&st.buf, 1);
    let symtab_at = place(&symtab, 8);
    let hash_at = place(&hash, 8);

    let mut t: Vec<(u64, u64)> = Vec::new();
    if let Some((lib, needed)) = from {
        t.push((DT_NEEDED, needed));
        // Version 1.1 of module 1, version 1 of library 0, as the dump's needed modules are written.
        t.push((
            DT_PS5_NEEDED_MODULE,
            (1 << 48) | (1 << 40) | (1 << 32) | lib,
        ));
        t.push((DT_PS5_IMPORT_LIB, (1 << 32) | lib));
        t.push((DT_SCE_IMPORT_LIB_ATTR, 0x9));
    }
    t.push((DT_SONAME, soname));
    t.push((DT_PS5_MODULE_INFO, (1 << 40) | (1 << 32) | module));
    t.push((DT_PS5_ORIGINAL_FILENAME, file));
    t.push((DT_PS5_EXPORT_LIB, (1 << 48) | (1 << 32) | module));
    t.push((DT_SCE_EXPORT_LIB_ATTR, (1 << 48) | 0x1));
    for &(tag, v) in &elf.dynamic {
        if !matches!(
            tag,
            DT_NEEDED
                | DT_HASH
                | DT_STRTAB
                | DT_SYMTAB
                | DT_STRSZ
                | DT_SYMENT
                | DT_SONAME
                | DT_GNU_HASH
        ) {
            t.push((tag, v));
        }
    }
    t.push((DT_SYMTAB, symtab_at));
    t.push((DT_SYMENT, 24));
    t.push((DT_STRTAB, strtab_at));
    t.push((DT_STRSZ, st.buf.len() as u64));
    t.push((DT_HASH, hash_at));
    t.push((DT_SCE_SYMTABSZ, symtab.len() as u64));
    t.push((DT_SCE_HASHSZ, hash.len() as u64));
    t.push((0, 0));
    let dynamic: Vec<u8> = t
        .iter()
        .flat_map(|(a, b)| a.to_le_bytes().into_iter().chain(b.to_le_bytes()))
        .collect();
    let dynamic_at = place(&dynamic, 16);
    let dynlen = dynamic.len() as u64;

    let tables = Phdr {
        kind: PT_LOAD,
        flags: 0,
        offset,
        vaddr,
        paddr: vaddr,
        filesz: blob.len() as u64,
        memsz: blob.len() as u64,
        align: PAGE,
    };
    let out_dynamic = Phdr {
        kind: PT_DYNAMIC,
        flags: 0x6,
        offset: offset + (dynamic_at - vaddr),
        vaddr: dynamic_at,
        paddr: dynamic_at,
        filesz: dynlen,
        memsz: dynlen,
        align: 8,
    };
    let param = elf
        .shdrs
        .iter()
        .find(|s| s.name == ".data.sce_module_param")
        .ok_or("no .data.sce_module_param")?;
    let param_size = u64_at(&elf.data, param.offset as usize);
    if param_size < 0x18 || u32_at(&elf.data, param.offset as usize + 8) != MODULEPARAM_MAGIC {
        return Err("no module parameter block in .data.sce_module_param".into());
    }
    let out_param = Phdr {
        kind: PT_SCE_MODULEPARAM,
        flags: 0x4,
        offset: param.offset,
        vaddr: param.addr,
        paddr: param.addr,
        filesz: param_size,
        memsz: param_size,
        align: 8,
    };
    let mut phdrs: Vec<Phdr> = elf
        .phdrs
        .iter()
        .map(|p| {
            if p.kind == PT_DYNAMIC {
                out_dynamic
            } else {
                *p
            }
        })
        .collect();
    phdrs.push(out_param);
    phdrs.push(tables);

    let mut out = elf.data.clone();
    out[7] = SCE_ABIVERSION;
    out[16..18].copy_from_slice(&ET_SCE_DYNAMIC.to_le_bytes());
    out[0x38..0x3a].copy_from_slice(&(phdrs.len() as u16).to_le_bytes());
    // No section headers, as the dump's modules have none: nothing reads one.
    out[0x28..0x30].copy_from_slice(&0u64.to_le_bytes());
    out[0x3c..0x40].copy_from_slice(&[0; 4]);
    let need = elf.phoff + phdrs.len() * elf.phentsize;
    let first = loads.iter().map(|p| p.offset).min().unwrap_or(0);
    if need as u64 > first {
        return Err(format!(
            "{} program headers do not fit before the first segment",
            phdrs.len()
        ));
    }
    for (i, p) in phdrs.iter().enumerate() {
        let at = elf.phoff + i * elf.phentsize;
        out[at..at + 56].copy_from_slice(&p.pack());
    }
    out.resize(offset as usize, 0);
    out.extend(blob);
    Ok(out)
}

/// The clang pins.toml pins. ⚠ Missing it is a failure, never a skip.
fn clang() -> Result<PathBuf, String> {
    Ok(crate::pins::llvm_bin()?.join("clang"))
}

/// The synthetic sources and the linker script, `crates/atlas-testkit/synthetic`.
pub fn synthetic_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("synthetic")
}

/// tiny.c built into `<out>/tiny.oelf`.
/// `extra` goes to the compiler (`-DTINY_FOURTH_ARG` for the variant).
pub fn build(out: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    build_spec(
        out,
        extra,
        &Spec {
            source: "tiny.c",
            stem: "tiny",
            module: MODULE,
            exports: EXPORTS,
            imports_from: None,
        },
    )
}

/// As [`build`], exporting `also` beside [`EXPORTS`]: functions a `-D` flag adds to tiny.c.
pub fn build_exporting(out: &Path, extra: &[&str], also: &[&str]) -> Result<PathBuf, String> {
    let exports: Vec<&str> = EXPORTS.iter().chain(also).copied().collect();
    build_spec(
        out,
        extra,
        &Spec {
            source: "tiny.c",
            stem: "tiny",
            module: MODULE,
            exports: &exports,
            imports_from: None,
        },
    )
}

/// As [`build_exporting`], as the module and library `module` instead of libSceTiny: a library the
/// base build does not export (ps4-abi ABI-154).
pub fn build_exporting_as(
    out: &Path,
    extra: &[&str],
    also: &[&str],
    module: &str,
) -> Result<PathBuf, String> {
    let exports: Vec<&str> = EXPORTS.iter().chain(also).copied().collect();
    build_spec(
        out,
        extra,
        &Spec {
            source: "tiny.c",
            stem: "tiny",
            module,
            exports: &exports,
            imports_from: None,
        },
    )
}

/// `raw` with its export `name` under the NID of `under`, which it exports too: one NID at two
/// addresses, as a module exports one from two of its libraries (atl-107.56).
pub fn export_under(raw: &[u8], name: &str, under: &str) -> Result<Vec<u8>, String> {
    let (from, to) = (crate::nid(name), crate::nid(under));
    let from = format!("{from}#");
    let mut out = raw.to_vec();
    let at: Vec<usize> = (0..raw.len().saturating_sub(from.len()))
        .filter(|&i| raw[i..].starts_with(from.as_bytes()))
        .collect();
    let [at] = at[..] else {
        return Err(format!("{name}: {} symbols named {from}", at.len()));
    };
    out[at..at + to.len()].copy_from_slice(to.as_bytes());
    Ok(out)
}

/// `raw` with its function symbols at address `from` moved to `to`: two NIDs at one address, as a
/// module exports one function under two names (atl-107.56).
pub fn move_symbols(raw: &[u8], from: u64, to: u64) -> Result<Vec<u8>, String> {
    const FUNCTION: u8 = 0x12;
    let mut out = raw.to_vec();
    // An Elf64_Sym: name (4), info, other, section (2), value (8), size (8).
    let moved: Vec<usize> = (0..raw.len().saturating_sub(24))
        .filter(|&i| {
            raw[i + 4] == FUNCTION && raw[i + 5] == 0 && raw[i + 8..i + 16] == from.to_le_bytes()
        })
        .collect();
    for i in &moved {
        out[i + 8..i + 16].copy_from_slice(&to.to_le_bytes());
    }
    if moved.is_empty() {
        return Err(format!("no function symbol at {from:#x}"));
    }
    Ok(out)
}

/// ATL-100.7 (decision-31): tiny.c built as the module and library `module`, exporting `exports`
/// alone, none of [`EXPORTS`] unless named: a copy of tiny's code in another image, whose
/// functions are the same code as tiny's and only those named are known there. `extra` goes to
/// the compiler (`-DTINY_COPY` adds exportable names for functions tiny keeps to itself).
pub fn build_copy_as(
    out: &Path,
    extra: &[&str],
    exports: &[&str],
    module: &str,
) -> Result<PathBuf, String> {
    build_spec(
        out,
        extra,
        &Spec {
            source: "tiny.c",
            stem: "tiny",
            module,
            exports,
            imports_from: None,
        },
    )
}

/// tiny.c built as a PS5 module, `<out>/tiny.ps5.prx` (ATL-66.1): what [`build`] builds, laid out
/// as the 7.00 dump's modules are (no `PT_SCE_DYNLIBDATA`, the standard tables, PS5's module and
/// library tags; see `make_ps5`). `extra` goes to the compiler.
pub fn build_ps5(out: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    build_ps5_exporting(out, extra, &[])
}

/// As [`build_ps5`], exporting `also` beside [`EXPORTS`]: functions a `-D` flag adds to tiny.c, as
/// [`build_exporting`] does on PS4.
pub fn build_ps5_exporting(out: &Path, extra: &[&str], also: &[&str]) -> Result<PathBuf, String> {
    build_ps5_exporting_as(out, extra, also, MODULE)
}

/// As [`build_ps5_exporting`], as the module and library `module` instead of libSceTiny, as
/// [`build_exporting_as`] does on PS4: a PS5 library's native file exports it under the plain name
/// or under one of its own (atl-107.91).
pub fn build_ps5_exporting_as(
    out: &Path,
    extra: &[&str],
    also: &[&str],
    module: &str,
) -> Result<PathBuf, String> {
    let exports: Vec<&str> = EXPORTS.iter().chain(also).copied().collect();
    build_laid_out(
        out,
        extra,
        &Spec {
            source: "tiny.c",
            stem: "tiny",
            module,
            exports: &exports,
            imports_from: None,
        },
        true,
    )
}

/// tiny_caller.c built as a PS5 module, `<out>/tiny_caller.ps5.prx`: module libSceTinyCaller,
/// importing tiny.c's exports from libSceTiny by NID, as [`build_caller`] does on PS4.
pub fn build_caller_ps5(out: &Path) -> Result<PathBuf, String> {
    build_caller_ps5_as(out, &[], CALLER_MODULE)
}

/// As [`build_caller_ps5`], as the module and library `module`; `extra` goes to the compiler. A PS5
/// library that lies in two files is two such modules with different code (atl-107.91).
pub fn build_caller_ps5_as(out: &Path, extra: &[&str], module: &str) -> Result<PathBuf, String> {
    let mut flags = vec!["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    flags.extend(extra);
    build_laid_out(
        out,
        &flags,
        &Spec {
            source: "tiny_caller.c",
            stem: "tiny_caller",
            module,
            exports: CALLER_EXPORTS,
            imports_from: Some(MODULE),
        },
        true,
    )
}

/// `elf` in a SELF laid out as the PS5 titles' are (ATL-69, the survey of PPSA01341 and PPSA15552):
/// PS4's 0x20-byte header (magic 4f153d1d, 0, 1, 1, 0x12, key type 0x101), one 0x20-byte entry per
/// program header with bytes in the file (flags: signed, bit 11, the header's index from bit 20; not
/// encrypted, not compressed), the ELF header and program headers in plaintext, aligned to 16 a
/// 0x40-byte block (0x3100000000000002, 1, 0, 0, then `digest`, the 32 bytes where such a SELF
/// records the sha256 of the ELF it was made from), then each entry's bytes, aligned to 16. The
/// test gives the digest, so a recorded sha256 that is not the ELF's is built as easily.
pub fn in_self(elf: &[u8], digest: [u8; 32]) -> Vec<u8> {
    let u16_at = |at: usize| usize::from(u16::from_le_bytes([elf[at], elf[at + 1]]));
    let u64_at = |at: usize| {
        usize::try_from(u64::from_le_bytes(
            elf[at..at + 8].try_into().expect("8 bytes"),
        ))
        .expect("an offset")
    };
    let (phoff, phentsize, phnum) = (u64_at(0x20), u16_at(0x36), u16_at(0x38));
    let segments: Vec<(usize, usize, usize)> = (0..phnum)
        .map(|i| {
            let at = phoff + i * phentsize;
            (i, u64_at(at + 0x08), u64_at(at + 0x20))
        })
        .filter(|s| s.2 > 0)
        .collect();
    let mut out = vec![0u8; 0x20 + segments.len() * 0x20];
    out[..12].copy_from_slice(&[0x4f, 0x15, 0x3d, 0x1d, 0, 1, 1, 0x12, 1, 1, 0, 0]);
    out[0x18..0x1a].copy_from_slice(&(segments.len() as u16).to_le_bytes());
    out[0x1a..0x1c].copy_from_slice(&0x22u16.to_le_bytes());
    out.extend_from_slice(&elf[..phoff + phnum * phentsize]);
    out.resize(out.len().next_multiple_of(16), 0);
    for word in [0x3100_0000_0000_0002u64, 1, 0, 0] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&digest);
    for (n, &(id, offset, size)) in segments.iter().enumerate() {
        out.resize(out.len().next_multiple_of(16), 0);
        let at = out.len();
        out.extend_from_slice(&elf[offset..offset + size]);
        let entry = 0x20 + n * 0x20;
        let flags = 4u64 | (1 << 11) | ((id as u64) << 20);
        for (k, v) in [flags, at as u64, size as u64, size as u64]
            .iter()
            .enumerate()
        {
            out[entry + k * 8..entry + k * 8 + 8].copy_from_slice(&v.to_le_bytes());
        }
    }
    let len = out.len() as u64;
    out[0x10..0x18].copy_from_slice(&len.to_le_bytes());
    out
}

/// tiny_caller.c built into `<out>/tiny_caller.oelf`: module libSceTinyCaller, importing tiny.c's
/// exports from libSceTiny by NID (ps4-abi ABI-65).
pub fn build_caller(out: &Path) -> Result<PathBuf, String> {
    // .eh_frame_hdr, the only account of function boundaries callsites.rs reads.
    build_spec(
        out,
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &Spec {
            source: "tiny_caller.c",
            stem: "tiny_caller",
            module: CALLER_MODULE,
            exports: CALLER_EXPORTS,
            imports_from: Some(MODULE),
        },
    )
}

/// A separate synthetic caller for the thunk signature evidence gate; standard recordings stay fixed.
pub fn build_thunk_caller(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-DTINY_SIGNATURE_THUNKS",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "tiny_caller.c",
            stem: "tiny_caller",
            module: CALLER_MODULE,
            exports: &[
                "sceTinyThunkCaller",
                "sceTinyThunkTwoCaller",
                "sceTinyThunkTrailingCaller",
                "sceTinyThunkAliasCaller",
                "sceTinyThunkConditionalCaller",
                "sceTinyCallerOne",
            ],
            imports_from: Some(MODULE),
        },
    )
}

/// As [`build_caller`], with a function that calls an import while its own second argument is still in
/// its register (atl-107.87); standard recordings stay fixed.
pub fn build_leftover_caller(out: &Path) -> Result<PathBuf, String> {
    let mut exports = CALLER_EXPORTS.to_vec();
    exports.push("sceTinyCallerKeeps");
    build_spec(
        out,
        &[
            "-DTINY_LEFTOVER",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "tiny_caller.c",
            stem: "tiny_caller",
            module: CALLER_MODULE,
            exports: &exports,
            imports_from: Some(MODULE),
        },
    )
}

/// As [`build_caller`], as the module `module`, importing tiny.c's exports from the library
/// `imports_from`: a caller of a library built from tiny.c under another name (ps4-abi ABI-136.22).
pub fn build_caller_as(out: &Path, module: &str, imports_from: &str) -> Result<PathBuf, String> {
    build_spec(
        out,
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &Spec {
            source: "tiny_caller.c",
            stem: "tiny_caller",
            module,
            exports: CALLER_EXPORTS,
            imports_from: Some(imports_from),
        },
    )
}

/// field_user.c built into `<out>/field_user.oelf`: module libSceTinyUser, which gives a structure
/// to `import` of the library `imports_from` and tests a field of it (atl-107.96).
pub fn build_field_user(out: &Path, import: &str, imports_from: &str) -> Result<PathBuf, String> {
    let import = format!("-DFIELD_IMPORT=\"{import}\"");
    build_spec(
        out,
        &[
            &import,
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "field_user.c",
            stem: "field_user",
            module: "libSceTinyUser",
            exports: &[
                "sceTinyUserReads",
                "sceTinyUserTests",
                "sceTinyUserFrame",
                "sceTinyUserClears",
                "sceTinyUserGivesOn",
                "sceTinyUserIndirect",
                "sceTinyUserAgain",
                "sceTinyUserRecurs",
                "sceTinyUserHandsOut",
                "sceTinyUserAlone",
                "sceTinyUserFills",
                "sceTinyUserFillsOther",
                "sceTinyUserFillsSome",
                "sceTinyUserExchanges",
                "sceTinyUserGivesOuter",
                "sceTinyUserCallsOuter",
                "sceTinyUserJumpsOuter",
                "sceTinyUserTable",
                "sceTinyUserStores",
                "sceTinyUserStoresAndCalls",
                "sceTinyUserGivesTwice",
                "sceTinyUserIndex",
                "sceTinyUserMasks",
                "sceTinyUserSigns",
                "sceTinyUserCompares",
                "sceTinyUserReuses",
                "sceTinyUserWays",
                "sceTinyUserMoves",
                "sceTinyUserOthers",
                "sceTinyUserBytes",
                "sceTinyUserThread",
                "sceTinyUserTails",
                "sceTinyUserTailsPart",
                "sceTinyUserReturned",
                "sceTinyUserLeftOver",
                "sceTinyUserLeftIn",
                "sceTinyUserSystem",
                "sceTinyUserGlobal",
                "sceTinyUserBelow",
                "sceTinyUserWritesFar",
                "sceTinyUserJumps",
                "sceTinyUserWritesThrough",
                "sceTinyUserTakesTwo",
                "sceTinyUserTailOther",
                "sceTinyUserTailField",
                "sceTinyUserTailPart",
                "sceTinyUserPart",
                "sceTinyUserReturns",
                "sceTinyUserAligns",
                "sceTinyUserPushes",
                "sceTinyUserLeaves",
                "sceTinyUserLoosens",
                "sceTinyUserGivesInside",
                "sceTinyUserStoresFirst",
                "sceTinyUserGivesNear",
                "sceTinyUserLoadsBack",
                "sceTinyUserLeftTo",
                "sceTinyUserLetsStore",
                "sceTinyUserHigh",
                "sceTinyUserBackLeft",
                "sceTinyUserBackOwn",
                "sceTinyUserBackStack",
                "sceTinyUserBackTailsPart",
                "sceTinyUserFillsTailPart",
                "sceTinyUserBackAgain",
                "sceTinyUserBackStoresThere",
                "sceTinyUserBackDeep",
                "sceTinyUserBackMaybe",
                "sceTinyUserBackSystemFourth",
                "sceTinyUserBackThrough",
                "sceTinyUserBackNew",
                "sceTinyUserBackRecurs",
                "sceTinyUserStoresArgument",
                "sceTinyUserGoesOn",
                "sceTinyUserNumber",
                "sceTinyUserBackWrites",
                "sceTinyUserBackWritesOn",
                "sceTinyUserBackIndexes",
                "sceTinyUserBackMade",
                "sceTinyUserBackKept",
                "sceTinyUserBackSpilled",
                "sceTinyUserBackGiven",
                "sceTinyUserBackSecond",
                "sceTinyUserBackUnused",
                "sceTinyUserBackTested",
                "sceTinyUserBackToRead",
                "sceTinyUserBackToNone",
                "sceTinyUserBackSpillsThere",
                "sceTinyUserBackOfRead",
                "sceTinyUserBackOfTable",
                "sceTinyUserBackVector",
                "sceTinyUserBackSystem",
                "sceTinyUserBackPart",
                "sceTinyUserBackPasses",
                "sceTinyUserBackOneWay",
                "sceTinyUserNearTakes",
                "sceTinyUserInsideNear",
                "sceTinyUserPair",
                "sceTinyUserStoresBefore",
                "sceTinyUserBackBefore",
                "sceTinyUserSpills",
                "sceTinyUserSame",
                "sceTinyUserWritesSecond",
                "sceTinyUserTestsNear",
                "sceTinyUserLeftNot",
                "sceTinyUserWidens",
                "sceTinyUserRealigns",
                "sceTinyUserWritesFirst",
                "sceTinyUserStoresIt",
                "sceTinyUserCallsPath",
                "sceTinyUserJumpsBack",
                "sceTinyUserMovesBack",
                "sceTinyUserTailsOff",
                "sceTinyUserPushed",
                "sceTinyUserMoved",
                "sceTinyUserTailOff",
                "sceTinyUserWritesStack",
                "sceTinyUserStoresOuter",
                "sceTinyUserFillsStored",
                "sceTinyUserKeepsOuter",
                "sceTinyUserFillsKept",
                "sceTinyUserStoresFar",
                "sceTinyUserBetweenStored",
                "sceTinyUserFillsFar",
                "sceTinyUserKeepsFar",
                "sceTinyUserBetweenKept",
                "sceTinyUserFillsNear",
                "sceTinyUserLoadsOuter",
                "sceTinyUserFillsLoaded",
                "sceTinyUserGivesBoth",
                "sceTinyUserFillsBoth",
                "sceTinyUserGivesOther",
                "sceTinyUserFillsOne",
                "sceTinyUserGivesCell",
                "sceTinyUserFillsCell",
                "sceTinyUserFillsExported",
                "sceTinyUserFillsAlone",
                "sceTinyUserCopiesDown",
                "sceTinyUserCopiesUp",
                "sceTinyUserCopiesEither",
                "sceTinyUserResets",
                "sceTinyUserResetsField",
                "sceTinyUserResetsNext",
                "sceTinyUserResetsOther",
                "sceTinyUserCallsMaybe",
                "sceTinyUserMaybeWrites",
                "sceTinyUserWritesOwn",
                "sceTinyUserIndexesOwn",
                "sceTinyUserOtherFills",
                "sceTinyUserOtherLoaded",
                "sceTinyUserOtherClears",
                "sceTinyUserComparesFirst",
                "sceTinyUserComparesZero",
                "sceTinyUserOtherThenClears",
                "sceTinyUserMember",
                "sceTinyUserKeeps",
                "sceTinyUserChecks",
                "sceTinyUserTwo",
            ],
            imports_from: Some(imports_from),
        },
    )
}

/// The module and library of [`build_passes`].
pub const PASSES: &str = "libScePasses";
/// The module of [`build_passes_user`].
pub const PASSES_USER: &str = "libScePassesUser";

/// passes.c built into `<out>/passes.oelf`: module [`PASSES`], whose functions give their
/// parameters to a system call, each in its own way (atl-107.92).
pub fn build_passes(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &Spec {
            source: "passes.c",
            stem: "passes",
            module: PASSES,
            exports: &[
                "scePassesThree",
                "scePassesTwo",
                "scePassesChanges",
                "scePassesSometimes",
                "scePassesBothWays",
                "scePassesLate",
                "scePassesElsewhere",
                "scePassesImports",
                "scePassesItself",
                "scePassesNotTheFourth",
                "scePassesFourthLost",
                "scePassesReadsAfter",
                "scePassesReuses",
                "scePassesResult",
                "scePassesReadsLeft",
                "scePassesPartAfter",
                "scePassesJumps",
                "scePassesPart",
                "scePassesJumpsToReader",
                "scePassesCallsReader",
                "scePassesCallsFar",
                "scePassesJumpsToNothing",
                "scePassesCallsNothing",
                "scePassesCallsImport",
                "scePassesCallsLater",
                "scePassesCallsTwice",
                "scePassesToErrno",
                "scePassesToOther",
                "scePassesJumpsToErrno",
                "scePassesCallsErrno",
                "scePassesJumpsToHalfStub",
                "scePassesCallsHalfStub",
                "scePassesThenHalfStub",
                "scePassesThenStub",
                "scePassesErrnoReads",
                "scePassesErrnoHook",
                "scePassesErrnoTable",
                "scePassesReadsCopy",
                "scePassesReadsCopyFirst",
                "scePassesGivesCopy",
                "scePassesCopyInside",
                "scePassesReusesCopy",
                "scePassesInterrupts",
                "scePassesFourthUsed",
                "scePassesFourthOnly",
                "scePassesHook",
                "scePassesConditional",
                "scePassesCallsRegister",
                "scePassesCallsSystem",
                "scePassesDeep",
                "scePassesMiddle",
                "scePassesAgain",
                "scePassesPushes",
                "scePassesHalf",
                "scePassesStores",
                "scePassesThroughFirst",
                "scePassesLogs",
                "scePassesCounts",
                "scePassesSwitch",
                "scePassesSwitchFirst",
                "scePassesScratch",
                "scePassesScratchHook",
                "scePassesClosed",
                "scePassesClosedSome",
                "scePassesOpen",
                "scePassesBare",
                "scePassesNamed",
                "scePassesRaw",
                "scePassesRawRunsPushed",
                "scePassesInsideFallsOff",
                "scePassesRawReads",
                "scePassesRawDeep",
                "scePassesRawCalls",
                "scePassesRawCallsReader",
                "scePassesRawConditional",
                "scePassesRawStub",
                "scePassesRawCallsStub",
                "scePassesRawElsewhere",
                "scePassesRawRuns",
                "scePassesRawRunsToNothing",
                "scePassesRawBad",
                "scePassesRawBadAfter",
                "scePassesRawData",
                "scePassesRawImport",
                "scePassesRawUnknown",
                "scePassesInside",
                "scePassesInsideReads",
                "scePassesRawSome",
                "scePassesRawMany",
                "scePassesReturnsElsewhere",
                "scePassesReturnsHome",
                "scePassesReturnWritten",
                "scePassesReturnsFar",
                "scePassesJumpsPushed",
                "scePassesStubPushed",
            ],
            imports_from: None,
        },
    )
}

/// passes.c built as module [`PASSES_USER`], which calls the functions of [`PASSES`] (or of the
/// library `imports_from`), laid out for PS4 or, with `ps5`, for PS5 (atl-107.92).
pub fn build_passes_user(out: &Path, imports_from: &str, ps5: bool) -> Result<PathBuf, String> {
    build_laid_out(
        out,
        &[
            "-DPASSES_USER",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "passes.c",
            stem: "passes_user",
            module: PASSES_USER,
            exports: &[
                "scePassesUserCalls",
                "scePassesUserJumps",
                "scePassesUserOthers",
            ],
            imports_from: Some(imports_from),
        },
        ps5,
    )
}

/// libc_caller.c built into `<out>/libc_caller.oelf`: module libSceLibcCaller, importing memcpy by
/// NID from the library `imports_from` (ps4-abi ABI-162).
pub fn build_libc_caller(out: &Path, imports_from: &str) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "libc_caller.c",
            stem: "libc_caller",
            module: "libSceLibcCaller",
            exports: &[
                "sceLibcCallerCopy",
                "sceLibcCallerSwap",
                "sceLibcCallerNarrow",
                "sceLibcCallerExtra",
                "memmove",
                "sceLibcCallerMove",
                "ioctl",
                "sceLibcCallerIoctl",
                "sceLibcCallerIoctlVoid",
            ],
            imports_from: Some(imports_from),
        },
    )
}

/// locals.c built into `<out>/locals.oelf`: module libSceLocals, importing from libSceLibcInternal by
/// NID (ps4-abi ABI-166).
pub fn build_locals(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "locals.c",
            stem: "locals",
            module: "libSceLocals",
            exports: &["sceLocalsBuffer", "sceLocalsNull"],
            imports_from: Some("libSceLibcInternal"),
        },
    )
}

/// What canary.c publishes (ATL-24).
pub const CANARY_EXPORTS: &[&str] = &[
    "sceCanaryTime",
    "sceCanaryPlain",
    "sceCanaryExact",
    "sceCanaryOtherGlobal",
    "sceCanaryUnchecked",
    "sceCanaryScheduled",
];

/// canary.c built into `<out>/canary.oelf` with the compiler's stack protector
/// (`-fstack-protector-strong`, and `-mllvm -trap-unreachable` so a call that does not return is
/// followed by `ud2`): module libSceCanary, importing the guard, `__stack_chk_fail` and the rest by
/// NID from libkernel (ATL-24).
pub fn build_canary(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fstack-protector-strong",
            "-mllvm",
            "-trap-unreachable",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "canary.c",
            stem: "canary",
            module: "libSceCanary",
            exports: CANARY_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What readings.c publishes (ATL-27).
pub const READINGS_EXPORTS: &[&str] = &["sceReadingsDots", "sceReadingsFlags", "sceReadingsMode"];

/// What readings.c imports from libkernel by NID (ATL-27): functions nothing declares.
pub const READINGS_IMPORTS: &[&str] = &[
    "strchr",
    "sceReadingsOpen",
    "sceReadingsOther",
    "sceReadingsSetMode",
];

/// readings.c built into `<out>/readings.oelf`: module libSceReadings, whose calls pass constants
/// to functions it imports from libkernel by NID (ATL-27).
pub fn build_readings(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "readings.c",
            stem: "readings",
            module: "libSceReadings",
            exports: READINGS_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What jumps.c publishes (atl-107.76).
pub const JUMPS_EXPORTS: &[&str] = &[
    "sceJumpsByte",
    "sceJumpsNext",
    "sceJumpsPlain",
    "sceJumpsCold",
    "sceJumpsNear",
    "sceJumpsOpen",
    "sceJumpsTwo",
    "sceJumpsHidden",
    "sceJumpsCalls",
    "sceJumpsStep",
    "sceJumpsFront",
    "sceJumpsBack",
    "sceJumpsRecords",
    "sceJumpsOther",
    "sceJumpsMask",
    "sceJumpsMasked",
    "sceJumpsBoth",
    "sceJumpsLower",
    "sceJumpsShift",
    "sceJumpsNearer",
    "sceJumpsSpill",
    "sceJumpsFirst",
    "sceJumpsRare",
    "sceJumpsOpenRare",
    "sceJumpsSigned",
    "sceJumpsAnother",
    "sceJumpsBetween",
    "sceJumpsStale",
    "sceJumpsHigh",
    "sceJumpsPaths",
    "sceJumpsDead",
    "sceJumpsLost",
    "sceJumpsSilent",
    "sceJumpsInside",
    "sceJumpsChill",
    "sceJumpsPassed",
    "sceJumpsPointed",
    "sceJumpsRuns",
    "sceJumpsFar",
    "sceJumpsApart",
    "sceJumpsCaller",
    "sceJumpsChosen",
    "sceJumpsChosenTail",
    "sceJumpsTail",
    "sceJumpsKept",
    "sceJumpsWidth",
    "sceJumpsLong",
    "sceJumpsCool",
    "sceJumpsGarbled",
    "sceJumpsBase",
    "sceJumpsWild",
    "sceJumpsSingle",
    "sceJumpsBesides",
    "sceJumpsEither",
    "sceJumpsMiddle",
    "sceJumpsWords",
    "sceJumpsHoist",
    "sceJumpsSelf",
    "sceJumpsDatum",
    "sceJumpsTyped",
    "sceJumpsEarly",
    "sceJumpsVast",
    "sceJumpsWithin",
    "sceJumpsWithout",
    "sceJumpsAfter",
    "sceJumpsLoaded",
];

/// jumps.c built into `<out>/jumps.oelf`: module libSceJumps, whose jump tables lie one after
/// another (atl-107.76).
pub fn build_jumps(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &Spec {
            source: "jumps.c",
            stem: "jumps",
            module: "libSceJumps",
            exports: JUMPS_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What numbers.c publishes (atl-107.93).
const NUMBERS_EXPORTS: &[&str] = &[
    "sceNumbersCompares",
    "sceNumbersBits",
    "sceNumbersMember",
    "sceNumbersTwoWays",
    "sceNumbersOtherWays",
    "sceNumbersSwitch",
    "sceNumbersSwitchInCode",
    "sceNumbersIndex",
    "sceNumbersReturnsFromTable",
    "sceNumbersSearches",
    "sceNumbersReturns",
    "sceNumbersReturnsCalled",
    "sceNumbersDropsCalled",
    "sceNumbersStores",
    "sceNumbersHands",
    "sceNumbersHandsOther",
    "sceNumbersGives",
    "sceNumbersSeventh",
    "sceNumbersReadsExternal",
    "sceNumbersCallsImport",
    "sceNumbersValues",
    "sceNumbersValuesApart",
    "sceNumbersValuesSigned",
    "sceNumbersTexts",
    "sceNumbersMasks",
    "sceNumbersChanges",
    "sceNumbersStoresBytes",
    "sceNumbersCallsSearch",
    "sceNumbersCallsTwice",
    "sceNumbersTextsOrNone",
    "sceNumbersTextsElsewhere",
    "sceNumbersValuesTested",
    "sceNumbersHandsBit",
    "sceNumbersHandsByte",
    "sceNumbersHandsSigned",
];

/// numbers.c built into `<out>/numbers.oelf`: module libSceNumbers, whose functions name numbers in
/// each way that a value of a set of constants may cite (atl-107.93).
pub fn build_numbers(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &Spec {
            source: "numbers.c",
            stem: "numbers",
            module: "libSceNumbers",
            exports: NUMBERS_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What tail.c publishes (atl-107.80).
pub const TAIL_EXPORTS: &[&str] = &[
    "sceTailDatum",
    "sceTailKnown",
    "sceTailUnknown",
    "sceTailOnly",
    "sceTailOrdinary",
    "sceTailMaybe",
    "sceTailTwice",
    "sceTailSlot",
    "sceTailBare",
    "sceTailVariable",
    "sceTailStops",
    "sceTailOther",
    "sceTailOwn",
    "sceTailCaller",
];

/// tail.c built into `<out>/tail.oelf`: module libSceTail, whose functions end in jumps to its
/// imports (atl-107.80); with `large`, these are far from its code.
pub fn build_tail(out: &Path, large: bool) -> Result<PathBuf, String> {
    let mut flags = vec!["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    flags.extend(large.then_some("-DTAIL_LARGE"));
    build_spec(
        out,
        &flags,
        &Spec {
            source: "tail.c",
            stem: "tail",
            module: "libSceTail",
            exports: TAIL_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What named.c publishes (ATL-90).
pub const NAMED_EXPORTS: &[&str] = &[
    "sceNamedGetStatus",
    "sceNamedWait",
    "sceNamedFlags",
    "sceNamedFail",
];

/// What named.c imports from libkernel by NID (ATL-90): a function nothing declares.
pub const NAMED_IMPORTS: &[&str] = &["sceNamedReport"];

/// named.c built into `<out>/named.oelf`: module libSceNamed, whose constants a set or an error
/// code names (ATL-90).
pub fn build_named(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "named.c",
            stem: "named",
            module: "libSceNamed",
            exports: NAMED_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What cells.c publishes (ATL-28).
pub const CELLS_EXPORTS: &[&str] = &[
    "sceCellsTwice",
    "sceCellsLength",
    "sceCellsRead",
    "sceCellsSet",
];

/// cells.c built into `<out>/cells.oelf`: module libSceCells, whose globals hold pointers its own
/// data initialises (ATL-28).
pub fn build_cells(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "cells.c",
            stem: "cells",
            module: "libSceCells",
            exports: CELLS_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What instances.c exports (ATL-40).
pub const INSTANCES_EXPORTS: &[&str] = &["sceInstancesInit", "sceInstancesPeek"];

/// instances.c built into `<out>/instances.oelf`: module libSceInstances, with two globals of one
/// structure (ATL-40).
pub fn build_instances(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "instances.c",
            stem: "instances",
            module: "libSceInstances",
            exports: INSTANCES_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// What structures.c exports (ATL-42).
pub const STRUCTURES_EXPORTS: &[&str] = &["sceStructuresInit", "sceStructuresLength"];

/// structures.c built into `<out>/structures.oelf`: module libSceStructures, with one sysctl MIB
/// cache whose MIB an internal function is given by its address (ATL-42).
pub fn build_structures(out: &Path) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "structures.c",
            stem: "structures",
            module: "libSceStructures",
            exports: STRUCTURES_EXPORTS,
            imports_from: Some("libkernel"),
        },
    )
}

/// libc_calls.c built into `<out>/libc_calls.oelf`: module libSceLibcCalls, importing open and
/// ioctl by NID from the library `imports_from` (ps4-abi ABI-165).
pub fn build_libc_calls(out: &Path, imports_from: &str) -> Result<PathBuf, String> {
    build_spec(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "libc_calls.c",
            stem: "libc_calls",
            module: "libSceLibcCalls",
            exports: &[
                "sceLibcCallsOpen",
                "sceLibcCallsOpenOr",
                "sceLibcCallsIoctl",
                "sceLibcCallsStatus",
            ],
            imports_from: Some(imports_from),
        },
    )
}

/// The module and library kernel_calls.c is built as (ATL-88.8).
pub const KERNEL_CALLS_MODULE: &str = "libSceKernelCalls";

/// What kernel_calls.c exports (ATL-88.8), in its file's order: the stubs and stub calls, then the
/// calls of the functions stage 3 watches. `kernel_calls_stub_4` is a stub it does not export.
pub const KERNEL_CALLS_EXPORTS: &[&str] = &[
    "sceKernelCallsStub54",
    "sceKernelCallsNotAStub",
    "sceKernelCallsCallStub",
    "sceKernelCallsCallStub54",
    "sceKernelCallsCallNotAStub",
    "sceKernelCallsStubLoop",
    "sceKernelCallsInline20",
    "sceKernelCallsInlineLoad",
    "sceKernelCallsOpenCopy",
    "sceKernelCallsIoctlEither",
    "sceKernelCallsIndirect",
    "sceKernelCallsSysctlStack",
    "sceKernelCallsSevenBranches",
    "sceKernelCallsSixBranches",
    "sceKernelCallsTenMarks",
    "sceKernelCallsNineMarks",
    "sceKernelCallsOpenLiteral",
    "sceKernelCallsOpenPassed",
    "sceKernelCallsOpenWritable",
    "sceKernelCallsOpenStack",
    "sceKernelCallsOpenLoaded",
    "sceKernelCallsOpenIoctl",
    "sceKernelCallsIoctlPassed",
    "sceKernelCallsIoctlGlobal",
    "sceKernelCallsIoctlLoop",
    "sceKernelCallsSwitch",
    "sceKernelCallsSysctlMerged",
    "sceKernelCallsSysctlCount",
    "sceKernelCallsSysctlWritable",
    "sceKernelCallsByName",
    "sceKernelCallsByNameTail",
    "sceKernelCallsMmap",
    "sceKernelCallsSemOpen",
    "sceKernelCallsCreateSema",
    "sceKernelCallsAddress",
];

/// The functions kernel_calls.c imports from libkernel by NID of their plain names (ATL-88.8),
/// sorted. It also imports the variable `gKernelCallsExternal`, read through the GOT.
pub const KERNEL_CALLS_IMPORTS: &[&str] = &[
    "ioctl",
    "mmap",
    "open",
    "sceKernelCreateSema",
    "sem_open",
    "shm_unlink",
    "snprintf",
    "sysctl",
    "sysctlbyname",
];

/// kernel_calls.c built into `<out>/kernel_calls.oelf` (PS4 layout) or, with `ps5`,
/// `<out>/kernel_calls.ps5.prx`: module libSceKernelCalls, importing [`KERNEL_CALLS_IMPORTS`] by
/// NID from libkernel (ATL-88.8, the synthetic module of the kernel interface scan's tests).
pub fn build_kernel_calls(out: &Path, ps5: bool) -> Result<PathBuf, String> {
    build_laid_out(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source: "kernel_calls.c",
            stem: "kernel_calls",
            module: KERNEL_CALLS_MODULE,
            exports: KERNEL_CALLS_EXPORTS,
            imports_from: Some("libkernel"),
        },
        ps5,
    )
}

/// ATL-102: a synthetic stub of 612, or an importer with two internal callers and one export.
/// `removed` builds the control with the first import call removed.
pub fn build_kernel_syscall(
    out: &Path,
    ps5: bool,
    provider: bool,
    removed: bool,
) -> Result<PathBuf, String> {
    let mut flags = vec!["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    if provider {
        flags.push("-DPROVIDER");
    }
    if removed {
        flags.push("-DREMOVE_CALL");
    }
    build_laid_out(
        out,
        &flags,
        &Spec {
            source: "kernel_syscall.c",
            stem: "kernel_syscall",
            module: if provider {
                "libkernel"
            } else {
                "libSceSyscallCaller"
            },
            exports: if provider {
                &["syscallStub", "syscall_read"]
            } else {
                &["syscallEntry", "syscall_read"]
            },
            imports_from: Some("libkernel"),
        },
        ps5,
    )
}

/// The module and library identity_a.c is built as (ATL-100.1).
pub const IDENTITY_A_MODULE: &str = "libSceIdentityA";

/// The module and library identity_b.c is built as (ATL-100.1).
pub const IDENTITY_B_MODULE: &str = "libSceIdentityB";

/// What identity_a.c exports (ATL-100.1): the known functions identity_b.c copies, the floor's
/// edges and the jump-only shapes. identity_helper and identity_count_alias it does not export.
pub const IDENTITY_A_EXPORTS: &[&str] = &[
    "identity_external",
    "identity_mix",
    "identity_twin_one",
    "identity_twin_two",
    "identity_measure",
    "identity_count",
    "identity_greet",
    "identity_outer",
    "identity_callee",
    "identity_via",
    "identity_zero",
    "identity_floor16",
    "identity_floor15",
    "identity_floor3",
    "identity_jumps_internal",
    "identity_jumps_export",
    "identity_jumps_plt",
    "identity_jumps_slot",
    "identity_jumps_register",
    "identity_calls",
];

/// What identity_b.c exports (ATL-100.1): its padding and the two callees; every copy of
/// identity_a.c's code in it is unexported.
pub const IDENTITY_B_EXPORTS: &[&str] = &[
    "identity_padding",
    "identity_callee",
    "identity_callee_other",
];

/// The functions both identity images import from libkernel by NID of these names (ATL-100.1),
/// sorted. They also import the variable `gIdentityExternal`, read through the GOT.
pub const IDENTITY_IMPORTS: &[&str] = &["identity_len", "identity_show", "strlen"];

/// One of the two identity images (ATL-100.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentitySide {
    /// identity_a.c, libSceIdentityA: the known functions, exported.
    A,
    /// identity_b.c, libSceIdentityB: their copies, unexported and moved, and the copies that
    /// differ in one reference.
    B,
}

/// The optimisation level a synthetic module is compiled at. Every module but the ones a test
/// builds at another level is built at [`Opt::O1`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    O1,
    O2,
    Os,
}

impl Opt {
    /// The compiler's flag.
    pub fn flag(self) -> &'static str {
        match self {
            Opt::O1 => "-O1",
            Opt::O2 => "-O2",
            Opt::Os => "-Os",
        }
    }
}

/// identity_a.c or identity_b.c built at `opt` into `<out>/identity_a.oelf` (PS4 layout) or, with
/// `ps5`, `<out>/identity_a.ps5.prx` (`identity_b` likewise), importing [`IDENTITY_IMPORTS`] by NID
/// from libkernel (ATL-100.1, the synthetic images of the identity kind's tests, decision-31).
pub fn build_identity(
    out: &Path,
    side: IdentitySide,
    ps5: bool,
    opt: Opt,
) -> Result<PathBuf, String> {
    let (source, stem, module, exports) = match side {
        IdentitySide::A => (
            "identity_a.c",
            "identity_a",
            IDENTITY_A_MODULE,
            IDENTITY_A_EXPORTS,
        ),
        IdentitySide::B => (
            "identity_b.c",
            "identity_b",
            IDENTITY_B_MODULE,
            IDENTITY_B_EXPORTS,
        ),
    };
    build_at(
        out,
        &[
            "-fno-builtin",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &Spec {
            source,
            stem,
            module,
            exports,
            imports_from: Some("libkernel"),
        },
        ps5,
        opt,
    )
}

/// Every function the linked `.so` a build leaves beside its module (`<out>/<stem>.so`) defines,
/// exported or not, by name, with its address: where a test finds a function the module does not
/// export. The text is where the module has it in both layouts.
pub fn functions(so: &Path) -> Result<BTreeMap<String, u64>, String> {
    const STT_FUNC: u8 = 2;
    let elf = Elf::read(std::fs::read(so).map_err(|e| format!("{}: {e}", so.display()))?)?;
    Ok(elf
        .symtab
        .iter()
        .filter(|s| s.defined() && s.info & 0xf == STT_FUNC)
        .map(|s| (s.name.clone(), s.value))
        .collect())
}

fn build_spec(out: &Path, extra: &[&str], spec: &Spec) -> Result<PathBuf, String> {
    build_laid_out(out, extra, spec, false)
}

/// `spec` built at [`Opt::O1`], laid out as a PS4 module (`<stem>.oelf`) or, with `ps5`, as a PS5
/// one (`<stem>.ps5.prx`, [`make_ps5`]).
fn build_laid_out(out: &Path, extra: &[&str], spec: &Spec, ps5: bool) -> Result<PathBuf, String> {
    build_at(out, extra, spec, ps5, Opt::O1)
}

/// As [`build_laid_out`], at `opt`.
fn build_at(
    out: &Path,
    extra: &[&str],
    spec: &Spec,
    ps5: bool,
    opt: Opt,
) -> Result<PathBuf, String> {
    let here = synthetic_dir();
    // Its sha256 is pinned in pins.toml.
    let ldscript = here.join("sce.ld");
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let so = out.join(format!("{}.so", spec.stem));
    let done = Command::new(clang()?)
        .args([
            "--target=x86_64-unknown-freebsd",
            "-ffreestanding",
            "-nostdlib",
            "-fPIC",
            "-shared",
            "-fuse-ld=lld",
            opt.flag(),
        ])
        .arg(format!("-Wl,-T,{}", ldscript.display()))
        .args(["-Wl,-Bsymbolic", "-Wl,--no-rosegment", "-o"])
        .arg(&so)
        .arg(here.join(spec.source))
        .args(extra)
        .output()
        .map_err(|e| e.to_string())?;
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).into_owned());
    }
    let elf = Elf::read(std::fs::read(&so).map_err(|e| e.to_string())?)?;
    let original = format!("{}.so", spec.stem);
    let mut exports = Vec::new();
    for name in spec.exports {
        let s = elf
            .symtab
            .iter()
            .find(|s| s.name == *name && s.defined() && matches!(s.bind(), 1 | 2))
            .ok_or_else(|| format!("{original} defines no {name}"))?;
        exports.push(s.clone());
    }
    let (image, name) = if ps5 {
        (
            make_ps5(&elf, &exports, &original, spec)?,
            format!("{}.ps5.prx", spec.stem),
        )
    } else {
        (
            make_oelf(&elf, &exports, &original, spec)?,
            format!("{}.oelf", spec.stem),
        )
    };
    let path = out.join(name);
    std::fs::write(&path, image).map_err(|e| e.to_string())?;
    Ok(path)
}
