// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-107.5: one model's batch in its own orbdata worktree. The describe loop opens an App
//! there, applies accepted edits through Atlas, and calls `accepted` before editing the next
//! function. This coordinator saves, reviews and uses ATL-72's Commit gate; it grants no editing
//! authority and never marks anything ready. Keep the handle for PR retries and returned work.

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use atlas_external::program::Program;

use atlas_api::{
    Atlas, Command as EditCommand, Committed, Edit, FunctionId, Job, StartJob, Started,
};
use serde::{Deserialize, Serialize};

use crate::api::App;

mod annotations;
mod model_run;
pub(crate) mod transaction;

pub(crate) use model_run::field as model_commit_field;
pub(crate) use model_run::read as read_model_run;
pub use model_run::trailer as model_run_trailer;
pub use transaction::{prepare as prepare_worktree, WorktreeRefusal};

/// The describe loop's configuration. A missing limit is 50; zero is refused on deserialisation.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Config {
    pub model: String,
    pub author_email: String,
    pub branch: String,
    pub base: String,
    pub library: String,
    #[serde(default = "default_limit")]
    pub functions_per_batch: NonZeroUsize,
}

fn default_limit() -> NonZeroUsize {
    NonZeroUsize::new(50).expect("50 is nonzero")
}

/// A PR request, always for the batch's branch in its orbdata worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequest {
    pub worktree: PathBuf,
    pub head: String,
    pub base: String,
    pub title: String,
    pub body: String,
}

/// Publication is separate from PR creation so callers can inject their remote transport.
pub trait Publisher {
    fn publish(&mut self, worktree: &Path, branch: &str) -> Result<(), String>;
}

/// Publish the batch's current commit to an explicitly configured remote, without forcing.
pub struct GitPublisher {
    pub remote: String,
}

impl Publisher for GitPublisher {
    fn publish(&mut self, worktree: &Path, branch: &str) -> Result<(), String> {
        git(
            worktree,
            &[
                "push",
                "--",
                &self.remote,
                &format!("HEAD:refs/heads/{branch}"),
            ],
        )?;
        Ok(())
    }
}

/// The PR service boundary: tests record requests here and never call GitHub.
pub trait PullRequests {
    fn create(&mut self, request: &PullRequest) -> Result<String, String>;
    /// The open pull requests. `stop` is asked as [`PullRequests::base`] asks it.
    fn list(
        &mut self,
        _project: &Path,
        _stop: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        Err("pull request listing unavailable".into())
    }
    /// The branch pull request `pr` merges into, by its name alone. `stop` is asked while the
    /// service has not answered: true ends the wait, refused.
    fn base(
        &mut self,
        _project: &Path,
        _pr: &str,
        _stop: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        Err("the pull request service does not say".into())
    }
    /// Merge exactly this head; the service must refuse a head that moved.
    fn merge(&mut self, _project: &Path, _pr: &str, _head: &str) -> Result<String, String> {
        Err("pull request merging unavailable".into())
    }
}

/// Open a PR after the batch publishes its branch. `--head` explicitly selects the branch,
/// and stdin cannot prompt.
pub struct GhPullRequests;

impl PullRequests for GhPullRequests {
    fn create(&mut self, request: &PullRequest) -> Result<String, String> {
        let mut command = Command::new("gh");
        atlas_shared::git::without_git_env(&mut command, std::env::vars_os());
        let out = command
            .current_dir(&request.worktree)
            .args([
                "pr",
                "create",
                "--head",
                &request.head,
                "--base",
                &request.base,
                "--title",
                &request.title,
                "--body",
                &request.body,
            ])
            .stdin(Stdio::null())
            .answered()
            .map_err(|e| format!("gh pr create: {e}"))?;
        output(out, "gh pr create")
    }
    fn list(
        &mut self,
        project: &Path,
        stop: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        #[derive(Deserialize)]
        struct Head {
            sha: String,
            #[serde(rename = "ref")]
            name: String,
        }
        #[derive(Deserialize)]
        struct Listed {
            number: u64,
            title: String,
            head: Head,
            base: Base,
        }
        let (host, repository) = hosted(project, stop)?;
        let endpoint = format!("repos/{repository}/pulls?state=open&per_page=100");
        let listed = gh(
            project,
            &[
                "api",
                "--hostname",
                &host,
                "--paginate",
                "--slurp",
                &endpoint,
            ],
            stop,
        )?;
        let pages: Vec<Vec<Listed>> =
            serde_json::from_str(&listed).map_err(|e| format!("gh pull requests: {e}"))?;
        Ok(pages
            .into_iter()
            .flatten()
            .map(|p| atlas_api::PullRequestHead {
                pr: p.number.to_string(),
                title: p.title,
                head: p.head.sha,
                base: p.base.name,
                branch: p.head.name,
            })
            .collect())
    }

    fn base(
        &mut self,
        project: &Path,
        pr: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<String, String> {
        #[derive(Deserialize)]
        struct Asked {
            base: Base,
        }
        let (host, repository) = hosted(project, stop)?;
        let endpoint = format!("repos/{repository}/pulls/{pr}");
        let asked = gh(project, &["api", "--hostname", &host, &endpoint], stop)?;
        serde_json::from_str::<Asked>(&asked)
            .map(|p| p.base.name)
            .map_err(|e| format!("gh pull request {pr}: {e}"))
    }

    fn merge(&mut self, project: &Path, pr: &str, head: &str) -> Result<String, String> {
        let origin = git(project, &["remote", "get-url", "origin"])?;
        gh(
            project,
            &[
                "pr",
                "merge",
                "--repo",
                &origin,
                "--merge",
                "--match-head-commit",
                head,
                "--",
                pr,
            ],
            NEVER,
        )
        .map_err(|e| match e.strip_suffix(NO_ANSWER) {
            // Stopped here, not there: what the host did of it is not known.
            Some(_) => format!("{e}; it may have merged: refresh the pull requests"),
            None => e,
        })
    }
}

/// The branch a pull request merges into, as GitHub's API says it.
#[derive(Deserialize)]
struct Base {
    #[serde(rename = "ref")]
    name: String,
}

/// The host and the `owner/name` of the project's origin.
fn hosted(project: &Path, stop: &dyn Fn() -> bool) -> Result<(String, String), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Repository {
        name_with_owner: String,
        url: String,
    }
    let origin = git(project, &["remote", "get-url", "origin"])?;
    let repository = gh(
        project,
        &["repo", "view", &origin, "--json", "nameWithOwner,url"],
        stop,
    )?;
    let repository: Repository =
        serde_json::from_str(&repository).map_err(|e| format!("gh repo view: {e}"))?;
    let host = repository
        .url
        .strip_prefix("https://")
        .or_else(|| repository.url.strip_prefix("http://"))
        .and_then(|u| u.split('/').next())
        .ok_or("gh repo view returned no host")?;
    Ok((host.to_string(), repository.name_with_owner))
}

/// How long one asking of `gh` may take, and what its refusal then ends with.
const LIMIT: Duration = Duration::from_secs(60);
const NO_ANSWER: &str = "it did not answer in time and was stopped";

/// An asking that only the time ends.
const NEVER: &dyn Fn() -> bool = &|| false;

fn gh(project: &Path, args: &[&str], stop: &dyn Fn() -> bool) -> Result<String, String> {
    let mut command = Command::new("gh");
    atlas_shared::git::without_git_env(&mut command, std::env::vars_os());
    command.current_dir(project).args(args);
    let out = answered(&mut command, Limit::InAll(LIMIT), stop, "gh")?;
    output(out, "gh")
}

/// `child` asked to end, so git takes its lock files away, and killed where it does not.
fn end(child: &mut std::process::Child) {
    let asked = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .stderr(Stdio::null())
        .ended();
    let since = Instant::now();
    while asked.is_ok() && since.elapsed() < Duration::from_secs(1) {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// How long a program is waited for: in all, or from what it last wrote.
#[derive(Clone, Copy)]
pub(crate) enum Limit {
    InAll(Duration),
    Silent(Duration),
}

/// What `command` answers, ended after `limit` or once `stop` says so. Its output is read beside
/// it, and a program it started that keeps the output open is not waited for either.
pub(crate) fn answered(
    command: &mut Command,
    limit: Limit,
    stop: &dyn Fn() -> bool,
    said: &str,
) -> Result<std::process::Output, String> {
    type Last = std::sync::Arc<std::sync::Mutex<Instant>>;
    fn read(mut from: impl std::io::Read + Send + 'static, last: Last) -> Receiver<Vec<u8>> {
        let (to, all) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut bytes, mut part) = (Vec::new(), [0; 16 * 1024]);
            loop {
                match from.read(&mut part) {
                    Ok(0) => break,
                    Ok(n) => bytes.extend_from_slice(&part[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
                *last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
            }
            let _ = to.send(bytes);
        });
        all
    }
    let since = Instant::now();
    let failed = |e: std::io::Error| format!("{said}: {e}");
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .started()
        .map_err(failed)?;
    let last: Last = std::sync::Arc::new(std::sync::Mutex::new(since));
    let stdout = child.stdout.take().map(|out| read(out, last.clone()));
    let stderr = child.stderr.take().map(|err| read(err, last.clone()));
    let late = || match limit {
        Limit::InAll(limit) => since.elapsed() >= limit,
        Limit::Silent(limit) => last.lock().unwrap_or_else(|e| e.into_inner()).elapsed() >= limit,
    };
    let (mut status, mut read) = (None, [None, None]);
    loop {
        if status.is_none() {
            status = child.try_wait().map_err(failed)?;
        }
        for (bytes, from) in read.iter_mut().zip([&stdout, &stderr]) {
            if bytes.is_none() {
                *bytes = from.as_ref().and_then(|from| from.try_recv().ok());
            }
        }
        if let (Some(status), [Some(stdout), Some(stderr)]) = (status, &mut read) {
            return Ok(std::process::Output {
                status,
                stdout: std::mem::take(stdout),
                stderr: std::mem::take(stderr),
            });
        }
        let why = if stop() {
            "cancelled"
        } else if late() {
            NO_ANSWER
        } else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        end(&mut child);
        return Err(format!("{said}: {why}"));
    }
}

/// An in-process batch handle. A failed save, review or hook does not count a function. A
/// publication or PR failure keeps the commit; `open_pull_request` retries without a commit.
/// After completion, only corrections to functions already in this batch may be submitted.
pub struct Batch {
    worktree: PathBuf,
    config: Config,
    head: String,
    functions: Vec<FunctionId>,
    ended: bool,
    pull_request: Option<String>,
    published: Option<String>,
    excluded_files: Vec<PathBuf>,
}

impl Batch {
    /// Create a new branch and worktree from `config.base`. Existing branches/worktrees are
    /// refused by git; the source checkout and its branch are never changed.
    pub fn create(repo: &Path, worktree: &Path, config: Config) -> Result<Self, String> {
        Self::create_at(repo, worktree, config, None)
    }

    /// Pin a run to the committed reference it inspected. Refuse a moved base before
    /// creating anything; use the resolved commit even if the branch moves afterwards.
    pub fn create_at(
        repo: &Path,
        worktree: &Path,
        config: Config,
        expected_base: Option<&str>,
    ) -> Result<Self, String> {
        for (field, value) in [
            ("model", &config.model),
            ("author email", &config.author_email),
            ("library", &config.library),
        ] {
            if value.trim().is_empty() || value.contains(['\n', '\r', '\0', '<', '>']) {
                return Err(format!("invalid {field}"));
            }
        }
        if config.branch == "main" || config.branch == config.base {
            return Err("a model needs a new branch of its own".into());
        }
        for branch in [&config.branch, &config.base] {
            if branch.starts_with('-') {
                return Err("a branch cannot be an option".into());
            }
            git(repo, &["check-ref-format", &format!("refs/heads/{branch}")])?;
        }
        let base = git(
            repo,
            &[
                "rev-parse",
                "--verify",
                &format!("refs/heads/{}^{{commit}}", config.base),
            ],
        )?;
        if expected_base.is_some_and(|expected| expected != base) {
            return Err("the accepted reference moved; start a new describe run".into());
        }
        // Resolve relative paths before git's -C changes their interpretation.
        let worktree = if worktree.is_absolute() {
            worktree.to_path_buf()
        } else {
            std::env::current_dir()
                .map_err(|e| e.to_string())?
                .join(worktree)
        };
        let path = worktree.to_str().ok_or("worktree path is not UTF-8")?;
        git(
            repo,
            &["worktree", "add", "-b", &config.branch, "--", path, &base],
        )?;
        let worktree = worktree.canonicalize().map_err(|e| e.to_string())?;
        Ok(Self {
            worktree,
            config,
            head: base,
            functions: Vec::new(),
            ended: false,
            pull_request: None,
            published: None,
            excluded_files: Vec::new(),
        })
    }

    pub fn worktree(&self) -> &Path {
        &self.worktree
    }
    pub fn function_count(&self) -> usize {
        self.functions.len()
    }
    pub fn ended(&self) -> bool {
        self.ended
    }
    pub fn pull_request(&self) -> Option<&str> {
        self.pull_request.as_deref()
    }

    /// Save/regeneration changes restored to HEAD rather than included in the last function.
    pub fn excluded_files(&self) -> &[PathBuf] {
        &self.excluded_files
    }

    fn verify(&self) -> Result<(), String> {
        if git(&self.worktree, &["symbolic-ref", "HEAD"])?
            != format!("refs/heads/{}", self.config.branch)
        {
            return Err("the model's branch changed".into());
        }
        if git(&self.worktree, &["rev-parse", "HEAD"])? != self.head {
            return Err("the model's HEAD moved outside this batch".into());
        }
        Ok(())
    }

    /// Called once after accepted edits for one function, before the next function is edited.
    /// `library_end` comes from the describe loop's queue (not the model's response). Corrections
    /// use this same method and branch, add a commit, and do not count as another function.
    /// A failed save or commit restores this function's disk writes to HEAD. Reopen the App
    /// before retrying: its in-memory save state may still contain the failed function.
    pub fn accepted(
        &mut self,
        app: &mut App,
        function: &FunctionId,
        library_end: bool,
        publisher: &mut dyn Publisher,
        prs: &mut dyn PullRequests,
    ) -> Result<Committed, String> {
        self.accepted_with_run(app, function, library_end, None, publisher, prs)
    }

    /// The coordinator supplies compact ladder provenance, never the model's response.
    pub fn accepted_with_run(
        &mut self,
        app: &mut App,
        function: &FunctionId,
        library_end: bool,
        run: Option<&atlas_api::ModelRun>,
        publisher: &mut dyn Publisher,
        prs: &mut dyn PullRequests,
    ) -> Result<Committed, String> {
        let trailer = match run {
            Some(run) if run.model == self.config.model => model_run_trailer(run)?,
            Some(_) => return Err("the run's choosing model differs from the batch model".into()),
            None => String::new(),
        };
        self.verify()?;
        if app.root_path().canonicalize().map_err(|e| e.to_string())? != self.worktree {
            return Err("the app is not open in the model's worktree".into());
        }
        if function.library != self.config.library {
            return Err("a batch holds one library".into());
        }
        let correction = self.functions.contains(function);
        if self.ended && (!correction || self.pull_request.is_none()) {
            return Err("the batch ended: open its PR before correcting returned functions".into());
        }
        if function.image.is_some() {
            app.submitted_function(function)
                .map_err(|e| e.to_string())?;
        }
        let root = self.worktree.clone();
        let commit = transaction::run(&root, || self.save_commit(app, function, &trailer))?;
        self.head.clone_from(&commit.commit);
        if !correction {
            self.functions.push(function.clone());
        }
        self.ended |= library_end || self.functions.len() >= self.config.functions_per_batch.get();
        if self.ended {
            // Commit/count are kept on publication or PR failure. This also publishes a
            // correction to an existing PR; retry with open_pull_request, not accepted.
            self.open_pull_request(publisher, prs)?;
        }
        Ok(commit)
    }

    fn save_commit(
        &mut self,
        app: &mut App,
        function: &FunctionId,
        trailer: &str,
    ) -> Result<Committed, String> {
        self.excluded_files.clear();
        let files = app
            .unsaved_paths()
            .into_iter()
            .map(|path| {
                path.strip_prefix(&self.worktree)
                    .map(Path::to_path_buf)
                    .map_err(|_| format!("edited file is outside the worktree: {}", path.display()))
            })
            .collect::<Result<BTreeSet<_>, _>>()?;
        if let Some(path) = files
            .iter()
            .find(|p| !p.starts_with("names") && !p.starts_with("annotations"))
        {
            return Err(format!(
                "edited file is outside names/ and annotations/: {}",
                path.display()
            ));
        }
        let saved = app
            .command(EditCommand {
                against: app.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .map_err(|e| e.to_string())?;
        let history = app.history(app.revision()).map_err(|e| e.to_string())?;
        if !history.undo.is_empty()
            || history
                .last_save
                .as_ref()
                .is_some_and(|s| !s.refused.is_empty())
        {
            return Err(format!(
                "the save left unsaved edits; no function is committed: {}",
                saved.message
            ));
        }
        run(app, Job::ReviewChanges)?;
        let review = app.review(app.revision()).map_err(|e| e.to_string())?;
        // Catch accidentally queued edits of a second function before ATL-72 commits the files.
        if review
            .changes
            .iter()
            .filter(|change| files.contains(Path::new(&change.file)))
            .any(|change| !belongs_to(&self.worktree, change, function, Some(&app.modules_path())))
        {
            return Err(format!(
                "the review contains edits outside this function's choices, or changes ready: {}",
                review
                    .files
                    .iter()
                    .map(|f| f.path.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        self.verify()?;
        let submitted = app
            .submitted_function(function)
            .map_err(|e| e.to_string())?;
        let job = Job::Commit {
            per_library: false,
            edited: vec![(
                0,
                submission_message(&self.config.model, &submitted, trailer),
            )],
        };
        let (started, excluded) = app
            .start_commit_files_as(
                &job,
                Some((&self.config.model, &self.config.author_email)),
                Some(&files),
            )
            .map_err(|e| {
                let other: Vec<_> = review
                    .files
                    .iter()
                    .filter(|file| !files.contains(Path::new(&file.path)))
                    .map(|file| file.path.as_str())
                    .collect();
                if other.is_empty() {
                    e.to_string()
                } else {
                    format!(
                        "{e}; save changes outside accepted edits (not committed): {}",
                        other.join(", ")
                    )
                }
            })?;
        self.excluded_files = excluded;
        finish(app, started)?;
        let made = app
            .review(app.revision())
            .map_err(|e| e.to_string())?
            .mine
            .ok_or("no working review")?
            .committed;
        let [commit] = made.as_slice() else {
            return Err("expected one commit per function".into());
        };
        Ok(commit.clone())
    }

    /// Seal a partial batch when a run ends (including a limit or a refused final function).
    /// Empty batches have no commit to publish and create no pull request.
    pub fn finish(
        &mut self,
        publisher: &mut dyn Publisher,
        prs: &mut dyn PullRequests,
    ) -> Result<Option<String>, String> {
        if self.functions.is_empty() {
            return Ok(None);
        }
        self.ended = true;
        self.open_pull_request(publisher, prs).map(Some)
    }

    /// Retry PR creation after an external failure. Once successful, repeated calls return the
    /// same URL and never open a second PR. Also retries publication of a committed correction.
    pub fn open_pull_request(
        &mut self,
        publisher: &mut dyn Publisher,
        prs: &mut dyn PullRequests,
    ) -> Result<String, String> {
        self.verify()?;
        if !self.ended {
            return Err("the batch has not ended".into());
        }
        if self.published.as_ref() != Some(&self.head) {
            publisher.publish(&self.worktree, &self.config.branch)?;
            self.published = Some(self.head.clone());
        }
        if let Some(url) = &self.pull_request {
            return Ok(url.clone());
        }
        let request = PullRequest {
            worktree: self.worktree.clone(),
            head: self.config.branch.clone(),
            base: self.config.base.clone(),
            title: format!(
                "data: {} described by {}",
                self.config.library, self.config.model
            ),
            body: format!(
                "Model: {}\nLibrary: {}\nFunctions: {}\n\n{}\n",
                self.config.model,
                self.config.library,
                self.functions.len(),
                self.functions
                    .iter()
                    .map(|f| f.function.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        };
        let url = prs.create(&request)?;
        self.pull_request = Some(url.clone());
        Ok(url)
    }
}

fn submission_message(
    model: &str,
    submitted: &atlas_api::ReviewFunctionId,
    trailer: &str,
) -> String {
    let function = &submitted.function;
    format!(
        "data: {} {}\n\nModel: {}\nPlatform: {}\nFirmware: {}\n{}{}",
        function.library,
        function.function,
        model,
        submitted.platform,
        submitted.firmware,
        function
            .image
            .as_ref()
            .map(|image| format!("Image: {image}\n"))
            .unwrap_or_default(),
        trailer,
    )
}

fn belongs_to(
    root: &Path,
    change: &atlas_api::ReviewChange,
    function: &FunctionId,
    store: Option<&Path>,
) -> bool {
    let scoped = matches!(
        change.kind,
        atlas_api::ChangeKind::Local
            | atlas_api::ChangeKind::InternalFunction
            | atlas_api::ChangeKind::ReadingOpen
    );
    // Review labels other platforms' names as ps5/libX. Those entries have no jump-to-C id,
    // but their subject still names the export, followed by any version scope in parentheses.
    let same_function = match &change.function {
        // Review's jump-to-C identity is absent outside the reference image. Resolve the
        // structured diff against this annotation file's own platform and firmware instead.
        _ if scoped && change.file.starts_with("annotations/") => {
            annotations::belongs_to(root, &change.file, function, store).unwrap_or(false)
        }
        Some(id) => id.library == function.library && id.function == function.function,
        None if change.kind == atlas_api::ChangeKind::Function => {
            let name = change.subject.split(" (").next().unwrap_or_default();
            atlas_shared::nid(name) == function.function
        }
        None => !scoped,
    };
    change.library.rsplit('/').next() == Some(function.library.as_str())
        && same_function
        && !change.fields.iter().any(|field| field.field == "ready")
}

fn run(app: &mut App, job: Job) -> Result<(), String> {
    let started = app
        .start_job(StartJob {
            against: app.revision(),
            job,
        })
        .map_err(|e| e.to_string())?;
    finish(app, started)
}

fn finish(app: &mut App, started: Started) -> Result<(), String> {
    while !started.watch.progress().state.ended() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app.finish_job(started.id).map_err(|e| e.to_string())?;
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = atlas_shared::git::git()
        .arg("-C")
        .arg(root)
        .args(args)
        .stdin(Stdio::null())
        .answered()
        .map_err(|e| format!("git: {e}"))?;
    output(out, "git")
}

fn output(out: std::process::Output, command: &str) -> Result<String, String> {
    if !out.status.success() {
        return Err(format!(
            "{command}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that does not answer is stopped at the limit or by a cancel, one it started that
    /// keeps the output open too. The control: one that answers in time.
    #[test]
    fn a_service_that_does_not_answer_is_stopped() {
        let sh = |script: &str, limit: u64, stop: bool| {
            let since = Instant::now();
            let answer = answered(
                Command::new("sh").args(["-c", script]),
                Limit::InAll(Duration::from_millis(limit)),
                &|| stop,
                "gh",
            );
            assert!(since.elapsed() < Duration::from_secs(10), "{script}");
            answer.and_then(|out| output(out, "gh"))
        };
        let late = Err(format!("gh: {NO_ANSWER}"));
        assert_eq!(sh("exec sleep 20", 100, false), late);
        assert_eq!(sh("sleep 20 & echo early", 300, false), late);
        assert_eq!(
            sh("exec sleep 20", 60_000, true),
            Err("gh: cancelled".into())
        );
        assert_eq!(sh("echo main", 60_000, false), Ok("main".into()));
        let refused = sh("echo no such pull request >&2; exit 1", 60_000, false);
        assert_eq!(refused, Err("gh: no such pull request".into()));
        // More than a pipe holds.
        let long = sh("head -c 300000 /dev/zero | tr '\\0' x", 60_000, false);
        assert_eq!(long.unwrap().len(), 300_000);
    }

    /// One that goes on writing is waited for however long it takes. The controls: a limit in all
    /// ends it, and so does the same limit once it writes no more.
    #[test]
    fn a_program_that_goes_on_is_not_ended_for_its_length() {
        let sh = |script: &str, limit: Limit| {
            answered(
                Command::new("sh").args(["-c", script]),
                limit,
                &|| false,
                "git",
            )
            .map(|out| out.stderr.len())
        };
        let slow = "for i in 1 2 3 4 5 6 7 8 9 10; do printf . >&2; sleep 0.3; done";
        let limit = Duration::from_secs(2);
        let late = Err(format!("git: {NO_ANSWER}"));
        assert_eq!(sh(slow, Limit::Silent(limit)), Ok(10));
        assert_eq!(sh(slow, Limit::InAll(limit)), late);
        let stalls = "printf . >&2; exec sleep 20";
        assert_eq!(sh(stalls, Limit::Silent(limit)), late);
    }

    #[test]
    fn submitted_image_is_retained_in_commit_metadata_with_legacy_control() {
        let mut submitted = atlas_api::ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            function: FunctionId::base("libSynthetic", "synthetic-nid"),
        };
        let base = submission_message("synthetic/model", &submitted, "");
        assert_eq!(model_commit_field(&base, "Image:"), Ok(None));
        submitted.function.image = Some("synthetic_sys.sprx".into());
        let alternate = submission_message("synthetic/model", &submitted, "");
        assert_eq!(
            model_commit_field(&alternate, "Image:"),
            Ok(Some("synthetic_sys.sprx"))
        );
        assert_eq!(alternate.replace("Image: synthetic_sys.sprx\n", ""), base);
    }

    #[test]
    fn batch_creation_clears_git_environment_in_a_temporary_repository() {
        const CHILD: &str = "ATLAS_MODEL_BATCH_ENV_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
            std::fs::create_dir_all(&dir).expect("test directory");
            let out = Command::new(std::env::current_exe().expect("test executable"))
                .args(["--exact", "commands::model_batch::tests::batch_creation_clears_git_environment_in_a_temporary_repository", "--nocapture"])
                .env(CHILD, "1")
                .env("HOME", &dir).env("XDG_CONFIG_HOME", &dir)
                .env("GIT_DIR", dir.join("not-a-repository"))
                .env("GIT_WORK_TREE", dir.join("not-a-worktree"))
                .env("GIT_INDEX_FILE", dir.join("not-an-index"))
                .output().expect("isolated child");
            assert!(
                out.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            std::fs::remove_dir_all(dir).expect("remove test directory");
            return;
        }
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).expect("test repository");
        // Control: plain git inherits the planted environment and cannot read this repository.
        assert!(!Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["rev-parse", "--git-dir"])
            .output()
            .expect("plain git")
            .status
            .success());
        git(&repo, &["init", "--quiet", "-b", "base"]).expect("init with GIT_* cleared");
        for (key, value) in [
            ("user.name", "Synthetic Owner"),
            ("user.email", "owner@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git(&repo, &["config", key, value]).expect("test configuration");
        }
        git(
            &repo,
            &["commit", "--quiet", "--allow-empty", "-m", "start"],
        )
        .expect("initial commit");
        let initial = git(&repo, &["rev-parse", "HEAD"]).expect("head");
        let config = |branch: &str| Config {
            model: "Synthetic Model".into(),
            author_email: "model@example.invalid".into(),
            branch: branch.into(),
            base: "base".into(),
            library: "libSceTiny".into(),
            functions_per_batch: default_limit(),
        };
        let a = Batch::create(&repo, &dir.join("a"), config("models/a")).expect("first worktree");
        // Control for path resolution: the second destination is relative to the caller,
        // while git is run with -C repo. This process is the isolated child of the test.
        std::env::set_current_dir(&dir).expect("test directory");
        let b = Batch::create(&repo, Path::new("b"), config("models/b")).expect("second worktree");
        assert_ne!(a.worktree(), b.worktree());
        assert_eq!(
            git(a.worktree(), &["branch", "--show-current"]).expect("branch"),
            "models/a"
        );
        assert_eq!(
            git(b.worktree(), &["branch", "--show-current"]).expect("branch"),
            "models/b"
        );
        assert_eq!(
            git(&repo, &["branch", "--show-current"]).expect("source branch"),
            "base"
        );
        assert_eq!(
            git(&repo, &["rev-parse", "HEAD"]).expect("source head"),
            initial
        );
        // Publication also clears the planted GIT_* and only writes this temporary remote.
        let remote = dir.join("remote.git");
        git(
            &repo,
            &["init", "--quiet", "--bare", remote.to_str().expect("path")],
        )
        .expect("bare remote");
        let mut publisher = GitPublisher {
            remote: remote.to_str().expect("path").into(),
        };
        assert!(git(&remote, &["for-each-ref"])
            .expect("unpublished control")
            .is_empty());
        publisher
            .publish(a.worktree(), "models/a")
            .expect("publish with GIT_* cleared");
        assert_eq!(
            git(&remote, &["rev-parse", "refs/heads/models/a"]).expect("remote head"),
            initial
        );
        // Controls: existing branches, main, option-like names and malformed authors are refused.
        for branch in ["models/a", "main", "--bad", "@{-1}"] {
            assert!(
                Batch::create(&repo, &dir.join("bad"), config(branch)).is_err(),
                "{branch}"
            );
        }
        let mut bad = config("models/bad-author");
        bad.model = "two\nlines".into();
        assert!(Batch::create(&repo, &dir.join("bad"), bad).is_err());
        std::env::set_current_dir(std::env::temp_dir()).expect("leave temporary repository");
        std::fs::remove_dir_all(dir).expect("remove temporary repository");
    }

    #[test]
    fn a_review_on_another_platform_still_belongs_to_one_function_and_never_changes_ready() {
        let function = FunctionId::base("libSceTiny", atlas_shared::nid("sceTiny"));
        let mut change = atlas_api::ReviewChange {
            id: 0,
            library: "ps5/libSceTiny".into(),
            file: "names/ps5/libSceTiny.yaml".into(),
            kind: atlas_api::ChangeKind::Function,
            subject: "sceTiny (when 1.00)".into(),
            state: atlas_api::ChangeState::Changed,
            function: None,
            owner: None,
            fields: vec![],
            choices: Vec::new(),
            sources: vec![],
        };
        assert!(belongs_to(Path::new("."), &change, &function, None));
        // Controls: a second function, a different library, or changing ready is outside it.
        change.subject = "sceOther".into();
        assert!(!belongs_to(Path::new("."), &change, &function, None));
        change.subject = "sceTiny".into();
        change.library = "libOther".into();
        assert!(!belongs_to(Path::new("."), &change, &function, None));
        change.library = "libSceTiny".into();
        change.fields.push(atlas_api::FieldChange {
            field: "ready".into(),
            before: None,
            after: Some("true".into()),
        });
        assert!(!belongs_to(Path::new("."), &change, &function, None));
    }

    #[test]
    fn batch_configuration_defaults_to_fifty_and_refuses_zero() {
        let mut value = serde_json::json!({
            "model": "Synthetic Model", "author_email": "model@example.invalid",
            "branch": "models/synthetic", "base": "main", "library": "libSceTiny"
        });
        let config: Config = serde_json::from_value(value.clone()).expect("default configuration");
        assert_eq!(config.functions_per_batch.get(), 50);
        // Control: explicit configuration changes the boundary, zero cannot disable it.
        value["functions_per_batch"] = serde_json::json!(2);
        let config: Config = serde_json::from_value(value.clone()).expect("configured limit");
        assert_eq!(config.functions_per_batch.get(), 2);
        value["functions_per_batch"] = serde_json::json!(0);
        assert!(serde_json::from_value::<Config>(value).is_err());
    }
}
