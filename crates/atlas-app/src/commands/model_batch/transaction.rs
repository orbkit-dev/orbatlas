// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Write-ahead ownership for a model function's save and commit. Ordinary interactive saves
//! keep their partial-save behavior. Only the model coordinator enables this journal, on the
//! saving thread. Recovery never resets a branch or removes an unrecognized dirty file.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use atlas_external::program::Program;

use serde::{Deserialize, Serialize};

thread_local! {
    static ACTIVE: RefCell<Option<Journal>> = const { RefCell::new(None) };
}

pub(crate) fn is_active() -> bool {
    ACTIVE.with_borrow(Option::is_some)
}

#[derive(Debug, Serialize)]
pub struct WorktreeRefusal {
    pub worktree: PathBuf,
    pub files: Vec<PathBuf>,
    pub why: String,
}

impl std::fmt::Display for WorktreeRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: {}: {:?}",
            self.worktree.display(),
            self.why,
            self.files
        )
    }
}

#[derive(Deserialize, Serialize)]
struct Journal {
    root: PathBuf,
    head: String,
    files: BTreeMap<PathBuf, Option<String>>,
    temps: BTreeSet<PathBuf>,
}

fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = atlas_shared::git::git()
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(root)
        .args(args)
        .answered()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    Ok(out.stdout)
}

fn head(root: &Path) -> Result<String, String> {
    String::from_utf8(git(root, &["rev-parse", "HEAD"])?)
        .map(|s| s.trim().into())
        .map_err(|e| e.to_string())
}

fn journal_path(root: &Path) -> Result<PathBuf, String> {
    let path = git(root, &["rev-parse", "--absolute-git-dir"])?;
    let path = String::from_utf8(path).map_err(|e| e.to_string())?;
    Ok(Path::new(path.trim()).join("atlas-model-function.json"))
}

fn dirty(root: &Path) -> Result<BTreeSet<PathBuf>, String> {
    let mut paths = BTreeSet::new();
    for args in [
        vec!["diff", "HEAD", "--name-only", "--no-renames", "-z"],
        vec![
            "diff",
            "--cached",
            "HEAD",
            "--name-only",
            "--no-renames",
            "-z",
        ],
        vec!["ls-files", "--others", "-z"],
    ] {
        for bytes in git(root, &args)?
            .split(|b| *b == 0)
            .filter(|p| !p.is_empty())
        {
            let path = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
            paths.insert(PathBuf::from(path));
        }
    }
    Ok(paths)
}

fn digest(path: &Path) -> Result<Option<String>, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(meta) if meta.is_file() => atlas_shared::sha256_file(path).map(Some),
        Ok(_) => Err(format!("{} is not a regular file", path.display())),
        Err(e) => Err(e.to_string()),
    }
}

fn at_head(root: &Path, path: &Path) -> Result<Option<String>, String> {
    let path = path.to_str().ok_or("non-UTF-8 transaction path")?;
    let files = git(root, &["ls-tree", "--name-only", "HEAD", "--", path])?;
    if files.is_empty() {
        return Ok(None);
    }
    git(root, &["show", &format!("HEAD:{path}")]).map(|bytes| Some(atlas_shared::sha256(&bytes)))
}

fn in_index(root: &Path, path: &Path) -> Result<Option<String>, String> {
    let path = path.to_str().ok_or("non-UTF-8 transaction path")?;
    if git(root, &["ls-files", "--stage", "--", path])?.is_empty() {
        return Ok(None);
    }
    git(root, &["show", &format!(":{path}")]).map(|bytes| Some(atlas_shared::sha256(&bytes)))
}

impl Journal {
    fn verify_changes(&self, changed: &BTreeSet<PathBuf>) -> Result<(), String> {
        for file in changed {
            if self.temps.contains(file) {
                continue;
            }
            let expected = self
                .files
                .get(file)
                .ok_or_else(|| format!("unrecognized working-tree change: {}", file.display()))?;
            let original = at_head(&self.root, file)?;
            let actual = digest(&self.root.join(file))?;
            if actual != *expected && actual != original {
                return Err(format!(
                    "a journaled file changed outside the model write: {}",
                    file.display()
                ));
            }
            let staged = in_index(&self.root, file)?;
            if staged != *expected && staged != original {
                return Err(format!(
                    "a journaled file's index changed outside the model write: {}",
                    file.display()
                ));
            }
        }
        Ok(())
    }

    fn persist(&self) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::write_atomically_unjournaled(&journal_path(&self.root)?, &text)
            .map_err(|e| e.to_string())
    }
}

/// Restore only known transaction writes, after verifying the file and index.
fn restore(root: &Path, file: &Path, temporary: bool) -> Result<(), String> {
    let path = file.to_str().ok_or("non-UTF-8 transaction path")?;
    if !temporary && at_head(root, file)?.is_some() {
        git(
            root,
            &[
                "restore",
                "--source=HEAD",
                "--staged",
                "--worktree",
                "--",
                path,
            ],
        )?;
    } else {
        let full = root.join(file);
        if full.exists() {
            std::fs::remove_file(full).map_err(|e| e.to_string())?;
        }
        // A failed commit may have staged a newly created file.
        git(root, &["reset", "--quiet", "HEAD", "--", path])?;
    }
    Ok(())
}

/// Keep only the pre-save choice files. Report and restore all other journalled
/// changes after the review/commit gate validates them, before staging. Unknown owner work refuses.
pub(crate) fn retain_only(root: &Path, files: &BTreeSet<PathBuf>) -> Result<Vec<PathBuf>, String> {
    ACTIVE.with_borrow_mut(|active| {
        let journal = active.as_mut().ok_or("no active model write journal")?;
        let changed = dirty(root)?;
        journal.verify_changes(&changed)?;
        let excluded: Vec<_> = changed.difference(files).cloned().collect();
        for file in &excluded {
            restore(root, file, journal.temps.contains(file))?;
            if let Some(expected) = journal.files.get_mut(file) {
                *expected = at_head(root, file)?;
            }
        }
        journal.persist()?;
        Ok(excluded)
    })
}

/// A preflight for an existing model worktree, before opening its App or sending any request.
/// Interrupted writes are recoverable only while every changed file is still ours. Otherwise
/// return the paths and leave the entire tree and journal untouched for the owner.
pub fn prepare(root: &Path) -> Result<(), WorktreeRefusal> {
    let check = || -> Result<(), String> {
        let path = journal_path(root)?;
        if path.exists() {
            let journal: Journal =
                serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if journal.root != root.canonicalize().map_err(|e| e.to_string())?
                || journal
                    .files
                    .keys()
                    .chain(&journal.temps)
                    .any(|p| p.components().any(|c| !matches!(c, Component::Normal(_))))
            {
                return Err("invalid model write journal".into());
            }
            let now = head(root)?;
            // A crash after git committed but before journal removal retains that commit.
            if now != journal.head
                && (String::from_utf8(git(root, &["rev-parse", "HEAD^"])?)
                    .map_err(|e| e.to_string())?
                    .trim()
                    != journal.head
                    || journal
                        .files
                        .iter()
                        .any(|(p, hash)| at_head(root, p).as_ref() != Ok(hash)))
            {
                return Err("HEAD moved outside the journaled function".into());
            }
            let changed = dirty(root)?;
            journal.verify_changes(&changed)?;
            for file in changed {
                restore(root, &file, journal.temps.contains(&file))?;
            }
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        if !dirty(root)?.is_empty() {
            return Err("model worktree has changes outside this run".into());
        }
        Ok(())
    };
    check().map_err(|why| WorktreeRefusal {
        worktree: root.into(),
        files: dirty(root).unwrap_or_default().into_iter().collect(),
        why,
    })
}

/// Record ownership durably BEFORE replacing/deleting a file. The temporary file is ours even
/// if killed midway through writing it. Destination files must match the intended content at
/// recovery, so later owner edits are refused rather than discarded.
pub(crate) fn writing(path: &Path, bytes: Option<&[u8]>, atomic: bool) -> std::io::Result<()> {
    ACTIVE.with_borrow_mut(|active| {
        let Some(journal) = active else {
            return Ok(());
        };
        let relative = path
            .strip_prefix(&journal.root)
            .map_err(std::io::Error::other)?;
        if relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(std::io::Error::other("invalid model write path"));
        }
        // Verify each first write too, in case the file changed after preflight.
        if !journal.files.contains_key(relative)
            && digest(path).map_err(std::io::Error::other)?
                != at_head(&journal.root, relative).map_err(std::io::Error::other)?
        {
            return Err(std::io::Error::other(format!(
                "{} changed outside the model write",
                path.display()
            )));
        }
        if at_head(&journal.root, relative)
            .map_err(std::io::Error::other)?
            .is_none()
        {
            let ignored = atlas_shared::git::git()
                .arg("-C")
                .arg(&journal.root)
                .args(["check-ignore", "--quiet", "--"])
                .arg(relative)
                .ended()?;
            match ignored.code() {
                Some(1) => {}
                Some(0) => {
                    return Err(std::io::Error::other(format!(
                        "{} is ignored and cannot be committed",
                        path.display()
                    )))
                }
                _ => return Err(std::io::Error::other("git check-ignore failed")),
            }
        }
        journal
            .files
            .insert(relative.into(), bytes.map(atlas_shared::sha256));
        if atomic {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            journal
                .temps
                .insert(relative.with_file_name(format!(".{name}.saving-{}", std::process::id())));
        }
        journal.persist().map_err(std::io::Error::other)
    })
}

pub(crate) fn run<T>(root: &Path, action: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    prepare(root).map_err(|e| e.to_string())?;
    let journal = Journal {
        root: root.canonicalize().map_err(|e| e.to_string())?,
        head: head(root)?,
        files: BTreeMap::new(),
        temps: BTreeSet::new(),
    };
    journal.persist()?;
    ACTIVE.with_borrow_mut(|active| *active = Some(journal));
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE.with_borrow_mut(|active| *active = None);
        }
    }
    let guard = Guard;
    let result = action();
    drop(guard);
    // Both failure rollback and post-commit cleanup use HEAD. Publication is outside this scope.
    prepare(root).map_err(|e| {
        format!(
            "{}; recovery refused: {e}",
            result.as_ref().err().cloned().unwrap_or_default()
        )
    })?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_testkit::temp::TempDir;

    fn repo() -> TempDir {
        let dir = TempDir::new().unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        let root = canonical.as_path();
        git(root, &["init", "-b", "model-test"]).unwrap();
        for (k, v) in [
            ("user.name", "Synthetic Owner"),
            ("user.email", "owner@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git(root, &["config", k, v]).unwrap();
        }
        for path in [
            "names/library.yaml",
            "annotations/library.yaml",
            "external/freebsd-man/sections/page.yaml",
        ] {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), "original\n").unwrap();
        }
        git(root, &["add", "."]).unwrap();
        git(root, &["commit", "-m", "Synthetic starting data"]).unwrap();
        dir
    }

    #[test]
    fn only_edited_files_reach_the_commit_with_unfiltered_save_control() {
        for filter in [true, false] {
            let dir = repo();
            let root = dir.path().canonicalize().unwrap();
            run(&root, || {
                crate::write_atomically(&root.join("annotations/library.yaml"), "accepted\n")
                    .unwrap();
                // Include an unrelated choice file as well as replaced, new and pruned
                // generated files: a directory prefix alone is not edit ownership.
                crate::write_atomically(&root.join("names/library.yaml"), "unrelated\n").unwrap();
                crate::commands::external::write(
                    &root.join("external/freebsd-man"),
                    &BTreeMap::from([("README.md".into(), "regenerated\n".into())]),
                    true,
                )
                .unwrap();
                if filter {
                    assert_eq!(
                        retain_only(
                            &root,
                            &BTreeSet::from([PathBuf::from("annotations/library.yaml"),])
                        )?,
                        vec![
                            PathBuf::from("external/freebsd-man/README.md"),
                            PathBuf::from("external/freebsd-man/sections/page.yaml"),
                            PathBuf::from("names/library.yaml"),
                        ]
                    );
                }
                git(&root, &["add", "."])?;
                git(&root, &["commit", "-m", "Synthetic function save"])?;
                Ok(())
            })
            .unwrap();
            let committed = git(&root, &["diff", "HEAD^", "HEAD", "--name-only"]).unwrap();
            assert_eq!(committed == b"annotations/library.yaml\n", filter);
            assert!(dirty(&root).unwrap().is_empty());
        }
    }

    #[test]
    fn failed_write_restores_names_and_external_writes_and_deletes_with_no_restore_control() {
        let dir = repo();
        let canonical = dir.path().canonicalize().unwrap();
        let root = canonical.as_path();
        let partial = || -> Result<(), String> {
            crate::write_atomically(&root.join("names/library.yaml"), "changed\n").unwrap();
            // Generated output can be created, replaced or pruned by the same save.
            let files = BTreeMap::from([("new.yaml".into(), "new\n".into())]);
            crate::commands::external::write(&root.join("external/freebsd-man"), &files, true)
                .unwrap();
            assert!(!root
                .join("external/freebsd-man/sections/page.yaml")
                .exists());
            // An OS write failure between the names and annotations destinations.
            let missing = root.join("annotations/missing/library.yaml");
            let why = crate::write_atomically(&missing, "annotation\n").unwrap_err();
            Err(why.to_string())
        };
        let before = head(root).unwrap();
        assert!(run(root, partial).is_err());
        assert_eq!(head(root).unwrap(), before);
        assert!(dirty(root).unwrap().is_empty());
        assert_eq!(
            std::fs::read_to_string(root.join("names/library.yaml")).unwrap(),
            "original\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("external/freebsd-man/sections/page.yaml")).unwrap(),
            "original\n"
        );
        assert!(!root.join("external/freebsd-man/new.yaml").exists());
        // Control: the identical writes, without the transaction restore, leave a partial tree.
        assert!(partial().is_err());
        assert!(!dirty(root).unwrap().is_empty());
    }

    #[test]
    fn interrupted_function_recovers_from_disk_with_lost_journal_control() {
        const CHILD: &str = "ATLAS_FUNCTION_TRANSACTION_CHILD";
        if let Some(root) = std::env::var_os(CHILD) {
            let root = PathBuf::from(root);
            let _: Result<(), String> = run(&root, || {
                crate::write_atomically(&root.join("names/library.yaml"), "interrupted\n").unwrap();
                // No unwinding: only the durable journal can recover this half-save.
                std::process::exit(73);
            });
            unreachable!();
        }
        let dir = repo();
        let canonical = dir.path().canonicalize().unwrap();
        let root = canonical.as_path();
        let interrupt = || {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "commands::model_batch::transaction::tests::interrupted_function_recovers_from_disk_with_lost_journal_control"])
                .env(CHILD, root).status().unwrap();
            assert_eq!(status.code(), Some(73));
            assert!(!dirty(root).unwrap().is_empty());
        };
        interrupt();
        prepare(root).unwrap();
        assert!(dirty(root).unwrap().is_empty());
        assert!(!journal_path(root).unwrap().exists());
        // Control: without the journal, startup cannot recover or discard the dirty file.
        interrupt();
        std::fs::remove_file(journal_path(root).unwrap()).unwrap();
        let refusal = prepare(root).unwrap_err();
        assert_eq!(refusal.files, [PathBuf::from("names/library.yaml")]);
        assert_eq!(
            std::fs::read_to_string(root.join("names/library.yaml")).unwrap(),
            "interrupted\n"
        );
    }

    #[test]
    fn recovery_refuses_later_owner_changes_with_untouched_journal_control() {
        let dir = repo();
        let root = dir.path().canonicalize().unwrap();
        let journal = Journal {
            root: root.clone(),
            head: head(&root).unwrap(),
            files: BTreeMap::from([(
                PathBuf::from("names/library.yaml"),
                Some(atlas_shared::sha256(b"model\n")),
            )]),
            temps: BTreeSet::new(),
        };
        journal.persist().unwrap();
        std::fs::write(root.join("names/library.yaml"), "owner's later work\n").unwrap();
        let before = std::fs::read(journal_path(&root).unwrap()).unwrap();
        assert_eq!(
            prepare(&root).unwrap_err().files,
            [PathBuf::from("names/library.yaml")]
        );
        assert_eq!(
            std::fs::read_to_string(root.join("names/library.yaml")).unwrap(),
            "owner's later work\n"
        );
        assert_eq!(std::fs::read(journal_path(&root).unwrap()).unwrap(), before);
        // A later owner staging change must also survive when the working file is still ours.
        git(&root, &["add", "names/library.yaml"]).unwrap();
        std::fs::write(root.join("names/library.yaml"), "model\n").unwrap();
        assert!(prepare(&root).unwrap_err().why.contains("index changed"));
        assert_eq!(
            git(&root, &["show", ":names/library.yaml"]).unwrap(),
            b"owner's later work\n"
        );
        // Control: when both index and file are still HEAD or the model write, recovery is allowed.
        git(
            &root,
            &[
                "restore",
                "--staged",
                "--source=HEAD",
                "--",
                "names/library.yaml",
            ],
        )
        .unwrap();
        prepare(&root).unwrap();
        assert!(dirty(&root).unwrap().is_empty());
    }

    #[test]
    fn ignored_owner_files_refuse_startup_and_ignored_new_outputs_refuse_writes_with_controls() {
        let dir = repo();
        let canonical = dir.path().canonicalize().unwrap();
        let root = canonical.as_path();
        std::fs::write(root.join(".gitignore"), "ignored.yaml\n").unwrap();
        git(root, &["add", ".gitignore"]).unwrap();
        git(root, &["commit", "-m", "Synthetic ignore rule"]).unwrap();
        std::fs::write(root.join("ignored.yaml"), "owner's file\n").unwrap();
        assert_eq!(
            prepare(root).unwrap_err().files,
            [PathBuf::from("ignored.yaml")]
        );
        assert_eq!(
            std::fs::read_to_string(root.join("ignored.yaml")).unwrap(),
            "owner's file\n"
        );
        // Control: absent owner work allows startup, but an ignored new output cannot be saved
        // as part of a function because the ordinary commit gate could not include it.
        std::fs::remove_file(root.join("ignored.yaml")).unwrap();
        prepare(root).unwrap();
        let write = || {
            crate::write_atomically(&root.join("ignored.yaml"), "model\n")
                .map_err(|e| e.to_string())
        };
        assert!(run(root, write).unwrap_err().contains("is ignored"));
        assert!(dirty(root).unwrap().is_empty());
        // Control: the writer without the model guard does create that uncommittable file.
        write().unwrap();
        assert!(root.join("ignored.yaml").is_file());
    }

    #[test]
    fn a_commit_before_interruption_is_retained_with_uncommitted_control() {
        let dir = repo();
        let canonical = dir.path().canonicalize().unwrap();
        let root = canonical.as_path();
        let before = head(root).unwrap();
        run(root, || {
            crate::write_atomically(&root.join("names/library.yaml"), "committed\n").unwrap();
            git(root, &["add", "."])?;
            git(root, &["commit", "-m", "Synthetic complete function"])?;
            Ok(())
        })
        .unwrap();
        assert_ne!(head(root).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(root.join("names/library.yaml")).unwrap(),
            "committed\n"
        );
        run(root, || {
            crate::write_atomically(&root.join("names/library.yaml"), "uncommitted\n").unwrap();
            Err::<(), _>("commit refused".into())
        })
        .unwrap_err();
        assert_eq!(
            std::fs::read_to_string(root.join("names/library.yaml")).unwrap(),
            "committed\n"
        );
        assert!(dirty(root).unwrap().is_empty());
    }
}
