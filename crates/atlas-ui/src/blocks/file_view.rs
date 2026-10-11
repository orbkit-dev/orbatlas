//! FileView (board `Header`, ATL-55.10): a generated file whole, as the generator writes it now:
//! each line in the ink of what it is (a comment, the code around the declarations, a
//! declaration), lines folded into one that says how many and that all of them are in the file,
//! the declaration selected set on the teal mark, and on a declaration's first line where it
//! stands (`complete`, `partial`). Only the rows in view are drawn, so a library's header of
//! thousands of lines costs what a screen of it does. It takes plain data and returns the line
//! clicked.

use egui::{RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Ink, Tokens};

/// One line of the file, as shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLine<'a> {
    pub text: std::borrow::Cow<'a, str>,
    pub ink: Ink,
    /// It stands for lines folded: said in italics.
    pub folded: bool,
    /// Where the declaration it begins stands, on its right.
    pub tag: Option<(&'a str, Ink)>,
    pub selected: bool,
}

/// The label the file is found by: `file: <name>`.
pub fn label(name: &str) -> String {
    format!("file: {name}")
}

pub struct FileView<'a> {
    name: &'a str,
    lines: &'a [FileLine<'a>],
    scroll_to: Option<usize>,
}

impl<'a> FileView<'a> {
    pub fn new(name: &'a str, lines: &'a [FileLine<'a>]) -> FileView<'a> {
        FileView {
            name,
            lines,
            scroll_to: None,
        }
    }

    /// The line to bring into view this frame.
    pub fn scroll_to(mut self, line: Option<usize>) -> FileView<'a> {
        self.scroll_to = line;
        self
    }

    /// Drawn in the room `ui` has; the line clicked, by its index.
    pub fn show(self, ui: &mut Ui) -> Option<usize> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let font = t.font(t.text.code);
        let row = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 2.0 * t.space.line.y;
        let mut clicked = None;
        let r = egui::Frame::new()
            .fill(c.sunken)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.frame))
            .inner_margin(egui::Margin::symmetric(0, t.space.gap as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // show_rows counts each row with the spacing set when it is called.
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut area = egui::ScrollArea::both()
                    .id_salt(("file-view", self.name))
                    .auto_shrink([false, false]);
                if let Some(k) = self.scroll_to {
                    // Three lines above it, as far as the file goes: no farther than its end.
                    let most = (self.lines.len() as f32 * row - ui.available_height()).max(0.0);
                    area =
                        area.vertical_scroll_offset((k as f32 * row - 3.0 * row).clamp(0.0, most));
                }
                area.show_rows(ui, row, self.lines.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // As wide as the longest line (one face, every character as wide), so a long
                    // line scrolls sideways rather than being cut.
                    let cw = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
                    let longest = self
                        .lines
                        .iter()
                        .map(|l| l.text.chars().count() + 4 * l.text.matches('\t').count())
                        .max()
                        .unwrap_or(0);
                    let width = ui
                        .available_width()
                        .max(longest as f32 * cw + 2.0 * t.space.line.x + 12.0 * cw);
                    for k in range {
                        let l = &self.lines[k];
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(width, row), Sense::click());
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let p = ui.painter();
                        if l.selected {
                            p.rect_filled(rect, 0.0, c.mark_selected);
                        } else if r.hovered() {
                            p.rect_filled(rect, 0.0, c.line_current);
                        }
                        let mut rich = RichText::new(l.text.replace('\t', "    "))
                            .font(font.clone())
                            .color(t.ink(l.ink));
                        if l.folded {
                            rich = rich.italics().color(c.muted);
                        }
                        let g = egui::WidgetText::from(rich).into_galley(
                            ui,
                            Some(egui::TextWrapMode::Extend),
                            f32::INFINITY,
                            font.clone(),
                        );
                        let at = rect.min + t.space.line;
                        ui.painter().galley(at, g, t.ink(l.ink));
                        if let Some((tag, ink)) = l.tag {
                            let g = ui.painter().layout_no_wrap(
                                tag.to_string(),
                                font.clone(),
                                t.ink(ink),
                            );
                            // At the right of what is in view, wherever the file is scrolled.
                            let right = rect.right().min(ui.clip_rect().right());
                            let x = right - t.space.line.x - g.size().x;
                            // Over a long line, on the line's own ground.
                            let under = egui::Rect::from_min_max(
                                egui::pos2(x - 2.0 * t.space.line.x, rect.top()),
                                egui::pos2(right, rect.bottom()),
                            );
                            ui.painter().rect_filled(under, 0.0, c.sunken);
                            if l.selected {
                                ui.painter().rect_filled(under, 0.0, c.mark_selected);
                            }
                            ui.painter().galley(egui::pos2(x, at.y), g, t.ink(ink));
                        }
                        let words = l.text.to_string();
                        let selected = l.selected;
                        // Where its declaration stands, as the line's value.
                        let tag = l.tag.map(|(w, _)| w.to_string());
                        r.widget_info(|| {
                            let mut info =
                                WidgetInfo::selected(WidgetType::Button, true, selected, &words);
                            info.current_text_value = tag.clone();
                            info
                        });
                        if r.clicked() {
                            clicked = Some(k);
                        }
                    }
                });
            })
            .response;
        let words = label(self.name);
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        clicked
    }
}
