// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `<lib>.unprefixed.h` (ps4-abi decision-19): a library's exports without the sce prefix, each declared
//! after a console run.

use super::*;

/// The infix of the header that declares a library's exports without the sce prefix:
/// `<orbis/<lib>.unprefixed.h>` (ps4-abi decision-19).
pub const UNPREFIXED: &str = "unprefixed";

/// Where a names file's function has no sce prefix, why names/ may not declare it here: no
/// console-run source for the function, a cited run under `runs` that did not call it, or FreeBSD's
/// page for the name in `docs`, which makes it libc's to declare (ps4-abi decision-17, decision-19).
pub fn unprefixed_fault(
    entry: &Value,
    names_path: &str,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
    runs: &[atlas_format::runs::RunCall],
) -> Option<String> {
    let name = entry["function"].as_str().unwrap_or("");
    let object = entry.as_object().cloned().unwrap_or_default();
    let named_runs = names::console_runs(&object);
    if named_runs.is_empty() {
        return Some(format!(
            "{names_path}: {name} has no sce prefix and no console-run source for the function: \
             it is declared only after a console run (decision-19)"
        ));
    }
    for run in named_runs {
        if !runs.iter().any(|c| c.run == run && c.function == name) {
            return Some(format!(
                "{names_path}: {name} cites the console run {run}, and no run of that id under \
                 hardware/ records a call of {name}: the declaration rests on a run that called \
                 it (decision-19)"
            ));
        }
    }
    let trees = docs.map(|d| d.trees.as_slice()).unwrap_or_default();
    atlas_choices::libc::libc_page(trees.iter().map(|t| &t.pages), name).map(|(i, page)| {
        format!(
            "{names_path}: {name} has FreeBSD's page for {} in the tree at {}: a name libc \
             declares is declared by libc, not here (decision-17)",
            page.name,
            trees[i].short()
        )
    })
}

/// `<lib>.unprefixed.h`: every function of `names_doc` without the sce prefix, which names/ may
/// declare only with a console-run source for the function (ps4-abi decision-19), or `None` when there is
/// none. Refused wherever [`unprefixed_fault`] finds one, or where the names contradict `measured`.
pub fn unprefixed_header_text(
    h: &Header,
    runs: &[atlas_format::runs::RunCall],
) -> Result<Option<String>, Refused> {
    let Header {
        library,
        measured,
        names_doc,
        names_path,
        measured_path,
        known,
        docs,
        headers,
        stamp,
    } = *h;
    let mut entries: Vec<&Value> = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| {
            e["function"]
                .as_str()
                .is_some_and(|n| !names::is_sony_api(n))
        })
        .collect();
    if entries.is_empty() {
        return Ok(None);
    }
    entries.sort_by(|a, b| a["function"].as_str().cmp(&b["function"].as_str()));
    let faults = names::check_all(names_doc, Some(measured), None, &[], headers);
    if !faults.is_empty() {
        let detail: Vec<String> = faults
            .iter()
            .map(|f| format!("  {}: {}: {}", f.at, f.code, f.message))
            .collect();
        return refuse(format!(
            "{names_path} contradicts {measured_path}:\n{}",
            detail.join("\n")
        ));
    }
    if let Some(why) = entries
        .iter()
        .find_map(|e| unprefixed_fault(e, names_path, docs, runs))
    {
        return refuse(why);
    }
    let cited: BTreeSet<&str> = entries
        .iter()
        .filter_map(|e| e.as_object())
        .flat_map(names::console_runs)
        .collect();

    let guard = format!("ORBIS_{}_UNPREFIXED_H", library.to_uppercase());
    let image = base_image(measured);
    let mut out: Vec<String> = banner(
        &format!("orbis/{library}.{UNPREFIXED}.h"),
        stamp,
        measured,
        &image,
        Some(names_path),
        library,
        &[format!(
            "{library}'s own exports without the sce prefix, each declared because a console run \
             called it (decision-19): {}, recorded under hardware/<run>/. Sony's API with the \
             prefix is in the library's own header, which this file includes; a name FreeBSD's \
             libc declares is libc's (decision-17). A port includes this file explicitly.",
            cited.into_iter().collect::<Vec<_>>().join(", ")
        )],
    );
    out.push(format!("#ifndef {guard}"));
    out.push(format!("#define {guard}"));
    out.push(String::new());
    out.push(format!("#include <orbis/{library}.h>"));
    out.extend(["", "#ifdef __cplusplus", "extern \"C\" {", "#endif", ""].map(String::from));
    let (body, _) = functions_body(
        &entries,
        names_doc,
        measured,
        names_path,
        measured_path,
        known,
        docs,
    )?;
    out.extend(body);
    out.extend(["#ifdef __cplusplus", "}", "#endif", ""].map(String::from));
    out.push(format!("#endif /* {guard} */"));
    Ok(Some(with_char16(&crate::ascii::plain(
        &(out.join("\n") + "\n"),
    ))))
}
