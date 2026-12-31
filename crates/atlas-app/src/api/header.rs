//! ATL-55.10 (board `Header`): the declarations of a library's own header, each by the
//! generator's own lines of it. A function's are the block the header carries for it
//! ([`crate::preview::Preview::header_block`], the code that writes the header), found in the
//! file; a structure's run from the link to its evidence the generator writes above it to the
//! blank line after its asserts. What each says of its entry is the session's: a function whose
//! header line declares less than its entry (the argument list left out), whether its entry is
//! marked ready, and a structure's fields, those of them filler, and its size.

use atlas_format::measured::StructureRecord as _;

use atlas_api::{DeclarationKind, FunctionId, HeaderDeclaration};

use crate::code::record_image;
use crate::workbench::Workbench;

/// The name the generator gives a region no access gave a type (`unmeasured8`): its filler.
const FILLER: &str = "unmeasured";

/// Where `block` starts among `lines`, as a run of whole lines.
fn find(lines: &[&str], block: &[String]) -> Option<usize> {
    if block.is_empty() || block.len() > lines.len() {
        return None;
    }
    (0..=lines.len() - block.len())
        .find(|&i| block.iter().zip(&lines[i..]).all(|(b, l)| b.as_str() == *l))
}

/// A structure's span: from the line `head` to the blank line after it, or the file's end.
fn span_from(lines: &[&str], head: &str) -> Option<(usize, usize)> {
    let first = lines.iter().position(|l| l.trim_end() == head)?;
    let end = lines[first..]
        .iter()
        .position(|l| l.trim().is_empty())
        .map_or(lines.len(), |n| first + n);
    Some((first, end))
}

/// A structure's fields and filler, as its definition says, and its size, as its assert in the
/// file says (the generator writes every structure's asserts after them all).
fn shape(lines: &[&str], name: &str) -> (u32, u32, Option<u64>) {
    let open = format!("struct {name} {{");
    let mut inside = false;
    let (mut fields, mut filler) = (0, 0);
    let mut size = None;
    let sizeof = format!("_Static_assert(sizeof({name}) == ");
    for l in lines {
        let t = l.trim();
        if t == open {
            inside = true;
            continue;
        }
        if inside && t.starts_with("};") {
            inside = false;
            continue;
        }
        let declarator = t.split("/*").next().unwrap_or(t).trim_end();
        if inside && declarator.ends_with(';') {
            fields += 1;
            if declarator
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|w| w.starts_with(FILLER))
            {
                filler += 1;
            }
        }
        if let Some(rest) = t.strip_prefix(&sizeof) {
            size = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|n| n.parse().ok());
        }
    }
    (fields, filler, size)
}

/// Where each function `declared` (its name and its NID) stands in `library`'s own header `text`:
/// from the link to its evidence the generator writes above a measured function's block to the
/// blank line after it; a function it writes no link for, by the block the header carries for it
/// (`block`, the generator's own code), found whole. Read once over the file, however many
/// functions it declares.
pub fn function_spans(
    target: atlas_generate::platform::Target,
    library: &str,
    text: &str,
    declared: Vec<(String, String)>,
    mut block: impl FnMut(&str) -> Result<Vec<String>, String>,
) -> Vec<(String, String, usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let links: std::collections::HashMap<&str, usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("/* evidence: "))
        .map(|(k, l)| (*l, k))
        .collect();
    let mut out = Vec::new();
    for (name, nid) in declared {
        let link = format!(
            "/* evidence: {} */",
            atlas_generate::reader::evidence_url(target, library, &name)
        );
        let span = match links.get(link.as_str()) {
            Some(&first) => span_from(&lines[first..], &link).map(|(a, b)| (first + a, first + b)),
            None => block(&nid)
                .ok()
                .and_then(|b| find(&lines, &b).map(|first| (first, first + b.len()))),
        };
        if let Some((first, end)) = span {
            out.push((name, nid, first, end));
        }
    }
    out
}

/// Every declaration of `library`'s own header `text`: each function at its span
/// ([`function_spans`]), and each structure of the session's names, in the file's order.
pub fn declarations(
    library: &str,
    text: &str,
    spans: Vec<(String, String, usize, usize)>,
    wb: &Workbench,
) -> Vec<HeaderDeclaration> {
    let target = atlas_generate::platform::Target::of(wb.session.measured());
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (name, nid, first, end) in spans {
        let says_less = wb
            .session
            .carried(&nid)
            .ok()
            .filter(|_| wb.session.libc_declaration(&nid).is_none())
            .is_some_and(|c| super::function::in_header(&c).differs.is_some());
        // Read from its entry, not the library's progress, which the header has no need to build.
        let ready = wb
            .session
            .function_entry_of(&nid)
            .is_some_and(|e| e.rest.get("ready") == Some(&serde_json::Value::Bool(true)));
        out.push(HeaderDeclaration {
            evidence: function_evidence(wb, &nid, &name).into(),
            kind: DeclarationKind::Function,
            name,
            function: Some(FunctionId::base(library.to_string(), nid)),
            layout: None,
            first,
            end,
            says_less,
            ready,
            fields: 0,
            filler: 0,
            size: None,
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    let rows = wb.session.structures();
    for row in &rows {
        let Some(name) = row.name.clone() else {
            continue;
        };
        if !seen.insert(name.clone()) {
            continue;
        }
        let head = format!(
            "/* evidence: {} */",
            atlas_generate::type_pages::evidence_url(target, &name)
        );
        let Some((first, end)) = span_from(&lines, &head) else {
            continue;
        };
        let layout = rows
            .iter()
            .find(|r| r.name.as_deref() == Some(name.as_str()) && !r.key.is_empty())
            .map(|r| r.key.clone());
        let ready = layout
            .as_deref()
            .and_then(|k| wb.session.structure_entry_of(k))
            .is_some_and(|e| e.rest.get("ready") == Some(&serde_json::Value::Bool(true)));
        let (fields, filler, _) = shape(&lines[first..end], &name);
        let (_, _, size) = shape(&lines, &name);
        out.push(HeaderDeclaration {
            evidence: structure_evidence(wb, layout.as_deref()).into(),
            kind: DeclarationKind::Structure,
            name,
            function: None,
            layout,
            first,
            end,
            says_less: false,
            ready,
            fields,
            filler,
            size,
        });
    }
    out.sort_by_key(|d| d.first);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block is found where its lines stand whole, and nowhere else; the control: a block one
    /// of whose lines differs is not found.
    #[test]
    fn a_block_is_found_by_its_whole_lines() {
        let lines = ["a", "b", "c", "b", "d"];
        let block = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(find(&lines, &block(&["b", "d"])), Some(3));
        assert_eq!(find(&lines, &block(&["a"])), Some(0));
        assert_eq!(find(&lines, &block(&["b", "x"])), None);
        assert_eq!(find(&lines, &[]), None);
    }

    /// A structure's fields, its filler and its size, read from its definition and its assert;
    /// the control: a structure with no filler counts none.
    #[test]
    fn a_structure_s_shape_is_its_fields_filler_and_size() {
        let text = [
            "/* evidence: x */",
            "struct TinyObject {",
            "\tuint8_t unmeasured0[4];  /* +0x00 */",
            "\tint32_t mode;  /* +0x04 */",
            "\tuint8_t unmeasured8[16];  /* +0x08 */",
            "};",
            "typedef struct TinyObject TinyObject;",
            "_Static_assert(sizeof(TinyObject) == 24,",
            "               \"TinyObject is 24 bytes.\");",
            "",
            "after",
        ];
        assert_eq!(span_from(&text, "/* evidence: x */"), Some((0, 9)));
        assert_eq!(shape(&text[..7], "TinyObject"), (3, 2, None));
        assert_eq!(shape(&text, "TinyObject"), (3, 2, Some(24)));
        let plain = ["struct S {", "\tint32_t mode;", "};"];
        assert_eq!(shape(&plain, "S"), (1, 0, None));
    }
}

/// The declaration's own inputs, read without building progress or decompiling its library.
fn function_evidence(wb: &Workbench, nid: &str, name: &str) -> Vec<atlas_api::HeaderEvidence> {
    let session = &wb.session;
    let known = serde_json::json!({"function": name});
    let entry = session
        .function_entry(nid)
        .map(|i| &session.list("functions")[i])
        .or(Some(&known));
    function_facts(session.measured(), entry, nid, session.freebsd_trees())
}

fn function_facts(
    measured: &serde_json::Value,
    entry: Option<&serde_json::Value>,
    nid: &str,
    trees: &[atlas_external::Tree],
) -> Vec<atlas_api::HeaderEvidence> {
    use atlas_api::{Element, Fact, HeaderEvidence, HeaderFact, Origin, Registers};
    let record = &measured["functions"][nid];
    let image = record_image(measured, record);
    let at = record["address"]
        .as_str()
        .and_then(address)
        .map(|address| atlas_api::Where::Code {
            module: image.to_string(),
            address,
        })
        .into_iter()
        .collect::<Vec<_>>();
    let mut out = Vec::new();
    if let Some(entry) = entry {
        if entry["function"]
            .as_str()
            .is_some_and(|name| atlas_shared::nid(name) == nid)
        {
            out.push(HeaderEvidence {
                fact: HeaderFact::NameHashes {
                    nid: nid.to_string(),
                },
                origin: Origin::Measured,
                source: None,
                at: at.clone(),
                precise: format!(
                    "{} hashes to {nid}",
                    entry["function"].as_str().unwrap_or_default()
                ),
            });
        }
        chosen(&mut out, entry, "returns", Element::ReturnType, trees);
        chosen(
            &mut out,
            &entry["arity"],
            "value",
            Element::ExactCount,
            trees,
        );
        chosen(&mut out, entry, "variadic", Element::Variadic, trees);
        for (position, param) in entry["params"].as_array().into_iter().flatten().enumerate() {
            for (key, part) in [
                ("name", atlas_api::ArgPart::Name),
                ("type", atlas_api::ArgPart::Type),
            ] {
                chosen(
                    &mut out,
                    param,
                    key,
                    Element::Argument { position, part },
                    trees,
                );
            }
        }
    }
    for (key, of) in [
        ("arity", Registers::Integer),
        ("float_arity", Registers::Float),
        ("stack_arity", Registers::Stack),
    ] {
        let bounds = &record[key];
        let (floor, table) = crate::findings::floors(record, key);
        let ceiling = bounds["ceiling"]["value"].as_u64();
        if floor.is_some() || ceiling.is_some() {
            out.push(HeaderEvidence {
                fact: HeaderFact::Measured {
                    value: Fact::Count {
                        of,
                        floor,
                        table,
                        ceiling,
                        callers: bounds["ceiling"]["callers"].as_array().map_or(0, Vec::len),
                    },
                },
                origin: Origin::Measured,
                source: None,
                at: at.clone(),
                precise: bounds.to_string(),
            });
        }
    }
    out
}

fn address(text: &str) -> Option<u64> {
    u64::from_str_radix(text.trim_start_matches("0x"), 16).ok()
}

/// Only the values a source actually backs are said to rest on it.
fn chosen(
    out: &mut Vec<atlas_api::HeaderEvidence>,
    entry: &serde_json::Value,
    key: &str,
    element: atlas_api::Element,
    trees: &[atlas_external::Tree],
) {
    let value = match &entry[key] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        _ => return,
    };
    let backed = if element == atlas_api::Element::ExactCount {
        "arity"
    } else {
        key
    };
    for source in entry["sources"].as_array().into_iter().flatten() {
        if !source["for"]
            .as_array()
            .is_some_and(|parts| parts.iter().any(|p| p.as_str() == Some(backed)))
        {
            continue;
        }
        out.push(atlas_api::HeaderEvidence {
            fact: atlas_api::HeaderFact::Chosen {
                element: element.clone(),
                value: value.to_string(),
            },
            origin: atlas_api::Origin::of_kind(source["kind"].as_str().unwrap_or_default()),
            source: Some(header_source(source, trees)),
            at: Vec::new(),
            precise: atlas_choices::names::describe_source(source),
        });
    }
}

fn structure_evidence(wb: &Workbench, key: Option<&str>) -> Vec<atlas_api::HeaderEvidence> {
    let Some(key) = key else { return Vec::new() };
    let measured = wb.session.measured();
    let entry = wb.session.structure_entry_of(key);
    let keys = entry
        .as_ref()
        .map(|e| e.measured_keys())
        .filter(|keys| !keys.is_empty())
        .unwrap_or_else(|| vec![key]);
    // The size one of them has, by a length its entry cites as well (atl-107.95).
    structure_facts(measured, &keys, |key| wb.session.sized(key).map(|(b, _)| b))
}

fn structure_facts(
    measured: &serde_json::Value,
    keys: &[&str],
    sized: impl Fn(&str) -> Option<u64>,
) -> Vec<atlas_api::HeaderEvidence> {
    let known = keys.iter().flat_map(|key| {
        let record = measured["structures"][*key].structure().into_owned();
        atlas_format::hardware::console_known(&record)
    });
    let known = known.map(|k| atlas_api::HeaderEvidence {
        fact: atlas_api::HeaderFact::Known {
            offset: k.offset,
            said: k.said(),
        },
        origin: atlas_api::Origin::Measured,
        source: None,
        at: Vec::new(),
        precise: k.lines().join("\n"),
    });
    keys.iter()
        .copied()
        .flat_map(|key| {
            let record = &measured["structures"][key];
            let image = record_image(measured, record);
            let own = record["accesses"].as_array().cloned().unwrap_or_default();
            // What only the code was read making, after the runs' (atl-107.87).
            let size = sized(key);
            let read = atlas_choices::reach::accesses(&record.structure(), size)
                .into_iter()
                .filter_map(|a| Some((atlas_choices::reach::said(&a)?, a)));
            own.into_iter()
                .map(|a| (a, None))
                .chain(read.map(|(said, a)| (serde_json::json!(a), Some(said))))
                .map(move |(a, read)| (a, read, image))
                .collect::<Vec<_>>()
        })
        .filter_map(|(a, read, image)| {
            Some(atlas_api::HeaderEvidence {
                fact: atlas_api::HeaderFact::Access {
                    offset: a["offset"].as_i64()?,
                    width: a["width"].as_u64()?,
                    access: a["access"].as_str()?.to_string(),
                    read: read.clone(),
                },
                origin: atlas_api::Origin::Measured,
                source: None,
                at: a["at"]
                    .as_str()
                    .and_then(address)
                    .map(|address| atlas_api::Where::Code {
                        module: image.to_string(),
                        address,
                    })
                    .into_iter()
                    .collect(),
                precise: read.unwrap_or_else(|| a.to_string()),
            })
        })
        .chain(known)
        .collect()
}

#[cfg(test)]
mod evidence_tests {
    use super::*;
    use atlas_api::{ArgPart, Element, HeaderFact, Origin};
    use serde_json::json;

    /// Alternate-only records keep their own image; removing provenance restores the base.
    #[test]
    fn alternate_records_keep_their_image() {
        let mut measured = json!({"image": {"source_path": "/base.sprx"},
        "functions": {"n": {"only_in": "alternate.sprx", "address": "0x20", "arity": {"floor": {"value": 1}}}},
        "structures": {"s": {"only_in": "alternate.sprx", "accesses": [{"offset": 0, "width": 4, "access": "read", "at": "0x30"}]}}});
        for expected in ["alternate.sprx", "base.sprx"] {
            let functions = function_facts(&measured, None, "n", &[]);
            let structures = structure_facts(&measured, &["s"], |_| None);
            for facts in [functions, structures] {
                assert!(!facts.is_empty());
                assert!(facts.iter().all(|e| matches!(&e.at[..], [atlas_api::Where::Code {module, ..}] if module == expected)));
            }
            measured["functions"]["n"]
                .as_object_mut()
                .unwrap()
                .remove("only_in");
            measured["structures"]["s"]
                .as_object_mut()
                .unwrap()
                .remove("only_in");
        }
    }

    /// Prose cannot supply or change a flow's structured facts.
    #[test]
    fn flow_facts_do_not_read_prose() {
        let mut source = json!({"kind": "argument-flow", "chain": "old prose",
        "flow": {"callees": ["syntheticCallee"], "named": "names"}});
        let expected = atlas_api::By::Flow {
            callees: vec!["syntheticCallee".into()],
            named: Some("names".into()),
        };
        assert_eq!(header_source(&source, &[]), expected);
        source["chain"] =
            json!("argument 0 reaches parameter 0 of forged; that parameter is x from FreeBSD");
        assert_eq!(header_source(&source, &[]), expected);
        source.as_object_mut().unwrap().remove("flow");
        assert_eq!(
            header_source(&source, &[]),
            atlas_api::By::Flow {
                callees: vec![],
                named: None
            }
        );
    }

    /// Removing a source removes its claim; changing the name removes hash evidence, and
    /// deleting the measured bounds removes the count. No source description becomes a fact.
    #[test]
    fn declaration_facts_keep_their_values_sources_and_locations() {
        let nid = atlas_shared::nid("syntheticHeader");
        let measured = json!({"image": {"source_path": "synthetic.sprx"}, "functions": {
            &nid: {"address": "0x20", "arity": {"floor": {"value": 1}}}
        }});
        let entry = json!({"function": "syntheticHeader", "params": [{"name": "mode", "type": "int32_t", "sources": [
            {"for": ["type"], "kind": "reading", "image": "synthetic.sprx", "at": "0x40"}
        ]}]});
        let facts = function_facts(&measured, Some(&entry), &nid, &[]);
        assert!(facts.iter().any(
            |e| matches!(&e.fact, HeaderFact::NameHashes { nid: n } if n == &nid)
                && !e.at.is_empty()
        ));
        let chosen = |facts: &[atlas_api::HeaderEvidence]| {
            facts
                .iter()
                .filter(|e| matches!(e.fact, HeaderFact::Chosen { .. }))
                .cloned()
                .collect::<Vec<_>>()
        };
        let backed = chosen(&facts);
        assert_eq!(backed.len(), 1, "the source backs the type alone");
        assert_eq!(
            backed[0].fact,
            HeaderFact::Chosen {
                element: Element::Argument {
                    position: 0,
                    part: ArgPart::Type
                },
                value: "int32_t".into()
            }
        );
        assert_eq!(backed[0].origin, Origin::Person);
        assert!(backed[0].source.is_some());
        assert!(!backed[0].precise.is_empty());
        let mut unbacked = entry.clone();
        unbacked["params"][0]["sources"] = json!([]);
        assert!(chosen(&function_facts(&measured, Some(&unbacked), &nid, &[])).is_empty());
        let mut renamed = entry;
        renamed["function"] = json!("anotherSyntheticHeader");
        assert!(!function_facts(&measured, Some(&renamed), &nid, &[])
            .iter()
            .any(|e| matches!(e.fact, HeaderFact::NameHashes { .. })));
        let counts = |m: &serde_json::Value| {
            function_facts(m, None, &nid, &[])
                .into_iter()
                .filter(|e| matches!(e.fact, HeaderFact::Measured { .. }))
                .count()
        };
        assert_eq!(counts(&measured), 1);
        assert_eq!(counts(&json!({})), 0);
    }
}

/// Flow facts are carried by the producer; legacy prose supplies no structured claim.
fn header_source(source: &serde_json::Value, trees: &[atlas_external::Tree]) -> atlas_api::By {
    if source["kind"] == "argument-flow" {
        atlas_api::By::Flow {
            callees: source["flow"]["callees"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            named: source["flow"]["named"].as_str().map(str::to_string),
        }
    } else {
        crate::cite::by(source, trees)
    }
}
