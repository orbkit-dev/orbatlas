//! ItemList (boards `Header`, `Review`; ATL-55.10): the queue column of a workspace that lists
//! what one file or one pull request holds, in sections: each section its title and its count,
//! a note under the title, its items (each a title, a note in the ink of where it stands, the
//! library or the kind on the right, the one selected outlined), and how many more there are.
//! It takes plain data and returns the item clicked, by its section and its place.
//!
//! A title too long for the row beside what is on the right is elided, the whole of it on hover,
//! and what is on the right goes under it: the two never overlap. Each item is its own control
//! by its section, its place and its label, so two items of the same title or label never share
//! an id.

use egui::{RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Ink, Tokens};

/// One item of a section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem<'a> {
    pub title: &'a str,
    pub note: String,
    pub ink: Ink,
    /// What it is of, on the right (`libSceTiny`).
    pub aside: Option<&'a str>,
    pub selected: bool,
    /// The name it is found by.
    pub label: String,
}

/// A section: its title, its count, a note under the title, its items, and how many more there
/// are than it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListSection<'a> {
    pub title: &'a str,
    pub count: Option<usize>,
    pub note: Option<String>,
    pub items: Vec<ListItem<'a>>,
    pub more: Option<String>,
}

pub struct ItemList<'a> {
    sections: &'a [ListSection<'a>],
}

impl<'a> ItemList<'a> {
    pub fn new(sections: &'a [ListSection<'a>]) -> ItemList<'a> {
        ItemList { sections }
    }

    /// Drawn the width of `ui`; the item clicked, as (section, item).
    pub fn show(self, ui: &mut Ui) -> Option<(usize, usize)> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut clicked = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.section;
            for (s, section) in self.sections.iter().enumerate() {
                if s > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        y - t.space.small,
                        egui::Stroke::new(1.0, c.line),
                    );
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if !section.title.is_empty() || section.count.is_some() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(section.title)
                                    .font(t.bold_in(ui.ctx(), t.text.body))
                                    .color(c.bright),
                            );
                            if let Some(n) = section.count {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(n.to_string())
                                                .font(t.bold_in(ui.ctx(), t.text.body))
                                                .color(c.bright),
                                        );
                                    },
                                );
                            }
                        });
                    }
                    if let Some(note) = &section.note {
                        ui.add(
                            egui::Label::new(
                                RichText::new(note)
                                    .font(t.font(t.text.small))
                                    .color(c.muted),
                            )
                            .wrap(),
                        );
                    }
                    for (i, item) in section.items.iter().enumerate() {
                        if row(ui, &t, item, (s, i)) {
                            clicked = Some((s, i));
                        }
                    }
                    if let Some(more) = &section.more {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::symmetric(9, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(more)
                                        .font(t.font(t.text.small))
                                        .color(c.muted),
                                );
                            });
                    }
                });
            }
        });
        clicked
    }
}

/// One item, at `at` (its section and its place): whether it was clicked.
fn row(ui: &mut Ui, t: &Tokens, item: &ListItem, at: (usize, usize)) -> bool {
    let c = &t.colour;
    let (fill, border) = if item.selected {
        (c.teal_fill, c.teal_line)
    } else {
        (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT)
    };
    let r = egui::Frame::new()
        .fill(fill)
        .corner_radius(f32::from(t.radius.control))
        .inner_margin(egui::Margin::symmetric(9, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.tight;
            let title = || {
                egui::Label::new(
                    RichText::new(item.title)
                        .font(t.font(t.text.body))
                        .color(c.bright),
                )
                .truncate()
            };
            let aside = |a: &str| {
                egui::Label::new(RichText::new(a).font(t.font(t.text.small)).color(c.blue))
                    .truncate()
            };
            // The title and what is on the right on one line where both fit whole; the title
            // alone on its line, what is on the right under it, where they do not.
            let wide = |text: &str, size: f32| {
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(text.to_string(), t.font(size), c.bright)
                        .size()
                        .x
                })
            };
            let fits = item.aside.is_none_or(|a| {
                wide(item.title, t.text.body) + ui.spacing().item_spacing.x + wide(a, t.text.small)
                    <= ui.available_width()
            });
            match item.aside {
                Some(a) if fits => {
                    ui.horizontal(|ui| {
                        ui.add(title());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(aside(a));
                        });
                    });
                }
                Some(a) => {
                    ui.add(title());
                    ui.add(aside(a));
                }
                None => {
                    ui.add(title());
                }
            }
            if !item.note.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(&item.note)
                            .font(t.font(t.text.small))
                            .color(t.ink(item.ink)),
                    )
                    .wrap(),
                );
            }
        })
        .response;
    if item.selected {
        crate::atoms::border(
            ui.painter(),
            r.rect,
            t.radius.control,
            border,
            crate::theme::Line::Solid,
        );
    }
    let r = ui.interact(
        r.rect,
        ui.id().with(("item", at, &item.label)),
        Sense::click(),
    );
    if r.hovered() && !item.selected {
        ui.painter().rect_stroke(
            r.rect.shrink(0.5),
            f32::from(t.radius.control),
            egui::Stroke::new(1.0, c.line),
            egui::StrokeKind::Middle,
        );
    }
    let label = item.label.clone();
    let selected = item.selected;
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, &label));
    r.clicked()
}
