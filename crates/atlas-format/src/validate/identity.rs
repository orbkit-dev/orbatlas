// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same code across images (decision-31's `identity` kind, layout (e), [`crate::identity`]):
//! relations between functions, never a fingerprint. An image's file: each function's class, its
//! level and what keeps it from the level above against the class's first member, the functions
//! under the floor counted, never listed. The class file: each class once, its first member an
//! export, its members by level, in order. And the files of one platform held to one another
//! ([`check_identity_files`]): every class a function names is there and holds it at the level it
//! says, and every member of a class is listed by its own image's file at that level. Closed keys
//! throughout.

use std::collections::BTreeMap;
use std::path::Path;

use super::kernel::address;
use super::*;
use crate::identity::{self, ALL_LEVELS, LEVELS, SHORT_BUCKETS, TARGETS};

/// The only keys whose value may be 64 hex digits: the image's `sha256` (and, in a file's
/// envelope, its `digest`). Any other such value is a fingerprint, which the kind never writes.
const DIGEST_KEYS: &[&str] = &["sha256"];

/// Every fault of an identity record (an image's or a library's file's `identity`). Empty: valid.
pub fn check_identity(value: &Value) -> Vec<Fault> {
    let mut c = checker();
    c.identity(identity::KIND, value);
    c.faults
}

/// Every fault of the class file's record (its `identity`). Empty: valid.
pub fn check_classes(value: &Value) -> Vec<Fault> {
    let mut c = checker();
    c.classes(identity::KIND, value);
    c.faults
}

fn checker() -> Checker {
    Checker {
        under_measured: true,
        faults: Vec::new(),
    }
}

/// Every fault of an identity file read back ([`crate::identity::assemble`]): `schema`, a
/// `library` or an `image` (its directory's name: the record's image, or, where two images of the
/// firmware share that name, its path below the firmware's directory ending in it), and the
/// `identity` record. The class file is [`check_classes_file`]'s. Empty: valid.
pub fn check_identity_file(doc: &Value) -> Vec<Fault> {
    let mut c = checker();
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

/// Every fault of the class file read back ([`crate::identity::assemble`]): `schema`, the
/// `platform` (the record's) and the `identity` record. Empty: valid.
pub fn check_classes_file(doc: &Value) -> Vec<Fault> {
    let mut c = checker();
    let Some(map) = c.obj("", doc, &["schema", "platform", identity::KIND], &[]) else {
        return c.faults;
    };
    if map["schema"].as_str() != Some(identity::CLASSES_SCHEMA) {
        c.fault(
            "schema",
            "bad-schema-version",
            format!("not {}", identity::CLASSES_SCHEMA),
        );
        return c.faults;
    }
    c.string_if(
        "",
        map,
        "platform",
        Shape::OneOf(atlas_shared::platforms::PLATFORMS),
    );
    c.classes(identity::KIND, &map[identity::KIND]);
    if map["platform"] != map[identity::KIND]["platform"] {
        c.fault(
            "platform",
            "bad-value",
            "the file names another platform than its record",
        );
    }
    c.faults
}

/// What a file's function says of its class: the class, its level against the first member
/// (identical where none is written; none outside a class), and its exported NIDs.
type Listed<'a> = (Option<u64>, Option<identity::Level>, BTreeSet<&'a str>);

/// Every fault of a platform's identity files held together: `classes`, the class file read back,
/// and `files`, each image's or library's file read back by where it is; each file's own faults,
/// prefixed by where it is, and:
///
/// - two files of one image (two libraries measured from it) hold the same record;
/// - every class a function names is in the class file, and holds the function (its image and
///   start) at the level the function says: as its first member where it says none, else at it;
/// - every member of a class is listed by its own image's file at its address, naming the class,
///   at the level the class says, exported under the NIDs the class says.
///
/// Empty: valid.
pub fn check_identity_files(classes: &Value, files: &[(String, Value)]) -> Vec<Fault> {
    let prefixed = |at: &str, faults: Vec<Fault>| -> Vec<Fault> {
        faults
            .into_iter()
            .map(|f| Fault {
                at: if f.at.is_empty() {
                    at.to_string()
                } else {
                    format!("{at}: {}", f.at)
                },
                ..f
            })
            .collect()
    };
    let mut out = prefixed("classes", check_classes_file(classes));
    // Each image's record, by the image it names, and the file it was first read from.
    let mut by_image: BTreeMap<&str, (&str, &Value)> = BTreeMap::new();
    for (at, doc) in files {
        out.extend(prefixed(at, check_identity_file(doc)));
        let record = &doc[identity::KIND];
        let Some(image) = record["image"].as_str() else {
            continue;
        };
        match by_image.get(image) {
            Some((other, r)) if *r != record => out.push(fault(
                at,
                "contradiction",
                format!("{image} is read by {other} too, which holds another record of it"),
            )),
            Some(_) => {}
            None => {
                by_image.insert(image, (at.as_str(), record));
            }
        }
    }
    let Ok(list) = identity::ClassList::of(&classes[identity::KIND]) else {
        return out;
    };
    // Where the classes hold each member: (image, start) → (class, level against the first, NIDs).
    type Held<'a> = (u64, Option<identity::Level>, &'a [String]);
    let mut held: BTreeMap<(&str, u64), Held> = BTreeMap::new();
    for class in &list.classes {
        for (m, level) in class.members() {
            let key = (m.image.as_str(), m.at.0);
            if held.insert(key, (class.id, level, &m.nids)).is_some() {
                out.push(fault(
                    &format!("classes: class {}", class.id),
                    "contradiction",
                    format!("{} {} is a member of two classes", m.image, m.at),
                ));
            }
        }
    }
    let ids: BTreeSet<u64> = list.classes.iter().map(|c| c.id).collect();
    // What each file lists of each function's class.
    let mut listed: BTreeMap<(&str, u64), Listed> = BTreeMap::new();
    for (image, (at, record)) in &by_image {
        for f in record["functions"].as_array().into_iter().flatten() {
            let Some(start) = address(&f["start"]) else {
                continue;
            };
            let class = f["class"].as_u64();
            let level = match f.get("level") {
                Some(l) => l.as_str().and_then(identity::Level::of),
                None => class.map(|_| identity::Level::Identical),
            };
            let nids = f["exported"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            listed.insert((*image, start), (class, level, nids));
            let Some(id) = class else { continue };
            let here = format!("{at}: function {start:#x}");
            if !ids.contains(&id) {
                out.push(fault(
                    &here,
                    "contradiction",
                    format!("class {id} is in no class file"),
                ));
                continue;
            }
            match held.get(&(*image, start)) {
                Some((c, says, _)) if *c == id => {
                    let first = says.is_none();
                    let says = says.unwrap_or(identity::Level::Identical);
                    if level != Some(says) {
                        out.push(fault(
                            &here,
                            "contradiction",
                            format!(
                                "class {id} holds it at {}, and it says {}",
                                says.word(),
                                level.map_or("no level", identity::Level::word)
                            ),
                        ));
                    } else if first && f.get("level").is_some() {
                        out.push(fault(
                            &here,
                            "contradiction",
                            format!("it is class {id}'s first member, which has no level"),
                        ));
                    }
                }
                _ => out.push(fault(
                    &here,
                    "contradiction",
                    format!("class {id} does not hold {image} {start:#x}"),
                )),
            }
        }
    }
    // Every member listed by its image's file.
    for ((image, at), (id, level, nids)) in &held {
        let here = format!("classes: class {id}: {image} {at:#x}");
        if !by_image.contains_key(image) {
            out.push(fault(
                &here,
                "contradiction",
                format!("{image} has no identity file"),
            ));
            continue;
        }
        let says = level.unwrap_or(identity::Level::Identical);
        match listed.get(&(*image, *at)) {
            Some((Some(c), l, exported)) if c == id => {
                if *l != Some(says) {
                    out.push(fault(
                        &here,
                        "contradiction",
                        format!(
                            "its image's file lists it at {}, and the class says {}",
                            l.map_or("no level", identity::Level::word),
                            says.word()
                        ),
                    ));
                }
                let class_nids: BTreeSet<&str> = nids.iter().map(String::as_str).collect();
                if class_nids != *exported {
                    out.push(fault(
                        &here,
                        "contradiction",
                        "its image's file exports it under other NIDs than the class says",
                    ));
                }
            }
            _ => out.push(fault(
                &here,
                "contradiction",
                "its image's file does not list it in this class",
            )),
        }
    }
    out
}

/// Every fault of the identity files of `root`, a platform's root ([`crate::identity::every`]),
/// held together ([`check_identity_files`]). A root with no identity file has none; one with image
/// files and no class file is refused.
pub fn check_identity_root(root: &Path) -> Vec<Fault> {
    let rels = identity::every(root);
    if rels.is_empty() {
        return Vec::new();
    }
    let classes_rel = format!("{}/{}.json", identity::DIR, identity::CLASSES_FILE);
    let mut classes = None;
    let mut files = Vec::new();
    let mut out = Vec::new();
    for rel in rels {
        match identity::read(&root.join(&rel)) {
            Ok(doc) if rel == classes_rel => classes = Some(doc),
            Ok(doc) => files.push((rel, doc)),
            Err(e) => out.push(fault(&rel, "bad-files", e)),
        }
    }
    match classes {
        Some(c) => out.extend(check_identity_files(&c, &files)),
        None => out.push(fault(
            &classes_rel,
            "missing-key",
            "the images' identity files name classes, and there is no class file",
        )),
    }
    out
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
            self.identity_function(&here, f);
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

    fn identity_function(&mut self, at: &str, value: &Value) {
        let Some(f) = self.obj(
            at,
            value,
            &["start", "end", "instructions", "exported"],
            &["jump_only", "class", "level", "differs"],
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
        let class = f.get("class");
        if let Some(c) = class {
            self.integer(&join(at, "class"), Some(c), 0);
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
        } else if f.get("jump_only").is_none() {
            self.fault(
                at,
                "bad-value",
                "a function in no class that is not only a jump is not listed",
            );
        }
        // Its level against the class's first member: written below identical only.
        let level = match f.get("level") {
            None => None,
            Some(_) if class.is_none() => {
                self.fault(
                    &join(at, "level"),
                    "unknown-key",
                    "a level is written only for a function of a class",
                );
                None
            }
            Some(v) => {
                self.string(&join(at, "level"), v, Shape::OneOf(&LEVELS[1..]));
                v.as_str()
                    .and_then(identity::Level::of)
                    .filter(|l| *l != identity::Level::Identical)
            }
        };
        let base = join(at, "differs");
        let differs = match f.get("differs") {
            None => None,
            Some(_) if level.is_none() => {
                self.fault(
                    &base,
                    "unknown-key",
                    "differences are written only for a function below identical",
                );
                None
            }
            Some(d) => self.array(&base, Some(d), true),
        };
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
        match level {
            Some(_) if f.get("differs").is_none() => self.fault(
                &base,
                "missing-key",
                "a function below identical lists what keeps it from the level above",
            ),
            Some(identity::Level::SameReferences) if named => self.fault(
                &base,
                "contradiction",
                "at same-references every import and export is named the same: none differs",
            ),
            Some(identity::Level::SameInstructions)
                if differs.is_some_and(|d| !d.is_empty()) && !named =>
            {
                self.fault(
                    &base,
                    "contradiction",
                    "at same-instructions an import or an export differs; none listed does",
                )
            }
            _ => {}
        }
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

    /// The class file's record: its platform, firmware and texts, its counts, and every class.
    fn classes(&mut self, at: &str, value: &Value) {
        let Some(r) = self.obj(
            at,
            value,
            &[
                "platform", "firmware", "method", "assumes", "task", "counts", "classes",
            ],
            &[],
        ) else {
            return;
        };
        self.string_if(
            at,
            r,
            "platform",
            Shape::OneOf(atlas_shared::platforms::PLATFORMS),
        );
        for key in ["firmware", "method", "assumes", "task"] {
            self.string_if(at, r, key, Shape::Any);
        }
        self.no_fingerprint(at, value);
        let base = join(at, "classes");
        let classes = self.array(&base, r.get("classes"), false);
        let mut previous: Option<(String, u64)> = None;
        let mut members = 0u64;
        for (i, c) in classes.into_iter().flatten().enumerate() {
            let here = format!("{base}[{i}]");
            if c["id"].as_u64().is_some_and(|id| id != i as u64) {
                self.fault(
                    &join(&here, "id"),
                    "bad-value",
                    format!("a class's id is its place among the classes, {i}"),
                );
            }
            let Some((first, count)) = self.class(&here, c) else {
                continue;
            };
            members += count;
            if previous.as_ref().is_some_and(|p| *p >= first) {
                self.fault(
                    &here,
                    "bad-order",
                    "classes ascend by their first member's image and address, each once",
                );
            }
            previous = Some(first);
        }
        let counts = join(at, "counts");
        if let Some(n) = self.obj(
            &counts,
            &r["counts"],
            &["images", "classes", "members"],
            &[],
        ) {
            for key in ["images", "classes", "members"] {
                self.integer(&join(&counts, key), n.get(key), 0);
            }
            if let Some(len) = classes.map(Vec::len) {
                if n["classes"].as_u64().is_some_and(|c| c != len as u64) {
                    self.fault(
                        &join(&counts, "classes"),
                        "contradiction",
                        format!("{len} classes are listed"),
                    );
                }
                if n["members"].as_u64().is_some_and(|m| m != members) {
                    self.fault(
                        &join(&counts, "members"),
                        "contradiction",
                        format!("the classes hold {members} members"),
                    );
                }
            }
        }
    }

    /// One class: its first member's key of order and how many members it holds, where it reads.
    fn class(&mut self, at: &str, value: &Value) -> Option<((String, u64), u64)> {
        let c = self.obj(
            at,
            value,
            &["id", "first", "nid_sets"],
            &["identical", "same-references", "same-instructions"],
        )?;
        self.integer(&join(at, "id"), c.get("id"), 0);
        self.integer(&join(at, "nid_sets"), c.get("nid_sets"), 1);
        let first_at = join(at, "first");
        let first = self.member(&first_at, &c["first"]);
        if first.as_ref().is_some_and(|f| f.2.is_empty()) {
            self.fault(
                &first_at,
                "bad-value",
                "a class's first member is an export: the known function the others are of",
            );
        }
        let mut seen: BTreeSet<(String, u64)> = BTreeSet::new();
        let mut sets: BTreeSet<BTreeSet<String>> = BTreeSet::new();
        let mut count = 1;
        let first_key = first.as_ref().map(|(i, a, _)| (i.clone(), *a));
        if let Some((image, address, nids)) = first {
            seen.insert((image, address));
            sets.insert(nids);
        }
        for level in ALL_LEVELS {
            let key = level.word();
            let Some(v) = c.get(key) else { continue };
            let base = join(at, key);
            let Some(list) = self.array(&base, Some(v), true) else {
                continue;
            };
            let mut previous: Option<(String, u64)> = None;
            for (i, m) in list.iter().enumerate() {
                let here = format!("{base}[{i}]");
                let Some((image, address, nids)) = self.member(&here, m) else {
                    continue;
                };
                count += 1;
                let k = (image, address);
                if previous.as_ref().is_some_and(|p| *p >= k) {
                    self.fault(&here, "bad-order", "members ascend by image and address");
                }
                if !seen.insert(k.clone()) {
                    self.fault(&here, "contradiction", "a member is in its class once");
                }
                if !nids.is_empty() {
                    if first_key.as_ref().is_some_and(|f| k < *f) {
                        self.fault(
                            &here,
                            "bad-order",
                            "the first member is the export that comes first by image and address",
                        );
                    }
                    sets.insert(nids);
                }
                previous = Some(k);
            }
        }
        if count < 2 {
            self.fault(
                at,
                "bad-value",
                "a class holds its first member and another",
            );
        }
        sets.remove(&BTreeSet::new());
        if c["nid_sets"]
            .as_u64()
            .is_some_and(|n| n != sets.len() as u64)
        {
            self.fault(
                &join(at, "nid_sets"),
                "contradiction",
                format!(
                    "the members are exported under {} distinct NID sets",
                    sets.len()
                ),
            );
        }
        first_key.map(|k| (k, count))
    }

    /// A member: its image, its start and its NIDs, where it reads.
    fn member(&mut self, at: &str, value: &Value) -> Option<(String, u64, BTreeSet<String>)> {
        let m = self.obj(at, value, &["image", "at"], &["nids"])?;
        self.string_if(at, m, "image", Shape::Any);
        self.string_if(at, m, "at", Shape::Address);
        // Its NIDs: a non-empty list of strings, ascending, each once.
        self.nids(at, m);
        let set = m
            .get("nids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
        Some((m["image"].as_str()?.to_string(), address(&m["at"])?, set))
    }
}
