// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pull request fetched and laid out (ATL-51): its head fetched into a bare repository of the
//! review cache (`git fetch <remote> pull/<n>/head`, or a branch or commit of the project's own
//! repository, or another clone's HEAD), its merge base found there, and each side's files written
//! under the cache by this code from git's objects. The person's working tree is only read (its
//! HEAD, its remote); nothing is written into it.
//!
//! atl-107.64: a pull request by its number is compared with the branch it merges into, as its
//! host names it, whatever the project has checked out; a branch, a commit or a clone with the
//! project's HEAD, which the review says. Only the two sides are laid out: the commits between
//! them are read from git's objects ([`history`]).
//!
//! ⚠ What the pull request holds is data: git runs with every GIT_* variable of this process
//! cleared (atlas_shared::git), its hooks pointed at nothing, and checks nothing out. A tree is
//! written file by file from `git cat-file`: a symbolic link, a submodule, or a path through `..`
//! or `.git` is never written, and is reported.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use atlas_external::program::Program;

use atlas_api::ChangedFile;

use super::turns;
use crate::model_batch::Limit;

/// git, every GIT_* variable of this process cleared, no hook run, nothing prompted, and nothing
/// of a repository's own configuration that runs a program (fsmonitor) honoured.
fn git() -> Command {
    let mut c = atlas_shared::git::git();
    for setting in [
        "core.hooksPath=/dev/null",
        "core.fsmonitor=false",
        "core.symlinks=false",
        "protocol.ext.allow=never",
        "submodule.recurse=false",
        "fetch.recurseSubmodules=false",
        "gc.auto=0",
        "maintenance.auto=false",
    ] {
        c.arg("-c").arg(setting);
    }
    c.env("GIT_TERMINAL_PROMPT", "0");
    c.stdin(Stdio::null());
    c
}

/// `git <args>` in `dir` (`-C`, or `--git-dir` for a bare repository), its output or why not.
fn run(dir: &Path, bare: bool, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut c = git();
    if bare {
        c.arg("--git-dir").arg(dir);
    } else {
        c.arg("-C").arg(dir);
    }
    let out = c.args(args).answered().map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).trim().to_string()
}

/// Whether `s` is 40 hex digits, a commit as git names it.
fn is_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Where the pull request comes from, and which commit of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum From {
    /// `pull/<n>/head` of the project's `origin`.
    Pull(u64),
    /// A branch or a commit of the project's own repository.
    Local(String),
    /// Another clone, at its HEAD.
    Clone(PathBuf),
}

/// A local review reference may be deleted after its review finishes. Distinguish that from
/// a failed fetch of a live reference; transport and repository errors still reach the caller.
pub(crate) fn retired(root: &Path, pr: &str) -> Result<bool, String> {
    let From::Local(reference) = from(pr)? else {
        return Ok(false);
    };
    run(root, false, &["rev-parse", "--git-dir"])?;
    let out = git()
        .arg("-C")
        .arg(root)
        .args([
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{reference}^{{commit}}"),
        ])
        .answered()
        .map_err(|e| format!("git: {e}"))?;
    Ok(out.status.code() == Some(1))
}

/// What `pr` names: a number is a pull request of the project's origin, an existing directory
/// another clone, anything else a branch or a commit of the project. One that git would read as an
/// option is refused.
pub(crate) fn from(pr: &str) -> Result<From, String> {
    let pr = pr.trim();
    if pr.is_empty() {
        return Err(
            "name the pull request: its number, a branch or a commit, or another clone's path"
                .into(),
        );
    }
    if pr.starts_with('-') {
        return Err(format!(
            "{pr:?} is not a pull request: it reads as an option"
        ));
    }
    if let Ok(n) = pr.trim_start_matches('#').parse::<u64>() {
        return Ok(From::Pull(n));
    }
    let path = Path::new(pr);
    if path.is_dir() {
        let path = path.canonicalize().map_err(|e| format!("{pr}: {e}"))?;
        return Ok(From::Clone(path));
    }
    if pr.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{pr:?} is no branch, commit or directory"));
    }
    Ok(From::Local(pr.to_string()))
}

/// The branch a pull request of origin merges into, by the pull request's number, as its host
/// names it. Asked only for a pull request reviewed by its number.
pub(crate) type MergesInto<'a> = &'a mut dyn FnMut(u64) -> Result<String, String>;

/// The two sides of a pull request, laid out.
#[derive(Debug, Clone)]
pub(crate) struct Sides {
    pub base: String,
    pub head: String,
    /// What it is compared with, `base` being their merge base: the branch it merges into, or
    /// the project's HEAD.
    pub against: String,
    /// It changes no file: why there is nothing to review.
    pub nothing: Option<String>,
    pub base_dir: PathBuf,
    pub head_dir: PathBuf,
    /// Every file it changes.
    pub files: Vec<ChangedFile>,
    /// What was not written of the head's tree, and why: a link, a submodule, a path refused.
    pub refused: Vec<String>,
    /// What was not written because another path of the head's tree has the same name on this
    /// disk: each that this pull request changes, or that is not so on the base's side.
    pub together: Vec<String>,
}

/// The bare repository a project's reviews fetch into, under `cache`: one per project, named by
/// the project's path.
fn bare(cache: &Path, root: &Path) -> Result<PathBuf, String> {
    static MAKING: Mutex<()> = Mutex::new(());
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    let key = &atlas_shared::sha256(root.display().to_string().as_bytes())[..16];
    let dir = cache.join(key).join("repo.git");
    if !dir.join("HEAD").is_file() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut c = git();
        let out = c
            .args(["init", "--bare", "--quiet"])
            .arg(&dir)
            .answered()
            .map_err(|e| format!("git: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "git init: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    Ok(dir)
}

/// How long a pull request's head may take to be named: a decision, and the window, wait for it.
const HEAD_LIMIT: Duration = Duration::from_secs(5);

/// How long a fetch may receive nothing and say nothing: one that goes on, however slowly, is not
/// ended, since git begins a fetch that was ended from its start again.
const FETCH_SILENT: Duration = Duration::from_secs(120);

/// What a fetch that gave way to another's says.
pub(crate) const GAVE_WAY: &str = "another review fetches first";

/// When what a fetch is for ends it: the person's own, or the list's, which gives way to them.
pub(crate) struct Turn<'a> {
    pub stop: &'a dyn Fn() -> Result<(), String>,
    /// The review cache whose repository is let go of once anything else waits for it.
    pub gives_way: Option<&'a Path>,
}

impl Turn<'_> {
    pub fn first(stop: &dyn Fn() -> Result<(), String>) -> Turn<'_> {
        Turn {
            stop,
            gives_way: None,
        }
    }

    /// Whether to go on, and why not.
    pub fn go_on(&self) -> Result<(), String> {
        (self.stop)()?;
        let waited = |cache| turns::waited(cache, turns::Of::Repository);
        if self.gives_way.is_some_and(waited) {
            return Err(GAVE_WAY.into());
        }
        Ok(())
    }
}

/// Every review of this process fetches into the same refs of the cache's repository and lays its
/// sides out in the same places, so one at a time does: a job and the list of pull requests run
/// side by side. The list lets go of it for any other (atl-107.65).
fn alone(cache: &Path, turn: &Turn<'_>) -> Result<turns::Taken, String> {
    let gives_way = turn.gives_way.is_some();
    turns::take(cache, turns::Of::Repository, gives_way, &|| turn.go_on())
}

/// `root` is the top of its git repository, or why a review cannot read its history.
fn is_top(root: &Path) -> Result<(), String> {
    let top = run(root, false, &["rev-parse", "--show-toplevel"])
        .map(text)
        .map_err(|_| {
            "the project is not a git repository: a review needs its history".to_string()
        })?;
    if Path::new(&top).canonicalize().ok() != root.canonicalize().ok() {
        return Err(
            "the project is not the top of its git repository: a review reads its history".into(),
        );
    }
    Ok(())
}

/// The ssh git runs: the one the person configured, told never to ask on a terminal or in a window.
/// Another program than OpenSSH's is left as it is, since it may not know the option.
fn ssh(configured: &str) -> Option<String> {
    let command = match configured.trim() {
        "" => "ssh",
        command => command,
    };
    let program = command.split_whitespace().next().unwrap_or("");
    let program = program.trim_matches(['"', '\'']);
    (Path::new(program).file_name()? == "ssh").then(|| format!("{command} -oBatchMode=yes"))
}

/// `git <args>` in the bare repository `repo`, which may ask a network: ended by `limit`, or once
/// `turn` says so.
pub(super) fn remote(
    repo: &Path,
    args: &[&str],
    limit: Limit,
    turn: &Turn<'_>,
) -> Result<Vec<u8>, String> {
    let said = format!("git {}", args.first().copied().unwrap_or(""));
    let mut c = git();
    let configured = run(repo, true, &["config", "--get", "core.sshCommand"]).map(text);
    if let Some(ssh) = ssh(&configured.unwrap_or_default()) {
        c.env("GIT_SSH_COMMAND", ssh);
    }
    // Its progress is told from why it failed by its words.
    c.env("LC_ALL", "C");
    c.arg("--git-dir").arg(repo).args(args);
    // Why it was stopped, as it was said then: it may be so no more once git has ended.
    let why = std::cell::RefCell::new(None);
    let stop = || match turn.go_on() {
        Ok(()) => false,
        Err(said) => {
            why.replace(Some(said));
            true
        }
    };
    let out = crate::model_batch::answered(&mut c, limit, &stop, &said);
    let out = out.map_err(|e| why.take().unwrap_or(e))?;
    if !out.status.success() {
        return Err(format!("{said}: {}", failure(&text(out.stderr))));
    }
    Ok(out.stdout)
}

/// Why git failed, from what it wrote with its progress.
fn failure(said: &str) -> String {
    let progress = |line: &&str| {
        let line = line.trim_start_matches("remote: ");
        let step = line.split(':').next().unwrap_or("");
        line.is_empty()
            || line.starts_with("From ")
            || line.starts_with("Total ")
            || (line.contains(':') && step.ends_with(" objects"))
            || (line.contains(':') && step.ends_with(" deltas"))
            || line.starts_with("Checking connectivity")
    };
    let lines = said.split(['\n', '\r']).map(str::trim);
    let kept: Vec<&str> = lines.filter(|line| !progress(line)).collect();
    kept.join("\n")
}

/// `refspecs` of `source` fetched into the review cache's repository.
fn fetched(repo: &Path, source: &str, refspecs: &[&str], turn: &Turn<'_>) -> Result<(), String> {
    // Its progress says that it goes on, over any transport.
    let mut args = vec![
        "fetch",
        "--progress",
        "--no-tags",
        "--no-write-fetch-head",
        "--end-of-options",
        source,
    ];
    args.extend(refspecs);
    remote(repo, &args, Limit::Silent(FETCH_SILENT), turn).map(drop)
}

/// Where a pull request's head is fetched from.
struct Source {
    url: String,
    refspec: String,
    said: String,
}

fn source(root: &Path, from: &From) -> Result<Source, String> {
    Ok(match from {
        From::Pull(n) => Source {
            url: run(root, false, &["remote", "get-url", "origin"])
                .map(text)
                .map_err(|_| {
                    format!(
                        "the project has no remote origin, so no pull request {n}: give a branch, a \
                         commit or another clone's path"
                    )
                })?,
            refspec: format!("+pull/{n}/head:{HEAD}"),
            said: format!("pull request {n} of origin"),
        },
        From::Local(r) => {
            let commit = run(
                root,
                false,
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{r}^{{commit}}"),
                ],
            )
            .map(text)
            .map_err(|_| format!("{r}: no branch, commit or directory of that name"))?;
            Source {
                url: root.display().to_string(),
                refspec: format!("+{commit}:{HEAD}"),
                said: format!("{r} of the project"),
            }
        }
        From::Clone(p) => Source {
            url: p.display().to_string(),
            refspec: format!("+HEAD:{HEAD}"),
            said: "another clone's HEAD".to_string(),
        },
    })
}

/// The pull request's head and what it is compared with, as the cache's repository names them.
const HEAD: &str = "refs/review/head";
const BASE: &str = "refs/review/base";

fn commit_of(repo: &Path, name: &str) -> Result<String, String> {
    let commit = text(run(
        repo,
        true,
        &["rev-parse", "--verify", &format!("{name}^{{commit}}")],
    )?);
    if is_commit(&commit) {
        Ok(commit)
    } else {
        Err(format!("git named no commit: {commit:?}"))
    }
}

/// The head of `pr` as it is now: named by where it comes from, nothing fetched or laid out, so
/// a decision waits for no fetch (atl-107.65).
pub(crate) fn head(root: &Path, pr: &str, cache: &Path) -> Result<String, String> {
    let from = from(pr)?;
    is_top(root)?;
    let source = source(root, &from)?;
    match &from {
        From::Pull(n) => named(
            &bare(cache, root)?,
            &source.url,
            &format!("refs/pull/{n}/head"),
            HEAD_LIMIT,
        ),
        // `source` resolved it: `+<commit>:<ref>`.
        From::Local(_) => {
            let commit = source.refspec.trim_start_matches('+');
            Ok(commit.split(':').next().unwrap_or(commit).to_string())
        }
        From::Clone(at) => {
            let commit = run(at, false, &["rev-parse", "--verify", "HEAD^{commit}"])?;
            Ok(text(commit))
        }
    }
}

/// The commit `reference` of the repository at `url` is, asked for no longer than `limit`.
pub(super) fn named(
    repo: &Path,
    url: &str,
    reference: &str,
    limit: Duration,
) -> Result<String, String> {
    let args = ["ls-remote", "--quiet", "--end-of-options", url, reference];
    let answer = text(remote(
        repo,
        &args,
        Limit::InAll(limit),
        &Turn::first(&|| Ok(())),
    )?);
    answer
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(commit, name)| *name == reference && is_commit(commit))
        .map(|(commit, _)| commit.to_string())
        .ok_or_else(|| format!("origin has no {reference}"))
}

/// Whether the cache's repository has `old` as a commit `new` was made from: a host that still
/// names it is behind, and nothing moved.
pub(crate) fn behind(cache: &Path, root: &Path, old: &str, new: &str) -> bool {
    old != new
        && bare(cache, root)
            .is_ok_and(|repo| run(&repo, true, &["merge-base", "--is-ancestor", old, new]).is_ok())
}

/// The project's HEAD in words: the branch it is on, if any.
fn head_words(root: &Path) -> String {
    match run(root, false, &["symbolic-ref", "--quiet", "--short", "HEAD"]).map(text) {
        Ok(branch) => format!("the project's HEAD, on {branch}"),
        Err(_) => "the project's HEAD, on no branch".into(),
    }
}

/// The pull request `pr` of the project at `root` (the top of its git repository), fetched into
/// the review cache `cache`, its merge base with the branch it merges into (`into`; the project's
/// HEAD where `pr` is no number) found, and both sides written under the cache. `line` is told
/// each step; `turn` says when it is to end.
pub(crate) fn fetch(
    root: &Path,
    pr: &str,
    cache: &Path,
    into: MergesInto<'_>,
    line: &mut dyn FnMut(String),
    turn: &Turn<'_>,
) -> Result<Sides, String> {
    let from = from(pr)?;
    is_top(root)?;
    let source = source(root, &from)?;
    let branch = match &from {
        From::Pull(n) => {
            let branch =
                into(*n).map_err(|e| format!("which branch pull request {n} merges into: {e}"))?;
            run(
                root,
                false,
                &["check-ref-format", &format!("refs/heads/{branch}")],
            )
            .map_err(|_| format!("pull request {n} merges into {branch:?}, no branch's name"))?;
            Some(branch)
        }
        _ => None,
    };
    let _alone = alone(cache, turn)?;
    #[cfg(test)]
    super::live_tests::fetching(root, turn)?;
    let repo = bare(cache, root)?;
    line(format!("fetching {}", source.said));
    let against = match &branch {
        Some(branch) => {
            fetched(
                &repo,
                &source.url,
                &[&source.refspec, &format!("+refs/heads/{branch}:{BASE}")],
                turn,
            )?;
            branch.clone()
        }
        None => {
            let tip = text(run(
                root,
                false,
                &["rev-parse", "--verify", "HEAD^{commit}"],
            )?);
            fetched(
                &repo,
                &root.display().to_string(),
                &[&format!("+{tip}:{BASE}")],
                turn,
            )?;
            fetched(&repo, &source.url, &[&source.refspec], turn)?;
            head_words(root)
        }
    };
    let head = commit_of(&repo, HEAD)?;
    let base = text(
        run(&repo, true, &["merge-base", BASE, HEAD])
            .map_err(|_| format!("the pull request shares no history with {against}"))?,
    );
    if !is_commit(&base) {
        return Err(format!("git named no commit: {base:?}"));
    }
    line(format!(
        "base {} (the merge base with {against}), head {}",
        short(&base),
        short(&head)
    ));
    let files = changed(&repo, &base, &head)?;
    let nothing = files.is_empty().then(|| match (&branch, base == head) {
        (Some(branch), true) => format!(
            "its head {} is already in {branch}, the branch it merges into: it was merged, or \
             holds no commit of its own",
            short(&head)
        ),
        (None, true) => format!(
            "its head {} is already in {against}, which a branch, a commit or a clone is compared \
             with: check out the branch it is to be merged into, or review the pull request by its \
             number",
            short(&head)
        ),
        (_, false) => format!("its commits leave every file as {against} has it"),
    });
    let trees = cache.join(repo.parent().and_then(Path::file_name).unwrap_or_default());
    let (base_dir, _, known) = laid_out(&repo, &base, &trees, turn)?;
    let (head_dir, refused, mut together) = laid_out(&repo, &head, &trees, turn)?;
    // What fell together at the base too is not of this pull request, unless it changes that very
    // file: what it says then is nowhere in the side the checks read.
    together.retain(|t| {
        let of = |f: &ChangedFile| t.starts_with(&format!("{}: ", f.path.replace('\n', " ")));
        !known.contains(t) || files.iter().any(of)
    });
    Ok(Sides {
        base,
        head,
        against,
        nothing,
        base_dir,
        head_dir,
        files,
        refused,
        together,
    })
}

/// Where the data of a project lies (ATL-72): what Review what I changed reads of the working
/// tree beside what git tracks, and the only files a commit from it may hold. A directory ends in
/// `/`.
pub(crate) const DATA: [&str; 6] = [
    "names/",
    "annotations/",
    "sets/",
    "measured/",
    "external/",
    "orbatlas.toml",
];

/// Whether `path`, relative to the project, is of the data ([`DATA`]).
pub(crate) fn in_data(path: &str) -> bool {
    DATA.iter().any(|d| {
        if d.ends_with('/') {
            path.starts_with(d)
        } else {
            path == *d
        }
    })
}

/// What the working tree changes from HEAD (ATL-72): every tracked file it changes, and every
/// file git does not track under the data's directories (one ignored is not read); the files
/// outside the data apart; and the digest of each file changed, so a commit can tell the working
/// tree changed since.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    /// HEAD, the base.
    pub head: String,
    /// Every file of the data changed, as git says it (`A`, `M`, `D`, a link or a submodule said).
    pub files: Vec<ChangedFile>,
    /// Every tracked file changed outside the data.
    pub outside: Vec<String>,
    /// Each file changed, the data's and the others', with the sha256 of what it holds now
    /// (none where it is removed or is not a plain file).
    pub digest: Vec<(String, Option<String>)>,
}

impl Changed {
    /// One digest of HEAD and every file changed: what names the working tree's side.
    pub fn key(&self) -> String {
        let mut text = self.head.clone();
        for (path, d) in &self.digest {
            text.push_str(&format!("\n{path}\t{}", d.as_deref().unwrap_or("-")));
        }
        atlas_shared::sha256(text.as_bytes())
    }
}

/// The working tree of the project at `root` (the top of its repository) against its HEAD, read
/// only: git takes no lock it would take for itself, runs no hook and no fsmonitor.
pub(crate) fn working_changes(root: &Path) -> Result<Changed, String> {
    is_top(root)?;
    let head = text(run(
        root,
        false,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?);
    let tracked = run(
        root,
        false,
        &[
            "--no-optional-locks",
            "diff",
            "--raw",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "HEAD",
            "--",
        ],
    )?;
    let mut all = raw(&tracked);
    let mut asked: Vec<&str> = vec![
        "--no-optional-locks",
        "ls-files",
        "-z",
        "--others",
        "--exclude-standard",
        "--",
    ];
    asked.extend(DATA.iter().map(|d| d.trim_end_matches('/')));
    let untracked = run(root, false, &asked)?;
    for path in untracked.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        let path = String::from_utf8_lossy(path).to_string();
        let link = std::fs::symlink_metadata(root.join(&path))
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let status = if link { "A (a symbolic link)" } else { "A" };
        all.push(ChangedFile {
            status: status.into(),
            path,
        });
    }
    all.sort_by(|a, b| a.path.cmp(&b.path));
    all.dedup_by(|a, b| a.path == b.path);
    let mut out = Changed {
        head,
        ..Changed::default()
    };
    for f in all {
        let at = root.join(&f.path);
        let plain = std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_file());
        let digest = if plain && !f.status.contains('(') {
            let bytes = std::fs::read(&at).map_err(|e| format!("{}: {e}", f.path))?;
            Some(atlas_shared::sha256(&bytes))
        } else {
            None
        };
        out.digest.push((f.path.clone(), digest));
        if in_data(&f.path) {
            out.files.push(f);
        } else {
            out.outside.push(f.path);
        }
    }
    Ok(out)
}

/// The working tree's side laid out below `trees` (ATL-72): HEAD's files (`base_dir`, laid out),
/// each linked to the base's own, with what `changed` changes written over them from the working
/// tree at `root`; and what was not written, and why. Kept from an earlier review of the same
/// files.
pub(crate) fn working_laid_out(
    root: &Path,
    base_dir: &Path,
    changed: &Changed,
    trees: &Path,
) -> Result<(PathBuf, Vec<String>), String> {
    let key = changed.key();
    let dir = trees.join(format!("working-{}", &key[..24]));
    let mut refused = Vec::new();
    let mut writes = Vec::new();
    for f in &changed.files {
        if f.status.contains('(') {
            let what = if f.status.contains("link") {
                "a symbolic link"
            } else {
                "a submodule"
            };
            refused.push(format!("{}: {what}, not written", f.path));
            continue;
        }
        if !writable(&f.path) {
            refused.push(format!("{}: a path this review does not write", f.path));
            continue;
        }
        writes.push(f.path.clone());
    }
    if dir.join(DONE).is_file() {
        return Ok((dir, refused));
    }
    let staging = trees.join(format!(
        "working-{}.part-{}",
        &key[..24],
        std::process::id()
    ));
    absent(&staging)?;
    linked(base_dir, &staging)?;
    let done = staging.join(DONE);
    std::fs::remove_file(&done).map_err(|e| format!("{}: {e}", done.display()))?;
    for path in &writes {
        let (from, to) = (root.join(path), staging.join(path));
        if to.exists() {
            // A link to the base's file: taken away, never written through.
            std::fs::remove_file(&to).map_err(|e| format!("{}: {e}", to.display()))?;
        }
        let plain = std::fs::symlink_metadata(&from).is_ok_and(|m| m.file_type().is_file());
        if !plain {
            // Removed from the working tree: removed from its side.
            continue;
        }
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        copied(&from, &to).map_err(|e| format!("{path}: {e}"))?;
    }
    written(&done, key.as_bytes()).map_err(|e| format!("{}: {e}", done.display()))?;
    if dir.exists() {
        // A side another review left half made (no DONE): set aside, never written into.
        let aside = trees.join(format!("working-{}.old-{}", &key[..24], std::process::id()));
        std::fs::rename(&dir, &aside).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::rename(&staging, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok((dir, refused))
}

/// `dir` taken away, if an earlier run left it: what is put there next is all of it.
fn absent(dir: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("{}: {e}", dir.display())),
        _ => Ok(()),
    }
}

/// `bytes` in a file that is not there yet. A side's file may be a link to another side's, so
/// nothing of the cache is ever opened to be written again: a path already there is an error.
fn written(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    File::create_new(to)?.write_all(bytes)
}

/// `from` copied to a file that is not there yet ([`written`]).
fn copied(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut from = File::open(from)?;
    std::io::copy(&mut from, &mut File::create_new(to)?).map(drop)
}

/// Every file below `from` linked at the same path below `to`, a directory not there yet (a hard
/// link: the same filesystem; a copy where a link cannot be made). Only plain files and
/// directories are walked.
fn linked(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if kind.is_dir() {
            linked(&src, &dst)?;
        } else if kind.is_file() && std::fs::hard_link(&src, &dst).is_err() {
            copied(&src, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        }
    }
    Ok(())
}

/// The working tree reviewed (ATL-72): HEAD fetched into the review cache and laid out, the
/// working tree's side laid out beside it, and what changed between them.
pub(crate) fn working(
    root: &Path,
    cache: &Path,
    line: &mut dyn FnMut(String),
) -> Result<(Sides, Changed), String> {
    let changed = working_changes(root)?;
    let turn = Turn::first(&|| Ok(()));
    let _alone = alone(cache, &turn)?;
    let repo = bare(cache, root)?;
    line(format!("HEAD is {}", short(&changed.head)));
    fetched(
        &repo,
        &root.display().to_string(),
        &[&format!("+{}:refs/review/tip", changed.head)],
        &turn,
    )?;
    let trees = cache.join(repo.parent().and_then(Path::file_name).unwrap_or_default());
    let (base_dir, _, _) = laid_out(&repo, &changed.head, &trees, &turn)?;
    line(format!(
        "{} file(s) of the data changed in the working tree, {} outside it",
        changed.files.len(),
        changed.outside.len()
    ));
    let (head_dir, refused) = working_laid_out(root, &base_dir, &changed, &trees)?;
    let head = format!("{} {}", atlas_api::WORKING_TREE, short(&changed.key()));
    Ok((
        Sides {
            base: changed.head.clone(),
            head,
            against: "HEAD".into(),
            nothing: changed
                .files
                .is_empty()
                .then(|| "no file of the data differs from HEAD: nothing was saved since".into()),
            base_dir,
            head_dir,
            files: changed.files.clone(),
            refused,
            together: Vec::new(),
        },
        changed,
    ))
}

/// A commit's first twelve digits.
pub(crate) fn short(commit: &str) -> &str {
    &commit[..commit.len().min(12)]
}

/// Every file `head` changes from `base`, by git's raw diff: a link or a submodule on the head's
/// side said so.
fn changed(repo: &Path, base: &str, head: &str) -> Result<Vec<ChangedFile>, String> {
    let out = run(
        repo,
        true,
        &[
            "diff",
            "--raw",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            base,
            head,
        ],
    )?;
    Ok(raw(&out))
}

/// git's raw diff (`-z`) read: each file with its status, a link or a submodule on the new side
/// said so.
fn raw(out: &[u8]) -> Vec<ChangedFile> {
    touched(out).into_iter().map(|t| t.file).collect()
}

/// A file a diff changes, and its blob on each side: none where that side has no plain file there
/// that a review would write ([`laid_out`]).
struct Touched {
    file: ChangedFile,
    old: Option<String>,
    new: Option<String>,
}

fn touched(out: &[u8]) -> Vec<Touched> {
    let mut parts = out.split(|b| *b == 0).filter(|p| !p.is_empty());
    let mut files = Vec::new();
    while let (Some(meta), Some(path)) = (parts.next(), parts.next()) {
        files.extend(one_touched(meta, path));
    }
    files
}

/// One entry of a raw diff, `:<old mode> <new mode> <old> <new> <status>` and its path.
fn one_touched(meta: &[u8], path: &[u8]) -> Option<Touched> {
    let meta = String::from_utf8_lossy(meta);
    let path = String::from_utf8_lossy(path).to_string();
    let words: Vec<&str> = meta.trim_start_matches(':').split_whitespace().collect();
    let [was, is, old, new, status] = words.as_slice() else {
        return None;
    };
    let status = match *is {
        "120000" => format!("{status} (a symbolic link)"),
        "160000" => format!("{status} (a submodule)"),
        _ => status.to_string(),
    };
    let blob =
        |mode: &str, object: &str| (plain(mode) && writable(&path)).then(|| object.to_string());
    Some(Touched {
        old: blob(was, old),
        new: blob(is, new),
        file: ChangedFile { status, path },
    })
}

/// Whether a tree's entry of this mode is a plain file.
fn plain(mode: &str) -> bool {
    matches!(mode, "100644" | "100755")
}

/// Whether `path` of a tree may be written below a side's directory: every part a plain name.
fn writable(path: &str) -> bool {
    !path.is_empty()
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != ".." && !p.eq_ignore_ascii_case(".git"))
}

/// The plain files of a tree a review writes, each `(object, path)`, and what it does not write.
/// The last by its bytes comes first: where two are one name on this disk ([`Placer`]) the first
/// is kept, and that is then the lower case or the composed one, as the data's own names are.
type Listed = (Vec<(String, String)>, Vec<String>);

fn listed(repo: &Path, tree: &str) -> Result<Listed, String> {
    let listing = run(repo, true, &["ls-tree", "-r", "-z", "--full-tree", tree])?;
    let mut blobs = Vec::new();
    let mut refused = Vec::new();
    for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let entry = String::from_utf8_lossy(entry);
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let words: Vec<&str> = meta.split_whitespace().collect();
        let [mode, kind, object] = words.as_slice() else {
            continue;
        };
        if *kind != "blob" || !plain(mode) {
            refused.push(format!(
                "{path}: {}, not written",
                match *mode {
                    "120000" => "a symbolic link",
                    "160000" => "a submodule",
                    _ => "not a file",
                }
            ));
            continue;
        }
        if !writable(path) {
            refused.push(format!("{path}: a path this review does not write"));
            continue;
        }
        blobs.push((object.to_string(), path.to_string()));
    }
    blobs.sort_by(|a, b| b.1.cmp(&a.1));
    Ok((blobs, refused))
}

/// Puts the files of one tree below a new directory. Two paths of a tree can be one name on this
/// disk (`ps4` and `PS4`, or two Unicode forms of a letter, where the disk does not tell them
/// apart): the second is not put, and is told, so no file is written over or through another.
struct Placer<'a> {
    top: &'a Path,
    /// The directories made, as the tree spells them.
    made: BTreeSet<String>,
    together: Vec<String>,
}

impl<'a> Placer<'a> {
    fn new(top: &'a Path) -> Result<Placer<'a>, String> {
        std::fs::create_dir_all(top.parent().unwrap_or(top))
            .and_then(|()| std::fs::create_dir(top))
            .map_err(|e| format!("{}: {e}", top.display()))?;
        Ok(Placer {
            top,
            made: BTreeSet::new(),
            together: Vec::new(),
        })
    }

    /// `path` put by `put`, which must fail where the file is already there.
    fn place(
        &mut self,
        path: &str,
        put: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> Result<(), String> {
        let done = self.parents(path).and_then(|()| put(&self.top.join(path)));
        match done {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                self.together.push(format!(
                    "{}: another path of the same tree has this name on this disk, not written",
                    path.replace('\n', " ")
                ));
                Ok(())
            }
            other => other.map_err(|e| format!("{path}: {e}")),
        }
    }

    fn parents(&mut self, path: &str) -> std::io::Result<()> {
        for (at, _) in path.match_indices('/') {
            let dir = &path[..at];
            if !self.made.contains(dir) {
                std::fs::create_dir(self.top.join(dir))?;
                self.made.insert(dir.to_string());
            }
        }
        Ok(())
    }
}

/// `commit`'s files written below `trees/<commit>` (kept from an earlier review of it: a commit's
/// files do not change), what of its tree a review does not write, and what fell together with
/// another path of it.
fn laid_out(
    repo: &Path,
    commit: &str,
    trees: &Path,
    turn: &Turn<'_>,
) -> Result<(PathBuf, Vec<String>, Vec<String>), String> {
    let dir = trees.join(commit);
    let (blobs, refused) = listed(repo, commit)?;
    if let Some(together) = together(&dir) {
        return Ok((dir, refused, together));
    }
    let staging = trees.join(format!("{commit}.part-{}", std::process::id()));
    absent(&staging)?;
    let mut placer = Placer::new(&staging)?;
    if let Err(why) = write_blobs(repo, &blobs, &mut placer, turn) {
        let _ = absent(&staging);
        return Err(why);
    }
    let together = placer.together;
    let mut done = commit.to_string();
    for t in &together {
        done.push('\n');
        done.push_str(t);
    }
    let mark = staging.join(DONE);
    written(&mark, done.as_bytes()).map_err(|e| format!("{}: {e}", mark.display()))?;
    if dir.exists() {
        // A side another review left half made (no DONE): set aside, never written into.
        let aside = trees.join(format!("{commit}.old-{}", std::process::id()));
        std::fs::rename(&dir, &aside).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::rename(&staging, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok((dir, refused, together))
}

/// What fell together in the side at `dir`, if it was written whole.
fn together(dir: &Path) -> Option<Vec<String>> {
    let done = std::fs::read_to_string(dir.join(DONE)).ok()?;
    Some(done.lines().skip(1).map(str::to_string).collect())
}

/// The file below each side's directory that says it was written whole: what the side is, then a
/// line for each path that fell together with another.
pub(crate) const DONE: &str = ".orbatlas-review";

/// Each `(object, path)` put by `placer`, read from the repository by `git cat-file --batch`.
fn write_blobs(
    repo: &Path,
    blobs: &[(String, String)],
    placer: &mut Placer<'_>,
    turn: &Turn<'_>,
) -> Result<(), String> {
    let mut objects = Objects::open(repo)?;
    let mut stdin = objects.asks.take().ok_or("git cat-file: no input")?;
    let asked: Vec<String> = blobs.iter().map(|(o, _)| o.clone()).collect();
    let writer = std::thread::spawn(move || {
        for o in asked {
            if writeln!(stdin, "{o}").is_err() {
                return;
            }
        }
    });
    let mut done = Ok(());
    for (object, path) in blobs {
        done = turn.go_on();
        if done.is_err() {
            break;
        }
        let bytes = match objects.next(object) {
            Ok(b) => b,
            Err(e) => {
                done = Err(format!("{path}: {e}"));
                break;
            }
        };
        done = placer.place(path, |to| written(to, &bytes));
        if done.is_err() {
            break;
        }
    }
    // Ended first: a writer still writing sees its reader gone.
    drop(objects);
    let _ = writer.join();
    done
}

/// The repository's blobs, asked one at a time of one `git cat-file --batch`.
struct Objects {
    child: Child,
    asks: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
}

impl Objects {
    fn open(repo: &Path) -> Result<Objects, String> {
        let mut c = git();
        c.arg("--git-dir").arg(repo).args(["cat-file", "--batch"]);
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = c.started().map_err(|e| format!("git cat-file: {e}"))?;
        let asks = child.stdin.take();
        let answers = child.stdout.take().ok_or("git cat-file: no output")?;
        Ok(Objects {
            child,
            asks,
            answers: BufReader::new(answers),
        })
    }

    /// The answer to the next object asked, `object`.
    fn next(&mut self, object: &str) -> Result<Vec<u8>, String> {
        let mut head = String::new();
        if self
            .answers
            .read_line(&mut head)
            .map_err(|e| e.to_string())?
            == 0
        {
            return Err("git cat-file ended before it".into());
        }
        let words: Vec<&str> = head.split_whitespace().collect();
        let size = match words.as_slice() {
            [o, "blob", n] if *o == object => n.parse::<usize>().map_err(|e| e.to_string())?,
            _ => return Err(format!("git cat-file: {}", head.trim())),
        };
        let mut bytes = vec![0; size + 1];
        self.answers
            .read_exact(&mut bytes)
            .map_err(|e| e.to_string())?;
        bytes.pop();
        Ok(bytes)
    }

    fn blob(&mut self, object: &str) -> Result<Vec<u8>, String> {
        let asks = self.asks.as_mut().ok_or("git cat-file: no input")?;
        writeln!(asks, "{object}")
            .and_then(|()| asks.flush())
            .map_err(|e| format!("git cat-file: {e}"))?;
        self.next(object)
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `git <args>` in the bare `repo`, given `lines` on its input: its output.
fn told(repo: &Path, args: &[&str], lines: Vec<String>) -> Result<Vec<u8>, String> {
    let mut c = git();
    c.arg("--git-dir").arg(repo).args(args);
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.started().map_err(|e| format!("git: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("git: no input")?;
    let writer = std::thread::spawn(move || {
        for l in lines {
            if writeln!(stdin, "{l}").is_err() {
                return;
            }
        }
    });
    let out = child.wait_with_output().map_err(|e| format!("git: {e}"))?;
    let _ = writer.join();
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.first().copied().unwrap_or(""),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// A commit of a pull request: its message, and what it changes from its first parent.
struct Commit {
    id: String,
    parent: Option<String>,
    message: String,
    files: Vec<Touched>,
}

/// The commits of `base..head`, the oldest first.
fn commits(repo: &Path, base: &str, head: &str) -> Result<Vec<Commit>, String> {
    let log = run(
        repo,
        true,
        &[
            "log",
            "--reverse",
            "--topo-order",
            "--no-show-signature",
            "-z",
            "--format=%H %P%x00%B",
            &format!("{base}..{head}"),
        ],
    )?;
    let mut out = Vec::new();
    let mut parts = log.split(|b| *b == 0);
    while let (Some(ids), Some(message)) = (parts.next(), parts.next()) {
        let ids = String::from_utf8_lossy(ids);
        let mut ids = ids.split_whitespace().map(str::to_string);
        let id = ids.next().ok_or("git log named no commit")?;
        out.push(Commit {
            id,
            parent: ids.next(),
            message: text(message.to_vec()),
            files: Vec::new(),
        });
    }
    let asked = out
        .iter()
        .map(|c| match &c.parent {
            Some(p) => format!("{} {p}", c.id),
            None => c.id.clone(),
        })
        .collect();
    let diffs = told(
        repo,
        &[
            "diff-tree",
            "--stdin",
            "--root",
            "--always",
            "-r",
            "--raw",
            "-z",
            "--no-renames",
        ],
        asked,
    )?;
    // Each commit's name, then its entries, each `:<modes, blobs, status>` and its path.
    let mut parts = diffs.split(|b| *b == 0).filter(|p| !p.is_empty());
    let mut at = None;
    while let Some(part) = parts.next() {
        if part.starts_with(b":") {
            let path = parts.next().ok_or("git diff-tree ended in an entry")?;
            let i: usize = at.ok_or("git diff-tree named no commit")?;
            out[i].files.extend(one_touched(part, path));
        } else {
            let next = at.map_or(0, |i| i + 1);
            if out.get(next).is_none_or(|c| c.id.as_bytes() != part) {
                return Err("git diff-tree answered another commit".into());
            }
            at = Some(next);
        }
    }
    if at.map_or(0, |i| i + 1) != out.len() {
        return Err("git diff-tree left commits out".into());
    }
    Ok(out)
}

/// git's name of a tree with nothing in it.
const NO_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

/// The measured/ of each commit, as a directory that holds it. A pull request seldom changes
/// measured/, so nearly every commit has that of a side already laid out. For one that has
/// neither's, its tree is made beside the sides, each file the base has too a link to the base's:
/// two at most, a commit's and its parent's, whatever the number of commits, and gone with this.
struct Measured<'a> {
    repo: &'a Path,
    objects: Objects,
    sides: [(String, &'a Path); 2],
    /// The tree of each commit read, by commit.
    trees: BTreeMap<String, String>,
    /// The base's measured/, each path with its blob, read when the first tree is made.
    base: Option<BTreeMap<String, String>>,
    made: Vec<Made>,
    below: &'a Path,
}

impl<'a> Measured<'a> {
    fn new(
        repo: &'a Path,
        sides: &'a Sides,
        commits: &[Commit],
        below: &'a Path,
    ) -> Result<Measured<'a>, String> {
        let mut names: Vec<String> = vec![sides.base.clone(), sides.head.clone()];
        for c in commits {
            names.push(c.id.clone());
            names.extend(c.parent.clone());
        }
        names.sort();
        names.dedup();
        let said = told(
            repo,
            &["cat-file", "--batch-check"],
            names.iter().map(|c| format!("{c}:measured")).collect(),
        )?;
        let said = String::from_utf8_lossy(&said).to_string();
        let trees: BTreeMap<String, String> = names
            .into_iter()
            .zip(said.lines())
            .map(|(commit, l)| {
                let words: Vec<&str> = l.split_whitespace().collect();
                let tree = match words.as_slice() {
                    [tree, "tree", _] => *tree,
                    _ => NO_TREE,
                };
                (commit, tree.to_string())
            })
            .collect();
        let of = |commit: &str| trees.get(commit).cloned().unwrap_or(NO_TREE.into());
        Ok(Measured {
            repo,
            objects: Objects::open(repo)?,
            sides: [
                (of(&sides.base), sides.base_dir.as_path()),
                (of(&sides.head), sides.head_dir.as_path()),
            ],
            trees,
            base: None,
            made: Vec::new(),
            below,
        })
    }

    /// The tree of `commit`'s measured/; that of no commit is empty.
    fn tree(&self, commit: Option<&str>) -> String {
        commit
            .and_then(|c| self.trees.get(c))
            .cloned()
            .unwrap_or(NO_TREE.into())
    }

    /// The directory whose measured/ is `tree`, `beside` still being read.
    fn dir(&mut self, tree: &str, beside: &str) -> Result<PathBuf, String> {
        if let Some((_, dir)) = self.sides.iter().find(|(t, _)| t == tree) {
            return Ok(dir.to_path_buf());
        }
        if let Some(made) = self.made.iter().find(|m| m.tree == tree) {
            return Ok(made.dir.clone());
        }
        self.made.retain(|m| m.tree == beside);
        let (base_tree, base_dir) = self.sides[0].clone();
        let links = match self.base.take() {
            Some(links) => links,
            // Where two paths of the base are one name on this disk, a path does not say which
            // file is there: none is linked.
            None if together(base_dir).is_none_or(|t| !t.is_empty()) => BTreeMap::new(),
            None => {
                let (blobs, _) = listed(self.repo, &base_tree)?;
                blobs.into_iter().map(|(o, path)| (path, o)).collect()
            }
        };
        let made = Made::new(self.below, tree)?;
        let top = made.dir.join("measured");
        let mut placer = Placer::new(&top)?;
        for (object, path) in listed(self.repo, tree)?.0 {
            let from = base_dir.join("measured").join(&path);
            if links.get(&path) == Some(&object) {
                let mut linked = true;
                placer.place(&path, |to| match std::fs::hard_link(&from, to) {
                    Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                        linked = false;
                        Ok(())
                    }
                    other => other,
                })?;
                if linked {
                    continue;
                }
            }
            let bytes = self.objects.blob(&object)?;
            placer.place(&path, |to| written(to, &bytes))?;
        }
        self.base = Some(links);
        let dir = made.dir.clone();
        self.made.push(made);
        Ok(dir)
    }
}

/// A tree of measured/ made for a history, in a directory of its own that goes with it.
struct Made {
    tree: String,
    dir: PathBuf,
    /// Locked while this process reads the directory: one whose lock is free was left by a
    /// process that ended in the middle.
    _held: File,
}

/// Whether the file at `path` is the open `file` itself, not another put there since.
fn is_at(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(open), Ok(there)) = (file.metadata(), std::fs::symlink_metadata(path)) else {
        return false;
    };
    (open.dev(), open.ino()) == (there.dev(), there.ino())
}

/// What a [`Made`]'s directory is called, before its process and its number, and its lock.
const MADE: &str = "history-";
const HELD: &str = ".held";

impl Made {
    fn new(below: &Path, tree: &str) -> Result<Made, String> {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        loop {
            let n = NUMBER.fetch_add(1, Ordering::Relaxed);
            let dir = below.join(format!("{MADE}{}-{n}", std::process::id()));
            match std::fs::create_dir(&dir) {
                // Left by an earlier process of the same number: never read, never written into.
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                other => other.map_err(|e| format!("{}: {e}", dir.display()))?,
            }
            let at = dir.join(HELD);
            let held = File::create_new(&at).map_err(|e| format!("{}: {e}", at.display()))?;
            // Another process can only take the directory for one left behind before it is locked.
            if matches!(held.try_lock(), Err(TryLockError::WouldBlock)) || !at.exists() {
                continue;
            }
            return Ok(Made {
                tree: tree.to_string(),
                dir,
                _held: held,
            });
        }
    }

    /// The directories below `below` whose process ended without taking them away, taken away:
    /// only one named as [`Made::new`] names it, with its lock there and free. What it holds is
    /// links and files of its own, so nothing else of the cache goes with it.
    fn sweep(below: &Path) {
        for entry in std::fs::read_dir(below).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let numbers = name.strip_prefix(MADE).and_then(|n| n.split_once('-'));
            let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
            if !numbers.is_some_and(|(pid, n)| number(pid) && number(n))
                || !entry.file_type().is_ok_and(|t| t.is_dir())
            {
                continue;
            }
            let Ok(held) = File::open(entry.path().join(HELD)) else {
                continue;
            };
            // The lock is of the file opened: by now another process can have taken that directory
            // away and made one of the same name.
            if held.try_lock().is_ok() && is_at(&held, &entry.path().join(HELD)) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Each commit's entries, read by the same reader as the whole review. Walking oldest first
/// identifies the last commit that changes each function even when functions share a file.
pub(super) type CommitEntries = (String, String, super::entries::Changes);

/// What each commit of the pull request changes from its first parent, the oldest first. The files
/// a commit changes are read from git's objects and measured/ from a side that has the same
/// ([`Measured`]): no commit is laid out, and what this writes does not grow with their number.
/// `stop` is asked before each commit.
pub(super) fn history(
    root: &Path,
    cache: &Path,
    sides: &Sides,
    store: Option<&Path>,
    stop: &dyn Fn() -> Result<(), String>,
) -> Result<Vec<CommitEntries>, String> {
    use super::entries::{self, Reader, Side};
    let repo = bare(cache, root)?;
    let below = sides.head_dir.parent().ok_or("review tree has no parent")?;
    let commits = commits(&repo, &sides.base, &sides.head)?;
    Made::sweep(below);
    let mut measured = Measured::new(&repo, sides, &commits, below)?;
    let mut reader = Reader::new(store);
    let mut out = Vec::new();
    for commit in commits {
        stop()?;
        let mut texts = [BTreeMap::new(), BTreeMap::new()];
        for t in &commit.files {
            if !entries::reads(&t.file.path) {
                continue;
            }
            for (side, blob) in texts.iter_mut().zip([&t.old, &t.new]) {
                if let Some(blob) = blob {
                    side.insert(
                        t.file.path.clone(),
                        (blob.clone(), measured.objects.blob(blob)?),
                    );
                }
            }
        }
        let (was, is) = (
            measured.tree(commit.parent.as_deref()),
            measured.tree(Some(&commit.id)),
        );
        let before = measured.dir(&was, &is)?;
        let after = measured.dir(&is, &was)?;
        reader.only(&[&was, &is]);
        let files: Vec<ChangedFile> = commit.files.into_iter().map(|t| t.file).collect();
        let [old, new] = &texts;
        let changes = reader.changes(
            &Side::of_commit(&before, &was, old),
            &Side::of_commit(&after, &is, new),
            &files,
        );
        out.push((commit.id, commit.message, changes));
    }
    Ok(out)
}

/// The history as it was read before atl-107.64, each commit and its parent laid out whole: what a
/// test holds [`history`] to.
#[cfg(test)]
pub(super) fn history_laid_out(
    root: &Path,
    cache: &Path,
    sides: &Sides,
    store: Option<&Path>,
) -> Result<Vec<CommitEntries>, String> {
    let repo = bare(cache, root)?;
    let trees = cache.join("laid-out");
    let turn = Turn::first(&|| Ok(()));
    let commits = text(run(
        &repo,
        true,
        &[
            "rev-list",
            "--reverse",
            "--topo-order",
            &format!("{}..{}", sides.base, sides.head),
        ],
    )?);
    let mut out = Vec::new();
    for commit in commits.lines() {
        let parent = text(run(&repo, true, &["rev-parse", &format!("{commit}^1")])?);
        let message = text(run(&repo, true, &["show", "-s", "--format=%B", commit])?);
        let (before, _, _) = laid_out(&repo, &parent, &trees, &turn)?;
        let (after, _, _) = laid_out(&repo, commit, &trees, &turn)?;
        let files = changed(&repo, &parent, commit)?;
        out.push((
            commit.to_string(),
            message,
            super::entries::changes(&before, &after, &files, store),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_is_a_number_a_directory_or_a_name_never_an_option() {
        assert_eq!(from("12"), Ok(From::Pull(12)));
        assert_eq!(from("#12"), Ok(From::Pull(12)));
        assert_eq!(from("feature/x"), Ok(From::Local("feature/x".into())));
        let here = std::env::temp_dir();
        assert!(matches!(
            from(&here.display().to_string()),
            Ok(From::Clone(_))
        ));
        // Control: what git would read as an option, and nothing at all, are refused.
        assert!(from("--upload-pack=touch x").is_err());
        assert!(from("  ").is_err());
        assert!(from("a b").is_err());
    }

    #[test]
    fn a_locked_file_is_told_from_another_put_at_its_path() {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let path = dir.join(HELD);
        let held = File::create_new(&path).unwrap();
        held.try_lock().unwrap();
        // Control: the file itself is at its path until it is replaced.
        assert!(is_at(&held, &path));
        std::fs::remove_file(&path).unwrap();
        assert!(!is_at(&held, &path));
        File::create_new(&path).unwrap();
        assert!(!is_at(&held, &path));
    }

    #[test]
    fn only_plain_paths_are_written() {
        assert!(writable("names/libSceTiny.yaml"));
        // Control: a path out of the side's directory, or into a repository's own, is not.
        for bad in [
            "../x",
            "names/../../x",
            ".git/hooks/pre-commit",
            "a/.GIT/x",
            "",
            "a//b",
        ] {
            assert!(!writable(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod remote_tests {
    use super::*;

    #[test]
    fn why_git_failed_is_told_without_its_progress() {
        let said = "remote: Enumerating objects: 9, done.\nremote: Counting objects: 10% (1/9)\r\
                    remote: Counting objects: 100% (9/9), done.\nReceiving objects: 20% (2/9)\r\
                    remote: Repository not found.\nfatal: the remote end hung up";
        let why = "remote: Repository not found.\nfatal: the remote end hung up";
        assert_eq!(failure(said), why);
    }

    #[test]
    fn the_ssh_of_the_person_is_kept_and_asks_nothing() {
        let batch = |command: &str| Some(format!("{command} -oBatchMode=yes"));
        assert_eq!(ssh(""), batch("ssh"));
        let own = "/usr/bin/ssh -i synthetic";
        assert_eq!(ssh(own), batch(own));
        // Control: another program may not know the option.
        assert_eq!(ssh("plink -batch"), None);
    }
}
