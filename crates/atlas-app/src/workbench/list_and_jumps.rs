// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: the function list and the jumps (ps4-abi doc-5 §3.1, §3.6, ABI-137).

use super::internal::InternalName;
use super::*;

/// Why a local decomp keeps in its temporary space is not named (a key for it is a task
/// of its own).
pub const TEMPORARY_WHY: &str =
    "decomp keeps it in a temporary, with no register or stack slot to key a name by";

impl Workbench {
    /// The function list's rows and the contradictions, built again only when the current library
    /// changed or was edited since they were built.
    pub fn marks(&self) -> Arc<Marks> {
        if let Some(m) = self.marks.borrow().get(self.session.library()) {
            if m.is_for(&self.session) {
                return Arc::clone(m);
            }
        }
        let faults = self.faults().as_ref().clone();
        let built = Arc::new(Marks::build_with(&self.session, faults));
        self.marks_built.set(self.marks_built.get() + 1);
        self.marks_of
            .borrow_mut()
            .push(self.session.library().to_string());
        self.marks
            .borrow_mut()
            .insert(self.session.library().to_string(), Arc::clone(&built));
        built
    }

    /// What is left of each function of the current library now (ATL-55.6): read once for the
    /// marks of its revision, by the steps' own path ([`crate::steps::left`]).
    pub fn lefts(&self) -> Arc<super::Lefts> {
        let marks = self.marks();
        if let Some((m, l)) = self.lefts.borrow().get(self.session.library()) {
            if Arc::ptr_eq(m, &marks) {
                return Arc::clone(l);
            }
        }
        let entries: BTreeMap<&str, &atlas_generate::progress::Entry> = marks
            .progress
            .entries
            .iter()
            .filter(|e| e.row.kind == atlas_choices::names::Kind::Function)
            .map(|e| (e.row.key.as_str(), e))
            .collect();
        let sizes =
            atlas_choices::names::structure_sizes(self.session.names(), self.session.measured());
        let lefts: super::Lefts = marks
            .rows
            .iter()
            .map(|r| {
                let entry = entries.get(r.nid.as_str()).copied();
                (
                    r.nid.clone(),
                    crate::steps::left(&self.session, &r.nid, entry, &sizes),
                )
            })
            .collect();
        let lefts = Arc::new(lefts);
        self.lefts.borrow_mut().insert(
            self.session.library().to_string(),
            (Arc::clone(&marks), Arc::clone(&lefts)),
        );
        lefts
    }

    /// The marks of `library` last built, and whether they are built for its revision now, without
    /// building them or making it current (ATL-78: the project's progress counts them).
    pub fn kept_marks(&self, library: &str) -> Option<(Arc<Marks>, bool)> {
        let m = self.marks.borrow().get(library).cloned()?;
        let now = m.library == library && self.session.revision_of(library) == Some(m.revision);
        Some((m, now))
    }

    /// The marks of the current library where they are built for its revision now, without
    /// building them.
    fn marks_built_now(&self) -> Option<Arc<Marks>> {
        self.marks
            .borrow()
            .get(self.session.library())
            .filter(|m| m.is_for(&self.session))
            .cloned()
    }

    /// What check says of the current library's names now, once per revision (ATL-38).
    pub fn faults(&self) -> Arc<Vec<atlas_choices::names::Fault>> {
        let key = (self.session.library().to_string(), self.session.revision());
        if let Some((k, f)) = &*self.faults.borrow() {
            if *k == key {
                return Arc::clone(f);
            }
        }
        let faults = Arc::new(self.session.faults());
        *self.faults.borrow_mut() = Some((key, Arc::clone(&faults)));
        faults
    }

    /// Function `nid`'s progress entry now: the marks', where they are built for this revision;
    /// else assessed alone (ATL-38), as the marks would assess it, so an edit of it shows without
    /// the whole library assessed again.
    pub fn function_progress(&self, nid: &str) -> Option<atlas_generate::progress::Entry> {
        if let Some(m) = self.marks_built_now() {
            return m.function_progress(nid).cloned();
        }
        let key = (
            (self.session.library().to_string(), self.session.revision()),
            nid.to_string(),
        );
        if let Some((k, e)) = &*self.entry.borrow() {
            if *k == key {
                return e.clone();
            }
        }
        let entry = self.session.function_progress(&self.faults(), nid);
        *self.entry.borrow_mut() = Some((key, entry.clone()));
        entry
    }

    /// The library's progress in one line (ps4-abi ABI-105): ready / exhausted / total and the mean.
    pub fn progress_line(&self) -> String {
        self.marks().progress_line()
    }

    // --- jumps (ps4-abi doc-5 §3.6, ABI-137); the way back is the front end's (ps4-abi ABI-136.15) -----------------

    /// Make `library` current: every edit and answer after is of it.
    pub fn open_library(&mut self, library: &str) -> Result<String, String> {
        self.session.switch_to(library)?;
        Ok(format!("{library} opened"))
    }

    /// One navigation decision for C, listing, cards, menus, follow and describe context.
    /// Keep main's choice of export alias; only measured imports keep an identity before
    /// opening their binary. An unmeasured import must first prove it exports a function.
    pub(crate) fn jump_destination(
        &self,
        shown: &Shown,
        jump: &atlas_decomp::listing::Jump,
    ) -> super::Destination {
        use atlas_api::FunctionId;
        use atlas_decomp::listing::Jump;
        let resolve = || -> Result<super::Destination, String> {
            let caller = shown.measured(&self.session)?;
            let firmware = self.firmware_shown(shown);
            let here = match shown {
                Shown::Unmeasured(u) => &u.library,
                _ => self.session.library(),
            };
            let local_id = |function: String| FunctionId {
                library: here.into(),
                function,
                image: matches!(shown, Shown::InImage { explicit: true, .. })
                    .then(|| crate::code::record_image(caller, &Value::Null).into()),
            };
            let unmeasured = |library: &str, function: &str| {
                let u = self.unmeasured_place(shown, library, function)?;
                let id = FunctionId::base(&u.library, &u.function);
                let Followed::Place { message, .. } = Self::unmeasured_followed(u) else {
                    unreachable!("an unmeasured function has a place")
                };
                Ok::<_, String>((id, message))
            };
            let mut unavailable = None;
            let (function, message) = match jump {
                Jump::Local(to) => return Err(format!("{to:#x} is a branch, not a function")),
                Jump::Address(to) => {
                    return Err(format!(
                        "{to:#x} is no export and no function start .eh_frame lists: nowhere to go"
                    ))
                }
                Jump::Function {
                    address, callers, ..
                } => {
                    let function = format!("fn_{address:x}");
                    let label = self.session.labels_of(caller).get(address).cloned();
                    let name = label
                        .map_or_else(|| function.clone(), |label| format!("{label} ({function})"));
                    (
                        local_id(function),
                        format!(
                            "{here}: {name}, not exported, {callers} site(s) of the image call it"
                        ),
                    )
                }
                Jump::Export { address, nids } => {
                    // The jump already knows this binary's exports. Main chose the first
                    // measured NID in their deterministic order, including aliased addresses.
                    // Of an image shown by its own export table, any can be opened.
                    let by_exports = matches!(
                        shown,
                        Shown::Unmeasured(_) | Shown::InImage { explicit: true, .. }
                    );
                    let mut candidates = nids
                        .iter()
                        .filter(|nid| by_exports || caller["functions"].get(nid.as_str()).is_some())
                        .peekable();
                    let first = *candidates
                        .peek()
                        .ok_or_else(|| format!("{here} measures none of {}", nids.join(", ")))?;
                    // atl-107.56: a NID exported at two addresses opens one of them, the function
                    // measured or the lowest, and following the other must not open that one.
                    let mut opened_elsewhere = None;
                    let mut found = None;
                    for nid in candidates {
                        match self.opens_instead(caller, nid, *address, by_exports)? {
                            Some(at) => opened_elsewhere = opened_elsewhere.or(Some(at)),
                            None => {
                                found = Some(nid);
                                break;
                            }
                        }
                    }
                    let Some(nid) = found else {
                        let at = opened_elsewhere.unwrap_or_default();
                        let does = if by_exports { "opens" } else { "measures" };
                        return Err(format!(
                            "{here} exports {} at {address:#x} and at {at:#x}, and {does} the \
                             function at {at:#x} alone",
                            self.export_name(first)
                        ));
                    };
                    if matches!(shown, Shown::Unmeasured(_)) {
                        unmeasured(here, nid)?
                    } else {
                        (
                            local_id(nid.clone()),
                            format!("{here}: {}", self.export_name(nid)),
                        )
                    }
                }
                Jump::Import { nid, library } => {
                    let library = library
                        .as_deref()
                        .ok_or_else(|| format!("the import {nid} names no library"))?;
                    let parts = match &self.code {
                        Some(code) => {
                            code.library_parts_at(&self.session, caller, library, &firmware)
                        }
                        None => self.session.library_parts_at(library, &firmware).map(
                            |(measured, names)| {
                                Arc::new(crate::code::LibraryParts { measured, names })
                            },
                        ),
                    };
                    if let Some(parts) = parts {
                        let complete = &parts.measured;
                        let id = crate::code::recorded_function(complete, nid)
                            .ok_or_else(|| format!("{library} measures no function {nid}"))?;
                        let name = Names::functions_of(&parts.names)
                            .into_iter()
                            .find(|e| e.nid() == *nid)
                            .map_or_else(|| nid.clone(), |e| e.function);
                        // Measurement proves identity even when code cannot be opened.
                        unavailable = (|| {
                            let name =
                                crate::code::record_image(complete, &complete["functions"][nid]);
                            let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
                            let image = code.imported_view(&self.session, &parts, name)?;
                            code.instructions(&self.session, &image, |_, _| Ok(()))
                        })()
                        .err();
                        (id, format!("{library}: {name}"))
                    } else {
                        unmeasured(library, nid)?
                    }
                }
            };
            Ok(super::Destination {
                function: Some(function),
                unavailable,
                message,
            })
        };
        resolve().unwrap_or_else(|why| super::Destination {
            function: None,
            unavailable: Some(why),
            message: String::new(),
        })
    }

    /// Where the image `measured` names opens its export `nid`, if not at `address`, where it exports
    /// it too: the lowest address of the NID in an image opened `by_exports`, its own export table,
    /// else the one measured. `None` where it opens at `address`, or nothing says otherwise.
    fn opens_instead(
        &self,
        measured: &Value,
        nid: &str,
        address: u64,
        by_exports: bool,
    ) -> Result<Option<u64>, String> {
        let Some(code) = &self.code else {
            return Ok(None);
        };
        if by_exports {
            let at = code.export_address(&self.session, measured, nid)?;
            return Ok(at.filter(|at| *at != address));
        }
        let at = measured["functions"][nid]["address"]
            .as_str()
            .and_then(atlas_format::conventions::address)
            .filter(|at| *at != address);
        Ok(match at {
            Some(at)
                if code
                    .exports_at(&self.session, measured, at)?
                    .iter()
                    .any(|n| n == nid) =>
            {
                Some(at)
            }
            _ => None,
        })
    }

    /// Legacy workbench navigation projects the same decision as the API's image-aware path.
    pub fn place_of(
        &self,
        shown: &Shown,
        jump: &atlas_decomp::listing::Jump,
    ) -> Result<Followed, String> {
        self.jump_destination(shown, jump).place()
    }

    /// What the code views show of `function` of `library` (ps4-abi ABI-136.15): an export by its NID of a
    /// library measured, made current, or `fn_<address>`, an unexported function start of it; a
    /// function of a library nothing measures (ps4-abi ABI-136.22) read-only, at the firmware of the
    /// current library, which stays current.
    pub fn shown(&mut self, library: &str, function: &str) -> Result<Shown, String> {
        self.resolve_function(&atlas_api::FunctionId::base(library, function), false)
    }

    /// Map an identity to its image's measurement. An omitted image always means the base.
    /// This does not change the session's selection or its annotation write target.
    pub(crate) fn function_measured(
        &self,
        id: &atlas_api::FunctionId,
    ) -> Result<Arc<Value>, String> {
        let measured = self.session.shown_measured()?;
        let name = id
            .image
            .as_deref()
            .unwrap_or_else(|| crate::code::record_image(measured, &Value::Null));
        match &self.code {
            Some(code) => code.measured_view(&self.session, name),
            None => {
                crate::code::measured_image(measured, name).map(|view| Arc::new(view.into_owned()))
            }
        }
    }

    /// Open a function in the image its identity names, keeping that measurement with the read.
    pub(crate) fn shown_function(&mut self, id: &atlas_api::FunctionId) -> Result<Shown, String> {
        self.resolve_function(id, true)
    }

    fn resolve_function(
        &mut self,
        id: &atlas_api::FunctionId,
        read: bool,
    ) -> Result<Shown, String> {
        let (library, function) = (id.library.as_str(), id.function.as_str());
        if !self.is_measured(library) {
            if let Some(image) = &id.image {
                return Err(format!("{library} has no measured image {image}"));
            }
            let here = Shown::Export(String::new());
            return Ok(Shown::Unmeasured(
                self.unmeasured_place(&here, library, function)?,
            ));
        }
        if library != self.session.library() {
            self.open_library(library)?;
        }
        let measured = self.function_measured(id)?;
        let (start, end) = if id.image.is_some() || function.starts_with("fn_") {
            let resolved = self.code.as_ref().ok_or(Self::NO_CODE)?.identity(
                &self.session,
                self.session.shown_measured()?,
                &measured,
                id.image.is_some(),
                crate::code::IdentityTarget::Function(function),
            )?;
            (
                resolved.start.ok_or_else(|| {
                    format!(
                        "measured/ records no address for {function} at {}",
                        self.session.selection().tag()
                    )
                })?,
                resolved.end,
            )
        } else {
            // Legacy editing forms need no binary, but use the same identity rules.
            let resolved = crate::code::resolve_identity(
                self.session.shown_measured()?,
                &measured,
                false,
                crate::code::IdentityTarget::Function(function),
                None,
            )?;
            (
                if read {
                    resolved.start.ok_or_else(|| {
                        format!(
                            "measured/ records no address for {function} at {}",
                            self.session.selection().tag()
                        )
                    })?
                } else {
                    0
                },
                None,
            )
        };
        if read || id.image.is_some() {
            return Ok(Shown::InImage {
                explicit: id.image.is_some(),
                measured,
                function: function.into(),
                start,
                end,
            });
        }
        Ok(match end {
            Some(end) => Shown::Unexported { start, end },
            None => Shown::Export(function.into()),
        })
    }

    /// The name an export of the current library goes by: a person's, else a name known for its
    /// NID, else the NID.
    fn export_name(&self, nid: &str) -> String {
        self.session
            .functions()
            .into_iter()
            .find(|r| r.nid == nid)
            .and_then(|r| r.name)
            .or_else(|| self.session.known_name(nid).map(|k| k.name.clone()))
            .unwrap_or_else(|| nid.to_string())
    }

    /// ATL-103: the function of the current library's image that `address` lies in, as
    /// `.eh_frame` bounds it: its start and end, the name it goes by, and the function it opens
    /// as, which is where [`Self::place_of`] leads a call to its start, so it opens as a call
    /// followed there does. Refused, saying why, where `address` lies in no function, or in the
    /// stubs the image calls other libraries through. Nothing changes.
    pub fn function_at(&self, address: u64) -> Result<(String, String, u64, u64), String> {
        use atlas_decomp::listing::Jump;
        let library = self.session.library().to_string();
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let (start, end, jump) = code
            .function_around(&self.session, address)?
            .ok_or_else(|| format!("{address:#x} lies in no function of {library}'s image"))?;
        if matches!(jump, Jump::Import { .. }) {
            return Err(format!(
                "{address:#x} lies in the stubs {library}'s image calls other libraries through, \
                 no function of its own"
            ));
        }
        let Followed::Place { function, .. } =
            self.place_of(&Shown::Export(String::new()), &jump)?
        else {
            return Err(format!("{address:#x} leads to no function of {library}"));
        };
        let name = match jump {
            Jump::Export { .. } => self.export_name(&function),
            _ => self
                .session
                .label(start)
                .unwrap_or_else(|| format!("fn_{start:x}")),
        };
        Ok((function, name, start, end))
    }

    /// Whether measured/ holds `library`: open, or readable from the session's catalog.
    pub fn is_measured(&self, library: &str) -> bool {
        library == self.session.library()
            || self.session.libraries().iter().any(|l| l == library)
            || self.session.library_parts(library).is_some()
    }

    /// The firmware of the image the code shows: an unmeasured library's, else the current
    /// library's selected one.
    pub(crate) fn firmware_shown(&self, shown: &Shown) -> String {
        if let Shown::Unmeasured(u) = shown {
            return u.firmware.clone();
        }
        shown
            .measured(&self.session)
            .ok()
            .and_then(|m| m["image"]["firmware"].as_str().map(str::to_string))
            .unwrap_or_else(|| self.session.selection().firmware.clone())
    }

    /// `function` of `library`, which nothing measures, in the image the store holds of it for the
    /// firmware shown (ps4-abi ABI-136.22): an export found by its NID in the image's own export table, or
    /// `fn_<address>` a function start `.eh_frame` lists that it does not export. Refused where the
    /// store holds no such image, or the image no such function.
    /// `from` is what the code shows now, whose firmware the image is read at.
    pub fn unmeasured_place(
        &self,
        from: &Shown,
        library: &str,
        function: &str,
    ) -> Result<Unmeasured, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let image = code.unmeasured(&self.session, library, &self.firmware_shown(from))?;
        let mut function = function.to_string();
        let (start, end) = if let Some(hex) = function.strip_prefix("fn_") {
            let start = u64::from_str_radix(hex, 16)
                .map_err(|_| format!("{function} is no function start: fn_<hex address>"))?;
            match code.unexported_of(&self.session, &image, start)? {
                Some((end, _)) => (start, Some(end)),
                // ATL-84: a caller's start that the image exports, as a call site names it: the
                // export, listed to its end.
                None => {
                    let nids = code.exports_at(&self.session, &image, start)?;
                    let nid = nids.first().ok_or_else(|| {
                        format!("{library} has no function starting at {start:#x}")
                    })?;
                    function = nid.clone();
                    (start, None)
                }
            }
        } else {
            let start = code
                .export_address(&self.session, &image, &function)?
                .ok_or_else(|| {
                    format!("{library}'s image exports no function {function}: nowhere to go")
                })?;
            (start, None)
        };
        let field = |k: &str| image["image"][k].as_str().unwrap_or("").to_string();
        Ok(Unmeasured {
            library: library.to_string(),
            name: code
                .known_name(&image, &function)
                .unwrap_or_else(|| function.clone()),
            function,
            firmware: field("firmware"),
            source_path: field("source_path"),
            sha256: field("sha256"),
            banner: unmeasured_banner(library),
            image,
            start,
            end,
        })
    }

    /// Where following leads into a function of a library nothing measures.
    pub(crate) fn unmeasured_followed(u: Unmeasured) -> Followed {
        // A file named by its path may be the one that a library is measured from.
        let message = match atlas_api::SystemImage::of(&u.library) {
            Some(s) => format!("{}: {}: its code, read-only", s.file(), u.name),
            None => format!(
                "{}: {}, not measured: its code, read-only",
                u.library, u.name
            ),
        };
        Followed::Place {
            message,
            library: u.library,
            function: u.function,
        }
    }

    /// Where line `line` of the listing shown leads: a branch to its target's line, a call or a named
    /// address to its function's place, in another library if it is an import (ps4-abi doc-5 §3.3). Nothing
    /// changes: the place is answered, not gone to (ps4-abi ABI-136.15).
    pub fn follow(&self, shown: &Shown, line: usize) -> Result<Followed, String> {
        use atlas_decomp::listing::Jump;
        let lines = self.code_lines(shown)?;
        let jump = lines
            .get(line)
            .and_then(|l| l.jump.clone())
            .ok_or("nothing to follow on this line")?;
        match jump {
            Jump::Local(to) => match lines.iter().position(|l| l.address == Some(to)) {
                Some(i) => Ok(Followed::Line { line: i }),
                None => Err(format!("{to:#x} is not in this listing")),
            },
            jump => self.place_of(shown, &jump),
        }
    }

    /// Where call `call` of line `line` of the C shown leads (its `calls`, in order), read by the
    /// decompiler if it was not yet; nothing changes.
    pub fn follow_c(&self, shown: &Shown, line: usize, call: usize) -> Result<Followed, String> {
        self.place_of(shown, &self.jump_c(shown, line, call)?)
    }

    /// Where call `call` of line `line` of the C shown leads.
    pub(crate) fn jump_c(
        &self,
        shown: &Shown,
        line: usize,
        call: usize,
    ) -> Result<atlas_decomp::listing::Jump, String> {
        let pseudo = self.decompile(shown)?;
        let Some(l) = pseudo.lines.get(line) else {
            return Err("no such line of the C".into());
        };
        let Some(c) = l.calls.get(call) else {
            return Err(format!("line {line} of the C names no call {call}"));
        };
        c.jump.clone().ok_or_else(|| {
            format!(
                "{}: nowhere to go, it is no export, import or function start of the image",
                c.name
            )
        })
    }

    /// Where line `line` of the listing shown calls, or names a function.
    pub(crate) fn jump_listing(
        &self,
        shown: &Shown,
        line: usize,
    ) -> Result<atlas_decomp::listing::Jump, String> {
        use atlas_decomp::listing::Jump;
        let jump = self
            .code_lines(shown)?
            .get(line)
            .and_then(|l| l.jump.clone())
            .ok_or("nothing is called on this line")?;
        match jump {
            Jump::Local(_) => Err("a branch: no function is called on this line".into()),
            j => Ok(j),
        }
    }

    /// The card of what a call leads to (ps4-abi ABI-136.23): the callee's declaration as decomp is told
    /// it, by the one precedence ([`Code::function_at`]), in the callee's own library as follow
    /// resolves it, with where it came from, its one line and its state. Nothing changes.
    pub fn card(&self, shown: &Shown, from: CardFrom) -> Result<Card, String> {
        use atlas_decomp::ghidra_facts::{From as FactFrom, Prototype};
        use atlas_decomp::listing::Jump;
        let (jump, passed) = match from {
            CardFrom::Listing(line) => (self.jump_listing(shown, line)?, false),
            CardFrom::C { line, call } => (
                self.jump_c(shown, line, call)?,
                self.decompile(shown)?
                    .lines
                    .get(line)
                    .and_then(|l| l.calls.get(call))
                    .is_some_and(|c| c.passed.is_some()),
            ),
        };
        let destination = self.jump_destination(shown, &jump);
        let place = destination.place();
        let (library, function, mut follow) = match &place {
            Ok(Followed::Place {
                library,
                function,
                message,
            }) => (library.clone(), function.clone(), message.clone()),
            Ok(Followed::Line { .. }) => return Err("a branch, not a call".into()),
            Err(why) => {
                let (library, function) = match &jump {
                    Jump::Import { nid, library } => {
                        (library.clone().unwrap_or_default(), nid.clone())
                    }
                    _ => (self.session.library().to_string(), String::new()),
                };
                (library, function, why.clone())
            }
        };
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let image = shown.measured(&self.session)?;
        let f = code.function_at(&self.session, image, &jump)?;
        let said = f.as_ref().map_or_else(
            || crate::code::Said::Guess("decomp knows no function there by a name".into()),
            crate::code::Said::of,
        );
        let signature = f.as_ref().and_then(|f| f.prototype.signature());
        let parts = self.session.library_parts(&library);
        let entry = parts.as_ref().and_then(|(_, names)| {
            Names::functions_of(names)
                .into_iter()
                .find(|e| e.nid() == function)
        });
        // Its name in its own library's names/, else as decomp knows it.
        let name = entry
            .as_ref()
            .map(|e| e.function.clone())
            .or_else(|| f.as_ref().map(|f| f.name.clone()))
            .unwrap_or_else(|| function.clone());
        let prototype = f.as_ref().map(|f| &f.prototype);
        let (mut from_chip, mut doc) = match prototype {
            Some(Prototype::Ours { from, .. }) => (
                match from {
                    FactFrom::Measured => format!(
                        "measured/{}/{library}/ (decision-14)",
                        self.session.selection().platform
                    ),
                    FactFrom::NamedMeasured { .. } => {
                        format!(
                            "names/{library}.yaml · measured/{}/{library}/ (decision-14)",
                            self.session.selection().platform
                        )
                    }
                    // ATL-39: a person's prototype of an unexported function, this image only.
                    FactFrom::Annotations => self.session.annotations_path(image).map_or_else(
                        || "annotations/ (decision-38)".to_string(),
                        |p| format!("{} (decision-38)", annotations_shown(&p)),
                    ),
                    _ => format!("names/{library}.yaml"),
                },
                entry
                    .as_ref()
                    .and_then(|e| e.text("doc").map(str::to_string)),
            ),
            Some(Prototype::Libc { declaration, .. })
            | Some(Prototype::LibcUnchecked { declaration, .. }) => (
                format!("{} · {}", declaration.tree, declaration.page),
                self.session.freebsd_one_line(&name),
            ),
            Some(Prototype::Wrapper { source, .. }) => (source.clone(), None),
            Some(Prototype::Guess { .. }) | None => ("Ghidra's guess (ABI-131)".into(), None),
        };
        if let Jump::Function { address, .. } = &jump {
            if let Some((text, sources)) = self
                .session
                .read_annotations_file(image)
                .ok()
                .flatten()
                .and_then(|file| file.description(*address))
            {
                doc = Some(text);
                from_chip = sources
                    .iter()
                    .map(atlas_choices::names::describe_source)
                    .collect::<Vec<_>>()
                    .join(" · ");
            }
        }
        let state = if matches!(jump, Jump::Function { .. }) {
            match prototype {
                Some(Prototype::Ours {
                    from: FactFrom::Annotations,
                    ..
                }) => "not exported, typed by a person",
                _ => "not exported",
            }
        } else if parts.is_none() {
            "not measured"
        } else {
            match prototype {
                Some(Prototype::Ours {
                    from: FactFrom::Names,
                    ..
                }) => "declared",
                Some(Prototype::Ours {
                    from: FactFrom::NamesPending,
                    ..
                }) => "pending",
                Some(Prototype::Ours {
                    from: FactFrom::Measured,
                    ..
                }) => "measured, not named",
                Some(Prototype::Ours {
                    from: FactFrom::NamedMeasured { .. },
                    ..
                }) => "named, prototype measured",
                Some(Prototype::Ours {
                    from: FactFrom::Annotations,
                    ..
                }) => "typed by a person",
                Some(Prototype::Libc { .. }) => "declared by libc",
                Some(Prototype::LibcUnchecked { .. }) => "not measured",
                Some(Prototype::Wrapper { .. }) => "a proven thin wrapper",
                Some(Prototype::Guess { .. }) | None => "Ghidra's guess",
            }
        };
        if let Some(why) = &destination.unavailable {
            if destination.function.is_some() {
                follow.push_str(&format!("; code unavailable: {why}"));
            } else {
                follow.clone_from(why);
            }
        }
        let destination = destination.function;
        Ok(Card {
            followable: destination.is_some(),
            destination,
            library,
            function,
            name,
            state: state.to_string(),
            said,
            signature,
            doc,
            from: from_chip,
            follow,
            passed,
        })
    }

    /// What can be done with token `token` of line `line` of the code shown (ps4-abi ABI-136.24), each with
    /// its key: a local, a call, a global, a constant, or nothing. The C is read by decomp if it
    /// was not yet; nothing changes.
    pub fn token_menu(
        &self,
        shown: &Shown,
        view: CodeView,
        line: usize,
        token: usize,
    ) -> Result<TokenMenu, String> {
        use atlas_decomp::decomp::TokenKind;
        use atlas_decomp::listing::{Jump, SpanKind};
        let item = |action: &str, label: &str, detail: String, key: &str| MenuItem {
            action: action.into(),
            label: label.into(),
            detail,
            key: key.into(),
            disabled: None,
            count: None,
        };
        let copy = |text: &str| item("copy", "Copy", text.to_string(), "c");
        // Owner, 2026-10-16: a field of what a pointer points to, named where the code reads it.
        let field_item = |f: &crate::workbench::FieldThrough| MenuItem {
            disabled: f.taken.clone(),
            ..item(
                "field_of",
                &format!("Name this field of {}…", f.structure),
                format!(
                    "+{:#x}, {} byte{}, as the code reads it",
                    f.offset,
                    f.width,
                    if f.width == 1 { "" } else { "s" }
                ),
                "",
            )
        };
        // ATL-39: Name it, and a Take for each name proposed, of the unexported function at
        // `address`; the names taken, in their order.
        let name_items =
            |address: u64, detail: &str| -> (Vec<MenuItem>, Vec<(u64, InternalName)>) {
                let mut items = vec![item("name", "Name it", detail.into(), "n")];
                // A library nothing measures is read-only: nothing of it is proposed.
                let proposed = match shown {
                    Shown::Unmeasured(_) => Vec::new(),
                    _ => self
                        .internal(&Shown::Unexported {
                            start: address,
                            end: address,
                        })
                        .map(|f| f.names)
                        .unwrap_or_default(),
                };
                items.extend(
                    proposed
                        .iter()
                        .map(|n| item("take", &format!("Take {}", n.name), n.fact.clone(), "")),
                );
                (items, proposed.into_iter().map(|n| (address, n)).collect())
            };
        let call_items = |text: &str,
                          jump: Option<&Jump>,
                          passed: bool|
         -> (String, Vec<MenuItem>, Vec<(u64, InternalName)>) {
            let place = jump.map(|j| self.place_of(shown, j));
            let mut items = vec![item(
                "card",
                "Show the declaration",
                "the call card".into(),
                "K",
            )];
            match &place {
                Some(Ok(Followed::Place { message, .. })) => {
                    items.push(item("follow", "Follow it", message.clone(), "Enter"))
                }
                // ATL-55.7: listed with why it cannot be followed, not offered.
                Some(Err(why)) => items.push(MenuItem {
                    disabled: Some(why.clone()),
                    ..item("follow", "Follow it", why.clone(), "Enter")
                }),
                _ => {}
            }
            let mut named = Vec::new();
            if let Some(Jump::Function { address, .. }) = jump {
                let (more, proposed) = name_items(*address, "an unexported start, in annotations/");
                items.extend(more);
                named = proposed;
            }
            items.push(copy(text));
            let what = if passed {
                "a function passed by its address, not called here"
            } else {
                "a call"
            };
            (format!("{text} · {what}"), items, named)
        };
        let menu =
            |kind: &str, head: String, items: Vec<MenuItem>, local: Option<LocalInfo>| TokenMenu {
                kind: kind.into(),
                // ATL-55.7: the head's first part, before ` · `, is what the menu is of.
                title: head.split(" · ").next().unwrap_or_default().to_string(),
                head,
                items,
                local,
                takes: Vec::new(),
                named: Vec::new(),
                destination: None,
                about: String::new(),
                field_of: None,
            };
        let call_menu =
            |(head, items, named): (String, Vec<MenuItem>, Vec<(u64, InternalName)>)| {
                let name = items.iter().any(|i| i.action == "name");
                let mut m = menu("call", head, items, None);
                m.named = named;
                // ATL-55.7: an unexported function is named for reading only.
                if name {
                    m.destination = Some("reading");
                }
                m
            };
        match view {
            CodeView::Listing => {
                let lines = self.code_lines(shown)?;
                let l = lines.get(line).ok_or("no such line of the listing")?;
                let s = l
                    .spans
                    .get(token)
                    .ok_or_else(|| format!("line {line} has no token {token}"))?;
                Ok(match s.kind {
                    SpanKind::Name | SpanKind::Label
                        if l.jump
                            .as_ref()
                            .is_some_and(|j| !matches!(j, Jump::Local(_))) =>
                    {
                        call_menu(call_items(&s.text, l.jump.as_ref(), false))
                    }
                    SpanKind::Immediate => menu(
                        "constant",
                        format!("{} · a constant", s.text),
                        vec![copy(&s.text)],
                        None,
                    ),
                    _ => menu("none", s.text.clone(), Vec::new(), None),
                })
            }
            CodeView::C => {
                let c = self.decompile(shown)?;
                let l = c.lines.get(line).ok_or("no such line of the C")?;
                let t = l
                    .tokens
                    .get(token)
                    .ok_or_else(|| format!("line {line} has no token {token}"))?;
                // ATL-25: a function passed by its address is followed, named and shown as a call.
                if let Some(call) = t.passed.and_then(|_| l.call_of(t)).map(|i| &l.calls[i]) {
                    return Ok(call_menu(call_items(&t.text, call.jump.as_ref(), true)));
                }
                if let (Some(storage), Shown::Unmeasured(_)) = (t.local, shown) {
                    // Of read-only code nothing is written: no Customize, and no form, whose source
                    // would name an image of this session's (atl-107.61).
                    let uses = crate::code::uses_of(&c, storage).len();
                    let items = vec![
                        MenuItem {
                            count: Some(uses),
                            ..item(
                                "uses",
                                "Show every use",
                                "its lines in this function".into(),
                                "u",
                            )
                        },
                        copy(&t.text),
                    ];
                    let head = format!("{} · a local, {storage}", t.text);
                    let mut m = menu("local", head, items, None);
                    m.about = "A local variable of code shown read-only.".into();
                    return Ok(m);
                }
                if let Some(storage) = t.local {
                    // ATL-55.7: how many values the decompiler merged into it, where it did.
                    let values = c.values.iter().filter(|v| v.variable == t.text).count();
                    let mut items = vec![item(
                        "customize",
                        "Customize variable…",
                        "name and type, in annotations/".into(),
                        "y",
                    )];
                    if t.value.is_some() {
                        items.push(item(
                            "value",
                            "Name this value only",
                            "one value of a merged local (ABI-156)".into(),
                            "v",
                        ));
                    }
                    // ATL-45: its split panel, and a split at this value; a stack slot's address
                    // is taken, so it is split by its ranges, by the display.
                    items.push(MenuItem {
                        count: (values > 1).then_some(values),
                        ..item(
                            "split",
                            "Split…",
                            "its definitions and uses, or its ranges, from the instructions".into(),
                            "",
                        )
                    });
                    let here = match storage {
                        Storage::Register { .. } => {
                            "this value a variable of its own from here on: \
                                                     decomp's symbol from its first use"
                                .to_string()
                        }
                        Storage::Stack { .. } => {
                            let taken = self
                                .split_panel(shown, storage)
                                .map(|(p, _)| {
                                    p.taken
                                        .iter()
                                        .map(|u| format!("{} at {:#x}", u.what, u.at))
                                        .collect::<Vec<_>>()
                                })
                                .unwrap_or_default();
                            format!("refused: {}", super::split::split_refused(&t.text, &taken))
                        }
                    };
                    items.push(item("split_here", "Split here", here, ""));
                    let uses = crate::code::uses_of(&c, storage);
                    items.push(MenuItem {
                        count: Some(uses.len()),
                        ..item(
                            "uses",
                            "Show every use",
                            "its lines in this function".into(),
                            "u",
                        )
                    });
                    let ty = declared_type(&c, &t.text);
                    // Owner, 2026-10-16: a local decomp declares a pointer to a structure of the
                    // image names a field of it where the line reads through it, as the global.
                    let field_of = ty
                        .as_deref()
                        .and_then(|d| self.field_through_local(shown, l, token, d));
                    if let Some(f) = &field_of {
                        items.push(field_item(f));
                    }
                    items.push(copy(&t.text));
                    let target = Target::LocalSource {
                        function: c.address,
                        storage,
                        part: Part::Name,
                    };
                    let source = self
                        .reading_pick(shown, &target)
                        .and_then(|p| self.annotation_source(shown, &target, &p).ok())
                        .map(|(s, _)| SourceLine {
                            cited: crate::cite::cite(&s, self.session.freebsd_trees()),
                            target,
                        });
                    let local = LocalInfo {
                        source,
                        name: t.text.clone(),
                        storage,
                        storage_words: storage.to_string(),
                        ty,
                        types: self.known_types(shown),
                        uses,
                        array: "an array of: `<type> [n]`, n elements; a stack local is mapped \
                                there before the first decompile (ABI-166)"
                            .into(),
                    };
                    // ATL-45: a name the display gives says so.
                    let head = match &t.display {
                        Some(words) => format!("{} · a local, {storage} · {words}", t.text),
                        None => format!("{} · a local, {storage}", t.text),
                    };
                    let mut about = match storage {
                        Storage::Register { .. } => "A local variable in a register.".to_string(),
                        Storage::Stack { .. } => "A local variable on the stack.".to_string(),
                    };
                    if values > 1 {
                        about.push_str(&format!(" It holds {values} different values in turn."));
                    }
                    let mut m = menu("local", head, items, Some(local));
                    m.field_of = field_of;
                    m.destination = Some("reading");
                    m.about = about;
                    return Ok(m);
                }
                if t.temporary {
                    // A local decomp keeps in its temporary space is said to be one;
                    // nothing keys a name for it, so Customize is listed with why, not offered.
                    let items = vec![
                        MenuItem {
                            disabled: Some(TEMPORARY_WHY.into()),
                            ..item(
                                "customize",
                                "Customize variable…",
                                TEMPORARY_WHY.into(),
                                "y",
                            )
                        },
                        copy(&t.text),
                    ];
                    let head = format!("{} · a local decomp keeps in a temporary", t.text);
                    let mut m = menu("local", head, items, None);
                    m.about = "A local variable decomp keeps in a temporary of its own.".into();
                    return Ok(m);
                }
                if t.global.is_some() {
                    // ATL-16: an object exported or imported is named by its NID in names/; any
                    // other datum in annotations/, this image only (decision-38).
                    let (head, detail) = match &t.said {
                        // ATL-42: an offset into a person's instance where no field begins.
                        _ if t.reading.is_some() => (
                            format!(
                                "{} · {}",
                                t.text,
                                t.reading.as_ref().map_or("", |r| r.words.as_str())
                            ),
                            "a field of the structure there, in annotations/ (this image only)",
                        ),
                        Some(atlas_decomp::c::Said::Object { .. }) => (
                            format!("{} · a data object", t.text),
                            "a variable or a field of a structure: an exported or imported                              object by its NID in names/",
                        ),
                        _ => (
                            format!("{} · a global", t.text),
                            "a variable or a field of a structure, in annotations/ (this image                              only)",
                        ),
                    };
                    // ATL-29: each name what the code does with it proposes, taken in one edit.
                    let takes = self
                        .global_target(shown, line, token)
                        .map(|p| p.names)
                        .unwrap_or_default();
                    let mut items = vec![item("global", "Name it…", detail.into(), "G")];
                    items.extend(
                        takes
                            .iter()
                            .map(|n| item("take", &n.label(), n.fact.clone(), "")),
                    );
                    // Owner, 2026-10-16: a field of the structure it points to, where the line
                    // reads or writes through it at an offset.
                    let field_of = t
                        .global
                        .and_then(|a| self.field_through(shown, l, token, a));
                    if let Some(f) = &field_of {
                        items.push(field_item(f));
                    }
                    items.push(copy(&t.text));
                    let object = matches!(&t.said, Some(atlas_decomp::c::Said::Object { .. }));
                    let mut m = menu("global", head, items, None);
                    m.takes = takes;
                    m.field_of = field_of;
                    // ATL-55.7: a global by its address; an object exported or imported goes to the
                    // header by its NID, any other datum is read only.
                    if let Some(address) = t.global {
                        m.title = format!("{address:#x}");
                    }
                    m.destination = Some(if object { "header" } else { "reading" });
                    m.about = match (&t.reading, object) {
                        (Some(r), _) => format!("{}.", r.words),
                        (None, true) => {
                            "An object other libraries see, named by its NID.".to_string()
                        }
                        (None, false) => "A global of this library.".to_string(),
                    };
                    return Ok(m);
                }
                Ok(match t.kind {
                    // ATL-39: the name of an unexported function shown, in its own C.
                    TokenKind::Function
                        if l.call_of(t).is_none()
                            && t.text == c.name
                            && matches!(shown, Shown::Unexported { .. }) =>
                    {
                        let (mut items, named) = name_items(
                            c.address,
                            "this function, in annotations/ (this image only)",
                        );
                        items.push(copy(&t.text));
                        let mut m = menu(
                            "none",
                            format!("{} · this function, not exported", t.text),
                            items,
                            None,
                        );
                        m.named = named;
                        m.destination = Some("reading");
                        m.about =
                            "This function is not exported: a name here is a reading label.".into();
                        m
                    }
                    TokenKind::Function => {
                        let call = l.call_of(t).map(|i| &l.calls[i]);
                        call_menu(call_items(
                            &t.text,
                            call.and_then(|k| k.jump.as_ref()),
                            false,
                        ))
                    }
                    // ATL-27: a constant shown by what it reads as says its number.
                    TokenKind::Constant => menu(
                        "constant",
                        match &t.reading {
                            Some(r) => format!("{} · a constant: {}", t.text, r.words),
                            None => format!("{} · a constant", t.text),
                        },
                        vec![copy(&t.text)],
                        None,
                    ),
                    // ATL-28: what a global points at, and what that rests on.
                    TokenKind::Comment if t.reading.is_some() => menu(
                        "none",
                        t.reading
                            .as_ref()
                            .map_or_else(String::new, |r| r.words.clone()),
                        vec![copy(&t.text)],
                        None,
                    ),
                    _ => menu("none", t.text.clone(), Vec::new(), None),
                })
            }
        }
    }

    /// The types a local may be given from a list: every type names/ spells or defines, the C's
    /// fixed-width ones, and the image's structures in annotations/.
    pub(crate) fn known_types(&self, shown: &Shown) -> Vec<String> {
        let mut out: BTreeSet<String> = [
            "int8_t",
            "uint8_t",
            "int16_t",
            "uint16_t",
            "int32_t",
            "uint32_t",
            "int64_t",
            "uint64_t",
            "size_t",
            "char",
            "void *",
            "char *",
            "const char *",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let names = self.session.names();
        for f in Names::functions_of(names) {
            out.extend(f.params().iter().filter_map(|p| p.spelling.clone()));
        }
        for s in Names::structures_of(names) {
            out.insert(format!("{} *", s.structure));
            out.insert(s.structure);
        }
        // ps4-abi ABI-166: this image's own structures, from annotations/.
        let image = match shown {
            Shown::Unmeasured(u) => Some(u.image.clone()),
            _ => self.session.shown_measured().ok().cloned(),
        };
        if let Some(Some(Ok(a))) = image.map(|m| self.session.annotations_for(&m)) {
            for s in a.structures {
                out.insert(format!(
                    "{} {}",
                    if s.union { "union" } else { "struct" },
                    s.name
                ));
            }
        }
        out.into_iter().collect()
    }
}

/// An annotations file's path from its `annotations/` on: what a chip cites, never the host's
/// directories.
pub(crate) fn annotations_shown(path: &std::path::Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts
        .iter()
        .rposition(|p| p == atlas_choices::annotations::DIR)
    {
        Some(i) => parts[i..].join("/"),
        None => path.display().to_string(),
    }
}

#[cfg(test)]
#[path = "../../tests/support/jump_destinations.rs"]
mod tests;
