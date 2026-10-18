// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel record's stage 3 sections (ATL-88.21, the plan's K3g; decision-27, decision-28): the
//! arguments given at each call site of a watched function (`calls`), the inline syscall
//! instructions (`syscalls`) and the strings with a listed prefix (`strings`). A library's record
//! and an image's are held alike, by [`Checker::kernel`].

use std::cmp::Ordering;

use super::*;

/// The functions whose call sites are read (atlas-measure's `kernel::watched::WATCHED`, decision-27
/// D6), in its order. atlas-measure's tests hold the two lists equal.
pub const WATCHED_NAMES: &[&str] = &[
    "open",
    "_open",
    "openat",
    "ioctl",
    "sysctl",
    "sysctlbyname",
    "sysctlnametomib",
    "mmap",
    "mprotect",
    "shm_open",
    "shm_unlink",
    "sem_open",
    "sem_unlink",
    "socket",
    "sceKernelOpen",
    "sceKernelCreateSema",
    "sceKernelCreateEventFlag",
    "sceKernelCreateEqueue",
    "sceKernelMapNamedFlexibleMemory",
    "sceKernelMapNamedDirectMemory",
    "sceKernelSetVirtualRangeName",
    "sceKernelMmap",
    "sceKernelMapFlexibleMemory",
    "sceKernelMapDirectMemory",
    "sceKernelMprotect",
    "scePthreadMutexInit",
    "scePthreadCreate",
];

/// How a site reaches the watched function: atlas-image's call site classes that are calls.
pub const SITE_CLASSES: &[&str] = &["call", "tail", "indirect"];

/// How a position is read.
pub const READINGS: &[&str] = &[
    "integer",
    "string",
    "int-array",
    "from-call",
    "ioctl-command",
    "any",
];

/// Why a position, or a syscall's number, is not established (the plan's 4.5, decision-28 points 5
/// and 6).
pub const REASONS: &[&str] = &[
    "entry",
    "call",
    "call-result",
    "load",
    "computed",
    "other",
    "stack",
    "writable",
    "not-a-string",
    "outside-image",
    "null",
    "not-a-pointer",
    "count-not-constant",
    "count-too-large",
    "entry-not-stored",
    "frame-lost",
    "an-address",
    "not-a-number",
];

/// The reasons a call's position can have: every one but a syscall's own.
const CALL_REASONS: &[&str] = &[
    "entry",
    "call",
    "call-result",
    "load",
    "computed",
    "other",
    "stack",
    "writable",
    "not-a-string",
    "outside-image",
    "null",
    "not-a-pointer",
    "count-not-constant",
    "count-too-large",
    "entry-not-stored",
    "frame-lost",
    "an-address",
];

/// The reasons that name what they are about, always.
const ABOUT: &[&str] = &[
    "call",
    "call-result",
    "load",
    "computed",
    "other",
    "frame-lost",
    "writable",
    "not-a-string",
    "outside-image",
];

/// The reasons that name what they are about where there is one: the instruction that made a frame
/// address (`stack`), an image address (`an-address`; a frame address has none), the instruction
/// that wrote rax (`not-a-number`).
const ABOUT_WHERE_KNOWN: &[&str] = &["stack", "an-address", "not-a-number"];

/// The reasons a syscall's number can have: what rax holds is a constant or not known.
const SYSCALL_REASONS: &[&str] = &[
    "entry",
    "call",
    "load",
    "computed",
    "other",
    "frame-lost",
    "not-a-number",
];

/// Why a site, or a function holding it, is not read.
pub const SITE_NOT_READ: &[&str] = &[
    "no-function",
    "undecodable",
    "indirect-jump",
    "too-many-paths",
    "unreached",
];

/// What refers to a listed string: an instruction, or a data word relocated to it.
pub const REF_KINDS: &[&str] = &["code", "data"];

/// At most this many paths are read to a site (decision-27 D8; atlas-probe's `paths::PATH_LIMIT`).
pub const PATH_LIMIT: u64 = 64;

/// The longest string read (atlas-image's `strings::STRING_MAX`).
pub const STRING_MAX: usize = 256;

/// The widths an integer value is written at.
const BITS: &[u64] = &[8, 16, 32, 64];

/// The highest position read: rdi, rsi, rdx, rcx, r8, r9.
const POSITION_MAX: u64 = 5;

/// The order every list of values and reasons of the stage 3 sections is written in, `paths` set
/// aside: numbers by value, `0x` hex strings by value, other strings by their bytes, arrays item by
/// item, objects key by key in key order. One order for the writer (atlas-measure) and this check.
pub fn order(a: &Value, b: &Value) -> Ordering {
    fn rank(v: &Value) -> u8 {
        match v {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Number(_) => 2,
            Value::String(_) => 3,
            Value::Array(_) => 4,
            Value::Object(_) => 5,
        }
    }
    match (a, b) {
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Number(x), Value::Number(y)) => match (x.as_u64(), y.as_u64()) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => x
                .as_f64()
                .partial_cmp(&y.as_f64())
                .unwrap_or(Ordering::Equal),
        },
        (Value::String(x), Value::String(y)) => {
            if is_address(x) && is_address(y) {
                (x.len(), x).cmp(&(y.len(), y))
            } else {
                x.cmp(y)
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            for (p, q) in x.iter().zip(y) {
                match order(p, q) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            x.len().cmp(&y.len())
        }
        (Value::Object(x), Value::Object(y)) => {
            let keys = |m: &Map<String, Value>| {
                let mut k: Vec<String> = m.keys().filter(|k| *k != "paths").cloned().collect();
                k.sort();
                k
            };
            let (kx, ky) = (keys(x), keys(y));
            for (p, q) in kx.iter().zip(&ky) {
                match p.cmp(q).then_with(|| order(&x[p], &y[q])) {
                    Ordering::Equal => {}
                    o => return o,
                }
            }
            kx.len().cmp(&ky.len())
        }
        _ => rank(a).cmp(&rank(b)),
    }
}

fn address_of(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_str)
        .filter(|s| is_address(s))
        .and_then(|s| u64::from_str_radix(&s[2..], 16).ok())
}

/// Printable ASCII of 1 to [`STRING_MAX`] bytes.
fn is_text(s: &str) -> bool {
    !s.is_empty() && s.len() <= STRING_MAX && s.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// What a value object is, by its keys.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueKind {
    Integer,
    String,
    Array,
    FromCall,
    Address,
}

impl ValueKind {
    fn of(v: &Map<String, Value>) -> Option<ValueKind> {
        if v.contains_key("value") {
            Some(ValueKind::Integer)
        } else if v.contains_key("string") {
            Some(ValueKind::String)
        } else if v.contains_key("array") {
            Some(ValueKind::Array)
        } else if v.contains_key("from_call") {
            Some(ValueKind::FromCall)
        } else if v.contains_key("address") {
            Some(ValueKind::Address)
        } else {
            None
        }
    }

    /// Whether a position read as `reading` may hold it (the plan's 4.4; decision-27 D10).
    fn allowed(self, reading: &str) -> bool {
        match reading {
            "integer" | "ioctl-command" => self == ValueKind::Integer,
            "string" => self == ValueKind::String,
            "int-array" => self == ValueKind::Array,
            "from-call" => matches!(self, ValueKind::FromCall | ValueKind::Integer),
            "any" => true,
            _ => false,
        }
    }
}

impl Checker {
    /// The three stage 3 sections of the record `k`.
    pub(super) fn kernel_stage_3(&mut self, at: &str, k: &Map<String, Value>) {
        self.kernel_calls(&join(at, "calls"), &k["calls"]);
        self.kernel_syscalls(&join(at, "syscalls"), &k["syscalls"]);
        self.kernel_strings(&join(at, "strings"), &k["strings"]);
    }

    /// `paths` of `e`: an integer 1..=[`PATH_LIMIT`].
    fn site_paths(&mut self, at: &str, e: &Map<String, Value>) -> Option<u64> {
        self.integer(&join(at, "paths"), e.get("paths"), 1);
        let n = e.get("paths").and_then(Value::as_u64)?;
        if n > PATH_LIMIT {
            self.fault(
                &join(at, "paths"),
                "bad-paths",
                format!("at most {PATH_LIMIT} paths are read to a site"),
            );
        }
        Some(n)
    }

    /// A list of entries each with `paths` ≥ 1, sorted by [`order`] and unique; the sum of their
    /// paths.
    fn counted<'v>(&mut self, at: &str, value: Option<&'v Value>) -> (Vec<&'v Value>, u64) {
        let Some(list) = self.array(at, value, false) else {
            return (Vec::new(), 0);
        };
        let mut sum = 0u64;
        for (i, e) in list.iter().enumerate() {
            let here = format!("{at}[{i}]");
            let paths = e.get("paths");
            self.integer(&join(&here, "paths"), paths, 1);
            sum = sum.saturating_add(paths.and_then(Value::as_u64).unwrap_or(0));
            if i > 0 && order(&list[i - 1], e) != Ordering::Less {
                self.fault(&here, "bad-order", "values and reasons ascend, each once");
            }
        }
        (list.iter().collect(), sum)
    }

    /// The `values` and `not_established` of a position or a syscall: their paths sum to `paths`.
    fn sums_to(&mut self, at: &str, a: u64, b: u64, paths: Option<u64>) {
        if let Some(p) = paths {
            if a.saturating_add(b) != p {
                self.fault(
                    at,
                    "bad-paths",
                    format!(
                        "the paths of its values and reasons sum to {}, not the site's {p}",
                        a.saturating_add(b)
                    ),
                );
            }
        }
    }

    /// A `not_established` object: a reason of `allowed` with `about` where it has one, `index`
    /// where `indexed` (an int-array's position) allows one, `count` with `count-too-large` alone.
    fn unread_reason(&mut self, at: &str, e: &Value, allowed: &[&str], indexed: bool) {
        let Some(e) = self.obj(at, e, &["reason", "paths"], &["about", "index", "count"]) else {
            return;
        };
        let Some(reason) = e["reason"].as_str() else {
            self.string_if(at, e, "reason", Shape::Any);
            return;
        };
        if !allowed.contains(&reason) {
            self.fault(
                &join(at, "reason"),
                "bad-reason",
                format!("{reason:?} is none of {}", allowed.join(", ")),
            );
        }
        self.string_if(at, e, "about", Shape::Address);
        let about = e.contains_key("about");
        if (ABOUT.contains(&reason) && !about)
            || (!ABOUT.contains(&reason) && !ABOUT_WHERE_KNOWN.contains(&reason) && about)
        {
            self.fault(
                &join(at, "about"),
                "bad-reason",
                format!("{reason:?} names what it is about exactly where it has one"),
            );
        }
        if e.contains_key("index") {
            self.integer(&join(at, "index"), e.get("index"), 0);
            if !indexed {
                self.fault(
                    &join(at, "index"),
                    "bad-index",
                    "an index names an entry of an int-array position only",
                );
            }
        } else if reason == "entry-not-stored" {
            self.fault(
                &join(at, "index"),
                "bad-index",
                "entry-not-stored names the entry's index",
            );
        }
        match (reason == "count-too-large", e.contains_key("count")) {
            (true, true) => self.integer(&join(at, "count"), e.get("count"), 0),
            (false, false) => {}
            _ => self.fault(
                &join(at, "count"),
                "bad-reason",
                "count-too-large names the count, and only it",
            ),
        }
    }

    /// A hex value of at most `bits` bits.
    fn hex_within(&mut self, at: &str, value: Option<&Value>, bits: Option<u64>) {
        let Some(s) = value.and_then(Value::as_str).filter(|s| is_address(s)) else {
            self.fault(at, "bad-value", "a value is 0x and lowercase hex");
            return;
        };
        let v = u64::from_str_radix(&s[2..], 16).ok();
        let fits = match (v, bits) {
            (Some(v), Some(b)) if b < 64 => v >> b == 0,
            (Some(_), Some(_)) => true,
            _ => false,
        };
        if !fits || s.len() > 3 && s.as_bytes()[2] == b'0' {
            self.fault(
                at,
                "bad-value",
                format!("{s:?} is no value of {} bits", bits.unwrap_or(0)),
            );
        }
    }

    /// One value object of a position read as `reading`.
    fn call_value(&mut self, at: &str, v: &Value, reading: &str) {
        let Some(m) = v.as_object() else {
            self.fault(at, "bad-value", "a value is an object");
            return;
        };
        let Some(kind) = ValueKind::of(m).filter(|k| k.allowed(reading)) else {
            self.fault(
                at,
                "bad-value",
                format!("no value a position read as {reading} holds"),
            );
            return;
        };
        match kind {
            ValueKind::Integer => {
                let decoded: &[&str] = if reading == "ioctl-command" {
                    &["decoded"]
                } else {
                    &[]
                };
                let Some(m) = self.obj(at, v, &["value", "bits", "paths"], decoded) else {
                    return;
                };
                let bits = m["bits"].as_u64().filter(|b| BITS.contains(b));
                if bits.is_none() || (reading == "ioctl-command" && bits != Some(32)) {
                    self.fault(&join(at, "bits"), "bad-value", "bits is 8, 16, 32 or 64");
                }
                self.hex_within(&join(at, "value"), m.get("value"), bits);
                if reading == "ioctl-command" {
                    self.decoded(at, m);
                }
            }
            ValueKind::String => {
                let Some(m) = self.obj(at, v, &["string", "address", "paths"], &[]) else {
                    return;
                };
                self.string_if(at, m, "address", Shape::Address);
                if !m["string"].as_str().is_some_and(is_text) {
                    self.fault(
                        &join(at, "string"),
                        "bad-value",
                        format!("printable ASCII of 1 to {STRING_MAX} bytes"),
                    );
                }
            }
            ValueKind::Array => {
                let Some(m) = self.obj(at, v, &["array", "width", "where", "paths"], &["address"])
                else {
                    return;
                };
                let width = m["width"].as_u64().filter(|w| *w == 32 || *w == 64);
                if width.is_none() {
                    self.fault(&join(at, "width"), "bad-value", "width is 32 or 64");
                }
                self.string_if(at, m, "where", Shape::OneOf(&["stack", "image"]));
                if (m["where"] == "image") != m.contains_key("address") {
                    self.fault(
                        &join(at, "address"),
                        "bad-value",
                        "an array in the image names its address, one on the stack none",
                    );
                }
                self.string_if(at, m, "address", Shape::Address);
                let list = join(at, "array");
                for (i, n) in self
                    .array(&list, m.get("array"), false)
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    let fits = match (n.as_u64(), width) {
                        (Some(n), Some(w)) => w >= 64 || n >> w == 0,
                        _ => false,
                    };
                    if !fits {
                        self.fault(
                            &format!("{list}[{i}]"),
                            "bad-value",
                            "an entry is an integer within the array's width",
                        );
                    }
                }
            }
            ValueKind::FromCall => {
                let Some(m) = self.obj(at, v, &["from_call", "paths"], &[]) else {
                    return;
                };
                self.call_origin(&join(at, "from_call"), &m["from_call"]);
            }
            ValueKind::Address => {
                if let Some(m) = self.obj(at, v, &["address", "paths"], &[]) {
                    self.string_if(at, m, "address", Shape::Address);
                }
            }
        }
    }

    /// `decoded`, present exactly where ioccom.h's rule decodes the command, and as it decodes it.
    fn decoded(&mut self, at: &str, m: &Map<String, Value>) {
        let command = address_of(m.get("value")).and_then(atlas_shared::ioccom::decode);
        match (command, m.get("decoded")) {
            (None, None) => {}
            (Some(c), Some(d)) => {
                let want = serde_json::json!({
                    "direction": crate::schema::direction_name(c.direction),
                    "size": c.length,
                    "group": format!("{:#04x}", c.group),
                    "number": c.number,
                });
                if *d != want {
                    self.fault(
                        &join(at, "decoded"),
                        "contradiction",
                        format!("the command decodes to {want}"),
                    );
                }
            }
            (Some(_), None) => self.fault(
                &join(at, "decoded"),
                "missing-key",
                "a command ioccom.h's rule decodes is written decoded",
            ),
            (None, Some(_)) => self.fault(
                &join(at, "decoded"),
                "bad-value",
                "decoded only where ioccom.h's rule decodes the command",
            ),
        }
    }

    /// A `from_call`: `{at, nid, library?, name?}`, `{at, target}` or `{at, indirect: true}`.
    fn call_origin(&mut self, at: &str, v: &Value) {
        let Some(m) = v.as_object() else {
            self.fault(at, "bad-value", "a from_call is an object");
            return;
        };
        if m.contains_key("nid") {
            if let Some(m) = self.obj(at, v, &["at", "nid"], &["library", "name"]) {
                self.string_if(at, m, "nid", Shape::Any);
                self.string_if(at, m, "library", Shape::Any);
                self.string_if(at, m, "name", Shape::OneOf(WATCHED_NAMES));
            }
        } else if m.contains_key("target") {
            if let Some(m) = self.obj(at, v, &["at", "target"], &[]) {
                self.string_if(at, m, "target", Shape::Address);
            }
        } else if let Some(m) = self.obj(at, v, &["at", "indirect"], &[]) {
            if m["indirect"] != Value::Bool(true) {
                self.fault(&join(at, "indirect"), "bad-value", "indirect is true");
            }
        }
        self.string_if(at, m, "at", Shape::Address);
    }

    /// A `callee`: `{name, nid, library?}`, `name` one of [`WATCHED_NAMES`].
    fn callee(&mut self, at: &str, v: Option<&Value>) {
        let Some(v) = v else { return };
        let Some(m) = self.obj(at, v, &["name", "nid"], &["library"]) else {
            return;
        };
        if !m["name"]
            .as_str()
            .is_some_and(|n| WATCHED_NAMES.contains(&n))
        {
            self.fault(
                &join(at, "name"),
                "bad-callee",
                "the callee is a function of the watched table",
            );
        }
        self.string_if(at, m, "nid", Shape::Any);
        self.string_if(at, m, "library", Shape::Any);
    }

    /// A `not_read` entry of `calls` (with its `callee`) or `syscalls`: `reason` of
    /// [`SITE_NOT_READ`], `limit` with `too-many-paths` alone, `about` with `undecodable` and
    /// `indirect-jump` alone.
    fn site_not_read(&mut self, at: &str, e: &Value, callee: bool) -> Option<u64> {
        let required: &[&str] = if callee {
            &["at", "callee", "reason"]
        } else {
            &["at", "reason"]
        };
        let e = self.obj(at, e, required, &["limit", "about"])?;
        self.string_if(at, e, "at", Shape::Address);
        if callee {
            self.callee(&join(at, "callee"), e.get("callee"));
        }
        self.string_if(at, e, "reason", Shape::OneOf(SITE_NOT_READ));
        let reason = e["reason"].as_str().unwrap_or_default();
        if (reason == "too-many-paths") != e.contains_key("limit") {
            self.fault(
                &join(at, "limit"),
                "bad-reason",
                "too-many-paths names its limit, and only it",
            );
        }
        if e.contains_key("limit") {
            self.integer(&join(at, "limit"), e.get("limit"), 0);
        }
        let about = matches!(reason, "undecodable" | "indirect-jump");
        if about != e.contains_key("about") {
            self.fault(
                &join(at, "about"),
                "bad-reason",
                "undecodable and indirect-jump name what they are about, and only they",
            );
        }
        self.string_if(at, e, "about", Shape::Address);
        address_of(e.get("at"))
    }

    /// Entries ascending by their `at`, each once.
    fn ascending(&mut self, at: &str, previous: &mut Option<u64>, a: Option<u64>, what: &str) {
        if a.is_some() && a <= *previous {
            self.fault(
                at,
                "bad-order",
                format!("{what} ascend by address, each once"),
            );
        }
        *previous = a.or(*previous);
    }

    fn kernel_calls(&mut self, at: &str, value: &Value) {
        let Some(s) = self.section(at, value, &["found", "not_read"]) else {
            return;
        };
        let mut read = BTreeSet::new();
        let base = join(at, "found");
        let mut previous = None;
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
                &["at", "class", "function", "callee", "paths", "arguments"],
                &["nids"],
            ) else {
                continue;
            };
            self.nids(&here, e);
            self.string_if(&here, e, "at", Shape::Address);
            self.string_if(&here, e, "function", Shape::Address);
            if !e["class"]
                .as_str()
                .is_some_and(|c| SITE_CLASSES.contains(&c))
            {
                self.fault(
                    &join(&here, "class"),
                    "bad-class",
                    format!("a site's class is one of {}", SITE_CLASSES.join(", ")),
                );
            }
            self.callee(&join(&here, "callee"), e.get("callee"));
            let paths = self.site_paths(&here, e);
            let a = address_of(e.get("at"));
            self.ascending(&here, &mut previous, a, "sites");
            read.extend(a);
            let args = join(&here, "arguments");
            let mut last = None;
            for (j, p) in self
                .array(&args, e.get("arguments"), true)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let here = format!("{args}[{j}]");
                let Some(p) = self.obj(
                    &here,
                    p,
                    &["position", "reading", "values", "not_established"],
                    &[],
                ) else {
                    continue;
                };
                let position = p["position"].as_u64().filter(|n| *n <= POSITION_MAX);
                if position.is_none() || position <= last {
                    self.fault(
                        &join(&here, "position"),
                        "bad-position",
                        format!("positions 0 to {POSITION_MAX}, ascending, each once"),
                    );
                }
                last = position.or(last);
                let reading = p["reading"].as_str().unwrap_or_default();
                if !READINGS.contains(&reading) {
                    self.fault(
                        &join(&here, "reading"),
                        "bad-reading",
                        format!("a reading is one of {}", READINGS.join(", ")),
                    );
                    continue;
                }
                let at_v = join(&here, "values");
                let (values, a) = self.counted(&at_v, p.get("values"));
                for (k, v) in values.into_iter().enumerate() {
                    self.call_value(&format!("{at_v}[{k}]"), v, reading);
                }
                let at_n = join(&here, "not_established");
                let (reasons, b) = self.counted(&at_n, p.get("not_established"));
                for (k, r) in reasons.into_iter().enumerate() {
                    let indexed = reading == "int-array";
                    self.unread_reason(&format!("{at_n}[{k}]"), r, CALL_REASONS, indexed);
                }
                self.sums_to(&here, a, b, paths);
            }
        }
        let base = join(at, "not_read");
        let mut previous = None;
        for (i, e) in self
            .array(&base, s.get("not_read"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let a = self.site_not_read(&here, e, true);
            self.ascending(&here, &mut previous, a, "sites");
            if a.is_some_and(|a| read.contains(&a)) {
                self.fault(&here, "bad-twice", "a site is read or not read, never both");
            }
        }
    }

    fn kernel_syscalls(&mut self, at: &str, value: &Value) {
        let Some(s) = self.section(at, value, &["found", "not_read"]) else {
            return;
        };
        let mut read = BTreeSet::new();
        let base = join(at, "found");
        let mut previous = None;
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
                &["at", "function", "paths", "values", "not_established"],
                &["nids"],
            ) else {
                continue;
            };
            self.nids(&here, e);
            self.string_if(&here, e, "at", Shape::Address);
            self.string_if(&here, e, "function", Shape::Address);
            let paths = self.site_paths(&here, e);
            let a = address_of(e.get("at"));
            self.ascending(&here, &mut previous, a, "syscalls");
            read.extend(a);
            let at_v = join(&here, "values");
            let (values, sum_a) = self.counted(&at_v, e.get("values"));
            for (k, v) in values.into_iter().enumerate() {
                let here = format!("{at_v}[{k}]");
                if let Some(v) = self.obj(&here, v, &["nr", "paths"], &[]) {
                    self.syscall_number(&join(&here, "nr"), v.get("nr"));
                }
            }
            let at_n = join(&here, "not_established");
            let (reasons, sum_b) = self.counted(&at_n, e.get("not_established"));
            for (k, r) in reasons.into_iter().enumerate() {
                self.unread_reason(&format!("{at_n}[{k}]"), r, SYSCALL_REASONS, false);
            }
            self.sums_to(&here, sum_a, sum_b, paths);
        }
        let base = join(at, "not_read");
        let mut previous = None;
        for (i, e) in self
            .array(&base, s.get("not_read"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let a = self.site_not_read(&here, e, false);
            self.ascending(&here, &mut previous, a, "syscalls");
            if a.is_some_and(|a| read.contains(&a)) {
                self.fault(
                    &here,
                    "bad-twice",
                    "a syscall is read or not read, never both",
                );
            }
        }
    }

    fn kernel_strings(&mut self, at: &str, value: &Value) {
        let Some(s) = self.section(at, value, &["prefixes", "found"]) else {
            return;
        };
        let base = join(at, "prefixes");
        let mut prefixes: Vec<&str> = Vec::new();
        for (i, p) in self
            .array(&base, s.get("prefixes"), true)
            .into_iter()
            .flatten()
            .enumerate()
        {
            self.string(&format!("{base}[{i}]"), p, Shape::Any);
            if let Some(p) = p.as_str() {
                if prefixes.last().is_some_and(|l| *l >= p) {
                    self.fault(
                        &format!("{base}[{i}]"),
                        "bad-order",
                        "prefixes ascend, each once",
                    );
                }
                prefixes.push(p);
            }
        }
        let base = join(at, "found");
        let mut previous = None;
        for (i, e) in self
            .array(&base, s.get("found"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{base}[{i}]");
            let Some(e) = self.obj(&here, e, &["address", "text", "refs"], &[]) else {
                continue;
            };
            self.string_if(&here, e, "address", Shape::Address);
            let a = address_of(e.get("address"));
            self.ascending(&here, &mut previous, a, "strings");
            match e["text"].as_str() {
                Some(t) if is_text(t) => {
                    if !prefixes.iter().any(|p| t.starts_with(p)) {
                        self.fault(
                            &join(&here, "text"),
                            "bad-prefix",
                            "a listed string starts with one of the prefixes",
                        );
                    }
                }
                _ => self.fault(
                    &join(&here, "text"),
                    "bad-value",
                    format!("printable ASCII of 1 to {STRING_MAX} bytes"),
                ),
            }
            let refs = join(&here, "refs");
            let mut last = None;
            for (j, r) in self
                .array(&refs, e.get("refs"), false)
                .into_iter()
                .flatten()
                .enumerate()
            {
                let here = format!("{refs}[{j}]");
                let Some(r) = self.obj(&here, r, &["at", "kind"], &[]) else {
                    continue;
                };
                self.string_if(&here, r, "at", Shape::Address);
                if !r["kind"].as_str().is_some_and(|k| REF_KINDS.contains(&k)) {
                    self.fault(
                        &join(&here, "kind"),
                        "bad-kind",
                        "a reference is code or data",
                    );
                }
                let a = address_of(r.get("at"));
                self.ascending(&here, &mut last, a, "references");
            }
        }
    }
}
