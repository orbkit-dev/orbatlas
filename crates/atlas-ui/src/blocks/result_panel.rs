//! ResultPanel (board `Main`; rules 1, 2): exactly what the generator writes now, unsaved edits
//! included, each line marked plain, changed by the step just taken, about to change with the
//! step now asked, or standing for lines folded (and saying how many, all of them in the file);
//! under it the status line: "Matches everything you entered", or what is left out and why. It
//! takes plain data and returns the line clicked.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use super::super::atoms::{DiffLine, Mark};
use crate::theme::Tokens;

/// The label the panel is found by: `result: <title>`.
pub fn label(title: &str) -> String {
    format!("result: {title}")
}

/// The most the result's lines take of the height before they scroll.
pub const MAX_HEIGHT: f32 = 300.0;

/// The status line's words where the header says everything entered (section 6).
pub const MATCHES: &str = "Matches everything you entered";

/// Whether the result says all that was entered: the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status<'a> {
    Matches,
    /// What is left out, and why.
    LeftOut(&'a str),
    /// Nothing is declared: why.
    Nothing(&'a str),
}

#[derive(Clone, Debug)]
pub struct ResultPanel<'a> {
    title: &'a str,
    lines: &'a [(Mark, &'a str)],
    status: Status<'a>,
}

impl<'a> ResultPanel<'a> {
    /// The panel titled `title` ("libSceTiny.h, exactly what orbsdk gets") showing `lines`.
    pub fn new(
        title: &'a str,
        lines: &'a [(Mark, &'a str)],
        status: Status<'a>,
    ) -> ResultPanel<'a> {
        ResultPanel {
            title,
            lines,
            status,
        }
    }

    /// Drawn the width of `ui`; the line clicked, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        let r = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.small;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Result")
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    );
                    ui.label(
                        RichText::new(self.title)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    );
                });
                egui::Frame::new()
                    .fill(c.sunken)
                    .stroke(egui::Stroke::new(1.0, c.line))
                    .corner_radius(f32::from(t.radius.frame))
                    .inner_margin(egui::Margin::symmetric(0, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        // A long result (a manual page) scrolls in its place, so the step under it
                        // stays on screen.
                        egui::ScrollArea::both()
                            .id_salt(("result-panel", self.title))
                            .max_height(MAX_HEIGHT)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for (k, (mark, text)) in self.lines.iter().enumerate() {
                                    let r = ui.add(DiffLine::new(*mark, text));
                                    if r.interact(egui::Sense::click()).clicked() {
                                        clicked = Some(k);
                                    }
                                }
                            });
                    });
                let (words, colour) = match self.status {
                    Status::Matches => (format!("✓ {MATCHES}"), c.green),
                    Status::LeftOut(why) => (format!("Left out: {why}"), c.amber),
                    Status::Nothing(why) => (format!("Not declared: {why}"), c.amber),
                };
                ui.add(
                    egui::Label::new(
                        RichText::new(words)
                            .font(t.font(t.text.small))
                            .color(colour),
                    )
                    .wrap(),
                );
            })
            .response;
        let words = label(self.title);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        clicked
    }
}
