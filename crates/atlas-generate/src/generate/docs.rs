// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Documentation (ps4-abi decision-24): the `/** */` block above a declaration.

use super::*;

/// The `/** */` block for the function `nid`, from a person's docs in `entry` (its names entry, if
/// any) or FreeBSD's description, and whether FreeBSD's text is in it. `None` where nothing
/// describes the function, or where it is not measured: FreeBSD's page is taken only where it agrees
/// with a measurement.
pub(super) fn doc_block(
    nid: &str,
    entry: Option<&Value>,
    measured: &Value,
    known: &BTreeMap<String, String>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Option<(Vec<String>, bool)> {
    let record = measured["functions"].get(nid);
    let doc = entry.and_then(|e| e["doc"].as_str());
    let params: Vec<(String, String)> = entry
        .and_then(|e| e["params"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["name"].as_str()?.into(), p["doc"].as_str()?.into())))
        .collect();
    let freebsd = match (docs, record, doc) {
        // ps4-abi decision-40's amendment: a person's freebsd_page chooses the page, `none` removes it.
        (Some(docs), Some(record), None) => {
            atlas_external::freebsd_carry::description(docs, nid, Some(record), entry, &|n| {
                known.get(n).cloned()
            })
        }
        _ => None,
    };
    let errno = record.is_some_and(atlas_external::freebsd_man::converts_errno);
    let block = atlas_external::freebsd_doc::block(doc, freebsd.as_ref(), &params, errno)?;
    Some((block, freebsd.is_some()))
}

/// `lines` — a provenance comment, then a declaration or the `#ifdef` pair of one — with `block`
/// directly above each declaration line, after every directive, where clangd reads it (ps4-abi decision-24).
pub(super) fn with_doc(lines: Vec<String>, block: Option<&[String]>) -> Vec<String> {
    let Some(block) = block else {
        return lines;
    };
    let mut out = Vec::with_capacity(lines.len() + 2 * block.len());
    let mut past_comment = false;
    for line in lines {
        if past_comment && !line.starts_with('#') && !line.is_empty() {
            out.extend(block.iter().cloned());
        }
        if line == " */" {
            past_comment = true;
        }
        out.push(line);
    }
    out
}
