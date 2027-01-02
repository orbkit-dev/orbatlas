// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: edits: functions.

use crate::*;
use atlas_format::measured::FunctionRecord as _;

pub(crate) struct TrialPoint {
    edits: Edits,
    revision: u64,
    across: Vec<((String, String), u64)>,
    others: Vec<(String, u64)>,
}

impl Session {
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

    /// The person's note on the function at `nid` (atlas-api's `Edit::Note`): the entry's `note`,
    /// its lines as typed, the trailing blanks dropped; an empty text takes it away. Nothing else
    /// of the entry changes: `ready`, `when` and `from` stay (a take writes no note, so the entry
    /// is still the copy it took). `Ok(true)` where a note was written. ⚠ Refused where the
    /// function has no entry yet, and where the note says that already.
    pub fn set_note(&mut self, nid: &str, text: &str) -> Result<bool, Refusal> {
        let note = text.trim_end().trim_start_matches(['\n', '\r']);
        let Some(i) = self.function_entry(nid) else {
            return refuse("name the function first: a note is written on its names entry");
        };
        let now = crate::notes::of(&self.lib.names["functions"][i]);
        if note.trim().is_empty() {
            if now.is_none() {
                return refuse("there is no note to take away");
            }
            self.function_mut(nid)?.remove("note");
            return Ok(false);
        }
        if now == Some(note) {
            return refuse("the note says that already");
        }
        self.function_mut(nid)?.insert("note".into(), json!(note));
        Ok(true)
    }

    /// Whether `name` is the function's at `nid`: the check [`Self::name_function`] makes, asked
    /// as the name is typed (ps4-abi ABI-136.8). A sentence naming the NID it hashes to, or the refusal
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
    /// taken back whole where a later step is refused (ps4-abi ABI-136.19).
    pub(crate) fn snapshot(&self) -> (Map<String, Value>, u64, bool) {
        (self.lib.names.clone(), self.lib.revision, self.lib.dirty)
    }

    /// The current library's edits whole, names and annotations, for [`Self::restore_edits`]: what
    /// an undo goes back to and a redo forward to (ATL-5.10b).
    pub fn edits(&self) -> Edits {
        Edits {
            library: self.library().to_string(),
            names: self.lib.names.clone(),
            annotations: self.annotation_documents.borrow().clone(),
            dirty: self.lib.dirty,
            across: self
                .across
                .iter()
                .filter(|((_, l), _)| l == self.library())
                .map(|((p, _), lib)| (p.clone(), lib.names.clone(), lib.dirty))
                .collect(),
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
        let documents = self.annotation_documents.borrow();
        let keys = documents
            .keys()
            .chain(edits.annotations.keys())
            .filter(|path| {
                documents.get(*path).map(|file| &file.doc)
                    != edits.annotations.get(*path).map(|file| &file.doc)
            })
            .cloned()
            .collect();
        drop(documents);
        *self.annotation_documents.get_mut() = edits.annotations;
        self.invalidate_annotations(&keys);
        self.lib.dirty = edits.dirty;
        self.lib.revision = next_revision();
        // ATL-73: the other platforms' files of this library as they were; one opened since is
        // as it is on disk.
        let library = self.library().to_string();
        for ((platform, l), lib) in self.across.iter_mut() {
            if *l != library {
                continue;
            }
            match edits.across.iter().find(|(p, _, _)| p == platform) {
                Some((_, names, dirty)) => {
                    lib.names = names.clone();
                    lib.dirty = *dirty;
                    lib.revision = next_revision();
                }
                None => lib.discard()?,
            }
        }
        Ok(())
    }

    /// The shared trial runner's snapshot: the current library's edits whole and every open
    /// platform copy's revision, put back by [`Self::back_to`] after an edit tried (ATL-55.4).
    pub(crate) fn trial_point(&self) -> TrialPoint {
        TrialPoint {
            edits: self.edits(),
            revision: self.lib.revision,
            others: self
                .others
                .borrow()
                .iter()
                .filter_map(|(name, lib)| lib.as_ref().ok().map(|lib| (name.clone(), lib.revision)))
                .collect(),
            across: self
                .across
                .iter()
                .map(|(key, lib)| (key.clone(), lib.revision))
                .collect(),
        }
    }

    /// The current library as [`Self::trial_point`] found it, its revision too: nothing of the
    /// trial is kept, saved or counted as unsaved, and what was read at that revision stays
    /// valid. Refused where another library is current.
    pub(crate) fn back_to(&mut self, point: TrialPoint) -> Result<(), String> {
        self.restore_edits(point.edits)?;
        self.lib.revision = point.revision;
        for (name, revision) in point.others {
            if let Some(Ok(lib)) = self.others.get_mut().get_mut(&name) {
                lib.revision = revision;
            }
        }
        for (key, revision) in point.across {
            if let Some(lib) = self.across.get_mut(&key) {
                lib.revision = revision;
            }
        }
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
    /// code and sentence (ps4-abi decision-35). A missing source is not refused here: it is what the next
    /// step asks for, and a save is refused without it.
    pub(crate) fn checked<R>(
        &mut self,
        edit: impl FnOnce(&mut Session) -> Result<R, Refusal>,
    ) -> Result<R, Refusal> {
        let (before, revision, dirty) = (self.lib.names.clone(), self.lib.revision, self.lib.dirty);
        let out = edit(self)?;
        let (mut had, now) =
            names::document_faults_changed(&before, &self.lib.names, &self.lib.measured);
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
    /// or a Sony string, and a name from memory is exactly what ps4-abi decision-18 refuses.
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

    /// Set the doc of the function at `nid`, or of its parameter `param` (ps4-abi decision-24): one line of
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

    /// Set what the manual page says of the function's return value (ps4-abi decision-33): one line, which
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

    /// One error of the function's manual page (ps4-abi decision-33), typed as `<code> <text>`: it replaces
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
                // decision-25: its name in Sony's image and its own sources stay with it.
                (Some(i), false) => list[i]["text"] = json!(text),
                (None, false) => list.push(json!({"code": code, "text": text})),
            }
            // A change asks the source again; a removal keeps it for the errors left (ps4-abi ABI-136.19).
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

    /// decision-25: the error code `value` the function at `nid` returns named `name` by Sony's
    /// image, or a person's reading where its table has no code (ATL-58), with `source` backing
    /// it, in place of a name it held. A code its
    /// errors list does not hold is added with `returned`, the source that ties it to the
    /// function; without one it is refused, as a code neither the measurement nor the person
    /// gives. Held to check's rules as every edit is. A `sony-name` source that names a model is
    /// held to the store's table here, name, enum and assembly, and refused where none is read.
    pub fn set_error_name(
        &mut self,
        nid: &str,
        value: u32,
        name: &str,
        source: Value,
        returned: Option<Value>,
    ) -> Result<(), Refusal> {
        let code = names::error_code(value);
        let selection = self.selection();
        if let Some(table) = self
            .error_tables()
            .get(&selection.platform, &selection.firmware)
        {
            if let Some(sony) = table.get(value) {
                if sony.name != name {
                    return refuse(format!(
                        "{code} is named {} in Sony's image; that is its only name (decision-25)",
                        sony.name
                    ));
                }
                if source["kind"] != names::SONY_NAME {
                    return refuse(format!(
                        "{code} is named {} in Sony's image: take its sony-name source",
                        sony.name
                    ));
                }
            }
        }
        // decision-25 amended 2026-12-31: what a model takes is read from the store now, and never
        // left to a later check.
        if let Some(sony) = names::SonyName::of_source(&source).filter(|s| s.model.is_some()) {
            use crate::error_names::{held, Unheld};
            let platform = &self.selection().platform;
            if let Err(why) = held(name, value, &sony, self.error_tables(), platform) {
                return refuse(match why {
                    Unheld::Refused(_, why) => why,
                    Unheld::NotVerified(why) => format!(
                        "a model takes a name of Sony's image only where the store shows it: {why}"
                    ),
                });
            }
        }
        self.checked(|s| {
            let entry = s.function_mut(nid)?;
            let mut list: Vec<Value> = entry
                .get("errors")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let at = list
                .iter()
                .position(|e| e["code"].as_str().and_then(names::error_value) == Some(value));
            let i = match (at, returned) {
                (Some(i), _) => i,
                (None, Some(returned)) => {
                    list.push(json!({"code": code, "sources": [returned]}));
                    list.len() - 1
                }
                (None, None) => {
                    return refuse(format!(
                        "{code} is not among its errors: list it first, or give `returned` with \
                         it, a reading of where the function returns it (decision-25)"
                    ))
                }
            };
            let Some(e) = list[i].as_object_mut() else {
                return refuse(format!("its error {code} is not an object"));
            };
            let mut sources: Vec<Value> = e
                .get("sources")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let backs_name = |s: &Value| {
                s["for"]
                    .as_array()
                    .is_some_and(|p| p.iter().any(|p| p == "name"))
            };
            if e.get("name").and_then(Value::as_str) == Some(name)
                && sources.iter().any(|s| backs_name(s) && *s == source)
            {
                return refuse(format!("{code} is named {name} already, by this source"));
            }
            sources.retain(|s| !backs_name(s));
            sources.push(source);
            e.insert("name".into(), json!(name));
            e.insert("sources".into(), Value::Array(sources));
            entry.insert("errors".into(), Value::Array(list));
            s.lib.touch();
            Ok(())
        })
    }

    /// Every function the headers declare, by name: every library of the catalog, as `check` reads
    /// them (`atlas_generate::manuals::declared_beside`), with `lib`'s names as edited in place of its
    /// file's; or `lib`'s alone without a catalog (ps4-abi decision-33).
    pub(crate) fn declared_functions_of(
        &self,
        lib: &Library,
    ) -> std::collections::BTreeSet<String> {
        let mut out: std::collections::BTreeSet<String> = (*self.beside_of(lib)).clone();
        out.extend(Self::declared_in(lib));
        out
    }

    /// Whether `name` is among [`Self::declared_functions_of`] `lib`, asked one name at a time:
    /// what every other library declares is read only for a name `lib` itself does not declare
    /// (ATL-99: a save of a library whose see_also names its own functions or FreeBSD's pages read
    /// every other library).
    pub(crate) fn declares_with_names<'a>(
        &'a self,
        lib: &'a Library,
        names: &'a Map<String, Value>,
    ) -> impl Fn(&str) -> bool + 'a {
        let own = Self::declared_in_names(lib, names);
        let beside = std::cell::OnceCell::new();
        move |name: &str| {
            own.contains(name) || beside.get_or_init(|| self.beside_of(lib)).contains(name)
        }
    }

    /// The functions `lib` itself declares, by name: its names as edited, and those the generator
    /// declares from the measurement alone (ATL-63: the library's names, whose shared prefix a
    /// name-start SEE ALSO must be longer than).
    fn declared_in(lib: &Library) -> std::collections::BTreeSet<String> {
        Self::declared_in_names(lib, &lib.names)
    }

    fn declared_in_names(
        lib: &Library,
        choices: &Map<String, Value>,
    ) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        let names: std::collections::BTreeMap<String, String> = lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        out.extend(
            atlas_generate::generate::measured_alone(&lib.measured, choices, &names)
                .into_iter()
                .map(|(name, _)| name),
        );
        out.extend(
            choices["functions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e["function"].as_str())
                .map(str::to_string),
        );
        out
    }

    /// What every library but `lib` declares (`atlas_generate::manuals::declared_beside`, which
    /// reads every other library's names file, measurement and corpora and ps4libdoc's names), read
    /// once for `lib` and again after a save (ATL-13). It reads the files on disk and leaves `lib`
    /// out, so an edit, which changes `lib` and writes nothing, cannot change it.
    fn beside_of(&self, lib: &Library) -> std::sync::Arc<std::collections::BTreeSet<String>> {
        let key = (lib.platform.clone(), lib.name().to_string());
        if let Some(d) = self.beside.borrow().get(&key) {
            return d.clone();
        }
        let mut read = std::collections::BTreeSet::new();
        if let (Some(catalog), Some(external)) = (&self.catalog, &self.external) {
            self.beside_read.set(self.beside_read.get() + 1);
            // ATL-73: another platform's file of the library, its own platform's libraries.
            let (names_dir, measured_dir) = if lib.platform == self.selection.platform {
                (catalog.names_dir.clone(), catalog.measured_dir.clone())
            } else if lib.platform == atlas_format::conventions::DEFAULT_PLATFORM {
                (catalog.base.1.clone(), catalog.base.0.join(&lib.platform))
            } else {
                (
                    catalog.base.1.join(&lib.platform),
                    catalog.base.0.join(&lib.platform),
                )
            };
            if let Ok(d) = atlas_generate::manuals::declared_beside(
                &names_dir,
                &measured_dir,
                external,
                Some(lib.name()),
            ) {
                read = d;
            }
        }
        let read = std::sync::Arc::new(read);
        self.beside.borrow_mut().insert(key, read.clone());
        read
    }

    /// What is read beside a library dropped where a library other than it is among `written`: a
    /// save of `written` changes what every other library reads beside it, and nothing it reads
    /// beside itself.
    pub fn forget_beside(&mut self, written: &[String]) {
        self.beside
            .get_mut()
            .retain(|(_, k), _| written.iter().all(|w| w == k));
    }

    /// As [`Self::declared_functions_of`] the current library.
    pub(crate) fn declared_functions(&self) -> std::collections::BTreeSet<String> {
        self.declared_functions_of(&self.lib)
    }

    /// Add `name(section)` to the function's `see_also`, or remove it where it is there already
    /// (ps4-abi decision-33). ⚠ It names a function the headers declare or a page in a pinned FreeBSD tree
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

    /// What `see_also` is offered for `nid`, each accepted only by a keypress (ps4-abi decision-33), as
    /// [`Self::see_also_why`] gives them without the callers.
    pub fn see_also_proposals(&self, nid: &str) -> Vec<String> {
        self.see_also_why(nid, None)
            .into_iter()
            .map(|p| p.page)
            .collect()
    }

    /// What `see_also` is offered for `nid`, each page with why it is proposed (ATL-59.17): the
    /// FreeBSD page matched, in its tree; the functions the library declares whose names share a
    /// start with this one's longer than the prefix the library's names share, to a word boundary
    /// (`atlas_choices::see_also::name_start_proposals`, ATL-63); then those it declares that a
    /// caller calls with it, from `shared` (the cross-references' choice,
    /// `crate::xrefs::Xrefs::shared_callers`, ATL-63), the narrowest shared caller named. None
    /// already listed or proposed, and never the function itself.
    pub fn see_also_why(
        &self,
        nid: &str,
        shared: Option<&[atlas_choices::see_also::callers::SharedCaller]>,
    ) -> Vec<atlas_api::SeeAlsoProposal> {
        use atlas_api::{SeeAlsoProposal, SeeAlsoWhy};
        use atlas_choices::see_also::{self, SECTION};
        let entry = self
            .function_entry(nid)
            .map(|i| &self.lib.names["functions"][i]);
        let own = self.function_name(nid).unwrap_or_default();
        let listed: Vec<&str> = entry
            .and_then(|e| e["see_also"].as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut out = Vec::new();
        // ps4-abi decision-40: the page matched to the function, a person's match first.
        if let Some(m) = self.freebsd_match(nid) {
            out.push(SeeAlsoProposal {
                page: m.reference(),
                why: SeeAlsoWhy::Matched {
                    tree: m.label.split(" @ ").next().unwrap_or(&m.label).to_string(),
                    by_person: m.by_person,
                },
            });
        }
        // The library's own declared names: the prefix is the one the whole library shares, which
        // what other libraries declare would dilute (ATL-63).
        let declared = Self::declared_in(&self.lib);
        let names: Vec<&str> = declared.iter().map(String::as_str).collect();
        out.extend(
            see_also::name_start_proposals(&own, &names, 8)
                .into_iter()
                .map(|(n, start)| SeeAlsoProposal {
                    page: format!("{n}({SECTION})"),
                    why: SeeAlsoWhy::NameStart { start },
                }),
        );
        // By NID, so a caller's breadth counts every function of the library, named or not; only
        // a declared one is a page.
        let by_caller: Vec<SeeAlsoProposal> = shared
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let name = self.function_name(&p.function)?;
                let page = format!("{name}({SECTION})");
                (declared.contains(&name) && !out.iter().any(|o| o.page == page)).then_some(
                    SeeAlsoProposal {
                        page,
                        why: SeeAlsoWhy::Caller {
                            caller: p.caller.clone(),
                        },
                    },
                )
            })
            .take(8)
            .collect();
        out.extend(by_caller);
        out.retain(|p| !listed.contains(&p.page.as_str()));
        out
    }

    /// Function `nid`'s name: names/'s, else the one a list of known names gives.
    pub(crate) fn function_name(&self, nid: &str) -> Option<String> {
        self.function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["function"].as_str())
            .map(str::to_string)
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.clone()))
    }

    /// The console runs of the library's platform recorded in hardware/ beside names/
    /// ([`atlas_format::runs::run_ids`]), by id, oldest first: the sources a doc is expected to cite
    /// (ps4-abi decision-24).
    pub fn console_runs(&self) -> Vec<String> {
        atlas_format::runs::run_ids(&self.hardware_dir(), &self.lib.platform)
    }

    /// hardware/ beside names/, of every platform: a PS5 library's names are in names/ps5/.
    pub(crate) fn hardware_dir(&self) -> PathBuf {
        let path = self.lib.path.as_path();
        let dir = path.parent().unwrap_or(Path::new(""));
        let names = match dir.file_name().and_then(|n| n.to_str()) {
            Some(p) if p == self.lib.platform => dir.parent().unwrap_or(dir),
            _ => dir,
        };
        names.parent().unwrap_or(Path::new("")).join("hardware")
    }

    /// Every tag of every console run that called `nid`, oldest run first, with the lines it logged
    /// (ps4-abi decision-26): matched by the name the record gives hashing to the NID.
    pub fn runs_calling(&self, nid: &str) -> Vec<&atlas_format::runs::RunCall> {
        self.runs
            .get_or_init(|| atlas_format::runs::run_calls(&self.hardware_dir(), &self.lib.platform))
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
    pub(crate) fn freebsd_citation(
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

    pub(crate) fn function_mut(&mut self, nid: &str) -> Result<&mut Map<String, Value>, Refusal> {
        let Some(i) = self.function_entry(nid) else {
            return refuse("name the function first: every other choice hangs on its name");
        };
        match self.list_mut("functions")?.get_mut(i) {
            Some(Value::Object(entry)) => Ok(entry),
            _ => refuse("that entry is not an object"),
        }
    }

    /// The integer arity a person chooses for the function at `nid` (ps4-abi decision-39), typed as a
    /// number; empty text removes it and its source. ⚠ Refused outside what is measured, by the
    /// range `ps4-abi check` holds it to ([`names::arity_choices`]): a bound believed wrong is a
    /// measurement to fix. A value typed anew drops the old one's source. `Ok(true)` when one was set.
    pub fn set_arity(&mut self, nid: &str, text: &str) -> Result<bool, Refusal> {
        let text = text.trim();
        let record = self.lib.measured["functions"][nid].clone();
        let entry = self.function_mut(nid)?;
        if text.is_empty() {
            entry.remove("arity");
            // ATL-76: the empty list a 0 chosen wrote goes with it, unless the measurement says 0.
            let empty = entry
                .get("params")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty);
            if empty && !names::measured_none(&record) {
                entry.remove("params");
            }
            self.lib.touch();
            return Ok(false);
        }
        let Ok(n) = text.parse::<u64>() else {
            return refuse(format!(
                "{text:?} is not a number of integer arguments: type one of {}",
                arity_offer(&record)
            ));
        };
        // The rule check holds the entry to, before anything is written: the mark would stay.
        if entry.get("variadic") == Some(&Value::Bool(true)) {
            return refuse(format!(
                "the entry declares it variadic: {}",
                names::ARITY_OF_A_VARIADIC
            ));
        }
        if !record.is_object() {
            return refuse(
                "nothing measured this function, so nothing bounds an arity chosen for it \
                 (decision-39)",
            );
        }
        if !names::arity_choices(&record).contains(&n) {
            return refuse(format!(
                "{n} lies outside what is measured, {}{}: choose one of {}. A bound believed wrong \
                 is a measurement to fix, not a choice to override (decision-39)",
                names::bounds_phrase_for(n, &record),
                names::past_the_stack(n, &record),
                arity_offer(&record)
            ));
        }
        // ATL-78: 0 chosen says no argument of any kind (decision-15 amended), which a float or
        // stack argument the function was seen using contradicts.
        if let Some(seen) = (n == 0).then(|| names::arguments_seen(&record)).flatten() {
            return refuse(format!(
                "0 arguments contradicts {seen}: the function was seen using it, so it takes an \
                 argument. A floor believed wrong is a measurement to fix, not a choice to \
                 override (decision-15)"
            ));
        }
        entry.insert("arity".into(), json!({ "value": n }));
        // ATL-76: 0 chosen is no argument, declared `(void)` with the arity's source; another
        // count takes back the empty list a 0 chosen wrote, unless the measurement says 0.
        let measured_none = names::measured_none(&record);
        match entry.get("params").and_then(Value::as_array) {
            None if n == 0 => {
                entry.insert("params".into(), json!([]));
            }
            Some(list) if list.is_empty() && n != 0 && !measured_none => {
                entry.remove("params");
            }
            _ => {}
        }
        self.lib.touch();
        Ok(true)
    }

    /// The function at `nid` declared variadic (`set`): `variadic: true`, the ellipsis after the
    /// parameters its entry lists. Cleared, the mark and its source go. ⚠ Refused unless it is
    /// measured variadic, by check's rule ([`names::variadic_refusal`]). A chosen arity and the empty list of `(void)` go with it: each
    /// is a fixed list, and check refuses either beside it. A source given with it replaces the
    /// one before ([`Self::set_source`]).
    pub fn set_variadic(&mut self, nid: &str, set: bool) -> Result<(), Refusal> {
        if !set {
            let entry = self.function_mut(nid)?;
            entry.remove("variadic");
            unsource(entry, &[json!("variadic")]);
            self.lib.touch();
            return Ok(());
        }
        let record = &self.lib.measured["functions"][nid];
        if !record.is_object() {
            return refuse("nothing measured this function, so nothing says it is variadic");
        }
        if let Some((_, why)) = names::variadic_refusal(&record.function()) {
            return refuse(why);
        }
        let entry = self.function_mut(nid)?;
        entry.remove("arity");
        if entry
            .get("params")
            .and_then(Value::as_array)
            .is_some_and(Vec::is_empty)
        {
            entry.remove("params");
        }
        entry.insert("variadic".into(), json!(true));
        self.lib.touch();
        Ok(())
    }

    /// Whether the entry of `nid` has the variadic mark.
    pub(crate) fn declares_variadic(&self, nid: &str) -> bool {
        self.function_entry(nid)
            .is_some_and(|i| self.lib.names["functions"][i]["variadic"] == true)
    }

    /// Why a source backs no variadic mark of `nid`, whose entry has none: check's words where it
    /// may have none, else the edit that sets it.
    pub(crate) fn not_declared_variadic(&self, nid: &str) -> &'static str {
        names::variadic_refusal(&self.lib.measured["functions"][nid].function()).map_or(
            "the entry does not declare it variadic yet: the edit `variadic` does, with its own \
             source, and in one batch it is listed before an edit whose source backs it too",
            |(_, why)| why,
        )
    }

    /// The parameters the entry of `nid` writes before its ellipsis, where it is variadic
    /// ([`names::fixed_before_ellipsis`]).
    pub fn fixed_before_ellipsis(&self, nid: &str) -> Option<u64> {
        let entry = &self.lib.names["functions"][self.function_entry(nid)?];
        names::fixed_before_ellipsis(entry, &self.lib.measured["functions"][nid])
    }

    /// ATL-76: whether the count of arguments of `nid` is settled at 0: measured exactly 0 of
    /// every kind (the integer, float and stack ceilings 0, [`names::measured_none`]), or 0 chosen
    /// within the bounds with its source ([`Self::settled_arity`]). What `(void)` rests on. An
    /// integer count measured 0 beside a float or stack count left open is the person's to
    /// choose (ATL-78 follow-up).
    pub fn settled_at_none(&self, nid: &str) -> bool {
        let record = &self.lib.measured["functions"][nid];
        record.is_object() && (names::measured_none(record) || self.settled_arity(nid) == Some(0))
    }

    /// ATL-76: the function at `nid` takes no argument, declared `(void)`: `params: []` written.
    /// Its source is what settles the count at 0 ([`Self::settled_at_none`]): the measured floor
    /// and ceiling, or the chosen arity's own sources; the list carries none of its own. ⚠ Refused
    /// where the count is not settled at 0 (a floor above 0 among them), and where the entry lists
    /// parameters or is declared `(void)` already.
    pub fn declare_no_arguments(&mut self, nid: &str) -> Result<(), Refusal> {
        let record = &self.lib.measured["functions"][nid];
        if !record.is_object() {
            return refuse("nothing measured this function, so nothing backs `(void)`");
        }
        if let Some(seen) = names::arguments_seen(record) {
            return refuse(format!(
                "`(void)` claims no argument, which {seen} contradicts: the function was seen \
                 using it (decision-15)"
            ));
        }
        if !self.settled_at_none(nid) {
            return refuse(format!(
                "the count of arguments is not settled at 0, {}: `(void)` claims none, which \
                 only a measured count of 0 of every kind, or 0 chosen within the bounds with its \
                 source, backs",
                names::bounds_phrase(record)
            ));
        }
        let entry = self.function_mut(nid)?;
        if entry.get("variadic") == Some(&Value::Bool(true)) {
            return refuse("the entry declares it variadic, and `(void)` claims no argument");
        }
        match entry.get("params").and_then(Value::as_array).map(Vec::len) {
            Some(0) => refuse("declared (void) already"),
            Some(n) => refuse(format!(
                "the entry lists {n} parameter(s): take them away first, and the last taken \
                 leaves it declared (void)"
            )),
            None => {
                entry.insert("params".into(), json!([]));
                Ok(())
            }
        }
    }

    /// The count of arguments a person settled for `nid` with a source, within the measured
    /// bounds (`names::settled_arity`, check's rule), where one is.
    pub fn settled_arity(&self, nid: &str) -> Option<u64> {
        let record = &self.lib.measured["functions"][nid];
        let entry = self
            .function_entry(nid)
            .map(|i| &self.lib.names["functions"][i])?;
        names::settled_arity(entry, record)
    }

    /// What the arity step offers for the function at `nid` (ps4-abi decision-39): the values within the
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
            table: names::table_floor(&record.function()),
            stack: (*names::arity_choices(record).end() > names::MAX_INTEGER_ARITY)
                .then(|| names::stack_basis(record)),
            exact: atlas_generate::generate::exact_integer_arity(record).ok(),
            variadic: names::variadic_refusal(&record.function()).is_none(),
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
    /// refused, never written as a key names/ does not have (ps4-abi ABI-136.6).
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
            // Unnamed: a name needs a source, and a new parameter has none yet (ps4-abi decision-18).
            list.push(json!({"type": "void *"}));
        }
        Ok(())
    }

    /// The integer argument each row of `nid`'s parameters is: the names entry's in order
    /// ([`names::argument_numbers`]), then the arguments it does not declare below the floor a
    /// choice is held to ([`names::floor_of`]), or below the count a person chose, which may lie on
    /// the stack past it. A variadic function's are those declared: its floor counts the register
    /// save area too.
    pub fn arguments_of(&self, nid: &str) -> Vec<Option<usize>> {
        let record = &self.lib.measured["functions"][nid];
        let floor = names::floor_of(&record.function(), "arity").unwrap_or(0);
        // A count outside the bounds is refused by the check, and adds no row here.
        let chosen = self
            .function_entry(nid)
            .and_then(|i| names::chosen_arity(&self.lib.names["functions"][i]))
            .filter(|n| record.is_object() && names::arity_choices(record).contains(n))
            .unwrap_or(0);
        let mut out = names::argument_numbers(self.params_of(nid), &self.sizes());
        if self.fixed_before_ellipsis(nid).is_some() {
            return out;
        }
        let declared = out.iter().flatten().count();
        out.extend((declared..floor.max(chosen) as usize).map(Some));
        out
    }

    /// The names entry's parameters of `nid`, none where it has no entry or no list.
    fn params_of(&self, nid: &str) -> &[Value] {
        self.function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["params"].as_array())
            .map_or(&[], Vec::as_slice)
    }

    fn sizes(&self) -> atlas_shared::types::Sizes {
        names::structure_sizes(&self.lib.names, &self.lib.measured)
    }

    /// The place in the parameter list of `nid` of integer argument `argument`, what an edit names
    /// ([`names::place_of_argument`]).
    pub fn place_of(&self, nid: &str, argument: usize) -> usize {
        names::place_of_argument(self.params_of(nid), argument, &self.sizes())
    }

    /// The integer argument the parameter at `place` of `nid` is ([`names::argument_at_place`]).
    pub fn argument_at(&self, nid: &str, place: usize) -> Option<usize> {
        names::argument_at_place(self.params_of(nid), place, &self.sizes())
    }

    /// How many unnamed parameters must be added for the names entry of `nid` to hold parameter
    /// `i` (ATL-37): 0 where it holds it already. ⚠ Refused where the function has no names entry,
    /// where the list holds a parameter not passed in its own integer register (position `i` then
    /// is not list index `i`), and where `i` lies past what is measured: past the integer ceiling
    /// ([`names::arity_choices`]), or past the arity a person chose. What a Take is offered on, and
    /// what [`Self::params_up_to`] adds.
    pub fn params_missing(&self, nid: &str, i: usize) -> Result<usize, Refusal> {
        self.params_missing_as(nid, i, None)
    }

    /// `i` is a place in the list. Without a type the list is added to only where no float or
    /// unplaced type is in it, so there it is the argument's number too.
    /// Gaps still start as unnamed pointers; the final slot is bounded in its own ABI class.
    fn params_missing_as(&self, nid: &str, i: usize, ty: Option<&str>) -> Result<usize, Refusal> {
        let Some(at) = self.function_entry(nid) else {
            return refuse("name the function first: every other choice hangs on its name");
        };
        let entry = &self.lib.names["functions"][at];
        let params: &[Value] = entry["params"].as_array().map_or(&[], Vec::as_slice);
        if i < params.len() {
            return Ok(0);
        }
        let sizes = names::structure_sizes(&self.lib.names, &self.lib.measured);
        let positions = names::integer_positions(params, &sizes);
        if let Some(k) = (0..params.len()).find(|&k| ty.is_none() && positions[k] != Some(k as u64))
        {
            return refuse(format!(
                "parameter {k} is not passed in integer register {k}, so arg {i} has no place \
                 in the list to add up to: add it by hand"
            ));
        }
        let record = &self.lib.measured["functions"][nid];
        if !record.is_object() {
            return refuse(format!(
                "nothing measured this function, so nothing bounds an arg {i} (decision-39)"
            ));
        }
        // A typed edit can append after floats, which take no integer position. Use check's
        // classification and upper-bound diagnostics on the proposed list, allowing a partial
        // list below the floors while the remaining edits are assembled.
        if let Some(ty) = ty {
            let missing = i - params.len();
            let mut integers = missing as u64;
            for spelling in params
                .iter()
                .map(|p| p["type"].as_str().unwrap_or(""))
                .chain(std::iter::once(ty))
            {
                match names::passing(spelling, &sizes) {
                    Some(names::Passing::Integer) => integers = integers.saturating_add(1),
                    Some(names::Passing::Vector) => {}
                    _ => return refuse(format!("cannot place parameter type {spelling:?}")),
                }
            }
            if integers > *names::arity_choices(record).end() {
                return refuse("parameters lie past what is measured: no parameter to add there");
            }
            if let Some(n) = names::chosen_arity(entry).filter(|n| *n == 0 || integers > *n) {
                return refuse(format!("the arity chosen is {n}: change the arity first"));
            }
            // Bound the allocation before building the trial list, including a malicious index.
            // Existing floats cannot exceed the list already held; gaps are integer pointers.
            let mut proposed = params.to_vec();
            proposed.extend((0..missing).map(|_| json!({"type": "void *"})));
            proposed.push(json!({"type": ty}));
            if let Some((code, why)) = names::not_exact(&proposed, None, record, &sizes)
                .into_iter()
                .find(|(code, _)| {
                    matches!(
                        *code,
                        "more-than-the-ceiling"
                            | "more-floats-than-the-ceiling"
                            | "more-stack-than-the-ceiling"
                    )
                })
            {
                return refuse(format!("{code}: {why}"));
            }
            return Ok(missing + 1);
        }
        let ceiling = *names::arity_choices(record).end();
        if i as u64 >= ceiling {
            return refuse(format!(
                "arg {i} lies past what is measured, {}{}: no parameter to add there",
                names::bounds_phrase_for(i as u64 + 1, record),
                names::past_the_stack(i as u64 + 1, record)
            ));
        }
        if let Some(n) = names::chosen_arity(entry).filter(|n| i as u64 >= *n) {
            return refuse(format!(
                "the arity chosen is {n}, which has no arg {i}: change the arity first"
            ));
        }
        Ok(i + 1 - params.len())
    }

    /// Unnamed parameters added to the names entry of `nid` until it holds parameter `i`, as
    /// [`Self::params_missing`] allows for a Take, or in `ty`'s ABI class for a typed list edit:
    /// each one as [`Self::add_param`] adds it (ATL-37).
    pub(crate) fn params_up_to(
        &mut self,
        nid: &str,
        i: usize,
        ty: Option<&str>,
    ) -> Result<(), Refusal> {
        for _ in 0..self.params_missing_as(nid, i, ty)? {
            self.add_param(nid)?;
        }
        Ok(())
    }

    /// Parameter `i` taken away. The last taken leaves no list, which claims nothing, unless the
    /// count is settled at 0 ([`Self::settled_at_none`]): then `params: []`, `(void)` (ATL-76).
    pub fn remove_param(&mut self, nid: &str, i: usize) -> Result<(), Refusal> {
        let none = self.settled_at_none(nid);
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
            if list.is_empty() && !none {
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
        self.params_up_to(nid, i, (part == Part::Type).then_some(text.trim()))?;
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
}

impl Session {
    /// ATL-70: after an edit that is no take, an entry recorded as taken whose taken parts it
    /// changed is this platform's own ([`crate::take::settle`]); `before` the names before it.
    pub fn settle_takes(&mut self, before: &Map<String, Value>) {
        if crate::take::settle(before, &mut self.lib.names) {
            self.lib.touch();
        }
    }

    /// The exact state a take produces, shared by its reading trial and checked application.
    pub(crate) fn write_take(
        &mut self,
        nid: &str,
        offer: &crate::take::Offer,
    ) -> Result<(), Refusal> {
        let mut entry = offer.entry.clone();
        match self.function_entry(nid) {
            Some(i) => {
                let list = self.list_mut("functions")?;
                if let Some(Value::Object(here)) = list.get(i) {
                    for key in ["note", "when"] {
                        if let Some(v) = here.get(key) {
                            entry.insert(key.into(), v.clone());
                        }
                    }
                }
                list[i] = Value::Object(entry);
            }
            None => self.list_mut("functions")?.push(Value::Object(entry)),
        }
        // ATL-70: taken again, the structures the last take wrote are written as they are there now.
        let from = offer.entry.get("from").cloned();
        let of_last = |s: &Value| {
            s.get("from") == from.as_ref()
                && s.get("when").is_none()
                && names::bound_keys(s)
                    .iter()
                    .any(|k| k.split(':').nth(1) == Some(nid))
        };
        if !offer.structures.is_empty() || self.list("structures").iter().any(of_last) {
            let structures = self.list_mut("structures")?;
            for (index, variant) in &offer.identity_updates {
                let Some(entry) = structures.get_mut(*index) else {
                    return refuse("the structure document changed since this take was offered");
                };
                *entry = variant.clone();
            }
            structures.retain(|s| !of_last(s));
            for s in &offer.structures {
                let mut entry = Value::Object(s.clone());
                // The source ID names the same logical structure in every variant and copy.
                // Replacing an existing copy never allocates around its own ID.
                if let Some(id) = entry.get("id") {
                    structures.retain(|old| {
                        old.get("id") != Some(id)
                            || !atlas_choices::structure_id::same_applicability(old, &entry)
                    });
                }
                atlas_choices::structure_id::assign(structures, &mut entry);
                structures.push(entry);
            }
        }
        self.lib.touch();
        Ok(())
    }

    /// ATL-66.7 (decision-20): `offer`, the other platform's entry of the function at `nid`
    /// ([`crate::take::offer`]), written as this platform's entry, this entry's note and versions
    /// kept, and the structures taken with it added. ⚠ Taken back and refused where check, over
    /// this platform's measurement, finds a contradiction in what was taken that it did not find
    /// before: a measurement refuses a take as it refuses any choice. The refusal is check's code
    /// and sentence; the caller names the measurement.
    pub fn take_entry(&mut self, nid: &str, offer: &crate::take::Offer) -> Result<(), Refusal> {
        let name = offer.entry["function"]
            .as_str()
            .ok_or_else(|| Refusal("the entry taken has no name".into()))?
            .to_string();
        let mut prefixes = vec![format!("functions.{name}")];
        prefixes.extend(
            offer
                .structures
                .iter()
                .filter_map(|s| s["structure"].as_str())
                .map(|s| format!("structures.{s}")),
        );
        let under = |f: &Fault| prefixes.iter().any(|p| names::is_under(&f.at, p));
        // ATL-73: the save's own check (check, the see_also, the pages carried), so a take is
        // refused when it is made, never when its file is saved.
        let mut had: Vec<Fault> = self
            .save_check()?
            .into_iter()
            .filter(|f| under(f))
            .collect();
        let before = self.snapshot();
        if let Err(r) = self.write_take(nid, offer) {
            self.restore(before);
            return Err(r);
        }
        let now = match self.save_check() {
            Ok(f) => f,
            Err(r) => {
                self.restore(before);
                return Err(r);
            }
        };
        let new = now.into_iter().filter(|f| under(f)).find(|f| {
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
            self.restore(before);
            return refuse(format!("{}: {}", f.code, f.message));
        }
        Ok(())
    }
}

/// ATL-73 (decision-20): what a take is held to, the save's own check.
impl Session {
    /// What a save of the current library holds it to ([`Self::faults_of`]): check, and the
    /// `see_also` and the pages carried where the file has them; refused where they cannot be
    /// checked, as the save refuses it.
    pub(crate) fn save_check(&self) -> Result<Vec<Fault>, Refusal> {
        self.faults_of(&self.lib).map_err(Refusal)
    }

    /// Each `see_also` of `entry` naming neither a function this library's platform declares nor
    /// a page in a pinned FreeBSD tree, as `(page, name)`, by the save's own rule
    /// (`atlas_choices::see_also::see_also_fault`): what a take of `entry` into this library
    /// waits on. None where FreeBSD's descriptions are not loaded: the take's check says so.
    pub(crate) fn see_also_needs(&self, entry: &Map<String, Value>) -> Vec<(String, String)> {
        let Some(list) = entry.get("see_also").and_then(Value::as_array) else {
            return Vec::new();
        };
        let Ok(docs) = self.docs.as_ref() else {
            return Vec::new();
        };
        let declared = self.declared_functions_of(&self.lib);
        list.iter()
            .filter_map(Value::as_str)
            .filter_map(|s| {
                let (name, section) = atlas_external::page_ref(s)?;
                atlas_choices::see_also::see_also_fault(
                    name,
                    section,
                    &|n| declared.contains(n),
                    &|n, s| docs.has_page(n, s),
                )
                .map(|_| (s.to_string(), name.to_string()))
            })
            .collect()
    }
}

#[cfg(test)]
mod trials {
    use super::*;
    use crate::workbench::Workbench;
    use std::sync::Arc;

    #[test]
    fn annotation_restore_invalidates_changed_keys_with_unchanged_document_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let measurement = |library: &str| {
            json!({
                "library": library, "functions": {},
                "image": {"name": format!("{library}.sprx"), "source_path": format!("/synthetic/{library}.sprx"),
                    "sha256": "a".repeat(64), "firmware": "11.00", "platform": "ps4"}
            })
        };
        let mut session = Session::from_parts(
            NamesPath::new(root.join("names/libA.yaml")).unwrap(),
            measurement("libA"),
            None,
        )
        .unwrap()
        .with_other(Map::new(), measurement("libB"))
        .unwrap()
        .with_other(Map::new(), measurement("libC"))
        .unwrap()
        .with_annotations(&root.join("annotations"))
        .unwrap();
        let revisions = |session: &Session| {
            session
                .others
                .borrow()
                .iter()
                .map(|(name, lib)| (name.clone(), lib.as_ref().unwrap().revision))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        let before = session.edits();
        let original = revisions(&session);
        session.restore_edits(before.clone()).unwrap();
        assert_eq!(
            revisions(&session),
            original,
            "unchanged documents keep their cached answers"
        );
        let path = root.join("annotations/ps4/11.00/libB.yaml");
        let file = session
            .annotation_documents
            .get_mut()
            .get_mut(&path)
            .unwrap();
        file.doc.insert(
            "functions".into(),
            json!([{"address":"0x100", "name":"worker"}]),
        );
        file.dirty = true;
        session.restore_edits(before).unwrap();
        let restored = revisions(&session);
        assert_ne!(
            restored["libB"], original["libB"],
            "the changed document invalidates its reader"
        );
        assert_eq!(
            restored["libC"], original["libC"],
            "another document stays cached"
        );
        assert!(!session.annotation_documents.borrow()[&path]
            .doc
            .contains_key("functions"));
    }

    /// A warmed other-platform answer survives successful and refused trials. Control: an
    /// ordinary restore assigns a fresh revision and invalidates that same cached answer.
    #[test]
    fn other_platform_answers_survive_trials() {
        let make = |platform: &str| {
            Session::from_parts(
                NamesPath::new(if platform == "ps4" {
                    "/tmp/atlas-trial/names/libX.yaml"
                } else {
                    "/tmp/atlas-trial/names/ps5/libX.yaml"
                })
                .unwrap(),
                json!({"library": "libX", "functions": {}}),
                None,
            )
            .unwrap()
        };
        for refused in [false, true] {
            let mut session = make("ps4");
            let key = ("ps5".to_string(), "libX".to_string());
            session.across.insert(key.clone(), make("ps5").lib);
            let mut wb = Workbench::new(session);
            let swap = |wb: &mut Workbench| {
                let other = wb.session.across.get_mut(&key).unwrap();
                std::mem::swap(&mut wb.session.lib, other);
            };
            swap(&mut wb);
            let warm = wb.faults();
            let revision = wb.session.revision();
            swap(&mut wb);
            let result = Workbench::trial(
                &mut wb,
                |wb| Ok(wb.session.trial_point()),
                |_| {
                    if refused {
                        Err("refused".to_string())
                    } else {
                        Ok(())
                    }
                },
                |_| Ok(()),
                |wb, point| wb.session.back_to(point),
            );
            assert_eq!(result.is_err(), refused);
            swap(&mut wb);
            assert_eq!(wb.session.revision(), revision);
            assert!(Arc::ptr_eq(&warm, &wb.faults()), "warm answer invalidated");
            swap(&mut wb);
            let edits = wb.session.edits();
            wb.session.restore_edits(edits).unwrap();
            swap(&mut wb);
            assert_ne!(wb.session.revision(), revision);
            assert!(!Arc::ptr_eq(&warm, &wb.faults()), "control stayed cached");
        }
    }
}

#[cfg(test)]
mod taken_structure_identity_tests {
    use super::*;

    #[test]
    fn retake_preserves_original_id_with_replaced_id_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let nid = atlas_shared::nid("synthetic");
        let measured = json!({"library":"libSynthetic", "image":{"firmware":"1.00"}, "functions":{},"structures":{}});
        let mut source = json!({"functions":[{"function":"synthetic","returns":"int32_t"}],
            "structures":[{"id":"str_ad2b36e95721a44bc0f6af73cec83d292f57faf05daf64c9d6b639d2655a3974", "structure":"S","measured":format!("libSynthetic:{nid}:arg0"),
                "fields":[{"offset":0,"name":"old","type":"int32_t"}]}]
        })
        .as_object()
        .unwrap()
        .clone();
        let initial = crate::take::offer(&nid, "ps4", &source, &measured, None, &[]).unwrap();
        let mut target = json!({"schema":names::SCHEMA,"library":"libSynthetic", "functions":[initial.entry], "structures":initial.structures});
        let original = target["structures"].as_array().unwrap().clone();
        let expected = original[0]["id"].clone();
        source["structures"][0]["fields"][0]["name"] = json!("corrected");
        let text = names::write(target.as_object().unwrap(), "");
        let mut session = Session::from_parts(
            NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
            measured.clone(),
            Some(&text),
        )
        .unwrap();
        let plan = crate::take::offer(
            &nid,
            "ps4",
            &source,
            &measured,
            Some(&target["functions"][0]),
            session.list("structures"),
        )
        .unwrap();
        assert_eq!(plan.there.here, atlas_api::HereHolds::Changed);
        assert_eq!(plan.structures[0]["id"], expected);
        session.write_take(&nid, &plan).unwrap();
        assert_eq!(session.list("structures")[0]["id"], expected);
        let after = crate::take::offer(
            &nid,
            "ps4",
            &source,
            &measured,
            Some(&session.names()["functions"][0]),
            session.list("structures"),
        )
        .unwrap();
        assert_eq!(after.there.here, atlas_api::HereHolds::Taken);
        assert!(atlas_choices::structure_id::same_entry(
            &original[0],
            &session.list("structures")[0],
            false,
            &original
        ));
        // Control: replacing the ID disconnects the local committed entry.
        target["structures"][0]["fields"][0]["name"] = json!("corrected");
        target["structures"][0]["id"] = json!(format!("str_{}", "b".repeat(64)));
        assert!(!atlas_choices::structure_id::same_entry(
            &original[0],
            &target["structures"][0],
            false,
            &original
        ));
    }

    #[test]
    fn repeated_take_keeps_id_when_source_name_and_layout_change_with_collision_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let function = "synthetic_take";
        let nid = atlas_shared::nid(function);
        let measured = json!({"library":"libSynthetic", "functions":{}, "structures":{}});
        let id = format!("str_{}", "a".repeat(64));
        let mut source = json!({"functions":[{"function":function,"returns":"int32_t"}],
            "structures":[{"structure":"Before", "id":id, "measured":format!("libSynthetic:{nid}:arg0"), "opaque":true}]})
            .as_object().unwrap().clone();
        let mut session = Session::from_parts(
            NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
            measured.clone(),
            None,
        )
        .unwrap();
        let apply = |session: &mut Session, doc: &Map<String, Value>| {
            let offer = crate::take::offer(
                &nid,
                "ps4",
                doc,
                &measured,
                None,
                session.list("structures"),
            )
            .unwrap();
            session.write_take(&nid, &offer).unwrap();
        };
        apply(&mut session, &source);
        assert_eq!(session.list("structures")[0]["id"], id);
        source["structures"][0]["structure"] = json!("After");
        source["structures"][0]["measured"] = json!(format!("libSynthetic:{nid}:arg1"));
        apply(&mut session, &source);
        assert_eq!(session.list("structures").len(), 1);
        assert_eq!(session.list("structures")[0]["id"], id);
        assert_eq!(session.list("structures")[0]["structure"], "After");
        // A pre-existing target copy with the source ID is the same logical structure.
        session.lib.names.insert(
            "structures".into(),
            json!([
                {"structure":"After", "id":id, "opaque":true}
            ]),
        );
        apply(&mut session, &source);
        assert_eq!(session.list("structures").len(), 1);
        assert_eq!(session.list("structures")[0]["id"], id);
        source["structures"][0]["structure"] = json!("Third");
        source["structures"][0]["measured"] = json!(format!("libSynthetic:{nid}:arg2"));
        apply(&mut session, &source);
        assert_eq!(session.list("structures").len(), 1);
        assert_eq!(session.list("structures")[0]["id"], id);
        // Taking a default again preserves a distinct applicability of the same logical ID.
        let mut variant = session.list("structures")[0].clone();
        variant["when"] = json!({"firmware":["1.00"]});
        variant["structure"] = json!("FirmwareType");
        variant["measured"] = json!(format!("libSynthetic:{nid}:arg3"));
        session
            .list_mut("structures")
            .unwrap()
            .push(variant.clone());
        // The target default may have been renamed and relaid out too: the ID asserts identity.
        session.lib.names["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("from");
        session.lib.names["structures"][0]["structure"] = json!("LocalSpelling");
        session.lib.names["structures"][0]["measured"] = json!("local-layout");
        apply(&mut session, &source);
        assert_eq!(session.list("structures").len(), 2);
        assert!(session.list("structures").contains(&variant));
        let offer = crate::take::offer(
            &nid,
            "ps4",
            &source,
            &measured,
            Some(&session.names()["functions"][0]),
            session.list("structures"),
        )
        .unwrap();
        assert_eq!(offer.there.here, atlas_api::HereHolds::Taken);
        // Control: without shared identity a separately allocated copy duplicates the target.
        session.lib.names.insert(
            "structures".into(),
            json!([
                {"structure":"Before", "id":id, "opaque":true}
            ]),
        );
        source["structures"][0]["id"] = json!(format!("str_{}", "b".repeat(64)));
        apply(&mut session, &source);
        assert_eq!(session.list("structures").len(), 2);
        assert!(atlas_choices::structure_id::check(session.names()).is_empty());
    }

    #[test]
    fn retake_reassociates_retained_firmware_and_sdk_variants_with_missing_update_control() {
        struct NoHeaders;
        impl names::HeaderMembers for NoHeaders {
            fn member(&self, _: &str, _: &str) -> Result<names::HeaderMember, String> {
                Err("no header in this synthetic fixture".into())
            }
        }
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let nid = atlas_shared::nid("synthetic_variants");
        let measured = json!({"library":"libSynthetic", "image":{"firmware":"1.00"}, "functions":{},"structures":{}});
        let mut source = json!({"schema":names::SCHEMA,"library":"libSynthetic",
            "functions":[{"function":"synthetic_variants","returns":"int32_t"}],
            "structures":[{"id":"str_ad2b36e95721a44bc0f6af73cec83d292f57faf05daf64c9d6b639d2655a3974", "structure":"S","opaque":true,"measured":format!("libSynthetic:{nid}:arg0")}]})
            .as_object().unwrap().clone();
        let first = crate::take::offer(&nid, "ps4", &source, &measured, None, &[]).unwrap();
        let target = json!({"schema":names::SCHEMA,"library":"libSynthetic", "functions":[first.entry], "structures":first.structures});
        source["structures"][0]["id"] = json!(format!("str_{}", "b".repeat(64)));
        for when in [
            json!({"firmware":["2.00"]}),
            json!({"sdk":{"from":"0x01000000","below":null}}),
        ] {
            {
                let mut target = target.clone();
                let mut variant = target["structures"][0].clone();
                variant["when"] = when.clone();
                target["structures"]
                    .as_array_mut()
                    .unwrap()
                    .push(variant.clone());
                let plan = crate::take::offer(
                    &nid,
                    "ps4",
                    &source,
                    &measured,
                    Some(&target["functions"][0]),
                    target["structures"].as_array().unwrap(),
                )
                .unwrap();
                for preserve in [true, false] {
                    let mut plan = plan.clone();
                    if !preserve {
                        plan.identity_updates.clear();
                    }
                    let text = names::write(target.as_object().unwrap(), "");
                    let mut editing = Session::from_parts(
                        NamesPath::new(root.join("names/ps5/libSynthetic.yaml")).unwrap(),
                        measured.clone(),
                        Some(&text),
                    )
                    .unwrap();
                    editing.write_take(&nid, &plan).unwrap();
                    let doc = editing.names();
                    assert_eq!(doc["structures"].as_array().unwrap().len(), 2);
                    let retained = doc["structures"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|entry| entry.get("when") == Some(&when))
                        .unwrap();
                    assert_eq!(retained["when"], variant["when"]);
                    assert_eq!(retained["structure"], variant["structure"]);
                    assert_eq!(retained["measured"], variant["measured"]);
                    if preserve {
                        assert_eq!(retained["id"], source["structures"][0]["id"]);
                        assert!(atlas_choices::structure_id::check(doc).is_empty());
                    } else {
                        assert_ne!(retained.get("id"), source["structures"][0].get("id"));
                    }
                    let (projected, _) = atlas_choices::scopes::resolve(doc, "2.00", &|_, _| {
                        (Some(0x02000000), None)
                    });
                    assert_eq!(
                        projected["structures"].as_array().unwrap().len(),
                        if !preserve { 2 } else { 1 }
                    );
                    let duplicate =
                        names::check_all(&projected, Some(&measured), None, &[], &NoHeaders)
                            .iter()
                            .any(|f| f.code == "duplicate");
                    assert_eq!(
                        duplicate, !preserve,
                        "control: leaving an old explicit variant ID projects two declarations"
                    );
                }
            }
        }
    }
}
