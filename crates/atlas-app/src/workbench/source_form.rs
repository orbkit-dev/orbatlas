// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: the source form (ps4-abi ABI-136.19).

use super::*;
use crate::reading::ReadingAbout;

impl Workbench {
    /// A source held to its image, as `check` holds it: ATL-84's corpus lookup and the
    /// shared instruction-start rule for people and models, with model scope and quotation.
    /// `None` when it holds or when its kind needs no image check.
    pub(crate) fn source_refusal(
        &self,
        source: &Value,
        shown: Option<&Shown>,
        about: ReadingAbout,
    ) -> Option<crate::source_form::FieldRefusal> {
        self.source_refusal_at(
            source,
            shown.map(|s| self.shown_address(s)).transpose(),
            about,
            shown.and_then(Shown::nid),
        )
    }

    /// The same evidence check for a resolved subject, including a persisted entry with none.
    pub(crate) fn source_refusal_at(
        &self,
        source: &Value,
        described: crate::reading::Subject,
        about: ReadingAbout,
        export: Option<&str>,
    ) -> Option<crate::source_form::FieldRefusal> {
        use crate::corpus_source::{Corpora, Verdict};
        use crate::source_form::FieldRefusal;
        let image = crate::reading::source_image(source)?;
        let kind = source["kind"].as_str().unwrap_or("");
        let Some(corpus) = source["corpus"].as_str() else {
            if !matches!(kind, "reading" | "model-reading") {
                return None;
            }
            let verdict = self.code.as_ref().map_or_else(
                || Verdict::Unverified(Self::NO_CODE.into()),
                |code| code.reading_verdict(&self.session, source, described, about, export),
            );
            return match verdict {
                Verdict::Holds => None,
                Verdict::Refused { field, why, .. } => Some(FieldRefusal::on(field, why)),
                Verdict::Unverified(why) => Some(FieldRefusal::on("image", why)),
            };
        };
        let Some(store) = self.xrefs.as_ref().and_then(Xrefs::store) else {
            return Some(FieldRefusal::on(
                "corpus",
                format!(
                    "no store's corpora are read here: a source in the corpus {corpus} is held to \
                     them"
                ),
            ));
        };
        let platform = self.session.measured()["image"]["platform"]
            .as_str()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
            .to_string();
        let at = source["at"]
            .as_str()
            .and_then(|a| a.strip_prefix("0x"))
            .and_then(|h| u64::from_str_radix(h, 16).ok());
        let mut corpora = self.corpora.borrow_mut();
        let read = corpora
            .entry((store.to_path_buf(), platform.clone()))
            .or_insert_with(|| Corpora::of(store, &platform));
        let verdict = if kind == "reading" {
            read.reading_about(corpus, image, source, about)
        } else {
            read.verify(corpus, image, at)
        };
        match verdict {
            Verdict::Holds => None,
            Verdict::Refused { field, why, .. } => Some(FieldRefusal::on(field, why)),
            Verdict::Unverified(why) => Some(FieldRefusal::on("image", why)),
        }
    }

    /// [`Self::source_refusal`] of the source of the value `value` of a set that is the type of
    /// `uses`: one read in an image that is none of the library's is held to those fields
    /// (atl-107.96). A person's holds too where what the instruction compares was not followed;
    /// check says that it was not.
    pub(crate) fn value_refusal(
        &self,
        source: &Value,
        shown: Option<&Shown>,
        about: ReadingAbout,
        value: i64,
        uses: &[crate::reading::field::FieldUse],
    ) -> Option<crate::source_form::FieldRefusal> {
        use crate::reading::field::{is_foreign, value_read, Held};
        use crate::source_form::FieldRefusal;
        let whole = self.session.original_measurement.as_ref();
        let measured = whole.or_else(|| self.session.shown_measured().ok());
        let (Some(code), Some(measured), false) = (&self.code, measured, uses.is_empty()) else {
            return self.source_refusal(source, shown, about);
        };
        if !is_foreign(source, measured) {
            return self.source_refusal(source, shown, about);
        }
        let root = self.session.annotations_root.as_deref();
        let root = root.and_then(std::path::Path::parent);
        match value_read(code, source, value, uses, measured, root) {
            Held::Holds | Held::NotFollowed(_) => None,
            Held::Refused { field, why, .. } => Some(FieldRefusal::on(field, why)),
            Held::Unread(why) => Some(FieldRefusal::on("image", why)),
        }
    }

    /// What a model's reading at `source`, in the image shown, does with a number for the set
    /// `set`: what each value that cites it is held to (atl-107.93). `None` for another source: a
    /// person's is taken as it is, and check says that it is not verified; one in another image is
    /// held to its field ([`Self::value_refusal`]).
    pub(crate) fn number_read(
        &self,
        set: &str,
        source: &Value,
        shown: &Shown,
    ) -> Option<Result<crate::reading::number::Read, String>> {
        use crate::reading::{field::is_foreign, number};
        let code = self.code.as_ref()?;
        let measured = self.session.shown_measured().ok()?;
        let whole = self.session.original_measurement.as_ref();
        let model = source["kind"] == "model-reading" && source.get("corpus").is_none();
        if !model || is_foreign(source, whole.unwrap_or(measured)) {
            return None;
        }
        let at = source["at"].as_str().and_then(crate::reading::at)?;
        let names = self.session.names();
        let files = self.session.annotation_documents.borrow();
        let files: Vec<_> = files.values().cloned().collect();
        let annotations = crate::reading::of_image(&files, measured);
        let applies = |entry: &Value| {
            crate::versions::entry_at_firmware(names, "structures", entry, measured)
        };
        let uses = number::uses(names, measured, set, &annotations, applies);
        let base = number::base(names, set);
        let described = self.shown_address(shown).map(Some);
        Some(code.reading_image(measured, |image, evidence| {
            number::read(image, evidence, at, &uses, base, described)
        }))
    }

    /// The fields of the library's structures, at the version shown, whose type is `set`.
    pub(crate) fn field_uses(&self, set: &str) -> Vec<crate::reading::field::FieldUse> {
        let names = self.session.names();
        let Ok(measured) = self.session.shown_measured() else {
            return Vec::new();
        };
        crate::reading::field::field_uses(names, measured, set, |entry| {
            crate::versions::entry_at_firmware(names, "structures", entry, measured)
        })
    }

    /// [`Session::source_of`], a source in a caller corpus held to the store (ATL-84,
    /// [`Self::source_refusal`]): every source a pick of the workbench writes is made here.
    pub(crate) fn held_source_of(
        &self,
        shown: Option<&Shown>,
        about: ReadingAbout,
        part: &str,
        also: &[String],
        pick: &serde_json::Map<String, Value>,
        quote: &dyn Fn(u64) -> Option<String>,
    ) -> Result<(Value, Option<String>), crate::source_form::FieldRefusal> {
        self.held_source_over(&[], shown, about, part, also, pick, quote)
    }

    /// [`Self::held_source_of`] for a structure laid over `ranges` of the image's data: a source
    /// read in any function that accesses them holds as one read in the function shown does
    /// (atl-107.48).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn held_source_over(
        &self,
        ranges: &[(u64, u64)],
        shown: Option<&Shown>,
        about: ReadingAbout,
        part: &str,
        also: &[String],
        pick: &serde_json::Map<String, Value>,
        quote: &dyn Fn(u64) -> Option<String>,
    ) -> Result<(Value, Option<String>), crate::source_form::FieldRefusal> {
        let (source, quoted) = self.session.source_of(part, also, pick, quote)?;
        let refusal = self
            .source_refusal(&source, shown, about)
            .and_then(|r| self.refusal_over(ranges, &source, about, r));
        match refusal {
            Some(r) => Err(r),
            None => Ok((source, quoted)),
        }
    }

    /// The ranges of data the line `target` is about, beside the code shown.
    fn laid_over(&self, target: &Target) -> &[(u64, u64)] {
        match target {
            Target::Structure { .. } | Target::StructureSource => &self.structure_over,
            _ => &[],
        }
    }

    /// `refusal`, unless `source` is read in a function that accesses `ranges`, by measured/, or
    /// through an element's address that a function gives it, by the image read (atl-107.84).
    fn refusal_over(
        &self,
        ranges: &[(u64, u64)],
        source: &Value,
        about: ReadingAbout,
        refusal: crate::source_form::FieldRefusal,
    ) -> Option<crate::source_form::FieldRefusal> {
        let at = source["at"].as_str().and_then(crate::reading::at);
        let (Some(at), Ok(measured)) = (at, self.session.shown_measured()) else {
            return Some(refusal);
        };
        let file = self.session.read_annotations_file(measured).ok().flatten();
        let given = ranges
            .iter()
            .zip(std::iter::repeat(file.as_deref()))
            .filter_map(|(&(start, end), file)| Some(file?.reached_through_calls(start..end)))
            .flatten();
        let functions: std::collections::BTreeSet<u64> = ranges
            .iter()
            .flat_map(|&(start, end)| {
                atlas_choices::annotations::accesses_touching(&measured["globals"], start, end)
            })
            .filter_map(|(_, a)| a["function"].as_str().and_then(crate::reading::at))
            .chain(given)
            .collect();
        // The one it can be in is the last that starts before it.
        let own = functions.range(..=at).next_back();
        if own.is_some_and(|own| {
            self.source_refusal_at(source, Ok(Some(*own)), about, None)
                .is_none()
        }) {
            return None;
        }
        if functions.is_empty() || !refusal.message.contains("is outside function") {
            return Some(refusal);
        }
        let mut named: Vec<String> = functions.iter().map(|f| format!("fn_{f:x}")).collect();
        let more = named.len().saturating_sub(8);
        named.truncate(8);
        if more > 0 {
            named.push(format!("{more} more"));
        }
        Some(crate::source_form::FieldRefusal {
            message: format!(
                "{}. Cite an instruction of a function that accesses the data the structure is \
                 laid over ({}; `xrefs` with `data` lists each access)",
                refusal.message,
                named.join(", ")
            ),
            ..refusal
        })
    }

    /// [`Session::check_pick`], a source in a caller corpus held to the store (ATL-84).
    pub fn check_pick(
        &self,
        part: &str,
        also: &[String],
        pick: &serde_json::Map<String, Value>,
        quote: &dyn Fn(u64) -> Option<String>,
    ) -> crate::source_form::Checked {
        self.check_pick_on(None, part, also, pick, quote)
    }

    fn check_pick_on(
        &self,
        subject: Option<(&Shown, Sourced)>,
        part: &str,
        also: &[String],
        pick: &serde_json::Map<String, Value>,
        quote: &dyn Fn(u64) -> Option<String>,
    ) -> crate::source_form::Checked {
        let checked = self.session.check_pick(part, also, pick, quote);
        match checked.source.as_ref().and_then(|s| {
            self.source_refusal(
                s,
                subject.map(|(shown, _)| shown),
                if let Some((_, what)) = subject {
                    let also = also
                        .iter()
                        .filter_map(|p| crate::source_form::parse_part(p));
                    crate::reading::signature_about(std::iter::once((what, part)).chain(also))
                } else if part == "binding" {
                    ReadingAbout::Code
                } else {
                    crate::reading::entry_subject("structures", &Value::Null).1
                },
            )
        }) {
            Some(r) => crate::source_form::Checked {
                source: None,
                cited: None,
                line: None,
                quote: None,
                refused: Some(r),
            },
            None => checked,
        }
    }

    /// The form asking the source of `part` (`doc`, `0.name`, `arity`) of function `nid`,
    /// with `page` (`name(section)`, a search's) among its FreeBSD pages
    /// ([`Session::source_form`]); the callers are [`Self::sites`], asked only where the part
    /// accepts a call site.
    pub fn source_form(
        &mut self,
        nid: &str,
        part: &str,
        page: Option<&str>,
    ) -> Result<crate::source_form::Form, String> {
        self.source_form_with(nid, part, page, true)
    }

    /// [`Self::source_form`], the call sites asked only with `sites` (ATL-56.2: reading every
    /// call site of a function takes seconds on libkernel, and a step list's offered line needs
    /// them only where the form has no source to reuse and no reading). Without them the
    /// call-site kind is offered as where none could be read.
    pub fn source_form_with(
        &mut self,
        nid: &str,
        part: &str,
        page: Option<&str>,
        sites: bool,
    ) -> Result<crate::source_form::Form, String> {
        let (what, part) = crate::source_form::parse_part(part)
            .ok_or_else(|| format!("{part:?} is no part a source backs"))?;
        let callers = if sites && crate::source_form::accepts(part, "call-site") {
            self.sites(nid)
                .map(|s| s.rows.iter().map(crate::xrefs::Row::offer).collect())
        } else {
            Err(String::new())
        };
        Ok(self.session.source_form(nid, what, part, page, callers))
    }

    /// What of annotations/ the source line `target` asks for (ps4-abi ABI-136.24): the part check holds it
    /// by, the word its `for` writes, the form's title and the address a reading cites first.
    /// `None` for a target that is no source line of annotations/.
    pub(crate) fn annotation_part(
        &self,
        shown: &Shown,
        target: &Target,
    ) -> Option<crate::source_form::AnnotationPart> {
        use crate::source_form::AnnotationPart;
        let word = |p: Part| if p == Part::Type { "type" } else { "name" };
        let scalar = |at: u64| self.session.global_scalar(at).is_some();
        Some(match *target {
            Target::LabelSource { address } => AnnotationPart {
                part: "name",
                for_word: "name",
                title: format!("the name of fn_{address:x}"),
                at: Some(address),
            },
            Target::LocalSource {
                function,
                storage,
                part,
            } => AnnotationPart {
                part: word(part),
                for_word: word(part),
                title: format!(
                    "the {} of the local at {storage} of {:#x}",
                    word(part),
                    function
                ),
                at: Some(match storage {
                    Storage::Register { at, .. } => at,
                    Storage::Stack { .. } => function,
                }),
            },
            Target::GlobalSource { at } => AnnotationPart {
                part: "name",
                for_word: if scalar(at) { "name" } else { "structure" },
                title: format!("the name of the global at {at:#x}"),
                at: Some(at),
            },
            Target::GlobalFieldSource { at, offset, part } => AnnotationPart {
                part: word(part),
                for_word: word(part),
                title: format!("the {} of the field +{offset} at {at:#x}", word(part)),
                at: Some(at + offset),
            },
            Target::GlobalScalarSource { at, part } => AnnotationPart {
                part: word(part),
                for_word: word(part),
                title: format!("the {} of the scalar at {at:#x}", word(part)),
                at: Some(at),
            },
            Target::StructureSource => AnnotationPart {
                part: "name",
                for_word: "structure",
                title: format!(
                    "the structure {}",
                    self.structure_named.as_deref().unwrap_or("just named")
                ),
                at: self.shown_address(shown).ok(),
            },
            _ => return None,
        })
    }

    /// The source form of a line of annotations/ a name asked for next (ps4-abi ABI-136.24): the one form
    /// (ps4-abi ABI-136.19), its subject the line `target`.
    pub fn annotation_source_form(
        &mut self,
        shown: &Shown,
        target: Target,
    ) -> Result<crate::source_form::Form, String> {
        let mut what = self
            .annotation_part(shown, &target)
            .ok_or("that is no source line of annotations/")?;
        what.at = self
            .reading_pick(shown, &target)
            .and_then(|p| p["at"].as_str().and_then(crate::reading::at));
        let nid = shown.nid().map(str::to_string);
        let callers = match &nid {
            Some(n) => self.sites(n),
            None => Err("the code shown is no export: no call sites of it are listed".into()),
        }
        .map(|s| s.rows.iter().map(crate::xrefs::Row::offer).collect());
        Ok(self
            .session
            .annotation_source_form(&what, nid.as_deref(), callers))
    }

    pub(crate) fn evidence_about(target: &Target) -> ReadingAbout {
        match target {
            Target::Global { .. }
            | Target::GlobalSource { .. }
            | Target::GlobalField { .. }
            | Target::GlobalFieldSource { .. }
            | Target::GlobalScalar { .. }
            | Target::GlobalScalarSource { .. } => {
                crate::reading::entry_subject("globals", &Value::Null).1
            }
            Target::Structure { .. }
            | Target::StructureSource
            | Target::StructureName
            | Target::Field { .. } => crate::reading::entry_subject("structures", &Value::Null).1,
            _ => ReadingAbout::Code,
        }
    }

    pub(crate) fn evidence_subject(shown: &Shown, target: &Target) -> Shown {
        let address = match target {
            Target::Label { address } | Target::LabelSource { address } => Some(*address),
            Target::Local { function, .. } | Target::LocalSource { function, .. } => {
                Some(*function)
            }
            _ => None,
        };
        address.map_or_else(
            || shown.clone(),
            |start| Shown::Unexported { start, end: start },
        )
    }

    /// The source `pick` writes for the line `target` of annotations/, its `for` the line's own.
    pub(crate) fn annotation_source(
        &self,
        shown: &Shown,
        target: &Target,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<(Value, Option<String>), crate::source_form::FieldRefusal> {
        let what = self.annotation_part(shown, target).ok_or_else(|| {
            crate::source_form::FieldRefusal::whole("that is no source line of annotations/")
        })?;
        let subject = Self::evidence_subject(shown, target);
        let (mut source, quote) = self.held_source_over(
            self.laid_over(target),
            Some(&subject),
            Self::evidence_about(target),
            what.part,
            &[],
            pick,
            &self.quote_address(shown),
        )?;
        source["for"] = serde_json::json!([what.for_word]);
        Ok((source, quote))
    }

    /// What `pick` would write as the source of the line `target` of annotations/, as the form
    /// shows it.
    pub fn check_annotation_source(
        &self,
        shown: &Shown,
        target: &Target,
        pick: &serde_json::Map<String, Value>,
    ) -> crate::source_form::Checked {
        match self.annotation_source(shown, target, pick) {
            Ok((source, quote)) => crate::source_form::Checked {
                cited: Some(crate::cite::cite(&source, self.session.freebsd_trees())),
                line: Some(atlas_choices::names::source_line(&source)),
                source: Some(source),
                quote,
                refused: None,
            },
            Err(r) => crate::source_form::Checked {
                source: None,
                cited: None,
                line: None,
                quote: None,
                refused: Some(r),
            },
        }
    }

    /// The line `target` of annotations/ sourced by `pick`, through the edit that writes it, as
    /// every source of annotations/ is (ps4-abi ABI-136.24): a field refused by name.
    pub fn annotation_sourced(
        &mut self,
        shown: &Shown,
        target: Target,
        pick: &serde_json::Map<String, Value>,
    ) -> Result<Committed, crate::source_form::FieldRefusal> {
        let (source, _) = self.annotation_source(shown, &target, pick)?;
        let text = crate::source_form::source_text(&source);
        self.commit(On::Code(shown), target, &text)
            .map_err(crate::source_form::FieldRefusal::whole)
    }

    /// The pick "code I read" for the line `target` of annotations/: the image shown at the address
    /// its form offers first (the line the name is read at). `None` where no address is known.
    pub fn reading_pick(
        &self,
        shown: &Shown,
        target: &Target,
    ) -> Option<serde_json::Map<String, Value>> {
        let at = self.annotation_part(shown, target)?.at?;
        let m = self.session.shown_measured().ok()?;
        let image = m["image"]["name"].as_str().filter(|s| !s.is_empty())?;
        let mut pick = serde_json::Map::new();
        pick.insert("kind".into(), "reading".into());
        pick.insert("image".into(), image.into());
        pick.insert("at".into(), format!("{at:#x}").into());
        if self
            .source_refusal(
                &Value::Object(pick.clone()),
                Some(shown),
                Self::evidence_about(target),
            )
            .is_some()
        {
            // If the suggested address is not readable evidence, offer the first
            // instruction of the function being read.
            let at = self
                .code_lines(shown)
                .ok()?
                .iter()
                .find_map(|line| line.address)?;
            pick.insert("at".into(), format!("{at:#x}").into());
        }
        Some(pick)
    }

    /// An edit of annotations/ from the code view, and the source its line asks next written with
    /// it in the same call (owner, 2026-09-30): [`SourceWith::Read`] the reading of the image at the
    /// line's address, [`SourceWith::Pick`] a pick of the one source form, [`SourceWith::Ask`] left
    /// asked as `then`, as it is where no address is known. A pick is checked before anything is
    /// written, so a refused one leaves the session as it was.
    pub fn commit_annotation(
        &mut self,
        shown: &Shown,
        target: Target,
        text: &str,
        with: &SourceWith,
    ) -> Result<AnnotationCommitted, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let SourceWith::Pick(pick) = with {
            let part = match target {
                Target::Local { part, .. }
                | Target::GlobalField { part, .. }
                | Target::GlobalScalar { part, .. }
                    if part == Part::Type =>
                {
                    "type"
                }
                _ => "name",
            };
            let subject = Self::evidence_subject(shown, &target);
            self.held_source_over(
                self.laid_over(&target),
                Some(&subject),
                Self::evidence_about(&target),
                part,
                &[],
                pick,
                &self.quote_address(shown),
            )?;
        }
        let done = self
            .commit(On::Code(shown), target, text)
            .map_err(FieldRefusal::whole)?;
        let asked = done
            .then
            .as_ref()
            .map(|(t, _)| *t)
            .filter(|t| self.annotation_part(shown, t).is_some());
        let pick = match (with, &asked) {
            (SourceWith::Pick(p), Some(_)) => Some(p.clone()),
            (SourceWith::Read, Some(t)) => self.reading_pick(shown, t),
            _ => None,
        };
        let (Some(line), Some(pick)) = (asked, pick) else {
            return Ok(AnnotationCommitted {
                committed: done,
                sourced: None,
            });
        };
        let title = self
            .annotation_part(shown, &line)
            .map(|w| w.title)
            .unwrap_or_default();
        let (source, _) = self.annotation_source(shown, &line, &pick)?;
        let cited = crate::cite::cite(&source, self.session.freebsd_trees());
        self.annotation_sourced(shown, line, &pick)?;
        Ok(AnnotationCommitted {
            committed: Committed {
                message: format!("{title} set · source: {}", cited.label),
                then: None,
            },
            sourced: Some(SourceLine {
                target: line,
                cited,
            }),
        })
    }

    /// One pending-code trial, including resolution: save before any read and restore on refusal
    /// as well as success. Both API edits and local fields use the session's trial runner.
    pub(crate) fn trial<S, K, R, E>(
        state: &mut S,
        keep: impl FnOnce(&mut S) -> Result<K, E>,
        edit: impl FnOnce(&mut S) -> Result<(), E>,
        read: impl FnOnce(&mut S) -> Result<R, E>,
        restore: impl FnOnce(&mut S, K) -> Result<(), E>,
    ) -> Result<R, E> {
        let kept = keep(state)?;
        Session::trial(state, edit, read, |s| restore(s, kept))
    }

    /// The C of the function shown as it would read with the local token `token` of line `line`
    /// given each of `parts` (its name, its type) (ps4-abi ABI-136.24): decomp's own C, the edits tried on
    /// the session's annotations and put back, so nothing of them is kept. Read once per pending
    /// value and what it rests on.
    pub fn trial_local(
        &mut self,
        shown: &Shown,
        (line, token): (usize, usize),
        parts: &[(Part, String)],
    ) -> Result<Arc<Pseudo>, TrialRefused> {
        let plain = |why: String| TrialRefused { part: None, why };
        if let Shown::Unmeasured(_) = shown {
            return Err(plain(
                "a library nothing measures is read-only: no trial".into(),
            ));
        }
        let (function, storage) = self.local_target(shown, line, token).map_err(plain)?;
        let parts: Vec<(Part, String)> = parts
            .iter()
            .map(|(p, t)| (*p, t.trim().to_string()))
            .collect();
        let key = (
            Code::key(
                &self.session,
                self.session.shown_measured().map_err(plain)?,
                &Default::default(),
            ),
            function,
            storage.to_string(),
            format!("{parts:?}"),
        );
        if let Some(done) = self.trials.borrow().get(&key) {
            return done.clone();
        }
        let at = self.shown_address(shown).map_err(plain)?;
        let code = self.code.as_ref().ok_or(plain(Self::NO_CODE.into()))?;

        // ATL-55.7: the part the session refused, so the refusal is drawn under its field.
        let failed = std::cell::Cell::new(None);
        let result = Self::trial(
            &mut self.session,
            |s| Ok((s.trial_point(), code.trial_reader())),
            |s| {
                // The name first: a type is given to a named local.
                let mut ordered = parts.clone();
                ordered.sort_by_key(|(p, _)| *p != Part::Name);
                for (p, t) in &ordered {
                    failed.set(Some(*p));
                    s.set_local(function, storage, *p, t)?;
                }
                failed.set(None);
                Ok(())
            },
            |s| {
                let measured = s.shown_measured().map_err(crate::Refusal)?.clone();
                code.decompile_of(s, &measured, at).map_err(crate::Refusal)
            },
            |s, (point, reader)| {
                let restored = s.back_to(point).map_err(crate::Refusal);
                code.restore_reader(reader);
                restored
            },
        )
        .map_err(|r| TrialRefused {
            part: failed.get(),
            why: r.0,
        });
        self.trials.borrow_mut().insert(key, result.clone());
        result
    }

    /// The instruction at an address of the code shown, where its listing holds it.
    pub(crate) fn quote_address(&self, shown: &Shown) -> impl Fn(u64) -> Option<String> {
        let lines = self.code_lines(shown).unwrap_or_default();
        move |address| {
            lines
                .iter()
                .find(|l| l.address == Some(address))
                .map(|l| format!("{address:#x}  {}", l.text().trim()))
        }
    }

    /// What `pick` would write as the source of `part`, and of `also` ([`Session::check_pick`]).
    /// The code quoted is function `nid`'s.
    pub fn check_source(
        &self,
        nid: &str,
        part: &str,
        also: &[String],
        pick: &serde_json::Map<String, Value>,
    ) -> Result<crate::source_form::Checked, String> {
        let (what, part) = crate::source_form::parse_part(part)
            .ok_or_else(|| format!("{part:?} is no part a source backs"))?;
        let shown = Shown::Export(nid.to_string());
        Ok(self.check_pick_on(
            Some((&shown, what)),
            part,
            also,
            pick,
            &self.quote_address(&shown),
        ))
    }

    /// `text` for `target` of function `nid` set with the source `pick` makes, in one edit
    /// (ps4-abi ABI-136.19): the source written on the part `target` sets and on `also`, the other parts of
    /// the entry it backs too. A target `source` sets only the source of a part already written.
    /// ⚠ Nothing is kept where any of it is refused: the field refused is named.
    pub fn sourced(
        &mut self,
        nid: &str,
        target: Target,
        text: &str,
        pick: &serde_json::Map<String, Value>,
        also: &[String],
    ) -> Result<Committed, crate::source_form::FieldRefusal> {
        use crate::source_form::{parse_part, FieldRefusal};
        let (what, part, sets) = match target {
            Target::Source { what, part } => (what, part, false),
            t => match source_after(t) {
                Some((what, part)) => (what, part, true),
                None => {
                    return Err(FieldRefusal::whole(
                        "that line needs no source: its commit sets it",
                    ))
                }
            },
        };
        if matches!(what, Sourced::Structure | Sourced::Field(_)) {
            return Err(FieldRefusal::whole(
                "a layout's source is set on the Layouts screen",
            ));
        }
        if sets && text.trim().is_empty() {
            return Err(FieldRefusal::on(
                "text",
                format!("write the {part} first; an empty one is removed by its line alone"),
            ));
        }
        // A source of the variadic backs the mark, which the edit `variadic` alone sets.
        if target != Target::Variadic
            && also.iter().any(|a| a == "variadic")
            && !self.session.declares_variadic(nid)
        {
            return Err(FieldRefusal::on(
                "also",
                self.session.not_declared_variadic(nid),
            ));
        }
        let shown = Shown::Export(nid.to_string());
        // Every source made first, before anything is set: a refused field keeps nothing.
        let mine: Vec<String> = also
            .iter()
            .filter(|a| parse_part(a).map(|(w, _)| w) == Some(what))
            .cloned()
            .collect();
        let (source, _) = self.held_source_of(
            Some(&shown),
            crate::reading::signature_about(
                std::iter::once(part)
                    .chain(mine.iter().map(|p| p.rsplit('.').next().unwrap_or(p)))
                    .map(|part| (what, part)),
            ),
            part,
            &mine,
            pick,
            &self.quote_address(&shown),
        )?;
        let mut others: Vec<(Sourced, Value)> = Vec::new();
        for a in also.iter().filter(|a| !mine.contains(a)) {
            let (w, p) = parse_part(a).ok_or_else(|| {
                FieldRefusal::on("also", format!("{a:?} is no part of the entry"))
            })?;
            let (s, _) = self.held_source_of(
                Some(&shown),
                crate::reading::signature_about([(w, p)]),
                p,
                &[],
                pick,
                &|_| None,
            )?;
            others.push((w, s));
        }
        let before = self.session.snapshot();
        let done = self.set_all(sets.then_some((target, text)), nid, what, &source, others);
        if let Err(r) = done {
            self.session.restore(before);
            return Err(r);
        }
        let cited = crate::cite::cite(&source, self.session.freebsd_trees());
        Ok(Committed::done(format!(
            "{part} set, citing {}",
            cited.label
        )))
    }

    /// The text, then each source: the steps of [`Self::sourced`], stopped at the first refused.
    pub(crate) fn set_all(
        &mut self,
        text: Option<(Target, &str)>,
        nid: &str,
        what: Sourced,
        source: &Value,
        others: Vec<(Sourced, Value)>,
    ) -> Result<(), crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Some((target, text)) = text {
            self.commit_text(On::Function(nid), target, text)
                .map_err(|e| FieldRefusal::on("text", e))?;
        }
        self.session
            .add_source(nid, what, source.clone())
            .map_err(|e| FieldRefusal::whole(e.0))?;
        for (w, s) in others {
            self.session
                .add_source(nid, w, s)
                .map_err(|e| FieldRefusal::on("also", e.0))?;
        }
        Ok(())
    }

    /// Mark function `nid` ready in names/, or unmark it (ps4-abi ABI-104). Check refuses the mark on an
    /// entry that contradicts the measurement, so a save does too. The mark on a function whose
    /// header would write less than its entry says (an unspecified list, an argument left out) is
    /// refused here, naming each part left out and why, as check refuses it
    /// (`ready-but-unspecified`, ATL-54, ATL-61).
    pub fn toggle_ready(&mut self, nid: &str) -> Result<String, String> {
        let ready = self
            .session
            .function_entry(nid)
            .is_some_and(|i| self.session.names()["functions"][i]["ready"] == true);
        if !ready {
            let why = self
                .session
                .carried(nid)
                .ok()
                .and_then(|c| c.writes_less())
                .map(|w| w.why);
            let less = why
                .as_ref()
                .and_then(|_| crate::api::result::writes_less(&self.session, nid, Vec::new()));
            if let (Some(why), Some(less)) = (why, less) {
                return Err(crate::api::result::writes_less_words(&less, &why));
            }
        }
        self.on_nid(On::Function(nid), |s, n| s.toggle_function_flag(n, "ready"))?;
        Ok("ready toggled: a judgement in names/, saved with a save".into())
    }
}
