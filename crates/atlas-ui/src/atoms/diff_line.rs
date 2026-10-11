//! DiffLine: one line of a result or of a difference, with its mark: plain, changed by the step
//! just taken, changed by the step now asked, removed, added, context, a hunk's head, or a line
//! that says how many lines are folded.

use egui::{Response, Sense, Ui, Widget, WidgetInfo, WidgetText, WidgetType};

use crate::theme::Tokens;

/// What a line of a result or a difference is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    /// A line of the result as it is.
    Plain,
    /// Changed by the step just taken.
    Changed,
    /// The step now asked will change it.
    WillChange,
    /// In a difference: taken away.
    Removed,
    /// In a difference: put in.
    Added,
    /// In a difference: unchanged, around a change.
    Context,
    /// In a difference: where a hunk starts (`@@`).
    Hunk,
    /// Stands for lines not drawn: says how many, and that all of them are in the file.
    Folded,
}

impl Mark {
    pub const ALL: [Mark; 8] = [
        Mark::Plain,
        Mark::Changed,
        Mark::WillChange,
        Mark::Removed,
        Mark::Added,
        Mark::Context,
        Mark::Hunk,
        Mark::Folded,
    ];

    /// The sign a difference's line starts with, and nothing for a result's.
    pub fn sign(self) -> &'static str {
        match self {
            Mark::Removed => "- ",
            Mark::Added => "+ ",
            Mark::Context => "  ",
            _ => "",
        }
    }
}

/// One line, as wide as where it is put; its text is drawn as given, its sign before it.
#[derive(Clone, Debug)]
pub struct DiffLine<'a> {
    mark: Mark,
    text: &'a str,
}

impl<'a> DiffLine<'a> {
    pub fn new(mark: Mark, text: &'a str) -> DiffLine<'a> {
        DiffLine { mark, text }
    }
}

impl Mark {
    /// What a line or a block so marked is filled with, if anything, and the ink of its text.
    pub fn colours(self, t: &Tokens) -> (Option<egui::Color32>, egui::Color32) {
        let c = &t.colour;
        match self {
            Mark::Plain => (None, c.bright),
            Mark::Changed => (Some(c.mark_changed), c.bright),
            Mark::WillChange => (Some(c.mark_will_change), c.bright),
            Mark::Removed => (Some(c.mark_removed), c.red),
            Mark::Added => (Some(c.mark_added), c.green),
            Mark::Context => (None, c.soft),
            Mark::Hunk => (None, c.muted),
            Mark::Folded => (None, c.muted),
        }
    }
}

impl Widget for DiffLine<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let (fill, colour) = self.mark.colours(&t);
        let line = format!("{}{}", self.mark.sign(), self.text);
        let mut rich = egui::RichText::new(&line).font(t.font(t.text.code));
        if self.mark == Mark::Folded {
            rich = rich.italics();
        }
        let galley = WidgetText::from(rich).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            t.font(t.text.code),
        );
        let pad = t.space.line;
        let width = ui.available_width().max(galley.size().x + 2.0 * pad.x);
        let (rect, r) = ui.allocate_exact_size(
            egui::vec2(width, galley.size().y + 2.0 * pad.y),
            Sense::hover(),
        );
        if ui.is_rect_visible(rect) {
            if let Some(fill) = fill {
                ui.painter().rect_filled(rect, 0.0, fill);
            }
            ui.painter().galley(rect.min + pad, galley, colour);
        }
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &line));
        r
    }
}
