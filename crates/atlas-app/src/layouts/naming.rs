// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Naming (ps4-abi doc-5 §7.4, ABI-77).

use super::*;

/// A name proposed for the structure or a field, and the source taking it writes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NameProposal {
    /// 1-based.
    pub rank: usize,
    pub name: String,
    /// What proposed it, in a few words.
    pub what: String,
    pub source: Value,
}

/// Where a name is proposed: for the structure, or for one of its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Structure,
    Field(usize),
}

/// The names proposed for the structure, from the function whose argument the layout is; or for a
/// field, from where its contents go and the log strings printing them.
pub fn name_proposals(session: &Session, m: &Model, what: Named) -> Vec<NameProposal> {
    let found: Vec<(String, Value, String)> = match what {
        Named::Structure => session
            .structure_proposals(&m.keys[0])
            .into_iter()
            .map(|(name, source)| (name, source, "argument-flow".to_string()))
            .collect(),
        Named::Field(i) => match m.fields.get(i).and_then(span) {
            Some((offset, _)) => session.field_proposals(&m.keys, offset),
            None => Vec::new(),
        },
    };
    found
        .into_iter()
        .take(9)
        .enumerate()
        .map(|(n, (name, source, what))| NameProposal {
            rank: n + 1,
            name,
            what,
            source,
        })
        .collect()
}

/// The fields with field `i` typed `s`, its width's worth, and filler after it for the rest. A
/// field named by its offset alone is `field<offset>` now; a name a person gave stays with its
/// source. The type's source is the access.
pub fn with_type(m: &Model, i: usize, s: &TypeSuggestion) -> Vec<Value> {
    let Some((offset, end)) = m.fields.get(i).and_then(span) else {
        return m.fields.clone();
    };
    let old = &m.fields[i];
    let name = old["name"].as_str().unwrap_or("");
    let mechanical = name == format!("field{offset}") || name == format!("unmeasured{offset}");
    let mut sources: Vec<Value> = Vec::new();
    let name = if mechanical {
        sources.push(json!({"for": ["name"], "kind": "measurement",
                            "fact": format!("the offset, {offset}")}));
        format!("field{offset}")
    } else {
        for src in old["sources"].as_array().into_iter().flatten() {
            if src["for"]
                .as_array()
                .is_some_and(|f| f.iter().any(|p| p == "name"))
            {
                let mut src = src.clone();
                src["for"] = json!(["name"]);
                sources.push(src);
            }
        }
        name.to_string()
    };
    sources.push(json!({"for": ["type"], "kind": "measurement",
        "fact": format!("{}; the signedness is a person's choice", s.why)}));
    let mut fields = m.fields.clone();
    let mut replaced = vec![json!({"offset": offset, "name": name, "type": s.ty,
                                   "sources": sources})];
    if offset + s.width < end {
        let at = offset + s.width;
        replaced.push(filler(
            at,
            end - at,
            format!(
                "bytes {at}..{} after the {}-byte access at {offset}; no type measured for them",
                end - 1,
                s.width
            ),
        ));
    }
    fields.splice(i..i + 1, replaced);
    fields
}
