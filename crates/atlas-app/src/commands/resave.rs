// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `resave`: every file of the project a person wrote, written again under orbatlas's schema names
//! (decision-11, ATL-9.3), in the working directory. names/ and annotations/ go through the
//! desktop's save path ([`crate::Session::resave`]), held to check as any save is; a set and a
//! run's record, which no writer of orbatlas writes, have their schema's name replaced in the text
//! and every other byte kept. 0 every file saved or current, 1 a file refused.

use std::path::{Path, PathBuf};

use super::Io;
use crate::launch::{self, Inputs};
use crate::settings::Settings;

/// Every `*.yaml` below `dir`, by path.
pub(super) fn yaml_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            yaml_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "yaml") {
            out.push(path);
        }
    }
}

/// `resave` over the project in the working directory.
pub fn resave(settings: &Settings, io: &mut Io<'_>) -> i32 {
    let mut bad = 0;
    let mut saved = 0;
    let inputs = Inputs::new("", "", settings.clone());
    // names/[<platform>/]<lib>.yaml beside measured/<platform>/<lib>/, PS4's names at names/'s
    // root (decision-26).
    let mut names = Vec::new();
    yaml_files(Path::new("names"), &mut names);
    for path in names {
        let Ok(rel) = path.strip_prefix("names") else {
            continue;
        };
        let rel = rel.with_extension("");
        let measured = match rel.components().count() {
            1 => Path::new("measured")
                .join(atlas_format::conventions::DEFAULT_PLATFORM)
                .join(&rel),
            _ => Path::new("measured").join(&rel),
        };
        if !atlas_format::layout::is_measured(&measured) {
            io.err(&format!(
                "{}: no {} to hold it to, not saved",
                path.display(),
                measured.display()
            ));
            bad += 1;
            continue;
        }
        let mut session = match launch::session(&path, &measured, &inputs) {
            Ok(s) => s,
            Err(e) => {
                io.err(&format!("{}: {e}", path.display()));
                bad += 1;
                continue;
            }
        };
        let files = session.annotation_paths();
        let was: Vec<Option<String>> = std::iter::once(path.clone())
            .chain(files.iter().cloned())
            .map(|p| std::fs::read_to_string(p).ok())
            .collect();
        let before = |file: &Path| {
            std::iter::once(path.as_path())
                .chain(files.iter().map(PathBuf::as_path))
                .position(|p| p == file)
                .and_then(|i| was[i].clone())
        };
        for (file, result) in session.resave() {
            match result {
                // A file the save wrote as it was is current, not saved.
                Ok(()) if before(&file) == std::fs::read_to_string(&file).ok() => {}
                Ok(()) => {
                    io.out(&format!("saved {}", file.display()));
                    saved += 1;
                }
                Err(e) => {
                    io.err(&e.to_string());
                    bad += 1;
                }
            }
        }
    }
    // sets/<name>.list.
    let mut sets: Vec<PathBuf> = std::fs::read_dir(atlas_choices::sets::DIR)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "list"))
        .collect();
    sets.sort();
    for path in sets {
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let renamed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| atlas_choices::sets::renamed(name, &text));
        bad += usize::from(!write_renamed(&path, renamed, &mut saved, io));
    }
    // hardware/<run>.json and hardware/<run>/run.json.
    match atlas_format::runs::manifests(Path::new("hardware")) {
        Ok(manifests) => {
            for m in manifests {
                let renamed = std::fs::read_to_string(&m.path)
                    .map_err(|e| e.to_string())
                    .and_then(|text| atlas_format::runs::record_renamed(&text));
                bad += usize::from(!write_renamed(&m.path, renamed, &mut saved, io));
            }
        }
        Err(e) => {
            io.err(&format!("hardware: {e}"));
            bad += 1;
        }
    }
    io.err(&format!("{saved} file(s) saved, {bad} refused"));
    i32::from(bad > 0)
}

/// A renamed text written over `path`, or nothing where it was current. Whether it went well.
fn write_renamed(
    path: &Path,
    renamed: Result<Option<String>, String>,
    saved: &mut usize,
    io: &mut Io<'_>,
) -> bool {
    match renamed.and_then(|text| {
        text.map_or(Ok(false), |t| {
            std::fs::write(path, t)
                .map(|()| true)
                .map_err(|e| e.to_string())
        })
    }) {
        Ok(written) => {
            if written {
                io.out(&format!("saved {}", path.display()));
                *saved += 1;
            }
            true
        }
        Err(e) => {
            io.err(&format!("{}: {e}", path.display()));
            false
        }
    }
}
