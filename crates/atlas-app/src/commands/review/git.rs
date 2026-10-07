// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pull request fetched and laid out (ATL-51): its head fetched into a bare repository of the
//! review cache (`git fetch <remote> pull/<n>/head`, or a branch or commit of the project's own
//! repository, or another clone's HEAD), the merge base with the project's HEAD found there, and
//! each side's files written under the cache by this code from git's objects. The person's working
//! tree is only read (its HEAD, its remote); nothing is written into it.
//!
//! ⚠ What the pull request holds is data: git runs with every GIT_* variable of this process
//! cleared (atlas_shared::git), its hooks pointed at nothing, and checks nothing out. A tree is
//! written file by file from `git cat-file`: a symbolic link, a submodule, or a path through `..`
//! or `.git` is never written, and is reported.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use atlas_api::ChangedFile;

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
    let out = c.args(args).output().map_err(|e| format!("git: {e}"))?;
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

/// The two sides of a pull request, laid out.
#[derive(Debug, Clone)]
pub(crate) struct Sides {
    pub base: String,
    pub head: String,
    pub base_dir: PathBuf,
    pub head_dir: PathBuf,
    /// Every file it changes.
    pub files: Vec<ChangedFile>,
    /// What was not written of the head's tree, and why: a link, a submodule, a path refused.
    pub refused: Vec<String>,
}

/// The bare repository a project's reviews fetch into, under `cache`: one per project, named by
/// the project's path.
fn bare(cache: &Path, root: &Path) -> Result<PathBuf, String> {
    let key = &atlas_shared::sha256(root.display().to_string().as_bytes())[..16];
    let dir = cache.join(key).join("repo.git");
    if !dir.join("HEAD").is_file() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut c = git();
        let out = c
            .args(["init", "--bare", "--quiet"])
            .arg(&dir)
            .output()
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

/// The pull request `pr` of the project at `root` (the top of its git repository), fetched into
/// the review cache `cache`, its merge base with the project's HEAD found, and both sides written
/// under the cache. `line` is told each step.
pub(crate) fn fetch(
    root: &Path,
    pr: &str,
    cache: &Path,
    line: &mut dyn FnMut(String),
) -> Result<Sides, String> {
    let from = from(pr)?;
    let top = run(root, false, &["rev-parse", "--show-toplevel"])
        .map(text)
        .map_err(|_| {
            "the project is not a git repository: a review needs its history".to_string()
        })?;
    let same = |a: &Path, b: &Path| a.canonicalize().ok() == b.canonicalize().ok();
    if !same(Path::new(&top), root) {
        return Err(
            "the project is not the top of its git repository: a review reads its history".into(),
        );
    }
    let tip = text(run(
        root,
        false,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?);
    let repo = bare(cache, root)?;
    let root_arg = root.display().to_string();
    // The project's HEAD, which the merge base is found from.
    run(
        &repo,
        true,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            &root_arg,
            &format!("+{tip}:refs/review/tip"),
        ],
    )?;
    let (source, refspec, said) = match &from {
        From::Pull(n) => {
            let url = run(root, false, &["remote", "get-url", "origin"])
                .map(text)
                .map_err(|_| {
                    format!(
                        "the project has no remote origin, so no pull request {n}: give a branch, a \
                         commit or another clone's path"
                    )
                })?;
            (
                url,
                format!("+pull/{n}/head:refs/review/head"),
                format!("pull request {n} of origin"),
            )
        }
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
            (
                root_arg.clone(),
                format!("+{commit}:refs/review/head"),
                format!("{r} of the project"),
            )
        }
        From::Clone(p) => (
            p.display().to_string(),
            "+HEAD:refs/review/head".to_string(),
            "another clone's HEAD".to_string(),
        ),
    };
    line(format!("fetching {said}"));
    run(
        &repo,
        true,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-write-fetch-head",
            "--end-of-options",
            &source,
            &refspec,
        ],
    )?;
    let head = text(run(
        &repo,
        true,
        &["rev-parse", "--verify", "refs/review/head^{commit}"],
    )?);
    let base = text(
        run(
            &repo,
            true,
            &["merge-base", "refs/review/tip", "refs/review/head"],
        )
        .map_err(|_| "the pull request shares no history with the project's HEAD".to_string())?,
    );
    if !is_commit(&head) || !is_commit(&base) {
        return Err(format!("git named no commit: {head:?}, {base:?}"));
    }
    line(format!(
        "base {} (the merge base), head {}",
        short(&base),
        short(&head)
    ));
    let files = changed(&repo, &base, &head)?;
    let trees = cache.join(repo.parent().and_then(Path::file_name).unwrap_or_default());
    let (base_dir, _) = laid_out(&repo, &base, &trees)?;
    let (head_dir, refused) = laid_out(&repo, &head, &trees)?;
    Ok(Sides {
        base,
        head,
        base_dir,
        head_dir,
        files,
        refused,
    })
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
    let mut files = Vec::new();
    let mut parts = out.split(|b| *b == 0).filter(|p| !p.is_empty());
    while let Some(meta) = parts.next() {
        let meta = String::from_utf8_lossy(meta).to_string();
        let Some(path) = parts.next() else { break };
        let path = String::from_utf8_lossy(path).to_string();
        // :<old mode> <new mode> <old> <new> <status>
        let words: Vec<&str> = meta.trim_start_matches(':').split_whitespace().collect();
        let (mode, status) = match words.as_slice() {
            [_, new, _, _, status] => (*new, *status),
            _ => continue,
        };
        let status = match mode {
            "120000" => format!("{status} (a symbolic link)"),
            "160000" => format!("{status} (a submodule)"),
            _ => status.to_string(),
        };
        files.push(ChangedFile { status, path });
    }
    Ok(files)
}

/// Whether `path` of a tree may be written below a side's directory: every part a plain name.
fn writable(path: &str) -> bool {
    !path.is_empty()
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != ".." && !p.eq_ignore_ascii_case(".git"))
}

/// `commit`'s files written below `trees/<commit>` (kept from an earlier review of it: a commit's
/// files do not change), and what of its tree was not written.
fn laid_out(repo: &Path, commit: &str, trees: &Path) -> Result<(PathBuf, Vec<String>), String> {
    let dir = trees.join(commit);
    let listing = run(repo, true, &["ls-tree", "-r", "-z", "--full-tree", commit])?;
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
        if *kind != "blob" || !matches!(*mode, "100644" | "100755") {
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
    if dir.join(DONE).is_file() {
        return Ok((dir, refused));
    }
    let staging = trees.join(format!("{commit}.part-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    write_blobs(repo, &blobs, &staging)?;
    std::fs::write(staging.join(DONE), commit)
        .map_err(|e| format!("{}: {e}", staging.display()))?;
    if dir.exists() {
        // A side another review left half made (no DONE): set aside, never written into.
        let aside = trees.join(format!("{commit}.old-{}", std::process::id()));
        std::fs::rename(&dir, &aside).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::rename(&staging, &dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok((dir, refused))
}

/// The file below each side's directory that says it was written whole.
pub(crate) const DONE: &str = ".orbatlas-review";

/// Each `(object, path)` written below `dir`, read from the repository by `git cat-file --batch`.
fn write_blobs(repo: &Path, blobs: &[(String, String)], dir: &Path) -> Result<(), String> {
    let mut c = git();
    c.arg("--git-dir").arg(repo).args(["cat-file", "--batch"]);
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = c.spawn().map_err(|e| format!("git cat-file: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("git cat-file: no input")?;
    let asked: Vec<String> = blobs.iter().map(|(o, _)| o.clone()).collect();
    let writer = std::thread::spawn(move || {
        for o in asked {
            if writeln!(stdin, "{o}").is_err() {
                return;
            }
        }
    });
    let stdout = child.stdout.take().ok_or("git cat-file: no output")?;
    let mut out = BufReader::new(stdout);
    let mut done = Ok(());
    for (object, path) in blobs {
        let mut head = String::new();
        if out.read_line(&mut head).map_err(|e| e.to_string())? == 0 {
            done = Err(format!("git cat-file ended before {path}"));
            break;
        }
        let words: Vec<&str> = head.split_whitespace().collect();
        let size = match words.as_slice() {
            [o, "blob", n] if o == object => n.parse::<usize>().map_err(|e| e.to_string())?,
            _ => {
                done = Err(format!("git cat-file: {path}: {}", head.trim()));
                break;
            }
        };
        let mut bytes = vec![0; size + 1];
        out.read_exact(&mut bytes)
            .map_err(|e| format!("{path}: {e}"))?;
        bytes.pop();
        let to = dir.join(path);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&to, &bytes).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    let _ = writer.join();
    let _ = child.kill();
    let _ = child.wait();
    done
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
