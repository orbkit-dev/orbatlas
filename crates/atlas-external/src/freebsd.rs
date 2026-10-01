// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! FreeBSD's `sys/kern/syscalls.master`, read far enough to give each syscall number its prototype
//! and the number of arguments the kernel reads. ps4-abi ABI-5.
//!
//! This is the kernel's arity that `probe-core` needs to count an argument that only reaches a
//! syscall (ps4-abi decision-4): it is passed in as `ProbeConfig::kernel_arity`, never compiled into the
//! measuring half. ⚠ It describes FreeBSD at a pinned commit. Whether Sony kept a syscall's
//! behaviour behind the same number is not something an agreeing arity can say.

use std::collections::BTreeMap;

/// One syscall the table defines with a prototype.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Syscall {
    pub number: u64,
    /// `STD`, `NOSTD`, `COMPAT7|NOSTD` and the like, as the table spells it.
    pub kind: String,
    /// The prototype as the table writes it, e.g. `int stat(char *path, struct stat *ub);`.
    pub prototype: String,
    pub arity: usize,
    /// The line the entry begins on, counted from 1: where a source cites it (ps4-abi ABI-53).
    pub line: usize,
}

impl Syscall {
    /// The function the prototype declares: `stat` in `int stat(char *path, ...)`, `sys_exit` in
    /// `void sys_exit(int rval)`.
    pub fn name(&self) -> Option<&str> {
        let open = self.prototype.find('(')?;
        let name = self.prototype[..open]
            .split_whitespace()
            .last()?
            .trim_start_matches('*');
        (!name.is_empty()).then_some(name)
    }

    /// The export names that are this syscall by FreeBSD's name (ps4-abi ABI-89): the name without a
    /// `sys_` prefix or leading underscores, and that with `_`, `__` and `__sys_` before it.
    /// `sys_exit` gives `exit`, `_exit`, `__exit` and `__sys_exit`; `__sysctl` gives `sysctl`, ….
    pub fn export_names(&self) -> Vec<String> {
        self.name().map(export_names).unwrap_or_default()
    }

    /// Parameter `i`'s name, as the prototype writes it: `path` in `int stat(char *path, ...)`.
    pub fn param_name(&self, i: usize) -> Option<String> {
        let open = self.prototype.find('(')?;
        let close = self.prototype.rfind(')')?;
        let param = self.prototype.get(open + 1..close)?.split(',').nth(i)?;
        if param.trim() == "void" {
            return None;
        }
        crate::freebsd_man::split_param(param).name
    }
}

/// The export names that are the syscall FreeBSD calls `name`: see [`Syscall::export_names`].
pub fn export_names(name: &str) -> Vec<String> {
    let core = name
        .strip_prefix("sys_")
        .unwrap_or(name)
        .trim_start_matches('_');
    if core.is_empty() {
        return Vec::new();
    }
    ["", "_", "__", "__sys_"]
        .iter()
        .map(|p| format!("{p}{core}"))
        .collect()
}

/// Every entry that carries a prototype, by number. Entries without one — `OBSOL`, `UNIMPL`,
/// `RESERVED` — are not syscalls the kernel reads arguments for, and are left out.
pub fn parse(text: &str) -> BTreeMap<u64, Syscall> {
    let mut out = BTreeMap::new();
    let mut pending = String::new();
    let mut first = 0;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim_end();
        if pending.is_empty()
            && (line.starts_with(';') || line.starts_with('#') || line.trim().is_empty())
        {
            continue;
        }
        if pending.is_empty() {
            first = n + 1;
        }
        if let Some(continued) = line.strip_suffix('\\') {
            pending.push_str(continued);
            pending.push(' ');
            continue;
        }
        pending.push_str(line);
        let entry = std::mem::take(&mut pending);
        if let Some(syscall) = entry_of(&entry, first) {
            out.insert(syscall.number, syscall);
        }
    }
    out
}

fn entry_of(entry: &str, line: usize) -> Option<Syscall> {
    let mut fields = entry.split_whitespace();
    let number = fields.next()?.parse().ok()?;
    let _audit = fields.next()?;
    let kind = fields.next()?.to_string();
    let open = entry.find('{')?;
    let close = entry[open..].find('}')? + open;
    let prototype = entry[open + 1..close]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let arity = arity_of(&prototype)?;
    Some(Syscall {
        number,
        kind,
        prototype,
        arity,
        line,
    })
}

/// The number of parameters a prototype declares: `(void)` is none.
fn arity_of(prototype: &str) -> Option<usize> {
    let open = prototype.find('(')?;
    let close = prototype.rfind(')')?;
    let inner = prototype.get(open + 1..close)?.trim();
    if inner == "void" || inner.is_empty() {
        return Some(0);
    }
    Some(inner.split(',').count())
}

/// The kernel's arity per syscall number, the shape `ProbeConfig::kernel_arity` takes.
pub fn kernel_arity(table: &BTreeMap<u64, Syscall>) -> BTreeMap<u64, usize> {
    table.iter().map(|(n, s)| (*n, s.arity)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuation_lines_join_and_entries_without_a_prototype_are_left_out() {
        let text = "; a comment\n#ifdef X\n\
            1\tAUE_EXIT\tSTD\t{ void sys_exit(int rval); } exit \\\n\t\tsys_exit_args void\n\
            3\tAUE_READ\tSTD\t{ ssize_t read(int fd, void *buf, \\\n\t\tsize_t nbyte); }\n\
            11\tAUE_NULL\tOBSOL\texecv\n\
            20\tAUE_GETPID\tSTD\t{ pid_t getpid(void); }\n";
        let table = parse(text);
        assert_eq!(vec![1, 3, 20], table.keys().copied().collect::<Vec<_>>());
        assert_eq!(1, table[&1].arity);
        assert_eq!(3, table[&3].arity);
        assert_eq!(
            "ssize_t read(int fd, void *buf, size_t nbyte);",
            table[&3].prototype
        );
        assert_eq!(0, table[&20].arity);
        assert_eq!(5, table[&3].line);
        assert_eq!(Some("buf".to_string()), table[&3].param_name(1));
        assert_eq!(None, table[&20].param_name(0));
        assert_eq!(Some("sys_exit"), table[&1].name());
        assert_eq!(Some("read"), table[&3].name());
        assert_eq!(
            vec!["exit", "_exit", "__exit", "__sys_exit"],
            table[&1].export_names()
        );
    }

    #[test]
    fn a_name_with_leading_underscores_is_matched_without_them() {
        let table = parse("202\tAUE_SYSCTL\tSTD\t{ int __sysctl(int *name, u_int namelen); }\n");
        assert_eq!(Some("__sysctl"), table[&202].name());
        assert_eq!(
            vec!["sysctl", "_sysctl", "__sysctl", "__sys_sysctl"],
            table[&202].export_names()
        );
    }
}
