// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The measured layouts and what a person does with one (ps4-abi doc-5 §7, ABI-68): the list, the model of
//! one layout — its bound keys, extent, accesses and fields — the byte grid, the fields beside their
//! measurement, the findings, and the edits a split, a merge, a type or a name make. ⚠ A split is
//! offered only where `check` would accept what it makes (ps4-abi decision-21), a type only from an access
//! under the field, and a FreeBSD layout only where every access agrees with it (ps4-abi decision-20): this
//! proposes, a person takes, and `check` holds the file to the measurement on save.

use std::collections::BTreeSet;

use atlas_choices::names::{self, Fault};
use serde::Serialize;
use serde_json::{json, Value};

use crate::marks::{self, Marks};
use crate::Session;

/// Bytes a row of the byte grid.
pub const ROW: u64 = 16;

mod definition;
mod dividing;
mod findings;
mod list;
mod model;
mod naming;
mod typing;

pub use definition::*;
pub use dividing::*;
pub use findings::*;
pub use list::*;
pub use model::*;
pub use naming::*;
pub use typing::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// A layout of 16 bytes whose bytes from 8 on one 4-byte read alone reaches, and how.
    fn read_at_8(clear: bool, piece: bool) -> Model {
        Model {
            keys: vec!["libTiny:tiny:arg0".into()],
            extent: Some(16),
            bytes: 16,
            extent_said: None,
            accesses: vec![Access {
                key: 0,
                offset: 8,
                width: 4,
                kind: Kind::Read,
                clear,
                piece,
                at: "0x40".into(),
                said: None,
            }],
            unplaced: Vec::new(),
            written: Vec::new(),
            known: Vec::new(),
            fields: vec![filler(0, 8, String::new()), filler(8, 8, String::new())],
            bound: Some("Tiny".into()),
            opaque: false,
            cited: false,
            lengths: Vec::new(),
        }
    }

    /// What begins no field gives no type for one, and is no member a FreeBSD header is held to:
    /// a clear, and a piece of a copy. The control is the same access as neither.
    #[test]
    fn a_clear_and_a_piece_of_a_copy_suggest_no_type_and_are_no_member() {
        let layout = atlas_external::freebsd_layout::Layout {
            tag: "tiny".into(),
            header: "sys/sys/tiny".into(),
            line: 1,
            size: 16,
            members: Vec::new(),
            commit: "0".repeat(40),
            tree: "synthetic".into(),
        };
        let member = json!({"offset": 8, "name": "b", "type": "uint32_t"});
        let proposal: Proposal = Ok((layout, vec![member]));
        let seen = |clear, piece| {
            let m = read_at_8(clear, piece);
            let types: Vec<String> = type_suggestions(&m, 1).into_iter().map(|s| s.ty).collect();
            let items = freebsd_items(&m, &proposal);
            (types, items.last().expect("the member").text.clone())
        };
        let (types, marked) = seen(false, false);
        assert_eq!(types, ["uint32_t", "int32_t"]);
        assert!(marked.contains("an access is this member"), "{marked}");
        for (clear, piece) in [(true, false), (false, true)] {
            let (types, marked) = seen(clear, piece);
            assert_eq!(types, Vec::<String>::new());
            assert!(marked.contains("no boundary measured"), "{marked}");
        }
    }
}
