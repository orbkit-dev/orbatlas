//! The platform's images: the SCE ELF read far enough to list its exports and imports ([`sce`]), a
//! decrypted SELF unwrapped to the ELF inside it, the `LoadSpec` atlas-probe maps and relocates such
//! an image under, and whether every relocation was applied; the GOT slots, PLT entries, function
//! starts and code references of an image ([`callsites`]); a C string and words at an address of a
//! read-only segment ([`strings`]); an image read once for everything that names its code
//! ([`image`]); and the image as Ghidra's XML binary image ([`ghidra_image`]).
//!
//! This is where the platform lives (docs/architecture.md rule 4): atlas-probe knows nothing of
//! it, and is told what it needs as a `LoadSpec`. Carried from ps4-abi's abi-core (ATL-5.5).
//! Malformed input is the normal case here, so nothing of it panics: an image that cannot be read
//! is an `Err`.
#![forbid(unsafe_code)]

pub mod callsites;
pub mod ghidra_image;
pub mod image;
pub mod sce;
pub mod self_size;
pub mod strings;
