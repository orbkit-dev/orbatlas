//! JobRow (boards `Project`, `ProjectDialogs`; docs/ui/redesign.md 6: "long jobs run in the row
//! they belong to, with Cancel beside them, and never cover the screen", ATL-55.10): a row of
//! what a long job is about, in the state it is in (nothing started, running, done, failed),
//! with its one button on the right: Measure, then Cancel while it runs, then Open; or a status
//! card in the same states (the measurements' digest: Regenerate measurements, then Cancel, then
//! current). A read-only row is dashed. It takes plain data and returns what was pressed.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind};
use crate::theme::{Ink, Line, Tokens};

/// The state a row is in, as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowLook {
    /// Nothing runs: a thin border.
    Idle,
    /// The job runs: a teal border (a card: a strong one, its fill raised).
    Running,
    /// It succeeded: green.
    Done,
    /// It failed or was cancelled, nothing changed: red.
    Failed,
    /// What is only read here: a dashed border (board `Project`'s libc row).
    ReadOnly,
    /// A warning that a job sets right: amber (board `Project`'s digest card).
    Warning,
}

/// What was pressed in a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowOutput {
    pub button: bool,
    pub link: bool,
}

#[derive(Clone, Debug)]
pub struct JobRow<'a> {
    name: Option<&'a str>,
    title: Option<&'a str>,
    text: &'a str,
    sub: Option<&'a str>,
    link: Option<&'a str>,
    look: RowLook,
    card: bool,
    button: Option<(&'a str, ButtonKind, Option<&'a str>)>,
    label: Option<&'a str>,
}

impl<'a> JobRow<'a> {
    /// A row saying `text`, in `look`.
    pub fn new(text: &'a str, look: RowLook) -> JobRow<'a> {
        JobRow {
            name: None,
            title: None,
            text,
            sub: None,
            link: None,
            look,
            card: false,
            button: None,
            label: None,
        }
    }

    /// The table's first column: the library the row is of.
    pub fn name(mut self, name: &'a str) -> JobRow<'a> {
        self.name = Some(name);
        self
    }

    /// A line above the text, in bold: what runs (`Adding PS4 9.00`), what is wrong.
    pub fn title(mut self, title: &'a str) -> JobRow<'a> {
        self.title = Some(title);
        self
    }

    /// A small line under the text: how far it is (`3 of 4 files copied`).
    pub fn under(mut self, sub: Option<&'a str>) -> JobRow<'a> {
        self.sub = sub;
        self
    }

    /// A link under the text: the precise words one click away (`show the two build digests`).
    pub fn link(mut self, link: &'a str) -> JobRow<'a> {
        self.link = Some(link);
        self
    }

    /// Drawn as a status card, not a table's row.
    pub fn card(mut self) -> JobRow<'a> {
        self.card = true;
        self
    }

    /// Its button, and the name it is found by where its words are short (`Open` of a library).
    pub fn button(
        mut self,
        label: &'a str,
        kind: ButtonKind,
        named: Option<&'a str>,
    ) -> JobRow<'a> {
        self.button = Some((label, kind, named));
        self
    }

    /// The name the row is found by.
    pub fn label(mut self, label: &'a str) -> JobRow<'a> {
        self.label = Some(label);
        self
    }

    pub fn show(self, ui: &mut Ui) -> RowOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let (border, fill, line) = match (self.look, self.card) {
            (RowLook::Idle, _) => (c.line, c.bg, Line::Solid),
            (RowLook::Running, false) => (c.teal, c.bg, Line::Solid),
            (RowLook::Running, true) => (c.line_strong, c.disabled_fill, Line::Solid),
            (RowLook::Done, false) if self.name.is_some() => (c.green_line, c.bg, Line::Solid),
            (RowLook::Done, _) => (c.green_line, c.green_fill, Line::Solid),
            (RowLook::Failed, _) => (c.red_line, c.red_fill, Line::Solid),
            (RowLook::ReadOnly, _) => (c.line_strong, c.bg, Line::Dashed),
            (RowLook::Warning, _) => (c.amber_line, c.amber_fill, Line::Solid),
        };
        let text_ink = match self.look {
            RowLook::Idle | RowLook::ReadOnly => Ink::Soft,
            RowLook::Running if self.title.is_none() => Ink::Bright,
            RowLook::Running => Ink::Soft,
            RowLook::Done => Ink::GreenSoft,
            RowLook::Failed => Ink::RedSoft,
            RowLook::Warning => Ink::Fg,
        };
        let title_ink = match self.look {
            RowLook::Warning => Ink::Amber,
            RowLook::Failed => Ink::RedSoft,
            _ => Ink::Bright,
        };
        let (pad, radius) = if self.card {
            (egui::vec2(t.space.section, 12.0), t.radius.card)
        } else {
            (egui::vec2(10.0, t.space.gap), t.radius.frame)
        };
        let mut out = RowOutput::default();
        let r = egui::Frame::new()
            .fill(fill)
            .corner_radius(f32::from(radius))
            .inner_margin(egui::Margin::symmetric(pad.x as i8, pad.y as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let button = self.button.map(|(label, kind, _)| {
                    let b = Button::new(label, kind);
                    let b = if self.card { b } else { b.small() };
                    b.size(ui)
                });
                let button_w = button.map_or(0.0, |s| s.x + t.space.section);
                // The words measured first, so the name, the words and the button share a middle:
                // egui lays a row out in one pass.
                let width = ui.available_width();
                let name_w = if self.name.is_some() {
                    t.space.name_column + 12.0
                } else {
                    0.0
                };
                let room = (width - name_w - button_w).max(80.0);
                let bold = t.bold_in(ui.ctx(), t.text.body);
                let tall = |text: &str, font: egui::FontId| {
                    ui.painter()
                        .layout(text.to_string(), font, c.fg, room)
                        .size()
                        .y
                };
                let mut parts: Vec<f32> = Vec::new();
                if let Some(title) = self.title {
                    parts.push(tall(title, bold.clone()));
                }
                if !self.text.is_empty() {
                    parts.push(tall(self.text, t.font(t.text.body)));
                }
                for small in [self.sub, self.link].into_iter().flatten() {
                    parts.push(tall(small, t.font(t.text.small)));
                }
                let words_h =
                    parts.iter().sum::<f32>() + 4.0 * (parts.len().saturating_sub(1)) as f32;
                let height = button.map_or(words_h, |s| s.y.max(words_h));
                ui.allocate_ui_with_layout(
                    egui::vec2(width, height),
                    egui::Layout::left_to_right(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        if let Some(name) = self.name {
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(t.space.name_column, height),
                                egui::Sense::hover(),
                            );
                            let g = ui.painter().layout(
                                name.to_string(),
                                t.bold_in(ui.ctx(), t.text.body),
                                c.bright,
                                t.space.name_column,
                            );
                            let at =
                                egui::Align2::LEFT_CENTER.align_size_within_rect(g.size(), rect);
                            ui.painter().galley(at.min, g, c.bright);
                        }
                        ui.allocate_ui_with_layout(
                            egui::vec2(room, height),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(room);
                                ui.add_space(((height - words_h) / 2.0).max(0.0));
                                ui.spacing_mut().item_spacing.y = 4.0;
                                if let Some(title) = self.title {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(title)
                                                .font(t.bold_in(ui.ctx(), t.text.body))
                                                .color(t.ink(title_ink)),
                                        )
                                        .wrap(),
                                    );
                                }
                                if !self.text.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(self.text)
                                                .font(t.font(t.text.body))
                                                .color(t.ink(text_ink)),
                                        )
                                        .wrap(),
                                    );
                                }
                                if let Some(sub) = self.sub {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(sub)
                                                .font(t.font(t.text.small))
                                                .color(c.soft),
                                        )
                                        .wrap(),
                                    );
                                }
                                if let Some(link) = self.link {
                                    let r = ui.add(
                                        egui::Label::new(
                                            RichText::new(link)
                                                .font(t.font(t.text.small))
                                                .color(c.teal)
                                                .underline(),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                    let words = link.to_string();
                                    r.widget_info(|| {
                                        WidgetInfo::labeled(WidgetType::Button, true, &words)
                                    });
                                    if r.clicked() {
                                        out.link = true;
                                    }
                                }
                            },
                        );
                        if let Some((label, kind, named)) = self.button {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let mut b = Button::new(label, kind);
                                    if !self.card {
                                        b = b.small();
                                    }
                                    if let Some(n) = named {
                                        b = b.named(n);
                                    }
                                    if ui.add(b).clicked() {
                                        out.button = true;
                                    }
                                },
                            );
                        }
                    },
                );
            })
            .response;
        crate::atoms::border(ui.painter(), r.rect, radius, border, line);
        if let Some(label) = self.label {
            let words = label.to_string();
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        }
        out
    }
}
