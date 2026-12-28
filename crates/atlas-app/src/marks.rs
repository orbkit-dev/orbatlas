// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The function list's rows, their marks and the contradictions (ps4-abi doc-5 §3.1, §6), built once per
//! revision of a library and read by every view of it (ps4-abi ABI-67, ABI-139). ⚠ Building them hashes every
//! name and asks FreeBSD about every function, which a request cannot afford on libkernel's thousand
//! functions: [`crate::workbench::Workbench`] keeps them per revision.

use atlas_choices::names::{self, Fault};
use atlas_external::known::List;
use atlas_generate::progress::{self, Group};

use serde::Serialize;

use crate::Session;

/// One row of the function list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub nid: String,
    pub address: String,
    /// The name `names/` gives it.
    pub name: Option<String>,
    /// The name ps4libdoc, else ps5rs, gives it, verified by its hash.
    pub known: Option<String>,
    /// ps5rs's commit, where `known` is its (atl-107.78).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ps5rs: Option<String>,
    /// `[F …]` or `[FreeBSD]` (ps4-abi ABI-53).
    pub tag: Option<String>,
    /// A contradiction is reported at its entry.
    pub contradiction: bool,
    /// Its run reaches an SDK gate (ps4-abi ABI-112): its facts depend on the caller's SDK.
    pub gated: bool,
    /// A version in the range differs from the declared one (ps4-abi decision-29 §7): `≠`.
    pub differs: bool,
    /// Its group in abi-core's progress model (ps4-abi ABI-105), and its percentage in tenths.
    pub group: Group,
    pub permille: u32,
}

/// A percentage in tenths, for ordering and showing without a float.
pub fn permille(p: &progress::Progress) -> u32 {
    (p.percent() * 10.0).round() as u32
}

/// What the evidence panel says of an entry's progress (ps4-abi ABI-105): its percentage, group and next
/// step, then every missing element with the methods that could still establish it.
pub fn progress_lines(entry: &progress::Entry) -> Vec<String> {
    let p = &entry.row.progress;
    let next = match p.next_step() {
        _ if !entry.group.queued() => format!(" · {}", progress::next_text(entry)),
        Some((e, Some(m))) => format!(" · next: {} — {}", e.what, m.text()),
        Some((e, None)) => format!(" · next: {}", e.what),
        None => " · complete".into(),
    };
    let mut out = vec![format!(
        "{:.0}% · {} · {}/{} established{next}",
        p.percent(),
        entry.group.word(),
        p.established(),
        p.applicable()
    )];
    out.extend(
        entry
            .faults
            .iter()
            .map(|f| format!("⚠ {}: {}", f.at, f.code)),
    );
    out.extend(
        p.missing()
            .map(|e| format!("○ {} — {}", e.what, e.methods_text())),
    );
    out.extend(
        p.not_applicable
            .iter()
            .map(|why| format!("– not applicable: {why}")),
    );
    out
}

/// `ready R / exhausted E / T · mean M%`: the progress of `p`'s entries in the naming queue in one
/// line, and how many are linked by libc where any are (ps4-abi ABI-145).
pub fn progress_line(p: &progress::Library) -> String {
    format!(
        "ready {} / exhausted {} / {} · mean {:.1}%",
        p.count(Group::Ready),
        p.count(Group::Exhausted),
        p.queued(),
        p.mean_percent()
    ) + &match p.count(Group::Linked) {
        0 => String::new(),
        n => format!(" · linked by libc {n}"),
    } + &match p.count(Group::System) {
        0 => String::new(),
        n => format!(" · system processes only {n}"),
    }
}

impl Row {
    /// `✓` named in `names/`, `·` a known export name only, a space where nothing names it and the
    /// bare NID is shown.
    pub fn mark(&self) -> char {
        match (&self.name, &self.known) {
            (Some(_), _) => '✓',
            (None, Some(_)) => '·',
            (None, None) => ' ',
        }
    }

    /// The list the name shown is from, where it is neither names/'s nor ps4libdoc's.
    pub fn listed(&self) -> Option<atlas_api::By> {
        self.ps5rs
            .clone()
            .filter(|_| self.name.is_none())
            .map(|commit| atlas_api::By::Ps5rs { commit })
    }

    /// The name shown: the one `names/` gives, else the known one, else the NID.
    pub fn shown(&self) -> &str {
        self.name
            .as_deref()
            .or(self.known.as_deref())
            .unwrap_or(&self.nid)
    }

    /// Sony's API by its name (ps4-abi decision-17); a row nothing names is not.
    pub fn is_sce(&self) -> bool {
        self.name
            .as_deref()
            .or(self.known.as_deref())
            .is_some_and(names::is_sony_api)
    }

    /// Whether `query` is part of its name, its known name or its NID, ignoring case.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.to_lowercase();
        [Some(&self.nid), self.name.as_ref(), self.known.as_ref()]
            .into_iter()
            .flatten()
            .any(|s| s.to_lowercase().contains(&q))
    }
}

/// What the function list is narrowed to (ps4-abi doc-5 §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    All,
    Sce,
    Named,
    Unnamed,
    Contradiction,
}

impl View {
    pub const ALL: [View; 5] = [
        View::All,
        View::Sce,
        View::Named,
        View::Unnamed,
        View::Contradiction,
    ];

    pub fn next(self) -> View {
        match self {
            View::All => View::Sce,
            View::Sce => View::Named,
            View::Named => View::Unnamed,
            View::Unnamed => View::Contradiction,
            View::Contradiction => View::All,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            View::All => "all",
            View::Sce => "sce",
            View::Named => "named",
            View::Unnamed => "unnamed",
            View::Contradiction => "⚠ contradiction",
        }
    }

    pub fn admits(self, row: &Row) -> bool {
        match self {
            View::All => true,
            View::Sce => row.is_sce(),
            View::Named => row.name.is_some(),
            View::Unnamed => row.name.is_none(),
            View::Contradiction => row.contradiction,
        }
    }
}

/// Where a contradiction is: a function and perhaps one of its parameters, or a structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Place {
    Function { nid: String, param: Option<usize> },
    Structure { name: String },
}

/// The entry a fault's path names: `functions.<name>…`, `functions[<i>]…` or `structures.<name>…`.
pub fn place(session: &Session, at: &str) -> Option<Place> {
    let param = |rest: &str| {
        rest.split_once("params[")
            .and_then(|(_, r)| r.split(']').next())
            .and_then(|n| n.parse().ok())
    };
    let head = |rest: &str| {
        let end = rest.find(['.', '[']).unwrap_or(rest.len());
        (rest[..end].to_string(), rest[end..].to_string())
    };
    if let Some(rest) = at.strip_prefix("functions.") {
        let (name, tail) = head(rest);
        return Some(Place::Function {
            nid: atlas_shared::nid(&name),
            param: param(&tail),
        });
    }
    if let Some(rest) = at.strip_prefix("functions[") {
        let (i, tail) = rest.split_once(']')?;
        let name = session.names()["functions"][i.parse::<usize>().ok()?]["function"].as_str()?;
        return Some(Place::Function {
            nid: atlas_shared::nid(name),
            param: param(tail),
        });
    }
    if let Some(rest) = at.strip_prefix("structures.") {
        return Some(Place::Structure { name: head(rest).0 });
    }
    None
}

/// The rows and the contradictions of one revision of one library, and its progress (ps4-abi ABI-105).
pub struct Marks {
    pub library: String,
    pub revision: u64,
    pub rows: Vec<Row>,
    pub faults: Vec<Fault>,
    pub progress: progress::Library,
}

impl Marks {
    pub fn build(session: &Session) -> Marks {
        Marks::build_with(session, session.faults())
    }

    /// As [`Marks::build`], with `faults` what check says of the session's names now.
    pub fn build_with(session: &Session, faults: Vec<Fault>) -> Marks {
        let blamed: std::collections::BTreeSet<String> = faults
            .iter()
            .filter_map(|f| match place(session, &f.at) {
                Some(Place::Function { nid, .. }) => Some(nid),
                _ => None,
            })
            .collect();
        let progress = session.progress(&faults);
        let of: std::collections::BTreeMap<&str, &progress::Entry> = progress
            .entries
            .iter()
            .filter(|e| e.row.kind == atlas_choices::names::Kind::Function)
            .map(|e| (e.row.key.as_str(), e))
            .collect();
        let rows = session
            .functions()
            .into_iter()
            .map(|r| {
                let (group, permille, differs) = of
                    .get(r.nid.as_str())
                    .map_or((Group::Untouched, 0, false), |e| {
                        (e.group, permille(&e.row.progress), e.row.differs())
                    });
                Row {
                    known: session.known_name(&r.nid).map(|k| k.name.clone()),
                    ps5rs: session.known_name(&r.nid).and_then(|k| match &k.list {
                        List::Ps5rs { commit } => Some(commit.clone()),
                        List::Ps4libdoc => None,
                    }),
                    tag: session.origin(&r.nid),
                    contradiction: blamed.contains(&r.nid),
                    gated: session.measured()["functions"][&r.nid]
                        .get("sdk_gates")
                        .is_some(),
                    nid: r.nid,
                    address: r.address,
                    name: r.name,
                    group,
                    permille,
                    differs,
                }
            })
            .collect();
        Marks {
            library: session.library().to_string(),
            revision: session.revision(),
            rows,
            faults,
            progress,
        }
    }

    /// The progress entry of function `nid`.
    pub fn function_progress(&self, nid: &str) -> Option<&progress::Entry> {
        self.progress
            .entries
            .iter()
            .find(|e| e.row.kind == atlas_choices::names::Kind::Function && e.row.key == nid)
    }

    /// The progress entry of layout `key`, or of the structure `name` bound to none when `key` is
    /// empty.
    pub fn layout_progress(&self, key: &str, name: Option<&str>) -> Option<&progress::Entry> {
        self.progress.entries.iter().find(|e| {
            e.row.kind == atlas_choices::names::Kind::Structure
                && e.row.key == key
                && (!key.is_empty() || e.row.name.as_deref() == name)
        })
    }

    /// `ready R / exhausted E / T · mean M%`: the library's progress in one line.
    pub fn progress_line(&self) -> String {
        progress_line(&self.progress)
    }

    pub fn is_for(&self, session: &Session) -> bool {
        self.revision == session.revision() && self.library == session.library()
    }
}
