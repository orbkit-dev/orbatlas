//! Review projection of stored choices. The submission gate owns the naming policy.
use atlas_api::{ReviewChoice, ReviewChoiceKind as Kind, ReviewChoiceSource, Source};
use serde_json::Value;

pub(crate) fn sources(entry: &Value, part: &str) -> Vec<ReviewChoiceSource> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let parts: Vec<String> = s["for"]
                .as_array()?
                .iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect();
            parts.iter().any(|p| p == part).then(|| {
                crate::api::constants::source(s)
                    .ok()
                    .map(|source| ReviewChoiceSource {
                        source,
                        parts,
                        recorded: s.to_string(),
                    })
            })?
        })
        .collect()
}

/// One row per value, with its own sources; unchanged choices remain visible too.
pub(crate) fn of(
    annotations: bool,
    section: &str,
    key: &str,
    before: Option<&Value>,
    after: Option<&Value>,
) -> Vec<ReviewChoice> {
    let mut issues = Vec::new();
    if let Some(after) = after {
        crate::api::submit::naming::check(annotations, section, before, after, key, &mut issues);
    }
    let mut out = Vec::new();
    let shown = after.or(before).unwrap_or(&Value::Null);
    let name_field = if !annotations && section == "functions" {
        "function"
    } else if !annotations && section == "structures" {
        "structure"
    } else {
        "name"
    };
    let identity = match section {
        "locals" => Kind::Local {
            storage: key.into(),
        },
        "globals" => Kind::Global {
            address: shown["at"].as_str().unwrap_or_default().into(),
        },
        "structures" => Kind::Structure {
            id: shown["id"].as_str().unwrap_or(key).into(),
        },
        _ => Kind::Other,
    };
    let mut push = |field: &str,
                    part: &str,
                    kind: Kind,
                    old: Option<&Value>,
                    new: Option<&Value>,
                    before_provenance: &Value,
                    provenance: &Value,
                    identifier: Option<String>,
                    issue_key: String| {
        if old.is_none() && new.is_none() {
            return;
        }
        let words = |v: &Value| {
            v.as_str()
                .map(str::to_string)
                .unwrap_or_else(|| v.to_string())
        };
        out.push(ReviewChoice {
            entry: key.into(), function: None, field: field.into(), kind,
            before: old.map(words), after: new.map(words),
            sources: new.map(|_| sources(provenance, part)).unwrap_or_default(),
            before_sources: old.map(|_| sources(before_provenance, part)).unwrap_or_default(),
            guess: None,
            warnings: issues.iter().filter(|i| matches!(&i.item, atlas_api::SubmitItem::Choice { key } if key == &issue_key)).map(|i| i.why.clone()).collect(),
            identifier, identifier_lines: Vec::new(), identifier_tokens: Vec::new(), evidence_lines: Vec::new(),
        });
    };
    let identifier = shown[name_field].as_str().map(str::to_string);
    if section == "reading_open" {
        push(
            "reason",
            "reason",
            Kind::ReadingOpen {
                key: shown["item"].as_str().unwrap_or_default().into(),
                was: before
                    .and_then(|e| e["item"].as_str())
                    .filter(|was| shown["item"] != **was)
                    .map(str::to_string),
            },
            before.and_then(|e| e.get("reason")),
            after.and_then(|e| e.get("reason")),
            before.unwrap_or(&Value::Null),
            after.unwrap_or(&Value::Null),
            None,
            format!("{key}:reason"),
        );
        return out;
    }
    for field in value_fields(before, after) {
        if matches!(field, "sources" | "params" | "fields")
            || (section == "functions" && field == "arity")
        {
            continue;
        }
        let kind = match field {
            f if f == name_field && matches!(section, "functions" | "labels") => Kind::Name,
            "returns" if section == "functions" => Kind::Returns,
            _ => identity.clone(),
        };
        let part = match field {
            f if f == name_field && section == "structures" => "structure",
            "returns" if annotations => "prototype",
            "description" => "doc",
            _ => field,
        };
        let old = before.and_then(|e| e.get(field));
        let new = after.and_then(|e| e.get(field));
        push(
            field,
            part,
            kind,
            old,
            new,
            before.unwrap_or(&Value::Null),
            after.unwrap_or(&Value::Null),
            identifier.clone(),
            format!("{key}:{field}"),
        );
    }
    if section == "functions" {
        // An absent list leaves the declaration unspecified; an empty one declares (void).
        // Compare counts separately so parameter prose/evidence edits do not change the prototype.
        let count = |entry: Option<&Value>| {
            entry?
                .get("params")?
                .as_array()
                .map(|p| Value::from(p.len()))
        };
        let old = count(before);
        let new = count(after);
        // Public lists have no sources of their own: a chosen arity backs the count, and a variadic
        // function has none, so what backs its ellipsis backs the count before it.
        let (old_entry, new_entry) = (
            before.unwrap_or(&Value::Null),
            after.unwrap_or(&Value::Null),
        );
        let (old_provenance, new_provenance) = if annotations {
            (old_entry, new_entry)
        } else {
            (&old_entry["arity"], &new_entry["arity"])
        };
        let part = if annotations { "prototype" } else { "arity" };
        push(
            "params",
            part,
            Kind::Other,
            old.as_ref(),
            new.as_ref(),
            old_provenance,
            new_provenance,
            identifier.clone(),
            format!("{key}:params"),
        );
    }
    for list in ["params", "fields"] {
        // A kind change must keep every old union member, including coincident offsets.
        let union = list == "fields"
            && [before, after]
                .into_iter()
                .flatten()
                .any(|entry| entry["kind"] == "union");
        let count = [before, after]
            .into_iter()
            .flatten()
            .filter_map(|e| e[list].as_array())
            .map(Vec::len)
            .max()
            .unwrap_or(0);
        // Fields are keyed by offset, so insertion/reordering cannot pair unrelated fields.
        let mut keys = std::collections::BTreeSet::new();
        if list == "fields" {
            for entry in [before, after].into_iter().flatten() {
                for field in entry[list].as_array().into_iter().flatten() {
                    keys.insert(field_key(field, union));
                }
            }
        } else {
            keys.extend((0..count).map(|i| i.to_string()));
        }
        for item in keys {
            let (old, new) = (
                element(before, list, &item, union),
                element(after, list, &item, union),
            );
            let value = new.or(old).unwrap_or(&Value::Null);
            let kind = if list == "params" {
                Kind::Parameter {
                    position: item.parse().unwrap(),
                }
            } else {
                Kind::Field {
                    structure: shown["id"].as_str().unwrap_or(key).into(),
                    offset: field_key(value, false),
                }
            };
            for field in value_fields(old, new) {
                if field == "sources" {
                    continue;
                }
                let part = if annotations && list == "params" {
                    "prototype"
                } else {
                    field
                };
                let (before_provenance, provenance) = if annotations && list == "params" {
                    (before, after)
                } else {
                    (old, new)
                };
                push(
                    &format!("{list}.{item}.{field}"),
                    part,
                    kind.clone(),
                    old.and_then(|v| v.get(field)),
                    new.and_then(|v| v.get(field)),
                    before_provenance.unwrap_or(&Value::Null),
                    provenance.unwrap_or(&Value::Null),
                    value["name"].as_str().map(str::to_string),
                    format!("{key}:{list}[{item}]:{field}"),
                );
            }
        }
    }
    if section == "functions" {
        let old = before.and_then(|e| e.get("arity"));
        let new = after.and_then(|e| e.get("arity"));
        if old.is_some() || new.is_some() {
            out.push(ReviewChoice {
                entry: key.into(),
                function: None,
                field: "arity".into(),
                kind: Kind::Other,
                before: old.and_then(|v| v.get("value")).map(Value::to_string),
                after: new.and_then(|v| v.get("value")).map(Value::to_string),
                sources: new.map(|v| sources(v, "arity")).unwrap_or_default(),
                before_sources: old.map(|v| sources(v, "arity")).unwrap_or_default(),
                guess: None,
                warnings: Vec::new(),
                identifier,
                identifier_lines: Vec::new(),
                identifier_tokens: Vec::new(),
                evidence_lines: Vec::new(),
            });
        }
    }
    if section == "functions" && !annotations {
        let ellipsis = |entry: Option<&Value>| {
            entry
                .filter(|e| e["variadic"] == true && e["params"].is_array())
                .map(|e| sources(e, "variadic"))
        };
        for row in out.iter_mut().filter(|row| row.field == "params") {
            if let Some(backed) = ellipsis(before) {
                row.before_sources = backed;
            }
            if let Some(backed) = ellipsis(after) {
                row.sources = backed;
            }
        }
    }
    out
}

/// Keep every stored value visible, including optional shape and applicability fields.
/// Sources are attached to their values separately by the caller.
fn value_fields<'a>(
    before: Option<&'a Value>,
    after: Option<&'a Value>,
) -> std::collections::BTreeSet<&'a str> {
    [before, after]
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
        .flat_map(|entry| entry.keys().map(String::as_str))
        .collect()
}

/// The same local key used by the entry diff and resolved C subjects.
pub(crate) fn local_key(
    function: u64,
    storage: &atlas_choices::annotations::Storage,
    range: Option<(u64, u64)>,
) -> String {
    format!("{function:#x} {storage} {range:?}")
}

/// Identities projected from the code view, independent of displayed identifier spelling.
#[derive(Clone, Debug)]
pub(crate) enum IdentifierSubject {
    Local(String),
    Global(u64),
    Structure(String),
    Field {
        structure: String,
        offset: u64,
        member: Option<String>,
    },
    Function {
        address: Option<u64>,
        nid: Option<String>,
        /// The shown function's own name in its declaration; false where it is called.
        declaration: bool,
    },
    Parameter {
        address: u64,
        nid: String,
        position: usize,
    },
}

impl IdentifierSubject {
    fn matches(&self, choice: &ReviewChoice) -> bool {
        let address = atlas_format::conventions::address;
        let function = |at: Option<u64>, nid: Option<&str>| {
            address(&choice.entry).is_some_and(|want| at == Some(want))
                || nid.is_some_and(|nid| {
                    // Public entry keys retain applicability beside the function's C name.
                    let name = choice.entry.split(" (").next().unwrap_or(&choice.entry);
                    atlas_shared::nid(name) == nid
                })
        };
        match (self, &choice.kind) {
            (Self::Local(key), Kind::Local { storage }) => key == storage,
            (Self::Global(at), Kind::Global { address: key }) => address(key) == Some(*at),
            (Self::Structure(id), Kind::Structure { id: key }) => id == key,
            (
                Self::Field {
                    structure,
                    offset,
                    member,
                },
                Kind::Field {
                    structure: key,
                    offset: at,
                },
            ) => {
                structure == key
                    && (address(at).or_else(|| at.parse().ok()) == Some(*offset))
                    && member.as_ref().is_none_or(|name| {
                        choice
                            .field
                            .strip_prefix("fields.")
                            .and_then(|s| s.rsplit_once('.'))
                            .is_some_and(|(key, _)| key == name)
                    })
            }
            (Self::Function { address, nid, .. }, Kind::Name | Kind::Returns | Kind::Other) => {
                // Other sections (for example bindings) have no function identifier.
                (choice.kind != Kind::Other || choice.identifier.is_some())
                    && function(*address, nid.as_deref())
            }
            (
                Self::Parameter {
                    address,
                    nid,
                    position,
                },
                Kind::Parameter { position: want },
            ) => position == want && function(Some(*address), Some(nid)),
            _ => false,
        }
    }
}

/// Match resolved symbol identities and instruction addresses in the C already read by review.
/// A source in another image is preserved as evidence but cannot mark a line in this image.
pub(crate) fn locate(
    choices: &mut [ReviewChoice],
    own_image: Option<&str>,
    lines: &[atlas_api::CodeLine],
    subjects: &[Vec<Vec<IdentifierSubject>>],
) -> Vec<atlas_api::ReviewIdentifier> {
    let mut renamed = Vec::new();
    for (index, choice) in choices.iter_mut().enumerate() {
        choice.identifier_lines.clear();
        choice.identifier_tokens.clear();
        choice.evidence_lines.clear();
        let evidence: Vec<_> = choice
            .sources
            .iter()
            .filter_map(|s| match &s.source {
                Source::ModelReading { image, at, .. }
                | Source::Reading {
                    corpus: None,
                    image,
                    at,
                }
                | Source::CallSite {
                    corpus: None,
                    image,
                    at,
                }
                | Source::SonyString { image, at, .. }
                    if own_image.is_some_and(|own| {
                        crate::code::canonical_image(own) == crate::code::canonical_image(image)
                    }) =>
                {
                    atlas_format::conventions::address(at)
                }
                _ => None,
            })
            .collect();
        for (line, row) in lines.iter().enumerate() {
            if let Some(tokens) = subjects.get(line) {
                for (token, subjects) in tokens.iter().enumerate() {
                    if subjects.iter().any(|subject| subject.matches(choice)) {
                        choice.identifier_tokens.push((line, token));
                    }
                }
                if choice
                    .identifier_tokens
                    .last()
                    .is_some_and(|(l, _)| *l == line)
                {
                    choice.identifier_lines.push(line);
                }
            }
            if row.addresses.iter().any(|at| evidence.contains(at)) {
                choice.evidence_lines.push(line);
            }
        }
        if (choice.field == "name"
            || (choice.field == "function" && choice.kind == Kind::Name)
            || (choice.field == "structure" && matches!(choice.kind, Kind::Structure { .. }))
            || choice.field.ends_with(".name"))
            && choice.before != choice.after
        {
            if let Some(after) = &choice.after {
                renamed.push(atlas_api::ReviewIdentifier {
                    choice: index,
                    before: choice.before.clone(),
                    after: after.clone(),
                });
            }
        }
    }
    renamed
}

/// The base image's decompiler reading of each value its files store none of, so the review's
/// Before says what the person saw before the change (`fn_3f0`, `param_1`, `uint8_t`). Found
/// through the same resolved token identities as `locate` in the base side's C, never by
/// spelling: a name is its first token; the return type is what precedes the function's own
/// name in its declaration; a parameter's type is its declaration in the prototype without the
/// name; a local's type is its declaration line without the name. Anything else has no guess.
pub(crate) fn guess(
    choices: &mut [ReviewChoice],
    lines: &[atlas_api::CodeLine],
    subjects: &[Vec<Vec<IdentifierSubject>>],
) {
    for choice in choices.iter_mut() {
        choice.guess = None;
        if choice.before.is_some() || choice.after.is_none() {
            continue;
        }
        // Only a declaration says what a function returns: what precedes a call (`return f()`)
        // is the caller's statement.
        let says = |s: &IdentifierSubject| {
            choice.kind != Kind::Returns
                || matches!(
                    s,
                    IdentifierSubject::Function {
                        declaration: true,
                        ..
                    }
                )
        };
        let first = subjects.iter().enumerate().find_map(|(line, row)| {
            row.iter()
                .position(|found| found.iter().any(|s| s.matches(choice) && says(s)))
                .map(|token| (line, token))
        });
        let Some((row, token)) = first.and_then(|(l, t)| Some((lines.get(l)?, t))) else {
            continue;
        };
        let Some(spelled) = row.tokens.get(token) else {
            continue;
        };
        let whole: String = row.tokens.iter().map(|t| t.text.as_str()).collect();
        let start: usize = row.tokens[..token].iter().map(|t| t.text.len()).sum();
        let end = start + spelled.text.len();
        let field = choice.field.rsplit('.').next().unwrap_or(&choice.field);
        choice.guess = match (&choice.kind, field) {
            (Kind::Returns, _) => Some(squeeze(&whole[..start]))
                .filter(|s| !s.is_empty() && s.chars().all(declarator)),
            (Kind::Name, _) | (_, "name") => {
                Some(spelled.text.trim().to_string()).filter(|s| !s.is_empty())
            }
            (Kind::Parameter { .. }, "type") => parameter_type(&whole, start, end),
            (Kind::Local { .. }, "type") => local_type(&whole, start, end),
            _ => None,
        };
    }
}

/// Characters a C declaration's type is spelled with, short of its brackets.
fn declarator(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '*')
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A parameter's declaration between its list's separators, the name at `start..end` left out:
/// `xunknown1 (*param_1) [32]` is of type `xunknown1 (*) [32]`.
fn parameter_type(line: &str, start: usize, end: usize) -> Option<String> {
    let mut depth = 0usize;
    let mut depths = Vec::with_capacity(line.len());
    for c in line.bytes() {
        depths.push(depth);
        match c {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    let bytes = line.as_bytes();
    let open = (0..start)
        .rev()
        .find(|&i| (bytes[i] == b',' && depths[i] == 1) || (bytes[i] == b'(' && depths[i] == 0))?;
    let close =
        (end..line.len()).find(|&i| (bytes[i] == b',' || bytes[i] == b')') && depths[i] == 1)?;
    let ty = squeeze(&format!("{}{}", &line[open + 1..start], &line[end..close]));
    (!ty.is_empty()).then_some(ty)
}

/// A local's declaration line, `uint32_t uVar3;` or `undefined1 (*pauVar2) [16];`, the name at
/// `start..end` left out. A line that is a statement rather than a declaration has no type.
fn local_type(line: &str, start: usize, end: usize) -> Option<String> {
    let before = line[..start].trim();
    let after = line[end..].trim();
    let head = before.strip_suffix("(*").unwrap_or(before);
    let declares = !head.trim().is_empty()
        && head.split_whitespace().next() != Some("return")
        && head.chars().all(declarator)
        && after.ends_with(';')
        && after
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ')' | '[' | ']' | ' ' | ';' | 'x'));
    let gap = if before.ends_with("(*") { "" } else { " " };
    declares.then(|| squeeze(&format!("{before}{gap}{}", after.trim_end_matches(';'))))
}

fn element<'a>(entry: Option<&'a Value>, list: &str, item: &str, union: bool) -> Option<&'a Value> {
    let entry = entry?;
    if list == "params" {
        entry[list].get(item.parse::<usize>().ok()?)
    } else {
        entry[list]
            .as_array()?
            .iter()
            .find(|f| field_key(f, union) == item)
    }
}

fn field_key(field: &Value, union: bool) -> String {
    let key = if union {
        &field["name"]
    } else {
        &field["offset"]
    };
    key.as_str()
        .map(str::to_string)
        .unwrap_or_else(|| key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{CodeLine, Token, TokenKind};
    use serde_json::json;

    fn model(parts: &[&str]) -> Value {
        json!({"kind":"model-reading", "model":"synthetic/model", "image":"synthetic.sprx",
            "at":"0x104", "insn":"mov eax, 7", "for":parts, "note":"kept verbatim"})
    }

    #[test]
    fn ordinary_choices_retain_both_evidence_sides_with_source_only_and_removal_controls() {
        let old_source = model(&["name", "type", "prototype", "arity", "structure"]);
        let mut new_source = old_source.clone();
        new_source["at"] = json!("0x108");
        new_source["insn"] = json!("mov eax, 9");
        for annotations in [false, true] {
            for section in ["functions", "locals", "globals", "structures"] {
                let mut old = json!({"function":"synthetic_export", "name":"sample_name", "structure":"SampleType",
                    "at":"0x200", "id":"synthetic-id", "type":"int", "returns":"int",
                    "sources":[old_source], "arity":{"value":1,"sources":[old_source]},
                    "params":[{"name":"sample_arg","type":"int","sources":[old_source]}],
                    "fields":[{"offset":0,"name":"sample_field","type":"int","sources":[old_source]}]});
                let mut new = json!({"function":"synthetic_export", "name":"sample_name", "structure":"SampleType",
                    "at":"0x200", "id":"synthetic-id", "type":"int", "returns":"int",
                    "sources":[new_source], "arity":{"value":1,"sources":[new_source]},
                    "params":[{"name":"sample_arg","type":"int","sources":[new_source]}],
                    "fields":[{"offset":0,"name":"sample_field","type":"int","sources":[new_source]}]});
                // Arity belongs to functions; elsewhere it would be an opaque JSON value,
                // whose nested evidence changes the value itself.
                if section != "functions" {
                    old.as_object_mut().unwrap().remove("arity");
                    new.as_object_mut().unwrap().remove("arity");
                }
                let rows = of(
                    annotations,
                    section,
                    "synthetic-key",
                    Some(&old),
                    Some(&new),
                );
                let changed: Vec<_> = rows
                    .iter()
                    .filter(|r| r.before_sources != r.sources)
                    .collect();
                assert!(!changed.is_empty(), "{annotations}/{section}");
                for row in changed {
                    assert_eq!(row.before, row.after, "only evidence changed: {row:?}");
                    assert_eq!(
                        serde_json::from_str::<Value>(&row.before_sources[0].recorded).unwrap(),
                        old_source
                    );
                    assert_eq!(
                        serde_json::from_str::<Value>(&row.sources[0].recorded).unwrap(),
                        new_source
                    );
                }
                // Reverting only the evidence removes every evidence replacement.
                assert!(of(
                    annotations,
                    section,
                    "synthetic-key",
                    Some(&old),
                    Some(&old)
                )
                .iter()
                .all(|r| r.before_sources == r.sources));
                let removed = of(annotations, section, "synthetic-key", Some(&old), None);
                assert!(removed.iter().all(|r| r.sources.is_empty()));
                assert!(removed.iter().any(|r| !r.before_sources.is_empty()));
                let added = of(annotations, section, "synthetic-key", None, Some(&new));
                assert!(added.iter().all(|r| r.before_sources.is_empty()));
                assert!(added.iter().any(|r| !r.sources.is_empty()));
            }
        }
    }

    #[test]
    fn open_reason_changes_retain_each_sides_text_and_evidence_with_controls() {
        let old = json!({"function":"0x100", "item":"local:synthetic", "reason":"Needs a caller", "sources":[model(&["reason"])]});
        let mut new = old.clone();
        new["reason"] = json!("Needs a type");
        new["sources"][0]["at"] = json!("0x108");
        for after in [Some(&new), None] {
            let rows = of(
                true,
                "reading_open",
                "0x100 local:synthetic",
                Some(&old),
                after,
            );
            assert_eq!(rows.len(), 1);
            let reason = &rows[0];
            assert_eq!(
                reason.kind,
                Kind::ReadingOpen {
                    key: "local:synthetic".into(),
                    was: None,
                }
            );
            assert_eq!(reason.before.as_deref(), Some("Needs a caller"));
            assert_eq!(reason.after.as_deref(), after.map(|_| "Needs a type"));
            assert_eq!(
                reason.before_sources[0].source,
                serde_json::from_value(model(&["reason"])).unwrap()
            );
            assert_eq!(reason.sources.len(), usize::from(after.is_some()));
            if after.is_some() {
                assert_ne!(reason.sources, reason.before_sources);
            }
        }
        // Controls: removing old evidence cannot borrow the new evidence; no reason on either
        // side produces no row, and a wrong source part cannot count as reason evidence.
        let mut unsourced = old.clone();
        unsourced["sources"] = json!([model(&["name"])]);
        let rows = of(
            true,
            "reading_open",
            "synthetic",
            Some(&unsourced),
            Some(&new),
        );
        assert!(rows[0].before_sources.is_empty());
        assert_eq!(rows[0].sources.len(), 1);
        assert!(of(true, "reading_open", "synthetic", None, None).is_empty());
    }

    #[test]
    fn a_variadic_functions_count_shows_the_ellipsis_evidence_with_a_fixed_list_control() {
        let entry = |variadic: bool| {
            let mut e = json!({"function":"sceSynthetic", "params":[{"name":"n","type":"int"}],
                "sources":[model(&["variadic"]), model(&["returns"])]});
            if variadic {
                e["variadic"] = json!(true);
            }
            e
        };
        let parts = |before: &Value, after: &Value| {
            let rows = of(false, "functions", "key", Some(before), Some(after));
            let row = rows.into_iter().find(|r| r.field == "params").unwrap();
            [row.before_sources, row.sources]
                .map(|s| s.into_iter().flat_map(|s| s.parts).collect::<Vec<_>>())
        };
        assert_eq!(
            parts(&entry(false), &entry(true)),
            [vec![], vec!["variadic".to_string()]]
        );
        assert_eq!(
            parts(&entry(true), &entry(false)),
            [vec!["variadic".to_string()], vec![]]
        );
    }

    #[test]
    fn parameter_list_presence_and_count_keep_evidence_with_removal_and_unchanged_controls() {
        for annotations in [false, true] {
            let part = if annotations { "prototype" } else { "arity" };
            let source = model(&[part]);
            let mut absent = json!({"function":"sceSynthetic", "name":"read_port", "returns":"int",
                "arity":{"value":0,"sources":[source]}, "sources":[source]});
            let mut empty = absent.clone();
            empty["params"] = json!([]);
            let mut one = empty.clone();
            one["params"] = json!([{"name":"port","type":"int"}]);
            let mut two = one.clone();
            two["params"]
                .as_array_mut()
                .unwrap()
                .push(json!({"name":"count","type":"int"}));
            for (before, after, old, new) in [
                (&absent, &empty, None, Some("0")),
                (&empty, &absent, Some("0"), None),
                (&empty, &empty, Some("0"), Some("0")),
                (&absent, &one, None, Some("1")),
                (&one, &empty, Some("1"), Some("0")),
                (&one, &two, Some("1"), Some("2")),
            ] {
                let rows = of(
                    annotations,
                    "functions",
                    "synthetic-key",
                    Some(before),
                    Some(after),
                );
                let list = rows
                    .iter()
                    .find(|r| r.field == "params")
                    .expect("parameter list choice");
                assert_eq!((list.before.as_deref(), list.after.as_deref()), (old, new));
                assert_eq!(list.kind, Kind::Other);
                for (value, sources) in [(old, &list.before_sources), (new, &list.sources)] {
                    assert_eq!(sources.len(), usize::from(value.is_some()));
                    if value.is_some() {
                        assert_eq!(
                            sources[0].source,
                            serde_json::from_value(source.clone()).unwrap()
                        );
                        assert_eq!(
                            serde_json::from_str::<Value>(&sources[0].recorded).unwrap(),
                            source
                        );
                    }
                }
            }
            // No list on either side makes no list choice.
            assert!(of(
                annotations,
                "functions",
                "synthetic-key",
                Some(&absent),
                Some(&absent)
            )
            .iter()
            .all(|r| r.field != "params"));
            // A removed list keeps its previous evidence, not the remaining entry's evidence.
            absent["sources"] = json!([model(&["returns"])]);
            absent["arity"]["sources"] = json!([model(&["returns"])]);
            let removed = of(
                annotations,
                "functions",
                "synthetic-key",
                Some(&empty),
                Some(&absent),
            );
            assert_eq!(
                removed
                    .iter()
                    .find(|r| r.field == "params")
                    .unwrap()
                    .before_sources
                    .len(),
                1
            );
            assert!(removed
                .iter()
                .find(|r| r.field == "params")
                .unwrap()
                .sources
                .is_empty());
            for evidence in [json!([]), json!([model(&["returns"])])] {
                empty["sources"] = evidence.clone();
                empty["arity"]["sources"] = evidence;
                let rows = of(
                    annotations,
                    "functions",
                    "synthetic-key",
                    Some(&absent),
                    Some(&empty),
                );
                assert!(rows
                    .iter()
                    .find(|r| r.field == "params")
                    .unwrap()
                    .sources
                    .is_empty());
            }
        }
    }

    #[test]
    fn shape_choices_keep_count_size_and_kind_with_unchanged_and_unrelated_evidence_controls() {
        for (section, field, old_value, new_value, kind) in [
            (
                "globals",
                "count",
                json!(4),
                json!(8),
                Kind::Global {
                    address: "0x200".into(),
                },
            ),
            (
                "globals",
                "size",
                json!(4),
                json!(8),
                Kind::Global {
                    address: "0x200".into(),
                },
            ),
            (
                "structures",
                "size",
                json!(4),
                json!(8),
                Kind::Structure {
                    id: "synthetic-structure".into(),
                },
            ),
            (
                "structures",
                "kind",
                json!("structure"),
                json!("union"),
                Kind::Structure {
                    id: "synthetic-structure".into(),
                },
            ),
        ] {
            let source = model(&[field]);
            let old = json!({"at":"0x200", "id":"synthetic-structure", "name":"same_name", "type":"SameType", field:old_value, "sources":[source]});
            let mut new = old.clone();
            new[field] = new_value.clone();
            let inspect = |new: &Value| of(true, section, "synthetic-key", Some(&old), Some(new));
            let rows = inspect(&new);
            let changed: Vec<_> = rows.iter().filter(|r| r.before != r.after).collect();
            assert_eq!(changed.len(), 1, "{section}.{field}: {rows:?}");
            let row = changed[0];
            assert_eq!(row.field, field);
            assert_eq!(row.kind, kind);
            assert_eq!(
                row.before,
                Some(
                    old_value
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| old_value.to_string())
                )
            );
            assert_eq!(
                row.after,
                Some(
                    new_value
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| new_value.to_string())
                )
            );
            assert_eq!(row.sources.len(), 1);
            assert_eq!(row.sources[0].parts, vec![field]);
            assert_eq!(
                serde_json::from_str::<Value>(&row.sources[0].recorded).unwrap(),
                source
            );
            assert_eq!(
                row.sources[0].source,
                serde_json::from_value(source.clone()).unwrap()
            );
            // Reverting just the shape value removes the only changed choice.
            assert!(inspect(&old).iter().all(|r| r.before == r.after));
            // Name/type evidence does not prove a count, extent or structure kind.
            new["sources"] = json!([model(&["name", "type"])]);
            assert!(inspect(&new)
                .iter()
                .find(|r| r.field == field)
                .unwrap()
                .sources
                .is_empty());
            // Removing a value keeps its old evidence, not the remaining name's evidence.
            new.as_object_mut().unwrap().remove(field);
            let rows = inspect(&new);
            let row = rows.iter().find(|r| r.field == field).unwrap();
            assert!(row.after.is_none());
            assert_eq!(
                serde_json::from_str::<Value>(&row.before_sources[0].recorded).unwrap(),
                source
            );
        }
    }

    #[test]
    fn optional_and_nested_values_remain_choices_with_removal_and_source_controls() {
        let entry = json!({"function":"sceSynthetic", "note":"Synthetic note.","unsure":true,"ready":false,
            "when":{"firmware":["0.00"]},"carry":[{"section":"description","paragraphs":[0]}],
            "params":[{"name":"value","type":"int","note":"Parameter note.","unsure":true,
                "doc":"Parameter prose.", "sources":[model(&["doc"])]}]});
        let rows = of(false, "functions", "synthetic-nid", None, Some(&entry));
        for field in [
            "note",
            "unsure",
            "ready",
            "when",
            "carry",
            "params.0.note",
            "params.0.unsure",
            "params.0.doc",
        ] {
            let row = rows.iter().find(|r| r.field == field).unwrap();
            assert!(row.before.is_none() && row.after.is_some(), "{field}");
            // Removing only this field removes its choice in an added entry.
            let mut control = entry.clone();
            let object = if let Some(nested) = field.strip_prefix("params.0.") {
                (control["params"][0].as_object_mut().unwrap(), nested)
            } else {
                (control.as_object_mut().unwrap(), field)
            };
            object.0.remove(object.1);
            assert!(
                of(false, "functions", "synthetic-nid", None, Some(&control))
                    .iter()
                    .all(|r| r.field != field)
            );
        }
        let mut after = entry.clone();
        after["params"][0].as_object_mut().unwrap().remove("doc");
        after["params"][0]["sources"] = json!([model(&["type"])]);
        let removed = of(
            false,
            "functions",
            "synthetic-nid",
            Some(&entry),
            Some(&after),
        );
        let doc = removed.iter().find(|r| r.field == "params.0.doc").unwrap();
        assert_eq!(doc.before_sources[0].parts, vec!["doc"]);
        assert!(doc.sources.is_empty());
        assert!(doc.after.is_none());
        let mut control = entry.clone();
        control["params"][0]["sources"] = json!([]);
        assert!(of(
            false,
            "functions",
            "synthetic-nid",
            Some(&control),
            Some(&after)
        )
        .iter()
        .find(|r| r.field == "params.0.doc")
        .unwrap()
        .before_sources
        .is_empty());
        // Legacy label names use the same name kind as internal annotation functions.
        let label = json!({"address":"0x100","name":"read_port","sources":[model(&["name"])]});
        let rows = of(false, "labels", "0x100", None, Some(&label));
        assert_eq!(
            rows.iter().find(|r| r.field == "name").unwrap().kind,
            Kind::Name
        );
        assert!(of(false, "labels", "0x100", None, None).is_empty());
    }

    #[test]
    fn choices_keep_each_kind_and_exact_evidence_with_person_and_unrelated_part_controls() {
        let source = model(&["name", "type", "prototype", "structure"]);
        for (section, field, bad, good) in [
            ("functions", "name", "readPort", "read_port"),
            ("locals", "name", "portValue", "port_value"),
            ("globals", "name", "portValue", "g_port_value"),
            ("structures", "name", "port_value", "ScePortValue"),
        ] {
            let old = json!({field:good, "type":"int", "at":"0x200", "id":"synthetic-structure", "sources":[source]});
            let mut new = old.clone();
            new[field] = json!(bad);
            let inspect =
                |new: &Value| of(true, section, "synthetic-storage", Some(&old), Some(new));
            let rows = inspect(&new);
            let name = rows.iter().find(|r| r.field == field).unwrap();
            assert_eq!(name.before.as_deref(), Some(good));
            assert_eq!(name.after.as_deref(), Some(bad));
            assert_eq!(
                name.sources[0].source,
                serde_json::from_value(source.clone()).unwrap()
            );
            assert_eq!(
                serde_json::from_str::<Value>(&name.sources[0].recorded).unwrap(),
                source
            );
            assert!(name.warnings[0].contains(&format!("use {good}")));
            assert!(match (&name.kind, section) {
                (Kind::Name, "functions") => true,
                (Kind::Local { storage }, "locals") => storage == "synthetic-storage",
                (Kind::Global { address }, "globals") => address == "0x200",
                (Kind::Structure { id }, "structures") => id == "synthetic-structure",
                _ => false,
            });
            // Same identifier from a person is outside the model policy.
            new["sources"][0]["kind"] = json!("reading");
            new["sources"][0].as_object_mut().unwrap().remove("model");
            assert!(inspect(&new).iter().all(|r| r.warnings.is_empty()));
            // A type citation does not back the identifier's name.
            new["sources"][0] = model(&["type"]);
            let rows = inspect(&new);
            assert!(rows
                .iter()
                .find(|r| r.field == field)
                .unwrap()
                .sources
                .is_empty());
            assert!(rows.iter().all(|r| r.warnings.is_empty()));
            new[field] = json!(good);
            new["sources"][0] = source.clone();
            assert!(inspect(&new).iter().all(|r| r.warnings.is_empty()));
        }
    }

    #[test]
    fn parameters_returns_fields_and_arity_use_their_own_sources_with_removal_controls() {
        let source = model(&["prototype"]);
        let internal = json!({"name":"read_port", "returns":"int", "params":[{"name":"portValue", "type":"int"}], "sources":[source]});
        let rows = of(true, "functions", "0x100", None, Some(&internal));
        assert_eq!(
            rows.iter()
                .find(|r| r.kind == Kind::Returns)
                .unwrap()
                .sources
                .len(),
            1
        );
        let param = rows.iter().find(|r| r.field == "params.0.name").unwrap();
        assert_eq!(param.kind, Kind::Parameter { position: 0 });
        assert!(param.warnings[0].contains("use port_value"));
        assert!(rows
            .iter()
            .find(|r| r.kind == Kind::Name)
            .unwrap()
            .sources
            .is_empty());
        let public = json!({"function":"sceSynthetic", "returns":"int", "sources":[model(&["returns"])],
            "arity":{"value":1,"sources":[model(&["arity"])]},
            "params":[{"name":"port_value","type":"int","sources":[model(&["name"])]}]});
        let rows = of(false, "functions", "synthetic-nid", None, Some(&public));
        assert_eq!(
            rows.iter()
                .find(|r| r.field == "arity")
                .unwrap()
                .sources
                .len(),
            1
        );
        assert_eq!(
            rows.iter()
                .find(|r| r.field == "params.0.name")
                .unwrap()
                .sources
                .len(),
            1
        );
        assert!(rows
            .iter()
            .find(|r| r.field == "params.0.type")
            .unwrap()
            .sources
            .is_empty());
        let structure = json!({"id":"synthetic-structure", "name":"ScePort", "sources":[model(&["structure"])],
            "fields":[{"offset":8,"name":"value","type":"int","sources":[model(&["type"])]}]});
        let rows = of(
            true,
            "structures",
            "synthetic-structure",
            Some(&structure),
            None,
        );
        let field = rows.iter().find(|r| r.field == "fields.8.type").unwrap();
        assert_eq!(
            field.kind,
            Kind::Field {
                structure: "synthetic-structure".into(),
                offset: "8".into()
            }
        );
        assert_eq!(field.before.as_deref(), Some("int"));
        assert_eq!(field.after, None);
        assert_eq!(
            field.before_sources.len(),
            1,
            "removed choices retain their previous evidence"
        );
        assert!(of(true, "structures", "synthetic-structure", None, None).is_empty());
        let mut reordered = structure.clone();
        reordered["fields"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!({"offset":0,"name":"first","type":"int"}));
        let rows = of(
            true,
            "structures",
            "synthetic-structure",
            Some(&structure),
            Some(&reordered),
        );
        let field = rows.iter().find(|r| r.field == "fields.8.name").unwrap();
        assert_eq!(
            field.before, field.after,
            "inserting a field must not shift identity"
        );
    }

    #[test]
    fn freebsd_sources_and_union_members_survive_with_missing_source_and_member_controls() {
        let source = json!({"kind":"freebsd", "commit":"synthetic-commit", "at":"sys/synthetic.h:42", "for":["type"]});
        let mut entry = json!({"kind":"union","id":"synthetic-structure","name":"ScePort",
            "fields":[{"offset":0,"name":"count","type":"int","sources":[source]}, {"offset":0,"name":"bytes","type":"char [4]"}]});
        let inspect =
            |entry: &Value| of(true, "structures", "synthetic-structure", None, Some(entry));
        let rows = inspect(&entry);
        assert_eq!(
            rows.iter()
                .filter(|r| matches!(r.kind, Kind::Field { .. }))
                .count(),
            6
        );
        let field = rows
            .iter()
            .find(|r| r.field == "fields.count.type")
            .unwrap();
        assert!(
            matches!(&field.sources[0].source, Source::Freebsd { file, line:42, .. } if file == "sys/synthetic.h")
        );
        assert_eq!(
            serde_json::from_str::<Value>(&field.sources[0].recorded).unwrap(),
            source
        );
        // Changing a union into a structure must not discard old same-offset members.
        let mut structure = entry.clone();
        structure.as_object_mut().unwrap().remove("kind");
        structure["fields"][1]["offset"] = json!(4);
        let changed = of(
            true,
            "structures",
            "synthetic-structure",
            Some(&entry),
            Some(&structure),
        );
        let moved = changed
            .iter()
            .find(|r| r.field == "fields.bytes.offset")
            .unwrap();
        assert_eq!(moved.before.as_deref(), Some("0"));
        assert_eq!(moved.after.as_deref(), Some("4"));
        let unchanged = of(
            true,
            "structures",
            "synthetic-structure",
            Some(&entry),
            Some(&entry),
        );
        assert!(unchanged.iter().all(|r| r.before == r.after));
        entry["fields"][0]
            .as_object_mut()
            .unwrap()
            .remove("sources");
        assert!(inspect(&entry).iter().all(|r| r.sources.is_empty()));
        entry["fields"].as_array_mut().unwrap().pop();
        assert_eq!(
            inspect(&entry)
                .iter()
                .filter(|r| matches!(r.kind, Kind::Field { .. }))
                .count(),
            3
        );
    }

    fn line(text: &str, kind: TokenKind, addresses: &[u64]) -> CodeLine {
        CodeLine {
            tokens: vec![Token {
                text: text.into(),
                kind,
                said: None,
                subject: None,
                value: None,
            }],
            calls: vec![],
            addresses: addresses.into(),
        }
    }

    #[test]
    fn highlights_use_identifier_tokens_and_image_bound_addresses_with_controls() {
        let entry = json!({"name":"port_value", "sources":[model(&["name"])]});
        let choices = of(true, "locals", "0x100 stack -8", None, Some(&entry));
        let lines = vec![
            line("port_value", TokenKind::Variable, &[]),
            line("port_value_suffix", TokenKind::Variable, &[0x104]),
            line("port_value", TokenKind::Comment, &[0x108]),
        ];
        let subjects = vec![
            vec![IdentifierSubject::Local("0x100 stack -8".into())],
            vec![],
            vec![],
        ];
        let mut mapped = choices.clone();
        let subjects: Vec<_> = subjects.into_iter().map(|row| vec![row]).collect();
        let renamed = locate(&mut mapped, Some("synthetic.sprx"), &lines, &subjects);
        assert_eq!(renamed.len(), 1);
        assert_eq!(renamed[0].after, "port_value");
        assert_eq!(mapped[0].identifier_lines, [0]);
        assert_eq!(mapped[0].evidence_lines, [1]);
        let mut mapped = choices.clone();
        locate(&mut mapped, Some("synthetic-other.sprx"), &lines, &subjects);
        assert!(
            mapped[0].evidence_lines.is_empty(),
            "another image cannot borrow the same address"
        );
        let mut stripped = lines.clone();
        stripped[1].addresses.clear();
        stripped[0].tokens.clear();
        let mut mapped = choices;
        locate(
            &mut mapped,
            Some("synthetic.sprx"),
            &stripped,
            &[vec![], vec![], vec![]],
        );
        assert!(mapped[0].evidence_lines.is_empty());
        assert!(mapped[0].identifier_lines.is_empty());
        let mut unchanged = of(true, "locals", "0x100 stack -8", Some(&entry), Some(&entry));
        assert!(locate(&mut unchanged, Some("synthetic.sprx"), &lines, &subjects).is_empty());
        // A local's function address and a binding's target are identities, not renamed names.
        let mut local = entry.clone();
        local["function"] = json!("0x100");
        let mut mapped = of(true, "locals", "0x100 stack -8", None, Some(&local));
        let renamed = locate(&mut mapped, Some("synthetic.sprx"), &lines, &subjects);
        assert_eq!(renamed.len(), 1);
        assert_eq!(mapped[renamed[0].choice].field, "name");
        local.as_object_mut().unwrap().remove("name");
        let mut mapped = of(true, "locals", "0x100 stack -8", None, Some(&local));
        assert!(locate(&mut mapped, Some("synthetic.sprx"), &lines, &subjects).is_empty());
        let binding = json!({"structure":"SceSynthetic","set":"SyntheticValues"});
        let mut mapped = of(false, "bindings", "synthetic-binding", None, Some(&binding));
        assert!(locate(&mut mapped, Some("synthetic.sprx"), &lines, &subjects).is_empty());
    }

    #[test]
    fn same_spelling_choices_use_storage_address_structure_field_function_and_parameter_identity() {
        let local = json!({"function":"0x100", "stack":"-0x8", "name":"count"});
        let key = local_key(
            0x100,
            &atlas_choices::annotations::Storage::Stack { offset: -8 },
            None,
        );
        let mut choices = of(true, "locals", &key, None, Some(&local));
        choices.extend(of(
            true,
            "globals",
            "0x200",
            None,
            Some(&json!({"at":"0x200", "name":"count"})),
        ));
        choices.extend(of(
            true,
            "structures",
            "synthetic-id",
            None,
            Some(&json!({
                "id":"synthetic-id", "name":"count", "fields":[{"offset":4,"name":"count"}]
            })),
        ));
        choices.extend(of(true, "functions", "0x100", None, Some(&json!({
            "address":"0x100", "name":"count", "returns":"int", "params":[{"name":"count","type":"int"}]
        }))));
        let subjects = vec![
            vec![IdentifierSubject::Local(key)],
            vec![IdentifierSubject::Global(0x200)],
            vec![IdentifierSubject::Structure("synthetic-id".into())],
            vec![IdentifierSubject::Field {
                structure: "synthetic-id".into(),
                offset: 4,
                member: None,
            }],
            vec![IdentifierSubject::Function {
                address: Some(0x100),
                nid: None,
                declaration: true,
            }],
            vec![IdentifierSubject::Parameter {
                address: 0x100,
                nid: String::new(),
                position: 0,
            }],
            // Same spelling, other storage, address, structure, field, function and parameter.
            vec![IdentifierSubject::Local(local_key(
                0x100,
                &atlas_choices::annotations::Storage::Stack { offset: -16 },
                None,
            ))],
            vec![IdentifierSubject::Global(0x208)],
            vec![IdentifierSubject::Structure("other-id".into())],
            vec![IdentifierSubject::Field {
                structure: "other-id".into(),
                offset: 4,
                member: None,
            }],
            vec![IdentifierSubject::Field {
                structure: "synthetic-id".into(),
                offset: 8,
                member: None,
            }],
            vec![IdentifierSubject::Function {
                address: Some(0x300),
                nid: None,
                declaration: false,
            }],
            vec![IdentifierSubject::Parameter {
                address: 0x100,
                nid: String::new(),
                position: 1,
            }],
            vec![IdentifierSubject::Parameter {
                address: 0x300,
                nid: String::new(),
                position: 0,
            }],
            vec![],
        ];
        let subjects: Vec<_> = subjects.into_iter().map(|row| vec![row]).collect();
        let lines: Vec<_> = subjects
            .iter()
            .map(|_| line("count", TokenKind::Variable, &[]))
            .collect();
        let renamed = locate(&mut choices, Some("synthetic.sprx"), &lines, &subjects);
        for choice in &choices {
            let expected = match choice.kind {
                Kind::Local { .. } => 0,
                Kind::Global { .. } => 1,
                Kind::Structure { .. } => 2,
                Kind::Field { .. } => 3,
                Kind::Name | Kind::Returns | Kind::Other => 4,
                Kind::Parameter { .. } => 5,
                Kind::ReadingOpen { .. } => unreachable!(),
            };
            assert_eq!(choice.identifier_lines, [expected], "{choice:?}");
        }
        assert_eq!(renamed.len(), 6);
        // Renames retain the exact choice index even when all after spellings coincide.
        for rename in renamed {
            assert_eq!(choices[rename.choice].after.as_deref(), Some("count"));
            assert_eq!(choices[rename.choice].identifier_lines.len(), 1);
        }
        let mut stripped = choices.clone();
        locate(&mut stripped, Some("synthetic.sprx"), &lines, &[]);
        assert!(stripped.iter().all(|c| c.identifier_lines.is_empty()));
    }

    #[test]
    fn public_nids_and_union_members_keep_identity_with_same_spelling_controls() {
        let mut choices = of(
            false,
            "functions",
            "syntheticExport (when synthetic scope)",
            None,
            Some(&json!({"function":"syntheticExport", "params":[{"name":"count"}]})),
        );
        choices.extend(of(true, "structures", "synthetic-union", None, Some(&json!({"id":"synthetic-union", "name":"SyntheticUnion", "kind":"union", "fields":[{"name":"count","offset":0},{"name":"other","offset":0}]}))));
        let subjects = vec![
            vec![IdentifierSubject::Function {
                address: None,
                nid: Some(atlas_shared::nid("syntheticExport")),
                declaration: true,
            }],
            vec![IdentifierSubject::Function {
                address: None,
                nid: Some(atlas_shared::nid("otherExport")),
                declaration: false,
            }],
            vec![IdentifierSubject::Parameter {
                address: 0x100,
                nid: atlas_shared::nid("syntheticExport"),
                position: 0,
            }],
            vec![IdentifierSubject::Parameter {
                address: 0x100,
                nid: atlas_shared::nid("otherExport"),
                position: 0,
            }],
            vec![IdentifierSubject::Field {
                structure: "synthetic-union".into(),
                offset: 0,
                member: Some("count".into()),
            }],
            vec![IdentifierSubject::Field {
                structure: "synthetic-union".into(),
                offset: 0,
                member: Some("other".into()),
            }],
        ];
        let subjects: Vec<_> = subjects.into_iter().map(|row| vec![row]).collect();
        let lines: Vec<_> = subjects
            .iter()
            .map(|_| line("count", TokenKind::Variable, &[]))
            .collect();
        locate(&mut choices, None, &lines, &subjects);
        let name = choices.iter().find(|c| c.kind == Kind::Name).unwrap();
        assert_eq!(name.identifier_lines, [0]);
        let parameter = choices.iter().find(|c| c.field == "params.0.name").unwrap();
        assert_eq!(parameter.identifier_lines, [2]);
        let field = choices
            .iter()
            .find(|c| c.field == "fields.count.name")
            .unwrap();
        assert_eq!(field.identifier_lines, [4]);
        let other = choices
            .iter()
            .find(|c| c.field == "fields.other.name")
            .unwrap();
        assert_eq!(other.identifier_lines, [5]);
        // A binding key can have the function's spelling without naming that function.
        let mut binding = of(
            false,
            "bindings",
            "syntheticExport",
            None,
            Some(&json!({
                "structure":"SyntheticUnion", "set":"SyntheticValues"
            })),
        );
        locate(&mut binding, None, &lines, &subjects);
        assert!(binding.iter().all(|c| c.identifier_lines.is_empty()));
    }
}
