//! CodeView (docs/ui/redesign.md 5.4, 5.5, boards `Main` and `CodePanel`, ATL-55.7): the code,
//! line by line in its box, its tokens coloured by kind, its lines marked (the current step's
//! places, the lines changed by the last edit, the lines a pending edit will change, a selection),
//! folds drawn as one line that says how many lines it folds, Find's matches, a brace's other end,
//! and a bar under a selection. It returns what the pointer did, never acting: the view turns it
//! into an action and the app applies it.
//!
//! A line is one `LayoutJob`, made once and kept until its tokens or their looks change (egui's
//! own cache lays a job out once while the fonts stay); only the rows in view are drawn (the
//! scroll area's viewport), each token sensing the pointer under its own name, which is what the
//! tests find it by.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{Id, Pos2, Rect, Sense, Ui};

use crate::atoms::{Button, ButtonKind};
use crate::theme::{Line, Tokens};

/// How a token is coloured: by what it is (the boards' code colours).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    Plain,
    Type,
    /// A call, a function's name.
    Call,
    Keyword,
    Constant,
    Comment,
    Global,
    /// Read only: a library nothing measures (board `CodePanel`).
    Muted,
}

/// How a token is drawn besides its colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Look {
    #[default]
    Plain,
    /// The token selected.
    Selected,
    /// The token whose menu is open.
    Menu,
    /// A match Find found.
    Found,
    /// The match Find is on.
    FoundCurrent,
    /// Inside text selected by a drag.
    Range,
    /// A brace of the selected line, or its match.
    Brace,
    /// Changed by the last edit, or will change if the pending one is applied, on a line that
    /// keeps its shape: the token alone is marked.
    Changed,
    /// A renamed identifier in a review, underlined even without pointer hover.
    Renamed,
    /// A renamed identifier whose choice is selected.
    RenamedSelected,
}

/// What a line is marked as (the boards' line colours).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mark {
    #[default]
    None,
    /// A place of the current step (board `Main`: every use of the argument the step names).
    Step,
    /// Changed by the last edit.
    Changed,
    /// Will change if the pending edit is applied (the code is its preview, board `Local`).
    WillChange,
    /// orbatlas's own comment, whose words the edit changed: marked at the line's edge, apart
    /// from the code.
    Said,
    /// In the text selected.
    Selected,
    /// A line Show every use marked.
    Uses,
    /// The line of the token selected, or of Find's match.
    Current,
    /// The line clicked on the other side, the C or the assembly beside it, or the instructions
    /// it came from (board `Assembly`, ATL-55.8): outlined.
    Linked,
}

/// One token of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CodeToken<'a> {
    pub text: &'a str,
    pub ink: Ink,
    pub look: Look,
    /// It has a card or a menu worth pointing at: underlined under the pointer.
    pub link: bool,
}

/// What kind a row is: its height follows from it, so the view lays every row out before it
/// draws the few in view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowKind {
    Line,
    Fold,
    /// The bar under a selection.
    Bar,
}

/// A row as drawn.
#[derive(Clone, Debug)]
pub enum Row<'a> {
    Line {
        /// Its number in the code, 1-based.
        number: usize,
        tokens: Vec<CodeToken<'a>>,
        mark: Mark,
        /// A note after the line, amber, clickable: "closes on line 21".
        tag: Option<String>,
    },
    /// A fold's line: "▸ the compiler's stack check · 6 lines folded".
    Fold { label: String, folded: bool },
    /// The bar under a selection: what it says, its buttons.
    Bar { text: String, buttons: Vec<&'a str> },
}

/// What the pointer did on the code this frame.
#[derive(Debug)]
pub struct CodeOutput {
    /// Where the rows are drawn (the scroll area's inner rect).
    pub area: Rect,
    /// A token clicked: its row and its index.
    pub clicked: Option<(usize, usize)>,
    /// A right click: its row, the token where it was on one, and where.
    pub secondary: Option<(usize, Option<usize>, Pos2)>,
    /// The token under the pointer, and where it is.
    pub hovered: Option<(usize, usize, Rect)>,
    /// A fold's line clicked: its row.
    pub toggled: Option<usize>,
    /// A button of the bar: its index.
    pub bar: Option<usize>,
    /// A line's tag clicked: its row.
    pub tag: Option<usize>,
    /// Where each token drawn is: its row, its index.
    pub rects: Vec<((usize, usize), Rect)>,
    /// The rows drawn this frame.
    pub drawn: std::ops::Range<usize>,
}

impl Default for CodeOutput {
    fn default() -> CodeOutput {
        CodeOutput {
            area: Rect::NOTHING,
            clicked: None,
            secondary: None,
            hovered: None,
            toggled: None,
            bar: None,
            tag: None,
            rects: Vec::new(),
            drawn: 0..0,
        }
    }
}

/// A line's job, and what it was made from.
type Laid = (u64, Arc<LayoutJob>);

/// The view's own memory: each line's job, by row, and the key it was made with.
#[derive(Clone, Default)]
struct Cache {
    lines: HashMap<usize, Laid>,
    /// The width of a character and the tokens it was measured with.
    char_width: Option<(u64, f32)>,
}

pub struct CodeView<'a> {
    id: Id,
    kinds: &'a [RowKind],
    columns: usize,
    scroll_to: Option<usize>,
    reader_scroll: bool,
    max_height: Option<f32>,
    footer: Option<&'a str>,
    notes: Option<Notes<'a>>,
}

/// A column of notes beside the lines (board `Assembly`, ATL-59.16): each row's note, drawn
/// `at` characters from where the lines start, under a head naming both columns.
#[derive(Clone, Copy, Debug)]
pub struct Notes<'a> {
    pub at: usize,
    pub notes: &'a [String],
    pub head: (&'a str, &'a str),
}

/// The gutter: its padding on the left, the number's width, the gap after it.
const PAD: f32 = 10.0;
const NUMBER: f32 = 20.0;
const GAP: f32 = 14.0;
/// The width under which the bar of a selection takes two rows.
const BAR_ONE_ROW: f32 = 620.0;

impl<'a> CodeView<'a> {
    /// The view keyed by `id` (the function shown), whose rows are of `kinds`, the longest line
    /// `columns` characters.
    pub fn new(id: Id, kinds: &'a [RowKind], columns: usize) -> CodeView<'a> {
        CodeView {
            id,
            kinds,
            columns,
            scroll_to: None,
            reader_scroll: false,
            max_height: None,
            footer: None,
            notes: None,
        }
    }

    /// A column of notes beside the lines, its head over both (board `Assembly`).
    pub fn notes(mut self, notes: Option<Notes<'a>>) -> CodeView<'a> {
        self.notes = notes;
        self
    }

    /// Keep scrolling with this reader when it moves between UI parents.
    pub fn reader_scroll(mut self) -> Self {
        self.reader_scroll = true;
        self
    }

    /// The row scrolled into the middle of the view this frame.
    pub fn scroll_to(mut self, row: Option<usize>) -> CodeView<'a> {
        self.scroll_to = row;
        self
    }

    /// The box no taller than this; as tall as the code otherwise, up to the room it has.
    pub fn max_height(mut self, height: Option<f32>) -> CodeView<'a> {
        self.max_height = height;
        self
    }

    /// A note under the code, inside its box, under a line (board `CodePanel`).
    pub fn footer(mut self, footer: Option<&'a str>) -> CodeView<'a> {
        self.footer = footer;
        self
    }

    /// The height of a line of code.
    pub fn line_height(t: &Tokens) -> f32 {
        (t.text.code * 1.5 + 2.0).round()
    }

    /// A row's height; the bar under a selection takes two rows where the view is narrower than
    /// its words and buttons in one.
    fn height(t: &Tokens, kind: RowKind, width: f32) -> f32 {
        let line = Self::line_height(t);
        match kind {
            RowKind::Line => line,
            RowKind::Fold => line + 6.0,
            RowKind::Bar if width < BAR_ONE_ROW => 2.0 * t.space.control + 6.0,
            RowKind::Bar => t.space.control + 4.0,
        }
    }

    /// The x where a line's text starts, from the box's left.
    pub fn text_x() -> f32 {
        PAD + NUMBER + GAP
    }

    /// The rows drawn, `row(i)` asked of those in view alone; what the pointer did.
    pub fn show(self, ui: &mut Ui, mut row: impl FnMut(usize) -> Row<'a>) -> CodeOutput {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let font = t.font(t.text.code);
        let mut cache: Cache = ui
            .ctx()
            .data_mut(|d| d.get_temp::<Cache>(self.id))
            .unwrap_or_default();
        let font_key = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            t.text.code.to_bits().hash(&mut h);
            h.finish()
        };
        let char_width = match cache.char_width {
            Some((k, w)) if k == font_key => w,
            _ => {
                let w = ui.ctx().fonts_mut(|f| f.glyph_width(&font, 'x'));
                cache.char_width = Some((font_key, w));
                cache.lines.clear();
                w
            }
        };
        // Where each row starts, and the whole height.
        let mut tops = Vec::with_capacity(self.kinds.len() + 1);
        let mut y = 0.0;
        let width = ui.available_width();
        for k in self.kinds {
            tops.push(y);
            y += Self::height(&t, *k, width);
        }
        tops.push(y);
        let content = egui::vec2(
            Self::text_x() + self.columns as f32 * char_width + 2.0 * PAD + 24.0,
            y,
        );
        let mut out = CodeOutput::default();
        let line_h = Self::line_height(&t);
        let frame = egui::Frame::new()
            .fill(c.bg)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(f32::from(t.radius.frame))
            .inner_margin(egui::Margin::symmetric(0, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // The columns' head, over the lines and the notes.
                if let Some(n) = &self.notes {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), line_h),
                        Sense::hover(),
                    );
                    let p = ui.painter().clone();
                    for (k, (x, text)) in [
                        (Self::text_x(), n.head.0),
                        (Self::text_x() + n.at as f32 * char_width, n.head.1),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let at = p.text(
                            rect.left_center() + egui::vec2(x, 0.0),
                            egui::Align2::LEFT_CENTER,
                            text,
                            t.font(t.text.small),
                            c.muted,
                        );
                        let r = ui.interact(at, self.id.with(("head", k)), Sense::hover());
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text)
                        });
                    }
                }
                let salt = self.id.with("scroll");
                let memory = self.id.with("reader-scroll");
                if self.reader_scroll {
                    if let Some(state) = egui::scroll_area::State::load(ui.ctx(), memory) {
                        state.store(ui.ctx(), ui.make_persistent_id(egui::IdSalt::new(salt)));
                    }
                }
                let mut area = egui::ScrollArea::both()
                    .id_salt(salt)
                    .auto_shrink([false, true])
                    .scroll_source(egui::containers::scroll_area::ScrollSource {
                        drag: egui::containers::scroll_area::DragScroll::Never,
                        ..Default::default()
                    });
                if let Some(h) = self.max_height {
                    area = area.max_height(h);
                }
                let mut target = None;
                if let Some(r) = self.scroll_to.filter(|r| *r < self.kinds.len()) {
                    target = Some(r);
                }
                // Room under the last line for the scroll bar, where the lines are wider than
                // the box: it never covers a line.
                let bar = ui.spacing().scroll.bar_width + ui.spacing().scroll.bar_outer_margin;
                let wide = content.x > ui.available_width();
                let shown = area.show_viewport(ui, |ui, viewport| {
                    let room = if wide { bar } else { 0.0 };
                    ui.set_min_size(
                        (content + egui::vec2(0.0, room))
                            .max(egui::vec2(ui.available_width(), 0.0)),
                    );
                    if let Some(r) = target {
                        let at = tops[r];
                        let rect = Rect::from_min_size(
                            ui.min_rect().min + egui::vec2(0.0, at),
                            egui::vec2(1.0, line_h),
                        );
                        ui.scroll_to_rect(rect, Some(egui::Align::Center));
                    }
                    let first = tops
                        .partition_point(|top| *top <= viewport.min.y)
                        .saturating_sub(1);
                    let last = tops
                        .partition_point(|top| *top < viewport.max.y)
                        .min(self.kinds.len());
                    out.drawn = first..last;
                    let origin = ui.min_rect().min;
                    let width = ui.available_width().max(content.x);
                    for i in first..last {
                        let rect = Rect::from_min_size(
                            origin + egui::vec2(0.0, tops[i]),
                            egui::vec2(width, tops[i + 1] - tops[i]),
                        );
                        match row(i) {
                            Row::Line {
                                number,
                                tokens,
                                mark,
                                tag,
                            } => {
                                self.line(
                                    ui, &t, &mut cache, &mut out, i, rect, number, &tokens, mark,
                                    tag, char_width,
                                );
                                self.note(ui, &t, i, rect, char_width);
                            }
                            Row::Fold { label, folded } => {
                                let at = Rect::from_min_size(
                                    rect.min + egui::vec2(Self::text_x() + 2.0, 3.0),
                                    egui::vec2(
                                        (label.chars().count() as f32 + 2.0)
                                            * ui.ctx().fonts_mut(|f| {
                                                f.glyph_width(&t.font(t.text.small), 'x')
                                            })
                                            + 16.0,
                                        rect.height() - 6.0,
                                    ),
                                );
                                let r = ui.interact(at, self.id.with(("fold", i)), Sense::click());
                                let p = ui.painter();
                                if r.hovered() {
                                    p.rect_filled(at, f32::from(t.radius.control), c.raised);
                                }
                                crate::atoms::border(
                                    p,
                                    at,
                                    t.radius.control,
                                    c.line_strong,
                                    Line::Dashed,
                                );
                                let mark = if folded { '▸' } else { '▾' };
                                let text = format!("{mark} {label}");
                                p.text(
                                    at.left_center() + egui::vec2(8.0, 0.0),
                                    egui::Align2::LEFT_CENTER,
                                    &text,
                                    t.font(t.text.small),
                                    c.soft,
                                );
                                r.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &text)
                                });
                                if r.clicked() {
                                    out.toggled = Some(i);
                                }
                            }
                            Row::Bar { text, buttons } => {
                                let at = Rect::from_min_max(
                                    rect.min + egui::vec2(Self::text_x() + 2.0, 2.0),
                                    egui::pos2(
                                        (rect.min.x + ui.clip_rect().width() - 12.0)
                                            .max(rect.min.x + 200.0),
                                        rect.max.y - 2.0,
                                    ),
                                );
                                let p = ui.painter();
                                p.rect_filled(at, f32::from(t.radius.frame), c.bg);
                                crate::atoms::border(
                                    p,
                                    at,
                                    t.radius.frame,
                                    c.teal_line,
                                    Line::Solid,
                                );
                                let mut child = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(at.shrink2(egui::vec2(8.0, 3.0)))
                                        .layout(
                                            egui::Layout::left_to_right(egui::Align::Center)
                                                .with_main_wrap(true),
                                        ),
                                );
                                child.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                                child.label(
                                    egui::RichText::new(&text)
                                        .font(t.font(t.text.small))
                                        .color(c.teal),
                                );
                                for (k, b) in buttons.iter().enumerate() {
                                    if child
                                        .add(Button::new(b, ButtonKind::Secondary).small())
                                        .clicked()
                                    {
                                        out.bar = Some(k);
                                    }
                                }
                            }
                        }
                    }
                });
                if self.reader_scroll {
                    shown.state.store(ui.ctx(), memory);
                }
                out.area = shown.inner_rect;
                if let Some(f) = self.footer {
                    let top = ui.cursor().top() + 4.0;
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        top,
                        egui::Stroke::new(1.0, c.line),
                    );
                    ui.add_space(4.0 + 8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(f)
                                    .font(t.font(t.text.small))
                                    .color(c.muted),
                            )
                            .wrap(),
                        );
                    });
                }
            });
        let _ = frame;
        // Lines far from the view are dropped from the cache, so it stays the size of a screen.
        let keep = out.drawn.clone();
        cache
            .lines
            .retain(|i, _| *i + 200 >= keep.start && *i <= keep.end + 200);
        ui.ctx().data_mut(|d| d.insert_temp(self.id, cache));
        out
    }

    /// Row `i`'s note, in the notes' column, found by its words.
    fn note(&self, ui: &mut Ui, t: &Tokens, i: usize, rect: Rect, char_width: f32) {
        let Some(n) = &self.notes else { return };
        let Some(note) = n.notes.get(i).filter(|s| !s.is_empty()) else {
            return;
        };
        let g = ui
            .ctx()
            .fonts_mut(|f| f.layout_no_wrap(note.clone(), t.font(t.text.code), t.colour.soft));
        let at = egui::pos2(
            rect.min.x + Self::text_x() + n.at as f32 * char_width,
            rect.center().y - g.size().y / 2.0,
        );
        let r = ui.interact(
            Rect::from_min_size(at, g.size()),
            self.id.with(("note", i)),
            Sense::hover(),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, note));
        ui.painter().galley(at, g, t.colour.soft);
    }

    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        ui: &mut Ui,
        t: &Tokens,
        cache: &mut Cache,
        out: &mut CodeOutput,
        i: usize,
        rect: Rect,
        number: usize,
        tokens: &[CodeToken<'_>],
        mark: Mark,
        tag: Option<String>,
        char_width: f32,
    ) {
        let c = &t.colour;
        let fill = match mark {
            Mark::None => None,
            Mark::Step => Some(c.mark_will_change),
            Mark::Changed | Mark::WillChange => Some(c.mark_changed),
            Mark::Said => None,
            Mark::Selected => Some(c.teal_fill),
            Mark::Uses => Some(c.mark_selected),
            Mark::Current => Some(c.line_current),
            Mark::Linked => Some(c.line_current),
        };
        let p = ui.painter().clone();
        if let Some(f) = fill {
            p.rect_filled(rect, 0.0, f);
        }
        if mark == Mark::Said {
            let edge = Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
            p.rect_filled(edge, 0.0, c.green);
        }
        if mark == Mark::Linked {
            p.rect_stroke(
                rect.shrink(0.5),
                0.0,
                egui::Stroke::new(1.0, c.teal),
                egui::StrokeKind::Inside,
            );
        }
        p.text(
            rect.left_center() + egui::vec2(PAD + NUMBER, 0.0),
            egui::Align2::RIGHT_CENTER,
            number.to_string(),
            t.font(t.text.code),
            c.dim,
        );
        // The line's galley, laid out again only when its tokens or their looks changed.
        let key = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for tok in tokens {
                tok.text.hash(&mut h);
                tok.ink.hash(&mut h);
                tok.look.hash(&mut h);
            }
            (mark == Mark::Selected).hash(&mut h);
            h.finish()
        };
        let job = match cache.lines.get(&i) {
            Some((k, j)) if *k == key => j.clone(),
            _ => {
                let mut job = LayoutJob::default();
                for tok in tokens {
                    let colour = match tok.ink {
                        Ink::Plain => c.fg,
                        Ink::Type => c.blue,
                        Ink::Call => c.green,
                        Ink::Keyword => c.teal,
                        Ink::Constant => c.purple,
                        Ink::Comment => c.dim,
                        Ink::Global => c.amber,
                        Ink::Muted => c.soft,
                    };
                    let (colour, background) = match tok.look {
                        Look::Plain if mark == Mark::Selected => {
                            (c.bright, egui::Color32::TRANSPARENT)
                        }
                        Look::Plain => (colour, egui::Color32::TRANSPARENT),
                        Look::Selected | Look::RenamedSelected => (c.bright, c.teal_fill),
                        Look::Menu | Look::Range => (colour, c.teal_fill),
                        Look::Found | Look::Brace => (c.bright, c.found),
                        Look::FoundCurrent => (c.sunken, c.amber),
                        Look::Changed => (colour, c.mark_changed),
                        Look::Renamed => (colour, egui::Color32::TRANSPARENT),
                    };
                    job.append(
                        tok.text,
                        0.0,
                        egui::TextFormat {
                            font_id: t.font(t.text.code),
                            color: colour,
                            background,
                            underline: if matches!(tok.look, Look::Renamed | Look::RenamedSelected)
                            {
                                egui::Stroke::new(1.0, c.teal)
                            } else {
                                egui::Stroke::NONE
                            },
                            ..Default::default()
                        },
                    );
                }
                let job = Arc::new(job);
                cache.lines.insert(i, (key, job.clone()));
                job
            }
        };
        let galley = ui.ctx().fonts_mut(|f| f.layout_job((*job).clone()));
        let text_at = egui::pos2(
            rect.min.x + Self::text_x(),
            rect.center().y - galley.size().y / 2.0,
        );
        p.galley(text_at, galley.clone(), c.fg);
        // The line's own sense, under its tokens' (sensed after it, so they win where they are):
        // a right click away from a token opens the line's menu.
        let line = ui.interact(rect, self.id.with(("line", i)), Sense::click());
        // Each token senses the pointer under its own name.
        let glyphs = galley
            .rows
            .first()
            .map(|r| r.glyphs.as_slice())
            .unwrap_or(&[]);
        let x_of = |k: usize| glyphs.get(k).map_or(k as f32 * char_width, |g| g.pos.x);
        let mut at = 0usize;
        let mut end_x = text_at.x;
        for (j, tok) in tokens.iter().enumerate() {
            let n = tok.text.chars().count();
            let (x0, x1) = (x_of(at), x_of(at + n));
            at += n;
            let r = Rect::from_min_max(
                egui::pos2(text_at.x + x0, rect.top()),
                egui::pos2(text_at.x + x1, rect.bottom()),
            );
            end_x = r.right();
            out.rects.push(((i, j), r));
            if tok.text.trim().is_empty() {
                continue;
            }
            let resp = ui.interact(r, self.id.with(("tok", i, j)), Sense::click());
            let label = tok.text.trim().to_string();
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label));
            if resp.clicked() {
                out.clicked = Some((i, j));
            }
            if resp.secondary_clicked() {
                let pos = resp.interact_pointer_pos().unwrap_or(r.left_bottom());
                out.secondary = Some((i, Some(j), pos));
            }
            if resp.hovered() {
                out.hovered = Some((i, j, r));
                if tok.link {
                    p.hline(
                        r.x_range(),
                        r.bottom() - 3.0,
                        egui::Stroke::new(1.0, c.muted),
                    );
                }
            }
        }
        // A right click on the line away from its tokens: the line's own menu.
        if out.secondary.is_none() && line.secondary_clicked() {
            let pos = line.interact_pointer_pos().unwrap_or(rect.left_bottom());
            out.secondary = Some((i, None, pos));
        }
        if let Some(tag) = tag {
            let g = ui
                .ctx()
                .fonts_mut(|f| f.layout_no_wrap(tag.clone(), t.font(t.text.small), c.amber));
            let at = Rect::from_min_size(
                egui::pos2(end_x + 10.0, rect.center().y - g.size().y / 2.0 - 1.0),
                g.size() + egui::vec2(2.0 * t.space.tag.x, 2.0),
            );
            let r = ui.interact(at, self.id.with(("tag", i)), Sense::click());
            crate::atoms::border(&p, at, t.radius.tag, c.amber_line, Line::Solid);
            p.galley(at.min + egui::vec2(t.space.tag.x, 1.0), g, c.amber);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &tag));
            if r.clicked() {
                out.tag = Some(i);
            }
        }
    }
}

/// Find's bar (board `CodePanel`): the query, "3 of 7", the way up and down, where it looks, Esc.
pub struct FindBar<'a> {
    id: Id,
    count: usize,
    current: Option<usize>,
    focus: bool,
    scopes: [(&'a str, Option<&'a str>); 2],
    /// Where it looks: this function (0) or the whole library (1, ATL-59.12).
    scope: usize,
}

/// What the person did in Find's bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindAction {
    Typed(String),
    Next,
    Previous,
    Close,
    /// Where it looks chosen: the whole library (`true`) or this function (ATL-59.12).
    Library(bool),
}

/// The labels of Find's buttons.
pub const PREVIOUS_MATCH: &str = "Previous match";
pub const NEXT_MATCH: &str = "Next match";
/// What Find's note says under the bar.
pub const FIND_NOTE: &str =
    "Enter: next · Shift+Enter: previous · to find a function by name, use Ctrl+K";

impl<'a> FindBar<'a> {
    /// The bar keyed by `id`, `count` matches, the one it is on.
    pub fn new(id: Id, count: usize, current: Option<usize>) -> FindBar<'a> {
        FindBar {
            id,
            count,
            current,
            focus: false,
            scopes: [("this function", None), ("whole library", None)],
            scope: 0,
        }
    }

    /// It looks in the whole library (ATL-59.12): its count is not drawn, the library's search
    /// says what it found.
    pub fn whole_library(mut self, on: bool) -> FindBar<'a> {
        self.scope = usize::from(on);
        self
    }

    /// Its field takes the keyboard this frame.
    pub fn focus(mut self, focus: bool) -> FindBar<'a> {
        self.focus = focus;
        self
    }

    /// Why the whole library cannot be searched yet, where it cannot.
    pub fn library(mut self, why_not: Option<&'a str>) -> FindBar<'a> {
        self.scopes[1].1 = why_not;
        self
    }

    pub fn show(self, ui: &mut Ui, query: &str) -> Option<FindAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            ui.label(
                egui::RichText::new("Find")
                    .font(t.font(t.text.body))
                    .color(c.muted),
            );
            let mut text = query.to_string();
            let frame = egui::Frame::new()
                .fill(c.sunken)
                .stroke(egui::Stroke::new(1.0, c.teal))
                .corner_radius(f32::from(t.radius.control))
                .inner_margin(egui::Margin::symmetric(8, 5));
            // The query takes what the bar's other parts leave (board `CodePanel`).
            let width = (ui.available_width() - 470.0).clamp(80.0, 240.0);
            let r = egui::TextEdit::singleline(&mut text)
                .id(self.id.with("query"))
                .font(t.font(t.text.body))
                .text_color(c.bright)
                .frame(frame)
                .desired_width(width)
                .show(ui)
                .response
                .response;
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "find"));
            if self.focus {
                r.request_focus();
            }
            if r.changed() {
                action = Some(FindAction::Typed(text.clone()));
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (r.has_focus() || r.lost_focus()) && enter {
                let back = ui.input(|i| i.modifiers.shift);
                action = Some(if back {
                    FindAction::Previous
                } else {
                    FindAction::Next
                });
                r.request_focus();
            }
            if (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                action = Some(FindAction::Close);
            }
            if !query.trim().is_empty() && self.scope == 0 {
                let words = match (self.count, self.current) {
                    (0, _) => "none found".to_string(),
                    (n, Some(k)) => format!("{} of {n}", k + 1),
                    (n, None) => format!("{n} found"),
                };
                ui.label(
                    egui::RichText::new(words)
                        .font(t.font(t.text.body))
                        .color(c.bright),
                );
            }
            for (label, words, act) in [
                (PREVIOUS_MATCH, "↑", FindAction::Previous),
                (NEXT_MATCH, "↓", FindAction::Next),
            ] {
                let b = ui.add(Button::new(words, ButtonKind::Secondary).small());
                b.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
                if b.clicked() {
                    action = Some(act);
                }
            }
            for (k, (scope, why)) in self.scopes.iter().enumerate() {
                let on = k == self.scope;
                let kind = if on {
                    ButtonKind::Proposal
                } else {
                    ButtonKind::Secondary
                };
                let b = ui.add(Button::new(scope, kind).small().enabled(why.is_none()));
                if b.clicked() && !on {
                    action = Some(FindAction::Library(k == 1));
                }
                if let Some(w) = why {
                    b.on_disabled_hover_text(*w);
                }
            }
            if ui
                .add(Button::new("Esc", ButtonKind::Secondary).small())
                .clicked()
            {
                action = Some(FindAction::Close);
            }
        });
        action
    }
}

/// The head of the code after a call followed (board `CodePanel`): Back with its key, and the way
/// here, the function read last and bold. Whether Back was clicked.
pub struct CodeHead<'a> {
    crumbs: &'a [&'a str],
    here: &'a str,
    key: &'a str,
    back: bool,
}

/// The words of Back (board `CodePanel`).
pub const BACK: &str = "← Back";

impl<'a> CodeHead<'a> {
    /// The way here: the functions left, the first first, and the one read now.
    pub fn new(crumbs: &'a [&'a str], here: &'a str) -> CodeHead<'a> {
        CodeHead {
            crumbs,
            here,
            key: "Alt+←",
            back: true,
        }
    }

    /// Back's key, in words.
    pub fn key(mut self, key: &'a str) -> CodeHead<'a> {
        self.key = key;
        self
    }

    /// Whether there is anywhere to go back to.
    pub fn back(mut self, back: bool) -> CodeHead<'a> {
        self.back = back;
        self
    }

    pub fn show(self, ui: &mut Ui) -> bool {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let bold = t.bold_in(ui.ctx(), t.text.body);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            let back = ui
                .add(
                    Button::new(BACK, ButtonKind::Secondary)
                        .small()
                        .enabled(self.back),
                )
                .clicked();
            ui.label(
                egui::RichText::new(self.key)
                    .font(t.font(t.text.small))
                    .color(c.muted),
            );
            let mut job = LayoutJob::default();
            let fmt = |colour, font: egui::FontId| egui::TextFormat {
                font_id: font,
                color: colour,
                ..Default::default()
            };
            for crumb in self.crumbs {
                job.append(crumb, 0.0, fmt(c.soft, t.font(t.text.body)));
                job.append(" › ", 0.0, fmt(c.muted, t.font(t.text.body)));
            }
            job.append(self.here, 0.0, fmt(c.bright, bold.clone()));
            job.wrap.max_width = ui.available_width();
            ui.label(job);
            back
        })
        .inner
    }
}

/// What the banner after a call followed was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowAction {
    BackToStep,
    WorkHere,
}

/// The words of the banner's buttons (board `CodePanel`).
pub const BACK_TO_STEP: &str = "Back to my step";
pub const WORK_HERE: &str = "Work on this one instead";

/// The banner after a call followed (board `CodePanel`): the step stays on the function worked on,
/// the way back to it; under it, what the function read is, and the way to work on it instead.
pub struct FollowBanner<'a> {
    step: &'a str,
    this: Option<&'a str>,
}

impl<'a> FollowBanner<'a> {
    /// `step`: the open step and its function ("return values of sceTinyTakesPath").
    pub fn new(step: &'a str) -> FollowBanner<'a> {
        FollowBanner { step, this: None }
    }

    /// What the function read is: "This function: libSceTiny · your move · left: argument 1".
    pub fn this(mut self, this: Option<&'a str>) -> FollowBanner<'a> {
        self.this = this;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<FollowAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut action = None;
        egui::Frame::new()
            .fill(c.teal_wash)
            .stroke(egui::Stroke::new(1.0, c.teal_line))
            .corner_radius(f32::from(t.radius.frame))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut job = LayoutJob::default();
                let fmt = |colour| egui::TextFormat {
                    font_id: t.font(t.text.body),
                    color: colour,
                    ..Default::default()
                };
                job.append(
                    "You followed a call. Your open step is still ",
                    0.0,
                    fmt(c.fg),
                );
                job.append(self.step, 0.0, fmt(c.bright));
                job.append(".", 0.0, fmt(c.fg));
                if crate::atoms::beside(
                    ui,
                    job,
                    Button::new(BACK_TO_STEP, ButtonKind::Proposal).small(),
                ) {
                    action = Some(FollowAction::BackToStep);
                }
            });
        if let Some(this) = self.this {
            if crate::atoms::beside(
                ui,
                egui::RichText::new(this)
                    .font(t.font(t.text.small))
                    .color(c.soft),
                Button::new(WORK_HERE, ButtonKind::Secondary).small(),
            ) {
                action = Some(FollowAction::WorkHere);
            }
        }
        action
    }
}

/// The banner of a library nothing measures (board `CodePanel`): neutral, dashed, no red; reading
/// there is a normal thing to do.
pub fn read_only_banner(ui: &mut Ui, library: &str, why: &str) {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let inner = egui::Frame::new()
        .fill(c.bg)
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(
                egui::RichText::new(format!("Read only · {library}"))
                    .font(t.font(t.text.body))
                    .color(c.bright),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(why)
                        .font(t.font(t.text.small))
                        .color(c.soft),
                )
                .wrap(),
            );
        });
    crate::atoms::border(
        ui.painter(),
        inner.response.rect,
        t.radius.frame,
        c.muted,
        Line::Dashed,
    );
}
