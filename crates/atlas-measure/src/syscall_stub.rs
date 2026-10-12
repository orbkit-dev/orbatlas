// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The number of a syscall stub, read from the bytes of a function's code (ATL-68, the survey of
//! ATL-66.4). Every stub of libkernel, libkernel_sys and libkernel_web, PS5 7.00 and PS4 11.00
//! alike, starts with the same twelve bytes, `48 c7 c0 <imm32>` (mov rax, imm32), `49 89 ca`
//! (mov r10, rcx), `0f 05` (syscall); what follows (usually `72 01 c3`, jb +1; ret) differs from
//! stub to stub and is not read. No other encoding of the three instructions was seen in them, so
//! no other is a stub: a shape not seen is not inferred. The bytes are taken as given: nothing here
//! reads an image.
//!
//! The ingest reads it twice (ATL-68): through `wrappers::stub_number`, at every stub a function
//! calls, and at each export of a PS5 image, whose number it records as `syscall_stub`. It is in
//! the measuring digest (crates/atlas-measure/build.rs `MODULES`).

/// The length of a stub in bytes: mov rax, imm32 (7), mov r10, rcx (3), syscall (2).
pub const STUB_LEN: usize = 12;

/// The syscall number when `code`, a function's bytes from its first one on, starts with a stub:
/// `48 c7 c0`, a little-endian imm32, `49 89 ca`, `0f 05`. The number is the imm32, and only one
/// below `0x8000_0000`: mov rax, imm32 sign-extends, so a larger one puts a negative value in rax,
/// which is no syscall number. `None` for anything else: fewer than [`STUB_LEN`] bytes, any other
/// byte in the eight fixed ones, or a stub that does not start at byte 0. The bytes after the first
/// [`STUB_LEN`] are not read.
pub fn syscall_stub(code: &[u8]) -> Option<u32> {
    let code = code.get(..STUB_LEN)?;
    if code[0..3] != [0x48, 0xc7, 0xc0] || code[7..12] != [0x49, 0x89, 0xca, 0x0f, 0x05] {
        return None;
    }
    let n = u32::from_le_bytes([code[3], code[4], code[5], code[6]]);
    (n < 0x8000_0000).then_some(n)
}
