// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The annotations files a session holds (ps4-abi decision-38, ABI-153): one per image of a library, read
//! when the library opens, edited in memory, held at every edit to what `ps4-abi check` holds the
//! file to (abi-core's [`atlas_choices::annotations::check`], and no rule of this crate's), and written
//! through [`File::save_checked`] only under a
//! directory called `annotations`.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use atlas_choices::annotations::{self as core, Annotations, Storage};
use atlas_choices::names::{parse_address, Fault};
use atlas_choices::stepped::{self, Stepped};
use serde_json::{json, Map, Value};

use crate::global_index::Indexed;
use crate::{unsaved, Refusal};

/// A reading-open reason as stored. Policies checking reasons must use this same form.
/// Case and whitespace within the reason are preserved.
pub fn normalize_reading_open_reason(reason: &str) -> &str {
    reason.trim()
}

/// ATL-45: one part of a split, as [`File::set_splits`] writes it: a register value by its key
/// (`range` none), or a range `[from, to]` of a stack slot; its name (empty: taken away) and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPart {
    pub storage: Storage,
    pub range: Option<(u64, u64)>,
    pub name: String,
    pub ty: Option<String>,
}

/// A base library file or an alternate image filename under annotations/, with no
/// `measured` or `names` anywhere in its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotationsPath(PathBuf);

impl AnnotationsPath {
    pub fn new(path: impl Into<PathBuf>) -> Result<AnnotationsPath, String> {
        let path: PathBuf = path.into();
        let root = path.parent().and_then(Path::parent).and_then(Path::parent);
        let in_annotations = root
            .and_then(Path::file_name)
            .is_some_and(|d| d == core::DIR);
        let yaml = path.extension().is_some_and(|e| e == "yaml");
        let other = path
            .components()
            .any(|c| matches!(c, Component::Normal(n) if n == "measured" || n == "names"));
        if !in_annotations || !yaml || other {
            return Err(format!(
                "{} is not an annotations file: this tool writes \
                 annotations/<platform>/<firmware>/<library or image filename>.yaml (decision-38)",
                path.display()
            ));
        }
        Ok(AnnotationsPath(path))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// `ty` (a type as names/ spells one) with the structure `from` named `to`: `struct A *` as
/// `struct B *`; `ty` as it is where it names no `from`.
fn rename_type(ty: &str, from: &str, to: &str) -> String {
    atlas_choices::constant_sets::respell(ty, from, to)
}

/// Rewrite type references while retaining their evidence and the structure's identity.
pub(crate) fn rename_references(value: &mut Value, from: &str, to: &str) {
    atlas_choices::constant_sets::respell_references(value, &[(from, to)]);
}

/// What `check` needs of an image's measurement: its library, its image, where its exports are,
/// and its global state (ps4-abi ABI-152), which a global structure is held to. Kept instead of the
/// measurement, which can be megabytes.
fn image_of(measured: &Value) -> Value {
    let exports: Map<String, Value> = measured["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(nid, r)| (nid.clone(), json!({"address": r["address"]})))
        .collect();
    json!({
        "library": measured["library"],
        "image": measured["image"],
        "functions": exports,
        "globals": measured["globals"],
    })
}

/// The field of a structure a fault at `at` of `doc` is about (ATL-42): `+0xc` for one at
/// `structures[i].fields[j]` or at `globals[i].fields[j]` (an instance's field is its
/// structure's), `size` for a structure's size; `None` for any other.
fn located(doc: &Map<String, Value>, at: &str) -> Option<String> {
    let index = |text: &str, key: &str| -> Option<usize> {
        let rest = text.split_once(&format!("{key}["))?.1;
        rest.split(']').next()?.parse().ok()
    };
    let list = |key: &str| doc.get(key).and_then(Value::as_array);
    let structure = if at.starts_with("structures[") {
        list("structures")?.get(index(at, "structures")?)?
    } else if at.starts_with("globals[") {
        let g = list("globals")?.get(index(at, "globals")?)?;
        let ty = core::type_name(g["type"].as_str()?);
        list("structures")?
            .iter()
            .find(|s| s["name"].as_str() == Some(ty))?
    } else {
        return None;
    };
    match index(at, "fields") {
        Some(j) => {
            let offset = structure["fields"].get(j)?["offset"].as_u64()?;
            Some(format!("+{offset:#x}"))
        }
        None => at.ends_with(".size").then(|| "size".to_string()),
    }
}

/// One change of a structure of an image's annotations/ (ATL-42), a field by its offset: what the
/// Structures view's field table makes, each one edit.
#[derive(Debug, Clone, PartialEq)]
pub enum Reshape {
    /// Change the image type's kind; union members are addressed by name.
    Kind {
        union: bool,
    },
    Member {
        old_name: Option<String>,
        name: String,
        size: u64,
        ty: Option<String>,
        source: Option<Value>,
    },
    RemoveMember {
        name: String,
    },
    /// The field at `offset`, `size` bytes, named and typed (`None`: no type): a new one, or the
    /// one there rewritten. `source` backs the name and the type.
    Field {
        offset: u64,
        size: u64,
        name: String,
        ty: Option<String>,
        source: Option<Value>,
    },
    /// The field at `offset` removed: its bytes a gap again.
    Remove {
        offset: u64,
    },
    /// The field at `offset` split at `at` (an offset of the structure inside it): it keeps its
    /// name over the bytes before, its type dropped; the bytes after are a field `name`, backed by
    /// `source`.
    Split {
        offset: u64,
        at: u64,
        name: String,
        source: Option<Value>,
    },
    /// The field at `offset` and the one after it made one, under the first's name, over both and
    /// the gap between them, its type dropped.
    Merge {
        offset: u64,
    },
    /// The structure's size.
    Size {
        size: u64,
    },
    /// The structure renamed, every instance and local of it with it.
    Rename {
        name: String,
        source: Option<Value>,
    },
    /// The structure removed; with `instances`, the globals that are instances of it with it.
    /// Refused while an instance stands without `instances`, or while a local, a field or a
    /// variable is typed by it.
    Delete {
        instances: bool,
    },
}

/// An annotations document, and what it says as last read ([`File::read`]): the names of an image's
/// functions are asked of it once per global of a reading (atl-107.65), and reading it is slow.
/// Any change forgets what was read.
#[derive(Clone, Debug, Default)]
pub(crate) struct Doc {
    map: Map<String, Value>,
    read: std::cell::RefCell<Option<Arc<Annotations>>>,
}

impl From<Map<String, Value>> for Doc {
    fn from(map: Map<String, Value>) -> Doc {
        Doc {
            map,
            read: Default::default(),
        }
    }
}

impl PartialEq for Doc {
    fn eq(&self, other: &Doc) -> bool {
        self.map == other.map
    }
}

impl std::ops::Deref for Doc {
    type Target = Map<String, Value>;

    fn deref(&self) -> &Map<String, Value> {
        &self.map
    }
}

impl std::ops::DerefMut for Doc {
    fn deref_mut(&mut self) -> &mut Map<String, Value> {
        self.read.get_mut().take();
        &mut self.map
    }
}

/// One image's annotations file, as read and as edited.
#[derive(Clone)]
pub(crate) struct File {
    pub path: AnnotationsPath,
    /// The image it is for, as measured: see [`image_of`].
    image: Arc<Value>,
    /// That image's indexed accesses, which an array is held to (atl-107.48): none until the
    /// session says which store to read it from.
    indexed: Arc<Indexed>,
    pub doc: Doc,
    preamble: String,
    on_disk: Option<String>,
    reported: Option<Option<String>>,
    pub dirty: bool,
}

/// The one annotations layout: library stem for the base, full image filename for alternates.
pub(crate) fn path_for(
    root: &Path,
    platform: &str,
    firmware: &str,
    measured: &Value,
    alternate: bool,
) -> Result<std::path::PathBuf, String> {
    let key = if alternate {
        Path::new(crate::code::record_image(measured, &Value::Null))
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("annotations need an image filename")?
    } else {
        measured["library"]
            .as_str()
            .ok_or("annotations need a library")?
    };
    Ok(core::path_for(root, platform, firmware, key))
}

impl File {
    /// The file of the image `measured` was measured from, at `firmware` of `platform`, under
    /// `root`; a file that does not exist yet starts as an empty one for that image.
    pub fn open(
        root: &Path,
        platform: &str,
        firmware: &str,
        measured: &Value,
    ) -> Result<File, String> {
        let path = AnnotationsPath::new(path_for(root, platform, firmware, measured, false)?)?;
        Self::open_at(path, measured, false)
    }

    /// The alternate's own file, even when its bytes are identical to the base's.
    pub(crate) fn open_alternate(
        root: &Path,
        platform: &str,
        firmware: &str,
        measured: &Value,
    ) -> Result<File, String> {
        let path = path_for(root, platform, firmware, measured, true)?;
        Self::open_at(AnnotationsPath::new(path)?, measured, true)
    }

    fn open_at(path: AnnotationsPath, measured: &Value, alternate: bool) -> Result<File, String> {
        let library = measured["library"].as_str().unwrap_or("");
        let on_disk = crate::on_disk_at(path.as_path())?;
        let (mut doc, preamble) = match &on_disk {
            Some(text) => (
                core::read(text).map_err(|e| format!("{}{e}", path.as_path().display()))?,
                core::preamble(text),
            ),
            None => (
                core::empty(
                    library,
                    measured["image"]["source_path"].as_str().unwrap_or(""),
                    measured["image"]["sha256"].as_str().unwrap_or(""),
                ),
                core::default_preamble(if alternate {
                    crate::code::record_image(measured, &Value::Null)
                } else {
                    library
                }),
            ),
        };
        if alternate {
            doc.remove("library");
        }
        Ok(File {
            path,
            image: Arc::new(image_of(measured)),
            indexed: Arc::new(Indexed::of(measured, None, None)),
            doc: doc.into(),
            preamble,
            on_disk,
            reported: None,
            dirty: false,
        })
    }

    pub(crate) fn library(&self) -> &str {
        self.image["library"].as_str().unwrap_or("")
    }

    /// Validate the measured image binding of an already selected document.
    pub(crate) fn is_for(&self, measured: &Value) -> bool {
        self.sha256() == measured["image"]["sha256"].as_str().unwrap_or("")
            && self.image["image"]["source_path"] == measured["image"]["source_path"]
            && self.image["image"]["firmware"] == measured["image"]["firmware"]
            && self.image["image"]["platform"] == measured["image"]["platform"]
    }

    pub fn sha256(&self) -> &str {
        self.image["image"]["sha256"].as_str().unwrap_or("")
    }

    fn shown(&self) -> String {
        self.path.as_path().display().to_string()
    }

    /// What it says, where it is this image's; else why nothing of it is applied (ps4-abi decision-38).
    pub fn annotations(&self) -> Result<Annotations, String> {
        self.read().map(|a| (*a).clone())
    }

    /// As [`Self::annotations`], read once until the document changes.
    pub fn read(&self) -> Result<Arc<Annotations>, String> {
        if let Some(read) = &*self.doc.read.borrow() {
            return Ok(Arc::clone(read));
        }
        if self.doc.get("image").and_then(|i| i["path"].as_str())
            != self.image["image"]["source_path"].as_str()
        {
            return Err(format!(
                "{}: annotations name another image path",
                self.shown()
            ));
        }
        let read = core::for_image(&self.doc, self.sha256())
            .map(Arc::new)
            .map_err(|why| format!("{}: {why}", self.shown()))?;
        *self.doc.read.borrow_mut() = Some(Arc::clone(&read));
        Ok(read)
    }

    /// Whether the file on disk exists or an edit made one.
    pub fn exists(&self) -> bool {
        self.on_disk.is_some() || self.dirty
    }

    /// Contents before any edit, independent of when this document was registered. A new
    /// file starts with its image header; loading that header is not a submission's choice.
    pub(crate) fn saved_document(&self) -> Map<String, Value> {
        let mut doc = self.on_disk.as_deref().map_or_else(
            || {
                core::empty(
                    self.library(),
                    self.image["image"]["source_path"].as_str().unwrap_or(""),
                    self.sha256(),
                )
            },
            |text| {
                core::read(text).expect("an open annotations file has a readable saved document")
            },
        );
        if !self.doc.contains_key("library") {
            doc.remove("library");
        }
        doc
    }

    pub fn faults(&self) -> Vec<Fault> {
        let read = |range| self.indexed.over(&self.image["globals"], range);
        core::check_with(&self.doc, Some(&self.image), &Stepped::Read(&read)).faults
    }

    /// What a save refuses: as [`Self::faults`], but where the image cannot be read an array in the
    /// file waits for it, as `check` without a store says; the edit that lays one never does.
    pub(crate) fn save_faults(&self) -> Vec<Fault> {
        crate::global_index::report(&self.doc, &self.image, &self.indexed).faults
    }

    /// The store its image is read from, where none was given before.
    pub(crate) fn read_from(&mut self, store: &Path, home: Option<&Path>) {
        if !self.indexed.has_store() {
            self.indexed = Arc::new(Indexed::of(&self.image, Some(store), home));
        }
    }

    /// The functions that reach the image's data in `range` through an address they are given, by
    /// the image read (atl-107.84); none where it cannot be.
    pub(crate) fn reached_through_calls(&self, range: std::ops::Range<u64>) -> Vec<u64> {
        let accesses = self.indexed.over(&self.image["globals"], range);
        let given = accesses.iter().filter(|a| !a.through.is_empty());
        given.map(|a| a.function).collect()
    }

    /// What the count of the array at `at` rests on ([`stepped::count_rests_on`]), and the calls its
    /// evidence comes through ([`stepped::through_calls`]); `None` where no array is there.
    pub fn count_rests_on(&self, at: u64) -> Option<String> {
        let read = self.read().ok()?;
        let g = read.globals.iter().find(|g| g.at == at && g.count > 1)?;
        if let Err(why) = self.indexed.readable() {
            return Some(format!(
                "its count is a choice, and what it rests on is unknown: the image is not read: \
                 {why}"
            ));
        }
        let range = g.at..g.at.saturating_add(g.size);
        let accesses = self.indexed.over(&self.image["globals"], range);
        let count = stepped::count_rests_on(g, &accesses);
        Some(match stepped::through_calls(g, &accesses) {
            Some(calls) => format!("{count}; {calls}"),
            None => count,
        })
    }

    pub fn list(&self, section: &str) -> &[Value] {
        self.doc
            .get(section)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn list_mut(&mut self, section: &str) -> Result<&mut Vec<Value>, Refusal> {
        self.doc
            .entry(section.to_string())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| {
                Refusal(format!(
                    "`{section}` in {} is not a list",
                    self.path.as_path().display()
                ))
            })
    }

    /// `edit` made where it adds no contradiction `check` would refuse; else nothing changes and the
    /// refusal is check's. A missing source is what the next line asks for, so it is let through.
    /// A file refused for another image's sha256 takes no edit.
    pub fn checked<R>(
        &mut self,
        edit: impl FnOnce(&mut File) -> Result<R, Refusal>,
    ) -> Result<R, Refusal> {
        self.checked_at(edit).map_err(|(_, r)| r)
    }

    /// As [`Self::checked`], a refusal with the field of a structure it is about where it is about
    /// one (ATL-42): `+0xc`, the field's offset, or `size`.
    pub fn checked_at<R>(
        &mut self,
        edit: impl FnOnce(&mut File) -> Result<R, Refusal>,
    ) -> Result<R, (Option<String>, Refusal)> {
        self.annotations().map_err(|r| (None, Refusal(r)))?;
        let mut had = self.faults();
        let (before, dirty) = (self.doc.clone(), self.dirty);
        let out = edit(self).map_err(|r| (None, r))?;
        let new = self.faults().into_iter().find(|f| {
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
            let at = located(&self.doc, &f.at);
            self.doc = before;
            self.dirty = dirty;
            return Err((at, Refusal(format!("{}: {}", f.code, f.message))));
        }
        self.dirty = true;
        Ok(out)
    }

    pub fn set_reading_open(
        &mut self,
        function: u64,
        item: &str,
        reason: Option<&str>,
        source: Value,
        fingerprint: Option<Value>,
    ) -> Result<(), Refusal> {
        self.checked(|f| {
            let list = f.list_mut("reading_open")?;
            list.retain(|e| !(e["function"].as_str().and_then(parse_address) == Some(function) && e["item"].as_str() == Some(item)));
            if let Some(reason) = reason {
                let mut entry = json!({"function": format!("{function:#x}"), "item": item, "reason": normalize_reading_open_reason(reason), "sources": [source]});
                if let Some(fingerprint) = fingerprint {
                    entry["fingerprint"] = fingerprint;
                }
                list.push(entry);
            }
            Ok(())
        })
    }

    /// The reasons of `function` saved under the first key of each of `names` given its second, all
    /// at once: a name one gives up may be the one another takes. Nothing else of them changes.
    pub(crate) fn rename_reading_open(
        &mut self,
        function: u64,
        names: &[(String, String)],
    ) -> Result<(), Refusal> {
        self.checked(|f| {
            for entry in f.list_mut("reading_open")? {
                if entry["function"].as_str().and_then(parse_address) != Some(function) {
                    continue;
                }
                let new = names.iter().find(|(old, _)| entry["item"] == *old);
                if let Some((_, new)) = new {
                    entry["item"] = json!(new);
                }
            }
            Ok(())
        })
    }

    /// The text read from the disk; none where there was no file.
    pub(crate) fn read_text(&self) -> Option<&str> {
        self.on_disk.as_deref()
    }

    /// `found`'s fingerprint, by function and key, given to each reason that has none. Entries keep
    /// everything else, and one that has a fingerprint is not touched. ⚠ Refused where the writer
    /// would not write the file back as it is: saving it would then change more than this.
    pub(crate) fn fill_fingerprints(
        &mut self,
        found: &BTreeMap<(u64, String), Value>,
    ) -> Result<(), Refusal> {
        if self.on_disk.as_deref() != Some(self.render().as_str()) {
            return Err(Refusal(format!(
                "not saved {}: saving it would change more than the fingerprints; save it again \
                 first (`atlas-cli resave`)",
                self.shown()
            )));
        }
        self.checked(|f| {
            for entry in f.list_mut("reading_open")? {
                if entry.get("fingerprint").is_some() {
                    continue;
                }
                let key = entry["function"]
                    .as_str()
                    .and_then(parse_address)
                    .zip(entry["item"].as_str().map(str::to_string));
                if let Some(fingerprint) = key.and_then(|k| found.get(&k)) {
                    entry["fingerprint"] = fingerprint.clone();
                }
            }
            Ok(())
        })
    }

    // --- unexported functions --------------------------------------------------------------------

    fn label_index(&self, address: u64) -> Option<usize> {
        self.list("functions")
            .iter()
            .position(|l| l["address"].as_str().and_then(parse_address) == Some(address))
    }

    pub fn label(&self, address: u64) -> Option<String> {
        self.label_index(address).and_then(|i| {
            self.list("functions")[i]["name"]
                .as_str()
                .map(str::to_string)
        })
    }

    /// The description and only the sources backing it, at this image's address.
    pub fn description(&self, address: u64) -> Option<(String, Vec<Value>)> {
        let entry = &self.list("functions")[self.label_index(address)?];
        let text = entry["doc"].as_str()?.to_string();
        let sources = entry["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|s| {
                s["for"]
                    .as_array()
                    .is_some_and(|p| p.contains(&json!("doc")))
            })
            .cloned()
            .collect();
        Some((text, sources))
    }

    /// An empty description removes it, keeping the name and prototype where they stand.
    pub fn set_description(
        &mut self,
        address: u64,
        text: &str,
        source: Option<Value>,
    ) -> Result<(), Refusal> {
        let existing = self.label_index(address);
        self.checked(|f| {
            let i = match existing {
                Some(i) => i,
                None if text.trim().is_empty() => return Ok(()),
                None => {
                    let list = f.list_mut("functions")?;
                    list.push(json!({"address": format!("{address:#x}")}));
                    list.len() - 1
                }
            };
            let entry = f.list_mut("functions")?[i]
                .as_object_mut()
                .ok_or_else(|| Refusal("that entry is not an object".into()))?;
            entry.remove("doc");
            crate::unsource(entry, &[json!("doc")]);
            if !text.trim().is_empty() {
                entry.insert("doc".into(), json!(text.trim()));
                if let Some(source) = source {
                    crate::put_source(entry, source);
                }
            }
            if !entry.contains_key("doc") && !entry.contains_key("name") {
                f.list_mut("functions")?.remove(i);
            }
            Ok(())
        })
    }

    /// The unexported function at `address` named `name`; an empty name removes its name and
    /// prototype, keeping its description. Whether a name stands now.
    pub fn set_label(&mut self, address: u64, name: &str) -> Result<bool, Refusal> {
        let name = name.trim();
        let existing = self.label_index(address);
        if name.is_empty() {
            if let Some(i) = existing {
                self.checked(|f| {
                    let entry = f.list_mut("functions")?[i]
                        .as_object_mut()
                        .ok_or_else(|| Refusal("that entry is not an object".into()))?;
                    if entry.contains_key("doc") {
                        entry.remove("name");
                        entry.remove("returns");
                        entry.remove("params");
                        crate::unsource(entry, &[json!("name"), json!("prototype")]);
                    } else {
                        f.list_mut("functions")?.remove(i);
                    }
                    Ok(())
                })?;
            }
            return Ok(false);
        }
        self.checked(|f| {
            let list = f.list_mut("functions")?;
            match existing
                .and_then(|i| list.get_mut(i))
                .and_then(Value::as_object_mut)
            {
                Some(l) if l.get("name").and_then(Value::as_str) == Some(name) => {}
                Some(l) => {
                    l.insert("name".into(), json!(name));
                    crate::unsource(l, &[json!("name")]);
                }
                None => list.push(json!({"address": format!("{address:#x}"), "name": name})),
            }
            Ok(true)
        })
    }

    pub fn source_label(&mut self, address: u64, source: Value) -> Result<(), Refusal> {
        let i = self
            .label_index(address)
            .ok_or_else(|| Refusal(format!("no name for {address:#x}")))?;
        self.checked(|f| match f.list_mut("functions")?.get_mut(i) {
            Some(Value::Object(l)) => {
                crate::put_source(l, source);
                Ok(())
            }
            _ => Err(Refusal("that entry is not an object".into())),
        })
    }

    /// The prototype a person gave the unexported function at `address` (ATL-39).
    pub fn prototype(&self, address: u64) -> Option<core::Prototype> {
        let i = self.label_index(address)?;
        self.list("functions")[i]
            .as_object()
            .and_then(core::Prototype::of)
    }

    /// The unexported function at `address` given `prototype`, backed by `source` (ATL-39);
    /// `None` takes its prototype away. A prototype rides on the function's name: refused where it
    /// has none.
    pub fn set_prototype(
        &mut self,
        address: u64,
        prototype: Option<&core::Prototype>,
        source: Option<Value>,
    ) -> Result<(), Refusal> {
        let i = self.label_index(address).ok_or_else(|| {
            Refusal(format!(
                "fn_{address:x} has no name: a prototype rides on its name, so name it first"
            ))
        })?;
        self.checked(|f| match f.list_mut("functions")?.get_mut(i) {
            Some(Value::Object(l)) => {
                l.remove("returns");
                l.remove("params");
                crate::unsource(l, &[json!("prototype")]);
                if let Some(p) = prototype {
                    l.extend(p.keys());
                    if let Some(s) = source {
                        crate::put_source(l, s);
                    }
                }
                Ok(())
            }
            _ => Err(Refusal("that entry is not an object".into())),
        })
    }

    // --- locals ----------------------------------------------------------------------------------

    /// The entry naming the whole local at `storage` (a stack slot's range is no such entry,
    /// ATL-45).
    fn local_index(&self, function: u64, storage: Storage) -> Option<usize> {
        self.list("locals").iter().position(|l| {
            l["function"].as_str().and_then(parse_address) == Some(function)
                && l.as_object().and_then(|o| Storage::of(o).ok()) == Some(storage)
                && l.get("from").is_none()
        })
    }

    /// The name and the type a person gave the local at `storage` of `function`.
    pub fn local(&self, function: u64, storage: Storage) -> Option<(String, Option<String>)> {
        let l = &self.list("locals")[self.local_index(function, storage)?];
        Some((
            l["name"].as_str().unwrap_or("").to_string(),
            l["type"].as_str().map(str::to_string),
        ))
    }

    /// The local's `part` (`name` or `type`) set to `text`: an empty type removes the type, an
    /// empty name the whole entry. Whether an entry stands now.
    pub fn set_local(
        &mut self,
        function: u64,
        storage: Storage,
        part: &str,
        text: &str,
    ) -> Result<bool, Refusal> {
        let text = text.trim();
        let existing = self.local_index(function, storage);
        if part == "name" && text.is_empty() {
            if let Some(i) = existing {
                self.checked(|f| {
                    f.list_mut("locals")?.remove(i);
                    Ok(())
                })?;
            }
            return Ok(false);
        }
        if part == "type" && existing.is_none() {
            return Err(Refusal(
                "a type is given to a named local: name it first (Enter)".into(),
            ));
        }
        self.checked(|f| {
            let list = f.list_mut("locals")?;
            let entry = match existing.and_then(|i| list.get_mut(i)) {
                Some(e) => e,
                None => {
                    let mut e = storage.keys();
                    e.insert("function".into(), json!(format!("{function:#x}")));
                    list.push(Value::Object(e));
                    let last = list.len() - 1;
                    &mut list[last]
                }
            };
            let Some(e) = entry.as_object_mut() else {
                return Err(Refusal("that entry is not an object".into()));
            };
            if e.get(part).and_then(Value::as_str) != Some(text) {
                if text.is_empty() {
                    e.remove(part);
                } else {
                    e.insert(part.into(), json!(text));
                }
                crate::unsource(e, &[json!(part)]);
            }
            Ok(true)
        })
    }

    /// ATL-45: a local split in one edit, held to check's rules once, after every part: each part
    /// a register value keyed by its storage (`range` none) or a range `[from, to]` of a stack
    /// slot, given its name and its type (none: no type), backed by `source`; an empty name takes
    /// the part's entry away. A range of a slot replaces any other of the slot it overlaps. How
    /// many parts were named, and how many entries taken away.
    pub fn set_splits(
        &mut self,
        function: u64,
        parts: &[SplitPart],
        source: Value,
    ) -> Result<(usize, usize), Refusal> {
        self.checked(|f| {
            let (mut named, mut taken) = (0, 0);
            for part in parts {
                let list = f.list_mut("locals")?;
                let of = |l: &Value| {
                    let o = l.as_object()?;
                    (o.get("function")?.as_str().and_then(parse_address) == Some(function)
                        && Storage::of(o).ok() == Some(part.storage))
                    .then(|| core::Local::range_of(o))
                };
                if let Some((from, to)) = part.range {
                    let before = list.len();
                    list.retain(|l| match of(l) {
                        Some(Some((a, b))) => a == from || b < from || a > to,
                        _ => true,
                    });
                    taken += before - list.len();
                }
                let at = list.iter().position(|l| match (of(l), part.range) {
                    (Some(None), None) => true,
                    (Some(Some((a, _))), Some((from, _))) => a == from,
                    _ => false,
                });
                let name = part.name.trim();
                if name.is_empty() {
                    if let Some(i) = at {
                        list.remove(i);
                        taken += 1;
                    }
                    continue;
                }
                let i = match at {
                    Some(i) => i,
                    None => {
                        let mut e = part.storage.keys();
                        e.insert("function".into(), json!(format!("{function:#x}")));
                        list.push(Value::Object(e));
                        list.len() - 1
                    }
                };
                let Some(e) = list[i].as_object_mut() else {
                    return Err(Refusal("that entry is not an object".into()));
                };
                if let Some((from, to)) = part.range {
                    e.insert("from".into(), json!(format!("{from:#x}")));
                    e.insert("to".into(), json!(format!("{to:#x}")));
                }
                e.insert("name".into(), json!(name));
                match part.ty.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                    Some(t) => {
                        e.insert("type".into(), json!(t));
                    }
                    None => {
                        e.remove("type");
                    }
                }
                crate::put_source(e, source.clone());
                named += 1;
            }
            Ok((named, taken))
        })
    }

    pub fn source_local(
        &mut self,
        function: u64,
        storage: Storage,
        source: Value,
    ) -> Result<(), Refusal> {
        let i = self.local_index(function, storage).ok_or_else(|| {
            Refusal(format!(
                "no name for the local at {storage} of {function:#x}"
            ))
        })?;
        self.checked(|f| match f.list_mut("locals")?.get_mut(i) {
            Some(Value::Object(l)) => {
                crate::put_source(l, source);
                Ok(())
            }
            _ => Err(Refusal("that entry is not an object".into())),
        })
    }

    // --- globals (ps4-abi ABI-152's measured accesses hold them; ATL-40: types and instances) -------

    fn global_index(&self, at: u64) -> Option<usize> {
        self.list("globals")
            .iter()
            .position(|g| g["at"].as_str().and_then(parse_address) == Some(at))
    }

    fn push_structure(&mut self, mut entry: Value) -> Result<(), Refusal> {
        atlas_choices::structure_id::assign(self.list("structures"), &mut entry);
        let doc = Map::from_iter([("structures".into(), json!([entry.clone()]))]);
        if let Some(fault) = atlas_choices::structure_id::check(&doc).first() {
            return Err(Refusal(fault.message.clone()));
        }
        self.list_mut("structures")?.push(entry);
        Ok(())
    }

    fn structure_index(&self, name: &str) -> Option<usize> {
        let name = core::type_name(name);
        self.list("structures")
            .iter()
            .position(|s| s["name"].as_str() == Some(name))
    }

    /// The instance at `at`: its entry's index, its structure's, and the structure's size.
    fn instance_at(&self, at: u64) -> Option<(usize, usize, u64)> {
        let i = self.global_index(at)?;
        let g = self.list("globals")[i].as_object()?;
        if !core::is_instance(g) {
            return None;
        }
        let j = self.structure_index(g.get("type")?.as_str()?)?;
        let size = self
            .annotations()
            .ok()?
            .structure(core::type_name(g.get("type")?.as_str()?))?
            .size;
        Some((i, j, size))
    }

    /// The structure of this file one instance of which a person laid at `at` (decision-18): its
    /// entry as written, with its sources and its fields'. `None` for a scalar, an array of
    /// instances, or nothing laid there.
    pub fn structure_laid_at(&self, at: u64) -> Option<Value> {
        let (i, j, _) = self.instance_at(at)?;
        let count = self.list("globals")[i]["count"].as_u64().unwrap_or(1);
        (count == 1).then(|| self.list("structures")[j].clone())
    }

    /// The structure or scalar a person laid at `at`: an instance's structure's name and its whole
    /// size (an array's every element), or a scalar's name and size.
    pub fn global(&self, at: u64) -> Option<(String, u64)> {
        let g = self
            .annotations()
            .ok()?
            .globals
            .into_iter()
            .find(|g| g.at == at)?;
        Some((g.structure, g.size))
    }

    /// The name of the global a person laid at `at`, an instance or a scalar.
    pub fn global_name(&self, at: u64) -> Option<String> {
        let g = &self.list("globals")[self.global_index(at)?];
        g["name"].as_str().map(str::to_string)
    }

    /// What is typed by the structure `name` besides its instances: each local, field of a
    /// structure and variable whose type names it, in words.
    fn typed_by(&self, name: &str) -> Vec<String> {
        let names = |t: &str| rename_type(t, name, "\u{0}") != t;
        let a = Annotations::of(&self.doc);
        let mut out: Vec<String> = a
            .locals
            .iter()
            .filter(|l| l.ty.as_deref().is_some_and(names))
            .map(|l| format!("the local {}", l.name))
            .collect();
        for s in a.structures.iter().filter(|s| s.name != name) {
            for f in s
                .fields
                .iter()
                .filter(|f| f.ty.as_deref().is_some_and(names))
            {
                out.push(format!("{}.{}", s.name, f.name));
            }
        }
        for g in a.globals.iter().filter(|g| g.scalar) {
            if g.ty.as_deref().is_some_and(names) {
                out.push(format!("the variable {}", g.name));
            }
        }
        out
    }

    /// The instance at `at` (ATL-40): its own name, its structure's and its count.
    pub fn instance(&self, at: u64) -> Option<(String, String, u64)> {
        let g = self
            .annotations()
            .ok()?
            .globals
            .into_iter()
            .find(|g| g.at == at)?;
        (!g.scalar).then_some((g.name, g.structure, g.count))
    }

    /// The global entry at `at` as the steps cite it: its own keys, an instance's structure's
    /// fields with theirs.
    pub fn global_entry(&self, at: u64) -> Value {
        let Some(i) = self.global_index(at) else {
            return Value::Null;
        };
        let mut g = self.list("globals")[i].clone();
        if let Some((_, j, _)) = self.instance_at(at) {
            g["fields"] = self.list("structures")[j]["fields"].clone();
        }
        g
    }

    /// Every global whose structure is `name`, and every local typed by it, given `to` instead:
    /// the structure renamed (ATL-40).
    fn rename_structure(&mut self, name: &str, to: &str) -> Result<(), Refusal> {
        let before = self.doc.clone();
        let mut trial = self.clone();
        let mut doc = Value::Object(trial.doc.map);
        rename_references(&mut doc, name, to);
        trial.doc = doc.as_object().expect("a document").clone().into();
        if let Some(j) = trial.structure_index(name) {
            if let Some(s) = trial.list_mut("structures")?[j].as_object_mut() {
                s.insert("name".into(), json!(to));
                crate::unsource(s, &[json!("structure")]);
            }
        }
        crate::type_rename::validate(&Map::new(), &Map::new(), Some((&before, &trial.doc)), None)?;
        self.doc = trial.doc;
        Ok(())
    }

    /// Whether anything but the global at `at` takes the structure `name`: another instance, or a
    /// local typed by it.
    fn structure_used_elsewhere(&self, name: &str, at: u64) -> bool {
        let a = Annotations::of(&self.doc);
        a.globals
            .iter()
            .any(|g| !g.scalar && g.structure == name && g.at != at)
            || a.locals.iter().any(|l| {
                l.ty.as_deref()
                    .is_some_and(|t| rename_type(t, name, "\u{0}") != t)
            })
    }

    /// The structure over `[at, at + size)` named `name` (ATL-40: a type and an instance of it
    /// named as it is): a new one, or the one at `at` renamed (with every global and local of it)
    /// and its size set; an empty name removes the instance, and its structure where nothing else
    /// takes it. A structure of that name already in the file, of that size, is the one the
    /// instance takes. Whether it stands now.
    pub fn set_global(&mut self, at: u64, size: u64, name: &str) -> Result<bool, Refusal> {
        let name = name.trim().trim_start_matches("struct ").trim();
        let existing = self.global_index(at);
        let instance = self.instance(at);
        if name.is_empty() {
            if let Some(i) = existing {
                let used = instance
                    .as_ref()
                    .is_some_and(|(_, s, _)| self.structure_used_elsewhere(s, at));
                let structure = instance.map(|(_, s, _)| s);
                self.checked(|f| {
                    f.list_mut("globals")?.remove(i);
                    if let (Some(s), false) = (structure, used) {
                        if let Some(j) = f.structure_index(&s) {
                            f.list_mut("structures")?.remove(j);
                        }
                    }
                    Ok(())
                })?;
            }
            return Ok(false);
        }
        self.checked(|f| {
            match instance {
                Some((variable, structure, count)) => {
                    if structure != name {
                        if f.structure_index(name).is_some() {
                            return Err(Refusal(format!(
                                "{name} is a structure of this file already: place an instance \
                                 of it instead"
                            )));
                        }
                        f.rename_structure(&structure, name)?;
                        if variable == structure {
                            let i = f.global_index(at).unwrap_or(0);
                            if let Some(g) = f.list_mut("globals")?[i].as_object_mut() {
                                g.insert("name".into(), json!(name));
                                crate::unsource(g, &[json!("name")]);
                            }
                        }
                    }
                    let j = f
                        .structure_index(name)
                        .ok_or_else(|| Refusal("no structure".into()))?;
                    let element = (size / count.max(1)).max(1);
                    if let Some(s) = f.list_mut("structures")?[j].as_object_mut() {
                        s.insert("size".into(), json!(element));
                    }
                }
                None => {
                    // A scalar there is reshaped into an instance: it keeps nothing of its keys.
                    if let Some(i) = existing {
                        f.list_mut("globals")?.remove(i);
                    }
                    match f.structure_index(name) {
                        Some(j) => {
                            let had = f.list("structures")[j]["size"].as_u64();
                            if had != Some(size) {
                                return Err(Refusal(format!(
                                    "{name} is a structure of this file already, of {} bytes: \
                                     place an instance of it, or name another",
                                    had.unwrap_or(0)
                                )));
                            }
                        }
                        None => f.push_structure(json!({"name": name, "size": size}))?,
                    }
                    f.list_mut("globals")?.push(json!({
                        "name": name,
                        "type": name,
                        "at": format!("{at:#x}"),
                    }));
                }
            }
            Ok(true)
        })
    }

    /// The instance at `at` of the structure `structure`, `count` of them one after the other,
    /// named `name` (ATL-40): a new one, or the one at `at` renamed, retyped or recounted; a scalar
    /// there is replaced. An empty name removes it, its structure kept. Held to check's rules, the
    /// structure's fields to this instance's measured accesses among them. Whether it stands now.
    pub fn set_global_instance(
        &mut self,
        at: u64,
        structure: &str,
        name: &str,
        count: u64,
    ) -> Result<bool, Refusal> {
        let name = name.trim();
        let structure = core::type_name(structure).to_string();
        let existing = self.global_index(at);
        if name.is_empty() {
            if let Some(i) = existing {
                self.checked(|f| {
                    f.list_mut("globals")?.remove(i);
                    Ok(())
                })?;
            }
            return Ok(false);
        }
        if self.structure_index(&structure).is_none() {
            return Err(Refusal(format!(
                "unknown-structure: no structure of this file is named {structure:?}"
            )));
        }
        if count == 0 {
            return Err(Refusal(
                "bad-size: an array holds one structure at least".into(),
            ));
        }
        self.checked(|f| {
            let list = f.list_mut("globals")?;
            let mut e = match existing
                .and_then(|i| list.get(i))
                .and_then(Value::as_object)
            {
                Some(g) if core::is_instance(g) => g.clone(),
                _ => Map::new(),
            };
            for (key, value) in [("name", json!(name)), ("type", json!(structure))] {
                if e.get(key) != Some(&value) {
                    e.insert(key.into(), value);
                    crate::unsource(&mut e, &[json!(key)]);
                }
            }
            e.insert("at".into(), json!(format!("{at:#x}")));
            if count > 1 {
                e.insert("count".into(), json!(count));
            } else {
                e.remove("count");
            }
            match existing {
                Some(i) => list[i] = Value::Object(e),
                None => list.push(Value::Object(e)),
            }
            Ok(true)
        })
    }

    /// A plain scalar global at `at` named `name`, its type `ty` where given (ps4-abi ABI-136.9):
    /// keyed by `name`, no fields; an empty name removes it. It covers the bytes its type's size
    /// gives where this file can size the type (`uint8_t` one byte, whatever range was offered);
    /// `size` is its extent only where it has no type or one of a size this file cannot say. Held
    /// to check's rules as it is typed: scalars keep one access start, arrays hold accesses in
    /// their elements, and neither overlaps the next global. Whether one stands now.
    pub fn set_global_scalar(
        &mut self,
        at: u64,
        size: u64,
        name: &str,
        ty: Option<&str>,
    ) -> Result<bool, Refusal> {
        let name = name.trim();
        let size = ty
            .and_then(|t| core::field_type_size(&self.doc, t))
            .filter(|n| *n > 0)
            .unwrap_or(size);
        let existing = self.global_index(at);
        if name.is_empty() {
            if let Some(i) = existing {
                self.checked(|f| {
                    f.list_mut("globals")?.remove(i);
                    Ok(())
                })?;
            }
            return Ok(false);
        }
        let instance = self.instance_at(at).is_some();
        self.checked(|f| {
            let list = f.list_mut("globals")?;
            match existing
                .and_then(|i| list.get_mut(i))
                .and_then(Value::as_object_mut)
            {
                Some(g) => {
                    // An instance reshaped into a scalar keeps nothing of its structure.
                    if instance {
                        g.remove("type");
                        g.remove("count");
                        crate::unsource(g, &[json!("type")]);
                    }
                    if g.get("name").and_then(Value::as_str) != Some(name) {
                        g.insert("name".into(), json!(name));
                        crate::unsource(g, &[json!("name")]);
                    }
                    g.remove("structure");
                    g.remove("fields");
                    g.insert("size".into(), json!(size));
                    if g.get("type").and_then(Value::as_str) != ty {
                        match ty {
                            Some(t) => {
                                g.insert("type".into(), json!(t));
                            }
                            None => {
                                g.remove("type");
                            }
                        }
                        crate::unsource(g, &[json!("type")]);
                    }
                }
                None => {
                    let mut e = Map::new();
                    e.insert("name".into(), json!(name));
                    e.insert("at".into(), json!(format!("{at:#x}")));
                    e.insert("size".into(), json!(size));
                    if let Some(t) = ty {
                        e.insert("type".into(), json!(t));
                    }
                    list.push(Value::Object(e));
                }
            }
            Ok(true)
        })
    }

    /// The scalar at `at`: its name and its type, where a scalar is laid there.
    pub fn global_scalar(&self, at: u64) -> Option<(String, Option<String>)> {
        let g = &self.list("globals")[self.global_index(at)?];
        if g.get("structure").is_some() || g.get("size").is_none() {
            return None;
        }
        Some((
            g["name"].as_str()?.to_string(),
            g["type"].as_str().map(str::to_string),
        ))
    }

    /// Whether the global at `at` is a scalar (one with its own size), where one is there.
    pub fn global_is_scalar(&self, at: u64) -> Option<bool> {
        let g = &self.list("globals")[self.global_index(at)?];
        Some(g.get("structure").is_none() && g.get("size").is_some())
    }

    /// The image structure named `name` (ps4-abi ABI-166), `size` bytes: a new one, or its size set; an
    /// empty name is no structure. Held to check's rules. It holds no field until one is named.
    /// With no size (owner, 2026-10-16), a new one has none yet, its fields saying how far it
    /// reaches, and one there keeps its own.
    pub fn set_structure(&mut self, name: &str, size: Option<u64>) -> Result<(), Refusal> {
        let name = name.trim().trim_start_matches("struct ").trim();
        if name.is_empty() {
            return Err(Refusal("a structure is named".into()));
        }
        self.checked(|f| {
            let list = f.list_mut("structures")?;
            let at = list.iter().position(|s| s["name"].as_str() == Some(name));
            match at
                .and_then(|i| list.get_mut(i))
                .and_then(Value::as_object_mut)
            {
                Some(s) => {
                    if let Some(size) = size {
                        s.insert("size".into(), json!(size));
                    }
                }
                None => f.push_structure(match size {
                    Some(size) => json!({"name": name, "size": size}),
                    None => json!({"name": name}),
                })?,
            }
            Ok(())
        })
    }

    /// The source a person typed for the image structure `name`'s name.
    pub fn source_structure(&mut self, name: &str, source: Value) -> Result<(), Refusal> {
        self.checked(|f| {
            let list = f.list_mut("structures")?;
            match list.iter_mut().find(|s| s["name"].as_str() == Some(name)) {
                Some(Value::Object(s)) => {
                    crate::put_source(s, source);
                    Ok(())
                }
                _ => Err(Refusal(format!("no structure {name}"))),
            }
        })
    }

    /// `source` on the global at `at`; for an instance, also `structure` on its structure where
    /// nothing backs that structure's name yet (ATL-40: a new structure is named with its
    /// instance).
    pub fn source_global(&mut self, at: u64, source: Value) -> Result<(), Refusal> {
        let i = self
            .global_index(at)
            .ok_or_else(|| Refusal(format!("no global at {at:#x}")))?;
        let structure = self.instance_at(at).map(|(_, j, _)| j);
        self.checked(|f| {
            if let Some(j) = structure {
                if let Some(Value::Object(s)) = f.list_mut("structures")?.get_mut(j) {
                    let backed =
                        atlas_choices::names::backed_parts("structure", &Value::Object(s.clone()));
                    if !backed.contains("structure") {
                        let mut for_structure = source.clone();
                        for_structure["for"] = json!(["structure"]);
                        crate::put_source(s, for_structure);
                    }
                }
            }
            match f.list_mut("globals")?.get_mut(i) {
                Some(Value::Object(g)) => {
                    crate::put_source(g, source);
                    Ok(())
                }
                _ => Err(Refusal("that entry is not an object".into())),
            }
        })
    }

    /// The structure entry and the field of it at `offset` of the instance at `at` (an offset
    /// into an array is into its element), where one is named there.
    fn field_index(&self, at: u64, offset: u64) -> Option<(usize, usize)> {
        let (_, j, size) = self.instance_at(at)?;
        if self.list("structures")[j]["kind"] == "union" {
            return None;
        }
        let offset = offset % size.max(1);
        let k = self.list("structures")[j]["fields"]
            .as_array()?
            .iter()
            .position(|f| f["offset"].as_u64() == Some(offset))?;
        Some((j, k))
    }

    /// The name and the type of the field at `offset` of the instance at `at`.
    pub fn global_field(&self, at: u64, offset: u64) -> Option<(String, Option<String>)> {
        let (j, k) = self.field_index(at, offset)?;
        let f = &self.list("structures")[j]["fields"][k];
        Some((
            f["name"].as_str().unwrap_or("").to_string(),
            f["type"].as_str().map(str::to_string),
        ))
    }

    /// The field at `offset` of the structure of the instance at `at`, `size` bytes, its `part`
    /// (`name` or `type`) set to `text`: an empty name removes the field, an empty type the type.
    /// The structure's field, so every instance of it has it (ATL-40). Whether a field stands now.
    pub fn set_global_field(
        &mut self,
        at: u64,
        offset: u64,
        size: u64,
        part: &str,
        text: &str,
    ) -> Result<bool, Refusal> {
        let text = text.trim();
        let Some((_, j, element)) = self.instance_at(at) else {
            return Err(Refusal(format!(
                "no structure at {at:#x}: name the structure first"
            )));
        };
        if self.list("structures")[j]["kind"] == "union" {
            return Err(Refusal("a union member is addressed by name".into()));
        }
        let offset = offset % element.max(1);
        let existing = self.field_index(at, offset).map(|(_, k)| k);
        if part == "name" && text.is_empty() {
            if let Some(k) = existing {
                self.checked(|f| {
                    if let Some(Value::Array(fields)) =
                        f.list_mut("structures")?[j].get_mut("fields")
                    {
                        fields.remove(k);
                    }
                    Ok(())
                })?;
            }
            return Ok(false);
        }
        if part == "type" && existing.is_none() {
            return Err(Refusal(
                "a type is given to a named field: name it first".into(),
            ));
        }
        self.checked(|f| {
            let Some(g) = f.list_mut("structures")?[j].as_object_mut() else {
                return Err(Refusal("that entry is not an object".into()));
            };
            let fields = g
                .entry("fields")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .ok_or_else(|| Refusal("`fields` is not a list".into()))?;
            let k = match existing {
                Some(k) => k,
                None => {
                    // Kept in ascending order, as check holds them.
                    let k = fields
                        .iter()
                        .position(|x| x["offset"].as_u64().is_some_and(|o| o > offset))
                        .unwrap_or(fields.len());
                    fields.insert(k, json!({"offset": offset, "size": size}));
                    k
                }
            };
            let Some(e) = fields.get_mut(k).and_then(Value::as_object_mut) else {
                return Err(Refusal("that field is not an object".into()));
            };
            if part == "name" {
                e.insert("size".into(), json!(size));
            }
            if e.get(part).and_then(Value::as_str) != Some(text) {
                if text.is_empty() {
                    e.remove(part);
                } else {
                    e.insert(part.into(), json!(text));
                }
                crate::unsource(e, &[json!(part)]);
            }
            Ok(true)
        })
    }

    pub fn source_global_field(
        &mut self,
        at: u64,
        offset: u64,
        source: Value,
    ) -> Result<(), Refusal> {
        let (j, k) = self
            .field_index(at, offset)
            .ok_or_else(|| Refusal(format!("no field at +{offset} of the structure at {at:#x}")))?;
        self.checked(
            |f| match f.list_mut("structures")?[j]["fields"].get_mut(k) {
                Some(Value::Object(e)) => {
                    crate::put_source(e, source);
                    Ok(())
                }
                _ => Err(Refusal("that field is not an object".into())),
            },
        )
    }

    // --- a structure edited as a type (ATL-42) ------------------------------------------------------

    /// The structure `name` changed by `change`, held to check's rules as it is made (the
    /// fields to every instance's measured accesses, a type to its field's size, a name once): one
    /// edit, its message, or the refusal with the field it is about.
    pub fn reshape(
        &mut self,
        structure: &str,
        change: &Reshape,
    ) -> Result<String, (Option<String>, Refusal)> {
        let structure = core::type_name(structure).to_string();
        let j = self.structure_index(&structure).ok_or_else(|| {
            (
                None,
                Refusal(format!("no structure of this file is named {structure:?}")),
            )
        })?;
        let union = self.list("structures")[j]["kind"] == "union";
        if union
            && matches!(
                change,
                Reshape::Field { .. }
                    | Reshape::Remove { .. }
                    | Reshape::Split { .. }
                    | Reshape::Merge { .. }
                    | Reshape::Size { .. }
            )
        {
            return Err((
                None,
                Refusal(
                    "a union's members are addressed by name; its size is its largest member"
                        .into(),
                ),
            ));
        }
        if !union
            && matches!(
                change,
                Reshape::Member { .. } | Reshape::RemoveMember { .. }
            )
        {
            return Err((None, Refusal("member commands require a union".into())));
        }
        let at = |offset: u64| Some(format!("+{offset:#x}"));

        let fields_of = |f: &File| -> Vec<Value> {
            f.list("structures")[j]["fields"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        let find = |fields: &[Value], offset: u64| {
            fields
                .iter()
                .position(|x| x["offset"].as_u64() == Some(offset))
        };
        let fields = fields_of(self);
        let no_field = |offset: u64| {
            (
                at(offset),
                Refusal(format!("{structure} has no field at +{offset:#x}")),
            )
        };
        let set_fields = |f: &mut File, fields: Vec<Value>| -> Result<(), Refusal> {
            let Some(s) = f.list_mut("structures")?[j].as_object_mut() else {
                return Err(Refusal("that structure is not an object".into()));
            };
            if fields.is_empty() {
                s.remove("fields");
            } else {
                s.insert("fields".into(), Value::Array(fields));
            }
            Ok(())
        };
        let ordered = |mut fields: Vec<Value>| {
            fields.sort_by_key(|x| x["offset"].as_u64().unwrap_or(u64::MAX));
            fields
        };
        match change {
            Reshape::Kind { union } => {
                self.checked_at(|f| {
                    let s = f.list_mut("structures")?[j]
                        .as_object_mut()
                        .ok_or_else(|| Refusal("that structure is not an object".into()))?;
                    if *union {
                        s.insert("kind".into(), json!("union"));
                        s.remove("size");
                    } else {
                        s.remove("kind");
                    }
                    Ok(())
                })?;
                Ok(format!(
                    "{structure} is a {}",
                    if *union { "union" } else { "structure" }
                ))
            }
            Reshape::Member {
                old_name,
                name,
                size,
                ty,
                source,
            } => {
                let mut fields = fields;
                let mut member = if let Some(old) = old_name {
                    let k = fields
                        .iter()
                        .position(|f| f["name"].as_str() == Some(old))
                        .ok_or_else(|| {
                            (
                                Some("name".into()),
                                Refusal(format!("{structure} has no member {old}")),
                            )
                        })?;
                    fields.remove(k)
                } else {
                    json!({})
                };
                let ty = ty.as_deref().map(str::trim).filter(|t| !t.is_empty());
                let size = ty
                    .and_then(|t| core::field_type_size(&self.doc, t))
                    .unwrap_or(*size);
                let entry = member.as_object_mut().unwrap();
                entry.insert("offset".into(), json!(0));
                entry.insert("size".into(), json!(size));
                if entry.get("name").and_then(Value::as_str) != Some(name.trim()) {
                    entry.insert("name".into(), json!(name.trim()));
                    crate::unsource(entry, &[json!("name")]);
                }
                if entry.get("type").and_then(Value::as_str) != ty {
                    match ty {
                        Some(ty) => entry.insert("type".into(), json!(ty)),
                        None => entry.remove("type"),
                    };
                    crate::unsource(entry, &[json!("type")]);
                }
                if let Some(mut source) = source.clone() {
                    source["for"] = if ty.is_some() {
                        json!(["name", "type"])
                    } else {
                        json!(["name"])
                    };
                    crate::put_source(entry, source);
                }
                fields.push(member);
                self.checked_at(|f| {
                    set_fields(f, fields)?;
                    f.list_mut("structures")?[j]
                        .as_object_mut()
                        .unwrap()
                        .remove("size");
                    Ok(())
                })?;
                Ok(format!("{structure}.{name}, {size} bytes"))
            }
            Reshape::RemoveMember { name } => {
                let mut fields = fields;
                let k = fields
                    .iter()
                    .position(|f| f["name"].as_str() == Some(name))
                    .ok_or_else(|| {
                        (
                            Some("name".into()),
                            Refusal(format!("{structure} has no member {name}")),
                        )
                    })?;
                fields.remove(k);
                self.checked_at(|f| {
                    set_fields(f, fields)?;
                    f.list_mut("structures")?[j]
                        .as_object_mut()
                        .unwrap()
                        .remove("size");
                    Ok(())
                })?;
                Ok(format!("{structure}.{name} removed"))
            }
            Reshape::Field {
                offset,
                size,
                name,
                ty,
                source,
            } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err((at(*offset), Refusal("bad-name: a field is named".into())));
                }
                if *size == 0 {
                    return Err((
                        at(*offset),
                        Refusal("bad-offset: a field is one byte at least".into()),
                    ));
                }
                let ty = ty.as_deref().map(str::trim).filter(|t| !t.is_empty());
                let mut fields = fields;
                let mut e = match find(&fields, *offset) {
                    Some(k) => fields.remove(k).as_object().cloned().unwrap_or_default(),
                    None => Map::new(),
                };
                e.insert("offset".into(), json!(offset));
                e.insert("size".into(), json!(size));
                if e.get("name").and_then(Value::as_str) != Some(name) {
                    e.insert("name".into(), json!(name));
                    crate::unsource(&mut e, &[json!("name")]);
                }
                if e.get("type").and_then(Value::as_str) != ty {
                    match ty {
                        Some(t) => e.insert("type".into(), json!(t)),
                        None => e.remove("type"),
                    };
                    crate::unsource(&mut e, &[json!("type")]);
                }
                if let Some(mut source) = source.clone() {
                    let mut parts = vec![json!("name")];
                    if ty.is_some() {
                        parts.push(json!("type"));
                    }
                    source["for"] = Value::Array(parts);
                    crate::put_source(&mut e, source);
                }
                fields.push(Value::Object(e));
                let fields = ordered(fields);
                self.checked_at(|f| set_fields(f, fields))?;
                Ok(match ty {
                    Some(t) => format!("{structure}.{name} at +{offset:#x}, {size} byte(s), {t}"),
                    None => format!("{structure}.{name} at +{offset:#x}, {size} byte(s)"),
                })
            }
            Reshape::Remove { offset } => {
                let mut fields = fields;
                let k = find(&fields, *offset).ok_or_else(|| no_field(*offset))?;
                let gone = fields.remove(k);
                self.checked_at(|f| set_fields(f, fields))?;
                Ok(format!(
                    "{structure}.{} removed: +{offset:#x} is a gap again",
                    gone["name"].as_str().unwrap_or("?")
                ))
            }
            Reshape::Split {
                offset,
                at: cut,
                name,
                source,
            } => {
                let mut fields = fields;
                let k = find(&fields, *offset).ok_or_else(|| no_field(*offset))?;
                let size = fields[k]["size"].as_u64().unwrap_or(0);
                if *cut <= *offset || *cut >= offset + size {
                    return Err((
                        at(*offset),
                        Refusal(format!(
                            "a split is inside the field: +{:#x} to +{:#x}",
                            offset + 1,
                            offset + size.max(1) - 1
                        )),
                    ));
                }
                let name = name.trim();
                if let Some(first) = fields[k].as_object_mut() {
                    first.insert("size".into(), json!(cut - offset));
                    first.remove("type");
                    crate::unsource(first, &[json!("type")]);
                }
                let mut rest = Map::new();
                rest.insert("offset".into(), json!(cut));
                rest.insert("size".into(), json!(offset + size - cut));
                rest.insert("name".into(), json!(name));
                if let Some(mut source) = source.clone() {
                    source["for"] = json!(["name"]);
                    crate::put_source(&mut rest, source);
                }
                fields.insert(k + 1, Value::Object(rest));
                self.checked_at(|f| set_fields(f, fields))?;
                Ok(format!(
                    "{structure}: the field at +{offset:#x} split at +{cut:#x}, the rest {name}"
                ))
            }
            Reshape::Merge { offset } => {
                let mut fields = fields;
                let k = find(&fields, *offset).ok_or_else(|| no_field(*offset))?;
                if k + 1 >= fields.len() {
                    return Err((
                        at(*offset),
                        Refusal("no field after it to merge with".into()),
                    ));
                }
                let next = fields.remove(k + 1);
                let end = next["offset"].as_u64().unwrap_or(0) + next["size"].as_u64().unwrap_or(0);
                let name = fields[k]["name"].as_str().unwrap_or("?").to_string();
                if let Some(first) = fields[k].as_object_mut() {
                    first.insert("size".into(), json!(end - offset));
                    first.remove("type");
                    crate::unsource(first, &[json!("type")]);
                }
                self.checked_at(|f| set_fields(f, fields))?;
                Ok(format!(
                    "{structure}.{name} and {} made one, +{offset:#x} to +{end:#x}",
                    next["name"].as_str().unwrap_or("?")
                ))
            }
            Reshape::Size { size } => {
                if *size == 0 {
                    return Err((
                        Some("size".into()),
                        Refusal("bad-size: a structure is one byte at least".into()),
                    ));
                }
                self.checked_at(|f| {
                    if let Some(s) = f.list_mut("structures")?[j].as_object_mut() {
                        s.insert("size".into(), json!(size));
                    }
                    Ok(())
                })
                .map_err(|(at, r)| (at.or(Some("size".into())), r))?;
                Ok(format!("{structure} is {size} ({size:#x}) bytes"))
            }
            Reshape::Rename { name, source } => {
                let name = core::type_name(name).to_string();
                if name != structure && self.structure_index(&name).is_some() {
                    return Err((
                        Some("name".into()),
                        Refusal(format!(
                            "duplicate: {name} is a structure of this file already"
                        )),
                    ));
                }
                self.checked_at(|f| {
                    if name != structure {
                        f.rename_structure(&structure, &name)?;
                    }
                    if let (Some(mut source), Some(Value::Object(s))) =
                        (source.clone(), f.list_mut("structures")?.get_mut(j))
                    {
                        source["for"] = json!(["structure"]);
                        crate::put_source(s, source);
                    }
                    Ok(())
                })
                .map_err(|(at, r)| (at.or(Some("name".into())), r))?;
                Ok(format!("{structure} named {name}"))
            }
            Reshape::Delete { instances } => {
                let typed = self.typed_by(&structure);
                if !typed.is_empty() {
                    return Err((
                        None,
                        Refusal(format!(
                            "{structure} is the type of {}: retype {} first",
                            typed.join(", "),
                            if typed.len() == 1 { "it" } else { "them" }
                        )),
                    ));
                }
                let of: Vec<(u64, String)> = Annotations::of(&self.doc)
                    .globals
                    .into_iter()
                    .filter(|g| !g.scalar && g.structure == structure)
                    .map(|g| (g.at, g.name))
                    .collect();
                if !of.is_empty() && !instances {
                    let names: Vec<&str> = of.iter().map(|(_, n)| n.as_str()).collect();
                    return Err((
                        None,
                        Refusal(format!(
                            "{} {} an instance of {structure}: remove {} with it, or retype {} \
                             first",
                            names.join(", "),
                            if of.len() == 1 { "is" } else { "are" },
                            if of.len() == 1 { "it" } else { "them" },
                            if of.len() == 1 { "it" } else { "them" },
                        )),
                    ));
                }
                self.checked_at(|f| {
                    for (at, _) in &of {
                        if let Some(i) = f.global_index(*at) {
                            f.list_mut("globals")?.remove(i);
                        }
                    }
                    if let Some(j) = f.structure_index(&structure) {
                        f.list_mut("structures")?.remove(j);
                    }
                    Ok(())
                })?;
                Ok(match of.len() {
                    0 => format!("{structure} removed"),
                    1 => format!("{structure} removed, and {} with it", of[0].1),
                    n => format!("{structure} removed, and its {n} instances with it"),
                })
            }
        }
    }

    // --- saving ----------------------------------------------------------------------------------

    fn render(&self) -> String {
        core::write(&self.doc, &self.preamble)
    }

    /// Evidence checked against the session's pending names and annotations together.
    pub fn reading_faults(
        &self,
        store: Option<&Path>,
        root: Option<&Path>,
        context: &crate::Library,
        names: &Map<String, Value>,
        files: &[File],
    ) -> Vec<Fault> {
        self.source_faults_with_names(store, root, context, names, files)
            .into_iter()
            .map(|f| f.fault)
            .collect()
    }

    pub(crate) fn source_faults(
        &self,
        store: Option<&Path>,
        root: Option<&Path>,
        context: &crate::Library,
        files: &[File],
    ) -> Vec<crate::reading::SourceFault<'_>> {
        self.source_faults_with_names(store, root, context, &context.names, files)
    }

    fn source_faults_with_names(
        &self,
        store: Option<&Path>,
        root: Option<&Path>,
        context: &crate::Library,
        names: &Map<String, Value>,
        files: &[File],
    ) -> Vec<crate::reading::SourceFault<'_>> {
        // The document's file supplies the firmware, even when two versions have identical
        // image bytes. Its sources must never be verified using another version's context.
        let firmware = self.path.as_path().parent().and_then(Path::file_name);
        let platform = self
            .path
            .as_path()
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name);
        crate::reading::source_faults_in(
            &self.doc,
            &std::iter::once(&context.image)
                .chain(context.older.iter().map(|(_, m)| m))
                .filter(|m| m["image"]["firmware"].as_str().map(std::ffi::OsStr::new) == firmware)
                .filter(|m| {
                    Some(std::ffi::OsStr::new(
                        m["image"]["platform"]
                            .as_str()
                            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM),
                    )) == platform
                })
                .collect::<Vec<_>>(),
            store,
            root,
            Some((names, files)),
        )
        .0
    }

    /// Preflight without writing, including evidence and the disk change being confirmed.
    pub(crate) fn check_save(
        &self,
        overwrite: bool,
        evidence: Vec<Fault>,
    ) -> Result<(), crate::SaveRefusal> {
        let shown = self.shown();
        let mut faults = self.save_faults();
        faults.extend(evidence);
        if let Some(first) = faults.first() {
            return Err(Refusal(format!(
                "not saved {shown}: {} contradiction(s), first {}: {}: {}",
                faults.len(),
                first.at,
                first.code,
                first.message
            ))
            .into());
        }
        crate::check_choice_disk(
            self.path.as_path(),
            &self.on_disk,
            &mut self.reported.clone(),
            overwrite,
        )
    }

    pub(crate) fn check_save_disk(&mut self, overwrite: bool) -> Result<(), crate::SaveRefusal> {
        crate::check_choice_disk(
            self.path.as_path(),
            &self.on_disk,
            &mut self.reported,
            overwrite,
        )
    }

    /// Check again after preflight, then write only over the file the check compared.
    pub fn save_checked(
        &mut self,
        overwrite: bool,
        evidence: Vec<Fault>,
    ) -> Result<(), crate::SaveRefusal> {
        if let Err(why) = self.check_save(overwrite, evidence) {
            // Preflight is read-only, but an actual writer must remember the disk
            // change it reports so the owner's next explicit confirmation still works.
            if matches!(why, crate::SaveRefusal::ChangedOnDisk { .. }) {
                let _ = self.check_save_disk(overwrite);
            }
            return Err(why);
        }
        let shown = self.shown();
        let text = self.render();
        self.check_save_disk(overwrite)?;
        if let Some(dir) = self.path.as_path().parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| Refusal(format!("not saved {shown}: {}: {e}", dir.display())))?;
        }
        crate::write_atomically(self.path.as_path(), &text)
            .map_err(|e| Refusal(format!("not saved {shown}: {e}")))?;
        self.on_disk = Some(text);
        self.reported = None;
        self.dirty = false;
        Ok(())
    }

    /// Every unsaved edit dropped: the file read again as it is on disk now.
    pub fn discard(&mut self) -> Result<(), String> {
        let now = crate::on_disk_at(self.path.as_path())?;
        let (doc, preamble) = match &now {
            Some(text) => (
                core::read(text).map_err(|e| format!("{}{e}", self.shown()))?,
                core::preamble(text),
            ),
            None => (
                core::empty(
                    self.image["library"].as_str().unwrap_or(""),
                    self.image["image"]["source_path"].as_str().unwrap_or(""),
                    self.sha256(),
                ),
                self.preamble.clone(),
            ),
        };
        let mut doc = doc;
        if !self.doc.contains_key("library") {
            doc.remove("library");
        }
        self.doc = doc.into();
        self.preamble = preamble;
        self.on_disk = now;
        self.reported = None;
        self.dirty = false;
        Ok(())
    }

    /// What differs from the file: each entry by its identity, its parts that differ.
    pub fn unsaved(&self) -> unsaved::File {
        let before = self
            .on_disk
            .as_deref()
            .and_then(|t| core::read(t).ok())
            .unwrap_or_default();
        let library = self.image["library"].as_str().unwrap_or("").to_string();
        let mut entries = Vec::new();
        for (list, id) in [
            (
                "functions",
                &(|v: &Value| v["address"].as_str().unwrap_or("").to_string())
                    as &dyn Fn(&Value) -> String,
            ),
            ("locals", &|v: &Value| {
                let storage = v.as_object().and_then(|o| Storage::of(o).ok());
                format!(
                    "{} {}",
                    v["function"].as_str().unwrap_or(""),
                    storage.map_or_else(String::new, |s| s.to_string())
                )
            }),
            ("globals", &|v: &Value| {
                v["at"].as_str().unwrap_or("").to_string()
            }),
            ("reading_open", &|v: &Value| {
                format!(
                    "{} {}",
                    v["function"].as_str().unwrap_or(""),
                    v["item"].as_str().unwrap_or("")
                )
            }),
            // Compare persistent identity; the display below still uses the chosen name.
            ("structures", &|v: &Value| {
                atlas_choices::structure_id::key(v, true)
            }),
        ] {
            let empty = Vec::new();
            let b = before.get(list).and_then(Value::as_array).unwrap_or(&empty);
            let n = self
                .doc
                .get(list)
                .and_then(Value::as_array)
                .unwrap_or(&empty);
            let mut unmatched: Vec<&Value> = b.iter().collect();
            for entry in n {
                let who = id(entry);
                let was = unmatched
                    .iter()
                    .position(|e| {
                        if list == "structures" {
                            atlas_choices::structure_id::same_entry(e, entry, true, b)
                        } else {
                            id(e) == who
                        }
                    })
                    .map(|i| unmatched.remove(i));
                let mut parts: Vec<String> = entry
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, _)| k.clone())
                    .chain(
                        was.and_then(Value::as_object)
                            .into_iter()
                            .flatten()
                            .map(|(k, _)| k.clone()),
                    )
                    .filter(|k| k != "id" && k != "previous_ids")
                    .filter(|k| was.map(|w| &w[k.as_str()]) != Some(&entry[k.as_str()]))
                    .collect();
                parts.sort();
                parts.dedup();
                if !parts.is_empty() {
                    entries.push(unsaved::Entry {
                        list: format!("annotations.{list}"),
                        id: if list == "structures" {
                            entry["name"].as_str().unwrap_or_default().into()
                        } else {
                            who
                        },
                        when: None,
                        parts,
                    });
                }
            }
            for gone in unmatched {
                entries.push(unsaved::Entry {
                    list: format!("annotations.{list}"),
                    id: if list == "structures" {
                        gone["name"].as_str().unwrap_or_default().into()
                    } else {
                        id(gone)
                    },
                    when: None,
                    parts: vec!["removed".into()],
                });
            }
        }
        unsaved::File {
            library,
            path: self.path.as_path().to_path_buf(),
            entries,
            other: Vec::new(),
            platform: None,
        }
    }
}

#[cfg(test)]
mod reason_tests {
    use super::*;

    #[test]
    fn reading_open_normalization_matches_storage_with_case_and_inner_whitespace_controls() {
        let dir = atlas_testkit::temp::TempDir::new().unwrap();
        let root = dir.path().join("annotations");
        let measured = json!({"library":"libInvented", "image":{
            "name":"libInvented.sprx", "source_path":"/synthetic/libInvented.sprx",
            "sha256":"a".repeat(64)}});
        let mut file = File::open(&root, "ps4", "1.00", &measured).unwrap();
        for (reason, stored) in [
            ("documentation pass", "documentation pass"),
            ("documentation pass ", "documentation pass"),
            (" \tdocumentation pass\r\n\u{2003}", "documentation pass"),
            (" Documentation pass ", "Documentation pass"),
            (" documentation  pass ", "documentation  pass"),
            (" documentation\tpass ", "documentation\tpass"),
        ] {
            assert_eq!(normalize_reading_open_reason(reason), stored);
            file.set_reading_open(
                0x100,
                "step:doc",
                Some(reason),
                json!({"for":["reason"], "kind":"reading", "image":"libInvented.sprx", "at":"0x100"}),
                None,
            )
            .unwrap();
            file.save_checked(false, vec![]).unwrap();
            let reopened = File::open(&root, "ps4", "1.00", &measured).unwrap();
            assert_eq!(reopened.doc["reading_open"][0]["reason"], stored);
        }
        // Normalization does not make a blank or a multiline reason valid.
        let before = file.doc.clone();
        for reason in [" \t\r\n\u{2003}", "documentation\npass"] {
            assert!(file
                .set_reading_open(
                    0x100,
                    "step:doc",
                    Some(reason),
                    json!({"for":["reason"], "kind":"reading", "image":"libInvented.sprx", "at":"0x100"}),
                None,
                )
                .is_err());
            assert_eq!(file.doc, before);
        }
        // Removing the reason removes the stored entry, rather than leaving a deferral.
        file.set_reading_open(0x100, "step:doc", None, Value::Null, None)
            .unwrap();
        assert!(file.list("reading_open").is_empty());
    }
}

#[cfg(test)]
mod union_tests {
    use super::*;

    /// Members sharing offset zero are edited by name; offset commands refuse without changing
    /// the document. The control is the same command on an ordinary structure.
    #[test]
    fn union_members_are_addressed_by_name_and_edits_are_checked() {
        let measured = json!({"library": "libSceScratch", "image": {"name": "libSceScratch.sprx", "source_path": "/synthetic/libSceScratch.sprx", "sha256": "a".repeat(64)}});
        let temp = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let root = temp.join("annotations");
        let mut file = File::open(&root, "ps4", "1.00", &measured).unwrap();
        file.set_structure("Scratch", Some(32)).unwrap();
        file.reshape("Scratch", &Reshape::Kind { union: true })
            .unwrap();
        let member = |old: Option<&str>, name: &str, ty: &str| Reshape::Member {
            old_name: old.map(str::to_string),
            name: name.into(),
            size: 1,
            ty: Some(ty.into()),
            source: Some(json!({"kind": "reading", "image": "libSceScratch.sprx", "at": "0x100"})),
        };
        file.reshape("Scratch", &member(None, "count", "size_t"))
            .unwrap();
        file.reshape("Scratch", &member(None, "path", "char [32]"))
            .unwrap();
        assert_eq!(32, file.annotations().unwrap().structures[0].size);
        file.doc["structures"][0]["fields"][0]["note"] =
            json!("A person's reading of the counter.");
        file.reshape("Scratch", &member(Some("count"), "size", "uint64_t"))
            .unwrap();
        assert_eq!(
            "A person's reading of the counter.",
            file.doc["structures"][0]["fields"][1]["note"]
        );
        let before = file.doc.clone();
        for edit in [
            Reshape::Kind { union: false },
            Reshape::RemoveMember {
                name: "absent".into(),
            },
            Reshape::Remove { offset: 0 },
            Reshape::Size { size: 64 },
            Reshape::Merge { offset: 0 },
            Reshape::Split {
                offset: 0,
                at: 4,
                name: "rest".into(),
                source: None,
            },
            Reshape::Field {
                offset: 0,
                size: 8,
                name: "wrong".into(),
                ty: None,
                source: None,
            },
            member(Some("absent"), "oops", "int"),
            member(None, "size", "int"),
        ] {
            assert!(file.reshape("Scratch", &edit).is_err());
            assert_eq!(before, file.doc);
        }
        file.doc.insert(
            "globals".into(),
            json!([{"name": "global_scratch", "at": "0x200", "type": "Scratch"}]),
        );
        let before = file.doc.clone();
        assert!(file.global_field(0x200, 0).is_none());
        assert!(file.source_global_field(0x200, 0, json!({"for": ["name"], "kind": "reading", "image": "libSceScratch.sprx", "at": "0x100"})).is_err());
        assert!(file.set_global_field(0x200, 0, 8, "name", "wrong").is_err());
        assert_eq!(before, file.doc);
        file.doc.remove("globals");
        file.reshape(
            "Scratch",
            &Reshape::RemoveMember {
                name: "path".into(),
            },
        )
        .unwrap();
        let s = &file.annotations().unwrap().structures[0];
        assert_eq!(8, s.size);
        assert_eq!("size", s.fields[0].name);
        file.reshape("Scratch", &Reshape::Kind { union: false })
            .unwrap();
        file.reshape("Scratch", &Reshape::Remove { offset: 0 })
            .unwrap();
        assert!(file
            .reshape("Scratch", &member(None, "count", "size_t"))
            .is_err());
    }
}

#[cfg(test)]
mod image_path_tests {
    use super::*;

    #[test]
    fn alternate_filename_keeps_its_extension_with_unchanged_base_path_control() {
        let measured = json!({"library": "libSynthetic", "image": {
            "source_path": "/system/common/lib/libSynthetic_sys.sprx", "sha256": "a".repeat(64)
        }});
        let root = Path::new("/synthetic/annotations");
        assert_eq!(
            path_for(root, "ps4", "11.00", &measured, true).unwrap(),
            root.join("ps4/11.00/libSynthetic_sys.sprx.yaml")
        );
        assert_eq!(
            path_for(root, "ps4", "11.00", &measured, false).unwrap(),
            root.join("ps4/11.00/libSynthetic.yaml")
        );
        assert!(AnnotationsPath::new(root.join("ps4/11.00/libSynthetic_sys.sprx.yaml")).is_ok());
        assert!(AnnotationsPath::new(
            root.join("ps4/11.00/libSynthetic")
                .join(format!("{}.yaml", "a".repeat(64)))
        )
        .is_err());
    }
}

#[cfg(test)]
mod structure_identity_tests {
    use super::*;

    #[test]
    fn local_rename_refuses_capture_with_absent_destination_reference_control() {
        for capture in [true, false] {
            let root = atlas_testkit::temp::TempDir::new().unwrap();
            let measured = json!({"library":"libSynthetic", "image":{
                "name":"base.sprx","source_path":"/synthetic/base.sprx","sha256":"a".repeat(64)}});
            let mut file = File::open(&root.join("annotations"), "ps4", "1.00", &measured).unwrap();
            file.doc.insert(
                "structures".into(),
                json!([
                    {"id":"str_109861a6c00782d06f4bcbe1ab0fcf43868aa5f4c1c28c50d0726743805b3656", "name":"Before", "size":8},
                    {"id":"str_092f1e9653fe1ad65c5cf65e28cb87664f1dcb9bdeb04d1bf0f5a1ee0eb67cb9", "name":"Container", "size":8, "fields":[
                        {"offset":0,"name":"p","size":8,"type":"Before *"}
                    ]}
                ]),
            );
            file.doc.insert(
                "locals".into(),
                json!([
                    {"function":"0x10", "stack":"-0x8", "name":"p", "type":
                        if capture { "After *" } else { "Before *" }}
                ]),
            );
            file.dirty = false;
            let before = file.doc.clone();
            let result = file.reshape(
                "Before",
                &Reshape::Rename {
                    name: "After".into(),
                    source: None,
                },
            );
            if capture {
                assert!(result.unwrap_err().1 .0.contains("capture"));
                assert_eq!(file.doc, before);
                assert!(!file.dirty);
            } else {
                result.unwrap();
                assert_eq!(file.doc["structures"][1]["fields"][0]["type"], "After *");
                let expected = before["structures"].as_array().unwrap().clone();
                assert_eq!(file.doc["structures"][1]["id"], expected[1]["id"]);
                file.reshape(
                    "Container",
                    &Reshape::Rename {
                        name: "RenamedContainer".into(),
                        source: None,
                    },
                )
                .unwrap();
                assert_eq!(file.doc["structures"][1]["id"], expected[1]["id"]);
            }
        }
    }

    /// atl-107.48: with no image to read, an array only an index reaches is refused as it is laid
    /// and does not hold up a save of the file it is in; one with a contradiction still does.
    #[test]
    fn a_saved_array_waits_for_its_image_and_a_new_one_is_refused() {
        let temp = atlas_testkit::temp::TempDir::new().unwrap();
        let measured = json!({"library":"libSynthetic", "image": {
        "name":"libSynthetic.sprx", "source_path":"/synthetic/libSynthetic.sprx", "sha256":"a".repeat(64)},
        "globals":{"addresses":[
            {"address":"0x80", "accesses":[{"access":"address", "at":"0x10", "function":"0x10", "width":null}]}
        ]}});
        let mut file = File::open(&temp.join("annotations"), "ps4", "1.00", &measured).unwrap();
        let source = |part: &str| json!({"for":[part], "kind":"reading", "image":"libSynthetic.sprx", "at":"0x10"});
        file.doc.insert(
            "structures".into(),
            json!([{"id": format!("str_{}", "c".repeat(64)), "name":"Slot",
            "size":16, "sources":[source("structure")],
            "fields":[{"offset":8, "size":4, "name":"state", "sources":[source("name")]}]}]),
        );
        assert_eq!(file.save_faults(), []);
        let refused = file.checked(|f| f.set_global_instance(0x80, "Slot", "g_slots", 4));
        let refused = refused.unwrap_err().0;
        assert!(
            refused.contains("field-not-at-an-access-start"),
            "{refused}"
        );
        // As the file holds one laid where the image was read.
        file.doc.insert(
            "globals".into(),
            json!([{"at":"0x80", "name":"g_slots", "type":"Slot", "count":4, "sources":[
                {"for":["name", "type"], "kind":"reading", "image":"libSynthetic.sprx", "at":"0x10"}]}]),
        );
        assert_eq!(file.save_faults(), []);
        assert!(!file.faults().is_empty());
        // The control: a contradiction no image is needed for.
        file.doc["globals"][0]["at"] = json!("0x800");
        assert_eq!(file.save_faults()[0].code, "no-access-in-range");
    }

    #[test]
    fn annotation_structure_creation_and_rename_keep_id_fields_and_all_type_references() {
        let temp = atlas_testkit::temp::TempDir::new().unwrap();
        let measured = json!({"library":"libSynthetic", "image": {
        "name":"libSynthetic.sprx", "source_path":"/synthetic/libSynthetic.sprx", "sha256":"a".repeat(64)},
        "globals":{"addresses":[
            {"address":"0x80", "accesses":[{"access":"read", "at":"0x10", "width":8}]},
            {"address":"0x90", "accesses":[{"access":"read", "at":"0x18", "width":8}]},
            {"address":"0x100", "accesses":[{"access":"read", "at":"0x20", "width":8}]}
        ]}});
        let mut file = File::open(&temp.join("annotations"), "ps4", "1.00", &measured).unwrap();
        file.set_structure("Before", Some(8)).unwrap();
        file.source_structure("Before", json!({"for":["structure"], "kind":"reading", "image":"libSynthetic.sprx", "at":"0x10"})).unwrap();
        assert_eq!(file.faults(), []);
        let original_id = file.doc["structures"][0]["id"].clone();
        assert!(!file.unsaved().entries[0]
            .parts
            .iter()
            .any(|part| part == "id"));
        file.on_disk = Some(file.render());
        file.doc["structures"][0]["name"] = json!("RenamedInMemory");
        file.doc["structures"][0]["previous_ids"] = json!([format!("str_{}", "b".repeat(64))]);
        let unsaved = file.unsaved();
        assert_eq!(unsaved.entries.len(), 1);
        assert_eq!(unsaved.entries[0].id, "RenamedInMemory");
        assert_eq!(unsaved.entries[0].parts, ["name"]);
        file.doc["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("id");
        assert_eq!(file.unsaved().entries.len(), 2);
        file.doc["structures"][0]["id"] = original_id.clone();
        file.doc["structures"][0]["name"] = json!("Before");
        file.doc["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("previous_ids");
        assert!(atlas_choices::structure_id::valid(
            original_id.as_str().unwrap()
        ));
        assert!(atlas_choices::structure_id::check(&file.doc).is_empty());
        let mut missing = file.doc.clone();
        missing["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("id");
        assert_eq!(
            atlas_choices::structure_id::check(&missing)[0].code,
            "missing-structure-id"
        );
        let fault = core::check(&missing, Some(&measured))
            .faults
            .into_iter()
            .find(|f| f.code == "missing-structure-id")
            .unwrap();
        assert!(
            fault.message.contains("Before")
                && fault
                    .message
                    .contains("atlas-cli migrate-structure-ids <file>")
        );
        file.doc["structures"][0]["fields"] =
            json!([{"offset":0,"name":"next","size":8,"type":"struct Before *"}]);
        file.doc.insert("globals".into(), json!([
            {"at":"0x80", "name":"instance", "type":"Before", "sources":[{"for":["type"],"kind":"reading","image":"libSynthetic.sprx","at":"0x10"}]},
            {"at":"0x90", "name":"pointer", "type":"Before *", "size":8}]));
        file.doc.insert(
            "locals".into(),
            json!([{"function":"0x10","stack":"-0x8","name":"local","type":"Before *"}]),
        );
        file.doc.insert("functions".into(), json!([{"address":"0x10","name":"helper","returns":"Before *","params":[{"name":"p","type":"struct Before *"}]}]));
        let evidence = file.doc["globals"][0]["sources"].clone();
        file.reshape(
            "Before",
            &Reshape::Rename {
                name: "After".into(),
                source: None,
            },
        )
        .unwrap();
        let s = &file.doc["structures"][0];
        assert_eq!(s["id"], original_id);
        assert_eq!(s["fields"][0]["name"], "next");
        assert_eq!(s["fields"][0]["type"], "struct After *");
        assert_eq!(file.doc["globals"][0]["type"], "After");
        assert_eq!(file.doc["globals"][1]["type"], "After *");
        assert_eq!(file.doc["globals"][0]["sources"], evidence);
        assert_eq!(file.doc["locals"][0]["type"], "After *");
        assert_eq!(file.doc["functions"][0]["returns"], "After *");
        assert_eq!(
            file.doc["functions"][0]["params"][0]["type"],
            "struct After *"
        );
        file.set_structure("After", Some(16)).unwrap();
        assert_eq!(file.doc["structures"][0]["id"], original_id);
        assert_eq!(
            core::read(&file.render()).unwrap()["structures"][0]["id"],
            original_id
        );
        // Control: a distinct structure gets a distinct identity even with the same size.
        file.set_structure("Distinct", Some(16)).unwrap();
        assert_ne!(file.doc["structures"][1]["id"], original_id);
        // The global editor's structure creation uses the same allocator.
        file.set_global(0x100, 8, "GlobalType").unwrap();
        assert!(atlas_choices::structure_id::check(&file.doc).is_empty());
    }
    /// atl-107.65: what the file says is read once until its document changes; any change
    /// of it forgets what was read. The control: unchanged, the same reading is given.
    #[test]
    fn a_file_is_read_again_only_after_a_change() {
        let measured = json!({"library":"libSynthetic", "image":{"source_path":"libSynthetic.sprx",
            "sha256":"a".repeat(64), "platform":"ps4", "firmware":"11.00"}});
        let temp = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let root = temp.join("annotations");
        let mut file = File::open(&root, "ps4", "11.00", &measured).unwrap();
        let empty = file.read().unwrap();
        assert!(Arc::ptr_eq(&empty, &file.read().unwrap()));
        file.doc.insert(
            "functions".into(),
            json!([{"address":"0x100", "name":"synthetic_helper"}]),
        );
        let named = file.read().unwrap();
        assert_ne!(*empty, *named);
        assert_eq!(*named, file.annotations().unwrap());
        // A copy keeps what was read, and its own change is its own.
        let mut copy = file.clone();
        assert!(Arc::ptr_eq(&named, &copy.read().unwrap()));
        copy.doc.remove("functions");
        assert_ne!(*copy.read().unwrap(), *named);
        assert!(Arc::ptr_eq(&named, &file.read().unwrap()));
    }
}
