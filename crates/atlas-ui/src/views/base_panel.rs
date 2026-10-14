//! A family's type changed after it is made (decision-24, owner 2026-10-14): the panel in the
//! evidence's place of a family of one's own, its base a field, the source it rests on, Apply. One
//! edit, `ConstantBase`, held to the places the family applies to as check holds it; a refusal is
//! said under the field.

use egui::{Id, Ui};

use atlas_api::{Atlas, Command, ConstantSet, Edit, FormFor, Refusal};

use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
use crate::components::{source_words, SourceChoice};
use crate::theme::Destination;
use crate::LineAt;

/// The panel's title, and the button in the family's card that opens it.
pub const TITLE: &str = "Its type";
pub const CHANGE: &str = "Change its type…";

pub struct BasePanel {
    pub library: String,
    pub set: String,
    base: String,
    source: SourceChoice,
    refusal: Option<(Option<String>, String)>,
}

/// What the panel did: still open, closed, or the base changed.
pub enum Done {
    Open,
    Closed,
    Changed,
}

impl BasePanel {
    /// For the family `s`: its base as names/ records it, the source its steps offer first.
    pub fn of(s: &ConstantSet) -> BasePanel {
        let of = FormFor::Binding {
            library: s.library.clone(),
            set: s.name.clone(),
        };
        BasePanel {
            library: s.library.clone(),
            set: s.name.clone(),
            base: s.base.clone().unwrap_or_default(),
            source: SourceChoice::new(of, s.steps.sources.first().cloned()),
            refusal: None,
        }
    }

    fn refused_at(&self, field: &str) -> Option<String> {
        match &self.refusal {
            Some((Some(f), why)) if f == field => Some(crate::words::plain(why)),
            _ => None,
        }
    }

    /// The panel drawn; what it did.
    pub fn ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, line: Option<&LineAt>) -> Done {
        // The binding's form, asked of the type: its own subject, the base typed what is said.
        let ask = crate::components::Ask {
            subject: Some(crate::words::base_subject(&self.set)),
            said: Some(self.base.trim().to_string()).filter(|b| !b.is_empty()),
        };
        if self.source.panel_ui(ui, &*atlas, &ask, None, line).drawn() {
            return Done::Open;
        }
        let about = format!(
            "{} is a type, a typedef of a fixed-width integer, which every place its names apply \
             to is held to.",
            self.set
        );
        let base_refusal = self.refused_at("base");
        let general = match &self.refusal {
            Some((f, why)) if f.as_deref() != Some("base") => Some(crate::words::plain(why)),
            _ => None,
        };
        let typedef = format!("typedef {} {};", self.base.trim(), self.set);
        let mut parts = vec![PanelPart::Field(
            PanelField::new("base", super::family_panel::BASE, &self.base).refusal(
                base_refusal
                    .as_deref()
                    .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
            ),
        )];
        if !self.base.trim().is_empty() {
            parts.push(PanelPart::Diff {
                title: "the header gets",
                lines: vec![(crate::atoms::Mark::Added, typedef.as_str())],
            });
        }
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let (kind, words, open) = source_words(&self.source);
        let why_not = self
            .base
            .trim()
            .is_empty()
            .then_some("needs a fixed-width integer");
        let action = EditPanel::new(
            Id::new(("base-panel", &self.library, &self.set)),
            TITLE,
            Destination::Header,
        )
        .badge("go to the header")
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind,
            text: &words,
            required: true,
            open,
        }))
        .apply("Apply", why_not)
        .show(ui);
        match action {
            Some(PanelAction::Edited(k, text)) if k == "base" => {
                self.base = text;
                self.refusal = None;
                Done::Open
            }
            Some(PanelAction::ChangeSource) => {
                self.source.toggle();
                Done::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => self.apply(atlas),
            Some(PanelAction::Cancel) => Done::Closed,
            _ => Done::Open,
        }
    }

    fn apply(&mut self, atlas: &mut dyn Atlas) -> Done {
        let source = match self.source.source() {
            Ok((s, _)) => s,
            Err(r) => {
                self.refuse(r);
                return Done::Open;
            }
        };
        let edit = Edit::ConstantBase {
            library: self.library.clone(),
            set: self.set.clone(),
            base: self.base.trim().to_string(),
            source,
        };
        let against = atlas.revision();
        match atlas.command(Command { against, edit }) {
            Ok(_) => Done::Changed,
            Err(r) => {
                self.refuse(r);
                Done::Open
            }
        }
    }

    fn refuse(&mut self, r: Refusal) {
        self.refusal = Some(match r {
            Refusal::Refused { field, why } => (field, why),
            other => (None, crate::words::refusal(&other)),
        });
    }
}
