// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which header declares a function (ps4-abi ABI-154), and the section of what a header declares from
//! measurement alone.

use super::*;

/// Whether `name` can be a C identifier, and so a declaration's name.
pub(super) fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Which header of a library declares a function (ps4-abi ABI-154): the base image's, or the header of the
/// system image it is only in ([`crate::roots::system_image`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderOf<'m> {
    Base,
    System(&'m str),
}

impl<'m> HeaderOf<'m> {
    pub fn of(measured: &'m Value, nid: &str) -> HeaderOf<'m> {
        match crate::roots::system_image(measured, nid) {
            Some(image) => HeaderOf::System(image),
            None => HeaderOf::Base,
        }
    }

    pub(super) fn of_entry(measured: &'m Value, entry: &Value) -> HeaderOf<'m> {
        HeaderOf::of(
            measured,
            &atlas_shared::nid(entry["function"].as_str().unwrap_or("")),
        )
    }

    /// The header, as `#include` names it, of `library`'s functions of this part.
    pub fn header(self, target: crate::platform::Target, library: &str) -> String {
        match self {
            HeaderOf::Base => target.header(&format!("{library}.h")),
            HeaderOf::System(image) => crate::roots::system_header(target, image),
        }
    }
}

/// Each system image of `measured`, with how many functions only that image exports.
pub(super) fn system_only_counts(measured: &Value) -> BTreeMap<&str, usize> {
    let mut out = BTreeMap::new();
    for (nid, _) in measured["functions"].as_object().into_iter().flatten() {
        if let HeaderOf::System(image) = HeaderOf::of(measured, nid) {
            *out.entry(image).or_insert(0) += 1;
        }
    }
    out
}

/// As [`measured_alone`] for `nid` alone: the name its header declares it under from its
/// measurement alone (ps4-abi decision-14), or `None` where it does not (ATL-56.1: one function's
/// answer without every export's record read).
pub fn measured_alone_as(
    measured: &Value,
    names_doc: &Map<String, Value>,
    known: &BTreeMap<String, String>,
    nid: &str,
) -> Option<String> {
    let named = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| e["function"].as_str())
        .any(|n| atlas_shared::nid(n) == nid);
    let record = measured["functions"].get(nid).filter(|_| !named)?;
    let name = known
        .get(nid)
        .filter(|n| identifier(n) && names::is_sony_api(n))?;
    not_declarable(&record.function())
        .is_none()
        .then(|| name.clone())
}

/// Every measured function no entry of `named` declares whose known name is a C identifier with the
/// sce prefix, as (name, NID, record) sorted by name; and how many more have no sce prefix.
pub(super) fn alone_candidates<'m>(
    measured: &'m Value,
    named: &[&Value],
    known: &'m BTreeMap<String, String>,
    part: Option<HeaderOf>,
) -> (Vec<(&'m str, &'m str, &'m Value)>, usize) {
    let named: BTreeSet<String> = named
        .iter()
        .filter_map(|e| e["function"].as_str())
        .map(atlas_shared::nid)
        .collect();
    let mut candidates: Vec<(&str, &str, &Value)> = measured["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(nid, _)| !named.contains(nid.as_str()))
        .filter(|(nid, _)| part.is_none_or(|p| HeaderOf::of(measured, nid) == p))
        .filter_map(|(nid, r)| Some((known.get(nid)?.as_str(), nid.as_str(), r)))
        .filter(|(name, _, _)| identifier(name))
        .collect();
    let not_sony = candidates.len();
    candidates.retain(|(name, _, _)| names::is_sony_api(name));
    let not_sony = not_sony - candidates.len();
    candidates.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    (candidates, not_sony)
}

/// The functions a header declares from measurement alone (ps4-abi decision-14), as (name, NID) in the
/// header's order: those [`measured_section`] writes.
pub fn measured_alone(
    measured: &Value,
    names_doc: &Map<String, Value>,
    known: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    let named: Vec<&Value> = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    alone_candidates(measured, &named, known, None)
        .0
        .into_iter()
        .filter(|(_, _, record)| not_declarable(&record.function()).is_none())
        .map(|(name, nid, _)| (name.to_string(), nid.to_string()))
        .collect()
}

/// Every function no names entry declares, whose name is known and whose measurement meets
/// ps4-abi decision-14, declared from the measurement alone; and how many known names did not, and why. The
/// flag says whether a block of FreeBSD's is among them.
pub(super) fn measured_section(
    measured: &Value,
    named: &[&Value],
    known: &BTreeMap<String, String>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
    part: HeaderOf,
) -> Result<(Vec<String>, bool, usize), Refused> {
    let (candidates, not_sony) = alone_candidates(measured, named, known, Some(part));
    let mut body = Vec::new();
    let mut skipped: BTreeMap<&str, usize> = BTreeMap::new();
    let mut declared = 0;
    let mut freebsd_used = false;
    for (name, nid, value) in candidates {
        let record = value.function();
        match not_declarable(&record) {
            Some(why) => *skipped.entry(why).or_default() += 1,
            None => {
                let (block, used) = alone_block(name, nid, &record, measured, known, docs)?;
                freebsd_used |= used;
                body.extend(block);
                body.push(String::new());
                declared += 1;
            }
        }
    }
    if declared == 0 && skipped.is_empty() && not_sony == 0 {
        return Ok((Vec::new(), false, 0));
    }
    let reasons: Vec<String> = skipped
        .iter()
        .map(|(why, n)| format!("{n} {why}"))
        .collect();
    let mut out = vec![
        "/* --- functions declared from measurement alone (decision-14) ------------------ */"
            .to_string(),
        String::new(),
    ];
    out.extend(comment(&format!(
        "{declared} function(s) with a known name and no names entry are declared below from 
         their measurement alone. The rest are not declared, for the first condition of 
         decision-14 each fails: {}. {not_sony} more have no sce prefix: libc declares 
         them, and they are only linked and checked here (decision-17).",
        if reasons.is_empty() {
            "none".to_string()
        } else {
            reasons.join("; ")
        }
    )));
    out.push(String::new());
    out.extend(body);
    Ok((out, freebsd_used, declared))
}
