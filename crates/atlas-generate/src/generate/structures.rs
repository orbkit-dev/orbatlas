// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Structures: a complete struct with an assertion per measured size and offset, or an opaque
//! declaration (ps4-abi decision-21, decision-22).

use super::*;

use atlas_choices::begins::{begins, By};
use atlas_choices::reach;
use atlas_format::hardware::console_input;
use atlas_shared::types::Sizes;

/// `uint8_t[92] x` is not C: an array spells its count after the name, and a pointer keeps its stars
/// against the type, which is the spelling the names file uses.
pub(super) fn declaration(spelling: &str, name: &str) -> String {
    let parts = declarator(spelling, Some(name), 0, Status::Sourced, Status::Sourced);
    Declaration { parts }.text()
}

/// A complete struct with an assertion per measured size and offset, or an opaque declaration,
/// below the link to its evidence on its type's page (ATL-34, ATL-35).
pub(super) fn structure_text(
    entry: &Value,
    measured: &Value,
    names_path: &str,
    sizes: &Sizes,
) -> Result<(Vec<String>, Vec<String>), Refused> {
    let name = entry["structure"].as_str().unwrap_or("");
    let (_, definition, asserts) = structure_parts(entry, measured, names_path, sizes)?;
    let mut lines = vec![format!(
        "/* evidence: {} */",
        crate::type_pages::evidence_url(crate::platform::Target::of(measured), name)
    )];
    lines.extend(definition);
    Ok((lines, asserts))
}

/// The evidence for structure `entry`, a sentence each: what the header's comment above it said
/// before ATL-34, and each field's notes and sources. Its type's page lists it (ATL-35). `sizes`
/// are the names file's ([`names::structure_sizes`]).
pub fn structure_evidence(
    entry: &Value,
    measured: &Value,
    names_path: &str,
    sizes: &Sizes,
) -> Result<Vec<String>, Refused> {
    structure_parts(entry, measured, names_path, sizes).map(|(evidence, _, _)| evidence)
}

/// Every `_Static_assert` the header carries for structure `entry`, as it carries them: what its
/// type's page lists (ATL-35).
pub fn structure_asserts(
    entry: &Value,
    measured: &Value,
    names_path: &str,
    sizes: &Sizes,
) -> Result<Vec<String>, Refused> {
    structure_parts(entry, measured, names_path, sizes).map(|(_, _, asserts)| asserts)
}

/// A structure's evidence, its definition, and its asserts.
type StructureParts = (Vec<String>, Vec<String>, Vec<String>);

fn structure_parts(
    entry: &Value,
    measured: &Value,
    names_path: &str,
    sizes: &Sizes,
) -> Result<StructureParts, Refused> {
    let name = entry["structure"].as_str().unwrap_or("");
    let mut lines = Vec::new();
    let mut evidence = Vec::new();
    let ready = ready_line(entry, names_path);
    if entry["opaque"] == true {
        evidence.push(format!(
            "{name}: no measured extent, so this is an opaque declaration on purpose."
        ));
        evidence.extend(ready);
        evidence.push(format!(
            "A consumer that needs the size gets a compile error rather than a wrong number, and \
             nothing here invents a field. {}",
            image_line(measured)
        ));
        lines.push(format!("typedef struct {name} {name};"));
        return Ok((evidence, lines, Vec::new()));
    }

    // ps4-abi decision-22: every layout bound, the size from the largest extent or a console's exact size.
    // What the code was read doing counts beside the runs (atl-107.87).
    let Some(owned) = reach::bound(entry, measured, sizes) else {
        return refuse(format!("{name}: a layout bound to it is not measured"));
    };
    let records: Vec<(&str, &Structure)> = owned.iter().map(|(k, r)| (*k, r)).collect();
    let key = match names::bound_size(&records) {
        Ok(Some((_, key))) => key,
        Ok(None) => return refuse(format!("{name}: no layout bound to it has an extent")),
        Err(wrong) => return refuse(format!("{name}: {}", wrong.join("; "))),
    };
    let key = key.as_str();
    let Some(record) = records.iter().find(|(k, _)| *k == key).map(|(_, r)| *r) else {
        return refuse(format!("{name}: {key} is not among its layouts"));
    };
    let Some(size) = &record.write_extent else {
        return refuse(format!("{name}: {key} has no write extent"));
    };
    let bytes = size.bytes;
    let (method, task) = fact(
        &format!("{key}.write_extent"),
        Some(&size.basis),
        "the measured extent",
    )?;
    // By the code read alone, where it was read and not how code is read (atl-107.87).
    let read = reach::size_said(size);
    evidence.push(match &read {
        Some(said) => format!("{name}: {said}, from {key}."),
        None => match console_input(record) {
            Some(input) => format!("{name}: {bytes} bytes, from {key}: {}.", input.said(bytes)),
            None => format!("{name}: {bytes} bytes, from {key}."),
        },
    });
    evidence.extend(ready);
    evidence.push(format!("method: {method}"));
    evidence.push(format!("assumes: {}", said(&size.basis.assumes)));
    // A size a console run established cites the run, not the image (ps4-abi decision-9).
    let source = size
        .console
        .clone()
        .unwrap_or_else(|| image_line_of(measured, record.only_in.as_deref()));
    evidence.push(format!("{source}. {task}."));
    // Every other layout bound to it, each extent within the size and asserted below.
    let mut others = Vec::new();
    for (other, r) in records.iter().filter(|(k, _)| *k != key) {
        // ps4-abi ABI-151: a layout read past its writes, or only read, gives a lower bound and never the
        // size: its access extent, asserted as one.
        let (extent, what, basis) = match names::sizing_extent(*r) {
            Some(e) => (Some(e), "write_extent", r.write_extent.as_ref()),
            None => (
                names::access_extent(*r),
                "access_extent",
                r.access_extent.as_ref(),
            ),
        };
        match extent {
            Some(extent) => {
                let (m, t) = fact(
                    &format!("{other}.{what}"),
                    basis.map(|b| &b.basis),
                    "the measured extent",
                )?;
                let kind = if what == "access_extent" {
                    "an access extent (a lower bound)"
                } else {
                    "an extent"
                };
                evidence.push(format!(
                    "also {other}: {kind} of {extent} bytes, within it. method: {m}. {t}."
                ));
                others.push((*other, extent, m, t));
            }
            None => evidence.push(format!(
                "also {other}: no extent measured; its accesses lie within it."
            )),
        }
    }
    for c in record.corroboration.iter().flatten() {
        evidence.push(format!(
            "corroborated: at offset {}, {} = {}, in run {}",
            c.offset,
            said(&c.reads_as),
            said(&c.matches),
            said(&c.run)
        ));
    }
    evidence.push(format!(
        "⚠ Every field name and every type below is a choice from {names_path}, not a \
         measurement. A field spelled uint8_t[N] is a run of bytes nobody has measured a type for."
    ));
    for s in names::describe_published_sources(entry) {
        evidence.push(format!("source of the {s}"));
    }
    lines.push(format!("struct {name} {{"));
    let mut asserts = assertion(
        &format!("sizeof({name}) == {bytes}"),
        &match &read {
            Some(said) => format!("{name} is {said}. {task}."),
            None => format!("{name} is {bytes} bytes. {method}. {task}."),
        },
    );
    for (other, extent, m, t) in &others {
        asserts.extend(assertion(
            &format!("sizeof({name}) >= {extent}"),
            &format!("{name} holds the {extent}-byte extent measured at {other}. {m}. {t}."),
        ));
    }
    let (fields, field_asserts, field_evidence) = field_lines(
        entry,
        &StructSize {
            name,
            key,
            inside: &match &read {
                Some(said) => format!("The structure it lies inside is {said}. {task}."),
                None => format!(
                    "The {bytes}-byte extent it lies inside was measured: {method}. {task}."
                ),
            },
        },
        &records,
        sizes,
    )?;
    lines.extend(fields);
    asserts.extend(field_asserts);
    evidence.extend(field_evidence);
    lines.push("};".into());
    lines.push(format!("typedef struct {name} {name};"));
    Ok((evidence, lines, asserts))
}

/// A structure's size as [`field_lines`] cites it: the layout that gives it, and the sentence that
/// says how it is known, for a field that no access established.
pub(super) struct StructSize<'s> {
    name: &'s str,
    key: &'s str,
    inside: &'s str,
}

/// Each field of `entry` as the struct declares it, and the `_Static_assert` of its offset, which
/// names the access that began there, the FreeBSD header that puts the member there, or the
/// console run that wrote there (ps4-abi decision-9, decision-21); and each field's notes and
/// sources, the evidence's (ATL-34), which the field's line no longer carries.
pub(super) fn field_lines(
    entry: &Value,
    size: &StructSize,
    records: &[(&str, &Structure)],
    sizes: &Sizes,
) -> Result<StructureParts, Refused> {
    let StructSize { name, key, inside } = *size;
    let Some(record) = records.iter().find(|(k, _)| *k == key).map(|(_, r)| *r) else {
        return refuse(format!("{name}: {key} is not among its layouts"));
    };
    let (mut lines, mut asserts, mut evidence) = (Vec::new(), Vec::new(), Vec::new());
    // Which access began at which offset, so an offset is attributed to the access that established
    // it (ps4-abi decision-21) and not to one that merely covers it, nor to the extent, which is a different
    // measurement. The layout that gives the size first, then every other bound layout in the order
    // the entry binds them.
    let spans = names::field_spans(
        entry["fields"].as_array().map_or(&[][..], Vec::as_slice),
        sizes,
    );
    let ordered = std::iter::once((key, record));
    let ordered: Vec<(&str, &Structure)> = ordered
        .chain(records.iter().copied().filter(|(k, _)| *k != key))
        .collect();
    let begins = begins(&ordered, &spans);
    for field in entry["fields"].as_array().into_iter().flatten() {
        let spelling = field["type"].as_str().unwrap_or("");
        let field_name = field["name"].as_str().unwrap_or("");
        let offset = field["offset"].as_u64().unwrap_or(0);
        let by = begins.by(offset);
        // Bytes somebody named where a value was known are no filler: that value says what they are.
        let known = matches!(by, Some((_, By::Known(_))));
        let filler =
            names::is_filler(spelling) && (!known || names::is_mechanical_name(field_name, offset));
        let mut notes = Vec::new();
        if filler {
            notes.push("no measured type; filler".to_string());
        }
        if field["unsure"] == true {
            notes.push("⚠ UNSURE: this type is a guess and may be wrong".to_string());
        }
        if let Some(note) = field["note"].as_str().filter(|n| !n.is_empty()) {
            notes.push(note.to_string());
        }
        notes.extend(
            names::describe_published_sources(field)
                .into_iter()
                .map(|s| format!("source of the {s}")),
        );
        if !notes.is_empty() {
            evidence.push(format!(
                "{name}.{field_name} (+0x{offset:02x}): {}",
                notes.join("; ")
            ));
        }
        lines.push(format!(
            "\t{};  /* +0x{offset:02x} */",
            declaration(spelling, field_name)
        ));
        let header = field["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| names::is_freebsd_header_source(s));
        let run = |key: &str| {
            let of = records.iter().find(|(k, _)| *k == key);
            let run = of.and_then(|(_, r)| r.write_extent.as_ref()?.console.clone());
            run.unwrap_or_else(|| key.to_string())
        };
        let why = match by {
            _ if filler => format!(
                "{name}.{field_name} is at offset {offset}: no access established a type there, so \
                 it is filler, and its place follows the fields declared before it. {inside}"
            ),
            Some((key, By::Access(access))) => {
                let (access_method, access_task) = fact(
                    &format!("{key}.accesses at {offset}"),
                    Some(&access.basis),
                    &format!("the access at offset {offset}"),
                )?;
                let width = access.width;
                match reach::said(access) {
                    // Where it was read, not how code is read.
                    Some(read) => format!(
                        "{name}.{field_name} is at offset {offset}, where an access of {width} \
                         byte(s) begins, {read}. {access_task}."
                    ),
                    None => format!(
                        "{name}.{field_name} is at offset {offset}, where an access of {width} \
                         byte(s) began. {access_method}. {access_task}."
                    ),
                }
            }
            _ if header.is_some() => {
                let h = header.unwrap_or(&Value::Null);
                format!(
                    "{name}.{field_name} is at offset {offset}, where FreeBSD's header {} at {} \
                     puts the member, in the pinned tree (decision-21's amendment). {inside}",
                    text(&h["at"]),
                    short(h["commit"].as_str().unwrap_or(""))
                )
            }
            Some((key, By::Known(known))) => format!(
                "{name}.{field_name} is at offset {offset}. {} {} (decision-9).",
                known.said(),
                known.console.as_deref().unwrap_or(key)
            ),
            Some((key, By::Input)) => format!(
                "{name}.{field_name} is at offset {offset}, where an input the program set before \
                 the call begins: {} (decision-9).",
                run(key)
            ),
            Some((key, By::Write)) => format!(
                "{name}.{field_name} is at offset {offset}, where a write a console run saw began: \
                 {} (decision-9).",
                run(key)
            ),
            None => {
                return refuse(format!(
                    "{name}.{field_name}: no access began at offset {offset}, and nothing else \
                     establishes a field there (decision-21)"
                ))
            }
        };
        asserts.extend(assertion(
            &format!("offsetof({name}, {field_name}) == {offset}"),
            &why,
        ));
    }
    Ok((lines, asserts, evidence))
}

/// The line a header carries for an entry a person marked `ready: true` (ps4-abi ABI-104): a judgement, not
/// a measurement, and it changes nothing else the comment says.
pub(super) fn ready_line(entry: &Value, names_path: &str) -> Option<String> {
    (entry["ready"] == true).then(|| {
        format!(
            "MARKED READY in {names_path}: a person judged this entry finished (ABI-104). A \
             judgement, not a measurement: every fact below still says what it rests on."
        )
    })
}

/// The structure entry of `names_doc` called `name`.
pub(super) fn structure_entry<'d>(
    names_doc: &'d Map<String, Value>,
    name: &str,
) -> Option<&'d Value> {
    names_doc
        .get("structures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| e["structure"].as_str() == Some(name))
}

/// The definition of structure `name` the header carries now, on one line and part by part
/// (ps4-abi doc-5 §7.3): a filler type and a name by its offset alone are the measurement's, every other
/// name and type is sourced or not. An opaque structure is its forward declaration.
pub fn structure_definition(
    names_doc: &Map<String, Value>,
    name: &str,
) -> Result<Declaration, String> {
    let entry = structure_entry(names_doc, name).ok_or_else(|| format!("no structure {name}"))?;
    let named = if names::backed_parts("structure", entry).contains("structure") {
        Status::Sourced
    } else {
        Status::Unsourced
    };
    let mut parts = vec![syntax("struct "), part(name, named)];
    if entry["opaque"] == true {
        parts.push(syntax(";"));
        return Ok(Declaration { parts });
    }
    parts.push(syntax(" { "));
    for field in entry["fields"].as_array().into_iter().flatten() {
        let spelling = field["type"].as_str().unwrap_or("");
        let field_name = field["name"].as_str().unwrap_or("");
        let offset = field["offset"].as_u64().unwrap_or(0);
        let backed = names::backed_parts("field", field);
        let mechanical = names::is_mechanical_name(field_name, offset);
        let status = |part: &str, measured: bool| match (backed.contains(part), measured) {
            (true, true) => Status::Measured,
            (true, false) => Status::Sourced,
            (false, _) => Status::Unsourced,
        };
        parts.extend(declarator(
            spelling,
            Some(field_name),
            0,
            status("type", names::is_filler(spelling)),
            status("name", mechanical),
        ));
        parts.push(syntax("; "));
    }
    parts.push(syntax("};"));
    Ok(Declaration { parts })
}

/// The block the header carries for structure `name`, its evidence link first and every
/// `_Static_assert` of its size and offsets after it, by the code [`header_text`] writes it with
/// (ps4-abi doc-5 §7.3), or why it carries none.
pub fn structure_block(
    measured: &Value,
    names_doc: &Map<String, Value>,
    name: &str,
    names_path: &str,
) -> Result<Vec<String>, String> {
    let entry = structure_entry(names_doc, name).ok_or_else(|| format!("no structure {name}"))?;
    let (mut lines, asserts) = structure_text(
        entry,
        measured,
        names_path,
        &names::constant_set_sizes(names_doc),
    )
    .map_err(|r| r.0)?;
    if !asserts.is_empty() {
        lines.push(String::new());
        lines.extend(asserts);
    }
    Ok(lines)
}
