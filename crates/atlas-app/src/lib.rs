// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The Atlas trait implemented over the domain crates: the editing model, revisions, one path for
//! every edit. Carried from ps4-abi's abi-session (ATL-5.10): what a naming front end edits, a names
//! document beside the measurement it names, the evidence for every row, and the one save;
//! [`workbench::Workbench`] holds every view of it a front end shows.
//!
//! ⚠ The measurement is held as a `Value` this type never hands out mutably, and the only file this
//! crate writes is a [`NamesPath`], which cannot be built for anything under `measured/`. ps4-abi decision-1:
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
pub use atlas_external::program;
pub use commands::{model_batch, review};
pub mod compare;
pub mod constant_names;
pub mod constants;
pub mod corpus_source;
pub mod error_names;
pub mod findings;
pub mod generator;
pub mod global_index;
pub mod global_scan;
pub mod globals;
pub mod history;
pub mod image_strings;
pub mod launch;
pub mod layouts;
pub mod marks;
pub mod notes;
pub mod pointer_access;
pub mod preview;
pub mod projects;
pub mod reading;
pub mod result_use;
pub mod result_values;
pub mod same_code;
mod session;
mod type_rename;
pub(crate) use session::BesideLibrary;
pub use session::{NameList, ProposedName};
pub mod sets;
pub mod settings;
pub mod source_form;
pub mod steps;
pub mod take;
#[cfg(feature = "tiny")]
pub mod tiny;
pub mod transposition;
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
/// another platform's directory in it (`names/ps5/`, ps4-abi decision-29 §2b), with no `measured` anywhere
/// in it. The only way to reach [`Session::save`]'s write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamesPath(PathBuf);

impl NamesPath {
    pub fn new(path: impl Into<PathBuf>) -> Result<NamesPath, String> {
        let path: PathBuf = path.into();
        let dir = path.parent();
        let named = |p: Option<&Path>, n: &str| p.and_then(Path::file_name).is_some_and(|d| d == n);
        let platform = dir.and_then(Path::file_name).is_some_and(|d| {
            d != atlas_format::conventions::DEFAULT_PLATFORM
                && d.to_str().is_some_and(atlas_shared::platforms::is_platform)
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
/// overwriting (ps4-abi ABI-98), or refused for any other reason.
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

/// Why FreeBSD proposes no layout for a measured key (ps4-abi decision-20).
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

/// An entry of the names file a source is written on (ps4-abi decision-18): the function or structure the
/// selection names, or one of its parameters or fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sourced {
    Function,
    Param(usize),
    Structure,
    Field(usize),
    /// The function's chosen arity, whose sources live inside `arity` (ps4-abi decision-39).
    Arity,
}

/// What the arity step offers (ps4-abi decision-39, [`Session::arity_choice`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ArityChoice {
    /// The values a person may choose ([`names::arity_choices`]): the measured floor to ceiling, and
    /// past six, the registers, those on the stack.
    pub values: Vec<u64>,
    /// `floor 2 .. ceiling 3`.
    pub bounds: String,
    /// The higher floor only FreeBSD's syscall table gives ([`names::table_floor`]).
    pub table: Option<u64>,
    /// What the measurement says of the stack arguments ([`names::stack_basis`]), where a value
    /// past six is offered: the bounds count registers and say nothing of them.
    pub stack: Option<String>,
    /// The number the measurement fixes on its own, where it does (ps4-abi decision-14).
    pub exact: Option<u64>,
    /// The function is measured variadic: no count fixes its list, and check refuses one.
    pub variadic: bool,
    /// Why the measurement does not fix it, where it does not.
    pub open: Option<String>,
    /// The value names/ gives; its sources as serve labels them (ps4-abi ABI-136.16), each part they back
    /// with its source, and `["arity"]` where a chosen value has none.
    pub chosen: Option<u64>,
    pub cited: Vec<crate::cite::Cited>,
    pub sourced: std::collections::BTreeMap<String, crate::cite::Cited>,
    pub unsourced: Vec<String>,
    /// Whether the chosen value settles the list: in the bounds, with a source.
    pub settled: bool,
}

/// The values [`names::arity_choices`] gives, as a person reads them: `2, 3`, and a list that goes
/// on over the stack by its ends, `5 to 22`.
fn arity_offer(record: &Value) -> String {
    let choices = names::arity_choices(record);
    if *choices.end() > names::MAX_INTEGER_ARITY && choices.end() > choices.start() {
        return format!("{} to {}", choices.start(), choices.end());
    }
    choices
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

/// One library of the session (ps4-abi doc-5 §3.6): its measurement, its names document and where it is
/// written, its export names and its hints. Each is held to its own measurement.
#[derive(Clone)]
struct Library {
    /// The measurement as `generate::measured_for` lays it over, or as handed in.
    measured: Value,
    /// The image's measurement as read, before any corpus or console run is laid over it, and the
    /// console's: what check reads, as `ps4-abi check` reads them (ps4-abi ABI-111). As handed in, the
    /// measurement and no console.
    image: Value,
    hardware: Option<Value>,
    names: Map<String, Value>,
    preamble: String,
    /// The comments in the body of the file, put back where they were on save (ps4-abi ABI-98).
    comments: names::Comments,
    path: NamesPath,
    /// The file as it was when read or last written, `None` where there was none: a save refuses to
    /// overwrite a file that no longer is this (ps4-abi ABI-98).
    on_disk: Option<String>,
    /// The file as the last save refused over a change on disk found it: what `Y` confirms
    /// overwriting, and nothing else (ps4-abi ABI-111).
    reported: Option<Option<String>>,
    dirty: bool,
    /// Function names from ps4libdoc, each already checked against its NID (ps4-abi decision-8).
    known: std::collections::BTreeMap<String, atlas_external::known::Known>,
    /// `ps4-abi hints` output for this library (ps4-abi ABI-42): per NID, the strings naming it and the
    /// parameter names its callers' log strings tie to a position.
    hints: Value,
    /// Changes with every edit, and is never the same in two libraries: what a drawing's cache is
    /// keyed on (ps4-abi ABI-67).
    revision: u64,
    /// Every caller corpus of the library as read, and what a console run holds per layout: the
    /// progress model's inputs beyond the overlaid measurement (ps4-abi ABI-105).
    corpora: Vec<Value>,
    console: std::collections::BTreeMap<String, Option<String>>,
    /// The platform's firmwares that hold a root, oldest first; the last is the declared version,
    /// whose measurement is `measured` (ps4-abi decision-29 §0, §3). Empty for a library handed in, which is
    /// its own reference.
    firmwares: Vec<String>,
    /// Each older root's measurement of the library as the generator reads it, oldest first.
    older: Vec<(String, Value)>,
    /// The platform, and the firmware of its reference root, which a launch selects.
    platform: String,
    reference: String,
    /// Keys of the annotation documents this library reads (ps4-abi decision-38).
    annotations: std::cell::RefCell<std::collections::BTreeSet<PathBuf>>,
    /// What check reads of `image`, `hardware`, `corpora` and `older` whatever the names say, read
    /// on the first check and kept (ATL-38): an edit is checked over it.
    read: std::cell::OnceCell<atlas_choices::scopes::Versions>,
}

/// One library's names edits and the session's path-keyed annotation documents
/// ([`Session::edits`]), including whether each file is unsaved.
#[derive(Clone)]
pub struct Edits {
    library: String,
    names: Map<String, Value>,
    annotations: std::collections::BTreeMap<PathBuf, annotations::File>,
    dirty: bool,
    /// ATL-73: the other platforms' names of this library the session holds, by platform, each
    /// with whether it is unsaved: a take sent there is undone as any edit.
    across: Vec<(String, Map<String, Value>, bool)>,
}

impl Edits {
    pub fn library(&self) -> &str {
        &self.library
    }

    /// Whether going from `self` to `after` changed this library's file `file` (ATL-62): its names
    /// file, or the annotations file at that path; with `nid`, only where the function's entry
    /// changed.
    pub fn changed(&self, after: &Edits, file: &FileOf, nid: Option<&str>) -> bool {
        match file {
            FileOf::Names => match nid {
                Some(n) => entry_of(&self.names, n) != entry_of(&after.names, n),
                None => self.names != after.names,
            },
            FileOf::Across(platform) => {
                let doc = |e: &Edits| {
                    e.across
                        .iter()
                        .find(|(p, _, _)| p == platform)
                        .map(|(_, d, _)| d.clone())
                };
                match nid {
                    Some(n) => {
                        let (b, a) = (doc(self), doc(after));
                        b.as_ref().and_then(|d| entry_of(d, n))
                            != a.as_ref().and_then(|d| entry_of(d, n))
                    }
                    None => doc(self) != doc(after),
                }
            }
            FileOf::Annotations(path) => {
                let doc = |e: &Edits| e.annotations.get(path).map(|a| a.doc.clone());
                doc(self) != doc(after)
            }
        }
    }

    /// The files of this library a save wrote laid over from `now`, the library after the save
    /// (ATL-62): what Undo puts back of a file written is what is on disk.
    pub fn rebase(&mut self, now: &Edits, written: &[FileOf]) {
        for file in written {
            match file {
                FileOf::Names => {
                    self.names = now.names.clone();
                    self.dirty = now.dirty;
                }
                FileOf::Across(platform) => {
                    self.across.retain(|(p, _, _)| p != platform);
                    if let Some(a) = now.across.iter().find(|(p, _, _)| p == platform) {
                        self.across.push(a.clone());
                    }
                }
                FileOf::Annotations(path) => match now.annotations.get(path) {
                    Some(file) => {
                        self.annotations.insert(path.clone(), file.clone());
                    }
                    None => {
                        self.annotations.remove(path);
                    }
                },
            }
        }
    }
}

/// One file of a library, as a save takes it up (ATL-62).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileOf {
    Names,
    Annotations(PathBuf),
    /// ATL-73: the library's names file on another platform, a take sent there.
    Across(String),
}

impl FileOf {
    /// As [`atlas_api::UnsavedFile::file`] says it.
    pub fn word(&self) -> &'static str {
        match self {
            FileOf::Names | FileOf::Across(_) => "names",
            FileOf::Annotations(_) => "annotations",
        }
    }
}

/// The function entry of `nid` in a names document, as written.
fn entry_of<'d>(names: &'d Map<String, Value>, nid: &str) -> Option<&'d Value> {
    names
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|e| {
            e["function"]
                .as_str()
                .is_some_and(|n| atlas_shared::nid(n) == nid)
        })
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
        // ps4-abi ABI-98: a names file is its library's, by its path and by what it says, before any edit.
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
                     measurements — those are\n# measured/'s, {library}/ of its platform, and `atlas-cli check` \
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
            platform: atlas_format::conventions::DEFAULT_PLATFORM.into(),
            reference: atlas_format::conventions::REFERENCE.into(),
            annotations: Default::default(),
            read: Default::default(),
        })
    }

    /// Every image's annotations file under `root` (ps4-abi decision-38): the declared version's and each
    /// older root's, each opened for its own image, an absent file as an empty one.
    fn attach_annotations(&mut self, root: &Path) -> Result<Vec<annotations::File>, String> {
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
        *self.annotations.get_mut() = files
            .iter()
            .map(|f| f.path.as_path().to_path_buf())
            .collect();
        Ok(files)
    }

    /// `library`'s measurement in the newest root of the platform whose reference root is
    /// `measured_dir`, as the generator reads it, every older root's beside it (ps4-abi decision-29 §3), and
    /// the names file at `path`, which need not exist yet.
    fn open(path: NamesPath, measured_dir: &Path, library: &str) -> Result<Library, String> {
        let (platform, roots) = atlas_generate::roots::of_platform_dir(measured_dir, library)?;
        let reference = roots.iter().find(|r| r.dir == measured_dir).map_or_else(
            || atlas_format::conventions::REFERENCE.into(),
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

    /// `library` as its code is listed and nothing more, at `firmware` where a root of the platform
    /// of `measured_dir` measures it, else at the newest: of its measurement, which image it is of
    /// and where each function starts. A whole one is hundreds of megabytes in memory.
    fn open_code(
        path: NamesPath,
        measured_dir: &Path,
        library: &str,
        firmware: Option<&str>,
    ) -> Result<Library, String> {
        let read = |dir: &Path| {
            atlas_generate::generate::image_for(dir, library).map_err(|e| e.to_string())
        };
        let platform = measured_dir
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| atlas_shared::platforms::is_platform(n))
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
            .to_string();
        let mut measured = read(measured_dir)?;
        let reference = measured["image"]["firmware"]
            .as_str()
            .unwrap_or(atlas_format::conventions::REFERENCE)
            .to_string();
        let mut roots = atlas_generate::roots::of_platform(measured_dir, &reference)?;
        roots.retain(|r| atlas_format::layout::has_library(&r.dir, library));
        let root = roots
            .iter()
            .find(|r| Some(r.firmware.as_str()) == firmware)
            .or(roots.last());
        if let Some(root) = root.filter(|r| r.dir != measured_dir) {
            measured = read(&root.dir)?;
        }
        let firmware = measured["image"]["firmware"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if let Some(doc) = measured.as_object_mut() {
            doc.retain(|section, value| {
                section == "image"
                    || section == "other_images"
                    || section == "functions"
                    || !(value.is_object() || value.is_array())
            });
        }
        // Which image holds each function, and its start there; the facts are not read.
        for (_, record) in measured["functions"].as_object_mut().into_iter().flatten() {
            if let Some(record) = record.as_object_mut() {
                record.retain(|_, value| value.is_string());
            }
        }
        let existing = on_disk(&path)?;
        let mut lib = Library::new(path, measured, existing.as_deref())?;
        lib.firmwares = vec![firmware.clone()];
        lib.reference = firmware;
        lib.platform = platform;
        Ok(lib)
    }

    fn name(&self) -> &str {
        self.measured["library"].as_str().unwrap_or("")
    }

    /// What differs between the names file as it was read or last written and the names now
    /// (ps4-abi ABI-136.8); a file that does not parse any more counts as the document a new one starts as.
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
    /// built on the edits is built again (ps4-abi ABI-136.6). Nothing is written.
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

    /// The declared version: the newest root's firmware (ps4-abi decision-29 §3).
    fn declared(&self) -> &str {
        self.firmwares.last().unwrap_or(&self.reference)
    }

    /// `[ps4 11.00]`: the declared version's tag, which names/ is held to.
    fn declared_tag(&self) -> String {
        atlas_generate::versions::tag(&self.platform, self.declared(), None)
    }

    /// What `ps4-abi check` says of the names now: over the image's measurement, every corpus and the
    /// console's, as the CLI reads them (ps4-abi ABI-111).
    ///
    /// Over every version (ps4-abi decision-29 §2, ABI-117): the declared one, each older root and every
    /// SDK arm, each entry as it applies there; what an older version contradicts of an unscoped
    /// entry is pending, in `differs`.
    fn report(&self, tools: &Tools) -> names::Report {
        self.report_names(tools, &self.names)
    }

    fn report_names(&self, tools: &Tools, names: &Map<String, Value>) -> names::Report {
        let read = self.read.get_or_init(|| {
            atlas_choices::scopes::Versions::of(
                Some(&self.image),
                self.hardware.as_ref(),
                &self.corpora,
                &self.older,
            )
        });
        atlas_choices::scopes::report_versions_over(
            names,
            Some(&self.image),
            self.hardware.as_ref(),
            &self.corpora,
            &self.older,
            read,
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

    /// Preflight the names file without writing it, including disk changes and confirmations.
    /// `faults` is the session's check against the declared measurements and evidence.
    fn check_save(
        &self,
        overwrite: bool,
        faults: Result<Vec<Fault>, String>,
    ) -> Result<(), SaveRefusal> {
        let shown = self.path.as_path().display().to_string();
        // ps4-abi ABI-111: the rename would put a regular file where the link was, so a link is refused.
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
        check_choice_disk(
            self.path.as_path(),
            &self.on_disk,
            &mut self.reported.clone(),
            overwrite,
        )
    }

    fn check_save_disk(&mut self, overwrite: bool) -> Result<(), SaveRefusal> {
        check_choice_disk(
            self.path.as_path(),
            &self.on_disk,
            &mut self.reported,
            overwrite,
        )
    }

    /// Write only where check accepts the file and only over the disk contents checked.
    /// The replacement is atomic: see [`write_atomically`].
    fn save_checked(
        &mut self,
        overwrite: bool,
        faults: Result<Vec<Fault>, String>,
    ) -> Result<(), SaveRefusal> {
        if let Err(why) = self.check_save(overwrite, faults) {
            // Preflight is read-only, but an actual writer must remember the disk
            // change it reports so the owner's next explicit confirmation still works.
            if matches!(why, SaveRefusal::ChangedOnDisk { .. }) {
                let _ = self.check_save_disk(overwrite);
            }
            return Err(why);
        }
        let shown = self.path.as_path().display().to_string();
        let text = self.render();
        // Recheck immediately before the write, including after the save's preflight.
        self.check_save_disk(overwrite)?;
        // ATL-66.7: a platform's first names file (names/ps5/, a take's first entry there) is
        // written into its directory, made where there is none yet, as annotations/ makes its own.
        if let Some(dir) = self.path.as_path().parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| Refusal(format!("not saved {shown}: {}: {e}", dir.display())))?;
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

/// The shared disk check; previews keep their confirmation on a copy.
fn check_choice_disk(
    path: &Path,
    baseline: &Option<String>,
    reported: &mut Option<Option<String>>,
    overwrite: bool,
) -> Result<(), SaveRefusal> {
    let now = on_disk_at(path).map_err(Refusal)?;
    if &now != baseline && !(overwrite && reported.as_ref() == Some(&now)) {
        *reported = Some(now);
        return Err(SaveRefusal::ChangedOnDisk {
            shown: path.display().to_string(),
        });
    }
    Ok(())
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
/// a kill or a full disk mid-save leaves the old file whole, never a truncated one (ps4-abi ABI-98). The
/// temporary file is removed when anything fails.
fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    model_batch::transaction::writing(path, Some(text.as_bytes()), true)?;
    write_atomically_unjournaled(path, text)
}

fn write_atomically_unjournaled(path: &Path, text: &str) -> std::io::Result<()> {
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

/// The hints `ps4-abi hints` wrote at `path` (ps4-abi ABI-42), refused when they are another library's.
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
    /// `~/.cache/ps4-abi-hints`, when hints are read (ps4-abi ABI-42).
    hints_dir: Option<PathBuf>,
    /// measured/, which every platform's root sits under (decision-26), and PS4's names
    /// directory, which another platform's sits under as `ps5/` (ps4-abi decision-29 §1, §2b).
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

/// One of FreeBSD's pages for a function, whole (ps4-abi ABI-66): the trees that give it alike, the page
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
/// behaviour (ps4-abi decision-15).
pub const FREEBSD_AGREES: &str = "⚠ It agrees with the measurement in shape — arity, classes, \
     variadic — not in behaviour: Sony's function may do something else (decision-15).";

/// One tree's manual pages, by function name.
type Pages = std::collections::BTreeMap<String, Vec<atlas_external::freebsd_man::Prototype>>;
/// A tree's prototype with its source, where it agrees with the measurement; else what it contradicts.
pub type Proposal = Result<(atlas_external::freebsd_man::Prototype, String), Vec<String>>;

/// Where a suggested parameter name comes from (ps4-abi doc-5 §3.4), declared in the order the origins
/// rank: docs/names-schema.md, "One list of suggestions per argument".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Origin {
    /// FreeBSD's manual page for the function, agreeing with its measurement (ps4-abi decision-15).
    FreeBsdPage,
    /// The argument reaches a syscall, whose parameter `syscalls.master` names (ps4-abi ABI-53).
    FlowSyscall,
    /// The argument reaches a function whose FreeBSD page, agreeing with its measurement, names it.
    FlowPage,
    /// The argument reaches a function whose names entry gives the parameter a sourced name.
    FlowNames,
    /// The argument reaches, whole, an import from libc itself whose FreeBSD page names it; nothing
    /// measures the import, so nothing checks the page (ps4-abi ABI-163).
    FlowPageUnchecked,
    /// The argument reaches ioctl's third parameter, whose size and direction the command at the
    /// call encodes (ps4-abi ABI-163).
    FlowIoctl,
    /// A Sony log string ties the word to the argument (ps4-abi ABI-42).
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
/// (ps4-abi decision-18), and the note it adds.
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

/// One name proposed for an argument, with every origin that proposes it (ps4-abi doc-5 §3.4).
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

/// Several libraries, one of them current (ps4-abi doc-5 §3.6, ABI-64). Every method but those that name a
/// library works on the current one; the others are opened on demand, when a jump or a call's flow
/// leads to one, and keep their edits until saved.
pub struct Session {
    /// The current library.
    lib: Library,
    /// The original measurement retained while one API edit uses its complete image view.
    original_measurement: Option<Value>,
    /// Unprojected measurements of every firmware retained throughout an image-edit scope.
    original_catalog: Option<Vec<Value>>,
    /// The exact annotation file resolved before entering an image-editing scope.
    editing_annotations: Option<PathBuf>,
    /// Every other library opened, by name, or why it could not be: loaded lazily, by a jump
    /// ([`Self::switch_to`]) or by a flow proposal that reaches it (ps4-abi ABI-53).
    others: std::cell::RefCell<std::collections::BTreeMap<String, Result<Library, String>>>,
    /// Where an unopened library is found; `None` when the session was built from parts.
    catalog: Option<Catalog>,
    /// FreeBSD's manual pages at the pinned commit, by function name (ps4-abi decision-15), and the commit.
    /// Each pinned tree's pages, by label, in pins.toml's order (ps4-abi ABI-49).
    freebsd: Vec<(String, Pages)>,
    /// Each pinned tree's root, by label, where its pages are read whole (ps4-abi ABI-66).
    freebsd_roots: Vec<(String, PathBuf)>,
    /// FreeBSD's syscall table from the first pinned tree, with its commit (ps4-abi ABI-53).
    syscalls: Option<(
        String,
        std::collections::BTreeMap<u64, atlas_external::freebsd::Syscall>,
    )>,
    /// external/ps4libdoc, for the names of another library's exports.
    external: Option<PathBuf>,
    /// ps4libdoc's names for the exports of each library of libc's own nothing measures, read once
    /// (ps4-abi ABI-163).
    unmeasured_known: std::cell::RefCell<Known>,
    /// Every function the other libraries' headers declare, for the library it was read for, by
    /// its platform and name (ATL-13; ATL-73: another platform's file reads its own platform's
    /// libraries): read again after a save, never per query.
    beside: std::cell::RefCell<Beside>,
    /// How many times [`Self::beside`] was read: what a test counts.
    pub beside_read: std::cell::Cell<usize>,
    /// The pinned FreeBSD trees whose headers propose a layout's fields, in pins.toml's order, and
    /// the pinned LLVM's bin directory that lays them out (ps4-abi decision-20).
    headers: Option<(Vec<atlas_external::Tree>, PathBuf)>,
    /// The same trees as the decompiler's libc prototypes resolve their types, each read once.
    types: Option<atlas_external::freebsd_layout::PinnedTypes>,
    /// FreeBSD's one-line descriptions as the generator reads them (ps4-abi decision-24), or why they were
    /// not loaded, which `b` says rather than showing a block the header does not carry.
    docs: Result<atlas_external::freebsd_doc::Docs, String>,
    /// Every tag of every console run in hardware/ that names the function it called, read once
    /// (ps4-abi decision-26).
    runs: std::cell::OnceCell<Vec<atlas_format::runs::RunCall>>,
    /// The version looked at (ps4-abi decision-29 §7): the reference at every launch, kept for the session
    /// and across libraries.
    selection: atlas_generate::versions::Selection,
    /// annotations/ (ps4-abi decision-38): every library opened reads its images' files from there.
    annotations_root: Option<PathBuf>,
    /// One editing document per on-disk path. Libraries retain keys, never document copies.
    annotation_documents:
        std::cell::RefCell<std::collections::BTreeMap<PathBuf, annotations::File>>,
    /// The pinned tools: the headers and constant families check holds the names to.
    tools: Tools,
    /// ATL-73 (decision-20, a take sent from this side): another platform's names file of a
    /// library, by (platform, library), opened to take this platform's entry there without
    /// switching; held to its own platform's measurement, saved with the rest.
    across: std::collections::BTreeMap<(String, String), Library>,
    /// ATL-59.5: the store the images are read from and the home directory, when a name is looked
    /// for among an image's strings; `None` looks for none.
    images: Option<(PathBuf, Option<PathBuf>)>,
    /// The names each image's strings give its exports, by the image ([`code::image_key`]), read
    /// once: an image is megabytes, and its names change only with it.
    strings: std::cell::RefCell<std::collections::BTreeMap<String, std::sync::Arc<StringNames>>>,
    /// ATL-90, decision-25: Sony's error codes of the store the images are read from, per
    /// platform and firmware, each read once: the C's names, and the errors step's proposals.
    error_tables: error_names::Tables,
}

/// The names an image's strings give its exports, by NID, or why the image could not be read.
pub type StringNames = Result<std::collections::BTreeMap<String, image_strings::Found>, String>;

const NO_DOCS: &str =
    "FreeBSD's descriptions (pins.toml's trees, external/freebsd-man) were not loaded";

/// A structure from one pinned tree and the fields it proposes, where the measured layout agrees
/// with it; else every way it disagrees (ps4-abi decision-20).
pub type LayoutProposal = Result<(atlas_external::freebsd_layout::Layout, Vec<Value>), Vec<String>>;

/// Why a structure already named may be the type of a pointer parameter (ps4-abi ABI-48), strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Kinship {
    /// A caller passed one object to this parameter and to a layout the structure binds, in one
    /// run: a fact about Sony's code.
    SharedObject,
    /// FreeBSD's prototypes give this parameter and a layout the structure binds one type name.
    SameFreeBsdType,
}

/// One piece of evidence, with the source binding on it writes (ps4-abi decision-18).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Kin {
    pub kind: Kinship,
    /// The evidence in a few words, for the line beside the parameter.
    pub what: String,
    pub source: Value,
}

/// A structure already named that may be a pointer parameter's type (ps4-abi ABI-48): its evidence, and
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

/// The parameter of a FreeBSD prototype that is integer argument `position` (ps4-abi ABI-98).
fn page_param(
    params: &[atlas_external::freebsd_man::Param],
    position: usize,
) -> Option<&atlas_external::freebsd_man::Param> {
    atlas_external::freebsd_compare::integer_index(params.iter().map(|p| p.ty.as_str()), position)
        .and_then(|i| params.get(i))
}

/// The parameter of a whole prototype that is integer argument `position` (ps4-abi ABI-98).
fn whole_param(whole: &Whole, position: usize) -> Option<&(Option<String>, String, Value)> {
    atlas_external::freebsd_compare::integer_index(
        whole.params.iter().map(|p| p.1.as_str()),
        position,
    )
    .and_then(|i| whole.params.get(i))
}

/// ` — pending, waiting for exact arity: a; b`, or nothing for no missing bound (ps4-abi ABI-97, option D).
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

/// What the other libraries declare, as [`Session::declared_functions_of`] reads it, by the library
/// it was read for.
type Beside = std::collections::BTreeMap<
    (String, String),
    std::sync::Arc<std::collections::BTreeSet<String>>,
>;

/// ps4libdoc's names by library, then by NID.
type Known = std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>;

/// The libraries an argument's flow reaches (ps4-abi ABI-143): the current one, and each other opened on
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

    /// ps4libdoc's name for an export of libc's own (ps4-abi ABI-163), which no measured/ file holds: its
    /// module in the console's library directories, then the known names, each hashed.
    fn known(&self, library: &str, nid: &str) -> Option<String> {
        if !atlas_generate::libc_report::LIBC_LIBRARIES.contains(&library) {
            return None;
        }
        let external = self.external.as_ref()?;
        let mut all = self.unmeasured_known.borrow_mut();
        let names = all.entry(library.to_string()).or_insert_with(|| {
            let mut out = std::collections::BTreeMap::new();
            for dir in atlas_measure::module_cache::LIBRARY_DIRS {
                let source = format!("/{dir}/{library}.sprx");
                if let Ok(known) = atlas_external::known::known_names(library, &source, external) {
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
    /// A session over the measurement at `measured_path`, a library's directory in its platform's
    /// root (`measured/<platform>/<lib>/`, decision-26), and the names document at `path`, which
    /// need not exist yet. The measurement is read as `generate::measured_for` lays it over — with
    /// its caller corpora and a console's measurements — so the file is held to what the generator
    /// holds it to. The other libraries beside `measured_path` open on demand.
    pub fn open(path: NamesPath, measured_path: &Path) -> Result<Session, String> {
        let measured_dir = measured_path.parent().unwrap_or(Path::new("."));
        // The whole name of the directory: a library's own may have a dot (libSceMsgDialog.native).
        let library = measured_path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("{}: no library name", measured_path.display()))?;
        let names_dir = path
            .as_path()
            .parent()
            .unwrap_or(Path::new("."))
            .to_path_buf();
        let lib = Library::open(path, measured_dir, library)?;
        // ps4-abi decision-29 §1, §2b: measured/, which every platform's root sits under
        // (decision-26), and PS4's names directory, which another platform's sits under.
        let up = |p: &Path| p.parent().unwrap_or(Path::new(".")).to_path_buf();
        let base = if lib.platform == atlas_format::conventions::DEFAULT_PLATFORM {
            (up(measured_dir), names_dir.clone())
        } else {
            (up(measured_dir), up(&names_dir))
        };
        let selection = atlas_generate::versions::Selection {
            platform: lib.platform.clone(),
            firmware: lib.reference.clone(),
            arm: None,
        };
        Ok(Session {
            original_measurement: None,
            original_catalog: None,
            editing_annotations: None,
            lib,
            others: Default::default(),
            across: Default::default(),
            images: None,
            strings: Default::default(),
            error_tables: Default::default(),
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
            beside: Default::default(),
            beside_read: Default::default(),
            headers: None,
            types: None,
            docs: Err(NO_DOCS.into()),
            runs: Default::default(),
            selection,
            annotations_root: None,
            annotation_documents: Default::default(),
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
            original_measurement: None,
            original_catalog: None,
            editing_annotations: None,
            lib: Library::new(path, measured, names_text)?,
            others: Default::default(),
            across: Default::default(),
            images: None,
            strings: Default::default(),
            error_tables: Default::default(),
            catalog: None,
            freebsd: Vec::new(),
            freebsd_roots: Vec::new(),
            syscalls: None,
            external: None,
            unmeasured_known: Default::default(),
            beside: Default::default(),
            beside_read: Default::default(),
            headers: None,
            types: None,
            docs: Err(NO_DOCS.into()),
            runs: Default::default(),
            selection: atlas_generate::versions::Selection::reference(),
            annotations_root: None,
            annotation_documents: Default::default(),
            tools: Tools::none(),
        })
    }

    /// annotations/ (ps4-abi decision-38): the current library's images' files read from `root` now, and
    /// every library opened later's from there too.
    pub fn with_annotations(mut self, root: &Path) -> Result<Session, String> {
        let files = self.lib.attach_annotations(root)?;
        self.register_annotations(files);
        for lib in self.others.get_mut().values_mut().flatten() {
            let files = lib.attach_annotations(root)?;
            let documents = self.annotation_documents.get_mut();
            for file in files {
                documents
                    .entry(file.path.as_path().to_path_buf())
                    .or_insert(file);
            }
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
    /// reads its hints from there, where it has any (ps4-abi ABI-42).
    pub fn with_hints_dir(mut self, dir: &Path) -> Session {
        if let Some(c) = self.catalog.as_mut() {
            c.hints_dir = Some(dir.to_path_buf());
        }
        self
    }
}

/// `key` added to the layouts `entry` binds, and `source` as the binding's, replacing an older
/// source binding the same key (ps4-abi decision-22).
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
        atlas_shared::types::type_size(&base, &std::collections::BTreeMap::<String, u64>::new())
            .is_some()
            || base == "void";
    (!scalar && !base.is_empty()).then_some(base)
}

/// The type of parameter `j` of the function `nid` in a names document, where a source backs it, and
/// that source described for publication in an argument-flow chain.
fn typed_param(
    names: &Map<String, Value>,
    measured: &Value,
    nid: &str,
    j: usize,
) -> Option<(String, String)> {
    let entry = names["functions"].as_array()?.iter().find(|e| {
        e["function"]
            .as_str()
            .is_some_and(|n| atlas_shared::nid(n) == nid)
    })?;
    // `j` counts registers: a float before it in the list takes none.
    let param = names::param_of_argument(entry["params"].as_array()?, j, names, measured)?;
    let ty = param["type"].as_str()?;
    let whence = names::describe_published_sources(param)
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
