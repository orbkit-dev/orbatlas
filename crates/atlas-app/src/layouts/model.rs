// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The model of one layout.

use super::*;

use atlas_choices::reach;
use atlas_format::hardware::known::Known;
use atlas_format::measured::{Structure, StructureRecord};

/// How an access reached its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Write,
    Zero,
    Read,
}

/// One measured access through a layout bound to the structure (every bound key's, ps4-abi decision-22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Access {
    /// Which of [`Model::keys`] it was measured at.
    pub key: usize,
    pub offset: u64,
    pub width: u64,
    pub kind: Kind,
    /// A clear among the structure's fields, never a boundary ([`names::is_clear`]).
    pub clear: bool,
    /// A piece of a copy read in the code, no boundary by itself ([`reach::is_piece`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub piece: bool,
    pub at: String,
    /// Where only the code was read making it: at which instruction and through which calls
    /// ([`reach::said`]). `None` for one a run saw.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

impl Access {
    pub fn end(&self) -> u64 {
        self.offset + self.width
    }

    /// Whether a field may begin where it does: `check`'s [`names::begins_field`].
    pub fn is_boundary(&self) -> bool {
        !self.clear && !self.piece
    }

    /// The grid's symbol: `▒` a clear, `W` a value written, `0` zero written, `R` read.
    pub fn symbol(&self) -> char {
        if self.clear {
            return '▒';
        }
        match self.kind {
            Kind::Write => 'W',
            Kind::Zero => '0',
            Kind::Read => 'R',
        }
    }

    pub(crate) fn word(&self) -> &'static str {
        match self.kind {
            Kind::Write => "write",
            Kind::Zero => "write of zero",
            Kind::Read => "read",
        }
    }

    /// `4-byte write of zero at +8, 0x228cb`, and the key where more than one is bound.
    pub fn describe(&self, m: &Model) -> String {
        let of = if m.keys.len() > 1 {
            format!(" of {} ({})", m.keys[self.key], self.key + 1)
        } else {
            String::new()
        };
        let clear = if self.clear {
            ", a clear: the evidence of an extent, never a field boundary (decision-21)"
        } else {
            ""
        };
        let at = self.said.as_ref().unwrap_or(&self.at);
        format!(
            "{}-byte {} at +{}, {at}{of}{clear}",
            self.width,
            self.word(),
            self.offset,
        )
    }

    /// Its function's code, at its instruction.
    pub fn go(&self, session: &Session, m: &Model) -> Go {
        let nid = session.measured()["structures"][&m.keys[self.key]]["from"]["function_nid"]
            .as_str()
            .unwrap_or("")
            .to_string();
        match names::parse_address(&self.at) {
            Some(at) => Go::Code {
                library: session.library().to_string(),
                nid,
                at,
            },
            None => Go::Function {
                library: session.library().to_string(),
                nid,
            },
        }
    }
}

/// A layout as a person divides it: its bound keys, its extent, every access, and the fields.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    /// The key selected, then every other key the structure binds.
    pub keys: Vec<String>,
    /// The extent `check` holds the fields to: the largest bound, or a console's exact size.
    pub extent: Option<u64>,
    /// How many bytes the grid holds: the extent, or the furthest access without one.
    pub bytes: u64,
    /// What the extent rests on where only the code was read giving it ([`reach::size_said`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extent_said: Option<String>,
    /// Whether the extent is a length the library hands on with the pointer, as a reading cited
    /// for the size says ([`reach::cited_size`]), and no measurement.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cited: bool,
    /// The constant numbers the code hands on together with the pointer, which a reading may cite
    /// for the size ([`reach::citable_lengths`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lengths: Vec<String>,
    /// By offset, then width.
    pub accesses: Vec<Access>,
    /// What the code was read accessing in an array inside the structure: shown, and evidence of no
    /// field ([`reach::unplaced`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unplaced: Vec<Access>,
    /// `[start, end)` a console saw written (ps4-abi decision-9), and an input the caller sets before.
    pub written: Vec<(u64, u64)>,
    /// What was known of the bytes without a console's dumps, by offset
    /// ([`atlas_format::hardware::known`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<Known>,
    pub fields: Vec<Value>,
    pub bound: Option<String>,
    pub opaque: bool,
}

/// The model of the layout measured at `key`, with every key its structure binds.
pub fn model(session: &Session, key: &str) -> Model {
    let measured = session.measured();
    let entry = session
        .structure_entry(key)
        .map(|i| session.names()["structures"][i].clone());
    let mut keys = vec![key.to_string()];
    if let Some(e) = &entry {
        keys.extend(
            names::bound_keys(e)
                .into_iter()
                .filter(|k| *k != key)
                .map(str::to_string),
        );
    }
    let sizes = names::constant_set_sizes(session.names());
    let fields: Vec<Value> = entry
        .as_ref()
        .and_then(|e| e["fields"].as_array().cloned())
        .unwrap_or_default();
    let spans = names::field_spans(&fields, &sizes);
    // The layouts as check holds the fields to them, and as a structure not divided yet begins.
    let mut records: Vec<(&str, Structure)> = keys
        .iter()
        .map(|k| {
            let record = &measured["structures"][k];
            (k.as_str(), record.structure().into_owned())
        })
        .collect();
    let end = match &entry {
        Some(e) if !fields.is_empty() => reach::fields_end(e, &sizes),
        _ => Some(u64::MAX),
    };
    reach::settle(entry.as_ref().unwrap_or(&Value::Null), &mut records, end);
    let mut accesses = Vec::new();
    let mut unplaced = Vec::new();
    let mut written = Vec::new();
    let mut known = Vec::new();
    let shown = |k: usize, a: &atlas_format::measured::Access| {
        let kind = match (a.access.as_str(), a.zero) {
            ("read", _) => Kind::Read,
            (_, Some(Some(true))) => Kind::Zero,
            _ => Kind::Write,
        };
        Some(Access {
            key: k,
            offset: u64::try_from(a.offset).ok()?,
            width: a.width,
            kind,
            clear: names::is_clear(a, &spans),
            piece: a.rest.contains_key(reach::PIECE),
            at: a.at.clone().unwrap_or_default(),
            said: reach::said(a),
        })
    };
    let settled = {
        let records: Vec<(&str, &Structure)> = records.iter().map(|(k, r)| (*k, r)).collect();
        names::bound_size(&records).ok().flatten()
    };
    for (k, (_, record)) in records.iter().enumerate() {
        accesses.extend(record.accesses.iter().filter_map(|a| shown(k, a)));
        let within = settled.as_ref().map(|(size, _)| *size);
        let inside = reach::unplaced(record, within);
        unplaced.extend(inside.iter().filter_map(|a| shown(k, a)));
        let ranges = atlas_format::hardware::console_ranges(record);
        written.extend(ranges.into_iter().map(|[s, e]| (s, e)));
        known.extend(atlas_format::hardware::console_known(record));
    }
    accesses.sort_by_key(|a| (a.offset, a.width, a.key));
    known.sort_by_key(|k| k.offset);
    unplaced.sort_by_key(|a| (a.offset, a.width, a.key));
    let extent = settled
        .as_ref()
        .map(|(size, _)| *size)
        .or_else(|| names::sizing_extent(&records[0].1));
    let sized = settled.as_ref().and_then(|(_, by)| {
        let of = records.iter().find(|(k, _)| k == by);
        of?.1.write_extent.as_ref()
    });
    let extent_said = sized.and_then(reach::size_said);
    let cited = sized.is_some_and(reach::is_cited);
    let lengths = records
        .iter()
        .flat_map(|(_, r)| reach::citable_lengths(r))
        .collect();
    let furthest = accesses.iter().map(Access::end).max().unwrap_or(0);
    Model {
        keys,
        bytes: extent.unwrap_or(furthest),
        extent,
        extent_said,
        cited,
        lengths,
        accesses,
        unplaced,
        written,
        known,
        fields,
        bound: entry
            .as_ref()
            .and_then(|e| e["structure"].as_str().map(str::to_string)),
        opaque: entry.as_ref().is_some_and(|e| e["opaque"] == true),
    }
}

/// A field's `[offset, end)`, when its type can be sized.
pub fn span(field: &Value) -> Option<(u64, u64)> {
    let offset = field["offset"].as_u64()?;
    let size = atlas_shared::types::type_size(
        field["type"].as_str()?,
        &std::collections::BTreeMap::<String, u64>::new(),
    )?;
    Some((offset, offset + size))
}

/// The field whose bytes hold `byte`.
pub fn field_at(m: &Model, byte: u64) -> Option<usize> {
    m.fields
        .iter()
        .position(|f| span(f).is_some_and(|(o, e)| o <= byte && byte < e))
}

pub(crate) fn is_filler(field: &Value) -> bool {
    field["type"].as_str().is_some_and(names::is_filler)
}

/// One run of filler, named by its offset and backed by the measurement that says why it is bytes.
pub(crate) fn filler(offset: u64, bytes: u64, fact: String) -> Value {
    json!({"offset": offset, "name": format!("unmeasured{offset}"),
           "type": format!("uint8_t[{bytes}]"),
           "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": fact}]})
}
