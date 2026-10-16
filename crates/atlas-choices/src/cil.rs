// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A CIL (.NET) assembly's metadata, as much of it as names a constant (ATL-90): the shell's
//! assemblies are ELF images with a PE image embedded, whose metadata (ECMA-335 II.24, signature
//! `BSJB`) holds each enum's members as fields with a constant each. Read by hand, from the bytes
//! of the file, nothing run: the metadata root and its streams (`#~`, `#Strings`, `#Blob`), the
//! row sizes of the tables up to Constant (0x0B), and of them the TypeDef, Field and Constant rows.
//! Nothing of what it reads is written anywhere: it comes from the person's own store at run time.

/// One constant of a field: the type it is a member of, its name and its 32-bit value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constant {
    /// The namespace of the type the field is of, `Sce.Vsh.Common`; empty for none.
    pub namespace: String,
    /// The type's name, `ErrorCode`.
    pub type_name: String,
    /// The field's name.
    pub name: String,
    /// The value, a 4-byte integer's bits (ELEMENT_TYPE_I4 or U4).
    pub value: u32,
}

impl Constant {
    /// The type's full name, `Sce.Vsh.Common.ErrorCode`.
    pub fn full_type(&self) -> String {
        if self.namespace.is_empty() {
            self.type_name.clone()
        } else {
            format!("{}.{}", self.namespace, self.type_name)
        }
    }
}

/// The metadata root's signature.
const SIGNATURE: &[u8; 4] = b"BSJB";

/// The tables up to Constant (ECMA-335 II.22), by number.
const MODULE: usize = 0x00;
const TYPE_REF: usize = 0x01;
const TYPE_DEF: usize = 0x02;
const FIELD_PTR: usize = 0x03;
const FIELD: usize = 0x04;
const METHOD_PTR: usize = 0x05;
const METHOD_DEF: usize = 0x06;
const PARAM_PTR: usize = 0x07;
const PARAM: usize = 0x08;
const INTERFACE_IMPL: usize = 0x09;
const MEMBER_REF: usize = 0x0a;
const CONSTANT: usize = 0x0b;
const PROPERTY: usize = 0x17;
const MODULE_REF: usize = 0x1a;
const TYPE_SPEC: usize = 0x1b;
const ASSEMBLY_REF: usize = 0x23;

/// ELEMENT_TYPE_I4 and ELEMENT_TYPE_U4, the constants of 4 bytes.
const I4: u8 = 0x08;
const U4: u8 = 0x09;

/// The bytes of a file, every read bounded.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn at(&self, offset: usize, len: usize) -> Result<&'a [u8], String> {
        offset
            .checked_add(len)
            .and_then(|end| self.0.get(offset..end))
            .ok_or_else(|| format!("the metadata ends before {offset:#x}+{len}"))
    }

    fn u8(&self, offset: usize) -> Result<u8, String> {
        Ok(self.at(offset, 1)?[0])
    }

    fn u16(&self, offset: usize) -> Result<u16, String> {
        let b = self.at(offset, 2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&self, offset: usize) -> Result<u32, String> {
        let b = self.at(offset, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&self, offset: usize) -> Result<u64, String> {
        let b = self.at(offset, 8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(u64::from_le_bytes(a))
    }

    /// An index of 2 or 4 bytes.
    fn index(&self, offset: usize, wide: bool) -> Result<usize, String> {
        Ok(if wide {
            self.u32(offset)? as usize
        } else {
            usize::from(self.u16(offset)?)
        })
    }

    /// The NUL-terminated string at `offset`.
    fn string(&self, offset: usize) -> Result<&'a str, String> {
        let rest = self
            .0
            .get(offset..)
            .ok_or_else(|| format!("no string at {offset:#x}"))?;
        let end = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| format!("the string at {offset:#x} has no end"))?;
        std::str::from_utf8(&rest[..end])
            .map_err(|_| format!("the string at {offset:#x} is not UTF-8"))
    }
}

/// A stream of the metadata: where it starts in the file and how long it is.
#[derive(Debug, Clone, Copy)]
struct Stream {
    start: usize,
    size: usize,
}

/// Every 4-byte constant of a field in the first CIL metadata `file` holds, in the Constant
/// table's order; the error says why none could be read (no metadata, or metadata that ends
/// early or is not laid out as ECMA-335 says).
pub fn constants(file: &[u8]) -> Result<Vec<Constant>, String> {
    let mut last = "no CIL metadata (no BSJB signature)".to_string();
    let mut from = 0;
    while let Some(at) = find(&file[from..], SIGNATURE).map(|i| i + from) {
        match constants_at(file, at) {
            Ok(c) => return Ok(c),
            Err(why) => last = format!("the metadata at {at:#x}: {why}"),
        }
        from = at + 1;
    }
    Err(last)
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The constants of the metadata whose root is at `root`.
fn constants_at(file: &[u8], root: usize) -> Result<Vec<Constant>, String> {
    let b = Bytes(file);
    let version = b.u32(root + 12)? as usize;
    if version > 255 {
        return Err(format!("a version string of {version} bytes"));
    }
    let mut p = root + 16 + version + 2;
    let count = b.u16(p)?;
    p += 2;
    let (mut tables, mut strings, mut blob) = (None, None, None);
    for _ in 0..count {
        let offset = b.u32(p)? as usize;
        let size = b.u32(p + 4)? as usize;
        let name = b.string(p + 8)?;
        p = (p + 8 + name.len() + 1 + 3) & !3;
        let s = Stream {
            start: root + offset,
            size,
        };
        b.at(s.start, s.size)?;
        match name {
            "#~" | "#-" => tables = Some(s),
            "#Strings" => strings = Some(s),
            "#Blob" => blob = Some(s),
            _ => {}
        }
    }
    let tables = tables.ok_or("no #~ stream")?;
    let strings = strings.ok_or("no #Strings stream")?;
    let blob = blob.ok_or("no #Blob stream")?;

    let t = tables.start;
    let heaps = b.u8(t + 6)?;
    let valid = b.u64(t + 8)?;
    let mut rows = [0usize; 64];
    let mut q = t + 24;
    for (i, r) in rows.iter_mut().enumerate() {
        if valid >> i & 1 == 1 {
            *r = b.u32(q)? as usize;
            q += 4;
        }
    }
    // An uncompressed stream's extra data (heap flag 0x40) follows the row counts.
    if heaps & 0x40 != 0 {
        q += 4;
    }
    let wide_string = heaps & 0x01 != 0;
    let guid = if heaps & 0x02 != 0 { 4 } else { 2 };
    let wide_blob = heaps & 0x04 != 0;
    let s = if wide_string { 4 } else { 2 };
    let bl = if wide_blob { 4 } else { 2 };
    let idx = |table: usize| if rows[table] > 0xffff { 4 } else { 2 };
    let coded = |of: &[usize], bits: u32| {
        let max = of.iter().map(|&t| rows[t]).max().unwrap_or(0);
        if max >= 1 << (16 - bits) {
            4
        } else {
            2
        }
    };
    let type_def_or_ref = coded(&[TYPE_DEF, TYPE_REF, TYPE_SPEC], 2);
    let resolution_scope = coded(&[MODULE, MODULE_REF, ASSEMBLY_REF, TYPE_REF], 2);
    let has_constant = coded(&[FIELD, PARAM, PROPERTY], 2);
    let member_ref_parent = coded(&[TYPE_DEF, TYPE_REF, MODULE_REF, METHOD_DEF, TYPE_SPEC], 3);
    let size = |table: usize| -> usize {
        match table {
            MODULE => 2 + s + guid * 3,
            TYPE_REF => resolution_scope + s * 2,
            TYPE_DEF => 4 + s * 2 + type_def_or_ref + idx(FIELD) + idx(METHOD_DEF),
            FIELD_PTR => idx(FIELD),
            FIELD => 2 + s + bl,
            METHOD_PTR => idx(METHOD_DEF),
            METHOD_DEF => 4 + 2 + 2 + s + bl + idx(PARAM),
            PARAM_PTR => idx(PARAM),
            PARAM => 2 + 2 + s,
            INTERFACE_IMPL => idx(TYPE_DEF) + type_def_or_ref,
            MEMBER_REF => member_ref_parent + s + bl,
            _ => 2 + has_constant + bl,
        }
    };
    let mut start = [0usize; CONSTANT + 1];
    for table in 0..=CONSTANT {
        start[table] = q;
        q += size(table) * rows[table];
    }
    b.at(start[CONSTANT], size(CONSTANT) * rows[CONSTANT])?;
    if rows[FIELD_PTR] > 0 {
        return Err("a FieldPtr table, which this reader does not follow".into());
    }

    let string = |i: usize| -> Result<&str, String> {
        if i >= strings.size {
            return Err(format!("a string index {i:#x} past #Strings"));
        }
        b.string(strings.start + i)
    };
    let blob_at = |i: usize| -> Result<&[u8], String> {
        if i >= blob.size {
            return Err(format!("a blob index {i:#x} past #Blob"));
        }
        let o = blob.start + i;
        let first = b.u8(o)?;
        let (len, head) = if first & 0x80 == 0 {
            (usize::from(first), 1)
        } else if first & 0xc0 == 0x80 {
            (
                (usize::from(first & 0x3f) << 8) | usize::from(b.u8(o + 1)?),
                2,
            )
        } else {
            let rest = b.at(o + 1, 3)?;
            (
                (usize::from(first & 0x1f) << 24)
                    | (usize::from(rest[0]) << 16)
                    | (usize::from(rest[1]) << 8)
                    | usize::from(rest[2]),
                4,
            )
        };
        b.at(o + head, len)
    };

    // Each TypeDef: its first field (1-based), namespace and name, in the table's order.
    let mut types = Vec::with_capacity(rows[TYPE_DEF]);
    for r in 0..rows[TYPE_DEF] {
        let o = start[TYPE_DEF] + r * size(TYPE_DEF);
        let name = string(b.index(o + 4, wide_string)?)?;
        let namespace = string(b.index(o + 4 + s, wide_string)?)?;
        let fields = b.index(o + 4 + 2 * s + type_def_or_ref, idx(FIELD) == 4)?;
        types.push((fields, namespace, name));
    }
    let owner = |field: usize| {
        // The last type whose field list starts at or before the field.
        let i = types.partition_point(|(first, _, _)| *first <= field);
        i.checked_sub(1).map(|i| (types[i].1, types[i].2))
    };

    let mut out = Vec::new();
    for r in 0..rows[CONSTANT] {
        let o = start[CONSTANT] + r * size(CONSTANT);
        let ty = b.u8(o)?;
        let parent = b.index(o + 2, has_constant == 4)?;
        if parent & 3 != 0 || !matches!(ty, I4 | U4) {
            continue;
        }
        let field = parent >> 2;
        if field == 0 || field > rows[FIELD] {
            return Err(format!("a constant of field {field}, past the Field table"));
        }
        let value = blob_at(b.index(o + 2 + has_constant, wide_blob)?)?;
        let Some(v) = value.get(..4) else {
            return Err(format!("a 4-byte constant of {} bytes", value.len()));
        };
        let fo = start[FIELD] + (field - 1) * size(FIELD);
        let name = string(b.index(fo + 2, wide_string)?)?;
        let (namespace, type_name) = owner(field).unwrap_or(("", ""));
        out.push(Constant {
            namespace: namespace.to_string(),
            type_name: type_name.to_string(),
            name: name.to_string(),
            value: u32::from_le_bytes([v[0], v[1], v[2], v[3]]),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ATL-90: a hand-built assembly's enum reads back, each member with its type and value,
    /// behind an ELF's and a PE's first bytes (atlas-testkit's). The controls: a file with no metadata, and one cut
    /// short, read nothing and say why.
    #[test]
    fn a_synthetic_assemblys_constants_read_back() {
        let file = atlas_testkit::cil::assembly(&[
            (
                "Sce.Tiny.Common",
                "ErrorCode",
                &[
                    ("SCE_TINY_ERROR_ONE", 0x80ff_0001),
                    ("SCE_TINY_ERROR_TWO", 0x80ff_0002),
                ],
            ),
            ("Sce.Tiny", "Other", &[("SOMETHING", 7)]),
        ]);
        let c = constants(&file).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(3, c.len(), "{c:?}");
        assert_eq!("Sce.Tiny.Common.ErrorCode", c[0].full_type());
        assert_eq!(
            ("SCE_TINY_ERROR_ONE", 0x80ff_0001),
            (c[0].name.as_str(), c[0].value)
        );
        assert_eq!(
            ("SCE_TINY_ERROR_TWO", 0x80ff_0002),
            (c[1].name.as_str(), c[1].value)
        );
        assert_eq!("Sce.Tiny.Other", c[2].full_type());
        assert_eq!(7, c[2].value);

        let why = constants(b"\x7fELF no metadata here").expect_err("none");
        assert!(why.contains("no CIL metadata"), "{why}");
        let cut = &file[..file.len() - 40];
        let why = constants(cut).expect_err("cut short");
        assert!(why.contains("the metadata at"), "{why}");
    }
}
