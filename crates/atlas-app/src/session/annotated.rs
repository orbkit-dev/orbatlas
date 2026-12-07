// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: annotations: unexported functions and locals (ps4-abi decision-38, ABI-153).

use crate::*;

/// Why an image has no annotations a person can edit: the session was given no annotations/.
const NO_ANNOTATIONS: &str =
    "no annotations/ was given: a person's names for Sony's code live there (decision-38)";

impl Session {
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

    /// Read another measured image's file without adding an annotation write target to the session.
    pub(crate) fn read_annotations_file<'a>(
        &'a self,
        measured: &Value,
    ) -> Result<Option<std::borrow::Cow<'a, annotations::File>>, String> {
        if let Some(file) = self.lib.annotations_of(measured) {
            return Ok(file.exists().then_some(std::borrow::Cow::Borrowed(file)));
        }
        // Store-only libraries and caller corpora have no annotations in this session.
        let known_alternate = measured["library"].as_str() == Some(self.library())
            && self
                .measured_at(&self.selection.firmware)
                .ok_or("no selected measurement")?
                .get("other_images")
                .and_then(Value::as_object)
                .is_some_and(|images| {
                    images.values().any(|i| {
                        i["sha256"] == measured["image"]["sha256"]
                            && i["source_path"] == measured["image"]["source_path"]
                    })
                });
        if !known_alternate {
            return Ok(None);
        }
        let Some(root) = &self.annotations_root else {
            return Ok(None);
        };
        let firmware = measured["image"]["firmware"]
            .as_str()
            .unwrap_or(&self.selection.firmware);
        let path = annotations::path_for(root, &self.selection.platform, firmware, measured, true)?;
        // A shared image has one editing document, even while another library owns the editor.
        if let Some(file) = self
            .others
            .borrow()
            .values()
            .filter_map(|l| l.as_ref().ok())
            .flat_map(|l| &l.annotations)
            .find(|f| f.path.as_path() == path)
        {
            return Ok(Some(std::borrow::Cow::Owned(
                file.clone().for_measurement(measured),
            )));
        }
        let file =
            annotations::File::open_alternate(root, &self.selection.platform, firmware, measured)?;
        // A foreign document applies nowhere, including when another image has identical bytes.
        let matches = file.doc.get("image").is_some_and(|image| {
            image["sha256"] == measured["image"]["sha256"]
                && image["path"] == measured["image"]["source_path"]
        });
        Ok((file.exists() && matches).then_some(std::borrow::Cow::Owned(file)))
    }

    /// The names of the unexported functions of the image `measured` was measured from, as its
    /// annotations give them; none where its file is refused or absent (ps4-abi decision-38).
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

    /// `edit` tried on the current library's names and annotations, `read` over the session as it then is,
    /// and what `edit` changed put back (ps4-abi ABI-136.24): the files and the revision, so nothing of the
    /// trial is kept, saved or counted as unsaved. A refused edit never runs `read`;
    /// `restore` runs after resolution, editing or reading fails, as well as after success.
    pub(crate) fn trial<S, R, E>(
        state: &mut S,
        edit: impl FnOnce(&mut S) -> Result<(), E>,
        read: impl FnOnce(&mut S) -> Result<R, E>,
        restore: impl FnOnce(&mut S) -> Result<(), E>,
    ) -> Result<R, E> {
        let out = edit(state).and_then(|()| read(state));
        restore(state)?;
        out
    }

    /// Open an edit context's annotation document without changing or saving it. Plain code
    /// reads use read_annotations_file and never register an editing target.
    pub(crate) fn open_edit_annotations(&mut self, measured: &Value) -> Result<(), String> {
        if self.lib.annotations_of(measured).is_none() {
            if let Some(root) = &self.annotations_root {
                let firmware = measured["image"]["firmware"]
                    .as_str()
                    .unwrap_or(&self.selection.firmware);
                let path = annotations::path_for(
                    root,
                    &self.selection.platform,
                    firmware,
                    measured,
                    true,
                )?;
                let shared = self
                    .others
                    .get_mut()
                    .values_mut()
                    .filter_map(|l| l.as_mut().ok())
                    .find_map(|l| {
                        let index = l
                            .annotations
                            .iter()
                            .position(|f| f.path.as_path() == path)?;
                        Some(l.annotations.remove(index).for_measurement(measured))
                    });
                let file = match shared {
                    Some(file) => file,
                    None => annotations::File::open_alternate(
                        root,
                        &self.selection.platform,
                        firmware,
                        measured,
                    )?,
                };
                self.lib.annotations.push(file);
            }
        }
        Ok(())
    }

    /// The annotations file of the image shown (ps4-abi decision-29 §7: the selected firmware's), to edit.
    pub(crate) fn shown_annotations(&mut self) -> Result<&mut annotations::File, Refusal> {
        if self.annotations_root.is_none() {
            return refuse(NO_ANNOTATIONS);
        }
        let measured = self.shown_measured().map_err(Refusal)?;
        let index = self
            .lib
            .annotations
            .iter()
            .position(|f| f.is_for(measured))
            .ok_or_else(|| Refusal("no annotations file is open for the selected image".into()))?;
        self.lib.revision = next_revision();
        Ok(&mut self.lib.annotations[index])
    }

    pub(crate) fn shown_file(&self) -> Option<&annotations::File> {
        self.annotations_file(self.shown_measured().ok()?)
    }

    pub(crate) fn annotations_file(&self, measured: &Value) -> Option<&annotations::File> {
        self.lib.annotations_of(measured)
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
