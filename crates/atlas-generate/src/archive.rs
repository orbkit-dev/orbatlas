// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The headers as one `.tar.gz` (ATL-18), written so the same files give the same bytes on every
//! host: ustar entries in path order, each directory before what it holds, mtime 0, uid and gid 0,
//! no user or group name, modes 0644 and 0755; a gzip member with no name and no timestamp,
//! deflated by miniz_oxide (pinned by Cargo.lock) at its highest level. [`read`] unpacks what
//! [`tar_gz`] writes, so what the archive holds can be checked like any other file.

use std::collections::{BTreeMap, BTreeSet};

/// A tar block.
const BLOCK: usize = 512;
/// miniz_oxide's highest compression level.
const LEVEL: u8 = 10;

/// An octal field of `width` bytes: digits, zero-padded, then NUL.
fn octal(field: &mut [u8], value: u64) -> Result<(), String> {
    let digits = format!("{value:0w$o}", w = field.len() - 1);
    if digits.len() != field.len() - 1 {
        return Err(format!(
            "{value} does not fit a tar field of {}",
            field.len()
        ));
    }
    field[..digits.len()].copy_from_slice(digits.as_bytes());
    field[digits.len()] = 0;
    Ok(())
}

/// A ustar header for `path`: a regular file of `size` bytes, or a directory.
fn header(path: &str, size: u64, dir: bool) -> Result<[u8; BLOCK], String> {
    let mut h = [0u8; BLOCK];
    // name (100) and prefix (155): a path too long for the name is split at a '/'.
    let (prefix, name) = if path.len() <= 100 {
        ("", path)
    } else {
        let at = path[..path.len().min(156)]
            .rfind('/')
            .filter(|&i| path.len() - i - 1 <= 100 && i <= 155)
            .ok_or_else(|| format!("{path}: too long for a ustar header"))?;
        (&path[..at], &path[at + 1..])
    };
    if !path.is_ascii() {
        return Err(format!("{path}: not ASCII"));
    }
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
    octal(&mut h[100..108], if dir { 0o755 } else { 0o644 })?;
    octal(&mut h[108..116], 0)?; // uid
    octal(&mut h[116..124], 0)?; // gid
    octal(&mut h[124..136], size)?;
    octal(&mut h[136..148], 0)?; // mtime
    h[156] = if dir { b'5' } else { b'0' };
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    // uname and gname stay empty; the checksum is taken over the header with its field as spaces.
    h[148..156].fill(b' ');
    let sum: u64 = h.iter().map(|&b| u64::from(b)).sum();
    let digits = format!("{sum:06o}");
    h[148..154].copy_from_slice(digits.as_bytes());
    h[154] = 0;
    h[155] = b' ';
    Ok(h)
}

/// `files`, each by its path in the archive (`include/orbis/types.h`), as a tar: every directory a
/// path names, then the files, all in path order.
pub fn tar(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut entries: BTreeMap<String, Option<&[u8]>> = BTreeMap::new();
    let mut dirs = BTreeSet::new();
    for (path, bytes) in files {
        if path.is_empty()
            || path.starts_with('/')
            || path.ends_with('/')
            || path
                .split('/')
                .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return Err(format!("{path:?}: not a relative path"));
        }
        let mut at = 0;
        while let Some(i) = path[at..].find('/') {
            dirs.insert(format!("{}/", &path[..at + i]));
            at += i + 1;
        }
        entries.insert(path.clone(), Some(bytes));
    }
    for d in dirs {
        if entries.contains_key(d.trim_end_matches('/')) {
            return Err(format!("{d}: both a file and a directory"));
        }
        entries.insert(d, None);
    }
    let mut out = Vec::new();
    for (path, bytes) in entries {
        match bytes {
            None => out.extend_from_slice(&header(&path, 0, true)?),
            Some(b) => {
                out.extend_from_slice(&header(&path, b.len() as u64, false)?);
                out.extend_from_slice(b);
                out.resize(out.len().next_multiple_of(BLOCK), 0);
            }
        }
    }
    // Two zero blocks end it.
    out.resize(out.len() + 2 * BLOCK, 0);
    Ok(out)
}

/// `bytes` as one gzip member: no name, no timestamp, no comment, "unknown" for the system.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 255];
    out.extend(miniz_oxide::deflate::compress_to_vec(bytes, LEVEL));
    out.extend(crc32fast::hash(bytes).to_le_bytes());
    out.extend((bytes.len() as u32).to_le_bytes());
    out
}

/// [`tar`] of `files`, [`gzip`]ped.
pub fn tar_gz(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>, String> {
    Ok(gzip(&tar(files)?))
}

/// The files of a `.tar.gz` [`tar_gz`] wrote, by path; its directories are left out. Refused where
/// it is not one: a gzip header with any flag or field [`gzip`] does not write, a CRC or a size
/// that does not match, a header whose checksum does not.
pub fn read(gz: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if gz.len() < 18 || gz[..4] != [0x1f, 0x8b, 8, 0] {
        return Err("not a gzip member with no flags".into());
    }
    let (body, trailer) = gz[10..].split_at(gz.len() - 18);
    let tar = miniz_oxide::inflate::decompress_to_vec(body).map_err(|e| format!("inflate: {e}"))?;
    let crc = u32::from_le_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let size = u32::from_le_bytes([trailer[4], trailer[5], trailer[6], trailer[7]]);
    if crc != crc32fast::hash(&tar) || size as usize != tar.len() {
        return Err("the gzip trailer does not match what it holds".into());
    }
    let field = |h: &[u8]| -> Result<u64, String> {
        let text: String = h
            .iter()
            .take_while(|&&b| b != 0 && b != b' ')
            .map(|&b| b as char)
            .collect();
        u64::from_str_radix(&text, 8).map_err(|e| format!("{text:?}: {e}"))
    };
    let text = |h: &[u8]| {
        String::from_utf8_lossy(&h[..h.iter().position(|&b| b == 0).unwrap_or(h.len())])
            .into_owned()
    };
    let mut out = BTreeMap::new();
    let mut at = 0;
    while at + BLOCK <= tar.len() {
        let h = &tar[at..at + BLOCK];
        if h.iter().all(|&b| b == 0) {
            return Ok(out);
        }
        let mut blank = h.to_vec();
        blank[148..156].fill(b' ');
        if field(&h[148..156])? != blank.iter().map(|&b| u64::from(b)).sum::<u64>() {
            return Err(format!("a header at {at}: its checksum does not match"));
        }
        let (name, prefix) = (text(&h[..100]), text(&h[345..500]));
        let path = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let size = usize::try_from(field(&h[124..136])?).map_err(|e| e.to_string())?;
        at += BLOCK;
        if h[156] == b'0' {
            let bytes = tar
                .get(at..at + size)
                .ok_or_else(|| format!("{path}: cut short"))?;
            out.insert(path, bytes.to_vec());
        }
        at += size.next_multiple_of(BLOCK);
    }
    Err("the tar has no end".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            ("include/orbis/b.h".to_string(), b"int b;\n".to_vec()),
            ("include/orbis/a.h".to_string(), vec![b'a'; 513]),
            ("include/libc-report.md".to_string(), b"# report\n".to_vec()),
        ])
    }

    /// What is written reads back as the same files, the same bytes from a map built in another
    /// order; the control, one byte changed, changes the archive.
    #[test]
    fn the_archive_reads_back_and_is_the_same_each_time() {
        let gz = tar_gz(&files()).expect("written");
        assert_eq!(read(&gz).expect("read"), files());
        let mut reversed = BTreeMap::new();
        for (p, b) in files().into_iter().rev() {
            reversed.insert(p, b);
        }
        assert_eq!(tar_gz(&reversed).expect("written"), gz);
        let mut changed = files();
        changed.insert("include/orbis/b.h".into(), b"int c;\n".to_vec());
        let other = tar_gz(&changed).expect("written");
        assert_ne!(other, gz);
        assert_eq!(
            read(&other).expect("read")["include/orbis/b.h"],
            b"int c;\n"
        );
    }

    /// No timestamp, no owner: the gzip's mtime is 0, and every header's uid, gid and mtime 0, its
    /// user and group names empty. Directories come before what they hold.
    #[test]
    fn nothing_of_the_host_is_written() {
        let gz = tar_gz(&files()).expect("written");
        assert_eq!(gz[4..8], [0, 0, 0, 0]);
        let t = tar(&files()).expect("written");
        let mut names = Vec::new();
        let mut at = 0;
        while t[at..at + BLOCK].iter().any(|&b| b != 0) {
            let h = &t[at..at + BLOCK];
            names.push(
                String::from_utf8_lossy(&h[..h.iter().position(|&b| b == 0).unwrap_or(100)])
                    .into_owned(),
            );
            for f in [108..116, 116..124, 136..148] {
                assert_eq!(
                    h[f.clone()]
                        .iter()
                        .filter(|&&b| b != b'0' && b != 0)
                        .count(),
                    0
                );
            }
            assert!(h[265..329].iter().all(|&b| b == 0), "a user or group name");
            let size = usize::from_str_radix(std::str::from_utf8(&h[124..135]).expect("octal"), 8)
                .expect("octal");
            at += BLOCK + size.next_multiple_of(BLOCK);
        }
        assert_eq!(
            names,
            [
                "include/",
                "include/libc-report.md",
                "include/orbis/",
                "include/orbis/a.h",
                "include/orbis/b.h"
            ]
        );
    }

    /// The control of [`read`]: a byte of the deflated body changed is refused, not read as other
    /// files.
    #[test]
    fn a_damaged_archive_is_refused() {
        let mut gz = tar_gz(&files()).expect("written");
        let n = gz.len();
        gz[n - 9] ^= 1;
        assert!(read(&gz).is_err());
        assert!(tar(&BTreeMap::from([("../x".to_string(), Vec::new())])).is_err());
    }
}
