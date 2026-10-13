// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The model of one layout.

use super::*;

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
    /// A store of zero wider than 8 bytes: a clear, never a boundary (ps4-abi decision-21).
    pub clear: bool,
    pub at: String,
}

impl Access {
    pub fn end(&self) -> u64 {
        self.offset + self.width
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
        format!(
            "{}-byte {} at +{}, {}{of}{clear}",
            self.width,
            self.word(),
            self.offset,
            self.at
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
    /// By offset, then width.
    pub accesses: Vec<Access>,
    /// `[start, end)` a console saw written (ps4-abi decision-9).
    pub written: Vec<(u64, u64)>,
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
    let mut accesses = Vec::new();
    let mut written = Vec::new();
    for (k, key) in keys.iter().enumerate() {
        let record = &measured["structures"][key];
        for a in record["accesses"].as_array().into_iter().flatten() {
            let (Some(offset), Some(width)) = (a["offset"].as_u64(), a["width"].as_u64()) else {
                continue;
            };
            let kind = match (a["access"].as_str(), a["zero"] == true) {
                (Some("read"), _) => Kind::Read,
                (_, true) => Kind::Zero,
                _ => Kind::Write,
            };
            accesses.push(Access {
                key: k,
                offset,
                width,
                kind,
                clear: names::is_wide_clear(a),
                at: a["at"].as_str().unwrap_or("").to_string(),
            });
        }
        for range in record["console_written"].as_array().into_iter().flatten() {
            if let (Some(s), Some(e)) = (range[0].as_u64(), range[1].as_u64()) {
                written.push((s, e));
            }
        }
    }
    accesses.sort_by_key(|a| (a.offset, a.width, a.key));
    let extent = match &entry {
        Some(e) => names::structure_size(e, measured),
        None => None,
    }
    .or_else(|| names::sizing_extent(&measured["structures"][key]));
    let furthest = accesses.iter().map(Access::end).max().unwrap_or(0);
    Model {
        keys,
        bytes: extent.unwrap_or(furthest),
        extent,
        accesses,
        written,
        fields: entry
            .as_ref()
            .and_then(|e| e["fields"].as_array().cloned())
            .unwrap_or_default(),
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
