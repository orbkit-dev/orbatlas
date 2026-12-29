// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: edits (ps4-abi decision-18, decision-24, decision-33, ABI-76).

use super::*;

impl Workbench {
    /// What the line for `target` starts with: the value it sets as the names entry has it now; for
    /// a function's name, which its NID forces, the verified one where names/ gives none.
    pub fn current(&self, on: On, target: Target) -> String {
        let entry = on.nid().and_then(|n| self.session.function_entry_of(n));
        let function = |key: &str| {
            entry.as_ref().and_then(|e| match key {
                "function" => Some(e.function.clone()),
                "returns" => e.returns.clone(),
                k => e.text(k).map(str::to_string),
            })
        };
        let members = self.members(on);
        let member = |i: usize, part: &str| {
            members
                .get(i)
                .map(|m| m.part(part).unwrap_or_default())
                .unwrap_or_default()
        };
        let part = |p: Part| match p {
            Part::Name => "name",
            Part::Type => "type",
            Part::Offset => "offset",
        };
        match target {
            Target::FunctionName => function("function")
                .or_else(|| {
                    on.nid()
                        .and_then(|n| self.session.known_name(n).map(|k| k.name.clone()))
                })
                .unwrap_or_default(),
            Target::Returns => function("returns").unwrap_or_default(),
            Target::Doc { param: None } => function("doc").unwrap_or_default(),
            Target::ReturnsDoc => function("returns_doc").unwrap_or_default(),
            Target::FreebsdPage => function("freebsd_page").unwrap_or_default(),
            Target::Doc { param: Some(i) } => member(i, "doc"),
            Target::Param { index, part: p } | Target::Field { index, part: p } => {
                member(index, part(p))
            }
            Target::StructureName => match on {
                On::Layout(k) => Some(k),
                _ => None,
            }
            .and_then(|k| self.session.structure_entry_of(k))
            .map(|e| e.structure)
            .unwrap_or_default(),
            Target::Label { address } => self.session.label(address).unwrap_or_default(),
            Target::LabelSource { address } => self.session.label_reading(address),
            Target::Local {
                function,
                storage,
                part,
            } => self
                .session
                .local(function, storage)
                .and_then(|(name, ty)| if part == Part::Type { ty } else { Some(name) })
                .unwrap_or_default(),
            Target::LocalSource {
                function, storage, ..
            } => self.session.local_reading(function, storage),
            Target::Global { at, .. } => self
                .session
                .global(at)
                .map(|(name, _)| name)
                .unwrap_or_default(),
            Target::GlobalScalar { at, part, .. } => self
                .session
                .global_scalar(at)
                .and_then(|(name, ty)| if part == Part::Type { ty } else { Some(name) })
                .unwrap_or_default(),
            Target::GlobalScalarSource { at, .. } => self.session.global_reading(at),
            Target::GlobalSource { at } => self.session.global_reading(at),
            Target::Structure { .. } => self.structure_named.clone().unwrap_or_default(),
            Target::StructureSource => String::new(),
            Target::GlobalField {
                at, offset, part, ..
            } => self
                .session
                .global_field(at, offset)
                .and_then(|(name, ty)| if part == Part::Type { ty } else { Some(name) })
                .unwrap_or_default(),
            Target::GlobalFieldSource { at, offset, .. } => {
                self.session.global_reading(at + offset)
            }
            Target::Arity => entry
                .as_ref()
                .and_then(|e| e.arity.as_ref())
                .map(|a| a.value.to_string())
                .unwrap_or_default(),
            Target::Variadic => entry
                .as_ref()
                .filter(|e| e.flag("variadic"))
                .map(|_| "true".to_string())
                .unwrap_or_default(),
            Target::Source { .. } | Target::Error | Target::SeeAlso => String::new(),
        }
    }

    /// The parameters of function `on`, or the fields of structure `on`, as they stand.
    pub(crate) fn members(&self, on: On) -> Vec<Member> {
        match on {
            On::Layout(k) => self
                .session
                .structure_entry_of(k)
                .map(|e| e.fields().iter().cloned().map(Member::Field).collect())
                .unwrap_or_default(),
            on => on
                .nid()
                .and_then(|n| self.session.function_entry_of(n))
                .map(|e| e.params().iter().cloned().map(Member::Param).collect())
                .unwrap_or_default(),
        }
    }

    /// The console runs that called function `on`, oldest first (ps4-abi decision-26).
    pub(crate) fn runs_that_called(&self, on: On) -> Vec<String> {
        on.nid()
            .map(|n| self.session.runs_that_called(n))
            .unwrap_or_default()
    }

    /// The source line for a person's prose, `part` of `what` (ps4-abi decision-24, decision-33):
    /// filled with the most recent console run that called the function, else the most recent in
    /// hardware/, the message naming the others.
    pub(crate) fn prose_source(&self, on: On, what: Sourced, part: &'static str) -> Committed {
        let runs = self.session.console_runs();
        let called = self.runs_that_called(on);
        let prefill = called
            .last()
            .or(runs.last())
            .map_or(String::new(), |r| format!("console-run {r}"));
        let mut message = format!("source for the {part}: {DOC_SOURCE_FORMS}");
        if !called.is_empty() {
            message += &format!(" · runs that called it: {}", called.join(", "));
        }
        if !runs.is_empty() {
            message += &format!(" · runs in hardware/: {}", runs.join(", "));
        }
        Committed {
            message,
            then: Some((Target::Source { what, part }, prefill)),
        }
    }

    pub(crate) fn on_nid<R>(
        &mut self,
        on: On,
        f: impl FnOnce(&mut Session, &str) -> Result<R, crate::Refusal>,
    ) -> Result<R, String> {
        let nid = on
            .nid()
            .ok_or("no function: an edit of a function names it")?;
        f(&mut self.session, nid).map_err(|e| e.to_string())
    }

    pub(crate) fn on_key<R>(
        &mut self,
        on: On,
        f: impl FnOnce(&mut Session, &str) -> Result<R, crate::Refusal>,
    ) -> Result<R, String> {
        let key = match on {
            On::Layout(k) if !k.is_empty() => k,
            _ => return Err("no measured layout: an edit of a layout names it".into()),
        };
        f(&mut self.session, key).map_err(|e| e.to_string())
    }

    /// `text` typed for `target` of `on`, set through the session. ⚠ A refusal leaves
    /// nothing set, and the person fixes the line; a name, a type or a doc is not done until its
    /// source is, so what is committed asks for it next (ps4-abi decision-18).
    pub fn commit(&mut self, on: On, target: Target, text: &str) -> Result<Committed, String> {
        if let On::Code(Shown::Unmeasured(u)) = on {
            return Err(format!(
                "{} is not measured: its code is shown read-only, and nothing of names/ or \
                 annotations/ is edited from it (ABI-136.22)",
                u.library
            ));
        }
        // ps4-abi ABI-136.19: prose is set with its source in one edit, so none reaches the unsaved state
        // unsourced; only its removal is a line alone (an error's code alone removes it).
        let sets = match target {
            Target::Doc { .. } | Target::ReturnsDoc => !text.trim().is_empty(),
            Target::Error => text.trim().contains(' '),
            _ => false,
        };
        if sets {
            let what = match target {
                Target::Error => "an error",
                Target::ReturnsDoc => "a returns_doc",
                _ => "a doc",
            };
            return Err(format!(
                "{what} is set with its source, in one edit: say how you know it \
                 (POST .../sourced, ABI-136.19)"
            ));
        }
        self.commit_text(on, target, text)
    }

    /// [`Self::commit`] without its rule for prose: what [`Self::sourced`] sets the text by.
    pub(crate) fn commit_text(
        &mut self,
        on: On,
        target: Target,
        text: &str,
    ) -> Result<Committed, String> {
        if matches!(
            target,
            Target::Label { .. }
                | Target::LabelSource { .. }
                | Target::Local { .. }
                | Target::LocalSource { .. }
                | Target::Structure { .. }
                | Target::StructureSource
                | Target::Global { .. }
                | Target::GlobalScalar { .. }
                | Target::GlobalScalarSource { .. }
                | Target::GlobalSource { .. }
                | Target::GlobalField { .. }
                | Target::GlobalFieldSource { .. }
        ) {
            return self.commit_code(on, target, text);
        }
        if matches!(
            target,
            Target::Doc { .. }
                | Target::ReturnsDoc
                | Target::Error
                | Target::Arity
                | Target::Variadic
                | Target::FreebsdPage
                | Target::SeeAlso
        ) {
            return self.commit_prose(on, target, text);
        }
        match target {
            Target::FunctionName => self.on_nid(on, |s, n| s.name_function(n, text))?,
            Target::Returns => self.on_nid(on, |s, n| s.set_returns(n, text))?,
            Target::Param { index, part } => {
                self.on_nid(on, |s, n| s.set_param(n, index, part, text))?
            }
            Target::StructureName => self.on_key(on, |s, k| s.name_structure(k, text))?,
            Target::Field { index, part } => {
                self.on_key(on, |s, k| s.set_field(k, index, part, text))?
            }
            Target::Source { what, part } => match what {
                Sourced::Function | Sourced::Param(_) | Sourced::Arity => {
                    self.on_nid(on, |s, n| s.type_source(n, what, &[part], text))?
                }
                Sourced::Structure | Sourced::Field(_) => {
                    self.on_key(on, |s, k| s.type_source(k, what, &[part], text))?
                }
            },
            _ => {}
        }
        let Some((what, part)) = source_after(target) else {
            return Ok(Committed::done("set"));
        };
        let mut message = format!("source for the {part}: {SOURCE_FORMS}");
        // A run that called the function is offered, never typed for the person: a name it backs
        // is one the person read in its lines.
        let called = match what {
            Sourced::Function | Sourced::Param(_) | Sourced::Arity => self.runs_that_called(on),
            Sourced::Structure | Sourced::Field(_) => Vec::new(),
        };
        if let Some(last) = called.last() {
            message += &format!(
                " · runs that called it: {} (console-run {last})",
                called.join(", ")
            );
        }
        Ok(Committed {
            message,
            then: Some((Target::Source { what, part }, String::new())),
        })
    }

    /// [`Self::commit_text`] on the code: a label, a local, a structure of the image, a global,
    /// each with the reading offered as its source.
    fn commit_code(&mut self, on: On, target: Target, text: &str) -> Result<Committed, String> {
        match target {
            Target::Label { address } => {
                return if self.session.set_label(address, text).map_err(|e| e.0)? {
                    // ⚠ A label is a name like any other: it is not done until its source is.
                    Ok(Committed {
                        message: format!(
                            "source for the label: the reading offered · {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::LabelSource { address },
                            self.session.label_reading(address),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!("fn_{address:x}: no label")))
                };
            }
            Target::LabelSource { address } => {
                self.session
                    .type_label_source(address, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::Local {
                function,
                storage,
                part,
            } => {
                let word = if part == Part::Type { "type" } else { "name" };
                return if self
                    .session
                    .set_local(function, storage, part, text)
                    .map_err(|e| e.0)?
                    && !(part == Part::Type && text.trim().is_empty())
                {
                    // ⚠ A person's name is a name like any other: not done until its source is.
                    Ok(Committed {
                        message: format!(
                            "source for the local's {word}: the reading offered · {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::LocalSource {
                                function,
                                storage,
                                part,
                            },
                            self.session.local_reading(function, storage),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!(
                        "the local at {storage}: no {word}"
                    )))
                };
            }
            Target::LocalSource {
                function,
                storage,
                part,
            } => {
                self.session
                    .type_local_source(function, storage, part, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::Structure { size } => {
                let name = text.trim().trim_start_matches("struct ").trim().to_string();
                self.session
                    .set_image_structure(&name, size)
                    .map_err(|e| e.0)?;
                let reading = match on {
                    On::Code(shown) => self
                        .shown_address(shown)
                        .map(|at| self.session.label_reading(at))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let message = format!(
                    "source for the structure {name}: the reading offered · {SOURCE_FORMS}"
                );
                self.structure_named = Some(name);
                return Ok(Committed {
                    message,
                    then: Some((Target::StructureSource, reading)),
                });
            }
            Target::StructureSource => {
                let name = self
                    .structure_named
                    .clone()
                    .ok_or("no structure was just named: name one first")?;
                self.session
                    .type_image_structure_source(&name, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done(format!("{name}: sourced")));
            }
            Target::Global { at, size } => {
                return if self.session.set_global(at, size, text).map_err(|e| e.0)? {
                    // ⚠ A person's name is a name like any other: not done until its source is.
                    Ok(Committed {
                        message: format!(
                            "source for the structure at {at:#x}: the reading offered · \
                             {SOURCE_FORMS}"
                        ),
                        then: Some((Target::GlobalSource { at }, self.session.global_reading(at))),
                    })
                } else {
                    Ok(Committed::done(format!("{at:#x}: no structure")))
                };
            }
            Target::GlobalScalar { at, size, part } => {
                let word = if part == Part::Type { "type" } else { "name" };
                return if self
                    .session
                    .set_global_scalar_part(at, size, part, text)
                    .map_err(|e| e.0)?
                    && !(part == Part::Type && text.trim().is_empty())
                {
                    // A person's name or type is a choice like any other: not done until its
                    // source is.
                    Ok(Committed {
                        message: format!(
                            "source for the scalar's {word} at {at:#x}: the reading offered \u{b7} \
                             {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::GlobalScalarSource { at, part },
                            self.session.global_reading(at),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!("{at:#x}: no scalar {word}")))
                };
            }
            Target::GlobalScalarSource { at, part } => {
                self.session
                    .type_global_scalar_source(at, part, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::GlobalSource { at } => {
                self.session.type_global_source(at, text).map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            Target::GlobalField {
                at,
                offset,
                size,
                part,
            } => {
                let word = if part == Part::Type { "type" } else { "name" };
                return if self
                    .session
                    .set_global_field(at, offset, size, part, text)
                    .map_err(|e| e.0)?
                    && !(part == Part::Type && text.trim().is_empty())
                {
                    Ok(Committed {
                        message: format!(
                            "source for the field's {word}: the reading offered · {SOURCE_FORMS}"
                        ),
                        then: Some((
                            Target::GlobalFieldSource { at, offset, part },
                            self.session.global_reading(at + offset),
                        )),
                    })
                } else {
                    Ok(Committed::done(format!(
                        "+{offset} of the structure at {at:#x}: no {word}"
                    )))
                };
            }
            Target::GlobalFieldSource { at, offset, part } => {
                self.session
                    .type_global_field_source(at, offset, part, text)
                    .map_err(|e| e.0)?;
                return Ok(Committed::done("set"));
            }
            _ => {}
        }
        Err("not an edit of the code".into())
    }

    /// [`Self::commit_text`] of a function's prose and choices: its doc, return doc, errors, arity,
    /// FreeBSD page and see also.
    fn commit_prose(&mut self, on: On, target: Target, text: &str) -> Result<Committed, String> {
        match target {
            Target::Doc { param } => {
                return if self.on_nid(on, |s, n| s.set_doc(n, param, text))? {
                    Ok(self.prose_source(
                        on,
                        param.map_or(Sourced::Function, Sourced::Param),
                        "doc",
                    ))
                } else {
                    Ok(Committed::done("doc removed"))
                };
            }
            Target::ReturnsDoc => {
                return if self.on_nid(on, |s, n| s.set_returns_doc(n, text))? {
                    Ok(self.prose_source(on, Sourced::Function, "returns_doc"))
                } else {
                    Ok(Committed::done("return doc removed"))
                };
            }
            Target::Error => {
                return if self.on_nid(on, |s, n| s.set_error(n, text))? {
                    Ok(self.prose_source(on, Sourced::Function, "errors"))
                } else {
                    Ok(Committed::done("the last error removed"))
                };
            }
            Target::Arity => {
                return if self.on_nid(on, |s, n| s.set_arity(n, text))? {
                    // ⚠ A chosen number is a choice like a name: not done until its source is.
                    Ok(Committed {
                        message: format!("source for the arity: {ARITY_SOURCE_FORMS}"),
                        then: Some((
                            Target::Source {
                                what: Sourced::Arity,
                                part: "arity",
                            },
                            String::new(),
                        )),
                    })
                } else {
                    Ok(Committed::done(
                        "arity removed: the list waits for the measurement",
                    ))
                };
            }
            Target::Variadic => {
                let set = !text.trim().is_empty();
                self.on_nid(on, |s, n| s.set_variadic(n, set))?;
                if !set {
                    return Ok(Committed::done("the variadic removed"));
                }
                return Ok(Committed {
                    message: format!("source for the variadic: {SOURCE_FORMS}"),
                    then: Some((
                        Target::Source {
                            what: Sourced::Function,
                            part: "variadic",
                        },
                        String::new(),
                    )),
                });
            }
            Target::FreebsdPage => {
                if !self.on_nid(on, |s, n| s.set_freebsd_page(n, text))? {
                    return Ok(Committed::done(
                        "FreeBSD page taken back: the page matched by measurement stands",
                    ));
                }
                // ps4-abi decision-40: a match is a claim like a doc; the page itself is the source offered.
                let prefill = on
                    .nid()
                    .and_then(|n| self.session.freebsd_match(n))
                    .filter(|m| m.by_person)
                    .map_or(String::new(), |m| {
                        format!("freebsd {} {}", m.commit, m.page)
                    });
                return Ok(Committed {
                    message: format!("source for the freebsd_page: {DOC_SOURCE_FORMS}"),
                    then: Some((
                        Target::Source {
                            what: Sourced::Function,
                            part: "freebsd_page",
                        },
                        prefill,
                    )),
                });
            }
            Target::SeeAlso => {
                let added = self.on_nid(on, |s, n| s.toggle_see_also(n, text))?;
                return Ok(Committed::done(if added {
                    "see also added"
                } else {
                    "see also removed"
                }));
            }
            _ => {}
        }
        Err("not an edit of a function's prose".into())
    }
}

/// A parameter of a function or a field of a structure, as its entry holds it.
#[derive(Debug, Clone)]
pub(crate) enum Member {
    Param(atlas_choices::entries::Param),
    Field(atlas_choices::entries::Field),
}

impl Member {
    /// The text of `part` (`name`, `type`, `doc`, `offset`), where it is written.
    fn part(&self, part: &str) -> Option<String> {
        let (name, spelling, entry): (_, _, &dyn Entry) = match self {
            Member::Param(p) => (&p.name, &p.spelling, p),
            Member::Field(f) => {
                if part == "offset" {
                    return Some(f.offset.to_string());
                }
                (&f.name, &f.spelling, f)
            }
        };
        match part {
            "name" => name.clone(),
            "type" => spelling.clone(),
            p => entry.text(p).map(str::to_string),
        }
    }
}
