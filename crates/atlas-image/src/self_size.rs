// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The size of the ELF a decrypted SELF rebuilds, from the inner ELF's own program headers (ATL-68,
//! the owner's note of ATL-69). [`crate::sce::unwrap_self`] lays every program header's bytes at its
//! `p_offset`, so the rebuilt image is as long as the furthest of them. Its guard was a ratio, 4×
//! the file, which refused a PS5 title's `sce_sys/about/right.sprx` (66,704 bytes rebuilt from a
//! 12,512-byte SELF: its segments sit 16 KiB apart). The guard here refuses only what the headers
//! do not account for: every byte of the rebuilt image is a header's, a program header's, or
//! padding shorter than [`MAX_GAP`] before one, and the bytes the headers claim are no more than
//! the file holds. Every SELF of the store (22, PS4 and PS5) meets both, with gaps up to 0x3fd8.

/// The ELF header, the least a rebuilt image holds.
pub const ELF_HEADER: u64 = 0x40;
/// The padding before a program header's bytes is shorter than this: one 16 KiB page, the alignment
/// both consoles' loadable segments are laid out to.
pub const MAX_GAP: u64 = 0x4000;

/// Where a program header's bytes lie in the rebuilt image: its `p_offset` and `p_filesz`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileRange {
    pub offset: u64,
    pub filesz: u64,
}

/// The length of the image a SELF of `file_len` bytes rebuilds, whose inner ELF's program headers
/// are `phdrs` (in table order) and whose ELF header and program header table end at
/// `headers_end` (`e_phoff + e_phnum * e_phentsize`).
///
/// - The header region is `0..max(headers_end, ELF_HEADER)`.
/// - A program header with `filesz == 0` is skipped, whatever its offset. Any other covers
///   `offset..offset + filesz`; an end that overflows a `u64` is an `Err`.
/// - Taken in order of offset, each range starts less than [`MAX_GAP`] bytes past the furthest end
///   reached before it (the header region's to begin with); a range starting at or before that end
///   has no gap. A gap of `MAX_GAP` or more is an `Err`.
/// - The bytes the header region and the ranges cover together, each byte counted once however many
///   ranges overlap on it, are at most `file_len`; more is an `Err`.
///
/// Otherwise the size is the furthest end: the header region's, or a range's. Never a ratio to
/// `file_len`. Never panics.
pub fn rebuilt_size(phdrs: &[FileRange], headers_end: u64, file_len: u64) -> Result<u64, String> {
    let head = headers_end.max(ELF_HEADER);
    if head > file_len {
        return Err(format!(
            "the ELF header and program header table (0..{head:#x}) exceed the file's {file_len:#x} bytes"
        ));
    }
    let mut ranges = Vec::new();
    for (i, p) in phdrs.iter().enumerate() {
        if p.filesz == 0 {
            continue;
        }
        let end = p.offset.checked_add(p.filesz).ok_or_else(|| {
            format!(
                "program header {i}: {:#x} + {:#x} overflows a u64",
                p.offset, p.filesz
            )
        })?;
        ranges.push((p.offset, end));
    }
    ranges.sort_unstable_by_key(|&(offset, _)| offset);
    let mut reached = head;
    let mut claimed = head;
    for (offset, end) in ranges {
        if offset > reached && offset - reached >= MAX_GAP {
            return Err(format!(
                "program header at {offset:#x}: a gap of {:#x} from the bytes reached so far is a 16 KiB page or more",
                offset - reached
            ));
        }
        if end > reached {
            claimed += end - offset.max(reached);
        }
        reached = reached.max(end);
    }
    if claimed > file_len {
        return Err(format!(
            "the headers claim {claimed:#x} bytes, more than the file's {file_len:#x}"
        ));
    }
    Ok(reached)
}
