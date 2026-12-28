// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `names-report` (ATL-65): every export of every image of one firmware of the store, read by the
//! image reader, and which list names it: a person's names/, ps4libdoc's (external/ps4libdoc),
//! ps5rs's (external/ps5rs), sce_symbols' (decision-20), or none. Read only; it writes nothing, and prints no name of
//! sce_symbols', only counts, and the NIDs where two lists disagree.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_external::known::{Known, List};
use atlas_shared::nid;

use super::Io;

/// What `names-report` was asked.
#[derive(Debug, Clone)]
pub struct NamesReport {
    /// One firmware of the store: `<store>/ps4/firmware/11.00`.
    pub firmware: PathBuf,
    /// The data repository: its names/ and external/ps4libdoc.
    pub root: PathBuf,
}

/// One library's exports, counted by the list that names each first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub library: String,
    pub exports: usize,
    /// Named in names/.
    pub yours: usize,
    /// Not in names/, named by ps4libdoc.
    pub ps4libdoc: usize,
    /// Named by neither, named by ps5rs.
    pub ps5rs: usize,
    /// Named by no list but sce_symbols.
    pub sce_symbols: usize,
    /// Named by no list.
    pub none: usize,
    /// Named by ps4libdoc and sce_symbols both, the same name.
    pub both: usize,
}

/// Every library's row, and each NID two lists name differently (`library`, NID): which, since both
/// names hash to the NID, would be a fault of the hash or of a reader.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub images: usize,
    /// Images the reader could not read, with why.
    pub unread: Vec<(String, String)>,
    pub rows: Vec<Row>,
    pub disagree: Vec<(String, String)>,
}

impl Report {
    pub fn total(&self) -> Row {
        let mut t = Row {
            library: "all".into(),
            ..Row::default()
        };
        for r in &self.rows {
            t.exports += r.exports;
            t.yours += r.yours;
            t.ps4libdoc += r.ps4libdoc;
            t.ps5rs += r.ps5rs;
            t.sce_symbols += r.sce_symbols;
            t.none += r.none;
            t.both += r.both;
        }
        t
    }
}

/// `names-report`: 0 read, 1 failed.
pub fn names_report(
    r: &NamesReport,
    list: &atlas_external::sce_symbols::List,
    io: &mut Io<'_>,
) -> i32 {
    match report(r, list) {
        Ok(report) => {
            io.out(&format!(
                "{} images, {} not read; sce_symbols at {} names {} NIDs",
                report.images,
                report.unread.len(),
                list.commit,
                list.len()
            ));
            for f in &list.read {
                io.out(&format!(
                    "sce_symbols {}: {} lines, {} NIDs named first here, {} lines whose NID is not their name's hash, {} names whose hash another name holds",
                    f.file, f.lines, f.kept, f.listed_differs, f.collisions
                ));
            }
            io.out("library\texports\tnames/\tps4libdoc\tps5rs\tsce_symbols only\tnone\tps4libdoc and sce_symbols");
            for row in report.rows.iter().chain(std::iter::once(&report.total())) {
                io.out(&format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    row.library,
                    row.exports,
                    row.yours,
                    row.ps4libdoc,
                    row.ps5rs,
                    row.sce_symbols,
                    row.none,
                    row.both
                ));
            }
            for (path, why) in &report.unread {
                io.err(&format!("not read: {path}: {why}"));
            }
            for (library, id) in &report.disagree {
                io.err(&format!(
                    "external/ and sce_symbols name {library} {id} differently"
                ));
            }
            i32::from(!report.disagree.is_empty())
        }
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}

/// Every image under `dir`, as its console path (`/system/common/lib/libkernel.sprx`).
fn images(dir: &Path, under: &str, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let console = format!("{under}/{name}");
        if path.is_dir() {
            images(&path, &console, out)?;
        } else if [".sprx", ".prx", ".elf", ".self"]
            .iter()
            .any(|x| name.ends_with(x))
        {
            out.push((console, path));
        }
    }
    Ok(())
}

/// The NIDs names/<library>.yaml names, each by its own name's hash.
fn yours(root: &Path, library: &str) -> Result<BTreeSet<String>, String> {
    let path = root.join("names").join(format!("{library}.yaml"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(BTreeSet::new());
    };
    let doc =
        atlas_choices::names::read(&text).map_err(|e| format!("{}: {e:?}", path.display()))?;
    Ok(doc
        .get("functions")
        .and_then(|f| f.as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| e["function"].as_str())
        .map(nid)
        .collect())
}

/// The report over `r`'s firmware, with `list` for sce_symbols.
pub fn report(r: &NamesReport, list: &atlas_external::sce_symbols::List) -> Result<Report, String> {
    let mut found = Vec::new();
    images(&r.firmware, "", &mut found)?;
    let external = r.root.join("external/ps4libdoc");
    let mut report = Report {
        images: found.len(),
        ..Report::default()
    };
    // (library) → NID → the console paths exporting it.
    let mut exports: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    for (console, path) in &found {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        match atlas_image::sce::SceImage::parse(&bytes) {
            Ok(image) => {
                for e in image.exports {
                    exports
                        .entry(e.library)
                        .or_default()
                        .entry(e.nid)
                        .or_default()
                        .push(console.clone());
                }
            }
            Err(why) => report.unread.push((console.clone(), why.to_string())),
        }
    }
    for (library, nids) in &exports {
        let yours = yours(&r.root, library)?;
        // The known names by each module that exports the library, as a session reads them.
        let mut known: BTreeMap<String, Known> = BTreeMap::new();
        let paths: BTreeSet<&String> = nids.values().flatten().collect();
        for p in paths {
            for (id, k) in atlas_external::known::known_names(library, p, &external)? {
                known.entry(id).or_insert(k);
            }
        }
        let mut row = Row {
            library: library.clone(),
            exports: nids.len(),
            ..Row::default()
        };
        for id in nids.keys() {
            let theirs = list.name(id).map(|n| n.name.as_str());
            let external = known.get(id);
            let libdoc = external.filter(|k| k.list == List::Ps4libdoc);
            match (external, theirs) {
                (Some(a), Some(b)) if a.name != b => {
                    report.disagree.push((library.clone(), id.clone()));
                }
                (Some(_), Some(_)) if libdoc.is_some() => row.both += 1,
                _ => {}
            }
            if yours.contains(id) {
                row.yours += 1;
            } else if libdoc.is_some() {
                row.ps4libdoc += 1;
            } else if external.is_some() {
                row.ps5rs += 1;
            } else if theirs.is_some() {
                row.sce_symbols += 1;
            } else {
                row.none += 1;
            }
        }
        report.rows.push(row);
    }
    Ok(report)
}
