// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `generate`, `manuals`, `libc-report` and `site`: the outputs of a data directory, as ps4-abi's
//! commands of those names wrote them (carried from its probe-cli at f6c51e4), through
//! atlas-generate. Each writes into its directory, or with `check` compares what is there with what
//! it would write and reports each difference. 0 written or current, 1 refused or stale.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_generate::platform::TARGETS;
use atlas_generate::reader::Paths;

use super::Io;
use crate::settings::Settings;

/// Where a command reads the data and writes its output; each defaults to ps4-abi's layout under
/// the working directory.
#[derive(Debug, Clone, Default)]
pub struct Generate {
    pub out: Option<PathBuf>,
    pub measured: Option<PathBuf>,
    pub names: Option<PathBuf>,
    pub external: Option<PathBuf>,
    pub freebsd_man: Option<PathBuf>,
    /// The site only: the headers it offers.
    pub include: Option<PathBuf>,
    /// Only these libraries (generate and manuals); every one when empty.
    pub libraries: Vec<String>,
    pub check: bool,
}

impl Generate {
    fn paths(&self) -> Paths {
        let or = |p: &Option<PathBuf>, default: &str| p.clone().unwrap_or_else(|| default.into());
        Paths {
            measured: or(&self.measured, "measured"),
            names: or(&self.names, "names"),
            external: or(&self.external, "external/ps4libdoc"),
            freebsd_man: or(&self.freebsd_man, atlas_external::freebsd_doc::DIR),
            include: or(&self.include, "include"),
        }
    }
}

/// `generate`: include/<tree>/ of every platform the data holds (decision-20: include/orbis for
/// PS4, include/prospero for PS5), each with its headers, types.h, kernel_error.h and the
/// availability of every measured export, and include/orbabi, the common headers that choose
/// between the trees ([`atlas_generate::common`]). `--out` names include/, which holds the trees; one naming
/// a tree is a usage error, so no tree is written inside another.
pub fn generate(g: &Generate, settings: &Settings, io: &mut Io<'_>) -> i32 {
    let paths = g.paths();
    let out = g.out.clone().unwrap_or_else(|| "include".into());
    if let Some(tree) = out
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| TARGETS.iter().any(|t| t.tree == *n))
    {
        io.err(&format!(
            "--out names include/, which holds a tree per platform (decision-20): {} is the {tree} \
             tree itself; pass its parent",
            out.display()
        ));
        return super::USAGE;
    }
    let pinned = settings.pinned();
    let written = if g.libraries.is_empty() {
        atlas_generate::outputs::trees(&paths, &pinned, atlas_format::firmware::ROWS)
    } else {
        some_headers(&paths, &pinned, &g.libraries)
    };
    let written = match written {
        Ok(w) => w,
        Err(e) => {
            io.err(&format!("REFUSED  {e}"));
            return 1;
        }
    };
    let mut stale = 0;
    for (name, text) in &written {
        let path = out.join(name);
        if g.check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                io.err(&format!(
                    "{}: not what generate would write now",
                    path.display()
                ));
                stale += 1;
            }
            continue;
        }
        if let Err(e) = write(&path, text.as_bytes()) {
            io.err(&e);
            return 1;
        }
        io.out(&format!(
            "{}: {} lines",
            path.display(),
            text.lines().count()
        ));
    }
    // Every library, unless some were named: only then is a file no library gives stale, in each
    // platform's tree, the trees of a platform the data holds nothing of among them.
    if g.check && g.libraries.is_empty() {
        let trees = TARGETS.iter().map(|t| t.tree);
        for tree in trees.chain([atlas_generate::common::TREE]) {
            let prefix = format!("{tree}/");
            let files: BTreeMap<String, &String> = written
                .iter()
                .filter_map(|(n, t)| Some((n.strip_prefix(&prefix)?.to_string(), t)))
                .collect();
            for extra in extra_files(&out.join(tree), &files) {
                io.err(&format!(
                    "{}: generate writes no such file",
                    extra.display()
                ));
                stale += 1;
            }
        }
    }
    i32::from(stale > 0)
}

/// The headers of `wanted` alone on every platform that measures or names each, by path under
/// include/, as ps4-abi's `generate --library` wrote them: no availability and no common headers,
/// which a run over some libraries would leave the others out of. A library no platform has is refused, naming it.
fn some_headers(
    paths: &Paths,
    pinned: &atlas_generate::Pinned,
    wanted: &[String],
) -> Result<BTreeMap<String, String>, String> {
    let docs = atlas_external::freebsd_doc::Docs::load(&pinned.trees, &paths.freebsd_man)?;
    let mut out = BTreeMap::new();
    let mut found = std::collections::BTreeSet::new();
    for target in paths.targets() {
        let on = paths.on(target);
        let roots = atlas_generate::roots::of_root(&on.measured)?;
        let newest = roots.last().map_or(on.measured.clone(), |r| r.dir.clone());
        let mut held: std::collections::BTreeSet<String> =
            atlas_generate::generate::libraries(&on.names)
                .into_iter()
                .collect();
        held.extend(atlas_generate::generate::measured_libraries(&newest));
        let here: Vec<String> = wanted
            .iter()
            .filter(|l| held.contains(*l))
            .cloned()
            .collect();
        if here.is_empty() {
            continue;
        }
        found.extend(here.iter().cloned());
        let written = atlas_generate::generate::generate_roots(
            &on.names,
            &roots,
            Some(&on.external),
            Some(&docs),
            pinned.headers(),
            &here,
        )
        .map_err(|e| format!("{} ({}): {}", target.os, target.tree, e.0))?;
        out.extend(
            written
                .into_iter()
                .map(|(name, text)| (target.header(&name), text)),
        );
    }
    let missing: Vec<&String> = wanted.iter().filter(|l| !found.contains(*l)).collect();
    if !missing.is_empty() {
        return Err(format!(
            "no platform measures or names {}",
            missing
                .iter()
                .map(|l| l.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(out)
}

/// `manuals`: man/<tree>/ of every platform the data holds (decision-20: man/orbis, man/prospero), a
/// page for every declared function, each linted by the pinned mandoc; a file of man/ no tree
/// gives (the man/man3/ of before the trees among them) is removed, or reported with `check`.
pub fn manuals(g: &Generate, settings: &Settings, io: &mut Io<'_>) -> i32 {
    let paths = g.paths();
    let out = g
        .out
        .clone()
        .unwrap_or_else(|| atlas_generate::manuals::DIR.into());
    if !g.libraries.is_empty() {
        io.err("manuals --library is not carried over: every page is written");
        return super::USAGE;
    }
    let (pages, lint) = match atlas_generate::outputs::manual_trees(&paths, &settings.pinned()) {
        Ok(p) => p,
        Err(e) => {
            io.err(&format!("REFUSED  {e}"));
            return 1;
        }
    };
    let mut bad = lint.len();
    for m in &lint {
        io.err(m);
    }
    for (name, text) in &pages {
        let path = out.join(name);
        if g.check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                io.err(&format!(
                    "{}: not what manuals would write now",
                    path.display()
                ));
                bad += 1;
            }
            continue;
        }
        if let Err(e) = write(&path, text.as_bytes()) {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    }
    for extra in extra_files(&out, &pages) {
        if g.check {
            io.err(&format!("{}: manuals writes no such file", extra.display()));
            bad += 1;
        } else if let Err(e) = std::fs::remove_file(&extra) {
            io.err(&format!("FAILED  {}: {e}", extra.display()));
            return 1;
        }
    }
    if !g.check {
        io.out(&format!("{}: {} pages", out.display(), pages.len()));
    }
    i32::from(bad > 0)
}

/// `libc-report`: include/libc-report.md (ps4-abi decision-17).
pub fn libc_report(g: &Generate, settings: &Settings, io: &mut Io<'_>) -> i32 {
    let paths = g.paths();
    let path = g
        .out
        .clone()
        .unwrap_or_else(|| PathBuf::from("include/libc-report.md"));
    let text = match atlas_generate::outputs::libc_report(&paths, &settings.pinned()) {
        Ok(text) => text,
        Err(e) => {
            io.err(&e);
            return 1;
        }
    };
    if g.check {
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            io.err(&format!(
                "{}: not what libc-report would write now",
                path.display()
            ));
            return 1;
        }
        return 0;
    }
    if let Err(e) = write(&path, text.as_bytes()) {
        io.err(&e);
        return 1;
    }
    io.out(&format!(
        "{}: {} lines",
        path.display(),
        text.lines().count()
    ));
    0
}

/// `site`: the public site into `out` (ps4-abi decision-34). Refused, naming each, where a file would
/// carry what the site may not publish, a path of `stores` among them: the front end's home
/// directory and the project's store. Nothing is uploaded.
pub fn site(g: &Generate, settings: &Settings, stores: &[&Path], io: &mut Io<'_>) -> i32 {
    let Some(out) = g.out.clone() else {
        io.err("site needs --out <dir>");
        return super::USAGE;
    };
    let paths = g.paths();
    let files = match atlas_generate::outputs::site(&paths, &settings.pinned(), stores) {
        Ok(files) => files,
        Err(e) => {
            io.err(&format!("REFUSED  {e}"));
            return 1;
        }
    };
    let mut bad = 0;
    for (name, bytes) in &files {
        let path = out.join(name);
        if g.check {
            if std::fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
                io.err(&format!(
                    "{}: not what site would write now",
                    path.display()
                ));
                bad += 1;
            }
            continue;
        }
        if let Err(e) = write(&path, bytes) {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    }
    for extra in extra_files(&out, &files) {
        if g.check {
            io.err(&format!("{}: site writes no such file", extra.display()));
            bad += 1;
        } else if let Err(e) = std::fs::remove_file(&extra) {
            io.err(&format!("FAILED  {}: {e}", extra.display()));
            return 1;
        }
    }
    if !g.check {
        let bytes: usize = files.values().map(Vec::len).sum();
        io.out(&format!(
            "{}: {} files, {bytes} bytes",
            out.display(),
            files.len()
        ));
    }
    i32::from(bad > 0)
}

/// `bytes` into `path`, its directory made first.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// Every file under `dir`, at any depth, that is not one of `files` (keyed by their path relative
/// to `dir`, `/`-separated). A name beginning with `.` is the file browser's, not the tool's.
pub fn extra_files<V>(dir: &Path, files: &BTreeMap<String, V>) -> Vec<PathBuf> {
    let mut extra = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path
                .strip_prefix(dir)
                .map(|r| {
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .unwrap_or_default();
            if !files.contains_key(&relative) {
                extra.push(path);
            }
        }
    }
    extra.sort();
    extra
}
