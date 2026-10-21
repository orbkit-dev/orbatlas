//! What the shell draws over the columns (ATL-55.11): the palette (board `Palette`, ⌘K), the
//! shortcut sheet (the `?` key), the unsaved edits' list under the top bar's words with Discard
//! all asking twice, a save refused under Save where it was pressed (board `Saving`), and what a
//! command said, as a neutral strip where the confirmation is. None is a window: each closes by
//! Esc or a press elsewhere, and none covers the screen.

use egui::{Id, Key, Modifiers};

use atlas_api::{Command, Edit};

use crate::atoms::ButtonKind;
use crate::blocks::{
    AskButton, AskCard, AskLine, AskLook, CommandPalette, ShortcutSheet, UnsavedAction,
    UnsavedItem, UnsavedList,
};
use crate::theme::Ink;
use crate::views::palette::{self, PaletteIn, Run};
use crate::workspace::Workspace;
use crate::{words, AtlasUi, Confirmed, Selection, Tab};

/// The palette's and the sheet's widths (board `Palette`), and how far under the top they stand.
pub const PALETTE_WIDTH: f32 = 560.0;
pub const SHEET_WIDTH: f32 = 470.0;
pub const UNSAVED_WIDTH: f32 = 380.0;
pub const PICK_WIDTH: f32 = 400.0;
const FROM_TOP: f32 = 60.0;

impl AtlasUi {
    /// What a command said (the status), once when it changes: a neutral strip, no Undo.
    pub(crate) fn say_status(&mut self) {
        if self.status == self.said {
            return;
        }
        // What the status said before goes with it: the strip said it, and nothing says it now.
        let before = self.said.take().map(|s| words::plain(&s));
        if before.is_some()
            && self
                .confirmation
                .as_ref()
                .is_some_and(|c| !c.undo && c.neutral && Some(&c.text) == before.as_ref())
        {
            self.confirmation = None;
        }
        self.said = self.status.clone();
        if let Some(s) = &self.status {
            self.confirmation = Some(Confirmed {
                tab: self.strip_tab(),
                text: words::plain(s),
                undo: false,
                neutral: true,
                lead: None,
            });
        }
    }

    /// The palette's content now, as it is drawn: what the tests and the plain check read.
    pub fn palette_content(&self, ctx: &egui::Context) -> palette::Content {
        let here = if self.workspace == Workspace::Functions {
            self.function.offered.clone()
        } else {
            palette::Here::default()
        };
        let library = self.library();
        let key = |id: &str| self.keys.words(ctx, id);
        let enabled = |id: &str| self.enabled(id);
        let input = PaletteIn {
            atlas: self.atlas.as_ref(),
            library: library.as_deref(),
            set: self.functions.set.as_deref(),
            here: &here,
            key: &key,
            enabled: &enabled,
            notes: self.palette.notes,
        };
        palette::content(&input, &self.palette.query)
    }

    /// The palette, while it is open; the command its row chosen runs.
    pub(crate) fn palette_ui(&mut self, ctx: &egui::Context) -> Vec<&'static str> {
        if !self.palette.open {
            return Vec::new();
        }
        let content = self.palette_content(ctx);
        let screen = ctx.content_rect();
        let width = PALETTE_WIDTH.min(screen.width() - 32.0);
        let at = egui::pos2(screen.center().x - width / 2.0, screen.top() + FROM_TOP);
        let focus = std::mem::take(&mut self.palette.focus);
        let blocks = content.block();
        let r = egui::Area::new(Id::new("command-palette"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                ui.set_width(width);
                CommandPalette::new(&mut self.palette.query, &mut self.palette.row, &blocks)
                    .footer(&content.footer)
                    .focus(focus)
                    .show(ui)
            });
        let out = r.inner;
        if out.changed {
            self.palette.row = 0;
        }
        let elsewhere = r.response.clicked_elsewhere();
        let mut run = Vec::new();
        if let Some(chosen) = out.chosen.and_then(|c| content.run(c)) {
            self.palette.open = false;
            match chosen {
                Run::Command(id) => run.push(id),
                // Ctrl+Enter: read as a call followed is, the step kept (board `Palette`).
                Run::Function(f) if out.keep => {
                    self.sel.follow = Some(f);
                    self.show_tab(Tab::Code);
                }
                // ATL-103: a function opened by its address, read as a call followed is, Enter
                // or Ctrl+Enter.
                Run::Follow(f) => {
                    self.sel.follow = Some(f);
                    self.show_tab(Tab::Code);
                }
                Run::Nothing => {}
                // A function of another library (a note's, a set's): that library opened at it, by
                // the path a row of a set's queue takes; its steps shown once it opened.
                Run::Function(f) if self.library().is_some_and(|l| l != f.library) => {
                    self.open_at(f);
                    self.show_opened = true;
                }
                Run::Function(f) => {
                    self.sel = Selection {
                        function: Some(f),
                        ..Selection::default()
                    };
                    self.show_tab(Tab::Steps);
                }
                Run::Page(page, f) => {
                    if self.sel.function.as_ref() != Some(&f) {
                        self.sel = Selection {
                            function: Some(f),
                            ..Selection::default()
                        };
                    }
                    self.sel.page = Some(page);
                }
            }
        }
        if out.close || elsewhere {
            self.palette.open = false;
        }
        self.palette_content = content;
        run
    }

    /// The shortcut sheet, while it is shown: the keys as the key map has them, and where the
    /// menus went.
    pub(crate) fn sheet_ui(&mut self, ctx: &egui::Context) {
        if !self.sheet {
            return;
        }
        let key = |id: &str| self.keys.words(ctx, id);
        let mut keys: Vec<(String, &str)> = words::SHEET_KEYS
            .iter()
            .filter_map(|(id, does)| key(id).map(|k| (k, *does)))
            .collect();
        let arrows = ["go.left", "go.right", "go.up", "go.down"]
            .iter()
            .all(|id| {
                self.keys
                    .shortcut(id)
                    .is_some_and(|s| s.modifiers.is_none())
            });
        if arrows {
            keys.push((words::ARROWS.into(), words::ARROWS_DO));
        }
        keys.push((words::ESC.into(), words::ESC_DO));
        keys.push((crate::shell::SHEET_KEY.into(), words::SHEET_DO));
        let palette = key("view.palette").unwrap_or_else(|| "the palette".into());
        let back = key("go.back").unwrap_or_else(|| "Back".into());
        let menus = words::menus(&palette, &back);
        let menus: Vec<(&str, &str)> = menus.iter().map(|(m, w)| (*m, w.as_str())).collect();
        let screen = ctx.content_rect();
        let width = SHEET_WIDTH.min(screen.width() - 32.0);
        let at = egui::pos2(screen.center().x - width / 2.0, screen.top() + FROM_TOP);
        let r = egui::Area::new(Id::new("shortcut-sheet"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                ui.set_width(width);
                ShortcutSheet::new(&keys, &menus).show(ui);
            });
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if escape || r.response.clicked_elsewhere() {
            self.sheet = false;
        }
    }

    /// The unsaved edits' list under the top bar's words (board `Saving`), Discard all's question
    /// in its place, and a save refused under Save; the commands they run.
    pub(crate) fn unsaved_ui(
        &mut self,
        ctx: &egui::Context,
        cols: crate::blocks::Columns,
    ) -> Vec<&'static str> {
        let mut run = Vec::new();
        self.saved_now(ctx);
        if let (Some(part), Some(save)) = (self.saved_partly.clone(), cols.save) {
            run.extend(self.saved_partly_ui(ctx, save, &part));
        }
        if let (Some(why), Some(save)) = (self.save_refused.clone(), cols.save) {
            let rows = [vec![AskButton {
                label: words::STAY,
                kind: ButtonKind::Secondary,
                hint: Some("Esc"),
            }]];
            let width = UNSAVED_WIDTH.min(save.right() - 16.0);
            let at = egui::pos2(save.right() - width, save.bottom() + 8.0);
            let r = egui::Area::new(Id::new("save-refused"))
                .order(egui::Order::Foreground)
                .fixed_pos(at)
                .show(ctx, |ui| {
                    backed(ui, |ui| {
                        ui.set_width(width);
                        AskCard::new(AskLook::Warn, words::NOT_SAVED)
                            .body(Some(&why))
                            .after(Some(words::NOT_SAVED_AFTER))
                            .rows(&rows)
                            .note(Some(words::NOT_SAVED_NOTE))
                            .show(ui)
                    })
                });
            let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            if r.inner.button.is_some() || escape {
                self.save_refused = None;
            }
        }
        if !self.unsaved_open {
            return run;
        }
        let Some(under) = cols.unsaved.or(cols.save) else {
            self.unsaved_open = false;
            self.discard_open = false;
            return run;
        };
        let rev = self.atlas.revision();
        let edits = self.edits_said();
        let files: Vec<String> = self
            .atlas
            .unsaved(rev)
            .map(|u| {
                u.files
                    .iter()
                    .filter(|f| !f.parts.is_empty())
                    .map(|f| match f.file.as_str() {
                        "names" => match &f.platform {
                            // ATL-73: another platform's file, a take sent there.
                            Some(p) => format!("names/{p}/{}.yaml", f.library),
                            None => format!("names/{}.yaml", f.library),
                        },
                        _ => format!("{}'s names for reading", f.library),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let width = UNSAVED_WIDTH.min(under.right() - 16.0);
        let at = egui::pos2(
            (under.right() + 60.0 - width).max(8.0),
            under.bottom() + 12.0,
        );
        let save_key = self.keys.words(ctx, "file.save");
        let discard = self.discard_open;
        let r = egui::Area::new(Id::new("unsaved-edits"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                backed(ui, |ui| {
                    ui.set_width(width);
                    if discard {
                        let question = words::discard_question(edits.len());
                        let button = words::discard_button(edits.len());
                        let lines: Vec<String> = edits
                            .iter()
                            .map(|(w, u)| match u.split(" · ").next() {
                                Some(l) if !u.is_empty() && !l.starts_with("just") => {
                                    format!("{w} · {l}")
                                }
                                _ => w.clone(),
                            })
                            .collect();
                        let lines: Vec<AskLine<'_>> = lines
                            .iter()
                            .map(|w| AskLine {
                                words: w,
                                ink: Ink::Soft,
                                mark: None,
                            })
                            .collect();
                        let rows = [vec![
                            AskButton {
                                label: &button,
                                kind: ButtonKind::Danger,
                                hint: None,
                            },
                            AskButton {
                                label: words::KEEP_THEM,
                                kind: ButtonKind::Primary,
                                hint: Some("Esc"),
                            },
                        ]];
                        let out = AskCard::new(AskLook::Danger, &question)
                            .body(Some(words::DISCARD_BODY))
                            .lines(&lines)
                            .rows(&rows)
                            .note(Some(words::DISCARD_NOTE))
                            .show(ui);
                        match out.button {
                            Some((0, 0)) => Some(Asked::Discard),
                            Some(_) => Some(Asked::Keep),
                            None => None,
                        }
                    } else {
                        let items: Vec<UnsavedItem<'_>> = edits
                            .iter()
                            .enumerate()
                            .map(|(k, (w, u))| UnsavedItem {
                                title: w,
                                under: u,
                                undo: k == 0,
                            })
                            .collect();
                        let writes = words::saving_writes(&files);
                        match UnsavedList::new(&items)
                            .files(writes.as_deref())
                            .save_key(save_key.as_deref())
                            .note(Some(words::UNSAVED_NOTE))
                            .show(ui)
                        {
                            Some(UnsavedAction::Undo(_)) => Some(Asked::Undo),
                            Some(UnsavedAction::SaveAll) => Some(Asked::Save),
                            Some(UnsavedAction::DiscardAll) => Some(Asked::DiscardAll),
                            None => None,
                        }
                    }
                })
            });
        let pressed_words = ctx
            .pointer_interact_pos()
            .is_some_and(|p| under.expand(4.0).contains(p));
        let elsewhere = r.response.clicked_elsewhere() && !pressed_words;
        // Enter and Esc both keep the edits (board `Saving`); Esc closes the list.
        let (escape, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Escape),
                discard && i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        match r.inner {
            Some(Asked::Undo) => run.push("edit.undo"),
            Some(Asked::Save) => {
                run.push("file.save");
                self.unsaved_open = false;
            }
            Some(Asked::DiscardAll) => self.discard_open = true,
            Some(Asked::Keep) => self.discard_open = false,
            Some(Asked::Discard) => {
                let against = self.atlas.revision();
                let _ = self.atlas.command(Command {
                    against,
                    edit: Edit::Discard,
                });
                self.discard_open = false;
                self.unsaved_open = false;
            }
            None => {}
        }
        if discard && (escape || enter) {
            self.discard_open = false;
        } else if escape || elsewhere {
            self.unsaved_open = false;
            self.discard_open = false;
        }
        run
    }
}

impl AtlasUi {
    /// A save answered, its report read once it is (ATL-62): where it refused a file, the edits
    /// of that file stay in the list in their order, and what it did is said under Save.
    fn saved_now(&mut self, ctx: &egui::Context) {
        let Some((at, before)) = self.save_pending.clone() else {
            return;
        };
        let (answer, of) = crate::cache::answered(at, || self.atlas.history(at));
        let history = match answer {
            Ok(h) if of == at => h,
            Ok(_) | Err(atlas_api::Refusal::Loading) => {
                ctx.request_repaint();
                return;
            }
            Err(_) => {
                self.save_pending = None;
                return;
            }
        };
        self.save_pending = None;
        let Some(report) = history.last_save.filter(|r| !r.refused.is_empty()) else {
            return;
        };
        // The window's own words of each edit where it made all of them, else the project's.
        let mine = before.len() == report.edits.len();
        let edits: Vec<(String, bool)> = report
            .edits
            .iter()
            .enumerate()
            .map(|(k, e)| {
                let words = match before.iter().rev().nth(k).filter(|_| mine) {
                    Some(d) => match &d.library {
                        Some(l) => format!("{} · {l}", d.words),
                        None => d.words.clone(),
                    },
                    None => words::plain(&e.said),
                };
                (words, e.saved)
            })
            .collect();
        if mine {
            let kept: Vec<bool> = report.edits.iter().rev().map(|e| !e.saved).collect();
            let mut keep = kept.iter();
            self.done = before
                .into_iter()
                .filter(|_| *keep.next().unwrap_or(&false))
                .collect();
        }
        self.confirmation = None;
        self.saved_partly = Some(crate::PartSaved { report, edits });
    }

    /// The card a save that refused a file leaves under Save (board `Saving`): how many edits
    /// were written, each edit marked, why the file was not written, Go to it (the cause, Enter)
    /// and Undo that edit, or what Undo takes back first where that edit is not the last (Undo is
    /// linear, docs/ui/redesign.md 11.6). Esc closes it; the commands it runs.
    fn saved_partly_ui(
        &mut self,
        ctx: &egui::Context,
        save: egui::Rect,
        part: &crate::PartSaved,
    ) -> Vec<&'static str> {
        let mut run = Vec::new();
        let report = &part.report;
        let Some(first) = report.refused.first() else {
            return run;
        };
        let title = words::saved_of(report.saved(), report.edits.len());
        // Every file refused only for work not finished (a step not done, no contradiction): said
        // as the work left, in plain ink, with the way to the step.
        let unfinished: Vec<Option<&atlas_api::SaveFault>> = report
            .refused
            .iter()
            .map(|r| {
                (!r.changed_on_disk)
                    .then(|| words::unfinished(&r.faults))
                    .flatten()
            })
            .collect();
        let only_unfinished = unfinished.iter().all(Option::is_some);
        let kept = part.edits.iter().filter(|(_, saved)| !*saved).count();
        let lines: Vec<AskLine<'_>> = part
            .edits
            .iter()
            .map(|(w, saved)| AskLine {
                words: w,
                ink: match (*saved, only_unfinished) {
                    (true, _) => Ink::GreenSoft,
                    (false, true) => Ink::Soft,
                    (false, false) => Ink::RedSoft,
                },
                mark: Some(match (*saved, only_unfinished) {
                    (true, _) => "✓",
                    (false, true) => "·",
                    (false, false) => "✗",
                }),
            })
            .collect();
        let mut body: Vec<String> = report
            .refused
            .iter()
            .zip(&unfinished)
            .map(|(r, u)| match u {
                Some(f) => words::not_written_unfinished(r, f, kept),
                None => words::not_written(r),
            })
            .collect();
        if !only_unfinished {
            body.push(words::SAVED_PARTLY_AFTER.to_string());
        }
        if let Some(k) = first.edit.filter(|k| *k > 0) {
            if let Some(last) = self.done.last() {
                body.push(words::undo_first(&last.words, k));
            }
        }
        let body = body.join(" ");
        let go = first.faults.iter().find(|f| f.function.is_some()).cloned();
        // Work not finished goes to its step by name (`Go to its return type`).
        let go_label = match unfinished.first().copied().flatten() {
            Some(f) => words::go_to_part(f),
            None => words::GO_TO_IT.to_string(),
        };
        // A file changed on disk since it was read: written over only when the person says so,
        // by the save's own confirmation (`Save { confirmed }`).
        let theirs: Vec<String> = report
            .refused
            .iter()
            .filter(|r| r.changed_on_disk)
            .map(|r| r.path.clone())
            .collect();
        let mut row = Vec::new();
        if go.is_some() {
            row.push(AskButton {
                label: &go_label,
                kind: ButtonKind::Primary,
                hint: Some("Enter"),
            });
        }
        if !theirs.is_empty() {
            row.push(AskButton {
                label: words::WRITE_MINE,
                kind: if go.is_some() {
                    ButtonKind::Secondary
                } else {
                    ButtonKind::Primary
                },
                hint: None,
            });
        }
        let undo = match first.edit {
            Some(0) => Some(words::UNDO_THAT_EDIT),
            Some(_) => Some(words::UNDO_THE_LAST),
            None => None,
        };
        if let Some(label) = undo {
            row.push(AskButton {
                label,
                kind: ButtonKind::Secondary,
                hint: None,
            });
        }
        let rows = [row];
        let look = if only_unfinished {
            AskLook::Plain
        } else {
            AskLook::Warn
        };
        let width = UNSAVED_WIDTH.min(save.right() - 16.0);
        let at = egui::pos2(save.right() - width, save.bottom() + 8.0);
        let r = egui::Area::new(Id::new("saved-partly"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                backed(ui, |ui| {
                    ui.set_width(width);
                    AskCard::new(look, &title)
                        .lines(&lines)
                        .after(Some(&body))
                        .rows(&rows)
                        .note(Some(words::SAVED_PARTLY_NOTE))
                        .show(ui)
                })
            });
        let (escape, enter) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Escape),
                go.is_some() && i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let pressed = r.inner.button.map(|(_, k)| rows[0][k].label);
        if enter || (go.is_some() && pressed == Some(go_label.as_str())) {
            if let Some(f) = go.as_ref() {
                self.go_to_fault(f);
            }
            self.saved_partly = None;
        } else if pressed == Some(words::WRITE_MINE) {
            let against = self.atlas.revision();
            let _ = self.atlas.command(Command {
                against,
                edit: Edit::Save { confirmed: theirs },
            });
            self.saved_partly = None;
        } else if pressed.is_some() {
            run.push("edit.undo");
            self.saved_partly = None;
        } else if escape {
            self.saved_partly = None;
        }
        run
    }

    /// The step a contradiction is fixed at, opened (ATL-62's Go to it): its function, and the
    /// step of its kind and position where its steps are read.
    fn go_to_fault(&mut self, f: &atlas_api::SaveFault) {
        if open_fault(&*self.atlas, &mut self.sel, f) {
            self.workspace = Workspace::Functions;
        }
    }
}

/// The step a fault is fixed at selected: its function, and the step of its kind and position
/// where its steps are read; whether it names a function. The one way there, from the save's
/// card and from the result panel alike.
pub(crate) fn open_fault(
    atlas: &dyn atlas_api::Atlas,
    sel: &mut Selection,
    f: &atlas_api::SaveFault,
) -> bool {
    let Some(function) = f.function.clone() else {
        return false;
    };
    let steps = atlas.steps(atlas.revision(), &function).ok();
    sel.step = steps.and_then(|s| {
        s.steps.iter().position(|x| {
            Some(x.kind.as_str()) == f.step.as_deref()
                && (f.position.is_none() || x.position == f.position)
        })
    });
    sel.function = Some(function);
    sel.show_steps = true;
    true
}

/// What was pressed over the columns.
enum Asked {
    Undo,
    Save,
    DiscardAll,
    Keep,
    Discard,
}

impl AtlasUi {
    /// The edits not saved yet, the last first, each with where and when it was made (board
    /// `Saving`): the window's own words where it made every edit Undo would take back, else the
    /// project's.
    pub fn edits_said(&self) -> Vec<(String, String)> {
        let history = self
            .atlas
            .history(self.atlas.revision())
            .map(|h| h.undo)
            .unwrap_or_default();
        let now = std::time::Instant::now();
        if self.done.len() == history.len() {
            self.done
                .iter()
                .rev()
                .map(|d| {
                    let when = words::ago(now.duration_since(d.at).as_secs());
                    let under = match &d.library {
                        Some(l) => format!("{l} · {when}"),
                        None => when,
                    };
                    (d.words.clone(), under)
                })
                .collect()
        } else {
            history
                .iter()
                .map(|w| (words::plain(w), String::new()))
                .collect()
        }
    }
}

/// What is drawn over the columns, on the page's colour: the notes under a card stay legible over
/// what is beneath.
fn backed<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let t = crate::theme::Tokens::of(ui.ctx());
    let bg = ui.painter().add(egui::Shape::Noop);
    let r = content(ui);
    let rect = ui.min_rect().expand(t.space.gap);
    ui.painter().set(
        bg,
        egui::Shape::rect_filled(rect, f32::from(t.radius.card), t.colour.bg),
    );
    r
}
