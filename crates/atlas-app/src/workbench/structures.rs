// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-42: an image's structures (annotations/, decision-38) as the Structures view's field table
//! shows them, and each change of one, one edit. A structure is a type: its rows are its fields
//! and the gaps between them, each with the measured accesses every instance of it has there; a
//! gap proposes the fields its accesses begin, and a field whose address a function passes to a
//! parameter of a known prototype that parameter's type, an array where the gap holds several.

use std::collections::BTreeMap;

use atlas_choices::annotations::{Annotations, ImageStructure};
use atlas_decomp::effects::{self, Effects, Value as Seen};
use atlas_decomp::listing::Jump;
use serde::Serialize;

use super::{Shown, Workbench};
use crate::annotations::Reshape;
use crate::source_form::FieldRefusal;

/// A row of a structure's field table: a field, or a gap no field names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub offset: u64,
    pub size: u64,
    /// `None` for a gap.
    pub name: Option<String>,
    pub ty: Option<String>,
    pub sourced: bool,
    pub accesses: Vec<RowAccess>,
    pub proposals: Vec<FieldProposal>,
}

/// A measured access to a structure, through one of its instances: its offset in the structure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RowAccess {
    pub offset: u64,
    pub width: Option<u64>,
    pub access: String,
    pub function: u64,
    pub name: String,
    pub at: u64,
    pub instance: String,
    /// The address it touches.
    pub address: u64,
}

/// A field a gap's accesses propose, the fact it rests on, and the reading it is taken with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldProposal {
    pub offset: u64,
    pub size: u64,
    pub name: String,
    pub ty: Option<String>,
    pub fact: String,
    pub image: String,
    pub at: u64,
    /// Padding (ATL-59.21): the multiple of bytes the gap rounds its start up to; its source is
    /// then the measurement, not a reading at `at`.
    pub padding: Option<u64>,
}

/// One structure of the image shown, as its field table shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructureView {
    pub union: bool,
    pub name: String,
    pub size: u64,
    pub path: String,
    /// The image, as a reading names it.
    pub image: String,
    pub reading_at: Option<u64>,
    pub rows: Vec<Row>,
    /// Each instance: its name, its first byte, its count.
    pub instances: Vec<(String, u64, u64)>,
    /// What the check says of it: the field it is about (`+0xc`), the code, the message.
    pub faults: Vec<(Option<String>, String, String)>,
    /// The functions that touch it, by their identity, in the order of their first access.
    pub users: Vec<String>,
    /// Whether its size is given (owner, 2026-10-16).
    pub sized: bool,
    /// The variables typed a pointer to it: name, address, bytes, type.
    pub pointed_by: Vec<(String, u64, u64, Option<String>)>,
}

/// A change as the workbench takes it: [`Reshape`] with its sources as picks of the source form.
pub enum Change {
    /// Change the image type's kind; union members are addressed by name.
    Kind {
        union: bool,
    },
    Member {
        old_name: Option<String>,
        name: String,
        size: u64,
        ty: Option<String>,
        pick: serde_json::Map<String, serde_json::Value>,
    },
    RemoveMember {
        name: String,
    },
    Field {
        offset: u64,
        size: u64,
        name: String,
        ty: Option<String>,
        pick: serde_json::Map<String, serde_json::Value>,
    },
    Remove {
        offset: u64,
    },
    Split {
        offset: u64,
        at: u64,
        name: String,
        pick: serde_json::Map<String, serde_json::Value>,
    },
    Merge {
        offset: u64,
    },
    Size {
        size: u64,
    },
    Rename {
        name: String,
        pick: serde_json::Map<String, serde_json::Value>,
    },
    Delete {
        instances: bool,
    },
}

/// The image's structures: the file's path, and each structure as listed.
pub type Listed = (String, Vec<ListedStructure>);

/// A structure of the list: its name, its size, how many fields it names, how many globals are
/// instances of it; whether its size is given, and the variables typed a pointer to it.
pub struct ListedStructure {
    pub union: bool,
    pub name: String,
    pub size: u64,
    pub fields: usize,
    pub instances: usize,
    pub sized: bool,
    pub pointed_by: Vec<String>,
}

/// Each address of a structure taken and passed to a call, by `(address, the access's
/// instruction)`: the callee's name, the call, the parameter's type and name.
type Passed = BTreeMap<(u64, u64), (String, u64, String, String)>;

/// The name a field proposed at `offset` takes where nothing names it better: what the C shows of
/// its bytes before it is named (`field_0x8`).
pub fn offset_name(offset: u64) -> String {
    format!("field_{offset:#x}")
}

/// The element type a pointer parameter's type points at, `const` dropped: `int` of `int *`;
/// `None` for a type that is no pointer, or a pointer to `void` or to a pointer of nothing known.
pub fn pointee(ty: &str) -> Option<String> {
    let t = ty.trim().strip_suffix('*')?.trim();
    let t = atlas_shared::types::collapse(&atlas_shared::types::without_qualifiers(t));
    (!t.is_empty() && t != "void").then_some(t)
}

/// The name a pointer parameter proposes for what it points at: its own, a trailing `p` (the C
/// habit of `mibp`, `sizep`) dropped.
pub fn pointee_name(param: &str) -> String {
    match param.strip_suffix('p') {
        Some(n) if n.len() > 1 && !n.ends_with('_') => n.to_string(),
        _ => param.to_string(),
    }
}

impl Workbench {
    /// The structures of the image shown's annotations/: each with its size, how many fields it
    /// names and how many globals are instances of it; and the file's path.
    pub fn image_structures(&self) -> Result<Listed, String> {
        let file = self
            .session
            .shown_file()
            .ok_or("no annotations file is open for the image shown")?;
        let path = file.path.as_path().display().to_string();
        let a = file.annotations()?;
        Ok((
            path,
            a.structures
                .iter()
                .map(|s| {
                    let n = a
                        .globals
                        .iter()
                        .filter(|g| !g.scalar && g.structure == s.name)
                        .count();
                    ListedStructure {
                        union: s.union,
                        name: s.name.clone(),
                        size: s.size,
                        fields: s.fields.len(),
                        instances: n,
                        sized: s.sized,
                        pointed_by: a
                            .pointing_to(&s.name)
                            .into_iter()
                            .map(|g| g.name.clone())
                            .collect(),
                    }
                })
                .collect(),
        ))
    }

    /// The globals of the image shown's annotations/ a person named (ATL-55.9): each instance of a
    /// structure and each one value, by address: its name, where, how many bytes, the structure
    /// or the type, how many.
    pub fn image_globals(&self) -> Result<Vec<atlas_api::NamedGlobal>, String> {
        let file = self
            .session
            .shown_file()
            .ok_or("no annotations file is open for the image shown")?;
        let a = file.annotations()?;
        let mut out: Vec<atlas_api::NamedGlobal> = a
            .globals
            .iter()
            .map(|g| atlas_api::NamedGlobal {
                name: g.name.clone(),
                at: g.at,
                size: g.size,
                structure: (!g.scalar).then(|| g.structure.clone()),
                ty: g.ty.clone(),
                count: g.count,
            })
            .collect();
        out.sort_by_key(|g| g.at);
        Ok(out)
    }

    /// The field a line of the C reads or writes through the global at `address`, the token
    /// `token` of `line` (owner, 2026-10-16): where the global is a variable typed a pointer to a
    /// structure of the image and the line dereferences it at a constant offset
    /// ([`through_pointer`]); `None` otherwise. A field of the structure that has those bytes
    /// already says why it is not named here.
    pub fn field_through(
        &self,
        shown: &Shown,
        line: &atlas_decomp::c::CLine,
        token: usize,
        address: u64,
    ) -> Option<crate::workbench::FieldThrough> {
        if let Shown::Unmeasured(_) = shown {
            return None;
        }
        let a = self.session.shown_file()?.annotations().ok()?;
        let g = a.globals.iter().find(|g| g.scalar && g.at == address)?;
        let structure = atlas_choices::annotations::pointed(g.ty.as_deref()?)?.to_string();
        self.field_in(&a, &structure, line, token)
    }

    /// [`Self::field_through`] of a local decomp declares a pointer to a structure of the image
    /// (`SceImeDialogContext *pSVar1`, a copy of the global): `declared` its type as declared.
    pub fn field_through_local(
        &self,
        shown: &Shown,
        line: &atlas_decomp::c::CLine,
        token: usize,
        declared: &str,
    ) -> Option<crate::workbench::FieldThrough> {
        if let Shown::Unmeasured(_) = shown {
            return None;
        }
        let a = self.session.shown_file()?.annotations().ok()?;
        let told = atlas_choices::annotations::pointed(declared)?;
        let structure = atlas_decomp::ghidra_facts::told_names(&a)
            .into_iter()
            .find(|(_, t)| t == told)
            .map(|(n, _)| n)?;
        self.field_in(&a, &structure, line, token)
    }

    /// The field of the image structure `structure` that `line` reads or writes through the
    /// pointer at `token`.
    fn field_in(
        &self,
        a: &atlas_choices::annotations::Annotations,
        structure: &str,
        line: &atlas_decomp::c::CLine,
        token: usize,
    ) -> Option<crate::workbench::FieldThrough> {
        let s = a.structure(structure)?;
        let texts: Vec<&str> = line.tokens.iter().map(|t| t.text.as_str()).collect();
        let (offset, width) = through_pointer(&texts, token)?;
        let at = line
            .tokens
            .get(token)
            .and_then(|t| t.address)
            .or_else(|| line.addresses.first().copied())?;
        let taken = s
            .fields
            .iter()
            .find(|f| f.offset < offset + width && offset < f.offset + f.size)
            .map(|f| {
                if f.offset == offset && f.size == width {
                    format!("{}.{} is that field already", s.name, f.name)
                } else {
                    format!("those bytes overlap {}.{}", s.name, f.name)
                }
            });
        Some(crate::workbench::FieldThrough {
            structure: s.name.clone(),
            offset,
            width,
            at,
            image: self.image_read_as().ok()?,
            taken,
        })
    }

    /// The image shown, as a reading of it names it (`libkernel.sprx`).
    pub fn image_read_as(&self) -> Result<String, String> {
        let measured = self.session.shown_measured()?;
        Ok(measured["image"]["name"].as_str().unwrap_or("").to_string())
    }

    /// The bytes a field of `spelling` holds in a structure of the image shown (ATL-44): the size
    /// its annotations/'s check holds a field's type to; `None` where it cannot say.
    pub fn field_type_size(&self, spelling: &str) -> Result<Option<u64>, String> {
        let file = self
            .session
            .shown_file()
            .ok_or("no annotations file is open for the image shown")?;
        Ok(atlas_choices::annotations::field_type_size(
            &file.doc, spelling,
        ))
    }

    /// The structure `name` of the image shown as its field table shows it (see the module).
    pub fn image_structure(&self, shown: &Shown, name: &str) -> Result<StructureView, String> {
        let file = self
            .session
            .shown_file()
            .ok_or("no annotations file is open for the image shown")?;
        let path = file.path.as_path().display().to_string();
        let a = file.annotations()?;
        let s = a
            .structure(name)
            .ok_or_else(|| format!("no structure of {path} is named {name:?}"))?
            .clone();
        let entry = file
            .doc
            .get("structures")
            .and_then(|v| v.as_array())
            .and_then(|l| l.iter().find(|e| e["name"].as_str() == Some(&s.name)))
            .cloned()
            .unwrap_or_default();
        let faults = file
            .faults()
            .into_iter()
            .filter_map(|f| {
                let about = fault_of(&file.doc, &f.at, &s.name)?;
                Some((about, f.code.to_string(), f.message))
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        // What follows can load a library, which registers its documents beside this one.
        drop(file);
        let measured = self.session.shown_measured()?.clone();
        let accesses = self.structure_accesses(&a, &s, &measured);
        let sourced = |name: &str| {
            let field = entry["fields"]
                .as_array()
                .and_then(|f| f.iter().find(|x| x["name"].as_str() == Some(name)));
            field.is_some_and(|f| {
                let backed = atlas_choices::names::backed_parts("field", f);
                backed.contains("name") && (f.get("type").is_none() || backed.contains("type"))
            })
        };
        let mut rows = Vec::new();
        let mut cursor = 0;
        let touching = |lo: u64, hi: u64| -> Vec<RowAccess> {
            accesses
                .iter()
                .filter(|x| x.offset < hi && lo < x.offset + x.width.unwrap_or(1).max(1))
                .cloned()
                .collect()
        };
        let mut fields = s.fields.clone();
        fields.sort_by_key(|f| f.offset);
        let gap = |rows: &mut Vec<Row>, lo: u64, hi: u64| {
            if hi > lo {
                rows.push(Row {
                    offset: lo,
                    size: hi - lo,
                    name: None,
                    ty: None,
                    sourced: true,
                    accesses: touching(lo, hi),
                    proposals: Vec::new(),
                });
            }
        };
        for f in &fields {
            gap(&mut rows, cursor, f.offset);
            rows.push(Row {
                offset: f.offset,
                size: f.size,
                name: Some(f.name.clone()),
                ty: f.ty.clone(),
                sourced: sourced(&f.name),
                accesses: touching(f.offset, f.offset + f.size),
                proposals: Vec::new(),
            });
            cursor = cursor.max(f.offset + f.size);
        }
        if !s.union {
            gap(&mut rows, cursor, s.size);
        }
        let image = measured["image"]["name"].as_str().unwrap_or("").to_string();
        let calls = self.passed_to(shown, &measured, &accesses);
        let instances: Vec<(String, u64, u64)> = a
            .globals
            .iter()
            .filter(|g| !g.scalar && g.structure == s.name)
            .map(|g| (g.name.clone(), g.at, g.count))
            .collect();
        let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
        for row in rows.iter_mut().filter(|r| r.name.is_none()) {
            row.proposals = proposals(row, &calls, &image);
            row.proposals
                .extend(padding(row, &instances, &names, &image));
        }
        if s.union {
            let mut proposals = Vec::new();
            if let Some(code) = &self.code {
                for local in a.locals.iter().filter(|l| {
                    l.ty.as_deref()
                        .is_some_and(|t| atlas_choices::annotations::type_name(t) == s.name)
                }) {
                    if !matches!(
                        local.storage,
                        atlas_choices::annotations::Storage::Stack { .. }
                    ) {
                        continue;
                    }
                    let panel =
                        code.split_panel(&self.session, &measured, local.function, local.storage);
                    if let (Ok(panel), Some(file)) = (panel, self.session.shown_file()) {
                        slot_members(
                            &mut proposals,
                            &panel.ranges,
                            &fields,
                            &file.doc,
                            &local.name,
                            &image,
                        );
                    }
                }
            }
            if rows.is_empty() && !proposals.is_empty() {
                rows.push(Row {
                    offset: 0,
                    size: s.size,
                    name: None,
                    ty: None,
                    sourced: true,
                    accesses: accesses.clone(),
                    proposals: Vec::new(),
                });
            }
            if let Some(row) = rows.first_mut() {
                row.proposals.extend(proposals);
            }
        }
        let mut users: Vec<String> = Vec::new();
        let mut first: Vec<&RowAccess> = accesses.iter().collect();
        first.sort_by_key(|x| x.at);
        for x in first {
            let id = self.session.function_start_id(&measured, x.function);
            if !users.contains(&id) {
                users.push(id);
            }
        }
        for local in a.locals.iter().filter(|l| {
            s.union
                && l.ty
                    .as_deref()
                    .is_some_and(|t| atlas_choices::annotations::type_name(t) == s.name)
        }) {
            let id = self.session.function_start_id(&measured, local.function);
            if !users.contains(&id) {
                users.push(id);
            }
        }
        let pointed_by: Vec<(String, u64, u64, Option<String>)> = a
            .pointing_to(&s.name)
            .into_iter()
            .map(|g| (g.name.clone(), g.at, g.size, g.ty.clone()))
            .collect();
        // A structure no instance lays is read where the code reads its pointer.
        if users.is_empty() {
            if let Some((_, at, _, _)) = pointed_by.first() {
                if let Ok(t) = self.session.touches(self.session.library(), *at) {
                    users.extend(t.functions.into_iter().map(|f| f.function.function));
                }
            }
        }
        Ok(StructureView {
            reading_at: entry["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| {
                    matches!(s["kind"].as_str(), Some("reading" | "model-reading"))
                        && s.get("corpus").is_none()
                        && s["image"] == measured["image"]["name"]
                })
                .and_then(|s| s["at"].as_str())
                .and_then(crate::reading::at),
            union: s.union,
            users,
            sized: s.sized,
            pointed_by,
            name: s.name.clone(),
            size: s.size,
            path,
            image,
            rows,
            instances,
            faults,
        })
    }

    /// Every measured access to every element of every instance of `s`, by its offset in `s`.
    fn structure_accesses(
        &self,
        a: &Annotations,
        s: &ImageStructure,
        measured: &serde_json::Value,
    ) -> Vec<RowAccess> {
        let mut out = Vec::new();
        for g in a
            .globals
            .iter()
            .filter(|g| !g.scalar && g.structure == s.name)
        {
            for k in 0..g.count {
                let start = g.at + k * s.size;
                for x in self.session.accesses_in(measured, start, start + s.size) {
                    if x.address < start {
                        continue;
                    }
                    out.push(RowAccess {
                        offset: x.address - start,
                        width: x.width,
                        access: x.access,
                        function: x.function,
                        name: x.name,
                        at: x.at,
                        instance: g.name.clone(),
                        address: x.address,
                    });
                }
            }
        }
        out.sort_by_key(|x| (x.offset, x.at));
        out
    }

    /// For each access that takes an address of a structure, the call its function passes that
    /// address to, where one does, as a parameter of a prototype decomp is told: the callee's
    /// name, the call's address, the parameter's type and name. Read from the instructions alone
    /// ([`effects`]); nothing is decompiled.
    fn passed_to(
        &self,
        shown: &Shown,
        measured: &serde_json::Value,
        accesses: &[RowAccess],
    ) -> Passed {
        let mut out = BTreeMap::new();
        if let Shown::Unmeasured(_) = shown {
            return out;
        }
        let Some(code) = self.code.as_ref() else {
            return out;
        };
        let taken: Vec<&RowAccess> = accesses.iter().filter(|x| x.access == "address").collect();
        if taken.is_empty() {
            return out;
        }
        let found = code.instructions(&self.session, measured, |image, naming| {
            let mut effects: BTreeMap<u64, Option<Effects>> = BTreeMap::new();
            let mut sites = Vec::new();
            for x in &taken {
                let Some(e) = effects
                    .entry(x.function)
                    .or_insert_with(|| effects::of(image, x.function).ok())
                else {
                    continue;
                };
                for c in &e.calls {
                    let Some(p) = c.args.iter().position(|v| *v == Seen::Address(x.address)) else {
                        continue;
                    };
                    let callee = super::global_names::callee_name(c.jump.as_ref(), naming);
                    sites.push((x.address, x.at, c.at, c.jump.clone(), p, callee));
                }
            }
            Ok(sites)
        });
        for (address, access_at, call, jump, p, callee) in found.unwrap_or_default() {
            let Some(jump) = jump.filter(|j| !matches!(j, Jump::Local(_))) else {
                continue;
            };
            let Ok(Some(f)) = code.function_at(&self.session, measured, &jump) else {
                continue;
            };
            let Some(signature) = f.prototype.signature() else {
                continue;
            };
            let Some((ty, name)) = signature.params.and_then(|ps| ps.get(p).cloned()) else {
                continue;
            };
            let callee = callee.unwrap_or_else(|| f.name.clone());
            let name = name.unwrap_or_else(|| format!("arg{p}"));
            out.entry((address, access_at))
                .or_insert((callee, call, ty, name));
        }
        out
    }

    /// The ranges of the image's data the globals of `structure` cover.
    fn instances_of(&self, structure: &str) -> Vec<(u64, u64)> {
        let name = atlas_choices::annotations::type_name(structure);
        let read = self.session.shown_file().and_then(|f| f.read().ok());
        read.iter()
            .flat_map(|a| &a.globals)
            .filter(|g| g.structure == name)
            .map(|g| (g.at, g.at.saturating_add(g.size)))
            .collect()
    }

    /// The structure `structure` of the image shown changed by `change` (ATL-42), one edit: its
    /// sources as `change`'s picks write them, held to check's rules as it is made. The message,
    /// or the refusal with the field it is about.
    pub fn restructure(
        &mut self,
        shown: &Shown,
        structure: &str,
        change: Change,
    ) -> Result<String, FieldRefusal> {
        if let Shown::Unmeasured(_) = shown {
            return Err(FieldRefusal::whole(
                "a library nothing measures is read-only: its annotations/ is not this session's",
            ));
        }
        let quote = self.quote_address(shown);
        // A field is read wherever a global of the structure is accessed (atl-107.48).
        let laid = self.instances_of(structure);
        let source = |part: &str, also: &[String], pick: &serde_json::Map<String, _>| {
            self.held_source_over(
                &laid,
                Some(shown),
                crate::reading::entry_subject("structures", &serde_json::Value::Null).1,
                part,
                also,
                pick,
                &quote,
            )
            .map(|(s, _)| s)
        };
        let reshape = match change {
            Change::Kind { union } => Reshape::Kind { union },
            Change::RemoveMember { name } => Reshape::RemoveMember { name },
            Change::Member {
                old_name,
                name,
                size,
                ty,
                pick,
            } => {
                let also = if ty.is_some() {
                    vec!["type".to_string()]
                } else {
                    vec![]
                };
                Reshape::Member {
                    old_name,
                    name,
                    size,
                    ty,
                    source: Some(source("name", &also, &pick)?),
                }
            }
            Change::Field {
                offset,
                size,
                name,
                ty,
                pick,
            } => {
                let also: Vec<String> = ty
                    .as_ref()
                    .filter(|t| !t.trim().is_empty())
                    .map(|_| vec!["type".to_string()])
                    .unwrap_or_default();
                // ATL-59.21: the measurement backs a field's mechanical name (`pad_34`),
                // as check has it, and its type: the padding Module state proposes.
                let measured = pick.get("kind").and_then(|k| k.as_str()) == Some("measurement")
                    && atlas_choices::names::is_mechanical_name(&name, offset);
                let source = match pick.get("fact").and_then(|f| f.as_str()) {
                    Some(fact) if measured && !fact.trim().is_empty() => {
                        let mut parts = vec![serde_json::json!("name")];
                        parts.extend(also.iter().map(|a| serde_json::json!(a)));
                        serde_json::json!({"for": parts, "kind": "measurement", "fact": fact})
                    }
                    _ => source("name", &also, &pick)?,
                };
                Reshape::Field {
                    offset,
                    size,
                    name,
                    ty,
                    source: Some(source),
                }
            }
            Change::Remove { offset } => Reshape::Remove { offset },
            Change::Split {
                offset,
                at,
                name,
                pick,
            } => Reshape::Split {
                offset,
                at,
                name,
                source: Some(source("name", &[], &pick)?),
            },
            Change::Merge { offset } => Reshape::Merge { offset },
            Change::Size { size } => Reshape::Size { size },
            Change::Rename { name, pick } => Reshape::Rename {
                name,
                source: Some(source("structure", &[], &pick)?),
            },
            Change::Delete { instances } => Reshape::Delete { instances },
        };
        drop(quote);
        let mut file = self
            .session
            .shown_annotations()
            .map_err(|r| FieldRefusal::whole(r.0))?;
        file.reshape(structure, &reshape)
            .map_err(|(field, r)| FieldRefusal {
                field,
                message: r.0,
            })
    }
}

/// The field of the structure `name` a fault at `at` of `doc` is about: `Some(Some("+0xc"))`,
/// `Some(None)` for the whole structure, `None` for a fault of anything else.
fn fault_of(
    doc: &serde_json::Map<String, serde_json::Value>,
    at: &str,
    name: &str,
) -> Option<Option<String>> {
    let index = |key: &str| -> Option<usize> {
        let rest = at.split_once(&format!("{key}["))?.1;
        rest.split(']').next()?.parse().ok()
    };
    let list = |key: &str| doc.get(key).and_then(|v| v.as_array());
    let structure = if at.starts_with("structures[") {
        list("structures")?.get(index("structures")?)?
    } else if at.starts_with("globals[") {
        let g = list("globals")?.get(index("globals")?)?;
        let ty = atlas_choices::annotations::type_name(g["type"].as_str()?);
        list("structures")?
            .iter()
            .find(|s| s["name"].as_str() == Some(ty))?
    } else {
        return None;
    };
    if structure["name"].as_str() != Some(name) {
        return None;
    }
    Some(
        index("fields")
            .and_then(|j| structure["fields"].get(j)?["offset"].as_u64())
            .map(|o| format!("+{o:#x}")),
    )
}

/// The fields a gap's accesses propose (see the module): for each offset an access begins at in
/// it, the widest access there, up to the next offset one begins at; where an address taken there
/// is passed to a parameter of a known prototype, that parameter's type, an array of as many as
/// the gap holds from there.
fn proposals(row: &Row, calls: &Passed, image: &str) -> Vec<FieldProposal> {
    let end = row.offset + row.size;
    let starts: std::collections::BTreeSet<u64> = row
        .accesses
        .iter()
        .map(|x| x.offset)
        .filter(|o| *o >= row.offset && *o < end)
        .collect();
    let mut out = Vec::new();
    for &o in &starts {
        let next = starts.range(o + 1..).next().copied().unwrap_or(end);
        let here: Vec<&RowAccess> = row.accesses.iter().filter(|x| x.offset == o).collect();
        // An address passed to a parameter of a known prototype: that parameter's type.
        for x in here.iter().filter(|x| x.access == "address") {
            let Some((callee, call, ty, param)) = calls.get(&(x.address, x.at)) else {
                continue;
            };
            let Some(element) = pointee(ty) else { continue };
            let Some(unit) =
                atlas_shared::types::type_size(&element, &BTreeMap::new()).filter(|u| *u > 0)
            else {
                continue;
            };
            let span = end - o;
            let n = span / unit;
            if n == 0 {
                continue;
            }
            let (ty_proposed, size) = if n == 1 {
                (element.clone(), unit)
            } else {
                (format!("{element} [{n}]"), n * unit)
            };
            let name = pointee_name(param);
            let fact = format!(
                "{} passes &{}+{o:#x} at {:#x} to {callee}'s {}{param} (call at {call:#x}): {}; the \
                 gap from +{o:#x} holds {span} bytes, {n} of {element}",
                x.name,
                x.instance,
                x.at,
                if ty.trim().ends_with('*') {
                    ty.trim().to_string()
                } else {
                    format!("{} ", ty.trim())
                },
                if n == 1 {
                    format!("one {element}")
                } else {
                    format!("an array of {element}")
                }
            );
            if !out.iter().any(|p: &FieldProposal| {
                p.offset == o && p.ty.as_deref() == Some(ty_proposed.as_str())
            }) {
                out.push(FieldProposal {
                    offset: o,
                    size,
                    name,
                    ty: Some(ty_proposed),
                    fact,
                    image: image.to_string(),
                    at: *call,
                    padding: None,
                });
            }
        }
        // The widest access that begins there, as wide as the bytes up to the next one allow.
        let Some(widest) = here
            .iter()
            .filter(|x| x.width.is_some())
            .max_by_key(|x| x.width)
        else {
            continue;
        };
        let width = widest.width.unwrap_or(1).min(next - o);
        let mut functions: Vec<&str> = Vec::new();
        for x in &here {
            if !functions.contains(&x.name.as_str()) {
                functions.push(&x.name);
            }
        }
        let kinds: std::collections::BTreeSet<&str> =
            here.iter().map(|x| x.access.as_str()).collect();
        out.push(FieldProposal {
            offset: o,
            size: width,
            name: offset_name(o),
            ty: None,
            fact: format!(
                "{} {}-byte {} at +{o:#x} by {} (first at {:#x}, through {})",
                here.len(),
                width,
                kinds.into_iter().collect::<Vec<_>>().join("/"),
                functions.join(", "),
                widest.at,
                widest.instance
            ),
            image: image.to_string(),
            at: widest.at,
            padding: None,
        });
    }
    out
}

/// The multiple of bytes the gap `[offset, end)` rounds `offset` up to, where that is all it does:
/// the largest of 8, 4 and 2 that `end` is a multiple of and `offset` is not, `end` the next one
/// up from `offset`. `None` for a gap that begins on such a boundary, or is wider than it rounds.
pub fn rounds_to(offset: u64, end: u64) -> Option<u64> {
    [8, 4, 2].into_iter().find(|a| {
        end.is_multiple_of(*a) && !offset.is_multiple_of(*a) && offset.div_ceil(*a) * a == end
    })
}

/// Padding for a gap (ATL-59.21): where no measured access to any instance of the structure
/// touches its bytes and they only round its start up to a multiple of 8, 4 or 2 ([`rounds_to`]),
/// the bytes as `uint8_t [n]` under the name a field gets from its offset alone
/// (`pad_34`, the offset in hex, decision-18), a name a measurement may back
/// (`names::is_mechanical_name`). None for a gap the
/// code touches, for a structure with no instance (a local's type is held to no access, so its
/// bytes are not known to be untouched), or where the name is taken.
fn padding(
    row: &Row,
    instances: &[(String, u64, u64)],
    names: &[String],
    image: &str,
) -> Option<FieldProposal> {
    if !row.accesses.is_empty() || instances.is_empty() {
        return None;
    }
    let end = row.offset + row.size;
    let align = rounds_to(row.offset, end)?;
    let name = format!("pad_{:x}", row.offset);
    if names.contains(&name) {
        return None;
    }
    let through: Vec<String> = instances
        .iter()
        .map(|(n, at, count)| match count {
            1 => format!("{n} at {at:#x}"),
            c => format!("{n} at {at:#x}, {c} of them"),
        })
        .collect();
    Some(FieldProposal {
        offset: row.offset,
        size: row.size,
        name,
        ty: Some(format!("uint8_t [{}]", row.size)),
        fact: format!(
            "no measured access touches +{:#x} to +{end:#x} through {}: the {} bytes round +{:#x} \
             up to +{end:#x}, a multiple of {align}",
            row.offset,
            through.join(", "),
            row.size,
            row.offset
        ),
        image: image.to_string(),
        at: instances[0].1 + row.offset,
        padding: Some(align),
    })
}

/// What a line of the C reads or writes through the pointer the token at `token` is (owner,
/// 2026-10-16): the offset into what it points to and the width, read from the code as decomp
/// prints it. `*(T *)((int8)g + 0xd8)` is 0xd8 and `T`'s size, `*(T *)g` 0 and `T`'s, through a
/// structure told decomp `*(T *)(g->field_0x0 + 0xc0)` 0xc0 and `g->field_0x0[0xd0]` 0xd0 and
/// one byte; `None` where the token is not dereferenced at a constant offset, or a field it has
/// already is read (`g->name`).
pub fn through_pointer(texts: &[&str], token: usize) -> Option<(u64, u64)> {
    let start: usize = texts.get(..token)?.iter().map(|t| t.len()).sum();
    let text = texts.concat();
    let me = texts.get(token)?;
    let (before, after) = (&text[..start], &text[start + me.len()..]);
    // After it: a filler of a structure decomp is told, then an index or an offset added.
    let mut rest = after.trim_start();
    let mut base = 0;
    let mut filler = false;
    if let Some(r) = rest.strip_prefix("->") {
        let end = r
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(r.len());
        base = atlas_choices::described::filler_offset(&r[..end])?;
        filler = true;
        rest = r[end..].trim_start();
    }
    let number = |s: &str| -> Option<(u64, usize)> {
        let lead = s.len();
        let s = s.trim_start();
        let end = s
            .find(|c: char| !(c.is_ascii_alphanumeric()))
            .unwrap_or(s.len());
        let n = &s[..end];
        let v = match n.strip_prefix("0x") {
            Some(h) => u64::from_str_radix(h, 16).ok()?,
            None => n.parse().ok()?,
        };
        Some((v, lead - s.len() + end))
    };
    if filler {
        if let Some(r) = rest.strip_prefix('[') {
            let (i, used) = number(r)?;
            r[used..].trim_start().strip_prefix(']')?;
            return Some((base + i, 1));
        }
    }
    // Inside parentheses (`*(T *)(g + 8)`, `*(T *)(g)`), or the pointer itself dereferenced
    // (`*(T *)g`).
    let (offset, inside) = match rest.strip_prefix('+') {
        Some(r) => {
            let (n, used) = number(r)?;
            r[used..].trim_start().strip_prefix(')')?;
            (base + n, true)
        }
        None => (base, rest.starts_with(')')),
    };
    // Before it: `*(T *)(`, a cast of the pointer (`(int8)`) and the parentheses between.
    let mut b = before.trim_end();
    if b.ends_with(')') {
        let open = b.rfind('(')?;
        let cast = &b[open + 1..b.len() - 1];
        if cast
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ' ')
        {
            b = b[..open].trim_end();
        }
    }
    let b = if inside {
        b.strip_suffix('(')?
            .trim_end()
            .trim_end_matches('(')
            .trim_end()
    } else {
        b
    };
    let b = b
        .strip_suffix(')')?
        .trim_end()
        .strip_suffix('*')?
        .trim_end();
    let at = b.rfind("*(")?;
    let width = decomp_width(b[at + 2..].trim())?;
    Some((offset, width))
}

/// The bytes a type decomp prints in a cast holds: its own words (`int8`, `uint4`, `xunknown2`,
/// `undefined1`), a pointer's 8, C's spellings by atlas-shared.
fn decomp_width(ty: &str) -> Option<u64> {
    if ty.ends_with('*') {
        return Some(8);
    }
    for word in ["uint", "int", "xunknown", "undefined", "float"] {
        if let Some(n) = ty.strip_prefix(word).and_then(|n| n.parse::<u64>().ok()) {
            return Some(n);
        }
    }
    match ty {
        "char" | "byte" | "bool" => Some(1),
        "short" | "ushort" => Some(2),
        "long" | "ulong" | "double" => Some(8),
        _ => atlas_shared::types::type_size(ty, &BTreeMap::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is read or written through a pointer, from the C as decomp prints it (owner,
    /// 2026-10-16). The controls: the pointer itself, a field already named, and an offset that
    /// is no constant give nothing.
    #[test]
    fn what_is_read_through_a_pointer_is_its_offset_and_width() {
        let g = "g_ctx";
        let read = |parts: &[&str]| {
            let k = parts.iter().position(|p| *p == g).expect("the pointer");
            through_pointer(parts, k)
        };
        assert_eq!(
            Some((0xd8, 8)),
            read(&["if (7 < *(uint8 *)((int8)", g, " + 0xd8)) {"])
        );
        assert_eq!(
            Some((0xc0, 2)),
            read(&["*(xunknown2 *)((int8)", g, " + 0xc0) = 0;"])
        );
        assert_eq!(Some((0, 4)), read(&["x = *(uint4 *)", g, ";"]));
        assert_eq!(Some((0, 4)), read(&["x = *(uint4 *)(", g, ");"]));
        assert_eq!(
            Some((0xc0, 8)),
            read(&["iVar4 = *(int8 *)(", g, "->field_0x0 + 0xc0);"])
        );
        assert_eq!(Some((0xd3, 1)), read(&["", g, "->field_0x0[0xd3] = 0;"]));
        // The controls.
        assert_eq!(None, read(&["fn_5860((int8)", g, ");"]));
        assert_eq!(None, read(&["if (", g, " != NULL) {"]));
        assert_eq!(None, read(&["x = ", g, "->text_capacity;"]));
        assert_eq!(None, read(&["*(int8 *)((int8)", g, " + i) = 0;"]));
    }

    /// A pointer parameter proposes what it points at, named without C's trailing `p`. The
    /// controls: `void *` and a non-pointer propose no type, and a name that is only `p` keeps it.
    #[test]
    fn a_pointer_parameter_proposes_its_pointee() {
        assert_eq!(Some("int".to_string()), pointee("int *"));
        assert_eq!(Some("char".to_string()), pointee("const char *"));
        assert_eq!(None, pointee("void *"));
        assert_eq!(None, pointee("size_t"));
        assert_eq!("mib", pointee_name("mibp"));
        assert_eq!("size", pointee_name("sizep"));
        assert_eq!("p", pointee_name("p"));
        assert_eq!("name", pointee_name("name"));
    }

    fn access(offset: u64, width: Option<u64>, kind: &str) -> RowAccess {
        RowAccess {
            offset,
            width,
            access: kind.into(),
            function: 0x100,
            name: "fn_100".into(),
            at: 0x100 + offset,
            instance: "cache".into(),
            address: 0x5000 + offset,
        }
    }

    /// A gap proposes a field where each access begins, as wide as the widest there allows, and an
    /// address passed to `int *mibp` an `int [n]` filling the gap. The controls: a gap no access
    /// begins in proposes nothing, and with no call known the address taken proposes no type.
    #[test]
    fn a_gap_proposes_its_accesses_and_a_parameter_s_type() {
        let row = Row {
            offset: 8,
            size: 0x30,
            name: None,
            ty: None,
            sourced: true,
            accesses: vec![
                access(8, Some(4), "read"),
                access(8, Some(4), "write"),
                access(0xc, None, "address"),
            ],
            proposals: Vec::new(),
        };
        let mut calls = BTreeMap::new();
        calls.insert(
            (0x500c, 0x10c),
            (
                "sysctlnametomib".to_string(),
                0x200,
                "int *".to_string(),
                "mibp".to_string(),
            ),
        );
        let p = proposals(&row, &calls, "libkernel.sprx");
        let at8 = p.iter().find(|p| p.offset == 8).expect("+0x8");
        assert_eq!(
            (4, "field_0x8", None),
            (at8.size, at8.name.as_str(), at8.ty.as_deref())
        );
        let mib = p.iter().find(|p| p.offset == 0xc).expect("+0xc");
        assert_eq!(
            (44, "mib", Some("int [11]")),
            (mib.size, mib.name.as_str(), mib.ty.as_deref())
        );
        assert!(
            mib.fact.contains("sysctlnametomib's int *mibp"),
            "{}",
            mib.fact
        );
        assert!(proposals(&row, &BTreeMap::new(), "x")
            .iter()
            .all(|p| p.ty.is_none()));
        let empty = Row {
            accesses: Vec::new(),
            ..row
        };
        assert!(proposals(&empty, &calls, "x").is_empty());
    }

    /// ATL-59.21: a gap no access touches, which only rounds its start up to a multiple of 8, 4 or
    /// 2, is proposed as padding: `uint8_t [n]` under its mechanical name, the multiple said. The
    /// controls: a gap beginning on a boundary, one wider than it rounds, a gap the code touches,
    /// a structure with no instance and a name already taken propose none.
    #[test]
    fn an_untouched_gap_that_rounds_up_is_proposed_as_padding() {
        assert_eq!(Some(8), rounds_to(52, 56));
        assert_eq!(Some(4), rounds_to(1, 4));
        assert_eq!(Some(2), rounds_to(5, 6));
        assert_eq!(Some(4), rounds_to(3, 4));
        assert_eq!(None, rounds_to(48, 56), "begins on a boundary");
        assert_eq!(None, rounds_to(52, 64), "wider than it rounds");
        assert_eq!(None, rounds_to(0, 4));
        let gap = Row {
            offset: 52,
            size: 4,
            name: None,
            ty: None,
            sourced: true,
            accesses: Vec::new(),
            proposals: Vec::new(),
        };
        let instances = vec![
            ("total".to_string(), 0x58040, 1),
            ("avail".to_string(), 0x58078, 1),
        ];
        let p = padding(&gap, &instances, &[], "libkernel.sprx").expect("padding");
        assert_eq!(
            (52, 4, "pad_34", Some("uint8_t [4]"), Some(8)),
            (
                p.offset,
                p.size,
                p.name.as_str(),
                p.ty.as_deref(),
                p.padding
            )
        );
        assert!(
            p.fact.contains("total at 0x58040, avail at 0x58078"),
            "{}",
            p.fact
        );
        assert_eq!(0x58040 + 52, p.at);
        let touched = Row {
            accesses: vec![access(52, Some(4), "read")],
            ..gap.clone()
        };
        assert_eq!(None, padding(&touched, &instances, &[], "x"));
        assert_eq!(None, padding(&gap, &[], &[], "x"), "a local's type");
        assert_eq!(
            None,
            padding(&gap, &instances, &["pad_34".to_string()], "x")
        );
        let wide = Row {
            offset: 48,
            size: 8,
            ..gap
        };
        assert_eq!(None, padding(&wide, &instances, &[], "x"));
    }
}

/// Alternative readings of one slot, keeping scalar widths distinct from ioctl payloads even
/// when both happen to be eight bytes. Each proposal keeps the analysis's evidence and span.
fn slot_members(
    out: &mut Vec<FieldProposal>,
    ranges: &[atlas_decomp::split::SlotRange],
    fields: &[atlas_choices::annotations::GlobalField],
    doc: &serde_json::Map<String, serde_json::Value>,
    local: &str,
    image: &str,
) {
    for range in ranges {
        let Some((ty, why)) = &range.inferred else {
            continue;
        };
        let Some(size) = atlas_choices::annotations::field_type_size(doc, ty).filter(|n| *n > 0)
        else {
            continue;
        };
        let stem = if ty.starts_with("char [") {
            "path"
        } else if why.contains("ioctl") {
            "size"
        } else {
            "count"
        };
        if fields
            .iter()
            .any(|f| f.ty.as_ref() == Some(ty) && f.name == stem)
            || out
                .iter()
                .any(|p| p.ty.as_ref() == Some(ty) && p.name == stem)
        {
            continue;
        }
        let mut name = stem.to_string();
        while fields.iter().any(|f| f.name == name) || out.iter().any(|p| p.name == name) {
            name.push('_');
        }
        out.push(FieldProposal {
            offset: 0,
            size,
            name,
            ty: Some(ty.clone()),
            fact: format!(
                "{local}: {why} (slot range {:#x} to {:#x})",
                range.from, range.to
            ),
            image: image.to_string(),
            at: range.from,
            padding: None,
        });
    }
}

#[cfg(test)]
mod union_tests {
    use super::*;
    use atlas_decomp::split::SlotRange;

    /// The same-width counter and ioctl output remain alternatives. Removing a range's evidence
    /// removes its proposal, and an existing member is not proposed again.
    #[test]
    fn a_slots_calls_and_widths_propose_union_members_with_evidence() {
        let range = |ty: &str, why: &str| SlotRange {
            from: 0x100,
            to: 0x110,
            inferred: Some((ty.into(), why.into())),
            uses: Vec::new(),
            tokens: Vec::new(),
        };
        let mut ranges = vec![
            range("uint64_t", "8-byte write"),
            range("char [32]", "passed to snprintf as char *, 32 bytes"),
            range("uint64_t", "written by ioctl's command, 8 bytes"),
        ];
        let mut out = Vec::new();
        slot_members(
            &mut out,
            &ranges,
            &[],
            &Default::default(),
            "scratch",
            "synthetic.sprx",
        );
        assert_eq!(
            vec![("count", 8), ("path", 32), ("size", 8)],
            out.iter()
                .map(|p| (p.name.as_str(), p.size))
                .collect::<Vec<_>>()
        );
        assert!(out.iter().all(|p| p.offset == 0
            && p.at == 0x100
            && p.fact.contains("slot range 0x100 to 0x110")));
        assert!(out[1].fact.contains("snprintf"));
        assert!(out[2].fact.contains("ioctl"));
        ranges[1].inferred = None;
        let fields = vec![atlas_choices::annotations::GlobalField {
            offset: 0,
            size: 8,
            name: "count".into(),
            ty: Some("uint64_t".into()),
        }];
        out.clear();
        slot_members(
            &mut out,
            &ranges,
            &fields,
            &Default::default(),
            "scratch",
            "synthetic.sprx",
        );
        assert_eq!(1, out.len());
        assert_eq!("size", out[0].name);
        out.clear();
        slot_members(
            &mut out,
            &[],
            &[],
            &Default::default(),
            "scratch",
            "synthetic.sprx",
        );
        assert!(out.is_empty());
    }
}
