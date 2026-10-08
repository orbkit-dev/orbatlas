//! Refused (boards `Refused`, `Local`, `FieldMenu`; rule 5): a refusal drawn beside the control
//! that caused it, in plain words, saying that nothing changed; the fixes, where there are any,
//! as buttons under it. A field's own refusal is [`crate::atoms::Field`]'s; this is the block's
//! equivalent for a button, a menu's item or a checkbox.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use super::super::atoms::{Button, ButtonKind};
use crate::theme::Tokens;

/// The label a refusal is found by: `refused: <why>`.
pub fn label(why: &str) -> String {
    format!("refused: {why}")
}

#[derive(Clone, Debug)]
pub struct Refused<'a> {
    why: &'a str,
    precise: Option<&'a str>,
    note: Option<&'a str>,
    fixes: &'a [&'a str],
}

impl<'a> Refused<'a> {
    pub fn new(why: &'a str) -> Refused<'a> {
        Refused {
            why,
            precise: None,
            note: None,
            fixes: &[],
        }
    }

    /// The precise wording, on hover (rule 10: one hover away).
    pub fn precise(mut self, precise: &'a str) -> Refused<'a> {
        if precise != self.why {
            self.precise = Some(precise);
        }
        self
    }

    /// What it says under why: that nothing changed, for a refused edit.
    pub fn note(mut self, note: &'a str) -> Refused<'a> {
        self.note = Some(note);
        self
    }

    pub fn fixes(mut self, fixes: &'a [&'a str]) -> Refused<'a> {
        self.fixes = fixes;
        self
    }

    /// Drawn the width of `ui`; the fix chosen, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut fix = None;
        let r = egui::Frame::new()
            .fill(c.red_fill)
            .stroke(egui::Stroke::new(1.0, c.red_line))
            .corner_radius(f32::from(t.radius.control))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.tight;
                let r = ui.add(
                    egui::Label::new(
                        RichText::new(self.why)
                            .font(t.font(t.text.small))
                            .color(c.red_soft),
                    )
                    .wrap(),
                );
                if let Some(p) = self.precise {
                    r.on_hover_text(p);
                }
                if let Some(n) = self.note {
                    ui.label(RichText::new(n).font(t.font(t.text.small)).color(c.muted));
                }
                if !self.fixes.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for (i, f) in self.fixes.iter().enumerate() {
                            let kind = if i == 0 {
                                ButtonKind::Proposal
                            } else {
                                ButtonKind::Secondary
                            };
                            if ui.add(Button::new(f, kind).small()).clicked() {
                                fix = Some(i);
                            }
                        }
                    });
                }
            })
            .response;
        let words = label(self.why);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        fix
    }
}
