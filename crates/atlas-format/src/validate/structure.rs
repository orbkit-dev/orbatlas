// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A layout's record: its accesses, extents, holes, shared objects, the returns and what the
//! callers wrote.

use super::*;

impl Checker {
    pub(super) fn structure(&mut self, at: &str, key: &str, value: &Value) {
        let Some(s) = self.obj(
            at,
            value,
            &["from", "accesses", "holes", "not_established"],
            &[
                "write_extent",
                "access_extent",
                "caller_writes",
                "shared_objects",
                "kind",
                "field_flows",
                "field_logs",
                "other_images",
                "only_in",
            ],
        ) else {
            return;
        };
        // ps4-abi ABI-17: a pointer accessed below itself is a record of its own kind, with signed offsets
        // and no size, and it must carry a negative access to justify being one.
        let below = match s.get("kind") {
            None => false,
            Some(Value::String(k)) if k == "below_pointer" => true,
            Some(other) => {
                self.fault(
                    &join(at, "kind"),
                    "bad-value",
                    format!("the only kind is \"below_pointer\", not {other}"),
                );
                false
            }
        };
        if below {
            for extent in EXTENTS {
                if s.contains_key(extent) {
                    self.fault(
                        &join(at, extent),
                        "size-below-pointer",
                        "a pointer accessed below itself has no extent from zero, so no size",
                    );
                }
            }
            if s["holes"].as_array().is_some_and(|h| !h.is_empty()) {
                self.fault(
                    &join(at, "holes"),
                    "size-below-pointer",
                    "no extent, so no holes",
                );
            }
            let negative = s["accesses"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|a| a["offset"].as_i64().is_some_and(|o| o < 0));
            if !negative {
                self.fault(
                    &join(at, "kind"),
                    "below-pointer-without-cause",
                    "no access below the pointer: an ordinary record, not this kind",
                );
            }
        }
        let from_at = join(at, "from");
        if let Some(from) = self.obj(&from_at, &s["from"], &["function_nid", "arg"], &[]) {
            self.string_if(&from_at, from, "function_nid", Shape::Any);
            self.integer(&join(&from_at, "arg"), from.get("arg"), 0);
        }
        for extent in EXTENTS {
            if let Some(size) = s.get(extent) {
                let at = join(at, extent);
                if let Some(size) = self.obj(&at, size, &["bytes", "method", "assumes"], &["task"])
                {
                    self.integer(&join(&at, "bytes"), size.get("bytes"), 1);
                    self.string_if(&at, size, "method", Shape::Any);
                    self.string_if(&at, size, "assumes", Shape::Any);
                }
            }
        }
        if !below {
            self.extents(at, s);
        }
        let base = join(at, "accesses");
        for (i, a) in self
            .array(&base, s.get("accesses"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(a) = self.obj(
                &at,
                a,
                &["offset", "width", "access", "zero", "evidence", "method"],
                &["at", "task"],
            ) else {
                continue;
            };
            if below {
                if a.get("offset").and_then(Value::as_i64).is_none() {
                    self.fault(&join(&at, "offset"), "bad-type", "an offset is an integer");
                }
            } else {
                self.integer(&join(&at, "offset"), a.get("offset"), 0);
            }
            self.integer(&join(&at, "width"), a.get("width"), 1);
            self.string_if(&at, a, "access", Shape::OneOf(ACCESSES));
            self.string_if(&at, a, "evidence", Shape::OneOf(EVIDENCE));
            // `null` says there was no stored value to ask about, which is true of a read and of
            // nothing else: a write whose value nobody recorded is a fact that went missing.
            match &a["zero"] {
                Value::Null if a["access"].as_str() != Some("read") => self.fault(
                    &join(&at, "zero"),
                    "bad-value",
                    "zero may be null only for a read, where no value was stored; a write was \
                     seen and whether it stored zero is part of what was seen",
                ),
                Value::Null | Value::Bool(_) => {}
                other => self.fault(
                    &join(&at, "zero"),
                    "bad-type",
                    format!(
                        "expected a boolean, or null for a read, found {}",
                        kind(other)
                    ),
                ),
            }
            self.string_if(&at, a, "method", Shape::Any);
            self.string_if(&at, a, "at", Shape::Address);
            // Each extent is the furthest byte its accesses reached, so none lies past it (ps4-abi ABI-97,
            // ps4-abi ABI-151): every access against access_extent, a write also against write_extent.
            let reach = a["offset"]
                .as_u64()
                .zip(a["width"].as_u64())
                .map(|(o, w)| o.checked_add(w));
            let write = a["access"].as_str() == Some("write");
            for (extent, applies, code) in [
                ("access_extent", true, "access-past-the-extent"),
                ("write_extent", write, "write-past-the-write-extent"),
            ] {
                let bytes = s.get(extent).and_then(|z| z["bytes"].as_u64());
                if let (true, Some(bytes), Some(reach)) = (applies, bytes, reach) {
                    if reach.is_none_or(|end| end > bytes) {
                        self.fault(
                            &at,
                            code,
                            format!(
                                "the {} at +{} of {} byte(s) ends past the {extent} of {bytes} \
                                 bytes: the extent measured is not the furthest byte reached",
                                a["access"].as_str().unwrap_or("access"),
                                a["offset"],
                                a["width"]
                            ),
                        );
                    }
                }
            }
        }
        let base = join(at, "holes");
        for (i, h) in self
            .array(&base, s.get("holes"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            if let Some(h) = self.obj(&at, h, &["offset", "bytes", "note"], &[]) {
                self.integer(&join(&at, "offset"), h.get("offset"), 0);
                self.integer(&join(&at, "bytes"), h.get("bytes"), 1);
                self.string_if(&at, h, "note", Shape::Any);
            }
        }
        if let Some(c) = s.get("caller_writes") {
            self.caller_writes(&join(at, "caller_writes"), c);
        }
        if let Some(c) = s.get("shared_objects") {
            self.shared_objects(&join(at, "shared_objects"), key, c);
        }
        for (name, items) in [("field_flows", "edges"), ("field_logs", "logs")] {
            if let Some(c) = s.get(name) {
                self.field_facts(&join(at, name), items, c);
            }
        }
        self.not_established(&join(at, "not_established"), &s["not_established"]);
    }

    /// ps4-abi ABI-151: the two extents, each held to its own rule. access_extent is exactly the furthest
    /// byte the accesses listed reached, and a record with an access must carry it: a larger one
    /// claims bytes nothing touched. write_extent is what the run's write log gave, and there is none
    /// without a write; no write lies past it (checked per access).
    pub(super) fn extents(&mut self, at: &str, s: &Map<String, Value>) {
        let reach = |write_only: bool| {
            s["accesses"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|a| !write_only || a["access"].as_str() == Some("write"))
                .filter_map(|a| a["offset"].as_u64()?.checked_add(a["width"].as_u64()?))
                .max()
        };
        for (extent, write_only, what) in [
            ("access_extent", false, "access"),
            ("write_extent", true, "write"),
        ] {
            let bytes = s.get(extent).and_then(|z| z["bytes"].as_u64());
            match (reach(write_only), bytes) {
                (Some(_), None) if !write_only => self.fault(
                    &join(at, extent),
                    "access-extent-missing",
                    "the record has accesses, so how far they reached is measured and must be \
                     recorded",
                ),
                (None, Some(_)) => self.fault(
                    &join(at, extent),
                    "extent-without-access",
                    format!("an extent from no {what}: nothing here reached any byte"),
                ),
                (Some(furthest), Some(bytes)) if furthest < bytes && !write_only => self.fault(
                    &join(at, extent),
                    "extent-past-the-accesses",
                    format!(
                        "the {extent} is {bytes} bytes and the furthest {what} ends at {furthest}: \
                         the extent claims bytes nothing reached"
                    ),
                ),
                _ => {}
            }
        }
    }

    /// Where a field's contents went (ps4-abi ABI-77): `edges` to a call's or a syscall's parameter, or
    /// `logs` printed under a format's conversion. ⚠ Never a name or a type: a key such as `name` or
    /// `pointer` is refused as unknown, because nothing measured it.
    pub(super) fn field_facts(&mut self, at: &str, items: &str, value: &Value) {
        let Some(c) = self.obj(at, value, &[items, "method", "assumes", "task"], &[]) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, c, key, Shape::Any);
        }
        let base = join(at, items);
        let list = self.array(&base, c.get(items), true);
        for (i, e) in list.into_iter().flatten().enumerate() {
            let at = format!("{base}[{i}]");
            const HEAD: [&str; 5] = ["offset", "width", "bits", "read_at", "at"];
            let (required, optional): (Vec<&str>, &[&str]) = if items == "edges" {
                let mut r = HEAD.to_vec();
                r.extend(["to", "callee_position"]);
                (r, &["nr", "target", "nid", "nids", "library"])
            } else {
                let mut r = HEAD.to_vec();
                r.extend(["string", "string_position", "value_position", "word"]);
                (r, &[])
            };
            let Some(e) = self.obj(&at, e, &required, optional) else {
                continue;
            };
            self.integer(&join(&at, "offset"), e.get("offset"), 0);
            self.integer(&join(&at, "width"), e.get("width"), 1);
            self.integer(&join(&at, "bits"), e.get("bits"), 1);
            self.string_if(&at, e, "read_at", Shape::Address);
            self.string_if(&at, e, "at", Shape::Address);
            if items == "edges" {
                self.integer(&join(&at, "callee_position"), e.get("callee_position"), 0);
                self.string_if(
                    &at,
                    e,
                    "to",
                    Shape::OneOf(&["syscall", "import", "internal"]),
                );
                self.string_if(&at, e, "target", Shape::Address);
            } else {
                self.string_if(&at, e, "string", Shape::Any);
                self.integer(&join(&at, "string_position"), e.get("string_position"), 0);
                self.integer(&join(&at, "value_position"), e.get("value_position"), 1);
                if !(e["word"].is_null() || e["word"].is_string()) {
                    self.fault(&join(&at, "word"), "bad-type", "a word or null");
                }
            }
        }
    }

    /// The layouts one caller passed the same object to in one run (ps4-abi ABI-48): each by its key, with
    /// how many call sites showed it and some of them. ⚠ Never a type: a key such as `same_type` is
    /// refused as unknown, because an address shared says where two objects begin, not what they are.
    pub(super) fn shared_objects(&mut self, at: &str, own: &str, value: &Value) {
        let Some(c) = self.obj(at, value, &["with", "method", "assumes", "task"], &[]) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, c, key, Shape::Any);
        }
        let base = join(at, "with");
        let with = self.array(&base, c.get("with"), true);
        for (i, w) in with.into_iter().flatten().enumerate() {
            let at = format!("{base}[{i}]");
            let Some(w) = self.obj(&at, w, &["key", "sites", "call_sites"], &[]) else {
                continue;
            };
            let key = w["key"].as_str().unwrap_or("");
            let parts: Vec<&str> = key.split(':').collect();
            let shaped = parts.len() == 3
                && parts[2]
                    .strip_prefix("arg")
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if !shaped || (!own.is_empty() && key == own) {
                self.fault(
                    &join(&at, "key"),
                    "bad-value",
                    format!(
                        "{:?} is not another layout's key, `<library>:<nid>:arg<N>`",
                        w["key"]
                    ),
                );
            }
            self.integer(&join(&at, "sites"), w.get("sites"), 1);
            let sites = w["sites"].as_u64().unwrap_or(0);
            let listed = join(&at, "call_sites");
            let calls = self.array(&listed, w.get("call_sites"), true);
            if calls.is_some_and(|l| l.len() as u64 > sites) {
                self.fault(&listed, "bad-value", "more call sites listed than counted");
            }
            for (j, s) in calls.into_iter().flatten().enumerate() {
                let at = format!("{listed}[{j}]");
                if let Some(s) = self.obj(&at, s, &["caller", "other", "region"], &[]) {
                    self.string_if(&at, s, "caller", Shape::Any);
                    self.string_if(&at, s, "other", Shape::Any);
                    self.string_if(
                        &at,
                        s,
                        "region",
                        Shape::OneOf(&["stack", "module", "argument"]),
                    );
                }
            }
        }
    }

    /// Who last wrote rax before each return (ps4-abi ABI-18). ⚠ Only an instruction carries a width, and
    /// no entry carries a type: a key such as `signed` or `pointer` is refused as unknown, because
    /// nothing measured it.
    pub(super) fn returns(&mut self, at: &str, value: Option<&Value>) {
        const COMMON: [&str; 6] = ["by", "ret_at", "import_value", "method", "assumes", "task"];
        let with = |extra: &[&'static str]| -> Vec<&'static str> {
            COMMON.iter().chain(extra).copied().collect()
        };
        for (i, r) in self
            .array(at, value, true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{at}[{i}]");
            let required = match r["by"].as_str() {
                Some("instruction") => with(&["at", "bits", "source_bits"]),
                Some("none") => with(&[]),
                Some("callee" | "emulated_call") => with(&["call_at"]),
                Some("syscall") => with(&["at"]),
                _ => {
                    self.fault(
                        &join(&at, "by"),
                        "bad-value",
                        "rax is last written by an instruction, by nothing since entry, or by a \
                         callee, an emulated call or a syscall whose value was passed through",
                    );
                    continue;
                }
            };
            let Some(o) = self.obj(&at, r, &required, &["thread_value"]) else {
                continue;
            };
            for key in ["at", "call_at", "ret_at"] {
                self.string_if(&at, o, key, Shape::Address);
            }
            for key in ["method", "assumes", "task"] {
                self.string_if(&at, o, key, Shape::Any);
            }
            if !o["import_value"].is_boolean() {
                self.fault(&join(&at, "import_value"), "bad-type", "expected a boolean");
            }
            if o.get("thread_value").is_some_and(|v| !v.is_boolean()) {
                self.fault(&join(&at, "thread_value"), "bad-type", "expected a boolean");
            }
            let width = |v: &Value| v.as_u64().filter(|b| [8, 16, 32, 64].contains(b));
            if o.contains_key("bits") {
                let bits = width(&o["bits"]);
                if bits.is_none() {
                    self.fault(
                        &join(&at, "bits"),
                        "bad-return-width",
                        format!(
                            "{} is not the width of a register: 8, 16, 32 or 64",
                            o["bits"]
                        ),
                    );
                }
                let source = o.get("source_bits").unwrap_or(&Value::Null);
                if !source.is_null() && width(source).is_none_or(|s| bits.is_some_and(|b| s >= b)) {
                    self.fault(
                        &join(&at, "source_bits"),
                        "bad-return-width",
                        format!(
                            "an extending move reads fewer bits than it writes; {source} against {}",
                            o["bits"]
                        ),
                    );
                }
            }
        }
    }

    /// Per argument position, who last wrote the register before the call (ps4-abi ABI-24): `null`, or
    /// an instruction with its width, a callee that ran, or the clobber marker.
    pub(super) fn arg_writers(&mut self, at: &str, value: &Value) {
        let Some(list) = self.array(at, Some(value), false) else {
            return;
        };
        if list.len() != 6 {
            self.fault(
                at,
                "bad-value",
                "one entry per argument register, rdi to r9",
            );
        }
        for (i, w) in list.iter().enumerate() {
            let at = format!("{at}[{i}]");
            if w.is_null() {
                continue;
            }
            match w["by"].as_str() {
                Some("instruction") => {
                    if let Some(o) = self.obj(&at, w, &["by", "at", "bits", "source_bits"], &[]) {
                        self.string_if(&at, o, "at", Shape::Address);
                        self.integer(&join(&at, "bits"), o.get("bits"), 8);
                        if !o["source_bits"].is_null() {
                            self.integer(&join(&at, "source_bits"), o.get("source_bits"), 8);
                        }
                    }
                }
                Some("callee") => {
                    if let Some(o) = self.obj(&at, w, &["by", "call_at"], &[]) {
                        self.string_if(&at, o, "call_at", Shape::Address);
                    }
                }
                Some("emulated_call") => {
                    self.obj(&at, w, &["by"], &[]);
                }
                _ => self.fault(
                    &at,
                    "bad-value",
                    "a writer is by an instruction, a callee, or an emulated call",
                ),
            }
        }
    }

    /// What callers wrote where they passed a pointer (ps4-abi ABI-24). ⚠ Never a size: a floor on what
    /// those callers pass, which may include a neighbouring local.
    pub(super) fn caller_writes(&mut self, at: &str, value: &Value) {
        let Some(c) = self.obj(
            at,
            value,
            &["sites", "writes", "method", "assumes", "task"],
            &["incomplete_sites"],
        ) else {
            return;
        };
        self.integer(&join(at, "sites"), c.get("sites"), 1);
        self.string_if(at, c, "method", Shape::Any);
        self.string_if(at, c, "assumes", Shape::Any);
        let sites = c["sites"].as_u64().unwrap_or(0);
        let base = join(at, "writes");
        for (i, w) in self
            .array(&base, c.get("writes"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(w) = self.obj(
                &at,
                w,
                &["offset", "width", "sites", "values"],
                &["by_callee", "import_value"],
            ) else {
                continue;
            };
            self.integer(&join(&at, "offset"), w.get("offset"), 0);
            self.integer(&join(&at, "width"), w.get("width"), 1);
            self.integer(&join(&at, "sites"), w.get("sites"), 1);
            if w["sites"].as_u64().is_some_and(|n| n > sites) {
                self.fault(
                    &join(&at, "sites"),
                    "bad-value",
                    "more sites than the record examined",
                );
            }
        }
    }
}
