//! CommandPalette (board `Palette`, ATL-55.11): the one box that finds anything. Its field ("A
//! name, a NID, an address, or what you want to do"), then its sections: nothing typed, what can
//! be done right here (the step's proposal, Skip, Undo, Save), Show and Go to; typed, the
//! functions found (each with where it stands and what is left of it), FreeBSD's pages and the
//! commands, a section that finds nothing saying so. One row is current: the arrows move it, Enter
//! runs it (Ctrl+Enter opens a function without leaving the step), Esc closes; a click runs a row
//! too. A section may set its rows on one line (`Structures · Constants · Module state`). It takes
//! plain data and returns what the person did; the caller keeps what is typed and the row.

use egui::{Key, Modifiers, RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Ink, Tokens};

/// The field's label (board `Palette`).
pub const FIELD: &str = "A name, a NID, an address, or what you want to do";
/// The name the field is found by.
pub const FIELD_NAME: &str = "find or do";
/// The name the palette is found by.
pub const LABEL: &str = "Command palette";

/// A row: its title, what is under it, a tag on the right in its ink, the key or a short note on
/// the right, and whether it can run now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteRow<'a> {
    pub title: &'a str,
    pub under: Option<&'a str>,
    pub tag: Option<(&'a str, Ink)>,
    pub hint: Option<&'a str>,
    pub enabled: bool,
}

impl<'a> PaletteRow<'a> {
    pub fn new(title: &'a str) -> PaletteRow<'a> {
        PaletteRow {
            title,
            under: None,
            tag: None,
            hint: None,
            enabled: true,
        }
    }

    pub fn under(mut self, under: Option<&'a str>) -> PaletteRow<'a> {
        self.under = under;
        self
    }

    pub fn tag(mut self, tag: Option<(&'a str, Ink)>) -> PaletteRow<'a> {
        self.tag = tag;
        self
    }

    pub fn hint(mut self, hint: Option<&'a str>) -> PaletteRow<'a> {
        self.hint = hint;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> PaletteRow<'a> {
        self.enabled = enabled;
        self
    }

    /// The name the row is found by: its title, and its key where it has one.
    pub fn label(&self) -> String {
        match self.hint {
            Some(h) => format!("{} {h}", self.title),
            None => self.title.to_string(),
        }
    }
}

/// A section: its heading, its rows, whether they share one line, and what it says when it found
/// nothing (`none match "mmap"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteSection<'a> {
    pub heading: &'a str,
    pub rows: Vec<PaletteRow<'a>>,
    pub inline: bool,
    pub empty: Option<&'a str>,
}

impl<'a> PaletteSection<'a> {
    pub fn new(heading: &'a str, rows: Vec<PaletteRow<'a>>) -> PaletteSection<'a> {
        PaletteSection {
            heading,
            rows,
            inline: false,
            empty: None,
        }
    }

    pub fn inline(mut self) -> PaletteSection<'a> {
        self.inline = true;
        self
    }

    pub fn empty(mut self, empty: &'a str) -> PaletteSection<'a> {
        self.empty = Some(empty);
        self
    }
}

/// What the person did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaletteOutput {
    /// The row run: its section and its place there.
    pub chosen: Option<(usize, usize)>,
    /// Run with Ctrl+Enter: a function opened without leaving the step.
    pub keep: bool,
    /// What is typed changed.
    pub changed: bool,
    /// Esc pressed.
    pub close: bool,
}

pub struct CommandPalette<'a> {
    query: &'a mut String,
    current: &'a mut usize,
    sections: &'a [PaletteSection<'a>],
    footer: &'a str,
    focus: bool,
}

impl<'a> CommandPalette<'a> {
    pub fn new(
        query: &'a mut String,
        current: &'a mut usize,
        sections: &'a [PaletteSection<'a>],
    ) -> CommandPalette<'a> {
        CommandPalette {
            query,
            current,
            sections,
            footer: "",
            focus: false,
        }
    }

    /// What it says under its rows: the keys.
    pub fn footer(mut self, footer: &'a str) -> CommandPalette<'a> {
        self.footer = footer;
        self
    }

    /// The field takes the keyboard (the frame it opens).
    pub fn focus(mut self, focus: bool) -> CommandPalette<'a> {
        self.focus = focus;
        self
    }

    /// The rows that can be current, as (section, row), in order.
    fn order(&self) -> Vec<(usize, usize)> {
        self.sections
            .iter()
            .enumerate()
            .flat_map(|(s, sec)| (0..sec.rows.len()).map(move |r| (s, r)))
            .collect()
    }

    /// Drawn the width of `ui`.
    pub fn show(self, ui: &mut Ui) -> PaletteOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut out = PaletteOutput::default();
        let order = self.order();
        let n = order.len();
        // The keys are the palette's while it is open: read before the field takes Enter.
        let (down, up, enter, keep, escape) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::COMMAND, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let current = self.current;
        if down && *current + 1 < n {
            *current += 1;
        }
        if up {
            *current = current.saturating_sub(1);
        }
        *current = (*current).min(n.saturating_sub(1));
        let at = order.get(*current).copied();
        if enter || keep {
            if let Some((s, r)) = at {
                if self.sections[s].rows[r].enabled {
                    out.chosen = Some((s, r));
                    out.keep = keep;
                }
            }
        }
        out.close = escape;
        let r = egui::Frame::new()
            .fill(c.menu)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                // ---- the field.
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = t.space.small;
                        ui.label(
                            RichText::new(FIELD)
                                .font(t.font(t.text.small))
                                .color(c.muted),
                        );
                        egui::Frame::new()
                            .fill(c.sunken)
                            .stroke(egui::Stroke::new(1.0, c.teal))
                            .corner_radius(f32::from(t.radius.control))
                            .inner_margin(egui::Margin::symmetric(9, 7))
                            .show(ui, |ui| {
                                let field = ui.add(
                                    egui::TextEdit::singleline(self.query)
                                        .frame(egui::Frame::NONE)
                                        .font(t.font(14.0))
                                        .text_color(c.bright)
                                        .desired_width(f32::INFINITY)
                                        .id_salt("palette-query"),
                                );
                                field.widget_info(|| {
                                    WidgetInfo::labeled(WidgetType::TextEdit, true, FIELD_NAME)
                                });
                                if self.focus {
                                    field.request_focus();
                                }
                                if field.changed() {
                                    out.changed = true;
                                }
                            });
                    });
                rule(ui, &t);
                // ---- the sections.
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: 2,
                        bottom: 4,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (s, sec) in self.sections.iter().enumerate() {
                            // A section of no heading goes on from the one before it (board
                            // `Palette`: Go to's rows on one line).
                            if !sec.heading.is_empty() {
                                egui::Frame::new()
                                    .inner_margin(egui::Margin {
                                        left: 12,
                                        right: 12,
                                        top: 8,
                                        bottom: 2,
                                    })
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(sec.heading)
                                                .font(t.font(t.text.group))
                                                .color(c.muted),
                                        );
                                    });
                            }
                            if sec.rows.is_empty() {
                                if let Some(empty) = sec.empty {
                                    egui::Frame::new()
                                        .inner_margin(egui::Margin::symmetric(12, 5))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(empty)
                                                    .font(t.font(t.text.body))
                                                    .color(c.muted),
                                            );
                                        });
                                }
                                continue;
                            }
                            if sec.inline {
                                if let Some(r) = inline(ui, &t, sec, s, at) {
                                    out.chosen = Some((s, r));
                                }
                                continue;
                            }
                            for (k, row) in sec.rows.iter().enumerate() {
                                if draw_row(ui, &t, row, at == Some((s, k))) {
                                    out.chosen = Some((s, k));
                                }
                            }
                        }
                    });
                if !self.footer.is_empty() {
                    rule(ui, &t);
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.footer)
                                        .font(t.font(t.text.small))
                                        .color(c.muted),
                                )
                                .wrap(),
                            );
                        });
                }
            })
            .response;
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, LABEL));
        out
    }
}

/// The thin line between the field, the rows and the footer.
fn rule(ui: &mut Ui, t: &Tokens) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, t.colour.line);
}

/// One row: title and what is under it on the left, the tag or the key on the right; the current
/// one on teal. Whether it was clicked.
fn draw_row(ui: &mut Ui, t: &Tokens, row: &PaletteRow<'_>, current: bool) -> bool {
    let c = &t.colour;
    let width = ui.available_width();
    let pad = egui::vec2(12.0, 5.0);
    let right = row.tag.map(|(w, _)| w).or(row.hint);
    let right_g = right.map(|w| {
        let font = t.font(t.text.small);
        ui.ctx()
            .fonts_mut(|f| f.layout_no_wrap(w.to_string(), font, c.muted))
    });
    let right_w = right_g
        .as_ref()
        .map_or(0.0, |g| g.size().x + t.space.card_gap);
    let room = (width - 2.0 * pad.x - right_w).max(40.0);
    let title_colour = if row.enabled { c.bright } else { c.muted };
    let title = ui.ctx().fonts_mut(|f| {
        f.layout(
            row.title.to_string(),
            t.font(t.text.body),
            title_colour,
            room,
        )
    });
    let under = row.under.map(|u| {
        ui.ctx()
            .fonts_mut(|f| f.layout(u.to_string(), t.font(t.text.small), c.soft, room))
    });
    let h = title.size().y + under.as_ref().map_or(0.0, |u| u.size().y + 1.0) + 2.0 * pad.y;
    let sense = if row.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, h), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if current {
            p.rect_filled(rect, 0.0, c.teal_fill);
        } else if resp.hovered() && row.enabled {
            p.rect_filled(rect, 0.0, c.raised);
        }
        let at = rect.min + pad;
        let title_h = title.size().y;
        p.galley(at, title, title_colour);
        if let Some(u) = under {
            p.galley(at + egui::vec2(0.0, title_h + 1.0), u, c.soft);
        }
        if let Some(g) = right_g {
            let ink = match row.tag {
                Some((_, ink)) => t.ink(ink),
                None => c.muted,
            };
            let pos = egui::pos2(rect.right() - pad.x - g.size().x, at.y + 1.0);
            p.galley(pos, g, ink);
        }
    }
    let label = row.label();
    let enabled = row.enabled;
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &label));
    resp.clicked()
}

/// A section's rows on one line, ` · ` between them: the current one in teal. The row clicked.
fn inline(
    ui: &mut Ui,
    t: &Tokens,
    sec: &PaletteSection<'_>,
    s: usize,
    at: Option<(usize, usize)>,
) -> Option<usize> {
    let c = &t.colour;
    let mut chosen = None;
    let current = at.filter(|(a, _)| *a == s).map(|(_, r)| r);
    let width = ui.available_width();
    let fill = if current.is_some() {
        c.teal_fill
    } else {
        egui::Color32::TRANSPARENT
    };
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (k, row) in sec.rows.iter().enumerate() {
                    if k > 0 {
                        ui.label(
                            RichText::new(" · ")
                                .font(t.font(t.text.body))
                                .color(c.muted),
                        );
                    }
                    let colour = if current == Some(k) {
                        c.teal
                    } else if row.enabled {
                        c.bright
                    } else {
                        c.muted
                    };
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(row.title)
                                .font(t.font(t.text.body))
                                .color(colour),
                        )
                        .sense(if row.enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        }),
                    );
                    let label = row.label();
                    let enabled = row.enabled;
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &label));
                    if r.clicked() {
                        chosen = Some(k);
                    }
                }
            });
        });
    chosen
}
