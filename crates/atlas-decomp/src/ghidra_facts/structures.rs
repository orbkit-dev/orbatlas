// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Structures: a names/ structure as a decomp struct, and the image's global ones.

use super::*;

pub(super) fn align_of(text: &str, aligns: &BTreeMap<String, u64>) -> Option<(u64, u64)> {
    if text.ends_with('*') {
        return Some((8, 8));
    }
    let text = kept_core(text).unwrap_or(text);
    let size = match text {
        "bool" | "char" | "int1" | "uint1" | "xunknown1" => 1,
        "int2" | "uint2" | "wchar2" | "xunknown2" => 2,
        "int4" | "uint4" | "float4" | "wchar4" | "xunknown4" => 4,
        "int8" | "uint8" | "float8" | "xunknown8" => 8,
        _ => return aligns.get(text).map(|a| (0, *a)),
    };
    Some((size, size))
}

/// `struct <name> { … };` for a `names/` entry over its measurement, with every byte range between
/// its fields an `unnamed<offset>` member, or why it is not sent. Returns the line, the
/// structure's alignment, its size and its members as sent.
pub(super) fn structure_line(
    entry: &Value,
    measured: &Value,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64, Vec<Member>), String> {
    let name = entry["structure"].as_str().unwrap_or("");
    if entry["opaque"] == true {
        return Err("opaque: its layout is not declared".into());
    }
    let size = names::structure_size(entry, measured);
    let fields: Vec<&Value> = entry["fields"].as_array().into_iter().flatten().collect();
    layout_of(name, &fields, size, structs, aligns, sizes)
}

/// The decomp type of a field of `name`: its type as names/ spells it, told in decomp's words, or,
/// where the field has no type (a global structure's may not, ps4-abi decision-38), the `xunknownN` of its
/// size, decomp's word for bytes of no known type; with the count of an array.
pub(super) fn member_type(
    name: &str,
    f: &Value,
    structs: &BTreeSet<String>,
) -> Result<(String, Option<u64>), String> {
    let Some(spelling) = f["type"].as_str() else {
        let size = f["size"]
            .as_u64()
            .ok_or_else(|| format!("{name}: a field with no type and no size"))?;
        return Ok(match size {
            1 | 2 | 4 | 8 => (format!("xunknown{size}"), None),
            n => ("uint1".into(), Some(n)),
        });
    };
    // A pointer to a type decomp is not told is `void *`: the same 8 bytes.
    Ok(match atlas_shared::types::array(&words(spelling)) {
        Some((base, count)) => (decomp_type(base, structs)?.text, Some(count)),
        None => (decomp_type(spelling, structs)?.text, None),
    })
}

/// `struct <name> { … };` over `fields` (each an offset, a name, and a type or a size), every
/// byte range between them an `unnamed<offset>` member, padded to `size` where one is known.
pub(super) fn layout_line(
    name: &str,
    fields: &[&Value],
    size: Option<u64>,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64), String> {
    layout_of(name, fields, size, structs, aligns, sizes).map(|(l, a, s, _)| (l, a, s))
}

/// As [`layout_line`], with each field as it was sent (ATL-23): its type in decomp's words and,
/// where a field's `spelled` or `type` says otherwise, as its source spells it.
pub(super) fn layout_of(
    name: &str,
    fields: &[&Value],
    size: Option<u64>,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64, Vec<Member>), String> {
    let mut described = Vec::new();
    let mut fields = fields.to_vec();
    fields.sort_by_key(|f| f["offset"].as_u64().unwrap_or(0));
    let mut members = Vec::new();
    let mut cursor = 0u64;
    let mut align = 1u64;
    for f in fields {
        let offset = f["offset"]
            .as_u64()
            .ok_or_else(|| format!("{name}: a field with no offset"))?;
        let field = f["name"].as_str().unwrap_or("");
        if !usable_name(field, structs) {
            return Err(format!(
                "{name}: field {field:?} is no name decomp can read"
            ));
        }
        let (text, count) = member_type(name, f, structs)?;
        let (unit, a) = align_of(&text, aligns)
            .ok_or_else(|| format!("{name}.{field}: decomp has no size for {text}"))?;
        let unit = if unit == 0 {
            *sizes
                .get(&text)
                .ok_or_else(|| format!("{name}.{field}: no size"))?
        } else {
            unit
        };
        if offset < cursor {
            return Err(format!(
                "{name}.{field} at {offset} overlaps the field before it"
            ));
        }
        if !offset.is_multiple_of(a) {
            return Err(format!(
                "{name}.{field} at {offset}: decomp aligns {text} to {a} and would move it"
            ));
        }
        if offset > cursor {
            members.push(format!("uint1 unnamed{cursor}[{}];", offset - cursor));
        }
        members.push(match count {
            Some(n) => format!("{text} {field}[{n}];"),
            None => format!("{};", declare(&text, Some(field))),
        });
        let ty = match count {
            Some(n) => format!("{text} [{n}]"),
            None => text.clone(),
        };
        let spelled = f["spelled"]
            .as_str()
            .or_else(|| f["type"].as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| words(s) != words(&ty) && words(s) != text);
        described.push(Member {
            name: field.to_string(),
            offset,
            size: unit * count.unwrap_or(1),
            ty,
            spelled,
        });
        cursor = offset + unit * count.unwrap_or(1);
        align = align.max(a);
    }
    if let Some(size) = size {
        if size < cursor {
            return Err(format!(
                "{name}: fields run to {cursor}, past its {size} bytes"
            ));
        }
        if size > cursor {
            members.push(format!("uint1 unnamed{cursor}[{}];", size - cursor));
            cursor = size;
        }
    }
    if cursor == 0 {
        return Err(format!("{name}: no field and no measured size"));
    }
    if !cursor.is_multiple_of(align) {
        return Err(format!(
            "{name}: {cursor} bytes, which decomp would round up to its alignment of {align}"
        ));
    }
    Ok((
        format!("parse line struct {name} {{ {} }};", members.join(" ")),
        align,
        cursor,
        described,
    ))
}

/// The commands that lay a person's structure over its range of the image's data (ps4-abi decision-38,
/// ps4-abi ABI-153): the structure, as [`layout_line`] writes a names/ one, under a type name of its own
/// (`<structure>_<at>`), then `map addr` of a symbol named the structure at its first byte, so
/// that decomp prints an access to it as `<structure>.<field>`. Or why decomp is not told it.
pub fn global_commands(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
) -> Result<Vec<String>, String> {
    let (structs, aligns, sizes) = sized(facts);
    if !usable_name(&global.structure, &structs) {
        return Err(format!(
            "{} is no name decomp can give a symbol",
            global.structure
        ));
    }
    if global.scalar {
        return scalar_commands(global, &structs, &aligns);
    }
    structure_commands(global, global_fields(global), (structs, aligns, sizes))
}

/// The command that gives decomp an image structure of annotations/ (ps4-abi ABI-166): a type of the
/// image, laid out as a global structure is ([`layout_line`]), at no address. Or why it is not sent.
pub fn image_structure_command(
    s: &atlas_choices::annotations::ImageStructure,
    facts: &Facts,
) -> Result<String, String> {
    let (structs, aligns, sizes) = sized(facts);
    if !usable_name(&s.name, &structs) {
        return Err(format!("{} is no name decomp can give a type", s.name));
    }
    let fields: Vec<Value> = s
        .fields
        .iter()
        .map(|f| {
            let mut v = serde_json::json!({"offset": f.offset, "size": f.size, "name": f.name});
            if let Some(t) = &f.ty {
                v["type"] = Value::from(t.as_str());
            }
            v
        })
        .collect();
    let refs: Vec<&Value> = fields.iter().collect();
    layout_line(&s.name, &refs, Some(s.size), &structs, &aligns, &sizes).map(|(line, _, _)| line)
}

/// An image structure of annotations/ as decomp is told it ([`image_structure_command`]), what it
/// is and `from` where it comes from (ATL-23); `None` where it is not sent.
pub fn image_structure_described(
    s: &atlas_choices::annotations::ImageStructure,
    facts: &Facts,
    from: &str,
) -> Option<Described> {
    let (structs, aligns, sizes) = sized(facts);
    if !usable_name(&s.name, &structs) {
        return None;
    }
    let fields: Vec<Value> = s
        .fields
        .iter()
        .map(|f| {
            let mut v = serde_json::json!({"offset": f.offset, "size": f.size, "name": f.name});
            if let Some(t) = &f.ty {
                v["type"] = Value::from(t.as_str());
            }
            v
        })
        .collect();
    let refs: Vec<&Value> = fields.iter().collect();
    let (_, _, size, members) =
        layout_of(&s.name, &refs, Some(s.size), &structs, &aligns, &sizes).ok()?;
    Some(Described {
        name: s.name.clone(),
        shape: Shape::Structure { size, members },
        from: from.to_string(),
    })
}

/// A person's structure over global state as decomp is told it ([`global_commands`]), under its
/// type's name (`<structure>_<at>`), `from` where it comes from (ATL-23); `None` for a scalar, or
/// a structure not sent.
pub fn global_described(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
    from: &str,
) -> Option<Described> {
    if global.scalar {
        return None;
    }
    let (structs, aligns, sizes) = sized(facts);
    let fields = global_fields(global);
    let refs: Vec<&Value> = fields.iter().collect();
    let tag = format!("{}_{:x}", global.structure, global.at);
    let (_, _, size, members) =
        layout_of(&tag, &refs, Some(global.size), &structs, &aligns, &sizes).ok()?;
    Some(Described {
        name: tag,
        shape: Shape::Structure { size, members },
        from: from.to_string(),
    })
}

/// A global structure's fields as a names/ structure's are, for [`layout_line`].
pub(super) fn global_fields(global: &atlas_choices::annotations::Global) -> Vec<Value> {
    global
        .fields
        .iter()
        .map(|f| {
            let mut v = serde_json::json!({"offset": f.offset, "size": f.size, "name": f.name});
            if let Some(t) = &f.ty {
                v["type"] = Value::from(t.as_str());
            }
            v
        })
        .collect()
}

/// A scalar global (ps4-abi ABI-136.9): `map addr` of a symbol of its type, or of `xunknownN` of its size,
/// named as the person named it. A type whose size decomp gives must be the scalar's size.
pub(super) fn scalar_commands(
    global: &atlas_choices::annotations::Global,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
) -> Result<Vec<String>, String> {
    let name = &global.structure;
    let ty = match &global.ty {
        Some(t) => decomp_type(t, structs)?.text,
        None => match global.size {
            1 | 2 | 4 | 8 => format!("xunknown{}", global.size),
            n => {
                return Err(format!(
                    "{name}: a scalar of {n} bytes with no type: decomp has a word only for 1, 2, \
                     4 or 8 bytes of no known type"
                ))
            }
        },
    };
    if let Some((unit, _)) = align_of(&ty, aligns).filter(|(u, _)| *u > 0) {
        if unit != global.size {
            return Err(format!(
                "{name}: {ty} is {unit} bytes in decomp, and the scalar {} (decision-38)",
                global.size
            ));
        }
    }
    Ok(vec![format!(
        "map addr r{:#x} {}",
        global.at,
        declare(&ty, Some(name))
    )])
}

/// The structures decomp was sent: their names, alignments and sizes.
pub(super) type Sized = (
    BTreeSet<String>,
    BTreeMap<String, u64>,
    BTreeMap<String, u64>,
);

pub(super) fn sized(facts: &Facts) -> Sized {
    (
        facts.sized.keys().cloned().collect(),
        facts
            .sized
            .iter()
            .map(|(n, (a, _))| (n.clone(), *a))
            .collect(),
        facts
            .sized
            .iter()
            .map(|(n, (_, s))| (n.clone(), *s))
            .collect(),
    )
}

/// The alignment decomp gives a person's structure over global state: the largest alignment of its
/// fields' types, as [`layout_line`] lays them (a field with no type is `xunknownN` of its size), 1
/// with no field. A size that is no multiple of it is rounded up by decomp and so not laid; the
/// module-state steps warn of it before the structure is named (ps4-abi ABI-136.9).
pub fn global_alignment(
    global: &atlas_choices::annotations::Global,
    facts: &Facts,
) -> Result<u64, String> {
    let (structs, aligns, _) = sized(facts);
    let mut align = 1;
    for f in global_fields(global) {
        let (text, _) = member_type(&global.structure, &f, &structs)?;
        let (_, a) = align_of(&text, &aligns)
            .ok_or_else(|| format!("{}: decomp has no size for {text}", global.structure))?;
        align = align.max(a);
    }
    Ok(align)
}

/// Continues [`global_commands`] for a structure.
pub(super) fn structure_commands(
    global: &atlas_choices::annotations::Global,
    fields: Vec<Value>,
    (structs, aligns, sizes): Sized,
) -> Result<Vec<String>, String> {
    let refs: Vec<&Value> = fields.iter().collect();
    let tag = format!("{}_{:x}", global.structure, global.at);
    let (line, _, size) = layout_line(&tag, &refs, Some(global.size), &structs, &aligns, &sizes)?;
    if size != global.size {
        return Err(format!(
            "{tag}: its fields run to {size} bytes, past its {} (decision-38)",
            global.size
        ));
    }
    Ok(vec![
        line,
        format!("map addr r{:#x} {tag} {}", global.at, global.structure),
    ])
}
