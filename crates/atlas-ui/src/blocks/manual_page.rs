//! ManualPage (docs/ui/redesign.md 5.4 `ManualView`, boards `Main` and `Errors`, ATL-55.8): the
//! function's manual page as it will be generated, section by section, as the material of a
//! documentation step. Each section is a card with where it stands; the sections the step fills
//! are highlighted and filled in place: what FreeBSD's page offers to pull, ticked one by one (a
//! paragraph, an error with the value a caller gets back, a page under SEE ALSO), what the code
//! proposes, and the person's own text. It takes plain data and returns what the person did; it
//! applies nothing.

use egui::{Id, RichText, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind, Tag};
use crate::theme::{SourceKind, Tokens};

/// The label the page is found by.
pub const LABEL: &str = "Manual page";

/// The hint over the sections (board `Main`).
pub const HINT: &str =
    "Highlighted: the section this step fills. Fill it here, section by section.";

/// The label of a section's card: `manual page DESCRIPTION`.
pub fn section_label(title: &str) -> String {
    format!("manual page {title}")
}

/// The label of an item's tick: `pull DESCRIPTION 1`, `pull ERRORS EINVAL`.
pub fn tick_label(section: &str, item: &str) -> String {
    format!("pull {section} {item}")
}

/// The label of a section's own text: `DESCRIPTION or write your own`.
pub fn own_label(section: &str, label: &str) -> String {
    format!("{section} {label}")
}

/// The label of one of a section's own fields: `ERRORS add one of your own error`.
pub fn field_label(section: &str, label: &str, field: &str) -> String {
    format!("{section} {label} {field}")
}

/// Where a section stands, as its corner says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stands {
    /// Filled: `✓ filled`, `✓ from the prototype`.
    Done,
    /// The section this step fills: `fill this now`.
    Now,
    /// Waits on another step: `waits for argument 2`.
    Waits,
    /// Not yet, or a note: `not yet`, `comes with the description`.
    Later,
}

/// One thing a section may pull from FreeBSD's page, ticked or not: a paragraph (`1.` and its
/// text), an error (its name, the value it is returned as, its text), a page under SEE ALSO.
#[derive(Clone, Copy, Debug)]
pub struct PullItem<'a> {
    pub ticked: bool,
    /// What it is called: `1.`, `EINVAL`, `rename(2)`.
    pub label: &'a str,
    /// A value beside it, purple: `0x80020016`.
    pub value: Option<&'a str>,
    /// Its text, as the page reads it, with the structure mandoc gives it.
    pub text: &'a [crate::blocks::Prose],
    /// Why it is not ticked by default, amber: "Left out: names y, which this function lacks."
    pub note: Option<&'a str>,
    /// What check refuses of it, ticked.
    pub refused: Option<&'a str>,
}

/// What a section offers to pull from FreeBSD's page, or the pages SEE ALSO lists.
#[derive(Clone, Copy, Debug)]
pub struct Pull<'a> {
    /// `Pull from FreeBSD's rename(2)`; `None` for SEE ALSO's own list.
    pub title: Option<&'a str>,
    /// Beside the title, muted.
    pub aside: Option<&'a str>,
    /// Under the title: what the list is.
    pub note: Option<&'a str>,
    /// Errors' items are laid out in columns: the name, then the value.
    pub columns: bool,
    pub items: &'a [PullItem<'a>],
    /// How many items are folded after the first shown (`and 12 more from the page, all
    /// ticked`): their words.
    pub more: Option<&'a str>,
    /// A note in a sunken box, its first words a tag: (`not measured`, what is not).
    pub warning: Option<(&'a str, &'a str)>,
    /// What check refuses of the section as ticked.
    pub refused: &'a [&'a str],
}

/// What the code proposes for a section, who says so, and a note: RETURN VALUES' measured
/// sentence.
#[derive(Clone, Copy, Debug)]
pub struct Proposed<'a> {
    pub title: &'a str,
    pub kind: SourceKind,
    pub text: &'a str,
    pub note: Option<&'a str>,
}

/// The person's own: a text of several lines (`or write your own`), or fields and a button
/// (`add one of your own`, `add a page`).
#[derive(Clone, Copy, Debug)]
pub enum Own<'a> {
    Text {
        label: &'a str,
        value: &'a str,
    },
    Add {
        label: &'a str,
        fields: &'a [(&'a str, &'a str)],
        button: &'a str,
        /// Why it cannot be added now, beside the button.
        why_not: Option<&'a str>,
    },
}

/// One section of the page.
#[derive(Clone, Copy, Debug)]
pub struct Section<'a> {
    pub title: &'a str,
    pub status: &'a str,
    pub stands: Stands,
    /// Its text as the page reads it now, with the structure mandoc gives it.
    pub body: &'a [crate::blocks::Prose],
    /// The body's last line is the declaration: drawn bright, as the board draws it.
    pub lead: bool,
    /// A line under the body, muted and in italics: "3 more paragraphs folded on screen".
    pub folded: Option<&'a str>,
    pub proposed: Option<Proposed<'a>>,
    pub pull: Option<Pull<'a>>,
    pub own: Option<Own<'a>>,
    /// A refusal of what was last done here, in place.
    pub refusal: Option<&'a str>,
}

/// What the person did on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManualAction {
    /// An item of a section's pull ticked, or no longer.
    Tick {
        section: usize,
        item: usize,
        ticked: bool,
    },
    /// The person's own text of a section, or one of its fields, typed.
    Typed {
        section: usize,
        field: usize,
        text: String,
    },
    /// The button of a section's own fields.
    Add { section: usize },
}

pub struct ManualPage<'a> {
    id: Id,
    sections: &'a [Section<'a>],
    hint: Option<&'a str>,
    scroll_now: bool,
}

impl<'a> ManualPage<'a> {
    /// The page keyed by `id` (the function's), its sections in order.
    pub fn new(id: Id, sections: &'a [Section<'a>]) -> ManualPage<'a> {
        ManualPage {
            id,
            sections,
            hint: Some(HINT),
            scroll_now: false,
        }
    }

    /// The hint over the sections; none where no section is the step's.
    pub fn hint(mut self, hint: Option<&'a str>) -> ManualPage<'a> {
        self.hint = hint;
        self
    }

    /// The first section the step fills scrolled into view this frame (a step newly shown).
    pub fn scroll_now(mut self, scroll: bool) -> ManualPage<'a> {
        self.scroll_now = scroll;
        self
    }

    /// Drawn the width of `ui`; what the person did.
    pub fn show(self, ui: &mut Ui) -> Option<ManualAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        ui.spacing_mut().item_spacing.y = t.space.gap;
        if let Some(h) = self
            .hint
            .filter(|_| self.sections.iter().any(|s| s.stands == Stands::Now))
        {
            ui.add(
                egui::Label::new(RichText::new(h).font(t.font(t.text.small)).color(c.teal)).wrap(),
            );
        }
        let mut scroll = self.scroll_now;
        for (k, s) in self.sections.iter().enumerate() {
            let now = s.stands == Stands::Now;
            let r = egui::Frame::new()
                .fill(if now { c.teal_wash } else { c.bg })
                .stroke(egui::Stroke::new(
                    1.0,
                    if now { c.teal_line } else { c.line },
                ))
                .corner_radius(f32::from(t.radius.frame))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = if now { 6.0 } else { 2.0 };
                    self.section(ui, &t, k, s, &mut action);
                })
                .response;
            r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, section_label(s.title)));
            if now && scroll {
                ui.scroll_to_rect(r.rect, Some(egui::Align::TOP));
                scroll = false;
            }
        }
        action
    }

    fn section(
        &self,
        ui: &mut Ui,
        t: &Tokens,
        k: usize,
        s: &Section<'_>,
        action: &mut Option<ManualAction>,
    ) {
        let c = &t.colour;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(s.title)
                    .font(t.bold_in(ui.ctx(), t.text.code))
                    .color(c.bright),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let colour = match s.stands {
                    Stands::Done => c.green,
                    Stands::Now => c.teal,
                    Stands::Waits => c.amber,
                    Stands::Later => c.muted,
                };
                ui.label(
                    RichText::new(s.status)
                        .font(t.font(t.text.small))
                        .color(colour),
                );
            });
        });
        if s.stands != Stands::Now || (s.pull.is_none() && s.proposed.is_none()) {
            if !s.body.is_empty() {
                crate::blocks::prose::set_in(ui, 2.0 * t.space.gap, |ui| {
                    crate::blocks::prose::show(
                        ui,
                        t,
                        s.body,
                        crate::blocks::prose::Look {
                            size: t.text.code,
                            lead: s.lead,
                            ink: None,
                        },
                    )
                });
            }
            if let Some(f) = s.folded {
                ui.horizontal(|ui| {
                    ui.add_space(2.0 * t.space.gap);
                    ui.label(
                        RichText::new(f)
                            .font(t.font(t.text.small))
                            .italics()
                            .color(c.muted),
                    );
                });
            }
        }
        if s.stands != Stands::Now {
            return;
        }
        if let Some(p) = &s.proposed {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(p.title)
                        .font(t.font(t.text.small))
                        .color(c.soft),
                );
                ui.add(Tag::source(p.kind));
            });
            let r = egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(8, 6))
                .corner_radius(f32::from(t.radius.control))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(
                            RichText::new(p.text).font(t.font(t.text.code)).color(c.fg),
                        )
                        .wrap(),
                    );
                })
                .response
                .rect;
            crate::atoms::border(
                ui.painter(),
                r,
                t.radius.control,
                c.green,
                crate::theme::Line::Dashed,
            );
            if let Some(n) = p.note {
                ui.add(
                    egui::Label::new(RichText::new(n).font(t.font(t.text.small)).color(c.muted))
                        .wrap(),
                );
            }
        }
        if let Some(p) = &s.pull {
            self.pull(ui, t, k, s.title, p, action);
        }
        if let Some(r) = s.refusal {
            crate::blocks::Refused::new(r).show(ui);
        }
        match &s.own {
            Some(Own::Text { label, value }) => {
                ui.label(
                    RichText::new(*label)
                        .font(t.font(t.text.small))
                        .color(c.muted),
                );
                let mut text = value.to_string();
                let r = egui::Frame::new()
                    .fill(c.sunken)
                    .stroke(egui::Stroke::new(1.0, c.line))
                    .corner_radius(f32::from(t.radius.control))
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .id(self.id.with(("own", k)))
                                .font(t.font(t.text.code))
                                .text_color(c.fg)
                                .frame(egui::Frame::NONE)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY),
                        )
                    })
                    .inner;
                r.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::TextEdit, true, own_label(s.title, label))
                });
                if r.changed() {
                    *action = Some(ManualAction::Typed {
                        section: k,
                        field: 0,
                        text,
                    });
                }
            }
            Some(Own::Add {
                label,
                fields,
                button,
                why_not,
            }) => {
                ui.label(
                    RichText::new(*label)
                        .font(t.font(t.text.small))
                        .color(c.muted),
                );
                ui.horizontal_wrapped(|ui| {
                    for (f, (name, value)) in fields.iter().enumerate() {
                        let mut text = value.to_string();
                        let r = egui::Frame::new()
                            .fill(c.sunken)
                            .stroke(egui::Stroke::new(1.0, c.line))
                            .corner_radius(f32::from(t.radius.control))
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut text)
                                        .id(self.id.with(("add", k, f)))
                                        .hint_text(*name)
                                        .font(t.font(t.text.code))
                                        .text_color(c.bright)
                                        .frame(egui::Frame::NONE)
                                        .desired_width(if fields.len() > 1 && f == 0 {
                                            110.0
                                        } else {
                                            170.0
                                        }),
                                )
                            })
                            .inner;
                        r.widget_info(|| {
                            WidgetInfo::labeled(
                                WidgetType::TextEdit,
                                true,
                                field_label(s.title, label, name),
                            )
                        });
                        if r.changed() {
                            *action = Some(ManualAction::Typed {
                                section: k,
                                field: f,
                                text,
                            });
                        }
                    }
                    let b = ui.add(Button::new(button, ButtonKind::Secondary).small());
                    if b.clicked() {
                        *action = Some(ManualAction::Add { section: k });
                    }
                });
                if let Some(w) = why_not {
                    ui.label(RichText::new(*w).font(t.font(t.text.small)).color(c.muted));
                }
            }
            None => {}
        }
    }

    fn pull(
        &self,
        ui: &mut Ui,
        t: &Tokens,
        k: usize,
        section: &str,
        p: &Pull<'_>,
        action: &mut Option<ManualAction>,
    ) {
        let c = &t.colour;
        if let Some(title) = p.title {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(title)
                        .font(t.font(t.text.small))
                        .color(c.soft),
                );
                ui.add(Tag::source(SourceKind::Freebsd));
                if let Some(a) = p.aside {
                    ui.label(RichText::new(a).font(t.font(t.text.small)).color(c.muted));
                }
            });
        }
        if let Some(n) = p.note {
            ui.add(
                egui::Label::new(RichText::new(n).font(t.font(t.text.small)).color(c.soft)).wrap(),
            );
        }
        let unfolded_id = self.id.with(("unfolded", k));
        let unfolded: bool = ui.ctx().data(|d| d.get_temp(unfolded_id).unwrap_or(false));
        let shown = if p.more.is_some() && !unfolded {
            p.items.len().min(4)
        } else {
            p.items.len()
        };
        for (i, item) in p.items.iter().take(shown).enumerate() {
            let mut ticked = item.ticked;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                let r = ui.checkbox(&mut ticked, "");
                r.widget_info(|| {
                    WidgetInfo::selected(
                        WidgetType::Checkbox,
                        true,
                        item.ticked,
                        tick_label(section, item.label),
                    )
                });
                if r.changed() {
                    *action = Some(ManualAction::Tick {
                        section: k,
                        item: i,
                        ticked,
                    });
                }
                let ink = if item.ticked { c.fg } else { c.muted };
                if p.columns {
                    ui.allocate_ui_with_layout(
                        egui::vec2(132.0, t.text.code * 1.4),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(132.0);
                            ui.label(
                                RichText::new(item.label)
                                    .font(t.font(t.text.code))
                                    .color(if item.ticked { c.bright } else { c.muted }),
                            );
                        },
                    );
                    if let Some(v) = item.value {
                        ui.label(RichText::new(v).font(t.font(t.text.code)).color(c.purple));
                    }
                    if let Some(n) = item.note {
                        ui.add(
                            egui::Label::new(
                                RichText::new(n).font(t.font(t.text.small)).color(c.amber),
                            )
                            .wrap(),
                        );
                    }
                } else {
                    // Its label, its text beside it with the structure mandoc gives it (a list
                    // in the paragraph set in under its line), then why it is left out.
                    ui.label(
                        RichText::new(item.label)
                            .font(t.font(t.text.code))
                            .color(ink),
                    );
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        crate::blocks::prose::show(
                            ui,
                            t,
                            item.text,
                            crate::blocks::prose::Look {
                                size: t.text.code,
                                lead: false,
                                ink: (!item.ticked).then_some(c.muted),
                            },
                        );
                        if let Some(n) = item.note {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(n).font(t.font(t.text.code)).color(c.amber),
                                )
                                .wrap(),
                            );
                        }
                    });
                }
            });
            if p.columns && !item.text.is_empty() {
                ui.horizontal_top(|ui| {
                    ui.add_space(26.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        crate::blocks::prose::show(
                            ui,
                            t,
                            item.text,
                            crate::blocks::prose::Look {
                                size: t.text.small,
                                lead: false,
                                ink: (!item.ticked).then_some(c.muted),
                            },
                        );
                    });
                });
            }
            if let Some(r) = item.refused {
                crate::blocks::Refused::new(r).show(ui);
            }
        }
        if let Some(m) = p.more {
            ui.horizontal(|ui| {
                ui.add_space(26.0);
                let words = if unfolded { "show fewer" } else { m };
                let r = ui.add(
                    egui::Label::new(
                        RichText::new(words)
                            .font(t.font(t.text.small))
                            .color(c.muted),
                    )
                    .sense(egui::Sense::click()),
                );
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, words));
                if r.clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(unfolded_id, !unfolded));
                }
            });
        }
        if let Some((tag, text)) = p.warning {
            egui::Frame::new()
                .fill(c.sunken)
                .corner_radius(f32::from(t.radius.control))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut job = egui::text::LayoutJob::default();
                    job.append(
                        tag,
                        0.0,
                        egui::TextFormat::simple(t.font(t.text.small), c.amber),
                    );
                    job.append(
                        &format!(" {text}"),
                        0.0,
                        egui::TextFormat::simple(t.font(t.text.small), c.soft),
                    );
                    ui.add(egui::Label::new(job).wrap());
                });
        }
        for r in p.refused {
            crate::blocks::Refused::new(r).show(ui);
        }
    }
}
