// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A caller corpus's file (ps4-abi decision-10), and the word no file may carry: padding.

use super::*;

pub(super) fn is_padding(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "padding" | "pad")
}

/// ⚠ A hole may be padding, or a field the call had no value for, and nothing in any method here
/// can tell those apart. So no key in the file is called `padding` and no string value in it *is*
/// the word. A note reading "may be padding or a field this call had no value for" is the honest
/// sentence and stays legal; a field that asserts padding cannot be written at all.
/// The same refusal for another schema's document (the hardware files, ps4-abi decision-9).
pub fn padding_faults(doc: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: false,
        faults: Vec::new(),
    };
    check_no_padding(&mut c, "", doc);
    c.faults
}

pub(super) fn check_no_padding(c: &mut Checker, at: &str, node: &Value) {
    match node {
        Value::Object(map) => {
            for (key, value) in map {
                let here = join(at, key);
                if is_padding(key) {
                    c.fault(
                        &here,
                        "padding-named",
                        "an untouched range inside a written extent is a hole, never padding: \
                         nothing in these methods can tell padding from a field the call had no \
                         value for",
                    );
                }
                check_no_padding(c, &here, value);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                check_no_padding(c, &format!("{at}[{i}]"), item);
            }
        }
        Value::String(s) if is_padding(s) => c.fault(
            at,
            "padding-named",
            "the bare word \"padding\" is not a thing this repository can measure; an untouched \
             range is a hole and its note may say it might be padding",
        ),
        _ => {}
    }
}

/// Every fault in a caller-corpus file, `ps4-abi-callers/2` (ps4-abi decision-10, ABI-25).
pub fn check_corpus(doc: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: true,
        faults: Vec::new(),
    };
    let Some(map) = c.obj(
        "",
        doc,
        &[
            "schema",
            "library",
            "corpus",
            "callee",
            "tools",
            "budget",
            "functions",
            "structures",
        ],
        &[],
    ) else {
        return c.faults;
    };
    if !map["schema"]
        .as_str()
        .is_some_and(|s| crate::schema::accepts(s, crate::schema::CALLERS))
    {
        c.fault(
            "schema",
            "bad-schema-version",
            format!("not {}", crate::schema::CALLERS),
        );
        return c.faults;
    }
    c.string_if("", map, "library", Shape::Any);
    if let Some(corpus) = c.obj(
        "corpus",
        &map["corpus"],
        &["id", "name", "images", "unreadable", "relocations"],
        &["decision"],
    ) {
        c.caller_relocations("corpus.relocations", &corpus["relocations"]);
        let id = corpus["id"].as_str().unwrap_or("");
        if !crate::schema::valid_corpus_id(id) {
            c.fault(
                "corpus.id",
                "bad-value",
                "lower-case letters, digits and dashes",
            );
        }
        let expected = crate::conventions::is_retail(id).then_some(crate::schema::RETAIL_DECISION);
        if expected != corpus.get("decision").map(|d| d.as_str().unwrap_or("")) {
            c.fault(
                "corpus.decision",
                "retail-without-decision",
                "a retail title's corpus names decision-13, which admits it, and only a retail \
                 title's does",
            );
        }
        c.string_if("corpus", corpus, "name", Shape::Any);
        c.integer("corpus.images", corpus.get("images"), 0);
        c.array("corpus.unreadable", corpus.get("unreadable"), false);
    }
    if let Some(callee) = c.obj(
        "callee",
        &map["callee"],
        &["measured", "image_sha256", "firmware"],
        &[],
    ) {
        c.string_if("callee", callee, "measured", Shape::Any);
        c.string_if("callee", callee, "image_sha256", Shape::Hex64);
    }
    c.integer("budget", map.get("budget"), 1);
    for (nid, record) in map["functions"].as_object().into_iter().flatten() {
        let at = format!("functions.{nid}");
        let Some(r) = c.obj(
            &at,
            record,
            &["callers", "not_established", "assumptions"],
            &[
                "arity",
                "return_use",
                "float_arity",
                "caller_classes",
                "stack_arity",
                "usage",
                "sdk_arms",
                "call_constants",
                "result_compares",
            ],
        ) else {
            continue;
        };
        let ids = c.callers(&join(&at, "callers"), r.get("callers"));
        if let Some(k) = r.get("call_constants") {
            c.call_constants(&join(&at, "call_constants"), k, ids.as_ref(), false);
        }
        if let Some(arms) = r.get("sdk_arms") {
            c.sdk_arms(&join(&at, "sdk_arms"), arms);
        }
        if let Some(u) = r.get("return_use") {
            c.return_use(&join(&at, "return_use"), u);
        }
        if let Some(v) = r.get("result_compares") {
            c.result_compares(&join(&at, "result_compares"), v);
        }
        if let Some(u) = r.get("usage") {
            c.usage(&join(&at, "usage"), u, ids.as_ref());
        }
        if let Some(arity) = r.get("arity") {
            if arity.get("floor").is_some() {
                c.fault(
                    &join(&at, "arity.floor"),
                    "floor-in-corpus",
                    "a floor is the callee's, measured in measured/<lib>.json; a corpus file holds \
                     only what its callers show",
                );
            }
            c.arity(&join(&at, "arity"), arity, ids.as_ref());
        }
        if let Some(classes) = r.get("caller_classes") {
            c.caller_classes(&join(&at, "caller_classes"), classes);
        }
        if let Some(stack) = r.get("stack_arity") {
            if stack.get("floor").is_some() {
                c.fault(
                    &join(&at, "stack_arity.floor"),
                    "floor-in-corpus",
                    "a floor is the callee's, measured in measured/<lib>.json; a corpus file holds \
                     only what its callers show",
                );
            }
            c.arity(&join(&at, "stack_arity"), stack, ids.as_ref());
        }
        if let Some(floats) = r.get("float_arity") {
            if floats.get("floor").is_some() {
                c.fault(
                    &join(&at, "float_arity.floor"),
                    "floor-in-corpus",
                    "a floor is the callee's, measured in measured/<lib>.json; a corpus file holds \
                     only what its callers show",
                );
            }
            c.arity(&join(&at, "float_arity"), floats, ids.as_ref());
        }
    }
    for (key, record) in map["structures"].as_object().into_iter().flatten() {
        let at = format!("structures.{key}");
        if let Some(s) = c.obj(&at, record, &["from"], &["caller_writes", "shared_objects"]) {
            if let Some(w) = s.get("caller_writes") {
                c.caller_writes(&join(&at, "caller_writes"), w);
            }
            if let Some(w) = s.get("shared_objects") {
                c.shared_objects(&join(&at, "shared_objects"), key, w);
            }
            if s.len() == 1 {
                c.fault(
                    &at,
                    "missing-key",
                    "a structure record in a corpus file holds what its callers show: \
                     caller_writes, shared_objects or both",
                );
            }
        }
    }
    check_no_padding(&mut c, "", doc);
    c.faults
}

impl Checker {
    /// What callers did with a function's return value (ps4-abi ABI-28): counts, and never a type. ⚠ The
    /// counts must add up to the sites examined, and no key may claim a type, signedness or
    /// pointer-ness, which the strict key list refuses.
    pub(super) fn return_use(&mut self, at: &str, value: &Value) {
        let Some(u) = self.obj(
            at,
            value,
            &[
                "sites",
                "reads",
                "widest_read",
                "address",
                "sign_extended",
                "zero_extended",
                "overwritten",
                "returned",
                "call_before",
                "source",
                "method",
                "assumes",
                "task",
            ],
            &[],
        ) else {
            return;
        };
        for key in ["source", "method", "assumes"] {
            self.string_if(at, u, key, Shape::Any);
        }
        let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
        let reads: u64 = u["reads"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(w, c)| {
                if !matches!(w.as_str(), "8" | "16" | "32" | "64") {
                    self.fault(
                        &join(at, "reads"),
                        "bad-value",
                        format!("{w} is not a register width"),
                    );
                }
                c.as_u64().unwrap_or(0)
            })
            .sum();
        let total = reads + n("address") + n("overwritten") + n("returned") + n("call_before");
        if total != n("sites") {
            self.fault(
                &join(at, "sites"),
                "bad-value",
                format!(
                    "{} site(s), and the uses counted add up to {total}",
                    n("sites")
                ),
            );
        }
        let widest = u["reads"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(w, _)| w.parse::<u64>().ok())
            .max();
        if u["widest_read"].as_u64() != widest {
            self.fault(
                &join(at, "widest_read"),
                "bad-value",
                "the widest read is the widest width among reads",
            );
        }
    }

    /// The usage protocol (ps4-abi ABI-54): per side, NIDs with how many of `sites` had each in their
    /// window, most common first, and a sample among the function's callers.
    pub(super) fn usage(&mut self, at: &str, value: &Value, callers: Option<&BTreeSet<String>>) {
        let Some(u) = self.obj(
            at,
            value,
            &[
                "window", "sites", "before", "after", "distinct", "source", "method", "assumes",
                "task",
            ],
            &[],
        ) else {
            return;
        };
        for key in ["source", "method", "assumes", "task"] {
            self.string_if(at, u, key, Shape::Any);
        }
        self.integer(&join(at, "window"), u.get("window"), 1);
        self.integer(&join(at, "sites"), u.get("sites"), 1);
        let sites = u["sites"].as_u64().unwrap_or(0);
        let base = at;
        for side in ["before", "after"] {
            let at = join(base, side);
            let Some(list) = self.array(&at, u.get(side), false) else {
                continue;
            };
            let distinct = u["distinct"][side].as_u64();
            if distinct.is_none_or(|d| d < list.len() as u64) {
                self.fault(
                    &join(&join(base, "distinct"), side),
                    "bad-value",
                    "how many NIDs the windows held, at least as many as are listed",
                );
            }
            let mut last = u64::MAX;
            for (i, e) in list.iter().enumerate() {
                let at = format!("{at}[{i}]");
                let Some(e) = self.obj(&at, e, &["nid", "count", "sample"], &[]) else {
                    continue;
                };
                self.string_if(&at, e, "nid", Shape::Any);
                self.integer(&join(&at, "count"), e.get("count"), 1);
                let count = e["count"].as_u64().unwrap_or(0);
                if count > sites || count > last {
                    self.fault(
                        &join(&at, "count"),
                        "bad-value",
                        "a count is of the sites, and the list is most common first",
                    );
                }
                last = count;
                let sample = e["sample"].as_str();
                if sample.is_none_or(|s| callers.is_none_or(|c| !c.contains(s))) {
                    self.fault(
                        &join(&at, "sample"),
                        "bad-value",
                        "the sample is one of this function's callers[] ids",
                    );
                }
            }
        }
    }
}
