//! EditPanel (docs/ui/redesign.md 5.4, boards `Local`, `Global`, `Split`, ATL-55.7): the panel
//! that names or types something of the code, drawn in the floating panel. Its title and
//! the destination's badge; a sentence of what it is; the form, field by field, each refusal under
//! the field that caused it with its fixes; the proposal, quick picks, a choice of what it is; the
//! source as one line; Apply (Enter) and Cancel (Esc), and how many lines of the code would change
//! (the code itself is the preview). It takes plain data and returns what the person did; it
//! applies nothing, and the text typed lives in egui's memory under the caller's id.

use egui::{Id, RichText, Sense, Ui};

use crate::atoms::{Badge, Button, ButtonKind, Field, FieldAction, Refusal, Tag};
use crate::theme::{Destination, Line, SourceKind, Tokens};

/// A field of the form: what keys it (its action's and its text's), its label and value, its
/// refusal, whether it is the one the panel is about, a note after it, a short width, and a
/// warning under it that refuses nothing ("This name does not hash to the NID.").
#[derive(Clone, Copy, Debug)]
pub struct PanelField<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub value: &'a str,
    pub refusal: Option<Refusal<'a>>,
    pub current: bool,
    pub note: Option<&'a str>,
    pub width: Option<f32>,
    pub warning: Option<(&'a str, &'a str)>,
    /// The name its input is found by, where it says more than its label.
    pub accessible: Option<&'a str>,
}

impl<'a> PanelField<'a> {
    pub fn new(key: &'a str, label: &'a str, value: &'a str) -> PanelField<'a> {
        PanelField {
            key,
            label,
            value,
            refusal: None,
            current: false,
            note: None,
            width: None,
            warning: None,
            accessible: None,
        }
    }

    pub fn accessible(mut self, name: &'a str) -> PanelField<'a> {
        self.accessible = Some(name);
        self
    }

    pub fn refusal(mut self, refusal: Option<Refusal<'a>>) -> PanelField<'a> {
        self.refusal = refusal;
        self
    }

    pub fn current(mut self, current: bool) -> PanelField<'a> {
        self.current = current;
        self
    }

    pub fn note(mut self, note: &'a str) -> PanelField<'a> {
        self.note = Some(note);
        self
    }

    pub fn width(mut self, width: f32) -> PanelField<'a> {
        self.width = Some(width);
        self
    }

    pub fn warning(mut self, warning: Option<(&'a str, &'a str)>) -> PanelField<'a> {
        self.warning = warning;
        self
    }
}

/// One part of the panel's form, in the order drawn.
#[derive(Clone, Debug)]
pub enum PanelPart<'a> {
    Field(PanelField<'a>),
    /// What is proposed and why, on green, under the fields' labels.
    Proposal {
        name: &'a str,
        why: &'a str,
    },
    /// A name offered with why, on green, taken with its own button (`Take <name>`), keyed.
    Offer {
        key: &'a str,
        name: &'a str,
        why: &'a str,
    },
    /// Quick picks under the fields' labels, the one chosen in teal; `more` a dashed last pick
    /// ("a structure…").
    Picks {
        key: &'a str,
        options: Vec<&'a str>,
        chosen: Option<usize>,
        more: Option<&'a str>,
    },
    /// A question with its answers as radio buttons ("What is it?"); an answer not to be chosen
    /// says why on hover.
    Choice {
        key: &'a str,
        title: &'a str,
        options: Vec<(&'a str, Option<&'a str>)>,
        chosen: usize,
    },
    /// Answers as rows, each a title and a note ("TinyPair 16 bytes, 2 fields"), the chosen one
    /// in teal; `more` a dashed last row.
    Options {
        key: &'a str,
        title: &'a str,
        options: Vec<(&'a str, &'a str)>,
        chosen: Option<usize>,
        more: Option<&'a str>,
    },
    /// "measured" in amber and what was measured.
    Measured(&'a str),
    /// A sentence, soft.
    Text(&'a str),
    /// A link, teal and underlined.
    Link {
        key: &'a str,
        text: &'a str,
    },
    /// A sub-card of its own fields: "Value 1, written at 0xd59 …", a tag on its right ("type
    /// proposed"), its fields side by side.
    Group {
        title: &'a str,
        tag: Option<&'a str>,
        text: &'a str,
        fields: Vec<PanelField<'a>>,
        marked: bool,
    },
    /// Something made in place, in a dashed teal box: its title, its fields, a sentence and the
    /// button that makes it ("RngPseudo does not exist yet … Make it and use it").
    New {
        key: &'a str,
        title: &'a str,
        fields: Vec<PanelField<'a>>,
        text: &'a str,
        button: &'a str,
    },
    /// A refusal of the panel's that names no field, with what it leaves as it was.
    Refused(&'a str),
    /// Values and what each is named, in a sunken box (board `Family`: what a header names of
    /// what callers pass); a value with no name says so, amber.
    Table {
        rows: Vec<(&'a str, &'a str, bool)>,
    },
    /// Lines of a difference, under a title (board `Family`: "libSceTiny.h gets").
    Diff {
        title: &'a str,
        lines: Vec<(crate::atoms::Mark, &'a str)>,
    },
    /// ATL-85: the source of one part of the panel (a row's value), drawn as the panel's own
    /// source line is, under its `label`: its link keyed `key` ([`PanelAction::Link`]), its
    /// refusal under it.
    Source {
        key: &'a str,
        label: &'a str,
        row: SourceRow<'a>,
        refusal: Option<&'a str>,
    },
}

/// The source the panel writes, as one line: its kind's tag, what it says and "change"; or, where
/// none is given and one is required, "required" and the way to say one.
#[derive(Clone, Copy, Debug)]
pub struct SourceRow<'a> {
    pub kind: Option<SourceKind>,
    pub text: &'a str,
    pub required: bool,
    /// The source form is open under it: its link says so.
    pub open: bool,
}

/// What the person did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelAction {
    /// The text of the field keyed `key` changed.
    Edited(String, String),
    /// A refusal's fix chosen, of the field keyed `key`.
    Fix(String, usize),
    /// A quick pick, a choice's answer or an option chosen, of the part keyed `key`.
    Picked(String, usize),
    /// The dashed last pick or option of the part keyed `key`.
    More(String),
    /// The link or the button keyed `key`.
    Link(String),
    /// "change" (or "keep this line") on the source.
    ChangeSource,
    Apply,
    Cancel,
}

/// The words of the source row's link.
pub const CHANGE: &str = "change";
pub const KEEP: &str = "keep this line";
/// What the source row says where a source is required and none is given.
pub const SAY_HOW: &str = "say how you know";
/// ATL-85: the words of a row's source line's link: its source given, or changed.
pub const ROW_SAY_HOW: &str = "give its source";
pub const ROW_CHANGE: &str = "change its source";

pub struct EditPanel<'a> {
    id: Id,
    title: &'a str,
    destination: Destination,
    badge: Option<&'a str>,
    about: Option<&'a str>,
    parts: Vec<PanelPart<'a>>,
    source: Option<SourceRow<'a>>,
    apply: &'a str,
    why_not: Option<&'a str>,
    changed: Option<&'a str>,
    side: Option<(&'a str, &'a str)>,
}

impl<'a> EditPanel<'a> {
    /// A panel keyed by `id` (derived from what it edits), titled `title`, whose names go to
    /// `destination`.
    pub fn new(id: Id, title: &'a str, destination: Destination) -> EditPanel<'a> {
        EditPanel {
            id,
            title,
            destination,
            badge: None,
            about: None,
            parts: Vec::new(),
            source: None,
            apply: "Apply",
            why_not: None,
            changed: None,
            side: None,
        }
    }

    /// The badge in longer words than the destination's own.
    pub fn badge(mut self, words: &'a str) -> EditPanel<'a> {
        self.badge = Some(words);
        self
    }

    pub fn about(mut self, about: Option<&'a str>) -> EditPanel<'a> {
        self.about = about.filter(|a| !a.is_empty());
        self
    }

    pub fn parts(mut self, parts: Vec<PanelPart<'a>>) -> EditPanel<'a> {
        self.parts = parts;
        self
    }

    pub fn source(mut self, source: Option<SourceRow<'a>>) -> EditPanel<'a> {
        self.source = source;
        self
    }

    /// The primary button's words ("Apply the split"), and why it cannot be pressed now.
    pub fn apply(mut self, label: &'a str, why_not: Option<&'a str>) -> EditPanel<'a> {
        self.apply = label;
        self.why_not = why_not;
        self
    }

    /// How many lines of the code Apply would change, in words ("3 lines change").
    pub fn changed(mut self, words: Option<&'a str>) -> EditPanel<'a> {
        self.changed = words;
        self
    }

    /// A link at the buttons' right ("name all 3 at once"), keyed.
    pub fn side(mut self, key: &'a str, text: &'a str) -> EditPanel<'a> {
        self.side = Some((key, text));
        self
    }

    /// The panel, with nothing under its source line.
    pub fn show(self, ui: &mut Ui) -> Option<PanelAction> {
        self.show_with(ui, |_| {})
    }

    /// The panel, `under_source` drawn under its source line (the one source form, once
    /// "change" opened it); what the person did.
    pub fn show_with(
        mut self,
        ui: &mut Ui,
        under_source: impl FnOnce(&mut Ui),
    ) -> Option<PanelAction> {
        let t = Tokens::of(ui.ctx());
        if let Some(s) = self.source.filter(|s| s.required && s.kind.is_none()) {
            self.why_not = self
                .why_not
                .or(Some(if s.text.is_empty() { SAY_HOW } else { s.text }));
        }
        let c = &t.colour;
        let mut action = None;
        egui::Frame::new()
            .fill(c.bg)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.card_gap;
                let small = |text: &str, colour| {
                    RichText::new(text.to_string())
                        .font(t.font(t.text.small))
                        .color(colour)
                };
                // The title and the badge, the badge on the next line where both do not fit.
                let words = self.badge.unwrap_or(self.destination.words());
                let bold = t.bold_in(ui.ctx(), t.text.body);
                let title_w = ui.ctx().fonts_mut(|f| {
                    f.layout_no_wrap(self.title.to_string(), bold, c.bright)
                        .size()
                        .x
                });
                let badge_w = ui.ctx().fonts_mut(|f| {
                    f.layout_no_wrap(words.to_string(), t.font(t.text.small), c.fg)
                        .size()
                        .x
                }) + 2.0 * t.space.tag.x
                    + 2.0;
                let title = RichText::new(self.title)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright);
                if title_w + t.space.gap + badge_w <= ui.available_width() {
                    ui.horizontal(|ui| {
                        ui.label(title);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(Badge::new(self.destination).words(words));
                        });
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = t.space.small;
                        ui.add(egui::Label::new(title).wrap());
                        ui.add(Badge::new(self.destination).words(words));
                    });
                }
                if let Some(a) = self.about {
                    ui.add(egui::Label::new(small(a, c.soft)).wrap());
                }
                // The labels' column: the widest label of the panel's fields, at least the
                // tokens' (board `Global`: "structure", "this field").
                let label = self
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        PanelPart::Field(f) => Some(f.label),
                        _ => None,
                    })
                    .map(|l| {
                        ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap(l.to_string(), t.font(t.text.body), c.muted)
                                .size()
                                .x
                        })
                    })
                    .fold(t.space.label, f32::max)
                    .ceil();
                let indent = label + t.space.gap;
                let mut after_field = false;
                for part in &self.parts {
                    // A proposal or picks under a field are set under its input; anywhere else
                    // they take the panel's width.
                    let under = after_field;
                    after_field = matches!(
                        part,
                        PanelPart::Field(_)
                            | PanelPart::Proposal { .. }
                            | PanelPart::Offer { .. }
                            | PanelPart::Picks { .. }
                    ) && (after_field || matches!(part, PanelPart::Field(_)));
                    let indent = if under { indent } else { 0.0 };
                    if let Some(a) = part_ui(ui, &t, self.id, part, indent, label) {
                        action = Some(a);
                    }
                }
                if let Some(s) = self.source {
                    if source_line(ui, &t, "Source", &s, (SAY_HOW, CHANGE)) {
                        action = Some(PanelAction::ChangeSource);
                    }
                }
                under_source(ui);
                let enabled = self.why_not.is_none();
                let right_w = [self.changed, self.side.map(|(_, t)| t)]
                    .into_iter()
                    .flatten()
                    .map(|w| {
                        ui.ctx().fonts_mut(|f| {
                            f.layout_no_wrap(w.to_string(), t.font(t.text.small), c.soft)
                                .size()
                                .x
                        }) + t.space.gap
                    })
                    .sum::<f32>();
                let mut room = 0.0;
                let right = |ui: &mut Ui, action: &mut Option<PanelAction>| {
                    if let Some(words) = self.changed {
                        ui.label(small(words, c.soft));
                    }
                    if let Some((key, text)) = self.side {
                        if link(ui, &t, text) {
                            *action = Some(PanelAction::Link(key.to_string()));
                        }
                    }
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    let apply =
                        ui.add(Button::new(self.apply, ButtonKind::Primary).enabled(enabled));
                    if apply.clicked() {
                        action = Some(PanelAction::Apply);
                    }
                    match self.why_not {
                        Some(why) => {
                            ui.label(small(why, c.soft));
                        }
                        None => {
                            ui.label(small("Enter", c.muted));
                        }
                    }
                    if ui
                        .add(Button::new("Cancel", ButtonKind::Secondary))
                        .clicked()
                    {
                        action = Some(PanelAction::Cancel);
                    }
                    if enabled {
                        ui.label(small("Esc", c.muted));
                    }
                    room = ui.available_width();
                    if right_w > 0.0 && room >= right_w {
                        let h = t.space.control;
                        ui.allocate_ui_with_layout(
                            egui::vec2(room, h),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| right(ui, &mut action),
                        );
                    }
                });
                // What would change, under the buttons where they leave no room for it.
                if right_w > 0.0 && room < right_w {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        right(ui, &mut action);
                    });
                }
            });
        // Esc cancels, while no popup is open; Enter applies where no field took it.
        let ctx = ui.ctx().clone();
        if action.is_none()
            && !egui::Popup::is_any_open(&ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            action = Some(PanelAction::Cancel);
        }
        action
    }
}

/// A link's words, teal and underlined; whether clicked.
fn link(ui: &mut Ui, t: &Tokens, text: &str) -> bool {
    let r = ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(t.font(t.text.small))
                .color(t.colour.teal)
                .underline(),
        )
        .sense(Sense::click()),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    r.clicked()
}

/// A source line: `label`, then its kind's tag, what it says and the link that changes it; or,
/// where none is given and one is required, "required" and the way to say one. `links` are the
/// link's words (say one, change it); whether the link was clicked.
pub(crate) fn source_line(
    ui: &mut Ui,
    t: &Tokens,
    label: &str,
    s: &SourceRow<'_>,
    (say, change): (&str, &str),
) -> bool {
    let c = &t.colour;
    let small = |text: &str, colour| {
        RichText::new(text.to_string())
            .font(t.font(t.text.small))
            .color(colour)
    };
    let mut clicked = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.gap;
        ui.label(small(label, c.muted));
        if s.required && s.kind.is_none() {
            ui.label(small("required", c.amber));
            if !s.text.is_empty() {
                ui.add(egui::Label::new(small(s.text, c.soft)).wrap());
            }
            clicked = link(
                ui,
                t,
                if s.text.is_empty() {
                    say
                } else {
                    "Add a source"
                },
            );
        } else {
            if let Some(k) = s.kind {
                ui.add(Tag::source(k));
            }
            ui.add(egui::Label::new(small(s.text, c.soft)).wrap());
            clicked = link(ui, t, if s.open { KEEP } else { change });
        }
    });
    clicked
}

/// A field of the panel, under the panel's id and its key; what was done to it.
fn field_ui(
    ui: &mut Ui,
    t: &Tokens,
    id: Id,
    f: &PanelField<'_>,
    label_width: f32,
) -> Option<PanelAction> {
    let mut field = Field::new(id.with(f.key), f.label, f.value)
        .refusal(f.refusal)
        .current(f.current)
        .accessible(f.accessible)
        .label_width(label_width);
    if let Some(n) = f.note {
        field = field.note(n);
    }
    if let Some(w) = f.width {
        field = field.width(w);
    }
    let out = field.show(ui);
    if let Some((title, text)) = f.warning {
        ui.horizontal(|ui| {
            ui.add_space(label_width + t.space.gap);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.tight;
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .font(t.font(t.text.small))
                            .color(t.colour.amber),
                    )
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(t.font(t.text.small))
                            .color(t.colour.fg),
                    )
                    .wrap(),
                );
            });
        });
    }
    match out.action? {
        FieldAction::Edited(text) => Some(PanelAction::Edited(f.key.to_string(), text)),
        FieldAction::Submitted(_) => Some(PanelAction::Apply),
        FieldAction::Fix(k) => Some(PanelAction::Fix(f.key.to_string(), k)),
    }
}

/// A small chip: a quick pick, chosen in teal; dashed for the last, "more" one.
fn chip(ui: &mut Ui, t: &Tokens, text: &str, chosen: bool, dashed: bool) -> bool {
    let c = &t.colour;
    let pad = egui::vec2(t.space.gap, t.space.tight);
    // Never wider than its row: a long name is cut, its whole words its accessible name.
    let most = (ui.max_rect().width() - 2.0 * pad.x - 2.0).max(16.0);
    let galley = egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        most,
        t.font(t.text.small),
    );
    let (rect, r) = ui.allocate_exact_size(
        galley.size() + 2.0 * pad + egui::vec2(2.0, 2.0),
        Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let (fill, border, colour) = if chosen {
            (c.teal_fill, c.teal_line, c.teal)
        } else if dashed {
            (egui::Color32::TRANSPARENT, c.line_strong, c.fg)
        } else {
            (egui::Color32::TRANSPARENT, c.line, c.fg)
        };
        let fill = if r.hovered() && !chosen {
            c.raised
        } else {
            fill
        };
        ui.painter()
            .rect_filled(rect, f32::from(t.radius.control), fill);
        crate::atoms::border(
            ui.painter(),
            rect,
            t.radius.control,
            border,
            if dashed { Line::Dashed } else { Line::Solid },
        );
        ui.painter()
            .galley(rect.min + pad + egui::vec2(1.0, 1.0), galley, colour);
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, chosen, text));
    r.clicked()
}

fn part_ui(
    ui: &mut Ui,
    t: &Tokens,
    id: Id,
    part: &PanelPart<'_>,
    indent: f32,
    label: f32,
) -> Option<PanelAction> {
    let c = &t.colour;
    let small = |text: &str, colour| {
        RichText::new(text.to_string())
            .font(t.font(t.text.small))
            .color(colour)
    };
    let indented = |ui: &mut Ui, body: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal_top(|ui| {
            ui.add_space(indent);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.small;
                body(ui)
            });
        });
    };
    let mut action = None;
    match part {
        PanelPart::Field(f) => action = field_ui(ui, t, id, f, label),
        PanelPart::Proposal { name, why } => indented(ui, &mut |ui| {
            egui::Frame::new()
                .fill(c.green_fill)
                .corner_radius(f32::from(t.radius.control))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut job = egui::text::LayoutJob::default();
                    let fmt = |colour| egui::TextFormat {
                        font_id: t.font(t.text.small),
                        color: colour,
                        ..Default::default()
                    };
                    job.append(&format!("{name} proposed"), 0.0, fmt(c.green));
                    job.append(&format!(" {why}"), 0.0, fmt(c.soft));
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                });
        }),
        PanelPart::Offer { key, name, why } => indented(ui, &mut |ui| {
            egui::Frame::new()
                .fill(c.green_fill)
                .corner_radius(f32::from(t.radius.control))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.small;
                    let take = format!("Take {name}");
                    if ui
                        .add(Button::new(&take, ButtonKind::Proposal).small())
                        .clicked()
                    {
                        action = Some(PanelAction::Link(key.to_string()));
                    }
                    ui.add(egui::Label::new(small(why, c.soft)).wrap());
                });
        }),
        PanelPart::Picks {
            key,
            options,
            chosen,
            more,
        } => indented(ui, &mut |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for (k, o) in options.iter().enumerate() {
                    if chip(ui, t, o, *chosen == Some(k), false) {
                        action = Some(PanelAction::Picked(key.to_string(), k));
                    }
                }
                if let Some(m) = more {
                    if chip(ui, t, m, false, true) {
                        action = Some(PanelAction::More(key.to_string()));
                    }
                }
            });
        }),
        PanelPart::Choice {
            key,
            title,
            options,
            chosen,
        } => {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.tight;
                ui.spacing_mut().interact_size.y = t.text.body * 1.5;
                ui.label(small(title, c.muted));
                for (k, (o, why)) in options.iter().enumerate() {
                    ui.add_enabled_ui(why.is_none(), |ui| {
                        let mut text = RichText::new(*o).font(t.font(t.text.body)).color(c.bright);
                        if why.is_some() {
                            text = text.color(c.muted);
                        }
                        let r = ui.radio(*chosen == k, text);
                        let r = match why {
                            Some(w) => r.on_disabled_hover_text(*w),
                            None => r,
                        };
                        if r.clicked() {
                            action = Some(PanelAction::Picked(key.to_string(), k));
                        }
                    });
                }
            });
        }
        PanelPart::Options {
            key,
            title,
            options,
            chosen,
            more,
        } => {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.small;
                ui.label(small(title, c.muted));
                let row = |ui: &mut Ui, title: &str, note: &str, on: bool, dashed: bool| {
                    let border = if on { c.teal } else { c.line_strong };
                    let fill = if on {
                        c.teal_fill
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let inner = egui::Frame::new()
                        .fill(fill)
                        .corner_radius(f32::from(t.radius.control))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = t.space.gap;
                                ui.label(
                                    RichText::new(title)
                                        .font(t.bold_in(ui.ctx(), t.text.body))
                                        .color(c.bright),
                                );
                                if !note.is_empty() {
                                    ui.label(small(note, c.soft));
                                }
                            });
                        });
                    let rect = inner.response.rect;
                    crate::atoms::border(
                        ui.painter(),
                        rect,
                        t.radius.control,
                        border,
                        if dashed || on {
                            Line::Dashed
                        } else {
                            Line::Solid
                        },
                    );
                    // Keyed by the part too: two parts may offer the same title (ATL-85: the
                    // evidence proposed under each row).
                    let r = ui.interact(rect, id.with((key, title)), Sense::click());
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, title)
                    });
                    r.clicked()
                };
                for (k, (o, note)) in options.iter().enumerate() {
                    if row(ui, o, note, *chosen == Some(k), false) {
                        action = Some(PanelAction::Picked(key.to_string(), k));
                    }
                }
                if let Some(m) = more {
                    if row(ui, m, "", false, true) {
                        action = Some(PanelAction::More(key.to_string()));
                    }
                }
            });
        }
        PanelPart::Measured(text) => {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                ui.add(Tag::source(SourceKind::Measured).bare());
                ui.add(egui::Label::new(small(text, c.fg)).wrap());
            });
        }
        PanelPart::Text(text) => {
            ui.add(egui::Label::new(small(text, c.soft)).wrap());
        }
        PanelPart::Link { key, text } => {
            if link(ui, t, text) {
                action = Some(PanelAction::Link(key.to_string()));
            }
        }
        PanelPart::Refused(text) => {
            ui.add(egui::Label::new(small(text, c.red_soft)).wrap());
        }
        PanelPart::Source {
            key,
            label,
            row,
            refusal,
        } => {
            if source_line(ui, t, label, row, (ROW_SAY_HOW, ROW_CHANGE)) {
                action = Some(PanelAction::Link(key.to_string()));
            }
            if let Some(r) = refusal {
                ui.add(egui::Label::new(small(r, c.red_soft)).wrap());
            }
        }
        PanelPart::Table { rows } => {
            egui::Frame::new()
                .fill(c.sunken)
                .corner_radius(f32::from(t.radius.frame))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.tight;
                    for (value, name, named) in rows {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(40.0, t.text.code + 4.0),
                                Sense::hover(),
                            );
                            ui.painter().text(
                                r.left_center(),
                                egui::Align2::LEFT_CENTER,
                                *value,
                                t.font(t.text.code),
                                c.purple,
                            );
                            ui.label(
                                RichText::new(*name)
                                    .font(t.font(t.text.code))
                                    .color(if *named { c.bright } else { c.amber }),
                            );
                        });
                    }
                });
        }
        PanelPart::Diff { title, lines } => {
            egui::Frame::new()
                .fill(c.sunken)
                .corner_radius(f32::from(t.radius.frame))
                .inner_margin(egui::Margin::symmetric(0, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(small(title, c.muted));
                    });
                    for (mark, text) in lines {
                        ui.add(crate::atoms::DiffLine::new(*mark, text));
                    }
                });
        }
        PanelPart::Group {
            title,
            tag,
            text,
            fields,
            marked,
        } => {
            let border = if *marked { c.amber_line } else { c.line };
            egui::Frame::new()
                .fill(c.sunken)
                .stroke(egui::Stroke::new(1.0, border))
                .corner_radius(f32::from(t.radius.frame))
                .inner_margin(egui::Margin::same(9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.small;
                    let bold = t.bold_in(ui.ctx(), t.text.body);
                    let need = ui.ctx().fonts_mut(|f| {
                        let a = f
                            .layout_no_wrap(title.to_string(), bold.clone(), c.bright)
                            .size()
                            .x;
                        let b = tag.map_or(0.0, |g| {
                            f.layout_no_wrap(g.to_string(), t.font(t.text.small), c.green)
                                .size()
                                .x
                        });
                        a + b + t.space.gap
                    });
                    let heading = RichText::new(*title).font(bold).color(c.bright);
                    if need <= ui.available_width() {
                        ui.horizontal(|ui| {
                            ui.label(heading);
                            if let Some(tag) = tag {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(small(tag, c.green));
                                    },
                                );
                            }
                        });
                    } else {
                        ui.add(egui::Label::new(heading).wrap());
                        if let Some(tag) = tag {
                            ui.label(small(tag, c.green));
                        }
                    }
                    if !text.is_empty() {
                        ui.add(egui::Label::new(small(text, c.fg)).wrap());
                    }
                    let n = fields.len() as f32;
                    let gap = t.space.gap;
                    let each = (ui.available_width() - gap * (n - 1.0)) / n.max(1.0);
                    // Side by side where each has room for a name, else one under the other.
                    if !fields.is_empty() && each < 150.0 {
                        let label = fields
                            .iter()
                            .map(|f| {
                                ui.ctx().fonts_mut(|x| {
                                    x.layout_no_wrap(f.label.into(), t.font(t.text.body), c.muted)
                                        .size()
                                        .x
                                })
                            })
                            .fold(0.0, f32::max);
                        for f in fields {
                            if let Some(a) = field_ui(ui, t, id, f, label) {
                                action = Some(a);
                            }
                        }
                    } else if !fields.is_empty() {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for f in fields {
                                ui.allocate_ui(egui::vec2(each, 0.0), |ui| {
                                    ui.set_width(each);
                                    let label = ui.ctx().fonts_mut(|x| {
                                        x.layout_no_wrap(
                                            f.label.into(),
                                            t.font(t.text.body),
                                            c.muted,
                                        )
                                        .size()
                                        .x
                                    });
                                    if let Some(a) = field_ui(ui, t, id, f, label) {
                                        action = Some(a);
                                    }
                                });
                            }
                        });
                    }
                });
        }
        PanelPart::New {
            key,
            title,
            fields,
            text,
            button,
        } => indented(ui, &mut |ui| {
            let inner = egui::Frame::new()
                .fill(c.teal_wash)
                .corner_radius(f32::from(t.radius.frame))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.gap;
                    ui.label(small(title, c.teal));
                    for f in fields {
                        let label = ui.ctx().fonts_mut(|x| {
                            x.layout_no_wrap(f.label.into(), t.font(t.text.body), c.muted)
                                .size()
                                .x
                        });
                        if let Some(a) = field_ui(ui, t, id, f, label) {
                            action = Some(a);
                        }
                    }
                    if !text.is_empty() {
                        ui.add(egui::Label::new(small(text, c.soft)).wrap());
                    }
                    if ui
                        .add(Button::new(button, ButtonKind::Proposal).small())
                        .clicked()
                    {
                        action = Some(PanelAction::Link(key.to_string()));
                    }
                });
            crate::atoms::border(
                ui.painter(),
                inner.response.rect,
                t.radius.frame,
                c.teal,
                Line::Dashed,
            );
        }),
    }
    action
}
