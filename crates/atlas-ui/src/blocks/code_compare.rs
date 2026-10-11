//! CodeCompare (board `Firmware`, ATL-55.11): a function's C at the project's firmware beside
//! another's, while the other is compared. Its head says how it compares ("differs from 9.00 in
//! 1 place"); under it the lines, a line one firmware alone has marked with the firmware in the
//! gutter ("11.00 only"), a run of lines alike folded saying how many it folds; or the two side
//! by side; and its two buttons (Show 9.00 side by side, Stop comparing). It takes plain data and
//! returns the button pressed.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind};
use crate::theme::{Ink, Tokens};

/// The name the block is found by.
pub const LABEL: &str = "the code compared";
/// How many lines alike stand around a difference before the rest is folded.
pub const AROUND: usize = 1;

/// One line of the two, aligned: a line one side lacks is `None` there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompareLine<'a> {
    pub here: Option<&'a str>,
    pub there: Option<&'a str>,
    pub differs: bool,
}

/// A row as drawn: a line, or a fold of `n` lines alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row<'a> {
    Line(CompareLine<'a>),
    Fold(usize),
}

/// The lines with every run of lines alike longer than `2 * AROUND + 1` folded, `AROUND` lines
/// kept on each side of a difference (and at the ends).
pub fn folded<'a>(lines: &[CompareLine<'a>]) -> Vec<Row<'a>> {
    let near = |i: usize| {
        let lo = i.saturating_sub(AROUND);
        let hi = (i + AROUND).min(lines.len().saturating_sub(1));
        (lo..=hi).any(|k| lines.get(k).is_some_and(|l| l.differs))
    };
    let mut out = Vec::new();
    let mut run = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.differs || near(i) || i == 0 || i + 1 == lines.len() {
            if run > 0 {
                out.push(Row::Fold(run));
                run = 0;
            }
            out.push(Row::Line(*l));
        } else {
            run += 1;
        }
    }
    if run > 0 {
        out.push(Row::Fold(run));
    }
    out
}

pub struct CodeCompare<'a> {
    what: &'a str,
    ink: Ink,
    lines: &'a [CompareLine<'a>],
    own: &'a str,
    other: &'a str,
    side: bool,
    buttons: &'a [&'a str],
}

impl<'a> CodeCompare<'a> {
    /// The code at `own` beside `other`, `what` (in `ink`) saying how they compare.
    pub fn new(
        what: &'a str,
        ink: Ink,
        lines: &'a [CompareLine<'a>],
        own: &'a str,
        other: &'a str,
    ) -> CodeCompare<'a> {
        CodeCompare {
            what,
            ink,
            lines,
            own,
            other,
            side: false,
            buttons: &[],
        }
    }

    /// The two side by side, each in a column of its own.
    pub fn side_by_side(mut self, side: bool) -> CodeCompare<'a> {
        self.side = side;
        self
    }

    pub fn buttons(mut self, buttons: &'a [&'a str]) -> CodeCompare<'a> {
        self.buttons = buttons;
        self
    }

    /// Drawn the width of `ui`; the button pressed, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut pressed = None;
        let r = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.gap;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Code")
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    );
                    ui.label(
                        RichText::new(self.what)
                            .font(t.font(t.text.body))
                            .color(t.ink(self.ink)),
                    );
                });
                if !self.lines.is_empty() {
                    egui::Frame::new()
                        .fill(c.sunken)
                        .stroke(egui::Stroke::new(1.0, c.line))
                        .corner_radius(f32::from(t.radius.frame))
                        .inner_margin(egui::Margin::symmetric(0, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 0.0;
                            egui::ScrollArea::horizontal()
                                .id_salt("code-compare")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    for row in folded(self.lines) {
                                        self.row(ui, &t, row);
                                    }
                                });
                        });
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    for (k, b) in self.buttons.iter().enumerate() {
                        if ui
                            .add(Button::new(b, ButtonKind::Secondary).small())
                            .clicked()
                        {
                            pressed = Some(k);
                        }
                    }
                });
            })
            .response;
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, LABEL));
        pressed
    }

    fn row(&self, ui: &mut Ui, t: &Tokens, row: Row<'_>) {
        let c = &t.colour;
        let gutter = 84.0;
        let line = |ui: &mut Ui, mark: Option<String>, text: &str, marked: bool, width: f32| {
            let fill = if marked {
                c.line_current
            } else {
                egui::Color32::TRANSPARENT
            };
            egui::Frame::new().fill(fill).show(ui, |ui| {
                ui.set_width(width);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(gutter, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(gutter);
                            if let Some(m) = &mark {
                                ui.add_space(1.0);
                                ui.label(
                                    RichText::new(format!("  {m}"))
                                        .font(t.font(t.text.group))
                                        .color(c.blue),
                                );
                            }
                        },
                    );
                    let r = ui.add(
                        egui::Label::new(RichText::new(text).font(t.font(t.text.code)).color(c.fg))
                            .extend(),
                    );
                    let words = match &mark {
                        Some(m) => format!("{m}: {text}"),
                        None => text.to_string(),
                    };
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
                });
            });
        };
        let only = |fw: &str| format!("{fw} only");
        match row {
            Row::Fold(n) => {
                let words = if n == 1 {
                    "… 1 line alike".to_string()
                } else {
                    format!("… {n} lines alike")
                };
                ui.horizontal(|ui| {
                    ui.add_space(gutter);
                    ui.label(
                        RichText::new(words)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    );
                });
            }
            Row::Line(l) if self.side => {
                let half = (ui.available_width() / 2.0).max(160.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let here = l.here.unwrap_or("");
                    let there = l.there.unwrap_or("");
                    let mark_here = (l.differs && l.here.is_some()).then(|| self.own.to_string());
                    let mark_there =
                        (l.differs && l.there.is_some()).then(|| self.other.to_string());
                    line(ui, mark_here, here, l.differs, half);
                    line(ui, mark_there, there, l.differs, half);
                });
            }
            Row::Line(l) => {
                let w = ui.available_width();
                match (l.differs, l.here, l.there) {
                    (false, Some(h), _) => line(ui, None, h, false, w),
                    (true, Some(h), None) => line(ui, Some(only(self.own)), h, true, w),
                    (true, None, Some(o)) => line(ui, Some(only(self.other)), o, true, w),
                    (true, Some(h), Some(o)) => {
                        line(ui, Some(self.own.to_string()), h, true, w);
                        line(ui, Some(self.other.to_string()), o, true, w);
                    }
                    (_, None, Some(o)) => line(ui, None, o, false, w),
                    (_, None, None) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(differs: bool) -> CompareLine<'static> {
        CompareLine {
            here: Some("x"),
            there: (!differs).then_some("x"),
            differs,
        }
    }

    #[test]
    fn lines_alike_far_from_a_difference_are_folded() {
        let lines: Vec<CompareLine> = (0..10).map(|i| l(i == 5)).collect();
        let rows = folded(&lines);
        // The first, a fold of 3, the difference with one line each side, a fold of 2, the last.
        assert_eq!(rows.len(), 7, "{rows:?}");
        assert_eq!(rows[1], Row::Fold(3));
        // Control: nothing differs: the first and the last, the rest folded.
        let alike: Vec<CompareLine> = (0..10).map(|_| l(false)).collect();
        assert_eq!(folded(&alike).len(), 3);
    }
}
