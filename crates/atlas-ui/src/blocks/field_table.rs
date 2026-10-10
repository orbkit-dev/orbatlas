//! FieldTable (docs/ui/redesign.md 5.4, boards `Structures`, `ModuleState`, `FieldMenu`,
//! ATL-55.9): a structure's fields and gaps in offset order, each its offset, its bytes, what it
//! is declared as (or `no name yet`, `gap`, dimmed) and what the code does there. The row the
//! current step or proposal is about is outlined, one the last edit changed is green. A click
//! returns the row, a right click its menu; nothing is typed in place: names and types are given
//! through the step card, the field's menu or its panel. It applies nothing.

use egui::{Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Line, Tokens};

/// The columns' heads (board `Structures`).
pub const HEADS: [&str; 4] = ["offset", "bytes", "field", "what the code does there"];

/// How a row is marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RowMark {
    #[default]
    Plain,
    /// The row the current step, or the open proposal, is about.
    Now,
    /// Changed by the last edit.
    New,
}

/// One row: its offset and bytes as the board writes them (`+0x04`, `4`), its declaration, whether
/// that is dimmed (no name yet, a gap), what the code does there, and its mark.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldRow {
    pub offset: String,
    pub bytes: String,
    pub decl: String,
    pub dim: bool,
    pub note: String,
    pub mark: RowMark,
}

/// What the person did on the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableAction {
    /// A row clicked, by its index.
    Clicked(usize),
    /// A row's menu asked for (a right click), by its index, at the pointer.
    Menu(usize, egui::Pos2),
}

/// The label a row is found by: `field +0x04`.
pub fn row_label(offset: &str) -> String {
    format!("field {offset}")
}

pub struct FieldTable<'a> {
    rows: &'a [FieldRow],
    heads: [&'a str; 4],
}

impl<'a> FieldTable<'a> {
    pub fn new(rows: &'a [FieldRow]) -> FieldTable<'a> {
        FieldTable { rows, heads: HEADS }
    }

    /// Other columns' heads (board `Constants`: value, call sites, name, where the name comes
    /// from); a row is found by its first column, `field <it>`.
    pub fn heads(mut self, heads: [&'a str; 4]) -> FieldTable<'a> {
        self.heads = heads;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<TableAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let width = ui.available_width();
        let pad = egui::vec2(8.0, 7.0);
        let (w_off, w_bytes) = (64.0, 52.0);
        let rest = (width - 2.0 * pad.x - w_off - w_bytes).max(120.0);
        let w_decl = (rest * 0.52).max(90.0);
        let w_note = (rest - w_decl - t.space.gap).max(60.0);
        let xs = [
            0.0,
            w_off,
            w_off + w_bytes,
            w_off + w_bytes + w_decl + t.space.gap,
        ];
        let mut action = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // The heads.
            let p = ui.painter().clone();
            let heads: Vec<_> = self
                .heads
                .iter()
                .zip([w_off, w_bytes, w_decl, w_note])
                .map(|(h, w)| p.layout(h.to_string(), t.font(t.text.small), c.muted, w - 4.0))
                .collect();
            let h = heads.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * pad.y;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), Sense::hover());
            for (g, x) in heads.into_iter().zip(xs) {
                p.galley(rect.min + egui::vec2(pad.x + x, pad.y), g, c.muted);
            }
            for (i, row) in self.rows.iter().enumerate() {
                let code = t.font(t.text.code);
                let galleys = [
                    p.layout(row.offset.clone(), code.clone(), c.fg, w_off - 4.0),
                    p.layout(row.bytes.clone(), code.clone(), c.fg, w_bytes - 4.0),
                    p.layout(
                        row.decl.clone(),
                        if row.dim {
                            t.font(t.text.code)
                        } else {
                            t.bold_in(ui.ctx(), t.text.code)
                        },
                        if row.dim { c.muted } else { c.bright },
                        w_decl,
                    ),
                    p.layout(row.note.clone(), t.font(t.text.code), c.fg, w_note),
                ];
                let h = galleys.iter().map(|g| g.size().y).fold(0.0, f32::max) + 2.0 * pad.y;
                let (rect, r) = ui.allocate_exact_size(egui::vec2(width, h), Sense::click());
                if ui.is_rect_visible(rect) {
                    let (fill, border) = match row.mark {
                        RowMark::Now => (c.teal_wash, Some(c.teal_line)),
                        RowMark::New => (c.mark_changed, None),
                        RowMark::Plain if r.hovered() => (c.raised, None),
                        RowMark::Plain => (egui::Color32::TRANSPARENT, None),
                    };
                    p.rect_filled(rect, f32::from(t.radius.control), fill);
                    if let Some(b) = border {
                        crate::atoms::border(&p, rect, t.radius.control, b, Line::Solid);
                    }
                    for (g, x) in galleys.into_iter().zip(xs) {
                        let colour = g.job.sections.first().map_or(c.fg, |s| s.format.color);
                        p.galley(rect.min + egui::vec2(pad.x + x, pad.y), g, colour);
                    }
                }
                let words = row_label(&row.offset);
                let value = format!("{} · {} · {}", row.bytes, row.decl, row.note);
                r.widget_info(|| {
                    let mut info = WidgetInfo::labeled(WidgetType::Button, true, &words);
                    info.current_text_value = Some(value.clone());
                    info
                });
                if r.secondary_clicked() {
                    let at = r.interact_pointer_pos().unwrap_or(rect.left_bottom());
                    action = Some(TableAction::Menu(i, at));
                } else if r.clicked() {
                    action = Some(TableAction::Clicked(i));
                }
            }
        });
        action
    }
}
