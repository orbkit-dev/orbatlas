//! ATL-12: the long jobs, as the Store and Library menus, the command palette, the project's
//! library table and the digest note start them: a form for what a person picks (a dump and its
//! firmware, a title and its id, a library), then a dialog with the job's progress and Cancel.
//! The job's progress is read from its watch, not asked of the project; when it has ended it is
//! finished once, which applies it (a new revision) or says why nothing changed.

use egui::{Id, RichText};

use atlas_api::{Atlas, Job, JobProgress, JobState, Refusal, StartJob, Started};

use crate::theme::Theme;
use crate::views::step_panel;

/// A job's form: what a person picks before it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    AddFirmware {
        dump: String,
        platform: String,
        firmware: String,
    },
    AddTitle {
        dir: String,
        id: String,
    },
    Measure {
        library: String,
        firmware: String,
    },
    /// File > Review pull request… (ATL-51).
    Review {
        pr: String,
    },
}

impl Form {
    pub fn add_firmware() -> Form {
        Form::AddFirmware {
            dump: String::new(),
            platform: "ps4".into(),
            firmware: String::new(),
        }
    }

    pub fn add_title() -> Form {
        Form::AddTitle {
            dir: String::new(),
            id: String::new(),
        }
    }

    pub fn measure(library: &str) -> Form {
        Form::Measure {
            library: library.into(),
            firmware: String::new(),
        }
    }

    pub fn review() -> Form {
        Form::Review { pr: String::new() }
    }

    fn title(&self) -> &'static str {
        match self {
            Form::AddFirmware { .. } => "Add firmware",
            Form::AddTitle { .. } => "Add title",
            Form::Measure { .. } => "Measure a library",
            Form::Review { .. } => "Review a pull request",
        }
    }

    /// The job the form asks for, as typed.
    pub fn job(&self) -> Job {
        let opt = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
        match self {
            Form::AddFirmware {
                dump,
                platform,
                firmware,
            } => Job::AddFirmware {
                dump: dump.trim().into(),
                platform: platform.trim().into(),
                firmware: firmware.trim().into(),
            },
            Form::AddTitle { dir, id } => Job::AddTitle {
                dir: dir.trim().into(),
                id: opt(id),
            },
            Form::Measure { library, firmware } => Job::Measure {
                library: library.trim().into(),
                firmware: opt(firmware),
            },
            Form::Review { pr } => Job::Review {
                pr: pr.trim().into(),
            },
        }
    }
}

/// A job started, as the dialog follows it.
struct Running {
    started: Started,
    /// What finishing it answered, once it has ended.
    finished: Option<Result<String, String>>,
    last: JobProgress,
}

#[derive(Default)]
pub struct JobsView {
    pub form: Option<Form>,
    /// A refusal of the form and the field it is about.
    pub refusal: Option<(Option<String>, String)>,
    running: Option<Running>,
    /// A review job finished (ATL-51): the window shows the Review view, once.
    pub reviewed: bool,
    /// A job of no form refused (the digest note's Regenerate), and why: drawn beside the button
    /// that started it (ATL-55.3).
    pub refused: Option<(Job, String)>,
}

impl Form {
    /// The form that asks for `job`, filled as it was asked; none for a job of no form.
    pub fn of(job: &Job) -> Option<Form> {
        Some(match job.clone() {
            Job::AddFirmware {
                dump,
                platform,
                firmware,
            } => Form::AddFirmware {
                dump,
                platform,
                firmware,
            },
            Job::AddTitle { dir, id } => Form::AddTitle {
                dir,
                id: id.unwrap_or_default(),
            },
            Job::Measure { library, firmware } => Form::Measure {
                library,
                firmware: firmware.unwrap_or_default(),
            },
            Job::Review { pr } => Form::Review { pr },
            Job::Regenerate => return None,
        })
    }
}

impl JobsView {
    /// Whether its form or its dialog is open: the keys are theirs meanwhile.
    pub fn open(&self) -> bool {
        self.form.is_some() || self.running.is_some()
    }

    /// The job's progress as the dialog last read it, while one is shown.
    pub fn progress(&self) -> Option<&JobProgress> {
        self.running.as_ref().map(|r| &r.last)
    }

    /// The form of a job, empty but for what is given.
    pub fn ask(&mut self, form: Form) {
        if self.running.is_none() {
            self.form = Some(form);
            self.refusal = None;
        }
    }

    /// `job` started now, against the revision the project is at; a refusal stays on the form,
    /// which opens with it where none was open, or beside the button of a job of no form
    /// (ATL-55.3: never in the status bar).
    pub fn start(&mut self, atlas: &mut dyn Atlas, job: Job, status: &mut Option<String>) {
        let against = atlas.revision();
        match atlas.start_job(StartJob {
            against,
            job: job.clone(),
        }) {
            Ok(started) => {
                let last = started.watch.progress();
                self.form = None;
                self.refusal = None;
                self.refused = None;
                *status = Some(format!("{}…", job.words()));
                self.running = Some(Running {
                    started,
                    finished: None,
                    last,
                });
            }
            Err(r) => {
                let (field, why) = match r {
                    Refusal::Refused { field, why } => (field, why),
                    other => (None, crate::words::refusal(&other)),
                };
                if self.form.is_none() {
                    self.form = Form::of(&job);
                }
                if self.form.is_none() {
                    self.refused = Some((job, crate::words::plain(&why)));
                }
                self.refusal = Some((field, why));
            }
        }
    }

    fn refusal_of(&self, ui: &mut egui::Ui, t: &Theme, field: Option<&str>) {
        if let Some((f, why)) = &self.refusal {
            if f.as_deref() == field {
                let _ = t;
                crate::blocks::Refused::new(&crate::words::plain(why))
                    .precise(&crate::words::precise(why))
                    .note(crate::words::NOTHING_CHANGED)
                    .show(ui);
            }
        }
    }

    /// The form or the progress dialog, while either is open.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
    ) {
        self.form_ui(ctx, t, atlas, status);
        self.progress_ui(ctx, t, atlas, status);
    }

    fn form_ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
    ) {
        let Some(mut form) = self.form.clone() else {
            return;
        };
        let (mut start, mut close) = (false, false);
        let modal = egui::Modal::new(Id::new("job-form"))
            .frame(t.popup_frame().inner_margin(egui::Margin::same(12)))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(RichText::new(form.title()).color(t.bright).strong());
                ui.add_space(4.0);
                let field = |ui: &mut egui::Ui, label: &str, key: &str, text: &mut String, hint| {
                    step_panel::field(ui, label, text, hint);
                    self.refusal_of(ui, t, Some(key));
                };
                match &mut form {
                    Form::AddFirmware {
                        dump,
                        platform,
                        firmware,
                    } => {
                        ui.label(
                            RichText::new(
                                "a dump of the console's modules, laid out as on the console",
                            )
                            .size(t.small)
                            .color(t.muted),
                        );
                        field(
                            ui,
                            "dump directory",
                            "dump",
                            dump,
                            "a directory holding system/",
                        );
                        field(ui, "platform", "platform", platform, "ps4");
                        field(ui, "firmware", "firmware", firmware, "11.00");
                    }
                    Form::AddTitle { dir, id } => {
                        ui.label(
                            RichText::new(
                                "a caller corpus: a title, or Sony's applications with an id",
                            )
                            .size(t.small)
                            .color(t.muted),
                        );
                        field(
                            ui,
                            "title directory",
                            "dir",
                            dir,
                            "a directory of ELFs and SELFs",
                        );
                        field(
                            ui,
                            "corpus id",
                            "id",
                            id,
                            "CUSA03173, or npxs (else param.sfo's)",
                        );
                    }
                    Form::Review { pr } => {
                        ui.label(
                            RichText::new(
                                "fetched apart from the working tree, read and checked here, \
                                 never run; nothing is sent",
                            )
                            .size(t.small)
                            .color(t.muted),
                        );
                        field(
                            ui,
                            "pull request",
                            "pr",
                            pr,
                            "a number, a branch or commit, or a clone's path",
                        );
                    }
                    Form::Measure { library, firmware } => {
                        ui.label(
                            RichText::new(
                                "measured from the store, as `measure --library` measures it",
                            )
                            .size(t.small)
                            .color(t.muted),
                        );
                        field(ui, "library", "library", library, "libSceFoo");
                        field(
                            ui,
                            "measure firmware",
                            "firmware",
                            firmware,
                            "the reference, 11.00",
                        );
                    }
                }
                self.refusal_of(ui, t, None);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Start").clicked() {
                        start = true;
                    }
                    if ui.button("Close").clicked() {
                        close = true;
                    }
                });
            });
        if self.form.is_some() {
            self.form = Some(form.clone());
        }
        if start {
            self.start(atlas, form.job(), status);
        } else if close || modal.should_close() {
            self.form = None;
            self.refusal = None;
        }
    }

    fn progress_ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        status: &mut Option<String>,
    ) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        run.last = run.started.watch.progress();
        if run.last.state.ended() && run.finished.is_none() {
            let finished = atlas.finish_job(run.started.id);
            // What it did, or why not, is the dialog's to say (ATL-55.3), never the status bar's.
            let _ = &status;
            if finished.is_ok() && matches!(run.last.job, Job::Review { .. }) {
                self.reviewed = true;
            }
            run.finished = Some(
                finished
                    .map(|a| a.message)
                    .map_err(|r| crate::words::refusal(&r)),
            );
        }
        if !run.last.state.ended() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let p = run.last.clone();
        let (mut cancel, mut close) = (false, false);
        egui::Modal::new(Id::new("job-progress"))
            .frame(t.popup_frame().inner_margin(egui::Margin::same(12)))
            .show(ctx, |ui| {
                ui.set_width(620.0);
                ui.label(RichText::new(p.job.words()).color(t.bright).strong());
                let fraction = p.total.filter(|n| *n > 0).map(|n| p.done as f32 / n as f32);
                let text = match p.total {
                    Some(n) => format!("{} of {n} file(s)", p.done),
                    None => format!("{} line(s)", p.lines.len()),
                };
                let mut bar = egui::ProgressBar::new(fraction.unwrap_or(0.0)).text(text);
                if fraction.is_none() && !p.state.ended() {
                    bar = bar.animate(true);
                }
                ui.add(bar);
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &p.lines {
                            ui.label(RichText::new(line).size(t.small).color(t.soft).monospace());
                        }
                    });
                ui.add_space(4.0);
                let (words, colour) = match &p.state {
                    JobState::Running => ("running".to_string(), t.dim),
                    JobState::Succeeded { message } => {
                        (format!("done: {}", crate::words::plain(message)), t.green)
                    }
                    JobState::Failed { why } => (
                        format!("failed: {}; nothing changed", crate::words::plain(why)),
                        t.red,
                    ),
                    JobState::Cancelled => ("cancelled: nothing changed".to_string(), t.amber),
                };
                ui.add(egui::Label::new(RichText::new(words).color(colour)).wrap());
                if let Some(Err(why)) = &run.finished {
                    if matches!(p.state, JobState::Succeeded { .. }) {
                        crate::blocks::Refused::new(why)
                            .note(crate::words::NOTHING_CHANGED)
                            .show(ui);
                    }
                }
                ui.horizontal(|ui| {
                    if p.state.ended() {
                        if ui.button("Close").clicked() {
                            close = true;
                        }
                    } else if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel {
            run.started.watch.cancel();
            ctx.request_repaint();
        }
        if close {
            self.running = None;
        }
    }
}
