// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where each libc export libkernel implements differs from FreeBSD 11 (ps4-abi ABI-146): the prototype, the
//! syscall number of a proven thin wrapper, and the layout of each structure it reads or writes, each
//! held to the reference tree (`[freebsd.11]` in pins.toml, the libc orbsdk builds) and to every other
//! pinned tree beside it. libc-report states what this finds; nothing here declares anything
//! (ps4-abi decision-17). ⚠ Constants (`O_*`, `MAP_*`, errno values, ioctl numbers) are not measured, so
//! nothing here says whether they agree.
//!
//! Every comparison is one that exists elsewhere: the prototype is libc-report's verdict
//! ([`crate::libc_report::verdicts`]), the syscall row is `syscalls.master` as the ingest reads it
//! ([`atlas_external::freebsd`]), and a layout is ps4-abi decision-20's ([`atlas_external::freebsd_layout::disagreements`]).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_format::measured::{self as model, Argument, Extent, StructureRecord, Wrapper};
use serde_json::Value;

use crate::libc_report::{TreeVerdict, Verdict};
use atlas_external::freebsd::Syscall;
use atlas_external::freebsd_layout::{self, Layout};

/// The name of the reference tree's table in pins.toml: `[freebsd.11]`.
pub const REFERENCE: &str = "11";

/// What the first fact of every export is: libc-report's verdict of its prototype.
pub const PROTOTYPE: &str = "the prototype";

/// What one comparison of one fact with one tree decided.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "decided", content = "why", rename_all = "snake_case")]
pub enum Decided {
    /// As the tree has it, and what says so.
    Same(String),
    /// Otherwise than the tree has it: each way.
    Differs(Vec<String>),
    /// Nothing measured decides it, and why.
    Undecided(String),
}

impl Decided {
    pub fn word(&self) -> &'static str {
        match self {
            Decided::Same(_) => "as",
            Decided::Differs(_) => "differs from",
            Decided::Undecided(_) => "not decidable against",
        }
    }

    /// Its reason as one line.
    pub fn why(&self) -> String {
        match self {
            Decided::Same(why) | Decided::Undecided(why) => why.clone(),
            Decided::Differs(ways) => ways.join("; "),
        }
    }
}

/// One fact of an export held to every pinned tree.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Fact {
    /// `the prototype`, `syscall 5`, `arg 1: struct stat *`.
    pub what: String,
    /// Against the reference tree.
    pub reference: Decided,
    /// Against every other tree, `(label, what it decided)`, in pins.toml's order.
    pub others: Vec<(String, Decided)>,
}

/// An export's verdict against the reference tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Overall {
    /// No fact differs, and at least one is decided the same.
    AsReference,
    /// A fact differs.
    Differs,
    /// No fact is decided either way.
    Undecidable,
}

/// One libc export against the reference tree.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Against {
    /// The reference tree's label.
    pub reference: String,
    pub overall: Overall,
    pub facts: Vec<Fact>,
}

impl Against {
    /// The facts that differ from the reference tree.
    pub fn differing(&self) -> impl Iterator<Item = &Fact> {
        self.facts
            .iter()
            .filter(|f| matches!(f.reference, Decided::Differs(_)))
    }

    /// The verdict as one line: `as FreeBSD 11 @ x (decided by: the prototype, syscall 5)`, or
    /// `differs from FreeBSD 11 @ x in syscall 5; FreeBSD 9 @ y matches it`.
    pub fn line(&self) -> String {
        let decided: Vec<&str> = self
            .facts
            .iter()
            .filter(|f| !matches!(f.reference, Decided::Undecided(_)))
            .map(|f| f.what.as_str())
            .collect();
        match self.overall {
            Overall::AsReference => {
                format!("as {} (decided by: {})", self.reference, decided.join(", "))
            }
            Overall::Undecidable => format!(
                "not decidable against {}: nothing measured decides a fact",
                self.reference
            ),
            Overall::Differs => {
                let what: Vec<&str> = self.differing().map(|f| f.what.as_str()).collect();
                let mut line = format!("differs from {} in {}", self.reference, what.join(", "));
                for label in self.other_labels() {
                    let matches = self.differing().all(|f| {
                        f.others
                            .iter()
                            .any(|(l, d)| *l == label && matches!(d, Decided::Same(_)))
                    });
                    line.push_str(&format!(
                        "; {label} {}",
                        if matches {
                            "matches it: a difference between versions"
                        } else {
                            "does not match it either"
                        }
                    ));
                }
                line
            }
        }
    }

    fn other_labels(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (l, _) in self.facts.iter().flat_map(|f| &f.others) {
            if !out.contains(l) {
                out.push(l.clone());
            }
        }
        out
    }
}

/// The pinned trees as this comparison reads them: each tree's syscall table and its headers, laid
/// out by the pinned clang, each structure once.
pub struct Versions {
    /// The index of the reference tree among `trees`.
    pub reference: usize,
    pub trees: Vec<atlas_external::Tree>,
    pub syscalls: Vec<BTreeMap<u64, Syscall>>,
    llvm: PathBuf,
    laid: RefCell<BTreeMap<(usize, String), Laid>>,
}

/// What a tree's headers hold for the type a page gives an argument.
#[derive(Debug, Clone)]
enum Laid {
    Structure(Layout),
    /// It points to no structure with a tag (`char *`): nothing of FreeBSD's to hold a layout to.
    NotOne,
    /// The tree's headers could not be read for it, and why.
    Failed(String),
}

impl Versions {
    /// Every pinned tree of `trees` (pins.toml's order), with its syscall table, and the pinned LLVM's
    /// `bin`. ⚠ A tree not fetched, a missing LLVM or no `[freebsd.11]` beside other trees is an
    /// error, never a comparison left out; `None` where no FreeBSD tree is pinned at all, so there
    /// is nothing to compare with.
    pub fn load(trees: &[atlas_external::Tree], llvm: &Path) -> Result<Option<Versions>, String> {
        let trees = trees.to_vec();
        if trees.is_empty() {
            return Ok(None);
        }
        let reference = trees
            .iter()
            .position(|t| t.name == REFERENCE)
            .ok_or_else(|| format!("pins.toml: no [freebsd.{REFERENCE}]"))?;
        let syscalls = trees
            .iter()
            .map(atlas_external::Tree::syscalls)
            .collect::<Result<_, _>>()?;
        Ok(Some(Versions {
            reference,
            trees,
            syscalls,
            llvm: llvm.to_path_buf(),
            laid: RefCell::new(BTreeMap::new()),
        }))
    }

    /// The structure `pointer` points to in tree `i`, laid out once.
    fn layout(&self, i: usize, pointer: &str) -> Laid {
        let key = (i, pointer.to_string());
        if let Some(done) = self.laid.borrow().get(&key) {
            return done.clone();
        }
        let done = match freebsd_layout::read_struct(&self.trees[i], &self.llvm, pointer) {
            Ok(Ok(l)) => Laid::Structure(l),
            Ok(Err(_)) => Laid::NotOne,
            Err(e) => Laid::Failed(e),
        };
        self.laid.borrow_mut().insert(key, done.clone());
        done
    }
}

/// libc-report's verdict of one tree, as a comparison.
fn prototype(v: &TreeVerdict) -> Decided {
    match v.verdict {
        Verdict::Agrees => Decided::Same(format!(
            "`{}` ({}) agrees with every fact measured",
            v.prototype.as_deref().unwrap_or(""),
            v.page.as_deref().unwrap_or("")
        )),
        Verdict::Disagrees => Decided::Differs(v.wrong.clone()),
        Verdict::NoPage => Decided::Undecided("no manual page".into()),
    }
}

/// The syscall a proven thin wrapper issues (ps4-abi ABI-5), held to `table`: the same when the table's row
/// of that number is the export's own name (ps4-abi decision-28), as a standard entry.
fn syscall(name: &str, nr: u64, table: &BTreeMap<u64, Syscall>) -> Decided {
    let own = |s: &Syscall| s.export_names().iter().any(|n| n == name);
    let current = |s: &Syscall| !s.kind.contains("COMPAT") && !s.kind.contains("OBSOL");
    match table.get(&nr) {
        Some(s) if own(s) && current(s) => Decided::Same(format!(
            "`{}` ({}, sys/kern/syscalls.master:{})",
            s.prototype, s.kind, s.line
        )),
        Some(s) if own(s) => Decided::Differs(vec![format!(
            "{nr} is `{}` only as {} (sys/kern/syscalls.master:{})",
            s.prototype, s.kind, s.line
        )]),
        row => {
            let mut why = match row {
                Some(s) => format!(
                    "{nr} is `{}` (sys/kern/syscalls.master:{})",
                    s.prototype, s.line
                ),
                None => format!("{nr} is no syscall"),
            };
            if let Some(s) = table.values().find(|s| own(s) && current(s)) {
                why.push_str(&format!(", and {name} is syscall {}", s.number));
            }
            Decided::Differs(vec![why])
        }
    }
}

/// A measured layout held to FreeBSD's structure (ps4-abi decision-20): the same where the extent and every
/// access agree, different where one does not; a layout measured without an extent is held to its
/// accesses only, and is undecided where they agree.
fn layout(record: &Value, laid: &Laid, ty: &str) -> Decided {
    let l = match laid {
        Laid::Structure(l) => l,
        Laid::NotOne => {
            return Decided::Undecided(format!("`{ty}` points to no structure here"));
        }
        Laid::Failed(e) => return Decided::Undecided(e.clone()),
    };
    let at = format!("struct {} ({})", l.tag, l.at(l.line));
    let structure = record.structure();
    // A size a reader laid over the layout, or an access below the pointer, decides it whole.
    let sized = structure
        .rest
        .get("size")
        .and_then(model::read::<Extent>)
        .is_some();
    if sized || structure.kind.as_deref() == Some("below_pointer") {
        let wrong = atlas_choices::layout::disagreements(l, record);
        return if wrong.is_empty() {
            Decided::Same(format!(
                "{at}, {} bytes: the measured extent and every access agree",
                l.size
            ))
        } else {
            Decided::Differs(wrong.into_iter().map(|w| format!("{at}: {w}")).collect())
        };
    }
    let wrong = atlas_choices::layout::access_disagreements(l, record);
    if wrong.is_empty() {
        Decided::Undecided(format!(
            "{at}: no extent was measured, and every access lies within one member"
        ))
    } else {
        Decided::Differs(wrong.into_iter().map(|w| format!("{at}: {w}")).collect())
    }
}

/// The libc export `name` of `library`, measured as `record` with the layouts in `structures`
/// (the library's measured structures, its corpora laid over), against every tree of `versions`.
/// `verdicts` is libc-report's per tree, in the same order.
pub fn against(
    versions: &Versions,
    verdicts: &[TreeVerdict],
    name: &str,
    nid: &str,
    record: &Value,
    structures: &Value,
) -> Against {
    let n = versions.trees.len();
    let fact = |what: String, decide: &dyn Fn(usize) -> Decided| {
        let reference = decide(versions.reference);
        let others = (0..n)
            .filter(|i| *i != versions.reference)
            .map(|i| (versions.trees[i].label(), decide(i)))
            .collect();
        Fact {
            what,
            reference,
            others,
        }
    };
    let mut facts = vec![fact(PROTOTYPE.into(), &|i| {
        verdicts
            .get(i)
            .map_or(Decided::Undecided("no manual page".into()), prototype)
    })];
    // A thin wrapper is proven one of FreeBSD's syscalls only where a tree names a syscall for its
    // export name (ps4-abi decision-28): pthread_sigmask issuing sigprocmask's number is no renumbering.
    let wrapped = model::read::<Wrapper>(&record["wrapper"]).and_then(|w| w.wrapped());
    let named = |t: &BTreeMap<u64, Syscall>| {
        t.values()
            .any(|s| s.export_names().iter().any(|n| n == name))
    };
    if let Some(nr) = wrapped {
        if versions.syscalls.iter().any(named) {
            facts.push(fact(format!("syscall {nr}"), &|i| {
                if named(&versions.syscalls[i]) {
                    syscall(name, nr, &versions.syscalls[i])
                } else {
                    Decided::Undecided(format!("no syscall of this tree is {name}"))
                }
            }));
        }
    }
    // Each layout measured through one of its arguments, with the type each tree's page gives it.
    let mut layouts: Vec<(u64, &Value)> = structures
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(_, s)| Some((model::read::<Argument>(&s["from"])?, s)))
        .filter(|(from, _)| from.function_nid == nid)
        .filter_map(|(from, s)| Some((from.arg?, s)))
        .collect();
    layouts.sort_by_key(|(arg, _)| *arg);
    for (arg, s) in layouts {
        let ty = |i: usize| -> Option<String> {
            let v = verdicts.get(i)?;
            v.param_types
                .as_ref()?
                .get(usize::try_from(arg).ok()?)
                .cloned()
                .flatten()
        };
        // Only where some tree's page makes the argument a pointer to a structure: a `char *` or an
        // argument no page types has nothing of FreeBSD's to be held to.
        let laid: Vec<Option<(String, Laid)>> = (0..n)
            .map(|i| ty(i).map(|t| (t.clone(), versions.layout(i, &t))))
            .collect();
        let Some(shown) = laid
            .iter()
            .flatten()
            .find(|(_, l)| !matches!(l, Laid::NotOne))
            .map(|(t, _)| t.clone())
        else {
            continue;
        };
        let shown = laid[versions.reference]
            .as_ref()
            .map_or(shown, |(t, _)| t.clone());
        facts.push(fact(format!("arg {arg}: {shown}"), &|i| match &laid[i] {
            Some((t, l)) => layout(s, l, t),
            None => Decided::Undecided(format!("no page gives argument {arg} a type")),
        }));
    }
    let overall = if facts
        .iter()
        .any(|f| matches!(f.reference, Decided::Differs(_)))
    {
        Overall::Differs
    } else if facts
        .iter()
        .any(|f| matches!(f.reference, Decided::Same(_)))
    {
        Overall::AsReference
    } else {
        Overall::Undecidable
    };
    Against {
        reference: versions.trees[versions.reference].label(),
        overall,
        facts,
    }
}
