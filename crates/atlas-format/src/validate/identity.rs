// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same code across images (decision-31's `identity` kind, [`crate::identity`]): relations
//! between functions, never a fingerprint; the levels and what keeps a member from the level
//! above; the functions under the floor counted, never listed. Closed keys throughout.

use super::kernel::address;
use super::*;
use crate::identity::{self, LEVELS, SHORT_BUCKETS, TARGETS};

/// The only keys whose value may be 64 hex digits: the image's `sha256` (and, in a file's
/// envelope, its `digest`). Any other such value is a fingerprint, which the kind never writes.
const DIGEST_KEYS: &[&str] = &["sha256"];

/// Every fault of an identity record (a file's `identity`). Empty: valid.
pub fn check_identity(value: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: true,
        faults: Vec::new(),
    };
    c.identity(identity::KIND, value);
    c.faults
}

/// Every fault of an identity file read back ([`crate::identity::assemble`]): `schema`, a
/// `library` or an `image` (its directory's name: the record's image, or, where two images of the
/// firmware share that name, its path below the firmware's directory ending in it), and the
/// `identity` record. Empty: valid.
pub fn check_identity_file(doc: &Value) -> Vec<Fault> {
    let mut c = Checker {
        under_measured: true,
        faults: Vec::new(),
    };
    let Some(map) = c.obj("", doc, &["schema", identity::KIND], &["library", "image"]) else {
        return c.faults;
    };
    if map["schema"].as_str() != Some(identity::SCHEMA) {
        c.fault(
            "schema",
            "bad-schema-version",
            format!("not {}", identity::SCHEMA),
        );
        return c.faults;
    }
    match (map.get("library"), map.get("image")) {
        (Some(_), None) => c.string_if("", map, "library", Shape::Any),
        (None, Some(_)) => c.string_if("", map, "image", Shape::Any),
        _ => c.fault(
            "",
            "bad-value",
            "an identity file is a library's or an image's: one of library and image",
        ),
    }
    c.identity(identity::KIND, &map[identity::KIND]);
    if let (Some(dir), Some(name)) = (
        map.get("image").and_then(Value::as_str),
        map[identity::KIND]["image"].as_str(),
    ) {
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

impl Checker {
    fn identity(&mut self, at: &str, value: &Value) {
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
            &[],
        ) else {
            return;
        };
        for key in ["image", "method", "assumes", "task"] {
            self.string_if(at, r, key, Shape::Any);
        }
        self.string_if(at, r, "sha256", Shape::Hex64);
        self.no_fingerprint(at, value);
        let image = r["image"].as_str().unwrap_or_default();
        let base = join(at, "functions");
        let functions = self.array(&base, r.get("functions"), false);
        let mut previous = None;
        for (i, f) in functions.into_iter().flatten().enumerate() {
            let here = format!("{base}[{i}]");
            let start = address(&f["start"]);
            if start.is_some() && start <= previous {
                self.fault(&here, "bad-order", "functions ascend by start, each once");
            }
            previous = start.or(previous);
            self.identity_function(&here, f, image);
        }
        self.identity_counts(&join(at, "counts"), &r["counts"], functions.map(Vec::len));
    }

    /// No value of 64 hex digits but at [`DIGEST_KEYS`]: the masked body's digest stays in memory
    /// and in the local cache (decision-31 Q1).
    fn no_fingerprint(&mut self, at: &str, value: &Value) {
        match value {
            Value::Object(map) => {
                for (k, v) in map {
                    let here = join(at, k);
                    if is_hex64(k) {
                        self.fault(&here, "fingerprint", "a key of 64 hex digits");
                    }
                    if v.is_string() && DIGEST_KEYS.contains(&k.as_str()) {
                        continue;
                    }
                    self.no_fingerprint(&here, v);
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    self.no_fingerprint(&format!("{at}[{i}]"), v);
                }
            }
            Value::String(s) if is_hex64(s) => self.fault(
                at,
                "fingerprint",
                "a value of 64 hex digits: the identity kind writes relations, never a body's digest",
            ),
            _ => {}
        }
    }

    fn identity_function(&mut self, at: &str, value: &Value, image: &str) {
        let Some(f) = self.obj(
            at,
            value,
            &["start", "end", "instructions", "exported", "same"],
            &["jump_only", "classes"],
        ) else {
            return;
        };
        self.string_if(at, f, "start", Shape::Address);
        self.string_if(at, f, "end", Shape::Address);
        self.integer(&join(at, "instructions"), f.get("instructions"), 1);
        let (start, end) = (address(&f["start"]), address(&f["end"]));
        let length = match (start, end) {
            (Some(s), Some(e)) if e > s => Some(e - s),
            (Some(_), Some(_)) => {
                self.fault(
                    &join(at, "end"),
                    "bad-value",
                    "an extent ends after it starts",
                );
                None
            }
            _ => None,
        };
        // The NIDs exported at the start.
        let exported = join(at, "exported");
        if let Some(list) = self.array(&exported, f.get("exported"), false) {
            for (i, n) in list.iter().enumerate() {
                self.string(&format!("{exported}[{i}]"), n, Shape::Any);
            }
            let names: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
            if names.windows(2).any(|w| w[0] >= w[1]) {
                self.fault(&exported, "bad-order", "NIDs ascend, each once");
            }
        }
        if let Some(j) = f.get("jump_only") {
            let here = join(at, "jump_only");
            if let Some(kind) = self.target(&here, j) {
                if !["function", "export", "import"].contains(&kind) {
                    self.fault(
                        &here,
                        "bad-value",
                        format!("a jump goes to a function, an export or an import, not {kind}"),
                    );
                }
            }
        }
        let base = join(at, "same");
        let same = self.array(&base, f.get("same"), false);
        let listed_same = same.is_some_and(|s| !s.is_empty());
        if !listed_same && f.get("jump_only").is_none() {
            self.fault(
                at,
                "bad-value",
                "a function with neither same nor jump_only is not listed",
            );
        }
        if listed_same {
            let instructions = f["instructions"].as_u64().unwrap_or(0);
            if length.is_some_and(|l| !identity::at_floor(l, instructions)) {
                self.fault(
                    at,
                    "below-floor",
                    format!(
                        "a function under {} bytes or {} instructions is counted, never matched",
                        identity::MIN_BYTES,
                        identity::MIN_INSTRUCTIONS
                    ),
                );
            }
        }
        let own = (image, start);
        let mut previous: Option<(usize, String, u64)> = None;
        let mut sets = BTreeSet::new();
        for (i, s) in same.into_iter().flatten().enumerate() {
            let here = format!("{base}[{i}]");
            let Some(key) = self.identity_same(&here, s, length) else {
                continue;
            };
            if own.0 == key.1 && own.1 == Some(key.2) {
                self.fault(
                    &here,
                    "bad-value",
                    "a function is not listed as the same as itself",
                );
            }
            if previous.as_ref().is_some_and(|p| *p >= key) {
                self.fault(
                    &here,
                    "bad-order",
                    "same ascends by level, then image, then address, each once",
                );
            }
            previous = Some(key);
            let set: BTreeSet<&str> = s["nids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n["nid"].as_str())
                .collect();
            if !set.is_empty() {
                sets.insert(set);
            }
        }
        match (listed_same, f.get("classes")) {
            (true, None) => self.fault(
                &join(at, "classes"),
                "missing-key",
                "classes is written where same is not empty",
            ),
            (false, Some(_)) => self.fault(
                &join(at, "classes"),
                "unknown-key",
                "classes is written only where same is not empty",
            ),
            (true, Some(n)) => {
                self.integer(&join(at, "classes"), Some(n), 0);
                if n.as_u64().is_some_and(|n| n != sets.len() as u64) {
                    self.fault(
                        &join(at, "classes"),
                        "contradiction",
                        format!("same names {} distinct NID sets", sets.len()),
                    );
                }
            }
            (false, None) => {}
        }
    }

    /// A member of `same`; its key of order (level, image, address) where it reads.
    fn identity_same(
        &mut self,
        at: &str,
        value: &Value,
        length: Option<u64>,
    ) -> Option<(usize, String, u64)> {
        let s = self.obj(at, value, &["image", "at", "nids", "level", "differs"], &[])?;
        self.string_if(at, s, "image", Shape::Any);
        self.string_if(at, s, "at", Shape::Address);
        self.string_if(at, s, "level", Shape::OneOf(LEVELS));
        let nids = join(at, "nids");
        let mut previous: Option<(String, String)> = None;
        for (i, n) in self
            .array(&nids, s.get("nids"), false)
            .into_iter()
            .flatten()
            .enumerate()
        {
            let here = format!("{nids}[{i}]");
            let Some(n) = self.obj(&here, n, &["nid", "library"], &[]) else {
                continue;
            };
            self.string_if(&here, n, "nid", Shape::Any);
            self.string_if(&here, n, "library", Shape::Any);
            let key = (
                n["nid"].as_str().unwrap_or_default().to_string(),
                n["library"].as_str().unwrap_or_default().to_string(),
            );
            if previous.as_ref().is_some_and(|p| *p >= key) {
                self.fault(
                    &here,
                    "bad-order",
                    "NIDs ascend, then their library, each once",
                );
            }
            previous = Some(key);
        }
        let level = s["level"].as_str().and_then(identity::Level::of);
        let base = join(at, "differs");
        let differs = self.array(&base, s.get("differs"), false);
        let mut previous = None;
        let mut named = false;
        for (i, d) in differs.into_iter().flatten().enumerate() {
            let here = format!("{base}[{i}]");
            let Some(d) = self.obj(&here, d, &["offset", "here", "there"], &[]) else {
                continue;
            };
            self.string_if(&here, d, "offset", Shape::Address);
            let offset = address(&d["offset"]);
            if offset.is_some() && offset <= previous {
                self.fault(
                    &here,
                    "bad-order",
                    "differences ascend by offset, each once",
                );
            }
            previous = offset.or(previous);
            if let (Some(o), Some(l)) = (offset, length) {
                if o >= l {
                    self.fault(
                        &join(&here, "offset"),
                        "bad-value",
                        "an offset inside the function",
                    );
                }
            }
            let a = self.target(&join(&here, "here"), &d["here"]);
            let b = self.target(&join(&here, "there"), &d["there"]);
            let is_named = |k: Option<&str>| matches!(k, Some("import" | "export"));
            if is_named(a) || is_named(b) {
                named = true;
            }
            let both: Option<(identity::Target, identity::Target)> =
                serde_json::from_value(serde_json::json!([d["here"], d["there"]])).ok();
            if both.is_some_and(|(h, t)| h.names_the_same(&t)) {
                self.fault(
                    &here,
                    "contradiction",
                    "both sides name the same import or export: no difference",
                );
            }
        }
        let count = differs.map_or(0, Vec::len);
        match level {
            Some(identity::Level::Identical) if count > 0 => self.fault(
                &base,
                "contradiction",
                "an identical member differs nowhere",
            ),
            Some(identity::Level::SameReferences | identity::Level::SameInstructions)
                if count == 0 =>
            {
                self.fault(
                    &base,
                    "contradiction",
                    "a member below identical lists what keeps it from the level above",
                )
            }
            Some(identity::Level::SameReferences) if named => self.fault(
                &base,
                "contradiction",
                "at same-references every import and export is named the same: none differs",
            ),
            Some(identity::Level::SameInstructions) if count > 0 && !named => self.fault(
                &base,
                "contradiction",
                "at same-instructions an import or an export differs; none listed does",
            ),
            _ => {}
        }
        Some((
            LEVELS
                .iter()
                .position(|l| Some(*l) == s["level"].as_str())?,
            s["image"].as_str()?.to_string(),
            address(&s["at"])?,
        ))
    }

    /// A [`identity::Target`]: one key of [`TARGETS`]; its kind where it reads.
    fn target(&mut self, at: &str, value: &Value) -> Option<&'static str> {
        let map = match value.as_object() {
            Some(m) if m.len() == 1 => m,
            _ => {
                self.fault(
                    at,
                    "bad-type",
                    format!("a target is an object of one of {}", TARGETS.join(", ")),
                );
                return None;
            }
        };
        let (kind, inner) = map.iter().next()?;
        let Some(kind) = TARGETS.iter().copied().find(|t| t == kind) else {
            self.fault(
                &join(at, kind),
                "unknown-key",
                format!("a target is one of {}", TARGETS.join(", ")),
            );
            return None;
        };
        let here = join(at, kind);
        match kind {
            "import" => {
                let i = self.obj(&here, inner, &["nid"], &["library"])?;
                self.string_if(&here, i, "nid", Shape::Any);
                self.string_if(&here, i, "library", Shape::Any);
            }
            "export" => {
                let e = self.obj(&here, inner, &["nids", "address"], &[])?;
                self.string_if(&here, e, "address", Shape::Address);
                self.nids(&here, e);
            }
            _ => self.string(&here, inner, Shape::Address),
        }
        Some(kind)
    }

    fn identity_counts(&mut self, at: &str, value: &Value, listed: Option<usize>) {
        let Some(c) = self.obj(
            at,
            value,
            &[
                "functions",
                "read",
                "invalid",
                "short",
                "short_by_length",
                "no_extent_exports",
                "listed",
            ],
            &[],
        ) else {
            return;
        };
        for key in [
            "functions",
            "read",
            "invalid",
            "short",
            "no_extent_exports",
            "listed",
        ] {
            self.integer(&join(at, key), c.get(key), 0);
        }
        let n = |k: &str| c[k].as_u64();
        if let (Some(f), Some(r), Some(i)) = (n("functions"), n("read"), n("invalid")) {
            if r + i != f {
                self.fault(
                    at,
                    "contradiction",
                    format!("{r} read and {i} invalid of {f} functions"),
                );
            }
        }
        if let (Some(s), Some(r)) = (n("short"), n("read")) {
            if s > r {
                self.fault(
                    &join(at, "short"),
                    "contradiction",
                    "the short are of the functions read",
                );
            }
        }
        let by = join(at, "short_by_length");
        if let Some(buckets) = self.obj(&by, &c["short_by_length"], SHORT_BUCKETS, &[]) {
            let mut sum = 0;
            for key in SHORT_BUCKETS {
                self.integer(&join(&by, key), buckets.get(*key), 0);
                sum += buckets[*key].as_u64().unwrap_or(0);
            }
            if n("short").is_some_and(|s| s != sum) {
                self.fault(
                    &by,
                    "contradiction",
                    format!("the buckets hold {sum}, not short's {}", c["short"]),
                );
            }
        }
        if let (Some(l), Some(len)) = (n("listed"), listed) {
            if l != len as u64 {
                self.fault(
                    &join(at, "listed"),
                    "contradiction",
                    format!("{len} functions are listed"),
                );
            }
        }
    }
}
