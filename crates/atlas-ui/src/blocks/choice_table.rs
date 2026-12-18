//! ChoiceTable (board `ReviewFunction`): a pull request's choices for one function as one compact
//! table. One head (what, before, after, evidence, by), the groups as small capital rows, a
//! tight row per choice: the value before it (muted where it is only the decompiler's guess),
//! the value after it with its warnings under it, its evidence as the address in the accent
//! colour with the instruction beside it, and who chose it as a chip. The whole words of each
//! source are the evidence's accessible name and its hover, never repeated in the row. Plain view
//! data in, the row clicked out; it never applies a choice.

use egui::text::LayoutJob;
use egui::{Id, RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::atoms::Tag;
use crate::theme::{Ink, SourceKind, Tokens};

/// A source's place in the code: the address read, and the instruction (or what else it is).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub at: String,
    pub text: String,
}

pub struct ChoiceRow {
    /// The name the row is found by.
    pub label: String,
    /// The group's title: rows of one group are contiguous.
    pub group: String,
    pub what: String,
    pub before: String,
    /// Soft for a stored value, muted for the decompiler's guess or none.
    pub before_ink: Ink,
    pub before_hover: Option<String>,
    pub after: String,
    pub warnings: Vec<String>,
    pub evidence: Vec<Evidence>,
    /// The sources in whole words: the evidence's accessible name and hover.
    pub evidence_words: String,
    pub by: Vec<SourceKind>,
    /// Who chose it, by name (the model's), on the chip's hover.
    pub by_hover: String,
}

pub struct ChoiceTable<'a> {
    rows: &'a [ChoiceRow],
    selected: Option<usize>,
    scroll_to: Option<usize>,
}

/// The columns' shares of the width: what, before, after, evidence, by.
const SHARES: [f32; 5] = [0.17, 0.21, 0.24, 0.28, 0.10];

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
        let c = &t.colour;
        let mut picked = None;
        let gap = t.space.gap;
        let full = ui.available_width();
        let widths = SHARES.map(|share| (full - 4.0 * gap) * share);
        let small = t.font(t.text.small);
        let bold = t.bold_in(ui.ctx(), t.text.small);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, 0.0);
            // The head.
            row_cells(ui, &widths, |ui, column| {
                let title = ["what", "before", "after", "evidence", "by"][column];
                plain(ui, title, small.clone(), c.muted);
            });
            ui.add_space(t.space.small);
            let mut group: Option<&str> = None;
            for (index, row) in self.rows.iter().enumerate() {
                if group != Some(row.group.as_str()) {
                    group = Some(&row.group);
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(full, 22.0), Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, c.sunken);
                    ui.painter().text(
                        rect.left_center() + egui::vec2(6.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        row.group.to_uppercase(),
                        t.font(t.text.group),
                        c.muted,
                    );
                }
                let selected = self.selected == Some(index);
                let background = ui.painter().add(egui::Shape::Noop);
                let top = ui.cursor().top();
                ui.add_space(4.0);
                row_cells(ui, &widths, |ui, column| match column {
                    0 => {
                        // Inset as the group titles are.
                        plain(ui, &format!(" {}", row.what), small.clone(), c.soft);
                    }
                    1 => {
                        let r = plain(ui, &row.before, small.clone(), t.ink(row.before_ink));
                        // Named by its side: the code's identifiers keep their spelling to themselves.
                        let said = format!("Before: {}", row.before);
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &said));
                        if let Some(hover) = &row.before_hover {
                            r.on_hover_text(hover);
                        }
                    }
                    2 => {
                        let r = plain(ui, &row.after, bold.clone(), c.bright);
                        let said = format!("After: {}", row.after);
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &said));
                        for warning in &row.warnings {
                            plain(ui, &format!("⚠ {warning}"), small.clone(), c.amber);
                        }
                    }
                    3 => {
                        let mut job = LayoutJob::default();
                        for (i, e) in row.evidence.iter().enumerate() {
                            if i > 0 {
                                job.append("\n", 0.0, format(&small, c.soft));
                            }
                            if !e.at.is_empty() {
                                job.append(&e.at, 0.0, format(&small, c.teal));
                                job.append(" ", 0.0, format(&small, c.soft));
                            }
                            job.append(&e.text, 0.0, format(&small, c.soft));
                        }
                        if row.evidence.is_empty() {
                            job.append(&row.evidence_words, 0.0, format(&small, c.muted));
                        }
                        job.wrap.max_width = ui.available_width();
                        let r = ui.add(egui::Label::new(job).selectable(false));
                        let words = row.evidence_words.clone();
                        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
                        if !row.evidence.is_empty() {
                            r.on_hover_text(&row.evidence_words);
                        }
                    }
                    _ => {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                            for kind in &row.by {
                                ui.add(Tag::source(*kind).hover(&row.by_hover));
                            }
                        });
                    }
                });
                ui.add_space(4.0);
                let left = ui.max_rect().left();
                let rect = egui::Rect::from_x_y_ranges(left..=left + full, top..=ui.cursor().top());
                let response =
                    ui.interact(rect, id.with(("row", index, &row.label)), Sense::click());
                let fill = if selected {
                    c.mark_selected
                } else if response.hovered() {
                    c.raised
                } else {
                    egui::Color32::TRANSPARENT
                };
                ui.painter()
                    .set(background, egui::Shape::rect_filled(rect, 0.0, fill));
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    egui::Stroke::new(1.0, c.line),
                );
                response.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, &row.label)
                });
                if response.clicked() {
                    picked = Some(index);
                }
                if self.scroll_to == Some(index) {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
            }
        });
        picked
    }
}

fn format(font: &egui::FontId, colour: egui::Color32) -> egui::TextFormat {
    egui::TextFormat::simple(font.clone(), colour)
}

/// A line of cells, each its column's width, top aligned.
fn row_cells(ui: &mut Ui, widths: &[f32; 5], mut cell: impl FnMut(&mut Ui, usize)) {
    ui.horizontal_top(|ui| {
        for (column, width) in widths.iter().enumerate() {
            ui.allocate_ui_with_layout(
                egui::vec2(*width, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(*width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    cell(ui, column);
                },
            );
        }
    });
}

fn plain(ui: &mut Ui, text: &str, font: egui::FontId, colour: egui::Color32) -> egui::Response {
    ui.add(
        egui::Label::new(RichText::new(text).font(font).color(colour))
            .wrap()
            .selectable(false),
    )
}
