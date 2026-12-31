// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: rows.

use crate::*;
use std::collections::BTreeSet;

impl Session {
    pub(crate) fn list(&self, section: &str) -> &[Value] {
        self.lib
            .names
            .get(section)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    pub(crate) fn list_mut(&mut self, section: &str) -> Result<&mut Vec<Value>, Refusal> {
        self.lib.touch();
        let slot = self
            .lib
            .names
            .entry(section.to_string())
            .or_insert_with(|| json!([]));
        slot.as_array_mut()
            .ok_or_else(|| Refusal(format!("`{section}` in the names file is not a list")))
    }

    /// Every measured function, by address, with the name that hashes to its NID if one is written.
    pub fn functions(&self) -> Vec<FunctionRow> {
        let mut rows: Vec<(u64, FunctionRow)> = self.lib.measured["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(nid, record)| {
                let address = record["address"].as_str().unwrap_or("").to_string();
                let sort = u64::from_str_radix(address.trim_start_matches("0x"), 16).unwrap_or(0);
                let name = self.function_entry(nid).and_then(|i| {
                    self.list("functions")[i]["function"]
                        .as_str()
                        .map(str::to_string)
                });
                (
                    sort,
                    FunctionRow {
                        nid: nid.clone(),
                        address,
                        name,
                    },
                )
            })
            .collect();
        rows.sort_by(|a, b| (a.0, &a.1.nid).cmp(&(b.0, &b.1.nid)));
        rows.into_iter().map(|(_, r)| r).collect()
    }

    /// The index in `functions` of the entry whose name hashes to `nid`.
    ///
    /// Under a selection (ps4-abi decision-29 §7) it is the entry that applies there: a `when` variant that
    /// covers it, else the unscoped entry.
    pub fn function_entry(&self, nid: &str) -> Option<usize> {
        let arm = self.selected_arm(nid).unwrap_or_else(|| {
            atlas_choices::scopes::declared_arm(self.shown_measured().ok(), Some(nid))
        });
        self.applying(
            "functions",
            |f| {
                f["function"]
                    .as_str()
                    .is_some_and(|name| atlas_shared::nid(name) == nid)
            },
            arm,
        )
    }

    /// The entry [`Session::function_entry`] finds, typed; `None` too where it does not type,
    /// which the checker reports with its code.
    pub fn function_entry_of(&self, nid: &str) -> Option<atlas_choices::entries::FunctionEntry> {
        self.function_entry(nid)
            .and_then(|i| atlas_format::measured::read(&self.list("functions")[i]))
    }

    /// The entry [`Session::structure_entry`] finds, typed, as [`Session::function_entry_of`].
    pub fn structure_entry_of(&self, key: &str) -> Option<atlas_choices::entries::StructureEntry> {
        self.structure_entry(key)
            .and_then(|i| atlas_format::measured::read(&self.list("structures")[i]))
    }

    /// Every measured layout, then every opaque structure bound to none.
    pub fn structures(&self) -> Vec<StructureRow> {
        let mut rows: Vec<StructureRow> = self.lib.measured["structures"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, record)| {
                let entry = self
                    .structure_entry(key)
                    .map(|i| &self.list("structures")[i]);
                StructureRow {
                    key: key.clone(),
                    name: entry.and_then(|e| e["structure"].as_str().map(str::to_string)),
                    extent: atlas_choices::reach::largest_of(
                        entry.unwrap_or(&Value::Null),
                        &[key],
                        &self.lib.measured,
                    )
                    .map(|(bytes, _)| bytes)
                    .or_else(|| names::sizing_extent(record)),
                    opaque: entry.is_some_and(|e| e["opaque"] == true),
                }
            })
            .collect();
        // Layouts with an extent first: those are the ones a complete structure can be named over.
        rows.sort_by(|a, b| (a.extent.is_none(), &a.key).cmp(&(b.extent.is_none(), &b.key)));
        for entry in self.list("structures") {
            if entry.get("measured").is_none() {
                rows.push(StructureRow {
                    key: String::new(),
                    name: entry["structure"].as_str().map(str::to_string),
                    extent: None,
                    opaque: entry["opaque"] == true,
                });
            }
        }
        rows
    }

    /// The selected structure names bound to this function's measured layouts. Ownership uses
    /// the comparison view's layout reader; the ordinary structure lookup handles single keys,
    /// lists of keys and scoped variants alike.
    pub(crate) fn structures_of_function(&self, nid: &str) -> BTreeSet<String> {
        self.structure_entries_of_function(nid)
            .into_iter()
            .filter_map(|i| {
                self.list("structures")[i]["structure"]
                    .as_str()
                    .map(str::to_string)
            })
            .collect()
    }

    /// Applicable entries for the layouts this function uses at the selected firmware/SDK.
    /// Both reading completeness and ownership use the editor's structure lookup.
    pub(crate) fn structure_entries_of_function(&self, nid: &str) -> BTreeSet<usize> {
        crate::compare::layouts_of(self.shown_measured().unwrap_or(&self.lib.measured), nid)
            .keys()
            .filter_map(|at| self.structure_entry(&format!("{}:{nid}:{at}", self.library())))
            .collect()
    }

    /// The index in `structures` of the entry bound to `key`, among every key it binds
    /// (ps4-abi decision-22): the variant that applies at the selection, as for a function.
    pub fn structure_entry(&self, key: &str) -> Option<usize> {
        let nid = key.split(':').nth(1).unwrap_or("");
        let arm = self.selected_arm(nid).unwrap_or_else(|| {
            atlas_choices::scopes::declared_arm(self.shown_measured().ok(), Some(nid))
        });
        self.applying("structures", |s| names::bound_keys(s).contains(&key), arm)
    }
}
