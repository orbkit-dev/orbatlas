// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A CIL (.NET) assembly built by hand (ATL-90): an ELF's header, a PE's `MZ`, then metadata
//! (ECMA-335 II.24) whose TypeDef, Field, Constant and NestedClass rows hold the enums a test
//! names, each member an integer constant. What a test puts in a store of its own where a console's shell
//! assemblies lie; every name and value is the test's own, nothing of a console's.

/// The tables written (ECMA-335 II.22), by number.
const MODULE: usize = 0x00;
const TYPE_DEF: usize = 0x02;
const FIELD: usize = 0x04;
const CONSTANT: usize = 0x0b;
const NESTED_CLASS: usize = 0x29;

/// The bytes before the metadata: an ELF64 header of no segment, then a PE's DOS header.
fn prefix() -> Vec<u8> {
    let mut out = vec![0u8; 64];
    out[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    out.extend_from_slice(b"MZ");
    out.resize(64 + 64, 0);
    out
}

/// One type of an assembly: its namespace, its name, and its fields with their values.
pub type Type<'a> = (&'a str, &'a str, &'a [(&'a str, u32)]);

/// A member of a type: its name, its bits, how many bytes they are (1, 2, 4 or 8) and whether the
/// integer is a signed one.
#[derive(Clone, Copy)]
pub struct Member<'a> {
    name: &'a str,
    value: u64,
    bytes: usize,
    signed: bool,
}

impl<'a> Member<'a> {
    pub fn new(name: &'a str, value: u64, bytes: usize) -> Member<'a> {
        Member {
            name,
            value,
            bytes,
            signed: false,
        }
    }

    /// [`Self::new`] of a signed integer.
    pub fn signed(name: &'a str, value: u64, bytes: usize) -> Member<'a> {
        Member {
            signed: true,
            ..Member::new(name, value, bytes)
        }
    }
}

/// One type of an assembly, `inside` the type at that place of the list where it is nested.
#[derive(Clone, Copy)]
pub struct TypeOf<'a> {
    pub namespace: &'a str,
    pub name: &'a str,
    pub inside: Option<usize>,
    pub members: &'a [Member<'a>],
}

/// An assembly whose types are `types`, each a namespace, a name and its fields with their
/// values of 4 bytes, behind [`prefix`]'s bytes.
pub fn assembly(types: &[Type]) -> Vec<u8> {
    let members: Vec<Vec<Member>> = types
        .iter()
        .map(|(_, _, fields)| {
            let fields = fields.iter();
            fields
                .map(|(name, value)| Member::new(name, u64::from(*value), 4))
                .collect()
        })
        .collect();
    let types: Vec<TypeOf> = types
        .iter()
        .zip(&members)
        .map(|((namespace, name, _), members)| TypeOf {
            namespace,
            name,
            inside: None,
            members,
        })
        .collect();
    assembly_of(&types)
}

/// An assembly whose types are `types`, behind [`prefix`]'s bytes.
pub fn assembly_of(types: &[TypeOf]) -> Vec<u8> {
    metadata(&prefix(), types)
}

/// [`assembly`] of `types` written to `dir/<platform>/assembly.dll.sprx`, for a store a test
/// builds (decision-25: tiny's shell); the path written.
pub fn assembly_file(
    dir: &std::path::Path,
    platform: &str,
    types: &[Type],
) -> Result<std::path::PathBuf, String> {
    let dir = dir.join(platform);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join("assembly.dll.sprx");
    std::fs::write(&path, assembly(types)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// The metadata of `types` behind `prefix`.
fn metadata(prefix: &[u8], types: &[TypeOf]) -> Vec<u8> {
    // #Strings: the empty string, then every name.
    let mut strings = vec![0u8];
    let put = |s: &str, strings: &mut Vec<u8>| -> u16 {
        let at = strings.len() as u16;
        strings.extend_from_slice(s.as_bytes());
        strings.push(0);
        at
    };
    // #Blob: the empty blob, then each value.
    let mut blob = vec![0u8];
    let mut type_rows = Vec::new();
    let mut field_rows = Vec::new();
    let mut constant_rows = Vec::new();
    let module = put("synthetic.dll", &mut strings);
    // The <Module> type, which owns no field, as a compiler writes it first.
    let module_type = put("<Module>", &mut strings);
    type_rows.push((module_type, 0u16, 1u16));
    let mut nested_rows = Vec::new();
    for (i, ty) in types.iter().enumerate() {
        let n = put(ty.name, &mut strings);
        let ns = put(ty.namespace, &mut strings);
        type_rows.push((n, ns, field_rows.len() as u16 + 1));
        // Rows are counted from 1, and the first is <Module>.
        nested_rows.extend(ty.inside.map(|o| (i as u16 + 2, o as u16 + 2)));
        for member in ty.members {
            field_rows.push(put(member.name, &mut strings));
            let at = blob.len() as u16;
            blob.push(member.bytes as u8);
            blob.extend_from_slice(&member.value.to_le_bytes()[..member.bytes]);
            let parent = (field_rows.len() as u16) << 2;
            // ELEMENT_TYPE_I1 is 4 and U1 is 5, then those of 2, 4 and 8 bytes.
            let signs = u8::from(!member.signed);
            let element = 4 + 2 * member.bytes.trailing_zeros() as u8 + signs;
            constant_rows.push((element, parent, at));
        }
    }
    while strings.len() % 4 != 0 {
        strings.push(0);
    }
    while blob.len() % 4 != 0 {
        blob.push(0);
    }
    let mut tables = Vec::new();
    tables.extend_from_slice(&0u32.to_le_bytes());
    tables.extend_from_slice(&[2, 0, 0, 1]);
    let mut valid: u64 = 1 << MODULE | 1 << TYPE_DEF | 1 << FIELD | 1 << CONSTANT;
    let mut counts = vec![1, type_rows.len(), field_rows.len(), constant_rows.len()];
    if !nested_rows.is_empty() {
        valid |= 1 << NESTED_CLASS;
        counts.push(nested_rows.len());
    }
    tables.extend_from_slice(&valid.to_le_bytes());
    tables.extend_from_slice(&0u64.to_le_bytes());
    for n in counts {
        tables.extend_from_slice(&(n as u32).to_le_bytes());
    }
    // Module: generation, name, three GUID indexes.
    tables.extend_from_slice(&0u16.to_le_bytes());
    tables.extend_from_slice(&module.to_le_bytes());
    tables.extend_from_slice(&[0; 6]);
    // TypeDef: flags, name, namespace, extends (none), field list, method list.
    for (n, ns, fields) in &type_rows {
        tables.extend_from_slice(&0u32.to_le_bytes());
        tables.extend_from_slice(&n.to_le_bytes());
        tables.extend_from_slice(&ns.to_le_bytes());
        tables.extend_from_slice(&0u16.to_le_bytes());
        tables.extend_from_slice(&fields.to_le_bytes());
        tables.extend_from_slice(&1u16.to_le_bytes());
    }
    // Field: flags (static literal public), name, signature.
    for n in &field_rows {
        tables.extend_from_slice(&0x8056u16.to_le_bytes());
        tables.extend_from_slice(&n.to_le_bytes());
        tables.extend_from_slice(&0u16.to_le_bytes());
    }
    // Constant: type, padding, parent, value.
    for (element, parent, at) in &constant_rows {
        tables.extend_from_slice(&[*element, 0]);
        tables.extend_from_slice(&parent.to_le_bytes());
        tables.extend_from_slice(&at.to_le_bytes());
    }
    // NestedClass: the nested type, the type around it.
    for (inner, outer) in &nested_rows {
        tables.extend_from_slice(&inner.to_le_bytes());
        tables.extend_from_slice(&outer.to_le_bytes());
    }
    while tables.len() % 4 != 0 {
        tables.push(0);
    }

    let version = b"v4.0.30319\0\0";
    let streams: [(&str, &[u8]); 3] = [("#~", &tables), ("#Strings", &strings), ("#Blob", &blob)];
    let mut header = Vec::new();
    for (name, _) in &streams {
        header.extend_from_slice(&[0; 8]);
        header.extend_from_slice(name.as_bytes());
        header.push(0);
        while header.len() % 4 != 0 {
            header.push(0);
        }
    }
    let head = 16 + version.len() + 4 + header.len();
    let mut root = Vec::new();
    root.extend_from_slice(b"BSJB");
    root.extend_from_slice(&1u16.to_le_bytes());
    root.extend_from_slice(&1u16.to_le_bytes());
    root.extend_from_slice(&0u32.to_le_bytes());
    root.extend_from_slice(&(version.len() as u32).to_le_bytes());
    root.extend_from_slice(version);
    root.extend_from_slice(&0u16.to_le_bytes());
    root.extend_from_slice(&(streams.len() as u16).to_le_bytes());
    let mut offset = head;
    for (name, data) in &streams {
        root.extend_from_slice(&(offset as u32).to_le_bytes());
        root.extend_from_slice(&(data.len() as u32).to_le_bytes());
        root.extend_from_slice(name.as_bytes());
        root.push(0);
        while root.len() % 4 != 0 {
            root.push(0);
        }
        offset += data.len();
    }
    for (_, data) in &streams {
        root.extend_from_slice(data);
    }
    let mut out = prefix.to_vec();
    out.extend_from_slice(&root);
    out
}
