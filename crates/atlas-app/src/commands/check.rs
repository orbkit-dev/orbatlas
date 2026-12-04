// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `check`: a names file held to the measurements it names (ps4-abi's `check`, carried from its
//! probe-cli at f6c51e4), or an annotations file to the measurement of the image it names
//! (ps4-abi decision-38). 0 consistent, 1 a contradiction or an unreadable file, 2 usage. The paths the
//! check reads beside the files (external/ps4libdoc, external/freebsd-man) are the working
//! directory's, as ps4-abi's were; the pinned trees are the settings'.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use atlas_choices::names::{self, Fault};

use super::Io;
use crate::settings::Settings;

/// What `check` was asked.
#[derive(Debug, Clone, Default)]
pub struct Check {
    /// The names file (or an annotations file) and, optionally, the measured file.
    pub positional: Vec<String>,
    pub hardware: Option<String>,
    pub corpora: Vec<String>,
    pub no_corpora: bool,
    pub no_hardware: bool,
    pub older: Vec<String>,
    /// ATL-84: the store a source read in a caller corpus is held to (atlas-cli's `--store`, else
    /// the one the process locates); none, or `no_store`, holds it to nothing and says so.
    pub store: Option<PathBuf>,
    pub no_store: bool,
}

/// The exit code of a usage error; its text is written to `err`, and the caller adds its usage.
pub const USAGE: i32 = 2;

/// A measurement's directory assembled (decision-26), or a console's file read.
fn read_json(path: &str) -> Result<Value, String> {
    if Path::new(path).is_dir() {
        return atlas_format::layout::read_any(Path::new(path));
    }
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        .map_err(|e| format!("{path}: {e}"))
}

fn read_names(path: &str) -> Result<Map<String, Value>, String> {
    std::fs::read_to_string(path)
        .map_err(|e| format!(": {e}"))
        .and_then(|text| names::read(&text).map_err(|e| e.to_string()))
        .map_err(|e| format!("{path}{e}"))
}

/// A refusal of `check` before anything is checked: what is said, and the exit code.
type Stop = (String, i32);

/// What `check` reads: the names file, the measurements it is held to, and how they are named.
struct Inputs {
    names_path: String,
    measured_path: Option<String>,
    names: Map<String, Value>,
    measured: Option<Value>,
    hardware: Option<Value>,
    corpora: Vec<Value>,
    older: Vec<(String, Value)>,
    /// The measurements' paths, as the verdict names them.
    against: String,
}

/// `check`, as ps4-abi's `check` ran it.
pub fn check(c: &Check, settings: &Settings, io: &mut Io<'_>) -> i32 {
    // ps4-abi decision-38: an annotations file is held to the measurement of the image it names.
    if let Some(first) = c.positional.first() {
        let annotations = |l: &str| {
            l.strip_prefix("schema: \"")
                .and_then(|s| s.strip_suffix('"'))
                .is_some_and(|s| {
                    atlas_format::schema::accepts(s, atlas_choices::annotations::SCHEMA)
                })
        };
        if std::fs::read_to_string(first).is_ok_and(|t| t.lines().any(annotations)) {
            return check_annotations(first, c.positional.get(1).map(String::as_str), c, io);
        }
    }
    let checked = read_inputs(c).and_then(|inputs| {
        let report = report(&inputs, settings);
        for d in &report.differs {
            io.out(&format!(
                "{}:{}: pending: {}: {}",
                inputs.names_path, d.at, d.code, d.message
            ));
        }
        let mut faults = faults(&inputs, report.faults.clone(), settings)?;
        let platform = platform_of(inputs.measured.as_ref());
        let (held, unverified) = corpus_faults(&inputs.names, store_of(c), &platform);
        unverified_said(&inputs.names_path, &unverified, io);
        faults.extend(held);
        let measurements: Vec<_> = inputs
            .measured
            .iter()
            .chain(inputs.older.iter().map(|(_, m)| m))
            .collect();
        let (held, unverified) = crate::reading::faults_at(
            &inputs.names,
            &measurements,
            store_of(c),
            std::env::current_dir().ok().as_deref(),
        );
        unverified_said(&inputs.names_path, &unverified, io);
        faults.extend(held);
        // decision-25: an error code's name in Sony's image held to the store's table.
        let tables = crate::error_names::Tables::of(store_of(c));
        let (held, unverified) = crate::error_names::faults(
            &inputs.names,
            &tables,
            &platform,
            &inputs
                .measured
                .iter()
                .chain(inputs.older.iter().map(|(_, m)| m))
                .filter_map(|m| m["image"]["firmware"].as_str())
                .collect::<Vec<_>>(),
        );
        unverified_said(&inputs.names_path, &unverified, io);
        faults.extend(held);
        Ok((inputs, report, faults))
    });
    match checked {
        Ok((inputs, report, faults)) => said(&inputs, &report, &faults, io),
        Err((why, code)) => {
            io.err(&why);
            code
        }
    }
}

/// The files `c` names, and those beside the measured file it leaves to be found, read.
fn read_inputs(c: &Check) -> Result<Inputs, Stop> {
    let mut hardware_path = c.hardware.clone();
    let mut corpus_paths = c.corpora.clone();
    let (names_path, measured_path) = match c.positional.as_slice() {
        [n] if hardware_path.is_some() => (n.clone(), None),
        [n, m] => (n.clone(), Some(m.clone())),
        _ => {
            return Err((
                "check needs <measured/<platform>/<lib>/>, --hardware, or both".into(),
                USAGE,
            ))
        }
    };
    // ps4-abi ABI-128: what generate and the workbench read beside the measured file, read here too unless
    // named or left out, so the three cannot disagree.
    if let Some(m) = measured_path.as_deref() {
        let (dir, library) = beside(m);
        if hardware_path.is_none() && !c.no_hardware {
            let path = dir.join("hardware").join(format!("{library}.json"));
            hardware_path = path.is_file().then(|| path.display().to_string());
        }
        if corpus_paths.is_empty() && !c.no_corpora {
            corpus_paths = corpora_beside(&dir, &library);
        }
    }
    let unreadable = |e: String| (e, 1);
    let names = read_names(&names_path).map_err(unreadable)?;
    let (measured, hardware) = match (
        measured_path.as_deref().map(read_json).transpose(),
        hardware_path.as_deref().map(read_json).transpose(),
    ) {
        (Ok(m), Ok(h)) => (m, h),
        (Err(e), _) | (_, Err(e)) => return Err(unreadable(e)),
    };
    let against = [measured_path.as_deref(), hardware_path.as_deref()]
        .into_iter()
        .flatten()
        .chain(corpus_paths.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" and ");
    let corpora = corpus_paths
        .iter()
        .map(|p| read_json(p))
        .collect::<Result<Vec<_>, _>>()
        .map_err(unreadable)?;
    // ps4-abi decision-29 §2: an older root's measurement of the library, each by its image's firmware.
    let mut older = Vec::new();
    for path in &c.older {
        let doc = read_json(path).map_err(unreadable)?;
        let fw = doc["image"]["firmware"].as_str().unwrap_or("?").to_string();
        older.push((fw, doc));
    }
    Ok(Inputs {
        names_path,
        measured_path,
        names,
        measured,
        hardware,
        corpora,
        older,
        against,
    })
}

/// The check's report over `inputs`, a file of either platform. ATL-70 (decision-20, a take is a
/// copy): a PS5 file is checked as it is, an entry taken from PS4 (`from: "ps4"`) filled from
/// nothing; ps4-abi decision-29 §2b's reading of the PS4 entry is gone.
fn report(inputs: &Inputs, settings: &Settings) -> names::Report {
    let pinned = settings.pinned();
    let families = atlas_choices::names::FamiliesOf(pinned.headers());
    let readiness = atlas_generate::progress::Checklist {
        families: &families,
    };
    atlas_choices::scopes::report_versions(
        &inputs.names,
        inputs.measured.as_ref(),
        inputs.hardware.as_ref(),
        &inputs.corpora,
        &inputs.older,
        pinned.headers(),
        &readiness,
    )
}

/// The report's faults, and what the file's see_also and carried pages contradict.
fn faults(
    inputs: &Inputs,
    mut faults: Vec<Fault>,
    settings: &Settings,
) -> Result<Vec<Fault>, Stop> {
    let (names, names_path) = (&inputs.names, &inputs.names_path);
    // ps4-abi decision-33: a see_also names a function the headers declare or a page in a pinned FreeBSD
    // tree; both are read only when the file has one.
    if atlas_choices::see_also::has_see_also(names) {
        let found = see_also_faults(names, names_path, inputs.measured_path.as_deref(), settings)
            .map_err(|e| {
            (
                format!("{names_path}: its see_also cannot be checked: {e}"),
                1,
            )
        })?;
        faults.extend(found);
    }
    // ps4-abi decision-40: a FreeBSD page a person matched, and the sections carried, held to the pinned
    // trees and to the measurement; read only when the file names one.
    if atlas_choices::carry::has_carry(names) {
        let found = carry_faults(names, inputs.measured.as_ref(), settings).map_err(|e| {
            (
                format!("{names_path}: its FreeBSD page cannot be checked: {e}"),
                1,
            )
        })?;
        faults.extend(found);
    }
    Ok(faults)
}

/// The verdict written: every contradiction, what waits, and the exit code.
fn said(inputs: &Inputs, report: &names::Report, faults: &[Fault], io: &mut Io<'_>) -> i32 {
    let (names_path, against) = (&inputs.names_path, &inputs.against);
    for f in faults {
        io.err(&format!("{names_path}:{}: {}: {}", f.at, f.code, f.message));
    }
    // ps4-abi ABI-97, option D: waiting for exact arity is not a contradiction. Listed, and exit 0.
    for p in &report.pending {
        io.out(&format!(
            "{names_path}:{}: pending: waiting for exact arity: {}: {}",
            p.at, p.code, p.message
        ));
    }
    // ps4-abi ABI-104: marked ready while elements are missing is the person's call. Listed, and exit 0.
    for m in &report.missing {
        io.out(&format!("{names_path}:{}: {}: {}", m.at, m.code, m.message));
    }
    if faults.is_empty() {
        let pending = report.pending.len();
        if pending > 0 {
            io.out(&format!(
                "{names_path}: consistent with {against}; {pending} bound(s) pending, declared \
                 sceFoo() until measured"
            ));
        } else {
            io.out(&format!("{names_path}: consistent with {against}"));
        }
        0
    } else {
        io.err(&format!("{} contradiction(s) with {against}", faults.len()));
        1
    }
}

/// `check annotations/<platform>/<firmware>/<lib>.yaml [<measured.json>]` (ps4-abi decision-38).
fn check_annotations(path: &str, measured: Option<&str>, c: &Check, io: &mut Io<'_>) -> i32 {
    let doc = match std::fs::read_to_string(path)
        .map_err(|e| format!(": {e}"))
        .and_then(|t| atlas_choices::annotations::read(&t).map_err(|e| e.to_string()))
    {
        Ok(doc) => doc,
        Err(e) => {
            io.err(&format!("{path}{e}"));
            return 1;
        }
    };
    let measured_path = match measured {
        Some(m) => m.to_string(),
        None => match measured_of_annotations(Path::new(path)) {
            Ok(m) => m.display().to_string(),
            Err(e) => {
                io.err(&format!("{path}: {e}"));
                return 1;
            }
        },
    };
    let measured = match read_json(&measured_path) {
        Ok(m) => m,
        Err(e) => {
            io.err(&e);
            return 1;
        }
    };
    let mut report = atlas_choices::annotations::check(&doc, Some(&measured));
    let (held, unverified) = corpus_faults(&doc, store_of(c), &platform_of(Some(&measured)));
    report.faults.extend(held);
    unverified_said(path, &unverified, io);
    let (held, unverified) = crate::reading::faults_at(
        &doc,
        &[&measured],
        store_of(c),
        std::env::current_dir().ok().as_deref(),
    );
    report.faults.extend(held);
    unverified_said(path, &unverified, io);
    for w in &report.pending {
        io.out(&format!(
            "{path}:{}: pending: {}: {}",
            w.at, w.code, w.message
        ));
    }
    for f in &report.faults {
        io.err(&format!("{path}:{}: {}: {}", f.at, f.code, f.message));
    }
    if report.faults.is_empty() {
        io.out(&format!("{path}: consistent with {measured_path}"));
        0
    } else {
        io.err(&format!(
            "{} contradiction(s) with {measured_path}",
            report.faults.len()
        ));
        1
    }
}

/// The measurement of the image `annotations/<platform>/<firmware>/<lib>.yaml` is for: the
/// platform's reference root where its image is of that firmware, else its root at that firmware
/// (ps4-abi decision-29 §1).
pub(crate) fn measured_of_annotations(path: &Path) -> Result<PathBuf, String> {
    let parts = || -> Option<(PathBuf, String, String, String)> {
        let library = path.file_stem()?.to_str()?.to_string();
        let fw_dir = path.parent()?;
        let firmware = fw_dir.file_name()?.to_str()?.to_string();
        let platform_dir = fw_dir.parent()?;
        let platform = platform_dir.file_name()?.to_str()?.to_string();
        let root = platform_dir.parent()?.parent()?.to_path_buf();
        Some((root, platform, firmware, library))
    };
    let (root, platform, firmware, library) = parts().ok_or_else(|| {
        "not annotations/<platform>/<firmware>/<library>.yaml: name its measurement's directory"
            .to_string()
    })?;
    let base = atlas_format::layout::root(&root.join("measured"), &platform);
    for candidate in [
        base.join(&library),
        base.join("firmware").join(&firmware).join(&library),
    ] {
        let fw = std::fs::read_to_string(atlas_format::layout::file(&candidate, "core"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|m| m["image"]["firmware"].as_str().map(str::to_string));
        if fw.as_deref() == Some(firmware.as_str()) {
            return Ok(candidate);
        }
    }
    Err(format!(
        "no measurement of {library} at {platform} {firmware} beside it: the image it names cannot \
         be held to anything"
    ))
}

/// Each `see_also` of `names` (read from `names_path`) that names neither a function the headers
/// declare nor a page in a pinned FreeBSD tree (ps4-abi decision-33).
fn see_also_faults(
    names: &Map<String, Value>,
    names_path: &str,
    measured_path: Option<&str>,
    settings: &Settings,
) -> Result<Vec<Fault>, String> {
    let names_dir = Path::new(names_path)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let measured_dir = measured_path.map_or_else(|| "measured".into(), |m| beside(m).0);
    let docs = atlas_external::freebsd_doc::Docs::load(
        &settings.trees,
        Path::new(atlas_external::freebsd_doc::DIR),
    )?;
    let declared = atlas_generate::manuals::declared_beside(
        &names_dir,
        &measured_dir,
        Path::new("external/ps4libdoc"),
        None,
    )?;
    Ok(atlas_choices::see_also::see_also_faults(
        names,
        &|n| declared.contains(n),
        &docs,
    ))
}

/// ps4-abi decision-40's refusals of `names`, measured as `measured`: the pinned trees read as they are,
/// ps4libdoc's names beside.
fn carry_faults(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    settings: &Settings,
) -> Result<Vec<Fault>, String> {
    let measured = measured.ok_or("a carry is checked against a <measured.json>")?;
    let mut docs = atlas_external::freebsd_doc::Docs::load(
        &settings.trees,
        Path::new(atlas_external::freebsd_doc::DIR),
    )?;
    docs.live = true;
    let library = names["library"].as_str().unwrap_or_default();
    let known = atlas_external::ps4libdoc::known_names_of(
        library,
        measured,
        Path::new("external/ps4libdoc"),
    )?;
    Ok(atlas_choices::carry::faults(
        names,
        measured,
        &|n| known.get(n).map(|k| k.name.clone()),
        &docs,
    ))
}

/// The root a measurement's directory is in and its library, from `<root>/<lib>/`.
fn beside(measured: &str) -> (PathBuf, String) {
    let path = Path::new(measured);
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map_or_else(|| ".".into(), Path::to_path_buf);
    let library = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    (dir, library)
}

/// Every `<dir>/callers/<id>/<library>/`, in order.
fn corpora_beside(dir: &Path, library: &str) -> Vec<String> {
    atlas_format::layout::corpora_of(dir, library)
        .iter()
        .map(|id| {
            atlas_format::layout::corpus_dir(dir, id, library)
                .display()
                .to_string()
        })
        .collect()
}

/// The store `c` holds a corpus source to: none where it is left out.
fn store_of(c: &Check) -> Option<&Path> {
    c.store.as_deref().filter(|_| !c.no_store)
}

/// The platform of the measurement, as the store files its corpora (`<store>/<platform>/callers`).
fn platform_of(measured: Option<&Value>) -> String {
    measured
        .and_then(|m| m["image"]["platform"].as_str())
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
        .to_string()
}

/// ATL-84: every source of `doc` read in a caller corpus held to the store at `store`
/// ([`crate::corpus_source`]): what it refuses (`unknown-corpus`, `image-not-in-corpus`,
/// `address-not-in-code`), and what is not verified (`corpus-source-not-verified`), every one of
/// them where no store is read: never passed unsaid, never refused for want of a store.
pub fn corpus_faults(
    doc: &Map<String, Value>,
    store: Option<&Path>,
    platform: &str,
) -> (Vec<Fault>, Vec<Fault>) {
    use crate::corpus_source::{Corpora, Verdict};
    let cited = crate::reading::cited(doc);
    let (mut faults, mut unverified) = (Vec::new(), Vec::new());
    let mut corpora = store.map(|s| Corpora::of(s, platform));
    for c in cited {
        let Some(corpus) = c.source["corpus"].as_str() else {
            continue;
        };
        let kind = c.source["kind"].as_str().unwrap_or("");
        if !names::CORPUS_KINDS.contains(&kind) {
            continue;
        }
        let image = c.source["image"].as_str().unwrap_or("");
        let address = c.source["at"].as_str().and_then(crate::reading::at);
        let place = format!("{} {} {}", corpus, image, address_words(address));
        let verdict = match corpora.as_mut() {
            Some(read) if kind == "reading" => read.reading_about(corpus, image, c.source, c.about),
            Some(read) => read.verify(corpus, image, address),
            None => Verdict::Unverified(
                "no store is read (--store, ORBATLAS_STORE or the configuration's store), and a \
                 source in a caller corpus is held to the store's corpora"
                    .into(),
            ),
        };
        match verdict {
            Verdict::Holds => {}
            Verdict::Refused { code, why, .. } => faults.push(Fault {
                arguments: None,
                at: c.place,
                code,
                message: why,
            }),
            Verdict::Unverified(why) => unverified.push(Fault {
                arguments: None,
                at: c.place,
                code: names::CORPUS_NOT_VERIFIED,
                message: format!("{place}: not verified: {why}"),
            }),
        }
    }
    (faults, unverified)
}

fn address_words(at: Option<u64>) -> String {
    at.map_or_else(|| "?".to_string(), |a| format!("{a:#x}"))
}

/// What is not verified, said pending, as what an older version differs in is: exit 0.
fn unverified_said(path: &str, unverified: &[Fault], io: &mut Io<'_>) {
    for u in unverified {
        io.out(&format!(
            "{path}:{}: pending: {}: {}",
            u.at, u.code, u.message
        ));
    }
}
