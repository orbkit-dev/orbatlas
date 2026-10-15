//! Queue (docs/ui/redesign.md 5.4; boards `Main`, `States`, `Structures`, `Constants`,
//! `ModuleState`; ATL-55.6): what a workspace lists, in groups, each row its title, the note of
//! what is left of it ("left: argument 2, description"), a tag where it helps and whether it is
//! the one worked on. Above the groups the scope it lists (a set or a library) and the search.
//! Conflicts are the first group and are not drawn when empty; that, and which groups there are,
//! is the caller's: the block draws the groups it is given, in their order. A group shows its
//! first rows and "and N more", which shows the rest; a group folded shows its head and its note
//! only (board `Main`: Later, Ready, Not yours). What is folded and shown is the block's own state,
//! kept in egui's memory under the caller's key (5.3 rule 4). Like every block it takes plain data
//! and returns what the person did.

use egui::{Id, Rect, RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::{Line, Tokens};

/// The mark of a row with a person's note.
pub const NOTE_MARK: &str = "¶";

/// What the mark of a note is found by: its first line after this.
pub fn note_words(first_line: &str) -> String {
    format!("note: {first_line}")
}

/// How many rows a group shows before "and N more" (board `Main`).
pub const FIRST_ROWS: usize = 5;

/// The least room the search text keeps beside its filters; with less, they go under it.
pub const SEARCH_ROOM: f32 = 120.0;
/// What the search field says while empty.
pub const SEARCH_HINT: &str = "a name or a NID";

/// What the person did in the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueueAction {
    /// The row of this key opened.
    Open(String),
    /// The scope's choice of this index picked.
    Scope(usize),
    /// An item of the menu of the scope's choice `choice` picked (another library, another set).
    ScopeItem { choice: usize, item: usize },
    /// The search's text changed to this.
    Search(String),
    /// The view of this index picked (ATL-39's views: no place on the boards yet).
    View(usize),
    /// The platform filter of this index picked (ATL-66.5).
    Platforms(usize),
}

/// How a group's head is drawn: conflicts red, the person's move bright and bold, ready green,
/// what belongs in a header amber and bold, the rest plain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowTone {
    Conflict,
    Move,
    Plain,
    Ready,
    /// What belongs in a header though it is listed here (board `ModuleState`): amber.
    Header,
}

/// One row: its key (what [`QueueAction::Open`] returns), its title, what stands on its right
/// (a library, in a set's scope), its note, a tag, and whether it is the one worked on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueueRow {
    pub key: String,
    pub title: String,
    pub side: Option<String>,
    pub note: String,
    pub tag: Option<String>,
    pub selected: bool,
    /// What the row says on hover: the precise words.
    pub hover: Option<String>,
    /// A person's note on it: the note's first line, said on the hover of its mark
    /// ([`NOTE_MARK`]) at the title's right.
    pub remark: Option<String>,
}

/// One group: its key, title, how many it holds, what it means, its tone, its rows, and whether it
/// opens folded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueGroup {
    pub key: String,
    pub title: String,
    pub count: usize,
    pub note: String,
    pub tone: RowTone,
    pub rows: Vec<QueueRow>,
    pub folded: bool,
    /// Drawn apart, under one line with the groups apart after it (board `Main`: Later, Ready,
    /// Not yours under the person's move).
    pub apart: bool,
}

/// The scope picker of the queue's head: its question, its choices (`set: tiny`, `library:
/// libSceTiny`), the one chosen, each choice's menu (another set, another library; empty for none)
/// and the note under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueScope {
    pub label: String,
    pub choices: Vec<String>,
    pub chosen: usize,
    pub menus: Vec<Vec<String>>,
    /// Whether a choice's menu opens though it is not chosen (several sets: which one is picked
    /// from its menu); else a choice not chosen is chosen by a click, and its menu opens once it is.
    pub menu_first: Vec<bool>,
    pub note: String,
    pub note_hover: Option<String>,
}

/// What a group's fold keeps: open or not, and whether every row is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Fold {
    open: bool,
    all: bool,
}

pub struct Queue<'a> {
    key: &'a str,
    groups: &'a [QueueGroup],
    scope: Option<&'a QueueScope>,
    search: Option<(&'a str, &'a str)>,
    views: Option<(&'a str, &'a [String], usize)>,
    /// ATL-66.5: a second filter beside the view's, where a function is exported.
    platforms: Option<(&'a str, &'a [String], usize)>,
    empty: Option<&'a str>,
    /// What the caller draws between the search and the groups (board `States`: a card that says
    /// why the queue is empty, and the way on).
    between: Option<Between<'a>>,
    /// ATL-84: what the search field says while empty, where it is not a function's name.
    hint: &'a str,
    /// ATL-84: only the rows in view drawn, each other one taking the room it took when drawn.
    in_view: bool,
}

/// What the caller draws between the search and the groups.
type Between<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// The label of a group's head: its title; its count is drawn beside it, and said on hover.
pub fn head_label(title: &str) -> String {
    title.to_string()
}

/// The group `group` of the queue keyed `queue` opened, every row of it shown, as a click on its
/// head opens it (ATL-55.11, board `States`: See what each one needs).
pub fn unfold(ctx: &egui::Context, queue: &str, group: &str) {
    let fid = Id::new(("atlas-ui.queue", queue)).with(("group", group));
    ctx.data_mut(|d| {
        d.insert_temp(
            fid,
            Fold {
                open: true,
                all: true,
            },
        )
    });
}

/// The words under a group whose rows are not all shown.
pub fn more_words(n: usize) -> String {
    format!("and {n} more")
}

impl<'a> Queue<'a> {
    /// The queue keyed by `key` (its workspace's), drawing `groups` in their order.
    pub fn new(key: &'a str, groups: &'a [QueueGroup]) -> Queue<'a> {
        Queue {
            key,
            groups,
            scope: None,
            search: None,
            views: None,
            platforms: None,
            empty: None,
            between: None,
            hint: SEARCH_HINT,
            in_view: false,
        }
    }

    /// ATL-84: what the search field says while empty, in place of [`SEARCH_HINT`].
    pub fn hint(mut self, hint: &'a str) -> Queue<'a> {
        self.hint = hint;
        self
    }

    /// ATL-84: a list of thousands of rows: each row out of view, drawn once at this width, only
    /// takes the room it took, so a frame draws the rows in view alone.
    pub fn rows_in_view(mut self) -> Queue<'a> {
        self.in_view = true;
        self
    }

    /// A picker of views under the search: its label, its choices and the one chosen.
    pub fn views(mut self, label: &'a str, choices: &'a [String], chosen: usize) -> Queue<'a> {
        self.views = Some((label, choices, chosen));
        self
    }

    /// ATL-66.5: a filter by where a function is exported, beside the view's: its label, its
    /// choices (the first every row) and the one chosen.
    pub fn platforms(mut self, label: &'a str, choices: &'a [String], chosen: usize) -> Queue<'a> {
        self.platforms = Some((label, choices, chosen));
        self
    }

    pub fn scope(mut self, scope: Option<&'a QueueScope>) -> Queue<'a> {
        self.scope = scope;
        self
    }

    /// The search: its label (`Find a function or NID`) and the text searched for now.
    pub fn search(mut self, label: &'a str, text: &'a str) -> Queue<'a> {
        self.search = Some((label, text));
        self
    }

    /// What the caller draws between the search and the groups.
    pub fn between(mut self, draw: impl FnOnce(&mut Ui) + 'a) -> Queue<'a> {
        self.between = Some(Box::new(draw));
        self
    }

    /// What it says where no group has a row (a search that finds nothing).
    pub fn empty(mut self, words: Option<&'a str>) -> Queue<'a> {
        self.empty = words;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<QueueAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        let id = Id::new(("atlas-ui.queue", self.key));
        ui.spacing_mut().item_spacing.y = t.space.section;
        if let Some(s) = self.scope {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.small;
                ui.label(
                    RichText::new(&s.label)
                        .font(t.font(t.text.small))
                        .color(c.muted),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let n = s.choices.len().max(1) as f32;
                    let w = ((ui.available_width() - 4.0 * (n - 1.0)) / n).max(40.0);
                    for (i, choice) in s.choices.iter().enumerate() {
                        let on = i == s.chosen;
                        let r = scope_button(ui, choice, on, w);
                        let menu = s.menus.get(i).filter(|m| !m.is_empty());
                        let first = s.menu_first.get(i).copied().unwrap_or(false);
                        let opens = menu.is_some() && (on || first);
                        if r.clicked() && !opens && !on {
                            action = Some(QueueAction::Scope(i));
                        }
                        if let (Some(items), true) = (menu, opens) {
                            // Its menu: another set, another library.
                            let items: Vec<&str> = items.iter().map(String::as_str).collect();
                            if let Some(j) = menu_of(&r, &t, &items, None) {
                                action = Some(QueueAction::ScopeItem { choice: i, item: j });
                            }
                        }
                    }
                });
                let r = ui.add(
                    egui::Label::new(
                        RichText::new(&s.note)
                            .font(t.font(t.text.small))
                            .color(c.soft),
                    )
                    .wrap(),
                );
                if let Some(h) = &s.note_hover {
                    r.on_hover_text(h);
                }
            });
        }
        if let Some((label, text)) = self.search {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    RichText::new(label)
                        .font(t.font(t.text.small))
                        .color(c.muted),
                );
                let mut typed = text.to_string();
                let r = egui::Frame::new()
                    .fill(c.sunken)
                    .stroke(egui::Stroke::new(1.0, c.line))
                    .corner_radius(t.radius.control)
                    .inner_margin(egui::Margin::symmetric(
                        t.space.input.x as i8,
                        t.space.input.y as i8,
                    ))
                    .show(ui, |ui| {
                        // The row as high as its text, as the input alone was.
                        ui.spacing_mut().interact_size.y = 0.0;
                        // ATL-55.13 (docs/ui/redesign.md 12.7): the view picked is a filter inside
                        // the search field, at its right; where the column leaves the text too
                        // little room beside them, the filters go under it, still in the field.
                        let filter = self.views.map(|(_, choices, chosen)| {
                            filter_words(choices.get(chosen).map_or("", String::as_str))
                        });
                        let platform_filter = self.platforms.map(|(_, choices, chosen)| {
                            filter_words(choices.get(chosen).map_or("", String::as_str))
                        });
                        let width_of = |w: &String| {
                            ui.ctx().fonts_mut(|f| {
                                f.layout_no_wrap(w.clone(), t.font(t.text.small), c.muted)
                                    .size()
                                    .x
                            }) + t.space.gap
                        };
                        let filter_w = filter.as_ref().map_or(0.0, width_of)
                            + platform_filter.as_ref().map_or(0.0, width_of);
                        let below = ui.available_width() - filter_w < SEARCH_ROOM;
                        let mut text = |ui: &mut Ui, width: f32| {
                            ui.add(
                                egui::TextEdit::singleline(&mut typed)
                                    .frame(egui::Frame::NONE)
                                    .font(t.font(t.text.body))
                                    .text_color(c.fg)
                                    .hint_text(RichText::new(self.hint).color(c.soft))
                                    .desired_width(width.max(40.0))
                                    .id(id.with("search")),
                            )
                        };
                        let mut filters = |ui: &mut Ui| {
                            if let (Some((label, choices, chosen)), Some(words)) =
                                (self.views, &filter)
                            {
                                if let Some(k) = view_filter(ui, &t, label, words, choices, chosen)
                                {
                                    action = Some(QueueAction::View(k));
                                }
                            }
                            if let (Some((label, choices, chosen)), Some(words)) =
                                (self.platforms, &platform_filter)
                            {
                                if let Some(k) = view_filter(ui, &t, label, words, choices, chosen)
                                {
                                    action = Some(QueueAction::Platforms(k));
                                }
                            }
                        };
                        if below {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = t.space.small;
                                let edit = text(ui, ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = t.space.gap;
                                    filters(ui);
                                });
                                edit
                            })
                            .inner
                        } else {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = t.space.gap;
                                let edit = text(ui, ui.available_width() - filter_w);
                                filters(ui);
                                edit
                            })
                            .inner
                        }
                    })
                    .inner;
                let words = label.to_string();
                r.widget_info(|| WidgetInfo::labeled(WidgetType::TextEdit, true, &words));
                if typed != text {
                    action = Some(QueueAction::Search(typed));
                }
            });
        } else if let Some((label, choices, chosen)) = self.views {
            // No search to sit in: the filter on its own line.
            let words = filter_words(choices.get(chosen).map_or("", String::as_str));
            if let Some(k) = view_filter(ui, &t, label, &words, choices, chosen) {
                action = Some(QueueAction::View(k));
            }
        }

        if let Some(draw) = self.between {
            ui.vertical(|ui| draw(ui));
        }
        let none = self.groups.iter().all(|g| g.rows.is_empty());
        if let (true, Some(words)) = (none, self.empty) {
            ui.add(
                egui::Label::new(RichText::new(words).font(t.font(t.text.body)).color(c.fg)).wrap(),
            );
        }
        let mut first_folded = true; // no group apart drawn yet
        for g in self.groups {
            let fid = id.with(("group", &g.key));
            let mut fold = ui.data(|d| d.get_temp::<Fold>(fid)).unwrap_or(Fold {
                open: !g.folded,
                all: false,
            });
            let mut turned = false;
            // The groups apart share one section under one line (board `Main`).
            let starts_section = g.apart && first_folded;
            if g.apart {
                first_folded = false;
            }
            if starts_section {
                let y = ui.cursor().top() - t.space.section / 2.0 + 2.0;
                ui.painter()
                    .hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, c.line));
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if head(ui, &t, g, fold.open).clicked() {
                    fold.open = !fold.open;
                    turned = true;
                }
                if !g.note.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&g.note)
                                .font(t.font(t.text.small))
                                .color(c.muted),
                        )
                        .wrap(),
                    );
                }
                if !fold.open {
                    return;
                }
                // Its first rows, and the one worked on where it comes later (board `Main`:
                // the rest is "and N more").
                let shown: Vec<&QueueRow> = if fold.all {
                    g.rows.iter().collect()
                } else {
                    g.rows
                        .iter()
                        .enumerate()
                        .filter(|(i, r)| *i < FIRST_ROWS || r.selected)
                        .map(|(_, r)| r)
                        .collect()
                };
                let limit = shown.len();
                for r in shown {
                    // ATL-84: a row out of view, drawn before at this width, only takes its room.
                    let hid = fid.with(("height", &r.key));
                    let width = ui.available_width();
                    if self.in_view {
                        if let Some((w, h)) = ui.data(|d| d.get_temp::<(f32, f32)>(hid)) {
                            let rect = Rect::from_min_size(ui.cursor().min, egui::vec2(w, h));
                            if (w - width).abs() < 0.5 && !ui.is_rect_visible(rect) {
                                ui.allocate_space(egui::vec2(w, h));
                                continue;
                            }
                        }
                    }
                    let drawn = row(ui, &t, r, g.tone);
                    if self.in_view {
                        let h = drawn.rect.height();
                        ui.data_mut(|d| d.insert_temp(hid, (width, h)));
                    }
                    if drawn.clicked() {
                        action = Some(QueueAction::Open(r.key.clone()));
                    }
                }
                let more = g.rows.len().saturating_sub(limit);
                if more > 0 {
                    let words = more_words(more);
                    let shown_all = false;
                    let b = ui.add(
                        egui::Button::new(
                            RichText::new(&words)
                                .font(t.font(t.text.small))
                                .color(c.muted),
                        )
                        .frame(false),
                    );
                    if b.clicked() && !shown_all {
                        fold.all = true;
                        turned = true;
                    }
                }
            });
            if turned {
                ui.data_mut(|d| d.insert_temp(fid, fold));
            }
        }
        action
    }
}

/// A choice of the scope: teal while chosen, outlined else (board `Main`).
fn scope_button(ui: &mut Ui, label: &str, on: bool, width: f32) -> egui::Response {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let (fill, border, text) = if on {
        (c.teal_fill, c.teal_line, c.teal)
    } else {
        (egui::Color32::TRANSPARENT, c.line, c.soft)
    };
    let pad = egui::vec2(8.0, 5.0);
    let galley = ui.painter().layout(
        label.to_string(),
        t.font(t.text.body),
        text,
        width - 2.0 * pad.x,
    );
    let size = egui::vec2(width, galley.size().y + 2.0 * pad.y);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if r.hovered() && !on { c.raised } else { fill };
        p.rect_filled(rect, f32::from(t.radius.control), fill);
        crate::atoms::border(p, rect, t.radius.control, border, Line::Solid);
        let at = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.top() + pad.y);
        p.galley(at, galley, text);
    }
    let words = label.to_string();
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, &words));
    r
}

/// A group's head: its title and, on the right, its count; a click folds it or opens it.
fn head(ui: &mut Ui, t: &Tokens, g: &QueueGroup, open: bool) -> egui::Response {
    let c = &t.colour;
    let (colour, bold) = match g.tone {
        RowTone::Conflict => (c.red_soft, true),
        RowTone::Move => (c.bright, true),
        RowTone::Ready => (c.green, false),
        RowTone::Plain => (c.fg, false),
        RowTone::Header => (c.amber, true),
    };
    let count_colour = if bold { colour } else { c.muted };
    let font = if bold {
        t.bold_in(ui.ctx(), t.text.body)
    } else {
        t.font(t.text.body)
    };
    let width = ui.available_width();
    let title = ui
        .painter()
        .layout_no_wrap(g.title.clone(), font.clone(), colour);
    let count = ui
        .painter()
        .layout_no_wrap(g.count.to_string(), font, count_colour);
    let h = title.size().y.max(count.size().y);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.galley(rect.min, title, colour);
        p.galley(
            egui::pos2(rect.right() - count.size().x, rect.top()),
            count,
            count_colour,
        );
    }
    let words = head_label(&g.title);
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, open, &words));
    let n = g.count;
    r.on_hover_text(if open {
        format!("{n} · fold the group")
    } else {
        format!("{n} · show its rows")
    })
}

/// A row: its title and its side on the first line, its note and its tag under it; teal while it
/// is the one worked on, red in the conflicts.
fn row(ui: &mut Ui, t: &Tokens, r: &QueueRow, tone: RowTone) -> egui::Response {
    let c = &t.colour;
    let pad = egui::vec2(9.0, 7.0);
    let width = ui.available_width();
    let inner = (width - 2.0 * pad.x).max(20.0);
    let p = ui.painter().clone();
    let side = r
        .side
        .as_ref()
        .map(|s| p.layout_no_wrap(s.clone(), t.font(t.text.small), c.blue));
    let side_w = side.as_ref().map_or(0.0, |g| g.size().x + t.space.gap);
    // A person's note: its mark at the title's right, before the side.
    let mark = r
        .remark
        .as_ref()
        .map(|_| p.layout_no_wrap(NOTE_MARK.into(), t.font(t.text.small), c.teal));
    let mark_w = mark.as_ref().map_or(0.0, |g| g.size().x + t.space.gap);
    let title = p.layout(
        r.title.clone(),
        t.font(t.text.body),
        c.bright,
        (inner - side_w - mark_w).max(20.0),
    );
    let note_colour = if tone == RowTone::Conflict {
        c.red_soft
    } else if tone == RowTone::Ready && r.selected {
        c.green
    } else {
        c.soft
    };
    let tag = r
        .tag
        .as_ref()
        .map(|s| p.layout_no_wrap(s.clone(), t.font(t.text.small), c.amber));
    let note = (!r.note.is_empty())
        .then(|| p.layout(r.note.clone(), t.font(t.text.small), note_colour, inner));
    // The tag on a line of its own under the note.
    let tag_h = tag
        .as_ref()
        .map_or(0.0, |g| g.size().y + 2.0 + t.space.tight + 2.0);
    let note_h = note.as_ref().map_or(0.0, |g| g.size().y) + tag_h;
    let gap = if note_h > 0.0 { t.space.tight } else { 0.0 };
    let height = 2.0 * pad.y + title.size().y + gap + note_h;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let note_rect = Rect::from_min_size(
        egui::pos2(
            rect.left() + pad.x,
            rect.top() + pad.y + title.size().y + gap,
        ),
        egui::vec2(inner, note_h),
    );
    let mark_rect = mark.as_ref().map(|m| {
        let at = egui::pos2(
            rect.right() - pad.x - side_w - m.size().x,
            rect.top() + pad.y + (title.size().y - m.size().y) / 2.0,
        );
        Rect::from_min_size(at, m.size())
    });
    if ui.is_rect_visible(rect) {
        let (fill, border) = match (tone, r.selected) {
            (RowTone::Conflict, _) => (c.red_fill, c.red_line),
            (_, true) => (c.teal_fill, c.teal_line),
            (_, false) if resp.hovered() => (c.raised, egui::Color32::TRANSPARENT),
            _ => (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT),
        };
        p.rect_filled(rect, f32::from(t.radius.control), fill);
        if border != egui::Color32::TRANSPARENT {
            crate::atoms::border(&p, rect, t.radius.control, border, Line::Solid);
        }
        let top = rect.min + pad;
        let title_h = title.size().y;
        p.galley(top, title, c.bright);
        if let Some(s) = side {
            let at = egui::pos2(
                rect.right() - pad.x - s.size().x,
                top.y + (title_h - s.size().y) / 2.0,
            );
            p.galley(at, s, c.blue);
        }
        if let (Some(m), Some(at)) = (mark, mark_rect) {
            p.galley(at.min, m, c.teal);
        }
        let mut below = note_rect.min;
        if let Some(n) = note {
            below.y += n.size().y + t.space.tight + 2.0;
            p.galley(note_rect.min, n, note_colour);
        }
        if let Some(g) = tag {
            let size = g.size() + 2.0 * t.space.tag + egui::vec2(2.0, 2.0);
            let at = below;
            let tr = Rect::from_min_size(at, size);
            crate::atoms::border(&p, tr, t.radius.tag, c.amber, Line::Dashed);
            p.galley(at + t.space.tag + egui::vec2(1.0, 1.0), g, c.amber);
        }
    }
    let words = r.title.clone();
    let on = r.selected;
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, &words));
    // The note and the tag, findable by their words as the row draws them.
    for (i, text) in [Some(&r.note), r.tag.as_ref()]
        .into_iter()
        .flatten()
        .enumerate()
    {
        if text.is_empty() {
            continue;
        }
        let n = ui.interact(note_rect, resp.id.with(("note", i)), Sense::hover());
        let words = text.clone();
        n.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
    }
    // The note's mark: its first line on hover, in place of the row's, findable by it.
    let mut on_mark = false;
    if let (Some(first), Some(at)) = (&r.remark, mark_rect) {
        let words = note_words(first);
        let m = ui.interact(at, resp.id.with("remark"), Sense::hover());
        m.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
        on_mark = m.hovered();
        m.on_hover_text(first);
    }
    match &r.hover {
        Some(h) if !on_mark => resp.on_hover_text(h),
        _ => resp,
    }
}

/// The words of the view filter in the search field: the view shown and ▾.
pub fn filter_words(view: &str) -> String {
    format!("{view} ▾")
}

/// The view filter at the search field's right (ATL-55.13, 12.7): the view shown, muted while it
/// is the first (every row), teal once another narrows the queue; a click lists the views in a
/// menu as the boards draw one. The view picked.
fn view_filter(
    ui: &mut Ui,
    t: &Tokens,
    label: &str,
    words: &str,
    choices: &[String],
    chosen: usize,
) -> Option<usize> {
    let c = &t.colour;
    let ink = if chosen == 0 { c.muted } else { c.teal };
    let r = ui.add(
        egui::Label::new(RichText::new(words).font(t.font(t.text.small)).color(ink))
            .selectable(false)
            .sense(Sense::click()),
    );
    let shown = choices.get(chosen).cloned().unwrap_or_default();
    let named = label.to_string();
    r.widget_info(|| {
        let mut info = WidgetInfo::labeled(WidgetType::ComboBox, true, &named);
        info.current_text_value = Some(shown.clone());
        info
    });
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let items: Vec<&str> = choices.iter().map(String::as_str).collect();
    menu_of(&r, t, &items, Some(chosen))
}

/// The menu a click on `r` opens, as the boards draw a menu (a raised card, its rows, the one
/// chosen in teal): the row picked, where one was.
pub fn menu_of(
    r: &egui::Response,
    t: &Tokens,
    items: &[&str],
    chosen: Option<usize>,
) -> Option<usize> {
    let c = &t.colour;
    let mut picked = None;
    egui::Popup::menu(r)
        .frame(
            egui::Frame::new()
                .fill(c.menu)
                .stroke(egui::Stroke::new(1.0, c.line_strong))
                .corner_radius(f32::from(t.radius.card))
                .inner_margin(egui::Margin::symmetric(0, 4)),
        )
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = items
                .iter()
                .map(|i| {
                    ui.ctx().fonts_mut(|f| {
                        f.layout_no_wrap(i.to_string(), t.font(t.text.body), c.fg)
                            .size()
                            .x
                    })
                })
                .fold(120.0, f32::max)
                + 2.0 * t.space.item.x;
            for (k, item) in items.iter().enumerate() {
                let on = chosen == Some(k);
                let height = t.text.body + 2.0 * t.space.item.y + 2.0;
                let (rect, row) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
                if row.hovered() {
                    ui.painter().rect_filled(rect, 0.0, c.raised);
                }
                ui.painter().text(
                    egui::pos2(rect.left() + t.space.item.x, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    *item,
                    t.font(t.text.body),
                    if on { c.teal } else { c.fg },
                );
                let label = item.to_string();
                row.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, on, &label));
                if row.clicked() {
                    picked = Some(k);
                    ui.close();
                }
            }
        });
    picked.filter(|k| chosen != Some(*k))
}
