//! TextArea (ATL-72): text of several lines typed into a sunken box, set as code: a commit
//! message, as the manual page's own words are typed (board `Manual`'s field). It takes plain
//! data, keeps nothing of its own and writes no colour: the text is the caller's, and it says
//! whether the person changed it.

use egui::{Id, Ui, WidgetInfo, WidgetType};

use crate::theme::Tokens;

pub struct TextArea<'a> {
    id: Id,
    label: &'a str,
    rows: usize,
}

impl<'a> TextArea<'a> {
    /// A box keyed by `id`, found by `label`, `rows` lines high at the least.
    pub fn new(id: Id, label: &'a str, rows: usize) -> TextArea<'a> {
        TextArea { id, label, rows }
    }

    /// `text` drawn and typed into: whether the person changed it.
    pub fn show(self, ui: &mut Ui, text: &mut String) -> bool {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let r = egui::Frame::new()
            .fill(c.sunken)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.control))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(text)
                        .id(self.id)
                        .font(t.font(t.text.code))
                        .text_color(c.fg)
                        .frame(egui::Frame::NONE)
                        .desired_rows(self.rows)
                        .desired_width(f32::INFINITY),
                )
            })
            .inner;
        let label = self.label.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, &label));
        r.changed()
    }
}
