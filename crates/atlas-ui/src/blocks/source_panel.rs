//! SourcePanel (board `Source`, docs/ui/redesign.md 12.1, ATL-55.14): "How do you know?", in the
//! evidence column's place. What it asks the source of; the sources to pick from, one card each
//! with who says so (the person's own reading, FreeBSD's, or measured), the one chosen open on its
//! questions (a page already on the function, a tree and a page, the line selected in the code,
//! an address typed); what else the source backs; what will be recorded, its names/ line on
//! request; Use this source (Enter) and Cancel (Esc). It takes plain data and returns what the
//! person did; it applies nothing.

use egui::{Id, RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind, Field, FieldAction, Tag};
use crate::theme::{Line, SourceKind, Tokens};

/// One answer of a question: its words, a note after them ("backs argument 1"), whether it is
/// the one taken, and what it says on hover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceRowItem<'a> {
    pub text: &'a str,
    pub note: Option<&'a str>,
    pub on: bool,
    pub hover: Option<&'a str>,
}

/// A value typed where no answer gives it: its key, its label and what is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceField<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub value: &'a str,
}

/// One question of the chosen source: its label where it has one, its answers, a value typed,
/// why there is nothing to choose, the check's refusal of it and the line it cites.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceLevel<'a> {
    pub label: Option<&'a str>,
    pub rows: Vec<SourceRowItem<'a>>,
    pub field: Option<SourceField<'a>>,
    pub none: Option<&'a str>,
    pub refusal: Option<&'a str>,
    pub quote: Option<&'a str>,
}

/// A source to pick: its title, who says so, what it means on hover, a line shown under it
/// chosen or not (the line selected in the code), whether it is chosen and, chosen, its
/// questions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOption<'a> {
    pub title: &'a str,
    pub kind: Option<SourceKind>,
    pub says: Option<&'a str>,
    pub line: Option<&'a str>,
    pub chosen: bool,
    pub levels: Vec<SourceLevel<'a>>,
}

/// A part the source backs: its words, whether it is ticked, and whether it is the part asked
/// about (ticked, and not to be unticked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackBox<'a> {
    pub label: &'a str,
    pub on: bool,
    pub fixed: bool,
}

/// What will be recorded: the source in words, or why it would be refused, or why nothing checks
/// it; the names/ line it becomes and whether it is shown; the line it cites, quoted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Record<'a> {
    pub text: Option<&'a str>,
    pub refused: Option<&'a str>,
    pub unchecked: Option<&'a str>,
    pub line: Option<&'a str>,
    pub line_shown: bool,
    pub quote: Option<&'a str>,
}

/// What the person did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceAction {
    /// The source of this index chosen.
    Chose(usize),
    /// An answer chosen: of the chosen source, its question, its answer.
    Row(usize, usize, usize),
    /// The value keyed `key` now holds this text.
    Edited(String, String),
    /// The part of this index ticked or not.
    Back(usize, bool),
    /// "show the names/ line", or "hide" it.
    ShowLine,
    Use,
    Cancel,
}

/// The label a source is found by.
pub fn option_label(title: &str) -> String {
    format!("source: {title}")
}

/// The words of the panel's buttons and of its link.
pub const USE: &str = "Use this source";
pub const CANCEL: &str = "Cancel";
pub const SHOW_LINE: &str = "show the names/ line";
pub const HIDE_LINE: &str = "hide the names/ line";

pub struct SourcePanel<'a> {
    id: Id,
    kicker: &'a str,
    title: &'a str,
    about: Option<&'a str>,
    options: &'a [SourceOption<'a>],
    backs: &'a [BackBox<'a>],
    record: Record<'a>,
    why_not: Option<&'a str>,
    refused: Option<&'a str>,
}

impl<'a> SourcePanel<'a> {
    pub fn new(id: Id, title: &'a str, options: &'a [SourceOption<'a>]) -> SourcePanel<'a> {
        SourcePanel {
            id,
            kicker: "Source",
            title,
            about: None,
            options,
            backs: &[],
            record: Record::default(),
            why_not: None,
            refused: None,
        }
    }

    /// The line above the title: how the panel was opened.
    pub fn kicker(mut self, kicker: &'a str) -> SourcePanel<'a> {
        self.kicker = kicker;
        self
    }

    pub fn about(mut self, about: Option<&'a str>) -> SourcePanel<'a> {
        self.about = about;
        self
    }

    pub fn backs(mut self, backs: &'a [BackBox<'a>]) -> SourcePanel<'a> {
        self.backs = backs;
        self
    }

    pub fn record(mut self, record: Record<'a>) -> SourcePanel<'a> {
        self.record = record;
        self
    }

    /// Why Use this source cannot be pressed now.
    pub fn why_not(mut self, why: Option<&'a str>) -> SourcePanel<'a> {
        self.why_not = why;
        self
    }

    /// A refusal of the edit the source is for, said above the buttons.
    pub fn refused(mut self, refused: Option<&'a str>) -> SourcePanel<'a> {
        self.refused = refused;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<SourceAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        let small = |text: &str, colour| {
            RichText::new(text.to_string())
                .font(t.font(t.text.small))
                .color(colour)
        };
        egui::Frame::new()
            .fill(c.bg)
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.section;
                // The buttons stay in view under what scrolls: the column is narrower than the
                // board, and a long list of sources would push them out of it.
                let gap = t.space.gap;
                let width_of = |text: &str| {
                    ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(text.to_string(), t.font(t.text.small), c.muted)
                            .size()
                            .x
                    })
                };
                let enabled = self.why_not.is_none();
                let buttons = Button::new(USE, ButtonKind::Primary).size(ui).x
                    + Button::new(CANCEL, ButtonKind::Secondary).size(ui).x
                    + gap;
                // The keys are said beside the buttons where the column has room for them.
                let hints = buttons + width_of("Enter") + width_of("Esc") + 2.0 * gap
                    <= ui.available_width();
                let why_h = if enabled {
                    0.0
                } else {
                    t.text.small + t.space.small + 4.0
                };
                let footer =
                    t.space.control + why_h + t.space.section + f32::from(t.space.card as i8);
                let body = (ui.available_height() - footer).max(160.0);
                egui::ScrollArea::vertical()
                    .id_salt(self.id.with("body"))
                    .max_height(body)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = t.space.section;
                        // What it asks.
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = t.space.small - 2.0;
                            ui.label(small(self.kicker, c.teal));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.title)
                                        .font(t.bold_in(ui.ctx(), t.text.heading))
                                        .color(c.bright),
                                )
                                .wrap(),
                            );
                            if let Some(a) = self.about {
                                ui.add(egui::Label::new(small(a, c.muted)).wrap());
                            }
                        });
                        // Pick one.
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = t.space.gap;
                            ui.label(
                                RichText::new("Pick one")
                                    .font(t.font(t.text.body))
                                    .color(c.soft),
                            );
                            for (k, o) in self.options.iter().enumerate() {
                                if let Some(a) = option_ui(ui, &t, self.id, k, o) {
                                    action = Some(a);
                                }
                            }
                        });
                        // It backs.
                        if !self.backs.is_empty() {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = t.space.small;
                                ui.label(
                                    RichText::new("It backs")
                                        .font(t.font(t.text.body))
                                        .color(c.soft),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(16.0, t.space.small);
                                    for (k, b) in self.backs.iter().enumerate() {
                                        let mut on = b.on;
                                        let r = ui.add_enabled(
                                            !b.fixed,
                                            egui::Checkbox::new(
                                                &mut on,
                                                RichText::new(b.label)
                                                    .font(t.font(t.text.body))
                                                    .color(c.fg),
                                            ),
                                        );
                                        if r.changed() {
                                            action = Some(SourceAction::Back(k, on));
                                        }
                                    }
                                });
                            });
                        }
                        // Will be recorded as.
                        if let Some(a) = record_ui(ui, &t, &self.record) {
                            action = Some(a);
                        }
                        if let Some(r) = self.refused {
                            crate::blocks::Refused::new(r)
                                .note(crate::words::NOTHING_CHANGED)
                                .show(ui);
                        }
                    });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = t.space.small;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        if ui
                            .add(Button::new(USE, ButtonKind::Primary).enabled(enabled))
                            .clicked()
                        {
                            action = Some(SourceAction::Use);
                        }
                        if hints && enabled {
                            ui.label(small("Enter", c.muted));
                        }
                        if ui.add(Button::new(CANCEL, ButtonKind::Secondary)).clicked() {
                            action = Some(SourceAction::Cancel);
                        }
                        if hints {
                            ui.label(small("Esc", c.muted));
                        }
                    });
                    if let Some(why) = self.why_not {
                        ui.add(egui::Label::new(small(why, c.muted)).wrap());
                    }
                });
                // Enter uses it where no field took the key; Esc cancels, while no popup is open.
                let ctx = ui.ctx().clone();
                let typing = ctx.memory(|m| m.focused().is_some());
                if action.is_none() && !egui::Popup::is_any_open(&ctx) {
                    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                        action = Some(SourceAction::Cancel);
                    } else if !typing
                        && self.why_not.is_none()
                        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                    {
                        action = Some(SourceAction::Use);
                    }
                }
            });
        action
    }
}

/// A round mark, filled where it is on.
fn dot(ui: &Ui, t: &Tokens, centre: egui::Pos2, on: bool) {
    let c = &t.colour;
    let p = ui.painter();
    p.circle_stroke(centre, 6.0, egui::Stroke::new(1.0, c.line_strong));
    if on {
        p.circle_filled(centre, 6.0, c.teal);
        p.circle_filled(centre, 2.5, c.sunken);
    }
}

/// One source as its card; what was done to it.
fn option_ui(
    ui: &mut Ui,
    t: &Tokens,
    id: Id,
    k: usize,
    o: &SourceOption<'_>,
) -> Option<SourceAction> {
    let c = &t.colour;
    let mut action = None;
    let frame = egui::Frame::new()
        .fill(if o.chosen { c.teal_wash } else { c.sunken })
        .corner_radius(t.radius.frame)
        .inner_margin(egui::Margin::same(10));
    let shown = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = t.space.small - 2.0;
        // The head: the mark, the title, who says so; a click on it chooses the source.
        let head = ui
            .horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::hover());
                dot(ui, t, r.center(), o.chosen);
                ui.add(
                    egui::Label::new(
                        RichText::new(o.title)
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    )
                    .wrap(),
                );
                if let Some(kind) = o.kind {
                    ui.add(Tag::source(kind).bare());
                }
            })
            .response
            .rect;
        let r = ui.interact(head, id.with(("option", k)), Sense::click());
        let words = option_label(o.title);
        r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, o.chosen, &words));
        let r = match o.says {
            Some(s) => r.on_hover_text(s),
            None => r,
        };
        if r.clicked() && !o.chosen {
            action = Some(SourceAction::Chose(k));
        }
        let indent = 26.0;
        if let Some(line) = o.line {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.add(
                    egui::Label::new(RichText::new(line).font(t.font(t.text.code)).color(c.soft))
                        .wrap(),
                );
            });
        }
        if !o.chosen {
            return;
        }
        for (g, level) in o.levels.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = t.space.tight + 2.0;
                    if let Some(l) = level.label {
                        ui.label(RichText::new(l).font(t.font(t.text.small)).color(c.muted));
                    }
                    if let Some(n) = level.none {
                        ui.add(
                            egui::Label::new(
                                RichText::new(n).font(t.font(t.text.small)).color(c.muted),
                            )
                            .wrap(),
                        );
                    }
                    for (j, row) in level.rows.iter().enumerate() {
                        if row_ui(ui, t, id.with(("row", k, g, j)), row) {
                            action = Some(SourceAction::Row(k, g, j));
                        }
                    }
                    if let Some(f) = level.field {
                        let out = Field::new(id.with(("field", f.key)), f.label, f.value)
                            .label_width(64.0)
                            .width(160.0)
                            .show(ui);
                        if let Some(FieldAction::Edited(text) | FieldAction::Submitted(text)) =
                            out.action
                        {
                            action = Some(SourceAction::Edited(f.key.to_string(), text));
                        }
                    }
                    if let Some(q) = level.quote {
                        quote(ui, t, q);
                    }
                    if let Some(r) = level.refusal {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("× {r}"))
                                    .font(t.font(t.text.small))
                                    .color(c.red),
                            )
                            .wrap(),
                        );
                    }
                });
            });
        }
    });
    let border = if o.chosen { c.teal_line } else { c.line };
    crate::atoms::border(
        ui.painter(),
        shown.response.rect,
        t.radius.frame,
        border,
        Line::Solid,
    );
    action
}

/// An answer: its mark, its words, its note muted; whether it was clicked.
fn row_ui(ui: &mut Ui, t: &Tokens, id: Id, row: &SourceRowItem<'_>) -> bool {
    let c = &t.colour;
    let r = ui
        .horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 16.0), Sense::hover());
            dot(ui, t, r.center(), row.on);
            ui.label(
                RichText::new(row.text)
                    .font(t.font(t.text.body))
                    .color(c.fg),
            );
            if let Some(n) = row.note {
                ui.label(RichText::new(n).font(t.font(t.text.small)).color(c.muted));
            }
        })
        .response
        .rect;
    let r = ui.interact(r, id, Sense::click());
    let words = match row.note {
        Some(n) => format!("{} {n}", row.text),
        None => row.text.to_string(),
    };
    r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, row.on, &words));
    let r = match row.hover {
        Some(h) => r.on_hover_text(h),
        None => r,
    };
    r.clicked() && !row.on
}

/// A line the source cites, as the source has it.
fn quote(ui: &mut Ui, t: &Tokens, text: &str) {
    egui::Frame::new()
        .fill(t.colour.bg)
        .corner_radius(t.radius.control)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(t.font(t.text.code))
                        .color(t.colour.soft),
                )
                .wrap(),
            );
        });
}

/// "Will be recorded as", in its sunken box; what was done in it.
fn record_ui(ui: &mut Ui, t: &Tokens, r: &Record<'_>) -> Option<SourceAction> {
    let c = &t.colour;
    let mut action = None;
    egui::Frame::new()
        .fill(c.sunken)
        .corner_radius(t.radius.frame)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.tight + 2.0;
            let small = |text: &str, colour| {
                egui::Label::new(
                    RichText::new(text.to_string())
                        .font(t.font(t.text.small))
                        .color(colour),
                )
                .wrap()
            };
            ui.add(small("Will be recorded as", c.muted));
            match (r.refused, r.text, r.unchecked) {
                (Some(why), _, _) => {
                    ui.add(small(&format!("× {why}"), c.red));
                }
                (None, Some(text), _) => {
                    ui.add(small(text, c.fg));
                }
                (None, None, Some(why)) => {
                    ui.add(small(why, c.muted));
                }
                (None, None, None) => {
                    ui.add(small("nothing yet: pick a source above", c.muted));
                }
            }
            if let Some(q) = r.quote.filter(|_| r.refused.is_none()) {
                quote(ui, t, q);
            }
            if let Some(line) = r.line.filter(|_| r.refused.is_none()) {
                let words = if r.line_shown { HIDE_LINE } else { SHOW_LINE };
                let l = ui.add(
                    egui::Label::new(
                        RichText::new(words)
                            .font(t.font(t.text.small))
                            .color(c.teal)
                            .underline(),
                    )
                    .sense(Sense::click()),
                );
                l.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, words));
                if l.clicked() {
                    action = Some(SourceAction::ShowLine);
                }
                if r.line_shown {
                    quote(ui, t, line);
                }
            }
        });
    action
}
