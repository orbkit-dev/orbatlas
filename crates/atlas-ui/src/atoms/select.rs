//! Select (ATL-55.13, docs/ui/redesign.md 12.6, board `Project`): one choice of a few, as the
//! boards' `<select>` draws it: the choice made in an input's box on the page (sunken, a thin
//! line, the control's radius), ▾ at its right; a click lists the others in a menu, the one chosen
//! in teal. egui's ComboBox, styled to the board. It returns the index picked, where one was.

use egui::{Id, RichText, Ui};

use crate::theme::Tokens;

pub struct Select<'a> {
    id: Id,
    label: &'a str,
    choices: &'a [&'a str],
    chosen: Option<usize>,
    width: Option<f32>,
}

impl<'a> Select<'a> {
    /// A select keyed by `id`, found by `label`, of `choices`, `chosen` shown in it.
    pub fn new(
        id: Id,
        label: &'a str,
        choices: &'a [&'a str],
        chosen: Option<usize>,
    ) -> Select<'a> {
        Select {
            id,
            label,
            choices,
            chosen,
            width: None,
        }
    }

    /// Its width; else what `ui` has left.
    pub fn width(mut self, width: f32) -> Select<'a> {
        self.width = Some(width);
        self
    }

    /// Drawn in `ui`; the index picked this frame.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let mut picked = None;
        ui.scope(|ui| {
            let s = ui.style_mut();
            s.spacing.button_padding = egui::vec2(t.space.input.x, 5.0);
            s.spacing.combo_width = width;
            s.spacing.interact_size.y = t.text.body + 12.0;
            let v = &mut s.visuals;
            for (w, border) in [
                (&mut v.widgets.inactive, c.line),
                (&mut v.widgets.hovered, c.line_strong),
                (&mut v.widgets.active, c.teal_line),
                (&mut v.widgets.open, c.teal_line),
            ] {
                w.weak_bg_fill = c.sunken;
                w.bg_fill = c.sunken;
                w.bg_stroke = egui::Stroke::new(1.0, border);
                w.fg_stroke = egui::Stroke::new(1.0, c.muted);
                w.corner_radius = egui::CornerRadius::same(t.radius.control);
                w.expansion = 0.0;
            }
            v.window_fill = c.menu;
            v.window_stroke = egui::Stroke::new(1.0, c.line_strong);
            v.window_corner_radius = egui::CornerRadius::same(t.radius.card);
            v.selection.bg_fill = c.teal_fill;
            v.selection.stroke = egui::Stroke::new(1.0, c.teal);
            let shown = self
                .chosen
                .and_then(|k| self.choices.get(k))
                .copied()
                .unwrap_or("");
            let r = egui::ComboBox::from_id_salt(self.id)
                .width(width)
                .selected_text(RichText::new(shown).font(t.font(t.text.body)).color(c.fg))
                .show_ui(ui, |ui| {
                    ui.spacing_mut().button_padding = t.space.item;
                    for (k, choice) in self.choices.iter().enumerate() {
                        let on = self.chosen == Some(k);
                        let ink = if on { c.teal } else { c.fg };
                        let text = RichText::new(*choice).font(t.font(t.text.body)).color(ink);
                        if ui.selectable_label(on, text).clicked() && !on {
                            picked = Some(k);
                        }
                    }
                });
            let label = self.label.to_string();
            let value = shown.to_string();
            r.response.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &label);
                info.current_text_value = Some(value.clone());
                info
            });
        });
        picked
    }
}
