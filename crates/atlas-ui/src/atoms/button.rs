//! Button: the boards' three buttons. Primary (green, bold: the one step's answer, bound to
//! Enter), Secondary (outlined), Proposal (teal: the fix that is proposed, under a refusal), each
//! full-sized or small; one that cannot be pressed is drawn so and says why beside it. ATL-55.10:
//! Caution (amber outlined: what sets a warning right); ATL-55.11: Danger (red outlined: what
//! cannot be taken back).

use egui::{Response, Sense, Ui, Widget, WidgetInfo, WidgetText, WidgetType};

use crate::theme::Tokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Proposal,
    /// Outlined in amber: what sets a warning right (board `Project`: Regenerate measurements).
    Caution,
    /// Outlined in red on its wash: what cannot be taken back (board `Saving`: Discard 3 edits,
    /// ATL-55.11).
    Danger,
}

#[derive(Clone, Debug)]
pub struct Button<'a> {
    label: &'a str,
    kind: ButtonKind,
    small: bool,
    enabled: bool,
    /// The name it is found by, where it says more than its words (`Open libSceTiny` for `Open`).
    named: Option<&'a str>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str, kind: ButtonKind) -> Button<'a> {
        Button {
            label,
            kind,
            small: false,
            enabled: true,
            named: None,
        }
    }

    /// The name it is found by, where it says more than its words.
    pub fn named(mut self, name: &'a str) -> Button<'a> {
        self.named = Some(name);
        self
    }

    pub fn small(mut self) -> Button<'a> {
        self.small = true;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Button<'a> {
        self.enabled = enabled;
        self
    }

    /// The room it takes, as drawn in `ui`: what a row beside it leaves for the rest.
    pub fn size(&self, ui: &Ui) -> egui::Vec2 {
        let t = Tokens::of(ui.ctx());
        let font = if self.kind == ButtonKind::Primary && !self.small {
            t.bold_in(ui.ctx(), t.text.body)
        } else {
            t.font(t.text.body)
        };
        let width = ui.ctx().fonts_mut(|f| {
            f.layout_no_wrap(self.label.to_string(), font, t.colour.fg)
                .size()
        });
        let pad = match (self.small, self.kind) {
            (true, _) => t.space.button_small,
            (false, ButtonKind::Primary) => t.space.button,
            (false, _) => egui::vec2(t.space.item.x, t.space.button.y),
        };
        let mut size = width + 2.0 * pad;
        if !self.small {
            size.y = size.y.max(t.space.control);
        }
        size
    }
}

/// Words that wrap beside a button on their right (docs/ui/redesign.md 5.5: the pattern egui's
/// single pass resists, laid out here once): the words get what the button leaves; whether the
/// button was clicked.
pub fn beside(ui: &mut Ui, words: impl Into<egui::WidgetText>, button: Button<'_>) -> bool {
    let t = Tokens::of(ui.ctx());
    let size = button.size(ui);
    let gap = t.space.card_gap;
    let room = (ui.available_width() - size.x - gap).max(80.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(
            egui::vec2(room, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(room);
                ui.add(egui::Label::new(words).wrap());
            },
        );
        ui.add(button).clicked()
    })
    .inner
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
            (true, ButtonKind::Caution) => (egui::Color32::TRANSPARENT, Some(c.amber), c.amber),
            (true, ButtonKind::Danger) => (c.red_fill, Some(c.red_line), c.red_soft),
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
        let label = self.named.unwrap_or(self.label).to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, self.enabled, &label));
        r
    }
}
