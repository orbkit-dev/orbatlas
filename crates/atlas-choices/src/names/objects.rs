// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Objects (ATL-16): a person's name for a data object an image exports or imports, keyed by its
//! NID, and by the library that exports it where that is another library than the file's. One JSON
//! object per line, as a label is. They name a datum in the decompiler's C and reach no header.
//! docs/names-schema.md, "Objects", is the specification.

use super::*;

/// The keys of one object.
pub(super) const OBJECT_KEYS: &[&str] = &["nid", "library", "name", "type", "sources", "note"];
pub(super) const OBJECT_ORDER: &[&str] = &["nid", "library", "name", "type", "sources", "note"];

/// Whether `s` is spelled as a NID: eleven characters of Sony's alphabet.
pub fn is_nid(s: &str) -> bool {
    s.len() == 11
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-')
}

/// Every object of `names` held to its rules: its keys, a NID, a name decomp and C can carry, one
/// entry per (NID, library), and a source for its name and its type (decision-18).
pub(super) fn check_objects(f: &mut Faults, names: &Map<String, Value>) {
    let mut seen = BTreeSet::new();
    for (i, entry) in items(names, "objects").iter().enumerate() {
        let at = format!("objects[{i}]");
        let Some(entry) = entry.as_object() else {
            f.add(
                &at,
                "bad-object",
                "an object is a JSON object: {\"nid\": ..., \"name\": ...}",
            );
            continue;
        };
        f.unknown_keys(&at, entry, OBJECT_KEYS, "an object");
        let nid = entry.get("nid").and_then(Value::as_str).unwrap_or("");
        if !is_nid(nid) {
            f.add(
                format!("{at}.nid"),
                "bad-object",
                format!("{nid:?} is no NID: eleven characters of A-Z, a-z, 0-9, + and -"),
            );
        }
        let library = entry.get("library").and_then(Value::as_str);
        if entry.contains_key("library") && library.is_none_or(|l| l.trim().is_empty()) {
            f.add(
                format!("{at}.library"),
                "bad-object",
                "library names the library that exports the object: left out for this file's own",
            );
        }
        match entry.get("name").and_then(Value::as_str) {
            Some(n) if is_c_identifier(n) => {}
            other => f.add(
                format!("{at}.name"),
                "bad-object",
                format!("{other:?} is no C identifier: an object is named as a C variable is"),
            ),
        }
        if let Some(t) = entry.get("type") {
            if t.as_str().is_none_or(|t| t.trim().is_empty()) {
                f.add(format!("{at}.type"), "bad-object", "a type is a C spelling");
            }
        }
        if !seen.insert((nid.to_string(), library.map(str::to_string))) {
            f.add(
                &at,
                "duplicate-object",
                format!("{nid} is named twice: one entry per object"),
            );
        }
        check_entry_sources(f, &format!("objects.{nid}"), "object", entry);
    }
}

/// The object `nid` of `library` (`None`: the file's own export) set in `names`: its `part`
/// (`name` or `type`) set to `text`, with `source` backing it. An empty name removes the object, an
/// empty type the type. A type is given to a named object. Whether an object stands now.
pub fn set_object(
    names: &mut Map<String, Value>,
    nid: &str,
    library: Option<&str>,
    part: &str,
    text: &str,
    source: Value,
) -> Result<bool, String> {
    let text = text.trim();
    let list = names
        .entry("objects")
        .or_insert_with(|| Value::Array(Vec::new()));
    let Some(list) = list.as_array_mut() else {
        return Err("objects is no list".into());
    };
    let found = list.iter().position(|o| {
        o["nid"].as_str() == Some(nid) && o.get("library").and_then(Value::as_str) == library
    });
    match (part, found) {
        ("name", Some(i)) if text.is_empty() => {
            list.remove(i);
        }
        ("name", None) if text.is_empty() => {}
        ("name", _) => {
            let i = found.unwrap_or_else(|| {
                let mut o = Map::new();
                o.insert("nid".into(), nid.into());
                if let Some(l) = library {
                    o.insert("library".into(), l.into());
                }
                list.push(Value::Object(o));
                list.len() - 1
            });
            let o = &mut list[i];
            o["name"] = text.into();
            replace_source(o, "name", source);
        }
        ("type", None) => return Err("a type is given to a named object: name it first".into()),
        ("type", Some(i)) => {
            let o = &mut list[i];
            if let Some(map) = o.as_object_mut() {
                if text.is_empty() {
                    map.remove("type");
                } else {
                    map.insert("type".into(), text.into());
                }
            }
            if !text.is_empty() {
                replace_source(o, "type", source);
            } else {
                drop_source(o, "type");
            }
        }
        _ => return Err(format!("an object has a name and a type, no {part}")),
    }
    let stands = list.iter().any(|o| {
        o["nid"].as_str() == Some(nid) && o.get("library").and_then(Value::as_str) == library
    });
    if list.is_empty() {
        names.remove("objects");
    }
    Ok(stands)
}

/// `source` as the one source of `part` on `entry`: the sources backing `part` alone are replaced.
fn replace_source(entry: &mut Value, part: &str, mut source: Value) {
    drop_source(entry, part);
    source["for"] = serde_json::json!([part]);
    if let Some(list) = entry
        .as_object_mut()
        .map(|m| {
            m.entry("sources")
                .or_insert_with(|| Value::Array(Vec::new()))
        })
        .and_then(Value::as_array_mut)
    {
        list.push(source);
    }
}

fn drop_source(entry: &mut Value, part: &str) {
    if let Some(list) = entry.get_mut("sources").and_then(Value::as_array_mut) {
        list.retain(|s| s["for"] != serde_json::json!([part]));
    }
}
