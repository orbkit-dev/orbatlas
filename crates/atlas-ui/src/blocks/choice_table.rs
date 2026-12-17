//! A grouped choice table. Plain view data in, a selected row out; it never applies a choice.
use egui::{Id, RichText, Ui};

use crate::theme::{Ink, Tokens};

pub struct ChoiceRow {
    pub label: String,
    pub group: &'static str,
    pub what: String,
    pub before: String,
    pub after: String,
    pub evidence: String,
    pub author: String,
    pub warnings: Vec<String>,
}

pub struct ChoiceTable<'a> {
    rows: &'a [ChoiceRow],
    selected: Option<usize>,
    scroll_to: Option<usize>,
}

impl<'a> ChoiceTable<'a> {
    pub fn new(rows: &'a [ChoiceRow]) -> Self {
        Self {
            rows,
            selected: None,
            scroll_to: None,
        }
    }

    pub fn selected(mut self, selected: Option<usize>) -> Self {
        self.selected = selected;
        self
    }

    pub fn scroll_to(mut self, row: Option<usize>) -> Self {
        self.scroll_to = row;
        self
    }

    pub fn show(self, ui: &mut Ui, id: Id) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let mut picked = None;
        let text = |ui: &mut Ui, text: &str, ink| {
            ui.label(
                RichText::new(text)
                    .font(t.font(t.text.small))
                    .color(t.ink(ink)),
            );
        };
        for heading in [
            "Function",
            "Parameters",
            "Locals",
            "Globals",
            "Structures",
            "Other choices",
        ] {
            if !self.rows.iter().any(|r| r.group == heading) {
                continue;
            }
            text(ui, heading, Ink::Soft);
            let widths = [0.18, 0.17, 0.20, 0.30, 0.15]
                .map(|share| (ui.available_width() - 4.0 * t.space.gap) * share);
            egui::Grid::new(id.with(heading))
                .spacing(egui::vec2(t.space.gap, t.space.small))
                .show(ui, |ui| {
                    for (title, width) in ["What", "Before", "After", "Evidence", "By"]
                        .into_iter()
                        .zip(widths)
                    {
                        ui.allocate_ui_with_layout(
                            egui::vec2(width, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(width);
                                text(ui, title, Ink::Muted);
                            },
                        );
                    }
                    ui.end_row();
                    for (index, row) in self
                        .rows
                        .iter()
                        .enumerate()
                        .filter(|(_, row)| row.group == heading)
                    {
                        let texts = [
                            &row.what,
                            &row.before,
                            &row.after,
                            &row.evidence,
                            &row.author,
                        ];
                        let mut rect = egui::Rect::NOTHING;
                        let mut clicked = false;
                        for (column, (value, width)) in texts.iter().zip(widths).enumerate() {
                            let response = ui
                                .allocate_ui_with_layout(
                                    egui::vec2(width, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        ui.set_width(width);
                                        let selected = self.selected == Some(index);
                                        let response = ui.add(
                                            egui::Button::selectable(
                                                selected,
                                                RichText::new(*value).font(t.font(t.text.small)),
                                            )
                                            .wrap()
                                            .frame(false),
                                        );
                                        clicked |= response.clicked();
                                        if column == 2 {
                                            for warning in &row.warnings {
                                                text(ui, warning, Ink::Amber);
                                            }
                                        }
                                    },
                                )
                                .response;
                            rect = rect.union(response.rect);
                        }
                        let response = ui.interact(rect, id.with(&row.label), egui::Sense::click());
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::SelectableLabel,
                                true,
                                &row.label,
                            )
                        });
                        if clicked || response.clicked() {
                            picked = Some(index);
                        }
                        if self.scroll_to == Some(index) {
                            response.scroll_to_me(Some(egui::Align::Center));
                        }
                        ui.end_row();
                    }
                });
        }
        picked
    }
}
