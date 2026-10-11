//! FreebsdPage (docs/ui/redesign.md 4 and 7, board `Errors`, ATL-55.8): FreeBSD's page on demand,
//! in the evidence column's place. A reference, never edited: the tree it is read from, how it
//! matches the function, and each of its sections with what the function's page takes of it (pulled,
//! not offered and why, the section the current step may pull from, with the button that pulls
//! it); a click on a section reads it in place. Where no page matches, it says so, and offers the
//! two ways on: writing the sections on the manual page, or pointing at a page. It takes plain data
//! and returns what the person did.

use egui::{Id, RichText, Ui, WidgetInfo, WidgetType};

use crate::atoms::{Button, ButtonKind, Tag};
use crate::theme::{Line, Look, Tokens, Tone};

/// The label the panel is found by.
pub const LABEL: &str = "FreeBSD's page";
/// Its way back to the step's evidence.
pub const BACK: &str = "Back to the evidence";
pub const COPY: &str = "Copy the page";
/// Its note under the sections.
pub const NOTE: &str = "Click a section to read it here. What you pull is marked as FreeBSD's in \
                        the generated page, under its licence.";
/// The tag beside its title.
pub const REFERENCE: &str = "a reference, never edited";
/// The two ways on where no page matches (board `Errors`).
pub const WRITE: &str = "Write the sections yourself";
pub const WRITE_WHAT: &str = "On the manual page, with a source for each. This is the usual way \
                              for functions that only Sony has.";
pub const POINT: &str = "Point at a page yourself";
pub const POINT_WHAT: &str = "If you know a page that fits in part. It is then offered as a \
                              reference, marked \"chosen by you, not matched\".";
pub const USE_IT: &str = "Use it";
/// The button of the first way on: the manual page as the material.
pub const OPEN_MANUAL: &str = "Open the manual page";

/// The label of a section's row: `FreeBSD's DESCRIPTION`.
pub fn row_label(title: &str) -> String {
    format!("FreeBSD's {title}")
}

/// One section of FreeBSD's page.
#[derive(Clone, Copy, Debug)]
pub struct PageRow<'a> {
    pub title: &'a str,
    /// Beside the title, muted: `5 paragraphs`; or, the step's, what it is: `the list for this step`.
    pub aside: Option<&'a str>,
    /// What the function's page takes of it: `4 pulled`, `not offered: Sony's differ`.
    pub status: &'a str,
    /// Pulled: the status is green.
    pub pulled: bool,
    /// The section the current step may pull from: outlined, its button in place of the status.
    pub step: bool,
    /// The button that pulls it: `Pull into ERRORS`.
    pub button: Option<&'a str>,
    /// Its text, read in place when it is opened, with the structure mandoc gives it.
    pub text: &'a [crate::blocks::Prose],
}

/// What the panel shows.
#[derive(Clone, Copy, Debug)]
pub enum FreebsdState<'a> {
    /// A page matches: its name, the trees it is read from (the one shown chosen), how it
    /// matches, its sections.
    Page {
        name: &'a str,
        trees: &'a [(&'a str, bool)],
        matches: Option<&'a str>,
        rows: &'a [PageRow<'a>],
    },
    /// None matches: why, how the tool matches, the page typed, who says so and why it cannot be
    /// used yet.
    None {
        why: &'a str,
        how: Option<&'a str>,
        page: &'a str,
        source: Option<&'a str>,
        refusal: Option<&'a str>,
    },
    /// Still read.
    Loading,
}

/// What the person did on the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FreebsdAction {
    Back,
    Copy,
    /// Another tree's page, by its index.
    Tree(usize),
    /// A section's button: pull it.
    Pull(usize),
    /// The first way on: write the sections on the manual page.
    Write,
    /// The page typed, where none matches.
    Typed(String),
    /// Use the page typed.
    UseIt,
    /// Change who says so.
    ChangeSource,
}

pub struct FreebsdPage<'a> {
    id: Id,
    state: FreebsdState<'a>,
}

impl<'a> FreebsdPage<'a> {
    /// The panel keyed by `id` (the function's).
    pub fn new(id: Id, state: FreebsdState<'a>) -> FreebsdPage<'a> {
        FreebsdPage { id, state }
    }

    /// Drawn the width of `ui`; what the person did.
    pub fn show(self, ui: &mut Ui) -> Option<FreebsdAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        let r = egui::Frame::new()
            .fill(c.bg)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.card_gap;
                match self.state {
                    FreebsdState::Page {
                        name,
                        trees,
                        matches,
                        rows,
                    } => self.page(ui, &t, name, trees, matches, rows, &mut action),
                    FreebsdState::None {
                        why,
                        how,
                        page,
                        source,
                        refusal,
                    } => self.none(ui, &t, why, how, page, source, refusal, &mut action),
                    FreebsdState::Loading => {
                        ui.label(
                            RichText::new(LABEL)
                                .font(t.bold_in(ui.ctx(), t.text.body))
                                .color(c.bright),
                        );
                        ui.label(RichText::new("Loading…").color(c.muted));
                    }
                }
            })
            .response;
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, LABEL));
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn page(
        &self,
        ui: &mut Ui,
        t: &Tokens,
        name: &str,
        trees: &[(&str, bool)],
        matches: Option<&str>,
        rows: &[PageRow<'_>],
        action: &mut Option<FreebsdAction>,
    ) {
        let c = &t.colour;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{LABEL}: {name}"))
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            ui.add(Tag::new(REFERENCE, Tone::Neutral).look(Look {
                tone: Tone::Neutral,
                line: Line::Dashed,
            }));
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (k, (tree, on)) in trees.iter().enumerate() {
                if crate::blocks::shell::choice(ui, tree, *on).clicked() {
                    *action = Some(FreebsdAction::Tree(k));
                }
            }
            if let Some(m) = matches {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(m).font(t.font(t.text.small)).color(c.green))
                        .wrap(),
                );
            }
        });
        let open_id = self.id.with("open");
        let mut open: Option<usize> = ui.ctx().data(|d| d.get_temp(open_id)).flatten();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (k, r) in rows.iter().enumerate() {
                let frame = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .corner_radius(f32::from(t.radius.control));
                let frame = if r.step {
                    frame
                        .fill(c.teal_wash)
                        .stroke(egui::Stroke::new(1.0, c.teal_line))
                } else {
                    frame
                };
                let shown = frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut pulled_now = false;
                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            r.title,
                            0.0,
                            egui::TextFormat::simple(
                                t.font(t.text.code),
                                if r.step { c.bright } else { c.fg },
                            ),
                        );
                        if let Some(a) = r.aside {
                            job.append(
                                &format!(" {a}"),
                                0.0,
                                egui::TextFormat::simple(
                                    t.font(t.text.code),
                                    if r.step { c.soft } else { c.muted },
                                ),
                            );
                        }
                        // The status, or the button, beside the title where both fit on one
                        // line, else under it on the right.
                        let width = ui.available_width();
                        let title_w = ui.ctx().fonts_mut(|f| f.layout_job(job.clone())).size().x;
                        let right_w = match r.button {
                            Some(b) => Button::new(b, ButtonKind::Proposal).small().size(ui).x,
                            None => {
                                ui.ctx()
                                    .fonts_mut(|f| {
                                        f.layout_no_wrap(
                                            r.status.to_string(),
                                            t.font(t.text.small),
                                            c.muted,
                                        )
                                    })
                                    .size()
                                    .x
                            }
                        };
                        let one_line = title_w + right_w + 2.0 * t.space.gap <= width;
                        let mut right = |ui: &mut Ui| match r.button {
                            Some(b) => {
                                if ui
                                    .add(Button::new(b, ButtonKind::Proposal).small())
                                    .clicked()
                                {
                                    pulled_now = true;
                                }
                            }
                            None => {
                                ui.label(
                                    RichText::new(r.status)
                                        .font(t.font(t.text.small))
                                        .color(if r.pulled { c.green } else { c.muted }),
                                );
                            }
                        };
                        let head = ui
                            .horizontal(|ui| {
                                let label =
                                    ui.add(egui::Label::new(job).sense(egui::Sense::click()));
                                if one_line {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        &mut right,
                                    );
                                }
                                label
                            })
                            .inner;
                        if !one_line {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), right);
                        }
                        if pulled_now {
                            *action = Some(FreebsdAction::Pull(k));
                        }
                        if open == Some(k) {
                            crate::blocks::prose::show(
                                ui,
                                t,
                                r.text,
                                crate::blocks::prose::Look {
                                    size: t.text.small,
                                    lead: false,
                                    ink: None,
                                    links: false,
                                },
                            );
                        }
                        head
                    })
                    .inner;
                shown.widget_info(|| {
                    WidgetInfo::labeled(WidgetType::Button, true, row_label(r.title))
                });
                if shown.clicked() {
                    open = if open == Some(k) { None } else { Some(k) };
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(open_id, open));
        ui.add(
            egui::Label::new(RichText::new(NOTE).font(t.font(t.text.small)).color(c.soft)).wrap(),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::new(BACK, ButtonKind::Secondary)).clicked() {
                *action = Some(FreebsdAction::Back);
            }
            if ui.add(Button::new(COPY, ButtonKind::Secondary)).clicked() {
                *action = Some(FreebsdAction::Copy);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn none(
        &self,
        ui: &mut Ui,
        t: &Tokens,
        why: &str,
        how: Option<&str>,
        page: &str,
        source: Option<&str>,
        refusal: Option<&str>,
        action: &mut Option<FreebsdAction>,
    ) {
        let c = &t.colour;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(LABEL)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("none matches")
                        .font(t.font(t.text.small))
                        .color(c.muted),
                );
            });
        });
        ui.add(egui::Label::new(RichText::new(why).font(t.font(t.text.body)).color(c.fg)).wrap());
        if let Some(h) = how {
            ui.add(
                egui::Label::new(RichText::new(h).font(t.font(t.text.small)).color(c.soft)).wrap(),
            );
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new("Two ways on")
                    .font(t.font(t.text.small))
                    .color(c.muted),
            );
            let way = |ui: &mut Ui, title: &str, what: &str, body: &mut dyn FnMut(&mut Ui)| {
                egui::Frame::new()
                    .fill(c.sunken)
                    .stroke(egui::Stroke::new(1.0, c.line))
                    .corner_radius(f32::from(t.radius.frame))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(
                            RichText::new(title)
                                .font(t.font(t.text.body))
                                .color(c.bright),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(what).font(t.font(t.text.small)).color(c.soft),
                            )
                            .wrap(),
                        );
                        body(ui);
                    });
            };
            way(ui, WRITE, WRITE_WHAT, &mut |ui| {
                if ui
                    .add(Button::new(OPEN_MANUAL, ButtonKind::Secondary).small())
                    .clicked()
                {
                    *action = Some(FreebsdAction::Write);
                }
            });
            way(ui, POINT, POINT_WHAT, &mut |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("page")
                            .font(t.font(t.text.body))
                            .color(c.muted),
                    );
                    let mut text = page.to_string();
                    let r = egui::Frame::new()
                        .fill(c.raised)
                        .stroke(egui::Stroke::new(1.0, c.line))
                        .corner_radius(f32::from(t.radius.control))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .id(self.id.with("page"))
                                    .hint_text("name(section)")
                                    .font(t.font(t.text.body))
                                    .text_color(c.bright)
                                    .frame(egui::Frame::NONE)
                                    .desired_width(150.0),
                            )
                        })
                        .inner;
                    r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, POINT));
                    if r.changed() {
                        *action = Some(FreebsdAction::Typed(text));
                    }
                    let enabled = !page.trim().is_empty();
                    if ui
                        .add(Button::new(USE_IT, ButtonKind::Secondary).enabled(enabled))
                        .clicked()
                    {
                        *action = Some(FreebsdAction::UseIt);
                    }
                });
                if let Some(s) = source {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("Source")
                                .font(t.font(t.text.small))
                                .color(c.muted),
                        );
                        ui.label(RichText::new(s).font(t.font(t.text.small)).color(c.soft));
                        let r = ui.add(
                            egui::Label::new(
                                RichText::new("change")
                                    .font(t.font(t.text.small))
                                    .color(c.teal)
                                    .underline(),
                            )
                            .sense(egui::Sense::click()),
                        );
                        r.widget_info(|| {
                            WidgetInfo::labeled(
                                WidgetType::Button,
                                true,
                                "change the page's source",
                            )
                        });
                        if r.clicked() {
                            *action = Some(FreebsdAction::ChangeSource);
                        }
                    });
                }
                if let Some(r) = refusal {
                    crate::blocks::Refused::new(r).show(ui);
                }
            });
        });
    }
}
