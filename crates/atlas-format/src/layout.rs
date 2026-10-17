// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! measured/'s layout (decision-26): where a platform's measurements lie, and a library's (or a
//! caller corpus's) measurement as the files of its kinds of fact, split and assembled.
//!
//! ```text
//! measured/<platform>/<library>/<kind>.json                    the reference firmware
//! measured/<platform>/firmware/<fw>/<library>/<kind>.json      another firmware
//! measured/<platform>/callers/<corpus>/<library>/<kind>.json   a caller corpus beyond the system modules
//! measured/<platform>/hardware/<library>.json                  a console's runs (unchanged)
//! ```
//!
//! A library's kinds are [`LIBRARY_KINDS`], a corpus's [`CORPUS_KINDS`]; each kind's file is named
//! after it, and every kind's file is written, an empty one too, so a kind whose code makes nothing
//! today still carries the digest it was made at. Each file carries its own `digest` (the digest of
//! the code that makes it and of what it reads, atlas-measure's build.rs) and its own `methods`
//! table: every `method` and `assumes` text of the file written once, a record naming it by id.
//!
//! [`assemble`] lays a library's files back into the one document a reader reads, the model
//! [`split`] was given: what the ingest makes in memory. It is the one loader: every reader of
//! measured/ reads through [`read_library`] or [`read_corpus`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::schema::{CALLERS, CALLERS_FILES, MEASURED, MEASURED_FILES};

/// A library's kinds of fact, each a file of its library's directory. `core` holds what no other
/// kind holds: the image, the tools and pins, every function's arity, parameters, widths, returns,
/// variadic verdict, uses, assumptions and callers, the objects, the other images, the caller
/// corpus's relocations. `kernel` holds the image's kernel interfaces (ATL-88 stage 2).
pub const LIBRARY_KINDS: &[&str] = &["core", "gates", "globals", "kernel", "structures", "values"];

/// A caller corpus's kinds of fact, each a file of `callers/<corpus>/<library>/`.
pub const CORPUS_KINDS: &[&str] = &["core", "structures", "values"];

/// The directories of a platform's root that hold no library.
pub const RESERVED: &[&str] = &["callers", "firmware", "hardware"];

/// The keys whose text a file writes once, in its `methods` table.
pub const METHOD_KEYS: &[&str] = &["arms_method", "assumes", "method"];

/// How many hex digits of a text's sha256 name it in a `methods` table.
pub const METHOD_ID: usize = 12;

/// Which family of files a directory holds: a library's measurement, or what one caller corpus
/// shows of a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    Library,
    Corpus,
}

impl Family {
    /// The family's kinds, each a file.
    pub fn kinds(self) -> &'static [&'static str] {
        match self {
            Family::Library => LIBRARY_KINDS,
            Family::Corpus => CORPUS_KINDS,
        }
    }

    /// The schema of its assembled document: the model, the same as before the files were split
    /// (decision-26 §5).
    pub fn schema(self) -> &'static str {
        match self {
            Family::Library => MEASURED,
            Family::Corpus => CALLERS,
        }
    }

    /// The schema its files name (decision-26 §6).
    pub fn file_schema(self) -> &'static str {
        match self {
            Family::Library => MEASURED_FILES,
            Family::Corpus => CALLERS_FILES,
        }
    }

    /// How a digest names a kind of this family: `core`, or `callers/core`.
    pub fn kind_name(self, kind: &str) -> String {
        match self {
            Family::Library => kind.to_string(),
            Family::Corpus => format!("callers/{kind}"),
        }
    }

    /// The family whose files name `schema`.
    pub fn of_file_schema(schema: &str) -> Option<Family> {
        [Family::Library, Family::Corpus]
            .into_iter()
            .find(|f| f.file_schema() == schema)
    }
}

/// What of a document a kind other than `core` takes: a top-level key, a field of every function
/// record (a path into it), or a field of every entry of a function's `callers[]`.
#[derive(Debug, Clone, Copy)]
enum Part {
    Top(&'static str),
    Field(&'static [&'static str]),
    CallerField(&'static str),
}

/// The parts each kind but `core` takes, in the order they are taken; `core` keeps the rest.
fn parts(family: Family) -> &'static [(&'static str, Part)] {
    const VALUES: [(&str, Part); 4] = [
        ("values", Part::Field(&["returned_values"])),
        ("values", Part::Field(&["result_compares"])),
        (
            "values",
            Part::Field(&["not_established", "returned_values"]),
        ),
        ("values", Part::CallerField("result_compared")),
    ];
    const LIBRARY: [(&str, Part); 8] = [
        VALUES[0],
        VALUES[1],
        VALUES[2],
        VALUES[3],
        ("gates", Part::Field(&["sdk_gates"])),
        ("globals", Part::Top("globals")),
        ("kernel", Part::Top("kernel")),
        ("structures", Part::Top("structures")),
    ];
    const CORPUS: [(&str, Part); 5] = [
        VALUES[0],
        VALUES[1],
        VALUES[2],
        VALUES[3],
        ("structures", Part::Top("structures")),
    ];
    match family {
        Family::Library => &LIBRARY,
        Family::Corpus => &CORPUS,
    }
}

/// The keys of a file that are its envelope, not its content.
const ENVELOPE: &[&str] = &["digest", "kind", "library", "methods", "schema"];

// --- where -----------------------------------------------------------------------------------------

/// A platform's root: `measured/<platform>/`, PS4's like any other's (decision-26).
pub fn root(measured: &Path, platform: &str) -> PathBuf {
    measured.join(platform)
}

/// A root's directory of `library`: its files at the root's firmware.
pub fn library_dir(root: &Path, library: &str) -> PathBuf {
    root.join(library)
}

/// A root's directory of what caller corpus `id` shows of `library`.
pub fn corpus_dir(root: &Path, id: &str, library: &str) -> PathBuf {
    root.join("callers").join(id).join(library)
}

/// The file of `kind` in a library's or a corpus's directory.
pub fn file(dir: &Path, kind: &str) -> PathBuf {
    dir.join(format!("{kind}.json"))
}

/// Whether `dir` holds a measurement: its `core.json` is there.
pub fn is_measured(dir: &Path) -> bool {
    file(dir, "core").is_file()
}

/// Whether `root` measures `library`.
pub fn has_library(root: &Path, library: &str) -> bool {
    is_measured(&library_dir(root, library))
}

/// The libraries `root` measures, by their directories, sorted: each directory but [`RESERVED`]
/// that holds a `core.json`.
pub fn libraries(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !RESERVED.contains(&n.as_str()))
        .filter(|n| is_measured(&root.join(n)))
        .collect();
    out.sort();
    out
}

/// The caller corpora `root` holds, as `(corpus, library)`, sorted.
pub fn corpora(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for id in subdirs(&root.join("callers")) {
        for library in subdirs(&root.join("callers").join(&id)) {
            if is_measured(&corpus_dir(root, &id, &library)) {
                out.push((id.clone(), library));
            }
        }
    }
    out.sort();
    out
}

/// The caller corpora `root` holds files of `library` from, sorted.
pub fn corpora_of(root: &Path, library: &str) -> Vec<String> {
    corpora(root)
        .into_iter()
        .filter(|(_, l)| l == library)
        .map(|(id, _)| id)
        .collect()
}

/// What one entry of measured/ is: a library's directory, a corpus's, or a console's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Entry {
    Library,
    Corpus,
    Hardware,
}

/// Every measurement under `measured` (the top of measured/), by its path there with `/` (a
/// directory for a library or a corpus, a file for a console's runs): each platform's root, its
/// `firmware/<fw>/` roots, their corpora and their `hardware/`, sorted.
pub fn every(measured: &Path) -> Vec<(String, Entry)> {
    let mut out = Vec::new();
    for platform in subdirs(measured)
        .into_iter()
        .filter(|p| atlas_shared::platforms::is_platform(p))
    {
        let base = root(measured, &platform);
        let mut roots = vec![(platform.clone(), base.clone())];
        for fw in subdirs(&base.join("firmware")) {
            roots.push((
                format!("{platform}/firmware/{fw}"),
                base.join("firmware").join(&fw),
            ));
        }
        for (rel, dir) in roots {
            for library in libraries(&dir) {
                out.push((format!("{rel}/{library}"), Entry::Library));
            }
            for (id, library) in corpora(&dir) {
                out.push((format!("{rel}/callers/{id}/{library}"), Entry::Corpus));
            }
            let mut hardware: Vec<String> = std::fs::read_dir(dir.join("hardware"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".json"))
                .collect();
            hardware.sort();
            for name in hardware {
                out.push((format!("{rel}/hardware/{name}"), Entry::Hardware));
            }
        }
    }
    out.sort();
    out
}

/// The document of the entry `rel` of `measured` ([`every`]): a directory's files assembled, a
/// console's file read.
pub fn read_entry(measured: &Path, rel: &str, entry: Entry) -> Result<Value, String> {
    let path = measured.join(rel);
    match entry {
        Entry::Library => read_library(&path),
        Entry::Corpus => read_corpus(&path),
        Entry::Hardware => std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            .map_err(|e| format!("{}: {e}", path.display())),
    }
}

fn subdirs(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// The platform and the library a file below measured/ is of, from its path there (`rel`, with
/// `/`): `<platform>/<lib>/<kind>.json` and the same below `firmware/<fw>/` and `callers/<id>/`, and
/// a console's `<platform>/hardware/<lib>.json`. None for what is of no library (the README).
pub fn library_of(rel: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = rel.split('/').collect();
    let (platform, last) = (*parts.first()?, *parts.last()?);
    if parts.len() < 3 || !atlas_shared::platforms::is_platform(platform) {
        return None;
    }
    let stem = last.strip_suffix(".json")?;
    let library = if parts[parts.len() - 2] == "hardware" {
        stem
    } else {
        parts[parts.len() - 2]
    };
    (!RESERVED.contains(&library)).then(|| (platform.to_string(), library.to_string()))
}

// --- read ------------------------------------------------------------------------------------------

/// A library's measurement in its directory `dir`, assembled from its kinds' files.
pub fn read_library(dir: &Path) -> Result<Value, String> {
    read_dir(dir, Family::Library)
}

/// What a caller corpus shows of a library, assembled from the files of its directory `dir`.
pub fn read_corpus(dir: &Path) -> Result<Value, String> {
    read_dir(dir, Family::Corpus)
}

/// `root`'s measurement of `library`, assembled.
pub fn read(root: &Path, library: &str) -> Result<Value, String> {
    read_library(&library_dir(root, library))
}

/// The files of `family` in `dir`, each parsed, by kind.
pub fn read_files(dir: &Path, family: Family) -> Result<BTreeMap<String, Value>, String> {
    let mut files = BTreeMap::new();
    for kind in family.kinds() {
        let path = file(dir, kind);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        files.insert(kind.to_string(), doc);
    }
    Ok(files)
}

/// The document the files in `dir` assemble into, of the family its `core.json` names: a
/// library's or a corpus's.
pub fn read_any(dir: &Path) -> Result<Value, String> {
    let core = file(dir, "core");
    let text = std::fs::read_to_string(&core).map_err(|e| format!("{}: {e}", core.display()))?;
    let schema = serde_json::from_str::<Value>(&text)
        .map_err(|e| format!("{}: {e}", core.display()))?["schema"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_default();
    let family = Family::of_file_schema(&schema).ok_or_else(|| {
        format!(
            "{}: schema {schema:?}, neither {} nor {} (decision-26)",
            core.display(),
            Family::Library.file_schema(),
            Family::Corpus.file_schema()
        )
    })?;
    read_dir(dir, family)
}

/// The document `family`'s files in `dir` assemble into.
pub fn read_dir(dir: &Path, family: Family) -> Result<Value, String> {
    let files = read_files(dir, family)?;
    assemble(&files, family).map_err(|e| format!("{}: {e}", dir.display()))
}

/// The digest each file in `dir` records, by kind; a file that is missing or records none is
/// absent.
pub fn recorded_digests(dir: &Path, family: Family) -> BTreeMap<String, String> {
    family
        .kinds()
        .iter()
        .filter_map(|kind| Some((kind.to_string(), recorded_digest(&file(dir, kind))?)))
        .collect()
}

/// The digest the file at `path` records, read without reading the file as a document: its
/// top-level `"digest"` line as [`crate::render::render`] writes it.
pub fn recorded_digest(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let at = text.find("\n  \"digest\": \"")? + "\n  \"digest\": \"".len();
    let digest: String = text[at..].chars().take_while(|c| *c != '"').collect();
    is_digest(&digest).then_some(digest)
}

/// Whether `s` is a digest as a file records one: 64 lower-case hex digits.
pub fn is_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The digest a document assembled from files of these digests is at: what its `tools[]` entry
/// for orbatlas names (`sha256:<digest>`), one digest for the files together.
pub fn combined(digests: &BTreeMap<String, String>) -> String {
    let lines: String = digests.iter().map(|(k, d)| format!("{k} {d}\n")).collect();
    atlas_shared::sha256(format!("orbatlas measured files\n{lines}").as_bytes())
}

// --- split and assemble ----------------------------------------------------------------------------

/// `doc`, a document of `family` as the ingest makes it, as its kinds' files, by kind: each with
/// its envelope (`schema`, `kind`, `library`, `digest`, the `digest` a kind's `digest_of` gives)
/// and its `methods` table. The orbatlas tool's `revision` is the files' together ([`combined`]),
/// so no file writes it.
pub fn split(
    doc: &Value,
    family: Family,
    digest_of: &dyn Fn(&str) -> String,
) -> Result<BTreeMap<String, Value>, String> {
    let mut core = doc
        .as_object()
        .cloned()
        .ok_or("a measured document is an object")?;
    let library = core
        .get("library")
        .and_then(Value::as_str)
        .ok_or("a measured document names its library")?
        .to_string();
    if core.get("schema").and_then(Value::as_str) != Some(family.schema()) {
        return Err(format!(
            "a document of schema {} is split as {}'s files",
            core.get("schema").unwrap_or(&Value::Null),
            family.schema()
        ));
    }
    core.remove("schema");
    core.remove("library");
    for key in ENVELOPE {
        if core.contains_key(*key) {
            return Err(format!("a document holds {key:?}, which its files write"));
        }
    }
    let mut taken: BTreeMap<&str, Map<String, Value>> = family
        .kinds()
        .iter()
        .filter(|k| **k != "core")
        .map(|k| (*k, Map::new()))
        .collect();
    for (kind, part) in parts(family) {
        let into = taken.get_mut(kind).ok_or("a part of no kind")?;
        match part {
            Part::Top(key) => {
                if let Some(v) = core.remove(*key) {
                    into.insert((*key).to_string(), v);
                }
            }
            Part::Field(path) => {
                for (nid, record) in functions_mut(&mut core) {
                    if let Some(v) = take_path(record, path) {
                        put_path(function_entry(into, &nid), path, v);
                    }
                }
            }
            Part::CallerField(key) => {
                for (nid, record) in functions_mut(&mut core) {
                    let Some(callers) = record.get_mut("callers").and_then(Value::as_array_mut)
                    else {
                        continue;
                    };
                    if !callers.iter().any(|c| c.get(*key).is_some()) {
                        continue;
                    }
                    let mut entries = Vec::new();
                    for c in callers.iter_mut() {
                        let mut entry = Map::new();
                        entry.insert("id".into(), c.get("id").cloned().unwrap_or(Value::Null));
                        if let Some(v) = c.as_object_mut().and_then(|c| c.remove(*key)) {
                            entry.insert((*key).to_string(), v);
                        }
                        entries.push(Value::Object(entry));
                    }
                    function_entry(into, &nid).insert("callers".into(), Value::Array(entries));
                }
            }
        }
    }
    strip_revision(&mut core);
    let mut contents: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    contents.insert("core".into(), core);
    for (kind, content) in taken {
        contents.insert(kind.to_string(), content);
    }
    let mut out = BTreeMap::new();
    for (kind, content) in contents {
        let mut file = Value::Object(content);
        let methods = to_ids(&mut file)?;
        let o = file.as_object_mut().ok_or("an object")?;
        o.insert("schema".into(), json!(family.file_schema()));
        o.insert("kind".into(), json!(kind));
        o.insert("library".into(), json!(library));
        o.insert("digest".into(), json!(digest_of(&kind)));
        o.insert("methods".into(), Value::Object(methods));
        out.insert(kind, file);
    }
    Ok(out)
}

/// The one document `files`, a directory's files of `family` by kind, assemble into: what
/// [`split`] was given, the orbatlas tool's `revision` the files' digests [`combined`]. Refused
/// where a kind's file is missing or another's, a method id is no entry of its file's table, or a
/// kind's records are of a function, or a caller, its `core` does not hold.
pub fn assemble(files: &BTreeMap<String, Value>, family: Family) -> Result<Value, String> {
    let mut contents: BTreeMap<&str, Map<String, Value>> = BTreeMap::new();
    let mut digests = BTreeMap::new();
    let mut library = None;
    for kind in family.kinds() {
        let mut file = files
            .get(*kind)
            .cloned()
            .ok_or_else(|| format!("no {kind}.json"))?;
        let envelope = |key: &str| file.get(key).and_then(Value::as_str).map(str::to_string);
        if envelope("schema").as_deref() != Some(family.file_schema()) {
            return Err(format!(
                "{kind}.json: schema {}, not {} (decision-26: measured/ is regenerated in the new \
                 layout, the old one is not read)",
                file.get("schema").unwrap_or(&Value::Null),
                family.file_schema()
            ));
        }
        if envelope("kind").as_deref() != Some(*kind) {
            return Err(format!(
                "{kind}.json: kind {}",
                file.get("kind").unwrap_or(&Value::Null)
            ));
        }
        let lib = envelope("library").ok_or_else(|| format!("{kind}.json: no library"))?;
        match &library {
            None => library = Some(lib),
            Some(l) if *l == lib => {}
            Some(l) => return Err(format!("{kind}.json is of {lib}, core.json of {l}")),
        }
        let digest = envelope("digest")
            .filter(|d| is_digest(d))
            .ok_or_else(|| format!("{kind}.json: no digest"))?;
        digests.insert(kind.to_string(), digest);
        let methods = match file.get("methods") {
            Some(Value::Object(m)) => m.clone(),
            _ => return Err(format!("{kind}.json: no methods table")),
        };
        if let Some(o) = file.as_object_mut() {
            for key in ENVELOPE {
                o.remove(*key);
            }
        }
        from_ids(&mut file, &methods).map_err(|e| format!("{kind}.json: {e}"))?;
        contents.insert(
            kind,
            file.as_object().cloned().ok_or("a file is an object")?,
        );
    }
    let mut doc = contents.remove("core").ok_or("no core.json")?;
    for (kind, part) in parts(family) {
        let from = contents.get_mut(kind).ok_or("a part of no kind")?;
        match part {
            Part::Top(key) => {
                if let Some(v) = from.remove(*key) {
                    doc.insert((*key).to_string(), v);
                }
            }
            Part::Field(path) => {
                for (nid, entry) in functions_of(from) {
                    if let Some(v) = take_path(entry, path) {
                        let record = function_in(&mut doc, &nid, kind)?;
                        put_path(record, path, v);
                    }
                }
            }
            Part::CallerField(key) => {
                for (nid, entry) in functions_of(from) {
                    let Some(Value::Array(entries)) = entry.remove("callers") else {
                        continue;
                    };
                    let record = function_in(&mut doc, &nid, kind)?;
                    let callers = record
                        .get_mut("callers")
                        .and_then(Value::as_array_mut)
                        .ok_or_else(|| {
                            format!("{kind}.json: {nid}'s callers, and core.json lists none")
                        })?;
                    if callers.len() != entries.len() {
                        return Err(format!(
                            "{kind}.json: {nid}'s {} callers, and core.json lists {}",
                            entries.len(),
                            callers.len()
                        ));
                    }
                    for (c, mut e) in callers.iter_mut().zip(entries) {
                        if c.get("id") != e.get("id") {
                            return Err(format!(
                                "{kind}.json: {nid}'s caller {}, where core.json lists {}",
                                e.get("id").unwrap_or(&Value::Null),
                                c.get("id").unwrap_or(&Value::Null)
                            ));
                        }
                        if let (Some(v), Some(c)) = (
                            e.as_object_mut().and_then(|e| e.remove(*key)),
                            c.as_object_mut(),
                        ) {
                            c.insert((*key).to_string(), v);
                        }
                    }
                }
            }
        }
    }
    // Every kind's file is taken whole: what is left is a record no part reads.
    for (kind, rest) in &contents {
        let left: Vec<String> = rest
            .iter()
            .filter(|(k, v)| {
                !(k.as_str() == "functions"
                    && v.as_object().is_some_and(|f| f.values().all(emptied)))
            })
            .map(|(k, _)| k.clone())
            .collect();
        if !left.is_empty() {
            return Err(format!(
                "{kind}.json holds {} that no reader of it reads",
                left.join(", ")
            ));
        }
    }
    let mut out = Map::new();
    out.insert("schema".into(), json!(family.schema()));
    out.insert(
        "library".into(),
        json!(library.ok_or("no file names a library")?),
    );
    out.extend(doc);
    let mut doc = Value::Object(out);
    set_revision(&mut doc, &combined(&digests));
    Ok(doc)
}

/// Whether `v` is an object of nothing but objects emptied as their parts were taken.
fn emptied(v: &Value) -> bool {
    v.as_object().is_some_and(|o| o.values().all(emptied))
}

/// Every function record of `doc`'s `functions`, by NID.
fn functions_mut(doc: &mut Map<String, Value>) -> Vec<(String, &mut Map<String, Value>)> {
    doc.get_mut("functions")
        .and_then(Value::as_object_mut)
        .into_iter()
        .flat_map(|f| f.iter_mut())
        .filter_map(|(nid, r)| Some((nid.clone(), r.as_object_mut()?)))
        .collect()
}

/// Every entry of a kind's `functions`, by NID, emptied as they are taken.
fn functions_of(content: &mut Map<String, Value>) -> Vec<(String, &mut Map<String, Value>)> {
    functions_mut(content)
}

/// The record of `nid` in `doc`'s functions, or why a kind's entry of it is refused.
fn function_in<'d>(
    doc: &'d mut Map<String, Value>,
    nid: &str,
    kind: &str,
) -> Result<&'d mut Map<String, Value>, String> {
    doc.get_mut("functions")
        .and_then(|f| f.get_mut(nid))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("{kind}.json: {nid}, a function core.json does not hold"))
}

/// The entry of `nid` in a kind's `functions`, made where it is not there.
fn function_entry<'m>(
    content: &'m mut Map<String, Value>,
    nid: &str,
) -> &'m mut Map<String, Value> {
    let functions = content
        .entry("functions")
        .or_insert_with(|| Value::Object(Map::new()));
    if !functions.is_object() {
        *functions = Value::Object(Map::new());
    }
    let entry = functions
        .as_object_mut()
        .map(|f| f.entry(nid).or_insert_with(|| Value::Object(Map::new())));
    match entry {
        Some(Value::Object(m)) => m,
        _ => unreachable!("an entry made an object"),
    }
}

/// The value at `path` taken out of `record`, where it is there.
fn take_path(record: &mut Map<String, Value>, path: &[&str]) -> Option<Value> {
    match path {
        [] => None,
        [key] => record.remove(*key),
        [key, rest @ ..] => take_path(record.get_mut(*key)?.as_object_mut()?, rest),
    }
}

/// `value` put at `path` in `record`, the objects on the way made where they are not there.
fn put_path(record: &mut Map<String, Value>, path: &[&str], value: Value) {
    match path {
        [] => {}
        [key] => {
            record.insert((*key).to_string(), value);
        }
        [key, rest @ ..] => {
            let inner = record
                .entry(*key)
                .or_insert_with(|| Value::Object(Map::new()));
            if let Some(inner) = inner.as_object_mut() {
                put_path(inner, rest, value);
            }
        }
    }
}

/// The orbatlas tool's entry of `doc`'s `tools`.
fn orbatlas_tool(tools: &mut Value) -> Option<&mut Map<String, Value>> {
    tools
        .as_array_mut()?
        .iter_mut()
        .filter_map(Value::as_object_mut)
        .find(|t| t.get("name").and_then(Value::as_str) == Some("orbatlas"))
}

fn strip_revision(doc: &mut Map<String, Value>) {
    if let Some(tool) = doc.get_mut("tools").and_then(orbatlas_tool) {
        tool.remove("revision");
    }
}

fn set_revision(doc: &mut Value, digest: &str) {
    if let Some(tool) = doc.get_mut("tools").and_then(orbatlas_tool) {
        tool.insert("revision".into(), json!(format!("sha256:{digest}")));
    }
}

/// The id a `methods` table names `text` by: the first [`METHOD_ID`] hex digits of its sha256.
pub fn method_id(text: &str) -> String {
    atlas_shared::sha256(text.as_bytes())[..METHOD_ID].to_string()
}

/// Every text of [`METHOD_KEYS`] in `value` replaced by its id, and the table of them.
fn to_ids(value: &mut Value) -> Result<Map<String, Value>, String> {
    let mut table: BTreeMap<String, String> = BTreeMap::new();
    let mut clash = None;
    walk_texts(value, &mut |text: &mut String| {
        let id = method_id(text);
        match table.get(&id) {
            Some(other) if other != text => clash = Some(id.clone()),
            _ => {
                table.insert(id.clone(), text.clone());
            }
        }
        *text = id;
    });
    if let Some(id) = clash {
        return Err(format!("two method texts share the id {id}"));
    }
    Ok(table
        .into_iter()
        .map(|(k, v)| (k, Value::String(v)))
        .collect())
}

/// Every id of [`METHOD_KEYS`] in `value` replaced by its text in `table`; refused where an id is
/// none of the table's, or the table holds a text nothing names.
fn from_ids(value: &mut Value, table: &Map<String, Value>) -> Result<(), String> {
    let mut unknown = BTreeSet::new();
    let mut used = BTreeSet::new();
    walk_texts(
        value,
        &mut |id: &mut String| match table.get(id.as_str()).and_then(Value::as_str) {
            Some(text) => {
                used.insert(id.clone());
                *id = text.to_string();
            }
            None => {
                unknown.insert(id.clone());
            }
        },
    );
    if let Some(id) = unknown.first() {
        return Err(format!(
            "method id {id:?} is not in the file's methods table"
        ));
    }
    if let Some(id) = table.keys().find(|k| !used.contains(*k)) {
        return Err(format!("methods table entry {id} is named by no record"));
    }
    Ok(())
}

/// Each string value of a key of [`METHOD_KEYS`] in `value`, at any depth, given to `f`.
fn walk_texts(value: &mut Value, f: &mut dyn FnMut(&mut String)) {
    match value {
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                match v {
                    Value::String(s) if METHOD_KEYS.contains(&k.as_str()) => f(s),
                    other => walk_texts(other, f),
                }
            }
        }
        Value::Array(items) => {
            for v in items {
                walk_texts(v, f);
            }
        }
        _ => {}
    }
}

/// `doc` of `family` written into `dir` as its kinds' files, each rendered
/// ([`crate::render::render`]) and written only where its bytes differ from the file there (a
/// file the same is left untouched). `only`, when given, are the kinds written; the others are
/// left as they are. The kinds whose file was written.
pub fn write(
    dir: &Path,
    doc: &Value,
    family: Family,
    digest_of: &dyn Fn(&str) -> String,
    only: Option<&BTreeSet<String>>,
) -> Result<Vec<String>, String> {
    let files = split(doc, family, digest_of)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut written = Vec::new();
    for (kind, file) in files {
        if only.is_some_and(|o| !o.contains(&kind)) {
            continue;
        }
        let path = self::file(dir, &kind);
        let text = crate::render::render(&file);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            continue;
        }
        std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
        written.push(kind);
    }
    Ok(written)
}

/// Each kind's file of `doc` rendered, by kind: what [`write`] writes.
pub fn rendered(
    doc: &Value,
    family: Family,
    digest_of: &dyn Fn(&str) -> String,
) -> Result<BTreeMap<String, String>, String> {
    Ok(split(doc, family, digest_of)?
        .into_iter()
        .map(|(k, v)| (k, crate::render::render(&v)))
        .collect())
}

/// A digest no code makes, for a document written by a test or a fixture rather than measured.
pub fn unmeasured(_kind: &str) -> String {
    "0".repeat(64)
}
