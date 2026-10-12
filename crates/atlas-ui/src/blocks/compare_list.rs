//! CompareList (board `Firmware`, ATL-55.11): the functions of a library at another firmware,
//! each with how it compares with the project's ("the same as in 11.00", "its measured facts
//! differ", "not in 9.00", "only in 9.00") on its right, in its ink; a click picks one. It takes
//! plain data and returns the row clicked.

use egui::{RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Ink, Tokens};

/// One function: its name, how it compares and in what ink, whether it is the one picked, and
/// whether it is known only by its NID (drawn muted).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompareRow<'a> {
    pub name: &'a str,
    pub mark: &'a str,
    pub ink: Ink,
    pub selected: bool,
    pub named: bool,
    /// ATL-66.8: a line under the name, what each side measures of it in short.
    pub detail: Option<&'a str>,
}

pub struct CompareList<'a> {
    title: &'a str,
    rows: &'a [CompareRow<'a>],
}

impl<'a> CompareList<'a> {
    pub fn new(title: &'a str, rows: &'a [CompareRow<'a>]) -> CompareList<'a> {
        CompareList { title, rows }
    }

    /// Drawn the width of `ui`; the row clicked, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        let r = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.tight;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(self.title)
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(self.rows.len().to_string())
                                .font(t.bold_in(ui.ctx(), t.text.body))
                                .color(c.bright),
                        );
                    });
                });
                ui.add_space(t.space.tight);
                for (k, row) in self.rows.iter().enumerate() {
                    let width = ui.available_width();
                    let line = t.text.small + t.space.tight;
                    let h = t.text.body
                        + 2.0 * t.space.small
                        + 6.0
                        + if row.detail.is_some() { line } else { 0.0 };
                    let top = if row.detail.is_some() {
                        egui::vec2(0.0, -line / 2.0)
                    } else {
                        egui::Vec2::ZERO
                    };
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), Sense::click());
                    if ui.is_rect_visible(rect) {
                        let p = ui.painter();
                        if row.selected {
                            p.rect_filled(rect, f32::from(t.radius.control), c.teal_fill);
                        } else if resp.hovered() {
                            p.rect_filled(rect, f32::from(t.radius.control), c.sunken);
                        }
                        let colour = if row.named { c.fg } else { c.muted };
                        p.text(
                            rect.left_center() + egui::vec2(t.space.gap, 0.0) + top,
                            egui::Align2::LEFT_CENTER,
                            row.name,
                            t.font(t.text.body),
                            colour,
                        );
                        p.text(
                            rect.right_center() - egui::vec2(t.space.gap, 0.0) + top,
                            egui::Align2::RIGHT_CENTER,
                            row.mark,
                            t.font(t.text.small),
                            t.ink(row.ink),
                        );
                        if let Some(d) = row.detail {
                            p.text(
                                rect.left_center()
                                    + egui::vec2(t.space.gap, line / 2.0 + t.space.tight / 2.0),
                                egui::Align2::LEFT_CENTER,
                                d,
                                t.font(t.text.small),
                                c.muted,
                            );
                        }
                    }
                    let words = match row.detail {
                        Some(d) => format!("{}: {}; {d}", row.name, row.mark),
                        None => format!("{}: {}", row.name, row.mark),
                    };
                    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
                    if resp.clicked() {
                        clicked = Some(k);
                    }
                }
            })
            .response;
        let title = self.title.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, &title));
        clicked
    }
}
