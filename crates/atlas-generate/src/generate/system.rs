// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A system image's header (ps4-abi ABI-154): the functions only that image exports, a section per
//! library.

use super::*;

/// `<orbis/<image stem>.h>` (ps4-abi ABI-154): `library`'s functions only `image`, a system image, exports,
/// each with a name, declared as `<orbis/<library>.h>` declares the rest and never there, in a
/// section of their own ([`SECTION`]) that [`put`] adds to the file another library began. `None`
/// where the library has no such function. Its first lines say whom the functions resolve for.
/// `base_header`: whether `<orbis/<library>.h>` is written, and so included.
pub fn system_header_text(
    h: &Header,
    image: &str,
    base_header: bool,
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
    let part = HeaderOf::System(image);
    let mut entries: Vec<&Value> = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| e["function"].as_str().is_some_and(names::is_sony_api))
        .filter(|e| HeaderOf::of_entry(measured, e) == part)
        .collect();
    entries.sort_by(|a, b| a["function"].as_str().cmp(&b["function"].as_str()));
    let all: Vec<&Value> = names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect();
    let (section, _, alone) = measured_section(measured, &all, known, docs, part)?;
    // Written whenever the image has functions of its own, declared or not yet: the file a program
    // opts in by is there before the first declaration is.
    let Some(count) = system_only_counts(measured).get(image).copied() else {
        return Ok(None);
    };
    let declared = entries.len() + alone;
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
    let header = part.header(library);
    let stem = crate::roots::stem(image);
    let guard = format!("ORBIS_{}_H", stem.to_uppercase());
    let other = other_image(measured, image).image;
    let base = base_image(measured);
    let mut out: Vec<String> = banner(
        &header,
        stamp,
        measured,
        &other,
        Some(names_path),
        library,
        &[
            format!(
                "⚠ SYSTEM PROCESSES ONLY. Every function below resolves only in a process that \
                 loads {image}: a system process, or an app given root. An app loads {}, where none \
                 of them resolves, so none is declared in the library's own header and a program \
                 includes this file only on purpose (ABI-154).",
                said(&base.name)
            ),
            format!(
                "Declarations for the functions only {image} exports, a section per library. A \
                 function with no names entry whose measurement alone does not meet decision-14 is \
                 not declared; each section says how many are."
            ),
        ],
    );
    out.push(format!("#ifndef {guard}"));
    out.push(format!("#define {guard}"));
    out.push(String::new());
    out.push("#include <orbis/types.h>".into());
    if base_header {
        out.push(format!("#include <orbis/{library}.h>"));
    }
    out.extend(["", "#ifdef __cplusplus", "extern \"C\" {", "#endif", ""].map(String::from));
    out.push(format!(
        "{SECTION}{library} ---------------------------------- */"
    ));
    out.extend(comment(&format!(
        "{count} function(s) of {library} only {image} exports, {declared} declared. Measurements \
         {measured_path}, schema {}; names {names_path}, schema {}.",
        schema(measured),
        text(names_doc.get("schema").unwrap_or(&Value::Null))
    )));
    out.push(String::new());
    if !entries.is_empty() {
        out.push(
            "/* --- functions --------------------------------------------------------------- */"
                .into(),
        );
        out.push(String::new());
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
    }
    out.extend(section);
    out.extend(["#ifdef __cplusplus", "}", "#endif", ""].map(String::from));
    out.push(format!("#endif /* {guard} */"));
    Ok(Some(with_char16(&crate::ascii::plain(
        &(out.join("\n") + "\n"),
    ))))
}

/// The system images `measured` records (ps4-abi ABI-154), each with a header of its own.
pub fn system_images(measured: &Value) -> Vec<&str> {
    measured["other_images"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.keys())
        .map(String::as_str)
        .filter(|name| other_image(measured, name).role() == atlas_format::images::Role::System)
        .collect()
}

/// `measured`'s schema, as a header names it.
pub(super) fn schema(measured: &Value) -> String {
    said(&model::read(&measured["schema"]))
}
