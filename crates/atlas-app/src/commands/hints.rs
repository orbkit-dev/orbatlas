// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `hints`: every string in the caller corpora that names a function of a library, and the parameter
//! it names where a caller's run ties it (ps4-abi ABI-42), as ps4-abi's command of that name wrote it
//! (carried from its probe-cli at f6c51e4, ATL-7.9). Written outside the data, by default into
//! `~/.cache/ps4-abi-hints/<library>.json`, where the session reads it ([`super::project`]). Evidence
//! for a person, never a name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use super::Io;

/// The hints file's schema. A cache, read by the session whatever it names.
pub const SCHEMA: &str = "orbatlas-hints/1";

/// What `hints` was asked.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    pub library: String,
    /// The caller corpora, each a directory of images.
    pub callers: Vec<PathBuf>,
    pub measured: Option<PathBuf>,
    pub external: Option<PathBuf>,
    /// By default `<home>/.cache/ps4-abi-hints/<library>.json`.
    pub out: Option<PathBuf>,
}

/// Where the hints are kept under the home directory: ps4-abi's cache, so its hints are read too.
pub const CACHE: &str = ".cache/ps4-abi-hints";

/// Where the hints of `library` are kept under `home`.
pub fn default_out(home: &Path, library: &str) -> PathBuf {
    home.join(CACHE).join(format!("{library}.json"))
}

/// `hints`: 0 written, 1 failed. ⚠ An image a worker could not finish leaves nothing written, never
/// a file that looks complete.
pub fn hints(h: &Hints, home: Option<&Path>, io: &mut Io<'_>) -> i32 {
    match run(h, home) {
        Ok((summary, out)) => {
            io.out(&summary);
            io.out(&out.display().to_string());
            0
        }
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}

fn run(h: &Hints, home: Option<&Path>) -> Result<(String, PathBuf), String> {
    let library = &h.library;
    let measured = h.measured.clone().unwrap_or_else(|| "measured".into());
    let external = h
        .external
        .clone()
        .unwrap_or_else(|| "external/ps4libdoc".into());
    let path = measured.join(format!("{library}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let source = doc["image"]["source_path"].as_str().unwrap_or("");
    let known: BTreeMap<String, String> =
        atlas_external::ps4libdoc::known_names(library, source, &external)?
            .into_iter()
            .filter(|(nid, _)| doc["functions"].get(nid).is_some())
            .map(|(nid, k)| (nid, k.name))
            .collect();
    let mut images = Vec::new();
    for dir in &h.callers {
        let corpus = atlas_measure::ceilings::Corpus::scan(dir, "")?;
        let prefix = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for image in &corpus.images {
            images.push((format!("{prefix}/{}", corpus.label(image)), image.clone()));
        }
    }
    let mut results = scan_all(library, &known, &images)?;
    results.sort_by(|a, b| a.0.cmp(&b.0));
    let mut functions: Map<String, Value> = Map::new();
    let mut unreadable = Vec::new();
    for (label, found) in results {
        match found {
            Err(e) => unreadable.push(format!("{label}: {e}")),
            Ok(map) => {
                for (nid, record) in map {
                    let entry = functions.entry(nid).or_insert_with(
                        || json!({"name": record["name"], "strings": [], "hints": []}),
                    );
                    for key in ["strings", "hints"] {
                        if let (Some(list), Some(more)) =
                            (entry[key].as_array_mut(), record[key].as_array())
                        {
                            list.extend(more.iter().cloned());
                        }
                    }
                }
            }
        }
    }
    let lists = |f: &Value| f["hints"].as_array().map_or(0, Vec::len);
    let tied = functions.values().filter(|f| lists(f) > 0).count();
    let hints: usize = functions.values().map(lists).sum();
    let summary = format!(
        "{library}: {} function(s) named in some string, {tied} with a tied hint, {hints} hint(s), \
         {} image(s), {} unreadable",
        functions.len(),
        images.len(),
        unreadable.len()
    );
    let out = match (&h.out, home) {
        (Some(p), _) => p.clone(),
        (None, Some(home)) => default_out(home, library),
        (None, None) => return Err("no --out and no home directory".into()),
    };
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&json!({
        "schema": SCHEMA,
        "library": library,
        "corpora": h.callers.iter().map(|c| c.display().to_string()).collect::<Vec<_>>(),
        "unreadable": unreadable,
        "functions": functions,
    }))
    .map_err(|e| e.to_string())?;
    std::fs::write(&out, text + "\n").map_err(|e| format!("{}: {e}", out.display()))?;
    Ok((summary, out))
}

type Found = (String, Result<Map<String, Value>, String>);

/// Every image of `images` scanned on up to six threads, in no particular order. A worker that
/// panicked is an error, never a shorter list.
fn scan_all(
    library: &str,
    known: &BTreeMap<String, String>,
    images: &[(String, PathBuf)],
) -> Result<Vec<Found>, String> {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::with_capacity(images.len()));
    let panicked = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.max(1))
            .map(|_| {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((label, path)) = images.get(i) else {
                        break;
                    };
                    let scanned = std::fs::read(path)
                        .map_err(|e| e.to_string())
                        .and_then(|raw| {
                            atlas_measure::hints::scan_image(library, known, label, &raw)
                        });
                    if let Ok(mut f) = found.lock() {
                        f.push((label.clone(), scanned));
                    }
                })
            })
            .collect();
        // Every worker joined, so none is left running whatever another did.
        let joined: Vec<bool> = handles.into_iter().map(|h| h.join().is_err()).collect();
        joined.contains(&true)
    });
    let found = found
        .into_inner()
        .map_err(|_| "a worker panicked".to_string())?;
    if panicked || found.len() != images.len() {
        return Err(format!("{library}: a worker panicked; nothing written"));
    }
    Ok(found)
}
