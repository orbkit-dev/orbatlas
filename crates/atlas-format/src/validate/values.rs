// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The values a result takes (ATL-86): the constants each way out of a function leaves
//! (`returned_values`), and the constants a caller compares the result with
//! (`callers[].result_compared`, counted in `result_compares`). Values and where they occur,
//! never what they mean: no key names a meaning.

use super::*;

/// Why a way out leaves no constant, as `returned_values.exits[].none` says it.
const NONE: &[&str] = &[
    "entry",
    "call",
    "load",
    "address",
    "computed",
    "other",
    "no_ret",
    "paths",
    "indirect_jump",
    "jump_out",
];

/// The reasons that name the instruction they are about (`set_at`).
const NONE_AT: &[&str] = &["call", "load", "address", "computed", "other"];

/// Where reading a result after a call stopped, as `result_compared.ends[].end` says it.
const ENDS: &[&str] = &["overwritten", "call", "switch", "returned", "path_ends"];

const WIDTHS: &[u64] = &[8, 16, 32, 64];

impl Checker {
    /// A width in bits: 8, 16, 32 or 64.
    fn width(&mut self, at: &str, value: Option<&Value>) {
        if !value
            .and_then(Value::as_u64)
            .is_some_and(|b| WIDTHS.contains(&b))
        {
            self.fault(at, "bad-value", "a width in bits: 8, 16, 32 or 64");
        }
    }

    /// A constant as these facts write it: `value` its low `bits` bits in hex, and `signed` the
    /// same bits read as a signed integer of that width, which must agree.
    fn constant(&mut self, at: &str, c: &Map<String, Value>) {
        self.string_if(at, c, "value", Shape::Address);
        self.width(&join(at, "bits"), c.get("bits"));
        let value = c
            .get("value")
            .and_then(Value::as_str)
            .and_then(crate::conventions::address);
        let (Some(value), Some(bits), Some(signed)) = (
            value,
            c.get("bits").and_then(Value::as_u64),
            c.get("signed").and_then(Value::as_i64),
        ) else {
            if !c.get("signed").is_some_and(Value::is_i64) {
                self.fault(&join(at, "signed"), "bad-type", "an integer");
            }
            return;
        };
        let shift = 64 - bits.min(64) as u32;
        let fits = bits >= 64 || value >> bits == 0;
        let agrees = fits && (((value << shift) as i64) >> shift) == signed;
        if !agrees {
            self.fault(
                &join(at, "signed"),
                "bad-value",
                format!("{value:#x} at {bits} bits, read as signed, is not {signed}"),
            );
        }
    }

    /// `returned_values`: every way out of the function, each with the constant it leaves or why
    /// none, never both.
    pub(super) fn returned_values(&mut self, at: &str, value: &Value) {
        let Some(r) = self.obj(at, value, &["exits", "method", "assumes", "task"], &[]) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, r, key, Shape::Any);
        }
        let base = join(at, "exits");
        for (i, e) in self
            .array(&base, r.get("exits"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(e) = self.obj(
                &at,
                e,
                &["at", "in"],
                &["value", "signed", "bits", "set_at", "none", "to"],
            ) else {
                continue;
            };
            for key in ["at", "in", "set_at", "to"] {
                self.string_if(&at, e, key, Shape::Address);
            }
            match (e.get("value"), e.get("none").and_then(Value::as_str)) {
                (Some(_), None) => {
                    self.constant(&at, e);
                    if !e.contains_key("set_at") {
                        self.fault(
                            &join(&at, "set_at"),
                            "missing-key",
                            "a constant names the instruction that set it",
                        );
                    }
                }
                (None, Some(why)) if NONE.contains(&why) => {
                    if e.contains_key("signed") || e.contains_key("bits") {
                        self.fault(&at, "bad-value", "a way out with no constant has no value");
                    }
                    if NONE_AT.contains(&why) != e.contains_key("set_at") {
                        self.fault(
                            &join(&at, "set_at"),
                            "bad-value",
                            "set_at names the instruction a call, a load, an address, a \
                             computation or an instruction not followed is about, and only those",
                        );
                    }
                    if (why == "jump_out") != e.contains_key("to") {
                        self.fault(
                            &join(&at, "to"),
                            "bad-value",
                            "to names where a jump out goes, and only a jump out",
                        );
                    }
                }
                _ => self.fault(
                    &at,
                    "bad-value",
                    format!(
                        "a way out has a value or says why none ({}), never both",
                        NONE.join(", ")
                    ),
                ),
            }
        }
    }

    /// One call site's `result_compared`: each compare with its jump, where the reading stopped,
    /// and whether every path was read.
    pub(super) fn result_compared(&mut self, at: &str, value: &Value) {
        let Some(r) = self.obj(at, value, &["compared", "ends", "complete"], &[]) else {
            return;
        };
        if !r["complete"].is_boolean() {
            self.fault(&join(at, "complete"), "bad-type", "a boolean");
        }
        let base = join(at, "compared");
        for (i, c) in self
            .array(&base, r.get("compared"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(c) = self.obj(
                &at,
                c,
                &[
                    "at", "register", "bits", "value", "signed", "offset", "jump",
                ],
                &[],
            ) else {
                continue;
            };
            self.string_if(&at, c, "at", Shape::Address);
            self.string_if(&at, c, "offset", Shape::Address);
            self.string_if(
                &at,
                c,
                "register",
                Shape::OneOf(&[
                    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10",
                    "r11", "r12", "r13", "r14", "r15",
                ]),
            );
            self.constant(&at, c);
            if let Some(j) = c.get("jump").filter(|j| !j.is_null()) {
                let at = join(&at, "jump");
                if let Some(j) = self.obj(&at, j, &["at", "condition", "target"], &[]) {
                    self.string_if(&at, j, "at", Shape::Address);
                    self.string_if(&at, j, "target", Shape::Address);
                    self.string_if(
                        &at,
                        j,
                        "condition",
                        Shape::OneOf(&[
                            "jo", "jno", "jb", "jae", "je", "jne", "jbe", "ja", "js", "jns", "jp",
                            "jnp", "jl", "jge", "jle", "jg",
                        ]),
                    );
                }
            }
        }
        let base = join(at, "ends");
        for (i, e) in self
            .array(&base, r.get("ends"), r["complete"] == true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(e) = self.obj(&at, e, &["end"], &["at"]) else {
                continue;
            };
            self.string_if(&at, e, "end", Shape::OneOf(ENDS));
            self.string_if(&at, e, "at", Shape::Address);
            if (e["end"] == "path_ends") == e.contains_key("at") {
                self.fault(
                    &join(&at, "at"),
                    "bad-value",
                    "every end but path_ends names its instruction",
                );
            }
        }
    }

    /// `result_compares`: counts over the call sites, each value with how many sites compare the
    /// result with it. ⚠ No count may exceed the sites it is of.
    pub(super) fn result_compares(&mut self, at: &str, value: &Value) {
        let Some(r) = self.obj(
            at,
            value,
            &[
                "sites",
                "unread",
                "compared",
                "values",
                "switch",
                "incomplete",
                "source",
                "method",
                "assumes",
                "task",
            ],
            &[],
        ) else {
            return;
        };
        for key in ["source", "method", "assumes", "task"] {
            self.string_if(at, r, key, Shape::Any);
        }
        for key in ["sites", "unread", "compared", "switch", "incomplete"] {
            self.integer(&join(at, key), r.get(key), 0);
        }
        let n = |k: &str| r.get(k).and_then(Value::as_u64).unwrap_or(0);
        for key in ["compared", "switch", "incomplete"] {
            if n(key) > n("sites") {
                self.fault(
                    &join(at, key),
                    "bad-value",
                    format!("{} of {} sites read", n(key), n("sites")),
                );
            }
        }
        let base = join(at, "values");
        for (i, v) in self
            .array(&base, r.get("values"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(v) = self.obj(&at, v, &["value", "signed", "bits", "sites"], &[]) else {
                continue;
            };
            self.constant(&at, v);
            self.integer(&join(&at, "sites"), v.get("sites"), 1);
            let sites = v.get("sites").and_then(Value::as_u64).unwrap_or(0);
            if sites > n("compared") {
                self.fault(
                    &join(&at, "sites"),
                    "bad-value",
                    format!("{sites} sites of {} that compare at all", n("compared")),
                );
            }
        }
    }
}
