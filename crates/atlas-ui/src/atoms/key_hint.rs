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

/// A row of a menu or of the palette: the title, and on the right its key or a short note; under
/// the title, what it does, where it says more (board `Menus`). A row that cannot be chosen says
/// why under its title, and is not clickable. The proposal's row is set on green, its note green.
#[derive(Clone, Debug)]
pub struct HintRow<'a> {
    title: &'a str,
    hint: Option<&'a str>,
    detail: Option<&'a str>,
    why_not: Option<&'a str>,
    current: bool,
    proposal: bool,
}

impl<'a> HintRow<'a> {
    pub fn new(title: &'a str) -> HintRow<'a> {
        HintRow {
            title,
            hint: None,
            detail: None,
            why_not: None,
            current: false,
            proposal: false,
        }
    }

    /// The key, or the short note, on the right.
    pub fn hint(mut self, hint: &'a str) -> HintRow<'a> {
        self.hint = Some(hint);
        self
    }

    /// What it does, under the title (ATL-55.7).
    pub fn detail(mut self, detail: &'a str) -> HintRow<'a> {
        self.detail = Some(detail).filter(|d| !d.is_empty());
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

    /// The row that accepts what is proposed (ATL-55.7): on green, its note green.
    pub fn proposal(mut self, proposal: bool) -> HintRow<'a> {
        self.proposal = proposal;
        self
    }
}

impl Widget for HintRow<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let enabled = self.why_not.is_none();
        let pad = if self.proposal {
            t.space.item + egui::vec2(0.0, 1.0)
        } else {
            t.space.item
        };
        let width = ui.available_width();
        let text_colour = if enabled { c.bright } else { c.muted };
        let hint = self.hint.map(|h| {
            WidgetText::from(h).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                t.font(t.text.small),
            )
        });
        let hint_width = hint.as_ref().map_or(0.0, |h| h.size().x + t.space.card_gap);
        let title = WidgetText::from(self.title).into_galley(
            ui,
            Some(egui::TextWrapMode::Wrap),
            (width - 2.0 * pad.x - hint_width).max(40.0),
            t.font(t.text.body),
        );
        let under = |text: &str| {
            WidgetText::from(text).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                width - 2.0 * pad.x,
                t.font(t.text.small),
            )
        };
        let detail = self.detail.map(under);
        let why = self.why_not.map(under);
        let mut height = title.size().y;
        for g in [&detail, &why].into_iter().flatten() {
            height += 1.0 + g.size().y;
        }
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height + 2.0 * pad.y), sense);
        let mut hint_at = None;
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            if self.proposal {
                p.rect_filled(rect, 0.0, c.green_fill);
            }
            if self.current || (enabled && r.hovered()) {
                p.rect_filled(rect, 0.0, c.teal_fill);
            }
            let top = rect.min + pad;
            let first_row = title.rows.first().map_or(title.size().y, |r| r.height());
            let mut y = top.y + title.size().y + 1.0;
            p.galley(top, title, text_colour);
            if let Some(h) = hint {
                // Right-aligned, on the title's first line: the same size class sits a pixel lower.
                let at = Align2::RIGHT_CENTER.align_size_within_rect(
                    h.size(),
                    egui::Rect::from_min_size(
                        egui::pos2(rect.min.x, top.y),
                        egui::vec2(width - pad.x, first_row),
                    ),
                );
                let colour = if self.proposal { c.green } else { c.muted };
                p.galley(at.min, h, colour);
                hint_at = Some(at);
            }
            if let Some(d) = detail {
                let colour = if self.proposal { c.soft } else { c.muted };
                let height = d.size().y;
                p.galley(egui::pos2(top.x, y), d, colour);
                y += height + 1.0;
            }
            if let Some(w) = why {
                p.galley(egui::pos2(top.x, y), w, c.muted);
            }
        }
        // The key, or the note, read on its own (it is what a person looks for on the right).
        if let (Some(at), Some(hint)) = (hint_at, self.hint) {
            let k = ui.interact(at, r.id.with("hint"), Sense::hover());
            k.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, hint));
        }
        let label = self.title.to_string();
        let detail = self.why_not.or(self.detail).map(str::to_string);
        r.widget_info(|| {
            let mut info = WidgetInfo::labeled(WidgetType::Button, enabled, &label);
            // What it does, or why not, as the row's description.
            info.current_text_value = detail.clone();
            info
        });
        r
    }
}
