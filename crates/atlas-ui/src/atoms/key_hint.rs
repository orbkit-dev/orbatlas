//! KeyHint: a key's words ("Enter", "Ctrl+K"), and HintRow, the two-sided row a menu's item is:
//! its title on the left, a key or a short note on the right, laid out once here so no block
//! hand-rolls right alignment (docs/ui/redesign.md 5.5).

use egui::{Align2, Response, Sense, Ui, Widget, WidgetInfo, WidgetText, WidgetType};

use crate::theme::Tokens;

/// A key's words: muted beside an action, bright in the shortcut sheet.
#[derive(Clone, Debug)]
pub struct KeyHint<'a> {
    keys: &'a str,
    strong: bool,
}

impl<'a> KeyHint<'a> {
    pub fn new(keys: &'a str) -> KeyHint<'a> {
        KeyHint {
            keys,
            strong: false,
        }
    }

    /// Bright, at the body's size: the key of a row of the shortcut sheet.
    pub fn strong(mut self) -> KeyHint<'a> {
        self.strong = true;
        self
    }
}

impl Widget for KeyHint<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let (size, colour) = if self.strong {
            (t.text.body, t.colour.bright)
        } else {
            (t.text.small, t.colour.muted)
        };
        let galley = WidgetText::from(self.keys).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            t.font(size),
        );
        let (rect, r) = ui.allocate_exact_size(galley.size(), Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().galley(rect.min, galley, colour);
        }
        let label = self.keys.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &label));
        r
    }
}

/// A row of a menu or of the palette: the title, and on the right its key or a short note. A row
/// that cannot be chosen says why under its title, and is not clickable.
#[derive(Clone, Debug)]
pub struct HintRow<'a> {
    title: &'a str,
    hint: Option<&'a str>,
    why_not: Option<&'a str>,
    current: bool,
}

impl<'a> HintRow<'a> {
    pub fn new(title: &'a str) -> HintRow<'a> {
        HintRow {
            title,
            hint: None,
            why_not: None,
            current: false,
        }
    }

    /// The key, or the short note, on the right.
    pub fn hint(mut self, hint: &'a str) -> HintRow<'a> {
        self.hint = Some(hint);
        self
    }

    /// Not to be chosen, and why.
    pub fn disabled(mut self, why: &'a str) -> HintRow<'a> {
        self.why_not = Some(why);
        self
    }

    /// The row the keys are on (the palette's first match).
    pub fn current(mut self, current: bool) -> HintRow<'a> {
        self.current = current;
        self
    }
}

impl Widget for HintRow<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let enabled = self.why_not.is_none();
        let pad = t.space.item;
        let width = ui.available_width();
        let text_colour = if enabled {
            t.colour.bright
        } else {
            t.colour.muted
        };
        let title = WidgetText::from(self.title).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            t.font(t.text.body),
        );
        let hint = self.hint.map(|h| {
            WidgetText::from(h).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                t.font(t.text.small),
            )
        });
        let why = self.why_not.map(|w| {
            WidgetText::from(w).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                width - 2.0 * pad.x,
                t.font(t.text.small),
            )
        });
        let mut height = title.size().y;
        if let Some(w) = &why {
            height += t.space.tight / 2.0 + w.size().y;
        }
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height + 2.0 * pad.y), sense);
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            if self.current || (enabled && r.hovered()) {
                p.rect_filled(rect, 0.0, t.colour.teal_fill);
            }
            let top = rect.min + pad;
            let title_height = title.size().y;
            p.galley(top, title, text_colour);
            if let Some(h) = hint {
                // Right-aligned, on the title's baseline: the same size class sits a pixel lower.
                let at = Align2::RIGHT_CENTER.align_size_within_rect(
                    h.size(),
                    egui::Rect::from_min_size(
                        egui::pos2(rect.min.x, top.y),
                        egui::vec2(width - pad.x, title_height),
                    ),
                );
                p.galley(at.min, h, t.colour.muted);
            }
            if let Some(w) = why {
                p.galley(
                    top + egui::vec2(0.0, title_height + t.space.tight / 2.0),
                    w,
                    t.colour.muted,
                );
            }
        }
        let label = self.title.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &label));
        r
    }
}
