// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `external-ps4libdoc`, `external-ps5rs` and `external-freebsd-man`: external/, transposed from the pinned inputs, as
//! ps4-abi's commands of those names wrote it (carried from its probe-cli at f6c51e4, ATL-7.9). Each writes into its directory, or with `check` compares what is there with
//! what it would write. 0 written or current, 1 failed or stale.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_generate::reader::Paths;

use super::generate::extra_files;
use super::Io;
use crate::settings::Settings;

/// What `external-ps4libdoc` was asked.
#[derive(Debug, Clone)]
pub struct Ps4libdoc {
    /// ps4libdoc's bare clone, every branch at its pin.
    pub repo: PathBuf,
    /// By default external/ps4libdoc.
    pub out: Option<PathBuf>,
    pub check: bool,
}

/// `external-ps4libdoc`: ps4libdoc's per-firmware tables, transposed into one file per module
/// (ps4-abi decision-8), every name kept only where it hashes to its NID.
pub fn ps4libdoc(p: &Ps4libdoc, io: &mut Io<'_>) -> i32 {
    let out = p.out.clone().unwrap_or_else(|| "external/ps4libdoc".into());
    match atlas_external::ps4libdoc::transpose(&p.repo) {
        Ok(files) => written(&out, &files, p.check, false, io),
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}

/// What `external-ps5rs` was asked; each path defaults to the data's layout under the working
/// directory.
#[derive(Debug, Clone)]
pub struct Ps5rs {
    /// ps5rs's list, as pins.toml pins it.
    pub list: atlas_external::ps5rs::At,
    pub out: Option<PathBuf>,
    /// measured/, which every platform's root is in.
    pub measured: Option<PathBuf>,
    /// ps4libdoc's directory, whose names come first.
    pub external: Option<PathBuf>,
    pub check: bool,
}

/// `external-ps5rs` (atl-107.78): the names ps5rs's list gives the exports of the libraries
/// measured/ holds, on every platform, that ps4libdoc does not name. It says what became of every
/// line of the list.
pub fn ps5rs(p: &Ps5rs, io: &mut Io<'_>) -> i32 {
    let or = |p: &Option<PathBuf>, default: &str| p.clone().unwrap_or_else(|| default.into());
    let made = p.list.read().and_then(|text| {
        let (exported, unnamed) = exports(
            &or(&p.measured, "measured"),
            &or(&p.external, "external/ps4libdoc"),
        )?;
        atlas_external::ps5rs::written(&p.list, &text, &exported, &unnamed)
    });
    match made {
        Ok((files, counts)) => {
            io.out(&format!(
                "{} at {}: {}",
                atlas_external::ps5rs::NAME,
                p.list.commit,
                counts.said()
            ));
            written(&or(&p.out, "external/ps5rs"), &files, p.check, false, io)
        }
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}

/// Every NID a library of `measured` exports, a function or an object, on any platform and at any
/// firmware, and those of them that ps4libdoc's `external` gives no name in a library exporting it.
fn exports(
    measured: &Path,
    external: &Path,
) -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let (mut exported, mut unnamed) = (BTreeSet::new(), BTreeSet::new());
    for platform in atlas_shared::platforms::PLATFORMS {
        let newest = atlas_format::layout::root(measured, platform);
        let older = atlas_format::roots::firmware_dirs(&newest)
            .into_iter()
            .map(|fw| newest.join("firmware").join(fw));
        for root in std::iter::once(newest.clone()).chain(older) {
            for library in atlas_format::layout::libraries(&root) {
                let doc = atlas_format::layout::read(&root, &library)?;
                let named = atlas_external::ps4libdoc::names_of(&library, &doc, external)?;
                for kind in ["functions", "objects"] {
                    for nid in doc[kind].as_object().into_iter().flatten().map(|(n, _)| n) {
                        exported.insert(nid.clone());
                        if !named.contains_key(nid) {
                            unnamed.insert(nid.clone());
                        }
                    }
                }
            }
        }
    }
    if exported.is_empty() {
        return Err(format!("{}: no library is measured", measured.display()));
    }
    Ok((exported, unnamed))
}

/// What `external-freebsd-man` was asked; each path defaults to the data's layout under the
/// working directory.
#[derive(Debug, Clone, Default)]
pub struct FreebsdMan {
    pub out: Option<PathBuf>,
    pub names: Option<PathBuf>,
    pub measured: Option<PathBuf>,
    pub external: Option<PathBuf>,
    pub check: bool,
}

/// `external-freebsd-man`: FreeBSD's one-line descriptions from the pinned trees (ps4-abi
/// decision-24), the sections names/ carries (ps4-abi decision-40) and the constant families its
/// sets take (ps4-abi decision-41). A carried section or a family nothing takes any more is removed.
pub fn freebsd_man(f: &FreebsdMan, settings: &Settings, io: &mut Io<'_>) -> i32 {
    let or = |p: &Option<PathBuf>, default: &str| p.clone().unwrap_or_else(|| default.into());
    let out = or(&f.out, atlas_external::freebsd_doc::DIR);
    let paths = Paths {
        measured: or(&f.measured, "measured/ps4"),
        names: or(&f.names, "names"),
        external: or(&f.external, "external/ps4libdoc"),
        freebsd_man: out.clone(),
        include: "include".into(),
    };
    match atlas_generate::outputs::freebsd_man(&paths, &settings.pinned()) {
        Ok(files) => written(&out, &files, f.check, true, io),
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}

/// `files` written under `out`, or with `check` held to what is there. A file under `out` that
/// `files` lacks is stale under `check`; else, with `prune`, a transposed section's or a family's
/// is removed and any other is left.
fn written(
    out: &Path,
    files: &BTreeMap<String, String>,
    check: bool,
    prune: bool,
    io: &mut Io<'_>,
) -> i32 {
    if !check {
        return match write(out, files, prune) {
            Ok(_) => {
                io.out(&format!("{}: {} file(s)", out.display(), files.len()));
                0
            }
            Err(e) => {
                io.err(&e);
                1
            }
        };
    }
    let mut stale = 0;
    for (name, text) in files {
        let path = out.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            io.err(&format!(
                "{}: not what the transposition writes now",
                path.display()
            ));
            stale += 1;
        }
    }
    for extra in extra_files(out, files) {
        io.err(&format!(
            "{}: the transposition writes no such file",
            extra.display()
        ));
        stale += 1;
    }
    i32::from(stale > 0)
}

/// `files` written under `out`, each that differs from what is there, and with `prune` every
/// transposed section's or family's file under `out` that `files` lacks removed; any other is left.
/// How many files it wrote or removed. The one write of a transposition: `external-freebsd-man`'s
/// and a session's save (ATL-36).
pub fn write(out: &Path, files: &BTreeMap<String, String>, prune: bool) -> Result<usize, String> {
    let mut changed = 0;
    for (name, text) in files {
        let path = out.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            continue;
        }
        path.parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::write_atomically(&path, text))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        changed += 1;
    }
    if prune {
        for extra in extra_files(out, files).into_iter().filter(|extra| {
            [
                atlas_external::freebsd_carry::SUBDIR,
                atlas_external::constants::SUBDIR,
            ]
            .iter()
            .any(|d| extra.starts_with(out.join(d)))
        }) {
            crate::model_batch::transaction::writing(&extra, None, false)
                .and_then(|()| std::fs::remove_file(&extra))
                .map_err(|e| format!("{}: {e}", extra.display()))?;
            changed += 1;
        }
    }
    Ok(changed)
}
