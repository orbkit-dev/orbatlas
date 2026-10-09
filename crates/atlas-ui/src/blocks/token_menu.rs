//! TokenMenu (docs/ui/redesign.md 5.4, board `Menus`, ATL-55.7): the context menu of a token or a
//! line of the code, in fixed groups. Its head says what it is of, and where a name given there
//! goes (the destination's badge) or what it is; a sentence says more; then the groups, Name, Go,
//! Use and Copy, each item with its key or a count on the right, what it does under it, the
//! proposal first and on green, and an item that cannot be chosen there listed with why. It takes
//! plain data and returns the item chosen; it applies nothing.

use egui::{RichText, Ui};

use crate::atoms::{Badge, HintRow};
use crate::theme::{Destination, Tokens};

/// The menu's width (board `Menus`: a column of three, less its padding).
pub const WIDTH: f32 = 400.0;

/// What the head says on its right: where a name goes, or what the thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAside<'a> {
    /// The destination's badge, in its own words or a longer form of them.
    Badge(Destination, &'a str),
    /// What it is, muted: "a call · libkernel, from libc".
    Words(&'a str),
    None,
}

/// One item of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItem<'a> {
    pub label: &'a str,
    /// What it does, under the label; empty for none.
    pub detail: &'a str,
    /// The key, or a count ("7 lines"), on the right.
    pub hint: Option<&'a str>,
    /// The proposal: on green, "proposed · Enter" on its right.
    pub proposal: bool,
    /// Why it cannot be chosen here: listed, not offered.
    pub disabled: Option<&'a str>,
}

impl<'a> MenuItem<'a> {
    pub fn new(label: &'a str) -> MenuItem<'a> {
        MenuItem {
            label,
            detail: "",
            hint: None,
            proposal: false,
            disabled: None,
        }
    }

    pub fn detail(mut self, detail: &'a str) -> MenuItem<'a> {
        self.detail = detail;
        self
    }

    pub fn hint(mut self, hint: Option<&'a str>) -> MenuItem<'a> {
        self.hint = hint;
        self
    }

    pub fn proposal(mut self, proposal: bool) -> MenuItem<'a> {
        self.proposal = proposal;
        self
    }

    pub fn disabled(mut self, why: Option<&'a str>) -> MenuItem<'a> {
        self.disabled = why;
        self
    }
}

/// A group: its heading ("Name", "Go", "Use", "Copy") and its items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuGroup<'a> {
    pub title: &'a str,
    pub items: Vec<MenuItem<'a>>,
}

/// The menu of one token, one line or a selection.
#[derive(Clone, Debug)]
pub struct TokenMenu<'a> {
    title: &'a str,
    /// After the title, in the regular face: a number's value ("= 15").
    value: Option<&'a str>,
    aside: MenuAside<'a>,
    about: Option<&'a str>,
    /// A note above the groups, muted: "Naming is off in a read-only library."
    note: Option<&'a str>,
    groups: Vec<MenuGroup<'a>>,
    /// What it says where it offers nothing, or why it could not be read.
    empty: Option<&'a str>,
    width: f32,
}

/// The item chosen: its group's index and its own within the group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub group: usize,
    pub item: usize,
}

impl<'a> TokenMenu<'a> {
    pub fn new(title: &'a str) -> TokenMenu<'a> {
        TokenMenu {
            title,
            value: None,
            aside: MenuAside::None,
            about: None,
            note: None,
            groups: Vec::new(),
            empty: None,
            width: WIDTH,
        }
    }

    pub fn value(mut self, value: Option<&'a str>) -> TokenMenu<'a> {
        self.value = value;
        self
    }

    pub fn aside(mut self, aside: MenuAside<'a>) -> TokenMenu<'a> {
        self.aside = aside;
        self
    }

    pub fn about(mut self, about: Option<&'a str>) -> TokenMenu<'a> {
        self.about = about.filter(|a| !a.is_empty());
        self
    }

    pub fn note(mut self, note: Option<&'a str>) -> TokenMenu<'a> {
        self.note = note;
        self
    }

    pub fn groups(mut self, groups: Vec<MenuGroup<'a>>) -> TokenMenu<'a> {
        self.groups = groups.into_iter().filter(|g| !g.items.is_empty()).collect();
        self
    }

    /// What it says where it has no item: "nothing to do here", or why it could not be read.
    pub fn empty(mut self, words: &'a str) -> TokenMenu<'a> {
        self.empty = Some(words);
        self
    }

    pub fn width(mut self, width: f32) -> TokenMenu<'a> {
        self.width = width;
        self
    }

    /// The menu drawn in `ui` (the caller places it: an area at the pointer); the item chosen.
    pub fn show(self, ui: &mut Ui) -> Option<Chosen> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut chosen = None;
        egui::Frame::new()
            .fill(c.menu)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::symmetric(0, t.space.small as i8))
            .show(ui, |ui| {
                ui.set_width(self.width);
                ui.spacing_mut().item_spacing.y = 0.0;
                let pad = t.space.item.x;
                // The head: what it is of, and where a name goes or what it is.
                let head = egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: pad as i8,
                        right: pad as i8,
                        top: 4,
                        bottom: t.space.gap as i8,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = t.space.gap;
                            ui.label(
                                RichText::new(self.title)
                                    .font(t.bold_in(ui.ctx(), t.text.body))
                                    .color(c.bright),
                            );
                            if let Some(v) = self.value {
                                ui.label(RichText::new(v).font(t.font(t.text.body)).color(c.muted));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| match self.aside {
                                    MenuAside::Badge(d, words) => {
                                        ui.add(Badge::new(d).words(words));
                                    }
                                    MenuAside::Words(w) => {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(w)
                                                    .font(t.font(t.text.small))
                                                    .color(c.muted),
                                            )
                                            .truncate(),
                                        );
                                    }
                                    MenuAside::None => {}
                                },
                            );
                        });
                    })
                    .response
                    .rect;
                ui.painter().hline(
                    head.x_range(),
                    head.bottom(),
                    egui::Stroke::new(1.0, c.line),
                );
                let sentence = |ui: &mut Ui, text: &str, colour| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: pad as i8,
                            right: pad as i8,
                            top: t.space.small as i8,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text).font(t.font(t.text.small)).color(colour),
                                )
                                .wrap(),
                            );
                        });
                };
                if let Some(a) = self.about {
                    sentence(ui, a, c.soft);
                }
                if let Some(n) = self.note {
                    sentence(ui, n, c.muted);
                }
                if self.groups.is_empty() {
                    if let Some(e) = self.empty {
                        sentence(ui, e, c.muted);
                    }
                }
                for (g, group) in self.groups.iter().enumerate() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: pad as i8,
                            right: pad as i8,
                            top: t.space.gap as i8,
                            bottom: 2,
                        })
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(group.title)
                                    .font(t.font(t.text.group))
                                    .color(c.muted),
                            );
                        });
                    for (k, item) in group.items.iter().enumerate() {
                        let mut row = HintRow::new(item.label)
                            .detail(item.detail)
                            .proposal(item.proposal);
                        if let Some(h) = item.hint {
                            row = row.hint(h);
                        }
                        if let Some(why) = item.disabled {
                            row = row.disabled(why);
                        }
                        if ui.add(row).clicked() {
                            chosen = Some(Chosen { group: g, item: k });
                        }
                    }
                }
            });
        chosen
    }
}
