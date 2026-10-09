//! Button: the boards' three buttons. Primary (green, bold: the one step's answer, bound to
//! Enter), Secondary (outlined), Proposal (teal: the fix that is proposed, under a refusal), each
//! full-sized or small; one that cannot be pressed is drawn so and says why beside it.

use egui::{Response, Sense, Ui, Widget, WidgetInfo, WidgetText, WidgetType};

use crate::theme::Tokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Proposal,
}

#[derive(Clone, Debug)]
pub struct Button<'a> {
    label: &'a str,
    kind: ButtonKind,
    small: bool,
    enabled: bool,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str, kind: ButtonKind) -> Button<'a> {
        Button {
            label,
            kind,
            small: false,
            enabled: true,
        }
    }

    pub fn small(mut self) -> Button<'a> {
        self.small = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Button<'a> {
        self.enabled = enabled;
        self
    }
}

impl Widget for Button<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let (fill, border, text) = match (self.enabled, self.kind) {
            (false, _) => (c.disabled_fill, Some(c.line_strong), c.muted),
            (true, ButtonKind::Primary) => (c.green, None, c.green_on),
            (true, ButtonKind::Secondary) => {
                (egui::Color32::TRANSPARENT, Some(c.line_strong), c.fg)
            }
            (true, ButtonKind::Proposal) => (c.teal_fill, Some(c.teal_line), c.teal),
        };
        let font = if self.kind == ButtonKind::Primary && !self.small {
            t.bold_in(ui.ctx(), t.text.body)
        } else {
            t.font(t.text.body)
        };
        let galley = WidgetText::from(self.label).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            font,
        );
        let pad = match (self.small, self.kind) {
            (true, _) => t.space.button_small,
            (false, ButtonKind::Primary) => t.space.button,
            (false, _) => egui::vec2(t.space.item.x, t.space.button.y),
        };
        let mut size = galley.size() + 2.0 * pad;
        if !self.small {
            size.y = size.y.max(t.space.control);
        }
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(size, sense);
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let hovered = self.enabled && r.hovered();
            let fill = if hovered && self.kind != ButtonKind::Primary {
                c.raised
            } else {
                fill
            };
            p.rect_filled(rect, f32::from(t.radius.control), fill);
            if let Some(b) = border {
                super::border(p, rect, t.radius.control, b, crate::theme::Line::Solid);
            }
            let at = rect.center() - galley.size() / 2.0;
            p.galley(at, galley, text);
        }
        let label = self.label.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, self.enabled, &label));
        r
    }
}
