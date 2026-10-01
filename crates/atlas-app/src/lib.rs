// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The Atlas trait implemented over the domain crates: the editing model, revisions, one path for
//! every edit. Carried from ps4-abi's abi-session (ATL-5.10): what a naming front end edits, a names
//! document beside the measurement it names, the evidence for every row, and the one save;
//! [`workbench::Workbench`] holds every view of it a front end shows.
//!
//! ⚠ The measurement is held as a `Value` this type never hands out mutably, and the only file this
//! crate writes is a [`NamesPath`], which cannot be built for anything under `measured/`. decision-1:
//! a hand-edited measurement is indistinguishable from a guess.
//!
//! ⚠ It holds no rule of its own: an edit is refused by the code the check runs
//! (`atlas_choices::names::document_faults`, `see_also_fault`), and a save by check's whole report
//! ([`Session::check_faults`]).

#![forbid(unsafe_code)]

pub mod annotations;
pub mod api;
pub mod carry;
pub mod cite;
pub mod code;
pub mod commands;
pub mod compare;
pub mod constants;
pub mod domain;
pub mod findings;
pub mod generator;
pub mod globals;
pub mod history;
pub mod launch;
pub mod layouts;
pub mod marks;
pub mod settings;
pub mod source_form;
pub mod steps;
#[cfg(feature = "tiny")]
pub mod tiny;
pub mod unsaved;
pub mod versions;
pub mod workbench;
pub mod xrefs;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use atlas_choices::names::{self, Fault};
use serde_json::{json, Map, Value};

use crate::settings::Tools;

/// A path this crate may write: a `.yaml` file directly inside a directory called `names`, or inside
/// another platform's directory in it (`names/ps5/`, decision-29 §2b), with no `measured` anywhere
/// in it. The only way to reach [`Session::save`]'s write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamesPath(PathBuf);

impl NamesPath {
    pub fn new(path: impl Into<PathBuf>) -> Result<NamesPath, String> {
        let path: PathBuf = path.into();
        let dir = path.parent();
        let named = |p: Option<&Path>, n: &str| p.and_then(Path::file_name).is_some_and(|d| d == n);
        let platform = dir.and_then(Path::file_name).is_some_and(|d| {
            d != atlas_shared::measured::DEFAULT_PLATFORM
                && d.to_str().is_some_and(atlas_shared::roots::is_platform)
        });
        let in_names =
            named(dir, "names") || (platform && named(dir.and_then(Path::parent), "names"));
        let yaml = path.extension().is_some_and(|e| e == "yaml");
        let measured = path
            .components()
            .any(|c| matches!(c, Component::Normal(n) if n == "measured"));
        if !in_names || !yaml || measured {
            return Err(format!(
                "{} is not a names file: this tool writes names/<lib>.yaml and nothing else \
                 (decision-1)",
                path.display()
            ));
        }
        Ok(NamesPath(path))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// Why an edit was not made. Shown to the person, never swallowed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Refusal(pub String);

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The bounds `record` (a measured function's) gives the count `key` (`arity`, `float_arity`,
/// `stack_arity`), typed (decision-8); none where it measured neither.
fn bounds(record: &Value, key: &str) -> atlas_format::measured::Bounds {
    atlas_format::measured::read(&record[key]).unwrap_or_default()
}

fn refuse<T>(msg: impl Into<String>) -> Result<T, Refusal> {
    Err(Refusal(msg.into()))
}

/// Why a file was not saved: changed on disk since it was read, which the person may confirm
/// overwriting (ABI-98), or refused for any other reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRefusal {
    /// `shown` changed on disk since it was read ([`CHANGED_ON_DISK`]).
    ChangedOnDisk {
        shown: String,
    },
    Refused(Refusal),
}

impl fmt::Display for SaveRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveRefusal::ChangedOnDisk { shown } => {
                write!(f, "not saved {shown}: {CHANGED_ON_DISK}")
            }
            SaveRefusal::Refused(r) => r.fmt(f),
        }
    }
}

impl From<Refusal> for SaveRefusal {
    fn from(r: Refusal) -> SaveRefusal {
        SaveRefusal::Refused(r)
    }
}

impl From<SaveRefusal> for Refusal {
    fn from(r: SaveRefusal) -> Refusal {
        match r {
            SaveRefusal::Refused(r) => r,
            changed => Refusal(changed.to_string()),
        }
    }
}

/// Why FreeBSD proposes no layout for a measured key (decision-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutRefusal {
    /// The key is no measured layout of an argument.
    NotAnArgument(String),
    /// No FreeBSD prototype that agrees with the measurement types the argument.
    NoPrototype,
    /// The session was given no pinned FreeBSD headers.
    NotPinned,
    /// Every pinned tree's structure disagrees with the measurement, each way listed.
    Disagrees(Vec<String>),
}

impl fmt::Display for LayoutRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayoutRefusal::NotAnArgument(key) => {
                write!(f, "{key} is no measured layout of an argument")
            }
            LayoutRefusal::NoPrototype => f.write_str(
                "no FreeBSD prototype that agrees with the measurement gives this argument a type",
            ),
            LayoutRefusal::NotPinned => f.write_str("no pinned FreeBSD headers loaded"),
            LayoutRefusal::Disagrees(why) => write!(
                f,
                "no FreeBSD structure agrees with the measurement: {}",
                why.join("; ")
            ),
        }
    }
}

impl From<LayoutRefusal> for Refusal {
    fn from(r: LayoutRefusal) -> Refusal {
        Refusal(r.to_string())
    }
}

/// One exported function of the measured library, named or not.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FunctionRow {
    pub nid: String,
    pub address: String,
    pub name: Option<String>,
}

/// One measured layout, and the structure bound to it if any. An opaque structure bound to no
/// measured key has `key` empty.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StructureRow {
    pub key: String,
    pub name: Option<String>,
    pub extent: Option<u64>,
    pub opaque: bool,
}

/// Which part of a parameter or field an edit sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Name,
    Type,
    Offset,
}

/// An entry of the names file a source is written on (decision-18): the function or structure the
/// selection names, or one of its parameters or fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sourced {
    Function,
    Param(usize),
    Structure,
    Field(usize),
    /// The function's chosen arity, whose sources live inside `arity` (decision-39).
    Arity,
}

/// What the arity step offers (decision-39, [`Session::arity_choice`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArityChoice {
    /// The values a person may choose: the measured floor to ceiling, 0 or 6 where one is missing.
    pub values: Vec<u64>,
    /// `floor 2 .. ceiling 3`.
    pub bounds: String,
    /// The number the measurement fixes on its own, where it does (decision-14).
    pub exact: Option<u64>,
    /// Why the measurement does not fix it, where it does not.
    pub open: Option<String>,
    /// The value names/ gives; its sources as serve labels them (ABI-136.16), each part they back
    /// with its source, and `["arity"]` where a chosen value has none.
    pub chosen: Option<u64>,
    pub cited: Vec<crate::cite::Cited>,
    pub sourced: std::collections::BTreeMap<String, crate::cite::Cited>,
    pub unsourced: Vec<String>,
    /// Whether the chosen value settles the list: in the bounds, with a source.
    pub settled: bool,
}

/// The values [`names::arity_choices`] gives, as a person reads them: `2, 3`.
fn arity_offer(record: &Value) -> String {
    names::arity_choices(record)
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `source` added to `entry`, and every older source's claim on the parts it backs dropped: one part,
/// one source, the latest.
fn put_source(entry: &mut Map<String, Value>, source: Value) {
    let parts: Vec<Value> = source["for"].as_array().cloned().unwrap_or_default();
    unsource(entry, &parts);
    if let Some(list) = entry
        .entry("sources")
        .or_insert_with(|| json!([]))
        .as_array_mut()
    {
        list.push(source);
    }
}

/// Every source's claim on `parts` dropped, and a source left backing nothing removed: what a
/// changed name or type does to the sources of the old one.
fn unsource(entry: &mut Map<String, Value>, parts: &[Value]) {
    if let Some(list) = entry.get_mut("sources").and_then(Value::as_array_mut) {
        for s in list.iter_mut() {
            if let Some(f) = s.get_mut("for").and_then(Value::as_array_mut) {
                f.retain(|p| !parts.contains(p));
            }
        }
        list.retain(|s| s["for"].as_array().is_some_and(|f| !f.is_empty()));
        if list.is_empty() {
            entry.remove("sources");
        }
    }
}

/// One library of the session (doc-5 §3.6): its measurement, its names document and where it is
/// written, its export names and its hints. Each is held to its own measurement.
struct Library {
    /// The measurement as `generate::measured_for` lays it over, or as handed in.
    measured: Value,
    /// The image's measurement as read, before any corpus or console run is laid over it, and the
    /// console's: what check reads, as `ps4-abi check` reads them (ABI-111). As handed in, the
    /// measurement and no console.
    image: Value,
    hardware: Option<Value>,
    names: Map<String, Value>,
    preamble: String,
    /// The comments in the body of the file, put back where they were on save (ABI-98).
    comments: names::Comments,
    path: NamesPath,
    /// The file as it was when read or last written, `None` where there was none: a save refuses to
    /// overwrite a file that no longer is this (ABI-98).
    on_disk: Option<String>,
    /// The file as the last save refused over a change on disk found it: what `Y` confirms
    /// overwriting, and nothing else (ABI-111).
    reported: Option<Option<String>>,
    dirty: bool,
    /// Function names from ps4libdoc, each already checked against its NID (decision-8).
    known: std::collections::BTreeMap<String, atlas_external::ps4libdoc::Known>,
    /// `ps4-abi hints` output for this library (ABI-42): per NID, the strings naming it and the
    /// parameter names its callers' log strings tie to a position.
    hints: Value,
    /// Changes with every edit, and is never the same in two libraries: what a drawing's cache is
    /// keyed on (ABI-67).
    revision: u64,
    /// Every caller corpus of the library as read, and what a console run holds per layout: the
    /// progress model's inputs beyond the overlaid measurement (ABI-105).
    corpora: Vec<Value>,
    console: std::collections::BTreeMap<String, Option<String>>,
    /// The platform's firmwares that hold a root, oldest first; the last is the declared version,
    /// whose measurement is `measured` (decision-29 §0, §3). Empty for a library handed in, which is
    /// its own reference.
    firmwares: Vec<String>,
    /// Each older root's measurement of the library as the generator reads it, oldest first.
    older: Vec<(String, Value)>,
    /// The platform, and the firmware of its reference root, which a launch selects.
    platform: String,
    reference: String,
    /// Each image's annotations file (decision-38), where the session was given the directory.
    annotations: Vec<annotations::File>,
}

/// One library's edits whole ([`Session::edits`]): its names document, its annotations, whether
/// they are unsaved.
#[derive(Clone)]
pub struct Edits {
    library: String,
    names: Map<String, Value>,
    annotations: Vec<annotations::File>,
    dirty: bool,
}

impl Edits {
    pub fn library(&self) -> &str {
        &self.library
    }
}

/// The document a names file that does not exist yet starts as.
fn empty_names(library: &str) -> Map<String, Value> {
    let mut doc = Map::new();
    doc.insert("schema".into(), json!(names::SCHEMA));
    doc.insert("library".into(), json!(library));
    doc.insert("functions".into(), json!([]));
    doc.insert("structures".into(), json!([]));
    doc
}

/// A revision no library has had.
fn next_revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Library {
    /// An edit: unsaved, and a new revision.
    fn touch(&mut self) {
        self.dirty = true;
        self.revision = next_revision();
    }

    /// `names_text` of `None` starts an empty document.
    fn new(path: NamesPath, measured: Value, names_text: Option<&str>) -> Result<Library, String> {
        let library = measured["library"].as_str().unwrap_or("").to_string();
        // ABI-98: a names file is its library's, by its path and by what it says, before any edit.
        let stem = path.as_path().file_stem().and_then(|s| s.to_str());
        if library.is_empty() || stem != Some(library.as_str()) {
            return Err(format!(
                "{} is not the names file of {library:?}, whose names are names/{library}.yaml",
                path.as_path().display()
            ));
        }
        let ((names, comments), preamble) = match names_text {
            Some(text) => (
                names::read_commented(text)
                    .map_err(|e| format!("{}{e}", path.as_path().display()))?,
                names::preamble(text),
            ),
            None => {
                let doc = empty_names(&library);
                let preamble = format!(
                    "# Names and types for {library}. WRITTEN BY A PERSON. ⚠ It holds no \
                     measurements — those are\n# measured/{library}.json, and `ps4-abi check` \
                     refuses this file the moment it contradicts one.\n"
                );
                ((doc, names::Comments::default()), preamble)
            }
        };
        if let Some(said) = names.get("library").filter(|l| **l != json!(library)) {
            return Err(format!(
                "{} says it is {said}'s names, and it is opened for {library:?}",
                path.as_path().display()
            ));
        }
        let on_disk = on_disk(&path)?;
        Ok(Library {
            image: measured.clone(),
            hardware: None,
            measured,
            names,
            preamble,
            comments,
            path,
            on_disk,
            reported: None,
            dirty: false,
            known: Default::default(),
            hints: Value::Null,
            revision: next_revision(),
            corpora: Vec::new(),
            console: Default::default(),
            firmwares: Vec::new(),
            older: Vec::new(),
            platform: atlas_shared::measured::DEFAULT_PLATFORM.into(),
            reference: atlas_shared::firmware::REFERENCE.into(),
            annotations: Vec::new(),
        })
    }

    /// Every image's annotations file under `root` (decision-38): the declared version's and each
    /// older root's, each opened for its own image, an absent file as an empty one.
    fn attach_annotations(&mut self, root: &Path) -> Result<(), String> {
        // The image's own firmware, as its measurement records it: the root's where it has one.
        let firmware = |m: &Value, root_fw: &str| {
            m["image"]["firmware"]
                .as_str()
                .unwrap_or(root_fw)
                .to_string()
        };
        let declared = firmware(&self.image, self.declared());
        let mut files = vec![annotations::File::open(
            root,
            &self.platform,
            &declared,
            &self.image,
        )?];
        for (fw, measured) in &self.older {
            files.push(annotations::File::open(
                root,
                &self.platform,
                &firmware(measured, fw),
                measured,
            )?);
        }
        self.annotations = files;
        Ok(())
    }

    /// The annotations file of the image `measured` was measured from.
    fn annotations_of(&self, measured: &Value) -> Option<&annotations::File> {
        let sha = measured["image"]["sha256"].as_str()?;
        self.annotations.iter().find(|f| f.sha256() == sha)
    }

    /// `library`'s measurement in the newest root of the platform whose reference root is
    /// `measured_dir`, as the generator reads it, every older root's beside it (decision-29 §3), and
    /// the names file at `path`, which need not exist yet.
    fn open(path: NamesPath, measured_dir: &Path, library: &str) -> Result<Library, String> {
        let (platform, roots) = atlas_generate::roots::of_platform_dir(measured_dir, library)?;
        let reference = roots.iter().find(|r| r.dir == measured_dir).map_or_else(
            || atlas_shared::firmware::REFERENCE.into(),
            |r| r.firmware.clone(),
        );
        let newest = roots
            .last()
            .map_or_else(|| measured_dir.to_path_buf(), |r| r.dir.clone());
        let measured =
            atlas_generate::generate::measured_for(&newest, library).map_err(|e| e.to_string())?;
        let existing = on_disk(&path)?;
        let mut lib = Library::new(path, measured, existing.as_deref())?;
        lib.image =
            atlas_generate::generate::image_for(&newest, library).map_err(|e| e.to_string())?;
        lib.corpora = atlas_generate::inputs::read_corpora(&newest, library)?;
        lib.hardware = atlas_generate::progress::hardware(&newest, library)?;
        lib.console = atlas_generate::progress::console(&newest, library)?;
        lib.older = atlas_generate::roots::older_measured(&roots, library)?;
        lib.firmwares = roots.into_iter().map(|r| r.firmware).collect();
        lib.platform = platform;
        lib.reference = reference;
        Ok(lib)
    }

    fn name(&self) -> &str {
        self.measured["library"].as_str().unwrap_or("")
    }

    /// What differs between the names file as it was read or last written and the names now
    /// (ABI-136.8); a file that does not parse any more counts as the document a new one starts as.
    fn unsaved(&self) -> unsaved::File {
        let before = self
            .on_disk
            .as_deref()
            .and_then(|t| names::read_commented(t).ok().map(|(doc, _)| doc))
            .unwrap_or_else(|| empty_names(self.name()));
        unsaved::file(
            self.name(),
            self.path.as_path().to_path_buf(),
            &before,
            &self.names,
        )
    }

    /// Every unsaved edit dropped: the names file read again as it is on disk now, or an empty
    /// document where there is none, as [`Library::new`] reads it; a new revision, so every view
    /// built on the edits is built again (ABI-136.6). Nothing is written.
    fn discard(&mut self) -> Result<(), String> {
        let now = on_disk(&self.path)?;
        let fresh = Library::new(self.path.clone(), self.measured.clone(), now.as_deref())?;
        self.names = fresh.names;
        self.preamble = fresh.preamble;
        self.comments = fresh.comments;
        self.on_disk = fresh.on_disk;
        self.reported = None;
        self.dirty = false;
        self.revision = next_revision();
        Ok(())
    }

    /// The declared version: the newest root's firmware (decision-29 §3).
    fn declared(&self) -> &str {
        self.firmwares.last().unwrap_or(&self.reference)
    }

    /// `[ps4 11.00]`: the declared version's tag, which names/ is held to.
    fn declared_tag(&self) -> String {
        atlas_generate::versions::tag(&self.platform, self.declared(), None)
    }

    /// What `ps4-abi check` says of the names now: over the image's measurement, every corpus and the
    /// console's, as the CLI reads them (ABI-111).
    ///
    /// Over every version (decision-29 §2, ABI-117): the declared one, each older root and every
    /// SDK arm, each entry as it applies there; what an older version contradicts of an unscoped
    /// entry is pending, in `differs`.
    fn report(&self, tools: &Tools) -> names::Report {
        atlas_choices::scopes::report_versions(
            &self.names,
            Some(&self.image),
            self.hardware.as_ref(),
            &self.corpora,
            &self.older,
            tools.headers(),
            &atlas_generate::progress::Checklist {
                families: &tools.families(),
            },
        )
    }

    fn faults(&self, tools: &Tools) -> Vec<Fault> {
        self.report(tools).faults
    }

    fn render(&self) -> String {
        names::write_commented(&self.names, &self.preamble, &self.comments)
    }

    /// Write the names file, and only when it contradicts nothing measured: a file `ps4-abi check`
    /// refuses would break the build of every header generated from it. ⚠ And only over the file
    /// this library read, unless `overwrite` says the person confirmed overwriting a change made
    /// since (ABI-98), and then only the change the refusal reported (ABI-111). The one filesystem
    /// write in this crate, and atomic: see [`write_atomically`]. `faults` is what `check` says of
    /// the names, as [`Session::check_faults`] has it, or why it could not say.
    fn save_checked(
        &mut self,
        overwrite: bool,
        faults: Result<Vec<Fault>, String>,
    ) -> Result<(), SaveRefusal> {
        let shown = self.path.as_path().display().to_string();
        // ABI-111: the rename would put a regular file where the link was, so a link is refused.
        if std::fs::symlink_metadata(self.path.as_path()).is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(Refusal(format!(
                "not saved {shown}: it is a symbolic link, and a save would replace the link with \
                 a file. Open the file it points at instead"
            ))
            .into());
        }
        let faults = faults.map_err(|why| Refusal(format!("not saved {shown}: {why}")))?;
        if let Some(first) = faults.first() {
            return Err(Refusal(format!(
                "not saved {}: {} contradiction(s) with the declared version {}, first {}: {}: {}",
                self.path.as_path().display(),
                faults.len(),
                self.declared_tag(),
                first.at,
                first.code,
                first.message
            ))
            .into());
        }
        let text = self.render();
        // The disk is read once, after the check and the render and right before the write, so
        // what is written replaces exactly what was compared (ABI-111). A change since this library
        // read the file is overwritten only when it is the change a refusal reported and the person
        // confirmed: a later change is refused again.
        let now = on_disk(&self.path).map_err(Refusal)?;
        if now != self.on_disk && !(overwrite && self.reported.as_ref() == Some(&now)) {
            self.reported = Some(now);
            return Err(SaveRefusal::ChangedOnDisk { shown });
        }
        write_atomically(self.path.as_path(), &text)
            .map_err(|e| Refusal(format!("not saved {shown}: {e}")))?;
        self.on_disk = Some(text);
        self.reported = None;
        self.dirty = false;
        Ok(())
    }
}

/// What a save refused over a file changed since it was read says ([`SaveRefusal::ChangedOnDisk`]).
pub const CHANGED_ON_DISK: &str = "the file changed on disk since it was read, and saving would \
     overwrite that change";

/// The names file at `path` as it is now, `None` where there is none.
fn on_disk(path: &NamesPath) -> Result<Option<String>, String> {
    on_disk_at(path.as_path())
}

/// The file at `path` as it is now, `None` where there is none.
fn on_disk_at(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// `text` written to a temporary file beside `path`, flushed to the disk, then renamed over `path`:
/// a kill or a full disk mid-save leaves the old file whole, never a truncated one (ABI-98). The
/// temporary file is removed when anything fails.
fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let file = path
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(".{file}.saving-{}", std::process::id()));
    let written = (|| {
        let mut out = std::fs::File::create(&temp)?;
        if let Ok(meta) = std::fs::metadata(path) {
            out.set_permissions(meta.permissions())?;
        }
        out.write_all(text.as_bytes())?;
        out.sync_all()?;
        drop(out);
        std::fs::rename(&temp, path)
    })();
    if written.is_err() {
        std::fs::remove_file(&temp).ok();
        return written;
    }
    // The rename itself reaches the disk with the directory; where a directory cannot be opened to
    // flush, the rename has still replaced the file whole.
    if let Ok(d) = std::fs::File::open(dir) {
        d.sync_all().ok();
    }
    Ok(())
}

/// The hints `ps4-abi hints` wrote at `path` (ABI-42), refused when they are another library's.
fn read_hints(path: &Path, measured: &Value) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc["library"] != measured["library"] {
        return Err(format!("{} is for {}", path.display(), doc["library"]));
    }
    Ok(doc["functions"].clone())
}

/// Where the session finds a library it has not opened yet: the directories of the first one.
struct Catalog {
    names_dir: PathBuf,
    measured_dir: PathBuf,
    /// `~/.cache/ps4-abi-hints`, when hints are read (ABI-42).
    hints_dir: Option<PathBuf>,
    /// PS4's reference root and names directory, which another platform's sit under as `ps5/`
    /// (decision-29 §1, §2b).
    base: (PathBuf, PathBuf),
}

/// A whole prototype from FreeBSD: what it came from, the return type and each parameter's name and
/// type, each with the source that backs it (its `for` is filled in when written).
#[derive(Debug, Clone)]
pub struct Whole {
    pub from: String,
    pub returns: (String, Value),
    pub params: Vec<(Option<String>, String, Value)>,
}

/// One of FreeBSD's pages for a function, whole (ABI-66): the trees that give it alike, the page
/// relative to them, and its mdoc source.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Manual {
    pub trees: Vec<String>,
    pub page: String,
    pub source: Result<String, String>,
    /// What the page's agreement is worth, said beside it: [`FREEBSD_AGREES`].
    pub agrees: &'static str,
}

/// The flags a function's entry may carry (docs/names-schema.md).
pub const FUNCTION_FLAGS: &[&str] = &["unsure", "variadic", "ready"];

/// What a FreeBSD page shown for a Sony function is: it agrees with the measurement in shape, not in
/// behaviour (decision-15).
pub const FREEBSD_AGREES: &str = "⚠ It agrees with the measurement in shape — arity, classes, \
     variadic — not in behaviour: Sony's function may do something else (decision-15).";

/// One tree's manual pages, by function name.
type Pages = std::collections::BTreeMap<String, Vec<atlas_external::freebsd_man::Prototype>>;
/// A tree's prototype with its source, where it agrees with the measurement; else what it contradicts.
pub type Proposal = Result<(atlas_external::freebsd_man::Prototype, String), Vec<String>>;

/// Where a suggested parameter name comes from (doc-5 §3.4), declared in the order the origins
/// rank: docs/names-schema.md, "One list of suggestions per argument".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Origin {
    /// FreeBSD's manual page for the function, agreeing with its measurement (decision-15).
    FreeBsdPage,
    /// The argument reaches a syscall, whose parameter `syscalls.master` names (ABI-53).
    FlowSyscall,
    /// The argument reaches a function whose FreeBSD page, agreeing with its measurement, names it.
    FlowPage,
    /// The argument reaches a function whose names entry gives the parameter a sourced name.
    FlowNames,
    /// The argument reaches, whole, an import from libc itself whose FreeBSD page names it; nothing
    /// measures the import, so nothing checks the page (ABI-163).
    FlowPageUnchecked,
    /// The argument reaches ioctl's third parameter, whose size and direction the command at the
    /// call encodes (ABI-163).
    FlowIoctl,
    /// A Sony log string ties the word to the argument (ABI-42).
    SonyString,
}

impl Origin {
    /// The origin of a flow proposal, by where the callee's name came from.
    fn of(whence: atlas_generate::flows::Whence) -> Origin {
        match whence {
            atlas_generate::flows::Whence::Syscall => Origin::FlowSyscall,
            atlas_generate::flows::Whence::Page => Origin::FlowPage,
            atlas_generate::flows::Whence::Names => Origin::FlowNames,
            atlas_generate::flows::Whence::PageUnchecked => Origin::FlowPageUnchecked,
            atlas_generate::flows::Whence::Ioctl => Origin::FlowIoctl,
        }
    }

    pub fn is_flow(self) -> bool {
        matches!(
            self,
            Origin::FlowSyscall
                | Origin::FlowPage
                | Origin::FlowNames
                | Origin::FlowPageUnchecked
                | Origin::FlowIoctl
        )
    }

    /// The origin in a few words, for the line beside a parameter.
    pub fn label(self) -> &'static str {
        match self {
            Origin::FreeBsdPage => "FreeBSD's page",
            Origin::FlowSyscall => "flow to a syscall",
            Origin::FlowPage => "flow to a FreeBSD page",
            Origin::FlowNames => "flow to names/",
            Origin::FlowPageUnchecked => "flow to a FreeBSD page, not checked",
            Origin::FlowIoctl => "flow to ioctl's data, by its command",
            Origin::SonyString => "Sony's log string",
        }
    }
}

/// One origin's backing of a suggestion: the source taking it writes, exactly as written
/// (decision-18), and the note it adds.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Backing {
    pub origin: Origin,
    /// The origin shown: a page's tree, or [`Origin::label`].
    pub what: String,
    /// The type this origin gives, where it gives one (a FreeBSD page).
    pub ty: Option<String>,
    pub source: Value,
    /// The source labelled as the workbench shows it ([`cite::cite`]).
    pub cited: cite::Cited,
    pub note: Option<String>,
}

/// One name proposed for an argument, with every origin that proposes it (doc-5 §3.4).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Suggestion {
    /// 1-based, as shown and as keyed: `1`–`9`.
    pub rank: usize,
    pub name: String,
    /// The first type an origin gives; written only with an origin whose source backs it.
    pub ty: Option<String>,
    pub backing: Vec<Backing>,
    /// Another suggestion names the same argument differently.
    pub conflict: bool,
}

impl Suggestion {
    /// The kinds of origin behind it, best first, each once.
    pub fn origins(&self) -> Vec<Origin> {
        let mut o: Vec<Origin> = self.backing.iter().map(|b| b.origin).collect();
        o.sort();
        o.dedup();
        o
    }
}

/// Several libraries, one of them current (doc-5 §3.6, ABI-64). Every method but those that name a
/// library works on the current one; the others are opened on demand, when a jump or a call's flow
/// leads to one, and keep their edits until saved.
pub struct Session {
    /// The current library.
    lib: Library,
    /// Every other library opened, by name, or why it could not be: loaded lazily, by a jump
    /// ([`Self::switch_to`]) or by a flow proposal that reaches it (ABI-53).
    others: std::cell::RefCell<std::collections::BTreeMap<String, Result<Library, String>>>,
    /// Where an unopened library is found; `None` when the session was built from parts.
    catalog: Option<Catalog>,
    /// FreeBSD's manual pages at the pinned commit, by function name (decision-15), and the commit.
    /// Each pinned tree's pages, by label, in pins.toml's order (ABI-49).
    freebsd: Vec<(String, Pages)>,
    /// Each pinned tree's root, by label, where its pages are read whole (ABI-66).
    freebsd_roots: Vec<(String, PathBuf)>,
    /// FreeBSD's syscall table from the first pinned tree, with its commit (ABI-53).
    syscalls: Option<(
        String,
        std::collections::BTreeMap<u64, atlas_external::freebsd::Syscall>,
    )>,
    /// external/ps4libdoc, for the names of another library's exports.
    external: Option<PathBuf>,
    /// ps4libdoc's names for the exports of each library of libc's own nothing measures, read once
    /// (ABI-163).
    unmeasured_known: std::cell::RefCell<Known>,
    /// The pinned FreeBSD trees whose headers propose a layout's fields, in pins.toml's order, and
    /// the pinned LLVM's bin directory that lays them out (decision-20).
    headers: Option<(Vec<atlas_external::Tree>, PathBuf)>,
    /// The same trees as the decompiler's libc prototypes resolve their types, each read once.
    types: Option<atlas_external::freebsd_layout::PinnedTypes>,
    /// FreeBSD's one-line descriptions as the generator reads them (decision-24), or why they were
    /// not loaded, which `b` says rather than showing a block the header does not carry.
    docs: Result<atlas_external::freebsd_doc::Docs, String>,
    /// Every tag of every console run in hardware/ that names the function it called, read once
    /// (decision-26).
    runs: std::cell::OnceCell<Vec<atlas_measure::hardware::RunCall>>,
    /// The version looked at (decision-29 §7): the reference at every launch, kept for the session
    /// and across libraries.
    selection: atlas_generate::versions::Selection,
    /// annotations/ (decision-38): every library opened reads its images' files from there.
    annotations_root: Option<PathBuf>,
    /// The pinned tools: the headers and constant families check holds the names to.
    tools: Tools,
}

const NO_DOCS: &str =
    "FreeBSD's descriptions (pins.toml's trees, external/freebsd-man) were not loaded";

/// A structure from one pinned tree and the fields it proposes, where the measured layout agrees
/// with it; else every way it disagrees (decision-20).
pub type LayoutProposal = Result<(atlas_external::freebsd_layout::Layout, Vec<Value>), Vec<String>>;

/// Why a structure already named may be the type of a pointer parameter (ABI-48), strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Kinship {
    /// A caller passed one object to this parameter and to a layout the structure binds, in one
    /// run: a fact about Sony's code.
    SharedObject,
    /// FreeBSD's prototypes give this parameter and a layout the structure binds one type name.
    SameFreeBsdType,
}

/// One piece of evidence, with the source binding on it writes (decision-18).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Kin {
    pub kind: Kinship,
    /// The evidence in a few words, for the line beside the parameter.
    pub what: String,
    pub source: Value,
}

/// A structure already named that may be a pointer parameter's type (ABI-48): its evidence, and
/// whether its fields agree with the parameter's layout too, which is a filter and never evidence.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Candidate {
    /// 1-based, as listed.
    pub rank: usize,
    pub structure: String,
    /// The layouts it is bound to now.
    pub keys: Vec<String>,
    pub evidence: Vec<Kin>,
    /// Empty when binding it contradicts nothing; else what `check` would refuse.
    pub contradictions: Vec<String>,
}

/// The parameter of a FreeBSD prototype that is integer argument `position` (ABI-98).
fn page_param(
    params: &[atlas_external::freebsd_man::Param],
    position: usize,
) -> Option<&atlas_external::freebsd_man::Param> {
    atlas_external::freebsd_compare::integer_index(params.iter().map(|p| p.ty.as_str()), position)
        .and_then(|i| params.get(i))
}

/// The parameter of a whole prototype that is integer argument `position` (ABI-98).
fn whole_param(whole: &Whole, position: usize) -> Option<&(Option<String>, String, Value)> {
    atlas_external::freebsd_compare::integer_index(
        whole.params.iter().map(|p| p.1.as_str()),
        position,
    )
    .and_then(|i| whole.params.get(i))
}

/// ` — pending, waiting for exact arity: a; b`, or nothing for no missing bound (ABI-97, option D).
fn pending_words(missing: &[String]) -> String {
    if missing.is_empty() {
        String::new()
    } else {
        format!(
            " — pending, waiting for exact arity: {}",
            missing.join("; ")
        )
    }
}

fn fmt_value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => items.iter().map(fmt_value).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// ps4libdoc's names by library, then by NID.
type Known = std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>;

/// The libraries an argument's flow reaches (ABI-143): the current one, and each other opened on
/// demand, as a jump opens it.
impl atlas_generate::flows::Libraries for Session {
    fn with(&self, library: &str, f: &mut dyn FnMut(&atlas_generate::flows::View)) {
        self.with_library(library, |l| {
            let known = |n: &str| l.known.get(n).map(|k| k.name.clone());
            f(&atlas_generate::flows::View {
                library: l.name(),
                measured: &l.measured,
                names: &l.names,
                known: &known,
            })
        });
    }

    /// ps4libdoc's name for an export of libc's own (ABI-163), which no measured/ file holds: its
    /// module in the console's library directories, then the known names, each hashed.
    fn known(&self, library: &str, nid: &str) -> Option<String> {
        if !atlas_generate::libc_report::LIBC_LIBRARIES.contains(&library) {
            return None;
        }
        let external = self.external.as_ref()?;
        let mut all = self.unmeasured_known.borrow_mut();
        let names = all.entry(library.to_string()).or_insert_with(|| {
            let mut out = std::collections::BTreeMap::new();
            for dir in crate::domain::module_cache::LIBRARY_DIRS {
                let source = format!("/{dir}/{library}.sprx");
                if let Ok(known) =
                    atlas_external::ps4libdoc::known_names(library, &source, external)
                {
                    for (n, k) in known {
                        out.entry(n).or_insert(k.name);
                    }
                }
            }
            out
        });
        names.get(nid).cloned()
    }
}

impl Session {
    /// A session over the measurement at `measured_path` and the names document at `path`, which
    /// need not exist yet. The measurement is read as `generate::measured_for` lays it over — with
    /// its caller corpora and a console's measurements — so the file is held to what the generator
    /// holds it to. The other libraries beside `measured_path` open on demand.
    pub fn open(path: NamesPath, measured_path: &Path) -> Result<Session, String> {
        let measured_dir = measured_path.parent().unwrap_or(Path::new("."));
        let library = measured_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{}: no library name", measured_path.display()))?;
        let names_dir = path
            .as_path()
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let lib = Library::open(path, measured_dir, library)?;
        // decision-29 §1, §2b: PS4's root and names directory, which another platform's sit under.
        let base = if lib.platform == atlas_shared::measured::DEFAULT_PLATFORM {
            (measured_dir.to_path_buf(), names_dir.clone())
        } else {
            let up = |p: &Path| p.parent().unwrap_or(Path::new(".")).to_path_buf();
            (up(measured_dir), up(&names_dir))
        };
        let selection = atlas_generate::versions::Selection {
            platform: lib.platform.clone(),
            firmware: lib.reference.clone(),
            arm: None,
        };
        Ok(Session {
            lib,
            others: Default::default(),
            catalog: Some(Catalog {
                base,
                names_dir,
                measured_dir: measured_dir.to_path_buf(),
                hints_dir: None,
            }),
            freebsd: Vec::new(),
            freebsd_roots: Vec::new(),
            syscalls: None,
            external: None,
            unmeasured_known: Default::default(),
            headers: None,
            types: None,
            docs: Err(NO_DOCS.into()),
            runs: Default::default(),
            selection,
            annotations_root: None,
            tools: Tools::none(),
        })
    }

    /// The same, from text already in hand. `names_text` of `None` starts an empty document. No
    /// other library opens on demand: only those given by [`Self::with_other`].
    pub fn from_parts(
        path: NamesPath,
        measured: Value,
        names_text: Option<&str>,
    ) -> Result<Session, String> {
        Ok(Session {
            lib: Library::new(path, measured, names_text)?,
            others: Default::default(),
            catalog: None,
            freebsd: Vec::new(),
            freebsd_roots: Vec::new(),
            syscalls: None,
            external: None,
            unmeasured_known: Default::default(),
            headers: None,
            types: None,
            docs: Err(NO_DOCS.into()),
            runs: Default::default(),
            selection: atlas_generate::versions::Selection::reference(),
            annotations_root: None,
            tools: Tools::none(),
        })
    }

    /// annotations/ (decision-38): the current library's images' files read from `root` now, and
    /// every library opened later's from there too.
    pub fn with_annotations(mut self, root: &Path) -> Result<Session, String> {
        self.lib.attach_annotations(root)?;
        for lib in self.others.get_mut().values_mut().flatten() {
            lib.attach_annotations(root)?;
        }
        self.annotations_root = Some(root.to_path_buf());
        Ok(self)
    }

    /// The pinned tools the names are checked with: the headers a `freebsd` source is looked up in
    /// and the constant families a set is held to. A session given none checks with lookups that
    /// each say so ([`settings::NOT_GIVEN`]).
    pub fn with_tools(mut self, tools: Tools) -> Session {
        self.tools = tools;
        self
    }

    /// The pinned tools this session was given ([`Self::with_tools`]).
    pub fn tools(&self) -> &Tools {
        &self.tools
    }

    /// The directory `ps4-abi hints` writes (`~/.cache/ps4-abi-hints`): every library opened later
    /// reads its hints from there, where it has any (ABI-42).
    pub fn with_hints_dir(mut self, dir: &Path) -> Session {
        if let Some(c) = self.catalog.as_mut() {
            c.hints_dir = Some(dir.to_path_buf());
        }
        self
    }

    // --- several libraries (doc-5 §3.6, ABI-64) -----------------------------------------------------

    /// The current library's name.
    pub fn library(&self) -> &str {
        self.lib.name()
    }

    /// Every library opened, the current one among them, by name.
    pub fn libraries(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .others
            .borrow()
            .iter()
            .filter(|(_, l)| l.is_ok())
            .map(|(n, _)| n.clone())
            .collect();
        out.push(self.library().to_string());
        out.sort();
        out
    }

    /// Whether any library opened has a change not saved.
    pub fn any_dirty(&self) -> bool {
        let dirty = |l: &Library| l.dirty || l.annotations.iter().any(|a| a.dirty);
        dirty(&self.lib)
            || self
                .others
                .borrow()
                .values()
                .any(|l| l.as_ref().is_ok_and(dirty))
    }

    /// `library` read from the catalog, with its export names and hints.
    fn load(&self, library: &str) -> Result<Library, String> {
        let Some(c) = &self.catalog else {
            return Err(format!(
                "{library} is not open, and this session has no directory to open it from"
            ));
        };
        let path = NamesPath::new(c.names_dir.join(format!("{library}.yaml")))?;
        let mut lib = Library::open(path, &c.measured_dir, library)?;
        if let Some(e) = &self.external {
            let source = lib.measured["image"]["source_path"]
                .as_str()
                .unwrap_or("")
                .to_string();
            lib.known = atlas_external::ps4libdoc::known_names(library, &source, e)?;
        }
        if let Some(dir) = &c.hints_dir {
            let path = dir.join(format!("{library}.json"));
            if path.is_file() {
                lib.hints = read_hints(&path, &lib.measured)?;
            }
        }
        if let Some(root) = &self.annotations_root {
            lib.attach_annotations(root)?;
        }
        Ok(lib)
    }

    /// Open `library` if it is not yet, and remember why it could not be: a library that failed
    /// once is not read again on every draw.
    fn ensure(&self, library: &str) {
        if library == self.library() || self.others.borrow().contains_key(library) {
            return;
        }
        let loaded = self.load(library);
        self.others.borrow_mut().insert(library.to_string(), loaded);
    }

    /// `f` over `library`'s names, measurement and export names, the current one's included;
    /// `None` when it cannot be opened.
    fn with_library<R>(&self, library: &str, f: impl FnOnce(&Library) -> R) -> Option<R> {
        if library == self.library() {
            return Some(f(&self.lib));
        }
        self.ensure(library);
        let others = self.others.borrow();
        others.get(library).and_then(|l| l.as_ref().ok()).map(f)
    }

    /// Make `library` the current one, opening it if needed; the one left keeps its edits.
    pub fn switch_to(&mut self, library: &str) -> Result<(), String> {
        if library == self.library() {
            return Ok(());
        }
        self.ensure(library);
        let others = self.others.get_mut();
        let next = match others.remove(library) {
            Some(Ok(lib)) => lib,
            Some(Err(e)) => {
                let why = format!("{library}: {e}");
                others.insert(library.to_string(), Err(e));
                return Err(why);
            }
            None => return Err(format!("{library}: not opened")),
        };
        let left = std::mem::replace(&mut self.lib, next);
        others.insert(left.name().to_string(), Ok(left));
        Ok(())
    }

    /// Save every library with a change, each only if `check` accepts it against its own
    /// measurement: the current first, then the others by name. One result per file.
    ///
    /// ⚠ A file changed on disk since it was read is refused as [`SaveRefusal::ChangedOnDisk`]
    /// (ABI-98);
    /// [`Self::save_all_overwriting`] overwrites the ones the person confirmed.
    pub fn save_all(&mut self) -> Vec<(PathBuf, Result<(), SaveRefusal>)> {
        self.save_all_overwriting(&[])
    }

    /// As [`Self::save_all`], overwriting the files in `confirmed` even where they changed on disk:
    /// the person saw the refusal and said to overwrite.
    pub fn save_all_overwriting(
        &mut self,
        confirmed: &[PathBuf],
    ) -> Vec<(PathBuf, Result<(), SaveRefusal>)> {
        // What check says of each changed library first, since saying it reads the others.
        let mut faults: std::collections::BTreeMap<String, Result<Vec<Fault>, String>> =
            Default::default();
        if self.lib.dirty {
            faults.insert(self.library().to_string(), self.faults_of(&self.lib));
        }
        for (name, lib) in self.others.borrow().iter() {
            if let Some(lib) = lib.as_ref().ok().filter(|l| l.dirty) {
                faults.insert(name.clone(), self.faults_of(lib));
            }
        }
        let mut out = Vec::new();
        let mut save = |lib: &mut Library| {
            if let Some(faults) = faults.remove(lib.name()) {
                let path = lib.path.as_path().to_path_buf();
                let overwrite = confirmed.contains(&path);
                out.push((path, lib.save_checked(overwrite, faults)));
            }
        };
        save(&mut self.lib);
        for lib in self.others.get_mut().values_mut().flatten() {
            save(lib);
        }
        // decision-38: each image's annotations with an edit, held to check as names/ is.
        let libs =
            std::iter::once(&mut self.lib).chain(self.others.get_mut().values_mut().flatten());
        for lib in libs {
            for file in lib.annotations.iter_mut().filter(|a| a.dirty) {
                let path = file.path.as_path().to_path_buf();
                let overwrite = confirmed.contains(&path);
                out.push((path, file.save_checked(overwrite)));
            }
        }
        out
    }

    /// Every unsaved edit of every library opened, the current library first, then the others by
    /// name: each entry an edit changed and the parts of it that differ from its file (ABI-136.8).
    pub fn unsaved(&self) -> unsaved::Unsaved {
        let mut files = Vec::new();
        if self.lib.dirty {
            files.push(self.lib.unsaved());
        }
        for lib in self.others.borrow().values().flatten() {
            if lib.dirty {
                files.push(lib.unsaved());
            }
        }
        for a in self.lib.annotations.iter().filter(|a| a.dirty) {
            files.push(a.unsaved());
        }
        for lib in self.others.borrow().values().flatten() {
            files.extend(
                lib.annotations
                    .iter()
                    .filter(|a| a.dirty)
                    .map(|a| a.unsaved()),
            );
        }
        files.retain(|f| !f.entries.is_empty() || !f.other.is_empty());
        unsaved::Unsaved::of(files)
    }

    /// Every unsaved edit of every library opened dropped, each names file read again as it is on
    /// disk (ABI-136.6): the files whose edits were dropped, the current library's first. A library
    /// with no edit is left as it is. Nothing is written.
    pub fn discard_all(&mut self) -> Result<Vec<PathBuf>, String> {
        let mut out = Vec::new();
        if self.lib.dirty {
            self.lib.discard()?;
            out.push(self.lib.path.as_path().to_path_buf());
        }
        for lib in self.others.get_mut().values_mut().flatten() {
            if lib.dirty {
                lib.discard()?;
                out.push(lib.path.as_path().to_path_buf());
            }
        }
        let libs =
            std::iter::once(&mut self.lib).chain(self.others.get_mut().values_mut().flatten());
        for lib in libs {
            let mut any = false;
            for file in lib.annotations.iter_mut().filter(|a| a.dirty) {
                file.discard()?;
                out.push(file.path.as_path().to_path_buf());
                any = true;
            }
            if any {
                lib.revision = next_revision();
            }
        }
        Ok(out)
    }

    /// Every contradiction `ps4-abi check` finds in the current library's names as edited now: its
    /// report over every version, and each `see_also` that names nothing declared or pinned
    /// (decision-33), read only where the names have one, as check reads it. `Err` where check could
    /// not say, as check exits 1 then. What a save is refused over.
    pub fn check_faults(&self) -> Result<Vec<Fault>, String> {
        self.faults_of(&self.lib)
    }

    fn faults_of(&self, lib: &Library) -> Result<Vec<Fault>, String> {
        let mut faults = lib.faults(&self.tools);
        if atlas_choices::see_also::has_see_also(&lib.names) {
            let docs = self
                .docs
                .as_ref()
                .map_err(|why| format!("its see_also cannot be checked: {why}"))?;
            let declared = self.declared_functions_of(lib);
            faults.extend(atlas_choices::see_also::see_also_faults(
                &lib.names,
                &|n| declared.contains(n),
                docs,
            ));
        }
        // decision-40: a FreeBSD page matched and the sections carried, as check holds them.
        if atlas_choices::carry::has_carry(&lib.names) {
            let docs = self
                .docs
                .as_ref()
                .map_err(|why| format!("its FreeBSD page cannot be checked: {why}"))?;
            faults.extend(atlas_choices::carry::faults(
                &lib.names,
                &lib.measured,
                &|n| lib.known.get(n).map(|k| k.name.clone()),
                docs,
            ));
        }
        Ok(faults)
    }

    /// The pinned FreeBSD trees, whose headers propose a layout's fields, and the pinned LLVM that
    /// lays them out for amd64 (decision-20).
    pub fn with_freebsd_headers(
        mut self,
        trees: Vec<atlas_external::Tree>,
        llvm: PathBuf,
    ) -> Session {
        self.types = Some(atlas_external::freebsd_layout::PinnedTypes::new(
            trees.clone(),
            llvm.clone(),
        ));
        self.headers = Some((trees, llvm));
        self
    }

    /// The pinned FreeBSD trees, in pins.toml's order: what names a commit a source cites
    /// ([`cite::cite`]). Empty where the session was given none.
    pub fn freebsd_trees(&self) -> &[atlas_external::Tree] {
        self.headers.as_ref().map_or(&[], |(t, _)| t.as_slice())
    }

    /// The pinned trees' headers as the decompiler's libc prototypes resolve their types (ABI-159);
    /// `None` where the session was given none.
    pub fn header_types(&self) -> Option<&atlas_external::freebsd_layout::PinnedTypes> {
        self.types.as_ref()
    }

    /// Function names from `external` (`external/ps4libdoc`). ⚠ Only function names: the hash leaves
    /// no choice in them. A parameter name is proposed only from Sony's own log strings, with its
    /// source ([`Self::with_hints`]); a field name or a type never is.
    pub fn with_external(mut self, external: &Path) -> Result<Session, String> {
        let library = self.lib.measured["library"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let source = self.lib.measured["image"]["source_path"]
            .as_str()
            .unwrap_or("")
            .to_string();
        self.lib.known = atlas_external::ps4libdoc::known_names(&library, &source, external)?;
        self.external = Some(external.to_path_buf());
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// FreeBSD's `sys/kern/syscalls.master` in the tree of `commit`: the names of a syscall's
    /// parameters, for an argument that reaches one (ABI-53).
    pub fn with_syscalls(mut self, master: &Path, commit: &str) -> Result<Session, String> {
        let text =
            std::fs::read_to_string(master).map_err(|e| format!("{}: {e}", master.display()))?;
        self.syscalls = Some((commit.to_string(), atlas_external::freebsd::parse(&text)));
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// Another library's names document and measurement, for an argument that reaches one of its
    /// functions (ABI-53). The document may be empty; the measurement is what a FreeBSD page is held
    /// to before it proposes anything.
    /// Its export names come from external/ps4libdoc when [`Self::with_external`] came first.
    /// It is written, if edited after a jump, beside the current library's names file.
    pub fn with_other(
        mut self,
        names: Map<String, Value>,
        measured: Value,
    ) -> Result<Session, String> {
        let library = measured["library"].as_str().unwrap_or("").to_string();
        let source = measured["image"]["source_path"].as_str().unwrap_or("");
        let known = self
            .external
            .as_deref()
            .and_then(|e| atlas_external::ps4libdoc::known_names(&library, source, e).ok())
            .unwrap_or_default();
        let dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        let path = NamesPath::new(dir.join(format!("{library}.yaml")))?;
        let mut lib = Library::new(path, measured, None)?;
        if !names.is_empty() {
            lib.names = names;
        }
        lib.known = known;
        self.others.get_mut().insert(library, Ok(lib));
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// Parameter name hints from `ps4-abi hints` (ABI-42). Each is proposed with its source, and
    /// reaches the names file only when accepted, with that source in the parameter's note.
    pub fn with_hints(mut self, path: &Path) -> Result<Session, String> {
        self.lib.hints = read_hints(path, &self.lib.measured)?;
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// FreeBSD's manual pages at `root`, the tree of `commit` (decision-15).
    pub fn with_freebsd(mut self, root: &Path, label: &str) -> Result<Session, String> {
        self.freebsd
            .push((label.to_string(), atlas_external::freebsd_man::scan(root)?));
        self.freebsd_roots
            .push((label.to_string(), root.to_path_buf()));
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// The root of the FreeBSD tree `label` names, where its pages are read.
    pub fn freebsd_root(&self, label: &str) -> Option<&Path> {
        self.freebsd_roots
            .iter()
            .find(|(l, _)| l == label)
            .map(|(_, r)| r.as_path())
    }

    /// FreeBSD's whole page for the function from each tree whose prototype agrees with the
    /// measurement (ABI-66); trees whose pages read alike share one entry. Read at run time and
    /// never written anywhere: the pages are BSD-licensed and stay in the pinned trees.
    pub fn freebsd_manuals(&self, nid: &str) -> Vec<Manual> {
        let mut out: Vec<Manual> = Vec::new();
        for (label, proposal) in self.freebsd_proposals(nid) {
            let Ok((proto, _)) = proposal else { continue };
            let Some((_, root)) = self.freebsd_roots.iter().find(|(l, _)| *l == label) else {
                continue;
            };
            let path = root.join(&proto.page);
            let source =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
            match out
                .iter_mut()
                .find(|m| m.page == proto.page && m.source.is_ok() && m.source == source)
            {
                Some(m) => m.trees.push(label),
                None => out.push(Manual {
                    trees: vec![label],
                    page: proto.page,
                    source,
                    agrees: FREEBSD_AGREES,
                }),
            }
        }
        out
    }

    /// Whether some pinned tree has a page for `name`.
    fn has_page(&self, name: &str) -> bool {
        self.freebsd
            .iter()
            .any(|(_, pages)| pages.contains_key(name))
    }

    /// The FreeBSD function a measured function is, with how that is known: abi-core's
    /// [`atlas_external::freebsd_man::freebsd_name`], which the generator's descriptions ask too
    /// (decision-24), so the two cannot match differently.
    fn freebsd_name(&self, nid: &str) -> Option<(String, String)> {
        // A name written in names/ hashes to the NID as surely as ps4libdoc's does.
        let written = self.function_entry(nid).and_then(|i| {
            self.lib.names["functions"][i]["function"]
                .as_str()
                .map(str::to_string)
        });
        atlas_external::freebsd_man::freebsd_name(
            nid,
            &self.lib.measured["functions"][nid],
            written.as_deref(),
            &|n| self.lib.known.get(n).map(|k| k.name.clone()),
            &|name| self.has_page(name),
        )
    }

    /// The export name of the function a forwarder (ABI-71) passes every argument to.
    fn forwarded_to(&self, nid: &str) -> Option<String> {
        let callee = self.lib.measured["functions"][nid]["forwarder"]["callee_nid"].as_str()?;
        self.lib.known.get(callee).map(|k| k.name.clone())
    }

    /// FreeBSD's prototype for the function, where the page agrees with the measurement, or every
    /// fact it contradicts.
    /// What a fixed list of `types` for `nid` would still wait for, as `ps4-abi check` reports it
    /// (ABI-97, option D): each missing bound in a few words. Empty where the list would be exact.
    pub fn pending_for(&self, nid: &str, types: &[&str]) -> Vec<String> {
        let record = &self.lib.measured["functions"][nid];
        let sizes = names::structure_sizes(&self.lib.names, &self.lib.measured);
        let params: Vec<Value> = types.iter().map(|t| json!({ "type": t })).collect();
        // A chosen arity settles a list offered of that length as it settles the entry's (decision-39).
        let chosen = self
            .function_entry(nid)
            .and_then(|i| names::chosen_arity(&self.lib.names["functions"][i]));
        names::not_exact(&params, chosen, record, &sizes)
            .into_iter()
            .filter(|(code, _)| names::is_pending(code))
            .map(|(code, _)| names::pending_phrase(code, record))
            .collect()
    }

    /// What `nid`'s names entry waits for, where its fixed list is pending (option D); empty where
    /// it is exact, variadic or has no `params`.
    pub fn pending(&self, nid: &str) -> Vec<String> {
        let Some(i) = self.function_entry(nid) else {
            return Vec::new();
        };
        let entry = &self.lib.names["functions"][i];
        let record = &self.lib.measured["functions"][nid];
        if record.is_null() {
            return Vec::new();
        }
        let sizes = names::structure_sizes(&self.lib.names, &self.lib.measured);
        atlas_generate::generate::pending(entry, record, &sizes)
            .into_iter()
            .map(|(code, _)| names::pending_phrase(code, record))
            .collect()
    }

    /// ` — pending, waiting for exact arity: …` after an offer of `whole`'s list, where the list
    /// would be pending once written; nothing where it would be exact.
    fn pending_note(&self, nid: &str, whole: &Whole) -> String {
        let types: Vec<&str> = whole.params.iter().map(|p| p.1.as_str()).collect();
        pending_words(&self.pending_for(nid, &types))
    }

    pub fn freebsd_proposals(&self, nid: &str) -> Vec<(String, Proposal)> {
        let Some((name, how)) = self.freebsd_name(nid) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (label, pages) in &self.freebsd {
            let Some(proto) = pages.get(&name).and_then(|p| p.first()).cloned() else {
                continue;
            };
            let wrong = atlas_external::freebsd_compare::disagreements(
                &proto,
                &self.lib.measured["functions"][nid],
            );
            let proposal = if wrong.is_empty() {
                let source = format!(
                    "FreeBSD's {}:{} at {label} (BSD licence), matched by {how}, agreeing with the \
                     measurement (decision-15)",
                    proto.page, proto.line
                );
                Ok((proto, source))
            } else {
                Err(wrong)
            };
            out.push((label.clone(), proposal));
        }
        out
    }

    /// The first pinned tree, in pins.toml's order, whose page agrees with the measurement.
    pub fn freebsd_proposal(
        &self,
        nid: &str,
    ) -> Option<(atlas_external::freebsd_man::Prototype, String)> {
        self.freebsd_proposals(nid)
            .into_iter()
            .find_map(|(_, p)| p.ok())
    }

    /// Name and type parameter `i` from the first agreeing tree's page, with the page in its note:
    /// its suggestion taken with FreeBSD's pages alone (`f`).
    pub fn accept_freebsd(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let Some((proto, _)) = self.freebsd_proposal(nid) else {
            return refuse("no FreeBSD prototype that agrees with the measurement");
        };
        let Some(param) = page_param(&proto.params, i) else {
            return refuse("FreeBSD's prototype has no such parameter");
        };
        let Some(name) = param.name.clone() else {
            return refuse("FreeBSD's page gives this parameter no name");
        };
        self.take_from(nid, i, &name, |o| o == Origin::FreeBsdPage)
    }

    /// The names callers' log strings tie to parameter `position`, each with its source, most
    /// frequent first.
    pub fn param_hints(&self, nid: &str, position: usize) -> Vec<(String, String)> {
        let mut by_word: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for h in self.lib.hints[nid]["hints"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if h["position"].as_u64() != Some(position as u64) {
                continue;
            }
            let word = h["word"].as_str().unwrap_or("").to_string();
            by_word.entry(word).or_default().push(format!(
                "Sony's log string {:?} in {} ({}, logged at {}, call at {})",
                h["string"].as_str().unwrap_or(""),
                fmt_value(&h["image"]),
                fmt_value(&h["function"]),
                fmt_value(&h["log_at"]),
                fmt_value(&h["call_at"]),
            ));
        }
        let mut out: Vec<(String, Vec<String>)> = by_word.into_iter().collect();
        out.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        out.into_iter()
            .map(|(word, sources)| {
                let more = match sources.len() {
                    1 => String::new(),
                    n => format!(", and {} more call site(s)", n - 1),
                };
                (word, format!("{}{more}", sources[0]))
            })
            .collect()
    }

    /// Every string in the corpora that names the function, whether or not it tied a parameter.
    pub fn function_strings(&self, nid: &str) -> Vec<String> {
        self.lib.hints[nid]["strings"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                format!(
                    "{:?}  ({})",
                    s["string"].as_str().unwrap_or(""),
                    fmt_value(&s["image"])
                )
            })
            .collect()
    }

    /// Name parameter `i` after its first hint, and record where the name came from in its note:
    /// the proposal is the tool's, the acceptance a person's.
    pub fn accept_hint(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let Some((word, _)) = self.param_hints(nid, i).into_iter().next() else {
            return refuse("no hint for this parameter");
        };
        self.take_from(nid, i, &word, |o| o == Origin::SonyString)
    }

    /// The `sony-string` source of the first hint tying `word` to parameter `position`.
    fn hint_source(&self, nid: &str, position: usize, word: &str) -> Option<Value> {
        let hint = self.lib.hints[nid]["hints"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|h| h["position"].as_u64() == Some(position as u64) && h["word"] == word)?;
        Some(json!({"for": ["name"], "kind": "sony-string",
                    "image": fmt_value(&hint["image"]),
                    "at": fmt_value(&hint["log_at"]),
                    "text": fmt_value(&hint["string"])}))
    }

    /// Where argument `position` of `nid` reaches after arithmetic (ABI-144,
    /// [`atlas_generate::flows::derived`]): class context beside the suggestions, weaker than an unmoved
    /// flow, and never a name.
    pub fn derived_context(&self, nid: &str, position: usize) -> Vec<String> {
        atlas_generate::flows::derived(self, &self.flow_sources(), self.library(), nid, position)
    }

    /// Where argument `position` of `nid` was stored into the structure an ioctl call passed (ABI-144,
    /// [`atlas_generate::flows::ioctl_fields`]): a field of that structure, never a name.
    pub fn ioctl_context(&self, nid: &str, position: usize) -> Vec<String> {
        atlas_generate::flows::ioctl_fields(self, self.library(), nid, position)
    }

    /// Names proposed for parameter `position` of `nid` by where its argument goes (ABI-53): a
    /// syscall's, an import's or another function's parameter with a sourced name, each with the
    /// chain as an `argument-flow` source. ⚠ An argument still in its own register reaches the callee
    /// whether or not this function touched it, so it proposes only below the measured floor or the
    /// callers' ceiling (ABI-72), and its chain says which.
    pub fn flow_proposals(&self, nid: &str, position: usize) -> Vec<(String, Value)> {
        let mut out: Vec<(String, Value)> = Vec::new();
        for p in self.flow_chains(nid, position) {
            if !out.iter().any(|(n, _)| *n == p.name) {
                out.push((p.name.clone(), p.source()));
            }
        }
        out
    }

    /// Every proposal [`Self::flow_proposals`] reads, one per chain and callee name
    /// ([`atlas_generate::flows::proposals`]), with its origin; the same name may come more than once.
    fn flow_chains(&self, nid: &str, position: usize) -> Vec<atlas_generate::flows::Proposal> {
        atlas_generate::flows::proposals(self, &self.flow_sources(), self.library(), nid, position)
    }

    /// What names a callee's parameter beyond the libraries: the pinned pages and syscall table.
    fn flow_sources(&self) -> atlas_generate::flows::Sources<'_> {
        atlas_generate::flows::Sources {
            pages: &self.freebsd,
            syscalls: self.syscalls.as_ref().map(|(c, t)| (c.as_str(), t)),
        }
    }

    // --- a structure's names from where its contents go (ABI-77, doc-5 §7.4) -------------------------

    /// A function of this library as a chain names it: its name in names/, else ps4libdoc's, else
    /// its NID.
    fn shown_name(&self, nid: &str) -> String {
        self.function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["function"].as_str())
            .map(str::to_string)
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.clone()))
            .unwrap_or_else(|| nid.to_string())
    }

    /// Names proposed for the field at `offset` of the layouts `keys` (ABI-77): the sourced name of
    /// the parameter its contents reach, with the chain as an `argument-flow` source, and the word a
    /// Sony log string prints it under, as a `sony-string` source. Each with what proposed it.
    pub fn field_proposals(&self, keys: &[String], offset: u64) -> Vec<(String, Value, String)> {
        let library = self.library().to_string();
        let image = fmt_value(&self.lib.measured["image"]["name"]);
        let mut out: Vec<(String, Value, String)> = Vec::new();
        let mut add = |name: String, source: Value, what: String| {
            if !out.iter().any(|(n, s, _)| *n == name && *s == source) {
                out.push((name, source, what));
            }
        };
        for key in keys {
            let record = &self.lib.measured["structures"][key];
            let nid = record["from"]["function_nid"].as_str().unwrap_or("");
            let arg = record["from"]["arg"].as_u64().unwrap_or(0);
            let this = self.shown_name(nid);
            for edge in record["field_flows"]["edges"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if edge["offset"].as_u64() != Some(offset) {
                    continue;
                }
                let j = edge["callee_position"].as_u64().unwrap_or(0);
                let how = match (edge["bits"].as_u64(), edge["width"].as_u64()) {
                    (Some(b), Some(w)) if b < w * 8 => format!("its low {b} bits"),
                    _ => "whole".to_string(),
                };
                for (pname, callee, whence, _) in self.edge_param_names(edge) {
                    let hop = format!(
                        "the {} bytes at +{offset} of argument {arg} of {this}, read at {}, reach \
                         parameter {j} of {callee}, {how}, at {} (measured/{library}.json \
                         structures.{key}.field_flows, ABI-77)",
                        fmt_value(&edge["width"]),
                        fmt_value(&edge["read_at"]),
                        fmt_value(&edge["at"]),
                    );
                    let chain = atlas_generate::flows::proposal_chain(&hop, &pname, &whence);
                    add(
                        pname,
                        json!({"for": ["name"], "kind": "argument-flow", "chain": chain}),
                        format!("flow to {callee} #{j}"),
                    );
                }
            }
            for log in record["field_logs"]["logs"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(word) = log["word"].as_str() else {
                    continue;
                };
                if log["offset"].as_u64() != Some(offset) {
                    continue;
                }
                let at = fmt_value(&log["at"]);
                let source = json!({"for": ["name"], "kind": "sony-string", "image": image,
                "at": at, "text": fmt_value(&log["string"]),
                "note": format!(
                    "the field at +{offset}, read at {}, is printed under {word:?} by the call \
                     at {at} in {this} (measured/{library}.json structures.{key}.field_logs, \
                     ABI-77); proposed by the tool, accepted by a person",
                    fmt_value(&log["read_at"])
                )});
                add(word.to_string(), source, "Sony's log string".to_string());
            }
        }
        out
    }

    /// Why the field at `offset` of the layouts `keys` holds a pointer, where it does (ABI-77): its 8
    /// bytes reach a parameter its callee's own measurement classes as a pointer.
    pub fn field_pointer(&self, keys: &[String], offset: u64) -> Option<String> {
        for key in keys {
            let record = &self.lib.measured["structures"][key];
            for edge in record["field_flows"]["edges"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if edge["offset"].as_u64() != Some(offset)
                    || edge["width"].as_u64() != Some(8)
                    || edge["bits"].as_u64() != Some(64)
                {
                    continue;
                }
                let j = edge["callee_position"].as_u64();
                let pointer = |measured: &Value, nid: &str| {
                    measured["functions"][nid]["classes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|c| c["position"].as_u64() == j && c["class"] == "pointer")
                };
                let callee = match edge["to"].as_str() {
                    Some("internal") => edge["nids"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .find(|n| pointer(&self.lib.measured, n))
                        .map(|n| (self.shown_name(n), self.library().to_string())),
                    Some("import") => {
                        let nid = edge["nid"].as_str().unwrap_or("");
                        let lib = edge["library"].as_str().unwrap_or("");
                        self.with_library(lib, |o| {
                            pointer(&o.measured, nid).then(|| {
                                let name =
                                    o.known.get(nid).map_or(nid.to_string(), |k| k.name.clone());
                                (name, lib.to_string())
                            })
                        })
                        .flatten()
                    }
                    _ => None,
                };
                if let Some((callee, lib)) = callee {
                    return Some(format!(
                        "passed to {callee} #{}, a pointer by measured/{lib}.json's classes: the 8 \
                         bytes at +{offset}, read at {}, reach it at {} (ABI-77)",
                        j.unwrap_or(0),
                        fmt_value(&edge["read_at"]),
                        fmt_value(&edge["at"])
                    ));
                }
            }
        }
        None
    }

    /// Names proposed for the structure measured at `key` (ABI-77): the structure its function's
    /// parameter is typed as in names/, or the one a function its pointer flows into types that
    /// parameter as, each with the chain as an `argument-flow` source.
    pub fn structure_proposals(&self, key: &str) -> Vec<(String, Value)> {
        let library = self.library().to_string();
        let record = &self.lib.measured["structures"][key];
        let nid = record["from"]["function_nid"].as_str().unwrap_or("");
        let Some(arg) = record["from"]["arg"].as_u64() else {
            return Vec::new();
        };
        let this = self.shown_name(nid);
        let mut out: Vec<(String, Value)> = Vec::new();
        let mut add = |name: String, chain: String| {
            if !out.iter().any(|(n, _)| *n == name) {
                out.push((
                    name,
                    json!({"for": ["structure"], "kind": "argument-flow", "chain": chain}),
                ));
            }
        };
        if let Some((ty, whence)) = typed_param(&self.lib.names, nid, arg as usize) {
            add(
                proposed_structure(&ty).unwrap_or_default(),
                format!(
                    "the layout is argument {arg} of {this} ({key}), whose parameter {arg} is \
                     typed {ty} in names/{library}.yaml, its {whence}"
                ),
            );
        }
        let func = &self.lib.measured["functions"][nid];
        for edge in func["flows"]["edges"].as_array().into_iter().flatten() {
            // Only a value the function moved is one it passed on (ABI-53).
            if edge["position"].as_u64() != Some(arg) || edge["moved"] != true {
                continue;
            }
            if edge["bits"].as_u64().is_some_and(|b| b < 64) {
                continue;
            }
            let j = edge["callee_position"].as_u64().unwrap_or(0) as usize;
            let found: Vec<(String, String, String)> = match edge["to"].as_str() {
                Some("internal") => edge["nids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .filter_map(|n| {
                        let (ty, whence) = typed_param(&self.lib.names, n, j)?;
                        Some((
                            ty,
                            self.shown_name(n),
                            format!("names/{library}.yaml, its {whence}"),
                        ))
                    })
                    .collect(),
                Some("import") => {
                    let callee = edge["nid"].as_str().unwrap_or("");
                    let lib = edge["library"].as_str().unwrap_or("");
                    self.with_library(lib, |o| {
                        let (ty, whence) = typed_param(&o.names, callee, j)?;
                        let name = o
                            .known
                            .get(callee)
                            .map_or(callee.to_string(), |k| k.name.clone());
                        Some((ty, name, format!("names/{lib}.yaml, its {whence}")))
                    })
                    .flatten()
                    .into_iter()
                    .collect()
                }
                _ => Vec::new(),
            };
            for (ty, callee, whence) in found {
                add(
                    proposed_structure(&ty).unwrap_or_default(),
                    format!(
                        "the layout is argument {arg} of {this} ({key}), which reaches parameter \
                         {j} of {callee} whole at {} (measured/{library}.json flows, ABI-53); that \
                         parameter is typed {ty} in {whence}",
                        fmt_value(&edge["at"])
                    ),
                );
            }
        }
        out.retain(|(n, _)| !n.is_empty());
        out
    }

    /// Name field `i` of the structure bound at `key` `name`, backed by `source`: a proposal taken.
    pub fn take_field_name(
        &mut self,
        key: &str,
        i: usize,
        name: &str,
        source: Value,
    ) -> Result<(), Refusal> {
        self.set_field(key, i, Part::Name, name)?;
        self.set_source(key, Sourced::Field(i), source)
    }

    /// Bind `name` to the layout at `key`, backed by `source`: a proposal taken.
    pub fn take_structure_name(
        &mut self,
        key: &str,
        name: &str,
        source: Value,
    ) -> Result<(), Refusal> {
        self.name_structure(key, name)?;
        self.set_source(key, Sourced::Structure, source)
    }

    /// The sourced names of the parameter a flow edge reaches (ABI-53; ABI-77's field edges alike),
    /// each with the callee and what the name came from ([`atlas_generate::flows::param_names`]).
    fn edge_param_names(&self, edge: &Value) -> Vec<(String, String, String, Origin)> {
        let j = edge["callee_position"].as_u64().unwrap_or(0) as usize;
        let sources = self.flow_sources();
        atlas_generate::flows::targets(edge, self.library())
            .iter()
            .flat_map(|to| atlas_generate::flows::param_names(self, &sources, to, j))
            .map(|n| (n.name, n.callee, n.whence, Origin::of(n.origin)))
            .collect()
    }

    /// Name parameter `i` after the first name its argument's flow proposes, with the chain as its
    /// source: the proposal is the tool's, the acceptance a person's (decision-18).
    pub fn accept_flow(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let Some((name, _)) = self.flow_proposals(nid, i).into_iter().next() else {
            return refuse("no flow proposes a name for this parameter");
        };
        self.take_from(nid, i, &name, Origin::is_flow)
    }

    // --- suggestions per argument (doc-5 §3.4, ABI-62) ----------------------------------------------

    /// Every name proposed for parameter `position` of `nid`, from every origin, one suggestion per
    /// name, ranked as docs/names-schema.md states: more kinds of origin first, then the best origin.
    /// Two names for one argument are both kept, each marked a conflict. The inputs are
    /// [`Self::freebsd_proposals`], [`Self::flow_proposals`]'s chains and [`Self::param_hints`].
    pub fn suggestions(&self, nid: &str, position: usize) -> Vec<Suggestion> {
        let trees = self.freebsd_trees();
        let mut out: Vec<Suggestion> = Vec::new();
        let mut add = |name: String, backing: Backing| match out.iter_mut().find(|s| s.name == name)
        {
            Some(s) => {
                if s.ty.is_none() {
                    s.ty.clone_from(&backing.ty);
                }
                s.backing.push(backing);
            }
            None => out.push(Suggestion {
                rank: 0,
                name,
                ty: backing.ty.clone(),
                backing: vec![backing],
                conflict: false,
            }),
        };
        for (label, proposal) in self.freebsd_proposals(nid) {
            let Ok((proto, described)) = proposal else {
                continue;
            };
            // ABI-98: argument `position` is an integer register; a page's float parameter takes
            // none, so the page's parameters are counted by class.
            let Some(p) = page_param(&proto.params, position) else {
                continue;
            };
            let Some(name) = p.name.clone() else { continue };
            let commit = label.rsplit(' ').next().unwrap_or("");
            let page_source = json!({"for": ["name", "type"], "kind": "freebsd", "commit": commit,
                                     "at": format!("{}:{}", proto.page, proto.line)});
            add(
                name,
                Backing {
                    origin: Origin::FreeBsdPage,
                    what: label.clone(),
                    ty: Some(p.ty.clone()),
                    cited: crate::cite::cite(&page_source, trees),
                    source: page_source,
                    note: Some(described),
                },
            );
        }
        for p in self.flow_chains(nid, position) {
            let origin = Origin::of(p.origin);
            add(
                p.name.clone(),
                Backing {
                    origin,
                    what: origin.label().to_string(),
                    ty: p.ty.clone(),
                    cited: crate::cite::cite(&p.source(), trees),
                    source: p.source(),
                    note: None,
                },
            );
        }
        for (word, described) in self.param_hints(nid, position) {
            let Some(source) = self.hint_source(nid, position, &word) else {
                continue;
            };
            add(
                word,
                Backing {
                    origin: Origin::SonyString,
                    what: Origin::SonyString.label().to_string(),
                    ty: None,
                    cited: crate::cite::cite(&source, trees),
                    source,
                    note: Some(format!(
                        "name proposed from {described} (ABI-42), accepted by a person"
                    )),
                },
            );
        }
        // A page or a flow whose type is not the one taken backs the name alone.
        for s in &mut out {
            let ty = s.ty.clone();
            for b in &mut s.backing {
                if b.origin.is_flow() && b.ty.is_some() && b.ty != ty {
                    b.source["for"] = json!(["name"]);
                    b.ty = None;
                }
                if b.origin != Origin::FreeBsdPage {
                    continue;
                }
                let described = b.note.take().unwrap_or_default();
                let parts = if b.ty == ty {
                    "name and type"
                } else {
                    b.source["for"] = json!(["name"]);
                    "name"
                };
                b.note = Some(format!(
                    "{parts} proposed from {described}, accepted by a person"
                ));
            }
        }
        out.sort_by_key(|s| {
            (
                std::cmp::Reverse(s.origins().len()),
                s.origins().first().copied(),
            )
        });
        let conflict = out.len() > 1;
        for (i, s) in out.iter_mut().enumerate() {
            s.rank = i + 1;
            s.conflict = conflict;
        }
        out
    }

    /// Take suggestion `rank` (1-based, as shown and keyed) for parameter `i`: its name, the type
    /// where an origin gives one, every origin's source, and their notes. Returns the name.
    pub fn take_suggestion(&mut self, nid: &str, i: usize, rank: usize) -> Result<String, Refusal> {
        let Some(s) = self
            .suggestions(nid, i)
            .into_iter()
            .find(|s| s.rank == rank)
        else {
            return refuse(format!("no suggestion {rank} for this parameter"));
        };
        self.take(nid, i, &s)?;
        Ok(s.name)
    }

    /// The suggestion `name` for parameter `i`, with only the origins `keep` accepts: what `f`, `h`
    /// and `p` take.
    fn take_from(
        &mut self,
        nid: &str,
        i: usize,
        name: &str,
        keep: impl Fn(Origin) -> bool,
    ) -> Result<(), Refusal> {
        let Some(mut s) = self
            .suggestions(nid, i)
            .into_iter()
            .find(|s| s.name == name)
        else {
            return refuse(format!("{name} is not suggested for this parameter"));
        };
        s.backing.retain(|b| keep(b.origin));
        if s.backing.is_empty() {
            return refuse(format!("no such origin suggests {name}"));
        }
        self.take(nid, i, &s)
    }

    fn take(&mut self, nid: &str, i: usize, s: &Suggestion) -> Result<(), Refusal> {
        let typed = s.backing.iter().any(|b| {
            b.source["for"]
                .as_array()
                .is_some_and(|f| f.contains(&json!("type")))
        });
        self.set_param(nid, i, Part::Name, &s.name)?;
        if let (true, Some(ty)) = (typed, &s.ty) {
            self.set_param(nid, i, Part::Type, ty)?;
        }
        let notes: Vec<String> = s.backing.iter().filter_map(|b| b.note.clone()).collect();
        let param = self
            .function_mut(nid)?
            .get_mut("params")
            .and_then(|p| p.get_mut(i))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| Refusal("no such parameter".into()))?;
        // set_param dropped the old name's and type's sources; every origin's is written beside
        // the others, not in place of them.
        if let Some(list) = param
            .entry("sources")
            .or_insert_with(|| json!([]))
            .as_array_mut()
        {
            for b in &s.backing {
                if !list.contains(&b.source) {
                    list.push(b.source.clone());
                }
            }
        }
        if !notes.is_empty() {
            param.insert("note".into(), json!(notes.join(" ")));
        }
        self.lib.touch();
        Ok(())
    }

    /// The whole prototype FreeBSD gives the function at `nid`, where it agrees with the
    /// measurement: its return type and every parameter, each with its source (decision-15,
    /// decision-18). The prototype comes from:
    /// - `syscalls.master`, for a thin wrapper (ABI-5) whose name is the syscall's (`sceKernelMunmap`,
    ///   syscall 73 `munmap`), held to the measured stack arguments;
    /// - the page [`Self::freebsd_name`] finds: by its own name, the errno-wrapper template (ABI-43),
    ///   a forwarder (ABI-71) or Sony's export name (ABI-75).
    ///
    /// The return type, on every path (ABI-75): `int32_t`, backed by the measured conversion, where
    /// the measurement shows SCE's error conversion (an errno wrapper, or a forwarder of shape
    /// `errno-return`); everywhere else the prototype's own, and only where its width agrees with
    /// every measured return ([`atlas_external::freebsd_compare::return_disagreement`]).
    pub fn freebsd_whole(&self, nid: &str) -> Result<Whole, Refusal> {
        match self.freebsd_prototype(nid)? {
            (whole, None) => Ok(whole),
            (_, Some(why)) => refuse(why),
        }
    }

    /// [`Self::freebsd_whole`]'s prototype, with why its return type disagrees with the
    /// measurement where it does: the parameters stand without the return.
    fn freebsd_prototype(&self, nid: &str) -> Result<(Whole, Option<String>), Refusal> {
        let record = &self.lib.measured["functions"][nid];
        let name = self
            .function_entry(nid)
            .and_then(|i| {
                self.lib.names["functions"][i]["function"]
                    .as_str()
                    .map(str::to_string)
            })
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.clone()))
            .ok_or_else(|| Refusal("no name for this function: name it first".into()))?;
        if !names::is_sony_api(&name) {
            return refuse(format!(
                "{name} has no sce prefix: libc declares it, not names/ (decision-17)"
            ));
        }
        let converted = if !record["errno_wrapper"].is_null() {
            Some("errno_wrapper: the failure path returns 0x80020000 | errno in eax (ABI-43)")
        } else if record["forwarder"]["shape"] == "errno-return" {
            Some("forwarder errno-return: a non-zero result becomes 0x80020000 | errno in eax (ABI-71)")
        } else {
            None
        };
        // The return type: the conversion's int32_t, or `ty` where its width agrees.
        let returns = |ty: &str, source: &Value| -> ((String, Value), Option<String>) {
            if let Some(fact) = converted {
                return (
                    (
                        "int32_t".into(),
                        json!({"for": [], "kind": "measurement", "fact": fact}),
                    ),
                    None,
                );
            }
            let why = atlas_external::freebsd_compare::return_disagreement(ty, record)
                .map(|why| format!("{name}: {why}, so F copies nothing"));
            let mut source = source.clone();
            let agrees = "the return type's width agrees with every return measured (ABI-18)";
            let note = match source["note"].as_str() {
                Some(n) => format!("{n}; {agrees}"),
                None => agrees.to_string(),
            };
            source["note"] = json!(note);
            ((ty.to_string(), source), why)
        };
        if record["wrapper"]["value"] == true {
            let nr = record["wrapper"]["syscall"].as_u64().unwrap_or(u64::MAX);
            let Some((commit, table)) = &self.syscalls else {
                return refuse("no syscalls.master loaded");
            };
            let Some(s) = table.get(&nr) else {
                return refuse(format!("syscall {nr} has no prototype in syscalls.master"));
            };
            let open = s.prototype.find('(').unwrap_or(0);
            let head = s.prototype[..open].trim();
            let (ret_ty, syscall) = head.rsplit_once(' ').unwrap_or(("", head));
            // `void *mmap(...)`: the star belongs to the return type.
            let ret_ty = match syscall.starts_with('*') {
                true => format!("{} *", ret_ty.trim()),
                false => ret_ty.trim().to_string(),
            };
            let syscall = syscall.trim_start_matches('*');
            // ⚠ Sony reused syscall numbers; only a name that is the syscall's says which one it is.
            let own = name.strip_prefix("sceKernel").unwrap_or("").to_lowercase();
            if own != syscall.to_lowercase() {
                return refuse(format!(
                    "{name} has the shape of a thin wrapper over syscall {nr} ({syscall}), but its \
                     name is not that syscall's, and Sony reused numbers: nothing says which it is"
                ));
            }
            let source = json!({"for": [], "kind": "freebsd", "commit": commit,
                                "at": format!("sys/kern/syscalls.master:{}", s.line)});
            let close = s.prototype.rfind(')').unwrap_or(s.prototype.len());
            let inner = s.prototype[open + 1..close].trim();
            let params: Vec<atlas_external::freebsd_man::Param> =
                if inner == "void" || inner.is_empty() {
                    Vec::new()
                } else {
                    inner
                        .split(',')
                        .map(atlas_external::freebsd_man::split_param)
                        .collect()
                };
            let ints: Vec<&atlas_external::freebsd_man::Param> = params.iter().collect();
            let stack = atlas_external::freebsd_compare::stack_disagreements(&ints, record);
            if !stack.is_empty() {
                return refuse(format!(
                    "syscall {nr} ({syscall}) disagrees with the measurement: {}",
                    stack.join("; ")
                ));
            }
            let (ret, why) = returns(&ret_ty, &source);
            let whole = Whole {
                from: format!("syscall {nr}, {}", s.prototype),
                returns: ret,
                params: params
                    .into_iter()
                    .map(|p| (p.name, p.ty, source.clone()))
                    .collect(),
            };
            return Ok((whole, why));
        }
        let Some((proto, _)) = self.freebsd_proposal(nid) else {
            return refuse("no FreeBSD prototype agrees with the measurement");
        };
        let how = self.freebsd_name(nid).map(|(_, how)| how);
        let (commit, at) = self.freebsd_citation(&proto)?;
        let mut source = json!({"for": [], "kind": "freebsd", "commit": commit, "at": at});
        if let Some(how) = how.as_ref().filter(|h| h.starts_with("Sony's export name")) {
            source["note"] = json!(format!("matched by {how}"));
        }
        let (ret, why) = match proto.returns.as_deref() {
            Some(ty) => returns(ty, &source),
            None => (
                (String::new(), Value::Null),
                Some(format!("FreeBSD's {} gives no return type", proto.page)),
            ),
        };
        // A forwarder whose callee is the page's function keeps its mark (ABI-71).
        let forwarded = self
            .forwarded_to(nid)
            .filter(|k| k.trim_start_matches('_') == proto.name);
        let from = match forwarded {
            Some(callee) => format!("{} ({}), forwarded to {callee}", proto.name, proto.page),
            None => format!("{} ({})", proto.name, proto.page),
        };
        let whole = Whole {
            from,
            returns: ret,
            params: proto
                .params
                .iter()
                .map(|p| (p.name.clone(), p.ty.clone(), source.clone()))
                .collect(),
        };
        Ok((whole, why))
    }

    /// A mark for the function list: `[F syscall 73]` or `[F open]` where `F` copies a whole
    /// prototype, `[FreeBSD]` where a page agrees but cannot be copied (libc's name, or nothing
    /// measured about the return). A forwarder's is `[F → pthread_exit]` (ABI-71).
    pub fn origin(&self, nid: &str) -> Option<String> {
        match self.freebsd_whole(nid) {
            Ok(w) if w.from.contains(", forwarded to ") => Some(format!(
                "[F → {}]",
                w.from.split(' ').next().unwrap_or_default()
            )),
            Ok(w) => Some(format!(
                "[F {}]",
                w.from
                    .split([',', ' '])
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            Err(_) => self.freebsd_proposal(nid).map(|_| "[FreeBSD]".to_string()),
        }
    }

    /// Copy [`Self::freebsd_whole`] into the names file: the function named, its return type and
    /// every parameter replaced, each with its source. A person's key, never the tool's own move.
    pub fn accept_freebsd_whole(&mut self, nid: &str) -> Result<String, Refusal> {
        let whole = self.freebsd_whole(nid)?;
        if self.function_entry(nid).is_none() {
            let name = self
                .lib
                .known
                .get(nid)
                .map(|k| k.name.clone())
                .ok_or_else(|| Refusal("no name for this function".into()))?;
            self.name_function(nid, &name)?;
        }
        let with = |mut s: Value, parts: &[&str]| {
            s["for"] = json!(parts);
            s
        };
        let entry = self.function_mut(nid)?;
        entry.insert("returns".into(), json!(whole.returns.0));
        entry.remove("sources");
        entry.insert(
            "sources".into(),
            json!([with(whole.returns.1.clone(), &["returns"])]),
        );
        if whole.params.is_empty() {
            entry.remove("params");
        } else {
            let params: Vec<Value> = whole
                .params
                .iter()
                .map(|(n, ty, s)| match n {
                    Some(n) => json!({"name": n, "type": ty, "sources": [with(s.clone(), &["name", "type"])]}),
                    None => json!({"type": ty, "sources": [with(s.clone(), &["type"])]}),
                })
                .collect();
            entry.insert("params".into(), json!(params));
        }
        self.lib.touch();
        Ok(whole.from)
    }

    /// The name ps4libdoc gives the function at `nid`, verified by its hash.
    pub fn known_name(&self, nid: &str) -> Option<&atlas_external::ps4libdoc::Known> {
        self.lib.known.get(nid)
    }

    /// The names ps4libdoc gives the exports of `library`, whose image lies at the console path
    /// `source_path`, each verified by its hash (decision-8): a library nothing measures
    /// (ABI-136.22). None where the session reads no external/.
    pub fn known_names_in(
        &self,
        library: &str,
        source_path: &str,
    ) -> Result<std::collections::BTreeMap<String, atlas_external::ps4libdoc::Known>, String> {
        match &self.external {
            Some(e) => atlas_external::ps4libdoc::known_names(library, source_path, e),
            None => Ok(Default::default()),
        }
    }

    /// The declaration of `nid` the generator would write now, part by part, or why it writes none
    /// (doc-5 §3.2). The generator's own code, so the bar cannot drift from the header.
    pub fn declaration(&self, nid: &str) -> Result<atlas_generate::generate::Declaration, String> {
        atlas_generate::generate::function_declaration(
            &self.lib.measured,
            &self.lib.names,
            nid,
            self.lib.known.get(nid).map(|k| k.name.as_str()),
        )
    }

    /// libc's declaration of `nid`, an export a pinned tree's page makes libc's (decision-17): libc-
    /// report's own verdicts over this session's pages ([`atlas_generate::libc_report::libc_declaration`],
    /// ABI-159). `None` for a function in the naming queue. Never a header's: libc declares it.
    pub fn libc_declaration(&self, nid: &str) -> Option<atlas_generate::libc_report::LibcDeclared> {
        let name = self
            .function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["function"].as_str())
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.as_str()))?;
        atlas_generate::libc_report::libc_declaration(
            self.freebsd.iter().map(|(l, p)| (l.as_str(), p)),
            name,
            &self.lib.measured["functions"][nid],
        )
    }

    /// Each pinned tree's manual pages, by label, in pins.toml's order (decision-15, ABI-49).
    pub fn freebsd_pages(&self) -> &[(String, Pages)] {
        &self.freebsd
    }

    /// The block the header will carry for `nid`, its provenance comment first, or why it carries
    /// none (doc-5 §3.2, ABI-70): the generator's own code over this session's names, with the
    /// inputs named as `ps4-abi generate` names them.
    pub fn header_block(&self, nid: &str) -> Result<Vec<String>, String> {
        let library = self.library();
        let names_dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        let measured_dir = self
            .catalog
            .as_ref()
            .map_or(Path::new("measured"), |c| c.measured_dir.as_path());
        let known: std::collections::BTreeMap<String, String> = self
            .lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        atlas_generate::generate::function_block(
            &self.lib.measured,
            &self.lib.names,
            nid,
            &known,
            &atlas_generate::generate::names_input(names_dir, library),
            &atlas_generate::generate::input_path(measured_dir, &format!("{library}.json")),
            self.docs.as_ref().ok(),
        )
    }

    /// The manual page `ps4-abi manuals` would write for `nid` from this session's names, unsaved
    /// edits included, in mdoc, or why it writes none (decision-33): its own code, with the inputs
    /// named as it names them.
    pub fn manual_page(&self, nid: &str) -> Result<String, String> {
        self.manual_page_with(&self.lib.names, nid)
    }

    /// As [`Self::manual_page`], from `names_doc` in place of the session's names: what a change not
    /// made yet would write (decision-40's preview of a carried section).
    pub fn manual_page_with(
        &self,
        names_doc: &Map<String, Value>,
        nid: &str,
    ) -> Result<String, String> {
        let library = self.library();
        let names_dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        let measured_dir = self
            .catalog
            .as_ref()
            .map_or(Path::new("measured"), |c| c.measured_dir.as_path());
        let names: std::collections::BTreeMap<String, String> = self
            .lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        let names_path = atlas_generate::generate::names_input(names_dir, library);
        let measured_path =
            atlas_generate::generate::input_path(measured_dir, &format!("{library}.json"));
        let lib = atlas_generate::manuals::Library {
            library,
            measured: &self.lib.measured,
            names_doc,
            names: &names,
            known: &self.lib.known,
            names_path: &names_path,
            measured_path: &measured_path,
            docs: self.docs.as_ref().ok(),
        };
        atlas_generate::manuals::page(&lib, nid)
    }

    /// FreeBSD's one-line descriptions, loaded as `ps4-abi generate` loads them (decision-24), or
    /// why they could not be: `b` then says so.
    pub fn with_docs(mut self, docs: Result<atlas_external::freebsd_doc::Docs, String>) -> Session {
        // decision-40: a section chosen and not transposed yet is previewed from its tree.
        self.docs = docs.map(|d| atlas_external::freebsd_doc::Docs { live: true, ..d });
        self.lib.revision = next_revision();
        self
    }

    /// FreeBSD's one line (`.Nd`) of the page for `name`, from the first pinned tree that describes
    /// it (decision-24): a call's card (ABI-136.23). `None` where no tree does.
    pub fn freebsd_one_line(&self, name: &str) -> Option<String> {
        let docs = self.docs.as_ref().ok()?;
        docs.trees
            .iter()
            .find_map(|t| t.descriptions.get(name).map(|d| d.text.clone()))
    }

    /// Why FreeBSD's descriptions are not loaded, if they are not: the block `b` shows may then
    /// lack the `/** */` block the generated header carries.
    pub fn docs_missing(&self) -> Option<&str> {
        self.docs.as_ref().err().map(String::as_str)
    }

    /// The revision of `library` if it is open, without opening it.
    pub fn revision_of(&self, library: &str) -> Option<u64> {
        if library == self.library() {
            return Some(self.lib.revision);
        }
        self.others
            .borrow()
            .get(library)
            .and_then(|l| l.as_ref().ok())
            .map(|l| l.revision)
    }

    /// `library`'s measurement and names document, as open in this session or else read from its
    /// catalog without opening it (ABI-82: the facts decomp is told); `None` when neither can.
    pub fn library_parts(&self, library: &str) -> Option<(Value, Map<String, Value>)> {
        if library == self.library() {
            return Some((self.lib.measured.clone(), self.lib.names.clone()));
        }
        if let Some(Ok(l)) = self.others.borrow().get(library) {
            return Some((l.measured.clone(), l.names.clone()));
        }
        self.load(library).ok().map(|l| (l.measured, l.names))
    }

    pub fn measured(&self) -> &Value {
        &self.lib.measured
    }

    pub fn names(&self) -> &Map<String, Value> {
        &self.lib.names
    }

    pub fn is_dirty(&self) -> bool {
        self.lib.dirty
    }

    /// The current library's revision: it changes with every edit and every input added, and no
    /// two libraries share one, so a cache keyed on it is stale exactly when it should be.
    pub fn revision(&self) -> u64 {
        self.lib.revision
    }

    pub fn path(&self) -> &NamesPath {
        &self.lib.path
    }

    /// Every contradiction the names document has with the measurement, now.
    pub fn faults(&self) -> Vec<Fault> {
        self.lib.faults(&self.tools)
    }

    /// How complete each function and layout of the current library is, over the names as edited
    /// now (ABI-105): abi-core's progress model, the one `ps4-abi progress` prints, with `faults`
    /// what check says of these names.
    pub fn progress(&self, faults: &[Fault]) -> atlas_generate::progress::Library {
        let known: std::collections::BTreeMap<String, String> = self
            .lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        let mut progress = atlas_generate::progress::assess(
            &atlas_generate::progress::Facts {
                measured: &self.lib.measured,
                corpora: &self.lib.corpora,
                console: &self.lib.console,
                names: &self.lib.names,
                known: &known,
                pages: &self.freebsd,
                others: self,
                families: &self.tools.families(),
            },
            &names::Report {
                faults: faults.to_vec(),
                ..Default::default()
            },
        );
        // decision-29 §7: over the range. `assess` counted the arms; the older roots are laid on
        // here, as `ps4-abi progress` lays them (`atlas_generate::progress::load_roots`), with check's
        // own pending differences over every version (ABI-117).
        if !self.lib.older.is_empty() {
            let pending = atlas_generate::versions::pending(
                &self.lib.report(&self.tools).differs,
                &self.lib.platform,
            );
            let functions = atlas_generate::versions::differences(
                &self.lib.names,
                &self.lib.measured,
                &self.lib.platform,
                self.lib.declared(),
                &self.lib.older,
                false,
            );
            atlas_generate::progress::over_range(
                &mut progress,
                &self.lib.names,
                &functions,
                &pending,
            );
        }
        progress
    }

    /// The names document as it would be written.
    pub fn render(&self) -> String {
        self.lib.render()
    }

    /// Write the current library's names file, and only when it contradicts nothing measured
    /// ([`Self::save_all`] writes every library's).
    pub fn save(&mut self) -> Result<(), Refusal> {
        let faults = self.check_faults();
        self.lib.save_checked(false, faults).map_err(Refusal::from)
    }

    // --- rows ---------------------------------------------------------------------------------------

    fn list(&self, section: &str) -> &[Value] {
        self.lib
            .names
            .get(section)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn list_mut(&mut self, section: &str) -> Result<&mut Vec<Value>, Refusal> {
        self.lib.touch();
        let slot = self
            .lib
            .names
            .entry(section.to_string())
            .or_insert_with(|| json!([]));
        slot.as_array_mut()
            .ok_or_else(|| Refusal(format!("`{section}` in the names file is not a list")))
    }

    /// Every measured function, by address, with the name that hashes to its NID if one is written.
    pub fn functions(&self) -> Vec<FunctionRow> {
        let mut rows: Vec<(u64, FunctionRow)> = self.lib.measured["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(nid, record)| {
                let address = record["address"].as_str().unwrap_or("").to_string();
                let sort = u64::from_str_radix(address.trim_start_matches("0x"), 16).unwrap_or(0);
                let name = self.function_entry(nid).and_then(|i| {
                    self.list("functions")[i]["function"]
                        .as_str()
                        .map(str::to_string)
                });
                (
                    sort,
                    FunctionRow {
                        nid: nid.clone(),
                        address,
                        name,
                    },
                )
            })
            .collect();
        rows.sort_by(|a, b| (a.0, &a.1.nid).cmp(&(b.0, &b.1.nid)));
        rows.into_iter().map(|(_, r)| r).collect()
    }

    /// The index in `functions` of the entry whose name hashes to `nid`.
    ///
    /// Under a selection (decision-29 §7) it is the entry that applies there: a `when` variant that
    /// covers it, else the unscoped entry.
    pub fn function_entry(&self, nid: &str) -> Option<usize> {
        let arm = self.selected_arm(nid).unwrap_or_else(|| {
            atlas_choices::scopes::declared_arm(self.shown_measured().ok(), Some(nid))
        });
        self.applying(
            "functions",
            |f| {
                f["function"]
                    .as_str()
                    .is_some_and(|name| atlas_shared::nid(name) == nid)
            },
            arm,
        )
    }

    /// Every measured layout, then every opaque structure bound to none.
    pub fn structures(&self) -> Vec<StructureRow> {
        let mut rows: Vec<StructureRow> = self.lib.measured["structures"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, record)| {
                let entry = self
                    .structure_entry(key)
                    .map(|i| &self.list("structures")[i]);
                StructureRow {
                    key: key.clone(),
                    name: entry.and_then(|e| e["structure"].as_str().map(str::to_string)),
                    extent: names::sizing_extent(record),
                    opaque: entry.is_some_and(|e| e["opaque"] == true),
                }
            })
            .collect();
        // Layouts with an extent first: those are the ones a complete structure can be named over.
        rows.sort_by(|a, b| (a.extent.is_none(), &a.key).cmp(&(b.extent.is_none(), &b.key)));
        for entry in self.list("structures") {
            if entry.get("measured").is_none() {
                rows.push(StructureRow {
                    key: String::new(),
                    name: entry["structure"].as_str().map(str::to_string),
                    extent: None,
                    opaque: entry["opaque"] == true,
                });
            }
        }
        rows
    }

    /// The index in `structures` of the entry bound to `key`, among every key it binds
    /// (decision-22): the variant that applies at the selection, as for a function.
    pub fn structure_entry(&self, key: &str) -> Option<usize> {
        let nid = key.split(':').nth(1).unwrap_or("");
        let arm = self.selected_arm(nid).unwrap_or_else(|| {
            atlas_choices::scopes::declared_arm(self.shown_measured().ok(), Some(nid))
        });
        self.applying("structures", |s| names::bound_keys(s).contains(&key), arm)
    }

    // --- evidence -----------------------------------------------------------------------------------

    /// What was measured about a function, one line per fact, each with how it was learned. ⚠ A
    /// floor and a ceiling are shown apart, each with its own assumption, because they can disagree
    /// and the person naming the function is the one who has to notice.
    pub fn function_evidence(&self, nid: &str) -> Vec<String> {
        let record = self.record(nid);
        let mut out = vec![format!(
            "NID {nid} at {} — library {} — facts {}",
            fmt_value(&record["address"]),
            fmt_value(&record["library"]),
            self.fact_tag(nid)
        )];
        if record.is_null() {
            out.push(format!(
                "not exported at {}: nothing measured there (decision-29 §7)",
                self.selection.tag()
            ));
        }
        if let Some((tag, text)) = self.arm_line(nid) {
            out.push(format!("{tag} {text}"));
        }
        let waiting = self.pending(nid);
        if !waiting.is_empty() {
            out.push(format!(
                "pending, waiting for exact arity: {} — the names entry's list stays, and the \
                 header declares it () until the measurement fixes it (ABI-97)",
                waiting.join("; ")
            ));
        }
        if let Some(k) = self.lib.known.get(nid) {
            out.push(format!(
                "ps4libdoc name: {} — hashes to this NID; in dumps {}",
                k.name,
                k.firmware.as_deref().unwrap_or("none (known-names only)")
            ));
        }
        // ABI-66: the agreeing page, collapsed to a line near the top, since this panel does not
        // scroll; `m` expands it.
        let manuals = self.freebsd_manuals(nid);
        for (i, m) in manuals.iter().enumerate() {
            let which = if manuals.len() > 1 {
                format!(" ({} of {}: the trees' pages differ)", i + 1, manuals.len())
            } else {
                String::new()
            };
            out.push(format!(
                "documentation: FreeBSD's {} at {} — agrees in shape; m expands it{which}",
                m.page,
                m.trees.join(" and ")
            ));
        }
        let arity = &record["arity"];
        match &arity["floor"] {
            Value::Object(floor) => {
                out.push(format!(
                    "floor {} — {}",
                    fmt_value(&floor["value"]),
                    fmt_value(&floor["source"])
                ));
                out.push(format!("  assumes: {}", fmt_value(&floor["assumes"])));
                out.push(format!("  method: {}", fmt_value(&floor["method"])));
                out.extend(self.kernel_table_evidence(&arity["floor"]));
                out.extend(through_memory_evidence(&arity["floor"]));
                out.extend(through_operands_evidence(&arity["floor"]));
            }
            _ => out.push("floor: none measured".into()),
        }
        match &arity["ceiling"] {
            Value::Object(ceiling) => {
                let callers = ceiling["callers"].as_array().map_or(0, Vec::len);
                out.push(format!(
                    "ceiling {} — from {}; {} caller(s) agree: {}",
                    fmt_value(&ceiling["value"]),
                    fmt_value(&ceiling["source"]),
                    callers,
                    fmt_value(&ceiling["callers"])
                ));
                out.push(format!("  assumes: {}", fmt_value(&ceiling["assumes"])));
                out.push(format!("  method: {}", fmt_value(&ceiling["method"])));
            }
            _ => out.push("ceiling: none measured — no caller examined".into()),
        }
        // ABI-98: every ceiling says where it came from; a retail title's is not Sony's.
        for (key, what) in [
            ("float_arity", "float ceiling"),
            ("stack_arity", "stack ceiling"),
        ] {
            let ceiling = &record[key]["ceiling"];
            if ceiling.is_object() {
                out.push(format!(
                    "{what} {} — from {}",
                    fmt_value(&ceiling["value"]),
                    fmt_value(&ceiling["source"])
                ));
            }
        }
        match record["variadic"]["value"].as_bool() {
            Some(v) => out.push(format!(
                "variadic: {}",
                if v { "YES (prologue)" } else { "no (prologue)" }
            )),
            None => out.push("variadic: not read".into()),
        }
        for (key, value) in record["not_established"].as_object().into_iter().flatten() {
            out.push(format!("not established — {key}: {}", fmt_value(value)));
        }
        if record["wrapper"]["value"] == true {
            let nr = record["wrapper"]["syscall"].as_u64().unwrap_or(u64::MAX);
            let proto = self
                .syscalls
                .as_ref()
                .and_then(|(commit, t)| {
                    t.get(&nr).map(|s| {
                        format!("{} (syscalls.master:{} at {commit})", s.prototype, s.line)
                    })
                })
                .unwrap_or_default();
            out.push(format!("thin wrapper over syscall {nr} (ABI-5): {proto}"));
        }
        if let Some(callee) = record["errno_wrapper"]["callee_nid"].as_str() {
            let name = self
                .lib
                .known
                .get(callee)
                .map_or(callee, |k| k.name.as_str());
            out.push(format!(
                "errno wrapper (ABI-43): every argument goes to {name}; failure returns 0x80020000 | errno"
            ));
        }
        if let Some(callee) = record["forwarder"]["callee_nid"].as_str() {
            let name = self.forwarded_to(nid).unwrap_or_else(|| callee.to_string());
            out.push(format!(
                "forwarder (ABI-71, {}): every argument goes to {name}; returns {}",
                record["forwarder"]["shape"].as_str().unwrap_or("?"),
                record["forwarder"]["returns"].as_str().unwrap_or("?")
            ));
        }
        match self.freebsd_whole(nid) {
            Ok(w) => out.push(format!(
                "F copies the whole prototype from {}{}",
                w.from,
                self.pending_note(nid, &w)
            )),
            Err(e)
                if self.freebsd_proposal(nid).is_some() || record["wrapper"]["value"] == true =>
            {
                out.push(format!("F cannot copy: {}", e.0))
            }
            Err(_) => {}
        }
        for (label, proposal) in self.freebsd_proposals(nid) {
            match proposal {
                Ok((proto, source)) => out.push(format!(
                    "{label} prototype: {} {}({}{}) — {source}{}",
                    proto.returns.as_deref().unwrap_or("?"),
                    proto.name,
                    proto
                        .params
                        .iter()
                        .map(|p| format!("{} {}", p.ty, p.name.as_deref().unwrap_or("")))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if proto.variadic { ", ..." } else { "" },
                    if proto.variadic {
                        String::new()
                    } else {
                        let types: Vec<&str> = proto.params.iter().map(|p| p.ty.as_str()).collect();
                        pending_words(&self.pending_for(nid, &types))
                    }
                )),
                Err(wrong) => {
                    for w in wrong {
                        out.push(format!(
                            "{label}'s page disagrees, so nothing is proposed from it: {w}"
                        ));
                    }
                }
            }
        }
        for s in self.function_strings(nid) {
            out.push(format!("named in a string (ABI-42): {s}"));
        }
        out
    }

    /// What a floor owes FreeBSD's syscall table (decision-28, ABI-98): the floor the function's own
    /// code gives, each syscall row that counted an argument above it and whether an export
    /// corroborates that number, and how much of the floor the generator treats as exact.
    fn kernel_table_evidence(&self, floor: &Value) -> Vec<String> {
        let Some(table) = floor.get("kernel_table").filter(|t| t.is_object()) else {
            return Vec::new();
        };
        let own = match table["own_floor"].as_u64() {
            Some(n) => n.to_string(),
            None => "nothing".into(),
        };
        let mut out = vec![format!(
            "  FreeBSD's syscall table raised this floor (decision-28): the function's own code \
             gives {own}"
        )];
        for s in table["syscalls"].as_array().into_iter().flatten() {
            let row = match s["freebsd_name"].as_str() {
                Some(n) => format!("FreeBSD's {n}, arity {}", fmt_value(&s["kernel_arity"])),
                None => "in no row of FreeBSD's table".into(),
            };
            let by = match s["corroborated_by"].as_str() {
                Some(nid) => format!(
                    "corroborated by the export {}, which issues it and no other",
                    self.shown_name(nid)
                ),
                None => "⚠ UNCORROBORATED: Sony may have reused the number".into(),
            };
            out.push(format!(
                "  syscall {} ({row}) counted argument(s) {}: {by}",
                fmt_value(&s["nr"]),
                fmt_value(&s["arguments"])
            ));
        }
        let value = floor["value"].as_u64();
        let exact = atlas_measure::ingest::corroborated_floor(floor);
        if exact < value {
            out.push(format!(
                "  ⚠ only {} of this floor is exact: the generator declares nothing above it from \
                 the measurement alone",
                exact.unwrap_or(0)
            ));
        }
        out
    }

    /// What was measured about a function in short lines, a word and the fact (doc-5 §3.4). The
    /// assumption and the method of each are [`Self::function_evidence`]'s, which `d` opens. ⚠ An
    /// arity is a floor and a ceiling, each shown where measured, never one number.
    pub fn function_findings(&self, nid: &str) -> Vec<(&'static str, String)> {
        let record = self.record(nid);
        let mut out = Vec::new();
        if record.is_null() {
            out.push((
                "absent",
                format!("not exported at {}", self.selection.tag()),
            ));
            return out;
        }
        // decision-29 §5: the selected arm's own facts, beside the record's, which are the
        // declared arm's.
        if let Some((_, text)) = self.arm_line(nid) {
            out.push(("sdk arm", text));
        }
        let pair = |v: &Value, unit: &str| -> Option<String> {
            let floor = v["floor"]["value"].as_u64();
            let ceiling = v["ceiling"]["value"].as_u64();
            let callers = v["ceiling"]["callers"].as_array().map_or(0, Vec::len);
            // ABI-98: a floor FreeBSD's table raised says how much of it is exact (decision-28),
            // and a ceiling from a caller corpus names the corpus: a retail title is not Sony.
            let via = |side: &str| {
                let mut s = v[side]["via"]
                    .as_str()
                    .map_or(String::new(), |w| format!(" via {w}"));
                if side == "floor" && v["floor"]["kernel_table"].is_object() {
                    let exact = atlas_measure::ingest::corroborated_floor(&v["floor"]).unwrap_or(0);
                    if Some(exact) < floor {
                        s.push_str(&format!(
                            " (FreeBSD's table raised it; {exact} exact, uncorroborated above)"
                        ));
                    } else {
                        s.push_str(" (FreeBSD's table raised it, corroborated)");
                    }
                }
                if side == "ceiling" {
                    if let Some(corpus) = v["ceiling"]["source"]
                        .as_str()
                        .and_then(|t| t.split("measured/callers/").nth(1))
                        .and_then(|t| t.split('/').next())
                    {
                        s.push_str(&format!(" from {corpus}"));
                    }
                }
                s
            };
            let callers = if callers > 0 {
                format!(" ({callers} caller(s))")
            } else {
                String::new()
            };
            match (floor, ceiling) {
                (Some(f), Some(c)) => Some(format!(
                    "floor {f}{} .. ceiling {c}{}{callers}{unit}",
                    via("floor"),
                    via("ceiling")
                )),
                (Some(f), None) => Some(format!("floor {f}{} .. no ceiling{unit}", via("floor"))),
                (None, Some(c)) => Some(format!(
                    "no floor .. ceiling {c}{}{callers}{unit}",
                    via("ceiling")
                )),
                (None, None) => None,
            }
        };
        out.push((
            "arity",
            pair(&record["arity"], "").unwrap_or_else(|| "not measured".into()),
        ));
        out.push((
            "variadic",
            match record["variadic"]["value"].as_bool() {
                Some(true) => "yes (prologue)".into(),
                Some(false) => "no (prologue)".into(),
                None => "not read".into(),
            },
        ));
        if let Some(p) = pair(&record["float_arity"], " in xmm") {
            out.push(("float", p));
        }
        if let Some(p) = pair(&record["stack_arity"], " eightbytes") {
            out.push(("stack", p));
        }
        let by_position = |key: &str, value: &str, unit: &str| -> String {
            record[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|c| {
                    format!(
                        "#{} {}{unit}",
                        fmt_value(&c["position"]),
                        fmt_value(&c[value])
                    )
                })
                .collect::<Vec<_>>()
                .join(" · ")
        };
        for (label, key, value, unit) in [
            ("classes", "classes", "class", ""),
            ("callers", "caller_classes", "class", ""),
            ("widths", "widths", "bits", " bits"),
        ] {
            let text = by_position(key, value, unit);
            if !text.is_empty() {
                out.push((label, text));
            }
        }
        let mut by: Vec<String> = Vec::new();
        for r in record["returns"].as_array().into_iter().flatten() {
            let what = match (r["by"].as_str().unwrap_or("?"), r["bits"].as_u64()) {
                (b, Some(bits)) => format!("{b} {bits} bits"),
                (b, None) => b.to_string(),
            };
            if !by.contains(&what) {
                by.push(what);
            }
        }
        if !by.is_empty() {
            out.push(("returns", format!("rax last written by {}", by.join(", "))));
        }
        if record["wrapper"]["value"] == true {
            let nr = record["wrapper"]["syscall"].as_u64().unwrap_or(u64::MAX);
            let name = self
                .syscalls
                .as_ref()
                .and_then(|(_, t)| t.get(&nr))
                .and_then(|s| {
                    let head = &s.prototype[..s.prototype.find('(').unwrap_or(0)];
                    head.rsplit(' ').next().map(|n| n.trim_start_matches('*'))
                })
                .map_or(String::new(), |n| format!(" ({n})"));
            out.push(("wrapper", format!("thin wrapper over syscall {nr}{name}")));
        }
        if let Some(callee) = record["errno_wrapper"]["callee_nid"].as_str() {
            let name = self
                .lib
                .known
                .get(callee)
                .map_or(callee, |k| k.name.as_str());
            out.push((
                "wrapper",
                format!("errno template → {name}; failure 0x80020000 | errno"),
            ));
        }
        if let Some(callee) = record["forwarder"]["callee_nid"].as_str() {
            let name = self.forwarded_to(nid).unwrap_or_else(|| callee.to_string());
            out.push((
                "wrapper",
                format!(
                    "forwarder ({}) → {name}",
                    record["forwarder"]["shape"].as_str().unwrap_or("?")
                ),
            ));
        }
        match self.freebsd_whole(nid) {
            Ok(w) => out.push((
                "F",
                format!("copies {}{}", w.from, self.pending_note(nid, &w)),
            )),
            Err(e)
                if self.freebsd_proposal(nid).is_some() || record["wrapper"]["value"] == true =>
            {
                out.push(("F", format!("cannot copy: {}", e.0)))
            }
            Err(_) => {}
        }
        let missing: Vec<&str> = record["not_established"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k.as_str())
            .collect();
        if !missing.is_empty() {
            out.push(("unknown", missing.join(", ")));
        }
        // ABI-97, option D: the names entry's list, where the measurement does not yet fix it.
        let waiting = self.pending(nid);
        if !waiting.is_empty() {
            out.push((
                "pending",
                format!(
                    "waiting for exact arity: {}; the header declares it () until then",
                    waiting.join("; ")
                ),
            ));
        }
        out
    }

    /// The call sites a ceiling rests on, as its callers list names them.
    pub fn ceiling_callers(&self, nid: &str) -> Vec<String> {
        bounds(&self.lib.measured["functions"][nid], "arity")
            .ceiling
            .map(|c| c.callers)
            .unwrap_or_default()
    }

    /// What was measured about one argument position, for the line beside a parameter.
    pub fn param_evidence(&self, nid: &str, position: usize) -> String {
        let mut parts = Vec::new();
        // ABI-62: every suggestion, ranked, keyed by its digit, with its origins.
        let suggestions = self.suggestions(nid, position);
        if !suggestions.is_empty() {
            let list: Vec<String> = suggestions
                .iter()
                .map(|s| {
                    let mut from: Vec<&str> = Vec::new();
                    for b in &s.backing {
                        if !from.contains(&b.what.as_str()) {
                            from.push(&b.what);
                        }
                    }
                    let ty = s.ty.as_deref().map_or(String::new(), |t| format!("{t} "));
                    format!("{} {ty}{} ({})", s.rank, s.name, from.join(", "))
                })
                .collect();
            parts.push(format!(
                "suggests {}{}",
                list.join(" | "),
                if suggestions.iter().any(|s| s.conflict) {
                    " ⚠ they differ"
                } else {
                    ""
                }
            ));
        }
        // ABI-144: what it reaches after arithmetic, context and no name.
        for d in self.derived_context(nid, position) {
            parts.push(format!("derived: {d}"));
        }
        for d in self.ioctl_context(nid, position) {
            parts.push(format!("ioctl field: {d}"));
        }
        // ABI-48: structures already named that may be its type, `b` binding the first.
        let candidates = self.structure_candidates(nid, position);
        if !candidates.is_empty() {
            let list: Vec<String> = candidates
                .iter()
                .map(|c| {
                    let why: Vec<&str> = c.evidence.iter().map(|e| e.what.as_str()).collect();
                    let agrees = if c.contradictions.is_empty() {
                        "fields agree"
                    } else {
                        "⚠ contradicts its fields"
                    };
                    format!("{} {} ({}; {agrees})", c.rank, c.structure, why.join(", "))
                })
                .collect();
            parts.push(format!("may be {} — b binds 1", list.join(" | ")));
        }
        parts.push(self.param_measure(nid, position));
        parts.join(" · ")
    }

    /// What was measured about one argument position, without the suggestions: its width, its use
    /// and where it stands against the arity.
    pub fn param_measure(&self, nid: &str, position: usize) -> String {
        let record = &self.lib.measured["functions"][nid];
        let at = |key: &str, value: &str| {
            record[key]
                .as_array()
                .into_iter()
                .flatten()
                .find(|w| w["position"].as_u64() == Some(position as u64))
                .map(|w| fmt_value(&w[value]))
        };
        let mut parts = Vec::new();
        match at("widths", "bits") {
            Some(bits) => parts.push(format!("width {bits} bits")),
            None => parts.push("width not measured".into()),
        }
        if let Some(class) = at("classes", "class") {
            parts.push(format!("used as {class}"));
        }
        let arity = bounds(record, "arity");
        let floor = arity.floor.map(|f| f.value);
        let ceiling = arity.ceiling.map(|c| c.value);
        match (floor, ceiling) {
            (Some(f), _) if (position as u64) < f => parts.push(format!("within floor {f}")),
            (_, Some(c)) if (position as u64) >= c => parts.push(format!("⚠ past ceiling {c}")),
            (None, None) => parts.push("⚠ no arity measured".into()),
            _ => parts.push("beyond the floor".into()),
        }
        parts.join(" · ")
    }

    /// What was measured about a layout, one line per fact.
    pub fn structure_evidence(&self, key: &str) -> Vec<String> {
        let record = &self.lib.measured["structures"][key];
        if !record.is_object() {
            return vec!["bound to no measured layout: opaque, a forward declaration".into()];
        }
        let mut out = vec![format!(
            "{key} — argument {} of {}",
            fmt_value(&record["from"]["arg"]),
            fmt_value(&record["from"]["function_nid"])
        )];
        match &record["write_extent"] {
            Value::Object(size) => {
                out.push(format!("write extent {} bytes", fmt_value(&size["bytes"])));
                out.push(format!("  assumes: {}", fmt_value(&size["assumes"])));
                out.push(format!("  method: {}", fmt_value(&size["method"])));
            }
            _ => out.push(
                "write extent: none — no write seen; only `opaque: true` may be declared over it"
                    .into(),
            ),
        }
        // ABI-151: how far any access reached, a lower bound of the size and never the size.
        if let Value::Object(reach) = &record["access_extent"] {
            out.push(format!(
                "access extent {} bytes",
                fmt_value(&reach["bytes"])
            ));
            out.push(format!("  assumes: {}", fmt_value(&reach["assumes"])));
            out.push(format!("  method: {}", fmt_value(&reach["method"])));
        }
        for a in record["accesses"].as_array().into_iter().flatten() {
            out.push(format!(
                "access +{} width {} {} zero={} {} at {}",
                fmt_value(&a["offset"]),
                fmt_value(&a["width"]),
                fmt_value(&a["access"]),
                fmt_value(&a["zero"]),
                fmt_value(&a["evidence"]),
                fmt_value(&a["at"])
            ));
        }
        for h in record["holes"].as_array().into_iter().flatten() {
            out.push(format!(
                "hole +{} {} byte(s) — nothing reached it",
                fmt_value(&h["offset"]),
                fmt_value(&h["bytes"])
            ));
        }
        for (k, v) in record["not_established"].as_object().into_iter().flatten() {
            out.push(format!("not established — {k}: {}", fmt_value(v)));
        }
        // ABI-48, doc-5 §7.3: every layout a caller passed the same object to, and every other
        // layout the structure is bound to.
        for w in record["shared_objects"]["with"]
            .as_array()
            .into_iter()
            .flatten()
        {
            out.push(format!(
                "same object as {} at {} call site(s), e.g. {}{}",
                fmt_value(&w["key"]),
                fmt_value(&w["sites"]),
                fmt_value(&w["call_sites"][0]["caller"]),
                w["corpus"]
                    .as_str()
                    .map_or_else(String::new, |c| format!(" ({c})"))
            ));
        }
        if let Some(i) = self.structure_entry(key) {
            for other in names::bound_keys(&self.list("structures")[i]) {
                if other != key {
                    out.push(format!("also bound: {other}"));
                }
            }
        }
        out
    }

    /// The accesses that reached any byte of `[offset, offset + size)`, for the line beside a field.
    pub fn field_evidence(&self, key: &str, offset: u64, size: Option<u64>) -> String {
        let record = &self.lib.measured["structures"][key];
        let end = offset + size.unwrap_or(1).max(1);
        let hits: Vec<String> = record["accesses"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| {
                let (Some(o), Some(w)) = (a["offset"].as_u64(), a["width"].as_u64()) else {
                    return false;
                };
                o < end && offset < o + w
            })
            .map(|a| {
                format!(
                    "{} +{}/{}",
                    fmt_value(&a["access"]),
                    fmt_value(&a["offset"]),
                    fmt_value(&a["width"])
                )
            })
            .collect();
        let mut extent = record["write_extent"]["bytes"]
            .as_u64()
            .map_or_else(|| "no extent".to_string(), |b| format!("extent {b}"));
        if let Some(reach) = names::access_extent(record)
            .filter(|r| Some(*r) > record["write_extent"]["bytes"].as_u64())
        {
            extent.push_str(&format!(", accessed to {reach}"));
        }
        if hits.is_empty() {
            format!("no access reached it · {extent}")
        } else {
            format!("{} · {extent}", hits.join(", "))
        }
    }

    // --- edits: functions ---------------------------------------------------------------------------

    /// Name the function at `nid`. ⚠ Refused unless the name hashes to that NID: the check worth
    /// making at the moment of typing, because a misspelling is the commonest mistake and the
    /// slowest to find later.
    pub fn name_function(&mut self, nid: &str, name: &str) -> Result<(), Refusal> {
        let name = name.trim();
        self.name_check(nid, name)?;
        if self.function_entry(nid).is_some() {
            return Ok(());
        }
        self.list_mut("functions")?.push(json!({"function": name}));
        Ok(())
    }

    /// Whether `name` is the function's at `nid`: the check [`Self::name_function`] makes, asked
    /// as the name is typed (ABI-136.8). A sentence naming the NID it hashes to, or the refusal
    /// naming both hashes.
    pub fn name_check(&self, nid: &str, name: &str) -> Result<String, Refusal> {
        let name = name.trim();
        let hashed = atlas_shared::nid(name);
        if hashed != nid {
            return refuse(format!(
                "{name:?} hashes to {hashed}, not {nid}: that is not this function's name"
            ));
        }
        Ok(format!("✓ hashes to {nid}: the name is this export's"))
    }

    /// Write `source` on the entry `what` names under `selected` (a NID, or a measured layout's
    /// key), replacing whatever backed the same parts before.
    pub fn set_source(
        &mut self,
        selected: &str,
        what: Sourced,
        source: Value,
    ) -> Result<(), Refusal> {
        let entry = match what {
            Sourced::Function => self.function_mut(selected)?,
            Sourced::Structure => self.structure_mut(selected)?,
            Sourced::Param(i) => self
                .function_mut(selected)?
                .get_mut("params")
                .and_then(|p| p.get_mut(i))
                .and_then(Value::as_object_mut)
                .ok_or_else(|| Refusal("no such parameter".into()))?,
            Sourced::Field(i) => self
                .structure_mut(selected)?
                .get_mut("fields")
                .and_then(|p| p.get_mut(i))
                .and_then(Value::as_object_mut)
                .ok_or_else(|| Refusal("no such field".into()))?,
            Sourced::Arity => self
                .function_mut(selected)?
                .get_mut("arity")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| {
                    Refusal("choose the arity first: its source backs a number".into())
                })?,
        };
        put_source(entry, source);
        self.lib.touch();
        Ok(())
    }

    /// What the current library's names are now, for [`Self::restore`]: an edit of several steps
    /// taken back whole where a later step is refused (ABI-136.19).
    pub(crate) fn snapshot(&self) -> (Map<String, Value>, u64, bool) {
        (self.lib.names.clone(), self.lib.revision, self.lib.dirty)
    }

    /// The current library's edits whole, names and annotations, for [`Self::restore_edits`]: what
    /// an undo goes back to and a redo forward to (ATL-5.10b).
    pub fn edits(&self) -> Edits {
        Edits {
            library: self.library().to_string(),
            names: self.lib.names.clone(),
            annotations: self.lib.annotations.clone(),
            dirty: self.lib.dirty,
        }
    }

    /// `edits` put back, at a new revision; refused where they are another library's than the
    /// current one.
    pub fn restore_edits(&mut self, edits: Edits) -> Result<(), String> {
        if edits.library != self.library() {
            return Err(format!(
                "the edits are {}'s, and {} is open",
                edits.library,
                self.library()
            ));
        }
        self.lib.names = edits.names;
        self.lib.annotations = edits.annotations;
        self.lib.dirty = edits.dirty;
        self.lib.revision = next_revision();
        Ok(())
    }

    pub(crate) fn restore(&mut self, (names, revision, dirty): (Map<String, Value>, u64, bool)) {
        self.lib.names = names;
        self.lib.revision = revision;
        self.lib.dirty = dirty;
    }

    /// `source` written on the entry `what` names under `selected`, held to check's rules as a
    /// typed one is ([`Self::type_source`]).
    pub fn add_source(
        &mut self,
        selected: &str,
        what: Sourced,
        source: Value,
    ) -> Result<(), Refusal> {
        self.checked(|s| s.set_source(selected, what, source))
    }

    /// `edit` made, and taken back where it gives the names a contradiction they did not have by
    /// the rules [`names::document_faults`] runs — `check`'s own code, so the refusal is check's
    /// code and sentence (decision-35). A missing source is not refused here: it is what the next
    /// step asks for, and a save is refused without it.
    fn checked<R>(
        &mut self,
        edit: impl FnOnce(&mut Session) -> Result<R, Refusal>,
    ) -> Result<R, Refusal> {
        let mut had = names::document_faults(&self.lib.names, &self.lib.measured);
        let (before, revision, dirty) = (self.lib.names.clone(), self.lib.revision, self.lib.dirty);
        let out = edit(self)?;
        let now = names::document_faults(&self.lib.names, &self.lib.measured);
        let new = now.into_iter().find(|f| {
            match had
                .iter()
                .position(|h| h.code == f.code && h.message == f.message)
            {
                Some(i) => {
                    had.remove(i);
                    false
                }
                None => f.code != "missing-source",
            }
        });
        if let Some(f) = new {
            self.lib.names = before;
            self.lib.revision = revision;
            self.lib.dirty = dirty;
            return refuse(format!("{}: {}", f.code, f.message));
        }
        Ok(out)
    }

    /// A source a person typed for `parts` (`reading libSceIme.sprx 0x1a2b`). ⚠ Held to check's
    /// rules for a source: a measurement names nothing, a doc cites a run, a reading, a FreeBSD page
    /// or a Sony string, and a name from memory is exactly what decision-18 refuses.
    pub fn type_source(
        &mut self,
        selected: &str,
        what: Sourced,
        parts: &[&str],
        text: &str,
    ) -> Result<(), Refusal> {
        let source = names::parse_source(parts, text).map_err(Refusal)?;
        self.checked(|s| s.set_source(selected, what, source))
    }

    /// Set the doc of the function at `nid`, or of its parameter `param` (decision-24): one line of
    /// text, which then needs a source. Empty text removes the doc and its source. `Ok(true)` when a
    /// doc was set.
    pub fn set_doc(
        &mut self,
        nid: &str,
        param: Option<usize>,
        text: &str,
    ) -> Result<bool, Refusal> {
        let text = text.trim();
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            let entry = match param {
                None => entry,
                Some(i) => entry
                    .get_mut("params")
                    .and_then(|p| p.get_mut(i))
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| Refusal("no such parameter".into()))?,
            };
            unsource(entry, &[json!("doc")]);
            if text.is_empty() {
                entry.remove("doc");
            } else {
                entry.insert("doc".into(), json!(text));
            }
            s.lib.touch();
            Ok(!text.is_empty())
        })
    }

    /// Set what the manual page says of the function's return value (decision-33): one line, which
    /// then needs a source. Empty text removes it and its source. `Ok(true)` when one was set.
    pub fn set_returns_doc(&mut self, nid: &str, text: &str) -> Result<bool, Refusal> {
        let text = text.trim();
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            unsource(entry, &[json!("returns_doc")]);
            if text.is_empty() {
                entry.remove("returns_doc");
            } else {
                entry.insert("returns_doc".into(), json!(text));
            }
            s.lib.touch();
            Ok(!text.is_empty())
        })
    }

    /// One error of the function's manual page (decision-33), typed as `<code> <text>`: it replaces
    /// the error of that code, or is added after the others. A code alone removes its error, the
    /// others keeping their source; every other change asks the errors' source again. `Ok(true)`
    /// when the function has errors afterwards.
    pub fn set_error(&mut self, nid: &str, typed: &str) -> Result<bool, Refusal> {
        let typed = typed.trim();
        let (code, text) = typed.split_once(' ').unwrap_or((typed, ""));
        let text = text.trim();
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            let mut list: Vec<Value> = entry
                .get("errors")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let at = list.iter().position(|e| e["code"] == code);
            match (at, text.is_empty()) {
                (Some(i), true) => {
                    list.remove(i);
                }
                (None, true) => {
                    return refuse(format!("no error {code} to remove; type its text too"))
                }
                (Some(i), false) => list[i] = json!({"code": code, "text": text}),
                (None, false) => list.push(json!({"code": code, "text": text})),
            }
            // A change asks the source again; a removal keeps it for the errors left (ABI-136.19).
            if !text.is_empty() || list.is_empty() {
                unsource(entry, &[json!("errors")]);
            }
            if list.is_empty() {
                entry.remove("errors");
            } else {
                entry.insert("errors".into(), Value::Array(list));
            }
            let has = entry.contains_key("errors");
            s.lib.touch();
            Ok(has)
        })
    }

    /// Every function the headers declare, by name: every library of the catalog, as `check` reads
    /// them (`atlas_generate::manuals::declared_beside`), with `lib`'s names as edited in place of its
    /// file's; or `lib`'s alone without a catalog (decision-33).
    fn declared_functions_of(&self, lib: &Library) -> std::collections::BTreeSet<String> {
        let mut out: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        if let (Some(catalog), Some(external)) = (&self.catalog, &self.external) {
            if let Ok(d) = atlas_generate::manuals::declared_beside(
                &catalog.names_dir,
                &catalog.measured_dir,
                external,
                Some(lib.name()),
            ) {
                out.extend(d);
            }
        }
        let names: std::collections::BTreeMap<String, String> = lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        out.extend(
            atlas_generate::generate::measured_alone(&lib.measured, &lib.names, &names)
                .into_iter()
                .map(|(name, _)| name),
        );
        out.extend(
            lib.names["functions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e["function"].as_str())
                .map(str::to_string),
        );
        out
    }

    /// As [`Self::declared_functions_of`] the current library.
    fn declared_functions(&self) -> std::collections::BTreeSet<String> {
        self.declared_functions_of(&self.lib)
    }

    /// Add `name(section)` to the function's `see_also`, or remove it where it is there already
    /// (decision-33). ⚠ It names a function the headers declare or a page in a pinned FreeBSD tree
    /// (`atlas_choices::see_also::see_also_fault`, check's rule); anything else is refused. `Ok(true)` when
    /// it was added.
    pub fn toggle_see_also(&mut self, nid: &str, typed: &str) -> Result<bool, Refusal> {
        let typed = typed.trim();
        let present = self
            .function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["see_also"].as_array())
            .is_some_and(|l| l.iter().any(|s| s == typed));
        // Its shape is check_manual's, run by `checked`; where it has one, what it names is here.
        if let Some((name, section)) = atlas_external::page_ref(typed).filter(|_| !present) {
            let declared = self.declared_functions();
            let has_page = |n: &str, s: &str| self.docs.as_ref().is_ok_and(|d| d.has_page(n, s));
            if let Some(why) = atlas_choices::see_also::see_also_fault(
                name,
                section,
                &|n| declared.contains(n),
                &has_page,
            ) {
                return match &self.docs {
                    Err(missing) => refuse(format!("{missing}: {typed} cannot be checked")),
                    Ok(_) => refuse(format!("bad-see-also: {why}")),
                };
            }
        }
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            let mut list: Vec<Value> = entry
                .get("see_also")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if present {
                list.retain(|v| v != typed);
            } else {
                list.push(json!(typed));
            }
            if list.is_empty() {
                entry.remove("see_also");
            } else {
                entry.insert("see_also".into(), Value::Array(list));
            }
            s.lib.touch();
            Ok(!present)
        })
    }

    /// What `see_also` is offered for `nid`, each accepted only by a keypress (decision-33): the
    /// FreeBSD page the header's doc block matches, then the declared functions whose names share
    /// the longest start with this one's; none already listed, and never the function itself.
    pub fn see_also_proposals(&self, nid: &str) -> Vec<String> {
        let entry = self
            .function_entry(nid)
            .map(|i| &self.lib.names["functions"][i]);
        let own = entry
            .and_then(|e| e["function"].as_str())
            .map(str::to_string)
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.clone()))
            .unwrap_or_default();
        let listed: Vec<&str> = entry
            .and_then(|e| e["see_also"].as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut out = Vec::new();
        // decision-40: the page matched to the function, a person's match first.
        if let Some(m) = self.freebsd_match(nid) {
            out.push(m.reference());
        }
        let common = |n: &str| {
            own.chars()
                .zip(n.chars())
                .take_while(|(a, b)| a == b)
                .count()
        };
        let mut declared: Vec<String> = self
            .declared_functions()
            .into_iter()
            .filter(|n| *n != own)
            .collect();
        declared.sort_by_key(|n| std::cmp::Reverse(common(n)));
        out.extend(
            declared
                .into_iter()
                .take(8)
                .map(|n| format!("{n}({})", atlas_choices::see_also::SECTION)),
        );
        out.retain(|p| !listed.contains(&p.as_str()));
        out
    }

    /// The console runs recorded in hardware/ beside names/ (`hardware/<run>.json` or
    /// `hardware/<run>/run.json`), by id, oldest first: the sources a doc is expected to cite
    /// (decision-24).
    pub fn console_runs(&self) -> Vec<String> {
        atlas_measure::hardware::run_ids(&self.hardware_dir())
    }

    /// hardware/ beside names/.
    fn hardware_dir(&self) -> PathBuf {
        self.lib
            .path
            .as_path()
            .parent()
            .and_then(Path::parent)
            .unwrap_or(Path::new(""))
            .join("hardware")
    }

    /// Every tag of every console run that called `nid`, oldest run first, with the lines it logged
    /// (decision-26): matched by the name the record gives hashing to the NID.
    pub fn runs_calling(&self, nid: &str) -> Vec<&atlas_measure::hardware::RunCall> {
        self.runs
            .get_or_init(|| atlas_measure::hardware::run_calls(&self.hardware_dir()))
            .iter()
            .filter(|c| atlas_shared::nid(&c.function) == nid)
            .collect()
    }

    /// The runs that called `nid`, each once, oldest first: the console-run sources to offer for
    /// what is typed about it.
    pub fn runs_that_called(&self, nid: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .runs_calling(nid)
            .iter()
            .map(|c| c.run.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// The commit and the page:line of `proto`, from the pinned tree it was read from.
    fn freebsd_citation(
        &self,
        proto: &atlas_external::freebsd_man::Prototype,
    ) -> Result<(String, String), Refusal> {
        let label = self
            .freebsd
            .iter()
            .find(|(_, pages)| {
                pages
                    .get(&proto.name)
                    .is_some_and(|p| p.iter().any(|q| q == proto))
            })
            .map(|(label, _)| label.clone())
            .ok_or_else(|| Refusal("the page is in no pinned tree".into()))?;
        let commit = label.rsplit(' ').next().unwrap_or("").to_string();
        Ok((commit, format!("{}:{}", proto.page, proto.line)))
    }

    fn function_mut(&mut self, nid: &str) -> Result<&mut Map<String, Value>, Refusal> {
        let Some(i) = self.function_entry(nid) else {
            return refuse("name the function first: every other choice hangs on its name");
        };
        match self.list_mut("functions")?.get_mut(i) {
            Some(Value::Object(entry)) => Ok(entry),
            _ => refuse("that entry is not an object"),
        }
    }

    /// The integer arity a person chooses for the function at `nid` (decision-39), typed as a
    /// number; empty text removes it and its source. ⚠ Refused outside what is measured, by the
    /// range `ps4-abi check` holds it to ([`names::arity_choices`]): a bound believed wrong is a
    /// measurement to fix. A value typed anew drops the old one's source. `Ok(true)` when one was set.
    pub fn set_arity(&mut self, nid: &str, text: &str) -> Result<bool, Refusal> {
        let text = text.trim();
        let record = self.lib.measured["functions"][nid].clone();
        let entry = self.function_mut(nid)?;
        if text.is_empty() {
            entry.remove("arity");
            self.lib.touch();
            return Ok(false);
        }
        let Ok(n) = text.parse::<u64>() else {
            return refuse(format!(
                "{text:?} is not a number of integer arguments: type one of {}",
                arity_offer(&record)
            ));
        };
        if !record.is_object() {
            return refuse(
                "nothing measured this function, so nothing bounds an arity chosen for it \
                 (decision-39)",
            );
        }
        if !names::arity_choices(&record).contains(&n) {
            return refuse(format!(
                "{n} lies outside what is measured, {}: choose one of {}. A bound believed wrong \
                 is a measurement to fix, not a choice to override (decision-39)",
                names::bounds_phrase(&record),
                arity_offer(&record)
            ));
        }
        entry.insert("arity".into(), json!({ "value": n }));
        self.lib.touch();
        Ok(true)
    }

    /// What the arity step offers for the function at `nid` (decision-39): the values within the
    /// measured bounds, the bounds as words, the chosen value and its source, and why the
    /// measurement alone does not fix the number; `None` where nothing measured it.
    pub fn arity_choice(&self, nid: &str) -> Option<ArityChoice> {
        let record = &self.lib.measured["functions"][nid];
        if !record.is_object() {
            return None;
        }
        let entry = self
            .function_entry(nid)
            .map(|i| &self.lib.names["functions"][i]);
        let chosen = entry.and_then(names::chosen_arity);
        let cited = entry
            .map(|e| crate::cite::cited(&e["arity"], self.freebsd_trees()))
            .unwrap_or_default();
        let backed =
            entry.is_some_and(|e| names::backed_parts("arity", &e["arity"]).contains("arity"));
        Some(ArityChoice {
            values: names::arity_choices(record).collect(),
            bounds: names::bounds_phrase(record),
            exact: atlas_generate::generate::exact_integer_arity(record).ok(),
            open: atlas_generate::generate::exact_integer_arity(record)
                .err()
                .map(str::to_string),
            chosen,
            sourced: crate::workbench::sourced(&cited),
            cited,
            unsourced: if chosen.is_some() && !backed {
                vec!["arity".into()]
            } else {
                Vec::new()
            },
            settled: entry
                .and_then(|e| names::settled_arity(e, record))
                .is_some(),
        })
    }

    pub fn set_returns(&mut self, nid: &str, returns: &str) -> Result<(), Refusal> {
        let entry = self.function_mut(nid)?;
        entry.insert("returns".into(), json!(returns.trim()));
        unsource(entry, &[json!("returns")]);
        Ok(())
    }

    /// Set `flag`, one of [`FUNCTION_FLAGS`], on the function's entry, or clear it; any other word is
    /// refused, never written as a key names/ does not have (ABI-136.6).
    pub fn toggle_function_flag(&mut self, nid: &str, flag: &str) -> Result<(), Refusal> {
        if !FUNCTION_FLAGS.contains(&flag) {
            return refuse(format!(
                "{flag:?} is no flag of a function: one of {}",
                FUNCTION_FLAGS.join(", ")
            ));
        }
        toggle(self.function_mut(nid)?, flag);
        Ok(())
    }

    pub fn add_param(&mut self, nid: &str) -> Result<(), Refusal> {
        let entry = self.function_mut(nid)?;
        let params = entry.entry("params").or_insert_with(|| json!([]));
        if let Some(list) = params.as_array_mut() {
            // Unnamed: a name needs a source, and a new parameter has none yet (decision-18).
            list.push(json!({"type": "void *"}));
        }
        Ok(())
    }

    pub fn remove_param(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let entry = self.function_mut(nid)?;
        let declared = entry
            .get("params")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        if i >= declared {
            return refuse(format!(
                "no parameter {i}: {declared} declared, and a position not declared has nothing \
                 to remove"
            ));
        }
        if let Some(list) = entry.get_mut("params").and_then(Value::as_array_mut) {
            list.remove(i);
            if list.is_empty() {
                // An empty list would generate `(void)`; no list claims nothing.
                entry.remove("params");
            }
        }
        Ok(())
    }

    pub fn set_param(
        &mut self,
        nid: &str,
        i: usize,
        part: Part,
        text: &str,
    ) -> Result<(), Refusal> {
        let key = match part {
            Part::Name => "name",
            Part::Type => "type",
            Part::Offset => return refuse("a parameter has no offset"),
        };
        let param = self
            .function_mut(nid)?
            .get_mut("params")
            .and_then(|p| p.get_mut(i))
            .and_then(Value::as_object_mut);
        match param {
            Some(param) => {
                param.insert(key.into(), json!(text.trim()));
                unsource(param, &[json!(key)]);
                Ok(())
            }
            None => refuse("no such parameter"),
        }
    }

    pub fn toggle_param_unsure(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let param = self
            .function_mut(nid)?
            .get_mut("params")
            .and_then(|p| p.get_mut(i))
            .and_then(Value::as_object_mut);
        match param {
            Some(param) => {
                toggle(param, "unsure");
                Ok(())
            }
            None => refuse("no such parameter"),
        }
    }

    // --- edits: structures --------------------------------------------------------------------------

    /// Bind a structure name to the layout measured at `key`. With an extent it starts as one run of
    /// filler over all of it — the honest starting point, which the person then divides; without
    /// one it can only be opaque.
    pub fn name_structure(&mut self, key: &str, name: &str) -> Result<(), Refusal> {
        let name = name.trim();
        if name.is_empty() {
            return refuse("a structure needs a name");
        }
        if let Some(i) = self.structure_entry(key) {
            if let Some(entry) = self
                .list_mut("structures")?
                .get_mut(i)
                .and_then(Value::as_object_mut)
            {
                let old = entry.insert("structure".into(), json!(name));
                unsource(entry, &[json!("structure")]);
                // Its comments follow it (ABI-98).
                if let Some(old) = old {
                    self.lib.comments.rename("structures", &old, &json!(name));
                }
            }
            return Ok(());
        }
        let entry = match names::sizing_extent(&self.lib.measured["structures"][key]) {
            Some(extent) => json!({"structure": name, "measured": key, "fields": [filler(extent)]}),
            None => json!({"structure": name, "measured": key, "opaque": true}),
        };
        self.list_mut("structures")?.push(entry);
        Ok(())
    }

    fn structure_mut(&mut self, key: &str) -> Result<&mut Map<String, Value>, Refusal> {
        let Some(i) = self.structure_entry(key) else {
            return refuse("name the structure first");
        };
        match self.list_mut("structures")?.get_mut(i) {
            Some(Value::Object(entry)) => Ok(entry),
            _ => refuse("that entry is not an object"),
        }
    }

    /// Opaque drops the fields, which is what opaque means; un-opaque starts again from filler.
    pub fn toggle_opaque(&mut self, key: &str) -> Result<(), Refusal> {
        // The size of every layout it binds, as check takes it (decision-22).
        let extent = self
            .structure_entry(key)
            .and_then(|i| names::structure_size(&self.list("structures")[i], &self.lib.measured));
        let entry = self.structure_mut(key)?;
        if entry.get("opaque") == Some(&Value::Bool(true)) {
            let Some(extent) = extent else {
                return refuse(
                    "this layout has no measured extent, so opaque is the only honest declaration",
                );
            };
            entry.remove("opaque");
            entry.insert("fields".into(), json!([filler(extent)]));
        } else {
            entry.remove("fields");
            entry.insert("opaque".into(), json!(true));
        }
        Ok(())
    }

    /// Mark the structure bound to `key` ready, or unmark it (ABI-104): the person's judgement.
    pub fn toggle_structure_ready(&mut self, key: &str) -> Result<(), Refusal> {
        toggle(self.structure_mut(key)?, "ready");
        Ok(())
    }

    pub fn toggle_structure_unsure(&mut self, key: &str) -> Result<(), Refusal> {
        toggle(self.structure_mut(key)?, "unsure");
        Ok(())
    }

    pub fn add_field(&mut self, key: &str) -> Result<(), Refusal> {
        let entry = self.structure_mut(key)?;
        let fields = entry.entry("fields").or_insert_with(|| json!([]));
        let none = Default::default();
        let end = fields.as_array().into_iter().flatten().fold(0, |end, f| {
            let size = f["type"]
                .as_str()
                .and_then(|t| atlas_shared::types::type_size(t, &none))
                .unwrap_or(0);
            end.max(f["offset"].as_u64().unwrap_or(0) + size)
        });
        if let Some(list) = fields.as_array_mut() {
            // Named by its offset alone, which the layout's measurement backs; the placeholder
            // type needs a source once a person sets it (decision-18).
            list.push(
                json!({"offset": end, "name": format!("field{end}"), "type": "uint8_t[1]",
                             "sources": [{"for": ["name"], "kind": "measurement",
                                          "fact": format!("the offset, {end}")}]}),
            );
        }
        Ok(())
    }

    pub fn remove_field(&mut self, key: &str, i: usize) -> Result<(), Refusal> {
        if let Some(list) = self
            .structure_mut(key)?
            .get_mut("fields")
            .and_then(Value::as_array_mut)
        {
            if i < list.len() {
                list.remove(i);
            }
        }
        Ok(())
    }

    pub fn set_field(
        &mut self,
        key: &str,
        i: usize,
        part: Part,
        text: &str,
    ) -> Result<(), Refusal> {
        let value = match part {
            Part::Name => json!(text.trim()),
            Part::Type => json!(text.trim()),
            Part::Offset => match parse_offset(text) {
                Some(n) => json!(n),
                None => return refuse(format!("{text:?} is not an offset")),
            },
        };
        let key_name = match part {
            Part::Name => "name",
            Part::Type => "type",
            Part::Offset => "offset",
        };
        let field = self
            .structure_mut(key)?
            .get_mut("fields")
            .and_then(|f| f.get_mut(i))
            .and_then(Value::as_object_mut);
        match field {
            Some(field) => {
                field.insert(key_name.into(), value);
                if key_name != "offset" {
                    unsource(field, &[json!(key_name)]);
                }
                Ok(())
            }
            None => refuse("no such field"),
        }
    }

    /// The fields of the structure bound to `key`, all at once: what a split, a merge or a taken type
    /// on the structure screen writes (ABI-68). Nothing here checks them; `check` does, on save.
    pub fn replace_fields(&mut self, key: &str, fields: Vec<Value>) -> Result<(), Refusal> {
        let entry = self.structure_mut(key)?;
        if entry.get("opaque") == Some(&Value::Bool(true)) {
            return refuse("an opaque structure has no fields: o makes it complete first");
        }
        entry.insert("fields".into(), Value::Array(fields));
        self.lib.touch();
        Ok(())
    }

    /// The definition of the structure bound to `key` the generator would write now, part by part,
    /// or why there is none (doc-5 §7.3): the generator's own code.
    pub fn structure_definition(
        &self,
        key: &str,
    ) -> Result<atlas_generate::generate::Declaration, String> {
        let i = self
            .structure_entry(key)
            .ok_or("no structure is bound to this layout")?;
        let name = self.list("structures")[i]["structure"]
            .as_str()
            .unwrap_or("");
        atlas_generate::generate::structure_definition(&self.lib.names, name)
    }

    /// The block the header will carry for the structure bound to `key`, every `_Static_assert`
    /// with it, or why it carries none: the generator's own code (doc-5 §7.3).
    pub fn structure_block(&self, key: &str) -> Result<Vec<String>, String> {
        let i = self
            .structure_entry(key)
            .ok_or("no structure is bound to this layout")?;
        let name = self.list("structures")[i]["structure"]
            .as_str()
            .unwrap_or("");
        let names_dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        atlas_generate::generate::structure_block(
            &self.lib.measured,
            &self.lib.names,
            name,
            &atlas_generate::generate::names_input(names_dir, self.library()),
        )
    }

    pub fn toggle_field_unsure(&mut self, key: &str, i: usize) -> Result<(), Refusal> {
        let field = self
            .structure_mut(key)?
            .get_mut("fields")
            .and_then(|f| f.get_mut(i))
            .and_then(Value::as_object_mut);
        match field {
            Some(field) => {
                toggle(field, "unsure");
                Ok(())
            }
            None => refuse("no such field"),
        }
    }

    // --- FreeBSD's structures (decision-20) ---------------------------------------------------------

    /// The type FreeBSD gives argument `arg` of `nid`, from a prototype that agrees with the
    /// measurement, and where that prototype is.
    fn freebsd_param_type(&self, nid: &str, arg: usize) -> Option<(String, String)> {
        if let Ok((whole, _)) = self.freebsd_prototype(nid) {
            if let Some((_, ty, _)) = whole_param(&whole, arg) {
                return Some((ty.clone(), whole.from));
            }
        }
        let (proto, _) = self.freebsd_proposal(nid)?;
        let p = page_param(&proto.params, arg)?;
        Some((p.ty.clone(), format!("{} ({})", proto.name, proto.page)))
    }

    /// For the layout measured at `key`: the structure FreeBSD's prototype says the argument points
    /// to, from each pinned tree's headers, with the fields it proposes where every measured access
    /// and the extent agree with it, else every way they disagree.
    pub fn freebsd_layout_proposals(
        &self,
        key: &str,
    ) -> Result<Vec<(String, LayoutProposal)>, LayoutRefusal> {
        let record = &self.lib.measured["structures"][key];
        let (Some(nid), Some(arg)) = (
            record["from"]["function_nid"].as_str(),
            record["from"]["arg"].as_u64(),
        ) else {
            return Err(LayoutRefusal::NotAnArgument(key.to_string()));
        };
        let Some((ty, from)) = self.freebsd_param_type(nid, arg as usize) else {
            return Err(LayoutRefusal::NoPrototype);
        };
        let Some((trees, llvm)) = &self.headers else {
            return Err(LayoutRefusal::NotPinned);
        };
        let mut out = Vec::new();
        for tree in trees {
            let proposal = match atlas_external::freebsd_layout::read(tree, llvm, &ty) {
                Ok(layout) => {
                    let wrong = atlas_choices::layout::disagreements(&layout, record);
                    if wrong.is_empty() {
                        let fields = atlas_choices::layout::fields(&layout, record);
                        Ok((layout, fields))
                    } else {
                        Err(wrong)
                    }
                }
                Err(e) => Err(vec![format!("`{ty}` from {from}: {e}")]),
            };
            out.push((tree.label(), proposal));
        }
        Ok(out)
    }

    /// The first pinned tree, in pins.toml's order, whose structure the layout at `key` agrees
    /// with; else a refusal naming every disagreement.
    pub fn freebsd_layout_proposal(
        &self,
        key: &str,
    ) -> Result<(atlas_external::freebsd_layout::Layout, Vec<Value>), LayoutRefusal> {
        let mut why = Vec::new();
        for (label, proposal) in self.freebsd_layout_proposals(key)? {
            match proposal {
                Ok(found) => return Ok(found),
                Err(wrong) => why.extend(wrong.into_iter().map(|w| format!("{label}: {w}"))),
            }
        }
        Err(LayoutRefusal::Disagrees(why))
    }

    /// Write [`Self::freebsd_layout_proposal`]'s fields over the structure bound to `key`, each with
    /// its `freebsd` source, and say where they came from in the structure's note. The layout must
    /// be named first: FreeBSD's tag is libc's, and a second definition beside libc's would not
    /// compile (decision-17).
    pub fn accept_freebsd_layout(&mut self, key: &str) -> Result<String, Refusal> {
        if self.structure_entry(key).is_none() {
            return refuse(
                "name the structure first: FreeBSD's tag is libc's, and a second definition beside \
                 libc's would not compile (decision-17)",
            );
        }
        let (layout, fields) = self.freebsd_layout_proposal(key)?;
        let what = format!(
            "struct {} ({} at {})",
            layout.tag,
            layout.at(layout.line),
            layout.tree
        );
        let note = format!(
            "Fields proposed from FreeBSD's {what}, laid out for amd64 by the pinned clang, agreeing \
             with every measured access and the extent (decision-20), accepted by a person."
        );
        let entry = self.structure_mut(key)?;
        entry.remove("opaque");
        entry.insert("fields".into(), json!(fields));
        let note = match entry.get("note").and_then(Value::as_str) {
            Some(old) if !old.contains(&note) => format!("{old} {note}"),
            Some(old) => old.to_string(),
            None => note,
        };
        entry.insert("note".into(), json!(note));
        self.lib.touch();
        Ok(what)
    }

    // --- one structure, many parameters (ABI-48, decision-22) ---------------------------------------

    /// The measured key of argument `position` of `nid`: where its layout is, or would be, recorded.
    pub fn layout_key(&self, nid: &str, position: usize) -> String {
        format!("{}:{nid}:arg{position}", self.library())
    }

    /// Whether argument `position` of `nid` is a pointer by some evidence: a layout measured through
    /// it, a measured address class, or a pointer type in the names file.
    fn is_pointer_param(&self, nid: &str, position: usize) -> bool {
        let measured = &self.lib.measured;
        let classed = measured["functions"][nid]["classes"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| c["position"].as_u64() == Some(position as u64) && c["class"] == "pointer");
        let typed = self.function_entry(nid).is_some_and(|i| {
            self.list("functions")[i]["params"][position]["type"]
                .as_str()
                .is_some_and(atlas_shared::types::is_pointer)
        });
        measured["structures"][self.layout_key(nid, position)].is_object() || classed || typed
    }

    /// The type FreeBSD's prototype gives argument `arg` of `nid`, where it agrees with the
    /// measurement, with a `freebsd` source at the prototype.
    fn freebsd_param_source(&self, nid: &str, arg: usize) -> Option<(String, Value)> {
        if let Ok((whole, _)) = self.freebsd_prototype(nid) {
            if let Some((_, ty, source)) = whole_param(&whole, arg) {
                return Some((ty.clone(), source.clone()));
            }
        }
        let (proto, _) = self.freebsd_proposal(nid)?;
        let p = page_param(&proto.params, arg)?;
        let (commit, at) = self.freebsd_citation(&proto).ok()?;
        Some((
            p.ty.clone(),
            json!({"kind": "freebsd", "commit": commit, "at": at}),
        ))
    }

    /// Every structure already named that may be the type of pointer argument `position` of `nid`,
    /// with its evidence (ABI-48): a caller passing one object to both in one run, and FreeBSD's
    /// prototypes giving both one type name. Each says whether its fields agree with this layout,
    /// which filters and proves nothing. Nothing is listed for an argument already bound, or not a
    /// pointer, and a structure with no evidence is not listed at all.
    pub fn structure_candidates(&self, nid: &str, position: usize) -> Vec<Candidate> {
        let key = self.layout_key(nid, position);
        if !self.is_pointer_param(nid, position) || self.structure_entry(&key).is_some() {
            return Vec::new();
        }
        let measured = &self.lib.measured;
        let mine = self
            .freebsd_param_source(nid, position)
            .and_then(|(ty, source)| Some((pointee(&ty)?, ty, source)));
        let mut out = Vec::new();
        for (i, entry) in self.list("structures").iter().enumerate() {
            let Some(name) = entry["structure"].as_str() else {
                continue;
            };
            let keys: Vec<String> = names::bound_keys(entry)
                .into_iter()
                .map(str::to_string)
                .collect();
            let mut evidence = Vec::new();
            for w in measured["structures"][&key]["shared_objects"]["with"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|w| {
                    w["key"]
                        .as_str()
                        .is_some_and(|k| keys.iter().any(|b| b == k))
                })
            {
                let (caller, other) = (
                    w["call_sites"][0]["caller"].as_str().unwrap_or(""),
                    w["call_sites"][0]["other"].as_str().unwrap_or(""),
                );
                // A call site's id is `<image>:fn_<function>:<address>`.
                let mut parts = caller.rsplitn(3, ':');
                let (at, _, image) = (parts.next(), parts.next(), parts.next());
                let (Some(at), Some(image)) = (at, image) else {
                    continue;
                };
                let other_key = fmt_value(&w["key"]);
                let sites = fmt_value(&w["sites"]);
                evidence.push(Kin {
                    kind: Kinship::SharedObject,
                    what: format!("one object with {other_key} at {sites} call site(s)"),
                    source: json!({"for": ["binding"], "key": key, "kind": "call-site",
                        "image": image, "at": at,
                        "note": format!("the call at {caller} passes the object the call at \
                                         {other} passes to {other_key}, in one run: {sites} call \
                                         site(s), structures.{key}.shared_objects (ABI-48)")}),
                });
            }
            if let Some((tag, ty, source)) = &mine {
                for k in &keys {
                    let from = &measured["structures"][k]["from"];
                    let (Some(other_nid), Some(arg)) =
                        (from["function_nid"].as_str(), from["arg"].as_u64())
                    else {
                        continue;
                    };
                    let Some((theirs, _)) = self.freebsd_param_source(other_nid, arg as usize)
                    else {
                        continue;
                    };
                    if pointee(&theirs).as_ref() != Some(tag) {
                        continue;
                    }
                    let mut source = source.clone();
                    source["for"] = json!(["binding"]);
                    source["key"] = json!(key);
                    source["note"] = json!(format!(
                        "FreeBSD's prototypes give this argument `{ty}` and the argument at {k} \
                         `{theirs}`: one type, {tag} (decision-15, decision-20)"
                    ));
                    evidence.push(Kin {
                        kind: Kinship::SameFreeBsdType,
                        what: format!("FreeBSD's {tag} at {k}"),
                        source,
                    });
                    break;
                }
            }
            let Some(best) = evidence.iter().min_by_key(|e| e.kind) else {
                continue;
            };
            let contradictions = self.binding_contradictions(i, &key, &best.source);
            evidence.sort_by_key(|e| e.kind);
            out.push(Candidate {
                rank: 0,
                structure: name.to_string(),
                keys,
                evidence,
                contradictions,
            });
        }
        // Agreeing first, then by the strongest evidence, then by name.
        out.sort_by(|a, b| {
            let rank = |c: &Candidate| {
                (
                    !c.contradictions.is_empty(),
                    c.evidence.first().map(|e| e.kind),
                    c.structure.clone(),
                )
            };
            rank(a).cmp(&rank(b))
        });
        for (i, c) in out.iter_mut().enumerate() {
            c.rank = i + 1;
        }
        out
    }

    /// What `check` would refuse, and does not now, if structure entry `i` were bound to `key` with
    /// `source`: the layout's contradictions with the fields, the size and the other layouts.
    fn binding_contradictions(&self, i: usize, key: &str, source: &Value) -> Vec<String> {
        let name = self.list("structures")[i]["structure"]
            .as_str()
            .unwrap_or("");
        let mine = |faults: Vec<Fault>| -> Vec<String> {
            faults
                .into_iter()
                .filter(|f| {
                    f.at.starts_with(&format!("structures.{name}"))
                        || f.at.starts_with(&format!("structures[{i}]"))
                })
                .map(|f| format!("{} {}: {}", f.at, f.code, f.message))
                .collect()
        };
        let before = mine(names::check_all(
            &self.lib.names,
            Some(&self.lib.measured),
            None,
            &[],
            self.tools.headers(),
        ));
        let mut doc = self.lib.names.clone();
        if let Some(entry) = doc
            .get_mut("structures")
            .and_then(|s| s.get_mut(i))
            .and_then(Value::as_object_mut)
        {
            bind(entry, key, source.clone());
        }
        mine(names::check_all(
            &doc,
            Some(&self.lib.measured),
            None,
            &[],
            self.tools.headers(),
        ))
        .into_iter()
        .filter(|f| !before.contains(f))
        .collect()
    }

    /// Bind argument `position` of `nid` to candidate `rank` of [`Self::structure_candidates`], with
    /// its strongest evidence as the binding's source (decision-22, decision-18). Refused where the
    /// layout contradicts the structure: `check` would refuse the file. Returns the structure's name.
    pub fn bind_structure(
        &mut self,
        nid: &str,
        position: usize,
        rank: usize,
    ) -> Result<String, Refusal> {
        let candidates = self.structure_candidates(nid, position);
        let Some(c) = candidates.into_iter().find(|c| c.rank == rank) else {
            return refuse(format!(
                "no named structure {rank} with evidence for this argument: a caller passing one \
                 object to both, or FreeBSD's same type name (ABI-48)"
            ));
        };
        if let Some(first) = c.contradictions.first() {
            return refuse(format!(
                "{} is not this layout: {} contradiction(s), first {first}",
                c.structure,
                c.contradictions.len()
            ));
        }
        let key = self.layout_key(nid, position);
        let Some(i) = self
            .list("structures")
            .iter()
            .position(|s| s["structure"].as_str() == Some(c.structure.as_str()))
        else {
            return refuse("the structure is no longer named");
        };
        let source = c.evidence[0].source.clone();
        match self.list_mut("structures")?.get_mut(i) {
            Some(Value::Object(entry)) => bind(entry, &key, source),
            _ => return refuse("that entry is not an object"),
        }
        Ok(c.structure)
    }
}

/// `key` added to the layouts `entry` binds, and `source` as the binding's, replacing an older
/// source binding the same key (decision-22).
fn bind(entry: &mut Map<String, Value>, key: &str, source: Value) {
    let keys: Vec<Value> = match entry.remove("measured") {
        Some(Value::String(k)) => vec![json!(k)],
        Some(Value::Array(list)) => list,
        _ => Vec::new(),
    };
    let mut keys = keys;
    if !keys.iter().any(|k| k == key) {
        keys.push(json!(key));
    }
    let measured = if keys.len() == 1 {
        keys.remove(0)
    } else {
        Value::Array(keys)
    };
    entry.insert("measured".into(), measured);
    let list = entry.entry("sources").or_insert_with(|| json!([]));
    if let Some(list) = list.as_array_mut() {
        list.retain(|s| s["key"] != key);
        list.push(source);
    }
}

/// What a pointer type points to, when that is a structure or a typedef name: `struct stat *` is
/// `struct stat`. A pointer to a scalar, to `void` or to another pointer names no structure.
fn pointee(ty: &str) -> Option<String> {
    let words: Vec<&str> = ty
        .split_whitespace()
        .flat_map(|w| w.split_inclusive('*'))
        .map(|w| w.trim_end_matches('*'))
        .filter(|w| {
            !w.is_empty() && !matches!(*w, "const" | "volatile" | "restrict" | "__restrict")
        })
        .collect();
    if ty.matches('*').count() != 1 || !ty.trim_end().ends_with('*') {
        return None;
    }
    let base = words.join(" ");
    let scalar =
        atlas_shared::types::type_size(&base, &Default::default()).is_some() || base == "void";
    (!scalar && !base.is_empty()).then_some(base)
}

// --- annotations: unexported functions and locals (decision-38, ABI-153) ---------------------------

/// Why an image has no annotations a person can edit: the session was given no annotations/.
const NO_ANNOTATIONS: &str =
    "no annotations/ was given: a person's names for Sony's code live there (decision-38)";

impl Session {
    /// What the annotations file of the image `measured` was measured from says, where the session
    /// has annotations/ and the file exists; `Err` where it is refused (another image's sha256), and
    /// then nothing of it applies (decision-38).
    pub fn annotations_for(
        &self,
        measured: &Value,
    ) -> Option<Result<atlas_choices::annotations::Annotations, String>> {
        let f = self.lib.annotations_of(measured)?;
        f.exists().then(|| f.annotations())
    }

    /// The names of the unexported functions of the image `measured` was measured from, as its
    /// annotations give them; none where its file is refused or absent (decision-38).
    pub fn labels_of(&self, measured: &Value) -> std::collections::BTreeMap<u64, String> {
        match self.annotations_for(measured) {
            Some(Ok(a)) => a.labels,
            _ => Default::default(),
        }
    }

    /// The path of the annotations file of the image `measured` was measured from.
    pub fn annotations_path(&self, measured: &Value) -> Option<PathBuf> {
        self.lib
            .annotations_of(measured)
            .map(|f| f.path.as_path().to_path_buf())
    }

    /// `edit` tried on the current library's annotations, `read` over the session as it then is,
    /// and what `edit` changed put back (ABI-136.24): the files and the revision, so nothing of the
    /// trial is kept, saved or counted as unsaved. A refused edit reads nothing.
    pub fn trial<R>(
        &mut self,
        edit: impl FnOnce(&mut Session) -> Result<(), Refusal>,
        read: impl FnOnce(&Session) -> R,
    ) -> Result<R, Refusal> {
        let (files, revision) = (self.lib.annotations.clone(), self.lib.revision);
        let out = edit(self).map(|()| read(self));
        self.lib.annotations = files;
        self.lib.revision = revision;
        out
    }

    /// The annotations file of the image shown (decision-29 §7: the selected firmware's), to edit.
    fn shown_annotations(&mut self) -> Result<&mut annotations::File, Refusal> {
        let sha = self
            .shown_measured()
            .map_err(Refusal)?
            .get("image")
            .and_then(|i| i["sha256"].as_str())
            .unwrap_or("")
            .to_string();
        if self.annotations_root.is_none() {
            return refuse(NO_ANNOTATIONS);
        }
        self.lib.revision = next_revision();
        self.lib
            .annotations
            .iter_mut()
            .find(|f| f.sha256() == sha)
            .ok_or_else(|| Refusal(format!("no annotations file is open for the image {sha}")))
    }

    fn shown_file(&self) -> Option<&annotations::File> {
        self.lib.annotations_of(self.shown_measured().ok()?)
    }

    /// The name a person gave the unexported function start at `address` of the image shown.
    pub fn label(&self, address: u64) -> Option<String> {
        let f = self.shown_file()?;
        f.annotations().ok()?;
        f.label(address)
    }

    /// The source a name's prompt offers: a reading of the image shown at `address`.
    pub fn label_reading(&self, address: u64) -> String {
        let image = self
            .shown_measured()
            .unwrap_or(&self.lib.measured)
            .get("image")
            .and_then(|i| i["name"].as_str())
            .unwrap_or("<image>")
            .to_string();
        format!("reading {image} {address:#x}")
    }

    /// Name the unexported function start at `address` (ABI-76, decision-38) in the annotations of
    /// the image shown; an empty name removes the name. ⚠ Refused at an export's address, whose
    /// name is forced by its NID, and for a name that is not a C identifier or that names another
    /// address already: `check`'s refusals, by check's own code, made at the moment of typing.
    /// Returns whether a name stands at `address` now.
    pub fn set_label(&mut self, address: u64, name: &str) -> Result<bool, Refusal> {
        self.shown_annotations()?.set_label(address, name)
    }

    /// A source a person typed for the name at `address`: like any typed name, it cites an address,
    /// a run or a commit (decision-18), by check's rule for a source.
    pub fn type_label_source(&mut self, address: u64, text: &str) -> Result<(), Refusal> {
        let source = names::parse_source(&["name"], text).map_err(Refusal)?;
        self.shown_annotations()?.source_label(address, source)
    }

    /// The name and the type a person gave the local at `storage` of the function at `function`
    /// of the image shown.
    pub fn local(
        &self,
        function: u64,
        storage: atlas_choices::annotations::Storage,
    ) -> Option<(String, Option<String>)> {
        self.shown_file()?.local(function, storage)
    }

    /// The local's `part` (`Part::Name` or `Part::Type`) set to `text`, in the annotations of the
    /// image shown: an empty name removes the entry, an empty type the type. Held to check's rules
    /// as it is typed. Whether an entry stands now.
    pub fn set_local(
        &mut self,
        function: u64,
        storage: atlas_choices::annotations::Storage,
        part: Part,
        text: &str,
    ) -> Result<bool, Refusal> {
        let part = match part {
            Part::Name => "name",
            Part::Type => "type",
            Part::Offset => return refuse("a local is keyed by its storage, which is not edited"),
        };
        self.shown_annotations()?
            .set_local(function, storage, part, text)
    }

    /// A source a person typed for the local's `part`.
    pub fn type_local_source(
        &mut self,
        function: u64,
        storage: atlas_choices::annotations::Storage,
        part: Part,
        text: &str,
    ) -> Result<(), Refusal> {
        let part = if part == Part::Type { "type" } else { "name" };
        let source = names::parse_source(&[part], text).map_err(Refusal)?;
        self.shown_annotations()?
            .source_local(function, storage, source)
    }

    /// The source a local's prompt offers: a reading of the image at the instruction that writes a
    /// register, else at the function's start.
    pub fn local_reading(
        &self,
        function: u64,
        storage: atlas_choices::annotations::Storage,
    ) -> String {
        match storage {
            atlas_choices::annotations::Storage::Register { at, .. } => self.label_reading(at),
            atlas_choices::annotations::Storage::Stack { .. } => self.label_reading(function),
        }
    }
}

/// The type of parameter `j` of the function `nid` in a names document, where a source backs it, and
/// that source described.
fn typed_param(names: &Map<String, Value>, nid: &str, j: usize) -> Option<(String, String)> {
    let entry = names["functions"].as_array()?.iter().find(|e| {
        e["function"]
            .as_str()
            .is_some_and(|n| atlas_shared::nid(n) == nid)
    })?;
    let param = &entry["params"][j];
    let ty = param["type"].as_str()?;
    let whence = names::describe_sources(param)
        .into_iter()
        .find(|s| s.split(':').next().is_some_and(|f| f.contains("type")))?;
    Some((ty.to_string(), whence))
}

/// The name a structure proposal gives for a pointer type: [`pointee`], its `struct` tag's word.
fn proposed_structure(ty: &str) -> Option<String> {
    let base = pointee(ty)?;
    let name = base.strip_prefix("struct ").unwrap_or(&base).trim();
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_')
        .then(|| name.to_string())
}

/// One run of filler over a whole measured extent, backed by that measurement: the starting point a
/// person divides.
fn filler(extent: u64) -> Value {
    json!({"offset": 0, "name": "unmeasured0", "type": format!("uint8_t[{extent}]"),
           "sources": [{"for": ["name", "type"], "kind": "measurement",
                        "fact": format!("the measured extent, {extent} bytes")}]})
}

/// `true` when absent, absent when `true`: a flag is either set or not written.
fn toggle(entry: &mut Map<String, Value>, flag: &str) {
    if entry.get(flag) == Some(&Value::Bool(true)) {
        entry.remove(flag);
    } else {
        entry.insert(flag.into(), json!(true));
    }
}

fn parse_offset(text: &str) -> Option<u64> {
    let t = text.trim();
    match t.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => t.parse().ok(),
    }
}

// --- versions (decision-29 §7, ABI-119) --------------------------------------------------------------

/// The codes of `atlas_choices::scopes::scope_faults`: a `when` itself refused, not the entry it scopes.
const SCOPE_CODES: &[&str] = &[
    "bad-when",
    "when-firmware-not-measured",
    "when-sdk-not-a-gate",
    "when-covers-nothing",
    "when-over-agreeing-facts",
    "unscoped-twice",
    "overlapping-scopes",
];

impl Session {
    /// The index in `section` of the entry `mine` picks that applies under the selection: a `when`
    /// variant covering it, else the one with no `when`: `atlas_choices::scopes::resolve`'s rule. `arm` is
    /// the selected arm, else the function's declared one.
    fn applying(
        &self,
        section: &str,
        mine: impl Fn(&Value) -> bool,
        arm: atlas_choices::scopes::Arm,
    ) -> Option<usize> {
        let list = self.list(section);
        let firmware = &self.selection.firmware;
        list.iter()
            .position(|e| {
                mine(e)
                    && e.get("when")
                        .is_some_and(|w| atlas_generate::versions::covers(w, firmware, arm))
            })
            .or_else(|| list.iter().position(|e| mine(e) && e.get("when").is_none()))
    }

    /// What is looked at: the platform, the firmware and the arm.
    pub fn selection(&self) -> &atlas_generate::versions::Selection {
        &self.selection
    }

    /// The firmwares measured for this library on the selected platform, oldest first; the last is
    /// the declared one.
    pub fn firmwares(&self) -> Vec<String> {
        if self.lib.firmwares.is_empty() {
            vec![self.lib.reference.clone()]
        } else {
            self.lib.firmwares.clone()
        }
    }

    /// The declared version's firmware: the newest (decision-29 §3).
    pub fn declared(&self) -> String {
        self.lib.declared().to_string()
    }

    /// The platforms with a root: PS4, and PS5 where `measured/ps5/` is (decision-29 §1).
    pub fn platforms(&self) -> Vec<String> {
        let mut out = vec![atlas_shared::measured::DEFAULT_PLATFORM.to_string()];
        if let Some(c) = &self.catalog {
            for p in atlas_shared::roots::PLATFORMS.iter().skip(1) {
                if c.base.0.join(p).is_dir() {
                    out.push(p.to_string());
                }
            }
        }
        if !out.contains(&self.lib.platform) {
            out.push(self.lib.platform.clone());
        }
        out
    }

    /// The names file open, as the bar names it.
    pub fn names_file(&self) -> String {
        self.lib.path.as_path().display().to_string()
    }

    /// The selected firmware's measurement of the current library, as the generator reads it, or
    /// why there is none.
    pub fn shown_measured(&self) -> Result<&Value, String> {
        let fw = &self.selection.firmware;
        if *fw == self.lib.declared() {
            return Ok(&self.lib.measured);
        }
        self.lib
            .older
            .iter()
            .find(|(f, _)| f == fw)
            .map(|(_, d)| d)
            .ok_or_else(|| {
                format!(
                    "{} is not measured at {}: no root of that firmware holds it",
                    self.library(),
                    self.selection.tag()
                )
            })
    }

    /// Whether `measured` is the platform's reference image, the one names/' addresses are in
    /// (decision-29 §2).
    pub fn is_reference_image(&self, measured: &Value) -> bool {
        let reference = if self.lib.reference == self.lib.declared() {
            Some(&self.lib.measured)
        } else {
            self.lib
                .older
                .iter()
                .find(|(f, _)| *f == self.lib.reference)
                .map(|(_, d)| d)
        };
        reference.is_some_and(|r| r["image"]["sha256"] == measured["image"]["sha256"])
    }

    /// The current library's measurement at `firmware` on the selected platform, as the generator
    /// reads it; `None` where no root of that firmware holds it.
    pub fn measured_at(&self, firmware: &str) -> Option<&Value> {
        if firmware == self.lib.declared() {
            return Some(&self.lib.measured);
        }
        self.lib
            .older
            .iter()
            .find(|(f, _)| f == firmware)
            .map(|(_, d)| d)
    }

    /// Function `nid`'s record at the selected firmware; null where it is not exported there.
    pub fn record(&self, nid: &str) -> &Value {
        static NULL: Value = Value::Null;
        match self.shown_measured() {
            Ok(doc) => doc["functions"].get(nid).unwrap_or(&NULL),
            Err(_) => &NULL,
        }
    }

    /// The selected arm, where function `nid`'s gates have it.
    pub fn selected_arm(&self, nid: &str) -> Option<atlas_choices::scopes::Arm> {
        self.selection
            .arm
            .filter(|a| self.gate_arms(nid).contains(a))
    }

    /// The arms of function `nid`'s gates at the selected firmware, lowest first: what `@` offers.
    pub fn gate_arms(&self, nid: &str) -> Vec<atlas_choices::scopes::Arm> {
        atlas_generate::versions::arms(self.record(nid))
    }

    /// The tag of the facts [`Self::record`] holds: the selected firmware's, and the declared arm's
    /// where the function is gated, since those are the facts its run planted (decision-29 §5).
    pub fn fact_tag(&self, nid: &str) -> String {
        atlas_generate::versions::tag(
            &self.lib.platform,
            &self.selection.firmware,
            atlas_generate::versions::declared_arm(self.record(nid)),
        )
    }

    /// The selected arm's own facts, with its tag, where it is not the declared arm.
    pub fn arm_line(&self, nid: &str) -> Option<(String, String)> {
        let arm = self.selected_arm(nid)?;
        let record = self.record(nid);
        if atlas_generate::versions::declared_arm(record) == Some(arm) {
            return None;
        }
        let a = atlas_generate::versions::arm_record(record, arm)?;
        let tag =
            atlas_generate::versions::tag(&self.lib.platform, &self.selection.firmware, Some(arm));
        let text = format!(
            "planted {} · floor {} · syscalls {} · stub calls {} · ended {}",
            fmt_value(&a["planted"]),
            fmt_value(&a["floor"]),
            a["syscalls"],
            a["stub_calls"],
            fmt_value(&a["end"]),
        );
        Some((tag, text))
    }

    /// Change the selection. A firmware must be one this platform's roots measured; another
    /// platform opens the current library from its root and its names file (decision-29 §2b), and
    /// is refused while an edit is not saved.
    pub fn select(&mut self, to: atlas_generate::versions::Selection) -> Result<(), String> {
        if to.platform != self.lib.platform {
            self.select_platform(&to.platform)?;
        }
        if !self.firmwares().contains(&to.firmware) {
            return Err(format!(
                "{} {} is not measured: the roots hold {}",
                to.platform,
                to.firmware,
                self.firmwares().join(", ")
            ));
        }
        self.selection = to;
        Ok(())
    }

    /// Open the current library on `platform`, from `measured/<platform>/` and `names/<platform>/`
    /// (PS4's from the directories the session was opened on).
    pub fn select_platform(&mut self, platform: &str) -> Result<(), String> {
        if !atlas_shared::roots::is_platform(platform) {
            return Err(format!(
                "{platform} is no platform: one of {}",
                atlas_shared::roots::PLATFORMS.join(", ")
            ));
        }
        if self.any_dirty() {
            return Err("save first: a platform switch opens another names file".into());
        }
        let Some(c) = self.catalog.as_ref() else {
            return Err("this session has no directory to open another platform from".into());
        };
        let (measured, names_dir) = if platform == atlas_shared::measured::DEFAULT_PLATFORM {
            c.base.clone()
        } else {
            (c.base.0.join(platform), c.base.1.join(platform))
        };
        let library = self.lib.name().to_string();
        let path = NamesPath::new(names_dir.join(format!("{library}.yaml")))?;
        let lib = Library::open(path, &measured, &library)
            .map_err(|e| format!("{library} on {platform}: {e}"))?;
        if let Some(c) = self.catalog.as_mut() {
            c.measured_dir = measured;
            c.names_dir = names_dir;
        }
        self.selection = atlas_generate::versions::Selection {
            platform: platform.to_string(),
            firmware: lib.reference.clone(),
            arm: None,
        };
        self.lib = lib;
        self.others.get_mut().clear();
        Ok(())
    }

    /// Which entry of function `nid` an edit changes, for the editor's title: `every version`, or
    /// the `when` of the variant that applies.
    pub fn function_scope(&self, nid: &str) -> String {
        let when = self
            .function_entry(nid)
            .and_then(|i| self.list("functions")[i].get("when"));
        atlas_generate::versions::when_words(when)
    }

    /// `W`: copy the entry of function `nid` that applies now into a `when` variant for the
    /// selection (decision-29 §7). Refused at the declared version with every SDK, where the
    /// unscoped entry applies, and when check refuses the variant.
    pub fn scope_function(&mut self, nid: &str) -> Result<String, Refusal> {
        let when = self.when_to_scope(nid)?;
        let Some(i) = self.function_entry(nid) else {
            return refuse("name the function first: every other choice hangs on its name");
        };
        self.scope_entry("functions", i, when, nid)
    }

    /// `W` on the structure screen: as [`Self::scope_function`], for the structure bound to the
    /// layout `key`, whose gates are its function's (`<library>:<nid>:arg<N>`).
    pub fn scope_structure(&mut self, key: &str) -> Result<String, Refusal> {
        let nid = key.split(':').nth(1).unwrap_or("");
        let when = self.when_to_scope(nid)?;
        let Some(i) = self.structure_entry(key) else {
            return refuse("name the structure first: a variant is of an entry that exists");
        };
        self.scope_entry("structures", i, when, key)
    }

    /// The `when` a variant for the selection carries, at function `nid`'s selected arm; refused at
    /// the declared version with every SDK, where the unscoped entry applies.
    fn when_to_scope(&self, nid: &str) -> Result<Value, Refusal> {
        let arm = self.selected_arm(nid);
        atlas_generate::versions::when_for(&self.selection.firmware, self.lib.declared(), arm)
            .ok_or_else(|| {
                Refusal(format!(
                    "{} is the declared version with every SDK: the unscoped entry is the one \
                     that applies. @ picks another firmware or an arm to scope to",
                    self.selection.tag()
                ))
            })
    }

    /// Entry `i` of `section` copied, whole, into a variant carrying `when`; taken back where a scope
    /// check refuses it. `shown` names the thing where the entry has no name.
    fn scope_entry(
        &mut self,
        section: &str,
        i: usize,
        when: Value,
        shown: &str,
    ) -> Result<String, Refusal> {
        let current = &self.list(section)[i];
        if current.get("when") == Some(&when) {
            return refuse(format!(
                "this entry already is the variant {}",
                atlas_generate::versions::when_words(Some(&when))
            ));
        }
        let mut copy = current.clone();
        if let Some(o) = copy.as_object_mut() {
            o.insert("when".into(), when.clone());
        }
        let name_key = if section == "functions" {
            "function"
        } else {
            "structure"
        };
        let name = copy[name_key].as_str().unwrap_or(shown).to_string();
        let before = self.lib.names.clone();
        let revision = self.lib.revision;
        let dirty = self.lib.dirty;
        let had: std::collections::BTreeSet<(String, &'static str)> = self
            .lib
            .faults(&self.tools)
            .into_iter()
            .map(|f| (f.at, f.code))
            .collect();
        self.list_mut(section)?.push(copy);
        let new: Vec<Fault> = self
            .lib
            .faults(&self.tools)
            .into_iter()
            .filter(|f| !had.contains(&(f.at.clone(), f.code)))
            .collect();
        // A scope check refuses (atlas_choices::scopes::scope_faults): the variant is taken back.
        if let Some(f) = new.iter().find(|f| SCOPE_CODES.contains(&f.code)) {
            self.lib.names = before;
            self.lib.revision = revision;
            self.lib.dirty = dirty;
            return refuse(format!(
                "no variant {}: check refuses it, {}: {} ({})",
                atlas_generate::versions::when_words(Some(&when)),
                f.at,
                f.code,
                f.message
            ));
        }
        // A copy the version contradicts is kept: it is the entry to edit until it fits there.
        let fit = match new.first() {
            None => "check accepts it".to_string(),
            Some(f) => format!(
                "edit it to fit {}: {} {}",
                self.selection.tag(),
                f.at,
                f.code
            ),
        };
        Ok(format!(
            "{name} · {}: a variant of the entry, written in full · {fit}",
            atlas_generate::versions::when_words(Some(&when))
        ))
    }
}

/// What a floor owes reads as an operand (ABI-130): the floor the other uses in registers give, and
/// each argument above it an instruction read, with its assumption.
fn through_operands_evidence(floor: &Value) -> Vec<String> {
    let Some(t) = floor.get("through_operands").filter(|t| t.is_object()) else {
        return Vec::new();
    };
    let mut out = vec![
        format!(
            "  reads as an operand raised this floor (ABI-130): other uses in registers give {}",
            fmt_value(&t["other_floor"])
        ),
        format!("  assumes: {}", fmt_value(&t["assumes"])),
    ];
    for a in t["arguments"].as_array().into_iter().flatten() {
        let copy = match a["copied_at"].as_str() {
            Some(at) => format!(", in the copy the move at {at} made"),
            None => String::new(),
        };
        out.push(format!(
            "  argument {}: read at {}, {} bits{copy}",
            fmt_value(&a["argument"]),
            fmt_value(&a["at"]),
            fmt_value(&a["bits"])
        ));
    }
    out
}

/// What a floor owes uses through memory (ABI-125): the floor the uses in registers give, and each
/// argument above it a store passed on by address showed, with where it was passed.
fn through_memory_evidence(floor: &Value) -> Vec<String> {
    let Some(t) = floor.get("through_memory").filter(|t| t.is_object()) else {
        return Vec::new();
    };
    let mut out = vec![format!(
        "  stores passed on by address raised this floor (ABI-125): uses in registers give {}",
        fmt_value(&t["register_floor"])
    )];
    for a in t["arguments"].as_array().into_iter().flatten() {
        for u in a["uses"].as_array().into_iter().flatten() {
            let to = match u["to"]["syscall"].as_u64() {
                Some(nr) => format!("syscall {nr} at {}", fmt_value(&u["to"]["at"])),
                None => format!(
                    "the call at {} to {}",
                    fmt_value(&u["to"]["call"]),
                    fmt_value(&u["to"]["target"])
                ),
            };
            out.push(format!(
                "  argument {}: {} bits stored at {}, offset {} of what argument {} of {to} points at",
                fmt_value(&a["argument"]),
                fmt_value(&u["bits"]),
                fmt_value(&u["store_at"]),
                fmt_value(&u["offset"]),
                fmt_value(&u["position"])
            ));
        }
    }
    out
}
