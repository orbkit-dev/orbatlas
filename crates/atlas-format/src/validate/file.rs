// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The file: its top-level keys, the image's globals (ps4-abi ABI-152), its other images (ps4-abi ABI-149), a
//! console's corroborations, and what a floor owes FreeBSD's table, memory and operands.

use super::*;

impl Checker {
    pub(super) fn file(&mut self, whole: &Value, doc: &Map<String, Value>) {
        self.obj(
            "",
            whole,
            &[
                "schema",
                "library",
                "module",
                "image",
                "tools",
                "pins",
                "functions",
                "structures",
            ],
            &[
                "example",
                "reproduce",
                "caller_relocations",
                "other_images",
                "globals",
                "objects",
                "kernel",
            ],
        );
        let swept = doc["pins"]
            .as_array()
            .is_some_and(|p| p.iter().any(|p| p["name"] == "caller corpus"));
        match doc.get("caller_relocations") {
            Some(record) => self.caller_relocations("caller_relocations", record),
            None if swept => self.fault(
                "caller_relocations",
                "missing-caller-relocations",
                "a file with a caller corpus records which of its images had incomplete relocations",
            ),
            None => {}
        }
        self.string_if("", doc, "library", Shape::Any);
        self.string_if("", doc, "module", Shape::Any);
        if doc.contains_key("example") {
            self.string_if("", doc, "example", Shape::Any);
            if self.under_measured {
                self.fault(
                    "example",
                    "example-in-measured",
                    "`example` marks a file as an illustration rather than a measurement, and a \
                     file under measured/ may not carry it",
                );
            }
        }
        if let Some(image) = doc.get("image") {
            if let Some(image) = self.obj(
                "image",
                image,
                &["name", "source_path", "sha256", "firmware"],
                // ps4-abi decision-29 §6b: absent means ps4. The words only the loader knows: absent
                // means none (atl-107.79).
                &["platform", "loader_words"],
            ) {
                if let Some(words) = image.get("loader_words") {
                    self.loader_words("image.loader_words", words);
                }
                for key in ["name", "source_path", "firmware"] {
                    self.string_if("image", image, key, Shape::Any);
                }
                self.string_if("image", image, "sha256", Shape::Hex64);
                if image
                    .get("platform")
                    .is_some_and(|p| !p.as_str().is_some_and(atlas_shared::platforms::is_platform))
                {
                    self.fault(
                        "image.platform",
                        "bad-value",
                        format!(
                            "a platform is one of {} (absent: {})",
                            atlas_shared::platforms::PLATFORMS.join(", "),
                            crate::conventions::DEFAULT_PLATFORM
                        ),
                    );
                }
            }
        }
        if let Some(tools) = self.array("tools", doc.get("tools"), true) {
            for (i, tool) in tools.iter().enumerate() {
                let at = format!("tools[{i}]");
                if let Some(tool) =
                    self.obj(&at, tool, &["name", "revision"], &["report_schema", "note"])
                {
                    for key in ["name", "revision", "report_schema", "note"] {
                        self.string_if(&at, tool, key, Shape::Any);
                    }
                }
            }
        }
        if let Some(pins) = self.array("pins", doc.get("pins"), false) {
            for (i, pin) in pins.iter().enumerate() {
                let at = format!("pins[{i}]");
                if let Some(pin) = self.obj(&at, pin, &["name", "revision"], &["note"]) {
                    for key in ["name", "revision", "note"] {
                        self.string_if(&at, pin, key, Shape::Any);
                    }
                }
            }
        }
        if doc.contains_key("reproduce") {
            if let Some(steps) = self.array("reproduce", doc.get("reproduce"), false) {
                for (i, step) in steps.iter().enumerate() {
                    let at = format!("reproduce[{i}]");
                    if let Some(step) = self.obj(&at, step, &["name", "command"], &[]) {
                        self.string_if(&at, step, "name", Shape::Any);
                        self.string_if(&at, step, "command", Shape::Any);
                    }
                }
            }
        }
        self.each("functions", doc.get("functions"), Self::function);
        self.each("structures", doc.get("structures"), Self::structure);
        self.corroborations(doc);
        self.other_images(doc);
        if let Some(g) = doc.get("globals") {
            self.globals("globals", g);
        }
        if let Some(o) = doc.get("objects") {
            self.objects("objects", o);
        }
        // ATL-88 stage 2: the image's kernel interfaces.
        if let Some(k) = doc.get("kernel") {
            self.kernel("kernel", k);
        }
    }

    /// The words of the image only the loader knows (atl-107.79): their addresses, at least one,
    /// ascending, each once.
    fn loader_words(&mut self, at: &str, value: &Value) {
        let Some(record) = self.obj(at, value, &["addresses", "method", "task"], &[]) else {
            return;
        };
        for key in ["method", "task"] {
            self.string_if(at, record, key, Shape::Any);
        }
        let here = join(at, "addresses");
        let Some(words) = self.array(&here, record.get("addresses"), true) else {
            return;
        };
        for (i, word) in words.iter().enumerate() {
            self.string(&format!("{here}[{i}]"), word, Shape::Address);
        }
        let numbers: Vec<_> = words
            .iter()
            .filter_map(Value::as_str)
            .filter_map(crate::conventions::address)
            .collect();
        if !numbers.windows(2).all(|w| w[0] < w[1]) {
            self.fault(&here, "bad-order", "the addresses ascend, each once");
        }
    }

    /// ps4-abi ABI-152: the image's global state. Every access names its function and instruction by
    /// address, its width (none for an address taken) and its direction, and how the address was
    /// known; the candidates are a proposal with their own method and assumption, never a size.
    pub(super) fn globals(&mut self, at: &str, value: &Value) {
        let Some(g) = self.obj(
            at,
            value,
            &[
                "addresses",
                "functions",
                "counts",
                "ranges_from",
                "candidates",
                "method",
                "assumes",
                "task",
            ],
            &["not_established"],
        ) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, g, key, Shape::Any);
        }
        self.string_if(
            at,
            g,
            "ranges_from",
            Shape::OneOf(&[".eh_frame_hdr", "exports"]),
        );
        let base = join(at, "addresses");
        let mut previous = None;
        for (i, entry) in self
            .array(&base, g.get("addresses"), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let Some(e) = self.obj(&here, entry, &["address", "accesses"], &[]) else {
                continue;
            };
            self.string_if(&here, e, "address", Shape::Address);
            let address = e["address"]
                .as_str()
                .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok());
            if address.is_some() && address <= previous {
                self.fault(&here, "not-sorted", "addresses ascend, each once");
            }
            previous = address;
            let list = join(&here, "accesses");
            for (j, a) in self
                .array(&list, e.get("accesses"), true)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let here = format!("{list}[{j}]");
                let Some(a) = self.obj(
                    &here,
                    a,
                    &["function", "at", "width", "access", "via"],
                    &["slot", "lea"],
                ) else {
                    continue;
                };
                self.string_if(&here, a, "function", Shape::Address);
                self.string_if(&here, a, "at", Shape::Address);
                self.string_if(
                    &here,
                    a,
                    "access",
                    Shape::OneOf(&["read", "write", "read-write", "address"]),
                );
                self.string_if(&here, a, "via", Shape::OneOf(&["rip", "relocated", "lea"]));
                // A width is what was read or written; an address taken has none.
                match (a["access"].as_str(), &a["width"]) {
                    (Some("address"), Value::Null) => {}
                    (Some("address"), _) => self.fault(
                        &join(&here, "width"),
                        "bad-value",
                        "an address taken reads nothing, so it has no width",
                    ),
                    _ => self.integer(&join(&here, "width"), a.get("width"), 1),
                }
                // How the register was known is named where it was: the slot, or the lea.
                for (via, key) in [("relocated", "slot"), ("lea", "lea")] {
                    if (a["via"] == via) != a.contains_key(key) {
                        self.fault(
                            &join(&here, key),
                            "bad-value",
                            format!("an address known {via} names its {key}, and only then"),
                        );
                    } else if a.contains_key(key) {
                        self.string_if(&here, a, key, Shape::Address);
                    }
                }
            }
        }
        let at_c = join(at, "candidates");
        if let Some(c) = self.obj(
            &at_c,
            &g["candidates"],
            &["ranges", "gap", "method", "assumes"],
            &[],
        ) {
            self.string_if(&at_c, c, "method", Shape::Any);
            self.string_if(&at_c, c, "assumes", Shape::Any);
            self.integer(&join(&at_c, "gap"), c.get("gap"), 0);
            let base = join(&at_c, "ranges");
            for (i, r) in self
                .array(&base, c.get("ranges"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let here = format!("{base}[{i}]");
                if let Some(r) =
                    self.obj(&here, r, &["start", "end", "addresses", "functions"], &[])
                {
                    self.string_if(&here, r, "start", Shape::Address);
                    self.string_if(&here, r, "end", Shape::Address);
                    // A candidate joins at least two addresses: one alone is a global, not a range.
                    self.integer(&join(&here, "addresses"), r.get("addresses"), 2);
                }
            }
        }
        if let Some(ne) = g.get("not_established") {
            self.not_established(&join(at, "not_established"), ne);
        }
    }

    /// ps4-abi ABI-149: each other image of the library, and what it shows of each function and layout,
    /// against this file's image. A verdict names an image `other_images` lists, and says the facts
    /// agree, or lists each that differs, or that the other image lacks it; a record only another
    /// image has names that image in `only_in`.
    pub(super) fn other_images(&mut self, doc: &Map<String, Value>) {
        let mut images = BTreeSet::new();
        if let Some(other) = doc.get("other_images") {
            match other.as_object() {
                Some(map) => {
                    for (name, entry) in map {
                        let at = format!("other_images.{name}");
                        images.insert(name.clone());
                        let Some(e) = self.obj(
                            &at,
                            entry,
                            &[
                                "name",
                                "source_path",
                                "sha256",
                                "firmware",
                                "module",
                                "role",
                                "functions",
                                "layouts",
                                "method",
                                "assumes",
                                "task",
                            ],
                            &[],
                        ) else {
                            continue;
                        };
                        // ps4-abi ABI-154: what the image is to a program, which decides the header.
                        if e["role"]
                            .as_str()
                            .and_then(crate::images::Role::of)
                            .is_none()
                        {
                            self.fault(
                                &join(&at, "role"),
                                "bad-role",
                                "an other image's role is \"variant\" or \"system\"",
                            );
                        }
                        for key in [
                            "source_path",
                            "firmware",
                            "module",
                            "method",
                            "assumes",
                            "task",
                        ] {
                            self.string_if(&at, e, key, Shape::Any);
                        }
                        self.string_if(&at, e, "sha256", Shape::Hex64);
                        if e["name"].as_str() != Some(name) {
                            self.fault(
                                &join(&at, "name"),
                                "key-mismatch",
                                "an other image is keyed by its name",
                            );
                        }
                    }
                }
                None => self.fault("other_images", "bad-type", "a map of image name to image"),
            }
        }
        for (section, absent) in [("functions", "exported"), ("structures", "accessed")] {
            for (key, record) in doc
                .get(section)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                let at = format!("{section}.{key}");
                if let Some(only) = record.get("only_in") {
                    if !only.as_str().is_some_and(|o| images.contains(o)) {
                        self.fault(
                            &join(&at, "only_in"),
                            "unknown-image",
                            "only_in names an image other_images lists",
                        );
                    }
                }
                let Some(verdicts) = record.get("other_images") else {
                    continue;
                };
                let Some(verdicts) = verdicts.as_object() else {
                    self.fault(
                        &join(&at, "other_images"),
                        "bad-type",
                        "a map of image to verdict",
                    );
                    continue;
                };
                for (image, v) in verdicts {
                    let here = format!("{at}.other_images.{image}");
                    if !images.contains(image) {
                        self.fault(
                            &here,
                            "unknown-image",
                            "a verdict names an image other_images lists",
                        );
                    }
                    let differs = v["differs"].as_array();
                    let fine = match v.as_object().map(|m| m.len()) {
                        Some(1) => v["equal"] == true || v[absent] == false,
                        Some(2) => {
                            v["equal"] == false
                                && differs.is_some_and(|d| {
                                    !d.is_empty() && d.iter().all(Value::is_string)
                                })
                        }
                        _ => false,
                    };
                    if !fine {
                        self.fault(
                            &here,
                            "bad-verdict",
                            format!(
                                "a verdict is {{\"equal\": true}}, {{\"equal\": false, \"differs\": \
                                 [what, ...]}} or {{\"{absent}\": false}}: a difference is listed, never \
                                 merged into this image's facts"
                            ),
                        );
                    }
                }
            }
        }
    }

    /// ps4-abi ABI-89, decision-28: an export that corroborates a syscall number in a floor's
    /// `kernel_table` is in this file, and issues that number and no other.
    pub(super) fn corroborations(&mut self, doc: &Map<String, Value>) {
        let Some(functions) = doc.get("functions").and_then(Value::as_object) else {
            return;
        };
        for (nid, record) in functions {
            let syscalls = record["arity"]["floor"]["kernel_table"]["syscalls"].as_array();
            for (i, s) in syscalls.into_iter().flatten().enumerate() {
                let Some(by) = s["corroborated_by"].as_str() else {
                    continue;
                };
                let issued: BTreeSet<u64> = functions.get(by).map_or_else(BTreeSet::new, |r| {
                    let run = r["syscalls"].as_array().into_iter().flatten();
                    let read = r["stub_calls"]["calls"].as_array().into_iter().flatten();
                    run.chain(read).filter_map(|s| s["nr"].as_u64()).collect()
                });
                if issued.len() != 1 || issued.first().copied() != s["nr"].as_u64() {
                    self.fault(
                        &format!(
                            "functions.{nid}.arity.floor.kernel_table.syscalls[{i}].corroborated_by"
                        ),
                        "uncorroborated",
                        format!(
                            "{by} is not an export of this file that issues syscall {} and no \
                             other",
                            s["nr"]
                        ),
                    );
                }
            }
        }
    }

    /// A floor's `kernel_table` (ps4-abi ABI-89): the floor the function's own uses give, and the syscalls
    /// whose FreeBSD rows raised it to `value`, which the two must together reach exactly.
    pub(super) fn kernel_table(&mut self, at: &str, value: &Value, floor: Option<u64>) {
        let Some(t) = self.obj(
            at,
            value,
            &["own_floor", "syscalls", "method", "assumes", "task"],
            &[],
        ) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, t, key, Shape::Any);
        }
        let own = t["own_floor"].as_u64();
        if !(t["own_floor"].is_null() || own.is_some()) {
            self.fault(&join(at, "own_floor"), "bad-type", "an integer or null");
        }
        let mut top = own.unwrap_or(0);
        let base = join(at, "syscalls");
        for (i, s) in self
            .array(&base, t.get("syscalls"), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(s) = self.obj(
                &at,
                s,
                &[
                    "nr",
                    "kernel_arity",
                    "arguments",
                    "freebsd_name",
                    "corroborated_by",
                ],
                &[],
            ) else {
                continue;
            };
            self.integer(&join(&at, "nr"), s.get("nr"), 0);
            if !(s["kernel_arity"].is_null() || s["kernel_arity"].is_u64()) {
                self.fault(&join(&at, "kernel_arity"), "bad-type", "an integer or null");
            }
            let args: Vec<u64> = s["arguments"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .collect();
            if args.is_empty() || args.iter().any(|&a| a < own.unwrap_or(0)) {
                self.fault(
                    &join(&at, "arguments"),
                    "bad-value",
                    "the arguments the table counted, each at or above own_floor",
                );
            }
            top = top.max(args.iter().map(|a| a + 1).max().unwrap_or(0));
            let name = s["freebsd_name"].as_str();
            if !(s["freebsd_name"].is_null() || name.is_some()) {
                self.fault(&join(&at, "freebsd_name"), "bad-type", "a string or null");
            }
            match &s["corroborated_by"] {
                Value::Null => {}
                Value::String(by) => {
                    let named = name
                        .map(atlas_shared::syscall_export_names)
                        .unwrap_or_default()
                        .iter()
                        .any(|n| atlas_shared::nid(n) == *by);
                    if !named {
                        self.fault(
                            &join(&at, "corroborated_by"),
                            "uncorroborated",
                            format!(
                                "{by} is not the NID of the name syscalls.master gives this \
                                 number ({}), bare or after _, __ or __sys_",
                                name.unwrap_or("none")
                            ),
                        );
                    }
                }
                _ => self.fault(&join(&at, "corroborated_by"), "bad-type", "a NID or null"),
            }
        }
        if floor.is_some_and(|f| f != top || own.is_some_and(|o| o >= f)) {
            self.fault(
                at,
                "bad-value",
                format!(
                    "own_floor and the arguments the table counted give {top}, and the floor is \
                     {}: a kernel_table explains exactly the part of a floor the table raised",
                    floor.unwrap_or(0)
                ),
            );
        }
    }

    /// A floor's `through_memory` (ps4-abi ABI-125): the floor the uses in registers give, and the arguments
    /// only a store passed on by address showed above it, which together reach above the first and
    /// no higher than `own`, the part of the floor the function's own code gave.
    pub(super) fn through_memory(&mut self, at: &str, value: &Value, own: Option<u64>) {
        let Some(t) = self.obj(
            at,
            value,
            &["register_floor", "arguments", "method", "assumes", "task"],
            &[],
        ) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, t, key, Shape::Any);
        }
        self.integer(&join(at, "register_floor"), t.get("register_floor"), 0);
        let from = t["register_floor"].as_u64().unwrap_or(0);
        let mut top = from;
        let base = join(at, "arguments");
        let mut last = None;
        for (i, a) in self
            .array(&base, t.get("arguments"), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(a) = self.obj(&at, a, &["argument", "uses"], &[]) else {
                continue;
            };
            let arg = a["argument"].as_u64();
            if arg.is_none_or(|n| n < from || last.is_some_and(|l| n <= l)) {
                self.fault(
                    &join(&at, "argument"),
                    "bad-value",
                    "an argument at or above register_floor, ascending, each once",
                );
            }
            last = arg.or(last);
            top = top.max(arg.map_or(0, |n| n + 1));
            let ubase = join(&at, "uses");
            for (j, u) in self
                .array(&ubase, a.get("uses"), true)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{ubase}[{j}]");
                let Some(u) = self.obj(
                    &at,
                    u,
                    &["offset", "position", "bits", "store_at", "to"],
                    &[],
                ) else {
                    continue;
                };
                self.integer(&join(&at, "offset"), u.get("offset"), 0);
                if u["position"].as_u64().is_none_or(|p| p > 5) {
                    self.fault(
                        &join(&at, "position"),
                        "bad-value",
                        "an argument position, 0-5",
                    );
                }
                if !matches!(u["bits"].as_u64(), Some(8 | 16 | 32 | 64)) {
                    self.fault(&join(&at, "bits"), "bad-value", "8, 16, 32 or 64");
                }
                self.string_if(&at, u, "store_at", Shape::Any);
                let to = &u["to"];
                let call = to["call"].is_string()
                    && (to["target"].is_null() || to["target"].is_string())
                    && to.as_object().is_some_and(|o| o.len() == 2);
                let syscall = to["syscall"].is_u64()
                    && to["at"].is_string()
                    && to.as_object().is_some_and(|o| o.len() == 2);
                if !(call || syscall) {
                    self.fault(
                        &join(&at, "to"),
                        "bad-type",
                        "{call, target} for a call or {syscall, at} for a syscall",
                    );
                }
            }
        }
        if own.is_some_and(|o| top > o) || top <= from {
            self.fault(
                at,
                "bad-value",
                format!(
                    "register_floor and the arguments seen through memory give {top}, and the \
                     function's own code gave {}: a through_memory explains a part of a floor only \
                     uses through memory raised, above register_floor and within the floor",
                    own.unwrap_or(0)
                ),
            );
        }
    }

    /// A function's `errno_conversion` (ps4-abi ABI-130): four addresses, errno read through __error by its
    /// NID, and never beside the two shapes that already say so.
    pub(super) fn errno_conversion(&mut self, at: &str, value: &Value, func: &Map<String, Value>) {
        let Some(c) = self.obj(
            at,
            value,
            &[
                "errno_function",
                "errno_function_nid",
                "call",
                "read",
                "convert",
                "ret",
                "error",
                "method",
                "assumes",
                "task",
            ],
            &[],
        ) else {
            return;
        };
        for key in ["errno_function", "call", "read", "convert", "ret"] {
            self.string_if(at, c, key, Shape::Address);
        }
        for key in ["error", "method", "assumes", "task"] {
            self.string_if(at, c, key, Shape::Any);
        }
        let errno = atlas_shared::nid(crate::schema::ERRNO_FUNCTION);
        if c["errno_function_nid"].as_str() != Some(errno.as_str()) {
            self.fault(
                &join(at, "errno_function_nid"),
                "not-errno-function",
                format!(
                    "errno must be read through {} (NID {errno})",
                    crate::schema::ERRNO_FUNCTION
                ),
            );
        }
        if func.contains_key("errno_wrapper")
            || func
                .get("forwarder")
                .is_some_and(|f| f["shape"] == "errno-return")
        {
            self.fault(
                at,
                "bad-value",
                "an errno_conversion is recorded only where neither the errno-wrapper template nor \
                 an errno-return forwarder says so already",
            );
        }
    }

    /// A floor's `through_operands` (ps4-abi ABI-130): the floor every other use in a register gives, and the
    /// arguments only a read as an operand showed above it, each with that read, which together reach
    /// above the first and no higher than `register`, the part of the floor uses in registers gave.
    pub(super) fn through_operands(&mut self, at: &str, value: &Value, register: Option<u64>) {
        let Some(t) = self.obj(
            at,
            value,
            &["other_floor", "arguments", "method", "assumes", "task"],
            &[],
        ) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, t, key, Shape::Any);
        }
        self.integer(&join(at, "other_floor"), t.get("other_floor"), 0);
        let from = t["other_floor"].as_u64().unwrap_or(0);
        let mut top = from;
        let base = join(at, "arguments");
        let mut last = None;
        for (i, a) in self
            .array(&base, t.get("arguments"), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(a) = self.obj(&at, a, &["argument", "at", "bits", "copied_at"], &[]) else {
                continue;
            };
            let arg = a["argument"].as_u64();
            if arg.is_none_or(|n| n < from || n > 5 || last.is_some_and(|l| n <= l)) {
                self.fault(
                    &join(&at, "argument"),
                    "bad-value",
                    "an argument position 0-5 at or above other_floor, ascending, each once",
                );
            }
            last = arg.or(last);
            top = top.max(arg.map_or(0, |n| n + 1));
            self.string_if(&at, a, "at", Shape::Address);
            if !matches!(a["bits"].as_u64(), Some(8 | 16 | 32 | 64)) {
                self.fault(&join(&at, "bits"), "bad-value", "8, 16, 32 or 64");
            }
            if !a["copied_at"].is_null() {
                self.string_if(&at, a, "copied_at", Shape::Address);
            }
        }
        if register.is_some_and(|r| top > r) || top <= from {
            self.fault(
                at,
                "bad-value",
                format!(
                    "other_floor and the arguments read as an operand give {top}, and the uses in \
                     registers gave {}: a through_operands explains a part of a floor only reads \
                     as an operand raised, above other_floor and within the floor",
                    register.unwrap_or(0)
                ),
            );
        }
    }

    pub(super) fn each(
        &mut self,
        at: &str,
        value: Option<&Value>,
        check: fn(&mut Self, &str, &str, &Value),
    ) {
        let Some(map) = value.and_then(Value::as_object) else {
            let found = value.map_or("nothing", kind);
            self.fault(at, "bad-type", format!("expected an object, found {found}"));
            return;
        };
        for (key, record) in map {
            check(self, &join(at, key), key, record);
        }
    }
}

impl Checker {
    /// ATL-59.24: each data object the library exports, by its NID: its address, and its size
    /// with how it was measured, or why it is not established.
    fn objects(&mut self, at: &str, value: &Value) {
        let Some(map) = value.as_object() else {
            self.fault(at, "bad-type", "expected an object of NIDs");
            return;
        };
        for (nid, o) in map {
            let here = join(at, nid);
            let Some(o) = self.obj(&here, o, &["address", "not_established"], &["size"]) else {
                continue;
            };
            self.string_if(&here, o, "address", Shape::Address);
            match o.get("size") {
                Some(size) => {
                    let s_at = join(&here, "size");
                    if let Some(s) =
                        self.obj(&s_at, size, &["bytes", "method", "assumes"], &["task"])
                    {
                        self.integer(&join(&s_at, "bytes"), s.get("bytes"), 1);
                        self.string_if(&s_at, s, "method", Shape::Any);
                        self.string_if(&s_at, s, "assumes", Shape::Any);
                    }
                }
                None if o["not_established"].get("size").is_none() => self.fault(
                    &here,
                    "object-size-unaccounted",
                    "an object with no size says in not_established why it has none",
                ),
                None => {}
            }
            self.not_established(&join(&here, "not_established"), &o["not_established"]);
        }
    }
}
