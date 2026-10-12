// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The SDK gates and arms a function's run branches on (ps4-abi ABI-112, ABI-121), its stub calls
//! (ps4-abi ABI-85) and the syscall a PS5 stub makes (ATL-68).

use super::*;

impl Checker {
    /// `stub_calls` (ps4-abi ABI-85, decision-27): read from the instruction stream, so it carries its own
    /// method and never shares the run's `syscalls`. A record with no call is not written.
    pub(super) fn stub_calls(&mut self, at: &str, value: &Value) {
        let Some(s) = self.obj(at, value, &["calls", "method", "assumes", "task"], &[]) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, s, key, Shape::Any);
        }
        let base = join(at, "calls");
        let calls = self.array(&base, s.get("calls"), true);
        for (i, c) in calls.into_iter().flatten().enumerate() {
            let at = format!("{base}[{i}]");
            let Some(c) = self.obj(&at, c, &["at", "stub", "stub_nid", "nr", "unchanged"], &[])
            else {
                continue;
            };
            self.string_if(&at, c, "at", Shape::Address);
            self.string_if(&at, c, "stub", Shape::Address);
            self.integer(&join(&at, "nr"), c.get("nr"), 0);
            if !(c["stub_nid"].is_null() || c["stub_nid"].is_string()) {
                self.fault(&join(&at, "stub_nid"), "bad-type", "a NID or null");
            }
            let regs = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
            let order: Option<Vec<usize>> = c["unchanged"].as_array().and_then(|l| {
                l.iter()
                    .map(|r| r.as_str().and_then(|r| regs.iter().position(|x| *x == r)))
                    .collect()
            });
            if !order.is_some_and(|o| o.windows(2).all(|w| w[0] < w[1])) {
                self.fault(
                    &join(&at, "unchanged"),
                    "bad-registers",
                    "argument registers of rdi, rsi, rdx, rcx, r8, r9, each once and in that order",
                );
            }
        }
    }

    /// `sdk_gates` (ps4-abi ABI-112, decision-29 §5): the gates read from the instruction stream, and the
    /// facts of each arm apart. Returns the declared arm's planted value when the record is whole.
    /// `address` is the record's own: a gate reached `own` lies in it, and no other.
    pub(super) fn sdk_gates(
        &mut self,
        at: &str,
        value: &Value,
        address: Option<&str>,
    ) -> Option<String> {
        let g = self.obj(
            at,
            value,
            &[
                "gates",
                "arms",
                "differs",
                "declared",
                "method",
                "arms_method",
                "assumes",
                "task",
            ],
            &[],
        )?;
        for key in ["method", "arms_method", "assumes", "task"] {
            self.string_if(at, g, key, Shape::Any);
        }
        let thresholds = self.sdk_gate_list(&join(at, "gates"), g.get("gates"), address);
        // The arms tile the raw values, cut at exactly the gates' thresholds, lowest first.
        let base = join(at, "arms");
        let arms = self.array(&base, g.get("arms"), true)?;
        let mut bounds = Vec::new();
        for (i, arm) in arms.iter().enumerate() {
            let at = format!("{base}[{i}]");
            let arm = self.obj(
                &at,
                arm,
                &["sdk", "planted", "floor", "syscalls", "stub_calls", "end"],
                &["floor_through_memory"],
            )?;
            if let Some(l) = arm.get("floor_through_memory") {
                let n: Vec<u64> = l
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .collect();
                let ok = l
                    .as_array()
                    .is_some_and(|l| !l.is_empty() && l.len() == n.len())
                    && n.windows(2).all(|w| w[0] < w[1])
                    && arm["floor"]
                        .as_u64()
                        .is_some_and(|f| n.last().is_some_and(|&a| a < f));
                if !ok {
                    self.fault(
                        &join(&at, "floor_through_memory"),
                        "bad-value",
                        "the arguments only a use through memory showed, ascending, the highest \
                         one below the arm's floor",
                    );
                }
            }
            let key = self.sdk_interval(&join(&at, "sdk"), &arm["sdk"])?;
            self.string_if(&at, arm, "planted", Shape::Sdk);
            self.string_if(&at, arm, "end", Shape::Any);
            if !(arm["floor"].is_null() || arm["floor"].is_u64()) {
                self.fault(&join(&at, "floor"), "bad-type", "an integer or null");
            }
            for list in ["syscalls", "stub_calls"] {
                let ok = arm[list].as_array().is_some_and(|l| {
                    let n: Vec<u64> = l.iter().filter_map(Value::as_u64).collect();
                    n.len() == l.len() && n.windows(2).all(|w| w[0] < w[1])
                });
                if !ok {
                    self.fault(
                        &join(&at, list),
                        "bad-type",
                        "an array of syscall numbers, ascending, each once",
                    );
                }
            }
            let p = arm["planted"].as_str().and_then(sdk_value);
            let inside =
                p.is_some_and(|p| key.0.is_none_or(|f| p >= f) && key.1.is_none_or(|b| p < b));
            if !inside {
                self.fault(
                    &join(&at, "planted"),
                    "planted-outside-arm",
                    "the value planted for an arm lies in its interval",
                );
            }
            bounds.push(key);
        }
        let cuts: Vec<u32> = thresholds.iter().copied().collect();
        let tiles = bounds.first().is_some_and(|b| b.0.is_none())
            && bounds.last().is_some_and(|b| b.1.is_none())
            && bounds
                .windows(2)
                .all(|w| w[0].1.is_some() && w[0].1 == w[1].0)
            && bounds.iter().filter_map(|b| b.1).collect::<Vec<_>>() == cuts;
        if !tiles {
            self.fault(
                &base,
                "arms-do-not-tile",
                "the arms are the half-open intervals the gates' thresholds cut, lowest first, \
                 the first open below and the last open above",
            );
        }
        // A fact that differs between arms is named, never hidden (ps4-abi ABI-112).
        // Where two arms both measured it (crate::conventions::measured_differ). An arm that does
        // not read as the model has a fault above already, and the arms are not compared.
        let typed: Vec<crate::measured::Arm> =
            arms.iter().filter_map(crate::measured::read).collect();
        let differs = crate::schema::arms_differ(&typed, crate::schema::ARM_FACTS);
        let said: Option<Vec<&str>> = g["differs"]
            .as_array()
            .map(|l| l.iter().filter_map(Value::as_str).collect());
        if typed.len() == arms.len() && said.as_deref() != Some(differs.as_slice()) {
            self.fault(
                &join(at, "differs"),
                "differs-mismatch",
                format!("the arms differ in {differs:?}, in that order"),
            );
        }
        let declared = self.sdk_interval(&join(at, "declared"), &g["declared"]);
        if declared.is_none() || declared != bounds.last().copied() {
            self.fault(
                &join(at, "declared"),
                "declared-not-newest",
                "the declared arm is the newest, the one open above (decision-29 §3)",
            );
        }
        arms.last()
            .and_then(|a| a["planted"].as_str())
            .map(str::to_string)
    }

    /// `sdk_gates.gates`, each gate's threshold the cut its constant and branch make. Returns the
    /// thresholds.
    pub(super) fn sdk_gate_list(
        &mut self,
        base: &str,
        value: Option<&Value>,
        address: Option<&str>,
    ) -> BTreeSet<u32> {
        let mut thresholds = BTreeSet::new();
        for (i, gate) in self
            .array(base, value, true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(gate) = self.obj(
                &at,
                gate,
                &[
                    "in",
                    "call",
                    "callee",
                    "callee_nid",
                    "at",
                    "branch",
                    "condition",
                    "constant",
                    "threshold",
                    "substituted",
                ],
                &["reached"],
            ) else {
                continue;
            };
            for key in ["in", "call", "callee", "at", "branch"] {
                self.string_if(&at, gate, key, Shape::Address);
            }
            self.string_if(&at, gate, "callee_nid", Shape::Any);
            self.string_if(
                &at,
                gate,
                "condition",
                Shape::OneOf(&["jb", "jae", "ja", "jbe"]),
            );
            self.string_if(&at, gate, "constant", Shape::Sdk);
            self.string_if(&at, gate, "threshold", Shape::Sdk);
            let raw = |k: &str| gate[k].as_str().and_then(sdk_value);
            if let (Some(c), Some(t), Some(cond)) = (
                raw("constant"),
                raw("threshold"),
                gate["condition"].as_str(),
            ) {
                let want = match cond {
                    "ja" | "jbe" => c.checked_add(1),
                    _ => Some(c),
                };
                if want != Some(t) || t == 0 {
                    self.fault(
                        &join(&at, "threshold"),
                        "bad-threshold",
                        format!("{cond} against {c:#010x} cuts at {want:x?}, not {t:#010x}"),
                    );
                }
                thresholds.insert(t);
            }
            if let Some(r) = gate.get("reached") {
                let own = address.is_some() && gate["in"].as_str() == address;
                self.sdk_reached(&join(&at, "reached"), r, own);
            }
            let sub = join(&at, "substituted");
            for (k, s) in self
                .array(&sub, gate.get("substituted"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let at = format!("{sub}[{k}]");
                if let Some(s) = self.obj(&at, s, &["at", "value"], &[]) {
                    self.string_if(&at, s, "at", Shape::Address);
                    self.string_if(&at, s, "value", Shape::Sdk);
                }
            }
        }
        thresholds
    }

    /// A gate's `reached` (ATL-60.1): how the record's run went into the function that holds it.
    /// `own` is the record's own function, at depth 0 and from no instruction; `call` is at least
    /// one call deep; a `tail_jump` adds no call. `own` says the gate lies in the record's
    /// function, and every other way says it does not.
    fn sdk_reached(&mut self, at: &str, value: &Value, in_own: bool) {
        let Some(r) = self.obj(at, value, &["how", "depth", "from"], &[]) else {
            return;
        };
        self.string_if(at, r, "how", Shape::OneOf(&["own", "call", "tail_jump"]));
        self.integer(&join(at, "depth"), r.get("depth"), 0);
        if !r["from"].is_null() {
            self.string_if(at, r, "from", Shape::Address);
        }
        let (how, depth) = (r["how"].as_str(), r["depth"].as_u64());
        let ok = match how {
            Some("own") => in_own && depth == Some(0) && r["from"].is_null(),
            Some("call") => !in_own && depth.is_some_and(|d| d >= 1) && r["from"].is_string(),
            Some("tail_jump") => !in_own && depth.is_some() && r["from"].is_string(),
            _ => true,
        };
        if !ok {
            self.fault(
                at,
                "bad-reached",
                "own: the record's function, depth 0, from null; call: another function, depth 1 \
                 or more, from the call; tail_jump: another function, from the jump",
            );
        }
    }

    /// `sdk_arms` (ps4-abi ABI-121): a gated function's call sites of the arms below the declared one, each
    /// arm with its own ceiling, and the sites that count toward no arm.
    pub(super) fn sdk_arms(&mut self, at: &str, value: &Value) {
        let Some(s) = self.obj(
            at,
            value,
            &["arms", "no_arm", "method", "assumes", "task"],
            &[],
        ) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, s, key, Shape::Any);
        }
        let ids = |v: &Value| {
            v.as_array()
                .is_some_and(|l| l.iter().all(|i| i.as_str().is_some_and(|s| !s.is_empty())))
        };
        if !ids(&s["no_arm"]) {
            self.fault(&join(at, "no_arm"), "bad-type", "a list of call-site ids");
        }
        let base = join(at, "arms");
        for (i, arm) in self
            .array(&base, s.get("arms"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let at = format!("{base}[{i}]");
            let Some(arm) = self.obj(
                &at,
                arm,
                &["sdk", "callers", "ceiling", "not_established"],
                &[],
            ) else {
                continue;
            };
            let interval = self.sdk_interval(&join(&at, "sdk"), &arm["sdk"]);
            if interval.is_some_and(|(_, below)| below.is_none()) {
                self.fault(
                    &join(&at, "sdk"),
                    "declared-arm-in-sdk-arms",
                    "the declared arm's sites are the record's own callers, not an sdk_arms entry",
                );
            }
            if !ids(&arm["callers"]) {
                self.fault(&join(&at, "callers"), "bad-type", "a list of call-site ids");
            }
            match (&arm["ceiling"], &arm["not_established"]) {
                (Value::Null, Value::String(_)) => {}
                (Value::Object(c), Value::Null) if c.get("value").is_some_and(Value::is_u64) => {}
                _ => self.fault(
                    &at,
                    "bad-arm-ceiling",
                    "an arm has a ceiling {value, …} or says in not_established why not, never both",
                ),
            }
        }
    }

    /// `{from, below}`, each a raw SDK value or null, `from` below `below` (ps4-abi decision-29 §5).
    pub(super) fn sdk_interval(
        &mut self,
        at: &str,
        value: &Value,
    ) -> Option<(Option<u32>, Option<u32>)> {
        let m = self.obj(at, value, &["from", "below"], &[])?;
        let mut bounds = [None, None];
        for (slot, key) in bounds.iter_mut().zip(["from", "below"]) {
            match &m[key] {
                Value::Null => {}
                Value::String(s) if sdk_value(s).is_some() => *slot = sdk_value(s),
                _ => {
                    self.fault(
                        &join(at, key),
                        "bad-format",
                        "a raw SDK value 0x<eight lowercase hex digits>, or null for an open end",
                    );
                    return None;
                }
            }
        }
        if let [Some(f), Some(b)] = bounds {
            if f >= b {
                self.fault(at, "empty-interval", "from lies below below");
                return None;
            }
        }
        Some((bounds[0], bounds[1]))
    }

    /// `syscall_stub` (ATL-68): the number a stub puts in rax, which mov rax, imm32 can give only
    /// below 0x80000000 (it sign-extends), with how it was read. A number only: a name or an arity
    /// here is refused as an unknown key (decision-20).
    pub(super) fn syscall_stub(&mut self, at: &str, value: &Value) {
        let Some(s) = self.obj(at, value, &["nr", "method", "assumes", "task"], &[]) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, s, key, Shape::Any);
        }
        self.integer(&join(at, "nr"), s.get("nr"), 0);
        if s["nr"].as_u64().is_some_and(|n| n >= 0x8000_0000) {
            self.fault(
                &join(at, "nr"),
                "bad-syscall-number",
                "mov rax, imm32 sign-extends: an imm32 of 0x80000000 or more is no syscall number",
            );
        }
    }
}
