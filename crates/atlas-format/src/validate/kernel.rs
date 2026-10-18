// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The image's kernel interfaces (ATL-88 stage 2, decision-26's `kernel` kind): every syscall stub
//! at a function start, every direct call of a stub and the functions whose calls are not read,
//! and every import with its call sites counted by class. Numbers and addresses only.

use super::*;

/// The reasons a function's stub calls are not read (atlas-measure's `wrappers::stub_calls` rules).
pub const NOT_READ: &[&str] = &["no-size", "undecodable", "backward-branch", "indirect-jump"];

/// The argument registers, in a syscall's order (the stub moves rcx to r10).
pub const ARGUMENTS: &[&str] = &["rdi", "rsi", "rdx", "rcx", "r8", "r9"];

/// A syscall number is below this: `mov rax, imm32` sign-extends a larger one.
pub const SYSCALL_LIMIT: u64 = 0x8000_0000;

/// Every fault of a library's `kernel` record (decision-26: `measured/<platform>/<lib>/kernel.json`
/// assembled). Empty: valid.
pub fn check_kernel(value: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: false,
        faults: Vec::new(),
    };
    c.kernel("kernel", value);
    c.faults
}

/// Every fault of an image's file assembled (`measured/<platform>/images/<image>/kernel.json`,
/// ATL-88 stage 2): `schema`, `image` (its directory's name: the record's image, or, where two
/// images of the firmware share that name, its path below the firmware's directory ending in it)
/// and the `kernel` record, held as a library's is. Empty: valid.
pub fn check_image(doc: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: true,
        faults: Vec::new(),
    };
    let Some(map) = c.obj("", doc, &["schema", "image", "kernel"], &[]) else {
        return c.faults;
    };
    if map["schema"].as_str() != Some(crate::image_kernel::SCHEMA) {
        c.fault(
            "schema",
            "bad-schema-version",
            format!("not {}", crate::image_kernel::SCHEMA),
        );
        return c.faults;
    }
    c.string_if("", map, "image", Shape::Any);
    c.kernel("kernel", &map["kernel"]);
    if let (Some(dir), Some(name)) = (map["image"].as_str(), map["kernel"]["image"].as_str()) {
        let path = format!("{}{name}", crate::image_kernel::PATH_SEPARATOR);
        if dir != name && !dir.ends_with(&path) {
            c.fault(
                "image",
                "bad-value",
                format!("{dir:?} names another image than the record's, {name:?}"),
            );
        }
    }
    c.faults
}

fn address(v: &Value) -> Option<u64> {
    v.as_str()
        .filter(|s| is_address(s))
        .and_then(|s| u64::from_str_radix(&s[2..], 16).ok())
}

impl Checker {
    pub(super) fn kernel(&mut self, at: &str, value: &Value) {
        let Some(k) = self.obj(
            at,
            value,
            &[
                "image",
                "sha256",
                "stubs",
                "stub_calls",
                "imports",
                "calls",
                "syscalls",
                "strings",
            ],
            &[],
        ) else {
            return;
        };
        self.string_if(at, k, "image", Shape::Any);
        self.string_if(at, k, "sha256", Shape::Hex64);
        self.kernel_stubs(&join(at, "stubs"), &k["stubs"]);
        self.kernel_stub_calls(&join(at, "stub_calls"), &k["stub_calls"]);
        self.import_uses(&join(at, "imports"), &k["imports"]);
        self.kernel_stage_3(at, k);
    }

    /// A section's object: its provenance and `keys`, each required.
    pub(super) fn section<'v>(
        &mut self,
        at: &str,
        value: &'v Value,
        keys: &[&str],
    ) -> Option<&'v Map<String, Value>> {
        let mut required = vec!["method", "assumes", "task"];
        required.extend_from_slice(keys);
        let s = self.obj(at, value, &required, &[])?;
        for key in ["method", "assumes", "task"] {
            self.string_if(at, s, key, Shape::Any);
        }
        Some(s)
    }

    pub(super) fn syscall_number(&mut self, at: &str, value: Option<&Value>) {
        self.integer(at, value, 0);
        if value
            .and_then(Value::as_u64)
            .is_some_and(|n| n >= SYSCALL_LIMIT)
        {
            self.fault(
                at,
                "bad-syscall-number",
                format!("a stub's number is below {SYSCALL_LIMIT:#x}"),
            );
        }
    }

    /// `nids`, where present: a non-empty list of NIDs, sorted, each once.
    pub(super) fn nids(&mut self, at: &str, e: &Map<String, Value>) {
        let Some(v) = e.get("nids") else { return };
        let base = join(at, "nids");
        let Some(list) = self.array(&base, Some(v), true) else {
            return;
        };
        for (i, n) in list.iter().enumerate() {
            self.string(&format!("{base}[{i}]"), n, Shape::Any);
        }
        let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
        if names.windows(2).any(|w| w[0] >= w[1]) {
            self.fault(&base, "bad-order", "NIDs ascend, each once");
        }
    }

    fn kernel_stubs(&mut self, at: &str, value: &Value) {
        let Some(s) = self.section(at, value, &["found"]) else {
            return;
        };
        let base = join(at, "found");
        let mut previous = None;
        for (i, e) in self
            .array(&base, s.get("found"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let Some(e) = self.obj(&here, e, &["address", "nr"], &["nids"]) else {
                continue;
            };
            self.string_if(&here, e, "address", Shape::Address);
            self.syscall_number(&join(&here, "nr"), e.get("nr"));
            self.nids(&here, e);
            let a = address(&e["address"]);
            if a.is_some() && a <= previous {
                self.fault(&here, "bad-order", "stubs ascend by address, each once");
            }
            previous = a.or(previous);
        }
    }

    fn kernel_stub_calls(&mut self, at: &str, value: &Value) {
        let Some(s) = self.section(at, value, &["functions", "not_read"]) else {
            return;
        };
        let mut read = BTreeSet::new();
        let base = join(at, "functions");
        let mut previous = None;
        for (i, f) in self
            .array(&base, s.get("functions"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let Some(f) = self.obj(&here, f, &["function", "calls"], &["nids"]) else {
                continue;
            };
            self.string_if(&here, f, "function", Shape::Address);
            self.nids(&here, f);
            let a = address(&f["function"]);
            if a.is_some() && a <= previous {
                self.fault(&here, "bad-order", "functions ascend by address, each once");
            }
            previous = a.or(previous);
            read.extend(a);
            let calls = join(&here, "calls");
            for (j, c) in self
                .array(&calls, f.get("calls"), true)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let here = format!("{calls}[{j}]");
                let Some(c) = self.obj(&here, c, &["at", "stub", "nr", "unchanged"], &[]) else {
                    continue;
                };
                self.string_if(&here, c, "at", Shape::Address);
                self.string_if(&here, c, "stub", Shape::Address);
                self.syscall_number(&join(&here, "nr"), c.get("nr"));
                let list = join(&here, "unchanged");
                let Some(regs) = self.array(&list, c.get("unchanged"), false) else {
                    continue;
                };
                let mut last = None;
                for (k, r) in regs.iter().enumerate() {
                    let at_k = format!("{list}[{k}]");
                    self.string(&at_k, r, Shape::OneOf(ARGUMENTS));
                    let n = r
                        .as_str()
                        .and_then(|r| ARGUMENTS.iter().position(|a| *a == r));
                    if n.is_some() && n <= last {
                        self.fault(
                            &at_k,
                            "bad-order",
                            "unchanged registers in argument order, each once",
                        );
                    }
                    last = n.or(last);
                }
            }
        }
        let base = join(at, "not_read");
        let mut previous = None;
        for (i, f) in self
            .array(&base, s.get("not_read"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let Some(f) = self.obj(&here, f, &["function", "reason"], &["nids"]) else {
                continue;
            };
            self.string_if(&here, f, "function", Shape::Address);
            self.string_if(&here, f, "reason", Shape::OneOf(NOT_READ));
            self.nids(&here, f);
            let a = address(&f["function"]);
            if a.is_some() && a <= previous {
                self.fault(&here, "bad-order", "functions ascend by address, each once");
            }
            previous = a.or(previous);
            if a.is_some_and(|a| read.contains(&a)) {
                self.fault(
                    &here,
                    "bad-twice",
                    "a function is read or not read, never both",
                );
            }
        }
    }

    fn import_uses(&mut self, at: &str, value: &Value) {
        let Some(s) = self.section(at, value, &["found"]) else {
            return;
        };
        let base = join(at, "found");
        let mut previous: Option<(String, String)> = None;
        for (i, e) in self
            .array(&base, s.get("found"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let Some(e) = self.obj(
                &here,
                e,
                &["nid", "call", "tail", "indirect", "ref"],
                &["library", "module"],
            ) else {
                continue;
            };
            for key in ["nid", "library", "module"] {
                self.string_if(&here, e, key, Shape::Any);
            }
            for key in ["call", "tail", "indirect", "ref"] {
                self.integer(&join(&here, key), e.get(key), 0);
            }
            let key = (
                e.get("library")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                e.get("nid")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            );
            if previous.as_ref().is_some_and(|p| *p >= key) {
                self.fault(
                    &here,
                    "bad-order",
                    "imports ascend by library, then NID, each once",
                );
            }
            previous = Some(key);
        }
    }
}
