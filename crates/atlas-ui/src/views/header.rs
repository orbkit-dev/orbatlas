//! ATL-17, ATL-55.10 (board `Header`): the header as the product. The library looked at, its
//! headers as `atlas-cli generate` would write them now, unsaved edits included. Its queue lists
//! what the file declares (whether it builds, then its structures and its functions, each saying
//! whether its line says everything entered); its material is the whole file, the declaration
//! selected marked, its comments, its C++ spellings and its `_Static_assert`s folded into lines that
//! say how many lines they fold; its result is the declaration selected: what the header says
//! against what was entered, why they differ, the one way on, and what each part rests on.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Asserts, Atlas, DeclarationKind, FunctionId, HeaderDeclaration, HeaderPreview, Origin, Refusal,
};

use crate::atoms::{Button, ButtonKind};
use crate::blocks::{
    CardLook, CardPart, Columns, EvidenceColumn, EvidenceItem, FileLine, FileView, InfoCard,
    ItemList, ListItem, ListSection,
};
use crate::theme::{Ink, SourceKind, Tokens};
use crate::words;
use crate::Selection;

/// The most rows a section of the queue shows before it says how many more there are.
pub const SHOWN: usize = 400;

/// Which declarations the queue lists (board `Header`: Show only partial, not ready).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Only {
    #[default]
    Every,
    Partial,
    NotReady,
}

#[derive(Default)]
pub struct HeaderView {
    /// The file picked, by name; else the library's own header.
    pub file: Option<String>,
    /// The declaration selected, by its name; else the function selected's, else the first.
    pub selected: Option<String>,
    pub only: Only,
    /// The file is brought to this line on the next frame.
    scroll: Option<usize>,
    /// The declaration the file was last brought to: another selected is scrolled to.
    shown: Option<String>,
    /// Whether the keys are the screen's this frame: no dialog asks over it.
    keys: bool,
}

/// What the asserts line says, and whether it is good news.
pub fn asserts_line(a: &Asserts) -> (String, Option<bool>) {
    match a {
        Asserts::Hold { count: 0, by } => (
            format!("✓ it compiles alone ({by}); it makes no _Static_assert"),
            Some(true),
        ),
        Asserts::Hold { count, by } => (
            format!("✓ every _Static_assert holds ({count}), compiled alone by {by}"),
            Some(true),
        ),
        Asserts::Fail { count, by, error } => (
            format!("✗ the header does not compile alone ({count} _Static_assert, {by}): {error}"),
            Some(false),
        ),
        Asserts::NotRun { why } => (format!("not compiled: {why}"), None),
    }
}

/// The C++ spelling's branch, folded (docs/ui/redesign.md 11.1).
const CXX: &str = "#ifdef __cplusplus";

/// Whether `line` is part of a comment that starts on a line before it, or starts one.
fn comment(line: &str) -> bool {
    let l = line.trim_start();
    l.starts_with("/*") || l.starts_with('*') || l.starts_with("*/")
}

/// The whole file as shown: its banner, its C++ spellings, its `_Static_assert`s, its
/// multi-line comments and the warning pragmas folded into lines that say how many lines they
/// fold; each line in the ink of what it is, those of `selected` (a span of the file) marked,
/// and `tags` (a line, its words, their ink) on the right. With each shown line, the first line of
/// the file it stands for.
pub fn file_lines<'a>(
    text: &'a str,
    selected: Option<(usize, usize)>,
    tags: &[(usize, &'a str, Ink)],
    declared: &[(usize, usize)],
) -> (Vec<FileLine<'a>>, Vec<usize>) {
    let lines: Vec<&str> = text.lines().collect();
    let inside = |k: usize| declared.iter().any(|(a, b)| k >= *a && k < *b);
    let marked = |a: usize, b: usize| selected.is_some_and(|(s, e)| a < e && b > s);
    let mut out: Vec<FileLine<'a>> = Vec::new();
    let mut at: Vec<usize> = Vec::new();
    // Each fold's first and last line of the file, where it is among the lines shown, its words.
    let mut folds: Vec<(usize, usize, usize, String)> = Vec::new();
    let mut k = 0;
    let n = lines.len();
    let push = |out: &mut Vec<FileLine<'a>>, at: &mut Vec<usize>, k: usize, ink: Ink| {
        let tag = tags
            .iter()
            .find(|(l, _, _)| *l == k)
            .map(|(_, w, i)| (*w, *i));
        out.push(FileLine {
            text: std::borrow::Cow::Borrowed(lines[k]),
            ink,
            folded: false,
            tag,
            selected: marked(k, k + 1),
        });
        at.push(k);
    };
    while k < n {
        let line = lines[k];
        let t = line.trim_start();
        // The banner and every comment of more than two lines: its first line, the rest folded.
        if t.starts_with("/*") && !t.contains("*/") {
            let end = (k + 1..n)
                .find(|&j| lines[j].contains("*/"))
                .map_or(n, |j| j + 1);
            push(&mut out, &mut at, k, Ink::Soft);
            if end - k > 2 {
                folds.push((
                    k + 1,
                    end,
                    out.len(),
                    words::folded(end - k - 1, "more comment "),
                ));
                out.push(FileLine {
                    text: std::borrow::Cow::Borrowed(""),
                    ink: Ink::Muted,
                    folded: true,
                    tag: None,
                    selected: marked(k + 1, end),
                });
                at.push(k + 1);
            } else {
                for j in k + 1..end {
                    push(&mut out, &mut at, j, Ink::Soft);
                }
            }
            k = end;
            continue;
        }
        // A declaration's C++ spelling: the C line kept, its #ifdef, the C++ line, #else and
        // #endif folded under it.
        if line == CXX
            && lines.get(k + 2) == Some(&"#else")
            && lines.get(k + 4).is_some_and(|l| *l == "#endif")
        {
            let ink = if inside(k + 3) { Ink::Bright } else { Ink::Fg };
            push(&mut out, &mut at, k + 3, ink);
            folds.push((k, k + 5, out.len(), words::cxx_folded(4)));
            out.push(FileLine {
                text: std::borrow::Cow::Borrowed(""),
                ink: Ink::Muted,
                folded: true,
                tag: None,
                selected: marked(k, k + 5),
            });
            at.push(k);
            k += 5;
            continue;
        }
        // A run of _Static_asserts, each to its `);`.
        if t.starts_with("_Static_assert") {
            let mut end = k;
            let mut asserts = 0;
            while end < n && lines[end].trim_start().starts_with("_Static_assert") {
                asserts += 1;
                while end < n && !lines[end].trim_end().ends_with(");") {
                    end += 1;
                }
                end += 1;
            }
            folds.push((k, end, out.len(), words::asserts_folded(asserts, end - k)));
            out.push(FileLine {
                text: std::borrow::Cow::Borrowed(""),
                ink: Ink::Muted,
                folded: true,
                tag: None,
                selected: marked(k, end),
            });
            at.push(k);
            k = end;
            continue;
        }
        // A pragma block, as the generator switches a warning off and on.
        if t.starts_with("#if defined(__clang__)") {
            let end = (k + 1..n)
                .find(|&j| lines[j].trim_start() == "#endif")
                .map_or(n, |j| j + 1);
            folds.push((k, end, out.len(), words::pragmas_folded(end - k)));
            out.push(FileLine {
                text: std::borrow::Cow::Borrowed(""),
                ink: Ink::Muted,
                folded: true,
                tag: None,
                selected: false,
            });
            at.push(k);
            k = end;
            continue;
        }
        let ink = if comment(line) {
            Ink::Soft
        } else if inside(k) {
            Ink::Bright
        } else {
            Ink::Fg
        };
        push(&mut out, &mut at, k, ink);
        k += 1;
    }
    for (_, _, i, w) in folds {
        out[i].text = std::borrow::Cow::Owned(w);
    }
    (out, at)
}

/// The declaration a line of the file is in.
fn declaration_at(decls: &[HeaderDeclaration], line: usize) -> Option<&HeaderDeclaration> {
    decls.iter().find(|d| line >= d.first && line < d.end)
}

/// The line a declaration's state is said on: a structure's `struct X {`, a function's C line.
fn tag_line(text: &[&str], d: &HeaderDeclaration) -> usize {
    let span = d.first..d.end.min(text.len());
    let found = match d.kind {
        DeclarationKind::Structure => {
            let open = format!("struct {} {{", d.name);
            span.clone().find(|&k| text[k].trim() == open)
        }
        DeclarationKind::Function => span.clone().rev().find(|&k| {
            let l = text[k].trim();
            l.ends_with(");") && !l.contains("(...)") && !comment(l)
        }),
    };
    found.unwrap_or(d.first)
}

impl HeaderView {
    /// The library looked at: the function selected's, else the project's first.
    fn library(atlas: &dyn Atlas, sel: &Selection) -> Option<String> {
        if let Some(f) = &sel.function {
            return Some(f.library.clone());
        }
        atlas
            .project(atlas.revision())
            .ok()
            .and_then(|p| p.libraries.first().map(|l| l.library.clone()))
    }

    /// The screen, in the queue, the material and the result columns.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        sel: &mut Selection,
        cols: &Columns,
        keys: bool,
    ) {
        self.keys = keys;
        let t = Tokens::of(ui.ctx());
        let Some(library) = HeaderView::library(atlas, sel) else {
            crate::blocks::shell::column(ui, cols.material, |ui| {
                ui.label(
                    RichText::new(words::NOTHING_DECLARED)
                        .font(t.font(t.text.body))
                        .color(t.colour.muted),
                );
            });
            return;
        };
        let h = match atlas.header(atlas.revision(), &library) {
            Ok(h) => h,
            Err(r) => {
                crate::blocks::shell::column(ui, cols.material, |ui| {
                    let words = match &r {
                        Refusal::Loading => "Loading…".to_string(),
                        other => words::refusal(other),
                    };
                    ui.label(
                        RichText::new(words)
                            .font(t.font(t.text.body))
                            .color(t.colour.muted),
                    );
                });
                return;
            }
        };
        // The declaration selected: the one picked, else the function selected's, else the first.
        let picked = self
            .selected
            .as_ref()
            .and_then(|n| h.declarations.iter().find(|d| d.name == *n))
            .or_else(|| {
                sel.function.as_ref().and_then(|f| {
                    h.declarations
                        .iter()
                        .find(|d| d.function.as_ref() == Some(f))
                })
            })
            .or_else(|| h.declarations.first())
            .cloned();
        let name = picked.as_ref().map(|d| d.name.clone());
        if name != self.shown {
            self.scroll = picked.as_ref().map(|d| d.first);
            self.shown = name;
        }
        if let Some(q) = cols.queue {
            crate::blocks::shell::column(ui, q, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("header-queue")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.queue(ui, &h, picked.as_ref()));
            });
        }
        crate::blocks::shell::column(ui, cols.material, |ui| {
            self.material(ui, &h, picked.as_ref());
        });
        if let Some(r) = cols.result {
            crate::blocks::shell::column(ui, r, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("header-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(d) = &picked {
                            self.declaration(ui, atlas, sel, &h, d);
                        }
                    });
            });
        }
    }

    /// The queue: whether it builds, then what the file declares.
    fn queue(&mut self, ui: &mut Ui, h: &HeaderPreview, picked: Option<&HeaderDeclaration>) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        ui.spacing_mut().item_spacing.y = t.space.section;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.small;
            ui.label(
                RichText::new(words::DOES_IT_BUILD)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            let row = |ui: &mut Ui, good: Option<bool>, line: &str, sub: &str| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    let (mark, colour) = match good {
                        Some(true) => ("✓", c.green),
                        Some(false) => ("✗", c.red),
                        None => ("·", c.muted),
                    };
                    ui.label(RichText::new(mark).font(t.font(t.text.body)).color(colour));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(line).font(t.font(t.text.body)).color(c.fg),
                            )
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(sub).font(t.font(t.text.small)).color(c.muted),
                            )
                            .wrap(),
                        );
                    });
                });
            };
            match &h.asserts {
                Asserts::Hold { count, by } => {
                    let by = by.strip_prefix("the ").unwrap_or(by);
                    row(ui, Some(true), words::COMPILES_ALONE, by);
                    row(
                        ui,
                        Some(true),
                        &words::checks_hold(*count),
                        words::CHECKS_HOLD_NOTE,
                    );
                }
                Asserts::Fail { by, error, .. } => {
                    let by = by.strip_prefix("the ").unwrap_or(by);
                    row(ui, Some(false), words::DOES_NOT_COMPILE, by);
                    row(
                        ui,
                        Some(false),
                        &words::plain(error),
                        words::CHECKS_HOLD_NOTE,
                    );
                }
                Asserts::NotRun { why } => row(ui, None, words::NOT_COMPILED, &words::plain(why)),
            }
        });
        let keep = |d: &HeaderDeclaration| match self.only {
            Only::Every => true,
            Only::Partial => d.says_less,
            Only::NotReady => !d.ready,
        };
        let labels: Vec<String> = h
            .declarations
            .iter()
            .map(|d| format!("declaration {}", d.name))
            .collect();
        let mut sections: Vec<ListSection> = Vec::new();
        let mut index: Vec<Vec<usize>> = Vec::new();
        for (kind, title) in [
            (DeclarationKind::Structure, words::STRUCTURES),
            (DeclarationKind::Function, words::FUNCTIONS),
        ] {
            let all: Vec<usize> = (0..h.declarations.len())
                .filter(|&i| h.declarations[i].kind == kind)
                .collect();
            if all.is_empty() {
                continue;
            }
            let kept: Vec<usize> = all
                .iter()
                .copied()
                .filter(|&i| keep(&h.declarations[i]))
                .collect();
            let shown: Vec<usize> = kept.iter().copied().take(SHOWN).collect();
            let items = shown
                .iter()
                .map(|&i| {
                    let d = &h.declarations[i];
                    ListItem {
                        title: &d.name,
                        note: words::declaration_note(d),
                        ink: if d.says_less { Ink::Amber } else { Ink::Green },
                        aside: None,
                        selected: picked.is_some_and(|p| p.name == d.name),
                        label: labels[i].clone(),
                    }
                })
                .collect();
            let more = all.len() - shown.len();
            sections.push(ListSection {
                title,
                count: Some(all.len()),
                note: None,
                items,
                more: (more > 0).then(|| words::more_declarations(more)),
            });
            index.push(shown);
        }
        if sections.is_empty() {
            ui.label(
                RichText::new(words::NOTHING_DECLARED)
                    .font(t.font(t.text.small))
                    .color(c.muted),
            );
        } else if let Some((s, i)) = ItemList::new(&sections).show(ui) {
            let d = &h.declarations[index[s][i]];
            self.selected = Some(d.name.clone());
            self.scroll = Some(d.first);
            self.file = None;
        }
        // The filters, under a line.
        let y = ui.cursor().top();
        ui.painter().hline(
            ui.max_rect().x_range(),
            y - t.space.small,
            egui::Stroke::new(1.0, c.line),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    words::UNNAMED_NOT_DECLARED,
                    words::SHOW_ONLY
                ))
                .font(t.font(t.text.small))
                .color(c.muted),
            );
            for (k, (word, only)) in [
                (words::ONLY_PARTIAL, Only::Partial),
                (words::ONLY_NOT_READY, Only::NotReady),
                (words::SHOW_EVERY, Only::Every),
            ]
            .into_iter()
            .enumerate()
            {
                if k > 0 {
                    ui.label(RichText::new("·").font(t.font(t.text.small)).color(c.muted));
                }
                let on = self.only == only;
                let r = ui.add(
                    egui::Label::new(
                        RichText::new(word)
                            .font(t.font(t.text.small))
                            .color(if on { c.bright } else { c.teal })
                            .underline(),
                    )
                    .sense(egui::Sense::click()),
                );
                let label = format!("show only {word}");
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &label)
                });
                if r.clicked() {
                    self.only = only;
                }
            }
        });
    }

    /// The material: the whole file, the declaration selected marked; a line clicked selects
    /// the declaration it is in.
    fn material(&mut self, ui: &mut Ui, h: &HeaderPreview, picked: Option<&HeaderDeclaration>) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let own = h.files.first().map(|f| f.name.clone());
        let shown = self
            .file
            .clone()
            .filter(|n| h.files.iter().any(|f| f.name == *n))
            .or(own.clone());
        let file = shown
            .as_ref()
            .and_then(|n| h.files.iter().find(|f| f.name == *n));
        ui.spacing_mut().item_spacing.y = t.space.card_gap;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(words::RESULT_WHOLE)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                if ui
                    .add(Button::new(words::COPY_FILE, ButtonKind::Secondary).small())
                    .clicked()
                {
                    if let Some(f) = file {
                        ui.ctx().copy_text(f.text.clone());
                    }
                }
                for f in h.files.iter().rev() {
                    let on = shown.as_deref() == Some(f.name.as_str());
                    if crate::blocks::shell::choice(ui, &f.name, on).clicked() {
                        self.file = Some(f.name.clone());
                    }
                }
            });
        });
        ui.add(
            egui::Label::new(
                RichText::new(words::FILE_NOTE)
                    .font(t.font(t.text.small))
                    .color(c.soft),
            )
            .wrap(),
        );
        if let Some(why) = &h.refused {
            crate::blocks::Refused::new(&words::plain(why))
                .precise(&words::precise(why))
                .show(ui);
            return;
        }
        let Some(file) = file else {
            ui.label(
                RichText::new(words::NO_HEADER)
                    .font(t.font(t.text.body))
                    .color(c.muted),
            );
            return;
        };
        let is_own = Some(&file.name) == own.as_ref();
        let text: Vec<&str> = file.text.lines().collect();
        let (decls, selected): (&[HeaderDeclaration], Option<(usize, usize)>) = if is_own {
            (&h.declarations, picked.map(|d| (d.first, d.end)))
        } else {
            (&[], None)
        };
        let tags: Vec<(usize, &str, Ink)> = decls
            .iter()
            .map(|d| {
                let (w, ink) = if d.says_less {
                    (words::PARTIAL, Ink::Amber)
                } else {
                    (words::COMPLETE, Ink::Green)
                };
                (tag_line(&text, d), w, ink)
            })
            .collect();
        let spans: Vec<(usize, usize)> = decls.iter().map(|d| (d.first, d.end)).collect();
        let (lines, at) = file_lines(&file.text, selected, &tags, &spans);
        let scroll = self
            .scroll
            .take()
            .and_then(|first| at.iter().position(|a| *a >= first));
        // The file takes the room left above its legend.
        let legend_h = 2.0 * t.text.small + t.space.card_gap;
        let room = (ui.available_height() - legend_h).max(120.0);
        let clicked = ui
            .allocate_ui(egui::vec2(ui.available_width(), room), |ui| {
                FileView::new(&file.name, &lines).scroll_to(scroll).show(ui)
            })
            .inner;
        if let Some(k) = clicked {
            if let Some(d) = at.get(k).and_then(|l| declaration_at(decls, *l)) {
                // Picked where it is seen: the file stays where it is.
                self.selected = Some(d.name.clone());
                self.shown = Some(d.name.clone());
            }
        }
        let mut job = egui::text::LayoutJob::default();
        for (k, (word, means)) in words::HEADER_LEGEND.iter().enumerate() {
            if k > 0 {
                job.append(
                    " · ",
                    0.0,
                    egui::TextFormat::simple(t.font(t.text.small), c.muted),
                );
            }
            let ink = if k == 0 { c.green } else { c.amber };
            job.append(
                word,
                0.0,
                egui::TextFormat::simple(t.font(t.text.small), ink),
            );
            job.append(
                &format!(" {means}"),
                0.0,
                egui::TextFormat::simple(t.font(t.text.small), c.muted),
            );
        }
        job.wrap.max_width = ui.available_width();
        ui.add(egui::Label::new(job).wrap());
    }

    /// The result: the declaration selected, what it rests on, and its one way on.
    fn declaration(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        sel: &mut Selection,
        h: &HeaderPreview,
        d: &HeaderDeclaration,
    ) {
        let t = Tokens::of(ui.ctx());
        ui.spacing_mut().item_spacing.y = t.space.section;
        match (&d.kind, &d.function) {
            (DeclarationKind::Function, Some(f)) => self.function(ui, atlas, sel, d, f),
            _ => self.structure(ui, atlas, sel, h, d),
        }
    }

    fn function(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        sel: &mut Selection,
        d: &HeaderDeclaration,
        f: &FunctionId,
    ) {
        let rev = atlas.revision();
        let decl = atlas.declaration(rev, f).ok();
        let result = atlas.result(rev, f).ok();
        let steps = atlas.steps(rev, f).ok();
        let says = decl
            .as_ref()
            .and_then(|x| x.in_header.as_ref().map(|h| h.c.clone()))
            .unwrap_or_default();
        let entered = decl
            .as_ref()
            .map(crate::views::function::FunctionView::declaration_text)
            .unwrap_or_default();
        let next = steps.as_ref().and_then(|s| {
            let k = s.current?;
            let step = s.steps.get(k)?;
            Some((k, words::left_step(&step.kind, step.position)))
        });
        let why = if d.says_less {
            result
                .as_ref()
                .and_then(|r| r.left_out.as_ref())
                .map(words::left_out)
                .unwrap_or_default()
        } else if !d.ready {
            next.as_ref()
                .map(|(_, w)| words::not_ready_yet(w))
                .unwrap_or_default()
        } else {
            words::READY_ALREADY.to_string()
        };
        let (look, state, state_ink, verdict, verdict_ink) = if d.says_less {
            (
                CardLook::Partial,
                words::PARTIAL,
                Ink::Amber,
                words::SAYS_LESS,
                Ink::Amber,
            )
        } else {
            (
                CardLook::Next,
                words::COMPLETE,
                Ink::Green,
                words::MATCHES,
                Ink::Green,
            )
        };
        let button = next.as_ref().map(|(_, w)| words::go_to_step(w));
        let mut card = InfoCard::new(look)
            .head(words::THIS_DECLARATION, Ink::Teal)
            .state(state, state_ink)
            .title(&d.name, false)
            .part(CardPart::Pairs(vec![
                (words::HEADER_SAYS, says.as_str()),
                (words::YOU_ENTERED, entered.as_str()),
            ]))
            .part(CardPart::Text(verdict, verdict_ink));
        if !why.is_empty() {
            card = card.part(CardPart::Text(&why, Ink::Soft));
        }
        if let Some(b) = &button {
            card = card.primary(b, ButtonKind::Primary, Some("Enter"));
        }
        let out = card.label(words::THIS_DECLARATION).show(ui);
        let enter = self.keys
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        if out.primary || (enter && button.is_some()) {
            if let Some((k, _)) = next {
                sel.function = Some(f.clone());
                sel.step = Some(k);
                sel.show_steps = true;
            }
        }
        // What each part of the line rests on: the entry's sources.
        let items: Vec<EvidenceItem> = decl
            .iter()
            .flat_map(|x| &x.sources)
            .map(|c| EvidenceItem {
                kind: Some(match Origin::of_kind(&c.kind) {
                    Origin::Measured => SourceKind::Measured,
                    Origin::Freebsd => SourceKind::Freebsd,
                    Origin::Person => SourceKind::You,
                }),
                text: words::plain(&c.text),
                place: words::plain(&c.label),
                jump: false,
                hover: Some(words::precise(&c.text)),
            })
            .collect();
        EvidenceColumn::new(words::EVIDENCE_ABOUT, &items)
            .note(&evidence_legend())
            .show(ui);
    }

    fn structure(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        sel: &mut Selection,
        h: &HeaderPreview,
        d: &HeaderDeclaration,
    ) {
        let says = words::structure_says(d);
        let entered = words::structure_entered(d);
        let asserts = match &h.asserts {
            Asserts::Hold { count, .. } | Asserts::Fail { count, .. } => Some(*count),
            Asserts::NotRun { .. } => None,
        };
        let why = words::structure_why(asserts);
        let title = format!("struct {}", d.name);
        let mut card = InfoCard::new(CardLook::Next)
            .head(words::THIS_DECLARATION, Ink::Teal)
            .state(words::COMPLETE, Ink::Green)
            .title(&title, false)
            .part(CardPart::Pairs(vec![
                (words::HEADER_SAYS, says.as_str()),
                (words::YOU_ENTERED, entered.as_str()),
            ]))
            .part(CardPart::Text(words::MATCHES, Ink::Green))
            .part(CardPart::Text(&why, Ink::Soft));
        if d.layout.is_some() {
            card = card.primary(
                words::OPEN_IN_STRUCTURES,
                ButtonKind::Primary,
                Some("Enter"),
            );
        }
        let out = card.label(words::THIS_DECLARATION).show(ui);
        let enter = self.keys
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        if let Some(key) = &d.layout {
            if out.primary || enter {
                sel.edit_api_structure(key);
            }
        }
        // What its size and offsets rest on: every measured access.
        let layout = d
            .layout
            .as_ref()
            .and_then(|k| atlas.layout(atlas.revision(), k).ok());
        let items: Vec<EvidenceItem> = layout
            .iter()
            .flat_map(|l| {
                let image = l.image.clone();
                l.accesses.iter().map(move |a| EvidenceItem {
                    kind: Some(SourceKind::Measured),
                    text: crate::views::structure_model::access_sentence(a),
                    place: match a.at {
                        Some(at) => format!("{image} {at:#x}"),
                        None => image.clone(),
                    },
                    jump: false,
                    hover: None,
                })
            })
            .collect();
        EvidenceColumn::new(words::EVIDENCE_ABOUT, &items)
            .note(&evidence_legend())
            .show(ui);
        let _ = Id::new("header-structure");
    }
}

/// What the three source kinds mean, under the evidence (board `Header`).
fn evidence_legend() -> String {
    "measured the tool read it from the code · FreeBSD taken from its page · you your own reading"
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "/* include/orbis/libX.h -- generated.\n * one\n * two\n */\n#ifndef X\nstruct S {\n\tint32_t mode;  /* +0x04 */\n};\n_Static_assert(sizeof(S) == 8,\n               \"S is 8 bytes.\");\n_Static_assert(offsetof(S, mode) == 4,\n               \"at 4.\");\n\n#ifdef __cplusplus\nint32_t f(...);\n#else\nint32_t f();\n#endif\n#endif";

    /// The banner keeps its first line, the asserts and the C++ spelling fold into lines that say
    /// how many, the C line stays; the control: a file with none of them folds nothing.
    #[test]
    fn the_file_folds_its_banner_asserts_and_cxx_and_says_how_many() {
        let (lines, at) = file_lines(TEXT, None, &[], &[(5, 12), (13, 18)]);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_ref()).collect();
        assert_eq!(texts[0], "/* include/orbis/libX.h -- generated.");
        assert!(lines[1].folded && texts[1].starts_with("3 more comment lines folded"));
        assert!(texts
            .iter()
            .any(|t| t.starts_with("2 _Static_asserts folded, 4 lines")));
        assert!(texts.contains(&"int32_t f();"));
        assert!(!texts.contains(&"int32_t f(...);"));
        assert!(texts
            .iter()
            .any(|t| t.starts_with("its C++ spelling folded, 4 lines")));
        let c = texts
            .iter()
            .position(|t| *t == "int32_t f();")
            .expect("the C line");
        assert_eq!(at[c], 16);
        assert_eq!(lines[c].ink, Ink::Bright, "a declaration's line is bright");
        let plain = "#ifndef X\n#define X\n#endif";
        let (lines, _) = file_lines(plain, None, &[], &[]);
        assert!(lines.iter().all(|l| !l.folded));
        assert_eq!(lines.len(), 3);
    }

    /// The declaration selected is marked, its folds with it, and a tag stands on its line; the
    /// control: nothing selected marks nothing.
    #[test]
    fn the_declaration_selected_is_marked_and_tagged() {
        let (lines, at) = file_lines(
            TEXT,
            Some((5, 12)),
            &[(5, "complete", Ink::Green)],
            &[(5, 12)],
        );
        let s = at.iter().position(|a| *a == 5).expect("struct S");
        assert!(lines[s].selected);
        assert_eq!(lines[s].tag, Some(("complete", Ink::Green)));
        assert!(
            lines.iter().any(|l| l.folded && l.selected),
            "its asserts with it"
        );
        let (lines, _) = file_lines(TEXT, None, &[], &[]);
        assert!(lines.iter().all(|l| !l.selected));
    }
}
