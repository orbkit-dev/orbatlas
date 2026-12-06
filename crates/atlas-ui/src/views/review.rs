//! ATL-51, ATL-55.10 (board `Review`): a pull request reviewed. Its queue is the pull request (its
//! review running in its row with Cancel, another asked for in place) and what it changes, listed
//! by what each change does to a function, a structure or a constant; its material is what the
//! change does to the result (the header, the manual page and the C, each as the lines that
//! differ), or, where the generator stops for the library, what the pull request adds and the
//! files it would stop being written; its result is the verdict for the whole of it, each check
//! with what it found, and why it fails or that nothing is left to fix. Copy the summary puts the
//! verdict and a note per change on the clipboard: nothing is sent anywhere.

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
    #[default]
    Header,
    Manual,
    C,
}

/// Exactly one subject is selected in the opened review.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    expanded_c: std::collections::BTreeSet<(String, atlas_api::ReviewFunctionId)>,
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
    let said = format!("{} {} ({})", c.kind.words(), c.subject, c.state.words());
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
        crate::blocks::shell::column(ui, cols.material, |ui| {
            if let Some(review) = &review {
                let annotation_only = review.mine.is_none()
                    && atlas
                        .review_functions(atlas.revision())
                        .ok()
                        .and_then(|functions| {
                            functions
                                .iter()
                                .find(|f| self.function() == Some(&f.id))
                                .map(|f| {
                                    f.changes.iter().all(|id| {
                                        review.changes.iter().any(|c| {
                                            c.id == *id && c.file.starts_with("annotations/")
                                        })
                                    })
                                })
                        })
                        .unwrap_or(false);
                if !annotation_only {
                    self.material_heading(ui, review);
                }
            }
            egui::ScrollArea::vertical()
                .id_salt("review-material")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if !self.function_material(ui, atlas, review.as_ref()) {
                        self.material(ui, atlas, review.as_ref());
                    }
                });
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
                    note: if mine.is_some() {
                        words::mine_note(matches!(r.verdict, Verdict::Accept), failing)
                    } else {
                        words::review_note(matches!(r.verdict, Verdict::Accept), failing)
                    },
                    ink: if matches!(r.verdict, Verdict::Accept) {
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
        ItemList::new(&sections).show(ui);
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
        if let Some(r) = review {
            if let Some(m) = mine {
                small(ui, &words::unsaved_out(m.unsaved.len()), Ink::Soft);
                for edit in &m.unsaved {
                    small(ui, &format!("· {}", words::plain(edit)), Ink::Muted);
                }
            }
            self.changes(ui, atlas, r);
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
        // Only fold annotations whose function selector is actually drawn here.
        let visible: Vec<_> = r
            .changes
            .iter()
            .filter(|c| {
                !c.file.starts_with("annotations/")
                    || !functions.iter().any(|f| f.changes.contains(&c.id))
            })
            .collect();
        let names: Vec<_> = functions
            .iter()
            .map(|f| words::entry(&f.name, &f.id.function, false))
            .collect();
        let mut items: Vec<_> = functions
            .iter()
            .zip(&names)
            .map(|(f, name)| ListItem {
                title: name,
                note: words::review_function_note(f),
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
        items.extend(visible.iter().map(|c| ListItem {
            title: &c.subject,
            note: words::change_row_note(c, &conflicted),
            ink: if conflicted.contains(&c.subject.as_str()) {
                Ink::RedSoft
            } else {
                Ink::Soft
            },
            aside: Some(&c.library),
            selected: self.selection == Some(Selection::Change(c.id)),
            label: row_label(c),
        }));
        let sections = [ListSection {
            title: words::WHAT_IT_CHANGES,
            count: Some(r.changes.len()),
            note: Some(if r.mine.is_some() {
                words::head_mine(&r.base)
            } else {
                words::base_head(&r.base, &r.head)
            }),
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
                functions
                    .iter()
                    .find(|f| f.changes.contains(&c.id))
                    .map(|f| Selection::Function(f.id.clone()))
                    .unwrap_or(Selection::Change(c.id))
            });
        }
        small(ui, words::BY_WHAT_IT_DOES, Ink::Muted);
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
                    note: String::new(),
                    ink: Ink::Soft,
                    aside: None,
                    selected: false,
                    label: title.clone(),
                }];
                items.extend(pull.functions.iter().zip(&names).map(|(f, name)| ListItem {
                    title: name,
                    note: words::review_function_note(f),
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

    fn function_material(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        review: Option<&Review>,
    ) -> bool {
        let Some(review) = review.filter(|r| r.mine.is_none()) else {
            return false;
        };
        let functions = match atlas.review_functions(atlas.revision()) {
            Ok(functions) => functions,
            Err(_) => return false,
        };
        let Some(function) = self
            .function()
            .and_then(|id| functions.iter().find(|f| &f.id == id))
        else {
            return false;
        };
        let key = (
            review.pr.clone(),
            function.id.clone(),
            function.head.clone(),
        );
        if self.marking.as_ref() != Some(&key) {
            self.marking = Some(key);
            self.comment = match &function.mark {
                atlas_api::ReviewMark::Returned { comment } => comment.clone(),
                _ => String::new(),
            };
            self.mark_refusal = None;
        }
        small(
            ui,
            &words::function_decision(&function.name, &function.mark),
            Ink::Bright,
        );
        small(ui, &words::review_function_image(&function.id), Ink::Muted);
        if let Some(run) = &function.model_run {
            for line in words::model_run(run) {
                small(ui, &line, Ink::Muted);
            }
        }
        if review.merged {
            small(ui, words::MERGED_REVIEW, Ink::Green);
        } else {
            self.decision(ui, atlas, review, function);
        }
        let entries: Vec<_> = function
            .changes
            .iter()
            .filter_map(|id| review.changes.iter().find(|c| c.id == *id))
            .collect();
        for entry in entries.iter().filter(|c| c.file.starts_with("names/")) {
            for field in &entry.fields {
                let sources = words::review_choice_sources(&field.field, &entry.sources);
                let title = words::review_choice(field);
                let mut card = InfoCard::new(CardLook::Plain).title(&title, false);
                if field.field != "sources" && sources.is_empty() {
                    card = card.part(CardPart::Text(words::REVIEW_NO_CHOICE_SOURCE, Ink::Muted));
                }
                for source in &sources {
                    card = card.part(CardPart::Text(source, Ink::Muted));
                }
                card.show(ui);
            }
        }
        let key = (review.pr.clone(), function.id.clone());
        if entries.iter().any(|c| c.file.starts_with("annotations/"))
            && fold(
                ui,
                &mut self.expanded_c,
                key.clone(),
                &words::reading_changes(&function.name),
            )
        {
            match atlas.review_function_detail(atlas.revision(), &function.id) {
                Ok(detail) => {
                    let lines: Vec<_> = detail
                        .c_rows
                        .iter()
                        .map(|line| crate::blocks::CompareLine {
                            here: line.here.as_deref(),
                            there: line.there.as_deref(),
                            differs: line.differs,
                        })
                        .collect();
                    crate::blocks::CodeCompare::new(
                        words::REVIEW_C,
                        Ink::Soft,
                        &lines,
                        words::REVIEW_BEFORE,
                        words::REVIEW_AFTER,
                    )
                    .side_by_side(true)
                    .show(ui);
                    for note in &detail.notes {
                        small(ui, &words::plain(note), Ink::Muted);
                    }
                }
                Err(why) => {
                    small(ui, &words::refusal(&why), Ink::Muted);
                }
            }
            for entry in entries
                .iter()
                .filter(|c| c.file.starts_with("annotations/"))
            {
                if entry.kind == atlas_api::ChangeKind::ReadingOpen {
                    InfoCard::new(CardLook::Plain)
                        .title(&words::plain(&entry.subject), false)
                        .show(ui);
                    for field in &entry.fields {
                        small(ui, &words::review_choice(field), Ink::Soft);
                    }
                }
                for source in &entry.sources {
                    small(ui, &words::review_source_words(source), Ink::Muted);
                }
            }
        }
        if !function.history.is_empty()
            && fold(ui, &mut self.expanded_history, key, words::REVIEW_DECISIONS)
        {
            for decision in &function.history {
                small(ui, &words::review_history(decision), Ink::Muted);
            }
        }
        entries.iter().all(|c| c.file.starts_with("annotations/"))
    }

    fn decision(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        review: &Review,
        function: &atlas_api::ReviewFunction,
    ) {
        let t = Tokens::of(ui.ctx());
        let label_width = ui.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(
                    words::REVIEW_COMMENT.into(),
                    t.font(t.text.body),
                    t.colour.muted,
                )
                .size()
                .x
        });
        let out = Field::new(
            Id::new(("review-comment", &review.pr, &function.id, &function.head)),
            words::REVIEW_COMMENT,
            &self.comment,
        )
        .label_width(label_width)
        .show(ui);
        let mut returning = false;
        match out.action {
            Some(FieldAction::Edited(text)) => self.comment = text,
            Some(FieldAction::Submitted(text)) => {
                self.comment = text;
                returning = true;
            }
            _ => {}
        }
        let mut mark = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Button::new(words::REVIEW_OK, ButtonKind::Primary).small())
                .clicked()
            {
                mark = Some(atlas_api::ReviewMark::Ok);
            }
            returning |= ui
                .add_enabled(
                    !self.comment.trim().is_empty(),
                    Button::new(words::REVIEW_RETURN, ButtonKind::Secondary).small(),
                )
                .clicked();
            if ui
                .add(Button::new(words::REVIEW_UNREAD, ButtonKind::Secondary).small())
                .clicked()
            {
                mark = Some(atlas_api::ReviewMark::Unread);
            }
        });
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
            small(ui, &words::accept_text(&r.changes), Ink::Soft);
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
            Some(function) => atlas.review_function_detail(atlas.revision(), &function.id),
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

    /// The result: the verdict, the checks, why it fails or that nothing is left to fix.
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
        if let Some(m) = &r.mine {
            self.mine(ui, r, m, atlas, jobs, status);
            if accept {
                return;
            }
        } else {
            self.merge(ui, atlas, r);
            self.pull_verdict(ui, r, status);
        }
        if accept {
            if open > 0 {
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
        let count = crate::blocks::check_list::passing(&rows);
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
        let text = words::mine_text(accept, r.files.len(), m.outside.len());
        let (look, ink, title) = if accept && m.outside.is_empty() {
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

    /// A pull request's verdict, Copy the summary and its checks.
    fn pull_verdict(&mut self, ui: &mut Ui, r: &Review, status: &mut Option<String>) {
        let accept = matches!(r.verdict, Verdict::Accept);
        let (rows, count) = Self::rows(r);
        let conflicted = conflicts(r);
        let (_, refused) = gone(r);
        let first = conflicted.first().copied();
        let text = if accept {
            words::accept_text(&r.changes)
        } else {
            words::reject_text(
                first.and_then(|c| c.library.as_deref()),
                first,
                !refused.is_empty(),
            )
        };
        let (look, ink, title) = if accept {
            (CardLook::Good, Ink::Green, words::ACCEPT)
        } else {
            (CardLook::Bad, Ink::RedSoft, words::REJECT)
        };
        let out = InfoCard::new(look)
            .head(words::VERDICT, ink)
            .state(&count, Ink::Muted)
            .title(title, true)
            .part(CardPart::Text(&text, Ink::Fg))
            .primary(
                words::COPY_SUMMARY,
                ButtonKind::Primary,
                Some(words::COPY_NOTE),
            )
            .label(words::VERDICT)
            .show(ui);
        if out.primary {
            ui.ctx().copy_text(r.summary.clone());
            *status = Some(COPIED.into());
        }
        CheckList::new(words::CHECKS, &rows).show(ui);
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
