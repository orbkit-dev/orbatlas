// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: several libraries (ps4-abi doc-5 §3.6, ABI-64).

use crate::*;

/// Which texts of a names file a save holds to what may be published (atl-107.97).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextsHeld {
    /// Every one: a person's save, as `check`.
    All,
    /// Those that the file on disk has not: a submission's.
    Changed,
}

/// The shared file preflight, retaining every fault for submission repair diagnostics.
pub(crate) struct SavePreflight {
    pub refused: std::collections::BTreeMap<PathBuf, SaveRefusal>,
    pub faults: std::collections::BTreeMap<PathBuf, Vec<Fault>>,
}

/// File outcomes and whether preflight prevented every write attempt.
pub(crate) struct SaveAttempt {
    pub results: Vec<(PathBuf, Result<(), SaveRefusal>)>,
    pub preflight_refused: bool,
}

/// The viewer's library context, held aside while a platform copy is current.
pub(crate) struct AcrossContext {
    selection: atlas_generate::versions::Selection,
    paths: Option<(PathBuf, PathBuf)>,
    others: std::collections::BTreeMap<String, Result<Library, String>>,
    moved: Vec<(String, String)>,
}

/// A library as a session on another platform reads its code ([`Session::open_beside`]), with its
/// annotations files.
pub(crate) struct BesideLibrary {
    lib: Library,
    documents: std::collections::BTreeMap<PathBuf, annotations::File>,
}

/// What the session held while a [`BesideLibrary`] is current.
pub(crate) struct BesideContext {
    key: (String, String),
    across: std::collections::BTreeMap<(String, String), Library>,
    documents: std::collections::BTreeMap<PathBuf, annotations::File>,
    context: AcrossContext,
}

impl BesideLibrary {
    #[cfg(test)]
    pub(crate) fn measured(&self) -> &Value {
        &self.lib.measured
    }

    /// Its names and annotations read again where another program changed their files, as a save
    /// tells it: by the text on disk against the text read.
    pub(crate) fn refresh(&mut self) -> Result<(), String> {
        if on_disk(&self.lib.path)? != self.lib.on_disk {
            self.lib.discard()?;
        }
        for (path, file) in &mut self.documents {
            if on_disk_at(path)?.as_deref() != file.read_text() {
                // No new revision: a listing reads the labels each time, and what is kept by
                // the revision here is the measurement's view, which holds none.
                file.discard()?;
            }
        }
        Ok(())
    }
}

impl Session {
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

    /// Every library opened with the file name of the image it is measured from.
    pub(crate) fn images_opened(&self) -> Vec<(String, String)> {
        self.libraries()
            .into_iter()
            .filter_map(|library| {
                let image = self.with_library(&library, |l| {
                    let path = l.measured["image"]["source_path"].as_str()?;
                    Some(path.rsplit('/').next().unwrap_or(path).to_string())
                })??;
                Some((library, image))
            })
            .collect()
    }

    /// Whether any library opened has a change not saved.
    pub fn any_dirty(&self) -> bool {
        let dirty = |l: &Library| l.dirty;
        dirty(&self.lib)
            || self
                .others
                .borrow()
                .values()
                .any(|l| l.as_ref().is_ok_and(dirty))
            || self.across.values().any(|l| l.dirty)
            || self.annotation_documents.borrow().values().any(|f| f.dirty)
    }

    /// `library` read from the catalog, with its export names and hints.
    pub(crate) fn load(&self, library: &str) -> Result<Library, String> {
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
            lib.known = atlas_external::known::known_names(library, &source, e)?;
        }
        if let Some(dir) = &c.hints_dir {
            let path = dir.join(format!("{library}.json"));
            if path.is_file() {
                lib.hints = read_hints(&path, &lib.measured)?;
            }
        }
        if let Some(root) = &self.annotations_root {
            self.register_annotations(lib.attach_annotations(root)?);
        }
        Ok(lib)
    }

    /// Open `library` if it is not yet, and remember why it could not be: a library that failed
    /// once is not read again on every draw.
    pub(crate) fn ensure(&self, library: &str) {
        if library == self.library() || self.others.borrow().contains_key(library) {
            return;
        }
        let loaded = self.load(library);
        self.others.borrow_mut().insert(library.to_string(), loaded);
    }

    /// `f` over `library`'s names, measurement and export names, the current one's included;
    /// `None` when it cannot be opened.
    pub(crate) fn with_library<R>(
        &self,
        library: &str,
        f: impl FnOnce(&Library) -> R,
    ) -> Option<R> {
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
    /// (ps4-abi ABI-98);
    /// [`Self::save_all_overwriting`] overwrites the ones the person confirmed.
    pub fn save_all(&mut self) -> Vec<(PathBuf, Result<(), SaveRefusal>)> {
        self.save_all_overwriting(&[])
    }

    /// The paths of the current library's annotations files on disk.
    pub fn annotation_paths(&self) -> Vec<PathBuf> {
        self.lib
            .annotations
            .borrow()
            .iter()
            .filter(|p| {
                self.annotation_documents
                    .borrow()
                    .get(*p)
                    .is_some_and(|f| f.exists())
            })
            .cloned()
            .collect()
    }

    /// The current library's names file and every annotations file of it on disk saved again as
    /// they are, through the save path and held to check as any save is (ATL-9.3): a file ps4-abi
    /// wrote is then in orbatlas's schema, and nothing else of it changes but what the writer
    /// always writes. One result per file.
    pub fn resave(&mut self) -> Vec<(PathBuf, Result<(), SaveRefusal>)> {
        // decision-11: the schema a file names is renamed where ps4-abi named it.
        let current = |doc: &mut serde_json::Map<String, Value>| {
            if let Some(found) = doc.get("schema").and_then(Value::as_str) {
                let name = atlas_format::schema::current(found).to_string();
                doc.insert("schema".into(), Value::from(name));
            }
        };
        if self.lib.on_disk.is_some() {
            current(&mut self.lib.names);
            self.lib.touch();
        }
        for path in self.lib.annotations.get_mut().iter() {
            let documents = self.annotation_documents.get_mut();
            let Some(file) = documents.get_mut(path) else {
                continue;
            };
            if file.exists() {
                current(&mut file.doc);
                file.dirty = true;
            }
        }
        self.save_all()
    }

    /// The library a file a save names is of, and which of its files it is (ATL-62); `None` for a
    /// path no library opened has.
    pub fn file_of(&self, path: &Path) -> Option<(String, FileOf)> {
        let of = |lib: &Library| {
            if lib.path.as_path() == path {
                return Some((lib.name().to_string(), FileOf::Names));
            }
            lib.annotations
                .borrow()
                .iter()
                .find(|p| p.as_path() == path)
                .map(|_| {
                    (
                        lib.name().to_string(),
                        FileOf::Annotations(path.to_path_buf()),
                    )
                })
        };
        of(&self.lib)
            .or_else(|| self.others.borrow().values().flatten().find_map(of))
            .or_else(|| {
                self.annotation_documents.borrow().get(path).map(|file| {
                    (
                        file.library().to_string(),
                        FileOf::Annotations(path.to_path_buf()),
                    )
                })
            })
            .or_else(|| {
                self.across
                    .iter()
                    .find(|(_, l)| l.path.as_path() == path)
                    .map(|((p, n), _)| (n.clone(), FileOf::Across(p.clone())))
            })
    }

    /// As [`Self::save_all`], overwriting the files in `confirmed` even where they changed on disk:
    /// the person saw the refusal and said to overwrite.
    pub fn save_all_overwriting(
        &mut self,
        confirmed: &[PathBuf],
    ) -> Vec<(PathBuf, Result<(), SaveRefusal>)> {
        self.save_all_with_policy(confirmed, false).results
    }

    pub(crate) fn save_all_with_policy(
        &mut self,
        confirmed: &[PathBuf],
        require_all: bool,
    ) -> SaveAttempt {
        // A save changes what the other libraries declare (ATL-13): what is read beside a library
        // other than one written (ATL-38: a save of the library edited alone keeps it).
        let written: Vec<String> = std::iter::once(&self.lib)
            .chain(self.others.get_mut().values().flatten())
            .chain(self.across.values())
            .filter(|l| l.dirty)
            .map(|l| l.name().to_string())
            .collect();
        self.forget_beside(&written);
        let held = match require_all {
            true => TextsHeld::Changed,
            false => TextsHeld::All,
        };
        let mut refused = self.preflight(confirmed, held).refused;
        if require_all && !refused.is_empty() {
            // Every pending file remains unwritten, including candidates that passed.
            let paths: Vec<_> = std::iter::once(&self.lib)
                .chain(self.others.borrow().values().flatten())
                .chain(self.across.values())
                .filter(|lib| lib.dirty)
                .map(|lib| lib.path.as_path().to_path_buf())
                .chain(
                    self.annotation_documents
                        .borrow()
                        .values()
                        .filter(|file| file.dirty)
                        .map(|file| file.path.as_path().to_path_buf()),
                )
                .collect();
            let out = paths
                .into_iter()
                .map(|path| {
                    let why = refused.remove(&path).unwrap_or_else(|| {
                        Refusal("not saved: another submission file failed preflight".into()).into()
                    });
                    (path, Err(why))
                })
                .collect();
            return SaveAttempt {
                results: out,
                preflight_refused: true,
            };
        }
        // All candidates now hold against the same final state. Keep the write-time disk
        // checks and leave refused files' edits and confirmation state in the session.
        let mut out = Vec::new();
        for lib in std::iter::once(&mut self.lib)
            .chain(self.others.get_mut().values_mut().flatten())
            .chain(self.across.values_mut())
            .filter(|lib| lib.dirty)
        {
            let path = lib.path.as_path().to_path_buf();
            let result = match refused.remove(&path) {
                Some(why) => {
                    if matches!(why, SaveRefusal::ChangedOnDisk { .. }) {
                        let _ = lib.check_save_disk(false);
                    }
                    Err(why)
                }
                None => lib.save_checked(confirmed.contains(&path), Ok(Vec::new())),
            };
            out.push((path, result));
        }
        for file in self
            .annotation_documents
            .get_mut()
            .values_mut()
            .filter(|a| a.dirty)
        {
            let path = file.path.as_path().to_path_buf();
            let result = match refused.remove(&path) {
                Some(why) => {
                    if matches!(why, SaveRefusal::ChangedOnDisk { .. }) {
                        let _ = file.check_save_disk(false);
                    }
                    Err(why)
                }
                None => file.save_checked(confirmed.contains(&path), Vec::new()),
            };
            out.push((path, result));
        }
        SaveAttempt {
            results: out,
            preflight_refused: false,
        }
    }

    /// Save's complete preflight, without writing. Trials use this same borrowed path,
    /// so disk confirmations and view state are not retained by a preview.
    pub(crate) fn preflight_save(&self, confirmed: &[PathBuf]) -> SavePreflight {
        self.preflight(confirmed, TextsHeld::All)
    }

    /// [`Self::preflight_save`], the texts of the names files held as `held` says.
    pub(crate) fn preflight(&self, confirmed: &[PathBuf], held: TextsHeld) -> SavePreflight {
        // A refusal removes that file's pending contents from the proposed disk state.
        // Recheck every remaining candidate in that state until refusals stop cascading.
        let mut refused = std::collections::BTreeMap::new();
        let mut diagnostics = std::collections::BTreeMap::new();
        loop {
            let mut faults = self.save_faults(&refused, held);
            let before = refused.len();
            for lib in std::iter::once(&self.lib)
                .chain(self.others.borrow().values().flatten())
                .chain(self.across.values())
            {
                let path = lib.path.as_path().to_path_buf();
                if let Some(faults) = faults.remove(&path) {
                    if let Ok(found) = &faults {
                        diagnostics.insert(path.clone(), found.clone());
                    }
                    if let Err(why) = lib.check_save(confirmed.contains(&path), faults) {
                        refused.insert(path, why);
                    }
                }
            }
            for file in self.annotation_documents.borrow().values() {
                let path = file.path.as_path().to_path_buf();
                if let Some(faults) = faults.remove(&path) {
                    if let Ok(evidence) = &faults {
                        let mut found = file.save_faults();
                        found.extend(evidence.clone());
                        diagnostics.insert(path.clone(), found);
                    }
                    let checked = faults
                        .map_err(|why| Refusal(why).into())
                        .and_then(|evidence| file.check_save(confirmed.contains(&path), evidence));
                    if let Err(why) = checked {
                        refused.insert(path, why);
                    }
                }
            }
            if refused.len() == before {
                break;
            }
        }
        SavePreflight {
            refused,
            faults: diagnostics,
        }
    }

    /// Check pending files against the contents this save still proposes to persist.
    /// Only write candidates supply pending contents; every clean or refused dependency is
    /// read from disk on a copy, keeping the session's views and unsaved edits intact.
    fn save_faults(
        &self,
        refused: &std::collections::BTreeMap<PathBuf, SaveRefusal>,
        held: TextsHeld,
    ) -> std::collections::BTreeMap<PathBuf, Result<Vec<Fault>, String>> {
        let mut documents = self.annotation_documents.borrow().clone();
        let mut document_error = None;
        for (path, file) in &mut documents {
            if !file.dirty || refused.contains_key(path) {
                if let Err(why) = file.discard() {
                    document_error = Some(why);
                }
            }
        }
        let files: Vec<_> = documents.values().cloned().collect();
        let others = self.others.borrow();
        let mut faults = std::collections::BTreeMap::new();
        for lib in std::iter::once(&self.lib)
            .chain(others.values().flatten())
            .chain(self.across.values())
        {
            let names_pending = lib.dirty && !refused.contains_key(lib.path.as_path());
            let annotations: Vec<_> = documents
                .iter()
                .filter(|(path, file)| {
                    file.dirty
                        && !refused.contains_key(*path)
                        && file.library() == lib.name()
                        && lib.annotations.borrow().contains(*path)
                })
                .collect();
            if !names_pending && annotations.is_empty() {
                continue;
            }
            // Measurements and caches remain borrowed. Only a needed disk names document
            // is owned; unrelated open libraries never acquire a validation context.
            let context = (|| {
                if let Some(why) = &document_error {
                    return Err(why.clone());
                }
                if names_pending {
                    Ok(std::borrow::Cow::Borrowed(&lib.names))
                } else {
                    let text = on_disk(&lib.path)?;
                    let names = match text {
                        Some(text) => names::read(&text).map_err(|why| why.to_string())?,
                        None => empty_names(lib.name()),
                    };
                    if names.get("library").is_some_and(|name| name != lib.name()) {
                        return Err(format!(
                            "{} is not {}'s names file",
                            lib.path.as_path().display(),
                            lib.name()
                        ));
                    }
                    Ok(std::borrow::Cow::Owned(names))
                }
            })();
            if names_pending {
                faults.insert(
                    lib.path.as_path().to_path_buf(),
                    context
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|names| self.faults_with_names(lib, names, &files))
                        .and_then(|faults| match held {
                            TextsHeld::All => Ok(faults),
                            TextsHeld::Changed => self.of_changed_texts(lib, faults),
                        }),
                );
            }
            for (path, file) in annotations {
                faults.insert(
                    path.clone(),
                    context.as_ref().map_err(Clone::clone).map(|names| {
                        file.reading_faults(
                            self.images.as_ref().map(|(store, _)| store.as_path()),
                            self.annotations_root.as_deref().and_then(Path::parent),
                            lib,
                            names,
                            &files,
                        )
                    }),
                );
            }
        }
        faults
    }

    /// Every unsaved edit of every library opened, the current library first, then the others by
    /// name: each entry an edit changed and the parts of it that differ from its file (ps4-abi ABI-136.8).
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
        for ((platform, _), lib) in self.across.iter().filter(|(_, l)| l.dirty) {
            let mut file = lib.unsaved();
            file.platform = Some(platform.clone());
            files.push(file);
        }
        files.extend(
            self.annotation_documents
                .borrow()
                .values()
                .filter(|a| a.dirty)
                .map(|a| a.unsaved()),
        );
        files.retain(|f| !f.entries.is_empty() || !f.other.is_empty());
        unsaved::Unsaved::of(files)
    }

    /// Every unsaved edit of every library opened dropped, each names file read again as it is on
    /// disk (ps4-abi ABI-136.6): the files whose edits were dropped, the current library's first. A library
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
        for lib in self.across.values_mut().filter(|l| l.dirty) {
            lib.discard()?;
            out.push(lib.path.as_path().to_path_buf());
        }
        let mut keys = std::collections::BTreeSet::new();
        for (path, file) in self
            .annotation_documents
            .get_mut()
            .iter_mut()
            .filter(|(_, a)| a.dirty)
        {
            file.discard()?;
            out.push(path.clone());
            keys.insert(path.clone());
        }
        self.invalidate_annotations(&keys);
        Ok(out)
    }

    /// Every contradiction `ps4-abi check` finds in the current library's names as edited now: its
    /// report over every version, and each `see_also` that names nothing declared or pinned
    /// (ps4-abi decision-33), read only where the names have one, as check reads it. `Err` where check could
    /// not say, as check exits 1 then. What a save is refused over.
    pub fn check_faults(&self) -> Result<Vec<Fault>, String> {
        self.faults_of(&self.lib)
    }

    pub(crate) fn faults_of(&self, lib: &Library) -> Result<Vec<Fault>, String> {
        let files: Vec<_> = self
            .annotation_documents
            .borrow()
            .values()
            .cloned()
            .collect();
        self.faults_with_annotations(lib, &files)
    }

    /// What of the names file at `path`, of a library opened, a person read and this tool did not
    /// verify ([`crate::reading::values_not_verified`]).
    pub(crate) fn not_verified(&self, path: &Path) -> Vec<String> {
        let others = self.others.borrow();
        let found = std::iter::once(&self.lib)
            .chain(others.values().flatten())
            .chain(self.across.values())
            .find(|lib| lib.path.as_path() == path);
        let Some(lib) = found else {
            return Vec::new();
        };
        let measurements: Vec<_> = std::iter::once(&lib.image)
            .chain(lib.older.iter().map(|(_, m)| m))
            .collect();
        crate::reading::values_not_verified(
            &lib.names,
            &measurements,
            self.images.as_ref().map(|(store, _)| store.as_path()),
            self.annotations_root.as_deref().and_then(Path::parent),
        )
    }

    /// The sets of the names file at `path` with numbers that no instruction they cite shows, a line
    /// for each set ([`crate::reading::numbers_not_shown`]).
    pub(crate) fn numbers_not_shown(&self, path: &Path) -> Vec<String> {
        let others = self.others.borrow();
        let found = std::iter::once(&self.lib)
            .chain(others.values().flatten())
            .chain(self.across.values())
            .find(|lib| lib.path.as_path() == path);
        let Some(lib) = found.filter(|lib| lib.names.contains_key("constants")) else {
            return Vec::new();
        };
        let measurements: Vec<_> = std::iter::once(&lib.image)
            .chain(lib.older.iter().map(|(_, m)| m))
            .collect();
        let files = self.annotation_documents.borrow();
        let files: Vec<_> = files.values().cloned().collect();
        crate::reading::numbers_not_shown(
            &lib.names,
            &measurements,
            self.images.as_ref().map(|(store, _)| store.as_path()),
            self.annotations_root.as_deref().and_then(Path::parent),
            &files,
        )
    }

    fn faults_with_annotations(
        &self,
        lib: &Library,
        files: &[annotations::File],
    ) -> Result<Vec<Fault>, String> {
        self.faults_with_names(lib, &lib.names, files)
    }

    fn faults_with_names(
        &self,
        lib: &Library,
        names: &Map<String, Value>,
        files: &[annotations::File],
    ) -> Result<Vec<Fault>, String> {
        let mut faults = lib.report_names(&self.tools, names).faults;
        let measurements: Vec<_> = std::iter::once(&lib.image)
            .chain(lib.older.iter().map(|(_, m)| m))
            .collect();
        let root = lib
            .path
            .as_path()
            .ancestors()
            .find(|p| p.file_name().is_some_and(|n| n == "names"))
            .and_then(Path::parent);
        faults.extend(
            crate::reading::faults_in(
                names,
                &measurements,
                self.images.as_ref().map(|(store, _)| store.as_path()),
                root,
                Some((names, files)),
            )
            .0,
        );
        let firmwares: Vec<_> = std::iter::once(&lib.image)
            .chain(lib.older.iter().map(|(_, m)| m))
            .filter_map(|m| m["image"]["firmware"].as_str())
            .collect();
        faults.extend(
            crate::error_names::faults(names, &self.error_tables, &lib.platform, &firmwares).0,
        );
        faults.extend(
            crate::constant_names::faults(names, &self.error_tables, &lib.platform, &firmwares).0,
        );
        if atlas_choices::see_also::has_see_also(names) {
            let docs = self
                .docs
                .as_ref()
                .map_err(|why| format!("its see_also cannot be checked: {why}"))?;
            let declared = self.declares_with_names(lib, names);
            faults.extend(atlas_choices::see_also::see_also_faults(
                names, &declared, docs,
            ));
        }
        // ps4-abi decision-40: a FreeBSD page matched and the sections carried, as check holds them.
        if atlas_choices::carry::has_carry(names) {
            let docs = self
                .docs
                .as_ref()
                .map_err(|why| format!("its FreeBSD page cannot be checked: {why}"))?;
            faults.extend(atlas_choices::carry::faults(
                names,
                &lib.measured,
                &|n| lib.known.get(n).map(|k| k.name.clone()),
                docs,
            ));
        }
        faults.extend(self.copied_faults(lib, names)?);
        Ok(faults)
    }

    /// atl-107.97: each text of `names` that copies a FreeBSD page the library's functions refer
    /// to, by the measurement or by a person. Without the pinned trees nothing is generated
    /// either, and only a file that names a page itself is refused for it.
    fn copied_faults(
        &self,
        lib: &Library,
        names: &Map<String, Value>,
    ) -> Result<Vec<Fault>, String> {
        let Ok(docs) = &self.docs else {
            return Ok(Vec::new());
        };
        if !atlas_choices::published::may_copy(names) {
            return Ok(Vec::new());
        }
        let known = lib.known.iter();
        let known = known.map(|(n, k)| (n.clone(), k.name.clone())).collect();
        atlas_choices::published::copied(
            names,
            &atlas_choices::published::Beside {
                measured: &lib.measured,
                known: &|n| lib.known.get(n).map(|k| k.name.clone()),
                alone: &atlas_generate::generate::measured_alone(&lib.measured, names, &known),
                declared: &self.declares_with_names(lib, names),
                kernel_errors: atlas_generate::platform::Target::of(&lib.measured).kernel_errors,
                docs,
            },
        )
    }

    /// `faults` without those of the texts that `lib`'s file already has on disk: what a
    /// submission is held to, which repairs one text and leaves the next to another (atl-107.97).
    /// `check`, a person's save and the generator hold the whole file.
    fn of_changed_texts(
        &self,
        lib: &Library,
        mut faults: Vec<Fault>,
    ) -> Result<Vec<Fault>, String> {
        use atlas_choices::published::{self, NOT_PUBLISHABLE};
        if !faults.iter().any(|f| f.code == NOT_PUBLISHABLE) {
            return Ok(faults);
        }
        let Some(text) = &lib.on_disk else {
            return Ok(faults);
        };
        let names = names::read(text).map_err(|why| why.to_string())?;
        let mut old = published::faults(&names);
        old.extend(self.copied_faults(lib, &names)?);
        faults.retain(|f| {
            let known = old
                .iter()
                .position(|o| o.code == f.code && o.message == f.message);
            known.map(|i| old.remove(i)).is_none()
        });
        Ok(faults)
    }

    pub(crate) fn source_faults_of<'a>(
        &self,
        lib: &'a Library,
        annotations: &[annotations::File],
    ) -> Vec<crate::reading::SourceFault<'a>> {
        let measurements: Vec<_> = std::iter::once(&lib.image)
            .chain(lib.older.iter().map(|(_, m)| m))
            .collect();
        let root = lib
            .path
            .as_path()
            .ancestors()
            .find(|p| p.file_name().is_some_and(|n| n == "names"))
            .and_then(Path::parent);
        crate::reading::source_faults_in(
            &lib.names,
            &measurements,
            self.images.as_ref().map(|(store, _)| store.as_path()),
            root,
            Some((&lib.names, annotations)),
        )
        .0
    }

    /// The pinned FreeBSD trees, whose headers propose a layout's fields, and the pinned LLVM that
    /// lays them out for amd64 (ps4-abi decision-20).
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

    /// The pinned trees' headers as the decompiler's libc prototypes resolve their types (ps4-abi ABI-159);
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
        self.lib.known = atlas_external::known::known_names(&library, &source, external)?;
        self.external = Some(external.to_path_buf());
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// FreeBSD's `sys/kern/syscalls.master` in the tree of `commit`: the names of a syscall's
    /// parameters, for an argument that reaches one (ps4-abi ABI-53).
    pub fn with_syscalls(mut self, master: &Path, commit: &str) -> Result<Session, String> {
        let text =
            std::fs::read_to_string(master).map_err(|e| format!("{}: {e}", master.display()))?;
        self.syscalls = Some((commit.to_string(), atlas_external::freebsd::parse(&text)));
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// Another library's names document and measurement, for an argument that reaches one of its
    /// functions (ps4-abi ABI-53). The document may be empty; the measurement is what a FreeBSD page is held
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
            .and_then(|e| atlas_external::known::known_names(&library, source, e).ok())
            .unwrap_or_default();
        let dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        let path = NamesPath::new(dir.join(format!("{library}.yaml")))?;
        let mut lib = Library::new(path, measured, None)?;
        if !names.is_empty() {
            lib.names = names;
        }
        lib.known = known;
        if let Some(root) = &self.annotations_root {
            self.register_annotations(lib.attach_annotations(root)?);
        }
        self.others.get_mut().insert(library, Ok(lib));
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// Parameter name hints from `ps4-abi hints` (ps4-abi ABI-42). Each is proposed with its source, and
    /// reaches the names file only when accepted, with that source in the parameter's note.
    pub fn with_hints(mut self, path: &Path) -> Result<Session, String> {
        self.lib.hints = read_hints(path, &self.lib.measured)?;
        self.lib.revision = next_revision();
        Ok(self)
    }

    /// FreeBSD's manual pages at `root`, the tree of `commit` (ps4-abi decision-15).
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
    /// measurement (ps4-abi ABI-66); trees whose pages read alike share one entry. Read at run time and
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
    pub(crate) fn has_page(&self, name: &str) -> bool {
        self.freebsd
            .iter()
            .any(|(_, pages)| pages.contains_key(name))
    }

    /// The FreeBSD function a measured function is, with how that is known: abi-core's
    /// [`atlas_external::freebsd_man::freebsd_name`], which the generator's descriptions ask too
    /// (ps4-abi decision-24), so the two cannot match differently.
    pub(crate) fn freebsd_name(&self, nid: &str) -> Option<(String, String)> {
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

    /// The export name of the function a forwarder (ps4-abi ABI-71) passes every argument to.
    pub(crate) fn forwarded_to(&self, nid: &str) -> Option<String> {
        let callee = self.lib.measured["functions"][nid]["forwarder"]["callee_nid"].as_str()?;
        self.lib.known.get(callee).map(|k| k.name.clone())
    }

    /// FreeBSD's prototype for the function, where the page agrees with the measurement, or every
    /// fact it contradicts.
    /// What a fixed list of `types` for `nid` would still wait for, as `ps4-abi check` reports it
    /// (ps4-abi ABI-97, option D): each missing bound in a few words. Empty where the list would be exact.
    pub fn pending_for(&self, nid: &str, types: &[&str]) -> Vec<String> {
        let record = &self.lib.measured["functions"][nid];
        let sizes = names::structure_sizes(&self.lib.names, &self.lib.measured);
        let params: Vec<Value> = types.iter().map(|t| json!({ "type": t })).collect();
        // A chosen arity settles a list offered of that length as it settles the entry's (ps4-abi decision-39).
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
    pub(crate) fn pending_note(&self, nid: &str, whole: &Whole) -> String {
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

    /// Name and type the parameter at place `i` of the list from the first agreeing tree's page, with the page in its note:
    /// its suggestion taken with FreeBSD's pages alone (`f`).
    pub fn accept_freebsd(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let Some((proto, _)) = self.freebsd_proposal(nid) else {
            return refuse("no FreeBSD prototype that agrees with the measurement");
        };
        let Some(param) = self
            .argument_at(nid, i)
            .and_then(|a| page_param(&proto.params, a))
        else {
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

    /// Name the parameter at place `i` after its first hint, and record where the name came from in its note:
    /// the proposal is the tool's, the acceptance a person's.
    pub fn accept_hint(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let hints = self.argument_at(nid, i).map(|a| self.param_hints(nid, a));
        let Some((word, _)) = hints.into_iter().flatten().next() else {
            return refuse("no hint for this parameter");
        };
        self.take_from(nid, i, &word, |o| o == Origin::SonyString)
    }

    /// The `sony-string` source of the first hint tying `word` to parameter `position`.
    pub(crate) fn hint_source(&self, nid: &str, position: usize, word: &str) -> Option<Value> {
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

    /// Where argument `position` of `nid` reaches after arithmetic (ps4-abi ABI-144,
    /// [`atlas_generate::flows::derived`]): class context beside the suggestions, weaker than an unmoved
    /// flow, and never a name.
    pub fn derived_context(&self, nid: &str, position: usize) -> Vec<String> {
        atlas_generate::flows::derived(self, &self.flow_sources(), self.library(), nid, position)
    }

    /// Where argument `position` of `nid` was stored into the structure an ioctl call passed (ps4-abi ABI-144,
    /// [`atlas_generate::flows::ioctl_fields`]): a field of that structure, never a name.
    pub fn ioctl_context(&self, nid: &str, position: usize) -> Vec<String> {
        atlas_generate::flows::ioctl_fields(self, self.library(), nid, position)
    }

    /// Names proposed for parameter `position` of `nid` by where its argument goes (ps4-abi ABI-53): a
    /// syscall's, an import's or another function's parameter with a sourced name, each with the
    /// chain as an `argument-flow` source. ⚠ An argument still in its own register reaches the callee
    /// whether or not this function touched it, so it proposes only below the measured floor or the
    /// callers' ceiling (ps4-abi ABI-72), and its chain says which.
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
    pub(crate) fn flow_chains(
        &self,
        nid: &str,
        position: usize,
    ) -> Vec<atlas_generate::flows::Proposal> {
        atlas_generate::flows::proposals(self, &self.flow_sources(), self.library(), nid, position)
    }

    /// What names a callee's parameter beyond the libraries: the pinned pages and syscall table.
    pub(crate) fn flow_sources(&self) -> atlas_generate::flows::Sources<'_> {
        atlas_generate::flows::Sources {
            pages: &self.freebsd,
            syscalls: self.syscalls.as_ref().map(|(c, t)| (c.as_str(), t)),
        }
    }
}

/// ATL-73 (decision-20, a take sent from this side): another platform's names file of a library.
impl Session {
    /// The current library's names file on `platform`, at `names` beside its measurement in
    /// `measured_dir`, opened if it is not yet; the session's own platform is no other.
    pub fn open_across(
        &mut self,
        platform: &str,
        names: PathBuf,
        measured_dir: &Path,
    ) -> Result<(), String> {
        if platform == self.lib.platform {
            return Err(format!("the session is on {platform}"));
        }
        let key = (platform.to_string(), self.library().to_string());
        if !self.across.contains_key(&key) {
            let mut lib = Library::open(NamesPath::new(names)?, measured_dir, self.library())?;
            if let Some(root) = &self.annotations_root {
                self.register_annotations(lib.attach_annotations(root)?);
            }
            self.across.insert(key, lib);
        }
        Ok(())
    }

    /// The current library as a session on `platform` reads its code from the files as they are on
    /// disk: its names at `names` and the measurement of `firmware` below `measured_dir`, the
    /// newest where that one is not measured. It is no copy of [`Self::open_across`]'s: the session
    /// does not hold it, so no edit, undo or save meets it.
    pub(crate) fn open_beside(
        &self,
        platform: &str,
        names: PathBuf,
        measured_dir: &Path,
        firmware: Option<&str>,
    ) -> Result<BesideLibrary, String> {
        if platform == self.lib.platform {
            return Err(format!("the session is on {platform}"));
        }
        let mut lib = Library::open_code(
            NamesPath::new(names)?,
            measured_dir,
            self.library(),
            firmware,
        )?;
        let mut documents = std::collections::BTreeMap::new();
        if let Some(root) = &self.annotations_root {
            for file in lib.attach_annotations(root)? {
                documents.insert(file.path.as_path().to_path_buf(), file);
            }
        }
        Ok(BesideLibrary { lib, documents })
    }

    /// Make `beside` current, as a session on its platform has it current, until
    /// [`Self::end_beside`]. The copies and annotations the session itself holds are set aside.
    pub(crate) fn begin_beside(&mut self, beside: BesideLibrary) -> Result<BesideContext, String> {
        let BesideLibrary { lib, documents } = beside;
        let key = (lib.platform.clone(), lib.name().to_string());
        let platform = key.0.clone();
        let across = std::mem::replace(
            &mut self.across,
            std::collections::BTreeMap::from([(key.clone(), lib)]),
        );
        let documents = self.annotation_documents.replace(documents);
        match self.begin_across(&platform) {
            Ok(context) => Ok(BesideContext {
                key,
                across,
                documents,
                context,
            }),
            Err(why) => {
                self.across = across;
                self.annotation_documents.replace(documents);
                Err(why)
            }
        }
    }

    /// The viewer's library, copies and annotations as [`Self::begin_beside`] found them.
    pub(crate) fn end_beside(&mut self, at: BesideContext) -> Result<BesideLibrary, String> {
        let ended = self.end_across(&at.key.0, at.context);
        let lib = std::mem::replace(&mut self.across, at.across).remove(&at.key);
        let documents = self.annotation_documents.replace(at.documents);
        ended?;
        let lib = lib.ok_or_else(|| format!("{}'s copy on {} is gone", at.key.1, at.key.0))?;
        Ok(BesideLibrary { lib, documents })
    }

    /// The current library's names on `platform` as the session holds them, unsaved edits
    /// included, where it opened that file.
    pub fn across_names(&self, platform: &str) -> Option<&Map<String, Value>> {
        self.across
            .get(&(platform.to_string(), self.library().to_string()))
            .map(|l| &l.names)
    }

    /// Exchange the current library with its already opened platform copy. Call twice
    /// around a trial; callers that read at a firmware also preserve their selection.
    pub(crate) fn swap_across(&mut self, platform: &str) -> Result<(), String> {
        let key = (platform.to_string(), self.library().to_string());
        let lib = self
            .across
            .get_mut(&key)
            .ok_or_else(|| format!("{platform}'s names of {} are not open", key.1))?;
        std::mem::swap(&mut self.lib, lib);
        Ok(())
    }

    /// Read and write a platform copy in its own context: imports come from its paths
    /// and unsaved platform copies, never the viewer's cached libraries.
    pub(crate) fn begin_across(&mut self, platform: &str) -> Result<AcrossContext, String> {
        self.swap_across(platform)?;
        let selection = self.select_declared();
        let others = std::mem::take(self.others.get_mut());
        let moved: Vec<_> = self
            .across
            .keys()
            .filter(|(p, l)| p == platform && l != self.library())
            .cloned()
            .collect();
        for key in &moved {
            if let Some(lib) = self.across.remove(key) {
                self.others.get_mut().insert(key.1.clone(), Ok(lib));
            }
        }
        let paths = self.catalog.as_mut().map(|c| {
            let old = (c.measured_dir.clone(), c.names_dir.clone());
            c.measured_dir = c.base.0.join(platform);
            c.names_dir = if platform == atlas_format::conventions::DEFAULT_PLATFORM {
                c.base.1.clone()
            } else {
                c.base.1.join(platform)
            };
            old
        });
        Ok(AcrossContext {
            selection,
            paths,
            others,
            moved,
        })
    }

    /// Restore the viewer and keep the destination's original unsaved library copies.
    pub(crate) fn end_across(
        &mut self,
        platform: &str,
        context: AcrossContext,
    ) -> Result<(), String> {
        let mut read = std::mem::replace(self.others.get_mut(), context.others);
        for key in context.moved {
            if let Some(Ok(lib)) = read.remove(&key.1) {
                self.across.insert(key, lib);
            }
        }
        if let (Some(c), Some((measured, names))) = (&mut self.catalog, context.paths) {
            c.measured_dir = measured;
            c.names_dir = names;
        }
        self.swap_across(platform)?;
        self.selection = context.selection;
        Ok(())
    }

    /// `f` over the current library's file on `platform`, opened ([`Self::open_across`]), as if it
    /// were the current library: every edit and check of a library is the session's own, so a
    /// take sent there is the take's path, held to that platform's measurement.
    pub(crate) fn on_across<R>(
        &mut self,
        platform: &str,
        f: impl FnOnce(&mut Session) -> R,
    ) -> Result<R, String> {
        let context = self.begin_across(platform)?;
        let out = f(self);
        self.end_across(platform, context)?;
        Ok(out)
    }
}

#[cfg(test)]
#[path = "../../tests/support/save_preflight.rs"]
mod preflight_tests;
