// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Reject a `measured/<lib>.json` that is not what `docs/measured-schema.md` says. ps4-abi ABI-2, ported in
//! ps4-abi ABI-12.
//!
//! Strict on purpose: every key it does not know is a rejection, because that is the only way a
//! schema can forbid anything. It works over an untyped JSON value rather than through serde's
//! `deny_unknown_fields`, because serde stops at the first fault and a reader wants every fault in
//! one run, each with a code a test can match.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub mod hardware;

// --- the parts, a module each --------------------------------------------------------------------

mod corpus;
mod file;
mod function;
mod gates;
mod identity;
mod kernel;
mod kernel_calls;
mod reach;
mod structure;
mod values;
pub use corpus::*;
pub use identity::{
    check_classes, check_classes_file, check_identity, check_identity_file, check_identity_files,
    check_identity_root,
};
pub use kernel::{check_image, check_kernel, ARGUMENTS, NOT_READ, SYSCALL_LIMIT};
pub use kernel_calls::{
    order, READINGS, REASONS, REF_KINDS, SITE_CLASSES, SITE_NOT_READ, STATE_LIMIT, STRING_MAX,
    WATCHED_NAMES,
};
pub use reach::check_reach_file;

/// The versions this validator knows. A file naming any other is rejected, not read hopefully.
pub const VERSIONS: &[&str] = &[crate::schema::MEASURED];

const ACCESSES: &[&str] = &["read", "write", "execute"];
const EVIDENCE: &[&str] = &["observed", "static"];
/// A structure's two extents (ps4-abi ABI-151): how far the call wrote, and how far any access reached.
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

/// Every fault in the file at `path`, or in the measurement a library's (or a corpus's) directory
/// holds (decision-26): its files assembled and held as one document, a kind's file held with the
/// others of its directory; an image's `kernel.json`, or its directory, read back and held as an
/// image's (ATL-88 stage 2); an identity file, a library's, an image's or a platform's class file,
/// read back and held on its own (decision-31; the files of a platform held to one another are
/// [`check_identity_root`]'s), a directory's other files read without it; a library's reach file
/// the same way, but its directory's faults hold the file's too (atl-107.87). Empty means valid.
/// `under_measured` defaults to whether the path lies inside a directory called `measured`.
pub fn check_file(path: &Path, under_measured: Option<bool>) -> Vec<Fault> {
    let mut faults = check_path(path, under_measured);
    let reach = crate::layout::file(path, crate::reach::KIND);
    if reach.is_file() {
        faults.extend(check_reach_at(&reach));
    }
    faults
}

/// The reach file at `path`, on its own.
fn check_reach_at(path: &Path) -> Vec<Fault> {
    match crate::reach::read(path) {
        Ok(doc) => check_reach_file(&doc),
        Err(e) => vec![fault("", "bad-files", e)],
    }
}

fn check_path(path: &Path, under_measured: Option<bool>) -> Vec<Fault> {
    let under_measured = under_measured.unwrap_or_else(|| is_under_measured(path));
    let file = path
        .is_file()
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok());
    if file.as_ref().is_some_and(crate::reach::is_reach_file) {
        return check_reach_at(path);
    }
    if file.is_some_and(|d| crate::identity::is_identity_file(&d)) {
        return match crate::identity::read(path) {
            Ok(doc) if doc["schema"].as_str() == Some(crate::identity::CLASSES_SCHEMA) => {
                check_classes_file(&doc)
            }
            Ok(doc) => check_identity_file(&doc),
            Err(e) => vec![fault("", "bad-files", e)],
        };
    }
    let image_file = if path.is_dir() {
        crate::layout::file(path, crate::image_kernel::KIND)
    } else {
        path.to_path_buf()
    };
    let is_image = std::fs::read_to_string(&image_file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|d| d["schema"].as_str() == Some(crate::image_kernel::FILE_SCHEMA));
    if let Some(dir) = image_file.parent().filter(|_| is_image) {
        return match crate::image_kernel::read(dir) {
            Ok(doc) => check_image(&doc),
            Err(e) => vec![fault("", "bad-files", e)],
        };
    }
    let kind_file = path.is_file()
        && std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|d| d["schema"].as_str().map(str::to_string))
            .is_some_and(|s| crate::layout::Family::of_file_schema(&s).is_some());
    let dir = if kind_file { path.parent() } else { Some(path) };
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        return match crate::layout::read_any(dir) {
            Ok(doc)
                if crate::schema::accepts(
                    doc["schema"].as_str().unwrap_or(""),
                    crate::schema::CALLERS,
                ) =>
            {
                check_corpus(&doc)
            }
            Ok(doc) => check_value(&doc, under_measured),
            Err(e) => vec![fault("", "bad-files", e)],
        };
    }
    let doc = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
    {
        Ok(doc) => doc,
        Err(e) => return vec![fault("", "unreadable", e)],
    };
    let schema = doc.get("schema").and_then(Value::as_str).unwrap_or("");
    if crate::schema::accepts(schema, crate::schema::HARDWARE) {
        return hardware::validate_file(&doc, path);
    }
    if crate::schema::accepts(schema, crate::schema::CALLERS) {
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
    if !version.and_then(Value::as_str).is_some_and(|v| {
        VERSIONS
            .iter()
            .any(|known| crate::schema::accepts(v, known))
    }) {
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

/// A call site's id, `<image>:fn_<hex>:0x<hex>`: since ps4-abi ABI-96 the only place its image, the function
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
    /// A raw 32-bit SDK value: `0x` and eight lowercase hex digits (ps4-abi decision-29 §5).
    Sdk,
    OneOf(&'static [&'static str]),
}

/// An SDK value as every file here writes one (ps4-abi decision-29 §5): `0x` and eight lower-case hex
/// digits, the raw 32-bit word. No rule from it to an SDK's version string is claimed. The one
/// definition: the console runs (`hardware`) and the validator both read it (ps4-abi ABI-128).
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

    /// `ioctl_fields` (ps4-abi ABI-144): each field inside the structure its command's length gives, and the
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

    /// The caller images whose relocations were incomplete, and what the sweep did (ps4-abi ABI-95).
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
}
