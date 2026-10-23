//! A global typed a pointer to a structure of the image (owner, 2026-10-16), over tiny's
//! recording: the edits Name… sends at tiny's datum 0x10030 (sceTinyStateSet's `iRam…10030`) to
//! make the structure it points to, and to name a field of it from the menu, each planted with
//! atlas-app's answer; the menu's Name this field of… item planted where the datum's menu is.
//! What the UI tests and the guide's images share.

use atlas_api::{Action, Edit, FunctionId, MenuItem, NewStructure, Source, StructureChange};
use atlas_fake::{typed, Fake, Recording};

/// The export whose C writes the datum (by its NID).
pub fn state_set() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "daSK3+x2RDQ".into(),
    }
}

/// The datum's token in its C.
pub const STATE: &str = "iRam0000000000010030";
/// The 8 bytes after it, which the same C writes whole: a pointer's size.
pub const WIDE: &str = "iRam0000000000010038";

/// The Name this field of… item's label as the menu words it.
pub fn field_label() -> String {
    format!("Name this field of {}…", typed::POINTEE)
}

/// The edit Name…'s A variable of its own sends at the datum: `ty` and `structure` given, the
/// rest as recorded for a variable with no type there.
pub fn variable_edit(ty: Option<&str>, structure: Option<NewStructure>) -> Edit {
    let r = Fake::tiny().recording().clone();
    let recorded = r
        .commands
        .iter()
        .find_map(|(e, _)| match e {
            Edit::GlobalVariable {
                at: 0x10030,
                name,
                ty: None,
                structure: None,
                ..
            } if name == typed::VARIABLE => Some(e.clone()),
            _ => None,
        })
        .expect("a variable with no type is recorded at 0x10030");
    let Edit::GlobalVariable {
        function,
        at,
        size,
        name,
        source,
        ..
    } = recorded
    else {
        unreachable!()
    };
    Edit::GlobalVariable {
        function,
        at,
        size,
        name,
        ty: ty.map(str::to_string),
        source,
        structure,
    }
}

/// The variable at [`WIDE`]'s 8 bytes named, typed a pointer to the structure, and the structure
/// made, in one edit, its source the one Name… offers there.
pub fn made() -> Edit {
    let r = Fake::tiny().recording().clone();
    let source = r
        .code_views
        .globals
        .iter()
        .filter(|(t, _)| t.function == state_set())
        .find_map(|(_, g)| g.as_ref().ok().filter(|g| g.address == 0x10038))
        .and_then(|g| g.source.as_ref())
        .map(|s| s.pick.clone())
        .expect("Name… at 0x10038 offers a source");
    Edit::GlobalVariable {
        function: state_set(),
        at: 0x10038,
        size: 8,
        name: typed::VARIABLE.into(),
        ty: Some(format!("struct {} *", typed::POINTEE)),
        source,
        structure: Some(NewStructure {
            observed: false,
            name: typed::POINTEE.into(),
            size: None,
        }),
    }
}

/// The field at +0x8, 8 bytes, as the code reads it through the pointer, named `name`.
pub fn field(name: &str) -> Edit {
    Edit::Restructure {
        function: state_set(),
        structure: typed::POINTEE.into(),
        change: StructureChange::Field {
            offset: 8,
            size: 8,
            name: name.into(),
            ty: None,
            source: Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: "0x8dd".into(),
            },
        },
    }
}

/// tiny's recording with the make edit and the field's planted with atlas-app's answers, and the
/// datum's menu offering Name this field of….
pub fn recording() -> Recording {
    let mut r = Fake::tiny().recording().clone();
    let mut planted = 0;
    for (t, m) in r.menus.iter_mut() {
        let Ok(m) = m else { continue };
        if t.function != state_set() || !m.head.starts_with(STATE) {
            continue;
        }
        m.items.insert(
            1,
            MenuItem {
                action: Action::FieldOf,
                label: field_label(),
                detail: "+0x8, 8 bytes, as the code reads it".into(),
                edit: Some(field("")),
                group: atlas_api::MenuGroup::Name,
                disabled: None,
                count: None,
            },
        );
        planted += 1;
    }
    assert!(planted > 0, "the datum's menu is recorded");
    r.commands.push((made(), Ok("planted by the test".into())));
    r.commands
        .push((field(typed::GLOBAL_FIELD), Ok("planted by the test".into())));
    r
}
