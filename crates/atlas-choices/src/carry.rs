// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-40's refusals of a names file: a FreeBSD page a person matched, and the sections carried
//! from it, held to the pinned trees and to the measurement. The pages, their paragraphs and the
//! rule for each section are atlas-external's ([`atlas_external::freebsd_carry`]); the refusals of
//! a names document are here.

use serde_json::{Map, Value};

use atlas_external::freebsd_carry::{
    carry, chosen, error_faults, matched, section_faults, Chosen, SECTIONS,
};
use atlas_external::freebsd_doc::Docs;

use crate::names::Fault;

/// Whether any function of `names_doc` names a FreeBSD page or carries a section: only then does
/// `check` read the pinned trees for them (ps4-abi decision-40).
pub fn has_carry(names_doc: &Map<String, Value>) -> bool {
    names_doc
        .get("functions")
        .and_then(Value::as_array)
        .is_some_and(|fs| {
            fs.iter()
                .any(|f| f.get("freebsd_page").is_some() || f.get("carry").is_some())
        })
}

/// Every refusal of ps4-abi decision-40 in `names_doc`, measured as `measured`, with `known` a NID's export
/// name: a `freebsd_page` no pinned tree has (`freebsd-page-not-pinned`), a carry from a page
/// matched neither by measurement nor by a person (`carry-unmatched`), and each
/// [`section_faults`]. The shapes are `names::check`'s.
pub fn faults(
    names_doc: &Map<String, Value>,
    measured: &Value,
    known: &dyn Fn(&str) -> Option<String>,
    docs: &Docs,
) -> Vec<Fault> {
    let mut out = Vec::new();
    for entry in names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(function) = entry["function"].as_str() else {
            continue;
        };
        let at = format!("functions.{function}");
        if let Chosen::Page(name, section) = chosen(Some(entry)) {
            if !docs.has_page(name, section) {
                out.push(Fault { arguments: None,
                    at: format!("{at}.freebsd_page"),
                    code: "freebsd-page-not-pinned",
                    message: format!(
                        "{name}({section}) is no page in a FreeBSD tree pins.toml pins (decision-40)"
                    ),
                });
            }
        }
        let carried = carry(Some(entry));
        if carried.is_empty() {
            continue;
        }
        let nid = atlas_shared::nid(function);
        let record = measured["functions"].get(&nid);
        let Some(m) = matched(docs, &nid, record, Some(entry), known) else {
            out.push(Fault {
                arguments: None,
                at: format!("{at}.carry"),
                code: "carry-unmatched",
                message: "no FreeBSD page is matched to the function, by measurement or by a \
                          person's freebsd_page: nothing can be carried (decision-40)"
                    .into(),
            });
            continue;
        };
        let text = match docs.carried_text(&m) {
            Ok(t) => t,
            Err(why) => {
                out.push(Fault {
                    arguments: None,
                    at: format!("{at}.carry"),
                    code: "carry-not-transposed",
                    message: why,
                });
                continue;
            }
        };
        for (i, c) in carried.iter().enumerate() {
            if !SECTIONS.contains(&c.section) {
                continue; // names::check reports it.
            }
            // orbatlas decision-17: an errno-wrapper's ERRORS, entry by entry.
            let faults = if c.errors.is_empty() {
                section_faults(entry, record, &m, &text, c.section, &c.paragraphs)
            } else {
                error_faults(entry, &m, &text, &c.errors)
            };
            for (code, message) in faults {
                out.push(Fault {
                    arguments: None,
                    at: format!("{at}.carry[{i}]"),
                    code,
                    message,
                });
            }
        }
    }
    out
}
