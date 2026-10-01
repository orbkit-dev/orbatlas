// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The list (ps4-abi doc-5 §7.3).

use super::*;

/// One row of the layout list: a measured layout, or an opaque structure bound to none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LayoutRow {
    /// The index in [`Session::structures`].
    pub index: usize,
    pub key: String,
    pub nid: String,
    pub arg: Option<u64>,
    /// The function whose argument it is: its name in names/, else ps4libdoc's, else its NID.
    pub function: String,
    /// The structure bound to it.
    pub name: Option<String>,
    pub extent: Option<u64>,
    pub opaque: bool,
    /// A contradiction of `check` is reported at the structure bound to it.
    pub contradiction: bool,
    /// Its group in abi-core's progress model (ps4-abi ABI-105), and its percentage in tenths.
    pub group: atlas_generate::progress::Group,
    pub permille: u32,
    /// The set's functions reach it (ps4-abi ABI-138, [`crate::sets::layouts`]); `false` with no set.
    pub in_set: bool,
}

impl LayoutRow {
    /// `⚠` a contradiction, `✓` bound, `▫` no extent (opaque only), `·` unbound.
    pub fn mark(&self) -> char {
        if self.contradiction {
            '⚠'
        } else if self.name.is_some() {
            '✓'
        } else if self.extent.is_none() {
            '▫'
        } else {
            '·'
        }
    }

    /// Whether `query` is part of its key, NID, function or structure name, ignoring case.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        [
            Some(&self.key),
            Some(&self.nid),
            Some(&self.function),
            self.name.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|s| s.to_lowercase().contains(&q))
    }
}

/// What the layout list is narrowed to (ps4-abi doc-5 §7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutView {
    #[default]
    All,
    WithExtent,
    Bound,
    Unbound,
}

impl LayoutView {
    pub const ALL: [LayoutView; 4] = [
        LayoutView::All,
        LayoutView::WithExtent,
        LayoutView::Bound,
        LayoutView::Unbound,
    ];

    pub fn next(self) -> LayoutView {
        match self {
            LayoutView::All => LayoutView::WithExtent,
            LayoutView::WithExtent => LayoutView::Bound,
            LayoutView::Bound => LayoutView::Unbound,
            LayoutView::Unbound => LayoutView::All,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            LayoutView::All => "all",
            LayoutView::WithExtent => "with extent",
            LayoutView::Bound => "bound",
            LayoutView::Unbound => "unbound",
        }
    }

    pub fn admits(self, row: &LayoutRow) -> bool {
        match self {
            LayoutView::All => true,
            LayoutView::WithExtent => row.extent.is_some(),
            LayoutView::Bound => row.name.is_some(),
            LayoutView::Unbound => row.name.is_none(),
        }
    }
}

/// The layout list of one revision of one library, built once per change.
#[derive(Debug, Clone, Serialize)]
pub struct Layouts {
    pub library: String,
    /// What the list is cached on: a count this process keeps, never shown to a front end, which
    /// would read a different number for the same list in every run.
    #[serde(skip)]
    pub revision: u64,
    pub rows: Vec<LayoutRow>,
}

impl Layouts {
    /// The list, with the layouts `members` reach marked [`LayoutRow::in_set`] (ps4-abi ABI-138).
    pub fn build(
        session: &Session,
        marks: &Marks,
        members: Option<&BTreeSet<(String, String)>>,
    ) -> Layouts {
        let in_set = members
            .map(|m| crate::sets::layouts(m, &marks.progress))
            .unwrap_or_default();
        let entries = session.names()["structures"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        // A fault names a structure by its name or by its index.
        let mut blamed: BTreeSet<String> = BTreeSet::new();
        for f in &marks.faults {
            let Some(rest) = f.at.strip_prefix("structures") else {
                continue;
            };
            let name = if let Some(rest) = rest.strip_prefix('.') {
                rest.split(['.', '[']).next().map(str::to_string)
            } else {
                rest.strip_prefix('[')
                    .and_then(|r| r.split(']').next())
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| entries.get(i))
                    .and_then(|e| e["structure"].as_str().map(str::to_string))
            };
            blamed.extend(name);
        }
        let measured = session.measured();
        let rows = session
            .structures()
            .into_iter()
            .enumerate()
            .map(|(index, r)| {
                let from = &measured["structures"][&r.key]["from"];
                let nid = from["function_nid"].as_str().unwrap_or("").to_string();
                let (group, permille) = marks
                    .layout_progress(&r.key, r.name.as_deref())
                    .map_or((atlas_generate::progress::Group::Untouched, 0), |e| {
                        (e.group, marks::permille(&e.row.progress))
                    });
                LayoutRow {
                    index,
                    group,
                    permille,
                    in_set: in_set.contains(&r.key),
                    function: function_name(session, &nid),
                    arg: from["arg"].as_u64(),
                    contradiction: r.name.as_ref().is_some_and(|n| blamed.contains(n)),
                    nid,
                    key: r.key,
                    name: r.name,
                    extent: r.extent,
                    opaque: r.opaque,
                }
            })
            .collect();
        Layouts {
            library: session.library().to_string(),
            revision: session.revision(),
            rows,
        }
    }

    pub fn is_for(&self, session: &Session) -> bool {
        self.revision == session.revision() && self.library == session.library()
    }
}

/// The name a function goes by: names/'s, else ps4libdoc's, else its NID; empty for none.
pub fn function_name(session: &Session, nid: &str) -> String {
    if nid.is_empty() {
        return String::new();
    }
    session
        .function_entry(nid)
        .and_then(|i| session.names()["functions"][i]["function"].as_str())
        .map(str::to_string)
        .or_else(|| session.known_name(nid).map(|k| k.name.clone()))
        .unwrap_or_else(|| nid.to_string())
}

/// A FreeBSD header's layout for a measured layout, or why there is none (ps4-abi decision-20).
pub type Proposal =
    Result<(atlas_external::freebsd_layout::Layout, Vec<Value>), crate::LayoutRefusal>;

/// Where going from a line of a layout leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Go {
    /// A function's code at an instruction.
    Code {
        library: String,
        nid: String,
        at: u64,
    },
    /// A function.
    Function { library: String, nid: String },
}
