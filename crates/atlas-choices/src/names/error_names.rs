// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25: an error code a function returns named by Sony's image. An entry of a function's
//! `errors` may carry the code's `name`, backed by a source of the kind `sony-name` (the assembly
//! of the person's store it is read from, its platform and firmware, the value and the enum), and
//! sources of its own that tie the code to the function (`for: ["code"]`, a reading of where it is
//! returned). The library's header writes each such name once as a `#define` of its value.
//!
//! What the file alone can check is here: the shapes, one name per value and one value per name
//! over the library, and no name the header has already or a pinned FreeBSD header `#define`s.
//! That the store's table names the value so is atlas-app's `check`, which reads the store.

use super::*;

/// decision-25: a name of an error code that names another value elsewhere in the library, a value
/// named otherwise elsewhere, or a name the header declares already.
pub const ERROR_NAME_CONFLICT: &str = "error-name-conflict";

/// An error code as a value: `0x` and 1 to 8 hex digits.
pub fn error_value(code: &str) -> Option<u32> {
    let hex = code.strip_prefix("0x")?;
    if hex.is_empty() || hex.len() > 8 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// An error code as names/ writes it: `0x` and 8 hex digits, upper case.
pub fn error_code(value: u32) -> String {
    format!("0x{value:08X}")
}

/// Whether an error's own sources back `part`.
fn backs(error: &Map<String, Value>, part: &str) -> bool {
    error
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|s| {
            s["for"]
                .as_array()
                .is_some_and(|p| p.iter().any(|p| p == part))
        })
}

/// Whether every error of `entry` is tied to the function by a source of its own, so the list
/// needs none of the entry's (decision-25).
pub(super) fn errors_backed_each(entry: &Map<String, Value>) -> bool {
    entry
        .get("errors")
        .and_then(Value::as_array)
        .is_some_and(|l| {
            !l.is_empty()
                && l.iter()
                    .all(|e| e.as_object().is_some_and(|e| backs(e, "code")))
        })
}

/// One error's name and its own sources (decision-25), as the file alone can check them: a name is
/// a C identifier of a code that is a value, and each name in Sony's image backing it is of that
/// value.
pub(super) fn check_error_name(f: &mut Faults, at: &str, error: &Map<String, Value>) {
    check_entry_sources(f, at, "error", error);
    let Some(name) = error.get("name") else {
        return;
    };
    if !name.as_str().is_some_and(is_c_identifier) {
        f.add(
            format!("{at}.name"),
            "bad-doc",
            format!("an error's name is a C identifier, its #define's; {name} is not"),
        );
    }
    let Some(value) = error
        .get("code")
        .and_then(Value::as_str)
        .and_then(error_value)
    else {
        f.add(
            at,
            "bad-doc",
            "a named error's code is its value, 0x80B80002: the header #defines the name as it",
        );
        return;
    };
    for (i, s) in items(error, "sources").iter().enumerate() {
        if s["kind"] != SONY_NAME {
            continue;
        }
        if s["value"].as_str().and_then(error_value) != Some(value) {
            f.add(
                format!("{at}.sources[{i}]"),
                "bad-source",
                format!(
                    "a name in Sony's image backs the code it is read for: its value is not {}",
                    error_code(value)
                ),
            );
        }
    }
}

/// A name in Sony's image, as a `sony-name` source records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SonyName {
    /// The assembly, as the store files it below the firmware's directory.
    pub image: String,
    pub platform: String,
    pub firmware: String,
    pub value: u32,
    /// The enum, `Sce.Vsh.Common.ErrorCode`.
    pub of: String,
    /// The id of the model that took the name (decision-25 amended 2026-12-31); `None` where a
    /// person did.
    pub model: Option<String>,
}

impl SonyName {
    /// The source names/ writes, backing an error's `name`.
    pub fn source(&self) -> Value {
        let mut source = serde_json::json!({
            "for": ["name"],
            "kind": SONY_NAME,
            "image": self.image,
            "platform": self.platform,
            "firmware": self.firmware,
            "value": error_code(self.value),
            "enum": self.of,
        });
        if let Some(model) = &self.model {
            source["model"] = model.as_str().into();
        }
        source
    }

    /// The source as names/ records it, where it is a well-formed `sony-name`.
    pub fn of_source(s: &Value) -> Option<SonyName> {
        if s["kind"] != SONY_NAME {
            return None;
        }
        let text = |k: &str| s[k].as_str().map(str::to_string);
        Some(SonyName {
            image: text("image")?,
            platform: text("platform")?,
            firmware: text("firmware")?,
            value: s["value"].as_str().and_then(error_value)?,
            of: text("enum")?,
            model: text("model"),
        })
    }
}

/// An error of a function named by Sony's image (decision-25): where it is in the file, the
/// function, the code's value, its name and the names in Sony's image that back it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedError {
    /// `functions.sceFoo.errors[0]`, as a fault about it is placed.
    pub at: String,
    pub function: String,
    pub value: u32,
    pub name: String,
    /// Each `sony-name` source of the error, in its order; the source's own place.
    pub sources: Vec<(String, SonyName)>,
}

/// Every error of `names` that carries a name and whose code is a value, in the file's order.
pub fn named_errors(names: &Map<String, Value>) -> Vec<NamedError> {
    let mut out = Vec::new();
    for entry in items(names, "functions") {
        let Some(function) = entry["function"].as_str() else {
            continue;
        };
        for (i, e) in items_of(entry, "errors").iter().enumerate() {
            let (Some(name), Some(value)) =
                (e["name"].as_str(), e["code"].as_str().and_then(error_value))
            else {
                continue;
            };
            let at = format!("functions.{function}.errors[{i}]");
            let sources = items_of(e, "sources")
                .iter()
                .enumerate()
                .filter_map(|(j, s)| Some((format!("{at}.sources[{j}]"), SonyName::of_source(s)?)))
                .collect();
            out.push(NamedError {
                at,
                function: function.to_string(),
                value,
                name: name.to_string(),
                sources,
            });
        }
    }
    out
}

/// The error names of one function's entry that a person took, by the code's value: every name but
/// one whose sources all say the model that gave it. A name no source backs counts as a person's.
pub fn persons_error_names(entry: &Value) -> BTreeMap<u32, String> {
    items_of(entry, "errors")
        .iter()
        .filter_map(|e| {
            let value = e["code"].as_str().and_then(error_value)?;
            let name = e["name"].as_str()?;
            let mut backing = items_of(e, "sources")
                .iter()
                .filter(|s| items_of(s, "for").iter().any(|p| p == "name"))
                .peekable();
            let by_a_model = backing.peek().is_some()
                && backing.all(|s| s["model"].as_str().is_some_and(|m| !m.trim().is_empty()));
            (!by_a_model).then(|| (value, name.to_string()))
        })
        .collect()
}

fn items_of<'v>(v: &'v Value, key: &str) -> &'v [Value] {
    v[key].as_array().map_or(&[], Vec::as_slice)
}

/// decision-25 over the library: one name per value and one value per name, as the header writes
/// each name once; no name the header writes already (a set, one of a set's values, a function, a
/// structure); no name a pinned FreeBSD header `#define`s (`freebsd-name`), since the header
/// stands beside FreeBSD's.
pub(super) fn check_error_names(
    f: &mut Faults,
    names: &Map<String, Value>,
    headers: &dyn HeaderMembers,
) {
    let mut taken: BTreeMap<String, String> = BTreeMap::new();
    for set in items(names, "constants") {
        if let Some(s) = set["set"].as_str() {
            taken.insert(s.to_string(), format!("the constant set {s}"));
        }
        for v in items_of(set, "values") {
            if let Some(n) = v["name"].as_str() {
                taken.insert(
                    n.to_string(),
                    format!("a value of the set {}", set["set"].as_str().unwrap_or("?")),
                );
            }
        }
    }
    for s in items(names, "structures") {
        if let Some(n) = s["structure"].as_str() {
            taken.insert(n.to_string(), format!("the structure {n}"));
        }
    }
    for e in items(names, "functions") {
        if let Some(n) = e["function"].as_str() {
            taken.insert(n.to_string(), format!("the function {n}"));
        }
    }
    let mut by_value: BTreeMap<u32, &str> = BTreeMap::new();
    let mut by_name: BTreeMap<&str, u32> = BTreeMap::new();
    let all = named_errors(names);
    for e in &all {
        let at = format!("{}.name", e.at);
        if let Some(what) = taken.get(&e.name) {
            f.add(
                &at,
                ERROR_NAME_CONFLICT,
                format!(
                    "{} is {what} in this header already: the header #defines an error's name \
                     beside it (decision-25)",
                    e.name
                ),
            );
        } else if let Some(where_) = headers.freebsd_define(&e.name) {
            f.add(
                &at,
                crate::constant_sets::FREEBSD_NAME,
                format!(
                    "{where_} #defines {}: the header writes an error's name as a #define beside \
                     FreeBSD's headers",
                    e.name
                ),
            );
        }
        match by_value.get(&e.value) {
            Some(other) if *other != e.name => f.add(
                &at,
                ERROR_NAME_CONFLICT,
                format!(
                    "{} is named {other} by another function of the library and {} here: the \
                     header #defines one name per code",
                    error_code(e.value),
                    e.name
                ),
            ),
            Some(_) => {}
            None => {
                by_value.insert(e.value, &e.name);
            }
        }
        match by_name.get(e.name.as_str()) {
            Some(other) if *other != e.value => f.add(
                &at,
                ERROR_NAME_CONFLICT,
                format!(
                    "{} names {} elsewhere in the library and {} here",
                    e.name,
                    error_code(*other),
                    error_code(e.value)
                ),
            ),
            Some(_) => {}
            None => {
                by_name.insert(&e.name, e.value);
            }
        }
    }
}
