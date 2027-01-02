// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library's constants in its header (orbatlas decision-19): the sets of names/ (ps4-abi
//! decision-41), each a typedef of its base before the prototypes (decision-24) and its values in a
//! section after them. A set's FreeBSD family is reached by including
//! FreeBSD's header, never copied; a name of a person's is a `#define`, its sources on its line. A
//! person's name that a pinned FreeBSD header defines is refused by the check before this is
//! written (`freebsd-name`).

use super::*;

use atlas_choices::constant_sets::{self as sets, Origin, Set};
use atlas_external::constants::{include_name, Families};

/// The section's heading.
const HEADING: &str =
    "/* --- constants --------------------------------------------------------------- */";

/// The heading of the sets' typedefs, before the structures and the prototypes (decision-24).
const TYPES_HEADING: &str =
    "/* --- types ------------------------------------------------------------------- */";

/// The typedef the header writes for the set named `name` of `names_doc` (decision-24): one line
/// of where it comes from and `typedef <base> <set>;`. Empty for a set whose name a pinned FreeBSD
/// header declares (`declares`), which is that header's type, and for a set with no base, which
/// check refuses before this is written (`set-without-base`).
pub fn set_typedef(
    names_doc: &Map<String, Value>,
    names_path: &str,
    declares: &dyn Fn(&str) -> bool,
    name: &str,
) -> Vec<String> {
    let list = names_doc.get("constants").and_then(Value::as_array);
    let Some((i, entry)) = list.and_then(|l| {
        l.iter()
            .enumerate()
            .find(|(_, e)| e["set"].as_str() == Some(name))
    }) else {
        return Vec::new();
    };
    let Some(entry) = entry.as_object() else {
        return Vec::new();
    };
    if declares(name) {
        return Vec::new();
    }
    let kind = entry.get("kind").and_then(Value::as_str).unwrap_or("enum");
    let Some(base) = sets::base_of(entry) else {
        return Vec::new();
    };
    let mut out = comment(&format!(
        "{name} ({names_path} constants[{i}]): a constant set ({kind}) is a type, its base as \
         names/ records it; its names are the #defines after the prototypes (decision-24)."
    ));
    out.push(format!("typedef {base} {name};"));
    out
}

/// The header's typedefs of its sets (decision-24), by name, as [`set_typedef`] writes each, before
/// the structures, which may hold a field of one. Empty where no set writes one.
pub fn types_section(
    names_doc: &Map<String, Value>,
    names_path: &str,
    declares: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut names: Vec<&str> = names_doc
        .get("constants")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| e["set"].as_str())
        .collect();
    names.sort_unstable();
    let mut out = Vec::new();
    for name in names {
        let lines = set_typedef(names_doc, names_path, declares, name);
        if lines.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push(TYPES_HEADING.to_string());
            out.push(String::new());
        }
        out.extend(lines);
        out.push(String::new());
    }
    out
}

/// The header's constants section: every set of `names_doc`, by its name, as [`set_lines`]
/// writes it. Empty where the file has no set.
pub fn constants_section(
    names_doc: &Map<String, Value>,
    names_path: &str,
    families: &dyn Families,
    hardware: Option<&Value>,
) -> Vec<String> {
    let mut all = sets::sets(names_doc, families);
    all.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    let mut out = Vec::new();
    for (set, _) in &all {
        let lines = set_lines(set, names_doc, names_path, hardware);
        if lines.is_empty() {
            continue;
        }
        if out.is_empty() {
            out.push(HEADING.to_string());
            out.push(String::new());
        }
        out.extend(lines);
        out.push(String::new());
    }
    out
}

/// The lines the header writes for the set named `name` of `names_doc`, as [`constants_section`]
/// writes them: what a set's view shows of the header. Empty where there is no such set, or it
/// writes nothing.
pub fn set_block(
    names_doc: &Map<String, Value>,
    names_path: &str,
    families: &dyn Families,
    name: &str,
    hardware: Option<&Value>,
) -> Vec<String> {
    sets::sets(names_doc, families)
        .into_iter()
        .find(|(s, _)| s.name == name)
        .map(|(s, _)| set_lines(&s, names_doc, names_path, hardware))
        .unwrap_or_default()
}

/// The include a set's FreeBSD family is reached by (`<sys/time.h>`), where it takes one the tree
/// installs.
pub fn family_include(set: &Set) -> Option<String> {
    let (_, header, _) = set.from.as_ref()?;
    include_of(header)
}

/// How a header of a pinned tree is included (`sys/sys/time.h` is `<sys/time.h>`), where the tree
/// installs it.
pub fn include_of(header: &str) -> Option<String> {
    include_name(header).map(|h| format!("<{h}>"))
}

/// One set: its FreeBSD family's `#include` with where the family is from, then each name of a
/// person's as a `#define` with its sources. `hardware` is the library's console runs, which say
/// what a number by a run leaves out.
fn set_lines(
    set: &Set,
    names_doc: &Map<String, Value>,
    names_path: &str,
    hardware: Option<&Value>,
) -> Vec<String> {
    let index = names_doc
        .get("constants")
        .and_then(Value::as_array)
        .and_then(|l| l.iter().position(|e| e["set"].as_str() == Some(&set.name)));
    let at = index.map_or_else(
        || names_path.to_string(),
        |i| format!("{names_path} constants[{i}]"),
    );
    let mut out = Vec::new();
    if let (Some((tree, header, prefix)), Some(include)) = (&set.from, family_include(set)) {
        let label = set
            .members
            .iter()
            .find_map(|m| match &m.origin {
                Origin::Freebsd { tree, .. } => Some(tree.clone()),
                Origin::Person { .. } => None,
            })
            .unwrap_or_else(|| format!("FreeBSD {tree}"));
        let count = set
            .members
            .iter()
            .filter(|m| matches!(m.origin, Origin::Freebsd { .. }))
            .count();
        out.extend(comment(&format!(
            "{} ({at}): its names {prefix}* are FreeBSD's, {count} #define(s) of {header} of \
             {label} (pins.toml), reached by including {include} and not repeated here \
             (decision-19).",
            set.name
        )));
        out.push(format!("#include {include}"));
    }
    let own: Vec<(&sets::Member, usize)> = set
        .members
        .iter()
        .filter(|m| matches!(m.origin, Origin::Person { .. }))
        .enumerate()
        .map(|(i, m)| (m, i))
        .collect();
    if own.is_empty() {
        return out;
    }
    out.extend(comment(&format!(
        "{} ({at}): a person's names for its values, each with its source.",
        set.name
    )));
    let width = own.iter().map(|(m, _)| m.name.len()).max().unwrap_or(0);
    let value_width = own
        .iter()
        .map(|(m, _)| c_value(m.value).len())
        .max()
        .unwrap_or(0);
    for (m, i) in own {
        let Origin::Person { sources } = &m.origin else {
            continue;
        };
        let said: Vec<String> = sources
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| said(s, m.value, hardware))
            .collect();
        out.push(format!(
            "#define {:width$} {:value_width$} /* values[{i}] -- {} */",
            m.name,
            c_value(m.value),
            said.join("; ")
        ));
    }
    out
}

/// The words of `source`, one of `number`'s in a set; where it is the constant of the system's files
/// that the name is taken from and the number there is another, that number too; where it is a run
/// of `hardware`, what the run's record does not count.
fn said(source: &Value, number: i64, hardware: Option<&Value>) -> String {
    let constant = names::SonyConstant::of_source(source);
    let other = constant.and_then(|c| c.other_number(number));
    let other = other.map_or_else(String::new, |other| format!(", {other}"));
    let said = atlas_choices::run_numbers::describe_published(source, hardware);
    format!("{said}{other}")
}

/// The names of `entry`'s page that a constant of the system's files gives, a sentence each: the
/// values of the sets that the function returns or takes, with the constant.
pub fn constant_evidence(names_doc: &Map<String, Value>, entry: &Value) -> Vec<String> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let params = list(&entry["params"]);
    let types = std::iter::once(&entry["returns"]).chain(params.iter().map(|p| &p["type"]));
    let bindings = names_doc.get("bindings").map(list).unwrap_or_default();
    let bound = bindings
        .iter()
        .filter(|b| b["function"].is_string() && b["function"] == entry["function"])
        .filter_map(|b| b["set"].as_str().map(String::from));
    let used: std::collections::BTreeSet<String> = types
        .filter_map(|t| sets::bare_type(t.as_str()?))
        .chain(bound)
        .collect();
    let constants = names_doc.get("constants").map(list).unwrap_or_default();
    let mut out = Vec::new();
    for set in &constants {
        let Some(name) = set["set"].as_str().filter(|s| used.contains(*s)) else {
            continue;
        };
        for v in list(&set["values"]) {
            let (Some(number), Some(value)) = (v["value"].as_i64(), v["name"].as_str()) else {
                continue;
            };
            for s in list(&v["sources"])
                .iter()
                .filter(|s| names::is_name_source(s))
            {
                out.push(format!(
                    "{value} ({}), a value of {name}: {}.",
                    c_value(number).trim_matches(['(', ')']),
                    said(s, number, None)
                ));
            }
        }
    }
    out
}

/// A value as the header writes it: decimal below 4096, else hexadecimal, a negative one in
/// parentheses, so the macro reads as one number wherever it is used.
pub fn c_value(v: i64) -> String {
    match v {
        0..=4095 => v.to_string(),
        v if v < 0 => format!("({v})"),
        v => format!("{v:#x}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_reads_as_one_number() {
        assert_eq!(c_value(19), "19");
        assert_eq!(c_value(4096), "0x1000");
        assert_eq!(c_value(-1), "(-1)");
        // Control: a negative value unparenthesised would bind to what is before it, as in `x-1`.
        assert_ne!(c_value(-1), "-1");
    }

    /// A header is included as a caller includes it, as the tree installs it. The control: a path
    /// the tree installs nowhere is no include.
    #[test]
    fn a_header_is_included_as_a_caller_includes_it() {
        assert_eq!(
            include_of("sys/sys/time.h").as_deref(),
            Some("<sys/time.h>")
        );
        assert_eq!(include_of("include/time.h").as_deref(), Some("<time.h>"));
        assert_eq!(
            include_of("sys/amd64/include/param.h").as_deref(),
            Some("<machine/param.h>")
        );
        assert_eq!(include_of("lib/libc/x.h"), None);
    }
}
