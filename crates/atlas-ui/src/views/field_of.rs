//! Name this field of X… (owner, 2026-10-16): a field of the structure a pointer points to, named
//! from the line of the C that reads or writes through the pointer at an offset. Its offset and
//! width are the code's, its source the instruction; the person gives its name and its type. One
//! edit, one Undo ([`atlas_api::StructureChange::Field`]).

use egui::{Id, Ui};

use atlas_api::{Atlas, Command, Edit, Refusal, Revision, StructureChange};

use super::customize::Outcome;
use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
use crate::theme::{Destination, SourceKind};

pub struct FieldOfDialog {
    /// The field as the code reads it: its structure, offset, width and source, no name yet.
    pub edit: Edit,
    pub against: Revision,
    pub name: String,
    pub ty: String,
    pub refusal: Option<Refusal>,
}

impl FieldOfDialog {
    /// The panel of the menu item's edit; `None` for an edit that is no field of a structure.
    pub fn new(edit: Edit, against: Revision) -> Option<FieldOfDialog> {
        matches!(
            &edit,
            Edit::Restructure {
                change: StructureChange::Field { .. },
                ..
            }
        )
        .then_some(FieldOfDialog {
            edit,
            against,
            name: String::new(),
            ty: String::new(),
            refusal: None,
        })
    }

    pub fn ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas) -> Outcome {
        let Edit::Restructure {
            structure,
            change:
                StructureChange::Field {
                    offset,
                    size,
                    source,
                    ..
                },
            ..
        } = &self.edit
        else {
            return Outcome::Close;
        };
        let refused = |field: &str| match &self.refusal {
            Some(Refusal::Refused {
                field: Some(f),
                why,
            }) if f == field || f.starts_with('+') && field == "name" => {
                Some(crate::words::plain(why))
            }
            _ => None,
        };
        let general = match &self.refusal {
            Some(Refusal::Refused { field: Some(_), .. }) => None,
            Some(r) => Some(crate::words::refusal(r)),
            None => None,
        };
        let (nr, tr) = (refused("name"), refused("type"));
        let mut parts = vec![
            PanelPart::Field(
                PanelField::new("name", "name", &self.name)
                    .current(true)
                    .refusal(
                        nr.as_deref()
                            .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                    ),
            ),
            PanelPart::Field(
                PanelField::new("type", "type", &self.ty).refusal(
                    tr.as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                ),
            ),
        ];
        let read = format!(
            "+{offset:#x}, {size} byte{}, as the code reads it through the pointer.",
            if *size == 1 { "" } else { "s" }
        );
        parts.push(PanelPart::Text(&read));
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let title = format!("Name this field of {structure}");
        let about = format!("A field of {structure}, a structure of this image.");
        let source_text = format!("code you read, {}", crate::words::source_said(source));
        let why_not = self.name.trim().is_empty().then_some("needs a name");
        let action = EditPanel::new(
            Id::new(("field-of", structure, *offset)),
            &title,
            Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind: Some(SourceKind::You),
            text: &source_text,
            required: false,
            open: false,
        }))
        .apply("Apply", why_not)
        .show(ui);
        match action {
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "name" => self.name = text,
                    _ => self.ty = text,
                }
                self.refusal = None;
                Outcome::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => self.apply(atlas),
            Some(PanelAction::Cancel) => Outcome::Close,
            _ => Outcome::Open,
        }
    }

    /// The field named and typed, in one edit.
    fn apply(&mut self, atlas: &mut dyn Atlas) -> Outcome {
        let mut edit = self.edit.clone();
        if let Edit::Restructure {
            change: StructureChange::Field { name, ty, .. },
            ..
        } = &mut edit
        {
            *name = self.name.trim().to_string();
            *ty = Some(self.ty.trim().to_string()).filter(|t| !t.is_empty());
        }
        match atlas.command(Command {
            against: self.against,
            edit,
        }) {
            Ok(a) => Outcome::Applied(a.message),
            Err(r) => {
                if let Refusal::Stale { now } = r {
                    self.against = now;
                }
                self.refusal = Some(r);
                Outcome::Open
            }
        }
    }
}
