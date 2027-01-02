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
        return atlas_choices::reach::read_dir(Path::new(path));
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
        let (mut faults, unread) = faults(&inputs, report.faults.clone(), settings)?;
        if let Some(why) = unread {
            io.out(&format!(
                "{}: pending: its texts are not held to FreeBSD's pages: {why}",
                inputs.names_path
            ));
        }
        let platform = platform_of(inputs.measured.as_ref());
        let measurements: Vec<_> = inputs
            .measured
            .iter()
            .chain(inputs.older.iter().map(|(_, m)| m))
            .collect();
        let (held, unverified) = crate::reading::faults_at(
            &inputs.names,
            &measurements,
            store_of(c),
            project_of(&inputs.names_path).as_deref(),
        );
        unverified_said(&inputs.names_path, &unverified, io);
        faults.extend(held);
        // decision-25 amended 2026-12-31: which names of Sony's image a model took, not a person.
        for (model, count) in crate::error_names::taken_by_models(&inputs.names) {
            io.out(&format!(
                "{}: {count} of its error codes' names of Sony's image taken by model {model}",
                inputs.names_path
            ));
        }
        // atl-107.119: what speaks against a number by a run is no fault, and is said.
        for (_, line) in
            atlas_choices::run_numbers::left_out(&inputs.names, inputs.hardware.as_ref())
        {
            io.out(&format!("{}: {line}", inputs.names_path));
        }
        // decision-25: an error code's name in Sony's image held to the store's table.
        let tables = crate::error_names::Tables::of(store_of(c));
        let firmwares: Vec<&str> = measurements
            .iter()
            .filter_map(|m| m["image"]["firmware"].as_str())
            .collect();
        let (held, unverified) =
            crate::error_names::faults(&inputs.names, &tables, &platform, &firmwares);
        unverified_said(&inputs.names_path, &unverified, io);
        faults.extend(held);
        // decision-25 amended 2027-01-01: a name that a constant of the system gives.
        for (model, count) in crate::constant_names::taken_by_models(&inputs.names) {
            io.out(&format!(
                "{}: {count} of its constants' names of Sony's files taken by model {model}",
                inputs.names_path
            ));
        }
        let (held, unverified) =
            crate::constant_names::faults(&inputs.names, &tables, &platform, &firmwares);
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
        // atl-107.91: a library measured before under the name of its plain file is measured under
        // the native file's name now.
        (Err(e), _) => {
            let said = match measured_path.as_deref().map(beside) {
                Some((root, l)) => atlas_measure::module_cache::with_native_hint(e, &root, &l),
                None => e,
            };
            return Err(unreadable(said));
        }
        (_, Err(e)) => return Err(unreadable(e)),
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

/// The report's faults, and what the file's see_also, carried pages and texts contradict; and why
/// the pinned trees are not read, where only the texts would need them.
fn faults(
    inputs: &Inputs,
    mut faults: Vec<Fault>,
    settings: &Settings,
) -> Result<(Vec<Fault>, Option<String>), Stop> {
    let (names, names_path) = (&inputs.names, &inputs.names_path);
    // The pinned trees are read only when the file names a page or a function, or has a text long
    // enough to copy one.
    let named =
        atlas_choices::see_also::has_see_also(names) || atlas_choices::carry::has_carry(names);
    if !named && !atlas_choices::published::may_copy(names) {
        return Ok((faults, None));
    }
    let see_also = |e| {
        let why = format!("{names_path}: its see_also cannot be checked: {e}");
        (why, 1)
    };
    let page = |e| {
        let why = format!("{names_path}: its FreeBSD page cannot be checked: {e}");
        (why, 1)
    };
    let has_see_also = atlas_choices::see_also::has_see_also(names);
    let docs = match freebsd_docs(settings) {
        Ok(docs) => docs,
        Err(e) if has_see_also => return Err(see_also(e)),
        Err(e) if named => return Err(page(e)),
        Err(e) => return Ok((faults, Some(e))),
    };
    // ps4-abi decision-33: a see_also names a function the headers declare or a page in a pinned
    // FreeBSD tree.
    if has_see_also {
        let measured = inputs.measured_path.as_deref();
        faults.extend(see_also_faults(names, names_path, measured, &docs).map_err(see_also)?);
    }
    // ps4-abi decision-40: a FreeBSD page a person matched, and the sections carried, held to the pinned
    // trees and to the measurement.
    if atlas_choices::carry::has_carry(names) {
        faults.extend(carry_faults(names, inputs.measured.as_ref(), &docs).map_err(page)?);
    }
    faults.extend(copied_faults(inputs, &docs).map_err(page)?);
    Ok((faults, None))
}

/// atl-107.97: each text of the file that copies a FreeBSD page the library's functions refer to,
/// by the measurement or by a person.
fn copied_faults(
    inputs: &Inputs,
    docs: &atlas_external::freebsd_doc::Docs,
) -> Result<Vec<Fault>, String> {
    let names = &inputs.names;
    let nothing = Value::Null;
    let measured = inputs.measured.as_ref().unwrap_or(&nothing);
    let known: std::collections::BTreeMap<String, String> = match &inputs.measured {
        Some(m) => known_names(names, m)?
            .into_iter()
            .map(|(nid, k)| (nid, k.name))
            .collect(),
        None => Default::default(),
    };
    // Read only where a text and a page of section 3 share words.
    let declared = std::cell::OnceCell::new();
    let unread = std::cell::RefCell::new(None);
    let faults = atlas_choices::published::copied(
        names,
        &atlas_choices::published::Beside {
            measured,
            known: &|n| known.get(n).cloned(),
            alone: &atlas_generate::generate::measured_alone(measured, names, &known),
            declared: &|name| {
                declared
                    .get_or_init(|| {
                        declared_functions(&inputs.names_path, inputs.measured_path.as_deref())
                            .unwrap_or_else(|why| {
                                *unread.borrow_mut() = Some(why);
                                Default::default()
                            })
                    })
                    .contains(name)
            },
            kernel_errors: atlas_generate::platform::Target::of(measured).kernel_errors,
            docs,
        },
    )?;
    match unread.into_inner() {
        Some(why) => Err(why),
        None => Ok(faults),
    }
}

/// Every function the platform's headers declare, by name, read beside the names file.
fn declared_functions(
    names_path: &str,
    measured_path: Option<&str>,
) -> Result<std::collections::BTreeSet<String>, String> {
    let names_dir = Path::new(names_path)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let measured_dir = measured_path.map_or_else(|| "measured".into(), |m| beside(m).0);
    atlas_generate::manuals::declared_beside(
        &names_dir,
        &measured_dir,
        Path::new("external/ps4libdoc"),
        None,
    )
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
    let measured = match read_json(&measured_path).and_then(|m| annotation_measured(&doc, &m)) {
        Ok(m) => m,
        Err(e) => {
            io.err(&e);
            return 1;
        }
    };
    let mut report = crate::global_index::report_from(&doc, &measured, store_of(c));
    let (held, unverified) =
        crate::reading::faults_at(&doc, &[&measured], store_of(c), project_of(path).as_deref());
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
        let text = std::fs::read_to_string(path).ok()?;
        let doc = atlas_choices::annotations::read(&text).ok()?;
        let fw_dir = path.parent()?;
        let firmware = fw_dir.file_name()?.to_str()?.to_string();
        let platform_dir = fw_dir.parent()?;
        let platform = platform_dir.file_name()?.to_str()?.to_string();
        let root = platform_dir.parent()?.parent()?.to_path_buf();
        let library = annotation_library(&root, &platform, &firmware, &doc).ok()?;
        Some((root, platform, firmware, library))
    };
    let (root, platform, firmware, library) = parts().ok_or_else(|| {
        "not annotations/<platform>/<firmware>/<library or image filename>.yaml: name its measurement's directory"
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

/// Image-owned annotations find their libraries by their exact image header, not their filename.
/// Legacy base documents continue to name their library explicitly.
pub(crate) fn annotation_library(
    root: &Path,
    platform: &str,
    firmware: &str,
    doc: &Map<String, Value>,
) -> Result<String, String> {
    annotation_libraries(root, platform, firmware, doc)?
        .into_iter()
        .next()
        .ok_or_else(|| "annotations have no measured library".into())
}

/// Every library measured in an image-owned document's exact path and digest.
pub(crate) fn annotation_libraries(
    root: &Path,
    platform: &str,
    firmware: &str,
    doc: &Map<String, Value>,
) -> Result<Vec<String>, String> {
    if let Some(library) = doc.get("library").and_then(Value::as_str) {
        return Ok(vec![library.into()]);
    }
    let base = atlas_format::layout::root(&root.join("measured"), platform);
    let mut libraries = std::collections::BTreeSet::new();
    for dir in [base.clone(), base.join("firmware").join(firmware)] {
        for library in atlas_format::layout::libraries(&dir) {
            if atlas_format::layout::read(&dir, &library)
                .ok()
                .is_some_and(|m| {
                    m["image"]["firmware"].as_str() == Some(firmware)
                        && annotation_measured(doc, &m).is_ok()
                })
            {
                libraries.insert(library);
            }
        }
    }
    if libraries.is_empty() {
        Err("annotations name no measured image with that path and sha256".into())
    } else {
        Ok(libraries.into_iter().collect())
    }
}

/// Each `see_also` of `names` (read from `names_path`) that names neither a function the headers
/// declare nor a page in a pinned FreeBSD tree (ps4-abi decision-33).
fn see_also_faults(
    names: &Map<String, Value>,
    names_path: &str,
    measured_path: Option<&str>,
    docs: &atlas_external::freebsd_doc::Docs,
) -> Result<Vec<Fault>, String> {
    let declared = declared_functions(names_path, measured_path)?;
    Ok(atlas_choices::see_also::see_also_faults(
        names,
        &|n| declared.contains(n),
        docs,
    ))
}

/// The pinned FreeBSD trees, a page read as its tree has it.
fn freebsd_docs(settings: &Settings) -> Result<atlas_external::freebsd_doc::Docs, String> {
    let mut docs = atlas_external::freebsd_doc::Docs::load(
        &settings.trees,
        Path::new(atlas_external::freebsd_doc::DIR),
    )?;
    docs.live = true;
    Ok(docs)
}

/// The names ps4libdoc gives the exports of the library `names` is of, measured as `measured`.
fn known_names(
    names: &Map<String, Value>,
    measured: &Value,
) -> Result<std::collections::BTreeMap<String, atlas_external::known::Known>, String> {
    let library = names["library"].as_str().unwrap_or_default();
    atlas_external::known::known_names_of(library, measured, Path::new("external/ps4libdoc"))
}

/// ps4-abi decision-40's refusals of `names`, measured as `measured`: the pinned trees read as they are,
/// ps4libdoc's names beside.
fn carry_faults(
    names: &Map<String, Value>,
    measured: Option<&Value>,
    docs: &atlas_external::freebsd_doc::Docs,
) -> Result<Vec<Fault>, String> {
    let measured = measured.ok_or("a carry is checked against a <measured.json>")?;
    let known = known_names(names, measured)?;
    Ok(atlas_choices::carry::faults(
        names,
        measured,
        &|n| known.get(n).map(|k| k.name.clone()),
        docs,
    ))
}

/// The project that the file `path` is of: the directory that holds its names/ or annotations/ beside
/// a measured/, wherever `check` runs, also inside that directory (atl-107.120), else the one it
/// runs in.
fn project_of(path: &str) -> Option<PathBuf> {
    let of = |p: &Path| {
        p.file_name()
            .is_some_and(|n| n == "names" || n == "annotations")
    };
    std::path::absolute(path)
        .unwrap_or_else(|_| path.into())
        .ancestors()
        .filter(|p| of(p))
        .filter_map(Path::parent)
        .find(|root| root.join("measured").is_dir())
        .map(Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok())
}

/// The root a measurement's directory is in and its library, from `<root>/<lib>/`.
fn beside(measured: &str) -> (PathBuf, String) {
    let path = Path::new(measured);
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map_or_else(|| ".".into(), Path::to_path_buf);
    // The whole name: a library's own may have a dot (libSceMsgDialog.native).
    let library = path
        .file_name()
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

// Preserve the CLI helper for callers; every gate runs the shared evidence path.
pub use crate::reading::corpus_faults;

/// What is not verified, said pending, as what an older version differs in is: exit 0.
fn unverified_said(path: &str, unverified: &[Fault], io: &mut Io<'_>) {
    for u in unverified {
        io.out(&format!(
            "{path}:{}: pending: {}: {}",
            u.at, u.code, u.message
        ));
    }
}

/// Select the annotation header's image through the same complete measurement view as edits.
/// A foreign digest remains a contradiction against the base; never guess an image.
pub(crate) fn annotation_measured(
    doc: &serde_json::Map<String, Value>,
    measured: &Value,
) -> Result<Value, String> {
    let sha = doc.get("image").and_then(|i| i["sha256"].as_str());
    let path = doc.get("image").and_then(|i| i["path"].as_str());
    let base = crate::code::record_image(measured, &Value::Null);
    let matches = |image: &Value| {
        image["sha256"].as_str().is_some()
            && image["sha256"].as_str() == sha
            && image["source_path"].as_str().is_some()
            && image["source_path"].as_str() == path
    };
    let name = if matches(&measured["image"]) {
        base
    } else {
        measured["other_images"]
            .as_object()
            .into_iter()
            .flatten()
            .find(|(_, image)| matches(image))
            .map(|(name, _)| name.as_str())
            .ok_or("annotations name no measured image with that path and sha256")?
    };
    crate::code::measured_image(measured, name).map(|view| view.into_owned())
}
