//! Saving (board `Saving`, ATL-55.11): [`UnsavedList`], what the top bar's "3 unsaved edits"
//! opens (each edit with what it did and where, Undo on the one Undo takes back, the files a save
//! writes, Save all and Discard all…), and [`AskCard`], the card that asks before something cannot
//! be taken back: discarding every edit (the one place that asks twice), leaving with edits not
//! saved, a save that was refused. Both take plain data and return what was pressed.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind, KeyHint};
use crate::theme::{Ink, Tokens};

/// The list's heading and buttons (board `Saving`).
pub const NOT_SAVED: &str = "Not saved yet";
pub const SAVE_ALL: &str = "Save all";
pub const DISCARD_ALL: &str = "Discard all…";
pub const UNDO: &str = "Undo";

/// One edit not saved yet: what it did, and where and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsavedItem<'a> {
    pub title: &'a str,
    pub under: &'a str,
    /// Undo takes it back now: the last edit (docs/ui/redesign.md 11.6: Undo is linear).
    pub undo: bool,
}

/// What was pressed in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsavedAction {
    Undo(usize),
    SaveAll,
    DiscardAll,
}

pub struct UnsavedList<'a> {
    items: &'a [UnsavedItem<'a>],
    files: Option<&'a str>,
    save_key: Option<&'a str>,
    note: Option<&'a str>,
}

impl<'a> UnsavedList<'a> {
    pub fn new(items: &'a [UnsavedItem<'a>]) -> UnsavedList<'a> {
        UnsavedList {
            items,
            files: None,
            save_key: None,
            note: None,
        }
    }

    /// What a save writes: "Saving writes 2 files: …".
    pub fn files(mut self, files: Option<&'a str>) -> UnsavedList<'a> {
        self.files = files;
        self
    }

    /// Save's key, beside Save all.
    pub fn save_key(mut self, key: Option<&'a str>) -> UnsavedList<'a> {
        self.save_key = key;
        self
    }

    /// What it says under the card.
    pub fn note(mut self, note: Option<&'a str>) -> UnsavedList<'a> {
        self.note = note;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<UnsavedAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut out = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            let r = egui::Frame::new()
                .fill(c.raised)
                .stroke(egui::Stroke::new(1.0, c.line_strong))
                .corner_radius(f32::from(t.radius.card))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.small;
                    ui.label(
                        RichText::new(NOT_SAVED)
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    );
                    for (k, item) in self.items.iter().enumerate() {
                        egui::Frame::new()
                            .fill(c.sunken)
                            .stroke(egui::Stroke::new(1.0, c.line))
                            .corner_radius(f32::from(t.radius.control))
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_top(|ui| {
                                    let undo = Button::new(UNDO, ButtonKind::Secondary)
                                        .small()
                                        .enabled(item.undo);
                                    let room = ui.available_width() - undo.size(ui).x - t.space.gap;
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(room.max(80.0), 0.0),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(room.max(80.0));
                                            ui.spacing_mut().item_spacing.y = t.space.tight;
                                            let words = format!("{}, {}", item.title, item.under);
                                            let r = ui.add(
                                                egui::Label::new(
                                                    RichText::new(item.title)
                                                        .font(t.font(t.text.body))
                                                        .color(c.bright),
                                                )
                                                .wrap(),
                                            );
                                            r.widget_info(|| {
                                                WidgetInfo::labeled(WidgetType::Label, true, &words)
                                            });
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(item.under)
                                                        .font(t.font(t.text.small))
                                                        .color(c.muted),
                                                )
                                                .wrap(),
                                            );
                                        },
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Min),
                                        |ui| {
                                            let name = format!("{UNDO} {}", item.title);
                                            if ui.add(undo.named(&name)).clicked() {
                                                out = Some(UnsavedAction::Undo(k));
                                            }
                                        },
                                    );
                                });
                            });
                    }
                    if let Some(files) = self.files {
                        ui.add_space(t.space.tight);
                        ui.add(
                            egui::Label::new(
                                RichText::new(files)
                                    .font(t.font(t.text.small))
                                    .color(c.soft),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(t.space.tight);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.gap;
                        let any = !self.items.is_empty();
                        if ui
                            .add(Button::new(SAVE_ALL, ButtonKind::Primary).enabled(any))
                            .clicked()
                        {
                            out = Some(UnsavedAction::SaveAll);
                        }
                        if let Some(k) = self.save_key {
                            ui.add(KeyHint::new(k));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(Button::new(DISCARD_ALL, ButtonKind::Secondary).enabled(any))
                                .clicked()
                            {
                                out = Some(UnsavedAction::DiscardAll);
                            }
                        });
                    });
                })
                .response;
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, NOT_SAVED));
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
        });
        out
    }
}

/// How an [`AskCard`] stands: red for what cannot be taken back, amber for what was refused, a
/// plain line for a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AskLook {
    Danger,
    Warn,
    Plain,
}

/// A line of the card's list: its words, and a mark before it (✓ saved, ✗ not).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskLine<'a> {
    pub words: &'a str,
    pub ink: Ink,
    pub mark: Option<&'a str>,
}

/// A button of the card: its words, its kind, the key beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskButton<'a> {
    pub label: &'a str,
    pub kind: ButtonKind,
    pub hint: Option<&'a str>,
}

/// What was pressed in the card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AskOutput {
    /// The button, by its row and its place in the row.
    pub button: Option<(usize, usize)>,
    pub link: bool,
}

pub struct AskCard<'a> {
    look: AskLook,
    title: &'a str,
    body: Option<&'a str>,
    lines: &'a [AskLine<'a>],
    after: Option<&'a str>,
    link: Option<&'a str>,
    rows: &'a [Vec<AskButton<'a>>],
    note: Option<&'a str>,
}

impl<'a> AskCard<'a> {
    pub fn new(look: AskLook, title: &'a str) -> AskCard<'a> {
        AskCard {
            look,
            title,
            body: None,
            lines: &[],
            after: None,
            link: None,
            rows: &[],
            note: None,
        }
    }

    pub fn body(mut self, body: Option<&'a str>) -> AskCard<'a> {
        self.body = body;
        self
    }

    /// Its list, under the body.
    pub fn lines(mut self, lines: &'a [AskLine<'a>]) -> AskCard<'a> {
        self.lines = lines;
        self
    }

    /// A sentence after the list.
    pub fn after(mut self, after: Option<&'a str>) -> AskCard<'a> {
        self.after = after;
        self
    }

    /// A link before the buttons ("show them").
    pub fn link(mut self, link: Option<&'a str>) -> AskCard<'a> {
        self.link = link;
        self
    }

    /// Its buttons, a row each.
    pub fn rows(mut self, rows: &'a [Vec<AskButton<'a>>]) -> AskCard<'a> {
        self.rows = rows;
        self
    }

    /// What it says under the card.
    pub fn note(mut self, note: Option<&'a str>) -> AskCard<'a> {
        self.note = note;
        self
    }

    pub fn show(self, ui: &mut Ui) -> AskOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let (border, fill) = match self.look {
            AskLook::Danger => (c.red_line, c.red_fill),
            AskLook::Warn => (c.amber_line, c.amber_fill),
            AskLook::Plain => (c.line_strong, c.raised),
        };
        let mut out = AskOutput::default();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            let r = egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, border))
                .corner_radius(f32::from(t.radius.card))
                .inner_margin(egui::Margin::same(t.space.card as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.card_gap;
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.title)
                                .font(t.bold_in(ui.ctx(), t.text.heading))
                                .color(c.bright),
                        )
                        .wrap(),
                    );
                    if let Some(body) = self.body {
                        ui.add(
                            egui::Label::new(
                                RichText::new(body).font(t.font(t.text.body)).color(c.fg),
                            )
                            .wrap(),
                        );
                    }
                    if !self.lines.is_empty() {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = t.space.tight + 2.0;
                            for l in self.lines {
                                let words = match l.mark {
                                    Some(m) => format!("{m} {}", l.words),
                                    None => l.words.to_string(),
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(words)
                                            .font(t.font(t.text.small))
                                            .color(t.ink(l.ink)),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    }
                    if let Some(after) = self.after {
                        ui.add(
                            egui::Label::new(
                                RichText::new(after).font(t.font(t.text.body)).color(c.fg),
                            )
                            .wrap(),
                        );
                    }
                    if let Some(link) = self.link {
                        let r = ui.add(
                            egui::Label::new(
                                RichText::new(link)
                                    .font(t.font(t.text.small))
                                    .color(c.teal)
                                    .underline(),
                            )
                            .sense(egui::Sense::click()),
                        );
                        let words = link.to_string();
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
                        if r.clicked() {
                            out.link = true;
                        }
                    }
                    for (i, row) in self.rows.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(t.space.gap, t.space.small);
                            for (k, b) in row.iter().enumerate() {
                                if ui.add(Button::new(b.label, b.kind)).clicked() {
                                    out.button = Some((i, k));
                                }
                                if let Some(h) = b.hint {
                                    ui.add(KeyHint::new(h));
                                }
                            }
                        });
                    }
                })
                .response;
            let title = self.title.to_string();
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, &title));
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
        });
        out
    }
}
