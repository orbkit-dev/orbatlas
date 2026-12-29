// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: annotations: unexported functions and locals (ps4-abi decision-38, ABI-153).

use crate::*;

/// Why an image has no annotations a person can edit: the session was given no annotations/.
const NO_ANNOTATIONS: &str =
    "no annotations/ was given: a person's names for Sony's code live there (decision-38)";

impl Session {
    pub(crate) fn complete_measurements(&self) -> Vec<&Value> {
        self.original_catalog.as_ref().map_or_else(
            || {
                std::iter::once(&self.lib.image)
                    .chain(self.lib.older.iter().map(|(_, m)| m))
                    .collect()
            },
            |catalog| catalog.iter().collect(),
        )
    }

    /// What the annotations file of the image `measured` was measured from says, where the session
    /// has annotations/ and the file exists; `Err` where it is refused (another image's sha256), and
    /// then nothing of it applies (ps4-abi decision-38).
    pub fn annotations_for(
        &self,
        measured: &Value,
    ) -> Option<Result<atlas_choices::annotations::Annotations, String>> {
        match self.read_annotations_file(measured) {
            Ok(file) => file.map(|f| f.annotations()),
            Err(why) => Some(Err(why)),
        }
    }

    /// The annotations of every image of the library that has a file, by its path: of each
    /// measured version, the base image and the others, one the session has not read yet too.
    pub(crate) fn annotation_files(
        &self,
    ) -> Result<std::collections::BTreeMap<PathBuf, serde_json::Map<String, Value>>, String> {
        let mut out = std::collections::BTreeMap::new();
        for complete in self.complete_measurements() {
            for name in crate::reading::measured_images(complete) {
                let view = crate::code::measured_image(complete, name)?;
                let Some(path) = self.catalog_annotation_key(&view)? else {
                    continue;
                };
                let files = self.annotation_documents.borrow();
                out.insert(path.clone(), serde_json::Map::clone(&files[&path].doc));
            }
        }
        Ok(out)
    }

    pub(crate) fn register_annotations(&self, files: Vec<annotations::File>) {
        let mut documents = self.annotation_documents.borrow_mut();
        for mut file in files {
            if let Some((store, home)) = &self.images {
                file.read_from(store, home.as_deref());
            }
            documents
                .entry(file.path.as_path().to_path_buf())
                .or_insert(file);
        }
    }

    /// The sole document resolver: retain the complete library measurement to distinguish its
    /// per-library base file from an alternate's per-image file, even in a verification session.
    fn annotation_key(&self, measured: &Value) -> Result<Option<PathBuf>, String> {
        if self.original_measurement.is_some()
            && measured["library"].as_str() == Some(self.library())
        {
            return Ok(self.editing_annotations.clone());
        }
        self.catalog_annotation_key(measured)
    }

    /// Resolve any catalog image through the same file-key resolver, even inside another image's edit.
    pub(crate) fn catalog_annotation_key(
        &self,
        measured: &Value,
    ) -> Result<Option<PathBuf>, String> {
        let Some(root) = &self.annotations_root else {
            return Ok(None);
        };
        let library = measured["library"].as_str().unwrap_or("");
        let Some((platform, firmware, alternate)) = self.with_library(library, |lib| {
            let complete = if library == self.library() {
                self.complete_measurements()
            } else {
                std::iter::once(&lib.image)
                    .chain(lib.older.iter().map(|(_, m)| m))
                    .collect()
            };
            let base = complete.into_iter().filter(|m| {
                m["image"]["firmware"] == measured["image"]["firmware"]
                    && m["image"]["platform"] == measured["image"]["platform"]
            });
            let known_base = base.clone().any(|m| {
                m["image"]["source_path"] == measured["image"]["source_path"]
                    && m["image"]["sha256"] == measured["image"]["sha256"]
            });
            let known_alternate = base
                .flat_map(|m| {
                    m["other_images"]
                        .as_object()
                        .into_iter()
                        .flat_map(|o| o.values())
                })
                .any(|i| {
                    i["source_path"] == measured["image"]["source_path"]
                        && i["sha256"] == measured["image"]["sha256"]
                });
            (
                lib.platform.clone(),
                measured["image"]["firmware"]
                    .as_str()
                    .unwrap_or(lib.declared())
                    .to_string(),
                if known_alternate {
                    Some(true)
                } else if known_base {
                    Some(false)
                } else {
                    None
                },
            )
        }) else {
            return Ok(None);
        };
        let Some(alternate) = alternate else {
            return Ok(None);
        };
        let path = annotations::path_for(root, &platform, &firmware, measured, alternate)?;
        self.with_library(library, |lib| {
            lib.annotations.borrow_mut().insert(path.clone());
        });
        if !self.annotation_documents.borrow().contains_key(&path) {
            let file = if alternate {
                annotations::File::open_alternate(root, &platform, &firmware, measured)?
            } else {
                annotations::File::open(root, &platform, &firmware, measured)?
            };
            self.register_annotations(vec![file]);
        }
        Ok(Some(path))
    }

    /// Read context always comes from the same path-keyed document as editing and saving.
    pub(crate) fn read_annotations_file<'a>(
        &'a self,
        measured: &Value,
    ) -> Result<Option<std::cell::Ref<'a, annotations::File>>, String> {
        let Some(path) = self.annotation_key(measured)? else {
            return Ok(None);
        };
        let files = self.annotation_documents.borrow();
        let file = std::cell::Ref::map(files, |files| &files[&path]);
        let foreign_alternate = !file.doc.contains_key("library")
            && file.doc.get("image").is_none_or(|image| {
                image["sha256"] != measured["image"]["sha256"]
                    || image["path"] != measured["image"]["source_path"]
            });
        Ok((file.exists() && file.is_for(measured) && !foreign_alternate).then_some(file))
    }

    /// The names of the unexported functions of the image `measured` was measured from, as its
    /// annotations give them; none where its file is refused or absent (ps4-abi decision-38).
    pub fn labels_of(&self, measured: &Value) -> std::collections::BTreeMap<u64, String> {
        match self.annotations_for(measured) {
            Some(Ok(a)) => a.labels,
            _ => Default::default(),
        }
    }

    /// [`Self::labels_of`]'s name of the function at `start`.
    pub fn label_of(&self, measured: &Value, start: u64) -> Option<String> {
        let file = self.read_annotations_file(measured).ok()??;
        let read = file.read().ok()?;
        read.labels.get(&start).cloned()
    }

    /// The path of the annotations file of the image `measured` was measured from.
    pub fn annotations_path(&self, measured: &Value) -> Option<PathBuf> {
        self.annotation_key(measured).ok().flatten()
    }

    /// `edit` tried on the current library's names and annotations, `read` over the session as it then is,
    /// and what `edit` changed put back (ps4-abi ABI-136.24): the files and the revision, so nothing of the
    /// trial is kept, saved or counted as unsaved. A refused edit never runs `read`;
    /// `restore` runs after resolution, editing or reading fails or unwinds, as well as after success.
    pub(crate) fn trial<S, R, E>(
        state: &mut S,
        edit: impl FnOnce(&mut S) -> Result<(), E>,
        read: impl FnOnce(&mut S) -> Result<R, E>,
        restore: impl FnOnce(&mut S) -> Result<(), E>,
    ) -> Result<R, E> {
        struct Rollback<'a, S, E, F: FnOnce(&mut S) -> Result<(), E>> {
            state: &'a mut S,
            restore: Option<F>,
        }

        impl<S, E, F: FnOnce(&mut S) -> Result<(), E>> Drop for Rollback<'_, S, E, F> {
            fn drop(&mut self) {
                if let Some(restore) = self.restore.take() {
                    // There is no result to return while unwinding. Preserve the original panic.
                    let _ = restore(self.state);
                }
            }
        }

        let mut rollback = Rollback {
            state,
            restore: Some(restore),
        };
        let out = edit(rollback.state).and_then(|()| read(rollback.state));
        rollback.restore.take().expect("trial restore")(rollback.state)?;
        out
    }

    /// Open an edit context's annotation document without changing or saving it. Plain code
    /// reads use read_annotations_file and never register an editing target.
    pub(crate) fn open_edit_annotations(
        &self,
        measured: &Value,
    ) -> Result<Option<PathBuf>, String> {
        self.annotation_key(measured)
    }

    /// Invalidate every library cache built from one of these document keys.
    pub(super) fn invalidate_annotations(&mut self, keys: &std::collections::BTreeSet<PathBuf>) {
        for lib in std::iter::once(&mut self.lib)
            .chain(self.others.get_mut().values_mut().flatten())
            .chain(self.across.values_mut())
        {
            if lib
                .annotations
                .borrow()
                .iter()
                .any(|path| keys.contains(path))
            {
                lib.revision = next_revision();
            }
        }
    }

    /// [`annotations::File::fill_fingerprints`] in the file at `path`, which `read` was read from:
    /// a file the session read with other contents changed on disk in between.
    pub(crate) fn fill_fingerprints(
        &mut self,
        path: &Path,
        read: &str,
        found: &std::collections::BTreeMap<(u64, String), Value>,
    ) -> Result<(), SaveRefusal> {
        let documents = self.annotation_documents.get_mut();
        let file = documents
            .get_mut(path)
            .ok_or_else(|| Refusal(format!("{}: not open", path.display())))?;
        if file.read_text() != Some(read) {
            return Err(SaveRefusal::ChangedOnDisk {
                shown: path.display().to_string(),
            });
        }
        file.fill_fingerprints(found)?;
        self.invalidate_annotations(&std::collections::BTreeSet::from([path.to_path_buf()]));
        Ok(())
    }

    /// The selected image's single editing document.
    pub(crate) fn shown_annotations(
        &mut self,
    ) -> Result<std::cell::RefMut<'_, annotations::File>, Refusal> {
        if self.annotations_root.is_none() {
            return refuse(NO_ANNOTATIONS);
        }
        let measured = self.shown_measured().map_err(Refusal)?;
        let path = self
            .annotation_key(measured)
            .map_err(Refusal)?
            .ok_or_else(|| Refusal("no annotations file is open for the selected image".into()))?;
        self.lib.revision = next_revision();
        self.invalidate_annotations(&std::collections::BTreeSet::from([path.clone()]));
        Ok(std::cell::RefMut::map(
            self.annotation_documents.borrow_mut(),
            |files| files.get_mut(&path).unwrap(),
        ))
    }

    pub(crate) fn shown_file(&self) -> Option<std::cell::Ref<'_, annotations::File>> {
        self.annotations_file(self.shown_measured().ok()?)
    }

    pub(crate) fn annotations_file(
        &self,
        measured: &Value,
    ) -> Option<std::cell::Ref<'_, annotations::File>> {
        let path = self.annotation_key(measured).ok()??;
        Some(std::cell::Ref::map(
            self.annotation_documents.borrow(),
            |files| &files[&path],
        ))
    }

    /// The name a person gave the unexported function start at `address` of the image shown.
    pub fn label(&self, address: u64) -> Option<String> {
        let f = self.shown_file()?;
        f.annotations().ok()?;
        f.label(address)
    }

    pub fn description(&self, address: u64) -> Option<(String, Vec<Value>)> {
        let f = self.shown_file()?;
        f.annotations().ok()?;
        f.description(address)
    }

    pub fn set_description(
        &mut self,
        address: u64,
        text: &str,
        source: Option<Value>,
    ) -> Result<(), Refusal> {
        self.shown_annotations()?
            .set_description(address, text, source)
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

    /// Name the unexported function start at `address` (ps4-abi ABI-76, decision-38) in the annotations of
    /// the image shown; an empty name removes the name. ⚠ Refused at an export's address, whose
    /// name is forced by its NID, and for a name that is not a C identifier or that names another
    /// address already: `check`'s refusals, by check's own code, made at the moment of typing.
    /// Returns whether a name stands at `address` now.
    pub fn set_label(&mut self, address: u64, name: &str) -> Result<bool, Refusal> {
        self.shown_annotations()?.set_label(address, name)
    }

    /// The prototype a person gave the unexported function start at `address` of the image shown
    /// (ATL-39).
    pub fn prototype(&self, address: u64) -> Option<atlas_choices::annotations::Prototype> {
        let f = self.shown_file()?;
        f.annotations().ok()?;
        f.prototype(address)
    }

    /// The unexported function at `address` of the image shown given `prototype` with its
    /// `source`, in its annotations (ATL-39); `None` takes it away. Held to check's rules as it is
    /// typed; refused where the function has no name, which the prototype rides on.
    pub fn set_prototype(
        &mut self,
        address: u64,
        prototype: Option<&atlas_choices::annotations::Prototype>,
        source: Option<Value>,
    ) -> Result<(), Refusal> {
        self.shown_annotations()?
            .set_prototype(address, prototype, source)
    }

    /// A source a person typed for the name at `address`: like any typed name, it cites an address,
    /// a run or a commit (ps4-abi decision-18), by check's rule for a source.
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
