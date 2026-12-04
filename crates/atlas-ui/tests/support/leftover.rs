//! The owner's case (2026-10-15), planted over tiny's recording as atlas-app lays it: a structure
//! laid over a pointer's 8 bytes and left with no instance and no field, TinyLeft (25 bytes), and
//! the variable at those bytes typed a name that is no type decomp knows; with the answers
//! atlas-app gives its removal, the variable retyped a pointer to a structure, and its name taken
//! away.

use atlas_api::{
    Edit, FieldRow, FunctionId, ImageStructure, ImageStructureRow, NamedGlobal, StructureAt,
    StructureChange,
};
use atlas_fake::{typed, Fake, Recording};

pub const LEFT: &str = "TinyLeft";
pub const HANDLE: &str = "tiny_handle";
pub const HANDLE_AT: u64 = 0x10068;
/// What the planted variable is typed: no type decomp knows.
pub const UNKNOWN: &str = "TinyModuleContext";

/// The function the image's structures are asked by, as the recording holds them.
pub fn image(r: &Recording) -> FunctionId {
    r.structures
        .lists
        .first()
        .map(|(f, _)| f.clone())
        .expect("the image's structures are recorded")
}

pub fn recording() -> Recording {
    let mut r = Fake::tiny().recording().clone();
    let img = image(&r);
    let mut reading = None;
    for (_, l) in &mut r.structures.lists {
        let Ok(l) = l else { continue };
        l.structures.push(ImageStructureRow {
            union: false,
            name: LEFT.into(),
            size: 25,
            fields: 0,
            instances: 0,
            size_unknown: false,
            pointed_by: Vec::new(),
        });
        l.globals.push(NamedGlobal {
            name: HANDLE.into(),
            at: HANDLE_AT,
            size: 8,
            structure: None,
            ty: Some(UNKNOWN.into()),
            count: 1,
        });
        reading = Some(l.reading(HANDLE_AT));
    }
    let table = ImageStructure {
        reading_at: None,
        union: false,
        at: StructureAt {
            function: img.clone(),
            name: LEFT.into(),
        },
        size: 25,
        path: "annotations/ps4/11.00/libSceTiny.yaml".into(),
        image: "libSceTiny.sprx".into(),
        rows: vec![FieldRow {
            offset: 0,
            size: 25,
            name: None,
            ty: None,
            sourced: true,
            accesses: vec![],
            proposals: vec![],
        }],
        instances: vec![],
        faults: vec![],
        users: vec![],
        size_unknown: false,
        pointed_by: Vec::new(),
    };
    r.structures.tables.push((table.at.clone(), Ok(table)));
    let source = reading.expect("the image's structures are recorded");
    r.commands.push((
        Edit::Restructure {
            function: img.clone(),
            structure: LEFT.into(),
            change: StructureChange::Delete { instances: false },
        },
        Ok(format!("{LEFT} removed (planted by the test)")),
    ));
    for ty in [Some(typed::VARIABLE_POINTER.to_string()), None] {
        let name = if ty.is_some() { HANDLE } else { "" };
        r.commands.push((
            Edit::GlobalVariable {
                function: img.clone(),
                at: HANDLE_AT,
                size: 8,
                name: name.into(),
                ty,
                source: source.clone(),
                structure: None,
            },
            Ok("planted by the test".into()),
        ));
    }
    r
}
