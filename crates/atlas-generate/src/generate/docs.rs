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

/// `lines` — comments, then a declaration or the `#ifdef` pair of one — with `block` directly above
/// each declaration line, after every comment and directive, where clangd reads it (ps4-abi
/// decision-24).
pub(super) fn with_doc(lines: Vec<String>, block: Option<&[String]>) -> Vec<String> {
    let Some(block) = block else {
        return lines;
    };
    let mut out = Vec::with_capacity(lines.len() + 2 * block.len());
    for line in lines {
        if !line.starts_with('#') && !line.starts_with("/*") && !line.is_empty() {
            out.extend(block.iter().cloned());
        }
        out.push(line);
    }
    out
}

/// The block every header writes for the names entry `entry` of `nid` — its provenance comment and
/// declaration ([`function_text`]), the `/** */` block above it ([`with_doc`]) — and whether
/// FreeBSD's text is in it: the one place it is written, by the headers and by
/// [`function_block`], one function alone (ATL-56.1).
#[allow(clippy::too_many_arguments)]
pub(super) fn named_block(
    entry: &Value,
    nid: &str,
    measured: &Value,
    sizes: &(impl atlas_shared::types::TypeSizes + ?Sized),
    names_path: &str,
    measured_path: &str,
    library: &str,
    known: &BTreeMap<String, String>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Result<(Vec<String>, bool), Refused> {
    let doc = doc_block(nid, Some(entry), measured, known, docs);
    let lines = function_text(entry, measured, sizes, names_path, measured_path, library)?;
    let freebsd = doc.as_ref().is_some_and(|d| d.1);
    Ok((
        with_doc(lines, doc.as_ref().map(|d| d.0.as_slice())),
        freebsd,
    ))
}

/// As [`named_block`], for `name`, NID `nid`, which no names entry declares and its measurement
/// `record` declares alone (ps4-abi decision-14).
pub(super) fn alone_block(
    name: &str,
    nid: &str,
    record: &Function,
    measured: &Value,
    known: &BTreeMap<String, String>,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> Result<(Vec<String>, bool), Refused> {
    let doc = doc_block(nid, None, measured, known, docs);
    let lines = measured_declaration(name, nid, record, measured)?;
    let freebsd = doc.as_ref().is_some_and(|d| d.1);
    Ok((
        with_doc(lines, doc.as_ref().map(|d| d.0.as_slice())),
        freebsd,
    ))
}

/// The library a header's declarations name as theirs: the names file's `library`, else the one
/// `measured` measures.
pub(super) fn header_library(names_doc: &Map<String, Value>, measured: &Value) -> String {
    names_doc
        .get("library")
        .and_then(Value::as_str)
        .map_or_else(|| library_of(measured), str::to_string)
}
