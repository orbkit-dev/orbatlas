// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The SCE values of an ELF's header, program headers and dynamic tags, written once: atlas-image
//! reads an image by them, atlas-measure finds a caller's process param by them, and atlas-testkit
//! builds the synthetic modules with them. The values are orbsdk's `tools/nids/sceelf.py`'s (orbsdk
//! doc-18); the ELF standard's own (`PT_LOAD`, `DT_RELA`, …) stay where they are read.

/// `e_type` of an SCE dynamic module (a PRX or an executable linked as one).
pub const ET_SCE_DYNAMIC: u16 = 0xFE18;

/// The segment that holds the dynamic linking data (string and symbol tables, relocations).
pub const PT_SCE_DYNLIBDATA: u32 = 0x6100_0000;
/// The segment an executable's process param is mapped from.
pub const PT_SCE_PROCPARAM: u32 = 0x6100_0001;
/// The segment a module's module param is mapped from.
pub const PT_SCE_MODULEPARAM: u32 = 0x6100_0002;
/// The segment made read-only after relocation.
pub const PT_SCE_RELRO: u32 = 0x6100_0010;

pub const DT_SCE_FINGERPRINT: u64 = 0x6100_0007;
pub const DT_SCE_ORIGINAL_FILENAME: u64 = 0x6100_0009;
pub const DT_SCE_MODULE_INFO: u64 = 0x6100_000D;
pub const DT_SCE_NEEDED_MODULE: u64 = 0x6100_000F;
pub const DT_SCE_MODULE_ATTR: u64 = 0x6100_0011;
pub const DT_SCE_EXPORT_LIB: u64 = 0x6100_0013;
pub const DT_SCE_IMPORT_LIB: u64 = 0x6100_0015;
pub const DT_SCE_EXPORT_LIB_ATTR: u64 = 0x6100_0017;
pub const DT_SCE_HASH: u64 = 0x6100_0025;
pub const DT_SCE_PLTGOT: u64 = 0x6100_0027;
pub const DT_SCE_JMPREL: u64 = 0x6100_0029;
// ⚠ 0x6100002b carries DT_PLTREL's value and 0x6100002d DT_PLTRELSZ's: the opposite of what the
// numbering suggests, measured in orbsdk doc-22 §9.
pub const DT_SCE_PLTREL: u64 = 0x6100_002B;
pub const DT_SCE_PLTRELSZ: u64 = 0x6100_002D;
pub const DT_SCE_RELA: u64 = 0x6100_002F;
pub const DT_SCE_RELASZ: u64 = 0x6100_0031;
pub const DT_SCE_RELAENT: u64 = 0x6100_0033;
pub const DT_SCE_STRTAB: u64 = 0x6100_0035;
pub const DT_SCE_STRSZ: u64 = 0x6100_0037;
pub const DT_SCE_SYMTAB: u64 = 0x6100_0039;
pub const DT_SCE_SYMENT: u64 = 0x6100_003B;
pub const DT_SCE_HASHSZ: u64 = 0x6100_003D;
pub const DT_SCE_SYMTABSZ: u64 = 0x6100_003F;
/// The attributes of an imported library, as many as there are import library tags, on PS4 and
/// PS5 alike.
pub const DT_SCE_IMPORT_LIB_ATTR: u64 = 0x6100_0019;

// PS5 (ATL-66.1), read from the 7.00 dump, not from any description: no image of it has
// PT_SCE_DYNLIBDATA, its string and symbol tables are the standard DT_STRTAB and DT_SYMTAB, and five
// tags no PS4 image of the 11.00 store carries name what PS4's do. The file name is an offset into
// DT_STRTAB; each other value is laid out as its PS4 counterpart's (an id in the top 16 bits, a
// version, an offset into DT_STRTAB in the low 32), and each symbol's `#lib#mod` ids resolve to
// them. DT_SCE_EXPORT_LIB_ATTR, DT_SCE_IMPORT_LIB_ATTR, DT_SCE_HASHSZ and DT_SCE_SYMTABSZ keep
// PS4's numbers there. The program header types PS4 calls PT_SCE_MODULEPARAM and PT_SCE_PROCPARAM
// are there too (libkernel's module param begins with PS4's size and magic).

/// PS5's original file name, where PS4 has [`DT_SCE_ORIGINAL_FILENAME`].
pub const DT_PS5_ORIGINAL_FILENAME: u64 = 0x6100_0041;
/// PS5's module info: the image's own module, where PS4 has [`DT_SCE_MODULE_INFO`].
pub const DT_PS5_MODULE_INFO: u64 = 0x6100_0043;
/// PS5's needed module, where PS4 has [`DT_SCE_NEEDED_MODULE`].
pub const DT_PS5_NEEDED_MODULE: u64 = 0x6100_0045;
/// PS5's exported library, where PS4 has [`DT_SCE_EXPORT_LIB`].
pub const DT_PS5_EXPORT_LIB: u64 = 0x6100_0047;
/// PS5's imported library, where PS4 has [`DT_SCE_IMPORT_LIB`].
pub const DT_PS5_IMPORT_LIB: u64 = 0x6100_0049;
