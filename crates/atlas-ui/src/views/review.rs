//! ATL-51, ATL-55.10 (board `Review`): a pull request reviewed. Its queue is the pull request (its
//! review running in its row with Cancel, another asked for in place) and what it changes, listed
//! by what each change does to a function, a structure or a constant; its material is what the
//! change does to the result (the header, the manual page and the C, each as the lines that
//! differ), or, where the generator stops for the library, what the pull request adds and the
//! files it would stop being written; its result is the verdict for the whole of it, each check
//! with what it found, and why it fails or that nothing is left to fix. Copy the summary puts the
//! verdict and a note per change on the clipboard: nothing is sent anywhere.

mod function;

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Conflict, DiffKind, DiffLine, Found, Job, Outcome, Refusal, Review, ReviewChange,
    Verdict,
};

use crate::atoms::{Button, ButtonKind, Field, FieldAction, Mark};
use crate::blocks::{
    CardLook, CardPart, CheckList, CheckRow, Columns, InfoCard, ItemList, JobRow, ListItem,
    ListSection, RowLook,
};
use crate::theme::{Ink, Tokens};
use crate::views::jobs::{Form, JobsView, Shown};
use crate::words;

/// What Copy the summary says it did.
pub const COPIED: &str = "copied the review's summary";

/// Which of a change's three results the material shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    Header,
    Manual,
    #[default]
    C,
}

/// Exactly one subject is selected in the opened review.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Selection {
    Function(atlas_api::ReviewFunctionId),
    Change(usize),
}

#[derive(Default)]
pub struct ReviewView {
    visible: bool,
    refresh_requested: bool,
    selection: Option<Selection>,
    opening: Option<(String, atlas_api::ReviewFunctionId)>,
    marking: Option<(String, atlas_api::ReviewFunctionId, String)>,
    comment: String,
    mark_refusal: Option<String>,
    /// The review the change open is of, by its head: another review opens its first.
    of: Option<(String, String)>,
    merge_asking: bool,
    merge_refusal: Option<String>,
    code_mode: function::CodeMode,
    selected_choice: Option<usize>,
    jump_code: bool,
    /// Frames the column has been scrolling to the code box; its rows follow once it shows the
    /// box whole (or after a few frames, whatever the column shows).
    jump_waited: u8,
    jump_choice: bool,
    expanded_diff: bool,
    shortcut: Option<egui::Key>,
    expanded_history: std::collections::BTreeSet<(String, atlas_api::ReviewFunctionId)>,
    pub tab: Tab,
    /// The pull request asked for, in place in the queue.
    pub asking: bool,
    /// The checker's own message shown, in the card that says why it fails.
    pub own: bool,
    /// ATL-72: one commit per library, rather than one of everything.
    pub per_library: bool,
    /// The commit messages as the person edited them, by their place, for the way chosen; none
    /// where the review's own is kept.
    pub edited: Vec<Option<String>>,
}

/// The label a change's row is found by: what it is, its entry, how it changes and, for an entry,
/// the file it is in (a library's names/ and annotations/ may hold an entry of the same name).
pub fn row_label(c: &ReviewChange) -> String {
    let said = format!("{} {} ({})", c.kind.words(), c.subject, c.state_words());
    if c.kind == atlas_api::ChangeKind::File {
        said
    } else {
        format!("{said} in {}", c.file)
    }
}

/// The conflicts the review's `check` found, new with the pull request.
fn conflicts(r: &Review) -> Vec<&Conflict> {
    r.checks
        .iter()
        .filter_map(|c| match &c.found {
            Some(Found::Conflicts { new, .. }) => Some(new.iter()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The files the pull request would stop being generated, and the libraries the generator
/// refuses with it.
fn gone(r: &Review) -> (Vec<&str>, Vec<&str>) {
    r.checks
        .iter()
        .find_map(|c| match &c.found {
            Some(Found::Generated { gone, refused, .. }) => Some((
                gone.iter().map(String::as_str).collect(),
                refused.iter().map(String::as_str).collect(),
            )),
            _ => None,
        })
        .unwrap_or_default()
}

/// Why there is nothing to review, where it changes no file.
fn nothing(r: &Review) -> Option<&str> {
    match &r.verdict {
        Verdict::Nothing { why } => Some(why),
        _ => None,
    }
}

/// Whether the checks still run, where the review has no verdict (atl-107.65): not every one has
/// ended, or never will.
fn undecided(r: &Review) -> Option<bool> {
    match r.verdict {
        Verdict::Checking => Some(true),
        Verdict::Unfinished { .. } => Some(false),
        _ => None,
    }
}

/// How many files the result changes.
fn changed(r: &Review) -> usize {
    r.checks
        .iter()
        .find_map(|c| match &c.found {
            Some(Found::Generated { changed, .. }) => Some(*changed),
            _ => None,
        })
        .unwrap_or(0)
}

/// A difference's lines as the material shows them, and how many of them change.
fn diff(lines: &[DiffLine]) -> (Vec<(Mark, String)>, usize) {
    let mut n = 0;
    let shown = lines
        .iter()
        .map(|l| match l.kind {
            DiffKind::Added => {
                n += 1;
                (Mark::Added, l.text.clone())
            }
            DiffKind::Removed => (Mark::Removed, l.text.clone()),
            DiffKind::Same => (Mark::Context, l.text.clone()),
            DiffKind::Skipped => (Mark::Hunk, words::plain(&l.text)),
        })
        .collect();
    (shown, n)
}

/// A box of lines, as a result's.
fn lines_box(ui: &mut Ui, lines: &[(Mark, String)], border: Option<egui::Color32>, salt: &str) {
    let t = Tokens::of(ui.ctx());
    egui::Frame::new()
        .fill(t.colour.sunken)
        .stroke(egui::Stroke::new(1.0, border.unwrap_or(t.colour.line)))
        .corner_radius(f32::from(t.radius.frame))
        .inner_margin(egui::Margin::symmetric(0, t.space.gap as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt(("review-lines", salt))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (mark, text) in lines {
                        ui.add(crate::atoms::DiffLine::new(*mark, text));
                    }
                });
        });
}

fn small(ui: &mut Ui, words: &str, ink: Ink) {
    let t = Tokens::of(ui.ctx());
    ui.add(
        egui::Label::new(
            RichText::new(words)
                .font(t.font(t.text.small))
                .color(t.ink(ink)),
        )
        .wrap(),
    );
}

fn fold(
    ui: &mut Ui,
    expanded: &mut std::collections::BTreeSet<(String, atlas_api::ReviewFunctionId)>,
    key: (String, atlas_api::ReviewFunctionId),
    label: &str,
) -> bool {
    let open = expanded.contains(&key);
    let shown = words::review_fold(label, open);
    if ui
        .push_id(("review-fold", &key, label), |ui| {
            ui.add(
                Button::new(&shown, ButtonKind::Secondary)
                    .named(label)
                    .small(),
            )
            .clicked()
        })
        .inner
    {
        if open {
            expanded.remove(&key);
        } else {
            expanded.insert(key.clone());
        }
    }
    expanded.contains(&key)
}

/// A function of the pull request in the queue (board `ReviewFunction`): its decision's dot and
/// its new name, the old name and the image under it, then what it changes and how many items
/// it leaves open. Found by [`words::review_function_row`]; whether it was clicked.
fn function_row(ui: &mut Ui, f: &atlas_api::ReviewFunction, selected: bool) -> bool {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let dot = match f.mark {
        atlas_api::ReviewMark::Ok => c.green,
        atlas_api::ReviewMark::Returned { .. } => c.amber,
        atlas_api::ReviewMark::Unread => c.blue,
    };
    let mut frame = egui::Frame::new();
    if selected {
        frame = frame.fill(c.teal_fill);
    }
    let r = frame
        .corner_radius(f32::from(t.radius.control))
        .inner_margin(egui::Margin::symmetric(9, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.tight;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.small;
                let (at, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(at.center(), 3.5, dot);
                ui.add(
                    egui::Label::new(
                        RichText::new(words::entry(&f.name, &f.id.function, false))
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    )
                    .truncate(),
                );
            });
            let indent = |ui: &mut Ui, text: &str, colour| {
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(text).font(t.font(t.text.small)).color(colour),
                        )
                        .wrap(),
                    );
                });
            };
            indent(
                ui,
                &format!(
                    "← {} · {}",
                    f.id.function.function,
                    words::review_function_image(&f.id)
                ),
                c.muted,
            );
            let mut changes = Vec::new();
            if f.summary.name {
                changes.push("name".to_string());
            }
            if f.summary.prototype {
                changes.push("prototype".to_string());
            }
            for (count, label) in [
                (f.summary.locals, "locals"),
                (f.summary.globals, "globals"),
                (f.summary.structures, "structures"),
            ] {
                if count > 0 {
                    changes.push(format!("{count} {label}"));
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.add_space(14.0);
                ui.spacing_mut().item_spacing.x = t.space.small;
                let (open, colour) = match f.open_items {
                    Some(0) => ("nothing open".to_string(), c.muted),
                    Some(n) => (format!("{n} open"), c.amber),
                    None => (words::open_unknown(f).to_string(), c.muted),
                };
                // One line, so it reads (and is found) as what it changes and what it leaves open.
                let font = t.font(t.text.small);
                let mut job = egui::text::LayoutJob::default();
                let mut put = |text: &str, colour| {
                    job.append(text, 0.0, egui::TextFormat::simple(font.clone(), colour));
                };
                if !changes.is_empty() {
                    put(&changes.join(" · "), c.soft);
                    put(" · ", c.soft);
                }
                put(&open, colour);
                ui.add(egui::Label::new(job).wrap());
            });
        })
        .response;
    if selected {
        crate::atoms::border(
            ui.painter(),
            r.rect,
            t.radius.control,
            c.teal_line,
            crate::theme::Line::Solid,
        );
    }
    let label = words::review_function_row(f);
    let r = ui.interact(
        r.rect,
        ui.id().with(("review-function", &f.id)),
        egui::Sense::click(),
    );
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &label));
    r.clicked()
}

impl ReviewView {
    /// Opening Review and its Refresh action both revalidate external state through the cache.
    pub(crate) fn revalidate(&mut self, visible: bool) -> bool {
        let opened = visible && !self.visible;
        self.visible = visible;
        opened | std::mem::take(&mut self.refresh_requested)
    }

    /// The screen, in the queue, the material and the result columns.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        cols: &Columns,
        status: &mut Option<String>,
    ) {
        let review = match atlas.review(atlas.revision()) {
            Ok(r) => Some(r),
            Err(Refusal::Loading) => None,
            Err(_) => None,
        };
        if let Some(r) = &review {
            if self
                .of
                .as_ref()
                .is_none_or(|(pr, head)| pr != &r.pr || head != &r.head)
            {
                let functions = atlas.review_functions(atlas.revision());
                if matches!(functions, Err(Refusal::Loading)) {
                    ui.ctx().request_repaint();
                } else {
                    let functions = functions.unwrap_or_default();
                    jobs.opened_review(status);
                    self.of = Some((r.pr.clone(), r.head.clone()));
                    self.merge_asking = false;
                    self.merge_refusal = None;
                    self.selection = self
                        .opening
                        .take()
                        .filter(|(pr, id)| pr == &r.pr && functions.iter().any(|f| &f.id == id))
                        .map(|(_, id)| Selection::Function(id))
                        .or_else(|| functions.first().map(|f| Selection::Function(f.id.clone())))
                        .or_else(|| r.changes.first().map(|c| Selection::Change(c.id)));
                    self.tab = if r.mine.is_some() {
                        Tab::Header
                    } else {
                        Tab::C
                    };
                    self.own = false;
                    self.edited.clear();
                }
            }
        }
        if let Some(q) = cols.queue {
            crate::blocks::shell::column(ui, q, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("review-queue")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.queue(ui, atlas, jobs, review.as_ref(), status)
                    });
            });
        }
        self.shortcuts(ui, atlas, review.as_ref());
        crate::blocks::shell::column(ui, cols.material, |ui| {
            let function = review.as_ref().filter(|r| r.mine.is_none()).and_then(|_| {
                atlas
                    .review_functions(atlas.revision())
                    .ok()?
                    .into_iter()
                    .find(|f| self.function() == Some(&f.id))
            });
            let mut content = ui.max_rect();
            // The action bar: one row stuck to the column's foot, and a refusal over it.
            let footer = function
                .as_ref()
                .filter(|_| review.as_ref().is_some_and(|r| !r.merged))
                .map(|_| {
                    let t = Tokens::of(ui.ctx());
                    let refusal = if self.mark_refusal.is_some() {
                        t.space.control + t.space.small
                    } else {
                        0.0
                    };
                    let height = t.space.control + t.space.section + refusal;
                    let footer = egui::Rect::from_min_max(
                        egui::pos2(
                            content.left(),
                            (content.bottom() - height).max(content.top()),
                        ),
                        content.max,
                    );
                    content.max.y = footer.top();
                    footer
                });
            ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
                // A function's result switch is below its own sections (board `ReviewFunction`).
                if let Some(review) = review.as_ref().filter(|_| function.is_none()) {
                    self.material_heading(ui, review);
                }
                egui::ScrollArea::vertical()
                    .id_salt(("review-material", &self.selection))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if !self.function_material(ui, atlas, review.as_ref()) {
                            self.material(ui, atlas, review.as_ref());
                        }
                    });
            });
            if let (Some(rect), Some(function), Some(review)) = (footer, function, &review) {
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    ui.separator();
                    self.decision(ui, atlas, review, &function);
                });
            }
        });
        if let (Some(rect), Some(r)) = (cols.result, &review) {
            crate::blocks::shell::column(ui, rect, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("review-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.verdict(ui, r, atlas, jobs, status));
            });
        }
    }

    /// The queue: the pull request, its review in its row, another asked for; what it changes.
    fn queue(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        review: Option<&Review>,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        ui.spacing_mut().item_spacing.y = t.space.section;
        let reviewing = |j: &Job| matches!(j, Job::Review { .. } | Job::ReviewChanges);
        let failing = review.map_or(0, |r| {
            r.checks
                .iter()
                .filter(|c| c.outcome != Outcome::Pass)
                .count()
        });
        let mine = review.and_then(|r| r.mine.as_ref());
        let label = review.map(|r| match mine {
            Some(_) => words::WHAT_I_CHANGED.to_string(),
            None => format!("pull request {}", r.pr),
        });
        let mut sections = vec![ListSection {
            title: if mine.is_some() {
                words::WHAT_I_CHANGED
            } else {
                words::PULL_REQUEST
            },
            count: None,
            note: None,
            items: review
                .map(|r| ListItem {
                    title: &r.pr,
                    note: if nothing(r).is_some() {
                        words::NOTHING_TO_COMMIT.to_lowercase()
                    } else if mine.is_some() {
                        words::mine_note(matches!(r.verdict, Verdict::Accept), failing)
                    } else {
                        words::review_note(matches!(r.verdict, Verdict::Accept), failing)
                    },
                    ink: if nothing(r).is_some() {
                        Ink::Soft
                    } else if matches!(r.verdict, Verdict::Accept) {
                        Ink::Green
                    } else {
                        Ink::RedSoft
                    },
                    aside: None,
                    selected: true,
                    label: label.clone().unwrap_or_default(),
                })
                .into_iter()
                .collect(),
            more: None,
        }];
        if review.is_none() {
            sections[0].note = Some(words::NO_REVIEW.into());
        }
        match review.filter(|r| r.mine.is_none()) {
            Some(r) => self.pull_card(ui, atlas, r, failing),
            None => {
                ItemList::new(&sections).show(ui);
            }
        }
        // The review running, or how it ended, in its row.
        match jobs.of(reviewing) {
            Some(Shown::Running { line, .. }) => {
                let pr = match jobs.progress().map(|p| &p.job) {
                    Some(Job::Review { pr }) => pr.clone(),
                    Some(Job::ReviewChanges) => words::WHAT_I_CHANGED.to_lowercase(),
                    _ => String::new(),
                };
                let title = words::reviewing(&pr);
                if JobRow::new("", RowLook::Running)
                    .title(&title)
                    .under(line.as_deref())
                    .button(
                        words::CANCEL,
                        ButtonKind::Secondary,
                        Some("Cancel the review"),
                    )
                    .label(&title)
                    .show(ui)
                    .button
                {
                    jobs.cancel();
                }
            }
            Some(Shown::Failed(why)) => {
                JobRow::new(&why, RowLook::Failed).show(ui);
            }
            _ => {}
        }
        if let Some(r) = review {
            if let Some(m) = mine {
                small(ui, &words::unsaved_out(m.unsaved.len()), Ink::Soft);
                for edit in &m.unsaved {
                    small(ui, &format!("· {}", words::plain(edit)), Ink::Muted);
                }
            }
            self.changes(ui, atlas, r);
        }
        if self.asking
            || jobs
                .form
                .as_ref()
                .is_some_and(|f| matches!(f, Form::Review { .. }))
        {
            self.ask(ui, atlas, jobs, status);
        } else {
            let label = if review.is_some() {
                words::REVIEW_ANOTHER
            } else {
                words::REVIEW_ONE
            };
            let mut asked = false;
            let mut mine_asked = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                asked = ui
                    .add(Button::new(label, ButtonKind::Secondary).small())
                    .clicked();
                // ATL-72: the working tree against HEAD.
                let mine_label = if mine.is_some() {
                    words::REVIEW_MINE_AGAIN
                } else {
                    words::REVIEW_MINE
                };
                mine_asked = ui
                    .add(Button::new(mine_label, ButtonKind::Secondary).small())
                    .clicked();
            });
            if asked {
                self.asking = true;
                jobs.ask(Form::review());
            }
            if mine_asked {
                self.edited.clear();
                jobs.start(atlas, Job::ReviewChanges, status);
            }
        }
        if let Some(why) = jobs.refused_of(|j| matches!(j, Job::ReviewChanges)) {
            crate::blocks::Refused::new(why).show(ui);
        }
        // Discovery adds other requests; the opened review's own subjects are always above it.
        self.pull_requests(ui, atlas, jobs, review, status);
    }

    fn function(&self) -> Option<&atlas_api::ReviewFunctionId> {
        match &self.selection {
            Some(Selection::Function(id)) => Some(id),
            _ => None,
        }
    }

    fn changes(&mut self, ui: &mut Ui, atlas: &dyn Atlas, r: &Review) {
        let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
        let conflicted: Vec<&str> = conflicts(r).iter().map(|c| c.subject.as_str()).collect();
        // A function's header diff can omit distant type definitions. Keep API structures
        // independently selectable even when their choices also belong to a function's card.
        let visible: Vec<_> = r
            .changes
            .iter()
            .filter(|c| {
                c.kind == atlas_api::ChangeKind::Structure
                    || !functions.iter().any(|f| f.changes.contains(&c.id))
            })
            .collect();
        let open = self.selection.clone();
        let change_items = || -> Vec<ListItem<'_>> {
            visible
                .iter()
                .map(|c| ListItem {
                    title: &c.subject,
                    note: words::change_row_note(c, &conflicted),
                    ink: if conflicted.contains(&c.subject.as_str()) {
                        Ink::RedSoft
                    } else {
                        Ink::Soft
                    },
                    aside: Some(&c.library),
                    selected: open == Some(Selection::Change(c.id)),
                    label: row_label(c),
                })
                .collect()
        };
        if r.mine.is_none() {
            // Board `ReviewFunction`: the functions, each with its decision's dot, then what is
            // of no one function.
            let t = Tokens::of(ui.ctx());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.tight;
                function::section_named(
                    ui,
                    "Functions",
                    &functions.len().to_string(),
                    words::REVIEW_FUNCTIONS,
                );
                for f in &functions {
                    let selected = self.function() == Some(&f.id);
                    if function_row(ui, f, selected) {
                        self.selection = Some(Selection::Function(f.id.clone()));
                    }
                }
                small(ui, "J / K next / previous · N next unread", Ink::Muted);
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.tight;
                function::section(ui, "Not tied to one function", "");
                if visible.is_empty() {
                    small(
                        ui,
                        "nothing: every change belongs to a function above",
                        Ink::Muted,
                    );
                    return;
                }
                let sections = [ListSection {
                    title: "",
                    count: None,
                    note: None,
                    items: change_items(),
                    more: None,
                }];
                if let Some((_, i)) = ui
                    .push_id(("opened-review-changes", &r.pr), |ui| {
                        ItemList::new(&sections).show(ui)
                    })
                    .inner
                {
                    self.selection = Some(Selection::Change(visible[i].id));
                }
            });
            return;
        }
        let names: Vec<_> = functions
            .iter()
            .map(|f| words::entry(&f.name, &f.id.function, false))
            .collect();
        let mut items: Vec<_> = functions
            .iter()
            .zip(&names)
            .map(|(f, name)| ListItem {
                title: name,
                note: words::review_function_summary(f),
                ink: match f.mark {
                    atlas_api::ReviewMark::Ok => Ink::Green,
                    atlas_api::ReviewMark::Returned { .. } => Ink::RedSoft,
                    _ => Ink::Soft,
                },
                aside: Some(&f.id.function.library),
                selected: self.function() == Some(&f.id),
                label: words::review_function_row(f),
            })
            .collect();
        items.extend(change_items());
        let sections = [ListSection {
            title: words::WHAT_IT_CHANGES,
            count: Some(r.changes.len()),
            note: Some(words::head_mine(&r.base)),
            items,
            more: None,
        }];
        if let Some((_, i)) = ui
            .push_id(("opened-review", &r.pr), |ui| {
                ItemList::new(&sections).show(ui)
            })
            .inner
        {
            self.selection = Some(if let Some(f) = functions.get(i) {
                Selection::Function(f.id.clone())
            } else {
                let c = visible[i - functions.len()];
                Selection::Change(c.id)
            });
        }
    }

    /// The pull request's card (board `ReviewFunction`): what it is, how far the review has got
    /// as a bar and three coloured counts, and whether every check passes.
    fn pull_card(&self, ui: &mut Ui, atlas: &dyn Atlas, r: &Review, failing: usize) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
        let title = atlas
            .pull_requests(atlas.revision())
            .ok()
            .and_then(|pulls| {
                pulls
                    .into_iter()
                    .find(|p| p.pull_request.pr == r.pr)
                    .map(|p| p.pull_request.title)
            })
            .filter(|title| !title.is_empty());
        let models: Vec<String> = {
            let mut out: Vec<String> = Vec::new();
            for f in &functions {
                if let Some(run) = &f.model_run {
                    if !out.contains(&run.model) {
                        out.push(run.model.clone());
                    }
                }
            }
            out
        };
        let images: Vec<String> = {
            let mut out: Vec<String> = Vec::new();
            for f in &functions {
                let image = words::review_function_image(&f.id);
                if !out.contains(&image) {
                    out.push(image);
                }
            }
            out
        };
        let (ok, returned) = (
            functions
                .iter()
                .filter(|f| f.mark == atlas_api::ReviewMark::Ok)
                .count(),
            functions
                .iter()
                .filter(|f| matches!(f.mark, atlas_api::ReviewMark::Returned { .. }))
                .count(),
        );
        let unread = functions.len() - ok - returned;
        let r_ = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                let mut heading = r.pr.clone();
                if let Some(title) = &title {
                    heading.push_str(&format!(" · {title}"));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(heading)
                            .font(t.bold_in(ui.ctx(), t.text.body))
                            .color(c.bright),
                    )
                    .wrap(),
                );
                let mut what = images.clone();
                what.push(match r.files.len() {
                    1 => "1 file".into(),
                    n => format!("{n} files"),
                });
                what.push(match functions.len() {
                    1 => "1 function".into(),
                    n => format!("{n} functions"),
                });
                if !models.is_empty() {
                    what.push(format!("by {}", models.join(", ")));
                }
                small(ui, &what.join(" · "), Ink::Soft);
                small(
                    ui,
                    &words::base_head(&r.against, &r.base, &r.head),
                    Ink::Muted,
                );
                // The bar: ok, returned and unread in their colours.
                let (bar, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 5.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(bar, 2.0, c.line);
                let total = functions.len().max(1) as f32;
                let mut x = bar.left();
                for (n, colour) in [(ok, c.green), (returned, c.amber), (unread, c.blue)] {
                    let w = bar.width() * n as f32 / total;
                    if w > 0.0 {
                        ui.painter().rect_filled(
                            egui::Rect::from_x_y_ranges(x..=x + w, bar.y_range()),
                            2.0,
                            colour,
                        );
                    }
                    x += w;
                }
                let font = t.font(t.text.small);
                let mut job = egui::text::LayoutJob::default();
                for (i, (n, word, colour)) in [
                    (ok, "ok", c.green),
                    (returned, "returned", c.amber),
                    (unread, "unread", c.blue),
                ]
                .into_iter()
                .enumerate()
                {
                    if i > 0 {
                        job.append("  ", 0.0, egui::TextFormat::simple(font.clone(), c.soft));
                    }
                    job.append("● ", 0.0, egui::TextFormat::simple(font.clone(), colour));
                    job.append(
                        &format!("{n} {word}"),
                        0.0,
                        egui::TextFormat::simple(font.clone(), c.soft),
                    );
                }
                let progress = words::review_progress(&functions);
                ui.add(egui::Label::new(job).wrap()).widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &progress)
                });
                if nothing(r).is_some() {
                    small(ui, &words::NOTHING_TO_REVIEW.to_lowercase(), Ink::Soft);
                    return;
                }
                if let Some(running) = undecided(r) {
                    let note = words::undecided_note(running, r.checks.len(), failing);
                    let ink = if failing > 0 { Ink::RedSoft } else { Ink::Soft };
                    small(ui, &note, ink);
                    return;
                }
                let accept = matches!(r.verdict, Verdict::Accept);
                let (mark, ink) = if accept {
                    ("✓", Ink::Green)
                } else {
                    ("✗", Ink::RedSoft)
                };
                small(
                    ui,
                    &format!("{mark} {}", words::review_note(accept, failing)),
                    ink,
                );
            })
            .response;
        let label = format!("pull request {}", r.pr);
        r_.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label));
    }

    fn pull_requests(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        review: Option<&Review>,
        status: &mut Option<String>,
    ) {
        small(ui, words::OPEN_PULL_REQUESTS, Ink::Soft);
        if ui
            .add(Button::new(words::REFRESH_PULL_REQUESTS, ButtonKind::Secondary).small())
            .clicked()
        {
            self.refresh_requested = true;
            ui.ctx().request_repaint();
        }
        let pulls = match atlas.pull_requests(atlas.revision()) {
            Ok(pulls) => pulls,
            Err(e) => {
                small(ui, &words::refusal(&e), Ink::Muted);
                return;
            }
        };
        if pulls.is_empty() {
            small(ui, words::NO_OPEN_PULL_REQUESTS, Ink::Muted);
        }
        ui.scope(|ui| {
            let t = Tokens::of(ui.ctx());
            ui.spacing_mut().item_spacing.y = t.space.tight;
            for pull in pulls
                .iter()
                .filter(|pull| review.is_none_or(|r| r.pr != pull.pull_request.pr))
            {
                let title =
                    words::pull_request_title(&pull.pull_request.pr, &pull.pull_request.title);
                let names: Vec<_> = pull
                    .functions
                    .iter()
                    .map(|f| words::entry(&f.name, &f.id.function, false))
                    .collect();
                let mut items = vec![ListItem {
                    title: &title,
                    note: words::pull_request_note(pull),
                    ink: match pull.unread {
                        Some(_) => Ink::RedSoft,
                        None => Ink::Soft,
                    },
                    aside: None,
                    selected: false,
                    label: title.clone(),
                }];
                items.extend(pull.functions.iter().zip(&names).map(|(f, name)| ListItem {
                    title: name,
                    note: words::review_function_summary(f),
                    ink: match f.mark {
                        atlas_api::ReviewMark::Ok => Ink::Green,
                        atlas_api::ReviewMark::Returned { .. } => Ink::RedSoft,
                        _ => Ink::Soft,
                    },
                    aside: Some(&f.id.function.library),
                    selected: false,
                    label: words::review_function_row(f),
                }));
                let sections = [ListSection {
                    title: "",
                    count: None,
                    note: None,
                    items,
                    more: None,
                }];
                if let Some((_, index)) = ui
                    .push_id(("pull-request-functions", &pull.pull_request.pr), |ui| {
                        ItemList::new(&sections).show(ui)
                    })
                    .inner
                {
                    self.opening = index
                        .checked_sub(1)
                        .and_then(|i| pull.functions.get(i))
                        .map(|function| (pull.pull_request.pr.clone(), function.id.clone()));
                    jobs.start(
                        atlas,
                        Job::Review {
                            pr: pull.pull_request.pr.clone(),
                        },
                        status,
                    );
                }
            }
        });
    }

    /// A pull request asked for in place: its field, and Review it.
    fn ask(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        let mut pr = match &jobs.form {
            Some(Form::Review { pr }) => pr.clone(),
            _ => String::new(),
        };
        let refusal = jobs
            .refusal_of(Some("pr"))
            .or_else(|| jobs.refusal_of(None));
        let mut start = false;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.small;
            let r = refusal
                .as_deref()
                .map(|text| crate::atoms::Refusal { text, fixes: &[] });
            let out = Field::new(Id::new("review-pr"), words::REVIEW_FIELD, &pr)
                .label_width(0.0)
                .refusal(r)
                .show(ui);
            match out.action {
                Some(FieldAction::Edited(t)) => pr = t,
                Some(FieldAction::Submitted(t)) => {
                    pr = t;
                    start = true;
                }
                _ => {}
            }
            small(ui, words::REVIEW_HINT, Ink::Muted);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                start |= ui
                    .add(Button::new(words::REVIEW_START, ButtonKind::Primary).small())
                    .clicked();
                if ui
                    .add(Button::new(words::CANCEL, ButtonKind::Secondary).small())
                    .clicked()
                {
                    self.asking = false;
                    jobs.close();
                }
            });
        });
        if self.asking || jobs.form.is_some() {
            jobs.form = Some(Form::Review { pr: pr.clone() });
        }
        if start {
            jobs.start(
                atlas,
                Job::Review {
                    pr: pr.trim().into(),
                },
                status,
            );
            if jobs.running() {
                self.asking = false;
            }
        }
    }

    /// The action bar (board `ReviewFunction`), one row at the column's foot: the comment for the
    /// model, Mark ok, Return with comment, Mark unread and Next unread, each with its key.
    fn decision(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        review: &Review,
        function: &atlas_api::ReviewFunction,
    ) {
        let t = Tokens::of(ui.ctx());
        let buttons: [(&str, &str, ButtonKind); 4] = [
            ("Mark ok (O)", words::REVIEW_OK, ButtonKind::Primary),
            ("Return (R)", words::REVIEW_RETURN, ButtonKind::Secondary),
            ("Unread", words::REVIEW_UNREAD, ButtonKind::Secondary),
            ("Next unread (N)", words::REVIEW_NEXT, ButtonKind::Secondary),
        ];
        let spacing = t.space.gap;
        let widths: f32 = buttons
            .iter()
            .map(|(shown, _, _)| {
                ui.fonts_mut(|f| {
                    f.layout_no_wrap(shown.to_string(), t.font(t.text.body), t.colour.fg)
                        .size()
                        .x
                }) + 2.0 * t.space.button_small.x
                    + spacing
                    + 2.0
            })
            .sum();
        let mut returning = self.shortcut == Some(egui::Key::R);
        let mut mark = (self.shortcut == Some(egui::Key::O)).then_some(atlas_api::ReviewMark::Ok);
        let mut next = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            let width = (ui.available_width() - widths - spacing).max(120.0);
            let out = Field::new(
                Id::new(("review-comment", &review.pr, &function.id, &function.head)),
                "",
                &self.comment,
            )
            .accessible(Some(words::REVIEW_COMMENT))
            .label_width(0.0)
            .width(width)
            .show(ui);
            if self.comment.is_empty() && !out.input.has_focus() {
                ui.painter()
                    .with_clip_rect(out.input.rect.shrink(2.0))
                    .text(
                        out.input.rect.left_center() + egui::vec2(t.space.input.x, 0.0),
                        egui::Align2::LEFT_CENTER,
                        words::REVIEW_COMMENT,
                        t.font(t.text.small),
                        t.colour.muted,
                    );
            }
            match out.action {
                Some(FieldAction::Edited(text)) => self.comment = text,
                Some(FieldAction::Submitted(text)) => {
                    self.comment = text;
                    returning = true;
                }
                _ => {}
            }
            for (i, (shown, name, kind)) in buttons.iter().enumerate() {
                let enabled = i != 1 || !self.comment.trim().is_empty();
                let clicked = ui
                    .add_enabled(enabled, Button::new(shown, *kind).named(name).small())
                    .clicked();
                match (i, clicked) {
                    (0, true) => mark = Some(atlas_api::ReviewMark::Ok),
                    (1, true) => returning = true,
                    (2, true) => mark = Some(atlas_api::ReviewMark::Unread),
                    (3, true) => next = true,
                    _ => {}
                }
            }
        });
        if next {
            self.next_function(atlas, true, true);
        }
        if returning && self.comment.trim().is_empty() {
            self.mark_refusal = Some("Add a comment before returning this function.".into());
        }
        if returning && !self.comment.trim().is_empty() {
            mark = Some(atlas_api::ReviewMark::Returned {
                comment: self.comment.clone(),
            });
        }
        if let Some(mark) = mark {
            self.mark_refusal = atlas
                .mark_review(atlas_api::MarkReview {
                    against: atlas.revision(),
                    pr: review.pr.clone(),
                    function: function.id.clone(),
                    head: function.head.clone(),
                    mark,
                })
                .err()
                .map(|why| words::refusal(&why));
        }
        if let Some(why) = &self.mark_refusal {
            crate::blocks::Refused::new(why).show(ui);
        }
    }

    /// Keep the result switch above the scrolling choices and comment form. Its buttons
    /// must stay visible and accessible even when a function has many sourced choices.
    fn material_heading(&mut self, ui: &mut Ui, r: &Review) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let stops = !gone(r).1.is_empty();
        let mut tab = self.tab;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            ui.label(
                RichText::new(words::WHAT_IT_DOES)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            ui.label(
                RichText::new(words::result_sub(stops, changed(r)))
                    .font(t.font(t.text.body))
                    .color(c.muted),
            );
        });
        if !stops {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (w, k) in [
                    (words::TAB_HEADER, Tab::Header),
                    (words::TAB_MANUAL, Tab::Manual),
                    (words::TAB_C, Tab::C),
                ] {
                    if crate::blocks::shell::choice(ui, w, tab == k).clicked() {
                        tab = k;
                    }
                }
            });
        }
        self.tab = tab;
    }

    /// The material: what the change open does to the result, or what the pull request adds and
    /// the files it stops being generated.
    fn material(&mut self, ui: &mut Ui, atlas: &dyn Atlas, review: Option<&Review>) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        ui.spacing_mut().item_spacing.y = t.space.card_gap;
        let Some(r) = review else {
            InfoCard::new(CardLook::Plain)
                .title(words::NO_REVIEW, false)
                .part(CardPart::Text(words::NO_REVIEW_NOTE, Ink::Soft))
                .show(ui);
            return;
        };
        let (gone_files, refused) = gone(r);
        let stops = !refused.is_empty();
        let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
        let open = match &self.selection {
            Some(Selection::Change(id)) => r.changes.iter().find(|c| c.id == *id),
            Some(Selection::Function(id)) => functions.iter().find(|f| &f.id == id).and_then(|f| {
                f.changes
                    .iter()
                    .filter_map(|id| r.changes.iter().find(|c| c.id == *id))
                    .find(|c| c.file.starts_with("names/"))
                    .or_else(|| {
                        f.changes
                            .first()
                            .and_then(|id| r.changes.iter().find(|c| c.id == *id))
                    })
            }),
            None => None,
        };
        if stops {
            // The pull request adds an entry the measurements do not have: the library is not
            // written at all.
            let conflicted = conflicts(r);
            let added = open.filter(|c| conflicted.iter().any(|x| x.subject == c.subject));
            if let Some(change) = added {
                small(ui, &words::adds(change.kind.words()), Ink::Soft);
                let lines: Vec<(Mark, String)> = change
                    .fields
                    .iter()
                    .filter_map(|f| {
                        f.after
                            .as_ref()
                            .map(|a| (Mark::Added, words::added_line(&f.field, a)))
                    })
                    .collect();
                lines_box(ui, &lines, None, "added");
            }
            if !gone_files.is_empty() {
                small(ui, &words::gone_files(gone_files.len()), Ink::RedSoft);
                let lines: Vec<(Mark, String)> = gone_files
                    .iter()
                    .map(|f| (Mark::Removed, f.to_string()))
                    .collect();
                lines_box(ui, &lines, Some(c.red_line), "gone");
                small(ui, &words::why_gone(gone_files.len()), Ink::Soft);
            }
            return;
        }
        let Some(change) = open else {
            let text = nothing(r).map_or_else(|| words::accept_text(&r.changes), words::plain);
            small(ui, &text, Ink::Soft);
            return;
        };
        // Every result of a selected function shares the annotation fold's exact image request.
        let function = if r.mine.is_none() {
            match atlas.review_functions(atlas.revision()) {
                Ok(functions) => functions
                    .into_iter()
                    .find(|f| self.function() == Some(&f.id)),
                Err(why) => {
                    small(ui, &words::refusal(&why), Ink::Muted);
                    return;
                }
            }
        } else {
            None
        };
        let detail = match &function {
            Some(function) => atlas.review_function_after(atlas.revision(), &function.id),
            None => atlas.review_detail(atlas.revision(), change.id),
        };
        let d = match detail {
            Ok(d) => d,
            Err(e) => {
                small(ui, &words::refusal(&e), Ink::Muted);
                return;
            }
        };
        let subject = function
            .as_ref()
            .map_or(change.subject.as_str(), |f| f.name.as_str());
        let (lines, note) = match self.tab {
            Tab::Header => {
                let (shown, n) = diff(&d.header);
                let file = words::header_path(&change.library);
                (shown, words::diff_note(&file, n))
            }
            Tab::Manual => {
                let (shown, n) = diff(&d.manual);
                let file = format!("man/man3/{subject}.3");
                (
                    shown,
                    format!("{} {}", words::diff_note(&file, n), words::MANUAL_SOURCE),
                )
            }
            Tab::C => {
                let (shown, _) = diff(&d.c);
                (
                    shown,
                    format!("The decompiled C of {}, {}", subject, words::C_AS_READ),
                )
            }
        };
        small(ui, &note, Ink::Soft);
        if lines.is_empty() {
            for n in &d.notes {
                small(ui, &words::plain(n), Ink::Muted);
            }
        } else {
            lines_box(ui, &lines, None, "diff");
        }
        let in_step = if r.mine.is_some() {
            words::MINE_IN_STEP
        } else {
            words::IN_STEP
        };
        small(ui, in_step, Ink::Muted);
    }

    fn merge(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, review: &Review) {
        if review.merged {
            small(ui, words::MERGED_REVIEW, Ink::Green);
            return;
        }
        if undecided(review).is_some() {
            self.merge_asking = false;
            small(ui, words::MERGE_NOT_CHECKED, Ink::Muted);
            return;
        }
        let offered = matches!(review.verdict, Verdict::Accept)
            && atlas
                .pull_requests(atlas.revision())
                .ok()
                .is_some_and(|pulls| {
                    pulls.iter().any(|pull| {
                        pull.pull_request.pr == review.pr
                            && pull.pull_request.head == review.head
                            && pull.all_ok()
                    })
                });
        if !offered {
            self.merge_asking = false;
            small(ui, words::MERGE_NOT_READY, Ink::Muted);
        } else if self.merge_asking {
            let rows = [vec![
                crate::blocks::AskButton {
                    label: words::MERGE_YES,
                    kind: ButtonKind::Primary,
                    hint: None,
                },
                crate::blocks::AskButton {
                    label: words::CANCEL,
                    kind: ButtonKind::Secondary,
                    hint: None,
                },
            ]];
            match crate::blocks::AskCard::new(crate::blocks::AskLook::Plain, words::MERGE_CONFIRM)
                .body(Some(words::MERGE_EXPLAIN))
                .rows(&rows)
                .show(ui)
                .button
            {
                Some((0, 0)) => {
                    self.merge_refusal = atlas
                        .merge_review(atlas_api::MergeReview {
                            against: atlas.revision(),
                            pr: review.pr.clone(),
                            head: review.head.clone(),
                        })
                        .err()
                        .map(|why| words::refusal(&why));
                    self.merge_asking = false;
                }
                Some((0, 1)) => self.merge_asking = false,
                _ => {}
            }
        } else if ui
            .add(Button::new(words::MERGE_REVIEW, ButtonKind::Primary))
            .clicked()
        {
            self.merge_asking = true;
        }
        if let Some(why) = &self.merge_refusal {
            crate::blocks::Refused::new(why).show(ui);
        }
    }

    /// The result: the verdict with its checks, the function's context, why it fails or that
    /// nothing is left to fix.
    fn verdict(
        &mut self,
        ui: &mut Ui,
        r: &Review,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        ui.spacing_mut().item_spacing.y = t.space.section;
        let accept = matches!(r.verdict, Verdict::Accept);
        let open = r.open_reading_items();
        let open_card = |ui: &mut Ui| {
            if open > 0 {
                InfoCard::new(CardLook::Partial)
                    .title(&format!("{open} reading items remain open"), false)
                    .part(CardPart::Text(
                        "Their reasons are listed in the changes. Acceptance keeps them open.",
                        Ink::Muted,
                    ))
                    .label("Open reading items")
                    .show(ui);
            }
            if let Some(why) = &r.readings_unread {
                InfoCard::new(CardLook::Partial)
                    .title(words::OPEN_ITEMS_UNREAD, false)
                    .part(CardPart::Text(&words::open_items_unread(why), Ink::Muted))
                    .label(words::OPEN_ITEMS_UNREAD)
                    .show(ui);
            }
        };
        if let Some(m) = &r.mine {
            open_card(ui);
            self.mine(ui, r, m, atlas, jobs, status);
            if accept {
                return;
            }
        } else {
            self.pull_verdict(ui, r, atlas, status);
        }
        self.function_context(ui, atlas, r);
        let rejected = matches!(r.verdict, Verdict::Reject { .. });
        if r.mine.is_none() && !rejected {
            open_card(ui);
        }
        if accept {
            // Open items still being read, or never read, are not none (atl-107.65).
            if open > 0 || r.readings_pending || r.readings_unread.is_some() {
                return;
            }
            let sources: Vec<String> = r.changes.iter().flat_map(|c| c.sources.clone()).collect();
            InfoCard::new(CardLook::Plain)
                .title(words::NOTHING_TO_FIX, false)
                .part(CardPart::Text(&words::nothing_to_fix(&sources), Ink::Soft))
                .label(words::NOTHING_TO_FIX)
                .show(ui);
            return;
        }
        self.why_it_fails(ui, r);
        // What to fix comes first.
        if r.mine.is_none() && rejected {
            open_card(ui);
        }
    }

    /// The checks as rows, and how many pass.
    fn rows(r: &Review) -> (Vec<CheckRow<'_>>, String) {
        let rows: Vec<CheckRow> = r
            .checks
            .iter()
            .map(|c| CheckRow {
                pass: c.outcome == Outcome::Pass,
                label: words::check_label(&c.check),
                note: words::check_note(&c.check, c.outcome, c.found.as_ref(), &c.said),
            })
            .collect();
        // Of checks still running, how many ended: those that pass are not the review's yet.
        let count = if r.pending.is_empty() {
            crate::blocks::check_list::passing(&rows)
        } else {
            words::checks_ended(rows.len(), rows.len() + r.pending.len())
        };
        (rows, count)
    }

    /// ATL-72: the working tree's verdict (ready to commit or not, Copy the summary giving the
    /// commit message), its checks, what it changes per platform and library, the files outside
    /// the data, and the commit: one or one per library, its message editable, Commit running as
    /// a job in its row; the commits made, once made.
    fn mine(
        &mut self,
        ui: &mut Ui,
        r: &Review,
        m: &atlas_api::Mine,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        status: &mut Option<String>,
    ) {
        let accept = matches!(r.verdict, Verdict::Accept);
        let (checks, count) = Self::rows(r);
        // Nothing changed was not checked: no count of checks, no list of them.
        let count = if checks.is_empty() {
            String::new()
        } else {
            count
        };
        let text = nothing(r).map_or_else(
            || words::mine_text(accept, r.files.len(), m.outside.len()),
            words::plain,
        );
        let (look, ink, title) = if nothing(r).is_some() {
            (CardLook::Plain, Ink::Bright, words::NOTHING_TO_COMMIT)
        } else if accept && m.outside.is_empty() {
            (CardLook::Good, Ink::Green, words::READY_TO_COMMIT)
        } else {
            (CardLook::Bad, Ink::RedSoft, words::NOT_READY)
        };
        let out = InfoCard::new(look)
            .head(words::VERDICT, ink)
            .state(&count, Ink::Muted)
            .title(title, true)
            .part(CardPart::Text(&text, Ink::Fg))
            .primary(
                words::COPY_SUMMARY,
                ButtonKind::Primary,
                Some(words::COPY_NOTE_MINE),
            )
            .label(words::VERDICT)
            .show(ui);
        if out.primary {
            ui.ctx().copy_text(r.summary.clone());
            *status = Some(COPIED.into());
        }
        if !m.outside.is_empty() {
            let listed = m.outside.join("\n");
            InfoCard::new(CardLook::Bad)
                .head(words::OUTSIDE_TITLE, Ink::RedSoft)
                .part(CardPart::Text(words::OUTSIDE_NOTE, Ink::Fg))
                .part(CardPart::Pairs(vec![("", listed.as_str())]))
                .label(words::OUTSIDE_TITLE)
                .show(ui);
        }
        if !m.committed.is_empty() {
            let heads: Vec<String> = m
                .committed
                .iter()
                .map(|k| words::committed_head(&k.commit, k.files))
                .collect();
            let pairs: Vec<(&str, &str)> = heads
                .iter()
                .zip(&m.committed)
                .map(|(h, k)| (h.as_str(), k.subject.as_str()))
                .collect();
            InfoCard::new(CardLook::Good)
                .head(words::COMMITTED, Ink::Green)
                .part(CardPart::Pairs(pairs))
                .part(CardPart::Small(words::COMMITTED_NOTE, Ink::Soft))
                .label(words::COMMITTED)
                .show(ui);
        } else if accept && m.outside.is_empty() {
            // Its own ids, so a click is the same control's from one frame to the next.
            ui.push_id("review-commit", |ui| {
                self.commit(ui, m, atlas, jobs, status)
            });
        }
        if nothing(r).is_some() {
            return;
        }
        // What it changes, library by library: what each was named, retyped, made ready, taken
        // across and annotated, the files of no one library apart.
        let rows: Vec<(String, String)> = m
            .libraries
            .iter()
            .map(|l| {
                let said = if l.platform.is_some() {
                    words::mine_counts(
                        [
                            l.named.len(),
                            l.retyped.len(),
                            l.ready.len(),
                            l.taken.len(),
                            l.annotated.len(),
                        ],
                        l.other.len(),
                        l.files.len(),
                    )
                } else {
                    l.files.join(", ")
                };
                (words::mine_library(l.platform.as_deref(), &l.library), said)
            })
            .collect();
        let pairs: Vec<(&str, &str)> = rows.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        InfoCard::new(CardLook::Plain)
            .head(words::BY_LIBRARY, Ink::Muted)
            .part(CardPart::Pairs(pairs))
            .label(words::BY_LIBRARY)
            .show(ui);
        CheckList::new(words::CHECKS, &checks).show(ui);
    }

    /// The commit: one or one per library, each message editable, and Commit.
    fn commit(
        &mut self,
        ui: &mut Ui,
        m: &atlas_api::Mine,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let committing = |j: &Job| matches!(j, Job::Commit { .. });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            ui.label(
                RichText::new(words::COMMIT)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            ui.add_space(t.space.gap);
            ui.spacing_mut().item_spacing.x = 4.0;
            for (w, per) in [
                (words::COMMIT_WHOLE, false),
                (words::COMMIT_PER_LIBRARY, true),
            ] {
                if crate::blocks::shell::choice(ui, w, self.per_library == per).clicked()
                    && self.per_library != per
                {
                    self.per_library = per;
                    self.edited.clear();
                }
            }
        });
        small(ui, words::COMMIT_NOTE, Ink::Soft);
        let messages: Vec<(String, &str)> = if self.per_library {
            m.parts
                .iter()
                .map(|p| (p.of.clone(), p.message.as_str()))
                .collect()
        } else {
            vec![(String::new(), m.message.as_str())]
        };
        self.edited.resize(messages.len(), None);
        for (i, (of, message)) in messages.iter().enumerate() {
            if !of.is_empty() {
                small(ui, of, Ink::Muted);
            }
            let mut text = self.edited[i]
                .clone()
                .unwrap_or_else(|| message.to_string());
            let label = if of.is_empty() {
                words::COMMIT_MESSAGE.to_string()
            } else {
                format!("{} {of}", words::COMMIT_MESSAGE)
            };
            let id = Id::new(("commit-message", self.per_library, i));
            if crate::blocks::TextArea::new(id, &label, 4).show(ui, &mut text) {
                self.edited[i] = (text != *message).then_some(text);
            }
        }
        match jobs.of(committing) {
            Some(Shown::Running { line, .. }) => {
                JobRow::new("", RowLook::Running)
                    .title(words::COMMITTING)
                    .under(line.as_deref())
                    .label(words::COMMITTING)
                    .show(ui);
                return;
            }
            Some(Shown::Failed(why)) => {
                JobRow::new(&why, RowLook::Failed).show(ui);
            }
            _ => {}
        }
        if let Some(why) = jobs.refused_of(committing) {
            crate::blocks::Refused::new(why).show(ui);
        }
        if ui
            .add(Button::new(words::COMMIT, ButtonKind::Primary).small())
            .clicked()
        {
            let edited = self
                .edited
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.clone().map(|e| (i, e)))
                .collect();
            jobs.start(
                atlas,
                Job::Commit {
                    per_library: self.per_library,
                    edited,
                },
                status,
            );
        }
    }

    /// A pull request's verdict (board `ReviewFunction`'s Accept box): the verdict and how many
    /// checks pass, what it changes, each check with its mark and what it found, the naming rule
    /// for the function open, merging, and Copy the summary.
    fn pull_verdict(
        &mut self,
        ui: &mut Ui,
        r: &Review,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let accept = matches!(r.verdict, Verdict::Accept);
        let (rows, count) = Self::rows(r);
        let conflicted = conflicts(r);
        let (_, refused) = gone(r);
        let first = conflicted.first().copied();
        let nothing = nothing(r);
        let text = if let Some(why) = nothing {
            words::plain(why)
        } else if let Verdict::Unfinished { why } = &r.verdict {
            words::plain(why)
        } else if undecided(r).is_some() {
            words::checking_text(&r.pending)
        } else if accept {
            words::accept_text(&r.changes)
        } else {
            words::reject_text(
                first.and_then(|c| c.library.as_deref()),
                first,
                !refused.is_empty(),
            )
        };
        // The naming rule's warnings on the function open, from its choices.
        let warnings = self.function().and_then(|id| {
            atlas
                .review_function_after(atlas.revision(), id)
                .ok()
                .map(|d| d.choices.iter().map(|c| c.warnings.len()).sum::<usize>())
        });
        let (fill, line, ink, title) = if nothing.is_some() {
            (c.raised, c.line_strong, c.bright, words::NOTHING_TO_REVIEW)
        } else if let Some(running) = undecided(r) {
            let title = if running {
                words::CHECKING
            } else {
                words::NO_VERDICT
            };
            (c.raised, c.line_strong, c.bright, title)
        } else if accept {
            (c.green_fill, c.green_line, c.green, words::ACCEPT)
        } else {
            (c.red_fill, c.red_line, c.red_soft, words::REJECT)
        };
        let mut copy = false;
        let card = egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, line))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::same(t.space.card as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.small;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    ui.label(
                        RichText::new(title)
                            .font(t.bold_in(ui.ctx(), t.text.heading))
                            .color(ink),
                    );
                    if nothing.is_none() {
                        small(ui, &count, Ink::Muted);
                    }
                    if let Some(n) = warnings.filter(|n| *n > 0) {
                        let w = if n == 1 { "warning" } else { "warnings" };
                        small(ui, &format!("· {n} {w}"), Ink::Amber);
                    }
                });
                ui.add(
                    egui::Label::new(RichText::new(&text).font(t.font(t.text.small)).color(c.fg))
                        .wrap(),
                );
                ui.add_space(t.space.tight);
                let check = |ui: &mut Ui, mark: &str, colour, said: &str, words: &str| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.small;
                        let (at, _) =
                            ui.allocate_exact_size(egui::vec2(12.0, 14.0), egui::Sense::hover());
                        ui.painter().text(
                            at.left_top(),
                            egui::Align2::LEFT_TOP,
                            mark,
                            t.font(t.text.small),
                            colour,
                        );
                        let words = words.to_string();
                        ui.add(
                            egui::Label::new(
                                RichText::new(said).font(t.font(t.text.small)).color(c.soft),
                            )
                            .wrap(),
                        )
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &words)
                        });
                    });
                };
                for row in &rows {
                    let (mark, colour) = if row.pass {
                        ("✓", c.green)
                    } else {
                        ("✗", c.red)
                    };
                    check(
                        ui,
                        mark,
                        colour,
                        &format!("{} · {}", row.label, row.note),
                        &format!("{mark} {}: {}", row.label, row.note),
                    );
                }
                let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
                if let Some(read) = words::open_items_read(&functions) {
                    small(ui, &read, Ink::Muted);
                }
                if let Some(n) = warnings {
                    let said = format!("Naming rule · {n} warnings");
                    let (mark, colour) = if n > 0 {
                        ("!", c.amber)
                    } else {
                        ("✓", c.green)
                    };
                    check(ui, mark, colour, &said, &said);
                }
                ui.add_space(t.space.tight);
                if nothing.is_none() {
                    self.merge(ui, atlas, r);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    copy = ui
                        .add(Button::new(words::COPY_SUMMARY, ButtonKind::Secondary).small())
                        .clicked();
                    small(ui, words::COPY_NOTE, Ink::Muted);
                });
            })
            .response;
        card.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, words::VERDICT)
        });
        if copy {
            ui.ctx().copy_text(r.summary.clone());
            *status = Some(COPIED.into());
        }
    }

    /// Why it fails: its first conflict, or the first check that fails, with the checker's own
    /// message on demand.
    fn why_it_fails(&mut self, ui: &mut Ui, r: &Review) {
        let first = conflicts(r).first().copied();
        let failing = r.checks.iter().find(|c| c.outcome != Outcome::Pass);
        let (title, text, message) = match first {
            Some(c) => (
                words::conflict_title(c),
                match (&c.nid, c.code.as_str()) {
                    (Some(nid), "not-measured") => words::not_measured_text(nid),
                    _ => words::plain(&c.message),
                },
                words::plain(&c.message),
            ),
            None => match failing {
                Some(c) => (
                    words::check_label(&c.check).to_string(),
                    words::check_note(&c.check, c.outcome, c.found.as_ref(), &c.said),
                    words::plain(&c.said),
                ),
                None => return,
            },
        };
        let link = if self.own {
            "hide the checker's own message"
        } else {
            words::CHECKER_OWN
        };
        let mut card = InfoCard::new(CardLook::Bad)
            .head(words::WHY_IT_FAILS, Ink::RedSoft)
            .title(&title, false)
            .part(CardPart::Text(&text, Ink::Fg));
        if first.is_some_and(|c| c.code == "not-measured") {
            card = card
                .part(CardPart::Numbered(
                    words::ONE_OF_THREE,
                    words::THREE_FIXES.to_vec(),
                ))
                .part(CardPart::Small(words::IN_THE_SUMMARY, Ink::Soft));
        }
        card = card.part(CardPart::Link(link));
        if self.own {
            card = card.part(CardPart::Small(&message, Ink::Muted));
        }
        if card.label(words::WHY_IT_FAILS).show(ui).link.is_some() {
            self.own = !self.own;
        }
    }
}
