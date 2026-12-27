//! ATL-12, ATL-55.10: the long jobs. A job is started from the row it belongs to (a library's
//! Measure, the digest card's Regenerate, a dump's or a title's panel in Project, Review's pull
//! request) and its progress is shown in that row with Cancel beside it (docs/ui/redesign.md 6:
//! "long jobs run in the row they belong to … and never cover the screen"); no window opens for
//! it. The progress is read from the job's watch every frame, not asked of the project; when the
//! job has ended it is finished, which applies it (a new revision) or says why nothing
//! changed. A firmware result not saved can be finished again from its row. Pending finishes
//! stay until saving succeeds or the session closes.

use atlas_api::{Atlas, Job, JobId, JobProgress, JobState, Refusal, StartJob, Started};

/// A job's form: what a person picks before it starts, drawn by the panel it belongs to.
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
    /// Review's pull request (ATL-51).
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

    pub fn review() -> Form {
        Form::Review { pr: String::new() }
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
            Form::Review { pr } => Job::Review {
                pr: pr.trim().into(),
            },
        }
    }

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
            Job::Review { pr } => Form::Review { pr },
            Job::Measure { .. }
            | Job::Regenerate
            | Job::Find { .. }
            | Job::ReviewChanges
            | Job::Commit { .. } => return None,
        })
    }
}

/// A job started, as its row follows it.
struct Running {
    started: Started,
    last: JobProgress,
    /// Whether the pull request it has listed was opened while its checks run (atl-107.65);
    /// none before it is listed.
    opened: Option<bool>,
}

impl Running {
    fn opened(&self) -> bool {
        self.opened == Some(true)
    }
}

/// A job that ended, finished: its last progress, and what finishing it answered (the message
/// applied, or why nothing changed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    /// A successful firmware add whose result still needs saving in this session.
    pub retry: Option<JobId>,
    pub progress: JobProgress,
    pub finished: Result<String, String>,
}

/// Where a job a row is about stands, as the row draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// It runs: how far, where that is known (`done` of `total`), and its last line.
    Running {
        done: u32,
        total: Option<u32>,
        line: Option<String>,
    },
    /// It succeeded and was applied: what it did.
    Done(String),
    /// It failed, was cancelled, or was not applied: why, nothing changed.
    Failed(String),
}

#[derive(Default)]
pub struct JobsView {
    /// The form open, where its panel is drawn.
    pub form: Option<Form>,
    /// A refusal of the form and the field it is about.
    pub refusal: Option<(Option<String>, String)>,
    running: Option<Running>,
    /// The last job that ended: its row says how until another starts or it is put away.
    pub ended: Option<Ended>,
    /// Firmware results whose project save failed, independent of later jobs.
    pub pending: Vec<Ended>,
    /// A review job finished (ATL-51): the window shows the Review view, once.
    pub reviewed: bool,
    /// A job of no form refused (a library's Measure, the digest card's Regenerate), and why:
    /// drawn in its row, beside the button that started it (ATL-55.3).
    pub refused: Option<(Job, String)>,
}

impl JobsView {
    /// Whether a job runs now.
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// The job's progress as last read: the one running's, else the one that ended last.
    pub fn progress(&self) -> Option<&JobProgress> {
        self.running
            .as_ref()
            .map(|r| &r.last)
            .or(self.ended.as_ref().map(|e| &e.progress))
            .or(self.pending.last().map(|e| &e.progress))
    }

    /// The form of a job, empty but for what is given.
    pub fn ask(&mut self, form: Form) {
        self.form = Some(form);
        self.refusal = None;
    }

    /// The form closed, nothing started.
    pub fn close(&mut self) {
        self.form = None;
        self.refusal = None;
    }

    /// `job` started now, against the revision the project is at; a refusal stays on the form,
    /// which opens with it where none was open, or beside the button of a job of no form
    /// (ATL-55.3: never in the status bar). One job runs at a time; another review takes the place
    /// of one open and still being checked, which ends (atl-107.65).
    pub fn start(&mut self, atlas: &mut dyn Atlas, job: Job, status: &mut Option<String>) {
        let replaces = matches!(job, Job::Review { .. } | Job::ReviewChanges);
        if self
            .running
            .as_ref()
            .is_some_and(|r| !(r.opened() && replaces))
        {
            self.refused = Some((job, crate::words::ANOTHER_JOB.into()));
            return;
        }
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
                self.ended = None;
                *status = Some(format!("{}…", job.words()));
                self.running = Some(Running {
                    started,
                    last,
                    opened: None,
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

    /// The running job asked to stop: from then on it is cancelled, and nothing it made is applied.
    pub fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.started.watch.cancel();
        }
    }

    /// The row of the job that ended put away.
    pub fn dismiss(&mut self) {
        self.ended = None;
    }

    /// A newly opened review supersedes an earlier failed review row. A cancellation
    /// under the currently open review remains visible until another result is opened.
    pub(crate) fn opened_review(&mut self, status: &mut Option<String>) {
        if !self.running()
            && self.progress().is_some_and(|p| {
                matches!(p.job, Job::Review { .. } | Job::ReviewChanges)
                    && status.as_deref() == Some(&format!("{}…", p.job.words()))
            })
        {
            *status = None;
        }
        if self.ended.as_ref().is_some_and(|e| {
            matches!(e.progress.job, Job::Review { .. } | Job::ReviewChanges)
                && (e.finished.is_err() || !matches!(e.progress.state, JobState::Succeeded { .. }))
        }) {
            self.ended = None;
        }
        if self
            .refused
            .as_ref()
            .is_some_and(|(job, _)| matches!(job, Job::Review { .. } | Job::ReviewChanges))
        {
            self.refused = None;
        }
    }

    /// Read every frame: the running job's progress, and once it has ended, it finished (applied,
    /// or why nothing changed); while it runs, a repaint asked for.
    pub fn poll(&mut self, ctx: &egui::Context, atlas: &mut dyn Atlas) {
        let Some(run) = self.running.as_mut() else {
            return;
        };
        run.last = run.started.watch.progress();
        if !run.last.state.ended() {
            // atl-107.65: the pull request is listed, so it opens now, and its checks go on.
            if run.opened.is_none() && run.started.watch.listed() {
                let opened = atlas.open_review(run.started.id).is_ok();
                run.opened = Some(opened);
                self.reviewed = opened;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        let finished = atlas.finish_job(run.started.id);
        if finished.is_ok()
            && !run.opened()
            && matches!(run.last.job, Job::Review { .. } | Job::ReviewChanges)
        {
            self.reviewed = true;
        }
        let finished = finished
            .map(|a| a.message)
            .map_err(|r| crate::words::refusal(&r));
        let ended = Ended {
            retry: (finished.is_err()
                && matches!(run.last.state, JobState::Succeeded { .. })
                && matches!(run.last.job, Job::AddFirmware { .. }))
            .then_some(run.started.id),
            progress: run.last.clone(),
            finished,
        };
        if ended.retry.is_some() {
            self.pending.push(ended);
        } else {
            self.ended = Some(ended);
        }
        self.running = None;
        ctx.request_repaint();
    }

    /// Retry applying the retained result without starting another add.
    pub fn retry_finish(&mut self, atlas: &mut dyn Atlas, id: JobId) {
        let Some(index) = self.pending.iter().position(|e| e.retry == Some(id)) else {
            return;
        };
        let ended = &mut self.pending[index];
        ended.finished = atlas
            .finish_job(id)
            .map(|a| a.message)
            .map_err(|r| crate::words::refusal(&r));
        if ended.finished.is_ok() {
            let mut ended = self.pending.remove(index);
            ended.retry = None;
            self.ended = Some(ended);
        }
    }

    /// Where the job `which` picks out stands, where one runs or ended last.
    pub fn of(&self, which: impl Fn(&Job) -> bool) -> Option<Shown> {
        if let Some(r) = self.running.as_ref().filter(|r| which(&r.last.job)) {
            let p = &r.last;
            return Some(Shown::Running {
                done: p.done,
                total: p.total,
                line: p.lines.last().map(|l| crate::words::plain(l)),
            });
        }
        let e = self.ended.as_ref().filter(|e| which(&e.progress.job))?;
        Some(match (&e.progress.state, &e.finished) {
            (JobState::Succeeded { .. }, Ok(message)) => Shown::Done(crate::words::plain(message)),
            (JobState::Succeeded { .. }, Err(why)) => Shown::Failed(why.clone()),
            (JobState::Failed { why }, _) => Shown::Failed(crate::words::plain(why)),
            (JobState::Cancelled, _) => Shown::Failed(crate::words::CANCELLED.into()),
            (JobState::Running, _) => Shown::Failed(String::new()),
        })
    }

    /// Why the job `which` picks out was refused, where it was.
    pub fn refused_of(&self, which: impl Fn(&Job) -> bool) -> Option<&str> {
        self.refused
            .as_ref()
            .filter(|(j, _)| which(j))
            .map(|(_, why)| why.as_str())
    }

    /// The form's refusal about `field` (`None`: about the form as a whole), plain.
    pub fn refusal_of(&self, field: Option<&str>) -> Option<String> {
        self.refusal
            .as_ref()
            .filter(|(f, _)| f.as_deref() == field)
            .map(|(_, why)| crate::words::plain(why))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_new_review_clears_old_cancelled_rows_with_unrelated_job_control() {
        for job in [
            Job::ReviewChanges,
            Job::Review {
                pr: "synthetic-pr".into(),
            },
            Job::Regenerate,
        ] {
            let is_review = matches!(job, Job::ReviewChanges | Job::Review { .. });
            let mut view = JobsView {
                ended: Some(Ended {
                    retry: None,
                    progress: JobProgress {
                        job: job.clone(),
                        state: JobState::Cancelled,
                        done: 0,
                        total: None,
                        lines: vec![],
                    },
                    finished: Err("cancelled".into()),
                }),
                refused: Some((job, "synthetic refusal".into())),
                ..Default::default()
            };
            // Control: an actual cancellation is shown until a new review is opened.
            assert!(
                matches!(view.of(|_| true), Some(Shown::Failed(why)) if why == crate::words::CANCELLED)
            );
            let mut status = Some(format!("{}…", view.progress().unwrap().job.words()));
            view.opened_review(&mut status);
            assert_eq!(status.is_none(), is_review);
            assert_eq!(view.ended.is_none(), is_review);
            assert_eq!(view.refused.is_none(), is_review);
        }
    }
}
