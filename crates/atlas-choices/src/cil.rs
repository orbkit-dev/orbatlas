// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A CIL (.NET) assembly's metadata, as much of it as names a constant (ATL-90): the shell's
//! assemblies are ELF images with a PE image embedded, whose metadata (ECMA-335 II.24, signature
//! `BSJB`) holds each enum's members as fields with a constant each. Read by hand, from the bytes
//! of the file, nothing run: the metadata root and its streams (`#~`, `#Strings`, `#Blob`), the
//! row sizes of the tables up to NestedClass (0x29), and of them the TypeDef, Field, Constant and
//! NestedClass rows.
//! Nothing of what it reads is written anywhere: it comes from the person's own store at run time.

/// One constant of a field: the type it is a member of, its name and its integer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constant {
    /// The namespace of the type the field is of, `Sce.Vsh.Common`; empty for none.
    pub namespace: String,
    /// The type's name, `ErrorCode`.
    pub type_name: String,
    /// The full name of the type that the type is nested in, `Sce.Vsh.Outer/Inner`; empty for none.
    pub outer: String,
    /// The field's name.
    pub name: String,
    /// The value's bits, as many as [`Self::integer`] has.
    pub value: u64,
    pub integer: Integer,
}

/// The type of an integer constant: how many bytes it has (1, 2, 4 or 8), and whether its top bit is
/// a sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Integer {
    pub bytes: u8,
    pub signed: bool,
}

/// The integer types by their names in C, in the order of ELEMENT_TYPE_I1 to ELEMENT_TYPE_U8.
const INTEGERS: [(&str, Integer); 8] = {
    const fn of(bytes: u8, signed: bool) -> Integer {
        Integer { bytes, signed }
    }
    [
        ("int8_t", of(1, true)),
        ("uint8_t", of(1, false)),
        ("int16_t", of(2, true)),
        ("uint16_t", of(2, false)),
        ("int32_t", of(4, true)),
        ("uint32_t", of(4, false)),
        ("int64_t", of(8, true)),
        ("uint64_t", of(8, false)),
    ]
};

impl Integer {
    /// The type of the C name `name`, `int8_t`.
    pub fn of_name(name: &str) -> Option<Integer> {
        INTEGERS.iter().find(|(n, _)| *n == name).map(|(_, i)| *i)
    }

    /// The type's name in C.
    pub fn name(self) -> &'static str {
        let named = INTEGERS.iter().find(|(_, i)| *i == self);
        named.map_or("", |(n, _)| n)
    }

    /// Whether the type has room for `bits`.
    pub fn holds(self, bits: u64) -> bool {
        bits <= u64::MAX >> (64 - 8 * u32::from(self.bytes))
    }

    /// The number that `bits` are in this type.
    pub fn read(self, bits: u64) -> i128 {
        let size = 8 * u32::from(self.bytes);
        let negative = self.signed && bits >> (size - 1) & 1 == 1;
        i128::from(bits) - if negative { 1 << size } else { 0 }
    }

    /// Whether `bits` are `number`. In 1 or 2 bytes they are only what the type reads: C makes an
    /// `int` of either, with its sign. In 4 or 8 bytes a signed and an unsigned number of the same
    /// bits are equal in C.
    pub fn is(self, bits: u64, number: i64) -> bool {
        match self.bytes {
            1 | 2 => self.read(bits) == i128::from(number),
            4 => {
                let unsigned = u32::try_from(number).ok();
                let signed = i32::try_from(number).ok().map(|n| n as u32);
                unsigned.or(signed).map(u64::from) == Some(bits)
            }
            _ => bits == number as u64,
        }
    }
}

impl Constant {
    /// The type's name with its namespace, `Sce.Vsh.Common.ErrorCode`, and without the types it is
    /// nested in.
    pub fn full_type(&self) -> String {
        dotted(&self.namespace, &self.type_name)
    }

    /// The type's full name with every type it is nested in, `Sce.Vsh.Outer/Inner`.
    pub fn path(&self) -> String {
        nested(&self.outer, &self.full_type())
    }

    /// The value, where the integer has 4 bytes.
    pub fn word(&self) -> Option<u32> {
        (self.integer.bytes == 4).then_some(self.value as u32)
    }

    /// Whether the constant is `number` ([`Integer::is`]).
    pub fn is(&self, number: i64) -> bool {
        self.integer.is(self.value, number)
    }
}

fn dotted(namespace: &str, name: &str) -> String {
    if namespace.is_empty() {
        name.to_string()
    } else {
        format!("{namespace}.{name}")
    }
}

fn nested(outer: &str, inner: &str) -> String {
    if outer.is_empty() {
        inner.to_string()
    } else {
        format!("{outer}/{inner}")
    }
}

/// The metadata root's signature.
const SIGNATURE: &[u8; 4] = b"BSJB";

/// The tables up to NestedClass (ECMA-335 II.22), by number.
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
const CUSTOM_ATTRIBUTE: usize = 0x0c;
const FIELD_MARSHAL: usize = 0x0d;
const DECL_SECURITY: usize = 0x0e;
const CLASS_LAYOUT: usize = 0x0f;
const FIELD_LAYOUT: usize = 0x10;
const STAND_ALONE_SIG: usize = 0x11;
const EVENT_MAP: usize = 0x12;
const EVENT_PTR: usize = 0x13;
const EVENT: usize = 0x14;
const PROPERTY_MAP: usize = 0x15;
const PROPERTY_PTR: usize = 0x16;
const PROPERTY: usize = 0x17;
const METHOD_SEMANTICS: usize = 0x18;
const METHOD_IMPL: usize = 0x19;
const MODULE_REF: usize = 0x1a;
const TYPE_SPEC: usize = 0x1b;
const IMPL_MAP: usize = 0x1c;
const FIELD_RVA: usize = 0x1d;
const ENC_LOG: usize = 0x1e;
const ENC_MAP: usize = 0x1f;
const ASSEMBLY: usize = 0x20;
const ASSEMBLY_PROCESSOR: usize = 0x21;
const ASSEMBLY_OS: usize = 0x22;
const ASSEMBLY_REF: usize = 0x23;
const ASSEMBLY_REF_PROCESSOR: usize = 0x24;
const ASSEMBLY_REF_OS: usize = 0x25;
const FILE: usize = 0x26;
const EXPORTED_TYPE: usize = 0x27;
const MANIFEST_RESOURCE: usize = 0x28;
const NESTED_CLASS: usize = 0x29;
const GENERIC_PARAM: usize = 0x2a;
const METHOD_SPEC: usize = 0x2b;
const GENERIC_PARAM_CONSTRAINT: usize = 0x2c;

/// The type of a constant of the element type `ty`, where it is an integer: ELEMENT_TYPE_I1 (4) to
/// ELEMENT_TYPE_U8 (11). Booleans, characters, floats and strings are none.
fn integer(ty: u8) -> Option<Integer> {
    let (_, integer) = INTEGERS.get(usize::from(ty.checked_sub(4)?))?;
    Some(*integer)
}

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

/// Every integer constant of a field in the first CIL metadata `file` holds, in the Constant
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
    let has_attribute = coded(
        &[
            METHOD_DEF,
            FIELD,
            TYPE_REF,
            TYPE_DEF,
            PARAM,
            INTERFACE_IMPL,
            MEMBER_REF,
            MODULE,
            DECL_SECURITY,
            PROPERTY,
            EVENT,
            STAND_ALONE_SIG,
            MODULE_REF,
            TYPE_SPEC,
            ASSEMBLY,
            ASSEMBLY_REF,
            FILE,
            EXPORTED_TYPE,
            MANIFEST_RESOURCE,
            GENERIC_PARAM,
            GENERIC_PARAM_CONSTRAINT,
            METHOD_SPEC,
        ],
        5,
    );
    let attribute_type = coded(&[METHOD_DEF, MEMBER_REF], 3);
    let has_marshal = coded(&[FIELD, PARAM], 1);
    let has_security = coded(&[TYPE_DEF, METHOD_DEF, ASSEMBLY], 2);
    let has_semantics = coded(&[EVENT, PROPERTY], 1);
    let method_def_or_ref = coded(&[METHOD_DEF, MEMBER_REF], 1);
    let member_forwarded = coded(&[FIELD, METHOD_DEF], 1);
    let implementation = coded(&[FILE, ASSEMBLY_REF, EXPORTED_TYPE], 2);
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
            CONSTANT => 2 + has_constant + bl,
            CUSTOM_ATTRIBUTE => has_attribute + attribute_type + bl,
            FIELD_MARSHAL => has_marshal + bl,
            DECL_SECURITY => 2 + has_security + bl,
            CLASS_LAYOUT => 2 + 4 + idx(TYPE_DEF),
            FIELD_LAYOUT | FIELD_RVA => 4 + idx(FIELD),
            STAND_ALONE_SIG | TYPE_SPEC => bl,
            EVENT_MAP => idx(TYPE_DEF) + idx(EVENT),
            EVENT_PTR => idx(EVENT),
            EVENT => 2 + s + type_def_or_ref,
            PROPERTY_MAP => idx(TYPE_DEF) + idx(PROPERTY),
            PROPERTY_PTR => idx(PROPERTY),
            PROPERTY => 2 + s + bl,
            METHOD_SEMANTICS => 2 + idx(METHOD_DEF) + has_semantics,
            METHOD_IMPL => idx(TYPE_DEF) + method_def_or_ref * 2,
            MODULE_REF => s,
            IMPL_MAP => 2 + member_forwarded + s + idx(MODULE_REF),
            ENC_LOG => 8,
            ENC_MAP | ASSEMBLY_PROCESSOR => 4,
            ASSEMBLY => 16 + bl + s * 2,
            ASSEMBLY_OS => 12,
            ASSEMBLY_REF => 12 + bl * 2 + s * 2,
            ASSEMBLY_REF_PROCESSOR => 4 + idx(ASSEMBLY_REF),
            ASSEMBLY_REF_OS => 12 + idx(ASSEMBLY_REF),
            FILE => 4 + s + bl,
            EXPORTED_TYPE => 8 + s * 2 + implementation,
            MANIFEST_RESOURCE => 8 + s + implementation,
            _ => idx(TYPE_DEF) * 2,
        }
    };
    let mut start = [0usize; NESTED_CLASS + 1];
    for table in 0..=NESTED_CLASS {
        start[table] = q;
        // Each table lies in the file, so a row count that no file holds adds up to no overflow.
        let bytes = size(table)
            .checked_mul(rows[table])
            .ok_or_else(|| format!("a table of {} rows", rows[table]))?;
        b.at(q, bytes)?;
        q += bytes;
    }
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
        types
            .partition_point(|(first, _, _)| *first <= field)
            .checked_sub(1)
    };
    // The type that each nested type is in, both from 0.
    let mut inside = std::collections::BTreeMap::new();
    for r in 0..rows[NESTED_CLASS] {
        let o = start[NESTED_CLASS] + r * size(NESTED_CLASS);
        let wide = idx(TYPE_DEF) == 4;
        let of = [b.index(o, wide)?, b.index(o + idx(TYPE_DEF), wide)?];
        if of.iter().any(|t| *t == 0 || *t > types.len()) {
            return Err("a nested type past the TypeDef table".into());
        }
        inside.insert(of[0] - 1, of[1] - 1);
    }
    let outer = |ty: usize| -> Result<String, String> {
        let mut out = String::new();
        let mut at = ty;
        // A type in itself would have no end: no file nests deeper than it has nested types.
        for _ in 0..=inside.len() {
            let Some(&o) = inside.get(&at) else {
                return Ok(out);
            };
            let name = dotted(types[o].1, types[o].2);
            out = if out.is_empty() {
                name
            } else {
                nested(&name, &out)
            };
            at = o;
        }
        Err("a type nested in itself".into())
    };

    let mut out = Vec::new();
    for r in 0..rows[CONSTANT] {
        let o = start[CONSTANT] + r * size(CONSTANT);
        let ty = b.u8(o)?;
        let parent = b.index(o + 2, has_constant == 4)?;
        let (0, Some(integer)) = (parent & 3, integer(ty)) else {
            continue;
        };
        let bytes = usize::from(integer.bytes);
        let field = parent >> 2;
        if field == 0 || field > rows[FIELD] {
            return Err(format!("a constant of field {field}, past the Field table"));
        }
        let value = blob_at(b.index(o + 2 + has_constant, wide_blob)?)?;
        let Some(v) = value.get(..bytes) else {
            return Err(format!("a {bytes}-byte constant of {} bytes", value.len()));
        };
        let fo = start[FIELD] + (field - 1) * size(FIELD);
        let name = string(b.index(fo + 2, wide_string)?)?;
        let ty = owner(field);
        let (namespace, type_name) = ty.map_or(("", ""), |i| (types[i].1, types[i].2));
        out.push(Constant {
            namespace: namespace.to_string(),
            type_name: type_name.to_string(),
            outer: ty.map_or(Ok(String::new()), outer)?,
            name: name.to_string(),
            value: v.iter().rev().fold(0, |all, b| all << 8 | u64::from(*b)),
            integer,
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

    /// atl-107.93: an integer of each width is read with its bytes, and a type in another type with
    /// the types around it, so that one field of two nested types of one name is two constants. The
    /// controls: the same types side by side have one name, and a number that the bytes hold only
    /// at another width is not the constant's.
    #[test]
    fn every_width_and_the_types_around_a_type_read_back() {
        use atlas_testkit::cil::{assembly_of, Member, TypeOf};
        let members = [
            Member::new("Byte", 0x80, 1),
            Member::new("Short", 0xfffe, 2),
            Member::new("Int", 0xffff_ffff, 4),
            Member::new("Long", u64::MAX, 8),
            Member::signed("SignedByte", 0x80, 1),
            Member::signed("SignedShort", 0xfffe, 2),
            Member::signed("SignedInt", 0xffff_ffff, 4),
            Member::signed("SignedLong", u64::MAX, 8),
        ];
        let ty = |namespace, name, inside| TypeOf {
            namespace,
            name,
            inside,
            members: &members,
        };
        let types = [
            ty("Sce.Tiny", "One", None),
            ty("", "Label", Some(0)),
            ty("Sce.Tiny", "Two", None),
            ty("", "Label", Some(2)),
            ty("", "Deep", Some(3)),
        ];
        let c = constants(&assembly_of(&types)).unwrap_or_else(|e| panic!("{e}"));
        let paths: Vec<_> = c.iter().step_by(8).map(Constant::path).collect();
        let want = [
            "Sce.Tiny.One",
            "Sce.Tiny.One/Label",
            "Sce.Tiny.Two",
            "Sce.Tiny.Two/Label",
            "Sce.Tiny.Two/Label/Deep",
        ];
        assert_eq!(want, paths[..]);
        assert_eq!("Label", c[8].full_type());
        let read: Vec<_> = c[..8].iter().map(|c| (c.value, c.integer.name())).collect();
        assert_eq!(
            vec![
                (0x80, "uint8_t"),
                (0xfffe, "uint16_t"),
                (0xffff_ffff, "uint32_t"),
                (u64::MAX, "uint64_t"),
                (0x80, "int8_t"),
                (0xfffe, "int16_t"),
                (0xffff_ffff, "int32_t"),
                (u64::MAX, "int64_t"),
            ],
            read
        );
        for c in &c[..8] {
            assert_eq!(Integer::of_name(c.integer.name()), Some(c.integer));
            assert!(c.integer.holds(c.value));
            assert_eq!(c.integer.holds(c.value << 1), c.integer.bytes == 8);
        }
        // A byte of 0x80 is 128 and never -128, and a signed one is the other. In 4 and 8 bytes
        // both numbers have the same bits in C.
        for (i, yes, no) in [
            (0, [0x80, 0x80], [-0x80, -0x8000]),
            (1, [0xfffe, 0xfffe], [-2, 0xfe]),
            (2, [0xffff_ffff, -1], [0xff, i64::MIN]),
            (3, [-1, -1], [0xffff_ffff, 1]),
            (4, [-0x80, -0x80], [0x80, 0x8080]),
            (5, [-2, -2], [0xfffe, -65538]),
            (6, [0xffff_ffff, -1], [0xff, i64::MIN]),
            (7, [-1, -1], [0xffff_ffff, 1]),
        ] {
            assert!(yes.iter().all(|n| c[i].is(*n)), "{}", c[i].name);
            assert!(!no.iter().any(|n| c[i].is(*n)), "{}", c[i].name);
        }
        let apart = types.map(|t| TypeOf { inside: None, ..t });
        let c = constants(&assembly_of(&apart)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(c[8].path(), c[24].path());

        let looped = [ty("", "A", Some(1)), ty("", "B", Some(0))];
        let why = constants(&assembly_of(&looped)).expect_err("no end");
        assert!(why.contains("nested in itself"), "{why}");
    }
}
