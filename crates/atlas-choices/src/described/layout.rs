// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Structures: a names/ structure, or any laid out by field and offset, as a decomp struct.

use super::*;

/// Why an opaque structure is not laid out.
pub const OPAQUE: &str = "opaque: its layout is not declared";

pub fn align_of(text: &str, aligns: &BTreeMap<String, u64>) -> Option<(u64, u64)> {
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
/// its fields a `field_0x<offset>` member, or why it is not sent. Returns the line, the
/// structure's alignment, its size and its members as sent.
pub fn structure_line(
    entry: &Value,
    measured: &Value,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64, Vec<Member>), String> {
    let name = entry["structure"].as_str().unwrap_or("");
    if !names::is_c_identifier(name) {
        return Err(format!("{name:?} is not a C identifier"));
    }
    if entry["opaque"] == true {
        return Err(OPAQUE.into());
    }
    let size = names::structure_size(entry, measured, sizes);
    let fields: Vec<&Value> = entry["fields"].as_array().into_iter().flatten().collect();
    layout_of(name, &fields, size, structs, aligns, sizes)
}

/// The decomp type of a field of `name`: its type as names/ spells it, told in decomp's words, or,
/// where the field has no type (a global structure's may not, ps4-abi decision-38), the `xunknownN` of its
/// size, decomp's word for bytes of no known type; with the count of an array.
///
/// A field with no type claims no alignment: where `xunknownN` would have decomp move it (its
/// `offset` no multiple of N) or round the structure past its `whole` size (an untyped 8 bytes in a
/// structure of 49), it is `uint1[N]`, so the structure is sent at the offsets and size given.
pub fn member_type(
    name: &str,
    f: &Value,
    offset: u64,
    whole: Option<u64>,
    structs: &BTreeSet<String>,
) -> Result<(String, Option<u64>), String> {
    let Some(spelling) = f["type"].as_str() else {
        let size = f["size"]
            .as_u64()
            .ok_or_else(|| format!("{name}: a field with no type and no size"))?;
        let aligned = offset.is_multiple_of(size) && whole.is_none_or(|w| w.is_multiple_of(size));
        return Ok(match size {
            1 | 2 | 4 | 8 if aligned => (format!("xunknown{size}"), None),
            n => ("uint1".into(), Some(n)),
        });
    };
    // A pointer to a type decomp is not told is `void *`: the same 8 bytes.
    local_type(spelling, structs)
}

/// `struct <name> { … };` over `fields` (each an offset, a name, and a type or a size), every
/// byte range between them a `field_0x<offset>` member ([`filler_name`]), padded to `size` where one is known.
pub fn layout_line(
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
pub fn layout_of(
    name: &str,
    fields: &[&Value],
    size: Option<u64>,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64, Vec<Member>), String> {
    let mut described = Vec::new();
    let mut fields = fields.to_vec();
    let names: BTreeSet<&str> = fields.iter().filter_map(|f| f["name"].as_str()).collect();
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
        let (text, count) = member_type(name, f, offset, size, structs)?;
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
            members.push(format!(
                "uint1 {}[{}];",
                filler_name(cursor, &names),
                offset - cursor
            ));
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
            members.push(format!(
                "uint1 {}[{}];",
                filler_name(cursor, &names),
                size - cursor
            ));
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

/// The member a run of bytes no field names is sent as, from `offset` (ATL-42): `field_0x8`, what
/// the C shows of it, made unique against the structure's own field `names`.
pub fn filler_name(offset: u64, names: &BTreeSet<&str>) -> String {
    let mut name = format!("field_{offset:#x}");
    while names.contains(name.as_str()) {
        name.push('_');
    }
    name
}

/// Where a filler member [`filler_name`] made begins: `field_0xc` is at 0xc; `None` for a name no
/// filler has.
pub fn filler_offset(name: &str) -> Option<u64> {
    let hex = name.strip_prefix("field_0x")?.trim_end_matches('_');
    u64::from_str_radix(hex, 16).ok()
}

/// The structures decomp was sent: their names, alignments and sizes.
pub type Sized = (
    BTreeSet<String>,
    BTreeMap<String, u64>,
    BTreeMap<String, u64>,
);

/// An annotation union: each member at zero, the largest member its size. A layout which C
/// would round past that size is refused, as a structure's is.
pub fn union_of(
    name: &str,
    fields: &[&Value],
    size: Option<u64>,
    structs: &BTreeSet<String>,
    aligns: &BTreeMap<String, u64>,
    sizes: &BTreeMap<String, u64>,
) -> Result<(String, u64, u64, Vec<Member>), String> {
    let mut declarations = Vec::new();
    let mut members = Vec::new();
    let mut alignment = 1;
    let mut largest = 0;
    let mut seen = BTreeSet::new();
    for f in fields {
        if f["offset"] != 0 || !seen.insert(f["name"].as_str()) {
            return Err(format!(
                "{name}: union members have unique names and offset 0"
            ));
        }
        let (line, align, bytes, described) = layout_of(name, &[*f], None, structs, aligns, sizes)?;
        declarations.push(
            line.split_once('{')
                .unwrap()
                .1
                .rsplit_once('}')
                .unwrap()
                .0
                .trim()
                .to_string(),
        );
        members.extend(described);
        alignment = alignment.max(align);
        largest = largest.max(bytes);
    }
    if largest == 0 || !largest.is_multiple_of(alignment) || size.is_some_and(|n| n != largest) {
        return Err(format!(
            "{name}: a union's size is its largest member, aligned to {alignment}"
        ));
    }
    Ok((
        format!("parse line union {name} {{ {} }};", declarations.join(" ")),
        alignment,
        largest,
        members,
    ))
}
