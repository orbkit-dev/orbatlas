// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.64: the base a pull request is compared with, and its history read without a tree per
//! commit.

use super::*;
use serde_json::json;

/// No host to ask: a branch, a commit or a clone is compared with the project's HEAD.
pub(super) fn no_host(n: u64) -> Result<String, String> {
    Err(format!("pull request {n} has no host in this test"))
}

/// The functions of a pull request, its history held to the one read from a tree laid out per
/// commit: every ownership test compares the two (atl-107.64).
pub(super) fn functions(
    root: &Path,
    cache: &Path,
    sides: &git::Sides,
    changes: &entries::Changes,
    store: Option<&Path>,
) -> Result<Vec<atlas_api::ReviewFunction>, String> {
    let read = git::history(root, cache, sides, store, &|| Ok(()))?;
    let laid_out = git::history_laid_out(root, cache, sides, store)?;
    assert!(
        !read.is_empty(),
        "a history with no commit compares nothing"
    );
    assert_eq!(read, laid_out);
    let functions = super::functions(root, cache, sides, changes, store, &|| Ok(()))?;
    assert_eq!(functions, owned(laid_out, sides, changes));
    Ok(functions)
}

const IMAGE: &str = "libSynthetic.sprx";

struct Repo {
    dir: atlas_testkit::temp::TempDir,
}

impl Repo {
    fn new() -> Repo {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(dir.join("origin")).unwrap();
        let repo = Repo { dir };
        repo.git(&["init", "--quiet", "-b", "main"]);
        repo.measure("0x20");
        repo.names("before", "before");
        repo.commit("initial synthetic data");
        repo
    }

    fn origin(&self) -> PathBuf {
        self.dir.join("origin")
    }

    fn cache(&self) -> PathBuf {
        self.dir.join("review")
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.origin(), args)
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "--all", "."]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn measure(&self, beta: &str) {
        let doc = json!({"schema": atlas_format::schema::MEASURED, "library": "libSynthetic",
            "image": {"firmware": "11.00", "platform": "ps4", "name": IMAGE, "source_path": IMAGE,
                "sha256": "a".repeat(64)}, "functions": {
                (atlas_shared::nid("alpha")): {"address": "0x10"},
                (atlas_shared::nid("beta")): {"address": beta}}});
        atlas_format::layout::write(
            &self.origin().join("measured/ps4/libSynthetic"),
            &doc,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
    }

    fn names(&self, alpha: &str, beta: &str) {
        let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSynthetic",
            "functions": [{"function": "alpha", "doc": alpha}, {"function": "beta", "doc": beta}]});
        let path = self.origin().join("names/libSynthetic.yaml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            atlas_choices::names::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
    }
}

pub(super) fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = atlas_shared::git::git()
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Synthetic Reviewer",
            "-c",
            "user.email=reviewer@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A repository whose pull request 7, one commit changing one function, is on `naming`, and the
/// commit it left `main` at.
fn pull_request() -> (Repo, String, String) {
    let repo = Repo::new();
    let main = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "--quiet", "-b", "naming"]);
    repo.names("after", "before");
    let head = repo.commit("alpha choice");
    repo.git(&["update-ref", "refs/pull/7/head", &head]);
    repo.git(&["checkout", "--quiet", "main"]);
    (repo, main, head)
}

impl Repo {
    /// A clone of the repository, on `branch`.
    fn clone_on(&self, branch: &str) -> PathBuf {
        let name = format!("clone-{branch}");
        git_in(
            &self.dir,
            &["clone", "--quiet", "-b", branch, "origin", &name],
        );
        self.dir.join(name)
    }

    fn fetch(&self, root: &Path, pr: &str, into: Result<&str, &str>) -> Result<git::Sides, String> {
        git::fetch(
            root,
            pr,
            &self.cache(),
            &mut |n| {
                assert_eq!(n, 7);
                into.map(str::to_string).map_err(str::to_string)
            },
            &mut |_| {},
            &git::Turn::first(&|| Ok(())),
        )
    }
}

#[test]
fn a_pull_request_is_compared_with_the_branch_it_merges_into_whatever_is_checked_out() {
    let (repo, main, head) = pull_request();
    // The branch moved on after the pull request left it: still their merge base.
    repo.names("before", "of main");
    let moved = repo.commit("a later choice of main");
    for branch in ["main", "naming"] {
        let clone = repo.clone_on(branch);
        let sides = repo.fetch(&clone, "7", Ok("main")).unwrap();
        assert_eq!((&sides.base, &sides.head), (&main, &head), "{branch}");
        assert_eq!(sides.against, "main");
        assert_eq!(sides.files.len(), 1);
        assert_eq!(sides.nothing, None);
        // Control: what the host says decides. Merged into its own branch it changes nothing.
        let own = repo.fetch(&clone, "7", Ok("naming")).unwrap();
        assert_eq!((&own.base, own.files.len()), (&head, 0));
        // A host that does not say, or names no branch, is no reason to guess one.
        for into in [
            Err("the service is away"),
            Ok("gone"),
            Ok("a:refs/heads/b"),
            Ok(""),
        ] {
            assert!(repo.fetch(&clone, "7", into).is_err(), "{into:?}");
        }
        let why = repo.fetch(&clone, "7", Err("the service is away"));
        assert!(why.unwrap_err().contains("the service is away"));
    }
    assert_ne!(moved, main);
}

#[test]
fn a_review_by_name_says_the_head_it_is_compared_with_and_why_nothing_is_changed() {
    let (repo, main, head) = pull_request();
    let clone = repo.clone_on("naming");
    // By its branch from that branch: nothing to compare, said with what it was compared with.
    let own = repo.fetch(&clone, "naming", Err("not asked")).unwrap();
    assert_eq!((&own.base, own.files.len()), (&head, 0));
    let why = own.nothing.expect("a reason");
    assert!(
        why.contains("the project's HEAD, on naming") && why.contains("by its number"),
        "{why}"
    );
    // Control: from main the same name has its change, and the base is said too.
    git_in(
        &clone,
        &["checkout", "--quiet", "-b", "main", "origin/main"],
    );
    let sides = repo.fetch(&clone, "naming", Err("not asked")).unwrap();
    assert_eq!((&sides.base, sides.files.len()), (&main, 1));
    assert_eq!(sides.nothing, None);
    assert_eq!(sides.against, "the project's HEAD, on main");
    // Merged since: the branch it merges into has it already.
    repo.git(&["merge", "--quiet", "--no-ff", "-m", "merge it", "naming"]);
    let merged = repo.fetch(&clone, "7", Ok("main")).unwrap();
    let why = merged.nothing.expect("a reason");
    assert!(why.contains("already in main"), "{why}");
    // Commits that undo one another are another reason.
    repo.git(&["checkout", "--quiet", "-b", "undone"]);
    repo.names("tried", "before");
    repo.commit("a choice");
    repo.names("after", "before");
    let undone = repo.commit("taken back");
    repo.git(&["update-ref", "refs/pull/7/head", &undone]);
    let undone = repo.fetch(&clone, "7", Ok("main")).unwrap();
    assert_ne!(undone.base, undone.head);
    let why = undone.nothing.expect("a reason");
    assert!(why.contains("leave every file as main has it"), "{why}");
}

/// Every file and directory below `dir`, but for the repository's own.
fn held(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.ends_with("repo.git") {
            continue;
        }
        if path.is_dir() {
            out.extend(held(&path));
            out.insert(path, Vec::new());
        } else {
            let bytes = std::fs::read(&path).unwrap();
            out.insert(path, bytes);
        }
    }
    out
}

#[test]
fn the_review_cache_does_not_grow_with_the_commits_of_a_pull_request() {
    let written = |commits: usize, measured: bool| {
        let repo = Repo::new();
        repo.git(&["checkout", "--quiet", "-b", "batch"]);
        for i in 0..commits {
            repo.names(&format!("choice {i}"), "before");
            if measured {
                repo.measure(&format!("{:#x}", 0x100 + i * 0x10));
            }
            repo.commit("alpha choice");
        }
        repo.git(&["checkout", "--quiet", "main"]);
        let sides = repo.fetch(&repo.origin(), "batch", Err("")).unwrap();
        let before = held(&repo.cache());
        let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
        let read = super::functions(
            &repo.origin(),
            &repo.cache(),
            &sides,
            &changes,
            None,
            &|| Ok(()),
        )
        .unwrap();
        assert_eq!(read.len(), 1);
        // Nothing is left behind, and no file of a side was written through a link to it.
        assert_eq!(held(&repo.cache()), before);
        // Control: the history this replaces left a tree for every commit but the base's.
        git::history_laid_out(&repo.origin(), &repo.cache(), &sides, None).unwrap();
        let trees = std::fs::read_dir(repo.cache().join("laid-out")).unwrap();
        assert_eq!(trees.count(), commits + 1);
        before.len()
    };
    assert_eq!(written(1, false), written(6, false));
    assert_eq!(written(1, true), written(6, true));
}

#[test]
fn the_head_asked_before_a_decision_is_the_one_now() {
    let (repo, _, head) = pull_request();
    let clone = repo.clone_on("naming");
    let ask = || git::head(&clone, "7", &repo.cache()).unwrap();
    assert_eq!(ask(), head);
    // Control: a correction pushed since is the head at the next asking.
    repo.git(&["checkout", "--quiet", "naming"]);
    repo.names("corrected", "before");
    let corrected = repo.commit("alpha correction");
    repo.git(&["update-ref", "refs/pull/7/head", &corrected]);
    assert_eq!(ask(), corrected);
    // It is the head a fetch has, and one that is not there is said.
    let sides = repo.fetch(&clone, "7", Ok("main")).unwrap();
    assert_eq!(sides.head, corrected);
    let missing = git::head(&clone, "8", &repo.cache()).unwrap_err();
    assert!(missing.contains("refs/pull/8/head"), "{missing}");
}

/// `ask` on a thread of its own: a test of a limit fails without it, and does not wait for ever.
fn in_time<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> T {
    let (told, answer) = std::sync::mpsc::channel();
    std::thread::spawn(move || told.send(ask()));
    let limit = Duration::from_secs(20);
    answer.recv_timeout(limit).expect("it was not given up")
}

#[test]
fn a_remote_that_never_answers_is_given_up() {
    use crate::model_batch::Limit;
    let repo = Repo::new();
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let url = format!("git://127.0.0.1:{port}/synthetic");
    let limit = Duration::from_millis(400);
    let late = "did not answer in time";
    let (at, from) = (repo.origin().join(".git"), url.clone());
    let named = in_time(move || git::named(&at, &from, "refs/heads/main", limit));
    assert!(named.as_ref().is_err_and(|e| e.contains(late)), "{named:?}");
    // A fetch, which has no limit in all, for its silence.
    let (at, from) = (repo.origin().join(".git"), url.clone());
    let fetched = in_time(move || {
        let turn = git::Turn::first(&|| Ok(()));
        git::remote(&at, &["fetch", &from], Limit::Silent(limit), &turn)
    });
    assert!(fetched.is_err_and(|e| e.contains(late)));
    // Why it was stopped is what was said then, whatever is so once git has ended.
    let at = repo.origin().join(".git");
    let why = in_time(move || {
        let asked = std::cell::Cell::new(0);
        let once = || {
            asked.set(asked.get() + 1);
            match asked.get() {
                3 => Err("another goes first".to_string()),
                _ => Ok(()),
            }
        };
        let turn = git::Turn::first(&once);
        git::remote(&at, &["fetch", &url], Limit::Silent(limit * 20), &turn)
    });
    assert_eq!(why, Err("another goes first".into()));
}

#[test]
fn ssh_is_run_as_the_person_has_it_and_never_asks() {
    use std::os::unix::fs::PermissionsExt;
    let repo = Repo::new();
    let (ssh, said) = (repo.dir.join("ssh"), repo.dir.join("said"));
    let script = format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 1\n", said.display());
    std::fs::write(&ssh, script).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let own = format!("{} -i synthetic", ssh.display());
    repo.git(&["config", "core.sshCommand", &own]);
    let at = repo.origin().join(".git");
    let limit = Duration::from_secs(10);
    let asked = git::named(&at, "ssh://host.invalid/x", "refs/heads/main", limit);
    assert!(asked.is_err());
    let said = std::fs::read_to_string(said).unwrap();
    assert!(
        said.contains("-i synthetic") && said.contains("BatchMode=yes"),
        "{said}"
    );
}

#[test]
fn the_head_asked_lays_nothing_out() {
    let (repo, _, head) = pull_request();
    let clone = repo.clone_on("naming");
    assert_eq!(git::head(&clone, "7", &repo.cache()), Ok(head));
    let project = std::fs::read_dir(repo.cache()).unwrap().next().unwrap();
    assert_eq!(held(&project.unwrap().path()), BTreeMap::new());
}

/// Every kind of commit the trees were laid out for: ones that change measured/ (each to another,
/// so an address is another function from commit to commit), a merge, a file removed and put back,
/// a file that does not read, a symbolic link, a commit that changes nothing.
#[test]
fn a_history_reads_as_it_did_from_a_tree_laid_out_per_commit() {
    let repo = Repo::new();
    let annotate = |reason: &str| {
        let doc = json!({"schema": atlas_choices::annotations::SCHEMA,
            "image": {"path": IMAGE, "sha256": "a".repeat(64)},
            "reading_open": [{"function": "0x30", "item": "global:0x50", "reason": reason}]});
        let path = repo
            .origin()
            .join("annotations/ps4/11.00/libSynthetic.yaml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            atlas_choices::annotations::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
    };
    let names = repo.origin().join("names/libSynthetic.yaml");
    repo.git(&["checkout", "--quiet", "-b", "batch"]);
    repo.measure("0x30");
    annotate("first");
    let first = repo.commit("beta measured at 0x30");
    repo.measure("0x40");
    annotate("second");
    let second = repo.commit("beta measured at 0x40");
    std::fs::remove_dir_all(repo.origin().join("measured")).unwrap();
    annotate("third");
    repo.commit("nothing measured");
    repo.measure("0x20");
    std::fs::remove_file(&names).unwrap();
    repo.commit("measured as the base again, its names removed");
    std::os::unix::fs::symlink("../measured", &names).unwrap();
    repo.commit("a symbolic link");
    std::fs::remove_file(&names).unwrap();
    std::fs::write(&names, b"functions: \xff\n").unwrap();
    repo.commit("a file that does not read");
    repo.names("after", "before");
    repo.commit("the names put back");
    repo.commit("a commit that changes nothing");
    repo.git(&["checkout", "--quiet", "-b", "side", &first]);
    repo.names("before", "of the side");
    repo.commit("beta choice");
    repo.git(&["checkout", "--quiet", "batch"]);
    repo.git(&[
        "merge",
        "--quiet",
        "--no-ff",
        "-X",
        "ours",
        "-m",
        "merge the side",
        "side",
    ]);
    repo.git(&["checkout", "--quiet", "main"]);
    let sides = repo.fetch(&repo.origin(), "batch", Err("")).unwrap();
    let changes = entries::changes(&sides.base_dir, &sides.head_dir, &sides.files, None);
    // Compared inside, commit by commit and function by function.
    functions(&repo.origin(), &repo.cache(), &sides, &changes, None).unwrap();
    let history = git::history(&repo.origin(), &repo.cache(), &sides, None, &|| Ok(())).unwrap();
    assert_eq!(history.len(), 10);
    // Control: each commit was read on its own measured/, which neither side has: there 0x30 is
    // beta in the first and no export's in the second.
    let read = |commit: &str| {
        let (_, _, changes) = history.iter().find(|(id, _, _)| id == commit).unwrap();
        changes
            .reading_functions
            .iter()
            .map(|(_, _, f)| f.function.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(read(&first), [atlas_shared::nid("beta")]);
    assert_eq!(read(&second), ["fn_30"]);
}

struct Host(atlas_api::PullRequestHead);

impl crate::model_batch::PullRequests for Host {
    fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
        Err("this test only lists".into())
    }
    fn list(
        &mut self,
        _: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        Ok(vec![self.0.clone()])
    }
}

/// The list compares a pull request with the branch the service names, and reads its history once
/// for the same two commits; a decision made since is still told.
#[test]
fn the_list_reads_a_pull_request_again_only_when_a_side_of_it_moves() {
    let (repo, main, head) = pull_request();
    let clone = repo.clone_on("naming");
    let kept = pulls::Kept::default();
    let store = repo.dir.join("store/ps4/firmware");
    std::fs::create_dir_all(&store).unwrap();
    let plant = || {
        let mut kept = kept.lock().unwrap();
        let read = Arc::get_mut(kept.get_mut("7").unwrap()).unwrap();
        read.functions[0].name = "kept".into();
    };
    let list = |head: &str, base: &str| {
        let host = Host(atlas_api::PullRequestHead {
            pr: "7".into(),
            title: "Synthetic".into(),
            head: head.into(),
            base: base.into(),
            branch: String::new(),
        });
        let service: Service = Service::new(host);
        pulls::list(&clone, &repo.cache(), Some(&store), &service, &kept)
            .map(|mut l| l.remove(0).functions)
    };
    let read = list(&head, "main").unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].head, head);
    marks::set(
        &marks::path(&repo.cache().canonicalize().unwrap(), &clone),
        &atlas_api::MarkReview {
            against: atlas_api::Revision(0),
            pr: "7".into(),
            function: read[0].id.clone(),
            head: head.clone(),
            mark: atlas_api::ReviewMark::Ok,
        },
        read.clone(),
    )
    .unwrap();
    // Planted in what was kept: told by the next list, with the mark made since.
    plant();
    let again = list(&head, "main").unwrap();
    assert_eq!(again[0].name, "kept");
    assert_eq!(again[0].mark, atlas_api::ReviewMark::Ok);
    // A module put in the store since can answer what the last reading could not.
    std::fs::create_dir(store.join("11.00")).unwrap();
    std::fs::write(store.join("11.00/libSynthetic.sprx"), "synthetic module").unwrap();
    assert_ne!(list(&head, "main").unwrap()[0].name, "kept");
    // Controls: another base, a moved head, and the plant is gone; a list with no base is refused.
    assert!(list(&head, "naming").unwrap_or_default().is_empty());
    let back = list(&head, "main").unwrap();
    assert_ne!(back[0].name, "kept");
    assert_eq!(kept.lock().unwrap()["7"].of.base, main);
    plant();
    repo.git(&["checkout", "--quiet", "naming"]);
    repo.names("corrected", "before");
    let corrected = repo.commit("alpha correction");
    repo.git(&["update-ref", "refs/pull/7/head", &corrected]);
    let moved = list(&corrected, "main").unwrap();
    assert_ne!(moved[0].name, "kept");
    assert_eq!(moved[0].mark, atlas_api::ReviewMark::Unread);
    assert_eq!(moved[0].history.len(), 1);
    assert!(list(&corrected, "").is_err());
}

/// Every plain file below `dir` and what it holds.
fn texts(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    held(dir).into_iter().filter(|(p, _)| p.is_file()).collect()
}

impl Repo {
    /// A commit on the branch checked out that adds `path` holding `text`, by git's index alone: a
    /// name this disk may not tell from another of the tree.
    fn commit_path(&self, path: &str, text: &str) -> String {
        let file = self.dir.join("blob");
        std::fs::write(&file, text).unwrap();
        let blob = self.git(&["hash-object", "-w", file.to_str().unwrap()]);
        let entry = format!("100644,{blob},{path}");
        // Told the disk tells names apart, or git replaces the one the index has.
        for setting in ["core.ignorecase", "core.precomposeunicode"] {
            self.git(&["config", setting, "false"]);
        }
        let before = self.git(&["ls-files"]).lines().count();
        self.git(&["update-index", "--add", "--cacheinfo", &entry]);
        assert_eq!(self.git(&["ls-files"]).lines().count(), before + 1);
        let tree = self.git(&["write-tree"]);
        let commit = self.git(&["commit-tree", "-p", "HEAD", "-m", "a path", &tree]);
        self.git(&["update-ref", "HEAD", &commit]);
        commit
    }

    /// Whether the disk takes two names for one file.
    fn one_name(&self, a: &str, b: &str) -> bool {
        std::fs::write(self.dir.join(a), "").unwrap();
        self.dir.join(b).exists()
    }
}

/// Two paths of a tree that are one name on this disk: the first is kept, the other is told, and
/// neither is written over the other or through a link to the base's file. Where the disk tells
/// them apart (Linux) both are written and nothing is told.
#[test]
fn names_that_fall_together_on_the_disk_never_write_over_a_side() {
    for (kept, other) in [("probe", "PROBE"), ("prob\u{e9}", "probe\u{301}")] {
        let repo = Repo::new();
        let one = repo.one_name(kept, other);
        // A module file of measured/ beside the library's own, and its other spelling.
        let (path, twin) = (
            format!("measured/ps4/libSynthetic/{kept}.json"),
            format!("measured/ps4/libSynthetic/{other}.json"),
        );
        repo.commit_path(&path, "of the base");
        repo.git(&["checkout", "--quiet", "-f", "-b", "batch"]);
        let base = repo.git(&["rev-parse", "HEAD"]);
        // In the middle of the history alone, where a tree is made of links to the base's.
        repo.commit_path(&twin, "of another path");
        repo.git(&["read-tree", &base]);
        repo.commit_path(
            "measured/PS4/libSynthetic/more.json",
            "of another directory",
        );
        repo.git(&["read-tree", &base]);
        repo.commit_path("names/other.yaml", "library: other\n");
        let sides = repo.fetch(&repo.origin(), &base, Err("")).unwrap();
        let of_base = texts(&sides.base_dir);
        assert_eq!(of_base[&sides.base_dir.join(&path)], b"of the base");
        repo.git(&["update-ref", "refs/heads/main", &base]);
        repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        let sides = repo.fetch(&repo.origin(), "batch", Err("")).unwrap();
        assert_eq!(sides.base, base);
        assert_eq!(sides.together, Vec::<String>::new());
        let history =
            git::history(&repo.origin(), &repo.cache(), &sides, None, &|| Ok(())).unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(texts(&sides.base_dir), of_base, "{twin}");
        // At the head: told each time it is reviewed, kept as well as laid out.
        repo.git(&["checkout", "--quiet", "-f", "batch"]);
        repo.commit_path(&twin, "of another path");
        repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        for _ in 0..2 {
            let sides = repo.fetch(&repo.origin(), "batch", Err("")).unwrap();
            assert_eq!(
                sides.together.len(),
                usize::from(one),
                "{:?}",
                sides.together
            );
            assert!(sides.together.iter().all(|t| t.starts_with(&twin)));
            let at = sides.head_dir.join(&path);
            assert_eq!(std::fs::read(at).unwrap(), b"of the base");
            assert_eq!(texts(&sides.base_dir), of_base);
        }
        // Merged with both names: a pull request that changes the one not written is told of it,
        // for its text is nowhere on the disk. The control changes another file.
        repo.git(&["update-ref", "refs/heads/main", "refs/heads/batch"]);
        let merged = repo.git(&["rev-parse", "main"]);
        for (changed, told) in [(twin.as_str(), usize::from(one)), ("names/third.yaml", 0)] {
            repo.git(&["update-ref", "refs/heads/batch", &merged]);
            repo.git(&["symbolic-ref", "HEAD", "refs/heads/batch"]);
            repo.git(&["read-tree", &merged]);
            let blob = repo.dir.join("changed");
            std::fs::write(&blob, "text that no reader takes: [").unwrap();
            let blob = repo.git(&["hash-object", "-w", blob.to_str().unwrap()]);
            let entry = format!("100644,{blob},{changed}");
            repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
            let tree = repo.git(&["write-tree"]);
            let commit = repo.git(&["commit-tree", "-p", "HEAD", "-m", "a change", &tree]);
            repo.git(&["update-ref", "HEAD", &commit]);
            repo.git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
            for _ in 0..2 {
                let sides = repo.fetch(&repo.origin(), "batch", Err("")).unwrap();
                assert_eq!(sides.files.len(), 1);
                assert_eq!(
                    sides.together.len(),
                    told,
                    "{changed}: {:?}",
                    sides.together
                );
            }
        }
        // Control: the disk of the owner's Mac takes each pair for one name.
        if cfg!(target_os = "macos") {
            assert!(one);
        }
    }
}

/// What a process that ended in the middle left is never written into, and is taken away only
/// when it is a history's directory whose lock is free.
#[test]
fn a_history_left_behind_is_never_written_into() {
    let repo = Repo::new();
    repo.git(&["checkout", "--quiet", "-b", "batch"]);
    for beta in ["0x30", "0x40", "0x50"] {
        repo.measure(beta);
        repo.commit("beta measured again");
    }
    repo.git(&["checkout", "--quiet", "main"]);
    let sides = repo.fetch(&repo.origin(), "batch", Err("")).unwrap();
    let below = sides.head_dir.parent().unwrap();
    let from = texts(&sides.base_dir.join("measured"));
    // Each of the names the next histories take, full of links to the base's own files.
    let left = |name: &str| {
        let dir = below.join(name);
        for path in from.keys() {
            let to = dir.join(path.strip_prefix(&sides.base_dir).unwrap());
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::hard_link(path, to).unwrap();
        }
        dir
    };
    let pid = std::process::id();
    let mut stay: Vec<PathBuf> = (0..200)
        .map(|n| left(&format!("history-{pid}-{n}")))
        .collect();
    let dead = left("history-1-7");
    std::fs::write(dead.join(".held"), "").unwrap();
    // Controls: one another process reads, and one that is no history's.
    let read = left("history-1-8");
    let lock = std::fs::File::create_new(read.join(".held")).unwrap();
    lock.lock().unwrap();
    let another = left("history-of-the-owner");
    std::fs::write(another.join(".held"), "").unwrap();
    stay.extend([read, another]);
    let before = held(below);
    let history = git::history(&repo.origin(), &repo.cache(), &sides, None, &|| Ok(())).unwrap();
    assert_eq!(history.len(), 3);
    assert!(!dead.exists());
    let mut after = before;
    after.retain(|path, _| !path.starts_with(&dead));
    assert_eq!(held(below), after);
    assert!(stay.iter().all(|dir| dir.is_dir()));
}

/// A job cancelled while another asking holds the service ends its wait; the control waits for it.
#[test]
fn a_cancel_ends_the_wait_for_the_service() {
    struct Says;
    impl crate::model_batch::PullRequests for Says {
        fn create(&mut self, _: &crate::model_batch::PullRequest) -> Result<String, String> {
            Err("this test only asks".into())
        }
        fn base(&mut self, _: &Path, _: &str, stop: &dyn Fn() -> bool) -> Result<String, String> {
            assert!(!stop());
            Ok("main".into())
        }
    }
    let service: Service = Service::new(Says);
    let root = Path::new(".");
    let busy = asked(&service);
    let why = std::thread::scope(|s| {
        s.spawn(|| merges_into(&service, root, 7, &|| true))
            .join()
            .unwrap()
    });
    assert_eq!(why, Err("cancelled".into()));
    drop(busy);
    assert_eq!(merges_into(&service, root, 7, &|| false), Ok("main".into()));
}
