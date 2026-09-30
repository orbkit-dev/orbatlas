// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Reject a `measured/<lib>.json` that is not what `docs/measured-schema.md` says. ABI-2, ported in
//! ABI-12.
//!
//! Strict on purpose: every key it does not know is a rejection, because that is the only way a
//! schema can forbid anything. It works over an untyped JSON value rather than through serde's
//! `deny_unknown_fields`, because serde stops at the first fault and a reader wants every fault in
//! one run, each with a code a test can match.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub mod hardware;

/// The versions this validator knows. A file naming any other is rejected, not read hopefully.
pub const VERSIONS: &[&str] = &[crate::schema::MEASURED];

const ACCESSES: &[&str] = &["read", "write", "execute"];
const EVIDENCE: &[&str] = &["observed", "static"];
/// A structure's two extents (ABI-151): how far the call wrote, and how far any access reached.
const EXTENTS: [&str; 2] = ["write_extent", "access_extent"];
const CLASSES: &[&str] = &["pointer", "int", "float", "unknown"];
const IMPORT_RETURNS: &[&str] = &["placeholder", "zero"];

/// One fault: where in the document, a stable code a test can match, and a sentence for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub at: String,
    pub code: &'static str,
    pub message: String,
}

/// Every fault in the file at `path`. Empty means valid. `under_measured` defaults to whether the
/// path lies inside a directory called `measured`.
pub fn check_file(path: &Path, under_measured: Option<bool>) -> Vec<Fault> {
    let under_measured = under_measured.unwrap_or_else(|| is_under_measured(path));
    let doc = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
    {
        Ok(doc) => doc,
        Err(e) => return vec![fault("", "unreadable", e)],
    };
    if doc.get("schema").and_then(Value::as_str) == Some(crate::schema::HARDWARE) {
        return hardware::validate(&doc);
    }
    if doc.get("schema").and_then(Value::as_str) == Some(crate::schema::CALLERS) {
        return check_corpus(&doc);
    }
    check_value(&doc, under_measured)
}

/// Whether any directory above `path` is called `measured`.
pub fn is_under_measured(path: &Path) -> bool {
    let abs = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    abs.parent()
        .is_some_and(|dir| dir.components().any(|c| c.as_os_str() == "measured"))
}

/// Every fault in an already-parsed document.
pub fn check_value(doc: &Value, under_measured: bool) -> Vec<Fault> {
    let mut c = Checker {
        under_measured,
        faults: Vec::new(),
    };
    let Some(map) = doc.as_object() else {
        return vec![fault(
            "",
            "bad-type",
            format!("a measured file is an object, found {}", kind(doc)),
        )];
    };
    let version = map.get("schema");
    if !version
        .and_then(Value::as_str)
        .is_some_and(|v| VERSIONS.contains(&v))
    {
        c.fault(
            "schema",
            "bad-schema-version",
            format!(
                "{} is not a version this validator knows ({}); a file naming an unknown version \
                 is rejected rather than read hopefully",
                repr(version),
                VERSIONS.join(", ")
            ),
        );
        return c.faults;
    }
    c.file(doc, map);
    check_no_padding(&mut c, "", doc);
    c.faults
}

/// A call site's id, `<image>:fn_<hex>:0x<hex>`: since ABI-96 the only place its image, the function
/// that contains it and its address are written.
pub fn is_site_id(id: &str) -> bool {
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    let mut parts = id.rsplitn(3, ':');
    let (Some(at), Some(function), Some(image)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !image.is_empty()
        && function.strip_prefix("fn_").is_some_and(hex)
        && at.strip_prefix("0x").is_some_and(hex)
}

fn fault(at: &str, code: &'static str, message: impl Into<String>) -> Fault {
    Fault {
        at: at.to_string(),
        code,
        message: message.into(),
    }
}

fn join(at: &str, key: &str) -> String {
    if at.is_empty() {
        key.to_string()
    } else {
        format!("{at}.{key}")
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "an array",
        Value::Object(_) => "an object",
    }
}

fn repr(value: Option<&Value>) -> String {
    value.map_or_else(|| "nothing".to_string(), Value::to_string)
}

/// `method` and `assumes` get their own codes: they are the two keys whose absence turns a
/// measurement back into an assertion.
fn missing_code(key: &str) -> &'static str {
    match key {
        "method" => "missing-method",
        "assumes" => "missing-assumes",
        _ => "missing-key",
    }
}

/// How a string is constrained beyond being one.
#[derive(Clone, Copy)]
enum Shape {
    Any,
    Hex64,
    Address,
    /// A raw 32-bit SDK value: `0x` and eight lowercase hex digits (decision-29 §5).
    Sdk,
    OneOf(&'static [&'static str]),
}

/// An SDK value as every file here writes one (decision-29 §5): `0x` and eight lower-case hex
/// digits, the raw 32-bit word. No rule from it to an SDK's version string is claimed. The one
/// definition: the console runs (`hardware`) and the validator both read it (ABI-128).
pub fn is_sdk(s: &str) -> bool {
    s.strip_prefix("0x").is_some_and(|hex| {
        hex.len() == 8 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// A raw SDK value's number, when `s` is one.
fn sdk_value(s: &str) -> Option<u32> {
    is_sdk(s)
        .then(|| u32::from_str_radix(&s[2..], 16).ok())
        .flatten()
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_address(s: &str) -> bool {
    s.strip_prefix("0x").is_some_and(|hex| {
        !hex.is_empty() && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

struct Checker {
    under_measured: bool,
    faults: Vec<Fault>,
}

impl Checker {
    fn fault(&mut self, at: &str, code: &'static str, message: impl Into<String>) {
        self.faults.push(fault(at, code, message));
    }

    /// `stub_calls` (ABI-85, decision-27): read from the instruction stream, so it carries its own
    /// method and never shares the run's `syscalls`. A record with no call is not written.
    fn stub_calls(&mut self, at: &str, value: &Value) {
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

    /// `sdk_gates` (ABI-112, decision-29 §5): the gates read from the instruction stream, and the
    /// facts of each arm apart. Returns the declared arm's planted value when the record is whole.
    fn sdk_gates(&mut self, at: &str, value: &Value) -> Option<String> {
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
        let thresholds = self.sdk_gate_list(&join(at, "gates"), g.get("gates"));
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
        // A fact that differs between arms is named, never hidden (ABI-112).
        // Where two arms both measured it (atlas_shared::measured::measured_differ).
        let differs = crate::schema::arms_differ(arms, &["floor", "syscalls", "stub_calls", "end"]);
        let said: Option<Vec<&str>> = g["differs"]
            .as_array()
            .map(|l| l.iter().filter_map(Value::as_str).collect());
        if said.as_deref() != Some(differs.as_slice()) {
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
    fn sdk_gate_list(&mut self, base: &str, value: Option<&Value>) -> BTreeSet<u32> {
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
                &[],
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

    /// `sdk_arms` (ABI-121): a gated function's call sites of the arms below the declared one, each
    /// arm with its own ceiling, and the sites that count toward no arm.
    fn sdk_arms(&mut self, at: &str, value: &Value) {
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

    /// `{from, below}`, each a raw SDK value or null, `from` below `below` (decision-29 §5).
    fn sdk_interval(&mut self, at: &str, value: &Value) -> Option<(Option<u32>, Option<u32>)> {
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

    // --- the primitives every rule is built from ------------------------------------------------

    /// `value` is an object whose keys are exactly `required` plus a subset of `optional`. Returns
    /// the object only when every required key is there, so a caller can stop rather than index a
    /// key it has just reported as missing. An unknown key does not stop anything: the values that
    /// are present are still worth checking.
    fn obj<'v>(
        &mut self,
        at: &str,
        value: &'v Value,
        required: &[&str],
        optional: &[&str],
    ) -> Option<&'v Map<String, Value>> {
        let Some(map) = value.as_object() else {
            self.fault(
                at,
                "bad-type",
                format!("expected an object, found {}", kind(value)),
            );
            return None;
        };
        let known: BTreeSet<&str> = required.iter().chain(optional).copied().collect();
        for key in map.keys().filter(|k| !known.contains(k.as_str())) {
            let names: Vec<&str> = known.iter().copied().collect();
            self.fault(
                &join(at, key),
                "unknown-key",
                format!(
                    "this schema has no key {key:?} here; known keys are {}",
                    names.join(", ")
                ),
            );
        }
        let mut complete = true;
        for key in required.iter().filter(|k| !map.contains_key(**k)) {
            self.fault(
                &join(at, key),
                missing_code(key),
                format!("required key {key:?} is missing"),
            );
            complete = false;
        }
        complete.then_some(map)
    }

    fn string(&mut self, at: &str, value: &Value, shape: Shape) {
        let Some(s) = value.as_str() else {
            self.fault(
                at,
                "bad-type",
                format!("expected a string, found {}", kind(value)),
            );
            return;
        };
        if s.trim().is_empty() {
            self.fault(at, "empty-string", "expected a non-empty string");
        }
        match shape {
            Shape::Any => {}
            Shape::Hex64 if !is_hex64(s) => self.fault(
                at,
                "bad-format",
                format!("{s:?} is not 64 lowercase hex digits"),
            ),
            Shape::Address if !is_address(s) => self.fault(
                at,
                "bad-format",
                format!("{s:?} is not an address of the form 0x<lowercase hex>"),
            ),
            Shape::Sdk if !is_sdk(s) => self.fault(
                at,
                "bad-format",
                format!("{s:?} is not a raw SDK value of the form 0x<eight lowercase hex digits>"),
            ),
            Shape::OneOf(allowed) if !allowed.contains(&s) => self.fault(
                at,
                "bad-value",
                format!("expected one of {}, found {s:?}", allowed.join(", ")),
            ),
            _ => {}
        }
    }

    /// Check `map[key]` as a string when it is present.
    fn string_if(&mut self, at: &str, map: &Map<String, Value>, key: &str, shape: Shape) {
        if let Some(v) = map.get(key) {
            self.string(&join(at, key), v, shape);
        }
    }

    /// `ioctl_fields` (ABI-144): each field inside the structure its command's length gives, and the
    /// command's size and direction the ones ioccom.h's rule decodes from it.
    fn ioctl_fields(&mut self, at: &str, value: &Value) {
        let Some(f) = self.obj(
            at,
            value,
            &["fields", "run", "method", "assumes", "task"],
            &[],
        ) else {
            return;
        };
        for key in ["method", "assumes", "task"] {
            self.string_if(at, f, key, Shape::Any);
        }
        if !f["run"].is_null() {
            self.string_if(at, f, "run", Shape::Any);
        }
        let base = join(at, "fields");
        for (i, e) in self
            .array(&base, f.get("fields"), true)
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
                    "offset",
                    "bits",
                    "store_at",
                    "call",
                    "target",
                    "command",
                    "decoded",
                    "size",
                    "direction",
                ],
                &["to", "nid", "nids", "library"],
            ) else {
                continue;
            };
            for key in ["position", "offset", "bits", "size"] {
                self.integer(&join(&at, key), e.get(key), 0);
            }
            for key in ["store_at", "call", "command"] {
                self.string_if(&at, e, key, Shape::Address);
            }
            self.string_if(&at, e, "direction", Shape::OneOf(&["in", "out", "in_out"]));
            let command = e["command"]
                .as_str()
                .and_then(|c| u64::from_str_radix(c.trim_start_matches("0x"), 16).ok())
                .and_then(atlas_shared::ioccom::decode);
            let Some(command) = command else {
                self.fault(
                    &join(&at, "command"),
                    "bad-value",
                    "no ioctl command ioccom.h's rule decodes",
                );
                continue;
            };
            if e["size"].as_u64() != Some(u64::from(command.length))
                || e["direction"] != crate::schema::direction_name(command.direction)
                || e["decoded"].as_str() != Some(command.text().as_str())
            {
                self.fault(
                    &at,
                    "contradiction",
                    format!(
                        "the command decodes to {}, {} bytes",
                        command.text(),
                        command.length
                    ),
                );
            }
            let end = e["offset"].as_u64().unwrap_or(0) + e["bits"].as_u64().unwrap_or(0) / 8;
            if end > u64::from(command.length) {
                self.fault(
                    &at,
                    "contradiction",
                    format!(
                        "a field ending at {end} lies outside the command's {} bytes",
                        command.length
                    ),
                );
            }
        }
    }

    fn integer(&mut self, at: &str, value: Option<&Value>, minimum: u64) {
        let Some(n) = value.filter(|v| v.is_i64() || v.is_u64()) else {
            let found = value.map_or("nothing", kind);
            self.fault(
                at,
                "bad-type",
                format!("expected an integer, found {found}"),
            );
            return;
        };
        let below = match n.as_u64() {
            Some(u) => u < minimum,
            None => true, // a negative i64
        };
        if below {
            self.fault(
                at,
                "bad-value",
                format!("expected at least {minimum}, found {n}"),
            );
        }
    }

    fn array<'v>(
        &mut self,
        at: &str,
        value: Option<&'v Value>,
        nonempty: bool,
    ) -> Option<&'v Vec<Value>> {
        let Some(items) = value.and_then(Value::as_array) else {
            let found = value.map_or("nothing", kind);
            self.fault(at, "bad-type", format!("expected an array, found {found}"));
            return None;
        };
        if nonempty && items.is_empty() {
            self.fault(at, "empty-array", "this array may not be empty");
        }
        Some(items)
    }

    /// The caller images whose relocations were incomplete, and what the sweep did (ABI-95).
    fn caller_relocations(&mut self, at: &str, value: &Value) {
        let Some(record) = self.obj(at, value, &["task", "method", "rule", "images"], &[]) else {
            return;
        };
        for key in ["task", "method", "rule"] {
            self.string_if(at, record, key, Shape::Any);
        }
        let images_at = join(at, "images");
        let Some(images) = self.array(&images_at, record.get("images"), false) else {
            return;
        };
        for (i, image) in images.iter().enumerate() {
            let at = format!("{images_at}[{i}]");
            let Some(image) = self.obj(
                &at,
                image,
                &[
                    "image",
                    "image_sha256",
                    "not_applied_by_type",
                    "applied_nowhere",
                    "refused",
                    "excluded_sites",
                ],
                &[],
            ) else {
                continue;
            };
            self.string_if(&at, image, "image", Shape::Any);
            self.string_if(&at, image, "image_sha256", Shape::Hex64);
            let by_type = join(&at, "not_applied_by_type");
            match image["not_applied_by_type"].as_object() {
                Some(types) => {
                    for (t, n) in types {
                        if t.parse::<u32>().is_err() {
                            self.fault(
                                &join(&by_type, t),
                                "bad-format",
                                "a relocation type number",
                            );
                        }
                        self.integer(&join(&by_type, t), Some(n), 1);
                    }
                }
                None => self.fault(&by_type, "bad-type", "expected an object"),
            }
            let nowhere_at = join(&at, "applied_nowhere");
            self.integer(&nowhere_at, image.get("applied_nowhere"), 0);
            let nowhere = image["applied_nowhere"].as_u64().unwrap_or(0);
            match image["refused"].as_bool() {
                Some(refused) if refused != (nowhere > 0) => self.fault(
                    &join(&at, "refused"),
                    "bad-value",
                    "an image is refused exactly when a relocation was applied nowhere",
                ),
                Some(_) => {}
                None => self.fault(&join(&at, "refused"), "bad-type", "expected a boolean"),
            }
            let excluded_at = join(&at, "excluded_sites");
            let Some(excluded) = self.array(&excluded_at, image.get("excluded_sites"), false)
            else {
                continue;
            };
            let name = image["image"].as_str().unwrap_or("");
            for (k, site) in excluded.iter().enumerate() {
                let at = format!("{excluded_at}[{k}]");
                let Some(site) = self.obj(&at, site, &["site", "nid", "read"], &[]) else {
                    continue;
                };
                self.string_if(&at, site, "site", Shape::Any);
                if !site["site"]
                    .as_str()
                    .is_some_and(|s| s.starts_with(&format!("{name}:fn_")))
                {
                    self.fault(
                        &join(&at, "site"),
                        "bad-value",
                        "a site left out is one of this image's",
                    );
                }
                self.string_if(&at, site, "nid", Shape::Any);
                let read_at = join(&at, "read");
                if let Some(read) = self.array(&read_at, site.get("read"), true) {
                    for (j, word) in read.iter().enumerate() {
                        self.string(&format!("{read_at}[{j}]"), word, Shape::Address);
                    }
                }
            }
        }
    }

    // --- the file ---------------------------------------------------------------------------------

    fn file(&mut self, whole: &Value, doc: &Map<String, Value>) {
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
                // decision-29 §6b: absent means ps4.
                &["platform"],
            ) {
                for key in ["name", "source_path", "firmware"] {
                    self.string_if("image", image, key, Shape::Any);
                }
                self.string_if("image", image, "sha256", Shape::Hex64);
                if image
                    .get("platform")
                    .is_some_and(|p| !p.as_str().is_some_and(atlas_shared::roots::is_platform))
                {
                    self.fault(
                        "image.platform",
                        "bad-value",
                        format!(
                            "a platform is one of {} (absent: {})",
                            atlas_shared::roots::PLATFORMS.join(", "),
                            atlas_shared::measured::DEFAULT_PLATFORM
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
    }

    /// ABI-152: the image's global state. Every access names its function and instruction by
    /// address, its width (none for an address taken) and its direction, and how the address was
    /// known; the candidates are a proposal with their own method and assumption, never a size.
    fn globals(&mut self, at: &str, value: &Value) {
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

    /// ABI-149: each other image of the library, and what it shows of each function and layout,
    /// against this file's image. A verdict names an image `other_images` lists, and says the facts
    /// agree, or lists each that differs, or that the other image lacks it; a record only another
    /// image has names that image in `only_in`.
    fn other_images(&mut self, doc: &Map<String, Value>) {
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
                        // ABI-154: what the image is to a program, which decides the header.
                        if e["role"]
                            .as_str()
                            .and_then(atlas_shared::images::Role::of)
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

    /// ABI-89, decision-28: an export that corroborates a syscall number in a floor's
    /// `kernel_table` is in this file, and issues that number and no other.
    fn corroborations(&mut self, doc: &Map<String, Value>) {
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

    /// A floor's `kernel_table` (ABI-89): the floor the function's own uses give, and the syscalls
    /// whose FreeBSD rows raised it to `value`, which the two must together reach exactly.
    fn kernel_table(&mut self, at: &str, value: &Value, floor: Option<u64>) {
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
                        .map(crate::schema::syscall_export_names)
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

    /// A floor's `through_memory` (ABI-125): the floor the uses in registers give, and the arguments
    /// only a store passed on by address showed above it, which together reach above the first and
    /// no higher than `own`, the part of the floor the function's own code gave.
    fn through_memory(&mut self, at: &str, value: &Value, own: Option<u64>) {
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

    /// A function's `errno_conversion` (ABI-130): four addresses, errno read through __error by its
    /// NID, and never beside the two shapes that already say so.
    fn errno_conversion(&mut self, at: &str, value: &Value, func: &Map<String, Value>) {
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

    /// A floor's `through_operands` (ABI-130): the floor every other use in a register gives, and the
    /// arguments only a read as an operand showed above it, each with that read, which together reach
    /// above the first and no higher than `register`, the part of the floor uses in registers gave.
    fn through_operands(&mut self, at: &str, value: &Value, register: Option<u64>) {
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

    fn each(&mut self, at: &str, value: Option<&Value>, check: fn(&mut Self, &str, &str, &Value)) {
        let Some(map) = value.and_then(Value::as_object) else {
            let found = value.map_or("nothing", kind);
            self.fault(at, "bad-type", format!("expected an object, found {found}"));
            return;
        };
        for (key, record) in map {
            check(self, &join(at, key), key, record);
        }
    }

    // --- a function -------------------------------------------------------------------------------

    fn function(&mut self, at: &str, key: &str, value: &Value) {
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
            let at = join(at, "errno_wrapper");
            if let Some(w) = self.obj(
                &at,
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
                self.string_if(&at, w, "callee", Shape::Address);
                self.string_if(&at, w, "errno_function", Shape::Address);
                // ABI-92: `0x80020000 | errno` holds only if the failure path calls __error.
                let errno = atlas_shared::nid(crate::schema::ERRNO_FUNCTION);
                if w["errno_function_nid"].as_str() != Some(errno.as_str()) {
                    self.fault(
                        &join(&at, "errno_function_nid"),
                        "not-errno-function",
                        format!(
                            "the failure path's function must be {} (NID {errno})",
                            crate::schema::ERRNO_FUNCTION
                        ),
                    );
                }
                for key in ["error", "success", "method", "assumes"] {
                    self.string_if(&at, w, key, Shape::Any);
                }
                if !(w["callee_nid"].is_null() || w["callee_nid"].is_string()) {
                    self.fault(&join(&at, "callee_nid"), "bad-type", "a NID or null");
                }
            }
        }
        if let Some(c) = func.get("errno_conversion") {
            self.errno_conversion(&join(at, "errno_conversion"), c, func);
        }
        if let Some(w) = func.get("forwarder") {
            let at = join(at, "forwarder");
            if let Some(w) = self.obj(
                &at,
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
                self.string_if(&at, w, "callee", Shape::Address);
                self.string_if(
                    &at,
                    w,
                    "shape",
                    Shape::OneOf(&["call-ud2", "call-return", "tail-jmp", "errno-return"]),
                );
                for key in ["returns", "method", "assumes"] {
                    self.string_if(&at, w, key, Shape::Any);
                }
                if !(w["callee_nid"].is_null() || w["callee_nid"].is_string()) {
                    self.fault(&join(&at, "callee_nid"), "bad-type", "a NID or null");
                }
            }
            if func.contains_key("errno_wrapper") {
                self.fault(
                    &at,
                    "both-wrapper-and-forwarder",
                    "a function is the errno template or a forwarder, never both (ABI-71)",
                );
            }
        }
        if let Some(stubs) = func.get("stub_calls") {
            self.stub_calls(&join(at, "stub_calls"), stubs);
        }
        let declared_sdk = func
            .get("sdk_gates")
            .and_then(|g| self.sdk_gates(&join(at, "sdk_gates"), g));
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
            let at = join(at, "flows");
            if let Some(f) = self.obj(&at, flows, &["edges", "method", "assumes", "task"], &[]) {
                for key in ["method", "assumes", "task"] {
                    self.string_if(&at, f, key, Shape::Any);
                }
                let base = join(&at, "edges");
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
        if let Some(derived) = func.get("derived_flows") {
            let at = join(at, "derived_flows");
            if let Some(f) = self.obj(&at, derived, &["edges", "method", "assumes", "task"], &[]) {
                for key in ["method", "assumes", "task"] {
                    self.string_if(&at, f, key, Shape::Any);
                }
                let base = join(&at, "edges");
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
        if let Some(ioctl) = func.get("ioctl_fields") {
            self.ioctl_fields(&join(at, "ioctl_fields"), ioctl);
        }
        if let Some(uses) = func.get("uses") {
            let at = join(at, "uses");
            if let Some(u) = self.obj(&at, uses, &["sites", "method", "assumes", "task"], &[]) {
                for key in ["method", "assumes", "task"] {
                    self.string_if(&at, u, key, Shape::Any);
                }
                let base = join(&at, "sites");
                for (i, s) in self
                    .array(&base, u.get("sites"), false)
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let at = format!("{base}[{i}]");
                    let Some(s) = self.obj(&at, s, &["register", "position", "at", "how"], &[])
                    else {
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
        if let Some(variadic) = func.get("variadic") {
            self.variadic(&join(at, "variadic"), variadic);
        }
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
        if func.contains_key("returns") {
            self.returns(&join(at, "returns"), func.get("returns"));
        }
        if let Some(wrapper) = func.get("wrapper") {
            self.wrapper(&join(at, "wrapper"), wrapper, func.contains_key("syscalls"));
        }
        self.not_established(&join(at, "not_established"), &func["not_established"]);
        let at = join(at, "assumptions");
        if let Some(a) = self.obj(
            &at,
            &func["assumptions"],
            &["import_call_returns", "ceiling_from_first_call"],
            &["compiled_sdk_version"],
        ) {
            self.string_if(&at, a, "import_call_returns", Shape::OneOf(IMPORT_RETURNS));
            // ABI-112: a gated function's own run planted its declared arm's value, and only a
            // gated function's run plants one.
            self.string_if(&at, a, "compiled_sdk_version", Shape::Sdk);
            let planted = a.get("compiled_sdk_version").and_then(Value::as_str);
            if func.contains_key("sdk_gates") && planted != declared_sdk.as_deref() {
                self.fault(
                    &join(&at, "compiled_sdk_version"),
                    "sdk-not-declared-arm",
                    format!(
                        "a gated function's own run plants its declared arm's value, {}",
                        declared_sdk
                            .as_deref()
                            .unwrap_or("which sdk_gates does not give")
                    ),
                );
            }
            if !func.contains_key("sdk_gates") && planted.is_some() {
                self.fault(
                    &join(&at, "compiled_sdk_version"),
                    "sdk-without-gate",
                    "only a function with sdk_gates is run with an SDK value planted",
                );
            }
            let first = &a["ceiling_from_first_call"];
            if !(first.is_null() || first.is_boolean()) {
                self.fault(
                    &join(&at, "ceiling_from_first_call"),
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
    fn arity(&mut self, at: &str, arity: &Value, caller_ids: Option<&BTreeSet<String>>) {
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
                // ABI-30: a floor another path established names what that run planted, and it has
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
                    // A ceiling taken from a wrapper's callee names that function's callers (ABI-43).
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
        // an argument no caller passed, or a caller's register was taken for unset (ABI-97).
        let value = |bound: &str| map.get(bound).and_then(|b| b["value"].as_u64());
        let answered = map
            .get("floor")
            .is_some_and(|f| f.get("answered_calls").is_some());
        if let (Some(floor), Some(ceiling)) = (value("floor"), value("ceiling")) {
            if floor > ceiling && answered {
                // ABI-144: its own code, since what is suspect is the answered run's assumption.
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

    /// A floor's `answered_calls` (ABI-144): each call its run answered instead of running, as a
    /// call-site and a callee address, each named in `planted` as the ingest writes it.
    fn answered_calls(&mut self, at: &str, value: &Value, planted: Option<&Value>) {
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

    /// What callers passed per position (ABI-41): its own list, never merged into `classes`.
    fn caller_classes(&mut self, at: &str, value: &Value) {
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
                // ABI-100: present only where a use in the callee showed the other class.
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
    /// The constants call sites passed per argument (ABI-160): positions and values each in
    /// ascending order and distinct, every value with a site, a 32-bit load's value within 32 bits,
    /// and a site of the caller corpus one of callers[]. `internal_allowed` is false in a corpus
    /// file, which holds only its callers' facts.
    fn call_constants(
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

    fn callers(&mut self, at: &str, callers: Option<&Value>) -> Option<BTreeSet<String>> {
        let callers = self.array(at, Some(callers?), false)?;
        let mut ids = BTreeSet::new();
        for (i, caller) in callers.iter().enumerate() {
            let at = format!("{at}[{i}]");
            let Some(caller) = self.obj(
                &at,
                caller,
                // ABI-96: the image, the function and the address are the id's parts, not keys.
                &["id", "image_sha256", "first_call"],
                &[
                    "sound_ceiling",
                    "float_sound_ceiling",
                    "if_nothing_forwarded",
                    "modes_agree",
                    "accepted",
                    "arg_writers",
                    "result_use",
                    "arg_address",
                    "arg_zero",
                    "stack_written",
                    "planted",
                    "before",
                    "after",
                    // decision-29 §5: the caller image's own SDK; absent means not recorded.
                    "sdk",
                ],
            ) else {
                continue;
            };
            // ABI-121: the caller image's SDK from its process param, or "unknown" without one.
            if let Some(sdk) = caller.get("sdk") {
                if !sdk.as_str().is_some_and(|s| s == "unknown" || is_sdk(s)) {
                    self.fault(
                        &join(&at, "sdk"),
                        "bad-format",
                        "a raw SDK value 0x<eight lowercase hex digits>, or \"unknown\"",
                    );
                }
            }
            // ABI-54: the imports the run called around the site, by NID, within the window.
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

    /// The thin-wrapper verdict (ABI-5). ⚠ Its three conditions are each recorded, and the verdict
    /// must agree with them: true only with all three holding and nothing failing, false only with
    /// a stated reason. A verdict that contradicts its own conditions is a guess wearing a method.
    fn wrapper(&mut self, at: &str, value: &Value, has_syscalls: bool) {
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

    fn variadic(&mut self, at: &str, value: &Value) {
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
    fn not_established(&mut self, at: &str, value: &Value) {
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

    // --- a structure ------------------------------------------------------------------------------

    fn structure(&mut self, at: &str, key: &str, value: &Value) {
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
        // ABI-17: a pointer accessed below itself is a record of its own kind, with signed offsets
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
            // Each extent is the furthest byte its accesses reached, so none lies past it (ABI-97,
            // ABI-151): every access against access_extent, a write also against write_extent.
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

    /// ABI-151: the two extents, each held to its own rule. access_extent is exactly the furthest
    /// byte the accesses listed reached, and a record with an access must carry it: a larger one
    /// claims bytes nothing touched. write_extent is what the run's write log gave, and there is none
    /// without a write; no write lies past it (checked per access).
    fn extents(&mut self, at: &str, s: &Map<String, Value>) {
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

    /// Where a field's contents went (ABI-77): `edges` to a call's or a syscall's parameter, or
    /// `logs` printed under a format's conversion. ⚠ Never a name or a type: a key such as `name` or
    /// `pointer` is refused as unknown, because nothing measured it.
    fn field_facts(&mut self, at: &str, items: &str, value: &Value) {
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

    /// The layouts one caller passed the same object to in one run (ABI-48): each by its key, with
    /// how many call sites showed it and some of them. ⚠ Never a type: a key such as `same_type` is
    /// refused as unknown, because an address shared says where two objects begin, not what they are.
    fn shared_objects(&mut self, at: &str, own: &str, value: &Value) {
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

    /// Who last wrote rax before each return (ABI-18). ⚠ Only an instruction carries a width, and
    /// no entry carries a type: a key such as `signed` or `pointer` is refused as unknown, because
    /// nothing measured it.
    fn returns(&mut self, at: &str, value: Option<&Value>) {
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

    /// Per argument position, who last wrote the register before the call (ABI-24): `null`, or
    /// an instruction with its width, a callee that ran, or the clobber marker.
    fn arg_writers(&mut self, at: &str, value: &Value) {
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

    /// What callers wrote where they passed a pointer (ABI-24). ⚠ Never a size: a floor on what
    /// those callers pass, which may include a neighbouring local.
    fn caller_writes(&mut self, at: &str, value: &Value) {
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

// --- the word that may not appear ----------------------------------------------------------------

fn is_padding(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "padding" | "pad")
}

/// ⚠ A hole may be padding, or a field the call had no value for, and nothing in any method here
/// can tell those apart. So no key in the file is called `padding` and no string value in it *is*
/// the word. A note reading "may be padding or a field this call had no value for" is the honest
/// sentence and stays legal; a field that asserts padding cannot be written at all.
/// The same refusal for another schema's document (the hardware files, decision-9).
pub fn padding_faults(doc: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: false,
        faults: Vec::new(),
    };
    check_no_padding(&mut c, "", doc);
    c.faults
}

fn check_no_padding(c: &mut Checker, at: &str, node: &Value) {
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

/// Every fault in a caller-corpus file, `ps4-abi-callers/2` (decision-10, ABI-25).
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
    if map["schema"].as_str() != Some(crate::schema::CALLERS) {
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
        let expected =
            atlas_shared::measured::is_retail(id).then_some(crate::schema::RETAIL_DECISION);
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
    /// What callers did with a function's return value (ABI-28): counts, and never a type. ⚠ The
    /// counts must add up to the sites examined, and no key may claim a type, signedness or
    /// pointer-ness, which the strict key list refuses.
    fn return_use(&mut self, at: &str, value: &Value) {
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

    /// The usage protocol (ABI-54): per side, NIDs with how many of `sites` had each in their
    /// window, most common first, and a sample among the function's callers.
    fn usage(&mut self, at: &str, value: &Value, callers: Option<&BTreeSet<String>>) {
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
