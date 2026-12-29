// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: the code (ps4-abi ABI-46, ABI-74, ABI-82).

use super::*;

impl Workbench {
    /// All NIDs the displayed image exports at this function start, including aliases that
    /// have no measured entry of their own.
    pub fn exports_at(&self, shown: &Shown, address: u64) -> Result<Vec<String>, String> {
        let measured = shown.measured(&self.session)?;
        self.code
            .as_ref()
            .ok_or(Self::NO_CODE)?
            .exports_at(&self.session, measured, address)
    }

    pub(crate) const NO_CODE: &'static str =
        "no module cache was looked in: the code is shown where the store's modules are";

    /// The listing of the function `shown`, or why there is none.
    pub fn code_lines(&self, shown: &Shown) -> Result<Vec<atlas_decomp::listing::Line>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        match shown {
            Shown::InImage {
                explicit: false,
                measured,
                function,
                end: None,
                ..
            } => code.read_lines_of(&self.session, measured, function),
            Shown::InImage {
                measured,
                function,
                start,
                end,
                ..
            } => match end {
                Some(end) => code.range_lines_of(&self.session, measured, *start, *end),
                None => code.export_lines(&self.session, measured, function),
            },
            Shown::Unmeasured(u) => match u.end {
                Some(end) => code.range_lines_of(&self.session, &u.image, u.start, end),
                None => code.export_lines(&self.session, &u.image, &u.function),
            },
            Shown::Unexported { start, end } => code.range_lines(&self.session, *start, *end),
            Shown::Export(nid) => code.lines(&self.session, nid),
        }
    }

    /// The image the code is read from, as a reading cites it: the measured image's
    /// name, or the store's file of a library nothing measures (its source path's last part);
    /// `None` for a caller corpus's image, which its library's id names, or where none is known.
    pub fn image_read(&self, shown: &Shown) -> Option<String> {
        let name = match shown {
            Shown::InImage { measured, .. } => measured["image"]["name"].as_str()?.to_string(),
            Shown::Unmeasured(u) if atlas_api::CorpusImage::of(&u.library).is_some() => {
                return None
            }
            Shown::Unmeasured(u) => u.source_path.rsplit('/').next()?.to_string(),
            Shown::Export(_) | Shown::Unexported { .. } => self.session.shown_measured().ok()?
                ["image"]["name"]
                .as_str()?
                .to_string(),
        };
        (!name.is_empty()).then_some(name)
    }

    /// The argument registers of the function `shown` passed along and no argument (ATL-59.15):
    /// an export's alone, the one function a person settles a count for.
    pub fn passed_along(
        &self,
        shown: &Shown,
    ) -> Result<Vec<atlas_decomp::listing::Passed>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        match shown {
            Shown::InImage {
                measured,
                function,
                end: None,
                ..
            } => code.passed_along_of(&self.session, measured, function),
            Shown::InImage { .. } => Ok(Vec::new()),
            Shown::Export(nid) => code.passed_along(&self.session, nid),
            Shown::Unmeasured(_) | Shown::Unexported { .. } => Ok(Vec::new()),
        }
    }

    /// The address of the function `shown`.
    pub fn shown_address(&self, shown: &Shown) -> Result<u64, String> {
        let nid = match shown {
            Shown::InImage { start, .. } => return Ok(*start),
            Shown::Unmeasured(u) => return Ok(u.start),
            Shown::Unexported { start, .. } => return Ok(*start),
            Shown::Export(nid) => nid,
        };
        self.session.record(nid)["address"]
            .as_str()
            .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
            .ok_or_else(|| {
                format!(
                    "measured/ records no address for {nid} at {}",
                    self.session.selection().tag()
                )
            })
    }

    /// The C of the function `shown` as read so far, or why there is none; `None` until
    /// [`Self::decompile`] reads it. Never runs the decompiler.
    pub fn c(&self, shown: &Shown) -> Option<Result<Arc<Pseudo>, String>> {
        let Some(code) = self.code.as_ref() else {
            return Some(Err(Self::NO_CODE.into()));
        };
        if let Shown::InImage {
            measured, start, ..
        } = shown
        {
            return code.decompiled_of(&self.session, measured, *start);
        }
        if let Shown::Unmeasured(u) = shown {
            return code.decompiled_of(&self.session, &u.image, u.start);
        }
        match self.shown_address(shown) {
            Ok(at) => code.decompiled(&self.session, at),
            Err(e) => Some(Err(e)),
        }
    }

    /// What decomp is told the type it knows as `name` is, in the image of the function `shown`
    /// (ATL-23), by [`Code::described`]; `None` where nothing describes it. Nothing changes.
    pub fn type_described(
        &self,
        shown: &Shown,
        name: &str,
    ) -> Result<Option<atlas_decomp::ghidra_facts::Described>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        code.described(&self.session, shown.measured(&self.session)?, name)
    }

    /// The C of the function `shown`, read by the decompiler when it was not yet (ps4-abi decision-25).
    pub fn decompile(&self, shown: &Shown) -> Result<Arc<Pseudo>, String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        if let Shown::InImage {
            measured, start, ..
        } = shown
        {
            return code.decompile_of(&self.session, measured, *start);
        }
        if let Shown::Unmeasured(u) = shown {
            return code.decompile_of(&self.session, &u.image, u.start);
        }
        code.decompile(&self.session, self.shown_address(shown)?)
    }

    /// ATL-84: the C of the caller `function` (`fn_<address>`) of the corpus image `library`
    /// names as an earlier run kept it, neither the image read nor anything decompiled or
    /// checked; `None` for a library's function or a caller none is kept of.
    pub fn kept_c(&self, library: &str, function: &str) -> Option<Arc<Pseudo>> {
        let code = self.code.as_ref()?;
        let address = u64::from_str_radix(function.strip_prefix("fn_")?, 16).ok()?;
        code.kept_c(&self.session, library, address)
    }

    /// ATL-84: whether that kept C is what decomp is told for its image now; `None` where none
    /// is kept.
    pub fn kept_current(&self, shown: &Shown) -> Option<bool> {
        let code = self.code.as_ref()?;
        match shown {
            Shown::Unmeasured(u) => code.kept_current(&self.session, &u.image, u.start),
            _ => None,
        }
    }

    /// The unexported function a label is for: the one line `line` of the listing calls, else the
    /// one listed (ps4-abi ABI-76); refused where the image lists no function start there it does not
    /// export.
    pub fn label_target(&self, shown: &Shown, line: usize) -> Result<u64, String> {
        use atlas_decomp::listing::Jump;
        let called = self.code_lines(shown).ok().and_then(|lines| {
            match lines.get(line).and_then(|l| l.jump.clone()) {
                Some(Jump::Function { address, .. }) => Some(address),
                _ => None,
            }
        });
        self.labelable(shown, called)
    }

    /// As [`Self::label_target`], for line `line` of the C: the first unexported function it calls.
    pub fn label_target_c(&self, shown: &Shown, line: usize) -> Result<u64, String> {
        self.label_on_line(shown, line, None)
    }

    /// As [`Self::label_target_c`], the unexported function at `address` the line calls or passes
    /// (ATL-25), whatever else it calls.
    pub fn label_target_on(&self, shown: &Shown, line: usize, address: u64) -> Result<u64, String> {
        self.label_on_line(shown, line, Some(address))
    }

    fn label_on_line(&self, shown: &Shown, line: usize, want: Option<u64>) -> Result<u64, String> {
        use atlas_decomp::listing::Jump;
        let called = self.c(shown).and_then(Result::ok).and_then(|p| {
            p.lines.get(line).and_then(|l| {
                l.calls.iter().find_map(|c| match c.jump {
                    Some(Jump::Function { address, .. }) if want.is_none_or(|w| w == address) => {
                        Some(address)
                    }
                    _ => None,
                })
            })
        });
        self.labelable(shown, called)
    }

    /// The local token `token` of line `line` of the C shown names (ps4-abi decision-38): the function it
    /// is in and where decomp keeps it, which is what a person's name for it is keyed by. Refused
    /// for a parameter, which an export's entry in names/ names, and for a value decomp keeps
    /// nowhere a name can be keyed by.
    pub fn local_target(
        &self,
        shown: &Shown,
        line: usize,
        token: usize,
    ) -> Result<(u64, Storage), String> {
        use atlas_decomp::decomp::TokenKind;
        let pseudo = self.decompile(shown)?;
        let t = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
        match (t.kind, t.local) {
            (TokenKind::Variable, Some(storage)) => Ok((pseudo.address, storage)),
            (TokenKind::Parameter, _) => Err(format!(
                "{} is a parameter: an export's is named in names/, with its function",
                t.text
            )),
            (TokenKind::Variable, None) => Err(format!(
                "{}: decomp keeps it in no register or stack slot a name can be keyed by",
                t.text
            )),
            _ => Err(format!("{:?} is no local of the C", t.text)),
        }
    }

    /// The value the local token `token` of line `line` of the C shown prints, where decomp merged
    /// its variable from several (ps4-abi ABI-156): the function it is in, and the register and usepoint a
    /// name for that value alone is keyed by, which decomp splits out of the variable. Refused for
    /// a variable of one value (its name is [`Self::local_target`]'s), and for a value no register
    /// holds.
    pub fn value_target(
        &self,
        shown: &Shown,
        line: usize,
        token: usize,
    ) -> Result<(u64, Storage), String> {
        let (function, _) = self.local_target(shown, line, token)?;
        let pseudo = self.decompile(shown)?;
        let t = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
        let v = t.value.and_then(|i| pseudo.values.get(i)).ok_or_else(|| {
            if pseudo.values.iter().any(|v| v.variable == t.text) {
                format!(
                    "{} is declared here, which prints none of its values: select one where it \
                     is used",
                    t.text
                )
            } else {
                format!(
                    "{} holds one value: decomp merged nothing into it, and its name is the \
                     local's",
                    t.text
                )
            }
        })?;
        let storage = v.storage.ok_or_else(|| {
            format!(
                "this value of {}: decomp keeps it in no register a name can be keyed by",
                t.text
            )
        })?;
        Ok((function, storage))
    }

    /// The address of the image's data token `token` of line `line` of the C shown names
    /// (ps4-abi ABI-153): a global decomp names by its address, or a person's structure or a field of it;
    /// and what selecting it proposes, the measured candidate range it lies in and its accesses.
    pub fn global_target(
        &self,
        shown: &Shown,
        line: usize,
        token: usize,
    ) -> Result<crate::globals::Proposal, String> {
        let pseudo = self.decompile(shown)?;
        let t = pseudo
            .lines
            .get(line)
            .and_then(|l| l.tokens.get(token))
            .ok_or_else(|| format!("line {line} of the C has no token {token}"))?;
        let address = t.global.ok_or_else(|| {
            format!(
                "{:?} names no address of the image's data: a global decomp names by its \
                 address, or a person's structure",
                t.text
            )
        })?;
        let mut proposal = self.global_at(shown, address)?;
        let measured = shown.measured(&self.session)?;
        self.label_accesses(measured, &mut proposal.accesses);
        // ATL-29: the names what the code does with it proposes.
        proposal.names = self.global_names(shown, &proposal);
        Ok(proposal)
    }

    /// The editor's object-aware resolution, also used by reading completeness.
    pub(crate) fn global_at(
        &self,
        shown: &Shown,
        address: u64,
    ) -> Result<crate::globals::Proposal, String> {
        self.global_at_if_accessed(shown, address)?
            .ok_or_else(|| crate::globals::no_proposal(address).0)
    }

    /// Preserve absence separately from failures while resolving references for submission.
    pub(crate) fn global_at_if_accessed(
        &self,
        shown: &Shown,
        address: u64,
    ) -> Result<Option<crate::globals::Proposal>, String> {
        // ATL-16: an object the image exports or imports, named in names/ by its NID.
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let object = code.object_at(&self.session, shown.measured(&self.session)?, address)?;
        let Some(mut proposal) = match object {
            Some(o) => self
                .session
                .object_proposal(address, crate::globals::ObjectInfo::of(&o))
                .map(Some)
                .map_err(|e| e.0),
            None => code.global_proposal_if_accessed(&self.session, address),
        }?
        else {
            return Ok(None);
        };
        if proposal.object.as_ref().is_some_and(|o| !o.imported) {
            if let Ok(mut global) = code.global_proposal(&self.session, address) {
                if !global.pointer.is_empty() {
                    global.object = proposal.object;
                    proposal = global;
                }
            }
        }
        Ok(Some(proposal))
    }

    /// Each access to the guard an instruction of its function's stack protector makes labelled so
    /// (ATL-24): the protector read from the instructions of the image `measured` names, by its
    /// pattern.
    pub fn label_accesses(
        &self,
        measured: &serde_json::Value,
        accesses: &mut [crate::globals::Access],
    ) {
        let Some(code) = self.code.as_ref() else {
            return;
        };
        // Only an access to the guard itself is one a stack protector makes.
        let guard = code.guard(&self.session, measured);
        let mut protectors = BTreeMap::new();
        for a in accesses
            .iter_mut()
            .filter(|a| guard.at.contains(&a.address))
        {
            let sp = protectors
                .entry(a.function)
                .or_insert_with(|| code.stack_protector(&self.session, measured, a.function));
            if sp
                .as_ref()
                .is_some_and(|sp| sp.instructions.contains(&a.at))
            {
                a.role = Some(atlas_decomp::compiler::STACK_PROTECTOR.into());
            }
        }
    }

    /// A person's name and type (none: no type) for the data object `nid` the code shown exports
    /// (`library` `None`) or imports from `library` (ATL-16), in names/ by its NID, each with the
    /// source `pick` writes, checked before anything is written. One edit: the name first, a type
    /// is given to a named object. The message.
    #[allow(clippy::too_many_arguments)]
    pub fn name_object(
        &mut self,
        shown: &Shown,
        object: (&str, Option<&str>),
        name: &str,
        ty: Option<&str>,
        structure: Option<&atlas_api::NewStructure>,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<String, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Shown::Unmeasured(_) = shown {
            return Err(FieldRefusal::whole(
                "a library nothing measures is read-only: its names/ is not this session's",
            ));
        }
        let pointer = structure.map(|s| format!("struct {} *", s.name.trim()));
        let ty = pointer
            .as_deref()
            .or(ty)
            .map(str::trim)
            .filter(|t| !t.is_empty());
        let (nid, library) = object;
        let (source, _) = self.held_source_of(
            Some(shown),
            crate::reading::entry_subject("objects", &Value::Null).1,
            "name",
            &[],
            pick,
            &self.quote_address(shown),
        )?;
        if structure.is_some() {
            if library.is_some() || name.trim().is_empty() {
                return Err(FieldRefusal::on("type", "name an exported object first"));
            }
            let code = self
                .code
                .as_ref()
                .ok_or_else(|| FieldRefusal::whole(Self::NO_CODE))?;
            let measured = self.session.shown_measured().map_err(FieldRefusal::whole)?;
            let at = code
                .exported_object_address(&self.session, measured, nid)
                .map_err(FieldRefusal::whole)?
                .ok_or_else(|| FieldRefusal::whole("exported object not found"))?;
            self.make_pointer_structure(at, structure, &source)?;
        }
        let stands = self
            .session
            .set_object(nid, library, name, ty, source)
            .map_err(|r| FieldRefusal::whole(r.0))?;
        let what = match library {
            Some(l) => format!("the object {nid} imported from {l}"),
            None => format!("the object {nid}"),
        };
        Ok(match (stands, ty) {
            (false, _) => format!("{what} named no more in names/"),
            (true, Some(t)) => format!("{what} named {} ({t}) in names/", name.trim()),
            (true, None) => format!("{what} named {} in names/", name.trim()),
        })
    }

    /// An instance at `at` of the structure `structure` of the image shown's annotations/,
    /// `count` of them, named `name` and backed by the source `pick` gives (ATL-40), in one edit:
    /// held to check's rules, the structure's fields to this instance's measured accesses among
    /// them. An empty name removes it.
    pub fn place_instance(
        &mut self,
        shown: &Shown,
        at: u64,
        structure: &str,
        name: &str,
        count: u64,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<String, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Shown::Unmeasured(_) = shown {
            return Err(FieldRefusal::whole(
                "a library nothing measures is read-only: its annotations/ is not this session's",
            ));
        }
        // Any function of the image may place it, on what any that accesses it does (atl-107.48).
        let size = self.session.shown_file().and_then(|f| {
            let read = f.read().ok()?;
            let structure = atlas_choices::annotations::type_name(structure);
            read.structure(structure)?.size.checked_mul(count)
        });
        let over = size.map(|size| vec![(at, at.saturating_add(size))]);
        let over = over.unwrap_or_default();
        let (source, _) = self.held_source_over(
            &over,
            Some(shown),
            crate::reading::entry_subject("globals", &Value::Null).1,
            "name",
            &["type".into()],
            pick,
            &self.quote_address(shown),
        )?;
        let stands = self
            .session
            .set_global_instance(at, structure, name, count)
            .map_err(|r| FieldRefusal::whole(r.0))?;
        if !stands {
            return Ok(format!("{at:#x}: no instance"));
        }
        self.session
            .shown_annotations()
            .and_then(|mut f| f.source_global(at, source))
            .map_err(|r| FieldRefusal::whole(r.0))?;
        let (array, rests) = if count > 1 {
            let file = self.session.shown_file();
            let rests = file.and_then(|f| f.count_rests_on(at));
            (
                format!(", an array of {count}"),
                rests.map_or_else(String::new, |why| format!("; {why}")),
            )
        } else {
            Default::default()
        };
        Ok(format!(
            "{} at {at:#x}: an instance of {structure}{array}, in annotations/{rests}",
            name.trim()
        ))
    }

    /// A variable of its own at `at` of the image shown's annotations/, `size` bytes (its type's
    /// where the file can size it), named `name` and typed `ty` (none: no type), both backed by the
    /// source `pick` gives, in one edit: a new one, the one there renamed or retyped, an instance
    /// there made one value. An empty name takes away whatever global is named at `at`. Held to
    /// check's rules as it is made.
    #[allow(clippy::too_many_arguments)]
    pub fn name_variable(
        &mut self,
        shown: &Shown,
        at: u64,
        size: u64,
        name: &str,
        ty: Option<&str>,
        structure: Option<&atlas_api::NewStructure>,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<String, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Shown::Unmeasured(_) = shown {
            return Err(FieldRefusal::whole(
                "a library nothing measures is read-only: its annotations/ is not this session's",
            ));
        }
        let name = name.trim();
        let ty = ty.map(str::trim).filter(|t| !t.is_empty());
        if name.is_empty() {
            let was = self
                .session
                .shown_file()
                .and_then(|f| f.global_name(at))
                .ok_or_else(|| FieldRefusal::whole(format!("no global is named at {at:#x}")))?;
            self.session
                .set_global_scalar(at, size, "", None)
                .map_err(|r| FieldRefusal::whole(r.0))?;
            return Ok(format!(
                "{was} at {at:#x} named no more: its bytes are unnamed again"
            ));
        }
        // Owner, 2026-10-16: the structure it points to made with it, no instance and no field,
        // the variable typed a pointer to it.
        let pointer = structure.map(|s| format!("struct {} *", s.name.trim()));
        let ty = pointer.as_deref().or(ty);
        let also: Vec<String> = ty.map(|_| vec!["type".to_string()]).unwrap_or_default();
        let (source, _) = self.held_source_of(
            Some(shown),
            crate::reading::entry_subject("globals", &Value::Null).1,
            "name",
            &also,
            pick,
            &self.quote_address(shown),
        )?;
        let fields = self.make_pointer_structure(at, structure, &source)?;
        self.session
            .set_global_scalar(at, size, name, ty)
            .map_err(|r| FieldRefusal::whole(r.0))?;
        self.session
            .shown_annotations()
            .and_then(|mut f| f.source_global(at, source))
            .map_err(|r| FieldRefusal::whole(r.0))?;
        let mut said = match ty {
            Some(t) => format!("{name} at {at:#x}: one value, {t}, in annotations/"),
            None => format!("{name} at {at:#x}: one value, in annotations/"),
        };
        if let Some(s) = structure {
            said.push_str(&format!(
                "; {} made, a structure of this image it points to, {}, {}",
                s.name.trim(),
                if s.observed {
                    format!("{} observed fields", fields.len())
                } else {
                    "no field yet".into()
                },
                match s.size {
                    Some(n) => format!("{n} bytes"),
                    None => "its size not known until its fields say".into(),
                }
            ));
        }
        // Owner, 2026-10-16: a type the decompiler is told nothing of is kept, as annotations/
        // keeps any type, and said: the C names the variable as a word of its size.
        if let Some(held) = ty.and_then(atlas_api::held_type) {
            let card = crate::api::code::type_card(&held, |n| self.type_described(shown, n));
            if card.is_ok_and(|c| c.untold()) {
                said.push_str(&format!(
                    "; the decompiler is told no type {held} (no structure of this image, no \
                     header, no set lays it out), so the C reads {name} as a word of its {size} \
                     bytes: a pointer to a structure not defined yet is `struct {held} *`, or \
                     define {held} as a structure"
                ));
            }
        }
        Ok(said)
    }

    fn make_pointer_structure(
        &mut self,
        at: u64,
        structure: Option<&atlas_api::NewStructure>,
        source: &Value,
    ) -> Result<Vec<(u64, u64)>, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        let fields = if structure.is_some_and(|s| s.observed) {
            let code = self
                .code
                .as_ref()
                .ok_or_else(|| FieldRefusal::whole(Self::NO_CODE))?;
            let p = code
                .global_proposal(&self.session, at)
                .map_err(FieldRefusal::whole)?;
            let accesses: Vec<_> = p
                .pointer
                .iter()
                .map(|a| atlas_api::GlobalPointerAccess {
                    loaded_at: a.loaded_at,
                    function: a.function,
                    at: a.at,
                    offset: a.offset,
                    width: a.width,
                    kind: atlas_api::TouchKind::Read,
                })
                .collect();
            if structure.is_some_and(|s| s.size.is_some()) {
                return Err(FieldRefusal::on(
                    "type",
                    "an observed structure's size stays unknown",
                ));
            }
            atlas_api::pointer_fields(&accesses).map_err(|why| FieldRefusal::on("type", why))?
        } else {
            Vec::new()
        };
        if let Some(s) = structure {
            let made = s.name.trim();
            let mut file = self
                .session
                .shown_annotations()
                .map_err(|r| FieldRefusal::whole(r.0))?;
            if file
                .annotations()
                .is_ok_and(|a| a.structures.iter().any(|x| x.name == made))
            {
                return Err(FieldRefusal::on(
                    "type",
                    format!("{made} is a structure of this image already: type it struct {made} *"),
                ));
            }
            file.set_structure(made, s.size)
                .map_err(|r| FieldRefusal::on("type", r.0))?;
            let mut for_structure = source.clone();
            for_structure["for"] = serde_json::json!(["structure"]);
            file.source_structure(made, for_structure)
                .map_err(|r| FieldRefusal::on("type", r.0))?;
            for &(offset, width) in &fields {
                file.reshape(
                    made,
                    &crate::annotations::Reshape::Field {
                        offset,
                        size: width,
                        name: format!("field_{offset:#x}"),
                        ty: None,
                        source: Some(source.clone()),
                    },
                )
                .map_err(|(_, r)| FieldRefusal::on("type", r.0))?;
            }
        }
        Ok(fields)
    }

    pub(crate) fn labelable(&self, shown: &Shown, called: Option<u64>) -> Result<u64, String> {
        let listed = match shown {
            Shown::Unexported { start, .. }
            | Shown::InImage {
                start,
                end: Some(_),
                ..
            } => Some(*start),
            _ => None,
        };
        let address = called
            .or(listed)
            .ok_or("a label names an unexported function: a line calling a fn_, or one listed")?;
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        if code.is_unexported(&self.session, address)? {
            Ok(address)
        } else {
            Err(format!(
                "{address:#x} is no function start the image lists without exporting it: nothing \
                 to label"
            ))
        }
    }
}
