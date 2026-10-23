//! ATL-2.7, ATL-55.10 (boards `Project`, `ProjectDialogs`): the project screen. In the material,
//! where the viewer left off, the measurements' state, the sets and the libraries with how far
//! each is named, and a library of the store not measured yet with its Measure; in the result,
//! what orbsdk gets from the project (its headers, man pages, the website, Preview in browser),
//! what is looked at (the platform, the firmware the names are for, which is fixed when the
//! project is made, another to compare with, the SDK level) and where the files are. A long job
//! runs in its row with Cancel beside it (docs/ui/redesign.md 6). The project's dialogs (open or
//! start a project, another store checked before anything changes, a firmware dump, a title) are
//! drawn in the result's place, never over the screen.

use egui::{Id, RichText, Ui};

use atlas_api::{
    Atlas, Configure, FunctionId, Job, ListQuery, NewProject, Project, ProjectChange,
    ProjectProgress, Refusal, Versions,
};

use crate::atoms::{Button, ButtonKind, Field, FieldAction};
use crate::blocks::{
    dialog_card, CardLook, CardPart, Columns, CountRow, DialogCard, InfoCard, JobRow, RowLook,
    TallyTable,
};
use crate::theme::{Ink, Tokens};
use crate::views::jobs::{Form, JobsView, Shown};
use crate::words;
use crate::VersionPick;

/// How many libraries of the store not measured yet the table shows before Show all.
pub const UNMEASURED_SHOWN: usize = 5;

/// What the project screen asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectAction {
    Open(String),
    Create(NewProject),
    /// A library opened (its first function shown).
    Library(String),
    /// A set worked on: the functions' queue narrowed to it (ATL-14).
    Set(String),
    /// Pick up where the viewer left off: the function's steps.
    Continue,
    /// Open a header: the Header workspace.
    Header,
    /// Review what changed: Review, its pull request asked.
    Review,
    /// ATL-72: Review what I changed: the working tree against HEAD.
    ReviewMine,
    /// Preview in browser.
    Preview,
    /// ATL-66.5: the session put on this platform.
    Platform(String),
    /// ATL-66.5: a platform joins the project at a firmware of the store.
    Join {
        platform: String,
        firmware: String,
    },
}

/// A dialog of the project, drawn in the result's place (board `ProjectDialogs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Projects,
    Store,
    Dump,
    Title,
}

#[derive(Default)]
pub struct ProjectView {
    /// The dialog open in the result's place.
    pub panel: Option<Panel>,
    pub open_dir: String,
    pub new_dir: String,
    pub new_store: String,
    /// The firmware picked for a new project, with its platform (ATL-66.5).
    pub new_firmware: Option<(String, String)>,
    pub store_dir: String,
    /// The store asked to be checked, by its path.
    pub checked: Option<String>,
    /// A refusal and the field it is about: `directory`, `store`, `firmware`.
    pub refusal: Option<(Option<String>, String)>,
    /// The field a menu command asked for: focused once.
    pub focus: Option<&'static str>,
    /// The progress last answered (ATL-31): shown dimmed while the next is computed.
    last_progress: Option<ProjectProgress>,
    /// A library that did not open, and why: under the table its Open is in (ATL-55.3).
    pub library_refused: Option<(String, String)>,
    /// The two build digests shown under the digest card.
    pub digests: bool,
    /// Every library of the store not measured yet shown, not the first few.
    pub show_all: bool,
}

/// What the screen draws from, beside the project.
pub struct ProjectIn<'a> {
    pub cols: Columns,
    pub recent: &'a [crate::Recent],
    /// The function the viewer left off at, and the set its queue is narrowed to.
    pub function: Option<&'a FunctionId>,
    pub set: Option<&'a str>,
    /// The versions of the library looked at, and the viewer's pick of them.
    pub versions: Option<&'a Versions>,
    pub version: &'a mut Option<VersionPick>,
    /// Whether Preview in browser can open here.
    pub preview: bool,
    /// Whether the keys are the screen's: no dialog asks over it (Enter is the dialog's then).
    pub keys: bool,
}

/// A text field of a dialog: its label, the name it is found by, its text.
fn field(
    ui: &mut Ui,
    id: &str,
    label: &str,
    accessible: &str,
    text: &mut String,
    refusal: Option<&str>,
    focus: bool,
) -> bool {
    field_of(
        ui,
        (id, label, accessible, 84.0),
        text,
        refusal,
        focus,
        None,
    )
}

/// A field of a dialog, its input `width` wide where a button stands beside it.
fn field_of(
    ui: &mut Ui,
    (id, label, accessible, label_w): (&str, &str, &str, f32),
    text: &mut String,
    refusal: Option<&str>,
    focus: bool,
    width: Option<f32>,
) -> bool {
    let refusal = refusal.map(|r| crate::atoms::Refusal {
        text: r,
        fixes: &[],
    });
    let mut f = Field::new(Id::new(("project-field", id)), label, text)
        .accessible(Some(accessible))
        .label_width(label_w)
        .refusal(refusal);
    if let Some(w) = width {
        f = f.width(w);
    }
    let out = f.show(ui);
    if focus {
        out.input.request_focus();
    }
    match out.action {
        Some(FieldAction::Edited(t)) => {
            *text = t;
            false
        }
        Some(FieldAction::Submitted(t)) => {
            *text = t;
            true
        }
        _ => false,
    }
}

/// A section's heading and its note, as board `Project` sets them.
fn heading(ui: &mut Ui, title: &str, note: &str) {
    let t = Tokens::of(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(
            RichText::new(title)
                .font(t.bold_in(ui.ctx(), 15.0))
                .color(t.colour.bright),
        );
        if !note.is_empty() {
            ui.label(
                RichText::new(note)
                    .font(t.font(t.text.small))
                    .color(t.colour.muted),
            );
        }
    });
}

/// A line of the result's box: the file on the left, what it holds on the right.
fn result_row(ui: &mut Ui, left: &str, right: &str) {
    let t = Tokens::of(ui.ctx());
    ui.horizontal(|ui| {
        ui.add(
            egui::Label::new(
                RichText::new(left)
                    .font(t.font(t.text.code))
                    .color(t.colour.bright),
            )
            .truncate(),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(right)
                    .font(t.font(t.text.code))
                    .color(t.colour.muted),
            );
        });
    });
}

/// A labelled line of the setup: `project  <dir>`.
fn setup_row(ui: &mut Ui, label: &str, value: &str) {
    let t = Tokens::of(ui.ctx());
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.allocate_ui_with_layout(
            egui::vec2(84.0, 16.0),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.set_width(84.0);
                ui.label(
                    RichText::new(label)
                        .font(t.font(t.text.code))
                        .color(t.colour.muted),
                );
            },
        );
        ui.add(
            egui::Label::new(
                RichText::new(value)
                    .font(t.font(t.text.code))
                    .color(t.colour.fg),
            )
            .wrap(),
        );
    });
}

/// The legend under a table, each word in its ink and what it means.
fn legend(ui: &mut Ui, items: &[(&str, &str, Ink)]) {
    let t = Tokens::of(ui.ctx());
    let mut job = egui::text::LayoutJob::default();
    for (k, (word, means, ink)) in items.iter().enumerate() {
        if k > 0 {
            job.append(
                " · ",
                0.0,
                egui::TextFormat::simple(t.font(t.text.small), t.colour.muted),
            );
        }
        job.append(
            word,
            0.0,
            egui::TextFormat::simple(t.font(t.text.small), t.ink(*ink)),
        );
        job.append(
            &format!(" {means}"),
            0.0,
            egui::TextFormat::simple(t.font(t.text.small), t.colour.muted),
        );
    }
    job.wrap.max_width = ui.available_width();
    ui.add(egui::Label::new(job).wrap());
}

impl ProjectView {
    pub fn refused(&mut self, r: Refusal) {
        self.refusal = Some(match r {
            Refusal::Refused { field, why } => (field, why),
            other => (None, words::refusal(&other)),
        });
    }

    /// The refusal about `field`, plain; one of no field is the directory's.
    fn refusal_of(&self, field: &str) -> Option<String> {
        self.refusal.as_ref().and_then(|(f, why)| {
            (f.as_deref() == Some(field) || (f.is_none() && field == "directory"))
                .then(|| words::plain(why))
        })
    }

    /// A dialog opened in the result's place, its field focused where a menu asked it.
    pub fn open(&mut self, panel: Panel, focus: Option<&'static str>) {
        self.panel = Some(panel);
        self.focus = focus;
        self.refusal = None;
    }

    /// The project's progress, as last answered while the next is computed (ATL-31): the
    /// progress shown, and whether it is settled.
    fn progress(&mut self, ui: &Ui, atlas: &dyn Atlas) -> (Option<ProjectProgress>, bool) {
        let (progress, settled) = match atlas.progress(atlas.revision()) {
            Ok(p) => {
                let settled = p.computing.is_empty();
                self.last_progress = Some(p.clone());
                (Some(p), settled)
            }
            Err(Refusal::Loading) => (
                self.last_progress.clone().map(|mut p| {
                    p.computing = p.libraries.iter().map(|l| l.library.clone()).collect();
                    p
                }),
                false,
            ),
            Err(r) => (
                Some(ProjectProgress {
                    notes: vec![format!("no progress is shown: {}", words::refusal(&r))],
                    ..ProjectProgress::default()
                }),
                true,
            ),
        };
        if !settled {
            ui.ctx().request_repaint_after(crate::cache::PROGRESS_AGAIN);
        }
        (progress, settled)
    }

    /// The screen, in the material and the result columns; what it asks of the window.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        input: ProjectIn<'_>,
        status: &mut Option<String>,
    ) -> Option<ProjectAction> {
        let mut action = None;
        let project = atlas.project(atlas.revision());
        let (progress, settled) = self.progress(ui, atlas);
        let cols = input.cols;
        crate::blocks::shell::column(ui, cols.material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("project-material")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 18.0;
                    match &project {
                        Ok(p) => {
                            if let Some(a) = self.pick_up(ui, atlas, &input) {
                                action = Some(a);
                            }
                            self.digest(ui, atlas, jobs, p, status);
                            if let Some(a) = self.sets(ui, p, progress.as_ref(), settled) {
                                action = Some(a);
                            }
                            if let Some(a) = self.libraries(
                                ui,
                                atlas,
                                jobs,
                                p,
                                progress.as_ref(),
                                settled,
                                status,
                            ) {
                                action = Some(a);
                            }
                        }
                        Err(Refusal::Loading) => {
                            let dim = Tokens::of(ui.ctx()).colour.muted;
                            ui.label(RichText::new("Loading…").color(dim));
                        }
                        // ATL-55.11, board `States`: no project open, and the two ways on.
                        Err(r) => {
                            let why = words::refusal(r);
                            let missing = matches!(r, Refusal::NotFound { .. });
                            let mut card = InfoCard::new(CardLook::Plain)
                                .title(words::NO_PROJECT, true)
                                .part(CardPart::Text(words::NO_PROJECT_BODY, Ink::Soft))
                                .primary(words::OPEN_A_PROJECT, ButtonKind::Primary, None)
                                .secondary(words::START_A_NEW_ONE)
                                .label(words::NO_PROJECT);
                            if !missing {
                                card = card.part(CardPart::Small(&why, Ink::Muted));
                            }
                            // As wide as the board's card, not the whole column.
                            let w = ui.available_width().min(t_card_width(ui));
                            let out = ui.allocate_ui(egui::vec2(w, 0.0), |ui| card.show(ui)).inner;
                            if out.primary {
                                self.open(Panel::Projects, Some("project directory"));
                            }
                            if out.secondary {
                                self.open(Panel::Projects, Some("new project directory"));
                            }
                        }
                    }
                });
        });
        if let Some(rect) = cols.result {
            crate::blocks::shell::column(ui, rect, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("project-result")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 18.0;
                        let a = match self.panel {
                            Some(panel) => {
                                self.panel_ui(ui, panel, atlas, jobs, &project, &input, status)
                            }
                            None => self.aside(ui, atlas, jobs, &project, input, status),
                        };
                        if a.is_some() {
                            action = a;
                        }
                    });
            });
        }
        action
    }

    /// Pick up where you left off: the function the viewer left off at, what is left of it, and
    /// Continue, bound to Enter.
    fn pick_up(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        input: &ProjectIn<'_>,
    ) -> Option<ProjectAction> {
        let f = input.function?;
        let list = atlas
            .function_list(atlas.revision(), &ListQuery::of(&f.library))
            .ok();
        let row = list.as_ref().and_then(|l| {
            l.groups
                .iter()
                .flat_map(|g| &g.rows)
                .find(|r| r.function == *f)
        });
        let name = row.map_or_else(|| f.function.clone(), |r| r.name.clone());
        let left = row.map(|r| words::left(&r.left));
        let line = words::pick_up(&f.library, input.set, left.as_deref());
        let out = InfoCard::new(CardLook::Next)
            .head(words::PICK_UP, Ink::Teal)
            .title(&name, true)
            .part(CardPart::Text(&line, Ink::Soft))
            .primary(words::CONTINUE, ButtonKind::Primary, Some("Enter"))
            .beside()
            .label(words::PICK_UP)
            .show(ui);
        let enter = self.panel.is_none()
            && input.keys
            && !ui.ctx().egui_wants_keyboard_input()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        (out.primary || enter).then_some(ProjectAction::Continue)
    }

    /// The measurements' state: the digest card and its Regenerate, in its row (board
    /// `Project`); every other note of opening the project, as a card of its own.
    fn digest(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        p: &Project,
        status: &mut Option<String>,
    ) {
        let regen = p.actions.iter().find(|a| a.job == Job::Regenerate);
        let shown = jobs.of(|j| *j == Job::Regenerate);
        let refused = jobs
            .refused_of(|j| *j == Job::Regenerate)
            .map(str::to_string);
        for (i, note) in p.notes.iter().enumerate() {
            if regen.is_some_and(|a| a.note == i) {
                continue;
            }
            JobRow::new(&words::plain(note), RowLook::Warning)
                .card()
                .show(ui);
        }
        let digest_note = regen
            .and_then(|a| p.notes.get(a.note))
            .map(|n| words::plain(n));
        match (&shown, regen) {
            (Some(Shown::Running { done, total, .. }), _) => {
                let sub = words::files_done(*done, *total, "made");
                if JobRow::new(words::REGENERATING_NOTE, RowLook::Running)
                    .title(words::REGENERATING)
                    .under(sub.as_deref())
                    .card()
                    .button(
                        words::CANCEL,
                        ButtonKind::Secondary,
                        Some("Cancel regenerating"),
                    )
                    .label(words::REGENERATING)
                    .show(ui)
                    .button
                {
                    jobs.cancel();
                }
            }
            (Some(Shown::Done(_)), _) => {
                JobRow::new(words::REGENERATED, RowLook::Done)
                    .card()
                    .label(words::REGENERATED)
                    .show(ui);
            }
            (shown, Some(_)) => {
                let failed = match shown {
                    Some(Shown::Failed(why)) => Some(words::regenerate_failed(why)),
                    _ => refused.clone(),
                };
                let (look, title, text) = match &failed {
                    Some(why) => (RowLook::Failed, words::DIGEST_TITLE, why.clone()),
                    None => (
                        RowLook::Warning,
                        words::DIGEST_TITLE,
                        words::DIGEST_TEXT.into(),
                    ),
                };
                let link = if self.digests {
                    words::DIGEST_HIDE
                } else {
                    words::DIGEST_SHOW
                };
                let out = JobRow::new(&text, look)
                    .title(title)
                    .under(self.digests.then_some(digest_note.as_deref()).flatten())
                    .link(link)
                    .card()
                    .button(words::REGENERATE, ButtonKind::Caution, None)
                    .label(words::DIGEST_TITLE)
                    .show(ui);
                if out.link {
                    self.digests = !self.digests;
                }
                if out.button {
                    jobs.start(atlas, Job::Regenerate, status);
                }
            }
            _ => {}
        }
    }

    /// The sets, each counted, with Work on it; A new set from an application, which nothing
    /// makes yet.
    fn sets(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        progress: Option<&ProjectProgress>,
        settled: bool,
    ) -> Option<ProjectAction> {
        let t = Tokens::of(ui.ctx());
        let mut action = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            heading(ui, words::SETS, words::SETS_NOTE);
            let named: Vec<String> = p.sets.iter().map(|s| format!("Work on {s}")).collect();
            let rows: Vec<CountRow> = p
                .sets
                .iter()
                .zip(&named)
                .map(|(s, named)| {
                    let counted = progress.and_then(|g| g.sets.iter().find(|x| x.set == *s));
                    let mut counts = counted.map_or([0; 5], |c| words::counts(&c.tally));
                    counts[4] = counted.map_or(0, |c| c.libraries as usize);
                    CountRow {
                        name: s,
                        counts,
                        button: Some((words::WORK_ON_IT, ButtonKind::Proposal, named.clone())),
                        dim: !settled || counted.is_none(),
                    }
                })
                .collect();
            if !rows.is_empty() {
                if let Some(i) = TallyTable::new(words::SET_HEADS, &rows).show(ui) {
                    action = Some(ProjectAction::Set(p.sets[i].clone()));
                }
            }
            for s in progress.iter().flat_map(|g| &g.sets) {
                if let Some(why) = &s.refused {
                    JobRow::new(&words::plain(why), RowLook::Failed)
                        .name(&s.set)
                        .show(ui);
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    Button::new(words::NEW_SET, ButtonKind::Secondary)
                        .small()
                        .enabled(false),
                );
                ui.label(
                    RichText::new(words::NEW_SET_WHY)
                        .font(t.font(t.text.small))
                        .color(t.colour.muted),
                );
            });
        });
        action
    }

    /// The libraries, each counted, with Open; each of the store not measured yet with its
    /// Measure, which runs in its row; the legend.
    #[allow(clippy::too_many_arguments)]
    fn libraries(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        p: &Project,
        progress: Option<&ProjectProgress>,
        settled: bool,
        status: &mut Option<String>,
    ) -> Option<ProjectAction> {
        let t = Tokens::of(ui.ctx());
        let mut action = None;
        let measuring = |l: &str| {
            let l = l.to_string();
            move |j: &Job| matches!(j, Job::Measure { library, .. } if *library == l)
        };
        // A library measured just now is said so in its row, with Open, until put away.
        let just = p
            .libraries
            .iter()
            .find(|l| matches!(jobs.of(measuring(&l.library)), Some(Shown::Done(_))))
            .map(|l| l.library.clone());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            heading(ui, words::LIBRARIES, words::LIBRARIES_NOTE);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = t.space.tight;
                let shown: Vec<&atlas_api::ProjectLibrary> = p
                    .libraries
                    .iter()
                    .filter(|l| Some(&l.library) != just.as_ref())
                    .collect();
                let named: Vec<String> = shown
                    .iter()
                    .map(|l| format!("Open {}", l.library))
                    .collect();
                let rows: Vec<CountRow> = shown
                    .iter()
                    .zip(&named)
                    .map(|(l, named)| {
                        let of = progress
                            .and_then(|g| g.libraries.iter().find(|x| x.library == l.library));
                        let computing =
                            !settled && progress.is_none_or(|g| g.computing.contains(&l.library));
                        CountRow {
                            name: &l.library,
                            counts: of.map_or([0; 5], |x| words::counts(&x.tally)),
                            button: Some((words::OPEN, ButtonKind::Secondary, named.clone())),
                            dim: computing || of.is_none(),
                        }
                    })
                    .collect();
                if let Some(i) = TallyTable::new(words::LIBRARY_HEADS, &rows).show(ui) {
                    action = Some(ProjectAction::Library(shown[i].library.clone()));
                }
                if let Some(l) = &just {
                    let named = format!("Open {l}");
                    if JobRow::new(words::MEASURED, RowLook::Done)
                        .name(l)
                        .button(words::OPEN, ButtonKind::Secondary, Some(&named))
                        .show(ui)
                        .button
                    {
                        jobs.dismiss();
                        action = Some(ProjectAction::Library(l.clone()));
                    }
                }
                let n = if self.show_all {
                    p.unmeasured.len()
                } else {
                    UNMEASURED_SHOWN
                };
                for l in p.unmeasured.iter().take(n) {
                    let shown = jobs.of(measuring(l));
                    let refused = jobs.refused_of(measuring(l)).map(str::to_string);
                    let measure = format!("Measure {l}");
                    let cancel = format!("Cancel measuring {l}");
                    let (text, look, button, kind, named, sub) = match &shown {
                        Some(Shown::Running { done, total, line }) => (
                            words::MEASURING.to_string(),
                            RowLook::Running,
                            words::CANCEL,
                            ButtonKind::Secondary,
                            cancel.clone(),
                            words::files_done(*done, *total, "made").or(line.clone()),
                        ),
                        Some(Shown::Failed(why)) => (
                            words::measure_failed(why),
                            RowLook::Failed,
                            words::MEASURE,
                            ButtonKind::Proposal,
                            measure.clone(),
                            None,
                        ),
                        _ => match &refused {
                            Some(why) => (
                                words::measure_failed(why),
                                RowLook::Failed,
                                words::MEASURE,
                                ButtonKind::Proposal,
                                measure.clone(),
                                None,
                            ),
                            None => (
                                words::NOT_MEASURED.to_string(),
                                RowLook::Idle,
                                words::MEASURE,
                                ButtonKind::Proposal,
                                measure.clone(),
                                None,
                            ),
                        },
                    };
                    let out = JobRow::new(&text, look)
                        .name(l)
                        .under(sub.as_deref())
                        .button(button, kind, Some(&named))
                        .label(&format!("library {l}"))
                        .show(ui);
                    if out.button {
                        if matches!(shown, Some(Shown::Running { .. })) {
                            jobs.cancel();
                        } else {
                            let job = Job::Measure {
                                library: l.clone(),
                                firmware: None,
                                platform: None,
                            };
                            jobs.start(atlas, job, status);
                        }
                    }
                }
                let more = p.unmeasured.len().saturating_sub(n);
                if more > 0 {
                    let words_more = words::more_libraries(more);
                    if JobRow::new(&words_more, RowLook::Idle)
                        .button(words::SHOW_ALL, ButtonKind::Secondary, None)
                        .show(ui)
                        .button
                    {
                        self.show_all = true;
                    }
                }
            });
            if let Some((_, why)) = &self.library_refused {
                crate::blocks::Refused::new(why).show(ui);
            }
            // ATL-31: what is counted again says so; its numbers are from before, dimmed.
            if let Some(g) = progress.filter(|g| !settled && !g.computing.is_empty()) {
                ui.label(
                    RichText::new(words::counting(&g.computing))
                        .font(t.font(t.text.small))
                        .color(t.colour.muted),
                );
            }
            for note in progress.iter().flat_map(|p| &p.notes) {
                ui.add(
                    egui::Label::new(
                        RichText::new(words::plain(note))
                            .font(t.font(t.text.small))
                            .color(t.colour.amber),
                    )
                    .wrap(),
                );
            }
            let items: Vec<(&str, &str, Ink)> = words::LEGEND
                .iter()
                .zip([Ink::Green, Ink::Teal, Ink::Muted, Ink::Muted])
                .map(|((w, m), ink)| (*w, *m, ink))
                .collect();
            legend(ui, &items);
        });
        action
    }

    /// The result column, where no dialog is open: what orbsdk gets, what is looked at, where the
    /// files are.
    fn aside(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        project: &Result<Project, Refusal>,
        input: ProjectIn<'_>,
        status: &mut Option<String>,
    ) -> Option<ProjectAction> {
        let t = Tokens::of(ui.ctx());
        let mut action = None;
        // ATL-55.11: with no project, the material's card holds both ways on.
        let Ok(p) = project else {
            return None;
        };
        let progress = self.last_progress.clone();
        // ---- Result.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            heading(ui, words::RESULT, words::RESULT_NOTE);
            egui::Frame::new()
                .fill(t.colour.sunken)
                .stroke(egui::Stroke::new(1.0, t.colour.line))
                .corner_radius(f32::from(t.radius.frame))
                .inner_margin(egui::Margin::symmetric(12, t.space.gap as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = t.space.tight;
                    for l in p.libraries.iter().filter(|l| l.named) {
                        let ready = progress
                            .as_ref()
                            .and_then(|g| g.libraries.iter().find(|x| x.library == l.library))
                            .map_or(0, |x| words::counts(&x.tally)[1]);
                        result_row(
                            ui,
                            &words::header_path(&l.library),
                            &words::ready_count(ready),
                        );
                    }
                    result_row(ui, words::MAN_PAGES, words::ONE_PER_FUNCTION);
                    result_row(ui, words::WEBSITE, words::NO_DECOMPILED_CODE);
                });
            ui.add(
                egui::Label::new(
                    RichText::new(words::NOT_READY_TOO)
                        .font(t.font(t.text.small))
                        .color(t.colour.soft),
                )
                .wrap(),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                if ui
                    .add(Button::new(words::OPEN_A_HEADER, ButtonKind::Secondary).small())
                    .clicked()
                {
                    action = Some(ProjectAction::Header);
                }
                if ui
                    .add(Button::new(words::REVIEW_WHAT_CHANGED, ButtonKind::Secondary).small())
                    .clicked()
                {
                    action = Some(ProjectAction::Review);
                }
                if ui
                    .add(Button::new(words::REVIEW_MINE, ButtonKind::Secondary).small())
                    .clicked()
                {
                    action = Some(ProjectAction::ReviewMine);
                }
                // docs/ui/redesign.md 11.11: Preview in browser stays, in Project.
                if ui
                    .add(
                        Button::new(words::PREVIEW_IN_BROWSER, ButtonKind::Secondary)
                            .small()
                            .enabled(input.preview),
                    )
                    .clicked()
                {
                    action = Some(ProjectAction::Preview);
                }
            });
        });
        // ---- What you are looking at.
        if let Some(a) = self.looking(ui, p, input.versions, input.version) {
            action = Some(a);
        }
        // ---- Where the files are.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            let y = ui.cursor().top();
            ui.painter().hline(
                ui.max_rect().x_range(),
                y - t.space.gap,
                egui::Stroke::new(1.0, t.colour.line),
            );
            heading(ui, words::FILES, "");
            setup_row(ui, "project", &p.root);
            match &p.store {
                Some(s) => {
                    let fws: Vec<String> = s
                        .firmwares()
                        .into_iter()
                        .filter(|(pl, _)| *pl == p.platform)
                        .map(|(_, f)| f)
                        .collect();
                    setup_row(ui, "store", &words::store_line(&s.root, &p.platform, &fws));
                }
                None => setup_row(ui, "store", words::NO_STORE),
            }
            // A dump or a title being added, in its row under the store it goes to.
            self.store_jobs(ui, jobs, atlas);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(t.space.gap, t.space.gap);
                for (label, panel) in [
                    (words::OPEN_ANOTHER, Panel::Projects),
                    (words::ADD_DUMP, Panel::Dump),
                    (words::ANOTHER_STORE, Panel::Store),
                    (words::ADD_TITLE, Panel::Title),
                ] {
                    if ui
                        .add(Button::new(label, ButtonKind::Secondary).small())
                        .clicked()
                    {
                        self.open(panel, None);
                        match panel {
                            Panel::Dump => jobs.ask(Form::add_firmware()),
                            Panel::Title => jobs.ask(Form::add_title()),
                            _ => {}
                        }
                    }
                }
            });
            ui.add(
                egui::Label::new(
                    RichText::new(words::JOBS_IN_ROWS)
                        .font(t.font(t.text.small))
                        .color(t.colour.muted),
                )
                .wrap(),
            );
        });
        let _ = (atlas, status);
        action
    }

    /// A dump or a title being added, in its row under where the files are: how far, with Cancel;
    /// then what it did.
    fn store_jobs(&mut self, ui: &mut Ui, jobs: &mut JobsView, atlas: &mut dyn Atlas) {
        let mut retry = None;
        for pending in &jobs.pending {
            let Job::AddFirmware {
                platform, firmware, ..
            } = &pending.progress.job
            else {
                continue;
            };
            let Some(id) = pending.retry else { continue };
            let why = pending.finished.as_ref().unwrap_err();
            let title = words::adding(platform, firmware);
            let text = words::store_failed(why);
            ui.push_id(id.0, |ui| {
                if JobRow::new(&text, RowLook::Failed)
                    .title(&title)
                    .label(&format!("{title}: {text}"))
                    .button(
                        "Retry finishing",
                        ButtonKind::Secondary,
                        Some(&format!("Retry finishing {platform} {firmware}")),
                    )
                    .show(ui)
                    .button
                {
                    retry = Some(id);
                }
            });
        }
        if let Some(id) = retry {
            jobs.retry_finish(atlas, id);
        }
        let store = |j: &Job| matches!(j, Job::AddFirmware { .. } | Job::AddTitle { .. });
        let Some(shown) = jobs.of(store) else { return };
        let Some(job) = jobs.progress().map(|p| p.job.clone()) else {
            return;
        };
        let (title, done_words) = match &job {
            Job::AddFirmware {
                platform, firmware, ..
            } => (
                words::adding(platform, firmware),
                words::added(platform, firmware),
            ),
            Job::AddTitle { dir, .. } => (words::adding_title(dir), String::new()),
            _ => return,
        };
        match shown {
            Shown::Running { done, total, line } => {
                let sub = words::files_done(done, total, "copied").or(line);
                if JobRow::new("", RowLook::Running)
                    .title(&title)
                    .under(sub.as_deref())
                    .button(
                        words::CANCEL,
                        ButtonKind::Secondary,
                        Some(&format!("Cancel {title}")),
                    )
                    .label(&title)
                    .show(ui)
                    .button
                {
                    jobs.cancel();
                }
            }
            Shown::Done(said) => {
                let text = if done_words.is_empty() {
                    words::added_title(&said)
                } else {
                    done_words
                };
                JobRow::new(&text, RowLook::Done).label(&text).show(ui);
            }
            Shown::Failed(why) => {
                let text = words::store_failed(&why);
                JobRow::new(&text, RowLook::Failed).label(&text).show(ui);
            }
        }
    }

    /// What is looked at (board `Project`): the platform, the firmware the names are for (fixed
    /// when the project was made, docs/ui/redesign.md 11.7), another firmware to compare with and
    /// the SDK level; the viewer's, shown in the top bar's context line.
    fn looking(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        versions: Option<&Versions>,
        version: &mut Option<VersionPick>,
    ) -> Option<ProjectAction> {
        let t = Tokens::of(ui.ctx());
        let mut action = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.gap;
            let y = ui.cursor().top();
            ui.painter().hline(
                ui.max_rect().x_range(),
                y - t.space.gap,
                egui::Stroke::new(1.0, t.colour.line),
            );
            heading(ui, words::LOOKING, words::LOOKING_NOTE);
            let fixed = p.firmware.as_deref().unwrap_or("");
            // ATL-66.5 (decision-20): the platforms the project holds, the session on one of them;
            // another picked here is selected as the top bar's context line selects it.
            if p.platforms.len() > 1 {
                let labels: Vec<String> = p
                    .platforms
                    .iter()
                    .map(|h| words::held_platform(&h.platform, h.firmware.as_deref()))
                    .collect();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                let on = p.platforms.iter().position(|h| h.platform == p.platform);
                if let Some(k) = dialog_card::select(ui, "platform", 84.0, &labels, on) {
                    if p.platforms[k].platform != p.platform {
                        action = Some(ProjectAction::Platform(p.platforms[k].platform.clone()));
                    }
                }
            } else {
                setup_row(ui, "platform", &words::platform_words(&p.platform));
            }
            // A platform of the store the project does not hold joins it at a firmware, fixed.
            let joins: Vec<(String, String)> = p
                .store
                .as_ref()
                .map(atlas_api::Store::firmwares)
                .unwrap_or_default()
                .into_iter()
                .filter(|(pl, _)| {
                    *pl != p.platform && !p.platforms.iter().any(|h| h.platform == *pl)
                })
                .collect();
            for (pl, fw) in joins {
                let words = words::join_words(&pl, &fw);
                if ui
                    .add(crate::atoms::Button::new(&words, ButtonKind::Secondary).small())
                    .clicked()
                {
                    action = Some(ProjectAction::Join {
                        platform: pl,
                        firmware: fw,
                    });
                }
            }
            let Some(v) = versions else {
                setup_row(ui, "firmware", &words::firmware_fixed(fixed));
                return;
            };
            let pick = match version {
                Some(pick) if pick.library == v.library => pick,
                slot => slot.insert(VersionPick::first(v)),
            };
            setup_row(ui, "firmware", &words::firmware_fixed(fixed));
            let others: Vec<&atlas_api::Choice> =
                v.firmwares.iter().filter(|c| c.id != fixed).collect();
            let mut compare: Vec<String> = vec![words::NOTHING.to_string()];
            compare.extend(others.iter().map(|c| words::compare_with(&c.text)));
            let compare: Vec<&str> = compare.iter().map(String::as_str).collect();
            let on = match &pick.compare {
                None => Some(0),
                Some(c) => others.iter().position(|o| o.id == *c).map(|k| k + 1),
            };
            match dialog_card::select(ui, "compare to", 84.0, &compare, on) {
                Some(0) => pick.compare = None,
                Some(k) => pick.compare = Some(others[k - 1].id.clone()),
                None => {}
            }
            let mut arms: Vec<&str> = vec![words::EVERY_SDK];
            arms.extend(v.arms.iter().map(|a| a.text.as_str()));
            let on = match &pick.arm {
                None => Some(0),
                Some(a) => v.arms.iter().position(|x| x.id == *a).map(|k| k + 1),
            };
            match dialog_card::select(ui, "SDK level", 84.0, &arms, on) {
                Some(0) => pick.arm = None,
                Some(k) => pick.arm = Some(v.arms[k - 1].id.clone()),
                None => {}
            }
        });
        action
    }

    /// A dialog of the project, in the result's place (board `ProjectDialogs`).
    #[allow(clippy::too_many_arguments)]
    fn panel_ui(
        &mut self,
        ui: &mut Ui,
        panel: Panel,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        project: &Result<Project, Refusal>,
        input: &ProjectIn<'_>,
        status: &mut Option<String>,
    ) -> Option<ProjectAction> {
        match panel {
            Panel::Projects => self.projects_panel(ui, atlas, input.recent),
            Panel::Store => {
                self.store_panel(ui, atlas, jobs, project, status);
                None
            }
            Panel::Dump | Panel::Title => {
                self.job_panel(ui, panel, atlas, jobs, status);
                None
            }
        }
    }

    /// Open a project, or start one (board `ProjectDialogs`): the recent ones, a folder; a new
    /// one's folder, its store and the firmware its names are for, fixed once it is made.
    fn projects_panel(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        recent: &[crate::Recent],
    ) -> Option<ProjectAction> {
        let t = Tokens::of(ui.ctx());
        let mut action = None;
        let focus = self.focus.take();
        let dir_refused = self.refusal_of("directory");
        let store_refused = self.refusal_of("store");
        let firmware_refused = self.refusal_of("firmware");
        let mut close = false;
        DialogCard::new(words::PROJECTS_CAPTION, words::OPEN_A_PROJECT).show(ui, |ui| {
            if !recent.is_empty() {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        RichText::new(words::RECENT)
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    );
                    for r in recent {
                        if recent_row(ui, &t, r) {
                            action = Some(ProjectAction::Open(r.root.clone()));
                        }
                    }
                });
            }
            let mut open = false;
            ui.horizontal(|ui| {
                let w = ui.available_width() - 92.0 - 3.0 * t.space.gap - 60.0;
                open = field_of(
                    ui,
                    ("open", words::OR_A_FOLDER, "project directory", 92.0),
                    &mut self.open_dir,
                    None,
                    focus == Some("project directory"),
                    Some(w),
                );
                open |= ui
                    .add(Button::new(words::OPEN, ButtonKind::Secondary).small())
                    .clicked();
            });
            if let Some(why) = dir_refused.as_deref().filter(|_| self.new_dir.is_empty()) {
                crate::blocks::Refused::new(why).show(ui);
            }
            if open {
                action = Some(ProjectAction::Open(self.open_dir.trim().into()));
            }
            dialog_card::heading(ui, words::START_A_NEW_ONE);
            let has_dir = !self.new_dir.is_empty();
            let mut create = field(
                ui,
                "new",
                "folder",
                "new project directory",
                &mut self.new_dir,
                dir_refused.as_deref().filter(|_| has_dir),
                focus == Some("new project directory"),
            );
            create |= field(
                ui,
                "new-store",
                "store",
                "new project store",
                &mut self.new_store,
                store_refused.as_deref(),
                false,
            );
            // The firmwares of the store named, as the store check reads them.
            let store = (!self.new_store.trim().is_empty())
                .then(|| atlas.store_at(atlas.revision(), self.new_store.trim()));
            // ATL-66.5: each a platform's firmware (`PS4 11.00`, `PS5 7.00`), the platform the
            // project is for picked with it.
            let firmwares: Vec<(String, String)> = match &store {
                Some(Ok(s)) => s.firmwares(),
                _ => Vec::new(),
            };
            if firmwares.is_empty() {
                ui.label(
                    RichText::new(words::PICK_A_STORE)
                        .font(t.font(t.text.small))
                        .color(t.colour.muted),
                );
            } else {
                let picks: Vec<String> = firmwares
                    .iter()
                    .map(|(p, f)| format!("{} {f}", words::platform_words(p)))
                    .collect();
                let picks: Vec<&str> = picks.iter().map(String::as_str).collect();
                let on = self
                    .new_firmware
                    .as_ref()
                    .and_then(|f| firmwares.iter().position(|x| x == f))
                    .or(Some(0));
                if let Some(k) = dialog_card::choices(ui, "firmware", 84.0, &picks, on) {
                    self.new_firmware = Some(firmwares[k].clone());
                }
            }
            if let Some(why) = &firmware_refused {
                crate::blocks::Refused::new(why).show(ui);
            }
            ui.add(
                egui::Label::new(
                    RichText::new(words::FIRMWARE_FIXED_NOTE)
                        .font(t.font(t.text.small))
                        .color(t.colour.soft),
                )
                .wrap(),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.gap;
                create |= ui
                    .add(Button::new(words::CREATE, ButtonKind::Primary))
                    .clicked();
                close = ui
                    .add(Button::new(words::CANCEL, ButtonKind::Secondary))
                    .clicked();
            });
            if create {
                let picked = self
                    .new_firmware
                    .clone()
                    .filter(|f| firmwares.contains(f))
                    .or_else(|| firmwares.first().cloned());
                let (platform, firmware) = match picked {
                    Some((p, f)) => (p, Some(f)),
                    None => (String::new(), None),
                };
                action = Some(ProjectAction::Create(NewProject {
                    root: self.new_dir.trim().into(),
                    store: Some(self.new_store.trim().to_string()).filter(|s| !s.is_empty()),
                    platform,
                    firmware,
                }));
            }
        });
        if close {
            self.panel = None;
            self.refusal = None;
        }
        action
    }

    /// Point at another store, checked before anything changes (board `ProjectDialogs`): what
    /// it holds, whether the project's firmware is among it; Use this store only where it is.
    fn store_panel(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        project: &Result<Project, Refusal>,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        let focus = self.focus.take();
        let current = project
            .as_ref()
            .ok()
            .and_then(|p| p.store.as_ref().map(|s| s.root.clone()));
        let (platform, firmware) = project
            .as_ref()
            .map(|p| (p.platform.clone(), p.firmware.clone().unwrap_or_default()))
            .unwrap_or_default();
        let refused = self.refusal_of("store");
        let mut close = false;
        let mut use_it = false;
        DialogCard::new(words::STORE_CAPTION, words::STORE_TITLE)
            .note(words::STORE_NOTE)
            .show(ui, |ui| {
                // Checked as it is typed: what the folder holds is read, nothing changed.
                field_of(
                    ui,
                    ("store", "store", "store directory", 44.0),
                    &mut self.store_dir,
                    None,
                    focus == Some("store directory"),
                    None,
                );
                let typed = self.store_dir.trim().to_string();
                if self.checked.as_deref() != Some(typed.as_str()) {
                    self.checked = (!typed.is_empty()).then_some(typed);
                    self.refusal = None;
                }
                let Some(path) = self.checked.clone() else {
                    return;
                };
                match atlas.store_at(atlas.revision(), &path) {
                    Err(Refusal::Loading) => {
                        ui.label(
                            RichText::new(words::READING_IT)
                                .font(t.font(t.text.small))
                                .color(t.colour.muted),
                        );
                    }
                    Err(r) => {
                        let why = match &r {
                            Refusal::Refused { why, .. } => words::plain(why),
                            other => words::refusal(other),
                        };
                        crate::blocks::Refused::new(&why).show(ui);
                    }
                    Ok(store) => {
                        let fws: Vec<String> = store
                            .firmwares()
                            .into_iter()
                            .filter(|(p, _)| *p == platform)
                            .map(|(_, f)| f)
                            .collect();
                        let has = fws.contains(&firmware);
                        let mut lines: Vec<(String, Ink)> = fws
                            .iter()
                            .map(|f| {
                                (
                                    format!(
                                        "✓ {}",
                                        words::found_firmware(&platform, f, *f == firmware)
                                    ),
                                    Ink::GreenSoft,
                                )
                            })
                            .collect();
                        if !has && !firmware.is_empty() {
                            lines.push((
                                format!("✗ {}", words::found_firmware(&platform, &firmware, true)),
                                Ink::RedSoft,
                            ));
                        }
                        dialog_card::found(ui, words::FOUND_IN, &lines);
                        if has {
                            ui.label(
                                RichText::new(words::STORE_USABLE)
                                    .font(t.font(t.text.body))
                                    .color(t.colour.green_soft),
                            );
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(words::store_unusable(&firmware))
                                        .font(t.font(t.text.body))
                                        .color(t.colour.red_soft),
                                )
                                .wrap(),
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(t.space.gap, t.space.gap);
                            if has {
                                use_it = ui
                                    .add(Button::new(words::USE_STORE, ButtonKind::Proposal))
                                    .clicked();
                            } else {
                                ui.add(
                                    Button::new(
                                        &words::add_dump_to(&firmware),
                                        ButtonKind::Proposal,
                                    )
                                    .enabled(false),
                                )
                                .on_disabled_hover_text(words::ADD_DUMP_TO_WHY);
                            }
                            let keep = current
                                .as_deref()
                                .map_or_else(|| words::CANCEL.to_string(), words::keep_store);
                            close = ui.add(Button::new(&keep, ButtonKind::Secondary)).clicked();
                        });
                    }
                }
                if let Some(why) = &refused {
                    crate::blocks::Refused::new(why).show(ui);
                }
            });
        if use_it {
            let change = ProjectChange::Store {
                path: self.store_dir.trim().into(),
            };
            if self.configure(atlas, change, status) {
                self.panel = None;
                self.checked = None;
            }
        }
        if close {
            self.panel = None;
            self.checked = None;
            self.refusal = None;
        }
        let _ = jobs;
    }

    /// A firmware dump or a title to add (board `ProjectDialogs`): its fields, then Copy it into
    /// the store, which starts the job in its row under where the files are.
    fn job_panel(
        &mut self,
        ui: &mut Ui,
        panel: Panel,
        atlas: &mut dyn Atlas,
        jobs: &mut JobsView,
        status: &mut Option<String>,
    ) {
        let t = Tokens::of(ui.ctx());
        let focus = self.focus.take();
        let Some(mut form) = jobs.form.clone() else {
            self.panel = None;
            return;
        };
        let (caption, title, say) = match panel {
            Panel::Title => (
                words::TITLE_CAPTION,
                words::TITLE_TITLE,
                Some(words::TITLE_SAY),
            ),
            // Board `ProjectDialogs`: the dump's folder alone, what is read of it below it.
            _ => (words::DUMP_CAPTION, words::DUMP_TITLE, None),
        };
        let mut start = false;
        let mut close = false;
        DialogCard::new(caption, title)
            .note(words::DUMP_NOTE)
            .show(ui, |ui| {
                if let Some(say) = say {
                    ui.add(
                        egui::Label::new(
                            RichText::new(say)
                                .font(t.font(t.text.small))
                                .color(t.colour.soft),
                        )
                        .wrap(),
                    );
                }
                let refused = |key: &str| jobs.refusal_of(Some(key));
                match &mut form {
                    Form::AddFirmware {
                        dump,
                        platform,
                        firmware,
                    } => {
                        start |= field(
                            ui,
                            "dump",
                            "dump folder",
                            "dump directory",
                            dump,
                            refused("dump").as_deref(),
                            focus.is_some(),
                        );
                        // ATL-59.26: read as it is typed, nothing copied; the job is asked with
                        // the platform and the firmware read, the firmware typed where the
                        // firmware table states none for what the dump carries.
                        let typed = dump.trim().to_string();
                        let read =
                            (!typed.is_empty()).then(|| atlas.dump_at(atlas.revision(), &typed));
                        match read {
                            None => {}
                            Some(Err(Refusal::Loading)) => {
                                ui.label(
                                    RichText::new(words::READING_IT)
                                        .font(t.font(t.text.small))
                                        .color(t.colour.muted),
                                );
                            }
                            Some(Err(r)) if refused("dump").is_none() => {
                                let why = match &r {
                                    Refusal::Refused { why, .. } => words::plain(why),
                                    other => words::refusal(other),
                                };
                                crate::blocks::Refused::new(&why).show(ui);
                            }
                            Some(Err(_)) => {}
                            Some(Ok(read)) => {
                                platform.clone_from(&read.platform);
                                if let Some(f) = &read.firmware {
                                    firmware.clone_from(f);
                                }
                                let mut lines = vec![(
                                    words::dump_read(
                                        &read.platform,
                                        read.firmware.as_deref(),
                                        read.files,
                                        read.bytes,
                                    ),
                                    Ink::Fg,
                                )];
                                lines.extend(
                                    read.notes.iter().map(|n| (words::plain(n), Ink::Muted)),
                                );
                                dialog_card::found(ui, words::READ_FROM_DUMP, &lines);
                                if read.firmware.is_none() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(words::FIRMWARE_NOT_READ)
                                                .font(t.font(t.text.small))
                                                .color(t.colour.soft),
                                        )
                                        .wrap(),
                                    );
                                    start |= field(
                                        ui,
                                        "firmware",
                                        "firmware",
                                        "firmware",
                                        firmware,
                                        refused("firmware").as_deref(),
                                        false,
                                    );
                                } else if let Some(why) = refused("firmware") {
                                    crate::blocks::Refused::new(&why).show(ui);
                                }
                                if let Some(why) = refused("platform") {
                                    crate::blocks::Refused::new(&why).show(ui);
                                }
                            }
                        }
                    }
                    Form::AddTitle { dir, id } => {
                        start |= field(
                            ui,
                            "dir",
                            "title folder",
                            "title directory",
                            dir,
                            refused("dir").as_deref(),
                            focus.is_some(),
                        );
                        start |= field(
                            ui,
                            "id",
                            "corpus id",
                            "corpus id",
                            id,
                            refused("id").as_deref(),
                            false,
                        );
                    }
                    Form::Review { .. } => {}
                }
                if let Some(why) = jobs.refusal_of(None) {
                    crate::blocks::Refused::new(&why)
                        .note(words::NOTHING_CHANGED)
                        .show(ui);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = t.space.gap;
                    start |= ui
                        .add(Button::new(words::COPY_INTO_STORE, ButtonKind::Primary))
                        .clicked();
                    close = ui
                        .add(Button::new(words::CANCEL, ButtonKind::Secondary))
                        .clicked();
                });
            });
        if jobs.form.is_some() {
            jobs.form = Some(form.clone());
        }
        if start {
            jobs.start(atlas, form.job(), status);
            if jobs.running() {
                self.panel = None;
            }
        } else if close {
            jobs.close();
            self.panel = None;
        }
    }

    /// A change of the project's settings; whether it was applied (a refusal is kept beside its
    /// field).
    fn configure(
        &mut self,
        atlas: &mut dyn Atlas,
        change: ProjectChange,
        status: &mut Option<String>,
    ) -> bool {
        let against = atlas.revision();
        match atlas.configure(Configure { against, change }) {
            Ok(a) => {
                *status = Some(a.message);
                self.refusal = None;
                true
            }
            Err(r) => {
                self.refused(r);
                false
            }
        }
    }
}

/// The width of a card that stands alone on a screen (board `States`): the result column's.
fn t_card_width(ui: &Ui) -> f32 {
    Tokens::of(ui.ctx()).space.result
}

/// A recent project's row (board `ProjectDialogs`): its name, and under it its directory with the
/// platform and the firmware its names are for; whether it was clicked.
fn recent_row(ui: &mut Ui, t: &Tokens, r: &crate::Recent) -> bool {
    let c = &t.colour;
    let name = std::path::Path::new(&r.root)
        .file_name()
        .map_or_else(|| r.root.clone(), |n| n.to_string_lossy().into_owned());
    let line = words::recent_line(&r.root, &r.platform, r.firmware.as_deref());
    let frame = egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, c.line))
        .corner_radius(f32::from(t.radius.control))
        .inner_margin(egui::Margin::symmetric(9, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add(
                egui::Label::new(
                    RichText::new(&name)
                        .font(t.font(t.text.body))
                        .color(c.bright),
                )
                .truncate(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&line)
                        .font(t.font(t.text.small))
                        .color(c.muted),
                )
                .wrap(),
            );
        })
        .response;
    let named = format!("Open {}", r.root);
    let hit = ui.interact(
        frame.rect,
        ui.id().with(("recent", &r.root)),
        egui::Sense::click(),
    );
    hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &named));
    if hit.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    hit.clicked()
}
