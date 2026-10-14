// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's record: its bounds, callers, classes, constants, verdicts and what was not
//! established.

use super::*;

impl Checker {
    pub(super) fn function(&mut self, at: &str, key: &str, value: &Value) {
        let Some(func) = self.obj(
            at,
            value,
            &[
                "nid",
                "library",
                "address",
                "not_established",
                "assumptions",
            ],
            &[
                "arity",
                "variadic",
                "widths",
                "classes",
                "callers",
                "syscalls",
                "wrapper",
                "returns",
                "return_use",
                "float_arity",
                "caller_classes",
                "stack_arity",
                "errno_wrapper",
                "errno_conversion",
                "forwarder",
                "stub_calls",
                "syscall_stub",
                "sdk_gates",
                "sdk_arms",
                "flows",
                "derived_flows",
                "ioctl_fields",
                "uses",
                "usage",
                "other_images",
                "only_in",
                "call_constants",
                "returned_values",
                "result_compares",
            ],
        ) else {
            return;
        };
        self.string_if(at, func, "nid", Shape::Any);
        if func["nid"].as_str() != Some(key) {
            self.fault(
                &join(at, "nid"),
                "key-mismatch",
                format!(
                    "the record says {} and the map key says {key:?}",
                    func["nid"]
                ),
            );
        }
        self.string_if(at, func, "library", Shape::Any);
        self.string_if(at, func, "address", Shape::Address);
        let caller_ids = self.callers(&join(at, "callers"), func.get("callers"));
        if let Some(u) = func.get("return_use") {
            self.return_use(&join(at, "return_use"), u);
        }
        if let Some(v) = func.get("returned_values") {
            self.returned_values(&join(at, "returned_values"), v);
        }
        if let Some(v) = func.get("result_compares") {
            self.result_compares(&join(at, "result_compares"), v);
        }
        if let Some(u) = func.get("usage") {
            self.usage(&join(at, "usage"), u, caller_ids.as_ref());
        }
        if let Some(k) = func.get("call_constants") {
            self.call_constants(&join(at, "call_constants"), k, caller_ids.as_ref(), true);
        }
        if let Some(arity) = func.get("arity") {
            self.arity(&join(at, "arity"), arity, caller_ids.as_ref());
        } else if func["not_established"].get("arity").is_none() {
            // ⚠ An absence has to be declared. Without this a record with no arity cannot be told
            // from one where a writer forgot the key, and "nothing was established" stops being a
            // result.
            self.fault(
                &join(at, "not_established.arity"),
                "undeclared-silence",
                "this record carries no arity, so not_established must say what was not \
                 established about it: an undeclared absence cannot be told from a key somebody \
                 forgot",
            );
        }
        if let Some(floats) = func.get("float_arity") {
            self.arity(&join(at, "float_arity"), floats, caller_ids.as_ref());
        }
        if let Some(classes) = func.get("caller_classes") {
            self.caller_classes(&join(at, "caller_classes"), classes);
        }
        if let Some(stack) = func.get("stack_arity") {
            self.arity(&join(at, "stack_arity"), stack, caller_ids.as_ref());
        }
        if let Some(w) = func.get("errno_wrapper") {
            self.errno_wrapper(&join(at, "errno_wrapper"), w);
        }
        if let Some(c) = func.get("errno_conversion") {
            self.errno_conversion(&join(at, "errno_conversion"), c, func);
        }
        if let Some(w) = func.get("forwarder") {
            self.forwarder(
                &join(at, "forwarder"),
                w,
                func.contains_key("errno_wrapper"),
            );
        }
        if let Some(stubs) = func.get("stub_calls") {
            self.stub_calls(&join(at, "stub_calls"), stubs);
        }
        if let Some(stub) = func.get("syscall_stub") {
            self.syscall_stub(&join(at, "syscall_stub"), stub);
        }
        let declared_sdk = func
            .get("sdk_gates")
            .and_then(|g| self.sdk_gates(&join(at, "sdk_gates"), g, func["address"].as_str()));
        if let Some(arms) = func.get("sdk_arms") {
            self.sdk_arms(&join(at, "sdk_arms"), arms);
            if !func.contains_key("sdk_gates") {
                self.fault(
                    &join(at, "sdk_arms"),
                    "arms-without-gate",
                    "callers are divided by SDK arm only at a function with sdk_gates",
                );
            }
        }
        if let Some(flows) = func.get("flows") {
            self.flows(&join(at, "flows"), flows);
        }
        if let Some(derived) = func.get("derived_flows") {
            self.derived_flows(&join(at, "derived_flows"), derived);
        }
        if let Some(ioctl) = func.get("ioctl_fields") {
            self.ioctl_fields(&join(at, "ioctl_fields"), ioctl);
        }
        if let Some(uses) = func.get("uses") {
            self.uses(&join(at, "uses"), uses);
        }
        if let Some(variadic) = func.get("variadic") {
            self.variadic(&join(at, "variadic"), variadic);
        }
        self.registers(at, func);
        if func.contains_key("returns") {
            self.returns(&join(at, "returns"), func.get("returns"));
        }
        if let Some(wrapper) = func.get("wrapper") {
            self.wrapper(&join(at, "wrapper"), wrapper, func.contains_key("syscalls"));
        }
        self.not_established(&join(at, "not_established"), &func["not_established"]);
        self.assumptions(&join(at, "assumptions"), func, declared_sdk.as_deref());
    }

    /// The errno-wrapper template (ps4-abi ABI-43, ABI-92): its failure path calls __error.
    pub(super) fn errno_wrapper(&mut self, at: &str, w: &Value) {
        if let Some(w) = self.obj(
            at,
            w,
            &[
                "callee",
                "callee_nid",
                "errno_function",
                "errno_function_nid",
                "error",
                "success",
                "method",
                "assumes",
            ],
            &["task"],
        ) {
            self.string_if(at, w, "callee", Shape::Address);
            self.string_if(at, w, "errno_function", Shape::Address);
            // ps4-abi ABI-92: `0x80020000 | errno` holds only if the failure path calls __error.
            let errno = atlas_shared::nid(crate::schema::ERRNO_FUNCTION);
            if w["errno_function_nid"].as_str() != Some(errno.as_str()) {
                self.fault(
                    &join(at, "errno_function_nid"),
                    "not-errno-function",
                    format!(
                        "the failure path's function must be {} (NID {errno})",
                        crate::schema::ERRNO_FUNCTION
                    ),
                );
            }
            for key in ["error", "success", "method", "assumes"] {
                self.string_if(at, w, key, Shape::Any);
            }
            if !(w["callee_nid"].is_null() || w["callee_nid"].is_string()) {
                self.fault(&join(at, "callee_nid"), "bad-type", "a NID or null");
            }
        }
    }

    /// A forwarder (ps4-abi ABI-71): its shape, and never the errno template too.
    pub(super) fn forwarder(&mut self, at: &str, w: &Value, errno_wrapper: bool) {
        if let Some(w) = self.obj(
            at,
            w,
            &[
                "callee",
                "callee_nid",
                "shape",
                "returns",
                "method",
                "assumes",
            ],
            &["task"],
        ) {
            self.string_if(at, w, "callee", Shape::Address);
            self.string_if(
                at,
                w,
                "shape",
                Shape::OneOf(&["call-ud2", "call-return", "tail-jmp", "errno-return"]),
            );
            for key in ["returns", "method", "assumes"] {
                self.string_if(at, w, key, Shape::Any);
            }
            if !(w["callee_nid"].is_null() || w["callee_nid"].is_string()) {
                self.fault(&join(at, "callee_nid"), "bad-type", "a NID or null");
            }
        }
        if errno_wrapper {
            self.fault(
                at,
                "both-wrapper-and-forwarder",
                "a function is the errno template or a forwarder, never both (ABI-71)",
            );
        }
    }

    /// Where each argument went (ps4-abi ABI-53): each edge's positions, target and address.
    pub(super) fn flows(&mut self, at: &str, flows: &Value) {
        if let Some(f) = self.obj(at, flows, &["edges", "method", "assumes", "task"], &[]) {
            for key in ["method", "assumes", "task"] {
                self.string_if(at, f, key, Shape::Any);
            }
            let base = join(at, "edges");
            for (i, e) in self
                .array(&base, f.get("edges"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{base}[{i}]");
                let Some(e) = self.obj(
                    &at,
                    e,
                    &["position", "to", "callee_position", "at", "moved"],
                    &["nr", "bits", "target", "nid", "nids", "library"],
                ) else {
                    continue;
                };
                self.integer(&join(&at, "position"), e.get("position"), 0);
                self.integer(&join(&at, "callee_position"), e.get("callee_position"), 0);
                self.string_if(
                    &at,
                    e,
                    "to",
                    Shape::OneOf(&["syscall", "import", "internal"]),
                );
                self.string_if(&at, e, "at", Shape::Address);
                self.string_if(&at, e, "target", Shape::Address);
            }
        }
    }

    /// Where each argument went through a computed value (ps4-abi ABI-144).
    pub(super) fn derived_flows(&mut self, at: &str, derived: &Value) {
        if let Some(f) = self.obj(at, derived, &["edges", "method", "assumes", "task"], &[]) {
            for key in ["method", "assumes", "task"] {
                self.string_if(at, f, key, Shape::Any);
            }
            let base = join(at, "edges");
            for (i, e) in self
                .array(&base, f.get("edges"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{base}[{i}]");
                let Some(e) = self.obj(
                    &at,
                    e,
                    &[
                        "position",
                        "to",
                        "callee_position",
                        "at",
                        "args",
                        "via",
                        "more",
                    ],
                    &["nr", "target", "nid", "nids", "library"],
                ) else {
                    continue;
                };
                self.integer(&join(&at, "position"), e.get("position"), 0);
                self.integer(&join(&at, "callee_position"), e.get("callee_position"), 0);
                self.string_if(
                    &at,
                    e,
                    "to",
                    Shape::OneOf(&["syscall", "import", "internal"]),
                );
                self.string_if(&at, e, "at", Shape::Address);
                self.string_if(&at, e, "target", Shape::Address);
                for (k, a) in self
                    .array(&join(&at, "via"), e.get("via"), false)
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    if !a.as_str().is_some_and(|s| s.starts_with("0x")) {
                        self.fault(
                            &format!("{at}.via[{k}]"),
                            "bad-type",
                            "an instruction's address, 0x and hex digits",
                        );
                    }
                }
            }
        }
    }

    /// Where each argument register was used.
    pub(super) fn uses(&mut self, at: &str, uses: &Value) {
        if let Some(u) = self.obj(at, uses, &["sites", "method", "assumes", "task"], &[]) {
            for key in ["method", "assumes", "task"] {
                self.string_if(at, u, key, Shape::Any);
            }
            let base = join(at, "sites");
            for (i, s) in self
                .array(&base, u.get("sites"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{base}[{i}]");
                let Some(s) = self.obj(&at, s, &["register", "position", "at", "how"], &[]) else {
                    continue;
                };
                self.integer(&join(&at, "position"), s.get("position"), 0);
                self.string_if(&at, s, "register", Shape::Any);
                self.string_if(&at, s, "at", Shape::Address);
                self.string_if(
                    &at,
                    s,
                    "how",
                    Shape::OneOf(&[
                        "read through",
                        "written through",
                        "moved to a call",
                        "reached a syscall",
                        "read before written",
                        "read as an operand",
                    ]),
                );
            }
        }
    }

    /// The registers' facts: each argument's width and class, and the syscalls the run issued.
    pub(super) fn registers(&mut self, at: &str, func: &Map<String, Value>) {
        if func.contains_key("widths") {
            let base = join(at, "widths");
            for (i, w) in self
                .array(&base, func.get("widths"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{base}[{i}]");
                if let Some(w) = self.obj(&at, w, &["position", "bits", "method"], &["at", "task"])
                {
                    self.integer(&join(&at, "position"), w.get("position"), 0);
                    self.integer(&join(&at, "bits"), w.get("bits"), 1);
                    self.string_if(&at, w, "method", Shape::Any);
                    self.string_if(&at, w, "at", Shape::Address);
                }
            }
        }
        if func.contains_key("classes") {
            let base = join(at, "classes");
            for (i, cl) in self
                .array(&base, func.get("classes"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{base}[{i}]");
                if let Some(cl) =
                    self.obj(&at, cl, &["position", "class", "method"], &["task", "via"])
                {
                    self.integer(&join(&at, "position"), cl.get("position"), 0);
                    self.string_if(&at, cl, "class", Shape::OneOf(CLASSES));
                    self.string_if(&at, cl, "method", Shape::Any);
                }
            }
        }
        if func.contains_key("syscalls") {
            let base = join(at, "syscalls");
            for (i, sc) in self
                .array(&base, func.get("syscalls"), true)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{base}[{i}]");
                if let Some(sc) =
                    self.obj(&at, sc, &["nr", "at", "kernel_arity", "method"], &["task"])
                {
                    self.integer(&join(&at, "nr"), sc.get("nr"), 0);
                    self.string_if(&at, sc, "at", Shape::Address);
                    if !sc["kernel_arity"].is_null() {
                        self.integer(&join(&at, "kernel_arity"), sc.get("kernel_arity"), 0);
                    }
                    self.string_if(&at, sc, "method", Shape::Any);
                }
            }
        }
    }

    /// What the run assumed (ps4-abi ABI-112): a gated function's own run planted its declared arm's value.
    pub(super) fn assumptions(
        &mut self,
        at: &str,
        func: &Map<String, Value>,
        declared_sdk: Option<&str>,
    ) {
        if let Some(a) = self.obj(
            at,
            &func["assumptions"],
            &["import_call_returns", "ceiling_from_first_call"],
            &["compiled_sdk_version"],
        ) {
            self.string_if(at, a, "import_call_returns", Shape::OneOf(IMPORT_RETURNS));
            // ps4-abi ABI-112: a gated function's own run planted its declared arm's value, and only a
            // gated function's run plants one.
            self.string_if(at, a, "compiled_sdk_version", Shape::Sdk);
            let planted = a.get("compiled_sdk_version").and_then(Value::as_str);
            if func.contains_key("sdk_gates") && planted != declared_sdk {
                self.fault(
                    &join(at, "compiled_sdk_version"),
                    "sdk-not-declared-arm",
                    format!(
                        "a gated function's own run plants its declared arm's value, {}",
                        declared_sdk.unwrap_or("which sdk_gates does not give")
                    ),
                );
            }
            if !func.contains_key("sdk_gates") && planted.is_some() {
                self.fault(
                    &join(at, "compiled_sdk_version"),
                    "sdk-without-gate",
                    "only a function with sdk_gates is run with an SDK value planted",
                );
            }
            let first = &a["ceiling_from_first_call"];
            if !(first.is_null() || first.is_boolean()) {
                self.fault(
                    &join(at, "ceiling_from_first_call"),
                    "bad-value",
                    format!("expected true, false or null, found {first}"),
                );
            }
        }
    }

    /// ⚠ The rule this whole schema exists for. A floor and a ceiling rest on different
    /// assumptions and can disagree, so `arity` is an object holding one or both of them, each with
    /// its own source, method and assumption. A bare number, or an object with a `value` of its
    /// own, is a collapse.
    pub(super) fn arity(&mut self, at: &str, arity: &Value, caller_ids: Option<&BTreeSet<String>>) {
        let Some(map) = arity.as_object() else {
            self.fault(
                at,
                "arity-collapsed",
                format!(
                    "arity is an object with `floor` and/or `ceiling`, never {}: a floor and a \
                     ceiling rest on different assumptions and must not be collapsed into one \
                     number",
                    kind(arity)
                ),
            );
            return;
        };
        let extra: Vec<&str> = map
            .keys()
            .map(String::as_str)
            .filter(|k| !matches!(*k, "floor" | "ceiling"))
            .collect();
        if !extra.is_empty() {
            self.fault(
                at,
                "arity-collapsed",
                format!(
                    "arity may hold only `floor` and `ceiling`, not {}: a number that is neither a \
                     floor nor a ceiling is a collapse of the two",
                    extra.join(", ")
                ),
            );
        }
        if !map.contains_key("floor") && !map.contains_key("ceiling") {
            self.fault(
                at,
                "arity-collapsed",
                "arity holds neither a floor nor a ceiling; if nothing was measured, say so in \
                 not_established.arity and omit arity",
            );
        }
        if let Some(floor) = map.get("floor") {
            let at = join(at, "floor");
            if let Some(floor) = self.obj(
                &at,
                floor,
                &["value", "source", "assumes", "method"],
                &[
                    "task",
                    "planted",
                    "ordinary_run",
                    "via",
                    "kernel_table",
                    "through_memory",
                    "through_operands",
                    "answered_calls",
                ],
            ) {
                self.integer(&join(&at, "value"), floor.get("value"), 0);
                if let Some(calls) = floor.get("answered_calls") {
                    self.answered_calls(&join(&at, "answered_calls"), calls, floor.get("planted"));
                }
                if let Some(t) = floor.get("kernel_table") {
                    let value = floor.get("value").and_then(Value::as_u64);
                    self.kernel_table(&join(&at, "kernel_table"), t, value);
                }
                if let Some(t) = floor.get("through_memory") {
                    // What the function's own code gave: the floor, or the part of it below what
                    // FreeBSD's table raised.
                    let own = match floor.get("kernel_table") {
                        Some(k) => k["own_floor"].as_u64(),
                        None => floor.get("value").and_then(Value::as_u64),
                    };
                    self.through_memory(&join(&at, "through_memory"), t, own);
                }
                if let Some(t) = floor.get("through_operands") {
                    // What the uses in registers gave: below any use through memory, and within
                    // what the function's own code gave.
                    let register = match (floor.get("through_memory"), floor.get("kernel_table")) {
                        (Some(m), _) => m["register_floor"].as_u64(),
                        (None, Some(k)) => k["own_floor"].as_u64(),
                        (None, None) => floor.get("value").and_then(Value::as_u64),
                    };
                    self.through_operands(&join(&at, "through_operands"), t, register);
                }
                for key in ["source", "assumes", "method"] {
                    self.string_if(&at, floor, key, Shape::Any);
                }
                // ps4-abi ABI-30: a floor another path established names what that run planted, and it has
                // to exceed what the ordinary run established, or there was no reason to record it.
                if let Some(p) = floor.get("planted") {
                    if p.as_str().is_none_or(|s| s.trim().is_empty()) {
                        self.fault(
                            &join(&at, "planted"),
                            "bad-value",
                            "planted names the values the run that established the floor put in",
                        );
                    }
                    if let (Some(v), Some(o)) = (
                        floor.get("value").and_then(Value::as_u64),
                        floor.get("ordinary_run").and_then(Value::as_u64),
                    ) {
                        if v <= o {
                            self.fault(
                                &join(&at, "ordinary_run"),
                                "bad-value",
                                "a floor from another path must exceed the ordinary run's",
                            );
                        }
                    }
                } else if floor.contains_key("ordinary_run") {
                    self.fault(
                        &join(&at, "ordinary_run"),
                        "bad-value",
                        "ordinary_run belongs only to a floor another path established",
                    );
                }
            }
        }
        if let Some(ceiling) = map.get("ceiling") {
            let at = join(at, "ceiling");
            if let Some(ceiling) = self.obj(
                &at,
                ceiling,
                &["value", "callers", "source", "assumes", "method"],
                &["task", "via"],
            ) {
                self.integer(&join(&at, "value"), ceiling.get("value"), 0);
                for key in ["source", "assumes", "method"] {
                    self.string_if(&at, ceiling, key, Shape::Any);
                }
                let base = join(&at, "callers");
                for (i, id) in self
                    .array(&base, ceiling.get("callers"), !ceiling.contains_key("via"))
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let at = format!("{base}[{i}]");
                    self.string(&at, id, Shape::Any);
                    // A ceiling taken from a wrapper's callee names that function's callers (ps4-abi ABI-43).
                    let own = !ceiling.contains_key("via");
                    if let (Some(id), Some(known), true) = (id.as_str(), caller_ids, own) {
                        if !known.contains(id) {
                            self.fault(
                                &at,
                                "unknown-caller-id",
                                format!(
                                    "{id:?} is in no entry of this function's callers[], so a \
                                     reader cannot see which call site the ceiling rests on"
                                ),
                            );
                        }
                    }
                }
            }
        }
        // A floor above the ceiling is a contradiction inside one record: either the callee used
        // an argument no caller passed, or a caller's register was taken for unset (ps4-abi ABI-97).
        let value = |bound: &str| map.get(bound).and_then(|b| b["value"].as_u64());
        let answered = map
            .get("floor")
            .is_some_and(|f| f.get("answered_calls").is_some());
        if let (Some(floor), Some(ceiling)) = (value("floor"), value("ceiling")) {
            if floor > ceiling && answered {
                // ps4-abi ABI-144: its own code, since what is suspect is the answered run's assumption.
                self.fault(
                    at,
                    "answered-floor-above-ceiling",
                    format!(
                        "the floor is {floor}, from a run that answered calls instead of running \
                         them (floor.answered_calls), and the callers bound the arity at \
                         {ceiling}: either an answered callee does not return 0 as the run \
                         assumed, or a caller's register was taken for unset. Neither is used"
                    ),
                );
            } else if floor > ceiling {
                self.fault(
                    at,
                    "floor-above-ceiling",
                    format!(
                        "the floor is {floor} and the ceiling {ceiling}: one of the two measurements \
                         is wrong, and a record holding both claims nothing"
                    ),
                );
            }
        }
    }

    /// A floor's `answered_calls` (ps4-abi ABI-144): each call its run answered instead of running, as a
    /// call-site and a callee address, each named in `planted` as the ingest writes it.
    pub(super) fn answered_calls(&mut self, at: &str, value: &Value, planted: Option<&Value>) {
        let planted = planted.and_then(Value::as_str);
        if planted.is_none() {
            self.fault(
                at,
                "bad-value",
                "answered_calls belongs only to a floor another path established, with `planted`",
            );
        }
        let calls = value.as_array().cloned().unwrap_or_default();
        if calls.is_empty() {
            self.fault(
                at,
                "bad-value",
                "answered_calls is a list of at least one call",
            );
        }
        for (i, c) in calls.iter().enumerate() {
            let at = format!("{at}[{i}]");
            let Some(c) = self.obj(&at, c, &["at", "target"], &[]) else {
                continue;
            };
            let hex = |k: &str| {
                c.get(k).and_then(Value::as_str).filter(|s| {
                    s.strip_prefix("0x")
                        .is_some_and(|h| u64::from_str_radix(h, 16).is_ok())
                })
            };
            let (Some(call), Some(target)) = (hex("at"), hex("target")) else {
                self.fault(
                    &at,
                    "bad-type",
                    "at and target are hexadecimal addresses, 0x...",
                );
                continue;
            };
            let named = format!("the call at {call} to {target} answered");
            if planted.is_some_and(|p| !p.contains(&named)) {
                self.fault(
                    &at,
                    "bad-value",
                    format!("planted does not name {named:?}, which the floor's run answered"),
                );
            }
        }
    }

    /// What callers passed per position (ps4-abi ABI-41): its own list, never merged into `classes`.
    pub(super) fn caller_classes(&mut self, at: &str, value: &Value) {
        for (i, c) in self
            .array(at, Some(value), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{at}[{i}]");
            if let Some(c) = self.obj(
                &at,
                c,
                &["position", "class", "sites", "source", "method", "assumes"],
                &["task", "callee_class"],
            ) {
                self.integer(&join(&at, "position"), c.get("position"), 0);
                self.integer(&join(&at, "sites"), c.get("sites"), 1);
                self.string_if(&at, c, "class", Shape::OneOf(&["pointer", "int"]));
                // ps4-abi ABI-100: present only where a use in the callee showed the other class.
                if c.contains_key("callee_class") {
                    self.string_if(&at, c, "callee_class", Shape::OneOf(&["pointer", "int"]));
                    if c.get("callee_class") == c.get("class") {
                        self.fault(
                            &join(&at, "callee_class"),
                            "bad-value",
                            "callee_class is recorded only where it differs from class",
                        );
                    }
                }
                for key in ["source", "method", "assumes"] {
                    self.string_if(&at, c, key, Shape::Any);
                }
            }
        }
    }

    /// The ids of every well-formed caller, or `None` when there is no `callers[]` to look in.
    /// The constants call sites passed per argument (ps4-abi ABI-160): positions and values each in
    /// ascending order and distinct, every value with a site, a 32-bit load's value within 32 bits,
    /// and a site of the caller corpus one of callers[]. `internal_allowed` is false in a corpus
    /// file, which holds only its callers' facts.
    pub(super) fn call_constants(
        &mut self,
        at: &str,
        value: &Value,
        caller_ids: Option<&BTreeSet<String>>,
        internal_allowed: bool,
    ) {
        let Some(k) = self.obj(at, value, &["arguments", "method", "assumes", "task"], &[]) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, k, key, Shape::Any);
        }
        let base = join(at, "arguments");
        let mut last_position = None;
        for (i, a) in self
            .array(&base, k.get("arguments"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(a) = self.obj(&at, a, &["position", "values"], &[]) else {
                continue;
            };
            let position = a["position"].as_u64();
            if position.is_none_or(|p| p >= 6) {
                self.fault(
                    &join(&at, "position"),
                    "bad-value",
                    "an integer argument register's position, 0 to 5",
                );
            }
            if position.is_some() && position <= last_position {
                self.fault(
                    &join(&at, "position"),
                    "not-ascending",
                    "each position once, in ascending order",
                );
            }
            last_position = position.or(last_position);
            let vbase = join(&at, "values");
            let mut last_value = None;
            for (j, v) in self
                .array(&vbase, a.get("values"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{vbase}[{j}]");
                let Some(v) = self.obj(&at, v, &["value", "sites"], &[]) else {
                    continue;
                };
                self.string_if(&at, v, "value", Shape::Address);
                let number = v["value"]
                    .as_str()
                    .and_then(|s| u64::from_str_radix(s.strip_prefix("0x")?, 16).ok());
                if number.is_some() && number <= last_value {
                    self.fault(
                        &join(&at, "value"),
                        "not-ascending",
                        "each value once, in ascending order",
                    );
                }
                last_value = number.or(last_value);
                let sbase = join(&at, "sites");
                let sites = self.array(&sbase, v.get("sites"), false);
                if sites.is_some_and(|l| l.is_empty()) {
                    self.fault(
                        &sbase,
                        "no-site",
                        "a value is recorded only with the site that passed it",
                    );
                }
                for (n, site) in sites.into_iter().flatten().enumerate() {
                    let at = format!("{sbase}[{n}]");
                    let Some(site) = self.obj(
                        &at,
                        site,
                        &["id", "image_sha256", "internal", "bits", "load"],
                        &[],
                    ) else {
                        continue;
                    };
                    self.string_if(&at, site, "image_sha256", Shape::Hex64);
                    self.string_if(&at, site, "load", Shape::Address);
                    let bits = site["bits"].as_u64();
                    if !matches!(bits, Some(32 | 64)) {
                        self.fault(
                            &join(&at, "bits"),
                            "bad-value",
                            "32 or 64: a narrower load is no constant",
                        );
                    }
                    if bits == Some(32) && number.is_some_and(|n| n > u64::from(u32::MAX)) {
                        self.fault(
                            &join(&at, "bits"),
                            "wider-than-load",
                            "a 32-bit load zero-extends, so its value fits in 32 bits",
                        );
                    }
                    let id = site["id"].as_str().unwrap_or("");
                    match site["internal"].as_bool() {
                        Some(true) if !internal_allowed => self.fault(
                            &join(&at, "internal"),
                            "internal-in-corpus",
                            "a corpus file holds only what its callers show",
                        ),
                        Some(false)
                            if caller_ids.is_some_and(|ids| !ids.contains(id))
                                || caller_ids.is_none() =>
                        {
                            self.fault(
                                &join(&at, "id"),
                                "unknown-caller",
                                format!("{id:?} is none of this function's callers[]"),
                            )
                        }
                        None => self.fault(&join(&at, "internal"), "bad-type", "a boolean"),
                        _ => {}
                    }
                }
            }
        }
    }

    pub(super) fn callers(
        &mut self,
        at: &str,
        callers: Option<&Value>,
    ) -> Option<BTreeSet<String>> {
        let callers = self.array(at, Some(callers?), false)?;
        let mut ids = BTreeSet::new();
        for (i, caller) in callers.iter().enumerate() {
            let at = format!("{at}[{i}]");
            let Some(caller) = self.obj(
                &at,
                caller,
                // ps4-abi ABI-96: the image, the function and the address are the id's parts, not keys.
                &["id", "image_sha256", "first_call"],
                &[
                    "sound_ceiling",
                    "float_sound_ceiling",
                    "if_nothing_forwarded",
                    "modes_agree",
                    "accepted",
                    "arg_writers",
                    "result_use",
                    "result_compared",
                    "arg_address",
                    "arg_zero",
                    "stack_written",
                    "planted",
                    "before",
                    "after",
                    // ps4-abi decision-29 §5: the caller image's own SDK; absent means not recorded.
                    "sdk",
                ],
            ) else {
                continue;
            };
            // ps4-abi ABI-121: the caller image's SDK from its process param, or "unknown" without one.
            if let Some(sdk) = caller.get("sdk") {
                if !sdk.as_str().is_some_and(|s| s == "unknown" || is_sdk(s)) {
                    self.fault(
                        &join(&at, "sdk"),
                        "bad-format",
                        "a raw SDK value 0x<eight lowercase hex digits>, or \"unknown\"",
                    );
                }
            }
            // ps4-abi ABI-54: the imports the run called around the site, by NID, within the window.
            for key in ["before", "after"] {
                let Some(side) = caller.get(key).filter(|v| !v.is_null()) else {
                    continue;
                };
                let fine = side.as_array().is_some_and(|l| {
                    l.len() <= crate::schema::USAGE_WINDOW
                        && l.iter().all(|n| n.as_str().is_some_and(|s| !s.is_empty()))
                });
                if !fine {
                    self.fault(
                        &join(&at, key),
                        "bad-value",
                        format!(
                            "a list of at most {} NIDs, or null",
                            crate::schema::USAGE_WINDOW
                        ),
                    );
                }
            }
            for key in [
                "sound_ceiling",
                "float_sound_ceiling",
                "stack_written",
                "if_nothing_forwarded",
            ] {
                if caller.get(key).is_some_and(|v| !v.is_null()) {
                    self.integer(&join(&at, key), caller.get(key), 0);
                }
            }
            if caller
                .get("planted")
                .is_some_and(|v| !(v.is_null() || v.as_str().is_some_and(|s| !s.is_empty())))
            {
                self.fault(
                    &join(&at, "planted"),
                    "bad-type",
                    "planted names what the run that reached the site planted, or is null",
                );
            }
            for key in ["modes_agree", "accepted"] {
                if caller
                    .get(key)
                    .is_some_and(|v| !(v.is_null() || v.is_boolean()))
                {
                    self.fault(&join(&at, key), "bad-type", "expected a boolean or null");
                }
            }
            for key in ["id", "image", "function"] {
                self.string_if(&at, caller, key, Shape::Any);
            }
            if let Some(w) = caller.get("arg_writers").filter(|v| !v.is_null()) {
                self.arg_writers(&join(&at, "arg_writers"), w);
            }
            if let Some(r) = caller.get("result_compared").filter(|v| !v.is_null()) {
                self.result_compared(&join(&at, "result_compared"), r);
            }
            if let Some(r) = caller.get("result_use").filter(|v| !v.is_null()) {
                let known = matches!(
                    r["by"].as_str(),
                    Some("read" | "overwritten" | "returned" | "call_before")
                );
                if !known {
                    self.fault(
                        &join(&at, "result_use"),
                        "bad-value",
                        "a first use is a read, an overwrite, a return or another call",
                    );
                }
            }
            self.string_if(&at, caller, "image_sha256", Shape::Hex64);
            let first = &caller["first_call"];
            if !first.is_boolean() {
                self.fault(
                    &join(&at, "first_call"),
                    "bad-type",
                    format!("expected a boolean, found {}", kind(first)),
                );
            }
            if let Some(id) = caller["id"].as_str() {
                if !is_site_id(id) {
                    self.fault(
                        &join(&at, "id"),
                        "bad-value",
                        format!("{id:?} is not <image>:fn_<hex>:0x<hex>, the image, the function and the call"),
                    );
                }
                ids.insert(id.to_string());
            }
        }
        Some(ids)
    }

    /// The thin-wrapper verdict (ps4-abi ABI-5). ⚠ Its three conditions are each recorded, and the verdict
    /// must agree with them: true only with all three holding and nothing failing, false only with
    /// a stated reason. A verdict that contradicts its own conditions is a guess wearing a method.
    pub(super) fn wrapper(&mut self, at: &str, value: &Value, has_syscalls: bool) {
        let Some(w) = self.obj(
            at,
            value,
            &[
                "value",
                "syscall",
                "one_syscall",
                "passthrough",
                "floor_equals_arity",
                "failing",
                "assumes",
                "method",
            ],
            &["task"],
        ) else {
            return;
        };
        if !has_syscalls {
            self.fault(
                at,
                "wrapper-without-syscalls",
                "a thin-wrapper verdict rests on the syscalls a run reached, and this record lists none",
            );
        }
        let conditions = ["one_syscall", "passthrough", "floor_equals_arity"];
        for key in conditions.iter().chain(&["value"]) {
            if !w[*key].is_boolean() {
                self.fault(&join(at, key), "bad-type", "expected a boolean");
            }
        }
        if !w["syscall"].is_null() {
            self.integer(&join(at, "syscall"), w.get("syscall"), 0);
        }
        let failing = self.array(&join(at, "failing"), w.get("failing"), false);
        if let Some(failing) = failing {
            for (i, f) in failing.iter().enumerate() {
                self.string(&format!("{}[{i}]", join(at, "failing")), f, Shape::Any);
            }
        }
        let all_hold = conditions.iter().all(|k| w[*k] == true);
        let nothing_failing = failing.is_some_and(Vec::is_empty);
        let consistent = match w["value"].as_bool() {
            Some(true) => all_hold && nothing_failing && !w["syscall"].is_null(),
            Some(false) => !nothing_failing && !all_hold,
            None => true,
        };
        if !consistent {
            self.fault(
                &join(at, "value"),
                "wrapper-verdict-contradicts-its-conditions",
                "a thin-wrapper verdict is true only when every condition holds, nothing is \
                 failing and a syscall is named, and false only with a failing condition stated",
            );
        }
        self.string_if(at, w, "assumes", Shape::Any);
        self.string_if(at, w, "method", Shape::Any);
    }

    pub(super) fn variadic(&mut self, at: &str, value: &Value) {
        let Some(v) = self.obj(at, value, &["value", "method"], &["task"]) else {
            return;
        };
        let verdict = &v["value"];
        if !(verdict.is_boolean() || verdict.as_str() == Some("unknown")) {
            self.fault(
                &join(at, "value"),
                "bad-value",
                format!("expected true, false or \"unknown\", found {verdict}"),
            );
        }
        self.string_if(at, v, "method", Shape::Any);
    }

    /// Required and required to be non-empty: this is where a run says what it did not see, and an
    /// empty one lets a reader mistake silence for absence.
    pub(super) fn not_established(&mut self, at: &str, value: &Value) {
        let Some(map) = value.as_object() else {
            self.fault(
                at,
                "bad-type",
                format!("expected an object, found {}", kind(value)),
            );
            return;
        };
        if map.is_empty() {
            self.fault(
                at,
                "empty-not-established",
                "not_established may not be empty: what a run did not see is the field that keeps \
                 a reader from mistaking silence for absence",
            );
        }
        for (key, value) in map {
            let at = join(at, key);
            match value {
                Value::String(_) => self.string(&at, value, Shape::Any),
                Value::Array(items) => {
                    for (i, item) in items.iter().enumerate() {
                        self.string(&format!("{at}[{i}]"), item, Shape::Any);
                    }
                }
                other => self.fault(
                    &at,
                    "bad-type",
                    format!(
                        "expected a string or an array of strings, found {}",
                        kind(other)
                    ),
                ),
            }
        }
    }
}
