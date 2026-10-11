//! CheckList (board `Review`, ATL-55.10): what was checked, one row each: passed or failed as a
//! mark and its colour, what the check is, and what it found in a line; a row that fails is set
//! on red. A head with the count that pass. It takes plain data and returns the row clicked.

use egui::{RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::Tokens;

/// One check: whether it passed, what it is, what it found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckRow<'a> {
    pub pass: bool,
    pub label: &'a str,
    pub note: String,
}

/// The head's count: `3 of 5 pass`.
pub fn passing(rows: &[CheckRow]) -> String {
    let n = rows.iter().filter(|r| r.pass).count();
    format!("{n} of {} pass", rows.len())
}

pub struct CheckList<'a> {
    title: &'a str,
    rows: &'a [CheckRow<'a>],
}

impl<'a> CheckList<'a> {
    pub fn new(title: &'a str, rows: &'a [CheckRow<'a>]) -> CheckList<'a> {
        CheckList { title, rows }
    }

    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.tight;
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 0,
                    bottom: 4,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.title)
                                .font(t.bold_in(ui.ctx(), t.text.body))
                                .color(c.bright),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(passing(self.rows))
                                    .font(t.font(t.text.body))
                                    .color(c.muted),
                            );
                        });
                    });
                });
            for (i, row) in self.rows.iter().enumerate() {
                let fill = if row.pass {
                    egui::Color32::TRANSPARENT
                } else {
                    c.mark_removed
                };
                let r = egui::Frame::new()
                    .fill(fill)
                    .corner_radius(f32::from(t.radius.control))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (mark, colour) = if row.pass {
                                ("✓", c.green)
                            } else {
                                ("✗", c.red)
                            };
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(14.0, 16.0), Sense::hover());
                            ui.painter().text(
                                rect.left_top(),
                                egui::Align2::LEFT_TOP,
                                mark,
                                t.font(t.text.body),
                                colour,
                            );
                            let (rect, _) =
                                ui.allocate_exact_size(egui::vec2(124.0, 16.0), Sense::hover());
                            ui.painter().text(
                                rect.left_top(),
                                egui::Align2::LEFT_TOP,
                                row.label,
                                t.font(t.text.body),
                                c.bright,
                            );
                            let note = if row.pass { c.soft } else { c.red_soft };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&row.note)
                                        .font(t.font(t.text.body))
                                        .color(note),
                                )
                                .wrap(),
                            );
                        });
                    })
                    .response;
                let r = ui.interact(r.rect, ui.id().with(("check", i)), Sense::click());
                let words = format!(
                    "{} {}: {}",
                    if row.pass { "✓" } else { "✗" },
                    row.label,
                    row.note
                );
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
                if r.clicked() {
                    clicked = Some(i);
                }
            }
        });
        clicked
    }
}
