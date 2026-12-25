// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `fill-reading-fingerprints`: the reasons saved for `variable:` keys before a fingerprint was kept
//! with them given theirs, once, over the project in the working directory. The key's place in the
//! current C and the fingerprint are the reading's own (`api/reading_open.rs`), and the file is
//! written by the ordinary save, held to check. A reason whose key is not in the C stays as it is,
//! so its function comes back to the queue; one that has a fingerprint, moved or not, is not
//! touched. Nothing but the fingerprint changes in a file, or it is not written.
//!
//! ⚠ A name that had already passed to another variable before this ran cannot be noticed: the
//! reason is then bound to the variable that has the name now.
//!
//! 0 everything read and written, 1 a function not read or a file not written, 2 no such platform.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_format::conventions::address;
use serde_json::Value;

use super::{Io, Locator};
use crate::api::App;
use crate::settings::{Settings, Unlocated};

/// What the command is asked.
#[derive(Clone, Debug, Default)]
pub struct Fill {
    /// Only this platform's files.
    pub platform: Option<String>,
    /// Only this library's files, and the files of its other images.
    pub library: Option<String>,
    /// Everything but the write.
    pub dry_run: bool,
}

/// How a session on a platform and a firmware is opened. A file gets a session of its own, so the
/// time between reading it and writing it is its own functions' alone.
pub type Open<'a> = dyn FnMut(&str, &str) -> Result<App, String> + 'a;

/// What was found of one file, and done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub path: PathBuf,
    pub filled: usize,
    /// Reasons that have no fingerprint and whose key is not in the current C: the function, its
    /// address and the key.
    pub orphans: Vec<(String, String, String)>,
    /// Reasons that had a fingerprint.
    pub already: usize,
    /// Functions whose reasons could not be compared: the address and why.
    pub unread: Vec<(String, String)>,
    /// Why the file was not written, where it should have been.
    pub not_saved: Option<String>,
}

/// A file read, its fingerprints found and nothing changed yet.
pub struct Pending {
    pub report: Report,
    write: Option<Write>,
}

struct Write {
    app: App,
    library: String,
    /// The file as the session names it, and the text the reasons were counted in.
    path: PathBuf,
    text: String,
    found: BTreeMap<(u64, String), Value>,
}

/// The annotations files of the project at `root`, with their platform and firmware.
pub fn files(root: &Path, platform: Option<&str>) -> Vec<(PathBuf, String, String)> {
    let dir = root.join(atlas_choices::annotations::DIR);
    let mut found = Vec::new();
    super::resave::yaml_files(&dir, &mut found);
    found
        .into_iter()
        .filter_map(|path| {
            let rel = path.strip_prefix(&dir).ok()?;
            let parts: Vec<_> = rel.iter().filter_map(|p| p.to_str()).collect();
            let [p, firmware, _] = parts[..] else {
                return None;
            };
            let (p, firmware) = (p.to_string(), firmware.to_string());
            Some((path, p, firmware))
        })
        .filter(|(_, p, _)| platform.is_none_or(|only| only == p))
        .collect()
}

/// The annotations file at `path` read and its reasons compared with the current C; `None` for a
/// file that is not of the library asked for.
pub fn read(
    root: &Path,
    (path, platform, firmware): &(PathBuf, String, String),
    library: Option<&str>,
    open: &mut Open<'_>,
) -> Result<Option<Pending>, String> {
    let shown = |why: String| format!("{}: {why}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| shown(e.to_string()))?;
    let doc = atlas_choices::annotations::read(&text).map_err(|e| shown(e.to_string()))?;
    // A base image's file names its library; another image's is every library's measured in it.
    let own = doc.get("library").and_then(Value::as_str);
    if own.is_some_and(|own| library.is_some_and(|only| only != own)) {
        return Ok(None);
    }
    let mut report = Report {
        path: path.clone(),
        ..Report::default()
    };
    // The keys without a fingerprint, by function as the file spells it.
    let mut wanted: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for entry in doc
        .get("reading_open")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(key) = entry["item"]
            .as_str()
            .filter(|k| k.starts_with("variable:"))
        else {
            continue;
        };
        if entry.get("fingerprint").is_some() {
            report.already += 1;
        } else {
            wanted
                .entry(entry["function"].as_str().unwrap_or(""))
                .or_default()
                .insert(key);
        }
    }
    if wanted.is_empty() && (library.is_none() || own.is_some()) {
        return Ok(Some(Pending {
            report,
            write: None,
        }));
    }
    let all_unread = |mut report: Report, why: &str| {
        report.unread = wanted
            .keys()
            .map(|f| (f.to_string(), why.to_string()))
            .collect();
        Ok(Some(Pending {
            report,
            write: None,
        }))
    };
    let app = match open(platform, firmware) {
        Ok(app) => app,
        Err(why) => return all_unread(report, &why),
    };
    // The measurement names an image by its filename; the file names it by its path.
    let image = doc["image"]["path"].as_str().unwrap_or("");
    let image = image.rsplit('/').next().unwrap_or(image);
    let mut libraries: Vec<String> = match own.or(library) {
        Some(one) => vec![one.to_string()],
        None => atlas_format::layout::libraries(&root.join("measured").join(platform)),
    };
    if own.is_none() {
        libraries.retain(|l| app.has_image(l, image));
        if libraries.is_empty() {
            if library.is_some() {
                return Ok(None);
            }
            return all_unread(
                report,
                &format!("no measured library has the image {image}"),
            );
        }
    }
    let same =
        |a: &Path| matches!((a.canonicalize(), path.canonicalize()), (Ok(a), Ok(b)) if a == b);
    let mut session_path = None;
    let mut writer = None;
    let mut found = BTreeMap::new();
    for (function, keys) in &wanted {
        let outcome = (|| {
            let at = address(function).ok_or("not an address")?;
            let mut why = Vec::new();
            for library in &libraries {
                match app.unverified_reasons(library, image, at) {
                    Ok(reasons) if reasons.address != at => {
                        return Err(format!(
                            "no function starts there: it lies in the one at {:#x}",
                            reasons.address
                        ))
                    }
                    Ok(reasons) => return Ok((library, reasons)),
                    Err(e) => why.push(e.to_string()),
                }
            }
            Err(why.join("; "))
        })();
        let (library, reasons) = match outcome {
            Ok(found) => found,
            Err(why) => {
                report.unread.push((function.to_string(), why));
                continue;
            }
        };
        let Some(file) = reasons.file.filter(|f| same(f)) else {
            let why = "the project reads another annotations file for it";
            report.unread.push((function.to_string(), why.into()));
            continue;
        };
        if let Some(key) = keys
            .iter()
            .find(|k| !reasons.in_c.contains_key(**k) && !reasons.orphans.contains(**k))
        {
            let why = format!("its reading does not hold the reason of {key}");
            report.unread.push((function.to_string(), why));
            continue;
        }
        for key in keys {
            match reasons.in_c.get(*key) {
                Some(print) => {
                    found.insert((reasons.address, key.to_string()), print.clone());
                    report.filled += 1;
                }
                None => report.orphans.push((
                    reasons.function.function.clone(),
                    function.to_string(),
                    key.to_string(),
                )),
            }
        }
        session_path = Some(file);
        writer = Some(library.clone());
    }
    let write = session_path
        .zip(writer)
        .filter(|_| !found.is_empty())
        .map(|(path, library)| Write {
            app,
            library,
            path,
            text,
            found,
        });
    Ok(Some(Pending { report, write }))
}

impl Pending {
    /// The fingerprints written, or with `dry_run` everything short of the write.
    pub fn finish(self, dry_run: bool) -> Report {
        let mut report = self.report;
        let Some(mut w) = self.write else {
            return report;
        };
        if let Err(why) = w
            .app
            .fill_fingerprints(&w.library, &w.path, &w.text, &w.found, dry_run)
        {
            report.filled = 0;
            report.not_saved = Some(why.to_string());
        }
        report
    }
}

/// The command over the project at `root`, each file's session made by `open`.
pub fn fill(root: &Path, asked: &Fill, open: &mut Open<'_>, io: &mut Io<'_>) -> i32 {
    let (mut filled, mut orphans, mut already, mut unread) = (0, 0, 0, 0);
    let (mut taken, mut bad) = (0, 0);
    let verb = if asked.dry_run {
        "would be filled"
    } else {
        "filled"
    };
    for file in files(root, asked.platform.as_deref()) {
        let report = match read(root, &file, asked.library.as_deref(), open) {
            Ok(Some(pending)) => pending.finish(asked.dry_run),
            Ok(None) => continue,
            Err(why) => {
                io.err(&format!("FAILED  {why}"));
                taken += 1;
                bad += 1;
                continue;
            }
        };
        taken += 1;
        let path = report.path.display();
        for (function, at, key) in &report.orphans {
            io.out(&format!("orphan  {path} {function} at {at}: {key}"));
        }
        for (at, why) in &report.unread {
            io.err(&format!("not read  {path} {at}: {why}"));
        }
        if let Some(why) = &report.not_saved {
            io.err(&format!("REFUSED  {why}"));
            bad += 1;
        }
        io.out(&format!(
            "{path}: {} {verb}, {} left as orphans, {} already had one, {} functions not read",
            report.filled,
            report.orphans.len(),
            report.already,
            report.unread.len()
        ));
        filled += report.filled;
        orphans += report.orphans.len();
        already += report.already;
        unread += report.unread.len();
    }
    if taken == 0 {
        io.err("REFUSED  no annotations file of the platform and library asked for");
        return 1;
    }
    io.out(&format!(
        "{filled} {verb}, {orphans} left as orphans, {already} already had one, {unread} functions \
         not read, {bad} files refused"
    ));
    i32::from(unread + bad > 0)
}

/// `fill-reading-fingerprints` over the project in the working directory.
pub fn in_project(
    asked: &Fill,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
    io: &mut Io<'_>,
) -> i32 {
    if let Some(p) = asked.platform.as_deref() {
        if !atlas_shared::platforms::is_platform(p) {
            io.err(&format!("{p} is no platform"));
            return super::USAGE;
        }
    }
    let root = Path::new(".");
    if let Err(e) = atlas_project::Project::open(root) {
        io.err(&format!("REFUSED  {e}"));
        return 1;
    }
    let mut open = |platform: &str, firmware: &str| {
        super::project::open_recorded(root, platform, firmware, locator, settings.clone())
            .map(|o| o.app)
    };
    fill(root, asked, &mut open, io)
}
