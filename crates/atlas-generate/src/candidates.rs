// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Console candidates (ps4-abi ABI-32): every pointer argument an emulated run shows to be an out-buffer
//! that no console run has sized yet, ranked, each with the reason it is on the list.
//!
//! It reads a library's measurement, `measured/<platform>/<lib>/`, its corpora's, `callers/<id>/<lib>/`, and `hardware/<lib>.json`
//! and `names/<lib>.yaml`, and prints; it writes nothing.
//!
//! - **On the list**: a layout the callee wrote through (an observed write access), or, with no
//!   callee access, one whose every caller-written value was zero (ps4-abi ABI-24: the caller cleared it).
//!   Off it: a key `measured/hardware` sizes, a `below_pointer` layout (no extent from zero), and
//!   anything else. A console record without a size (a read floor, a void run) keeps it on, noted.
//! - **Rank**: `names/` binds a structure to it, then `names/` declares the parameter, then neither;
//!   within that, a callee write before callers-only evidence; then call sites over every corpus.
//! - **Effects** are only what the run measured: syscall numbers reached and imports an argument
//!   flowed to (ps4-abi ABI-53), unclassified, because Sony reused FreeBSD's numbers. Nothing measured is
//!   printed as unknown, never as "no effects". The owner decides what runs on a console.
//! - **Setup** is the imports callers called just before the function (ps4-abi ABI-54): order in one run,
//!   not a dependency.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_format::hardware::{self, ReadFloor, Void};
use atlas_format::measured::{
    self as model, Argument, Flows, Image, Structure, StructureRecord, Usage,
};
use serde_json::Value;

/// How a layout shows itself to be an out-buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Basis {
    /// The emulated callee wrote through the pointer: `extent` is the highest observed write's end.
    CalleeWrote { extent: u64, writes: usize },
    /// No access in the callee was seen, and every value callers wrote there before the call was
    /// zero: `bytes` is how far those writes reach, over `sites` examined call sites.
    CallersCleared { bytes: u64, sites: u64 },
}

/// Whether `names/` declares something that rests on this layout.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum NamesNeed {
    /// A `names/` structure is bound to the layout (ps4-abi decision-22): its size rests on the extent.
    Structure(String),
    /// `names/` declares the function, and gives the parameter this type.
    Param(String),
    None,
}

impl NamesNeed {
    fn tier(&self) -> u8 {
        match self {
            NamesNeed::Structure(_) => 0,
            NamesNeed::Param(_) => 1,
            NamesNeed::None => 2,
        }
    }
}

/// The imports callers called just before the function (ps4-abi ABI-54), from the strongest corpus with
/// any: order in one run, not a dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub corpus: String,
    pub sites: u64,
    /// `(name, or the NID where ps4libdoc has none, sites)`, most common first.
    pub before: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub rank: usize,
    pub library: String,
    pub nid: String,
    /// ps4libdoc's name for the NID, hash-checked; `None` where it has none.
    pub function: Option<String>,
    pub arg: u64,
    pub key: String,
    pub basis: Basis,
    /// Call sites of the function, per corpus, strongest first: `system`, `npxs`, then retail.
    pub callers: Vec<(String, usize)>,
    pub names: NamesNeed,
    /// What a console run has recorded about the layout without sizing it, if anything.
    pub console: Option<String>,
    pub setup: Option<Setup>,
    /// What the run shows the function reaching that may act: syscall numbers and imports an
    /// argument flowed to. Empty means not measured, never "no effects".
    pub syscalls: Vec<u64>,
    pub imports: Vec<String>,
}

impl Candidate {
    pub fn total_callers(&self) -> usize {
        self.callers.iter().map(|(_, n)| n).sum()
    }
}

/// The list, and what was left off it and why.
#[derive(Debug, Default)]
pub struct Report {
    pub candidates: Vec<Candidate>,
    /// Keys a console run has sized (`measured/hardware`, `size`).
    pub sized: Vec<String>,
    /// Layouts accessed below the pointer (ps4-abi ABI-17): no extent from zero for a two-fill to confirm.
    pub below_pointer: usize,
    /// Layouts with neither an observed write in the callee nor callers that only cleared them.
    pub not_out: usize,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Corpus ids under `measured/<platform>/callers/`, `npxs` first, then retail titles by id (ps4-abi decision-10).
fn corpora(measured: &Path) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(measured.join("callers"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort_by_key(|id| (id != "npxs", id.clone()));
    ids
}

fn is_zero_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c == '0')
}

/// The highest end of an observed write through the layout, and how many there were.
fn write_extent(record: &Structure) -> Option<(u64, usize)> {
    let writes: Vec<u64> = record
        .accesses
        .iter()
        .filter(|a| a.access == "write" && a.evidence.as_deref() == Some("observed"))
        .map(|a| a.offset.max(0) as u64 + a.width)
        .collect();
    Some((writes.iter().copied().max()?, writes.len()))
}

/// Every caller write that is the caller's own value (not an import's placeholder, not left by a
/// callee it called): `(end, all zero)`, over one `caller_writes`.
fn own_caller_writes(record: &Structure) -> Vec<(u64, bool)> {
    record
        .caller_writes
        .iter()
        .flat_map(|c| &c.writes)
        .filter(|w| w.import_value != Some(true) && w.by_callee != Some(true))
        .map(|w| {
            let zero = !w.values.is_empty() && w.values.iter().all(|x| is_zero_hex(x));
            (w.offset + w.width, zero)
        })
        .collect()
}

/// The argument a layout's record is of, where it names one.
fn argument_of(record: &Value) -> Option<Argument> {
    model::read(&record["from"])
}

fn names_of(external: &Path, library: &str, source: &str) -> BTreeMap<String, String> {
    atlas_external::ps4libdoc::known_names(library, source, external)
        .unwrap_or_default()
        .into_iter()
        .map(|(nid, k)| (nid, k.name))
        .collect()
}

/// What `names/<lib>.yaml` declares over each layout key and each (NID, position).
struct NamesIndex {
    structures: BTreeMap<String, String>,
    params: BTreeMap<(String, u64), String>,
}

fn names_index(names_dir: &Path, library: &str) -> Result<NamesIndex, String> {
    let mut index = NamesIndex {
        structures: BTreeMap::new(),
        params: BTreeMap::new(),
    };
    let path = names_dir.join(format!("{library}.yaml"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(index);
    };
    let doc = atlas_choices::names::read(&text).map_err(|e| format!("{}{e}", path.display()))?;
    for entry in doc["structures"].as_array().into_iter().flatten() {
        let name = entry["structure"].as_str().unwrap_or("?").to_string();
        for key in atlas_choices::names::bound_keys(entry) {
            index.structures.insert(key.to_string(), name.clone());
        }
    }
    let sizes = atlas_choices::names::structure_sizes(&doc, &Value::Null);
    for entry in doc["functions"].as_array().into_iter().flatten() {
        let Some(name) = entry["function"].as_str() else {
            continue;
        };
        let nid = atlas_shared::nid(name);
        let params = entry["params"].as_array().map_or(&[][..], Vec::as_slice);
        // By the argument each is, as the layouts' keys count them: a float is none.
        let numbers = atlas_choices::names::argument_numbers(params, &sizes);
        for (param, number) in params.iter().zip(numbers) {
            if let Some(i) = number {
                let ty = param["type"].as_str().unwrap_or("?").to_string();
                index.params.insert((nid.clone(), i as u64), ty);
            }
        }
    }
    Ok(index)
}

/// What the hardware files hold per key: `Some(None)` sized, `Some(Some(note))` recorded without
/// a size.
fn console_state(measured: &Path) -> Result<BTreeMap<String, Option<String>>, String> {
    let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut files: Vec<_> = std::fs::read_dir(measured.join("hardware"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    for path in files {
        console_notes(&read_json(&path)?, &mut out);
    }
    Ok(out)
}

/// What one `measured/hardware/<lib>.json` holds per key, added to `out`: `None` sized,
/// `Some(note)` recorded without a size (a read floor, a void run).
pub fn console_notes(doc: &Value, out: &mut BTreeMap<String, Option<String>>) {
    let note = |out: &mut BTreeMap<String, Option<String>>, key: &str, text: String| {
        if let Some(Some(prev)) = out.get_mut(key) {
            prev.push_str("; ");
            prev.push_str(&text);
        } else if !out.contains_key(key) {
            out.insert(key.to_string(), Some(text));
        }
    };
    for (key, record) in doc["structures"].as_object().into_iter().flatten() {
        if model::read::<hardware::Sized>(record).is_some_and(|s| s.size.is_some()) {
            out.insert(key.clone(), None);
        } else {
            note(out, key, "a console run observed it without a size".into());
        }
    }
    for (key, record) in doc["read_floors"].as_object().into_iter().flatten() {
        let floor = model::read::<ReadFloor>(record)
            .and_then(|r| r.floor)
            .map_or("?".into(), |b| b.bytes.to_string());
        note(out, key, format!("read floor {floor} B only, never a size"));
    }
    for (key, record) in doc["void"].as_object().into_iter().flatten() {
        let void = model::read::<Void>(record);
        let runs: Vec<&str> = void
            .iter()
            .flat_map(|v| &v.runs)
            .filter_map(|r| r.run.as_deref())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        note(out, key, format!("void in {}", runs.join(", ")));
    }
}

/// What one layout is to the console-candidates list, from its records in the callee's file and
/// every corpus's, and what a console run holds of it ([`console_notes`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// On the list: an out-buffer no console run has sized; `console` is what a run recorded
    /// without sizing it.
    Candidate {
        basis: Basis,
        console: Option<String>,
    },
    /// An out-buffer a console run has sized.
    Sized,
    /// Accessed below the pointer (ps4-abi ABI-17): no extent from zero for a two-fill to confirm.
    BelowPointer,
    /// Neither an observed write in the callee nor callers that only cleared it.
    NotOut,
}

/// The rule [`collect`] ranks by: what the layout of `records` (the callee's file first) is, given
/// `console`, the key's entry in [`console_notes`].
pub fn classify(records: &[&Value], console: Option<&Option<String>>) -> Layout {
    let records: Vec<Structure> = records.iter().map(|r| r.structure().into_owned()).collect();
    if records
        .iter()
        .any(|r| r.kind.as_deref() == Some("below_pointer"))
    {
        return Layout::BelowPointer;
    }
    let basis = if let Some((extent, writes)) = records.iter().find_map(write_extent) {
        Basis::CalleeWrote { extent, writes }
    } else {
        let writes: Vec<(u64, bool)> = records.iter().flat_map(own_caller_writes).collect();
        if writes.is_empty() || !writes.iter().all(|(_, zero)| *zero) {
            return Layout::NotOut;
        }
        let sites = records
            .iter()
            .filter_map(|r| r.caller_writes.as_ref()?.sites)
            .sum();
        let bytes = writes.iter().map(|(end, _)| *end).max().unwrap_or(0);
        Basis::CallersCleared { bytes, sites }
    };
    match console {
        Some(None) => Layout::Sized,
        Some(Some(note)) => Layout::Candidate {
            basis,
            console: Some(note.clone()),
        },
        None => Layout::Candidate {
            basis,
            console: None,
        },
    }
}

/// Every candidate in `measured`, ranked. `names_dir` is `names/`, `external` ps4libdoc's tree.
pub fn collect(measured: &Path, names_dir: &Path, external: &Path) -> Result<Report, String> {
    let console = console_state(measured)?;
    let corpus_ids = corpora(measured);
    let mut global = names_of(external, "", "");
    let mut report = Report::default();
    let mut found = Vec::new();
    for library in crate::generate::measured_libraries(measured) {
        let callee = atlas_format::layout::read(measured, &library)?;
        let image = model::read::<Image>(&callee["image"]).unwrap_or_default();
        let own = names_of(
            external,
            &library,
            image.source_path.as_deref().unwrap_or(""),
        );
        for (nid, name) in &own {
            global.entry(nid.clone()).or_insert_with(|| name.clone());
        }
        let mut files: Vec<(String, Value)> = vec![("system".into(), callee)];
        for id in &corpus_ids {
            let dir = atlas_format::layout::corpus_dir(measured, id, &library);
            if atlas_format::layout::is_measured(&dir) {
                files.push((id.clone(), atlas_format::layout::read_corpus(&dir)?));
            }
        }
        let names = names_index(names_dir, &library)?;
        let mut keys: BTreeSet<String> = BTreeSet::new();
        for (_, doc) in &files {
            keys.extend(
                doc["structures"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, _)| k.clone()),
            );
        }
        for key in keys {
            let records: Vec<&Value> = files
                .iter()
                .filter_map(|(_, doc)| doc["structures"].get(&key))
                .collect();
            let (basis, console_note) = match classify(&records, console.get(&key)) {
                Layout::BelowPointer => {
                    report.below_pointer += 1;
                    continue;
                }
                Layout::NotOut => {
                    report.not_out += 1;
                    continue;
                }
                Layout::Sized => {
                    if records.first().is_some_and(|r| argument_of(r).is_some()) {
                        report.sized.push(key);
                    }
                    continue;
                }
                Layout::Candidate { basis, console } => (basis, console),
            };
            // A return layout (decision-18) is the image's own: no call is probed for it.
            let Some(Argument {
                function_nid: nid,
                arg: Some(arg),
                ..
            }) = records.first().and_then(|r| argument_of(r))
            else {
                continue;
            };
            let callers: Vec<(String, usize)> = files
                .iter()
                .map(|(id, doc)| {
                    let n = model::read::<Vec<Value>>(&doc["functions"][&nid]["callers"])
                        .map_or(0, |c| c.len());
                    (id.clone(), n)
                })
                .filter(|(_, n)| *n > 0)
                .collect();
            let setup = files.iter().find_map(|(id, doc)| {
                let usage = model::read::<Usage>(&doc["functions"][&nid]["usage"])?;
                let sites = usage.sites.filter(|s| *s > 0)?;
                let before: Vec<(String, u64)> =
                    usage.before.into_iter().map(|b| (b.nid, b.count)).collect();
                (!before.is_empty()).then(|| Setup {
                    corpus: id.clone(),
                    sites,
                    before,
                })
            });
            let function = &files[0].1["functions"][&nid];
            let mut syscalls: BTreeSet<u64> =
                model::read::<Vec<model::Syscall>>(&function["syscalls"])
                    .into_iter()
                    .flatten()
                    .map(|s| s.nr)
                    .collect();
            let mut imports = BTreeSet::new();
            let flows = model::read::<Flows>(&function["flows"]).unwrap_or_default();
            for edge in flows.edges {
                match edge.to.as_deref() {
                    Some("syscall") => syscalls.extend(edge.nr),
                    Some("import") => imports.extend(edge.nid),
                    _ => {}
                }
            }
            let names_need = if let Some(s) = names.structures.get(&key) {
                NamesNeed::Structure(s.clone())
            } else if let Some(t) = names.params.get(&(nid.clone(), arg)) {
                NamesNeed::Param(t.clone())
            } else {
                NamesNeed::None
            };
            found.push(Candidate {
                rank: 0,
                library: library.clone(),
                function: own.get(&nid).cloned(),
                nid,
                arg,
                key,
                basis,
                callers,
                names: names_need,
                console: console_note,
                setup,
                syscalls: syscalls.into_iter().collect(),
                imports: imports.into_iter().collect(),
            });
        }
    }
    let name = |nid: &str| global.get(nid).cloned().unwrap_or_else(|| nid.to_string());
    for c in &mut found {
        c.imports = c.imports.iter().map(|n| name(n)).collect();
        if let Some(setup) = &mut c.setup {
            for (n, _) in setup.before.iter_mut() {
                *n = name(n);
            }
        }
    }
    found.sort_by(|a, b| {
        let basis = |c: &Candidate| u8::from(matches!(c.basis, Basis::CallersCleared { .. }));
        (
            a.names.tier(),
            basis(a),
            std::cmp::Reverse(a.total_callers()),
        )
            .cmp(&(
                b.names.tier(),
                basis(b),
                std::cmp::Reverse(b.total_callers()),
            ))
            .then_with(|| (&a.library, &a.nid, a.arg).cmp(&(&b.library, &b.nid, b.arg)))
    });
    for (i, c) in found.iter_mut().enumerate() {
        c.rank = i + 1;
    }
    report.candidates = found;
    report.sized.sort();
    Ok(report)
}

pub const HEADER: &str =
    "rank\tlibrary\tfunction\tnid\targ\temulated extent\tcallers\tsetup\teffects\tconsole\twhy";

/// One tab-separated line per candidate, under a `#` preamble and [`HEADER`].
pub fn render(report: &Report) -> String {
    let mut out = String::new();
    out.push_str(
        "# console candidates (ABI-32): pointer arguments an emulated run shows to be out-buffers, with no console size in measured/hardware\n",
    );
    out.push_str(
        "# rank: names/ needs it (a bound structure, then a declared parameter), then a callee write before callers-only evidence, then call sites over every corpus\n",
    );
    out.push_str(
        "# effects: syscalls the run reached and imports an argument flowed to, unclassified; 'unknown' means nothing measured, never 'none'\n",
    );
    out.push_str(&format!(
        "# {} candidate(s); left off: {} sized by a console, {} accessed below the pointer, {} with no out-buffer evidence\n",
        report.candidates.len(),
        report.sized.len(),
        report.below_pointer,
        report.not_out
    ));
    out.push_str(HEADER);
    out.push('\n');
    for c in &report.candidates {
        let extent = match c.basis {
            Basis::CalleeWrote { extent, writes } => format!("{extent} B ({writes} write(s))"),
            Basis::CallersCleared { bytes, .. } => format!("none; callers cleared {bytes} B"),
        };
        let callers = if c.callers.is_empty() {
            "0".to_string()
        } else {
            let per: Vec<String> = c
                .callers
                .iter()
                .map(|(id, n)| format!("{id} {n}"))
                .collect();
            format!("{} ({})", c.total_callers(), per.join(", "))
        };
        let setup = match &c.setup {
            None => "unknown".to_string(),
            Some(s) => {
                let list: Vec<String> = s
                    .before
                    .iter()
                    .take(3)
                    .map(|(n, count)| format!("{n} {count}/{}", s.sites))
                    .collect();
                format!("callers call first ({}): {}", s.corpus, list.join(", "))
            }
        };
        let effects = if c.syscalls.is_empty() && c.imports.is_empty() {
            "unknown".to_string()
        } else {
            let mut parts = Vec::new();
            if !c.syscalls.is_empty() {
                let nrs: Vec<String> = c.syscalls.iter().map(u64::to_string).collect();
                parts.push(format!("syscall {}", nrs.join(",")));
            }
            if !c.imports.is_empty() {
                parts.push(format!("import {}", c.imports.join(",")));
            }
            format!("MAY ACT: {}", parts.join("; "))
        };
        let names = match &c.names {
            NamesNeed::Structure(s) => format!("names/ binds structure {s} to it"),
            NamesNeed::Param(t) => format!("names/ declares arg{} as `{t}`", c.arg),
            NamesNeed::None => "names/ declares nothing over it".to_string(),
        };
        let evidence = match c.basis {
            Basis::CalleeWrote { .. } => "the emulated callee wrote through it".to_string(),
            Basis::CallersCleared { sites, .. } => format!(
                "no callee access seen; every value callers wrote there was zero ({sites} site(s)), so whether the callee writes it is not established"
            ),
        };
        let why = format!(
            "#{}: {evidence}; {names}; {} call site(s)",
            c.rank,
            c.total_callers()
        );
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\targ{}\t{extent}\t{callers}\t{setup}\t{effects}\t{}\t{why}\n",
            c.rank,
            c.library,
            c.function.as_deref().unwrap_or("-"),
            c.nid,
            c.arg,
            c.console.as_deref().unwrap_or("none"),
        ));
    }
    out
}
