//! ShortcutSheet (board `Palette`, ATL-55.11): what the `?` key shows. Keys, each with what it
//! does, and under a line "Looking for a menu?": where each menu of the old menu bar went. It
//! takes plain data, the keys as the key map words them; whether Esc or a press outside asked it
//! closed is the caller's.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::theme::Tokens;

/// The sheet's headings.
pub const KEYS: &str = "Keys";
pub const MENUS: &str = "Looking for a menu?";
/// The name the sheet is found by.
pub const LABEL: &str = "Keyboard shortcuts";

pub struct ShortcutSheet<'a> {
    keys: &'a [(String, &'a str)],
    menus: &'a [(&'a str, &'a str)],
}

impl<'a> ShortcutSheet<'a> {
    /// `keys`: a key's words and what it does; `menus`: an old menu and where its items are now.
    pub fn new(keys: &'a [(String, &'a str)], menus: &'a [(&'a str, &'a str)]) -> Self {
        ShortcutSheet { keys, menus }
    }

    pub fn show(self, ui: &mut Ui) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let r = egui::Frame::new()
            .fill(c.menu)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.small;
                let bold = t.bold_in(ui.ctx(), t.text.body);
                ui.label(RichText::new(KEYS).font(bold.clone()).color(c.bright));
                let column = 108.0;
                table(
                    ui,
                    &t,
                    column,
                    self.keys.iter().map(|(k, w)| (k.as_str(), *w)),
                    true,
                );
                ui.add_space(t.space.small);
                let (line, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 1.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(line, 0.0, c.line);
                ui.add_space(t.space.small);
                ui.label(RichText::new(MENUS).font(bold).color(c.bright));
                table(ui, &t, column, self.menus.iter().copied(), false);
            })
            .response;
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, LABEL));
    }
}

/// Rows of two columns: the first `column` wide (a key, bright and bold; or a menu, muted), the
/// second wrapping beside it.
fn table<'b>(
    ui: &mut Ui,
    t: &Tokens,
    column: f32,
    rows: impl Iterator<Item = (&'b str, &'b str)>,
    keys: bool,
) {
    let c = &t.colour;
    for (left, right) in rows {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(column, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(column);
                    let (font, colour) = if keys {
                        (t.bold_in(ui.ctx(), t.text.body), c.bright)
                    } else {
                        (t.font(t.text.body), c.muted)
                    };
                    ui.add(egui::Label::new(RichText::new(left).font(font).color(colour)).wrap());
                },
            );
            let colour = if keys { c.fg } else { c.soft };
            let r = ui.add(
                egui::Label::new(RichText::new(right).font(t.font(t.text.body)).color(colour))
                    .wrap(),
            );
            let label = format!("{left}: {right}");
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
        });
    }
}
