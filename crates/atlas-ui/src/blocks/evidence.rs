//! EvidenceColumn (docs/ui/redesign.md 5.4, boards `Structures`, `Constants`, `ModuleState`,
//! ATL-55.9): what bears on the current step, one entry each: who says so as its kind's word and
//! colour, the fact in one sentence, and where it is seen, which is a jump where it leads
//! somewhere; a note under them. It takes plain data and returns the entry whose place was
//! clicked.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::theme::{SourceKind, Tokens};

/// The column's title.
pub const TITLE: &str = "Evidence";

/// One entry: who says so, the fact, where it is seen (empty for nowhere), whether that place is a
/// jump, and the precise words on hover.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EvidenceItem {
    pub kind: Option<SourceKind>,
    pub text: String,
    pub place: String,
    pub jump: bool,
    pub hover: Option<String>,
}

/// The label an entry's place is found by.
pub fn place_label(place: &str) -> String {
    format!("evidence: {place}")
}

pub struct EvidenceColumn<'a> {
    about: &'a str,
    items: &'a [EvidenceItem],
    note: &'a str,
    empty: &'a str,
}

impl<'a> EvidenceColumn<'a> {
    /// The evidence of what `about` says (`for this step: field +4`).
    pub fn new(about: &'a str, items: &'a [EvidenceItem]) -> EvidenceColumn<'a> {
        EvidenceColumn {
            about,
            items,
            note: "",
            empty: "nothing bears on this step",
        }
    }

    pub fn note(mut self, note: &'a str) -> EvidenceColumn<'a> {
        self.note = note;
        self
    }

    pub fn empty(mut self, words: &'a str) -> EvidenceColumn<'a> {
        self.empty = words;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.card_gap;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.tight;
                ui.label(
                    RichText::new(TITLE)
                        .font(t.bold_in(ui.ctx(), t.text.body))
                        .color(c.bright),
                );
                if !self.about.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.about)
                                .font(t.font(t.text.small))
                                .color(c.teal),
                        )
                        .wrap(),
                    );
                }
            });
            if self.items.is_empty() {
                ui.label(
                    RichText::new(self.empty)
                        .font(t.font(t.text.small))
                        .color(c.muted),
                );
            }
            for (k, e) in self.items.iter().enumerate() {
                let r = egui::Frame::new()
                    .fill(c.bg)
                    .stroke(egui::Stroke::new(1.0, c.line))
                    .corner_radius(t.radius.frame)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = t.space.tight;
                        if let Some(kind) = e.kind {
                            ui.label(
                                RichText::new(kind.words())
                                    .font(t.font(t.text.small))
                                    .color(t.tone(t.source(kind).tone)),
                            );
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(&e.text)
                                    .font(t.font(t.text.small))
                                    .color(c.bright),
                            )
                            .wrap(),
                        );
                        if !e.place.is_empty() {
                            let shown = RichText::new(&e.place).font(t.font(t.text.small));
                            if e.jump {
                                let r = ui.add(
                                    egui::Label::new(shown.color(c.teal).underline())
                                        .wrap()
                                        .sense(egui::Sense::click()),
                                );
                                let label = place_label(&e.place);
                                r.widget_info(|| {
                                    WidgetInfo::labeled(WidgetType::Button, true, &label)
                                });
                                if r.clicked() {
                                    clicked = Some(k);
                                }
                            } else {
                                ui.add(egui::Label::new(shown.color(c.soft)).wrap());
                            }
                        }
                    })
                    .response;
                if let Some(h) = &e.hover {
                    r.on_hover_text(h);
                }
            }
            if !self.note.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.note)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    )
                    .wrap(),
                );
            }
        });
        clicked
    }
}
