// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-42: an image's structures in atlas-api's words, and a change of one as the workbench takes
//! it.

use atlas_api::{
    Edit, FieldAccess, FieldProposal, FieldRow, FunctionId, ImageStructure, ImageStructureRow,
    ImageStructures, Instance, Source, StructureAt, StructureChange, StructureFault,
};

use crate::workbench::structures::{Change, StructureView};

/// The list of the image's structures.
pub fn list(
    function: &FunctionId,
    (path, rows): crate::workbench::structures::Listed,
) -> ImageStructures {
    ImageStructures {
        function: function.clone(),
        path,
        structures: rows
            .into_iter()
            .map(|s| ImageStructureRow {
                union: s.union,
                name: s.name,
                size: s.size,
                fields: s.fields,
                instances: s.instances,
                size_unknown: !s.sized,
                pointed_by: s.pointed_by,
            })
            .collect(),
        globals: Vec::new(),
        image: String::new(),
    }
}

/// One structure as its field table shows it, each proposal's Take an edit of it.
pub fn view(function: &FunctionId, v: StructureView) -> ImageStructure {
    let at = StructureAt {
        function: function.clone(),
        name: v.name.clone(),
    };
    ImageStructure {
        reading_at: v.reading_at,
        union: v.union,
        rows: v
            .rows
            .into_iter()
            .map(|r| FieldRow {
                offset: r.offset,
                size: r.size,
                name: r.name,
                ty: r.ty,
                sourced: r.sourced,
                accesses: r
                    .accesses
                    .into_iter()
                    .map(|x| FieldAccess {
                        offset: x.offset,
                        width: x.width,
                        access: x.access,
                        function: x.name,
                        at: x.at,
                        instance: x.instance,
                    })
                    .collect(),
                proposals: r
                    .proposals
                    .into_iter()
                    .map(|p| FieldProposal {
                        offset: p.offset,
                        size: p.size,
                        name: p.name.clone(),
                        ty: p.ty.clone(),
                        fact: p.fact.clone(),
                        edit: Edit::Restructure {
                            function: function.clone(),
                            structure: v.name.clone(),
                            change: if v.union {
                                StructureChange::Member {
                                    old_name: None,
                                    name: p.name.clone(),
                                    size: p.size,
                                    ty: p.ty.clone(),
                                    source: Source::Reading {
                                        corpus: None,
                                        image: p.image.clone(),
                                        at: format!("{:#x}", p.at),
                                    },
                                }
                            } else {
                                StructureChange::Field {
                                    offset: p.offset,
                                    size: p.size,
                                    name: p.name,
                                    ty: p.ty,
                                    // ATL-59.21: padding rests on what no access touches, measured.
                                    source: match p.padding {
                                        Some(_) => Source::Measurement { fact: p.fact },
                                        None => Source::Reading {
                                            corpus: None,
                                            image: p.image,
                                            at: format!("{:#x}", p.at),
                                        },
                                    },
                                }
                            },
                        },
                        padding: p.padding,
                    })
                    .collect(),
            })
            .collect(),
        instances: v
            .instances
            .into_iter()
            .map(|(name, at, count)| Instance { name, at, count })
            .collect(),
        faults: v
            .faults
            .into_iter()
            .map(|(field, code, message)| StructureFault {
                field,
                code,
                message,
            })
            .collect(),
        size: v.size,
        size_unknown: !v.sized,
        pointed_by: v
            .pointed_by
            .into_iter()
            .map(|(name, at, size, ty)| atlas_api::NamedGlobal {
                name,
                at,
                size,
                structure: None,
                ty,
                count: 1,
            })
            .collect(),
        path: v.path,
        image: v.image,
        users: v
            .users
            .into_iter()
            .map(|nid| FunctionId {
                function: nid,
                ..function.clone()
            })
            .collect(),
        at,
    }
}

/// A change as the workbench takes it, each source a pick of the source form.
pub fn change(c: &StructureChange) -> Change {
    let pick = super::pick_map;
    match c.clone() {
        StructureChange::Kind { union } => Change::Kind { union },
        StructureChange::RemoveMember { name } => Change::RemoveMember { name },
        StructureChange::Member {
            old_name,
            name,
            size,
            ty,
            source,
        } => Change::Member {
            old_name,
            name,
            size,
            ty,
            pick: pick(&source),
        },

        StructureChange::Field {
            offset,
            size,
            name,
            ty,
            source,
        } => Change::Field {
            offset,
            size,
            name,
            ty,
            pick: pick(&source),
        },
        StructureChange::Remove { offset } => Change::Remove { offset },
        StructureChange::Split {
            offset,
            at,
            name,
            source,
        } => Change::Split {
            offset,
            at,
            name,
            pick: pick(&source),
        },
        StructureChange::Merge { offset } => Change::Merge { offset },
        StructureChange::Size { size } => Change::Size { size },
        StructureChange::Rename { name, source } => Change::Rename {
            name,
            pick: pick(&source),
        },
        StructureChange::Delete { instances } => Change::Delete { instances },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structure_users_keep_the_selected_image_with_base_control() {
        let parent = FunctionId::in_image("libSynthetic", "parent-nid", "synthetic_sys.sprx");
        let view = || StructureView {
            name: "SyntheticType".into(),
            union: false,
            size: 8,
            path: "annotations/ps4/1.00/synthetic_sys.sprx.yaml".into(),
            image: "synthetic_sys.sprx".into(),
            reading_at: None,
            rows: vec![],
            instances: vec![],
            faults: vec![],
            users: vec!["fn_100".into()],
            sized: true,
            pointed_by: vec![],
        };
        let explicit = super::view(&parent, view());
        assert_eq!(
            explicit.users,
            vec![FunctionId::in_image(
                "libSynthetic",
                "fn_100",
                "synthetic_sys.sprx"
            )]
        );
        let mut base = parent;
        base.image = None;
        let control = super::view(&base, view());
        assert_eq!(
            control.users,
            vec![FunctionId::base("libSynthetic", "fn_100")]
        );
        assert_ne!(explicit.users, control.users);
    }
}
