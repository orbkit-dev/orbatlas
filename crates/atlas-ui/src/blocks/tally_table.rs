//! TallyTable (board `Project`, ATL-55.10): the sets and the libraries of a project, each a row
//! with its name, how many functions it has and how many of them are ready, your move, later and
//! the last column's (the libraries a set spans, a library's not yours), and its button (Work on
//! it, Open). The heads above the columns; a row still being counted is dimmed. Rows of another
//! kind (a library not measured yet, one only read) are [`super::JobRow`]s under it, its name in
//! the same first column. It takes plain data and returns the row whose button was pressed.

use egui::{RichText, Ui};

use crate::atoms::{Button, ButtonKind};
use crate::theme::Tokens;

/// The columns' widths after the name's, as board `Project` gives them.
pub const COLUMNS: [f32; 5] = [80.0, 60.0, 84.0, 60.0, 80.0];

/// One row: its name, its five counts, its button and the name the button is found by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountRow<'a> {
    pub name: &'a str,
    pub counts: [usize; 5],
    pub button: Option<(&'a str, ButtonKind, String)>,
    /// Still being counted: what it shows is from before.
    pub dim: bool,
}

pub struct TallyTable<'a> {
    heads: [&'a str; 6],
    rows: &'a [CountRow<'a>],
}

impl<'a> TallyTable<'a> {
    /// A table under `heads` (the name's, then the five counts').
    pub fn new(heads: [&'a str; 6], rows: &'a [CountRow<'a>]) -> TallyTable<'a> {
        TallyTable { heads, rows }
    }

    /// The table's head alone, as the rows under it are laid out.
    pub fn head(ui: &mut Ui, heads: &[&str; 6]) {
        let t = Tokens::of(ui.ctx());
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(10, 3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    cell(ui, heads[0], t.space.name_column, false, |r| {
                        r.font(t.font(t.text.small)).color(t.colour.muted)
                    });
                    for (k, w) in COLUMNS.iter().enumerate() {
                        cell(ui, heads[k + 1], *w, true, |r| {
                            r.font(t.font(t.text.small)).color(t.colour.muted)
                        });
                    }
                });
            });
    }

    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut pressed = None;
        let bold = t.bold_in(ui.ctx(), t.text.body);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.tight;
            TallyTable::head(ui, &self.heads);
            for (i, row) in self.rows.iter().enumerate() {
                let r = egui::Frame::new()
                    .fill(c.bg)
                    .corner_radius(f32::from(t.radius.frame))
                    .inner_margin(egui::Margin::symmetric(10, t.space.gap as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            let dim = |rich: RichText| {
                                if row.dim {
                                    rich.color(c.muted)
                                } else {
                                    rich
                                }
                            };
                            cell(ui, row.name, t.space.name_column, false, |r| {
                                dim(r.font(bold.clone()).color(c.bright))
                            });
                            for (k, w) in COLUMNS.iter().enumerate() {
                                let n = row.counts[k];
                                let words = n.to_string();
                                cell(ui, &words, *w, true, |r| {
                                    let r = r.font(t.font(t.text.body));
                                    dim(match k {
                                        0 => r.color(c.fg),
                                        1 => r.color(c.green),
                                        2 if n > 0 => r.font(bold.clone()).color(c.teal),
                                        _ => r.color(c.soft),
                                    })
                                });
                            }
                            if let Some((label, kind, named)) = &row.button {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let b = Button::new(label, *kind).small().named(named);
                                        if ui.add(b).clicked() {
                                            pressed = Some(i);
                                        }
                                    },
                                );
                            }
                        });
                    })
                    .response;
                crate::atoms::border(
                    ui.painter(),
                    r.rect,
                    t.radius.frame,
                    c.line,
                    crate::theme::Line::Solid,
                );
            }
        });
        pressed
    }
}

/// A cell `width` wide, its words on its left or its right.
fn cell(
    ui: &mut Ui,
    words: &str,
    width: f32,
    right: bool,
    style: impl FnOnce(RichText) -> RichText,
) {
    let layout = if right {
        egui::Layout::right_to_left(egui::Align::Center)
    } else {
        egui::Layout::left_to_right(egui::Align::Center)
    };
    let t = Tokens::of(ui.ctx());
    let font = t.font(t.text.body);
    let row = ui.ctx().fonts_mut(|f| f.row_height(&font));
    ui.allocate_ui_with_layout(egui::vec2(width, row), layout, |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(style(RichText::new(words))).truncate());
    });
}
