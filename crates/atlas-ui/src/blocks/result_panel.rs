//! ResultPanel (board `Main`; rules 1, 2): exactly what the generator writes now, unsaved edits
//! included, each line marked plain, changed by the step just taken, about to change with the
//! step now asked, or standing for lines folded (and saying how many, all of them in the file);
//! under it the status line: "Matches everything you entered", or what is left out and why; while a
//! change is tried, that it is checked when it is applied; and,
//! where its library's check refuses, that it is not written now, and why; where it refuses only
//! because a function's steps are not done, that the function is not finished, in plain ink, with
//! a link to its next step. It takes plain data and returns what was clicked.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use super::super::atoms::{DiffLine, Mark};
use super::prose::{self, Prose};
use crate::theme::{Ink, Tokens};

/// The label the panel is found by: `result: <title>`.
pub fn label(title: &str) -> String {
    format!("result: {title}")
}

/// The most the result's lines take of the height before they scroll.
pub const MAX_HEIGHT: f32 = 300.0;

/// The status line's words where the header says everything entered (section 6).
pub const MATCHES: &str = "Matches everything you entered";

/// What the status says where the library is not written now (rule 2, ATL-56.1).
pub const NOT_WRITTEN: &str = "Not written now";

/// What it says of the change about to be made: the check is made when it is applied.
pub const WHEN_APPLIED: &str = "The change is checked when you apply it.";

/// Whether the result says all that was entered: the status line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status<'a> {
    Matches,
    /// What is left out, and why.
    LeftOut(&'a str),
    /// Nothing is declared: why.
    Nothing(&'a str),
    /// What is left out, said whole (ATL-55.12b): `The argument list is left out until …`.
    Said(&'a str),
    /// No status line: a result whose header has nothing entered to match (a structure's
    /// definition, ATL-55.9), or what is read only.
    Silent,
}

#[derive(Clone, Debug)]
pub struct ResultPanel<'a> {
    title: &'a str,
    lines: &'a [(Mark, &'a str)],
    /// A manual page, block by block, as mandoc lays it out: drawn in the lines' place.
    page: &'a [(Mark, &'a Prose)],
    status: Status<'a>,
    written: Option<&'a str>,
    /// Not written now only for work not finished: what it says, and the link to the step.
    unfinished: Option<(&'a str, &'a str)>,
    when_applied: bool,
    /// What another firmware compared says of it (ATL-55.11, board `Firmware`), in its ink.
    compared: Option<(&'a str, Ink)>,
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
            page: &[],
            status,
            written: None,
            unfinished: None,
            when_applied: false,
            compared: None,
        }
    }

    /// A manual page shown block by block, as mandoc lays it out, each block with its mark (a
    /// paragraph, an entry, a display line): drawn in the place of the lines.
    pub fn page(mut self, page: &'a [(Mark, &'a Prose)]) -> ResultPanel<'a> {
        self.page = page;
        self
    }

    /// Why its library is not written now (rule 2, ATL-56.1): said under the status line.
    pub fn not_written(mut self, why: Option<&'a str>) -> ResultPanel<'a> {
        self.written = why;
        self
    }

    /// Where its library is not written now only because a function's steps are not done (a
    /// part not given yet, no contradiction): what it says, in plain ink, and the link that opens
    /// the step. It takes the place of [`Self::not_written`]'s line.
    pub fn unfinished(mut self, unfinished: Option<(&'a str, &'a str)>) -> ResultPanel<'a> {
        self.unfinished = unfinished;
        self
    }

    /// Whether the change about to be made is checked only when it is applied: said so in a line
    /// of its own under the status line (owner, 2026-10-09), while a change is tried.
    pub fn when_applied(mut self, when: bool) -> ResultPanel<'a> {
        self.when_applied = when;
        self
    }

    /// What another firmware compared says of it: "The same declaration fits 9.00." in green.
    pub fn compared(mut self, compared: Option<(&'a str, Ink)>) -> ResultPanel<'a> {
        self.compared = compared;
        self
    }

    /// Drawn the width of `ui`; the line clicked, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        self.show_all(ui).line
    }

    /// Drawn the width of `ui`; the line clicked, and whether the link to the step not done was.
    pub fn show_all(self, ui: &mut Ui) -> Shown {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        let mut step = false;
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
                        // stays on screen; a page's paragraphs wrap to its width.
                        if !self.page.is_empty() {
                            egui::ScrollArea::vertical()
                                .id_salt(("result-panel", self.title))
                                .max_height(MAX_HEIGHT)
                                .auto_shrink([false, true])
                                .show(ui, |ui| prose::marked(ui, &t, self.page, t.text.code));
                            return;
                        }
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
                let status = match self.status {
                    Status::Matches => Some((format!("✓ {MATCHES}"), c.green)),
                    Status::LeftOut(why) => Some((format!("Left out: {why}"), c.amber)),
                    Status::Nothing(why) => Some((format!("Not declared: {why}"), c.amber)),
                    Status::Said(words) => Some((words.to_string(), c.amber)),
                    Status::Silent => None,
                };
                if let Some((words, colour)) = status {
                    ui.add(
                        egui::Label::new(
                            RichText::new(words)
                                .font(t.font(t.text.small))
                                .color(colour),
                        )
                        .wrap(),
                    );
                }
                // The change about to be made is not checked yet: said under the status, so the
                // status is never read as the change's.
                if self.when_applied {
                    ui.add(
                        egui::Label::new(
                            RichText::new(WHEN_APPLIED)
                                .font(t.font(t.text.small))
                                .color(c.muted),
                        )
                        .wrap(),
                    );
                }
                if let Some((words, ink)) = self.compared {
                    ui.add(
                        egui::Label::new(
                            RichText::new(words)
                                .font(t.font(t.text.small))
                                .color(t.ink(ink)),
                        )
                        .wrap(),
                    );
                }
                if let Some((words, link)) = self.unfinished {
                    // Work not done yet, no contradiction: said in plain ink, with the way on.
                    ui.add(
                        egui::Label::new(
                            RichText::new(words).font(t.font(t.text.small)).color(c.fg),
                        )
                        .wrap(),
                    );
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(link)
                                .font(t.font(t.text.small))
                                .color(c.teal)
                                .underline(),
                        )
                        .sense(egui::Sense::click()),
                    );
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, link));
                    step = r.clicked();
                } else if let Some(why) = self.written {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{NOT_WRITTEN}: {why}"))
                                .font(t.font(t.text.small))
                                .color(c.red),
                        )
                        .wrap(),
                    );
                }
            })
            .response;
        let words = label(self.title);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        Shown {
            line: clicked,
            step,
        }
    }
}

/// What was clicked in a [`ResultPanel`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// A line, by its index.
    pub line: Option<usize>,
    /// The link to the step not done ([`ResultPanel::unfinished`]).
    pub step: bool,
}
