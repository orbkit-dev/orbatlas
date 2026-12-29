// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-12: the long jobs of atlas-api, the desktop's front of atlas-cli's commands, run over their
//! own paths (`store add-firmware`,
//! `store add-callers`, `measure --library`, `measure --all`) on a thread of their own. What a job
//! makes for measured/ is written into a directory beside the project's data
//! (`.orbatlas-job-<pid>-<n>`, the same filesystem) and moved into place only when the job is
//! finished ([`atlas_api::Atlas::finish_job`]) after it succeeded: so a failed or cancelled run leaves
//! measured/ and orbatlas.toml as they were. A store add copies into the store as it goes, and a
//! cancelled one takes back what it copied (atlas-project's `*_watched` adds).
//!
//! A cancel is seen between two files: a measuring job asked to stop is Cancelled at once, and the
//! file it is measuring may run on unseen, its output never applied.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use atlas_api::{Job, JobId, JobProgress, JobState, JobWatch, Refusal, Started};
use atlas_project::pins::Cache;
use atlas_project::{Locator, Project, Store};

use super::in_project::{self, Context, Ran};
use super::Io;
use crate::commands::review::live::Shown as Review;

/// The directory a job writes into, beside the project's data, removed when it is finished.
pub const STAGING: &str = ".orbatlas-job";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn refused(field: Option<&str>, why: impl Into<String>) -> Refusal {
    Refusal::Refused {
        field: field.map(str::to_string),
        why: why.into(),
    }
}

/// What finishing a job that succeeded applies.
pub(crate) enum Staged {
    /// A store add, done in place: the store's groups changed.
    Store,
    /// Firmware reading notes, kept in the project where the job began.
    Firmware {
        root: PathBuf,
        group: String,
        notes: Vec<String>,
    },
    /// A measured file beside its place, moved in.
    File { from: PathBuf, to: PathBuf },
    /// measured/ regenerated beside it: swapped in, and this orbatlas's digest recorded.
    Measured {
        made: PathBuf,
        measured: PathBuf,
        root: PathBuf,
    },
    /// A pull request reviewed (ATL-51): nothing of the project changes; the session keeps it.
    Review(Arc<Review>),
    /// Commits made from the working tree's review (ATL-72): the project's files are as they
    /// were; the session's review keeps them.
    Committed(Vec<atlas_api::Committed>),
    /// A library's C searched (ATL-59.12): nothing of the project changes; the session keeps the
    /// matches and the C read for them.
    Found(Box<Found>),
}

/// What a Find over a library made (ATL-59.12): its matches, the revision it searched, and the C
/// it read that the session had not, with what decomp was told then.
pub(crate) struct Found {
    pub found: atlas_api::LibraryFound,
    pub at: atlas_api::Revision,
    pub key: crate::code::ReadKey,
    pub read: BTreeMap<u64, Arc<crate::code::Pseudo>>,
}

/// ATL-59.12: `job`, a Find over a library, started on a thread of its own: every function of
/// `apart`'s image (`ids` names each, by its start) read by its own decomp where the session had
/// not read it, its C made as the code view's ([`crate::api::code::function_c`]) and searched
/// as the code view's Find searches ([`atlas_api::LibraryFound::lines_of`]). A cancel is seen
/// between two functions. It runs beside any job but another Find. `unshown` are the functions the
/// code view cannot show, listed as not searched with why.
pub(crate) fn start_find(
    jobs: &mut Jobs,
    job: &Job,
    at: atlas_api::Revision,
    apart: crate::code::Apart,
    ids: Vec<(u64, atlas_api::FunctionId)>,
    unshown: Vec<(atlas_api::FunctionId, String)>,
) -> Result<Started, Refusal> {
    let Job::Find { library, text } = job.clone() else {
        return Err(refused(None, "not a find"));
    };
    if text.trim().is_empty() {
        return Err(refused(Some("text"), "what to find"));
    }
    if let Some(running) = jobs.running_find() {
        return Err(refused(
            None,
            format!("{}: one search at a time", running.words()),
        ));
    }
    let total = ids.len();
    let body: Body = Box::new(move |shared, _io| {
        let key = apart.key.clone();
        let mut reader = apart.open()?;
        let mut found = atlas_api::LibraryFound {
            ask: atlas_api::FindAsk {
                library: library.clone(),
                text: text.clone(),
            },
            functions: Vec::new(),
            searched: 0,
            unread: unshown,
        };
        let mut read = BTreeMap::new();
        for (k, (address, id)) in ids.iter().enumerate() {
            if shared.cancelled() {
                return Err("cancelled".into());
            }
            let c = reader.c(*address).and_then(|(p, new)| {
                if new {
                    read.insert(*address, p.clone());
                }
                crate::api::code::function_c(id, &p)
            });
            match c {
                Ok(c) => {
                    found.searched += 1;
                    let lines = atlas_api::LibraryFound::lines_of(&c, &text);
                    if !lines.is_empty() {
                        shared.line(format!("{}: {} line(s)", c.name, lines.len()));
                        found.functions.push(atlas_api::FoundIn {
                            function: id.clone(),
                            name: c.name.clone(),
                            lines,
                        });
                    }
                }
                Err(why) => found.unread.push((id.clone(), why)),
            }
            shared.counted(k + 1, total);
        }
        let message = format!(
            "{} match(es) of {text:?} in {} of the {} function(s) of {library} read",
            found.count(),
            found.functions.len(),
            found.searched
        );
        Ok((
            Staged::Found(Box::new(Found {
                found,
                at,
                key,
                read,
            })),
            message,
        ))
    });
    Ok(jobs.spawn(job.clone(), Some(total as u32), None, Vec::new(), body))
}

/// One job, as its thread and its watch share it.
pub(crate) struct Shared {
    progress: Mutex<JobProgress>,
    cancelled: AtomicBool,
    staged: Mutex<Option<Staged>>,
    /// The pull request a review running has listed, open to the session before the checks end
    /// (atl-107.65).
    listed: Mutex<Option<Arc<Review>>>,
    /// Where it writes, if anywhere: removed when it ends unapplied and when it is finished.
    staging: Option<PathBuf>,
}

impl Shared {
    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    fn line(&self, line: String) {
        let mut p = lock(&self.progress);
        if line.starts_with("measure: ") {
            p.done = (p.done + 1).min(p.total.unwrap_or(u32::MAX));
        }
        p.lines.push(line);
    }

    fn counted(&self, done: usize, total: usize) {
        let mut p = lock(&self.progress);
        p.done = done as u32;
        p.total = Some(total as u32);
    }

    /// The thread's end: what it made kept for finishing, or its staging removed.
    fn end(&self, got: Result<(Staged, String), String>) {
        let listed = lock(&self.listed).take();
        // A review open while its job failed has no verdict, however the job ended.
        if let (Some(review), Err(why)) = (listed, &got) {
            review.0.stop(why);
        }
        let mut p = lock(&self.progress);
        if p.state == JobState::Cancelled {
            self.discard();
            return;
        }
        p.state = match got {
            Ok((staged, message)) => {
                *lock(&self.staged) = Some(staged);
                if let Some(total) = p.total {
                    p.done = total;
                }
                JobState::Succeeded { message }
            }
            Err(why) => {
                self.discard();
                JobState::Failed { why }
            }
        };
    }

    fn discard(&self) {
        if let Some(dir) = &self.staging {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

struct Watch(Arc<Shared>);

impl JobWatch for Watch {
    fn progress(&self) -> JobProgress {
        lock(&self.0.progress).clone()
    }

    /// Running, or ended with a result not yet taken: cancelled, and the result discarded (the
    /// contract: what it made is never applied, even when it ended before the cancel). A result
    /// already taken, or a failure, stays what it was.
    fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
        // Said at once where the review is open: the check running now ends unseen.
        if let Some(review) = &*lock(&self.0.listed) {
            review.0.stop("cancelled");
        }
        let mut p = lock(&self.0.progress);
        match p.state {
            // The thread sees the state when it ends and discards what it made (Shared::end).
            JobState::Running => p.state = JobState::Cancelled,
            JobState::Succeeded { .. } => {
                if lock(&self.0.staged).take().is_some() {
                    p.state = JobState::Cancelled;
                    self.0.discard();
                }
            }
            JobState::Failed { .. } | JobState::Cancelled => {}
        }
    }

    fn listed(&self) -> bool {
        lock(&self.0.listed).is_some()
    }
}

/// A job's lines, one by one, with the paths of the host shown as the project names them.
struct Lines {
    shared: Arc<Shared>,
    shown: Arc<Vec<(String, String)>>,
    buf: Vec<u8>,
}

impl Lines {
    fn push(&mut self, raw: &[u8]) {
        let mut line = String::from_utf8_lossy(raw).trim_end().to_string();
        for (from, to) in self.shown.iter() {
            line = line.replace(from.as_str(), to);
        }
        self.shared.line(line);
    }

    fn rest(&mut self) {
        if !self.buf.is_empty() {
            let rest = std::mem::take(&mut self.buf);
            self.push(&rest);
        }
    }
}

impl std::io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(bytes);
        while let Some(i) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            self.push(&line);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Where a job runs: the project, the store, the home, the sweep cache; each absolute.
pub(crate) struct Place {
    pub root: PathBuf,
    pub store: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub sweep: Option<PathBuf>,
}

impl Place {
    pub fn new(
        root: &Path,
        store: Option<&Path>,
        home: Option<&Path>,
        sweep: Option<&Path>,
    ) -> Place {
        let abs = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        Place {
            root: abs(root),
            store: store.map(abs),
            home: home.map(Path::to_path_buf),
            sweep: sweep.map(Path::to_path_buf),
        }
    }

    fn store(&self) -> Result<Store, Refusal> {
        let root = self.store.as_ref().ok_or_else(|| {
            refused(
                None,
                "no store is configured: point the project at one (decision-32)",
            )
        })?;
        Store::open(root).map_err(|e| refused(None, e.to_string()))
    }

    /// The project over its store, as `measure --library` and `--all` read it.
    pub fn context(&self) -> Result<Context, String> {
        let store = self
            .store
            .as_ref()
            .ok_or("no store is configured: point the project at one (decision-32)")?;
        let locator = Locator {
            home: self.home.clone(),
            store_var: Some(store.clone().into_os_string()),
        };
        let cache = Cache::at(self.home.as_deref().unwrap_or(Path::new("")));
        Context::open(&self.root, &locator, cache, self.sweep.clone())
    }

    /// The host's paths a job's lines name, as the project shows them.
    pub(crate) fn shown(&self, staging: &Path) -> Vec<(String, String)> {
        let mut out = vec![
            (format!("{}/", staging.display()), String::new()),
            (format!("{}/", self.root.display()), String::new()),
        ];
        if let Some(s) = &self.store {
            out.push((s.display().to_string(), "<store>".into()));
        }
        if let Some(h) = self.home.as_ref().filter(|h| !h.as_os_str().is_empty()) {
            out.push((h.display().to_string(), "~".into()));
        }
        out
    }
}

/// What a job's thread runs: its lines through the `Io`, its end what finishing applies.
type Body = Box<dyn FnOnce(&Shared, &mut Io<'_>) -> Result<(Staged, String), String> + Send>;

/// What a job that panicked failed with.
fn failure(panic: &(dyn std::any::Any + Send)) -> String {
    let said = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied());
    match said {
        Some(said) => format!("orbatlas's own error: {said}"),
        None => "orbatlas's own error".into(),
    }
}

/// The jobs of a project open.
#[derive(Default)]
pub(crate) struct Jobs {
    next: u64,
    jobs: BTreeMap<u64, Arc<Shared>>,
}

/// The project closed: a review's work ends with it (atl-107.65), since it writes nothing the
/// project reads.
impl Drop for Jobs {
    fn drop(&mut self) {
        for shared in self.jobs.values() {
            let review = matches!(
                lock(&shared.progress).job,
                Job::Review { .. } | Job::ReviewChanges
            );
            if review {
                Watch(Arc::clone(shared)).cancel();
            }
        }
    }
}

impl Jobs {
    /// The review job `id` has listed while it runs.
    pub fn listed(&self, id: JobId) -> Result<Arc<Review>, Refusal> {
        self.jobs
            .get(&id.0)
            .and_then(|s| lock(&s.listed).clone())
            .ok_or_else(|| refused(None, "this job has no pull request listed and running"))
    }

    /// A pull request still being checked, stopped for another to be reviewed (atl-107.65).
    fn stop_listed(&self) {
        for shared in self.jobs.values() {
            let watch = Watch(Arc::clone(shared));
            if watch.listed() {
                watch.cancel();
            }
        }
    }

    /// The job running now, if one is: one runs at a time, a Find beside it (ATL-59.12), which
    /// writes nothing.
    pub fn running(&self) -> Option<Job> {
        self.jobs.values().find_map(|s| {
            let p = lock(&s.progress);
            (p.state == JobState::Running && !matches!(p.job, Job::Find { .. }))
                .then(|| p.job.clone())
        })
    }

    /// The Find running now, if one is.
    pub fn running_find(&self) -> Option<Job> {
        self.jobs.values().find_map(|s| {
            let p = lock(&s.progress);
            (p.state == JobState::Running && matches!(p.job, Job::Find { .. }))
                .then(|| p.job.clone())
        })
    }

    /// `job` started on a thread of its own, writing under `staging` (when it writes beside the
    /// data), `total` files where that is known.
    fn spawn(
        &mut self,
        job: Job,
        total: Option<u32>,
        staging: Option<PathBuf>,
        shown: Vec<(String, String)>,
        body: Body,
    ) -> Started {
        self.next += 1;
        let id = self.next;
        let shared = Arc::new(Shared {
            progress: Mutex::new(JobProgress {
                job,
                lines: Vec::new(),
                done: 0,
                total,
                state: JobState::Running,
            }),
            cancelled: AtomicBool::new(false),
            staged: Mutex::new(None),
            listed: Mutex::new(None),
            staging,
        });
        let worker = shared.clone();
        let shown = Arc::new(shown);
        let spawned = std::thread::Builder::new()
            .name(format!("atlas-job-{id}"))
            .spawn(move || {
                let line = |s: &Arc<Shared>| Lines {
                    shared: s.clone(),
                    shown: shown.clone(),
                    buf: Vec::new(),
                };
                let (mut out, mut err) = (line(&worker), line(&worker));
                let mut io = Io {
                    out: &mut out,
                    err: &mut err,
                };
                let body = AssertUnwindSafe(|| body(&worker, &mut io));
                let got = catch_unwind(body).unwrap_or_else(|panic| Err(failure(&*panic)));
                err.rest();
                out.rest();
                worker.end(got);
            });
        if let Err(e) = spawned {
            shared.end(Err(format!("the job's thread did not start: {e}")));
        }
        self.jobs.insert(id, shared.clone());
        Started {
            id: JobId(id),
            watch: Arc::new(Watch(shared)),
        }
    }

    /// Job `id`, ended, taken off the list: what it made where it succeeded, else why nothing
    /// changed. One still running stays. Firmware notes are saved before taking the result, so a
    /// failed save can be retried in this session; closing the app loses the pending result.
    pub fn take(&mut self, id: JobId) -> Result<(Staged, String, Option<PathBuf>), Refusal> {
        let shared = self
            .jobs
            .get(&id.0)
            .cloned()
            .ok_or_else(|| Refusal::NotFound {
                why: format!("no job {} was started", id.0),
            })?;
        let state = lock(&shared.progress).state.clone();
        let words = lock(&shared.progress).job.words();
        match state {
            JobState::Running => Err(refused(None, format!("{words}: still running"))),
            JobState::Succeeded { message } => {
                let mut pending = lock(&shared.staged);
                if let Some(staged @ Staged::Firmware { .. }) = pending.as_ref() {
                    apply(staged, None).map_err(|e| {
                        refused(
                            None,
                            format!("{message}: notes not saved ({e}); retry finishing the job"),
                        )
                    })?;
                }
                let staged = pending.take();
                self.jobs.remove(&id.0);
                match staged {
                    Some(s) => Ok((s, message, shared.staging.clone())),
                    None => Err(refused(None, format!("{words}: finished already"))),
                }
            }
            JobState::Failed { why } => {
                self.jobs.remove(&id.0);
                shared.discard();
                Err(refused(None, format!("{words} failed: {why}")))
            }
            JobState::Cancelled => {
                self.jobs.remove(&id.0);
                shared.discard();
                Err(refused(
                    None,
                    format!("{words}: cancelled, and nothing of it is kept"),
                ))
            }
        }
    }

    /// Whether job `id` measures: finishing it reads measured/ again.
    pub fn measuring(&self, id: JobId) -> bool {
        self.jobs
            .get(&id.0)
            .is_some_and(|s| matches!(lock(&s.progress).job, Job::Measure { .. } | Job::Regenerate))
    }
}

/// `job` checked against the project and the store, and started, or refused naming the field of
/// its form. `unsaved`: the session has edits that are not saved, which a measuring job would
/// lose when the session reads measured/ again.
pub(crate) fn start(
    jobs: &mut Jobs,
    job: &Job,
    place: &Place,
    unsaved: bool,
    platform: &str,
) -> Result<Started, Refusal> {
    let shown = place.shown(Path::new("/nonexistent"));
    started(jobs, job, place, unsaved, platform).map_err(|r| match r {
        Refusal::Refused { field, mut why } => {
            for (from, to) in &shown {
                why = why.replace(from.as_str(), to);
            }
            Refusal::Refused { field, why }
        }
        other => other,
    })
}

fn started(
    jobs: &mut Jobs,
    job: &Job,
    place: &Place,
    unsaved: bool,
    session_platform: &str,
) -> Result<Started, Refusal> {
    if let Some(running) = jobs.running() {
        return Err(refused(
            None,
            format!("{}: one job at a time", running.words()),
        ));
    }
    let n = jobs.next + 1;
    let staging = place
        .root
        .join(format!("{STAGING}-{}-{n}", std::process::id()));
    let shown = place.shown(&staging);
    let measuring = matches!(job, Job::Measure { .. } | Job::Regenerate);
    if measuring && unsaved {
        return Err(refused(
            None,
            "the session has unsaved edits: save or discard them first, since measuring reads \
             measured/ again",
        ));
    }
    let (body, total, staging): (Body, Option<u32>, Option<PathBuf>) = match job.clone() {
        Job::AddFirmware {
            dump,
            platform,
            firmware,
        } => {
            let dump = typed(place, &dump);
            let store = place.store()?;
            if dump.trim().is_empty() {
                return Err(refused(Some("dump"), "the directory of the dump"));
            }
            if !Path::new(&dump).join("system").is_dir() {
                return Err(refused(
                    Some("dump"),
                    format!("{dump}: no system/ directory; the dump is laid out as on the console"),
                ));
            }
            if !atlas_shared::platforms::PLATFORMS.contains(&platform.as_str()) {
                return Err(refused(
                    Some("platform"),
                    format!(
                        "{platform:?} is not a platform: {}",
                        atlas_shared::platforms::PLATFORMS.join(" or ")
                    ),
                ));
            }
            let group = format!("{platform}/firmware/{firmware}");
            if !atlas_project::store::is_group(&group) {
                return Err(refused(
                    Some("firmware"),
                    format!("{firmware:?} is not a firmware version: digits.digits, e.g. 11.00"),
                ));
            }
            if store.firmware(&platform, &firmware).exists() {
                return Err(refused(
                    Some("firmware"),
                    format!("{group} is in the store already"),
                ));
            }
            let root = place.root.clone();
            let body: Body = Box::new(move |shared, io| {
                let watch = |i: usize, n: usize| {
                    shared.counted(i, n);
                    !shared.cancelled()
                };
                let added = store
                    .add_firmware_watched(
                        Path::new(&dump),
                        &platform,
                        &firmware,
                        &super::store::read_dump,
                        &watch,
                    )
                    .map_err(|e| e.to_string())?;
                super::store::report(&added, io);
                Ok((
                    Staged::Firmware {
                        root,
                        group: group.clone(),
                        notes: added.notes,
                    },
                    format!("{group}: {} file(s) added to the store", added.copied.len()),
                ))
            });
            (body, None, None)
        }
        Job::AddTitle { dir, id } => {
            let dir = typed(place, &dir);
            let store = place.store()?;
            if dir.trim().is_empty() || !Path::new(&dir).is_dir() {
                return Err(refused(
                    Some("dir"),
                    format!("{dir:?} is not a directory: the title's, or Sony's applications'"),
                ));
            }
            let given = match id.as_deref().filter(|i| !i.trim().is_empty()) {
                Some(i) => Some(
                    atlas_project::store::given_id(i.trim())
                        .map_err(|e| refused(Some("id"), e.to_string()))?,
                ),
                None => None,
            };
            let param = atlas_project::store::title_id(Path::new(&dir))
                .map_err(|e| refused(Some("dir"), e.to_string()))?;
            if given.is_none() && param.is_none() {
                return Err(refused(
                    Some("id"),
                    format!(
                        "{dir}: no {} or {}, so no title id; give the corpus an id",
                        atlas_project::store::PARAM_SFO,
                        atlas_project::store::PARAM_JSON
                    ),
                ));
            }
            if let Some(g) = &given {
                let platform = if g.starts_with("ppsa-") { "ps5" } else { "ps4" };
                if store.callers(platform, g).exists() {
                    return Err(refused(
                        Some("id"),
                        format!("{platform}/callers/{g} is in the store already"),
                    ));
                }
            }
            let body: Body = Box::new(move |shared, io| {
                let watch = |i: usize, n: usize| {
                    shared.counted(i, n);
                    !shared.cancelled()
                };
                let added = store
                    .add_callers_watched(
                        Path::new(&dir),
                        given.as_deref(),
                        None,
                        &super::store::read_title,
                        &watch,
                    )
                    .map_err(|e| e.to_string())?;
                super::store::report(&added, io);
                let group = added
                    .dest
                    .strip_prefix(&store.root)
                    .map_or_else(|_| added.dest.clone(), Path::to_path_buf);
                Ok((
                    Staged::Store,
                    format!(
                        "{}: {} file(s) added to the store",
                        group.display(),
                        added.copied.len()
                    ),
                ))
            });
            (body, None, None)
        }
        Job::Measure {
            library,
            firmware,
            platform,
        } => {
            if library.trim().is_empty() {
                return Err(refused(Some("library"), "the library to measure"));
            }
            let mut ctx = place.context().map_err(|e| refused(None, e))?;
            let platform = platform
                .filter(|p| !p.trim().is_empty())
                .unwrap_or_else(|| session_platform.to_string());
            let reference = ctx
                .reference(&platform)
                .map_err(|e| refused(Some("platform"), e))?;
            let firmware = firmware
                .filter(|f| !f.trim().is_empty())
                .unwrap_or_else(|| reference.clone());
            ctx.libraries_on(&platform, &firmware)
                .map_err(|e| refused(Some("firmware"), e))?;
            let found = ctx
                .find(&platform, &library, &firmware)
                .map_err(|e| refused(Some("library"), e))?;
            let rel = in_project::rel_of(&platform, &library, &firmware, &reference);
            let to = ctx.measured().join(&rel);
            let from = staging.join("measured").join(&rel);
            let body: Body = Box::new(move |_, io| {
                if let Some(dir) = from.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                }
                match in_project::measure_found(found, &from, false, io) {
                    0 => Ok((
                        Staged::File { from, to },
                        format!("measured/{rel}/ written"),
                    )),
                    _ => Err(format!(
                        "{library} was not measured: measured/ is as it was"
                    )),
                }
            });
            (body, None, Some(staging.clone()))
        }
        Job::Review { .. } | Job::ReviewChanges | Job::Commit { .. } => {
            return Err(refused(
                None,
                "a review is started by the project's session, with its inputs",
            ))
        }
        Job::Find { .. } => {
            return Err(refused(
                None,
                "a find is started by the project's session, over its C",
            ))
        }
        Job::Regenerate => {
            let mut ctx = place.context().map_err(|e| refused(None, e))?;
            let total = in_project::regenerated(&ctx) as u32;
            let measured = ctx.measured();
            let made = staging.join("measured");
            let root = place.root.clone();
            let body: Body = Box::new(move |shared, io| {
                regenerate_into(
                    &mut ctx,
                    made,
                    measured,
                    root,
                    total,
                    &|| shared.cancelled(),
                    io,
                )
            });
            (body, Some(total), Some(staging.clone()))
        }
    };
    Ok(jobs.spawn(job.clone(), total, staging, shown, body))
}

/// ATL-51: the review `ask` started on a thread of its own, one job at a time as every job is.
/// Nothing of the project is written: what it makes is kept for finishing.
pub(crate) fn start_review(
    jobs: &mut Jobs,
    job: &Job,
    ask: crate::commands::review::Ask,
) -> Result<Started, Refusal> {
    if let crate::commands::review::Of::Pull(pr) = &ask.of {
        if let Err(e) = crate::commands::review::git::from(pr) {
            return Err(refused(Some("pr"), e));
        }
    }
    jobs.stop_listed();
    if let Some(running) = jobs.running() {
        return Err(refused(
            None,
            format!("{}: one job at a time", running.words()),
        ));
    }
    let shown = ask.place.shown(Path::new("/nonexistent"));
    let total = crate::commands::review::STEPS;
    let body: Body = Box::new(move |shared, io| {
        let mut line = |l: String| io.err(&l);
        let step = |n: u32| shared.counted(n as usize, total as usize);
        let listed = |review: &Arc<Review>| *lock(&shared.listed) = Some(Arc::clone(review));
        let cancelled = || shared.cancelled();
        let review = crate::commands::review::run(&ask, &mut line, &step, &cancelled, &listed)?;
        let message = review.0.with(|r| {
            if r.mine.is_some() {
                format!("what you changed reviewed: {}", r.verdict.words())
            } else {
                format!("the pull request {} reviewed: {}", r.pr, r.verdict.words())
            }
        });
        Ok((Staged::Review(review), message))
    });
    Ok(jobs.spawn(job.clone(), Some(total), None, shown, body))
}

/// ATL-72: commits from the working tree's review started on a thread of their own, one job at a
/// time: each `(message, files)` committed by git in `root` as the person, the first on `on`, the
/// HEAD the review was made on. `env` is what git is given beside (a test's HOME and dates).
pub(crate) fn start_commit(
    jobs: &mut Jobs,
    job: &Job,
    root: PathBuf,
    env: Vec<(String, String)>,
    on: String,
    commits: Vec<(String, Vec<String>)>,
) -> Result<Started, Refusal> {
    if let Some(running) = jobs.running() {
        return Err(refused(
            None,
            format!("{}: one job at a time", running.words()),
        ));
    }
    let total = commits.len() as u32;
    let shown = vec![(format!("{}/", root.display()), String::new())];
    let body: Body = Box::new(move |shared, io| {
        let mut line = |l: String| io.err(&l);
        let made = crate::commands::review::commit::commit(&root, &env, &on, &commits, &mut line)?;
        shared.counted(made.len(), total as usize);
        let message = match made.as_slice() {
            [one] => format!(
                "committed {}: {}",
                crate::commands::review::git::short(&one.commit),
                one.subject
            ),
            many => format!("{} commits made", many.len()),
        };
        Ok((Staged::Committed(made), message))
    });
    Ok(jobs.spawn(job.clone(), Some(total), None, shown, body))
}

/// The Regenerate job's run: measured/ regenerated into `made` (`measure --all`, README.md
/// linked), staged to be swapped for `measured` with the digest recorded in `root`'s orbatlas.toml
/// by [`apply`]. `total` is how many files it was to write.
fn regenerate_into(
    ctx: &mut Context,
    made: PathBuf,
    measured: PathBuf,
    root: PathBuf,
    total: u32,
    cancelled: &dyn Fn() -> bool,
    io: &mut Io<'_>,
) -> Result<(Staged, String), String> {
    std::fs::create_dir_all(&made).map_err(|e| format!("{}: {e}", made.display()))?;
    match in_project::all_into(ctx, &made, &measured, false, cancelled, io) {
        Ran::Done(0) => {
            let readme = measured.join("README.md");
            if readme.is_file() {
                std::fs::hard_link(&readme, made.join("README.md"))
                    .map_err(|e| format!("{}: {e}", readme.display()))?;
            }
            Ok((
                Staged::Measured {
                    made,
                    measured,
                    root,
                },
                format!(
                    "measured/ regenerated: {total} file(s), made with measuring digest {}",
                    atlas_measure::ingest::MEASURING_DIGEST
                ),
            ))
        }
        Ran::Done(_) => {
            Err("the run failed: measured/ and orbatlas.toml are kept as they were".into())
        }
        Ran::Cancelled => Err("cancelled".into()),
    }
}

/// atlas-cli's `measure --all` into the project's own measured/ (ATL-9.3): the desktop's
/// Regenerate run in the foreground, so measured/ is swapped only when every file was made, and
/// this orbatlas's measuring digest is recorded in orbatlas.toml as Regenerate records it. 0
/// regenerated, 1 failed (measured/ and orbatlas.toml as they were).
pub fn regenerate(ctx: &mut Context, io: &mut Io<'_>) -> i32 {
    let root = ctx.project.root.clone();
    let staging = root.join(format!("{STAGING}-{}-cli", std::process::id()));
    let total = in_project::regenerated(ctx) as u32;
    let measured = ctx.measured();
    let made = staging.join("measured");
    let done = regenerate_into(ctx, made, measured, root, total, &|| false, io)
        .and_then(|(staged, message)| apply(&staged, Some(&staging)).map(|()| message));
    let _ = std::fs::remove_dir_all(&staging);
    match done {
        Ok(message) => {
            io.out(&message);
            0
        }
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}

/// What a job that succeeded made, applied: a measured file moved into place, or measured/ swapped
/// for the one regenerated and this orbatlas's measuring digest recorded in orbatlas.toml (both
/// put back as they were where either step fails). Its staging is removed.
pub(crate) fn apply(staged: &Staged, staging: Option<&Path>) -> Result<(), String> {
    let done = match staged {
        Staged::Store => Ok(()),
        Staged::Firmware { root, group, notes } => {
            let mut project = Project::open(root).map_err(|e| e.to_string())?;
            if notes.is_empty() {
                project.file.store.notes.remove(group);
            } else {
                project
                    .file
                    .store
                    .notes
                    .insert(group.clone(), notes.clone());
            }
            project.save().map_err(|e| e.to_string())
        }
        Staged::File { from, to } => moved(from, to),
        Staged::Measured {
            made,
            measured,
            root,
        } => swap(made, measured, root),
        Staged::Review(_) | Staged::Found(_) | Staged::Committed(_) => Ok(()),
    };
    if let Some(dir) = staging {
        let _ = std::fs::remove_dir_all(dir);
    }
    done
}

/// `from`, a file or a library's directory of files, moved to `to`: a directory's files each into
/// `to`, which is made where it is not there, so a file of it the measurement no longer writes is
/// the one thing left.
fn moved(from: &Path, to: &Path) -> Result<(), String> {
    let at = |e: std::io::Error| format!("{} to {}: {e}", from.display(), to.display());
    if from.is_dir() {
        std::fs::create_dir_all(to).map_err(at)?;
        for entry in std::fs::read_dir(from).map_err(at)? {
            let entry = entry.map_err(at)?;
            moved(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    to.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::rename(from, to))
        .map_err(at)
}

/// measured/ swapped for `made`, and the digest recorded; on any failure both are as they were.
fn swap(made: &Path, measured: &Path, root: &Path) -> Result<(), String> {
    let old = made.with_file_name("measured-old");
    let io = |what: &Path| {
        let what = what.display().to_string();
        move |e: std::io::Error| format!("{what}: {e}")
    };
    std::fs::rename(measured, &old).map_err(io(measured))?;
    if let Err(e) = std::fs::rename(made, measured) {
        let _ = std::fs::rename(&old, measured);
        return Err(format!("{}: {e}", made.display()));
    }
    if let Err(e) = record_digest(root) {
        let _ = std::fs::rename(measured, made);
        let _ = std::fs::rename(&old, measured);
        return Err(e);
    }
    std::fs::remove_dir_all(&old).map_err(io(&old))
}

/// This orbatlas's measuring digest recorded in the orbatlas.toml of the project at `root`.
pub(crate) fn record_digest(root: &Path) -> Result<(), String> {
    let mut project = Project::open(root).map_err(|e| e.to_string())?;
    let digest = super::project::running().measuring_digest;
    if project.file.orbatlas.measuring_digest == digest {
        return Ok(());
    }
    project.file.orbatlas.measuring_digest = digest;
    project.save().map_err(|e| e.to_string())
}

/// A directory typed in a job's dialog, `~` read as the home and a relative one below the project.
fn typed(place: &Place, dir: &str) -> String {
    if dir.trim().is_empty() {
        return String::new();
    }
    atlas_project::locate::typed_path(dir, place.home.as_deref(), &place.root)
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A job whose body waits for the test, writing `staging` first: what a cancel does to it is
    /// seen without a race.
    fn held(staging: &Path) -> (Jobs, Started, std::sync::mpsc::Sender<()>) {
        let mut jobs = Jobs::default();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        std::fs::create_dir_all(staging).expect("mkdir");
        let dir = staging.to_path_buf();
        let body: Body = Box::new(move |_, io| {
            io.err("measure: measured/libSceTiny.json");
            let _ = rx.recv();
            Ok((
                Staged::File {
                    from: dir.join("a"),
                    to: dir.join("b"),
                },
                "made".into(),
            ))
        });
        let started = jobs.spawn(
            Job::Regenerate,
            Some(1),
            Some(staging.to_path_buf()),
            vec![],
            body,
        );
        (jobs, started, tx)
    }

    fn ended(started: &Started) -> JobProgress {
        let since = std::time::Instant::now();
        loop {
            let p = started.watch.progress();
            if p.state.ended() || since.elapsed().as_secs() > 30 {
                return p;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_cancelled_job_is_cancelled_at_once_and_what_it_made_is_never_kept() {
        let staging = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let (mut jobs, started, tx) = held(&staging);
        assert_eq!(started.watch.progress().state, JobState::Running);
        started.watch.cancel();
        assert_eq!(started.watch.progress().state, JobState::Cancelled);
        assert!(jobs.running().is_none(), "a cancelled job still runs");
        tx.send(()).expect("the body waits");
        // The body ends as it would have, and its end is not kept: its staging goes.
        let since = std::time::Instant::now();
        while staging.exists() && since.elapsed().as_secs() < 30 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!staging.exists(), "a cancelled job's staging is kept");
        assert_eq!(ended(&started).state, JobState::Cancelled);
        let refused = jobs.take(started.id).err().expect("refused");
        assert!(refused.to_string().contains("cancelled"), "{refused}");

        // Control: the same job not cancelled succeeds, its line counted, and what it made is kept
        // for finishing.
        let staging = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let (mut jobs, started, tx) = held(&staging);
        tx.send(()).expect("the body waits");
        let p = ended(&started);
        assert_eq!(
            p.state,
            JobState::Succeeded {
                message: "made".into()
            }
        );
        assert_eq!((p.done, p.total), (1, Some(1)));
        assert!(staging.exists());
        let (staged, message, at) = jobs.take(started.id).expect("finished");
        assert!(matches!(staged, Staged::File { .. }));
        assert_eq!(
            (message.as_str(), at.as_deref()),
            ("made", Some(staging.as_path()))
        );
        std::fs::remove_dir_all(&staging).ok();
    }

    #[test]
    fn a_job_s_lines_name_the_project_s_paths_as_it_shows_them() {
        let place = Place {
            root: PathBuf::from("/p/repo"),
            store: Some(PathBuf::from("/p/store")),
            home: Some(PathBuf::from("/home/u")),
            sweep: None,
        };
        let shown = place.shown(Path::new("/p/repo/.orbatlas-job-1-1"));
        let shared = Arc::new(Shared {
            progress: Mutex::new(JobProgress {
                job: Job::Regenerate,
                lines: vec![],
                done: 0,
                total: None,
                state: JobState::Running,
            }),
            cancelled: AtomicBool::new(false),
            listed: Mutex::new(None),
            staged: Mutex::new(None),
            staging: None,
        });
        let mut lines = Lines {
            shared: shared.clone(),
            shown: Arc::new(shown),
            buf: Vec::new(),
        };
        use std::io::Write;
        write!(
            lines,
            "measure: /p/repo/.orbatlas-job-1-1/measured/a.json\n/p/repo/measured/b.json: x \
             (the store is /p/store)\n/home/u/.cache"
        )
        .expect("written");
        lines.rest();
        let got = lock(&shared.progress).lines.clone();
        assert_eq!(
            got,
            vec![
                "measure: measured/a.json",
                "measured/b.json: x (the store is <store>)",
                "~/.cache"
            ]
        );
        // Control: a path of neither is shown as it is.
        lines.push(b"/elsewhere/c.json");
        assert_eq!(
            lock(&shared.progress).lines.last().map(String::as_str),
            Some("/elsewhere/c.json")
        );
    }
}
