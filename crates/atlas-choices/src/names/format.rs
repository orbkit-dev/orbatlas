// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The file format: a names file read, line by line, with the comments a person wrote kept by
//! what they are about.

use super::*;

/// A line the reader does not recognise. It names the line: a hand-written file that a reader
/// half-understood would silently drop a name or a type, and nothing downstream could tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError {
    pub line: usize,
    pub text: String,
    pub why: String,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            ":{}: cannot read {:?}: {}",
            self.line, self.text, self.why
        )
    }
}

impl std::error::Error for FormatError {}

pub(super) fn pair(text: &str) -> Result<(String, Value), String> {
    let (key, value) = text
        .split_once(": ")
        .filter(|(_, v)| !v.is_empty())
        .ok_or("expected `key: <json value>`")?;
    let value = serde_json::from_str(value).map_err(|e| e.to_string())?;
    Ok((key.to_string(), value))
}

/// Where the reader is inside the file: the section, the item in it, and the key of the nested list
/// being filled, each only once it exists.
#[derive(Default)]
pub(super) struct Cursor {
    section: Option<&'static str>,
    item: Option<usize>,
    sublist: Option<String>,
}

/// A names file, as `{schema, library, functions: [...], structures: [...]}`, and `labels: [...]`
/// where the file has that section.
///
/// The format is YAML whose scalars are written as JSON, one item per line, two levels of
/// indentation and no more (docs/names-schema.md). It is read by this reader and not by a YAML
/// library on purpose: it is strict, and a line it does not recognise is an error naming the line,
/// never a line quietly skipped.
pub fn read(text: &str) -> Result<Map<String, Value>, FormatError> {
    read_commented(text).map(|(doc, _)| doc)
}

/// As [`read`], with the comments in the body of the file, each kept with the line it precedes, so
/// that [`write_commented`] puts them back (ps4-abi ABI-98). The head of the file is [`preamble`]'s.
pub fn read_commented(text: &str) -> Result<(Map<String, Value>, Comments), FormatError> {
    let (doc, comments) = read_commented_for_structure_id_migration(text)?;
    crate::structure_id::require_ids(&doc)?;
    Ok((doc, comments))
}

/// Parse legacy input exclusively for the explicit structure-ID migration command.
pub fn read_for_structure_id_migration(text: &str) -> Result<Map<String, Value>, FormatError> {
    read_commented_for_structure_id_migration(text).map(|(doc, _)| doc)
}

fn read_commented_for_structure_id_migration(
    text: &str,
) -> Result<(Map<String, Value>, Comments), FormatError> {
    let mut doc = Map::new();
    doc.insert("functions".into(), Value::Array(Vec::new()));
    doc.insert("structures".into(), Value::Array(Vec::new()));
    let mut at = Cursor::default();
    let mut comments = Comments::default();
    let mut pending: Vec<String> = Vec::new();
    let mut in_preamble = true;
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            if !in_preamble {
                pending.push(line.to_string());
            }
            continue;
        }
        in_preamble = false;
        let error = |why: &str| FormatError {
            line: n + 1,
            text: line.to_string(),
            why: why.to_string(),
        };
        if let Some(section) = match line {
            "functions:" => Some("functions"),
            "structures:" => Some("structures"),
            "labels:" => Some("labels"),
            "constants:" => Some("constants"),
            "bindings:" => Some("bindings"),
            "objects:" => Some("objects"),
            _ => None,
        } {
            doc.entry(section)
                .or_insert_with(|| Value::Array(Vec::new()));
            at = Cursor {
                section: Some(section),
                ..Cursor::default()
            };
        } else if let (Some(section @ ("labels" | "bindings" | "objects")), Some(body)) =
            (at.section, line.strip_prefix("- "))
        {
            // A label is one JSON object on one line, as a parameter is (ps4-abi ABI-76); so is a binding
            // of a constant set (ps4-abi decision-41).
            let body = body.trim();
            if !body.starts_with('{') {
                return Err(error(
                    "a label or a binding is a JSON object: - {\"address\": ...}",
                ));
            }
            let value: Value = serde_json::from_str(body).map_err(|e| error(&e.to_string()))?;
            doc[section]
                .as_array_mut()
                .ok_or_else(|| error("no section"))?
                .push(value);
            at.item = None;
            at.sublist = None;
        } else if let Some(body) = line.strip_prefix("- ") {
            let section = at
                .section
                .ok_or_else(|| error("a list item outside functions: or structures:"))?;
            let (key, value) = pair(body).map_err(|e| error(&e))?;
            let list = doc[section]
                .as_array_mut()
                .ok_or_else(|| error("no section"))?;
            list.push(Value::Object(Map::from_iter([(key, value)])));
            at.item = Some(list.len() - 1);
            at.sublist = None;
        } else if let Some(body) = line.strip_prefix("  - ") {
            let (Some(section), Some(item), Some(key)) = (at.section, at.item, &at.sublist) else {
                return Err(error("a nested list item with no key above it"));
            };
            let body = body.trim();
            if !body.starts_with('{') {
                return Err(error(
                    "a nested list item is a JSON object: - {\"name\": ...}",
                ));
            }
            let value: Value = serde_json::from_str(body).map_err(|e| error(&e.to_string()))?;
            doc[section][item][key.as_str()]
                .as_array_mut()
                .ok_or_else(|| error("no list to add to"))?
                .push(value);
        } else if let Some(body) = line.strip_prefix("  ") {
            let (Some(section), Some(item)) = (at.section, at.item) else {
                return Err(error("an indented key outside a list item"));
            };
            if body.starts_with(' ') {
                return Err(error(
                    "only two levels of indentation are part of this format",
                ));
            }
            let entry = doc[section][item]
                .as_object_mut()
                .ok_or_else(|| error("no item"))?;
            if let Some(key) = body.strip_suffix(':') {
                entry.insert(key.to_string(), Value::Array(Vec::new()));
                at.sublist = Some(key.to_string());
            } else {
                let (key, value) = pair(body).map_err(|e| error(&e))?;
                entry.insert(key, value);
                at.sublist = None;
            }
        } else {
            let (key, value) = pair(line).map_err(|e| error(&e))?;
            doc.insert(key.clone(), value);
            at = Cursor::default();
            comments.attach(Anchor::Top(key), &mut pending);
            continue;
        }
        comments.attach(anchor_after(&doc, &at, line), &mut pending);
    }
    comments.end = group(&mut pending);
    Ok((doc, comments))
}

/// The line just read, as an anchor, from where the reader stands after it.
pub(super) fn anchor_after(doc: &Map<String, Value>, at: &Cursor, line: &str) -> Anchor {
    let Some(section) = at.section else {
        return Anchor::End;
    };
    if !line.starts_with(' ') && !line.starts_with('-') {
        return Anchor::Section(section.to_string());
    }
    let list = items(doc, section);
    let (item, index) = match (section, at.item) {
        ("labels" | "bindings" | "objects", _) => match list.last() {
            Some(label) => (identity(section, label), None),
            None => return Anchor::End,
        },
        (_, Some(i)) => match list.get(i) {
            Some(entry) => (identity(section, entry), Some(i)),
            None => return Anchor::End,
        },
        (_, None) => return Anchor::End,
    };
    let section = section.to_string();
    if line.starts_with("- ") {
        return Anchor::Item { section, item };
    }
    let key = match &at.sublist {
        Some(key) if line.starts_with("  - ") => key.clone(),
        _ => {
            let body = line.trim_start();
            let key = body.split(':').next().unwrap_or(body).to_string();
            return Anchor::Key { section, item, key };
        }
    };
    let nested = index
        .and_then(|i| list.get(i))
        .and_then(|entry| entry[key.as_str()].as_array())
        .map_or(&[][..], Vec::as_slice);
    Anchor::Nested {
        section,
        item,
        primary: nested
            .last()
            .map(|v| nested_identity(&key, v))
            .unwrap_or_default(),
        index: nested.len().saturating_sub(1),
        key,
    }
}

pub(super) fn primary_key(section: &str) -> &'static str {
    match section {
        "functions" => "function",
        "structures" => "structure",
        "constants" | "bindings" => "set",
        "objects" => "nid",
        _ => "address",
    }
}

/// What an item is known by: its primary key and value, `function="sceFoo"`.
pub(super) fn identity(section: &str, item: &Value) -> String {
    let key = primary_key(section);
    format!("{key}={}", scalar(&item[key]))
}

/// What a nested item is known by: a parameter's name, a field's offset, a source's parts.
pub(super) fn nested_identity(key: &str, v: &Value) -> String {
    let by = match key {
        "params" => "name",
        "errors" => "code",
        "carry" => "section",
        "fields" => "offset",
        "values" => "value",
        _ => "for",
    };
    scalar(&v[by])
}

/// The comment lines gathered, with the blank lines at either end dropped: the writer places the
/// blank lines of its own layout.
pub(super) fn group(pending: &mut Vec<String>) -> Vec<String> {
    let lines = std::mem::take(pending);
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let last = lines.iter().rposition(|l| !l.trim().is_empty());
    match (first, last) {
        (Some(a), Some(b)) => lines[a..=b].to_vec(),
        _ => Vec::new(),
    }
}

/// The line of a names file a comment precedes (ps4-abi ABI-98). An item is known by its primary key; a
/// nested item by its item, its list, and its own name, offset or parts (its index among equals).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Anchor {
    /// A top-level `key: value` line after the preamble.
    Top(String),
    /// A section's header, `functions:`.
    Section(String),
    /// A list item's first line.
    Item { section: String, item: String },
    /// A key line inside an item.
    Key {
        section: String,
        item: String,
        key: String,
    },
    /// A nested list item.
    Nested {
        section: String,
        item: String,
        key: String,
        primary: String,
        index: usize,
    },
    /// Nothing follows it.
    End,
}

/// The comments in the body of a names file, each group with the line it preceded (ps4-abi ABI-98). A group
/// whose line is gone when the file is written is kept at the end of the file, never dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comments {
    pub(super) before: Vec<(Anchor, Vec<String>)>,
    pub(super) end: Vec<String>,
}

/// The line above the comments a rewrite could not place, which says why they moved.
pub const MOVED: &str =
    "# ⚠ Kept by a rewrite: the comments below preceded a line no longer in this file.";

impl Comments {
    fn attach(&mut self, anchor: Anchor, pending: &mut Vec<String>) {
        let lines = group(pending);
        if !lines.is_empty() {
            self.before.push((anchor, lines));
        }
    }

    /// Whether the file had no comment in its body.
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.end.is_empty()
    }

    /// Every comment line kept, in the order read.
    pub fn lines(&self) -> Vec<&str> {
        self.before
            .iter()
            .flat_map(|(_, l)| l)
            .chain(&self.end)
            .map(String::as_str)
            .collect()
    }

    /// An item of `section` renamed from `old` to `new`, its primary values: its comments follow it.
    pub fn rename(&mut self, section: &str, old: &Value, new: &Value) {
        let key = primary_key(section);
        let old = format!("{key}={}", scalar(old));
        let new = format!("{key}={}", scalar(new));
        for (anchor, _) in &mut self.before {
            match anchor {
                Anchor::Item { section: s, item }
                | Anchor::Key {
                    section: s, item, ..
                }
                | Anchor::Nested {
                    section: s, item, ..
                } if s == section && *item == old => item.clone_from(&new),
                _ => {}
            }
        }
    }
}
