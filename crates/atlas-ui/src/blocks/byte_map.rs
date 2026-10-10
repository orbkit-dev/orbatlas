//! ByteMap (docs/ui/redesign.md 5.4, boards `Structures`, `ModuleState`, ATL-55.9): a structure's
//! bytes as the code touches them, eight to a row, each with its offset and what touches it (`R`
//! read, `W` written, `·` nothing). A field's bytes share a shade and the next field's take the
//! other, so a change of shade is a field boundary; bytes no code touches are the page's. The
//! bytes the current step is about are outlined, those the last edit changed are green. A click or
//! a right click returns the byte; it applies nothing.

use egui::{Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Line, Tokens};

/// How many bytes a row holds (the boards').
pub const COLUMNS: usize = 8;

/// The legend under the map (board `Structures`); [`HEX`] adds that offsets are in hex.
pub const LEGEND: &str =
    "R read · W written · · no code touches it · a change of shade is a field boundary";
pub const HEX: &str =
    "R read · W written · · no code touches it · offsets in hex · a change of shade is a field boundary";

/// How a byte is marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellMark {
    #[default]
    Plain,
    /// One of the bytes the current step is about.
    Outlined,
    /// Changed by the last edit.
    Changed,
}

/// One byte: its offset's words (`+4`, `+c`), what touches it, the field it is in (by its place
/// among the fields, which picks its shade), whether no code touches its field, and its mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByteCell {
    pub label: String,
    pub ch: char,
    pub field: usize,
    pub untouched: bool,
    pub mark: CellMark,
}

/// What the person did on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByteAction {
    /// A byte clicked, by its index.
    Clicked(usize),
    /// A byte's menu asked for (a right click), by its index.
    Menu(usize),
}

/// The label a byte is found by: `byte +4`.
pub fn cell_label(label: &str) -> String {
    format!("byte {label}")
}

pub struct ByteMap<'a> {
    cells: &'a [ByteCell],
    legend: &'a str,
}

impl<'a> ByteMap<'a> {
    pub fn new(cells: &'a [ByteCell]) -> ByteMap<'a> {
        ByteMap {
            cells,
            legend: LEGEND,
        }
    }

    pub fn legend(mut self, legend: &'a str) -> ByteMap<'a> {
        self.legend = legend;
        self
    }

    /// Drawn the width of `ui`, at most the boards' cell size; what was done to a byte.
    pub fn show(self, ui: &mut Ui) -> Option<ByteAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let gap = t.space.small;
        let width = ui.available_width();
        let cell_w = ((width - gap * (COLUMNS as f32 - 1.0)) / COLUMNS as f32).clamp(24.0, 50.0);
        let cell_h = 42.0;
        let mut action = None;
        // The shade of each field: the first field touched takes one, the next the other.
        let mut shades: Vec<(usize, bool)> = Vec::new();
        for cell in self.cells.iter().filter(|x| !x.untouched) {
            if !shades.iter().any(|(f, _)| *f == cell.field) {
                let second = shades.len() % 2 == 1;
                shades.push((cell.field, second));
            }
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for (r0, row) in self.cells.chunks(COLUMNS).enumerate() {
                ui.horizontal(|ui| {
                    for (k, cell) in row.iter().enumerate() {
                        let index = r0 * COLUMNS + k;
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(cell_w, cell_h), Sense::click());
                        if ui.is_rect_visible(rect) {
                            let p = ui.painter();
                            let shade = if cell.untouched {
                                c.bg
                            } else if shades.iter().any(|(f, b)| *f == cell.field && *b) {
                                c.shade_b
                            } else {
                                c.shade_a
                            };
                            let (fill, border) = match cell.mark {
                                CellMark::Plain => (shade, c.line),
                                CellMark::Outlined => (shade, c.teal),
                                CellMark::Changed => (c.mark_changed, c.green_line),
                            };
                            p.rect_filled(rect, f32::from(t.radius.control), fill);
                            crate::atoms::border(p, rect, t.radius.control, border, Line::Solid);
                            let ch = match cell.ch {
                                'R' => c.blue,
                                'W' | '0' => c.purple,
                                '·' | ' ' => c.soft,
                                _ => c.muted,
                            };
                            p.text(
                                rect.center_top() + egui::vec2(0.0, 7.0),
                                egui::Align2::CENTER_TOP,
                                &cell.label,
                                t.font(t.text.group),
                                c.soft,
                            );
                            p.text(
                                rect.center_bottom() - egui::vec2(0.0, 7.0),
                                egui::Align2::CENTER_BOTTOM,
                                cell.ch.to_string(),
                                t.bold_in(ui.ctx(), t.text.body),
                                ch,
                            );
                        }
                        let words = cell_label(&cell.label);
                        let ch = cell.ch.to_string();
                        r.widget_info(|| {
                            let mut info = WidgetInfo::labeled(WidgetType::Button, true, &words);
                            info.current_text_value = Some(ch.clone());
                            info
                        });
                        if r.secondary_clicked() {
                            action = Some(ByteAction::Menu(index));
                        } else if r.clicked() {
                            action = Some(ByteAction::Clicked(index));
                        }
                    }
                });
            }
            if !self.legend.is_empty() {
                legend(ui, &t, self.legend);
            }
        });
        action
    }
}

/// The legend: `R` and `W` in their colours, the rest muted, wrapping.
fn legend(ui: &mut Ui, t: &Tokens, words: &str) {
    let c = &t.colour;
    let mut job = egui::text::LayoutJob::default();
    let font = t.font(t.text.small);
    for (k, part) in words.split(" · ").enumerate() {
        if k > 0 {
            job.append(" · ", 0.0, fmt(&font, c.muted));
        }
        let (head, rest) = part.split_at(part.chars().next().map_or(0, char::len_utf8));
        let colour = match head {
            "R" => c.blue,
            "W" => c.purple,
            _ => c.muted,
        };
        if head == "R" || head == "W" {
            job.append(head, 0.0, fmt(&font, colour));
            job.append(rest, 0.0, fmt(&font, c.muted));
        } else {
            job.append(part, 0.0, fmt(&font, c.muted));
        }
    }
    job.wrap.max_width = ui.available_width();
    ui.add(egui::Label::new(job).wrap());
}

fn fmt(font: &egui::FontId, colour: egui::Color32) -> egui::TextFormat {
    egui::TextFormat::simple(font.clone(), colour)
}
