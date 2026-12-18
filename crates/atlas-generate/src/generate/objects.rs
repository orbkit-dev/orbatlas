// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The data objects a library exports, in its header (decision-19, amending ATL-16's rule): an
//! object names/ types is declared `extern <type> <name>;` where measured/ gives its size (the
//! image's symbol table, ATL-59.24) and that size is its type's; any other stays out, as ATL-16
//! had it, and the section says why.

use super::*;

/// The section's heading.
const HEADING: &str =
    "/* --- objects ----------------------------------------------------------------- */";

/// The declaration `entry`, an object of names/, has in its library's header, with its provenance
/// on its line; or why it has none.
pub fn object_line(
    entry: &Value,
    measured: &Value,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
    names_path: &str,
    index: usize,
) -> Result<String, String> {
    let nid = entry["nid"].as_str().unwrap_or("");
    let name = entry["name"].as_str().unwrap_or("");
    if entry.get("library").is_some() {
        return Err(format!(
            "{name} is another library's object: its own header declares it"
        ));
    }
    let Some(ty) = entry["type"].as_str().filter(|t| !t.trim().is_empty()) else {
        return Err(format!(
            "{name} has no type: a header declares an object of a type"
        ));
    };
    let library = measured["library"].as_str().unwrap_or("");
    let Some(size) = atlas_format::measured::object_size(measured, nid) else {
        return Err(format!(
            "{name}'s size is not measured (measured: {library}/core.json objects.{nid}): nothing holds \
             {ty} to it"
        ));
    };
    match atlas_shared::types::type_size(ty, sizes) {
        Some(s) if s == size => {}
        Some(s) => {
            return Err(format!(
                "{name} is {size} bytes and {ty} is {s}: the type is not the object's"
            ))
        }
        None => {
            return Err(format!(
                "{ty} is not a type this tool can size, so it is not held to {name}'s {size} bytes"
            ))
        }
    }
    let said: Vec<String> = entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(names::describe_published_source)
        .collect();
    Ok(format!(
        "extern {}; /* {nid}, {size} bytes (measured: {library}/core.json objects.{nid}); \
         {names_path} objects[{index}] -- {} */",
        declared(ty, name),
        said.join("; ")
    ))
}

/// `name` declared of the type `ty`: an array's bounds after the name.
fn declared(ty: &str, name: &str) -> String {
    match ty.find('[') {
        Some(i) => format!("{} {name}{}", ty[..i].trim_end(), &ty[i..]),
        None if ty.ends_with('*') => format!("{ty}{name}"),
        None => format!("{ty} {name}"),
    }
}

/// the header's objects section: each object of its own `names_doc` [`object_line`] declares, by its
/// name, and a line counting those that stay out. Empty where the file names no object.
pub fn objects_section(
    names_doc: &Map<String, Value>,
    measured: &Value,
    names_path: &str,
) -> Vec<String> {
    let list: Vec<(usize, &Value)> = names_doc
        .get("objects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, e)| e.get("library").is_none())
        .collect();
    if list.is_empty() {
        return Vec::new();
    }
    let sizes = names::structure_sizes(names_doc, measured);
    let mut declared: Vec<(String, String)> = Vec::new();
    let mut out_count = 0;
    for (i, e) in list {
        match object_line(e, measured, &sizes, names_path, i) {
            Ok(line) => declared.push((e["name"].as_str().unwrap_or("").to_string(), line)),
            Err(_) => out_count += 1,
        }
    }
    declared.sort();
    let mut out = Vec::new();
    if declared.is_empty() && out_count == 0 {
        return out;
    }
    out.push(HEADING.to_string());
    out.push(String::new());
    out.extend(declared.into_iter().map(|(_, l)| l));
    if out_count > 0 {
        out.extend(comment(&format!(
            "{out_count} object(s) of {names_path} are not declared: each needs a type and a \
             measured size that is the type's (decision-19)."
        )));
    }
    out.push(String::new());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn measured(size: Option<u64>) -> Value {
        let mut o = json!({"address": "0x10018", "not_established": {"type": "t"}});
        if let Some(s) = size {
            o["size"] = json!({"bytes": s, "method": "m", "assumes": "a"});
        }
        json!({"library": "libSceTiny", "objects": {"NssxzaJ25go": o}})
    }

    fn entry(ty: Option<&str>) -> Value {
        let mut e = json!({"nid": "NssxzaJ25go", "name": "sceTinyFlags",
            "sources": [{"for": ["name", "type"], "kind": "reading", "image": "libSceTiny.sprx",
                         "at": "0x10018"}]});
        if let Some(t) = ty {
            e["type"] = json!(t);
        }
        e
    }

    /// An object typed as its measured size is declared extern; the controls: no size, another
    /// size, no type, another library's.
    #[test]
    fn an_object_is_declared_where_its_measured_size_is_its_types() {
        let none = BTreeMap::new();
        let line = object_line(
            &entry(Some("uint32_t")),
            &measured(Some(4)),
            &none,
            "names/x.yaml",
            0,
        )
        .expect("declared");
        assert!(
            line.starts_with("extern uint32_t sceTinyFlags; /* NssxzaJ25go, 4 bytes"),
            "{line}"
        );
        assert!(object_line(&entry(Some("uint32_t")), &measured(None), &none, "n", 0).is_err());
        assert!(object_line(&entry(Some("uint64_t")), &measured(Some(4)), &none, "n", 0).is_err());
        assert!(object_line(&entry(None), &measured(Some(4)), &none, "n", 0).is_err());
        let mut imported = entry(Some("uint32_t"));
        imported["library"] = json!("libkernel");
        assert!(object_line(&imported, &measured(Some(4)), &none, "n", 0).is_err());
        assert_eq!("int32_t t[4]", declared("int32_t[4]", "t"));
        assert_eq!("const char *p", declared("const char *", "p"));
    }

    /// The section declares what it may and counts what stays out; the control: a names file of
    /// no object writes no section.
    #[test]
    fn the_section_declares_what_it_may_and_counts_the_rest() {
        let mut other = entry(Some("uint64_t"));
        other["nid"] = json!("AAAAAAAAAAA");
        let doc = json!({"objects": [entry(Some("uint32_t")), other]});
        let lines = objects_section(doc.as_object().unwrap(), &measured(Some(4)), "names/x.yaml");
        assert_eq!(HEADING, lines[0]);
        assert!(
            lines[2].starts_with("extern uint32_t sceTinyFlags;"),
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.contains("1 object(s)")), "{lines:?}");
        let none = json!({});
        assert!(objects_section(none.as_object().unwrap(), &measured(Some(4)), "n").is_empty());
    }
}
