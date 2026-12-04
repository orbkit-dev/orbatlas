//! Shell (docs/ui/redesign.md 4, 5.4; board `Main`, ATL-55.5): the top bar (orbatlas, the
//! workspaces, the context line, the unsaved edits, Save and the palette's key) and the four fixed
//! columns under it: the queue, folded to a 52-point rail while an item is worked on; the material;
//! the result; the evidence of the current step (a panel that edits floats over it). While the
//! queue is open the evidence column is not drawn: the two never show together. The shell lays
//! the columns out and returns where each is; the caller draws into them, so a column knows
//! nothing of another. Like every block it takes plain data and returns what the person did.

use egui::{Rect, RichText, Sense, Ui, UiBuilder, WidgetInfo, WidgetType};

use crate::theme::Tokens;

/// What the person did in the shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellAction {
    /// A workspace chosen, by its position among those given.
    Workspace(usize),
    Save,
    /// The queue's round button: open it, or fold it to its rail.
    ToggleQueue,
    /// The context line pressed: what is looked at (board `Firmware`).
    Context,
    /// The palette's key in the bar pressed.
    Palette,
    /// The unsaved edits pressed: their list opens under them (board `Saving`, ATL-55.11).
    Unsaved,
}

/// The queue column: what it lists, and whether it is open or folded to its rail.
#[derive(Clone, Copy, Debug)]
pub struct QueueColumn<'a> {
    /// Its heading while open: `Functions`.
    pub title: &'a str,
    /// What it is, in its buttons' words: `function list` (`Show the function list`).
    pub name: &'a str,
    /// The rail's text while folded: `libSceTiny · 3 your move`.
    pub rail: &'a str,
    pub open: bool,
    /// Always open, with no heading and no button (ATL-55.10, boards `Header` and `Review`: what
    /// the file or the pull request holds is never folded).
    pub fixed: bool,
}

/// Where the caller draws each column, inside its padding; a column the workspace has not got, or
/// one not drawn now, is `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    /// The open queue, under its heading.
    pub queue: Option<Rect>,
    /// The material; the whole width beside the queue where the workspace has no result column.
    pub material: Rect,
    pub result: Option<Rect>,
    /// The evidence of the current step.
    pub evidence: Option<Rect>,
    /// Where a panel that edits opens the first time: the evidence column's place, drawn or not
    /// (owner, 2026-10-15: the panel floats over every view, [`super::FloatingPanel`]).
    pub panel: Rect,
    /// The context line's button: what it opens is drawn under it.
    pub context: Rect,
    /// The unsaved edits' words and Save, where they are drawn: what they open, or a save
    /// refused, is drawn under them (board `Saving`).
    pub unsaved: Option<Rect>,
    pub save: Option<Rect>,
}

#[derive(Clone, Copy, Debug)]
pub struct ShellOutput {
    pub action: Option<ShellAction>,
    pub columns: Columns,
}

/// The label of the queue's button while it is folded, and while it is open.
pub fn show_label(name: &str) -> String {
    format!("Show the {name}")
}
pub fn hide_label(name: &str) -> String {
    format!("Hide the {name}")
}

/// The words of the unsaved edits in the bar (board `Saving`).
pub fn unsaved_words(n: usize) -> String {
    match n {
        0 => "all saved".into(),
        1 => "1 unsaved edit".into(),
        n => format!("{n} unsaved edits"),
    }
}

/// The palette's key in the bar: `⌘K: anything else`.
pub fn palette_words(key: &str) -> String {
    format!("{key}: anything else")
}

pub const SAVE: &str = "Save";

pub struct Shell<'a> {
    workspaces: &'a [&'a str],
    /// The first workspace drawn apart, after a separator (Header and Review on the board).
    apart: usize,
    active: usize,
    context: &'a str,
    unsaved: usize,
    palette: Option<&'a str>,
    queue: Option<QueueColumn<'a>>,
    result: bool,
    evidence: bool,
    wide: bool,
    /// The result column's own width, the material taking the rest (ATL-55.10).
    result_width: Option<f32>,
    /// The unsaved edits and Save drawn (ATL-55.10: not in Review, which reads only).
    save: bool,
    /// After the context line, dashed: what the workspace's names are (board `ModuleState`:
    /// "reading aids: nothing here reaches a header").
    badge: Option<&'a str>,
}

impl<'a> Shell<'a> {
    pub fn new(workspaces: &'a [&'a str], active: usize) -> Shell<'a> {
        Shell {
            workspaces,
            apart: workspaces.len(),
            active,
            context: "",
            unsaved: 0,
            palette: None,
            queue: None,
            result: true,
            evidence: true,
            wide: false,
            result_width: None,
            save: true,
            badge: None,
        }
    }

    /// The workspaces from `i` on are drawn after a separator.
    pub fn apart(mut self, i: usize) -> Shell<'a> {
        self.apart = i;
        self
    }

    /// What is looked at: `libSceTiny · PS4 11.00`.
    pub fn context(mut self, context: &'a str) -> Shell<'a> {
        self.context = context;
        self
    }

    pub fn unsaved(mut self, n: usize) -> Shell<'a> {
        self.unsaved = n;
        self
    }

    /// The palette's key, in the platform's words.
    pub fn palette(mut self, key: Option<&'a str>) -> Shell<'a> {
        self.palette = key;
        self
    }

    /// The workspace's queue; none for a workspace that lists nothing.
    pub fn queue(mut self, queue: Option<QueueColumn<'a>>) -> Shell<'a> {
        self.queue = queue;
        self
    }

    /// Whether the workspace has a result column apart from its material.
    pub fn result(mut self, result: bool) -> Shell<'a> {
        self.result = result;
        self
    }

    /// Whether the workspace has an evidence column. It is not drawn while the queue is open.
    pub fn evidence(mut self, evidence: bool) -> Shell<'a> {
        self.evidence = evidence;
        self
    }

    /// The material wide (board `Assembly`: the C and the assembly side by side, ATL-55.8): the
    /// evidence is not drawn, and its width is the material's.
    pub fn wide(mut self, wide: bool) -> Shell<'a> {
        self.wide = wide;
        self
    }

    /// Whether the unsaved edits and Save are drawn (board `Review`: a review reads only).
    pub fn save(mut self, save: bool) -> Shell<'a> {
        self.save = save;
        self
    }

    /// The result column `width` wide, the material taking what is left (boards `Project`,
    /// `Header`, `Review`).
    pub fn result_width(mut self, width: Option<f32>) -> Shell<'a> {
        self.result_width = width;
        self
    }

    /// A dashed badge after the context line: what the workspace's names are.
    pub fn badge(mut self, badge: Option<&'a str>) -> Shell<'a> {
        self.badge = badge;
        self
    }

    /// The bar and the columns, over all of `ui`'s room.
    pub fn show(self, ui: &mut Ui) -> ShellOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let all = ui.available_rect_before_wrap();
        let mut action = None;
        let mut unsaved_at = None;
        let mut save_at = None;

        // ---- the top bar.
        let bar_r = Rect::from_min_size(
            all.min,
            egui::vec2(all.width(), t.space.control + 2.0 * t.space.gap),
        );
        ui.painter().rect_filled(bar_r, 0.0, c.sunken);
        let inside = bar_r.shrink2(egui::vec2(t.space.section, t.space.gap));
        // The unsaved edits, Save and the palette's key on the right, laid out first: the context
        // line gives way to them where the window is narrow.
        let right = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(inside)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = t.space.card_gap + 2.0;
                    if let Some(key) = self.palette {
                        let words = palette_words(key);
                        let r = ui.add(
                            egui::Button::new(
                                RichText::new(&words)
                                    .font(t.font(t.text.body))
                                    .color(c.muted),
                            )
                            .frame(false),
                        );
                        if r.clicked() {
                            action = Some(ShellAction::Palette);
                        }
                    }
                    if self.save {
                        let save = ui.add(
                            crate::atoms::Button::new(SAVE, crate::atoms::ButtonKind::Secondary)
                                .small(),
                        );
                        if save.clicked() {
                            action = Some(ShellAction::Save);
                        }
                        save_at = Some(save.rect);
                        // Board `Saving`: the edits not saved yet, underlined, open their list.
                        let words = unsaved_words(self.unsaved);
                        if self.unsaved == 0 {
                            ui.label(
                                RichText::new(words)
                                    .font(t.font(t.text.body))
                                    .color(c.muted),
                            );
                        } else {
                            let r = ui.add(
                                egui::Label::new(
                                    RichText::new(&words)
                                        .font(t.font(t.text.body))
                                        .color(c.amber)
                                        .underline(),
                                )
                                .sense(Sense::click()),
                            );
                            r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
                            if r.clicked() {
                                action = Some(ShellAction::Unsaved);
                            }
                            unsaved_at = Some(r.rect);
                        }
                    }
                    ui.min_rect()
                },
            )
            .inner;
        let mut left_r = inside;
        left_r.max.x = (right.left() - t.space.section).max(left_r.min.x);
        let bar = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(left_r)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.set_clip_rect(left_r.expand(2.0).intersect(ui.clip_rect()));
                    ui.spacing_mut().item_spacing.x = t.space.card_gap + 2.0;
                    ui.label(
                        RichText::new("orbatlas")
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.green),
                    );
                    ui.spacing_mut().item_spacing.x = t.space.tight;
                    for (i, w) in self.workspaces.iter().enumerate() {
                        if i == self.apart && i > 0 {
                            ui.add_space(t.space.small);
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(1.0, t.space.control - 10.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(r, 0.0, c.line);
                            ui.add_space(t.space.small);
                        }
                        if switch(ui, w, i == self.active).clicked() {
                            action = Some(ShellAction::Workspace(i));
                        }
                    }
                    ui.add_space(t.space.card_gap);
                    let context = ui.add(
                        egui::Button::new(
                            RichText::new(self.context)
                                .font(t.font(t.text.body))
                                .color(c.soft),
                        )
                        .frame(false)
                        .truncate(),
                    );
                    if context.clicked() {
                        action = Some(ShellAction::Context);
                    }
                    if let Some(b) = self.badge {
                        ui.add_space(t.space.gap);
                        ui.add(
                            crate::atoms::Tag::new(b, crate::theme::Tone::Neutral)
                                .dashed()
                                .truncate(),
                        );
                    }
                    context.rect
                },
            )
            .inner;
        let top = bar_r.bottom();
        let body = Rect::from_min_max(egui::pos2(all.left(), top), all.max);
        let p = ui.painter();
        p.hline(
            body.x_range(),
            body.top() - 0.5,
            egui::Stroke::new(1.0, c.line),
        );

        // ---- the columns' widths: the queue and the evidence fixed, the rest shared.
        let queue_w = match &self.queue {
            Some(q) if q.open || q.fixed => t.space.queue.min(body.width() * 0.4),
            Some(_) => t.space.rail,
            None => 0.0,
        };
        let open = self.queue.is_some_and(|q| q.open || q.fixed);
        let evidence = self.evidence && !open && !self.wide;
        let given = if self.wide && self.evidence && !open {
            t.space.evidence.min(body.width() * 0.3)
        } else {
            0.0
        };
        // ATL-55.7: a panel that edits takes the evidence's own width (board `Global`); it floats
        // over the evidence's place, drawn or not (owner, 2026-10-15).
        let panel_w = t.space.evidence.min(body.width() * 0.3);
        let evidence_w = if evidence { panel_w } else { 0.0 };
        let rest = (body.width() - queue_w - evidence_w - given).max(0.0);
        let (material_w, result_w) = if let Some(w) = self.result_width.filter(|_| self.result) {
            let w = w.min(rest * 0.45);
            (rest - w, w)
        } else if self.result {
            let bases = t.space.material + t.space.result;
            if rest >= bases {
                let extra = (rest - bases) / 2.0;
                (t.space.material + extra, t.space.result + extra)
            } else {
                (
                    rest * t.space.material / bases,
                    rest * t.space.result / bases,
                )
            }
        } else {
            (rest, 0.0)
        };
        let column = |x: f32, w: f32| {
            Rect::from_min_max(egui::pos2(x, body.top()), egui::pos2(x + w, body.bottom()))
        };
        let queue_r = column(body.left(), queue_w);
        let material_r = column(queue_r.right(), material_w + given);
        let result_r = column(material_r.right(), result_w);
        let evidence_r = column(result_r.right(), evidence_w);
        let line = egui::Stroke::new(1.0, c.line);
        if queue_w > 0.0 {
            p.rect_filled(queue_r, 0.0, c.bg);
            p.vline(queue_r.right() - 0.5, queue_r.y_range(), line);
        }
        p.rect_filled(material_r, 0.0, c.raised);
        if self.result {
            p.rect_filled(result_r, 0.0, c.bg);
            p.vline(result_r.left() + 0.5, result_r.y_range(), line);
        }
        if evidence {
            p.rect_filled(evidence_r, 0.0, c.raised);
            p.vline(evidence_r.left() + 0.5, evidence_r.y_range(), line);
        }
        let pad = t.space.section;
        let inner = |r: Rect| r.shrink(pad);

        // ---- the queue: its heading and the button that folds it, or the rail.
        let mut queue_inner = None;
        if let Some(q) = &self.queue {
            if q.fixed {
                queue_inner = Some(inner(queue_r));
            } else if q.open {
                let head = ui
                    .scope_builder(UiBuilder::new().max_rect(inner(queue_r)), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(q.title)
                                    .font(t.bold_in(ui.ctx(), t.text.body))
                                    .color(c.bright),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if round(ui, "‹", &hide_label(q.name), false).clicked() {
                                        action = Some(ShellAction::ToggleQueue);
                                    }
                                },
                            );
                        })
                        .response
                        .rect
                    })
                    .inner;
                let mut r = inner(queue_r);
                r.min.y = head.bottom() + pad;
                queue_inner = Some(r);
            } else {
                let mut r = queue_r;
                r.min.y += 12.0;
                ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                    ui.set_clip_rect(queue_r.intersect(ui.clip_rect()));
                    ui.vertical_centered(|ui| {
                        if round(ui, "›", &show_label(q.name), true).clicked() {
                            action = Some(ShellAction::ToggleQueue);
                        }
                        ui.add_space(t.space.section);
                        vertical(ui, q.rail, c.soft, t.font(t.text.small));
                    });
                });
            }
        }
        ui.allocate_rect(body, Sense::hover());
        ShellOutput {
            action,
            columns: Columns {
                queue: queue_inner,
                material: inner(material_r),
                result: self.result.then(|| inner(result_r)),
                evidence: evidence.then(|| inner(evidence_r)),
                panel: inner(column(body.right() - panel_w, panel_w)),
                context: bar,
                unsaved: unsaved_at,
                save: save_at,
            },
        }
    }
}

/// A button of a row of choices, the one chosen drawn teal (the bar's workspaces, the material's
/// C, Assembly and Manual page).
pub fn switch(ui: &mut Ui, label: &str, on: bool) -> egui::Response {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let (fill, border, text) = if on {
        (c.teal_fill, c.teal_line, c.teal)
    } else {
        (
            egui::Color32::TRANSPARENT,
            egui::Color32::TRANSPARENT,
            c.soft,
        )
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), t.font(t.text.body), text);
    let pad = egui::vec2(10.0, 5.0);
    let (rect, r) = ui.allocate_exact_size(galley.size() + 2.0 * pad, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if r.hovered() && !on { c.raised } else { fill };
        p.rect_filled(rect, f32::from(t.radius.control), fill);
        crate::atoms::border(p, rect, t.radius.control, border, crate::theme::Line::Solid);
        p.galley(rect.min + pad, galley, text);
    }
    let words = label.to_string();
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, &words));
    r
}

/// A choice of a row of bordered choices, the one chosen drawn teal (the material's C, Assembly
/// and Manual page, board `Main`).
pub fn choice(ui: &mut Ui, label: &str, on: bool) -> egui::Response {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let (fill, border, text) = if on {
        (c.teal_fill, c.teal_line, c.teal)
    } else {
        (egui::Color32::TRANSPARENT, c.line, c.soft)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), t.font(t.text.body), text);
    let pad = egui::vec2(10.0, 3.0);
    let (rect, r) = ui.allocate_exact_size(galley.size() + 2.0 * pad, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if r.hovered() && !on { c.raised } else { fill };
        p.rect_filled(rect, f32::from(t.radius.control), fill);
        crate::atoms::border(p, rect, t.radius.control, border, crate::theme::Line::Solid);
        p.galley(rect.min + pad, galley, text);
    }
    let words = label.to_string();
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, &words));
    r
}

/// The queue's round button, teal while it opens the queue.
pub(crate) fn round(ui: &mut Ui, glyph: &str, label: &str, opens: bool) -> egui::Response {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let (fill, border, text) = if opens {
        (c.teal_fill, c.teal_line, c.teal)
    } else {
        (c.disabled_fill, c.line_strong, c.fg)
    };
    let size = egui::Vec2::splat(t.space.round);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let radius = rect.width() / 2.0;
        p.circle_filled(rect.center(), radius, fill);
        p.circle_stroke(rect.center(), radius - 0.5, egui::Stroke::new(1.0, border));
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            t.font(t.text.heading - 1.0),
            text,
        );
    }
    let words = label.to_string();
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
    r
}

/// Text written top to bottom, as the boards' `writing-mode: vertical-rl`, centred in `ui`.
fn vertical(ui: &mut Ui, text: &str, colour: egui::Color32, font: egui::FontId) {
    let galley = ui.painter().layout_no_wrap(text.into(), font, colour);
    let size = galley.size();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(size.y, size.x), Sense::hover());
    if ui.is_rect_visible(rect) {
        // Turned a quarter clockwise about its top left: it then lies left of where it starts.
        let at = egui::pos2(rect.right(), rect.top());
        ui.painter().add(
            egui::epaint::TextShape::new(at, galley, colour)
                .with_angle(std::f32::consts::FRAC_PI_2),
        );
    }
    let words = text.to_string();
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
}

/// `f` drawn in `rect`, a column the shell laid out, held to it (its padding left for focus rings).
pub fn column<R>(ui: &mut Ui, rect: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    let pad = Tokens::of(ui.ctx()).space.section;
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect.expand(pad).intersect(ui.clip_rect()));
        f(ui)
    })
    .inner
}
