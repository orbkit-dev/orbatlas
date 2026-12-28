// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Ghidra's native decompiler as a reading aid (ps4-abi's decision-25), and the listing: what is
//! known told as decomp's commands, its C token by token and line by line, each line carrying the
//! addresses of the instructions it prints. Carried from ps4-abi's abi-core and abi-session (ATL-5.8).
//!
//! - [`decomp`]: the `decomp` process per image, kept warm, its C read back as tokens.
//! - [`ghidra_facts`]: what names/, measured/, FreeBSD and libc say, as decomp's commands.
//! - [`listing`]: one function's disassembly as lines of spans, named and marked.
//! - [`addresses`]: an address the C prints as a number, the global or the function it is (ATL-48).
//! - [`c`]: the C as lines, each name and type told what it rests on.
//! - [`compare`]: two listings or two readings of C of one function aligned.
//! - [`objects`]: the data objects an image exports or imports, named for decomp (ATL-16).
//! - [`compiler`]: the code the compiler inserted, by its exact pattern, folded in the C (ATL-24).
//! - [`cells`]: what a global nothing writes points at, shown beside it in the C (ATL-28).
//! - [`tables`]: the image's jump tables and where each ends, what decomp is told where it reads one
//!   too far (atl-107.76).
//! - [`tail_imports`]: a jump to an import at a function's end, shown as a call (atl-107.80).
//! - Sony's error codes are shown by their names in the C ([`c`]), from the table atlas-choices
//!   reads from the person's store's CIL assemblies at run time (`atlas_choices::error_codes`,
//!   ATL-90).
//! - [`split`]: a local's definitions and uses, a stack slot's ranges, and the C a person's split
//!   shows (ATL-45).
//!
//! ⚠ Nothing here is written anywhere but a scratch copy of the image's XML: the C and the listing
//! are built from the user's image at run time; a caller's C is kept only by atlas-app, on the
//! person's machine (ATL-84), which [`Pseudo`](c::Pseudo) can be serialized for. decomp's path is the caller's
//! ([`decomp::Decomp`]): nothing here reads pins.toml or knows where a tool is.
#![forbid(unsafe_code)]

pub mod addresses;
pub mod c;
pub mod cells;
pub mod compare;
pub mod compiler;
pub mod decomp;
pub mod effects;
pub mod ghidra_facts;
pub mod listing;
pub mod objects;
pub mod scratch;
pub mod split;
pub mod tables;
pub mod tail_imports;
mod wire;

include!(concat!(env!("OUT_DIR"), "/sources.rs"));

/// ATL-84: the digest of every source of this crate (sha256 over each path and its bytes): what
/// makes a C from decomp's answer. A C kept on disk under another digest is dropped, never shown.
pub fn code_digest() -> &'static str {
    static DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let mut material = Vec::new();
        for (name, text) in SOURCES {
            material.extend_from_slice(name.as_bytes());
            material.push(0);
            material.extend_from_slice(&(text.len() as u64).to_le_bytes());
            material.extend_from_slice(text);
        }
        atlas_shared::sha256(&material)
    })
}

/// The sources [`code_digest`] hashes, by their path under `src/`: what a test holds to the
/// directory.
pub fn code_sources() -> Vec<&'static str> {
    SOURCES.iter().map(|(n, _)| *n).collect()
}
