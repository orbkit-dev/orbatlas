//! ATL-42's answers: an image's structures and each one's field table, read from the recording,
//! and a structure's change applied to the in-memory copy as atlas-app makes it (its rows; the C
//! is not decompiled again, which atlas-app does).

use atlas_api::{
    Edit, FieldRow, FunctionId, ImageStructure, ImageStructures, Refusal, StructureAt,
    StructureChange, TypeSizeAt,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StructureViews {
    /// Each image's structures, asked by a function of it.
    #[serde(default)]
    pub lists: Vec<(FunctionId, Result<ImageStructures, Refusal>)>,
    /// Each structure listed, as its field table shows it.
    #[serde(default)]
    pub tables: Vec<(StructureAt, Result<ImageStructure, Refusal>)>,
    /// ATL-44: the size of each type asked of a field, by the image of a function.
    #[serde(default)]
    pub sizes: Vec<(TypeSizeAt, Result<Option<u64>, Refusal>)>,
}

fn not_recorded<T>(what: String) -> Result<T, Refusal> {
    Err(Refusal::NotFound {
        why: format!("{what} was not recorded"),
    })
}

impl StructureViews {
    /// The structures of the image `function` is in: those recorded for it, else for another
    /// function of its library, which is in the same image.
    pub fn list(&self, function: &FunctionId) -> Result<ImageStructures, Refusal> {
        let found = self.lists.iter().find(|(k, _)| k == function).or_else(|| {
            self.lists
                .iter()
                .find(|(k, _)| k.library == function.library)
        });
        match found {
            // As recorded: the function it was asked by is the one its edits name.
            Some((_, Ok(l))) => Ok(l.clone()),
            Some((_, Err(r))) => Err(r.clone()),
            None => not_recorded(format!("the structures of {}", function.library)),
        }
    }

    /// The structure `of`, by its name in `of`'s library.
    pub fn table(&self, of: &StructureAt) -> Result<ImageStructure, Refusal> {
        let found = self.tables.iter().find(|(k, _)| k == of).or_else(|| {
            self.tables
                .iter()
                .find(|(k, _)| k.name == of.name && k.function.library == of.function.library)
        });
        match found {
            Some((_, Ok(t))) => Ok(t.clone()),
            Some((_, Err(r))) => Err(r.clone()),
            None => not_recorded(format!("the structure {}", of.name)),
        }
    }

    /// The bytes a field of the type `of` holds: as recorded for its image (a function of its
    /// library); a type not recorded is refused, never guessed.
    pub fn size(&self, of: &TypeSizeAt) -> Result<Option<u64>, Refusal> {
        let found = self.sizes.iter().find(|(k, _)| k == of).or_else(|| {
            self.sizes.iter().find(|(k, _)| {
                k.spelling == of.spelling && k.function.library == of.function.library
            })
        });
        match found {
            Some((_, a)) => a.clone(),
            None => not_recorded(format!("the size of {:?}", of.spelling)),
        }
    }

    /// Every structure listed with no field table.
    pub fn gaps(&self, gaps: &mut Vec<String>) {
        for (f, l) in &self.lists {
            let Ok(l) = l else { continue };
            for s in &l.structures {
                let at = StructureAt {
                    function: f.clone(),
                    name: s.name.clone(),
                };
                if !self.tables.iter().any(|(k, _)| *k == at) {
                    gaps.push(format!("no field table of the structure {}", s.name));
                }
            }
        }
    }

    /// A variable of its own at `at` of `library`'s image named and typed, as atlas-app lays it:
    /// the global there, an instance or one value, made one value; an empty name takes it away.
    /// The structure an instance was of stays, one instance fewer.
    fn name_variable(&mut self, library: &str, at: u64, size: u64, name: &str, ty: Option<&str>) {
        for (k, l) in &mut self.lists {
            let Ok(l) = l else { continue };
            if k.library != library {
                continue;
            }
            let was = l.globals.iter().position(|g| g.at == at);
            let of = was.and_then(|i| l.globals[i].structure.clone());
            if let Some(s) = of {
                for row in l.structures.iter_mut().filter(|r| r.name == s) {
                    row.instances = row.instances.saturating_sub(1);
                }
            }
            if name.trim().is_empty() {
                if let Some(i) = was {
                    l.globals.remove(i);
                }
                continue;
            }
            let g = atlas_api::NamedGlobal {
                name: name.trim().to_string(),
                at,
                size,
                structure: None,
                ty: ty.map(str::to_string).filter(|t| !t.trim().is_empty()),
                count: 1,
            };
            match was {
                Some(i) => l.globals[i] = g,
                None => {
                    l.globals.push(g);
                    l.globals.sort_by_key(|g| g.at);
                }
            }
        }
        for (k, t) in &mut self.tables {
            let Ok(t) = t else { continue };
            if k.function.library == library {
                t.instances.retain(|i| i.at != at);
            }
        }
    }

    /// The structure `name` of `library`'s image removed, as atlas-app removes it; with
    /// `instances`, the globals that are instances of it with it.
    fn delete(&mut self, library: &str, name: &str, instances: bool) {
        self.tables
            .retain(|(k, _)| k.function.library != library || k.name != name);
        for (k, l) in &mut self.lists {
            let Ok(l) = l else { continue };
            if k.library != library {
                continue;
            }
            l.structures.retain(|r| r.name != name);
            if instances {
                l.globals.retain(|g| g.structure.as_deref() != Some(name));
            }
        }
    }

    /// The structure a variable is made pointing to, as atlas-app makes it (owner, 2026-10-16): a
    /// structure of the image with no instance and no field, its size given or not yet known,
    /// listed and with its (empty) field table.
    fn make_pointed(
        &mut self,
        function: &FunctionId,
        s: &atlas_api::NewStructure,
        by: &str,
        at: u64,
        size: u64,
    ) {
        let name = s.name.trim().to_string();
        let pointer = atlas_api::NamedGlobal {
            name: by.to_string(),
            at,
            size,
            structure: None,
            ty: Some(format!("struct {name} *")),
            count: 1,
        };
        let mut made = Vec::new();
        for (k, l) in &mut self.lists {
            let Ok(l) = l else { continue };
            if k.library != function.library || l.structures.iter().any(|r| r.name == name) {
                continue;
            }
            l.structures.push(atlas_api::ImageStructureRow {
                union: false,
                name: name.clone(),
                size: s.size.unwrap_or(0),
                fields: 0,
                instances: 0,
                size_unknown: s.size.is_none(),
                pointed_by: vec![by.to_string()],
            });
            made.push((k.clone(), l.path.clone(), l.image.clone()));
        }
        for (k, path, image) in made {
            let at = StructureAt {
                function: k,
                name: name.clone(),
            };
            if self.tables.iter().any(|(t, _)| *t == at) {
                continue;
            }
            let bytes = s.size.unwrap_or(0);
            self.tables.push((
                at.clone(),
                Ok(ImageStructure {
                    reading_at: None,
                    union: false,
                    at,
                    size: bytes,
                    path,
                    image,
                    rows: if bytes > 0 {
                        vec![gap(0, bytes)]
                    } else {
                        Vec::new()
                    },
                    instances: Vec::new(),
                    faults: Vec::new(),
                    users: Vec::new(),
                    size_unknown: s.size.is_none(),
                    pointed_by: vec![pointer.clone()],
                }),
            ));
        }
    }

    /// `edit` applied, where it is a change of a structure recorded.
    pub fn apply(&mut self, edit: &Edit, code: &crate::code::CodeViews) {
        if let Edit::Global {
            function,
            at,
            size,
            name,
            ..
        } = edit
        {
            let name = name.trim().trim_start_matches("struct ").trim();
            // Naming a stretch makes an image structure and its first instance, not just
            // a label on the measured range. The queue reads these lists after an edit.
            let mut made = Vec::new();
            for (k, list) in &mut self.lists {
                let Ok(list) = list else { continue };
                if k.library != function.library || name.is_empty() {
                    continue;
                }
                if !list.structures.iter().any(|s| s.name == name) {
                    list.structures.push(atlas_api::ImageStructureRow {
                        union: false,
                        name: name.into(),
                        size: *size,
                        fields: 0,
                        instances: 0,
                        size_unknown: false,
                        pointed_by: Vec::new(),
                    });
                    made.push((k.clone(), list.path.clone(), list.image.clone()));
                }
                list.globals.retain(|g| g.at != *at);
                list.globals.push(atlas_api::NamedGlobal {
                    name: name.into(),
                    at: *at,
                    size: *size,
                    structure: Some(name.into()),
                    ty: None,
                    count: 1,
                });
                list.globals.sort_by_key(|g| g.at);
                for row in &mut list.structures {
                    row.instances = list
                        .globals
                        .iter()
                        .filter(|g| g.structure.as_deref() == Some(&row.name))
                        .count();
                }
            }
            for (function, path, image) in made {
                let key = StructureAt {
                    function,
                    name: name.into(),
                };
                self.tables.push((
                    key.clone(),
                    Ok(ImageStructure {
                        reading_at: None,
                        union: false,
                        at: key,
                        size: *size,
                        path,
                        image,
                        rows: vec![gap(0, *size)],
                        instances: vec![atlas_api::Instance {
                            name: name.into(),
                            at: *at,
                            count: 1,
                        }],
                        faults: Vec::new(),
                        users: Vec::new(),
                        size_unknown: false,
                        pointed_by: Vec::new(),
                    }),
                ));
            }
            return;
        }
        let variable = match edit {
            Edit::GlobalVariable {
                function,
                at,
                size,
                name,
                ty,
                structure,
                ..
            } => Some((function, *at, *size, name, ty, structure)),
            Edit::Object {
                function,
                nid,
                name,
                ty,
                structure,
                library: None,
                ..
            } => code.globals.iter().find_map(|(t, p)| {
                let p = p.as_ref().ok()?;
                (t.function.library == function.library
                    && p.object.as_ref().is_some_and(|o| &o.nid == nid))
                .then_some((
                    function,
                    p.address,
                    p.width.unwrap_or(8),
                    name,
                    ty,
                    structure,
                ))
            }),
            _ => None,
        };
        if let Some((function, at, size, name, ty, structure)) = variable {
            if let Some(s) = structure.as_ref().filter(|_| !name.trim().is_empty()) {
                self.make_pointed(function, s, name.trim(), at, size);
                if s.observed {
                    let fields = code
                        .globals
                        .iter()
                        .find_map(|(t, p)| {
                            p.as_ref().ok().filter(|p| {
                                t.function.library == function.library
                                    && p.address == at
                                    && !p.pointer.is_empty()
                            })
                        })
                        .and_then(|p| atlas_api::pointer_fields(&p.pointer).ok())
                        .unwrap_or_default();
                    for (k, table) in &mut self.tables {
                        if k.function.library != function.library || k.name != s.name {
                            continue;
                        }
                        let Ok(table) = table else { continue };
                        for &(offset, size) in &fields {
                            apply(
                                table,
                                &StructureChange::Field {
                                    offset,
                                    size,
                                    name: format!("field_{offset:#x}"),
                                    ty: None,
                                    source: atlas_api::Source::Reading {
                                        corpus: None,
                                        image: table.image.clone(),
                                        at: format!("{at:#x}"),
                                    },
                                },
                            );
                        }
                    }
                    for (k, list) in &mut self.lists {
                        if k.library != function.library {
                            continue;
                        }
                        if let Ok(list) = list {
                            if let Some(row) = list.structures.iter_mut().find(|r| r.name == s.name)
                            {
                                row.fields = fields.len();
                                row.size = fields.last().map_or(0, |(o, w)| o + w);
                            }
                        }
                    }
                }
            }
            let pointer = structure
                .as_ref()
                .map(|s| format!("struct {} *", s.name.trim()));
            let ty = pointer.as_deref().or(ty.as_deref());
            if matches!(edit, Edit::GlobalVariable { .. }) {
                self.name_variable(&function.library, at, size, name, ty);
            }
            return;
        }
        let Edit::Restructure {
            function,
            structure,
            change,
        } = edit
        else {
            return;
        };
        if let StructureChange::Delete { instances } = change {
            self.delete(&function.library, structure, *instances);
            return;
        }
        for (k, t) in &mut self.tables {
            let Ok(t) = t else { continue };
            if k.function.library != function.library || k.name != *structure {
                continue;
            }
            apply(t, change);
            if let StructureChange::Rename { name, .. } = change {
                k.name.clone_from(name);
                t.at.name.clone_from(name);
            }
        }
        for (k, l) in &mut self.lists {
            let Ok(l) = l else { continue };
            if k.library != function.library {
                continue;
            }
            for row in l.structures.iter_mut().filter(|r| r.name == *structure) {
                match change {
                    StructureChange::Rename { name, .. } => row.name.clone_from(name),
                    StructureChange::Size { size } => row.size = *size,
                    StructureChange::Kind { union } => row.union = *union,
                    _ => {}
                }
            }
        }
        // The counts of fields follow the tables.
        let counts: Vec<(String, String, usize, u64, bool)> = self
            .tables
            .iter()
            .filter_map(|(k, t)| {
                let t = t.as_ref().ok()?;
                Some((
                    k.function.library.clone(),
                    k.name.clone(),
                    t.rows.iter().filter(|r| r.name.is_some()).count(),
                    t.size,
                    t.union,
                ))
            })
            .collect();
        for (k, l) in &mut self.lists {
            let Ok(l) = l else { continue };
            for row in &mut l.structures {
                if let Some((_, _, n, size, union)) = counts
                    .iter()
                    .find(|(lib, name, _, _, _)| *lib == k.library && *name == row.name)
                {
                    row.fields = *n;
                    if *union {
                        row.size = *size;
                        row.size_unknown = false;
                    }
                }
            }
        }
    }
}

fn gap(offset: u64, size: u64) -> FieldRow {
    FieldRow {
        offset,
        size,
        name: None,
        ty: None,
        sourced: true,
        accesses: Vec::new(),
        proposals: Vec::new(),
    }
}

/// The fields of `t`, `change` made, its gaps laid between them again: what atlas-app's table
/// shows after it, the accesses and proposals of the rows kept where their offset is.
fn apply(t: &mut ImageStructure, change: &StructureChange) {
    let old = t.rows.clone();
    let mut fields: Vec<FieldRow> = t
        .rows
        .iter()
        .filter(|r| r.name.is_some())
        .cloned()
        .collect();
    let at = |fields: &[FieldRow], offset: u64| fields.iter().position(|f| f.offset == offset);
    match change {
        StructureChange::Kind { union } => {
            t.union = *union;
            t.size_unknown = !*union;
        }
        StructureChange::Member {
            old_name,
            name,
            size,
            ty,
            ..
        } => {
            if let Some(old) = old_name {
                fields.retain(|f| f.name.as_ref() != Some(old));
            }
            fields.push(FieldRow {
                name: Some(name.clone()),
                ty: ty.clone(),
                ..gap(0, *size)
            });
        }
        StructureChange::RemoveMember { name } => fields.retain(|f| f.name.as_ref() != Some(name)),

        StructureChange::Field {
            offset,
            size,
            name,
            ty,
            ..
        } => {
            if let Some(k) = at(&fields, *offset) {
                fields.remove(k);
            }
            fields.push(FieldRow {
                name: Some(name.clone()),
                ty: ty.clone(),
                ..gap(*offset, *size)
            });
        }
        StructureChange::Remove { offset } => {
            if let Some(k) = at(&fields, *offset) {
                fields.remove(k);
            }
        }
        StructureChange::Split {
            offset,
            at: cut,
            name,
            ..
        } => {
            if let Some(k) = at(&fields, *offset) {
                let end = fields[k].offset + fields[k].size;
                fields[k].size = cut - offset;
                fields[k].ty = None;
                fields.push(FieldRow {
                    name: Some(name.clone()),
                    ..gap(*cut, end - cut)
                });
            }
        }
        StructureChange::Merge { offset } => {
            fields.sort_by_key(|f| f.offset);
            if let Some(k) = at(&fields, *offset).filter(|k| k + 1 < fields.len()) {
                let next = fields.remove(k + 1);
                fields[k].size = next.offset + next.size - offset;
                fields[k].ty = None;
            }
        }
        StructureChange::Size { size } => t.size = *size,
        StructureChange::Rename { .. } | StructureChange::Delete { .. } => {}
    }
    fields.sort_by_key(|f| f.offset);
    let mut rows = Vec::new();
    let mut cursor = 0;
    for f in fields {
        if f.offset > cursor {
            rows.push(gap(cursor, f.offset - cursor));
        }
        cursor = cursor.max(f.offset + f.size);
        rows.push(f);
    }
    // A structure with no size yet reaches as far as its fields (owner, 2026-10-16).
    if t.size_unknown || t.union {
        t.size = cursor;
    }
    if t.size > cursor {
        rows.push(gap(cursor, t.size - cursor));
    }
    // What was measured of a row stays where it was: its accesses, a gap's proposals where it is
    // the same gap.
    for r in &mut rows {
        if let Some(o) = old
            .iter()
            .find(|o| o.offset == r.offset && o.is_gap() == r.is_gap())
        {
            r.accesses.clone_from(&o.accesses);
            if r.is_gap() && o.size == r.size {
                r.proposals.clone_from(&o.proposals);
            }
        }
    }
    t.rows = rows;
}
