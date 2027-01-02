// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a pull request changes in names/, annotations/ and sets/, entry by entry (ATL-51): each
//! file git says it changes read on both sides by the readers the check reads them with, each
//! entry keyed by what names it (a function by its name, a structure, a label by its address, a
//! global by its image address, a local by its function and storage, a set by its name), and each
//! part of an entry that differs said before and after, with the entry's sources.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::Rc;

use atlas_api::{ChangeKind, ChangeState, ChangedFile, FieldChange, FunctionId, ReviewChange};
use serde_json::{Map, Value};

type OwnershipKey = (String, String, String);
type OwnershipTransfers = Vec<(OwnershipKey, OwnershipKey)>;
type EntryOwners = BTreeMap<usize, BTreeSet<atlas_api::ReviewFunctionId>>;
type OwnershipOutputs<'a> = (&'a mut EntryOwners, &'a mut OwnershipTransfers);

/// What the pull request changes in the files read entry by entry.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Changes {
    pub changes: Vec<ReviewChange>,
    /// Adoption and ID replacement transfer every existing owner to the new key.
    pub(super) transitions: OwnershipTransfers,
    /// The format identity used to compare each entry, indexed by its change id.
    entry_keys: BTreeMap<usize, String>,
    /// A names variant can belong to distinct function images at several firmwares.
    entry_owners: BTreeMap<usize, BTreeSet<atlas_api::ReviewFunctionId>>,
    /// Reading identities, independent of the reference-image jump-to-C identities: each
    /// function with its annotation's platform and firmware (or its names' measured image).
    pub reading_functions: BTreeSet<ReadingIdentity>,
    /// The files of the head that do not read, each with why.
    pub unreadable: Vec<String>,
    /// The libraries whose names/, annotations/ or measured/ the pull request changes.
    pub libraries: BTreeSet<String>,
}

impl Changes {
    pub(super) fn owners(&self, change: &ReviewChange) -> BTreeSet<atlas_api::ReviewFunctionId> {
        self.entry_owners
            .get(&change.id)
            .cloned()
            .unwrap_or_else(|| super::owner(change).into_iter().collect())
    }

    /// Keep ownership on the same identity used to compare entries, never their displayed
    /// subjects. File and set changes are identified by their path.
    pub(super) fn key(&self, change: &ReviewChange) -> (String, String, String) {
        let identity = self
            .entry_keys
            .get(&change.id)
            .cloned()
            .unwrap_or_else(|| change.file.clone());
        let identity = if matches!(
            change.kind,
            ChangeKind::Structure | ChangeKind::ImageStructure
        ) {
            identity
                .split(" when ")
                .next()
                .unwrap_or(&identity)
                .to_string()
        } else {
            identity
        };
        (change.file.clone(), change.kind.words().into(), identity)
    }
}

/// A file of names/, annotations/ or sets/, by its path relative to the project.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Of {
    /// names/<library>.yaml, or names/<platform>/<library>.yaml.
    Names {
        platform: Option<String>,
        library: String,
    },
    /// annotations/<platform>/<firmware>/<library>.yaml.
    Annotations {
        platform: String,
        firmware: String,
        library: String,
    },
    /// sets/<name>.list.
    Set { name: String },
}

fn of(path: &str) -> Option<Of> {
    let parts: Vec<&str> = path.split('/').collect();
    let stem = |f: &str, ext: &str| f.strip_suffix(ext).map(str::to_string);
    match parts.as_slice() {
        ["names", f] => Some(Of::Names {
            platform: None,
            library: stem(f, ".yaml")?,
        }),
        ["names", p, f] => Some(Of::Names {
            platform: Some(p.to_string()),
            library: stem(f, ".yaml")?,
        }),
        ["annotations", p, fw, f] => Some(Of::Annotations {
            platform: p.to_string(),
            firmware: fw.to_string(),
            library: stem(f, ".yaml")?,
        }),
        ["sets", f] => Some(Of::Set {
            name: stem(f, ".list")?,
        }),
        _ => None,
    }
}

/// The library a measured/ file is of: `measured/<platform>/<lib>/<kind>.json` and below
/// (firmware/, callers/, hardware/), decision-26.
fn measured_library(path: &str) -> Option<String> {
    let rel = path.strip_prefix("measured/")?;
    // An image's kernel record (ATL-88 stage 2) is of no library, nor a platform's identity
    // classes (decision-31).
    if atlas_format::image_kernel::is_image_path(rel)
        || atlas_format::identity::is_classes_path(rel)
    {
        return None;
    }
    atlas_format::layout::library_of(rel).map(|(_, l)| l)
}

/// Whether a file of this path is read entry by entry.
pub(super) fn reads(path: &str) -> bool {
    of(path).is_some()
}

/// Files of a commit, by path: each one's blob and what it holds.
pub(super) type Blobs = BTreeMap<String, (String, Vec<u8>)>;

/// One side of a comparison (atl-107.64): the directory whose measured/ is the side's, a name of
/// that measured/ (the same name, the same files), and the side's other files, below the
/// directory too where it is laid out whole, else the ones given.
pub(super) struct Side<'a> {
    dir: &'a Path,
    measured: Cow<'a, str>,
    files: Option<&'a Blobs>,
}

impl<'a> Side<'a> {
    pub fn laid_out(dir: &'a Path) -> Side<'a> {
        Side {
            dir,
            measured: dir.to_string_lossy(),
            files: None,
        }
    }

    /// The side of a commit that is not laid out.
    pub fn of_commit(dir: &'a Path, measured: &'a str, files: &'a Blobs) -> Side<'a> {
        Side {
            dir,
            measured: measured.into(),
            files: Some(files),
        }
    }

    fn read(&self, rel: &str) -> Option<Result<Cow<'a, str>, String>> {
        if let Some(files) = self.files {
            let (_, bytes) = files.get(rel)?;
            return Some(
                std::str::from_utf8(bytes)
                    .map(Cow::Borrowed)
                    .map_err(|_| format!("{rel}: stream did not contain valid UTF-8")),
            );
        }
        let path = self.dir.join(rel);
        path.is_file().then(|| {
            std::fs::read_to_string(&path)
                .map(Cow::Owned)
                .map_err(|e| format!("{rel}: {e}"))
        })
    }
}

/// A side's file read by `reader`: what it reads as, or why it does not.
fn parsed<T>(
    text: Option<Result<Cow<'_, str>, String>>,
    what: &str,
    reader: impl Fn(&str) -> Result<T, String>,
) -> (Option<T>, Option<String>) {
    match text {
        None => (None, None),
        Some(Err(e)) => (None, Some(e)),
        Some(Ok(t)) => match reader(&t) {
            Ok(v) => (Some(v), None),
            Err(e) => (None, Some(format!("{what}: {e}"))),
        },
    }
}

/// A file's path and what each side reads it as.
type Sides<'m> = (
    &'m str,
    Option<&'m Map<String, Value>>,
    Option<&'m Map<String, Value>>,
);

fn structure_entries(doc: Option<&Map<String, Value>>) -> &[Value] {
    doc.and_then(|doc| doc.get("structures"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// Calculate comparison and ownership transfers together, once per file transaction.
fn structure_associations(
    sides: Sides<'_>,
    annotations: bool,
) -> (BTreeMap<String, String>, OwnershipTransfers) {
    let (file, before, after) = sides;
    let before = structure_entries(before);
    let after = structure_entries(after);
    let kind = if annotations {
        ChangeKind::ImageStructure
    } else {
        ChangeKind::Structure
    };
    let key = |entry| {
        (
            file.into(),
            kind.words().into(),
            atlas_choices::structure_id::key(entry, annotations),
        )
    };
    let mut comparison = BTreeMap::new();
    let mut owners = BTreeSet::new();
    for (i, j) in atlas_choices::structure_id::associations(before, after, annotations) {
        let (old, new) = (&before[i], &after[j]);
        if key(old) != key(new) {
            comparison.insert(
                atlas_choices::structure_id::entry_key(old, annotations),
                atlas_choices::structure_id::entry_key(new, annotations),
            );
            owners.insert((key(old), key(new)));
        }
    }
    (comparison, owners.into_iter().collect())
}

/// Everything `files` changes between the side at `base` and the side at `head`, entry by entry.
pub(crate) fn changes(
    base: &Path,
    head: &Path,
    files: &[ChangedFile],
    store: Option<&Path>,
) -> Changes {
    Reader::new(store).changes(&Side::laid_out(base), &Side::laid_out(head), files)
}

/// What names the addresses a file's entries are read with: the measured/ they are of, and what
/// of the file chooses them (its path's platform, firmware and library, an annotation's header).
type AddressesOf = (String, String);

/// Reads sides entry by entry, keeping what it read of measured/: the commits of a pull request
/// are nearly all on the same one (atl-107.64).
pub(super) struct Reader<'s> {
    store: Option<&'s Path>,
    libraries: RefCell<BTreeMap<AddressesOf, Option<String>>>,
    addresses: RefCell<BTreeMap<AddressesOf, Rc<Addresses>>>,
    /// The last version of each file read from a blob, by its path: what one commit leaves is
    /// what the next that changes the file starts from (atl-107.65). One version a file is kept.
    documents: RefCell<BTreeMap<String, (String, Rc<Document>)>>,
}

/// What a file of names/ or annotations/ reads as, or why it does not.
type Document = (Option<Map<String, Value>>, Option<String>);

impl<'s> Reader<'s> {
    pub fn new(store: Option<&'s Path>) -> Reader<'s> {
        Reader {
            store,
            libraries: RefCell::default(),
            addresses: RefCell::default(),
            documents: RefCell::default(),
        }
    }

    /// The file `path` of a side as `read` reads it, a blob read before not read again.
    fn document(
        &self,
        side: &Side<'_>,
        path: &str,
        what: &str,
        read: impl Fn(&str) -> Result<Map<String, Value>, String>,
    ) -> Rc<Document> {
        let blob = side.files.and_then(|files| files.get(path)).map(|(b, _)| b);
        if let Some(blob) = blob {
            if let Some((_, known)) = self
                .documents
                .borrow()
                .get(path)
                .filter(|(of, _)| of == blob)
            {
                return known.clone();
            }
        }
        let document = Rc::new(parsed(side.read(path), what, read));
        if let Some(blob) = blob {
            self.documents
                .borrow_mut()
                .insert(path.into(), (blob.clone(), document.clone()));
        }
        document
    }

    /// Forgets what it read of any measured/ but these.
    pub fn only(&mut self, measured: &[&str]) {
        let kept = |of: &AddressesOf| measured.contains(&of.0.as_str());
        self.libraries.get_mut().retain(|of, _| kept(of));
        self.addresses.get_mut().retain(|of, _| kept(of));
    }

    fn addresses(
        &self,
        side: &Side<'_>,
        chosen: String,
        read: impl FnOnce() -> Addresses,
    ) -> Rc<Addresses> {
        self.addresses
            .borrow_mut()
            .entry((side.measured.to_string(), chosen))
            .or_insert_with(|| Rc::new(read()))
            .clone()
    }

    /// The library a side measures an annotation's image as.
    fn library(
        &self,
        side: &Side<'_>,
        platform: &str,
        firmware: &str,
        doc: &Map<String, Value>,
    ) -> Option<String> {
        self.libraries
            .borrow_mut()
            .entry((side.measured.to_string(), header(platform, firmware, doc)))
            .or_insert_with(|| {
                crate::commands::check::annotation_library(side.dir, platform, firmware, doc).ok()
            })
            .clone()
    }

    /// Everything `files` changes between two sides, entry by entry.
    pub fn changes(&self, base: &Side<'_>, head: &Side<'_>, files: &[ChangedFile]) -> Changes {
        let store = self.store;
        let mut out = Changes::default();
        for f in files {
            if let Some(lib) = measured_library(&f.path) {
                out.libraries.insert(lib);
            }
            let Some(of) = of(&f.path) else { continue };
            let mut unreadable = |e: Option<String>| {
                if let Some(e) = e {
                    out.unreadable.push(format!("{}: {e}", f.path));
                }
            };
            match &of {
                Of::Names { platform, library } => {
                    let what = "does not read as names/";
                    let read = |t: &str| atlas_choices::names::read(t).map_err(|e| e.to_string());
                    let before = self.document(base, &f.path, what, read);
                    let after = self.document(head, &f.path, what, read);
                    let (b, a) = (&before.0, &after.0);
                    unreadable(after.1.clone());
                    out.libraries.insert(library.clone());
                    let label = match platform {
                        Some(p) => format!("{p}/{library}"),
                        None => library.clone(),
                    };
                    let ids = platform.is_none().then_some(library.as_str());
                    let on = platform
                        .as_deref()
                        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
                    let addresses = self.addresses(head, format!("names {on} {library}"), || {
                        Addresses::on_names(head.dir, on, library, store)
                    });
                    let files = (f.path.as_str(), b.as_ref(), a.as_ref());
                    let start = out.changes.len();
                    out.reading_functions.extend(names(
                        &label,
                        ids,
                        &addresses,
                        files,
                        &mut out.changes,
                        &mut out.entry_keys,
                        (&mut out.entry_owners, &mut out.transitions),
                    ));
                    if let Some(after) = a {
                        let measured = head.dir.join("measured").join(on);
                        let runs = atlas_generate::progress::hardware(&measured, library);
                        let runs = runs.ok().flatten();
                        by_a_run(after, runs.as_ref(), &mut out.changes[start..]);
                        if let Some(before) = b {
                            let of = |set: &str| users_of(head, on, library, after, set);
                            new_sources([before, after], of, &mut out.changes[start..]);
                        }
                    }
                }
                Of::Annotations {
                    platform,
                    firmware,
                    library,
                } => {
                    let what = "does not read as annotations/";
                    let read =
                        |t: &str| atlas_choices::annotations::read(t).map_err(|e| e.to_string());
                    let before = self.document(base, &f.path, what, read);
                    let after = self.document(head, &f.path, what, read);
                    let (b, a) = (&before.0, &after.0);
                    unreadable(after.1.clone());
                    let resolved_library = a.as_ref().or(b.as_ref()).and_then(|doc| {
                        self.library(head, platform, firmware, doc)
                            .or_else(|| self.library(base, platform, firmware, doc))
                    });
                    let library = resolved_library.as_deref().unwrap_or(library);
                    out.libraries.insert(library.to_string());
                    // The C is the reference firmware's, so only its annotations are shown in it.
                    let at_reference = platform == atlas_format::conventions::DEFAULT_PLATFORM
                        && firmware == atlas_format::conventions::REFERENCE;
                    let doc = a.as_ref().or(b.as_ref());
                    let chosen = doc.map(|d| header(platform, firmware, d));
                    let chosen = format!("annotations {library} {chosen:?} {platform} {firmware}");
                    let addresses = self.addresses(head, chosen, || {
                        Addresses::on_annotation(head.dir, platform, firmware, library, doc, store)
                    });
                    out.libraries
                        .extend(addresses.peers.iter().map(|peer| peer.library.clone()));
                    let files = (f.path.as_str(), b.as_ref(), a.as_ref());
                    let start = out.changes.len();
                    out.reading_functions.extend(annotations(
                        library,
                        &addresses,
                        files,
                        &mut out.changes,
                        &mut out.entry_keys,
                        (&mut out.entry_owners, &mut out.transitions),
                    ));
                    for (id, change) in out.changes.iter_mut().enumerate().skip(start) {
                        change.id = id;
                        if !at_reference {
                            change.function = None;
                        }
                    }
                }
                Of::Set { name } => {
                    let what = "does not read as a set";
                    let (b, _) = parsed(base.read(&f.path), what, |t| {
                        atlas_choices::sets::read(name, t)
                    });
                    let (a, e) = parsed(head.read(&f.path), what, |t| {
                        atlas_choices::sets::read(name, t)
                    });
                    unreadable(e);
                    set(name, &f.path, b.as_ref(), a.as_ref(), &mut out.changes);
                }
            }
        }
        // Library by library, each file's entries in its order.
        out.changes.sort_by(|a, b| a.library.cmp(&b.library));
        let entry_keys = std::mem::take(&mut out.entry_keys);
        let entry_owners = std::mem::take(&mut out.entry_owners);
        for (id, c) in out.changes.iter_mut().enumerate() {
            if let Some(key) = entry_keys.get(&c.id) {
                out.entry_keys.insert(id, key.clone());
            }
            if let Some(owners) = entry_owners.get(&c.id) {
                out.entry_owners.insert(id, owners.clone());
            }
            c.id = id;
        }
        out
    }
}

/// What of an annotation file chooses the measurement it is held to.
fn header(platform: &str, firmware: &str, doc: &Map<String, Value>) -> String {
    let part = |k: &str| doc.get(k).map(Value::to_string).unwrap_or_default();
    format!(
        "{platform} {firmware} {} {}",
        part("library"),
        part("image")
    )
}

/// The exports of a library's measurement on one side, by address: what an address of names/'
/// labels or annotations/ is, an export's NID or an unexported start.
#[derive(Debug, Default)]
struct Addresses {
    library: String,
    firmware: String,
    complete: Value,
    measured: Value,
    store: Option<std::path::PathBuf>,
    peers: Vec<Addresses>,
    versions: Vec<Addresses>,
    /// What [`Addresses::function`] and [`Addresses::export`] answered, by what they were asked:
    /// the commits of a pull request name the same functions again and again (atl-107.65).
    functions: RefCell<BTreeMap<String, Option<FunctionId>>>,
    exports: RefCell<BTreeMap<String, FunctionId>>,
}

/// The entries of the sides compared that a measurement's scope selects, each side's document
/// resolved once per measurement rather than once per entry (atl-107.65).
#[derive(Default)]
struct Scopes<'m>(RefCell<BTreeMap<ScopesOf, crate::versions::EntryScopes<'m>>>);

/// The document and the measurement, each by its place: both outlive the comparison.
type ScopesOf = (*const Map<String, Value>, *const Value);

impl<'m> Scopes<'m> {
    fn select(
        &self,
        doc: &'m Map<String, Value>,
        section: &str,
        entry: &Value,
        measured: &'m Value,
    ) -> bool {
        self.0
            .borrow_mut()
            .entry((std::ptr::from_ref(doc), std::ptr::from_ref(measured)))
            .or_insert_with(|| crate::versions::EntryScopes::new(doc, measured))
            .contains(section, entry)
    }
}

fn address(s: &str) -> Option<u64> {
    u64::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

impl Addresses {
    fn on_names(side: &Path, platform: &str, library: &str, store: Option<&Path>) -> Self {
        let root = atlas_format::layout::root(&side.join("measured"), platform);
        let roots = atlas_generate::roots::of_platform_dir(&root, library)
            .map(|(_, roots)| roots)
            .unwrap_or_default();
        // The declared (newest) firmware is the unscoped navigation context. Every scoped
        // identity below is resolved separately, never borrowed from this default.
        let mut versions: Vec<_> = roots
            .iter()
            .rev()
            .map(|root| Self::on(side, platform, &root.firmware, library, store))
            .collect();
        if versions.is_empty() {
            return Addresses {
                library: library.into(),
                ..Default::default()
            };
        }
        let mut declared = versions.remove(0);
        declared.versions = versions;
        declared
    }

    fn scoped<'a, 'm: 'a>(
        &'m self,
        scopes: &'a Scopes<'m>,
        section: &'a str,
        entry: &'a Value,
        doc: &'m Map<String, Value>,
    ) -> impl Iterator<Item = &'m Addresses> + 'a {
        std::iter::once(self)
            .chain(&self.versions)
            .filter(move |addresses| scopes.select(doc, section, entry, &addresses.complete))
    }

    fn on(
        side: &Path,
        platform: &str,
        firmware: &str,
        library: &str,
        store: Option<&Path>,
    ) -> Addresses {
        Self::read(side, platform, firmware, library, None, store)
    }

    fn on_annotation(
        side: &Path,
        platform: &str,
        firmware: &str,
        library: &str,
        doc: Option<&Map<String, Value>>,
        store: Option<&Path>,
    ) -> Addresses {
        let mut addresses = Self::read(side, platform, firmware, library, doc, store);
        if let Some(doc) = doc {
            for peer in crate::commands::check::annotation_libraries(side, platform, firmware, doc)
                .unwrap_or_default()
            {
                if peer != library {
                    addresses.peers.push(Self::read(
                        side,
                        platform,
                        firmware,
                        &peer,
                        Some(doc),
                        store,
                    ));
                }
            }
        }
        addresses
    }

    fn read(
        side: &Path,
        platform: &str,
        firmware: &str,
        library: &str,
        annotation: Option<&Map<String, Value>>,
        store: Option<&Path>,
    ) -> Addresses {
        let root = atlas_format::layout::root(&side.join("measured"), platform);
        let roots = [root.clone(), root.join("firmware").join(firmware)];
        let Some(doc) = roots
            .into_iter()
            .filter_map(|root| atlas_choices::reach::read(&root, library).ok())
            .find(|doc| doc["image"]["firmware"].as_str() == Some(firmware))
        else {
            return Addresses {
                library: library.into(),
                firmware: firmware.into(),
                ..Default::default()
            };
        };
        let complete = doc.clone();
        let doc = match annotation {
            Some(annotation) => match crate::commands::check::annotation_measured(annotation, &doc)
            {
                Ok(view) => view,
                Err(_) => return Addresses::default(),
            },
            None => doc,
        };
        Addresses {
            library: library.to_string(),
            firmware: doc["image"]["firmware"].as_str().unwrap_or_default().into(),
            complete,
            measured: doc,
            store: store.map(Path::to_path_buf),
            ..Default::default()
        }
    }

    /// The function at `at`: its export, else the unexported start; none where nothing was read.
    fn function(&self, at: &str) -> Option<FunctionId> {
        if let Some(known) = self.functions.borrow().get(at) {
            return known.clone();
        }
        let found = self.function_at(at);
        self.functions.borrow_mut().insert(at.into(), found.clone());
        found
    }

    fn function_at(&self, at: &str) -> Option<FunctionId> {
        if self.library.is_empty() {
            return None;
        }
        let a = address(at)?;
        let mut internal = None;
        for addresses in std::iter::once(self).chain(&self.peers) {
            if let Ok(identity) = crate::code::identity_in_store(
                &addresses.complete,
                &addresses.measured,
                crate::code::IdentityTarget::Address(a),
                addresses.store.as_deref(),
            ) {
                let mut id = identity.id;
                id.library.clone_from(&addresses.library);
                if !id.function.starts_with("fn_") {
                    return Some(id);
                }
                internal.get_or_insert(id);
            }
        }
        if internal.is_some() {
            return internal;
        }
        // A failed lookup is material for review, not a reason to discard the entry.
        let image = crate::code::record_image(&self.measured, &Value::Null);
        Some(FunctionId {
            library: self.library.clone(),
            function: format!("fn_{a:x}"),
            image: (image != crate::code::record_image(&self.complete, &Value::Null))
                .then(|| image.to_string()),
        })
    }

    /// Keep a changed public entry even when its function cannot be opened. Measurement
    /// ownership still identifies its image; the detail reports the failed lookup there.
    fn export(&self, name: &str) -> FunctionId {
        if let Some(known) = self.exports.borrow().get(name) {
            return known.clone();
        }
        let found = self.export_named(name);
        self.exports.borrow_mut().insert(name.into(), found.clone());
        found
    }

    fn export_named(&self, name: &str) -> FunctionId {
        let nid = atlas_shared::nid(name);
        let record = &self.complete["functions"][&nid];
        let image =
            crate::code::measurement_owner(record, crate::code::measurement_image(&self.complete));
        let resolved = record
            .is_object()
            .then(|| {
                crate::code::measured_image(&self.complete, image)
                    .ok()
                    .and_then(|measured| {
                        crate::code::identity_in_store(
                            &self.complete,
                            &measured,
                            crate::code::IdentityTarget::Function(&nid),
                            self.store.as_deref(),
                        )
                        .ok()
                    })
            })
            .flatten();
        let mut id = resolved
            .map(|identity| identity.id)
            .unwrap_or_else(|| FunctionId {
                library: self.library.clone(),
                function: nid,
                image: (image != crate::code::record_image(&self.complete, &Value::Null))
                    .then(|| image.to_string()),
            });
        id.library.clone_from(&self.library);
        id
    }
}

/// A reading's platform, measured firmware, and function; unrelated to jump-to-C support.
type ReadingIdentity = (String, String, FunctionId);

/// Resolve an entry on its own file's platform and measurement, before navigation identities
/// are filtered. Both names and annotations use this path for every changed reading item.
fn reading_identity(
    file: &str,
    addresses: &Addresses,
    kind: ChangeKind,
    entry: &Value,
) -> Option<ReadingIdentity> {
    if addresses.library.is_empty() {
        return None;
    }
    let (platform, function) = match of(file)? {
        Of::Names { platform, .. } => {
            let function = match kind {
                ChangeKind::Function => {
                    let name = str_of(entry, "function")?;
                    addresses.export(name)
                }
                ChangeKind::InternalFunction => addresses.function(str_of(entry, "address")?)?,
                _ => return None,
            };
            (
                platform.unwrap_or_else(|| atlas_format::conventions::DEFAULT_PLATFORM.into()),
                function,
            )
        }
        Of::Annotations { platform, .. } => {
            let at = match kind {
                ChangeKind::InternalFunction => str_of(entry, "address")?,
                ChangeKind::Local | ChangeKind::ReadingOpen => str_of(entry, "function")?,
                _ => return None,
            };
            (platform, addresses.function(at)?)
        }
        Of::Set { .. } => return None,
    };
    Some((platform, addresses.firmware.clone(), function))
}

/// A value as one line: a string as it is, anything else as JSON.
fn words(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// What names an element of a list within an entry: a field by its offset, a value of a set by its
/// value, an error by its code, a carried section by its section; else its place.
fn element_key(v: &Value, i: usize) -> String {
    for k in ["offset", "value", "code", "section"] {
        if let Some(x) = v.get(k) {
            return words(x);
        }
    }
    i.to_string()
}

/// Every part of `entry` as `path → words`, its sources apart, each said with what it backs.
fn flat(v: &Value, path: &str, parts: &mut BTreeMap<String, String>, sources: &mut Vec<String>) {
    let join = |k: &str| {
        if path.is_empty() {
            k.to_string()
        } else {
            format!("{path}.{k}")
        }
    };
    match v {
        Value::Object(m) => {
            // An error has a code; a value of a set is its number and its name.
            if let Some(from) = atlas_choices::names::name_from(v) {
                parts.insert(join("name_from"), from);
            }
            for (k, x) in m {
                if k == "sources" {
                    for s in x.as_array().into_iter().flatten() {
                        let said = atlas_choices::names::describe_source(s);
                        sources.push(if path.is_empty() {
                            said
                        } else {
                            format!("{path}: {said}")
                        });
                    }
                    continue;
                }
                flat(x, &join(k), parts, sources);
            }
        }
        Value::Array(xs) if xs.iter().all(|x| !x.is_object() && !x.is_array()) => {
            parts.insert(
                path.to_string(),
                xs.iter().map(words).collect::<Vec<_>>().join(", "),
            );
        }
        Value::Array(xs) => {
            for (i, x) in xs.iter().enumerate() {
                flat(x, &join(&element_key(x, i)), parts, sources);
            }
        }
        other => {
            parts.insert(path.to_string(), words(other));
        }
    }
}

/// One entry of a list, keyed, as each side has it.
struct Keyed<'v> {
    subject: String,
    entry: &'v Value,
}

/// The entries of `list` keyed by `key`, in order; a key given twice is told apart by its place.
fn keyed<'v>(
    list: Option<&'v Value>,
    key: &dyn Fn(&Value) -> Option<(String, String)>,
) -> Vec<(String, Keyed<'v>)> {
    let mut out: Vec<(String, Keyed<'v>)> = Vec::new();
    let mut given = BTreeSet::new();
    for (i, e) in list
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let (mut k, subject) = key(e).unwrap_or_else(|| (format!("#{i}"), format!("entry {i}")));
        if given.contains(&k) {
            k = format!("{k}#{i}");
        }
        given.insert(k.clone());
        out.push((k, Keyed { subject, entry: e }));
    }
    out
}

/// How a list of a file is read: its key in the file, the kind of entry, what keys an entry and
/// names it, and the function it is of.
struct List<'a> {
    key: &'static str,
    kind: ChangeKind,
    keyed: &'a dyn Fn(&Value) -> Option<(String, String)>,
    function: &'a dyn Fn(&Value) -> Option<FunctionId>,
    /// The entries of the two sides that are one entry whatever their keys, by their places; none
    /// where the keys say it all.
    same: Same,
}

type Same = fn(&[Value], &[Value]) -> Vec<(usize, usize)>;

fn by_key_alone(_: &[Value], _: &[Value]) -> Vec<(usize, usize)> {
    Vec::new()
}

/// One file's lists compared, entry by entry, after the file itself where it is added or removed
/// whole or its own keys (every top-level key but its lists: `schema`, `library`, `image`)
/// change: one change of the file, those keys its fields, never a change of each.
fn compare<'m>(
    library: &str,
    lists: &[List<'_>],
    (addresses, scopes): (&'m Addresses, &Scopes<'m>),
    sides: Sides<'m>,
    out: &mut Vec<ReviewChange>,
    entry_keys: &mut BTreeMap<usize, String>,
    (entry_owners, transfers): OwnershipOutputs<'_>,
) -> BTreeSet<ReadingIdentity> {
    let mut readings = BTreeSet::new();
    let (file, before, after) = sides;
    let listed: Vec<&str> = lists.iter().map(|l| l.key).collect();
    let mut tops: BTreeSet<&String> = BTreeSet::new();
    tops.extend(before.into_iter().flat_map(|m| m.keys()));
    tops.extend(after.into_iter().flat_map(|m| m.keys()));
    let fields: Vec<FieldChange> = tops
        .into_iter()
        .filter(|k| !listed.contains(&k.as_str()))
        .map(|k| FieldChange {
            field: k.clone(),
            before: before.and_then(|m| m.get(k)).map(words),
            after: after.and_then(|m| m.get(k)).map(words),
        })
        .filter(|f| f.before != f.after)
        .collect();
    if before.is_some() != after.is_some() || !fields.is_empty() {
        out.push(ReviewChange {
            id: out.len(),
            library: library.to_string(),
            file: file.to_string(),
            kind: ChangeKind::File,
            subject: file.to_string(),
            state: state(before.is_some(), after.is_some()),
            function: None,
            owner: None,
            fields,
            choices: Vec::new(),
            sources: Vec::new(),
        });
    }
    for l in lists {
        let b = keyed(before.and_then(|m| m.get(l.key)), l.keyed);
        let a = keyed(after.and_then(|m| m.get(l.key)), l.keyed);
        let by_key = |list: &'_ [(String, Keyed<'m>)]| -> BTreeMap<String, usize> {
            let mut at = BTreeMap::new();
            for (i, (k, _)) in list.iter().enumerate() {
                at.entry(k.clone()).or_insert(i);
            }
            at
        };
        let in_a = by_key(&a);
        let listed = |doc: Option<&'m Map<String, Value>>| {
            let list = doc.and_then(|m| m.get(l.key)).and_then(Value::as_array);
            list.map_or(&[][..], Vec::as_slice)
        };
        let same = (l.same)(listed(before), listed(after));
        let after_of: BTreeMap<usize, usize> = same.iter().copied().collect();
        let taken: BTreeSet<usize> = same.iter().map(|(_, j)| *j).collect();
        let mut rows = Vec::new();
        let mut left = BTreeSet::from_iter(0..a.len());
        for (i, (k, was)) in b.iter().enumerate() {
            // An entry that is one with another is not compared by its key as well.
            let now = after_of
                .get(&i)
                .or_else(|| in_a.get(k).filter(|j| !taken.contains(j)))
                .copied();
            if let Some(j) = now {
                left.remove(&j);
            }
            rows.push((now.map_or(k, |j| &a[j].0), Some(was), now.map(|j| &a[j].1)));
            if let Some(j) = now.filter(|j| a[*j].0 != *k) {
                let key = |k: &str| (file.to_string(), l.kind.words().to_string(), k.to_string());
                transfers.push((key(k), key(&a[j].0)));
            }
        }
        rows.extend(left.into_iter().map(|j| (&a[j].0, None, Some(&a[j].1))));
        for (k, was, now) in rows {
            if let Some(mut change) = entry_change(library, file, l, was, now) {
                change.id = out.len();
                let mut owners = BTreeSet::new();
                if let Some(entry) = now.or(was) {
                    let doc =
                        if now.is_some() { after } else { before }.expect("an entry's document");
                    for scoped in addresses.scoped(scopes, l.key, entry.entry, doc) {
                        if let Some(identity) = reading_identity(file, scoped, l.kind, entry.entry)
                        {
                            if matches!(of(file), Some(Of::Annotations { .. })) {
                                change.library.clone_from(&identity.2.library);
                            }
                            owners.insert(atlas_api::ReviewFunctionId {
                                platform: identity.0.clone(),
                                firmware: identity.1.clone(),
                                function: identity.2.clone(),
                            });
                            readings.insert(identity);
                        }
                    }
                }
                if owners.len() == 1 {
                    change.owner = owners.iter().next().cloned();
                }
                if !owners.is_empty() {
                    entry_owners.insert(change.id, owners);
                }
                entry_keys.insert(change.id, k.clone());
                out.push(change);
            }
        }
    }
    readings
}

/// What the library's runs say of the numbers of `names`' changed sets (atl-107.119): each source
/// with what the person did or saw, and what the record leaves out of the field as a warning.
fn by_a_run(names: &Map<String, Value>, hardware: Option<&Value>, changes: &mut [ReviewChange]) {
    use atlas_choices::{names::describe_source, run_numbers};
    if hardware.is_none() {
        return;
    }
    let left = run_numbers::left_out(names, hardware);
    for change in changes {
        if change.kind != ChangeKind::ConstantSet || change.state == ChangeState::Removed {
            continue;
        }
        let sets = names.get("constants").and_then(Value::as_array);
        let set = sets
            .into_iter()
            .flatten()
            .find(|s| s["set"].as_str() == Some(change.subject.as_str()));
        let values = set.and_then(|s| s["values"].as_array());
        for source in values
            .into_iter()
            .flatten()
            .flat_map(|v| v["sources"].as_array().into_iter().flatten())
        {
            let (bare, full) = (
                describe_source(source),
                run_numbers::describe(source, hardware),
            );
            for said in change.sources.iter_mut().filter(|s| s.ends_with(&bare)) {
                said.truncate(said.len() - bare.len());
                said.push_str(&full);
            }
        }
        let all = change.sources.join("; ");
        let fields = change.fields.iter_mut().filter(|f| f.field == "sources");
        fields.for_each(|f| f.after = Some(all.clone()));
        let warnings = left.iter().filter(|(set, _)| *set == change.subject);
        let warnings: Vec<String> = warnings.map(|(_, line)| line.clone()).collect();
        for choice in change.choices.iter_mut().filter(|c| c.field == "values") {
            choice.warnings.extend(warnings.iter().cloned());
        }
    }
}

/// The set `name` of `names`.
fn set_named<'v>(names: &'v Map<String, Value>, name: &str) -> Option<&'v Value> {
    let sets = names.get("constants").and_then(Value::as_array);
    sets.into_iter().flatten().find(|s| s["set"] == name)
}

/// Each value of a changed set that has another source and the name and the number it had
/// (atl-107.122): the old source and the new one, with everything that uses the set.
fn new_sources(
    [before, after]: [&Map<String, Value>; 2],
    users: impl Fn(&str) -> BTreeSet<String>,
    changes: &mut [ReviewChange],
) {
    for change in changes {
        if change.kind != ChangeKind::ConstantSet || change.state != ChangeState::Changed {
            continue;
        }
        let set = change.subject.clone();
        let (Some(was), Some(now)) = (set_named(before, &set), set_named(after, &set)) else {
            continue;
        };
        let replaced = crate::api::submit::constants::replaced_sources(was, now);
        if replaced.is_empty() {
            continue;
        }
        let users = users(&set).into_iter().collect::<Vec<_>>();
        let users = match users.join(", ") {
            none if none.is_empty() => none,
            users => format!(" (the set is used by {users})"),
        };
        let fields = replaced.into_iter().map(|(value, was, now)| FieldChange {
            field: format!("values.{value}.source"),
            before: Some(was),
            after: Some(format!("{now}{users}")),
        });
        change.fields.extend(fields);
    }
}

/// What uses the set `set` of `names`, the library's on `platform`, with the annotations of the
/// library's images where the side is laid out whole.
fn users_of(
    side: &Side<'_>,
    platform: &str,
    library: &str,
    names: &Map<String, Value>,
    set: &str,
) -> BTreeSet<String> {
    use crate::api::submit::constants;
    let types = constants::types_with(names, set);
    let below = |dir: &Path| -> Vec<std::path::PathBuf> {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|e| e.path()).collect()
    };
    let mut files = Vec::new();
    let whole = side.files.is_none();
    let root = whole.then(|| side.dir.join("annotations").join(platform));
    for dir in root.iter().flat_map(|root| below(root)) {
        let firmware = dir.file_name().and_then(|f| f.to_str()).unwrap_or_default();
        for path in below(&dir) {
            // Which library a file is of takes long to find, so only one that spells a type is asked.
            let doc = std::fs::read_to_string(&path)
                .ok()
                .filter(|text| types.iter().any(|ty| text.contains(ty.as_str())))
                .and_then(|text| atlas_choices::annotations::read(&text).ok());
            let Some(doc) = doc else { continue };
            let of =
                crate::commands::check::annotation_libraries(side.dir, platform, firmware, &doc);
            if of.is_ok_and(|of| of.iter().any(|l| l == library)) {
                let path = path.strip_prefix(side.dir).unwrap_or(&path).to_path_buf();
                files.push((path, doc));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    constants::users(names, set, &files)
}

fn state(before: bool, after: bool) -> ChangeState {
    match (before, after) {
        (false, _) => ChangeState::Added,
        (_, false) => ChangeState::Removed,
        _ => ChangeState::Changed,
    }
}

fn entry_change(
    library: &str,
    file: &str,
    l: &List<'_>,
    was: Option<&Keyed<'_>>,
    now: Option<&Keyed<'_>>,
) -> Option<ReviewChange> {
    if was.map(|e| e.entry) == now.map(|e| e.entry) {
        return None;
    }
    let mut parts = [BTreeMap::new(), BTreeMap::new()];
    let mut sources = [Vec::new(), Vec::new()];
    for (i, side) in [was, now].iter().enumerate() {
        if let Some(e) = side {
            let [p0, p1] = &mut parts;
            let p = if i == 0 { p0 } else { p1 };
            let [s0, s1] = &mut sources;
            let s = if i == 0 { s0 } else { s1 };
            flat(e.entry, "", p, s);
        }
    }
    let mut keys: BTreeSet<&String> = parts[0].keys().collect();
    keys.extend(parts[1].keys());
    let mut fields: Vec<FieldChange> = keys
        .into_iter()
        .filter(|k| parts[0].get(*k) != parts[1].get(*k))
        .map(|k| FieldChange {
            field: k.clone(),
            before: parts[0].get(k).cloned(),
            after: parts[1].get(k).cloned(),
        })
        .collect();
    // An entry added or removed lists its sources whole; one changed says how they changed.
    if was.is_some() && now.is_some() && sources[0] != sources[1] {
        fields.push(FieldChange {
            field: "sources".into(),
            before: Some(sources[0].join("; ")),
            after: Some(sources[1].join("; ")),
        });
    }
    let shown = now.or(was)?;
    let [s_was, s_now] = sources;
    Some(ReviewChange {
        id: 0,
        library: library.to_string(),
        file: file.to_string(),
        kind: l.kind,
        subject: shown.subject.clone(),
        state: state(was.is_some(), now.is_some()),
        function: (l.function)(shown.entry),
        owner: None,
        fields,
        sources: if now.is_some() { s_now } else { s_was },
        choices: super::choices::of(
            file.starts_with("annotations/"),
            l.key,
            &(l.keyed)(shown.entry)
                .map(|(key, _)| key)
                .unwrap_or_default(),
            was.map(|e| e.entry),
            now.map(|e| e.entry),
        ),
    })
}

fn str_of<'v>(e: &'v Value, k: &str) -> Option<&'v str> {
    e.get(k).and_then(Value::as_str)
}

/// names/<library>.yaml compared: its functions, structures, labels, constant sets, bindings and
/// objects. `ids`: the library a function's identity is in, where the file is the reference
/// platform's.
fn names<'m>(
    library: &str,
    ids: Option<&str>,
    addresses: &'m Addresses,
    sides: Sides<'m>,
    out: &mut Vec<ReviewChange>,
    entry_keys: &mut BTreeMap<usize, String>,
    ownership: OwnershipOutputs<'_>,
) -> BTreeSet<ReadingIdentity> {
    let (entry_owners, adoptions) = ownership;
    let (structure_keys, transfers) = structure_associations(sides, false);
    adoptions.extend(transfers);
    let scopes = Scopes::default();
    let function_key = |e: &Value| {
        let name = str_of(e, "function")?;
        let scope: Vec<String> = ["when", "from"]
            .iter()
            .filter_map(|k| e.get(*k).map(|v| format!("{k} {}", words(v))))
            .collect();
        let subject = if scope.is_empty() {
            name.to_string()
        } else {
            format!("{name} ({})", scope.join(", "))
        };
        Some((subject.clone(), subject))
    };
    let export = |e: &Value| {
        let library = ids?;
        let name = str_of(e, "function")?;
        if !scopes.select(
            sides
                .2
                .filter(|doc| {
                    doc.get("functions")
                        .and_then(Value::as_array)
                        .is_some_and(|entries| entries.contains(e))
                })
                .or(sides.1)?,
            "functions",
            e,
            &addresses.complete,
        ) {
            return None;
        }
        let mut function = addresses.export(name);
        function.library = library.to_string();
        Some(function)
    };
    let by =
        |k: &'static str| move |e: &Value| str_of(e, k).map(|s| (s.to_string(), s.to_string()));
    let label_key = |e: &Value| {
        let at = address(str_of(e, "address")?)?;
        let name = str_of(e, "name").unwrap_or("");
        Some((format!("{at:#x}"), format!("{name} at {at:#x}")))
    };
    let label_function = |e: &Value| {
        ids?;
        if !scopes.select(
            sides
                .2
                .filter(|doc| {
                    doc.get("labels")
                        .and_then(Value::as_array)
                        .is_some_and(|entries| entries.contains(e))
                })
                .or(sides.1)?,
            "labels",
            e,
            &addresses.complete,
        ) {
            return None;
        }
        addresses.function(str_of(e, "address")?)
    };
    let binding_key = |e: &Value| {
        let target: Vec<String> = ["type", "function", "param", "structure", "field"]
            .iter()
            .filter_map(|k| e.get(*k).map(words))
            .collect();
        let set = str_of(e, "set").unwrap_or("?");
        let k = format!("{set} -> {}", target.join(" "));
        Some((k.clone(), k))
    };
    let object_key = |e: &Value| {
        let nid = str_of(e, "nid")?;
        let lib = str_of(e, "library").unwrap_or("");
        let name = str_of(e, "name").unwrap_or(nid);
        Some((format!("{nid} {lib}"), name.to_string()))
    };
    let none = |_: &Value| None;
    let structure_key = |e: &Value| {
        let name = str_of(e, "structure")?;
        Some((
            structure_keys
                .get(&atlas_choices::structure_id::entry_key(e, false))
                .cloned()
                .unwrap_or_else(|| atlas_choices::structure_id::entry_key(e, false)),
            name.to_string(),
        ))
    };
    let set_key = by("set");
    let lists = [
        List {
            key: "functions",
            kind: ChangeKind::Function,
            keyed: &function_key,
            function: &export,
            same: by_key_alone,
        },
        List {
            key: "structures",
            kind: ChangeKind::Structure,
            keyed: &structure_key,
            function: &none,
            same: by_key_alone,
        },
        List {
            key: "labels",
            kind: ChangeKind::InternalFunction,
            keyed: &label_key,
            function: &label_function,
            same: by_key_alone,
        },
        List {
            key: "constants",
            kind: ChangeKind::ConstantSet,
            keyed: &set_key,
            function: &none,
            same: by_key_alone,
        },
        List {
            key: "bindings",
            kind: ChangeKind::Binding,
            keyed: &binding_key,
            function: &none,
            same: by_key_alone,
        },
        List {
            key: "objects",
            kind: ChangeKind::Object,
            keyed: &object_key,
            function: &none,
            same: by_key_alone,
        },
    ];
    compare(
        library,
        &lists,
        (addresses, &scopes),
        sides,
        out,
        entry_keys,
        (entry_owners, adoptions),
    )
}

/// annotations/<platform>/<firmware>/<library>.yaml compared: its structures, globals, functions
/// and locals.
fn annotations<'m>(
    library: &str,
    addresses: &'m Addresses,
    sides: Sides<'m>,
    out: &mut Vec<ReviewChange>,
    entry_keys: &mut BTreeMap<usize, String>,
    ownership: OwnershipOutputs<'_>,
) -> BTreeSet<ReadingIdentity> {
    let (entry_owners, adoptions) = ownership;
    let (structure_keys, transfers) = structure_associations(sides, true);
    adoptions.extend(transfers);
    let scopes = Scopes::default();
    let name_key = |e: &Value| {
        let name = str_of(e, "name")?;
        Some((
            structure_keys
                .get(&atlas_choices::structure_id::entry_key(e, true))
                .cloned()
                .unwrap_or_else(|| atlas_choices::structure_id::entry_key(e, true)),
            name.to_string(),
        ))
    };
    let function_key = |e: &Value| {
        let at = address(str_of(e, "address")?)?;
        let name = str_of(e, "name").unwrap_or("");
        Some((format!("{at:#x}"), format!("{name} at {at:#x}")))
    };
    let global_key = |e: &Value| {
        let at = address(str_of(e, "at")?)?;
        Some((format!("{at:#x}"), str_of(e, "name")?.to_string()))
    };
    let at_function = |e: &Value| addresses.function(str_of(e, "address")?);
    let local_key = |e: &Value| {
        let f = str_of(e, "function")?;
        let storage: Vec<String> = ["register", "at", "stack", "from", "to"]
            .iter()
            .filter_map(|k| e.get(*k).map(|v| format!("{k} {}", words(v))))
            .collect();
        let name = str_of(e, "name").unwrap_or("");
        let at = address(f)?;
        let place = atlas_choices::annotations::Storage::of(e.as_object()?).ok()?;
        let range = atlas_choices::annotations::Local::range_of(e.as_object()?);
        Some((
            super::choices::local_key(at, &place, range),
            format!("{name} in {f} ({})", storage.join(", ")),
        ))
    };
    let local_function = |e: &Value| addresses.function(str_of(e, "function")?);
    let none = |_: &Value| None;
    let reading_key = |e: &Value| {
        let f = address(str_of(e, "function")?)?;
        let item = str_of(e, "item")?;
        Some((format!("{f:#x} {item}"), format!("{item} in {f:#x}")))
    };
    let lists = [
        List {
            key: "reading_open",
            kind: ChangeKind::ReadingOpen,
            keyed: &reading_key,
            function: &local_function,
            same: crate::api::reading_follow::same_reasons,
        },
        List {
            key: "structures",
            kind: ChangeKind::ImageStructure,
            keyed: &name_key,
            function: &none,
            same: by_key_alone,
        },
        List {
            key: "globals",
            kind: ChangeKind::Global,
            keyed: &global_key,
            function: &none,
            same: by_key_alone,
        },
        List {
            key: "functions",
            kind: ChangeKind::InternalFunction,
            keyed: &function_key,
            function: &at_function,
            same: by_key_alone,
        },
        List {
            key: "locals",
            kind: ChangeKind::Local,
            keyed: &local_key,
            function: &local_function,
            same: by_key_alone,
        },
    ];
    compare(
        library,
        &lists,
        (addresses, &scopes),
        sides,
        out,
        entry_keys,
        (entry_owners, adoptions),
    )
}

/// sets/<name>.list compared: each entry added or removed, with its source.
fn set(
    name: &str,
    file: &str,
    before: Option<&atlas_choices::sets::Set>,
    after: Option<&atlas_choices::sets::Set>,
    out: &mut Vec<ReviewChange>,
) {
    let entries = |s: Option<&atlas_choices::sets::Set>| -> BTreeMap<String, String> {
        s.into_iter()
            .flat_map(|s| &s.entries)
            .map(|e| (e.written(), e.source.clone()))
            .collect()
    };
    let (b, a) = (entries(before), entries(after));
    if b == a && before.is_some() == after.is_some() {
        return;
    }
    let mut keys: BTreeSet<&String> = b.keys().collect();
    keys.extend(a.keys());
    let fields = keys
        .into_iter()
        .filter(|k| b.get(*k) != a.get(*k))
        .map(|k| FieldChange {
            field: format!("entry {k}"),
            before: b.get(k).cloned(),
            after: a.get(k).cloned(),
        })
        .collect();
    out.push(ReviewChange {
        id: out.len(),
        library: format!("sets/{name}"),
        file: file.to_string(),
        kind: ChangeKind::Set,
        subject: name.to_string(),
        state: state(before.is_some(), after.is_some()),
        function: None,
        owner: None,
        fields,
        choices: Vec::new(),
        sources: if after.is_some() { a } else { b }
            .into_iter()
            .map(|(k, s)| format!("{k}: {s}"))
            .collect(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globals_keep_their_annotation_address_identity_across_a_rename() {
        global_identity(false);
    }

    #[test]
    fn duplicate_global_names_do_not_replace_the_compared_entries_addresses() {
        global_identity(true);
    }

    fn global_identity(duplicate: bool) {
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let file = "annotations/ps4/11.00/libSynthetic.yaml";
        let write = |side: &str, name: &str, at: &str| {
            let path = root.join(side).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut globals = vec![serde_json::json!({"name": name, "at": at, "type": "int32_t"})];
            if duplicate {
                // An unchanged earlier global may have the renamed entry's displayed name.
                globals.insert(
                    0,
                    serde_json::json!({"name": "new_global", "at": "0x20", "type": "int32_t"}),
                );
            }
            let doc = serde_json::json!({"schema": atlas_choices::annotations::SCHEMA,
                "library": "libSynthetic", "globals": globals});
            std::fs::write(
                path,
                atlas_choices::annotations::write(doc.as_object().unwrap(), ""),
            )
            .unwrap();
        };
        write("before", "old_global", "0x0030");
        write("renamed", "new_global", "0x30");
        write("moved", "new_global", "0x40");
        let files = [ChangedFile {
            path: file.into(),
            status: "M".into(),
        }];
        let renamed = changes(&root.join("before"), &root.join("renamed"), &files, None);
        assert_eq!(renamed.changes.len(), 1);
        let change = &renamed.changes[0];
        assert_eq!(change.state, ChangeState::Changed);
        assert_eq!(change.subject, "new_global");
        assert_eq!(renamed.key(change).2, "0x30");
        let mut other_image = change.clone();
        other_image.file = "annotations/ps4/9.00/libSynthetic.yaml".into();
        assert_ne!(renamed.key(change), renamed.key(&other_image));
        assert!(change.fields.iter().any(|f| f.field == "name"
            && f.before.as_deref() == Some("old_global")
            && f.after.as_deref() == Some("new_global")));
        // Control: a different address with the same name is a removed and an added global.
        let moved = changes(&root.join("renamed"), &root.join("moved"), &files, None);
        assert_eq!(moved.changes.len(), 2);
        let keys: BTreeSet<_> = moved.changes.iter().map(|c| moved.key(c)).collect();
        assert_eq!(keys.len(), 2);
        assert_eq!(
            keys.iter().map(|k| k.2.as_str()).collect::<Vec<_>>(),
            ["0x30", "0x40"]
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    /// atl-107.77: a reason saved under its variable's new name is one row and keeps its owners,
    /// also where the old name is another reason's now. Controls: another text is a changed reason,
    /// and one of another first use is a reason removed and one added.
    #[test]
    fn a_reason_whose_variable_was_numbered_again_is_one_row() {
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let file = "annotations/ps4/11.00/libSynthetic.yaml";
        let write = |side: &str, reasons: &[(&str, &str, &str)]| {
            let path = root.join(side).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let entry = |(name, at, reason): &(&str, &str, &str)| {
                serde_json::json!({"function": "0x10", "item": format!("variable:{name}"),
                    "reason": reason, "fingerprint": {"type": "int", "first_use": at}})
            };
            let entries: Vec<_> = reasons.iter().map(entry).collect();
            let doc = serde_json::json!({"schema": atlas_choices::annotations::SCHEMA,
                "library": "libSynthetic", "reading_open": entries});
            let text = atlas_choices::annotations::write(doc.as_object().unwrap(), "");
            std::fs::write(path, text).unwrap();
        };
        let before = [
            ("uVar1", "0x20", "first"),
            ("uVar2", "0x20", "second"),
            ("uVar3", "0x30", "third"),
        ];
        write("before", &before);
        let files = [ChangedFile {
            path: file.into(),
            status: "M".into(),
        }];
        let read = |after: &[(&str, &str, &str)]| {
            write("after", after);
            changes(&root.join("before"), &root.join("after"), &files, None)
        };
        let renamed = read(&[
            ("uVar2", "0x20", "first"),
            ("uVar3", "0x20", "second, edited"),
            ("uVar4", "0x30", "third"),
        ]);
        let [first, second, third] = &renamed.changes[..] else {
            panic!("{:?}", renamed.changes)
        };
        for (change, was, now) in [(first, "uVar1", "uVar2"), (third, "uVar3", "uVar4")] {
            assert!(change.is_renamed_reason(), "{change:?}");
            assert_eq!(change.state_words(), "renamed, same reason");
            assert_eq!(
                renamed.key(change).2.split(' ').next_back().unwrap(),
                format!("variable:{now}")
            );
            let moved = |(old, new): &(_, _)| {
                let key = |k: &(String, String, String)| k.2.clone();
                (key(old), key(new))
                    == (
                        format!("0x10 variable:{was}"),
                        format!("0x10 variable:{now}"),
                    )
            };
            assert!(
                renamed.transitions.iter().any(moved),
                "{:?}",
                renamed.transitions
            );
        }
        assert_eq!(second.state, ChangeState::Changed);
        assert!(!second.is_renamed_reason());
        assert_eq!(second.state_words(), second.state.words());
        let said = |field: &str| second.fields.iter().find(|f| f.field == field).unwrap();
        assert_eq!(said("item").before.as_deref(), Some("variable:uVar2"));
        assert_eq!(said("reason").after.as_deref(), Some("second, edited"));

        let other = read(&[
            ("uVar1", "0x20", "first"),
            ("uVar2", "0x20", "second"),
            ("uVar4", "0x40", "third"),
        ]);
        let states: Vec<_> = other.changes.iter().map(|c| c.state).collect();
        assert_eq!(states, [ChangeState::Removed, ChangeState::Added]);
        assert!(other.changes.iter().all(|c| !c.is_renamed_reason()));
        assert!(other.transitions.is_empty());
    }

    #[test]
    fn names_owners_resolve_each_scoped_firmware_with_scope_change_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let library = "libSyntheticFirmware";
        let name = "sceSyntheticMoved";
        let nid = atlas_shared::nid(name);
        let base = "libSyntheticFirmware.sprx";
        let alternate = "libSyntheticFirmware_sys.sprx";
        for (dir, firmware, owner) in [
            ("ps4", "11.00", base),
            ("ps4/firmware/10.00", "10.00", alternate),
        ] {
            let measured = serde_json::json!({
                "schema": atlas_format::schema::MEASURED, "library": library,
                "image": {"name": base, "source_path": base, "platform": "ps4", "firmware": firmware},
                "other_images": {(alternate): {"name": alternate, "source_path": alternate,
                    "platform": "ps4", "firmware": firmware}},
                "functions": {(&nid): {"address": "0x10", "only_in": owner,
                    "sdk_gates": {"arms": [
                        {"sdk": {"below": "0x05000000"}},
                        {"sdk": {"from": "0x05000000"}}
                    ]}}}
            });
            atlas_format::layout::write(
                &root.join("measured").join(dir).join(library),
                &measured,
                atlas_format::layout::Family::Library,
                &atlas_format::layout::unmeasured,
                None,
            )
            .unwrap();
        }
        let path = format!("names/{library}.yaml");
        let file = ChangedFile {
            path: path.clone(),
            status: "A".into(),
        };
        std::fs::create_dir_all(root.join("names")).unwrap();
        for firmwares in [vec!["10.00"], vec!["11.00"], vec!["10.00", "11.00"]] {
            let names = serde_json::json!({"library": library, "functions": [{
                "function": name, "when": {"firmware": firmwares}, "doc": "Synthetic reading."
            }]});
            std::fs::write(
                root.join(&path),
                atlas_choices::names::write(names.as_object().unwrap(), ""),
            )
            .unwrap();
            let changed = changes(
                &root.join("absent"),
                &root,
                std::slice::from_ref(&file),
                None,
            );
            let entry = changed
                .changes
                .iter()
                .find(|c| c.kind == ChangeKind::Function)
                .unwrap();
            let owners = changed.owners(entry);
            assert_eq!(owners.len(), firmwares.len(), "{owners:?}");
            for firmware in &firmwares {
                let expected = atlas_api::ReviewFunctionId {
                    platform: "ps4".into(),
                    firmware: (*firmware).into(),
                    function: FunctionId {
                        library: library.into(),
                        function: nid.clone(),
                        image: (*firmware == "10.00").then(|| alternate.into()),
                    },
                };
                assert!(owners.contains(&expected), "{owners:?}");
                assert!(changed.reading_functions.contains(&(
                    expected.platform,
                    expected.firmware,
                    expected.function
                )));
            }
            // Control: narrowing to 10.00 cannot retain the 11.00 base owner or navigation id.
            if firmwares == ["10.00"] {
                assert!(entry.function.is_none());
                assert!(owners
                    .iter()
                    .all(|owner| owner.function.image.as_deref() == Some(alternate)));
            }
        }
        let default = serde_json::json!({"function": name, "doc": "The base default."});
        let mut names = serde_json::json!({"library": library, "functions": [default]});
        for sdk in [
            serde_json::json!({"below": "0x05000000"}),
            serde_json::json!({"from": "0x05000000"}),
        ] {
            names["functions"]
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({
                    "function": name, "when": {"firmware": ["10.00"], "sdk": sdk},
                    "doc": "An alternate SDK variant."
                }));
        }
        for missing in [None, Some(1), Some(2)] {
            let mut names = names.clone();
            if let Some(index) = missing {
                names["functions"].as_array_mut().unwrap().remove(index);
            }
            std::fs::write(
                root.join(&path),
                atlas_choices::names::write(names.as_object().unwrap(), ""),
            )
            .unwrap();
            let changed = changes(
                &root.join("absent"),
                &root,
                std::slice::from_ref(&file),
                None,
            );
            let default = changed.changes.iter().find(|c| c.subject == name).unwrap();
            let owners = changed.owners(default);
            let firmwares: BTreeSet<_> = owners.iter().map(|o| o.firmware.as_str()).collect();
            assert_eq!(
                firmwares,
                if missing.is_none() {
                    BTreeSet::from(["11.00"])
                } else {
                    // Control: an uncovered SDK arm gives the default an alternate owner too.
                    BTreeSet::from(["10.00", "11.00"])
                }
            );
        }
    }

    #[test]
    fn annotation_reading_identities_use_the_exact_platform_firmware_library_and_address() {
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let library = "libSynthetic";
        let measured = |firmware: &str, nid: &str| {
            serde_json::json!({
                "schema": atlas_format::schema::MEASURED, "library": library,
                "image": {"firmware": firmware}, "functions": {(nid): {"address": "0x10"}}
            })
        };
        for (dir, doc) in [
            ("ps4", measured("11.00", "wrong-platform")),
            ("ps5", measured("7.00", "wrong-firmware")),
            ("ps5/firmware/6.00", measured("6.00", "synthetic-nid")),
        ] {
            atlas_format::layout::write(
                &root.join("measured").join(dir).join(library),
                &doc,
                atlas_format::layout::Family::Library,
                &atlas_format::layout::unmeasured,
                None,
            )
            .unwrap();
        }
        let addresses = Addresses::on(&root, "ps5", "6.00", library, None);
        assert_eq!(
            addresses.function("0x10").unwrap().function,
            "synthetic-nid"
        );
        assert_eq!(addresses.function("0x20").unwrap().function, "fn_20");
        // Controls: unavailable selections keep display handles without borrowing
        // another firmware's or library's measured export identity.
        let unavailable = Addresses::on(&root, "ps5", "5.00", library, None);
        assert_eq!(
            unavailable.function("0x10"),
            Some(FunctionId::base(library, "fn_10"))
        );
        assert_eq!(unavailable.firmware, "5.00");
        assert!(unavailable.measured.is_null());
        let other = Addresses::on(&root, "ps5", "6.00", "libOther", None);
        assert_eq!(
            other.function("0x10"),
            Some(FunctionId::base("libOther", "fn_10"))
        );
        assert!(other.measured.is_null());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn names_and_annotations_share_reading_identities_without_navigation() {
        let library = "libSynthetic";
        let function = FunctionId::base(library, atlas_shared::nid("syntheticExport"));
        let addresses = Addresses {
            library: library.into(),
            firmware: "6.00".into(),
            complete: serde_json::json!({"functions": {(&function.function): {"address":"0x10"}}}),
            measured: serde_json::json!({"functions": {(&function.function): {"address":"0x10"}}}),
            store: None,
            ..Default::default()
        };
        let before =
            serde_json::json!({"functions": [{"function": "syntheticExport", "doc": "before"}]})
                .as_object()
                .unwrap()
                .clone();
        let after =
            serde_json::json!({"functions": [{"function": "syntheticExport", "doc": "after"}]})
                .as_object()
                .unwrap()
                .clone();
        let file = "names/ps5/libSynthetic.yaml";
        let mut changes = Vec::new();
        let readings = names(
            "ps5/libSynthetic",
            None,
            &addresses,
            (file, Some(&before), Some(&after)),
            &mut changes,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert_eq!(
            readings,
            BTreeSet::from([("ps5".into(), "6.00".into(), function.clone())])
        );
        assert!(changes[0].function.is_none());
        for (kind, entry) in [
            (
                ChangeKind::ReadingOpen,
                serde_json::json!({"function": "0x10"}),
            ),
            (ChangeKind::Local, serde_json::json!({"function": "0x10"})),
            (
                ChangeKind::InternalFunction,
                serde_json::json!({"address": "0x10"}),
            ),
        ] {
            assert_eq!(
                reading_identity(
                    "annotations/ps5/6.00/libSynthetic.yaml",
                    &addresses,
                    kind,
                    &entry
                ),
                Some(("ps5".into(), "6.00".into(), function.clone()))
            );
        }
        // Controls: an unchanged entry and an unavailable measurement supply no reading.
        assert!(names(
            "ps5/libSynthetic",
            None,
            &addresses,
            (file, Some(&after), Some(&after)),
            &mut Vec::new(),
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new())
        )
        .is_empty());
        assert!(names(
            "ps5/libSynthetic",
            None,
            &Addresses::default(),
            (file, Some(&before), Some(&after)),
            &mut Vec::new(),
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new())
        )
        .is_empty());
    }

    #[test]
    fn a_file_is_read_by_where_it_lies() {
        assert_eq!(
            of("names/libSceTiny.yaml"),
            Some(Of::Names {
                platform: None,
                library: "libSceTiny".into()
            })
        );
        assert_eq!(
            of("annotations/ps4/11.00/libSceTiny.yaml"),
            Some(Of::Annotations {
                platform: "ps4".into(),
                firmware: "11.00".into(),
                library: "libSceTiny".into()
            })
        );
        assert_eq!(
            of("sets/tiny.list"),
            Some(Of::Set {
                name: "tiny".into()
            })
        );
        assert_eq!(
            measured_library("measured/ps4/callers/npxs/libX/values.json").as_deref(),
            Some("libX")
        );
        assert_eq!(
            measured_library("measured/ps4/hardware/libX.json").as_deref(),
            Some("libX")
        );
        // Control: the old layout's file is no library's directory (decision-26).
        assert_eq!(measured_library("measured/callers/npxs/libX.json"), None);
        // Control: a file of no such directory is no entry's.
        assert_eq!(of("README.md"), None);
        assert_eq!(of("names/notes.txt"), None);
    }

    #[test]
    fn source_only_replacements_keep_the_entry_row_with_unchanged_control() {
        let old = serde_json::json!({"functions":[{"function":"syntheticExport","returns":"int",
            "sources":[{"for":["returns"],"kind":"model-reading","model":"synthetic/model",
                "image":"synthetic.sprx","at":"0x100","insn":"ret"}]}]})
        .as_object()
        .unwrap()
        .clone();
        let mut new = old.clone();
        new["functions"][0]["sources"][0]["at"] = serde_json::json!("0x108");
        for (after, changed) in [(&new, true), (&old, false)] {
            let mut rows = Vec::new();
            names(
                "libSynthetic",
                None,
                &Addresses::default(),
                ("names/libSynthetic.yaml", Some(&old), Some(after)),
                &mut rows,
                &mut BTreeMap::new(),
                (&mut BTreeMap::new(), &mut Vec::new()),
            );
            assert_eq!(rows.len(), usize::from(changed));
            if changed {
                let choice = rows[0]
                    .choices
                    .iter()
                    .find(|c| c.field == "returns")
                    .unwrap();
                assert_eq!(choice.before, choice.after);
                assert_ne!(choice.before_sources, choice.sources);
                assert_eq!(choice.before_sources.len(), 1);
                assert_eq!(choice.sources.len(), 1);
            }
        }
    }

    #[test]
    fn an_entry_s_parts_and_its_sources_are_said_apart() {
        let entry = serde_json::json!({
            "function": "sceFoo",
            "params": [{"name": "a", "type": "int", "sources": [{"for": ["name"], "kind": "reading", "image": "x.sprx", "at": "0x1"}]}],
            "see_also": ["open", "close"],
            "sources": [{"for": ["returns"], "kind": "measurement", "fact": "f"}]
        });
        let (mut parts, mut sources) = (BTreeMap::new(), Vec::new());
        flat(&entry, "", &mut parts, &mut sources);
        assert_eq!(parts.get("params.0.name").map(String::as_str), Some("a"));
        assert_eq!(
            parts.get("see_also").map(String::as_str),
            Some("open, close")
        );
        assert_eq!(sources.len(), 2, "{sources:?}");
        assert!(
            sources.contains(&"params.0: name: reading x.sprx 0x1".to_string()),
            "{sources:?}"
        );
        // Control: no source is a part of the entry.
        assert!(!parts.keys().any(|k| k.contains("sources")), "{parts:?}");
    }

    #[test]
    fn a_reason_is_reviewed_as_open_with_its_function_and_source_and_removal() {
        let before = Map::new();
        let after = serde_json::json!({"reading_open": [{"function": "0x10", "item": "variable:param_2", "reason": "Needs a caller", "sources": [{"for": ["reason"], "kind": "model-reading", "model": "synthetic/model", "image": "synthetic.sprx", "at": "0x10", "insn": "ret"}]}]}).as_object().unwrap().clone();
        let addresses = Addresses {
            library: "libX".into(),
            complete: serde_json::json!({"library":"libX", "functions":{}}),
            measured: serde_json::json!({"library":"libX", "functions":{}}),
            ..Default::default()
        };
        let mut out = Vec::new();
        annotations(
            "libX",
            &addresses,
            (
                "annotations/ps4/1.00/libX.yaml",
                Some(&before),
                Some(&after),
            ),
            &mut out,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert_eq!(out.len(), 1);
        let change = &out[0];
        assert_eq!(change.kind, ChangeKind::ReadingOpen);
        assert_eq!(change.function.as_ref().unwrap().function, "fn_10");
        assert!(change
            .fields
            .iter()
            .any(|f| f.field == "reason" && f.after.as_deref() == Some("Needs a caller")));
        assert!(format!("{:?}", change).contains("synthetic/model"));
        let mut removed = Vec::new();
        annotations(
            "libX",
            &addresses,
            (
                "annotations/ps4/1.00/libX.yaml",
                Some(&after),
                Some(&before),
            ),
            &mut removed,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert_eq!(removed[0].state, ChangeState::Removed);
        let reason = removed[0]
            .choices
            .iter()
            .find(|c| c.field == "reason")
            .unwrap();
        assert_eq!(reason.before.as_deref(), Some("Needs a caller"));
        assert!(reason.after.is_none());
        assert_eq!(reason.before_sources.len(), 1);
        assert!(reason.sources.is_empty());
        let mut control = Vec::new();
        annotations(
            "libX",
            &addresses,
            (
                "annotations/ps4/1.00/libX.yaml",
                Some(&before),
                Some(&before),
            ),
            &mut control,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert!(control.is_empty());
    }

    /// A set by a run says what the person did and what the record leaves out of the field, in the
    /// source, in how the sources changed and as a warning of the values (atl-107.119). The run is
    /// invented. The control has no runs.
    #[test]
    fn a_set_by_a_run_says_what_the_run_leaves_out() {
        use atlas_format::hardware::values::{judge, Observation, Person, Unread, Way};
        let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let file = "names/libSynthetic.yaml";
        let key = "libSynthetic:AAAAAAAAAAA:arg1";
        let seen = |tag: &str, value: &str, left_out: Option<&str>| Observation {
            run: "synth-a".into(),
            tag: tag.into(),
            group: "lamps".into(),
            offset: 8,
            bytes: 4,
            way: Way::Returned,
            word: "state".into(),
            person: Person::Did(format!("turned the {tag} lamp on")),
            heard: tag.to_uppercase(),
            values: vec![value.into()],
            log_lines: vec![1],
            left_out: left_out.map(str::to_string),
            why_not: None,
        };
        let mut all = [
            seen("red", "0x1", None),
            seen("green", "0x0", None),
            seen("broken", "0x1", Some("the red lamp came on instead")),
        ];
        judge(&mut all);
        let unread = Unread {
            run: "synth-a".into(),
            group: "lamps".into(),
            offset: 8,
            log_lines: vec![9],
            values: vec!["0x1".into()],
            why: "both lamps came on".into(),
        };
        let write = |side: &str, values: Value, runs: bool| {
            let doc = serde_json::json!({
                "schema": atlas_choices::names::SCHEMA, "library": "libSynthetic",
                "structures": [{"structure": "SceSynthLamps", "id": "synthetic-id",
                    "measured": key, "fields": [
                    {"offset": 8, "name": "state", "type": "SceSynthLamp"}]}],
                "constants": [{"set": "SceSynthLamp", "kind": "enum", "base": "int32_t",
                    "values": values}]});
            let at = root.join(side);
            std::fs::create_dir_all(at.join("names")).unwrap();
            let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
            std::fs::write(at.join(file), text).unwrap();
            if runs {
                let at = at.join("measured/ps4/hardware");
                std::fs::create_dir_all(&at).unwrap();
                let runs = serde_json::json!({
                    "runs": {"synth-a": {"control": {"passed": true}}},
                    "values": {key: {"observations": all, "unread": [unread]}}});
                std::fs::write(at.join("libSynthetic.json"), runs.to_string()).unwrap();
            }
        };
        let by = |value: i64, name: &str, tag: &str| {
            serde_json::json!({"value": value, "name": name, "sources": [{"for": ["value"],
                "kind": "model-run", "model": "synthetic/model", "run": "synth-a", "tag": tag}]})
        };
        let green = by(0, "SCE_SYNTH_LAMP_GREEN", "green");
        let red = by(1, "SCE_SYNTH_LAMP_RED", "red");
        write("before", serde_json::json!([green]), true);
        write("after", serde_json::json!([green, red]), true);
        write("without", serde_json::json!([green, red]), false);
        let files = [ChangedFile {
            path: file.into(),
            status: "M".into(),
        }];
        let change = |side: &str| {
            let all = changes(&root.join("before"), &root.join(side), &files, None);
            assert_eq!(all.changes.len(), 1, "{:?}", all.unreadable);
            all.changes[0].clone()
        };
        let left = "leaves out broken (\"BROKEN\" in the log), which gave 0x1";
        let set = change("after");
        assert_eq!(set.kind, ChangeKind::ConstantSet);
        let of = |tag: &str| {
            let said = set
                .sources
                .iter()
                .find(|s| s.contains(&format!("synth-a {tag}")));
            said.unwrap_or_else(|| panic!("{:?}", set.sources)).clone()
        };
        let red = of("red");
        assert!(
            red.contains("line 9 of its log, which gave 0x1, the same number: both lamps"),
            "{red}"
        );
        assert!(
            red.contains("the person turned the red lamp on (\"RED\" in the log)"),
            "{red}"
        );
        assert!(
            red.contains(&format!("{left}, the same number: the red lamp came")),
            "{red}"
        );
        assert!(of("green").contains(&format!("{left}: the red lamp came")));
        let sources = set.fields.iter().find(|f| f.field == "sources").unwrap();
        assert!(
            sources.after.as_ref().unwrap().contains(left),
            "{sources:?}"
        );
        let values = set.choices.iter().find(|c| c.field == "values").unwrap();
        assert!(
            matches!(&values.warnings[..], [one, two] if one.contains(left)
                && one.contains("the number of SCE_SYNTH_LAMP_RED")
                && two.contains("does not compare line 9 of its log, which gave 0x1, the number \
                                 of SCE_SYNTH_LAMP_RED: both lamps came on")),
            "{:?}",
            values.warnings
        );
        let none = change("without");
        assert!(none.sources.iter().all(|s| !s.contains("leaves out")));
        let values = none.choices.iter().find(|c| c.field == "values").unwrap();
        assert_eq!(values.warnings, Vec::<String>::new());
    }

    /// atl-107.122: a value with another source shows both, and who uses the set, by names/ and by
    /// the annotations of the library's images. The controls: a value with the same source, one
    /// with another name, and annotations of another library.
    #[test]
    fn another_source_of_a_value_is_shown_with_who_uses_the_set() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let file = "names/libSynthetic.yaml";
        let write = |side: &str, file: &str, text: String| {
            let path = root.join(side).join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let value = |value: i64, name: &str, at: &str| {
            serde_json::json!({"value": value, "name": name, "sources": [{"for": ["value"],
                "kind": "model-reading", "model": "synthetic/model", "image": "synthetic.sprx",
                "at": at, "insn": "cmp edi, 0x1"}]})
        };
        let side = |side: &str, values: Value| {
            let doc = serde_json::json!({
                "schema": atlas_choices::names::SCHEMA, "library": "libSynthetic",
                "functions": [{"function": "sceSynthOne", "returns": "SceSynthMode"},
                    {"function": "sceSynthOther", "returns": "int32_t"}],
                "constants": [{"set": "SceSynthMode", "kind": "enum", "base": "int32_t",
                    "values": values}]});
            let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
            write(side, file, text);
        };
        side(
            "before",
            serde_json::json!([
                value(1, "SCE_SYNTH_MODE_ONE", "0x10"),
                value(2, "SCE_SYNTH_MODE_TWO", "0x20"),
                value(3, "SCE_SYNTH_MODE_THREE", "0x30"),
            ]),
        );
        side(
            "after",
            serde_json::json!([
                value(1, "SCE_SYNTH_MODE_ONE", "0x40"),
                value(2, "SCE_SYNTH_MODE_TWO", "0x20"),
                value(3, "SCE_SYNTH_MODE_DREI", "0x50"),
            ]),
        );
        for (library, at) in [("libSynthetic", "0x600"), ("libSynthOther", "0x700")] {
            let doc = serde_json::json!({
                "schema": atlas_choices::annotations::SCHEMA, "library": library,
                "functions": [{"address": at, "name": "read_mode", "returns": "SceSynthMode"}]});
            let text = atlas_choices::annotations::write(doc.as_object().unwrap(), "");
            write(
                "after",
                &format!("annotations/ps4/11.00/{library}.yaml"),
                text,
            );
        }
        let files = [ChangedFile {
            path: file.into(),
            status: "M".into(),
        }];
        let all = changes(&root.join("before"), &root.join("after"), &files, None);
        assert_eq!(all.changes.len(), 1, "{:?}", all.unreadable);
        let fields = all.changes[0].fields.iter();
        let sources: Vec<_> = fields.filter(|f| f.field.ends_with(".source")).collect();
        let [one] = sources[..] else {
            panic!("{sources:?}");
        };
        assert_eq!(one.field, "values.1.source");
        let (before, after) = (one.before.as_ref().unwrap(), one.after.as_ref().unwrap());
        assert!(
            before.contains("0x10") && !before.contains("used by"),
            "{before}"
        );
        assert!(after.contains("0x40"), "{after}");
        assert!(
            after.ends_with("(the set is used by fn_600 (read_mode), sceSynthOne)"),
            "{after}"
        );
    }

    #[test]
    fn a_function_named_is_one_change_with_its_part_before_and_after() {
        let doc = |name: &str| {
            let mut m = Map::new();
            m.insert("library".into(), "libX".into());
            m.insert(
                "functions".into(),
                serde_json::json!([{"function": "sceFoo", "params": [{"name": name, "type": "int"}]}]),
            );
            m
        };
        let mut out = Vec::new();
        let (a, b) = (doc("a"), doc("b"));
        let measured = serde_json::json!({
            "library": "libX", "image": {"name": "libX.sprx", "source_path": "libX.sprx"},
            "functions": {(atlas_shared::nid("sceFoo")): {"address": "0x10"}}
        });
        let addresses = Addresses {
            library: "libX".into(),
            complete: measured.clone(),
            measured,
            ..Default::default()
        };
        names(
            "libX",
            Some("libX"),
            &addresses,
            ("names/libX.yaml", Some(&a), Some(&b)),
            &mut out,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert_eq!(out.len(), 1, "{out:?}");
        let c = &out[0];
        assert_eq!(
            (c.kind, c.state, c.subject.as_str()),
            (ChangeKind::Function, ChangeState::Changed, "sceFoo")
        );
        assert_eq!(
            c.function.as_ref().map(|f| f.function.clone()),
            Some(atlas_shared::nid("sceFoo"))
        );
        assert_eq!(
            c.fields,
            vec![FieldChange {
                field: "params.0.name".into(),
                before: Some("a".into()),
                after: Some("b".into())
            }]
        );
        // Control: the same file on both sides changes nothing.
        let mut same = Vec::new();
        names(
            "libX",
            Some("libX"),
            &Addresses::default(),
            ("names/libX.yaml", Some(&a), Some(&a)),
            &mut same,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert!(same.is_empty(), "{same:?}");
        // Control: an unavailable measurement keeps the entry's display identity;
        // it supplies no measured owner and cannot hide the changed choice.
        let mut unmeasured = Vec::new();
        names(
            "libX",
            Some("libX"),
            &Addresses::default(),
            ("names/libX.yaml", Some(&a), Some(&b)),
            &mut unmeasured,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert_eq!(
            unmeasured[0].function,
            Some(FunctionId::base("libX", atlas_shared::nid("sceFoo")))
        );
        assert!(unmeasured[0].owner.is_none());
    }

    /// A new file is one change of the file, its own keys (`schema`, `library`, `image`) the
    /// change's fields, then what it holds; a file whose own keys are the same says nothing of
    /// itself. The control: a file's own key changed is said, as the file's.
    #[test]
    fn a_new_file_is_one_change_then_its_entries_and_its_own_keys_are_no_entries() {
        let doc = |image: &str| {
            let mut m = Map::new();
            m.insert("schema".into(), "annotations/1".into());
            m.insert("library".into(), "libX".into());
            m.insert("image".into(), serde_json::json!({"sha256": image}));
            m.insert(
                "globals".into(),
                serde_json::json!([{"name": "g_state", "at": "0x30", "type": "int"}]),
            );
            m
        };
        let file = "annotations/ps4/11.00/libX.yaml";
        let (a, b) = (doc("aa"), doc("bb"));
        let mut out = Vec::new();
        annotations(
            "libX",
            &Addresses::default(),
            (file, None, Some(&a)),
            &mut out,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        let said: Vec<(ChangeKind, ChangeState, &str)> = out
            .iter()
            .map(|c| (c.kind, c.state, c.subject.as_str()))
            .collect();
        assert_eq!(
            said,
            vec![
                (ChangeKind::File, ChangeState::Added, file),
                (ChangeKind::Global, ChangeState::Added, "g_state"),
            ]
        );
        let keys: Vec<&str> = out[0].fields.iter().map(|f| f.field.as_str()).collect();
        assert_eq!(keys, ["image", "library", "schema"]);
        // A global renamed in a file whose own keys are the same: the global alone.
        let mut renamed = a.clone();
        renamed.insert(
            "globals".into(),
            serde_json::json!([{"name": "g_other", "at": "0x30", "type": "int"}]),
        );
        let mut out = Vec::new();
        annotations(
            "libX",
            &Addresses::default(),
            (file, Some(&a), Some(&renamed)),
            &mut out,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert!(out.iter().all(|c| c.kind == ChangeKind::Global), "{out:?}");
        // Control: the image's key changed is said, as one change of the file.
        let mut out = Vec::new();
        annotations(
            "libX",
            &Addresses::default(),
            (file, Some(&a), Some(&b)),
            &mut out,
            &mut BTreeMap::new(),
            (&mut BTreeMap::new(), &mut Vec::new()),
        );
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(
            (out[0].kind, out[0].state, out[0].fields.len()),
            (ChangeKind::File, ChangeState::Changed, 1)
        );
    }
    #[test]
    fn unresolved_names_keep_their_recorded_image_with_unmeasured_base_control() {
        let nid = atlas_shared::nid("sceSyntheticAbsent");
        let addresses = Addresses {
            library: "libSynthetic".into(),
            complete: serde_json::json!({
                "library":"libSynthetic", "image":{"source_path":"/synthetic/base.sprx"},
                "functions":{(nid.clone()):{"only_in":"other.sprx"}}
            }),
            ..Default::default()
        };
        let id = addresses.export("sceSyntheticAbsent");
        assert_eq!(id, FunctionId::in_image("libSynthetic", nid, "other.sprx"));
        // With no ownership measurement the changed names entry still exists in the base.
        assert_eq!(
            addresses.export("sceSyntheticUnmeasured"),
            FunctionId::base("libSynthetic", atlas_shared::nid("sceSyntheticUnmeasured"))
        );
    }
    #[test]
    fn shared_image_addresses_prefer_the_exporting_library_with_internal_control() {
        let nid = atlas_shared::nid("sceSyntheticPeer");
        let first = || Addresses {
            library: "libSyntheticFirst".into(),
            complete: serde_json::json!({"library":"libSyntheticFirst", "functions":{}}),
            measured: serde_json::json!({"functions":{}}),
            ..Default::default()
        };
        let mut addresses = first();
        assert_eq!(
            addresses.function("0x10"),
            Some(FunctionId::base("libSyntheticFirst", "fn_10"))
        );
        let measured = serde_json::json!({"library":"libSyntheticPeer", "functions":{(&nid):{"address":"0x10"}}});
        // Addresses are asked once they are whole, and keep what they answered.
        addresses = first();
        addresses.peers.push(Addresses {
            library: "libSyntheticPeer".into(),
            complete: measured.clone(),
            measured,
            ..Default::default()
        });
        assert_eq!(
            addresses.function("0x10"),
            Some(FunctionId::base("libSyntheticPeer", nid))
        );
    }
    /// atl-107.65: a version of a file is read once however many commits begin or end with it, and
    /// one version a file is kept. The controls: another blob, and a side laid out, are read.
    #[test]
    fn a_version_of_a_file_is_read_once_in_a_history() {
        let path = "names/libSynthetic.yaml";
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let blobs = |blob: &str, text: &str| -> Blobs {
            BTreeMap::from([(path.into(), (blob.into(), text.as_bytes().to_vec()))])
        };
        let (first, second) = (blobs("1", "first"), blobs("2", "second"));
        let reader = Reader::new(None);
        let reads = std::cell::Cell::new(0);
        let read = |side: &Side<'_>| {
            let document = reader.document(side, path, "synthetic", |text| {
                reads.set(reads.get() + 1);
                Ok(Map::from_iter([("text".to_string(), text.into())]))
            });
            document.0.as_ref().map(|d| d["text"].clone())
        };
        let side = |files| Side::of_commit(&dir, "measured", files);
        assert_eq!(read(&side(&first)), Some("first".into()));
        assert_eq!(read(&side(&first)), Some("first".into()));
        assert_eq!(reads.get(), 1);
        assert_eq!(read(&side(&second)), Some("second".into()));
        assert_eq!(read(&side(&second)), Some("second".into()));
        assert_eq!(reads.get(), 2);
        assert_eq!(read(&side(&first)), Some("first".into()));
        assert_eq!((reads.get(), reader.documents.borrow().len()), (3, 1));
        std::fs::create_dir_all(dir.join("names")).unwrap();
        std::fs::write(dir.join(path), "laid out").unwrap();
        for _ in 0..2 {
            assert_eq!(read(&Side::laid_out(&dir)), Some("laid out".into()));
        }
        assert_eq!(reads.get(), 5);
    }
}
