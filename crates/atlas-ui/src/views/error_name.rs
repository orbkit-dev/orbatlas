//! ATL-58: a returned constant named from the line a person reads.

use atlas_api::{Atlas, Command, Edit, Refusal, Revision};
use egui::{Id, Ui};

use super::customize::Outcome;
use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
use crate::theme::{Destination, SourceKind};

pub struct ErrorNameDialog {
    pub edit: Edit,
    pub against: Revision,
    pub name: String,
    pub refusal: Option<Refusal>,
}

impl ErrorNameDialog {
    pub fn ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas) -> Outcome {
        let Edit::ErrorName { code, source, .. } = &self.edit else {
            return Outcome::Close;
        };
        let said = crate::words::source_said(source);
        let refusal = self.refusal.as_ref().map(crate::words::refusal);
        let mut parts = vec![
            PanelPart::Text(code),
            PanelPart::Field(PanelField::new("name", "name", &self.name).current(true)),
        ];
        if let Some(why) = &refusal {
            parts.push(PanelPart::Refused(why));
        }
        let why_not = self.name.trim().is_empty().then_some("needs a name");
        let action = EditPanel::new(
            Id::new("error-name"),
            "Name this error",
            Destination::Header,
        )
        .parts(parts)
        .source(Some(SourceRow {
            kind: Some(if matches!(source, atlas_api::Source::SonyName { .. }) {
                SourceKind::Measured
            } else {
                SourceKind::You
            }),
            text: &said,
            required: false,
            open: false,
        }))
        .apply("Apply", why_not)
        .show(ui);
        match action {
            Some(PanelAction::Edited(_, text)) => {
                self.name = text;
                self.refusal = None;
            }
            Some(PanelAction::Cancel) => return Outcome::Close,
            Some(PanelAction::Apply) if why_not.is_none() => {
                let mut edit = self.edit.clone();
                if let Edit::ErrorName { name, .. } = &mut edit {
                    *name = self.name.trim().to_string();
                }
                match atlas.command(Command {
                    against: self.against,
                    edit,
                }) {
                    Ok(a) => return Outcome::Applied(a.message),
                    Err(r) => {
                        if let Refusal::Stale { now } = r {
                            self.against = now;
                        }
                        self.refusal = Some(r);
                    }
                }
            }
            _ => {}
        }
        Outcome::Open
    }
}

/// A direct returned constant and the line read to name it. An arithmetic operand is no
/// returned code; a line with no instruction cannot supply the reading's provenance.
pub fn returned_edit(c: &atlas_api::FunctionC, token: &atlas_api::TokenAt) -> Option<Edit> {
    let line = c.lines.get(token.line)?;
    let t = line.tokens.get(token.token)?;
    if t.kind != atlas_api::TokenKind::Constant {
        return None;
    }
    let start = line.tokens.iter().position(|t| t.text.trim() == "return")?;
    if token.token <= start
        || line.tokens[start + 1..].iter().enumerate().any(|(i, t)| {
            start + 1 + i != token.token
                && !t
                    .text
                    .chars()
                    .all(|c| c.is_whitespace() || matches!(c, '(' | ')' | ';'))
        })
    {
        return None;
    }
    let number = t.text.as_str();
    let value = number
        .strip_prefix("0x")
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        .or_else(|| {
            number
                .strip_prefix("-0x")
                .and_then(|hex| i64::from_str_radix(hex, 16).ok())
                .map(|v| (-v) as u64)
        })
        .or_else(|| super::family_panel::parse_value(number.trim()).map(|v| v as u64))?;
    let value = u32::try_from(value)
        .ok()
        .or_else(|| i32::try_from(value as i64).ok().map(|v| v as u32))?;
    let source = atlas_api::Source::Reading {
        corpus: None,
        image: c.image.clone()?,
        at: format!("{:#x}", line.addresses.first()?),
    };
    Some(Edit::ErrorName {
        function: token.function.clone(),
        code: format!("0x{value:08X}"),
        name: String::new(),
        source: source.clone(),
        returned: Some(source),
    })
}

/// Prefer the proposal's Sony provenance when the image names this value.
pub fn offered(atlas: &dyn Atlas, edit: Edit) -> Edit {
    let Edit::ErrorName { function, code, .. } = &edit else {
        return edit;
    };
    proposals(atlas, function)
        .into_iter()
        .find(|p| &p.code == code)
        .map_or(edit, |p| p.edit)
}

/// A returned code already shown by Sony's name can be taken with the proposal's provenance.
pub fn returned(
    atlas: &dyn Atlas,
    c: &atlas_api::FunctionC,
    token: &atlas_api::TokenAt,
) -> Option<Edit> {
    if let Some(edit) = returned_edit(c, token) {
        return Some(edit);
    }
    let line = c.lines.get(token.line)?;
    let t = line.tokens.get(token.token)?;
    if t.kind != atlas_api::TokenKind::Constant {
        return None;
    }
    let start = line.tokens.iter().position(|t| t.text.trim() == "return")?;
    if token.token <= start
        || line.tokens[start + 1..].iter().enumerate().any(|(i, t)| {
            start + 1 + i != token.token
                && !t
                    .text
                    .chars()
                    .all(|c| c.is_whitespace() || matches!(c, '(' | ')' | ';'))
        })
    {
        return None;
    }
    proposals(atlas, &token.function)
        .into_iter()
        .find(|p| p.name == t.text)
        .map(|p| p.edit)
}

fn proposals(
    atlas: &dyn Atlas,
    function: &atlas_api::FunctionId,
) -> Vec<atlas_api::ErrorNameProposal> {
    let rev = atlas.revision();
    let Ok(steps) = atlas.steps(rev, function) else {
        return Vec::new();
    };
    let Some(step) = steps.steps.iter().position(|s| s.kind == "errors") else {
        return Vec::new();
    };
    atlas
        .fill_in(
            rev,
            &atlas_api::StepAt {
                function: function.clone(),
                step,
            },
        )
        .map_or_else(|_| Vec::new(), |f| f.error_names)
}
