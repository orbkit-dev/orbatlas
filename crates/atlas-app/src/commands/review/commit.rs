// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-72: a commit made from the working tree's review, by git in the project's repository as
//! the person: his identity and his configuration, his hooks run (never `--no-verify`), the message
//! as the review gives it or as he edited it, and nothing added to it (no trailer of any tool).
//! Only the files the review read are committed (`git commit --only`), so whatever else is staged
//! stays staged and uncommitted. Each commit is made on the one before it: HEAD moved under it is
//! refused before git is asked.
//!
//! git runs without the GIT_* variables of this process (atlas_shared::git); `env` is what a test
//! gives it beside (its own HOME, fixed dates), nothing for the person. ATL-107.5 supplies an
//! explicit model author for one job through this same path, retaining the person's committer
//! and hooks.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use atlas_external::program::Program;

use atlas_api::Committed;

/// git in `root`, as the person, with `env` beside; pathspecs read literally.
fn git(root: &Path, env: &[(String, String)]) -> Command {
    let mut c = atlas_shared::git::git();
    c.envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    c.arg("--literal-pathspecs").arg("-C").arg(root);
    c.stdin(Stdio::null());
    c
}

/// What git said on failing, its last lines.
fn said(out: &std::process::Output) -> String {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

/// The commit HEAD is at, or why not.
pub(crate) fn head(root: &Path, env: &[(String, String)]) -> Result<String, String> {
    let out = git(root, env)
        .args(["rev-parse", "--verify", "HEAD^{commit}"])
        .answered()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!("git rev-parse: {}", said(&out)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Each `(message, files)` committed in turn at `root`, the first on `on` (the HEAD the review
/// was made on): `line` told each. The commits made, or why the next was not, with the ones made
/// before it said.
pub(crate) fn commit(
    root: &Path,
    env: &[(String, String)],
    on: &str,
    commits: &[(String, Vec<String>)],
    line: &mut dyn FnMut(String),
) -> Result<Vec<Committed>, String> {
    let mut made: Vec<Committed> = Vec::new();
    let mut parent = on.to_string();
    let failed = |made: &[Committed], why: String| {
        if made.is_empty() {
            why
        } else {
            let listed: Vec<String> = made
                .iter()
                .map(|c| format!("{} {}", super::git::short(&c.commit), c.subject))
                .collect();
            format!(
                "{why}; {} commit(s) made before it: {}",
                made.len(),
                listed.join("; ")
            )
        }
    };
    for (message, files) in commits {
        let now = head(root, env).map_err(|e| failed(&made, e))?;
        if now != parent {
            return Err(failed(
                &made,
                format!(
                    "HEAD moved: it is {}, not {}; nothing more is committed",
                    super::git::short(&now),
                    super::git::short(&parent)
                ),
            ));
        }
        let subject = message.lines().next().unwrap_or_default().to_string();
        line(format!("committing {} file(s): {subject}", files.len()));
        let out = git(root, env)
            .args(["add", "--all", "--"])
            .args(files)
            .answered()
            .map_err(|e| format!("git: {e}"))?;
        if !out.status.success() {
            return Err(failed(&made, format!("git add: {}", said(&out))));
        }
        let mut c = git(root, env);
        c.args(["commit", "--quiet", "--only", "--file", "-", "--"])
            .args(files)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.started().map_err(|e| format!("git: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(message.as_bytes())
                .map_err(|e| format!("git commit: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("git commit: {e}"))?;
        if !out.status.success() {
            return Err(failed(
                &made,
                format!("git commit refused it: {}", said(&out)),
            ));
        }
        let commit = head(root, env).map_err(|e| failed(&made, e))?;
        line(format!("committed {}", super::git::short(&commit)));
        made.push(Committed {
            commit: commit.clone(),
            subject,
            files: files.len(),
        });
        parent = commit;
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A repository of its own in a temporary directory, as a person's: his identity in its
    /// configuration, HOME a directory of the test's (so no configuration of the machine's is
    /// read), and every GIT_* of this process cleared (atlas_shared::git).
    struct Repo {
        root: PathBuf,
        _temp: atlas_testkit::temp::TempDir,
        env: Vec<(String, String)>,
    }

    impl Repo {
        fn new(_name: &str) -> Repo {
            let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
            let (root, home) = (dir.join("repo"), dir.join("home"));
            std::fs::create_dir_all(&root).expect("mkdir");
            std::fs::create_dir_all(&home).expect("mkdir");
            let h = home.display().to_string();
            let env = vec![
                ("HOME".to_string(), h.clone()),
                ("XDG_CONFIG_HOME".to_string(), h),
                ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
            ];
            let r = Repo {
                root,
                env,
                _temp: dir,
            };
            r.git(&["init", "--quiet", "-b", "main"]);
            r.git(&["config", "user.name", "Ann Owner"]);
            r.git(&["config", "user.email", "ann@example.invalid"]);
            r.git(&["config", "commit.gpgsign", "false"]);
            r.write("names/libA.yaml", "a: 1\n");
            r.write("names/libB.yaml", "b: 1\n");
            r.write("README.md", "readme\n");
            r.git(&["add", "--all"]);
            r.git(&["commit", "--quiet", "-m", "start"]);
            r
        }

        fn git(&self, args: &[&str]) -> String {
            let out = git(&self.root, &self.env).args(args).output().expect("git");
            assert!(out.status.success(), "git {args:?}: {}", said(&out));
            String::from_utf8_lossy(&out.stdout).to_string()
        }

        fn write(&self, path: &str, text: &str) {
            let p = self.root.join(path);
            std::fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
            std::fs::write(p, text).expect("write");
        }

        fn hook(&self, name: &str, body: &str) {
            let p = self.root.join(".git/hooks").join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).expect("hook");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755))
                    .expect("chmod");
            }
        }

        fn head(&self) -> String {
            head(&self.root, &self.env).expect("HEAD")
        }
    }

    fn files(f: &[&str]) -> Vec<String> {
        f.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_working_tree_s_changes_are_the_data_s_and_what_is_outside_is_apart() {
        let r = Repo::new("changes");
        r.write("names/libA.yaml", "a: 2\n");
        r.write("names/libC.yaml", "c: 1\n");
        r.write("README.md", "changed\n");
        r.write("scratch.txt", "an untracked file outside the data\n");
        let c = super::super::git::working_changes(&r.root).expect("read");
        let paths: Vec<&str> = c.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["names/libA.yaml", "names/libC.yaml"]);
        assert_eq!(c.outside, vec!["README.md"]);
        assert_eq!(c.head, r.head());
        // Control: what is changed again changes the digest; the same files keep it.
        let again = super::super::git::working_changes(&r.root).expect("read");
        assert_eq!(again.key(), c.key());
        r.write("names/libC.yaml", "c: 2\n");
        let other = super::super::git::working_changes(&r.root).expect("read");
        assert_ne!(other.key(), c.key());
        // Nothing was staged by reading.
        assert_eq!(r.git(&["diff", "--cached", "--name-only"]), "");
    }

    #[test]
    fn a_commit_runs_the_person_s_hooks_as_him_and_holds_only_its_files() {
        let r = Repo::new("hooks");
        let marker = r.root.join(".git/pre-commit-ran");
        r.hook("pre-commit", &format!("touch '{}'", marker.display()));
        r.write("names/libA.yaml", "a: 2\n");
        r.write("names/libB.yaml", "b: 2\n");
        r.write("names/libC.yaml", "c: 1\n");
        // Staged by the person before: it stays staged and is not committed.
        r.write("README.md", "staged\n");
        r.git(&["add", "README.md"]);
        let on = r.head();
        let message = "data: libA and libC\n\nPS4 libA: 1 named\n".to_string();
        let made = commit(
            &r.root,
            &r.env,
            &on,
            &[(
                message.clone(),
                files(&["names/libA.yaml", "names/libC.yaml"]),
            )],
            &mut |_| {},
        )
        .expect("committed");
        assert_eq!(made.len(), 1);
        assert_eq!(made[0].subject, "data: libA and libC");
        assert!(marker.is_file(), "the person's pre-commit hook ran");
        let author = r.git(&["log", "-1", "--format=%an <%ae>"]);
        assert_eq!(author.trim(), "Ann Owner <ann@example.invalid>");
        let held = r.git(&["show", "--name-only", "--format=", "HEAD"]);
        assert_eq!(held.trim(), "names/libA.yaml\nnames/libC.yaml");
        assert_eq!(
            r.git(&["diff", "--cached", "--name-only"]).trim(),
            "README.md"
        );
        assert_eq!(r.git(&["diff", "--name-only"]).trim(), "names/libB.yaml");
        // The message is the one given, and git reads no trailer in it.
        let body = r.git(&["log", "-1", "--format=%B"]);
        assert_eq!(body.trim_end(), message.trim_end());
        let trailers = |text: &str| {
            let mut c = git(&r.root, &r.env);
            c.args(["interpret-trailers", "--parse"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            let mut child = c.spawn().expect("git");
            child
                .stdin
                .take()
                .expect("stdin")
                .write_all(text.as_bytes())
                .expect("write");
            String::from_utf8_lossy(&child.wait_with_output().expect("git").stdout).to_string()
        };
        assert_eq!(trailers(&body), "");
        // Control: a message carrying a co-author's trailer is read as one.
        let with = format!("{body}\nCo-Authored-By: Some Tool <tool@example.invalid>\n");
        assert!(trailers(&with).contains("Co-Authored-By"));
    }

    #[test]
    fn a_hook_that_refuses_refuses_the_commit_and_nothing_is_committed() {
        let r = Repo::new("refused");
        r.hook("pre-commit", "echo 'the hook says no' >&2; exit 1");
        r.write("names/libA.yaml", "a: 2\n");
        let on = r.head();
        let why = commit(
            &r.root,
            &r.env,
            &on,
            &[("data: libA".into(), files(&["names/libA.yaml"]))],
            &mut |_| {},
        )
        .expect_err("refused");
        assert!(why.contains("the hook says no"), "{why}");
        assert_eq!(r.head(), on, "nothing committed");
        // Control: the same commit with the hook passing is made.
        r.hook("pre-commit", "exit 0");
        let made = commit(
            &r.root,
            &r.env,
            &on,
            &[("data: libA".into(), files(&["names/libA.yaml"]))],
            &mut |_| {},
        )
        .expect("committed");
        assert_eq!(r.head(), made[0].commit);
    }

    #[test]
    fn one_commit_per_library_and_head_moved_refuses_the_next() {
        let r = Repo::new("split");
        r.write("names/libA.yaml", "a: 2\n");
        r.write("names/libB.yaml", "b: 2\n");
        let on = r.head();
        let asked = [
            ("data: PS4 libA".to_string(), files(&["names/libA.yaml"])),
            ("data: PS4 libB".to_string(), files(&["names/libB.yaml"])),
        ];
        let made = commit(&r.root, &r.env, &on, &asked, &mut |_| {}).expect("committed");
        assert_eq!(made.len(), 2);
        let log = r.git(&["log", "--format=%s", "-3"]);
        assert_eq!(log, "data: PS4 libB\ndata: PS4 libA\nstart\n");
        for (c, f) in made.iter().zip(["names/libA.yaml", "names/libB.yaml"]) {
            let held = r.git(&["show", "--name-only", "--format=", &c.commit]);
            assert_eq!(held.trim(), f);
        }
        // Control: asked on a HEAD that is no longer HEAD, nothing is committed.
        r.write("names/libA.yaml", "a: 3\n");
        let now = r.head();
        let why = commit(
            &r.root,
            &r.env,
            &on,
            &[("data: again".into(), files(&["names/libA.yaml"]))],
            &mut |_| {},
        )
        .expect_err("HEAD moved");
        assert!(why.contains("HEAD moved"), "{why}");
        assert_eq!(r.head(), now);
    }
}
