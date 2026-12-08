// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Writing the file: keys in a fixed order, a person's comments put back where they were.

use super::*;

/// The comment lines (and blank lines among them) at the head of a names file. `read` drops them;
/// `write` puts them back, so a file a tool rewrites keeps what its author said at the top.
pub fn preamble(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            out.push_str(line);
            out.push('\n');
        } else {
            break;
        }
    }
    out
}

/// The order keys are written in, primary key first. A key not listed follows, alphabetically, so
/// nothing is lost — though `check` refuses any such key.
pub(super) const FUNCTION_ORDER: &[&str] = &[
    "function",
    "when",
    "from",
    "ready",
    "returns",
    "unmeasured",
    "variadic",
    "unsure",
    "doc",
    "params",
    "arity",
    "returns_doc",
    "errors",
    "see_also",
    "freebsd_page",
    "carry",
    "sources",
    "note",
];
pub(super) const ARITY_ORDER: &[&str] = &["value", "sources"];
pub(super) const ERROR_ORDER: &[&str] = &["code", "text"];
pub(super) const CARRY_ORDER: &[&str] = &["section", "paragraphs", "errors"];
pub(super) const STRUCTURE_ORDER: &[&str] = &[
    "structure",
    "id",
    "previous_ids",
    "when",
    "from",
    "ready",
    "measured",
    "opaque",
    "unsure",
    "fields",
    "sources",
    "note",
];
pub(super) const PARAM_ORDER: &[&str] = &["name", "type", "unsure", "doc", "sources", "note"];
pub(super) const FIELD_ORDER: &[&str] = &["offset", "name", "type", "unsure", "sources", "note"];
pub(super) const LABEL_ORDER: &[&str] = &["address", "name", "sources", "note"];
/// A constant set, its FreeBSD family and its values, and a binding of one (ps4-abi decision-41).
pub(super) const CONSTANT_ORDER: &[&str] = &["set", "kind", "from", "values", "sources", "note"];
pub(super) const FAMILY_ORDER: &[&str] = &["tree", "header", "prefix"];
pub(super) const VALUE_ORDER: &[&str] = &["value", "name", "sources", "note"];
pub(super) const BINDING_ORDER: &[&str] = &[
    "set",
    "type",
    "function",
    "param",
    "structure",
    "field",
    "sources",
    "note",
];
pub(super) const SOURCE_ORDER: &[&str] = &[
    "for", "key", "kind", "fact", "commit", "corpus", "image", "at", "text", "platform",
    "firmware", "value", "enum", "run", "chain", "flow", "note",
];

pub(super) fn ordered<'m>(
    map: &'m Map<String, Value>,
    order: &[&str],
) -> Vec<(&'m String, &'m Value)> {
    let rank = |k: &str| order.iter().position(|o| *o == k).unwrap_or(order.len());
    let mut pairs: Vec<(&String, &Value)> = map.iter().collect();
    pairs.sort_by(|a, b| (rank(a.0), a.0).cmp(&(rank(b.0), b.0)));
    pairs
}

pub(super) fn scalar(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
}

/// A nested item on one line, spelled the way a person writes it: `{"name": "x", "type": "y"}`.
pub(super) fn inline(v: &Value, order: &[&str]) -> String {
    match v.as_object() {
        Some(map) => {
            let parts: Vec<String> = ordered(map, order)
                .into_iter()
                .map(|(k, v)| {
                    let value = match v {
                        // A source list inside a nested item, each source in its own order.
                        Value::Array(list) if k == "sources" => format!(
                            "[{}]",
                            list.iter()
                                .map(|s| inline(s, SOURCE_ORDER))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        // A list of scalars as a person writes it: `["name", "type"]`.
                        Value::Array(list) => format!(
                            "[{}]",
                            list.iter().map(scalar).collect::<Vec<_>>().join(", ")
                        ),
                        _ => scalar(v),
                    };
                    format!("{}: {value}", scalar(&Value::String(k.clone())))
                })
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
        None => scalar(v),
    }
}

/// One source as the names file writes it inside an entry's `sources`: `{"for": ["doc"], "kind": ...}`.
pub fn source_line(source: &Value) -> String {
    inline(source, SOURCE_ORDER)
}

/// A names document in the file's own format, under `preamble`. `read(write(d))` gives `d` back,
/// and rewriting the committed file changes no byte of it.
pub fn write(doc: &Map<String, Value>, preamble: &str) -> String {
    write_commented(doc, preamble, &Comments::default())
}

/// As [`write`], with the body's `comments` back before the lines they preceded (ps4-abi ABI-98). A comment
/// whose line is gone is written at the end under [`MOVED`]: a rewrite never drops one.
pub fn write_commented(doc: &Map<String, Value>, preamble: &str, comments: &Comments) -> String {
    let mut out = String::from(preamble);
    let mut place = Placing::new(comments);
    let top = |out: &mut String, place: &mut Placing, key: &str, value: &Value| {
        place.put(out, |a| matches!(a, Anchor::Top(k) if k == key));
        out.push_str(&format!("{key}: {}\n", scalar(value)));
    };
    for key in ["schema", "library", "note"] {
        if let Some(value) = doc.get(key) {
            top(&mut out, &mut place, key, value);
        }
    }
    for (key, value) in doc {
        if ![
            "schema",
            "library",
            "note",
            "functions",
            "structures",
            "labels",
            "constants",
            "bindings",
            "objects",
        ]
        .contains(&key.as_str())
        {
            top(&mut out, &mut place, key, value);
        }
    }
    for (section, order, nested) in [
        ("functions", FUNCTION_ORDER, PARAM_ORDER),
        ("structures", STRUCTURE_ORDER, FIELD_ORDER),
        ("constants", CONSTANT_ORDER, VALUE_ORDER),
    ] {
        let entries = items(doc, section);
        if entries.is_empty() {
            continue;
        }
        out.push('\n');
        place.put(
            &mut out,
            |a| matches!(a, Anchor::Section(s) if s == section),
        );
        out.push_str(&format!("{section}:\n"));
        for entry in entries {
            let Some(map) = entry.as_object() else {
                continue;
            };
            let id = identity(section, entry);
            let here = |a: &Anchor| -> bool {
                match a {
                    Anchor::Item { section: s, item } => s == section && *item == id,
                    _ => false,
                }
            };
            for (i, (key, value)) in ordered(map, order).into_iter().enumerate() {
                if i == 0 {
                    place.put(&mut out, here);
                } else {
                    place.put(&mut out, |a| {
                        matches!(a, Anchor::Key { section: s, item, key: k }
                            if s == section && *item == id && k == key)
                    });
                }
                let lead = if i == 0 { "- " } else { "  " };
                match value {
                    // Several measured keys are a list of scalars, on one line (ps4-abi decision-22).
                    Value::Array(list)
                        if ["measured", "see_also", "previous_ids"].contains(&key.as_str()) =>
                    {
                        let keys: Vec<String> = list.iter().map(scalar).collect();
                        out.push_str(&format!("{lead}{key}: [{}]\n", keys.join(", ")));
                    }
                    // An empty list as a person writes it, `params: []` for `(void)`: a bare
                    // `params:` is null to any other YAML reader (ATL-54).
                    Value::Array(list) if list.is_empty() => {
                        out.push_str(&format!("{lead}{key}: []\n"));
                    }
                    Value::Array(list) => {
                        out.push_str(&format!("{lead}{key}:\n"));
                        let nested = match key.as_str() {
                            "sources" => SOURCE_ORDER,
                            "errors" => ERROR_ORDER,
                            "carry" => CARRY_ORDER,
                            _ => nested,
                        };
                        let primaries: Vec<String> =
                            list.iter().map(|v| nested_identity(key, v)).collect();
                        for (j, item) in list.iter().enumerate() {
                            let p = &primaries[j];
                            let unique = primaries.iter().filter(|q| *q == p).count() == 1;
                            place.put(&mut out, |a| match a {
                                Anchor::Nested {
                                    section: s,
                                    item: it,
                                    key: k,
                                    primary,
                                    index,
                                } if s == section && *it == id && k == key => {
                                    primary == p && (*index == j || unique)
                                }
                                _ => false,
                            });
                            out.push_str(&format!("  - {}\n", inline(item, nested)));
                        }
                    }
                    // A chosen arity on one line, its sources each in their order (ps4-abi decision-39).
                    Value::Object(_) if key == "arity" => {
                        out.push_str(&format!("{lead}{key}: {}\n", inline(value, ARITY_ORDER)));
                    }
                    // A constant set's FreeBSD family on one line (ps4-abi decision-41).
                    Value::Object(_) if key == "from" => {
                        out.push_str(&format!("{lead}{key}: {}\n", inline(value, FAMILY_ORDER)));
                    }
                    other => out.push_str(&format!("{lead}{key}: {}\n", scalar(other))),
                }
            }
        }
    }
    // A label on one line, as a parameter is (ps4-abi ABI-76), and a binding (ps4-abi decision-41).
    for (section, order) in [
        ("bindings", BINDING_ORDER),
        ("labels", LABEL_ORDER),
        ("objects", OBJECT_ORDER),
    ] {
        let list = items(doc, section);
        if list.is_empty() {
            continue;
        }
        out.push('\n');
        place.put(
            &mut out,
            |a| matches!(a, Anchor::Section(s) if s == section),
        );
        out.push_str(&format!("{section}:\n"));
        for entry in list {
            let id = identity(section, entry);
            place.put(
                &mut out,
                |a| matches!(a, Anchor::Item { section: s, item } if s == section && *item == id),
            );
            out.push_str(&format!("- {}\n", inline(entry, order)));
        }
    }
    let moved = place.rest();
    if !moved.is_empty() {
        out.push('\n');
        out.push_str(MOVED);
        out.push('\n');
        for lines in moved {
            for line in lines {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    if !comments.end.is_empty() {
        if ends_in_body(&out) {
            out.push('\n');
        }
        for line in &comments.end {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Whether the file so far ends in a line that is not a comment, so a trailing comment is set off
/// from it by a blank line.
pub(super) fn ends_in_body(out: &str) -> bool {
    out.lines()
        .last()
        .is_some_and(|l| !l.trim_start().starts_with('#'))
}

/// The groups of `comments` not yet written, as the writer takes them.
struct Placing<'c> {
    left: Vec<Option<&'c (Anchor, Vec<String>)>>,
}

impl<'c> Placing<'c> {
    fn new(comments: &'c Comments) -> Placing<'c> {
        Placing {
            left: comments.before.iter().map(Some).collect(),
        }
    }

    /// Every group anchored where `matches` says, written to `out` and taken.
    fn put(&mut self, out: &mut String, matches: impl Fn(&Anchor) -> bool) {
        for slot in &mut self.left {
            if slot.is_some_and(|(a, _)| matches(a)) {
                if let Some((_, lines)) = slot.take() {
                    for line in lines {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
            }
        }
    }

    fn rest(self) -> Vec<&'c Vec<String>> {
        self.left.into_iter().flatten().map(|(_, l)| l).collect()
    }
}
