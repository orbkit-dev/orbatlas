// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Each of the workbench's requests ([`Req`]) run on the workbench.

use super::requests::*;
use super::*;

impl App {
    /// One of the workbench's edits, made: its message, or its refusal.
    pub(crate) fn run(&self, req: &Req) -> Result<String, Refusal> {
        let answer = match req {
            Req::Commit {
                lib,
                nid,
                target,
                text,
                ..
            } => self.on_function(lib, nid, |wb| {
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
            } => self.on_layout(lib, key, |wb| {
                let on = On::Layout(key);
                let first = wb.commit(on, *target, text).map_err(refused)?;
                match (first.then, source) {
                    (Some((then, _)), Some(source)) => wb
                        .commit(on, then, &typed_words(source))
                        .map(|c| c.message)
                        .map_err(refused),
                    _ => Ok(first.message),
                }
            }),
            Req::Sourced {
                lib,
                nid,
                target,
                text,
                source,
                also,
                ..
            } => self.on_function(lib, nid, |wb| {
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
            } => {
                if !annotates(target) {
                    return Err(refused(
                        "annotate edits annotations/ only: a name of an unexported function, a \
                         local, a global structure or its field, or its source",
                    ));
                }
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    wb.commit_annotation(&shown, *target, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Value {
                lib,
                nid,
                at,
                text,
                source,
            } => {
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    let (function, storage) =
                        wb.value_target(&shown, at.0, at.1).map_err(refused)?;
                    let target = Target::Local {
                        function,
                        storage,
                        part: crate::Part::Name,
                    };
                    wb.commit_annotation(&shown, target, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Label {
                lib,
                nid,
                from,
                text,
                source,
            } => {
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    let address = match from {
                        LabelFrom::C(line) => wb.label_target_c(&shown, *line),
                        LabelFrom::Shown => wb.label_target(&shown, usize::MAX),
                    }
                    .map_err(refused)?;
                    wb.commit_annotation(&shown, Target::Label { address }, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Split { lib, key, at } => {
                self.on_layout(lib, key, |wb| wb.split(key, *at).map_err(refused))
            }
            Req::Merge { lib, key, index } => {
                self.on_layout(lib, key, |wb| wb.merge(key, *index).map_err(refused))
            }
            Req::TakeName {
                lib,
                key,
                field,
                rank,
            } => self.on_layout(lib, key, |wb| {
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
            } => self.on_layout(lib, key, |wb| {
                wb.take_type(key, *index, *rank).map_err(refused)
            }),
            Req::Carry { lib, nid, slug } => self.on_function(lib, nid, |wb| {
                let s = crate::carry::section_of(slug).ok_or_else(|| {
                    missing(format!(
                        "no section {slug:?}: description, return-values, errors"
                    ))
                })?;
                let carried = wb.session.toggle_carry(nid, s).map_err(|r| refused(r.0))?;
                Ok(if carried {
                    format!("{s} carried from FreeBSD's page")
                } else {
                    format!("{s} no longer carried")
                })
            }),
            Req::Paragraph { lib, nid, slug, id } => self.on_function(lib, nid, |wb| {
                let s = crate::carry::section_of(slug).ok_or_else(|| {
                    missing(format!(
                        "no section {slug:?}: description, return-values, errors"
                    ))
                })?;
                let ticked = wb
                    .session
                    .toggle_paragraph(nid, s, id)
                    .map_err(|r| refused(r.0))?;
                Ok(if ticked {
                    format!("{s}: paragraph {id} carried")
                } else {
                    format!("{s}: paragraph {id} no longer carried")
                })
            }),
            Req::Ready { lib, nid } => {
                self.on_function(lib, nid, |wb| wb.toggle_ready(nid).map_err(refused))
            }
            Req::TakeSuggestion {
                lib,
                nid,
                index,
                rank,
            } => self.on_function(lib, nid, |wb| {
                let name = wb
                    .session
                    .take_suggestion(nid, *index, *rank)
                    .map_err(|r| refused(r.0))?;
                Ok(format!(
                    "arg {index} named {name}, with its origins' sources"
                ))
            }),
            Req::AcceptFlow { lib, nid, index } => self.on_function(lib, nid, |wb| {
                wb.session
                    .accept_flow(nid, *index)
                    .map_err(|r| refused(r.0))?;
                Ok(format!(
                    "arg {index} named from its flow, the chain its source"
                ))
            }),
            Req::BindStructure {
                lib,
                nid,
                position,
                rank,
            } => self.on_function(lib, nid, |wb| {
                let structure = wb
                    .session
                    .bind_structure(nid, *position, *rank)
                    .map_err(|r| refused(r.0))?;
                Ok(format!("arg {position} bound to {structure}"))
            }),
            Req::AddField { lib, key } => self.on_layout(lib, key, |wb| {
                wb.session.add_field(key).map_err(|r| refused(r.0))?;
                Ok("a field added after the last, named by its offset".into())
            }),
            Req::Opaque { lib, key } => self.on_layout(lib, key, |wb| {
                wb.session.toggle_opaque(key).map_err(|r| refused(r.0))?;
                Ok("opaque toggled: a judgement in names/, saved with a save".into())
            }),
            Req::StructureReady { lib, key } => self.on_layout(lib, key, |wb| {
                wb.session
                    .toggle_structure_ready(key)
                    .map_err(|r| refused(r.0))?;
                Ok("ready toggled: a judgement in names/, saved with a save".into())
            }),
            Req::StructureUnsure { lib, key } => self.on_layout(lib, key, |wb| {
                wb.session
                    .toggle_structure_unsure(key)
                    .map_err(|r| refused(r.0))?;
                Ok("unsure toggled: a doubt in names/, saved with a save".into())
            }),
            Req::RemoveField { lib, key, index } => self.on_layout(lib, key, |wb| {
                wb.session
                    .remove_field(key, *index)
                    .map_err(|r| refused(r.0))?;
                Ok(format!("field {index} removed"))
            }),
            Req::TakeFreebsd { lib, key } => {
                self.on_layout(lib, key, |wb| wb.take_freebsd(key).map_err(refused))
            }
            Req::MergeRanges {
                lib,
                nid,
                range,
                text,
                source,
            } => {
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    wb.merge_ranges(&shown, *range, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Constant { lib, set, ask, .. } => self.on(lib, |wb| {
                let edit = constant_edit(&wb.session, set, ask)?;
                wb.session.edit_constants(&edit).map_err(|r| refused(r.0))?;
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
}
