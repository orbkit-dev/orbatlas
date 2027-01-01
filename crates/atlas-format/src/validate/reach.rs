// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The `reach` kind's rules (atl-107.87): [`crate::reach`]'s record, held key by key and then for
//! what its lists say of one another.

use super::kernel::address;
use super::*;
use crate::reach::{self, By, Copied, Direction, Reach, ARGUMENTS, KIND, LOST, MAX_STEPS};

/// Every fault of a reach file read back ([`crate::reach::assemble`]): `schema`, `library` and the
/// `reach` record. Empty: valid.
pub fn check_reach_file(doc: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: true,
        faults: Vec::new(),
    };
    let Some(map) = c.obj("", doc, &["schema", "library", KIND], &[]) else {
        return c.faults;
    };
    if map["schema"].as_str() != Some(reach::SCHEMA) {
        c.fault(
            "schema",
            "bad-schema-version",
            format!("not {}", reach::SCHEMA),
        );
        return c.faults;
    }
    c.string_if("", map, "library", Shape::Any);
    c.reach(KIND, &map[KIND]);
    c.faults
}

impl Checker {
    fn reach(&mut self, at: &str, value: &Value) {
        let Some(r) = self.obj(
            at,
            value,
            &[
                "image",
                "sha256",
                "method",
                "assumes",
                "task",
                "counts",
                "functions",
            ],
            &["ceilings"],
        ) else {
            return;
        };
        for key in ["image", "method", "assumes", "task"] {
            self.string_if(at, r, key, Shape::Any);
        }
        self.string_if(at, r, "sha256", Shape::Hex64);
        self.reach_ceilings(&join(at, "ceilings"), r);
        let base = join(at, "functions");
        let functions = self.array(&base, r.get("functions"), false);
        let mut previous = None;
        for (i, f) in functions.into_iter().flatten().enumerate() {
            let here = format!("{base}[{i}]");
            let start = address(&f["address"]);
            if start.is_some() && start <= previous {
                self.fault(&here, "bad-order", "functions ascend by address, each once");
            }
            previous = start.or(previous);
            self.reach_function(&here, f);
        }
        let at = join(at, "counts");
        let Some(c) = self.obj(&at, &r["counts"], &["exports", "read", "no_extent"], &[]) else {
            return;
        };
        for key in ["exports", "read", "no_extent"] {
            self.integer(&join(&at, key), c.get(key), 0);
        }
        let n = |key: &str| c[key].as_u64().unwrap_or(0);
        if n("read").checked_add(n("no_extent")) != Some(n("exports")) {
            self.fault(
                &at,
                "contradiction",
                "every export is either read or has no extent",
            );
        }
        if functions.map_or(0, Vec::len) as u64 > n("read") {
            self.fault(&at, "contradiction", "more functions listed than read");
        }
    }

    /// The ceilings the calls were held to, each below the registers there are, and no pointer handed
    /// to an import in a register past its own.
    fn reach_ceilings(&mut self, at: &str, r: &Map<String, Value>) {
        let Some(ceilings) = r.get("ceilings") else {
            return;
        };
        let Some(libraries) = ceilings.as_object().filter(|l| !l.is_empty()) else {
            return self.fault(
                at,
                "bad-value",
                "the ceilings by library, where there is one",
            );
        };
        for (library, nids) in libraries {
            let at = join(at, library);
            let Some(nids) = nids.as_object().filter(|n| !n.is_empty()) else {
                self.fault(&at, "bad-value", "the ceilings by NID, where there is one");
                continue;
            };
            for (nid, most) in nids {
                self.register(&join(&at, nid), Some(most));
            }
        }
        let handed = Reach::of(&Value::Object(r.clone()))
            .into_iter()
            .flat_map(|r| {
                let arguments = r.functions.into_iter().flat_map(|f| f.arguments);
                arguments.flat_map(|a| a.handed).collect::<Vec<_>>()
            });
        for h in handed {
            let most = &ceilings[h.library.unwrap_or_default()][&h.nid];
            if most.as_u64().is_some_and(|m| u64::from(h.parameter) >= m) {
                self.fault(
                    at,
                    "contradiction",
                    format!(
                        "the pointer in register {} at {:#x}, and {} takes {most}",
                        h.parameter, h.at, h.nid
                    ),
                );
            }
        }
    }

    fn reach_function(&mut self, at: &str, value: &Value) {
        let Some(f) = self.obj(at, value, &["address", "nids", "arguments"], &[]) else {
            return;
        };
        self.string_if(at, f, "address", Shape::Address);
        let nids = join(at, "nids");
        if let Some(list) = self.array(&nids, f.get("nids"), true) {
            for (i, n) in list.iter().enumerate() {
                self.string(&format!("{nids}[{i}]"), n, Shape::Any);
            }
            self.in_order(&nids, list, Value::as_str);
        }
        let base = join(at, "arguments");
        let Some(list) = self.array(&base, f.get("arguments"), true) else {
            return;
        };
        self.in_order(&base, list, |a| a["arg"].as_u64());
        for (i, a) in list.iter().enumerate() {
            self.reach_argument(&format!("{base}[{i}]"), a, address(&f["address"]));
        }
    }

    fn reach_argument(&mut self, at: &str, value: &Value, export: Option<u64>) {
        let Some(a) = self.obj(
            at,
            value,
            &["arg", "accesses"],
            &["lost", "handed", "copies", "lengths", "own_copy"],
        ) else {
            return;
        };
        self.register(&join(at, "arg"), a.get("arg"));
        if let Some(lost) = a.get("lost") {
            let at = join(at, "lost");
            if let Some(list) = self.array(&at, Some(lost), true) {
                for (i, w) in list.iter().enumerate() {
                    self.string(&format!("{at}[{i}]"), w, Shape::OneOf(LOST));
                }
                self.in_order(&at, list, Value::as_str);
            }
        }
        let of = join(at, "accesses");
        // None where the argument is only copied by a call, and read there.
        let list = self.array(&of, a.get("accesses"), a.get("own_copy").is_none());
        for (i, x) in list.into_iter().flatten().enumerate() {
            self.reach_access(&format!("{of}[{i}]"), x, export);
        }
        if let Some(handed) = a.get("handed") {
            let at = join(at, "handed");
            let list = self.array(&at, Some(handed), true);
            for (i, x) in list.into_iter().flatten().enumerate() {
                self.reach_handed(&format!("{at}[{i}]"), x, export);
            }
        }
        if let Some(copies) = a.get("copies") {
            let at = join(at, "copies");
            let list = self.array(&at, Some(copies), true);
            for (i, x) in list.into_iter().flatten().enumerate() {
                self.reach_copied(&format!("{at}[{i}]"), x, a);
            }
        }
        if let Some(lengths) = a.get("lengths") {
            let at = join(at, "lengths");
            let list = self.array(&at, Some(lengths), true);
            for (i, x) in list.into_iter().flatten().enumerate() {
                self.reach_length(&format!("{at}[{i}]"), x, export);
            }
        }
        if let Some(own) = a.get("own_copy") {
            let at = join(at, "own_copy");
            let list = self.array(&at, Some(own), true);
            for (i, x) in list.into_iter().flatten().enumerate() {
                self.reach_own_copy(&format!("{at}[{i}]"), x, export);
            }
        }
        // Each list in the model's order, each entry once.
        if let Ok(typed) = serde_json::from_value::<reach::Argument>(value.clone()) {
            let rises = typed.accesses.windows(2).all(|w| w[0] < w[1])
                && typed.handed.windows(2).all(|w| w[0] < w[1])
                && typed.copies.windows(2).all(|w| w[0] < w[1])
                && typed.lengths.windows(2).all(|w| w[0] < w[1])
                && typed.own_copy.windows(2).all(|w| w[0] < w[1]);
            if !rises {
                self.fault(
                    at,
                    "bad-order",
                    "accesses, handed, copies, lengths and own_copy ascend by offset, each once",
                );
            }
        }
    }

    fn reach_access(&mut self, at: &str, value: &Value, export: Option<u64>) {
        let Some(x) = self.obj(
            at,
            value,
            &["offset", "width", "access", "at", "function"],
            &["fill", "steps", "through"],
        ) else {
            return;
        };
        self.integer(&join(at, "width"), x.get("width"), 1);
        self.string_if(at, x, "access", Shape::OneOf(&["read", "write"]));
        if let Some(fill) = x.get("fill") {
            let at = join(at, "fill");
            self.integer(&at, Some(fill), 0);
            if fill.as_u64().is_some_and(|n| n > 0xff) {
                self.fault(&at, "bad-value", "a byte is at most 255");
            }
            if x["access"].as_str() != Some("write") || x["width"].as_u64() == Some(1) {
                self.fault(
                    &at,
                    "contradiction",
                    "the byte a write of more than one byte repeats",
                );
            }
        }
        self.reach_place(at, x, export);
    }

    fn reach_handed(&mut self, at: &str, value: &Value, export: Option<u64>) {
        let Some(x) = self.obj(
            at,
            value,
            &["offset", "nid", "parameter", "at", "function"],
            &["library", "steps", "through"],
        ) else {
            return;
        };
        for key in ["nid", "library"] {
            self.string_if(at, x, key, Shape::Any);
        }
        self.register(&join(at, "parameter"), x.get("parameter"));
        self.reach_place(at, x, export);
    }

    /// A copy: what it is made of is in the argument's other lists. The accesses its instructions
    /// make cover it without a gap, and one is wider than a field; an import's is a pointer handed.
    fn reach_copied(&mut self, at: &str, value: &Value, argument: &Map<String, Value>) {
        let Some(x) = self.obj(
            at,
            value,
            &["offset", "bytes", "access", "by", "at", "function"],
            &["steps", "through"],
        ) else {
            return;
        };
        self.integer(&join(at, "bytes"), x.get("bytes"), 1);
        self.string_if(at, x, "access", Shape::OneOf(&["read", "write"]));
        self.string_if(at, x, "by", Shape::OneOf(&["moves", "string", "import"]));
        let list = join(at, "at");
        for (i, a) in self
            .array(&list, x.get("at"), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            self.string(&format!("{list}[{i}]"), a, Shape::Address);
        }
        let Ok(copy) = serde_json::from_value::<Copied>(value.clone()) else {
            return self.fault(at, "bad-value", "a copy of bytes of the argument");
        };
        let of = |key: &str| {
            let list = argument.get(key).and_then(Value::as_array);
            let inside =
                |v: &&Value| v["function"] == x["function"] && v.get("steps") == x.get("steps");
            list.into_iter().flatten().filter(inside)
        };
        let shown = match copy.by {
            By::Import => {
                let parameter = u64::from(copy.access == Direction::Read);
                copy.at.len() == 1
                    && copy.steps.is_empty()
                    && of("handed").any(|h| {
                        h["offset"] == x["offset"]
                            && h["parameter"] == parameter
                            && h["at"] == x["at"][0]
                    })
            }
            by => {
                let pieces: Vec<reach::Access> = of("accesses")
                    .filter_map(|a| serde_json::from_value(a.clone()).ok())
                    .collect();
                let mut end = Some(copy.offset);
                let mut wide = false;
                for instruction in &copy.at {
                    let piece = pieces.iter().find(|a| {
                        a.at == *instruction
                            && a.access == copy.access
                            && a.offset >= copy.offset
                            && end.is_some_and(|e| a.offset <= e)
                    });
                    wide |= piece.is_some_and(|p| p.width > 8);
                    end = piece.zip(end).and_then(|(p, end)| {
                        Some(end.max(p.offset.checked_add_unsigned(p.width)?))
                    });
                }
                let whole = end == copy.offset.checked_add_unsigned(copy.bytes);
                let one = copy.at.len() == 1 && copy.steps.is_empty();
                whole && wide && (by == By::Moves || one)
            }
        };
        if !shown {
            self.fault(
                at,
                "contradiction",
                "the argument's own accesses, or its pointer handed to an import, make the copy, \
                 without a gap",
            );
        }
    }

    /// A constant number handed on with the pointer, the second half of a pair.
    fn reach_length(&mut self, at: &str, value: &Value, export: Option<u64>) {
        let Some(x) = self.obj(
            at,
            value,
            &["offset", "bytes", "parameter", "set", "at", "function"],
            &["data", "through"],
        ) else {
            return;
        };
        self.integer(&join(at, "bytes"), x.get("bytes"), 1);
        self.register(&join(at, "parameter"), x.get("parameter"));
        let set = join(at, "set");
        if let Some(list) = self.array(&set, x.get("set"), true) {
            for (i, a) in list.iter().enumerate() {
                self.string(&format!("{set}[{i}]"), a, Shape::Address);
            }
            self.in_order(&set, list, address);
        }
        if x.contains_key("data") {
            self.string_if(at, x, "data", Shape::Address);
        }
        self.reach_place(at, x, export);
    }

    /// A read of the library's own copy of the argument.
    fn reach_own_copy(&mut self, at: &str, value: &Value, export: Option<u64>) {
        let Some(x) = self.obj(
            at,
            value,
            &["offset", "width", "at", "function", "copied"],
            &["through"],
        ) else {
            return;
        };
        let width = join(at, "width");
        self.integer(&width, x.get("width"), 1);
        if x["width"].as_u64().is_some_and(|w| w > reach::FIELD) {
            self.fault(&width, "bad-value", "a field is read at most 8 bytes wide");
        }
        let copied = join(at, "copied");
        if let Some(list) = self.array(&copied, x.get("copied"), true) {
            for (i, a) in list.iter().enumerate() {
                self.string(&format!("{copied}[{i}]"), a, Shape::Address);
            }
            self.in_order(&copied, list, address);
        }
        self.reach_place(at, x, export);
    }

    /// An argument register's number.
    fn register(&mut self, at: &str, value: Option<&Value>) {
        self.integer(at, value, 0);
        if value
            .and_then(Value::as_u64)
            .is_some_and(|n| n >= u64::from(ARGUMENTS))
        {
            self.fault(
                at,
                "bad-value",
                format!("a call passes {ARGUMENTS} integer arguments in registers"),
            );
        }
    }

    /// Where an access or a call is: its offset and steps, its instruction, the function that holds
    /// it and the calls on the way to that.
    fn reach_place(&mut self, at: &str, x: &Map<String, Value>, export: Option<u64>) {
        if !x["offset"].is_i64() && !x["offset"].is_u64() {
            self.fault(
                &join(at, "offset"),
                "bad-type",
                format!("expected an integer, found {}", kind(&x["offset"])),
            );
        }
        self.string_if(at, x, "at", Shape::Address);
        self.string_if(at, x, "function", Shape::Address);
        if let Some(steps) = x.get("steps") {
            let at = join(at, "steps");
            if let Some(list) = self.array(&at, Some(steps), true) {
                for (i, s) in list.iter().enumerate() {
                    self.integer(&format!("{at}[{i}]"), Some(s), 2);
                }
                self.in_order(&at, list, Value::as_u64);
                let n: Vec<u64> = list
                    .iter()
                    .filter_map(Value::as_u64)
                    .filter(|n| *n > 0)
                    .collect();
                let covered = n.iter().any(|a| n.iter().any(|b| a != b && a % b == 0));
                if covered || n.len() > MAX_STEPS {
                    self.fault(
                        &at,
                        "bad-value",
                        format!("at most {MAX_STEPS} steps, none a multiple of another"),
                    );
                }
            }
        }
        let mut through = false;
        if let Some(calls) = x.get("through") {
            through = true;
            let at = join(at, "through");
            let list = self.array(&at, Some(calls), true);
            for (i, a) in list.into_iter().flatten().enumerate() {
                self.string(&format!("{at}[{i}]"), a, Shape::Address);
            }
        }
        let (Some(at_), Some(function), Some(export)) =
            (address(&x["at"]), address(&x["function"]), export)
        else {
            return;
        };
        if at_ < function {
            self.fault(
                &join(at, "at"),
                "contradiction",
                "the instruction is before the function that holds it",
            );
        }
        if through == (function == export) {
            self.fault(
                at,
                "contradiction",
                "an instruction of the export itself is reached through no call, and any other \
                 through one",
            );
        }
    }

    /// `list` ascends by `key`, each once.
    fn in_order<'v, K: PartialOrd>(
        &mut self,
        at: &str,
        list: &'v [Value],
        key: impl Fn(&'v Value) -> Option<K>,
    ) {
        if list
            .windows(2)
            .any(|w| matches!((key(&w[0]), key(&w[1])), (Some(a), Some(b)) if a >= b))
        {
            self.fault(at, "bad-order", "the list ascends, each once");
        }
    }
}
