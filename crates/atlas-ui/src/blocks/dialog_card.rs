//! DialogCard (board `ProjectDialogs`, ATL-55.10): a panel that asks for what a project, a store
//! or a dump needs, drawn in the place of the column it is about, never over the screen: what it
//! is for above it, then the card (its title, its fields, what was found, its buttons), and a note
//! under it. The fields are [`crate::atoms::Field`]s the caller draws inside; [`found`] is the box
//! of what was read ("Found in that folder"), [`choices`] a row of picks. It takes plain data and
//! returns what the caller's content returns.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::theme::{Ink, Tokens};

pub struct DialogCard<'a> {
    caption: &'a str,
    title: &'a str,
    note: Option<&'a str>,
}

impl<'a> DialogCard<'a> {
    /// The card titled `title`, under what it is for, `caption`.
    pub fn new(caption: &'a str, title: &'a str) -> DialogCard<'a> {
        DialogCard {
            caption,
            title,
            note: None,
        }
    }

    /// What it says under the card.
    pub fn note(mut self, note: &'a str) -> DialogCard<'a> {
        self.note = Some(note);
        self
    }

    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.card_gap;
            if !self.caption.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.caption)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    )
                    .wrap(),
                );
            }
            let inner = egui::Frame::new()
                .fill(c.bg)
                .stroke(egui::Stroke::new(1.0, c.line_strong))
                .corner_radius(f32::from(t.radius.card))
                .inner_margin(egui::Margin::same(t.space.card as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.card_gap;
                    let r = ui.label(
                        RichText::new(self.title)
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    );
                    let words = self.title.to_string();
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
                    content(ui)
                })
                .inner;
            if let Some(note) = self.note {
                ui.add(
                    egui::Label::new(
                        RichText::new(note)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    )
                    .wrap(),
                );
            }
            inner
        })
        .inner
    }
}

/// A heading inside a card, with a line above it (board `ProjectDialogs`: Start a new one).
pub fn heading(ui: &mut Ui, words: &str) {
    let t = Tokens::of(ui.ctx());
    let y = ui.cursor().top();
    ui.painter().hline(
        ui.max_rect().x_range(),
        y,
        egui::Stroke::new(1.0, t.colour.line),
    );
    ui.add_space(t.space.card_gap);
    ui.label(
        RichText::new(words)
            .font(t.bold_in(ui.ctx(), t.text.body))
            .color(t.colour.bright),
    );
}

/// The sunken box of what was read: its heading, then each line in its ink.
pub fn found(ui: &mut Ui, heading: &str, lines: &[(String, Ink)]) {
    let t = Tokens::of(ui.ctx());
    egui::Frame::new()
        .fill(t.colour.sunken)
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(10, t.space.gap as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.tight;
            ui.label(
                RichText::new(heading)
                    .font(t.font(t.text.small))
                    .color(t.colour.muted),
            );
            for (words, ink) in lines {
                ui.add(
                    egui::Label::new(
                        RichText::new(words)
                            .font(t.font(t.text.small))
                            .color(t.ink(*ink)),
                    )
                    .wrap(),
                );
            }
        });
}

/// A labelled row of picks, the one picked in teal (a firmware, where the board has a select):
/// the pick clicked, by its index.
pub fn choices(
    ui: &mut Ui,
    label: &str,
    label_width: f32,
    picks: &[&str],
    on: Option<usize>,
) -> Option<usize> {
    let t = Tokens::of(ui.ctx());
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.gap;
        ui.allocate_ui_with_layout(
            egui::vec2(label_width, t.text.body + 10.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(label_width);
                ui.label(
                    RichText::new(label)
                        .font(t.font(t.text.body))
                        .color(t.colour.muted),
                );
            },
        );
        ui.spacing_mut().item_spacing.x = t.space.small;
        for (k, p) in picks.iter().enumerate() {
            if super::shell::choice(ui, p, on == Some(k)).clicked() {
                picked = Some(k);
            }
        }
    });
    picked
}

/// A labelled select (board `Project`'s "What you are looking at", ATL-55.13 after
/// docs/ui/redesign.md 12.6): its label in the labels' column, the choice made in a select that
/// takes the rest of the row; the choice picked, by its index.
pub fn select(
    ui: &mut Ui,
    label: &str,
    label_width: f32,
    picks: &[&str],
    on: Option<usize>,
) -> Option<usize> {
    let t = Tokens::of(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.gap;
        ui.allocate_ui_with_layout(
            egui::vec2(label_width, t.text.body + 12.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_width(label_width);
                ui.label(
                    RichText::new(label)
                        .font(t.font(t.text.body))
                        .color(t.colour.muted),
                );
            },
        );
        let width = ui.available_width().max(120.0);
        crate::atoms::Select::new(ui.id().with(("select", label)), label, picks, on)
            .width(width)
            .show(ui)
    })
    .inner
}
