//! InfoCard (boards `Project`, `Header`, `Review`; ATL-55.10): one card that says where something
//! stands and the one thing to do about it. A head line (what the card is, and its state on the
//! right), a title, then its parts: sentences, a sunken box of labelled lines ("the header says",
//! "you entered"), a numbered list of ways on, a link to the precise words; and its one button,
//! with the key that presses it beside it. Pick up where you left off, This declaration, the
//! verdict, why it fails and nothing to fix are each one. It takes plain data and returns what
//! was pressed.

use egui::{RichText, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind, KeyHint};
use crate::theme::{Ink, Tokens};

/// What a card is filled with, as its border says how it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CardLook {
    /// Teal, over the card's wash: the next thing to do.
    Next,
    /// Amber, over the wash: what is not settled yet.
    Partial,
    /// Green: it passes.
    Good,
    /// Red: it fails.
    Bad,
    /// A thin line on the page: said, nothing to do.
    Plain,
    /// Amber on its wash: something is missing, and what to do about it (board `States`: this
    /// function cannot be shown, ATL-55.11).
    Warn,
}

/// A part of the card, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardPart<'a> {
    /// A sentence, in its ink.
    Text(&'a str, Ink),
    /// A small sentence (a note).
    Small(&'a str, Ink),
    /// A sunken box of lines, each under its small label, set as code.
    Pairs(Vec<(&'a str, &'a str)>),
    /// A numbered list of ways on under its introduction.
    Numbered(&'a str, Vec<&'a str>),
    /// A link to the precise words.
    Link(&'a str),
}

/// What was pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CardOutput {
    pub primary: bool,
    /// The second button, beside the first (ATL-55.11, board `States`).
    pub secondary: bool,
    /// The link under the buttons pressed (board `States`: show the tool's own message).
    pub after: bool,
    /// The link of this index among the card's links.
    pub link: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct InfoCard<'a> {
    look: CardLook,
    head: Option<(&'a str, Ink)>,
    state: Option<(&'a str, Ink)>,
    title: Option<&'a str>,
    big: bool,
    parts: Vec<CardPart<'a>>,
    primary: Option<(&'a str, ButtonKind)>,
    secondary: Option<&'a str>,
    after: Option<&'a str>,
    after_text: Option<&'a str>,
    hint: Option<&'a str>,
    beside: bool,
    label: Option<&'a str>,
}

impl<'a> InfoCard<'a> {
    pub fn new(look: CardLook) -> InfoCard<'a> {
        InfoCard {
            look,
            head: None,
            state: None,
            title: None,
            big: false,
            parts: Vec::new(),
            primary: None,
            secondary: None,
            after: None,
            after_text: None,
            hint: None,
            beside: false,
            label: None,
        }
    }

    /// What the card is (`This declaration`, `Verdict`), small, in its ink.
    pub fn head(mut self, head: &'a str, ink: Ink) -> InfoCard<'a> {
        self.head = Some((head, ink));
        self
    }

    /// Where it stands, on the head line's right (`partial`, `3 of 5 pass`).
    pub fn state(mut self, state: &'a str, ink: Ink) -> InfoCard<'a> {
        self.state = Some((state, ink));
        self
    }

    /// Its title; `big` for a screen's first card (19 points, else 17).
    pub fn title(mut self, title: &'a str, big: bool) -> InfoCard<'a> {
        self.title = Some(title);
        self.big = big;
        self
    }

    pub fn part(mut self, part: CardPart<'a>) -> InfoCard<'a> {
        self.parts.push(part);
        self
    }

    /// Its one button, of `kind`, with the words of the key or the note beside it.
    pub fn primary(
        mut self,
        label: &'a str,
        kind: ButtonKind,
        hint: Option<&'a str>,
    ) -> InfoCard<'a> {
        self.primary = Some((label, kind));
        self.hint = hint;
        self
    }

    /// A link under the buttons, and the words it shows under itself once open (board `States`:
    /// the tool's own message).
    pub fn after(mut self, link: &'a str, text: Option<&'a str>) -> InfoCard<'a> {
        self.after = Some(link);
        self.after_text = text;
        self
    }

    /// A second button beside the first, outlined (board `States`: Start a new one).
    pub fn secondary(mut self, label: &'a str) -> InfoCard<'a> {
        self.secondary = Some(label);
        self
    }

    /// The button on the right of the title and the parts, not under them (board `Project`'s
    /// Pick up where you left off).
    pub fn beside(mut self) -> InfoCard<'a> {
        self.beside = true;
        self
    }

    /// The name the card is found by.
    pub fn label(mut self, label: &'a str) -> InfoCard<'a> {
        self.label = Some(label);
        self
    }

    pub fn show(self, ui: &mut Ui) -> CardOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let (border, fill) = match self.look {
            CardLook::Next => (c.teal_line, c.teal_wash),
            CardLook::Partial => (c.amber_line, c.teal_wash),
            CardLook::Good => (c.green_line, c.green_fill),
            CardLook::Bad => (c.red_line, c.red_fill),
            CardLook::Plain => (c.line, c.raised),
            CardLook::Warn => (c.amber_line, c.amber_fill),
        };
        let mut out = CardOutput::default();
        let r = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.beside {
                    let size = self
                        .primary
                        .map_or(egui::Vec2::ZERO, |(l, k)| Button::new(l, k).size(ui));
                    let hint_w = self.hint.map_or(0.0, |_| 60.0);
                    let room =
                        (ui.available_width() - size.x - hint_w - 2.0 * t.space.section).max(120.0);
                    // The body first, then the button on its middle: egui lays a row out in one pass.
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.section;
                        let body = ui
                            .allocate_ui_with_layout(
                                egui::vec2(room, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(room);
                                    self.body(ui, &t, &mut out);
                                },
                            )
                            .response
                            .rect;
                        let rest = ui.available_width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(rest, body.height()),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = t.space.gap;
                                if let Some(hint) = self.hint {
                                    ui.add(KeyHint::new(hint));
                                }
                                if let Some((label, kind)) = self.primary {
                                    if ui.add(Button::new(label, kind)).clicked() {
                                        out.primary = true;
                                    }
                                }
                            },
                        );
                    });
                } else {
                    self.body(ui, &t, &mut out);
                    self.button(ui, &mut out);
                    self.after_link(ui, &t, &mut out);
                }
            })
            .response;
        if let Some(label) = self.label {
            let words = label.to_string();
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        }
        out
    }

    fn body(&self, ui: &mut Ui, t: &Tokens, out: &mut CardOutput) {
        let c = &t.colour;
        // Beside its button, its lines sit close (board `Project`'s Pick up where you left off).
        ui.spacing_mut().item_spacing.y = if self.beside { 4.0 } else { t.space.card_gap };
        if self.head.is_some() || self.state.is_some() {
            ui.horizontal(|ui| {
                if let Some((head, ink)) = self.head {
                    ui.label(
                        RichText::new(head)
                            .font(t.font(t.text.small))
                            .color(t.ink(ink)),
                    );
                }
                if let Some((state, ink)) = self.state {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(state)
                                .font(t.font(t.text.small))
                                .color(t.ink(ink)),
                        );
                    });
                }
            });
        }
        if let Some(title) = self.title {
            let size = if self.big { 19.0 } else { t.text.heading };
            ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .font(t.bold_in(ui.ctx(), size))
                        .color(c.bright),
                )
                .wrap(),
            );
        }
        let mut links = 0;
        for part in &self.parts {
            match part {
                CardPart::Text(words, ink) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(*words)
                                .font(t.font(t.text.body))
                                .color(t.ink(*ink)),
                        )
                        .wrap(),
                    );
                }
                CardPart::Small(words, ink) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(*words)
                                .font(t.font(t.text.small))
                                .color(t.ink(*ink)),
                        )
                        .wrap(),
                    );
                }
                CardPart::Pairs(pairs) => {
                    egui::Frame::new()
                        .fill(c.sunken)
                        .corner_radius(f32::from(t.radius.frame))
                        .inner_margin(egui::Margin::symmetric(10, t.space.gap as i8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for (k, (label, line)) in pairs.iter().enumerate() {
                                if k > 0 {
                                    ui.add_space(4.0);
                                }
                                ui.label(
                                    RichText::new(*label)
                                        .font(t.font(t.text.small))
                                        .color(c.muted),
                                );
                                egui::ScrollArea::horizontal()
                                    .id_salt(("info-card-pair", k, *label))
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(*line)
                                                    .font(t.font(t.text.code))
                                                    .color(c.bright),
                                            )
                                            .extend(),
                                        );
                                    });
                            }
                        });
                }
                CardPart::Numbered(intro, ways) => {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = t.space.small;
                        ui.add(
                            egui::Label::new(
                                RichText::new(*intro)
                                    .font(t.font(t.text.small))
                                    .color(c.muted),
                            )
                            .wrap(),
                        );
                        for (k, way) in ways.iter().enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = t.space.gap;
                                ui.label(
                                    RichText::new((k + 1).to_string())
                                        .font(t.font(t.text.body))
                                        .color(c.teal),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(*way).font(t.font(t.text.body)).color(c.fg),
                                    )
                                    .wrap(),
                                );
                            });
                        }
                    });
                }
                CardPart::Link(words) => {
                    let r = ui.add(
                        egui::Label::new(
                            RichText::new(*words)
                                .font(t.font(t.text.small))
                                .color(c.teal)
                                .underline(),
                        )
                        .sense(egui::Sense::click()),
                    );
                    let label = words.to_string();
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
                    if r.clicked() {
                        out.link = Some(links);
                    }
                    links += 1;
                }
            }
        }
    }

    fn after_link(&self, ui: &mut Ui, t: &Tokens, out: &mut CardOutput) {
        let Some(link) = self.after else { return };
        let r = ui.add(
            egui::Label::new(
                RichText::new(link)
                    .font(t.font(t.text.body))
                    .color(t.colour.teal)
                    .underline(),
            )
            .sense(egui::Sense::click()),
        );
        let label = link.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
        out.after = r.clicked();
        if let Some(text) = self.after_text {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(t.font(t.text.small))
                        .color(t.colour.muted),
                )
                .wrap(),
            );
        }
    }

    fn button(&self, ui: &mut Ui, out: &mut CardOutput) {
        let Some((label, kind)) = self.primary else {
            return;
        };
        let t = Tokens::of(ui.ctx());
        // The note beside the button goes under it where the card is too narrow for both.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(t.space.gap, t.space.small);
            if ui.add(Button::new(label, kind)).clicked() {
                out.primary = true;
            }
            if let Some(hint) = self.hint {
                if kind == ButtonKind::Primary && hint.len() <= 12 {
                    ui.add(KeyHint::new(hint));
                } else {
                    ui.label(
                        RichText::new(hint)
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    );
                }
            }
            if let Some(second) = self.secondary {
                if ui.add(Button::new(second, ButtonKind::Secondary)).clicked() {
                    out.secondary = true;
                }
            }
        });
    }
}
