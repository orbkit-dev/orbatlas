//! ATL-12: the long jobs from recordings. A job recorded is answered as atlas-app answered it: a
//! refusal at once, or a run whose lines are shown one more each time its watch is read, so a test
//! sees it running, then its end. Finishing one that succeeded applies what was recorded of the
//! project after it, and bumps the revision; one cancelled changes nothing. A job with no recorded
//! answer is refused, never guessed.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use atlas_api::{
    Applied, Job, JobId, JobProgress, JobState, JobWatch, Project, Refusal, Revision, StartJob,
    Started,
};
use serde::{Deserialize, Serialize};

use crate::{Fake, Recording};

/// What atlas-app answered a job with: its progress when it ended, the answer to finishing it,
/// and the project as it was after that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JobRecord {
    pub progress: JobProgress,
    pub finished: Result<String, Refusal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    /// The project's progress after it (ATL-31), every library computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_progress: Option<atlas_api::ProjectProgress>,
    /// A review job's review after it (ATL-51), and each of its changes opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewRecord>,
    /// A Find's matches (ATL-59.12), which finishing it keeps for the revision it ran at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<atlas_api::LibraryFound>,
}

/// A pull request reviewed (ATL-51): the review, and what each change opened answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewRecord {
    pub review: atlas_api::Review,
    pub details: Vec<(usize, Result<atlas_api::ReviewDetail, Refusal>)>,
    #[serde(default)]
    pub functions: Option<Vec<atlas_api::ReviewFunction>>,
    #[serde(default)]
    pub function_details: Vec<(
        atlas_api::ReviewFunctionId,
        Result<atlas_api::ReviewDetail, Refusal>,
    )>,
    #[serde(default)]
    pub function_callers: Vec<(
        atlas_api::ReviewFunctionId,
        Result<atlas_api::CallSites, Refusal>,
    )>,
    #[serde(default)]
    pub marks: Vec<(atlas_api::MarkReview, Result<String, Refusal>)>,
    #[serde(default)]
    pub merges: Vec<ReviewMerge>,
}

/// A merge's recorded answer for this exact set of function decisions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewMerge {
    pub marks: Vec<(atlas_api::ReviewFunctionId, atlas_api::ReviewMark)>,
    pub answer: Result<String, Refusal>,
}

/// What a project with no review open answers the review.
pub(crate) const NO_REVIEW: &str =
    "no pull request is under review: Review a pull request… starts one";

/// A recorded job replayed: one more line each time it is read.
struct Replay {
    record: JobRecord,
    /// How many times its watch was read.
    reads: Mutex<usize>,
    /// How many reads each line takes.
    pace: usize,
    cancelled: AtomicBool,
    /// Finished: its result taken, so a cancel no longer changes it.
    finished: AtomicBool,
    /// How many reads of its watch until a review is listed, where it is before it ends.
    listed: Option<usize>,
}

/// The checks of a review, as atlas-app names those that have not ended.
const CHECKS: [&str; 5] = ["files", "check", "generated", "measured", "hardware"];

impl Replay {
    /// Whether a pull request is listed while its checks run (atl-107.65).
    fn is_listed(&self) -> bool {
        let reads = *self.reads.lock().unwrap_or_else(|e| e.into_inner());
        self.listed.is_some_and(|after| reads >= after)
            && self.now().state == JobState::Running
            && matches!(self.record.progress.job, Job::Review { .. })
    }

    /// The review opened before its checks end: nothing they or the open items answer is in it.
    fn early(&self) -> Option<ReviewRecord> {
        let mut early = self.record.review.clone()?;
        let cancelled = self.cancelled.load(Ordering::SeqCst);
        early.review.checks.clear();
        early.review.readings.clear();
        early.review.readings_pending = !cancelled;
        early.review.readings_unread = cancelled.then(|| "cancelled".to_string());
        early.review.pending = if cancelled {
            Vec::new()
        } else {
            CHECKS.map(str::to_string).to_vec()
        };
        early.review.verdict = if cancelled {
            atlas_api::Verdict::Unfinished {
                why: format!("cancelled; not checked: {}", CHECKS.join(", ")),
            }
        } else {
            atlas_api::Verdict::Checking
        };
        for f in early.functions.iter_mut().flatten() {
            f.open_items = None;
            f.open_items_pending = !cancelled;
        }
        Some(early)
    }

    fn state(&self, shown: usize) -> JobState {
        if self.cancelled.load(Ordering::SeqCst) {
            JobState::Cancelled
        } else if shown < self.record.progress.lines.len() || shown == 0 {
            JobState::Running
        } else {
            self.record.progress.state.clone()
        }
    }

    fn now(&self) -> JobProgress {
        let reads = *self.reads.lock().unwrap_or_else(|e| e.into_inner());
        let shown = reads / self.pace.max(1);
        let p = &self.record.progress;
        let state = self.state(shown);
        let n = shown.min(p.lines.len());
        JobProgress {
            job: p.job.clone(),
            lines: p.lines[..n].to_vec(),
            done: match (&state, p.lines.len()) {
                (JobState::Running, len) if len > 0 => (p.done as usize * n / len) as u32,
                (JobState::Running, _) => 0,
                _ => p.done,
            },
            total: p.total,
            state,
        }
    }
}

struct Watch(Arc<Replay>);

impl JobWatch for Watch {
    fn progress(&self) -> JobProgress {
        let now = self.0.now();
        if now.state == JobState::Running {
            *self.0.reads.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        }
        now
    }

    /// As atlas-app's: running, or ended with a result not yet taken, it is cancelled.
    fn cancel(&self) {
        let pending = match self.0.now().state {
            JobState::Running => true,
            JobState::Succeeded { .. } => !self.0.finished.load(Ordering::SeqCst),
            JobState::Failed { .. } | JobState::Cancelled => false,
        };
        if pending {
            self.0.cancelled.store(true, Ordering::SeqCst);
        }
    }

    fn listed(&self) -> bool {
        self.0.is_listed()
    }
}

/// The jobs a fake has started.
#[derive(Default)]
pub(crate) struct Jobs {
    next: u64,
    finish_refusals: std::collections::VecDeque<Refusal>,
    started: BTreeMap<u64, Arc<Replay>>,
    /// How many reads of a watch each line of a job takes ([`Fake::paced`]).
    pace: usize,
    /// How many reads of its watch until a pull request is listed ([`Fake::listing`]).
    listed: Option<usize>,
    /// The review opened before its checks ended.
    early: Option<Arc<Replay>>,
    /// What each Find finished found, by the revision it ran at (ATL-59.12).
    pub(crate) found: Vec<(Revision, atlas_api::LibraryFound)>,
}

fn refused(why: impl Into<String>) -> Refusal {
    Refusal::Refused {
        field: None,
        why: why.into(),
    }
}

impl Fake {
    /// Refuse the next finishes of successful firmware adds, keeping their results for retry.
    /// Tests model a project save failing before write access is restored.
    pub fn refusing_firmware_finishes(
        mut self,
        refusals: impl IntoIterator<Item = Refusal>,
    ) -> Fake {
        self.jobs.finish_refusals = refusals.into_iter().collect();
        self
    }
    /// The same fake, each line of a job shown after `reads` reads of its watch (one by default):
    /// a test that must act while a job runs gives itself the frames to.
    pub fn paced(mut self, reads: usize) -> Fake {
        self.jobs.pace = reads;
        self
    }

    /// The same fake, a pull request listed after `reads` reads of its review's watch, before its
    /// checks end (atl-107.65).
    pub fn listing_early(mut self, reads: usize) -> Fake {
        self.jobs.listed = Some(reads);
        self
    }

    /// The review open before its checks ended, as it is now.
    pub(crate) fn early(&self) -> Option<ReviewRecord> {
        self.jobs.early.as_ref()?.early()
    }

    pub(crate) fn open_listed(&mut self, id: JobId) -> Result<Applied, Refusal> {
        let replay = self
            .jobs
            .started
            .get(&id.0)
            .filter(|r| r.is_listed())
            .cloned()
            .ok_or_else(|| refused("this job has no pull request listed and running"))?;
        self.recording.review = replay.early();
        self.jobs.early = Some(replay);
        self.revision = Revision(self.revision.0 + 1);
        Ok(Applied {
            revision: self.revision,
            message: "the pull request is open; its checks are still running".into(),
        })
    }

    /// The recorded answer to `job`, where one is.
    pub fn job_answer(&self, job: &Job) -> Option<&Result<JobRecord, Refusal>> {
        self.recording
            .jobs
            .iter()
            .find(|(j, _)| j == job)
            .map(|(_, a)| a)
    }

    pub(crate) fn start(&mut self, start: StartJob) -> Result<Started, Refusal> {
        self.at(start.against)?;
        // Another review takes the place of one listed and still being checked.
        if matches!(start.job, Job::Review { .. } | Job::ReviewChanges) {
            for listed in self.jobs.started.values().filter(|r| r.is_listed()) {
                listed.cancelled.store(true, Ordering::SeqCst);
            }
        }
        let finding = matches!(start.job, Job::Find { .. });
        if let Some(r) = self.jobs.started.values().find(|r| {
            r.now().state == JobState::Running
                && matches!(r.record.progress.job, Job::Find { .. }) == finding
        }) {
            return Err(refused(format!(
                "{}: one job at a time",
                r.record.progress.job.words()
            )));
        }
        let record = match self.job_answer(&start.job) {
            Some(Ok(record)) => record.clone(),
            Some(Err(refusal)) => return Err(refusal.clone()),
            None => {
                return Err(Refusal::NotFound {
                    why: format!(
                        "not recorded: the answer to the job {}",
                        serde_json::to_string(&start.job).unwrap_or_default()
                    ),
                })
            }
        };
        self.jobs.next += 1;
        let replay = Arc::new(Replay {
            record,
            reads: Mutex::new(0),
            pace: self.jobs.pace,
            cancelled: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            listed: self.jobs.listed,
        });
        self.jobs.started.insert(self.jobs.next, replay.clone());
        Ok(Started {
            id: JobId(self.jobs.next),
            watch: Arc::new(Watch(replay)),
        })
    }

    pub(crate) fn finish(&mut self, id: JobId) -> Result<Applied, Refusal> {
        let replay = self
            .jobs
            .started
            .get(&id.0)
            .cloned()
            .ok_or_else(|| Refusal::NotFound {
                why: format!("no job {} was started", id.0),
            })?;
        let now = replay.now();
        let words = now.job.words();
        match now.state {
            JobState::Running => return Err(refused(format!("{words}: still running"))),
            JobState::Cancelled => {
                self.jobs.started.remove(&id.0);
                return Err(refused(format!(
                    "{words}: cancelled, and nothing of it is kept"
                )));
            }
            _ => {}
        }
        if matches!(now.state, JobState::Succeeded { .. })
            && matches!(now.job, Job::AddFirmware { .. })
        {
            if let Some(refusal) = self.jobs.finish_refusals.pop_front() {
                return Err(refusal);
            }
        }
        self.jobs.started.remove(&id.0);
        replay.finished.store(true, Ordering::SeqCst);
        let message = replay.record.finished.clone()?;
        // ATL-59.12: a Find changes nothing of the project; its matches are kept, the revision
        // stays.
        if let Job::Find { .. } = &now.job {
            if let Some(found) = &replay.record.found {
                let at = self.revision;
                self.jobs
                    .found
                    .retain(|(r, f)| *r == at && f.ask != found.ask);
                self.jobs.found.push((at, found.clone()));
            }
            return Ok(Applied {
                revision: self.revision,
                message,
            });
        }
        if let Some(p) = &replay.record.project {
            // What a job wrote is not undone, nor discarded.
            self.recording.project = Some(p.clone());
            self.base.project = Some(p.clone());
        }
        if let Some(p) = &replay.record.project_progress {
            self.recording.progress = Some(p.clone());
            self.base.progress = Some(p.clone());
        }
        if let Some(r) = &replay.record.review {
            self.jobs.early = None;
            self.recording.review = Some(r.clone());
            self.base.review = Some(r.clone());
        }
        self.revision = Revision(self.revision.0 + 1);
        Ok(Applied {
            revision: self.revision,
            message,
        })
    }
}

/// Every kind of job none of `recordings` answers: each kind is recorded somewhere.
pub fn job_gaps(recordings: &[&Recording]) -> Vec<String> {
    Job::KINDS
        .iter()
        .filter(|k| {
            !recordings
                .iter()
                .any(|r| r.jobs.iter().any(|(j, _)| j.kind() == **k))
        })
        .map(|k| format!("no answer to the {k} job"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::Atlas;

    fn measure() -> Job {
        Job::Measure {
            library: "libSceTinyCaller".into(),
            firmware: None,
            platform: None,
        }
    }

    fn start(fake: &mut Fake, job: Job) -> Result<Started, Refusal> {
        let against = fake.revision();
        fake.start_job(StartJob { against, job })
    }

    #[test]
    fn a_firmware_finish_refusal_keeps_the_same_result_for_retry() {
        let job = Job::AddFirmware {
            dump: "../dump".into(),
            platform: "ps4".into(),
            firmware: "9.00".into(),
        };
        let refusal = refused("notes not saved; retry finishing the job");
        for blocked in [true, false] {
            let mut fake =
                Fake::stale().refusing_firmware_finishes(blocked.then_some(refusal.clone()));
            let at = fake.revision();
            let started = start(&mut fake, job.clone()).expect("recorded");
            while !started.watch.progress().state.ended() {}
            if blocked {
                assert_eq!(fake.finish_job(started.id), Err(refusal.clone()));
                assert_eq!(fake.revision(), at);
            }
            assert!(fake.finish_job(started.id).is_ok());
            assert!(fake.revision().0 > at.0);
            assert!(fake.finish_job(started.id).is_err(), "consumed once");
        }
    }

    #[test]

    fn a_recorded_job_runs_line_by_line_and_finishing_it_applies_the_project_after_it() {
        let mut fake = Fake::stale();
        let before = fake.project(fake.revision()).expect("a project");
        assert_eq!(before.unmeasured, vec!["libSceTinyCaller".to_string()]);
        let started = start(&mut fake, measure()).expect("recorded");
        let first = started.watch.progress();
        assert_eq!((first.state, first.lines.len()), (JobState::Running, 0));
        // One at a time.
        assert!(start(&mut fake, Job::Regenerate).is_err());
        assert!(
            fake.finish_job(started.id).is_err(),
            "finished while running"
        );
        let mut last = started.watch.progress();
        while !last.state.ended() {
            last = started.watch.progress();
        }
        assert!(matches!(last.state, JobState::Succeeded { .. }));
        let at = fake.revision();
        let applied = fake.finish_job(started.id).expect("finished");
        assert!(applied.revision.0 > at.0);
        let after = fake.project(fake.revision()).expect("a project");
        assert!(after.unmeasured.is_empty(), "{:?}", after.unmeasured);
        // What a job wrote is not discarded.
        let against = fake.revision();
        fake.command(atlas_api::Command {
            against,
            edit: atlas_api::Edit::Discard,
        })
        .ok();
        let kept = fake.project(fake.revision()).expect("a project");
        assert!(kept.unmeasured.is_empty());

        // Control: cancelled while running, finishing it changes nothing.
        let mut fake = Fake::stale();
        let started = start(&mut fake, measure()).expect("recorded");
        started.watch.progress();
        started.watch.cancel();
        assert_eq!(started.watch.progress().state, JobState::Cancelled);
        let at = fake.revision();
        assert!(fake.finish_job(started.id).is_err());
        assert_eq!(fake.revision(), at);
        assert_eq!(fake.project(at).expect("a project"), before);
    }

    #[test]
    fn a_recorded_refusal_names_its_field_and_an_unrecorded_job_is_not_found() {
        let mut fake = Fake::stale();
        let r = start(
            &mut fake,
            Job::Measure {
                library: "libSceTinyNothing".into(),
                firmware: None,
                platform: None,
            },
        )
        .expect_err("refused");
        assert!(
            matches!(&r, Refusal::Refused { field: Some(f), .. } if f == "library"),
            "{r:?}"
        );
        // Control: a job nobody recorded is not guessed.
        let r = start(
            &mut fake,
            Job::Measure {
                library: "libSceElsewhere".into(),
                firmware: None,
                platform: None,
            },
        )
        .expect_err("not recorded");
        assert!(matches!(r, Refusal::NotFound { .. }), "{r:?}");
    }

    #[test]
    fn a_recorded_review_is_open_once_its_job_is_finished_and_each_change_opens() {
        let mut fake = Fake::review();
        assert!(matches!(
            fake.review(fake.revision()),
            Err(Refusal::NotFound { .. })
        ));
        let started = start(
            &mut fake,
            Job::Review {
                pr: "pr/name".into(),
            },
        )
        .expect("recorded");
        while !started.watch.progress().state.ended() {}
        fake.finish_job(started.id).expect("finished");
        let r = fake.review(fake.revision()).expect("a review");
        assert_eq!(r.verdict, atlas_api::Verdict::Accept, "{}", r.summary);
        let first = r.changes.first().expect("a change");
        assert!(fake.review_detail(fake.revision(), first.id).is_ok());
        // Control: a change it has not is not found, and another review replaces it.
        assert!(fake.review_detail(fake.revision(), 999).is_err());
        let started = start(
            &mut fake,
            Job::Review {
                pr: "pr/contradiction".into(),
            },
        )
        .expect("recorded");
        while !started.watch.progress().state.ended() {}
        fake.finish_job(started.id).expect("finished");
        let r = fake.review(fake.revision()).expect("a review");
        assert!(matches!(r.verdict, atlas_api::Verdict::Reject { .. }));
    }

    /// atl-107.65: listed, a pull request opens before its checks end, and what is not known is
    /// said so; cancelled, it has no verdict. The control: finished, it is the review recorded.
    #[test]
    fn a_listed_review_opens_with_nothing_known_of_its_checks() {
        for cancel in [true, false] {
            let mut fake = Fake::review().paced(4).listing_early(2);
            let job = Job::Review {
                pr: "pr/name".into(),
            };
            let started = start(&mut fake, job).expect("recorded");
            assert!(!started.watch.listed());
            assert!(fake.open_review(started.id).is_err(), "not listed yet");
            while !started.watch.listed() {
                assert!(!started.watch.progress().state.ended());
            }
            fake.open_review(started.id).expect("listed");
            let review = fake.review(fake.revision()).expect("open");
            assert_eq!(review.verdict, atlas_api::Verdict::Checking);
            assert_eq!(review.pending, CHECKS);
            assert!(review.checks.is_empty() && !review.changes.is_empty());
            let functions = fake.review_functions(fake.revision()).expect("listed");
            assert!(functions
                .iter()
                .all(|f| f.open_items.is_none() && f.open_items_pending));
            if cancel {
                started.watch.cancel();
                let review = fake.review(fake.revision()).expect("still open");
                assert!(matches!(
                    review.verdict,
                    atlas_api::Verdict::Unfinished { .. }
                ));
                assert!(!review.is_pending());
                continue;
            }
            while !started.watch.progress().state.ended() {}
            fake.finish_job(started.id).expect("finished");
            let review = fake.review(fake.revision()).expect("a review");
            assert_eq!(review.verdict, atlas_api::Verdict::Accept);
            assert!(!review.is_pending());
        }
    }

    #[test]
    fn every_kind_of_job_is_recorded_and_one_missing_is_a_gap() {
        let (tiny, stale, review) = (Fake::tiny(), Fake::stale(), Fake::review());
        assert_eq!(
            job_gaps(&[tiny.recording(), stale.recording(), review.recording()]),
            Vec::<String>::new()
        );
        // Control: without the stale project's and the review project's, the store's jobs,
        // Measure, Review, Review what I changed and Commit have no answer.
        assert_eq!(
            job_gaps(&[tiny.recording()]),
            vec![
                "no answer to the add_firmware job",
                "no answer to the add_title job",
                "no answer to the measure job",
                "no answer to the review job",
                "no answer to the review_changes job",
                "no answer to the commit job"
            ]
        );
    }
}
