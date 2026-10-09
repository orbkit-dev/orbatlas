// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! FreeBSD's error numbers, `sys/sys/errno.h` of a pinned tree read far enough to give each its
//! name, its number and the line it is on (orbatlas decision-17, ATL-57): what Sony's kernel errors
//! are written as. A function inherited from FreeBSD, measured as an errno-wrapper (ps4-abi ABI-43),
//! returns `0x80020000 | errno` where FreeBSD sets errno; [`MASK`] is that measurement's.
//!
//! ⚠ Only the numbers a program sees are read: a `#define` of a name and a positive number, or of a
//! name and another such name (`EWOULDBLOCK EAGAIN`). The kernel's own (`ERESTART`, negative) and
//! `ELAST`, the largest number and no error of its own, are not errors a call returns.

use std::collections::BTreeMap;

/// What a measured errno-wrapper ORs FreeBSD's error number into (ps4-abi ABI-43).
pub const MASK: u32 = 0x8002_0000;

/// The file read, relative to a tree.
pub const FILE: &str = "sys/sys/errno.h";

/// The names errno.h defines that are no error a call returns.
const NOT_ERRORS: &[&str] = &["ELAST"];

/// One error number errno.h defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Errno {
    /// `EINVAL`.
    pub name: String,
    pub number: u32,
    /// The name it is defined as, where it is another's (`EAGAIN` for `EWOULDBLOCK`).
    pub alias: Option<String>,
    /// Its comment in errno.h: `Invalid argument`.
    pub comment: String,
    /// The line it is defined on, counted from 1.
    pub line: usize,
}

impl Errno {
    /// What a measured errno-wrapper returns for it: `0x80020000 | number`.
    pub fn value(&self) -> u32 {
        MASK | self.number
    }

    /// Its constant in the generated headers: `ORBIS_KERNEL_ERROR_EINVAL`.
    pub fn constant(&self) -> String {
        constant(&self.name)
    }
}

/// Whether the measurement `record` (a function's) shows an errno-wrapper (ps4-abi ABI-43): its
/// failure path returns `0x80020000 | errno` where FreeBSD's sets errno. Only such a function's
/// errors are written as the values it returns (orbatlas decision-17).
pub fn is_wrapper(record: &serde_json::Value) -> bool {
    !record["errno_wrapper"].is_null()
}

/// The constant the generated headers give FreeBSD's error `name`: `ORBIS_KERNEL_ERROR_<name>`.
pub fn constant(name: &str) -> String {
    format!("ORBIS_KERNEL_ERROR_{name}")
}

/// Every error number of one errno.h, in its order, with its notice (the leading comment).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Errnos {
    pub list: Vec<Errno>,
    /// The file's leading comment, its copyright and licence, each line without ` * `.
    pub notice: Vec<String>,
}

impl Errnos {
    /// The error named `name`.
    pub fn get(&self, name: &str) -> Option<&Errno> {
        self.list.iter().find(|e| e.name == name)
    }

    /// The error a hex value names, `0x80020016`: the first defined with its number, not an alias.
    pub fn by_value(&self, value: u32) -> Option<&Errno> {
        (value & !0xffff == MASK)
            .then(|| {
                self.list
                    .iter()
                    .find(|e| e.alias.is_none() && e.value() == value)
            })
            .flatten()
    }
}

/// errno.h's `text` read.
pub fn parse(text: &str) -> Errnos {
    let mut list: Vec<Errno> = Vec::new();
    let mut numbers: BTreeMap<String, u32> = BTreeMap::new();
    for (n, raw) in text.lines().enumerate() {
        let Some(rest) = raw.trim_start().strip_prefix('#') else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix("define") else {
            continue;
        };
        let (body, comment) = match rest.split_once("/*") {
            Some((b, c)) => (b, c.trim_end().trim_end_matches("*/").trim()),
            None => (rest, ""),
        };
        let mut words = body.split_whitespace();
        let (Some(name), Some(value), None) = (words.next(), words.next(), words.next()) else {
            continue;
        };
        let is_error = name.len() > 1
            && name.starts_with('E')
            && name[1..]
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        if !is_error || NOT_ERRORS.contains(&name) {
            continue;
        }
        let (number, alias) = match value.parse::<u32>() {
            Ok(v) if v > 0 => (v, None),
            Ok(_) => continue,
            Err(_) => match numbers.get(value) {
                Some(v) => (*v, Some(value.to_string())),
                None => continue,
            },
        };
        numbers.insert(name.to_string(), number);
        list.push(Errno {
            name: name.to_string(),
            number,
            alias,
            comment: comment.to_string(),
            line: n + 1,
        });
    }
    Errnos {
        list,
        notice: notice(text),
    }
}

/// The leading `/*- ... */` comment of a C file, each line without its ` * ` (an empty line where it
/// holds only the star).
fn notice(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    match lines.next() {
        Some(l) if l.trim_start().starts_with("/*") => {}
        _ => return out,
    }
    for line in lines {
        let l = line.trim_start();
        if l.starts_with("*/") {
            break;
        }
        let l = l.strip_prefix('*').unwrap_or(l);
        out.push(l.strip_prefix(' ').unwrap_or(l).trim_end().to_string());
    }
    out
}

impl crate::Tree {
    /// The tree's error numbers ([`parse`] of its [`FILE`]); an error where the tree was not
    /// fetched.
    pub fn errnos(&self) -> Result<Errnos, String> {
        let path = self.dir.join(FILE);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e}; run `cargo xtask bootstrap`", path.display()))?;
        Ok(parse(&text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An errno.h of our own, in the pinned one's shape: two numbers, an alias, the kernel's
    /// negative one, ELAST and the errno macro.
    const ERRNO_H: &str =
        "/*-\n * Copyright (c) 1982\n *\tThe Regents.\n *\n * Redistribution.\n */\n\
        \n#ifndef _SYS_ERRNO_H_\n#define\t_SYS_ERRNO_H_\n#define\terrno\t\t(* __error())\n\
        #define\tEPERM\t\t1\t\t/* Operation not permitted */\n\
        #define\tEAGAIN\t\t35\t\t/* Resource temporarily unavailable */\n\
        #define\tEWOULDBLOCK\tEAGAIN\t\t/* Operation would block */\n\
        #define\tELAST\t\t96\t\t/* Must be equal largest errno */\n\
        #define\tERESTART\t(-1)\t\t/* restart syscall */\n#endif\n";

    #[test]
    fn the_numbers_a_call_returns_are_read_with_their_lines_and_the_notice() {
        let e = parse(ERRNO_H);
        let names: Vec<&str> = e.list.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(vec!["EPERM", "EAGAIN", "EWOULDBLOCK"], names);
        let perm = e.get("EPERM").expect("EPERM");
        assert_eq!(
            (1, 11, "Operation not permitted"),
            (perm.number, perm.line, perm.comment.as_str())
        );
        assert_eq!(0x8002_0001, perm.value());
        assert_eq!("ORBIS_KERNEL_ERROR_EPERM", perm.constant());
        let block = e.get("EWOULDBLOCK").expect("EWOULDBLOCK");
        assert_eq!((35, Some("EAGAIN")), (block.number, block.alias.as_deref()));
        assert_eq!(
            Some("EAGAIN"),
            e.by_value(0x8002_0023).map(|x| x.name.as_str())
        );
        assert_eq!(
            vec![
                "Copyright (c) 1982",
                "\tThe Regents.",
                "",
                "Redistribution."
            ],
            e.notice
        );
        // Control: ELAST, the kernel's ERESTART and the errno macro are none; a value outside the
        // mask names none.
        for gone in ["ELAST", "ERESTART", "errno"] {
            assert!(e.get(gone).is_none(), "{gone}");
        }
        assert!(e.by_value(0x23).is_none());
    }
}
