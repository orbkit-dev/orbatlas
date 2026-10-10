//! ChoiceCards (boards `FieldMenu` "What kind of structure is it?", `Ranges` "What is it?",
//! ATL-55.9): one question with its answers as cards, each a radio, a title, what it means, the
//! line of the header it gives where it gives one, and, on the card chosen, the fields it asks.
//! An answer that cannot be chosen says why. It takes plain data and returns what the person did.

use egui::{Id, RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Field, FieldAction};
use crate::theme::{Line, Tokens};

/// A field a card asks once chosen: its key, label and value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardField<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub value: &'a str,
}

/// One answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceCard<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// The line of the header the answer gives (`typedef struct TinyObject TinyObject;`).
    pub code: Option<&'a str>,
    pub fields: Vec<CardField<'a>>,
    /// Why it cannot be chosen here, where it cannot.
    pub disabled: Option<&'a str>,
}

/// What the person did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChoiceAction {
    /// The answer of this index chosen.
    Picked(usize),
    /// The field keyed `key` of the chosen card now holds this text.
    Edited(String, String),
}

/// The label an answer is found by.
pub fn card_label(title: &str) -> String {
    format!("answer: {title}")
}

pub struct ChoiceCards<'a> {
    id: Id,
    legend: Option<&'a str>,
    cards: &'a [ChoiceCard<'a>],
    chosen: usize,
    /// The chosen card's border dashed: what it makes is for reading only (board `Ranges`).
    dashed: bool,
}

impl<'a> ChoiceCards<'a> {
    pub fn new(id: Id, cards: &'a [ChoiceCard<'a>], chosen: usize) -> ChoiceCards<'a> {
        ChoiceCards {
            id,
            legend: None,
            cards,
            chosen,
            dashed: false,
        }
    }

    /// The question, as the frame's legend (`TinyObject is…`).
    pub fn legend(mut self, legend: Option<&'a str>) -> ChoiceCards<'a> {
        self.legend = legend;
        self
    }

    pub fn dashed(mut self, dashed: bool) -> ChoiceCards<'a> {
        self.dashed = dashed;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<ChoiceAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.small;
            if let Some(l) = self.legend {
                ui.label(
                    RichText::new(l)
                        .font(t.bold_in(ui.ctx(), t.text.body))
                        .color(c.bright),
                );
            }
            for (k, card) in self.cards.iter().enumerate() {
                let on = k == self.chosen;
                let mut picked = None;
                let frame = egui::Frame::new()
                    .fill(if on { c.teal_wash } else { c.sunken })
                    .corner_radius(t.radius.frame)
                    .inner_margin(egui::Margin::symmetric(12, 10));
                let shown = frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.small;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.gap;
                        ui.label(
                            RichText::new(if on { "◉" } else { "○" })
                                .font(t.font(t.text.body))
                                .color(if on { c.teal } else { c.muted }),
                        );
                        ui.label(
                            RichText::new(card.title)
                                .font(t.bold_in(ui.ctx(), t.text.body))
                                .color(if card.disabled.is_some() {
                                    c.muted
                                } else {
                                    c.bright
                                }),
                        );
                    });
                    if !card.text.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(card.text)
                                    .font(t.font(t.text.small))
                                    .color(c.soft),
                            )
                            .wrap(),
                        );
                    }
                    if let Some(why) = card.disabled {
                        ui.add(
                            egui::Label::new(
                                RichText::new(why).font(t.font(t.text.small)).color(c.muted),
                            )
                            .wrap(),
                        );
                    }
                    if let Some(code) = card.code {
                        egui::Frame::new()
                            .fill(c.bg)
                            .corner_radius(t.radius.control)
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new(code)
                                        .font(t.font(t.text.code))
                                        .color(c.bright),
                                );
                            });
                    }
                    // The answer chosen by a click on what it says, never on its fields.
                    let head = ui.min_rect();
                    let r = ui.interact(head, self.id.with(("card", k)), Sense::click());
                    let words = card_label(card.title);
                    let enabled = card.disabled.is_none();
                    r.widget_info(|| {
                        WidgetInfo::selected(WidgetType::RadioButton, enabled, on, &words)
                    });
                    if r.clicked() && enabled && !on {
                        picked = Some(k);
                    }
                    if on {
                        for f in &card.fields {
                            let out = Field::new(self.id.with(("field", f.key)), f.label, f.value)
                                .label_width(64.0)
                                .show(ui);
                            if let Some(FieldAction::Edited(text) | FieldAction::Submitted(text)) =
                                out.action
                            {
                                action = Some(ChoiceAction::Edited(f.key.to_string(), text));
                            }
                        }
                    }
                });
                let rect = shown.response.rect;
                let border = if on { c.teal_line } else { c.line };
                let line = if on && self.dashed {
                    Line::Dashed
                } else {
                    Line::Solid
                };
                crate::atoms::border(ui.painter(), rect, t.radius.frame, border, line);
                if let (Some(p), None) = (picked.take(), &action) {
                    action = Some(ChoiceAction::Picked(p));
                }
            }
        });
        action
    }
}
