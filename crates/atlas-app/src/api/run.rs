// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Each of the workbench's requests ([`Req`]) run on the workbench.

use super::requests::*;
use super::*;
use crate::code::global_size;

/// The types of globals, and the annotations file they were read with.
type TypedGlobals = (Vec<global_size::Typed>, Map<String, Value>);

impl App {
    /// One of the workbench's edits, made: its message, or its refusal. ATL-70: an edit that is
    /// no take and changes a taken part of an entry recorded as taken makes it this platform's own
    /// ([`crate::take::settle`]).
    pub(crate) fn run(&self, req: &Req) -> Result<String, Refusal> {
        if !req.is_reason() {
            self.reason_reads.forget();
        }
        if matches!(req, Req::Take { .. } | Req::TakeThere { .. }) {
            return self.run_one(req, None);
        }
        let lib = req.library().to_string();
        let before = self.on(&lib, |wb| Ok(wb.session.names().clone())).ok();
        // Where the globals cannot be read the edit cannot be made: it says why itself.
        let typed = req.types_global().and_then(|function| {
            let was = self.typed_globals(&function).ok()?;
            let point = self.on(&lib, |wb| Ok(wb.session.trial_point())).ok()?;
            Some((was, point, function))
        });
        let answer = self.run_one(req, None)?;
        if let Some((was, point, function)) = typed {
            // Refused, or not to be told: the edit is taken back either way.
            if let Err(why) = self.global_sizes_hold(&function, &was) {
                self.on(&lib, |wb| wb.session.back_to(point).map_err(refused))?;
                return Err(why);
            }
        }
        if let Some(before) = before {
            self.on(&lib, |wb| {
                wb.session.settle_takes(&before);
                Ok(())
            })?;
        }
        Ok(answer)
    }

    /// The types the globals `function`'s C can name have now, and the annotations they are in.
    fn typed_globals(&self, function: &FunctionId) -> Result<TypedGlobals, Refusal> {
        self.on_edit_shown(function, |wb, _| {
            let mut typed = global_size::typed_exports(wb.session.names());
            let doc = wb.session.shown_file().map(|f| Map::clone(&f.doc));
            let doc = doc.unwrap_or_default();
            typed.extend(global_size::typed_in(&doc));
            Ok((typed, doc))
        })
    }

    /// ATL-107.67: refuses the type an edit gave a global where its size is known to differ from
    /// the size the image says the global has. `was` is what the globals had before. A type and a
    /// size kept are not asked again, nor is a global that conflicted before and whose type is no
    /// further from it now: an entry saved before this rule can be renamed, sourced and mended a
    /// step at a time.
    fn global_sizes_hold(
        &self,
        function: &FunctionId,
        (was, old): &TypedGlobals,
    ) -> Result<(), Refusal> {
        let (typed, doc) = self.typed_globals(function)?;
        let given: Vec<global_size::Typed> = typed
            .into_iter()
            .filter(|t| {
                !was.iter()
                    .any(|w| w.place == t.place && w.ty == t.ty && w.size == t.size)
            })
            .collect();
        if given.is_empty() {
            return Ok(());
        }
        self.on_edit_shown(function, |wb, _| {
            let (Some(code), Ok(measured)) = (wb.code.as_ref(), wb.session.shown_measured()) else {
                return Ok(());
            };
            let conflicts =
                |doc, typed: &[_]| global_size::conflicts(code, &wb.session, measured, doc, typed);
            let now = conflicts(&doc, &given);
            if now.is_empty() {
                return Ok(());
            }
            let before: Vec<_> = was
                .iter()
                .filter(|w| now.iter().any(|c| c.typed.place == w.place))
                .cloned()
                .collect();
            let before = conflicts(old, &before);
            let further = now.into_iter().find(|c| {
                !before
                    .iter()
                    .any(|b| b.typed.place == c.typed.place && c.off <= b.off)
            });
            let Some(c) = further else {
                return Ok(());
            };
            let laid = c.typed.laid;
            let hint = if laid {
                ". Give the structure its full size, or the instance its count, in an edit \
                 listed before the one that places it"
            } else {
                ""
            };
            Err(Refusal::Refused {
                // An instance's form has no type: its structure and its count say it.
                field: (!laid).then(|| "type".into()),
                why: format!("{}{hint}", c.why()),
            })
        })
    }

    fn run_one(&self, req: &Req, image: Option<&str>) -> Result<String, Refusal> {
        let answer = match req {
            Req::InImage { image, request } => return self.run_one(request, Some(image)),
            Req::ReadingOpen {
                lib,
                nid,
                item,
                reason,
                source,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let SourceWith::Pick(pick) = with else {
                    return Err(refused("a reading reason needs its source"));
                };
                let about = crate::reading::entry_subject(
                    "reading_open",
                    &serde_json::json!({"item": item}),
                )
                .1;
                let (source, _) = wb
                    .held_source_of(
                        Some(shown),
                        about,
                        "reason",
                        &[],
                        pick,
                        &wb.quote_address(shown),
                    )
                    .map_err(field_refused)?;
                let function = function_id(lib, nid, image);
                if reason.is_some() {
                    self.check_reason(wb, shown, &function, item)?;
                }
                self.write_reason(wb, shown, &function, item, reason.as_deref(), source)?;
                self.reason_reads.written(item);
                Ok("Reading reason saved".into())
            }),
            Req::Commit {
                lib,
                nid,
                target,
                text,
                ..
            } => self.on_function_image(lib, nid, image, |wb| {
                wb.commit(On::Function(nid), *target, text)
                    .map(|c| c.message)
                    .map_err(refused)
            }),
            Req::LayoutCommit {
                lib,
                key,
                target,
                text,
                source,
                ..
            } => self.layout_commit(lib, key, image, *target, text, source.as_ref()),
            Req::Sourced {
                lib,
                nid,
                target,
                text,
                source,
                also,
                ..
            } => self.on_function_image(lib, nid, image, |wb| {
                wb.sourced(nid, *target, text, &pick_map(source), also)
                    .map(|c| c.message)
                    .map_err(field_refused)
            }),
            Req::Annotate {
                lib,
                nid,
                target,
                text,
                source,
                ..
            } => self.annotate(lib, nid, image, *target, text, source),
            Req::Value {
                lib,
                nid,
                at,
                text,
                source,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let (function, storage) = wb.value_target(shown, at.0, at.1).map_err(refused)?;
                let target = Target::Local {
                    function,
                    storage,
                    part: crate::Part::Name,
                };
                wb.commit_annotation(shown, target, text, with)
                    .map(|c| c.committed.message)
                    .map_err(field_refused)
            }),
            Req::SplitLocal {
                lib,
                nid,
                parts,
                source,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let SourceWith::Pick(pick) = with else {
                    return Err(refused("a split is written with its source"));
                };
                wb.split_local(shown, parts, pick).map_err(field_refused)
            }),
            Req::Label {
                lib,
                nid,
                from,
                text,
                source,
                prototype,
                description,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let address = match from {
                    LabelFrom::C(line, address) => wb.label_target_on(shown, *line, *address),
                    LabelFrom::Shown => wb.label_target(shown, usize::MAX),
                }
                .map_err(refused)?;
                let subject = Shown::Unexported {
                    start: address,
                    end: address,
                };
                let doc_source = match (description.as_deref(), with) {
                    (Some(text), SourceWith::Pick(pick)) if !text.trim().is_empty() => Some(
                        wb.held_source_of(
                            Some(&subject),
                            crate::reading::ReadingAbout::Code,
                            "doc",
                            &[],
                            pick,
                            &wb.quote_address(shown),
                        )
                        .map_err(field_refused)?
                        .0,
                    ),
                    _ => None,
                };
                let mut named = wb
                    .commit_annotation(shown, Target::Label { address }, text, with)
                    .map(|c| c.committed.message)
                    .map_err(field_refused)?;
                if let Some(text) = description {
                    wb.session
                        .set_description(address, text, doc_source)
                        .map_err(|r| Refusal::Refused {
                            field: Some("description".into()),
                            why: r.0,
                        })?;
                    let name = wb
                        .session
                        .label(address)
                        .unwrap_or_else(|| format!("fn_{address:x}"));
                    named = if text.trim().is_empty() {
                        format!("{name}: description taken away")
                    } else {
                        format!("{name}: description saved in annotations/")
                    };
                }
                // ATL-39: the prototype typed with it, backed by the same source.
                let (Some(p), SourceWith::Pick(pick)) = (prototype, with) else {
                    return Ok(named);
                };
                if text.trim().is_empty() {
                    return Ok(named);
                }
                let typed = code::prototype_of(p).map_err(|why| Refusal::Refused {
                    field: Some("prototype".into()),
                    why,
                })?;
                wb.type_unexported(shown, address, typed, pick)
                    .map_err(field_refused)
            }),
            Req::Object {
                lib,
                nid,
                object,
                name,
                ty,
                structure,
                source,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let SourceWith::Pick(pick) = with else {
                    return Err(refused("an object's name is written with its source"));
                };
                let object = (object.0.as_str(), object.1.as_deref());
                wb.name_object(shown, object, name, ty.as_deref(), structure.as_ref(), pick)
                    .map_err(field_refused)
            }),
            Req::Instance {
                lib,
                nid,
                at,
                structure,
                name,
                count,
                source,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let SourceWith::Pick(pick) = with else {
                    return Err(refused("an instance is placed with its source"));
                };
                wb.place_instance(shown, *at, structure, name, *count, pick)
                    .map_err(field_refused)
            }),
            Req::Variable {
                lib,
                nid,
                at,
                size,
                name,
                ty,
                source,
                structure,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                let SourceWith::Pick(pick) = with else {
                    return Err(refused("a variable is named with its source"));
                };
                wb.name_variable(
                    shown,
                    *at,
                    *size,
                    name,
                    ty.as_deref(),
                    structure.as_ref(),
                    pick,
                )
                .map_err(field_refused)
            }),
            Req::Restructure {
                lib,
                nid,
                structure,
                change,
            } => self.on_edit_shown(&function_id(lib, nid, image), |wb, shown| {
                wb.restructure(shown, structure, super::structures::change(change))
                    .map_err(field_refused)
            }),
            Req::MergeRanges {
                lib,
                nid,
                range,
                text,
                source,
            } => self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
                wb.merge_ranges(shown, *range, text, with)
                    .map(|c| c.committed.message)
                    .map_err(field_refused)
            }),
            Req::Split { lib, key, at } => {
                self.on_layout_image(lib, key, image, |wb| wb.split(key, *at).map_err(refused))
            }
            Req::Merge { lib, key, index } => {
                self.on_layout_image(lib, key, image, |wb| wb.merge(key, *index).map_err(refused))
            }
            Req::TakeName {
                lib,
                key,
                field,
                rank,
            } => self.on_layout_image(lib, key, image, |wb| {
                let what = field.map_or(crate::layouts::Named::Structure, |i| {
                    crate::layouts::Named::Field(i)
                });
                wb.take_name(key, what, *rank).map_err(refused)
            }),
            Req::TakeType {
                lib,
                key,
                index,
                rank,
            } => self.on_layout_image(lib, key, image, |wb| {
                wb.take_type(key, *index, *rank).map_err(refused)
            }),
            Req::Carry {
                lib,
                nid,
                slug,
                chosen: Some(ids),
            } => self.on_function_image(lib, nid, image, |wb| {
                let s = crate::carry::section_of(slug)
                    .ok_or_else(|| missing(format!("no section {slug:?}")))?;
                wb.session
                    .carry_chosen(nid, s, ids)
                    .map_err(|r| refused(r.0))?;
                Ok(format!("{s} carried from FreeBSD's page, as ticked"))
            }),
            Req::Carry { lib, nid, slug, .. } => self.carry(lib, nid, image, slug, None),
            Req::Paragraph { lib, nid, slug, id } => self.carry(lib, nid, image, slug, Some(id)),
            Req::Take {
                lib,
                nid,
                from,
                offer,
            } => self.take(lib, nid, from, offer),
            Req::TakeThere {
                lib,
                nid,
                to,
                offer,
            } => self.take_there(lib, nid, to, offer),
            Req::Ready { lib, nid, ready } => self.on_function_image(lib, nid, image, |wb| {
                if wb.parameters(nid).0.ready != *ready {
                    wb.toggle_ready(nid).map_err(refused)
                } else {
                    Ok("ready kept: a judgement in names/, saved with a save".into())
                }
            }),
            Req::ErrorName {
                lib,
                nid,
                value,
                name,
                source,
                returned,
            } => self.on_function_image(lib, nid, image, |wb| {
                let shown = Shown::Export(nid.clone());
                for source in std::iter::once(source).chain(returned.iter()) {
                    if let Some(refusal) =
                        wb.source_refusal(source, Some(&shown), crate::reading::ReadingAbout::Code)
                    {
                        return Err(field_refused(refusal));
                    }
                }
                wb.session
                    .set_error_name(nid, *value, name, source.clone(), returned.clone())
                    .map_err(|r| refused(r.0))?;
                Ok(format!(
                    "{} named {name}, with its source",
                    atlas_choices::names::error_code(*value)
                ))
            }),
            Req::Note { lib, nid, text } => self.on_session(lib, nid, image, |s| {
                Ok(if s.set_note(nid, text)? {
                    "the note written: yours alone, carried by no header, page or site".into()
                } else {
                    "the note taken away".into()
                })
            }),
            Req::NoArguments { lib, nid } => self.on_session(lib, nid, image, |s| {
                s.declare_no_arguments(nid)?;
                Ok("declared (void): it takes no argument".into())
            }),
            Req::TakeSuggestion {
                lib,
                nid,
                index,
                rank,
            } => self.on_session(lib, nid, image, |s| {
                let name = s.take_suggestion(nid, *index, *rank)?;
                Ok(format!(
                    "arg {index} named {name}, with its origins' sources"
                ))
            }),
            Req::AcceptFlow { lib, nid, index } => self.on_session(lib, nid, image, |s| {
                s.accept_flow(nid, *index)?;
                Ok(format!(
                    "arg {index} named from its flow, the chain its source"
                ))
            }),
            Req::BindStructure {
                lib,
                nid,
                position,
                rank,
            } => self.on_session(lib, nid, image, |s| {
                let structure = s.bind_structure(nid, *position, *rank)?;
                Ok(format!("arg {position} bound to {structure}"))
            }),
            Req::AddField { lib, key } => self.on_structure(lib, key, image, |s| {
                s.add_field(key)?;
                Ok("a field added after the last, named by its offset".into())
            }),
            Req::Opaque { lib, key, opaque } => self.on_structure(lib, key, image, |s| {
                if s.structure_mut(key)?
                    .get("opaque")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    != *opaque
                {
                    s.toggle_opaque(key)?;
                }
                Ok("opaque toggled: a judgement in names/, saved with a save".into())
            }),
            Req::StructureSize {
                lib,
                key,
                size,
                source,
            } => self.structure_size(lib, key, image, *size, source),
            Req::StructureReady { lib, key, ready } => self.on_structure(lib, key, image, |s| {
                if s.structure_mut(key)?
                    .get("ready")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    != *ready
                {
                    s.toggle_structure_ready(key)?;
                }
                Ok("ready toggled: a judgement in names/, saved with a save".into())
            }),
            Req::StructureUnsure { lib, key, unsure } => self.on_structure(lib, key, image, |s| {
                if s.structure_mut(key)?
                    .get("unsure")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    != *unsure
                {
                    s.toggle_structure_unsure(key)?;
                }
                Ok("unsure toggled: a doubt in names/, saved with a save".into())
            }),
            Req::RemoveField { lib, key, index } => self.on_structure(lib, key, image, |s| {
                s.remove_field(key, *index)?;
                Ok(format!("field {index} removed"))
            }),
            Req::TakeFreebsd { lib, key } => {
                self.on_layout_image(lib, key, image, |wb| wb.take_freebsd(key).map_err(refused))
            }
            Req::Constant { lib, set, ask, .. } => self.on_image(lib, image, |wb| {
                let edit = constant_edit(wb, set, ask, None)?;
                held_value(&wb.session, &edit)?;
                wb.session
                    .edit_constants(&edit)
                    .map_err(|r| Refusal::Refused {
                        field: crate::constants::refused_field(&r).map(String::from),
                        why: r.0,
                    })?;
                Ok(crate::constants::said(&edit))
            }),
        };
        answer.map_err(|r| match r {
            Refusal::Refused { field, why } => Refusal::Refused {
                field: field_of(field.as_deref(), req.field()),
                why,
            },
            other => other,
        })
    }

    /// A layout's line committed, and the line it asks next with `source`, where it asks one.
    fn layout_commit(
        &self,
        lib: &str,
        key: &str,
        image: Option<&str>,
        target: Target,
        text: &str,
        source: Option<&Source>,
    ) -> Result<String, Refusal> {
        self.on_layout_image(lib, key, image, |wb| {
            if let Some(refusal) = source.and_then(|source| {
                wb.source_refusal(
                    &Value::Object(pick_map(source)),
                    None,
                    crate::reading::entry_subject("structures", &Value::Null).1,
                )
            }) {
                return Err(field_refused(refusal));
            }
            let on = On::Layout(key);
            let first = wb.commit(on, target, text).map_err(refused)?;
            match (first.then, source) {
                (Some((then, _)), Some(source)) => wb
                    .commit(on, then, &typed_words(source))
                    .map(|c| c.message)
                    .map_err(refused),
                _ => Ok(first.message),
            }
        })
    }

    /// The size of the structure bound to `key` by the length the library hands on with its
    /// pointer, as `source` reads it.
    fn structure_size(
        &self,
        lib: &str,
        key: &str,
        image: Option<&str>,
        size: u64,
        source: &Source,
    ) -> Result<String, Refusal> {
        self.on_layout_image(lib, key, image, |wb| {
            let mut cited = Value::Object(pick_map(source));
            let about = crate::reading::entry_subject("structures", &Value::Null).1;
            if let Some(refusal) = wb.source_refusal(&cited, None, about) {
                return Err(field_refused(refusal));
            }
            cited["for"] = serde_json::json!([atlas_choices::reach::SIZE]);
            wb.session
                .size_structure(key, size, cited)
                .map_err(field_refused)?;
            Ok(format!(
                "the size is {size} bytes, the length the library hands on with the pointer: a \
                 choice in names/, saved with a save"
            ))
        })
    }

    /// An edit of annotations/ by its target, sourced by `source`.
    fn annotate(
        &self,
        lib: &str,
        nid: &str,
        image: Option<&str>,
        target: Target,
        text: &str,
        source: &Source,
    ) -> Result<String, Refusal> {
        if !annotates(&target) {
            return Err(refused(
                "annotate edits annotations/ only: a name of an unexported function, a \
                 local, a global structure or its field, or its source",
            ));
        }
        self.on_shown_with(lib, nid, image, source, |wb, shown, with| {
            wb.commit_annotation(shown, target, text, with)
                .map(|c| c.committed.message)
                .map_err(field_refused)
        })
    }

    /// `edit` on the code `nid` of `lib` shows, with `source` as the source form's pick.
    fn on_shown_with(
        &self,
        lib: &str,
        nid: &str,
        image: Option<&str>,
        source: &Source,
        edit: impl FnOnce(&mut Workbench, &Shown, &SourceWith) -> Result<String, Refusal>,
    ) -> Result<String, Refusal> {
        let with = SourceWith::Pick(pick_map(source));
        self.on_edit_shown(&function_id(lib, nid, image), |wb, shown| {
            edit(wb, shown, &with)
        })
    }

    fn on_function_image<T>(
        &self,
        lib: &str,
        nid: &str,
        image: Option<&str>,
        edit: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on_edit_function(&function_id(lib, nid, image), edit)
    }

    /// `edit` on the session of function `nid`, its refusal as the session says it.
    fn on_session(
        &self,
        lib: &str,
        nid: &str,
        image: Option<&str>,
        edit: impl FnOnce(&mut crate::Session) -> Result<String, crate::Refusal>,
    ) -> Result<String, Refusal> {
        self.on_function_image(lib, nid, image, |wb| {
            edit(&mut wb.session).map_err(|r| refused(r.0))
        })
    }

    /// `edit` on the session of layout `key`, as [`App::on_session`].
    fn on_structure(
        &self,
        lib: &str,
        key: &str,
        image: Option<&str>,
        edit: impl FnOnce(&mut crate::Session) -> Result<String, crate::Refusal>,
    ) -> Result<String, Refusal> {
        self.on_layout_image(lib, key, image, |wb| {
            edit(&mut wb.session).map_err(|r| refused(r.0))
        })
    }

    /// A section of FreeBSD's page carried or not, or one paragraph `id` of it ticked or not.
    fn carry(
        &self,
        lib: &str,
        nid: &str,
        image: Option<&str>,
        slug: &str,
        id: Option<&str>,
    ) -> Result<String, Refusal> {
        self.on_function_image(lib, nid, image, |wb| {
            let s = crate::carry::section_of(slug).ok_or_else(|| {
                missing(format!(
                    "no section {slug:?}: description, return-values, errors"
                ))
            })?;
            let session = &mut wb.session;
            Ok(match id {
                None => match session.toggle_carry(nid, s).map_err(|r| refused(r.0))? {
                    true => format!("{s} carried from FreeBSD's page"),
                    false => format!("{s} no longer carried"),
                },
                Some(id) => match session
                    .toggle_paragraph(nid, s, id)
                    .map_err(|r| refused(r.0))?
                {
                    true => format!("{s}: paragraph {id} carried"),
                    false => format!("{s}: paragraph {id} no longer carried"),
                },
            })
        })
    }
}

/// Preserve the request's full function identity until it is resolved.
pub(super) fn function_id(lib: &str, nid: &str, image: Option<&str>) -> FunctionId {
    FunctionId {
        library: lib.into(),
        function: nid.into(),
        image: image.map(str::to_string),
    }
}
