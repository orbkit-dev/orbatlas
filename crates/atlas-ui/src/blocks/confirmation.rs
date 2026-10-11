//! Confirmation (board `Main`, rule 6): the strip above the step after each edit, what it just
//! changed in plain words and Undo beside it. Green for an edit made, neutral for one taken back
//! or one Undo cannot take back (a save).

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use super::super::atoms::{Button, ButtonKind};
use crate::theme::Tokens;

/// The label the strip is found by: `what just changed: <what it says>`.
pub const LABEL: &str = "what just changed";

/// The strip's whole label.
pub fn label(text: &str) -> String {
    format!("{LABEL}: {text}")
}
/// The strip's button.
pub const UNDO: &str = "Undo";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmationTone {
    /// An edit made.
    Good,
    /// An edit taken back, done again, or written.
    Neutral,
}

#[derive(Clone, Debug)]
pub struct Confirmation<'a> {
    text: &'a str,
    tone: ConfirmationTone,
    undo: bool,
    /// A button of other words in Undo's place (ATL-55.11: what opening the project noticed,
    /// with the screen that says more).
    button: Option<&'a str>,
}

impl<'a> Confirmation<'a> {
    pub fn new(text: &'a str, tone: ConfirmationTone) -> Confirmation<'a> {
        Confirmation {
            text,
            tone,
            undo: false,
            button: None,
        }
    }

    /// Whether it offers Undo: the edit it says is the last one, and can be taken back.
    pub fn undo(mut self, undo: bool) -> Confirmation<'a> {
        self.undo = undo;
        self
    }

    /// A button of `words` in Undo's place; `show` says whether it was pressed.
    pub fn button(mut self, words: Option<&'a str>) -> Confirmation<'a> {
        self.button = words;
        self
    }

    /// Drawn the width of `ui`; whether Undo was pressed.
    pub fn show(self, ui: &mut Ui) -> bool {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let (fill, line, text) = match self.tone {
            ConfirmationTone::Good => (c.green_fill, c.green_line, c.green_soft),
            ConfirmationTone::Neutral => (c.raised, c.line_strong, c.soft),
        };
        let mut undo = false;
        let r = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(f32::from(t.radius.frame))
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.card_gap;
                    let wide = self
                        .button
                        .map_or(0.0, |b| 8.0 * b.chars().count() as f32 + 30.0);
                    let room = ui.available_width() - if self.undo { 80.0 } else { wide };
                    ui.allocate_ui_with_layout(
                        egui::vec2(room.max(40.0), 0.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(room.max(40.0));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.text)
                                        .font(t.font(t.text.body))
                                        .color(text),
                                )
                                .wrap(),
                            );
                        },
                    );
                    if self.undo
                        && ui
                            .add(Button::new(UNDO, ButtonKind::Secondary).small())
                            .clicked()
                    {
                        undo = true;
                    }
                    if let Some(b) = self.button {
                        if !self.undo
                            && ui
                                .add(Button::new(b, ButtonKind::Secondary).small())
                                .clicked()
                        {
                            undo = true;
                        }
                    }
                });
            })
            .response;
        let words = label(self.text);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        undo
    }
}
