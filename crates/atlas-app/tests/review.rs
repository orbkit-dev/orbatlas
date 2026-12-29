// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-51 over tiny's review project (atlas_app::tiny::review): a git repository whose branches
//! are pull requests. Each is reviewed as the desktop reviews one, by the Review job: a name every
//! check passes, a contradiction the check finds, a measured/ that does not reproduce from the
//! store (and its control, one that does), a console run whose klog holds a user id (and its
//! control, the same run masked), a symbolic link refused. The project's working tree is never
//! touched. Every check with its control.
//!
//! ⚠ The project is the working directory while it is open: every test of this binary opens the
//! same one.

mod support;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use atlas_api::{Atlas, ChangeKind, Job, JobState, Outcome, Review, StartJob, Verdict};
use atlas_app::tiny;

/// tiny's project and its review project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<atlas_testkit::temp::TempDir> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
            copy: Some(sce(support::sce_module::build_copy_as(
                &out.join("copy"),
                &tiny::copy_flags()
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                &tiny::TINY_COPY_EXPORTS,
                tiny::TINY_COPY,
            ))),
            shells: support::shells(&out),
            ps5: Some(sce(support::sce_module::build_ps5(
                &out.join("ps5"),
                &flags,
            ))),
            tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
            caller: sce(support::sce_module::build_caller(&out)),
            unmeasured: sce(support::sce_module::build_exporting_as(
                &apart,
                &[],
                &[],
                tiny::TINY_UNMEASURED,
            )),
            outer: sce(support::sce_module::build_caller_as(
                &apart,
                tiny::TINY_OUTER,
                tiny::TINY_UNMEASURED,
            )),
        };
        tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        tiny::review(&dir).unwrap_or_else(|e| panic!("{e}"));
        dir
    })
}

/// One review at a time: they share the working directory and the review cache.
fn lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn open() -> atlas_app::api::App {
    tiny::open_review(&scratch().join(tiny::REVIEW), &support::settings())
        .unwrap_or_else(|e| panic!("{e}"))
}

/// `pr` reviewed by the Review job of a fresh project: its review, and the project.
fn reviewed(pr: &str) -> (Review, atlas_app::api::App) {
    reviewed_by(open(), pr)
}

/// [`reviewed`], of a project open already.
fn reviewed_by(mut app: atlas_app::api::App, pr: &str) -> (Review, atlas_app::api::App) {
    let against = app.revision();
    let started = app
        .start_job(StartJob {
            against,
            job: Job::Review { pr: pr.into() },
        })
        .unwrap_or_else(|r| panic!("{pr}: {r}"));
    let since = std::time::Instant::now();
    let p = loop {
        let p = started.watch.progress();
        if p.state.ended() || since.elapsed().as_secs() > 600 {
            break p;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(
        matches!(p.state, JobState::Succeeded { .. }),
        "{pr}: {:?}\n{}",
        p.state,
        p.lines.join("\n")
    );
    assert_eq!((p.done, p.total), (6, Some(6)), "the steps are counted");
    let before = app.revision();
    app.finish_job(started.id)
        .unwrap_or_else(|r| panic!("{pr}: {r}"));
    assert!(
        app.revision().0 > before.0,
        "finishing it is a new revision"
    );
    let review = app
        .review(app.revision())
        .unwrap_or_else(|r| panic!("{pr}: {r}"));
    (review, app)
}

fn outcome(r: &Review, check: &str) -> Outcome {
    r.checks
        .iter()
        .find(|c| c.check == check)
        .unwrap_or_else(|| panic!("no {check} check: {:?}", r.checks))
        .outcome
}

fn said(r: &Review, check: &str) -> String {
    let c = r.checks.iter().find(|c| c.check == check).expect("a check");
    format!("{}\n{}", c.said, c.lines.join("\n"))
}

fn git(args: &[&str]) -> String {
    let out = atlas_shared::git::git()
        .arg("-C")
        .arg(scratch().join(tiny::REVIEW).join(tiny::REPO))
        .args(args)
        .output()
        .expect("git runs");
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn a_name_is_reviewed_as_one_change_every_check_passing_and_the_working_tree_untouched() {
    let _l = lock();
    // The working tree as opening the project leaves it (ATL-72: changed, not committed).
    tiny::mine(&repo()).unwrap_or_else(|e| panic!("{e}"));
    let (head, status) = (git(&["rev-parse", "HEAD"]), git(&["status", "--porcelain"]));
    let (r, app) = reviewed(tiny::PR_NAME);
    assert_eq!(r.verdict, Verdict::Accept, "{}", r.summary);
    let named: Vec<_> = r
        .changes
        .iter()
        .filter(|c| c.kind == ChangeKind::Function && c.subject == tiny::TINY_PAGE)
        .collect();
    assert_eq!(named.len(), 1, "{:?}", r.changes);
    let c = named[0];
    assert!(
        c.fields.iter().any(|f| f.field == "params.0.name"
            && f.before.as_deref() == Some("path")
            && f.after.as_deref() == Some(tiny::REVIEW_PARAM)),
        "{:?}",
        c.fields
    );
    assert!(!c.sources.is_empty(), "its sources are said");
    assert_eq!(r.changes.len(), 1, "nothing else changes: {:?}", r.changes);
    assert!(r.summary.contains("Verdict: accept"), "{}", r.summary);
    // Opened, its header, its manual page and its C say the name before and after.
    let d = app
        .review_detail(app.revision(), c.id)
        .unwrap_or_else(|r| panic!("{r}"));
    let added = |lines: &[atlas_api::DiffLine]| {
        lines
            .iter()
            .any(|l| l.kind == atlas_api::DiffKind::Added && l.text.contains(tiny::REVIEW_PARAM))
    };
    assert!(
        added(&d.header),
        "{:?} {:?} {}",
        d.header,
        d.notes,
        said(&r, "generated")
    );
    assert!(added(&d.manual), "{:?} {:?}", d.manual, d.notes);
    // Its C is what changes: the parameter's line removed and added, the lines between kept as
    // the same, never shown as changed.
    let c: Vec<String> = d.c.iter().map(atlas_api::DiffLine::unified).collect();
    let param = tiny::REVIEW_PARAM;
    assert!(
        c.contains(&"-int32_t sceTinyTakesPath(char *path)".to_string())
            && c.contains(&format!("+int32_t sceTinyTakesPath(char *{param})")),
        "{c:?} {:?}",
        d.notes
    );
    assert!(c.contains(&" {".to_string()), "{c:?}");
    // Control: only the lines that differ are counted as changed.
    assert_eq!(
        d.c.iter()
            .filter(|l| l.kind != atlas_api::DiffKind::Same)
            .count(),
        4,
        "{c:?}"
    );
    assert!(!d.notes.iter().any(|n| n.contains(" C")), "{:?}", d.notes);
    assert!(
        r.checks
            .iter()
            .find(|c| c.check == "generated")
            .is_some_and(|c| c.lines.iter().any(|l| l.starts_with("include/orbis/"))),
        "{}",
        said(&r, "generated")
    );
    // The project's working tree and its HEAD are as they were.
    assert_eq!(git(&["rev-parse", "HEAD"]), head);
    assert_eq!(git(&["status", "--porcelain"]), status);
    // Control: a change the review does not have is refused, never guessed.
    assert!(app.review_detail(app.revision(), 99).is_err());
}

#[test]
fn a_function_no_export_hashes_to_is_a_new_contradiction() {
    let _l = lock();
    let (r, app) = reviewed(tiny::PR_CONTRADICTION);
    assert_eq!(outcome(&r, "check"), Outcome::Fail, "{}", r.summary);
    let s = said(&r, "check");
    assert!(
        s.contains("new: names/libSceTiny.yaml") && s.contains("not-measured"),
        "{s}"
    );
    assert!(matches!(r.verdict, Verdict::Reject { .. }));
    assert!(
        r.changes
            .iter()
            .any(|c| c.subject == tiny::REVIEW_NO_SUCH && c.state == atlas_api::ChangeState::Added),
        "{:?}",
        r.changes
    );
    let functions = app.review_functions(app.revision()).unwrap();
    let missing = functions
        .iter()
        .find(|f| f.name == tiny::REVIEW_NO_SUCH)
        .expect("an unmeasured changed entry stays reviewable");
    let detail = app
        .review_function_detail(app.revision(), &missing.id)
        .unwrap();
    assert!(detail.c_rows.is_empty());
    assert!(
        detail
            .notes
            .iter()
            .any(|n| n.contains("not found in its base image")),
        "{detail:?}"
    );
    // Control: the name every check passes adds none.
    let (ok, measured) = reviewed(tiny::PR_NAME);
    let functions = measured.review_functions(measured.revision()).unwrap();
    assert!(!functions.is_empty());
    let detail = measured
        .review_function_detail(measured.revision(), &functions[0].id)
        .unwrap();
    assert!(
        detail.c_rows.iter().any(|row| row.there.is_some()),
        "{detail:?}"
    );
    assert_eq!(
        outcome(&ok, "check"),
        Outcome::Pass,
        "{}",
        said(&ok, "check")
    );
}

#[test]
fn a_measured_file_changed_by_hand_does_not_reproduce_and_one_made_again_does() {
    let _l = lock();
    let (r, _) = reviewed(tiny::PR_MEASURED);
    assert_eq!(
        outcome(&r, "measured"),
        Outcome::Fail,
        "{}",
        said(&r, "measured")
    );
    // A file changed by hand is at no digest this orbatlas makes it at (decision-26): stale.
    assert!(
        said(&r, "measured").contains("measured/ps4/libSceTiny/core.json: stale: made at digest"),
        "{}",
        said(&r, "measured")
    );
    // Control: measured/ made again from the store reproduces.
    let (ok, _) = reviewed(tiny::PR_REGENERATED);
    assert_eq!(
        outcome(&ok, "measured"),
        Outcome::Pass,
        "{}",
        said(&ok, "measured")
    );
    // And a pull request that leaves measured/ alone is not held to the store at all.
    let (none, _) = reviewed(tiny::PR_NAME);
    assert!(said(&none, "measured").contains("not changed"));
}

#[test]
fn a_console_run_whose_klog_holds_a_user_id_fails() {
    let _l = lock();
    let (r, _) = reviewed(tiny::PR_UNMASKED);
    assert_eq!(
        outcome(&r, "hardware"),
        Outcome::Fail,
        "{}",
        said(&r, "hardware")
    );
    let s = said(&r, "hardware");
    assert!(s.contains("klog holds a user id unmasked"), "{s}");
    assert!(
        s.contains("not public"),
        "the raw capture is said not public: {s}"
    );
    assert!(
        !r.summary.contains(tiny::REVIEW_USER_ID),
        "the id is never repeated"
    );
    // Control: the same run cut as the cut masks it holds none.
    let (masked, _) = reviewed(tiny::PR_MASKED);
    let s = said(&masked, "hardware");
    assert!(!s.contains("unmasked ("), "{s}");
    assert!(s.contains("no user id unmasked"), "{s}");
}

#[test]
fn a_symbolic_link_is_never_followed_and_fails() {
    let _l = lock();
    let (r, _) = reviewed(tiny::PR_LINK);
    assert_eq!(outcome(&r, "files"), Outcome::Fail, "{}", said(&r, "files"));
    assert!(said(&r, "files").contains("a symbolic link"));
    // Nothing of what it points at is read: the review's side holds no such file.
    let head = scratch()
        .join(tiny::REVIEW)
        .join("cache/review")
        .read_dir()
        .expect("the review cache")
        .flatten()
        .map(|e| e.path().join(&r.head).join("names/libSceTinyLink.yaml"))
        .collect::<Vec<_>>();
    assert!(head.iter().all(|p| !p.exists()), "{head:?}");
    // Control: a pull request of plain files passes.
    let (ok, _) = reviewed(tiny::PR_NAME);
    assert_eq!(outcome(&ok, "files"), Outcome::Pass);
}

/// A library's names/ and annotations/ added: each file one change of its own, then what it
/// holds; neither file's own keys (`schema`, `library`, `image`) is listed as an entry. The
/// control: the pull request whose file was there lists no change of the file.
#[test]
fn a_new_file_is_one_change_and_its_own_keys_are_no_entries() {
    let _l = lock();
    let (r, _) = reviewed(tiny::PR_NEW_FILES);
    let said: Vec<(ChangeKind, &str, &str)> = r
        .changes
        .iter()
        .map(|c| (c.kind, c.subject.as_str(), c.file.as_str()))
        .collect();
    let names = format!("names/{}.yaml", tiny::TINY_CALLER);
    let annotations = format!("annotations/ps4/11.00/{}.yaml", tiny::TINY_CALLER);
    assert_eq!(
        said,
        vec![
            (ChangeKind::File, annotations.as_str(), annotations.as_str()),
            (
                ChangeKind::ImageStructure,
                tiny::REVIEW_LONG,
                annotations.as_str()
            ),
            (ChangeKind::File, names.as_str(), names.as_str()),
        ],
        "{}",
        r.summary
    );
    assert!(r
        .changes
        .iter()
        .all(|c| !["schema", "library", "image"].contains(&c.subject.as_str())));
    // Control: a file that was there is no change of its own.
    let (ok, _) = reviewed(tiny::PR_NAME);
    assert!(
        ok.changes.iter().all(|c| c.kind != ChangeKind::File),
        "{:?}",
        ok.changes
    );
}

#[test]
fn a_pull_request_named_as_an_option_or_nothing_is_refused_naming_its_field() {
    let _l = lock();
    let mut app = open();
    let against = app.revision();
    for pr in ["--upload-pack=touch /tmp/x", ""] {
        let r = app
            .start_job(StartJob {
                against,
                job: Job::Review { pr: pr.into() },
            })
            .expect_err("refused");
        assert!(
            matches!(&r, atlas_api::Refusal::Refused { field: Some(f), .. } if f == "pr"),
            "{r:?}"
        );
    }
    // Control: no review is open before one finished.
    assert!(app.review(app.revision()).is_err());
}

#[test]
fn atlas_fake_answers_the_review_project_as_atlas_app_does() {
    let _l = lock();
    let committed = atlas_fake::Fake::review().recording().clone();
    let q = atlas_fake::replay::Questions::of(&committed);
    assert_eq!(q.jobs, tiny::review_jobs(), "the recording asks other jobs");
    let mut again = || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(open())) };
    let asked = atlas_fake::replay::ask(&q, &mut again).unwrap_or_else(|e| panic!("{e}"));
    let d = atlas_fake::replay::differences(&committed, &asked);
    assert!(
        d.is_empty(),
        "atlas-app answers otherwise (run `cargo xtask record`):\n{}",
        d.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
    // Control: a review's answer perturbed is caught.
    let mut perturbed = committed;
    if let Some(r) = perturbed
        .jobs
        .iter_mut()
        .rev()
        .find_map(|(_, j)| j.as_mut().ok().and_then(|j| j.review.as_mut()))
    {
        r.review.summary.push_str("perturbed");
    }
    assert!(!atlas_fake::replay::differences(&perturbed, &asked).is_empty());
}

/// ATL-55.10: what each check found, as facts a front end words: the files changed, the conflict
/// added with its library, entry, code and the NID its name hashes to, the files no longer
/// generated and the library refused, measured/ untouched, no console run. The control: the name
/// every check passes adds no conflict and loses no file.
#[test]
fn each_check_says_what_it_found_as_facts() {
    use atlas_api::{Found, Remade};
    let _l = lock();
    let found = |r: &Review, check: &str| {
        r.checks
            .iter()
            .find(|c| c.check == check)
            .and_then(|c| c.found.clone())
            .unwrap_or_else(|| panic!("{check} carries no facts"))
    };
    let (r, _) = reviewed(tiny::PR_CONTRADICTION);
    assert_eq!(
        found(&r, "files"),
        Found::Files {
            changed: 1,
            not_plain: 0
        }
    );
    match found(&r, "check") {
        Found::Conflicts { new, .. } => {
            assert_eq!(new.len(), 1, "{new:?}");
            let c = &new[0];
            assert_eq!(c.library.as_deref(), Some(tiny::TINY));
            assert_eq!(c.subject, tiny::REVIEW_NO_SUCH);
            assert_eq!(c.code, "not-measured");
            assert_eq!(c.nid, Some(atlas_shared::nid(tiny::REVIEW_NO_SUCH)));
        }
        other => panic!("{other:?}"),
    }
    match found(&r, "generated") {
        Found::Generated { gone, refused, .. } => {
            assert_eq!(refused, vec![tiny::TINY.to_string()]);
            assert!(
                gone.contains(&format!("include/orbis/{}.h", tiny::TINY)),
                "{gone:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        found(&r, "measured"),
        Found::Measured {
            measured: Remade::Untouched,
            files: 0
        }
    );
    assert_eq!(
        found(&r, "hardware"),
        Found::Hardware { runs: 0, faults: 0 }
    );
    // Control: the name every check passes.
    let (ok, _) = reviewed(tiny::PR_NAME);
    assert!(matches!(found(&ok, "check"), Found::Conflicts { new, .. } if new.is_empty()));
    match found(&ok, "generated") {
        Found::Generated {
            changed,
            gone,
            refused,
            ..
        } => {
            assert!(changed > 0);
            assert!(gone.is_empty() && refused.is_empty());
        }
        other => panic!("{other:?}"),
    }
}

/// `job` run to its end on `app` and finished: its last progress, and the answer to finishing it.
fn ran(
    app: &mut atlas_app::api::App,
    job: Job,
) -> Result<(atlas_api::JobProgress, String), atlas_api::Refusal> {
    let against = app.revision();
    let started = app.start_job(StartJob { against, job })?;
    let since = std::time::Instant::now();
    let p = loop {
        let p = started.watch.progress();
        if p.state.ended() || since.elapsed().as_secs() > 600 {
            break p;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    let applied = app.finish_job(started.id)?;
    Ok((p, applied.message))
}

/// The working tree reviewed by Review what I changed (ATL-72).
fn mine_reviewed(app: &mut atlas_app::api::App) -> Review {
    let (p, _) = ran(app, Job::ReviewChanges).unwrap_or_else(|r| panic!("{r}"));
    assert!(
        matches!(p.state, JobState::Succeeded { .. }),
        "{:?}\n{}",
        p.state,
        p.lines.join("\n")
    );
    app.review(app.revision()).unwrap_or_else(|r| panic!("{r}"))
}

fn repo() -> PathBuf {
    scratch().join(tiny::REVIEW).join(tiny::REPO)
}

/// git in the review project as a test makes a commit there: no configuration of the machine's.
fn git_as(args: &[&str]) -> String {
    let home = scratch().join(tiny::REVIEW).join(tiny::MINE_HOME);
    let out = atlas_shared::git::git()
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .arg("-C")
        .arg(repo())
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn commit_job(per_library: bool) -> Job {
    Job::Commit {
        per_library,
        edited: Vec::new(),
    }
}

fn refusal(r: Result<(atlas_api::JobProgress, String), atlas_api::Refusal>) -> String {
    match r {
        Err(atlas_api::Refusal::Refused { why, .. }) => why,
        other => panic!("not refused: {other:?}"),
    }
}

/// ATL-72 #1: the working tree against HEAD: each saved change listed per platform and library
/// with the checks and the generated result, the unsaved edit named and not in it, a file not
/// tracked outside the data not read. The control: with nothing unsaved, nothing is named.
#[test]
fn what_i_changed_is_reviewed_against_head_its_unsaved_edits_named_and_left_out() {
    let _l = lock();
    let mut app = open();
    let head = git(&["rev-parse", "HEAD"]);
    let doc = "Unsaved words of the person's.";
    let against = app.revision();
    app.command(atlas_api::Command {
        against,
        edit: atlas_api::Edit::Doc {
            function: atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE)),
            param: None,
            text: doc.into(),
            source: support::reading(
                &app,
                &atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE)),
            ),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("{r}"));
    let r = mine_reviewed(&mut app);
    assert_eq!(r.pr, atlas_api::WORKING_TREE);
    assert_eq!(r.base, head.trim());
    assert_eq!(r.verdict, Verdict::Accept, "{}", said(&r, "check"));
    let m = r.mine.clone().expect("a review of the working tree");
    assert_eq!(m.unsaved.len(), 1, "{:?}", m.unsaved);
    let files: Vec<&str> = r.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        files,
        vec![
            format!("names/{}.yaml", tiny::TINY),
            format!("sets/{}.list", tiny::SET)
        ]
    );
    assert!(m.outside.is_empty(), "{:?}", m.outside);
    let named = r
        .changes
        .iter()
        .find(|c| c.subject == tiny::TINY_PAGE)
        .unwrap_or_else(|| panic!("{:?}", r.changes));
    assert!(named
        .fields
        .iter()
        .any(|f| f.field == "params.0.name" && f.after.as_deref() == Some(tiny::MINE_PARAM)));
    assert!(
        !serde_json::to_string(&r.changes)
            .unwrap_or_default()
            .contains(doc),
        "the unsaved edit is not in the review"
    );
    let ps4 = &m.libraries[0];
    assert_eq!(
        (ps4.platform.as_deref(), ps4.library.as_str()),
        (Some("ps4"), tiny::TINY)
    );
    assert_eq!(ps4.named, vec![tiny::TINY_PAGE.to_string()]);
    assert_eq!(m.libraries.last().and_then(|l| l.platform.clone()), None);
    assert_eq!(r.summary, m.message);
    assert!(
        m.message
            .starts_with(&format!("data: {}: 1 named", tiny::TINY)),
        "{}",
        m.message
    );
    assert!(
        said(&r, "generated").contains(&format!("include/orbis/{}.h", tiny::TINY)),
        "{}",
        said(&r, "generated")
    );
    // Nothing of the working tree or of HEAD changed.
    assert_eq!(git(&["rev-parse", "HEAD"]), head);
    // Control: with no edit unsaved, none is named.
    let mut fresh = open();
    let again = mine_reviewed(&mut fresh);
    assert!(again.mine.expect("mine").unsaved.is_empty());
}

/// atl-107.64: nothing changed is no accept, whichever way it is reviewed: it says why, no check is
/// said to pass, and nothing merges or commits. The control is every other test here, each over
/// something changed; one pull request is reviewed at the end with the same project.
#[test]
fn a_review_with_nothing_changed_says_why_and_accepts_nothing() {
    let _l = lock();
    let mut app = open();
    git(&["stash", "--include-untracked", "--quiet"]);
    let mine = mine_reviewed(&mut app);
    git(&["stash", "pop", "--quiet"]);
    let head = git(&["rev-parse", "HEAD"]).trim().to_string();
    ran(&mut app, Job::Review { pr: "HEAD".into() }).unwrap();
    let pull = app.review(app.revision()).unwrap();
    for (r, said) in [
        (&mine, "no file of the data differs from HEAD"),
        (&pull, "already in the project's HEAD, on main"),
    ] {
        let Verdict::Nothing { why } = &r.verdict else {
            panic!("{:?}", r.verdict)
        };
        assert!(why.contains(said), "{why}");
        assert!(r.files.is_empty() && r.checks.is_empty(), "{:?}", r.checks);
        assert!(!r.summary.contains("accept"), "{}", r.summary);
    }
    assert_eq!(pull.base, head);
    assert!(
        pull.summary.contains("nothing to review"),
        "{}",
        pull.summary
    );
    let why = app
        .merge_review(atlas_api::MergeReview {
            against: app.revision(),
            pr: "HEAD".into(),
            head,
        })
        .unwrap_err()
        .to_string();
    assert!(why.contains("nothing to merge"), "{why}");
    // Control: the same project's pull request that changes a name is accepted, its base said.
    ran(
        &mut app,
        Job::Review {
            pr: tiny::PR_NAME.into(),
        },
    )
    .unwrap();
    let r = app.review(app.revision()).unwrap();
    assert_eq!(r.verdict, Verdict::Accept, "{}", r.summary);
    assert_eq!(r.against, "the project's HEAD, on main");
    assert!(r.summary.contains(&r.against), "{}", r.summary);
}

/// ATL-72 #2: a commit made from the review, as the person (the repository's identity, his
/// configuration, no trailer), of the files the review read; refused while a file outside the
/// data is changed (named and left alone) and when HEAD moved, made once they are put back;
/// refused again once made.
#[test]
fn a_commit_from_the_review_is_the_person_s_and_refused_when_head_moved_or_a_file_is_outside() {
    let _l = lock();
    let mut app = open();
    let r = mine_reviewed(&mut app);
    let m = r.mine.clone().expect("mine");
    let start = git(&["rev-parse", "HEAD"]);
    // A file outside the data changed: refused, named, and left as it is.
    let keep = repo().join("hardware/.keep");
    std::fs::write(&keep, "the person's own\n").expect("write");
    let why = refusal(ran(&mut app, commit_job(false)));
    assert!(why.contains("hardware/.keep"), "{why}");
    assert_eq!(
        std::fs::read_to_string(&keep).expect("read"),
        "the person's own\n"
    );
    std::fs::write(&keep, "").expect("write");
    // HEAD moved since the review: refused.
    git_as(&[
        "-c",
        "user.name=Someone",
        "-c",
        "user.email=someone@example.invalid",
        "commit",
        "--quiet",
        "--allow-empty",
        "-m",
        "elsewhere",
    ]);
    let why = refusal(ran(&mut app, commit_job(false)));
    assert!(why.contains("HEAD moved"), "{why}");
    // Control: both put back, the commit is made.
    git_as(&["reset", "--quiet", "--soft", start.trim()]);
    let (p, _) = ran(&mut app, commit_job(false)).unwrap_or_else(|r| panic!("{r}"));
    assert!(
        matches!(p.state, JobState::Succeeded { .. }),
        "{:?} {:?}",
        p.state,
        p.lines
    );
    let after = app.review(app.revision()).expect("the review");
    let made = after.mine.expect("mine").committed;
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(git(&["rev-parse", "HEAD"]).trim(), made[0].commit);
    assert_eq!(
        git(&["log", "-1", "--format=%an <%ae>|%P"]).trim(),
        format!(
            "{} <{}>|{}",
            tiny::MINE_AUTHOR_NAME,
            tiny::MINE_AUTHOR_EMAIL,
            start.trim()
        )
    );
    let body = git(&["log", "-1", "--format=%B"]);
    assert_eq!(body.trim_end(), m.message.trim_end());
    for trailer in ["Co-Authored-By", "Claude", "Signed-off-by"] {
        assert!(!body.contains(trailer), "{body}");
    }
    let held = git(&["show", "--name-only", "--format=", "HEAD"]);
    assert_eq!(
        held.trim(),
        format!("names/{}.yaml\nsets/{}.list", tiny::TINY, tiny::SET)
    );
    assert!(
        repo().join(tiny::MINE_UNTRACKED).is_file(),
        "the person's own file is left alone"
    );
    assert_eq!(git(&["status", "--porcelain", "--untracked-files=no"]), "");
    // Committed once, it is not committed again from the same review.
    let why = refusal(ran(&mut app, commit_job(false)));
    assert!(why.contains("committed already"), "{why}");
}

/// ATL-72 #2: one commit per library, each with its own files and message. The control: whole,
/// it is one commit (the test above).
#[test]
fn one_commit_per_library_gives_a_commit_each() {
    let _l = lock();
    let mut app = open();
    let r = mine_reviewed(&mut app);
    let parts = r.mine.expect("mine").parts;
    assert_eq!(parts.len(), 2, "{parts:?}");
    let start = git(&["rev-parse", "HEAD"]);
    let (p, _) = ran(&mut app, commit_job(true)).unwrap_or_else(|r| panic!("{r}"));
    assert!(matches!(p.state, JobState::Succeeded { .. }), "{:?}", p);
    let log = git(&["log", "--format=%H %s", &format!("{}..HEAD", start.trim())]);
    let subjects: Vec<&str> = log.lines().rev().collect();
    assert_eq!(subjects.len(), 2, "{log}");
    for (line, part) in subjects.iter().zip(&parts) {
        let (commit, subject) = line.split_once(' ').expect("a commit");
        assert_eq!(subject, part.message.lines().next().unwrap_or_default());
        let held = git(&["show", "--name-only", "--format=", commit]);
        assert_eq!(held.trim(), part.files.join("\n"));
    }
    assert!(parts[0].of.contains(tiny::TINY) && parts[1].of == "other files");
}

/// ATL-72 #2: a check that fails refuses the commit. The control: the working tree every check
/// passes is committed (the tests above).
#[test]
fn a_check_that_fails_refuses_the_commit() {
    let _l = lock();
    let mut app = open();
    let names = repo().join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&names).expect("names");
    let added = text.replacen(
        "functions:\n",
        &format!(
            "functions:\n- function: \"{}\"\n  returns: \"int32_t\"\n  sources:\n  - {{\"for\": \
             [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the synthetic module's own \
             source\"}}\n",
            tiny::REVIEW_NO_SUCH
        ),
        1,
    );
    std::fs::write(&names, added).expect("write");
    let r = mine_reviewed(&mut app);
    assert_eq!(outcome(&r, "check"), Outcome::Fail, "{}", said(&r, "check"));
    let start = git(&["rev-parse", "HEAD"]);
    let why = refusal(ran(&mut app, commit_job(false)));
    assert!(why.contains("a check fails"), "{why}");
    assert_eq!(git(&["rev-parse", "HEAD"]), start);
}

/// tiny measured on both platforms (atlas_app::tiny::both) made a repository of one commit:
/// where a review of the working tree checks PS5's files too.
fn both() -> &'static Path {
    static BOTH: OnceLock<PathBuf> = OnceLock::new();
    BOTH.get_or_init(|| {
        let dir = tiny::both(scratch()).unwrap_or_else(|e| panic!("{e}"));
        let repo = dir.join(tiny::REPO);
        for args in [
            &["init", "--quiet", "-b", "main"][..],
            &["add", "--all"],
            &["commit", "--quiet", "-m", "tiny on both"],
        ] {
            let out = atlas_shared::git::git()
                .env("HOME", &dir)
                .env("XDG_CONFIG_HOME", &dir)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .arg("-C")
                .arg(&repo)
                .args([
                    "-c",
                    "user.name=Tiny Owner",
                    "-c",
                    "user.email=tiny-owner@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .expect("git runs");
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        dir
    })
}

/// ATL-72: a PS5 file the working tree changes is checked on PS5: a function no PS5 export
/// hashes to is a new contradiction there. The control: a PS5 parameter named anew passes, and
/// is told under PS5 in the review's tally.
#[test]
fn a_ps5_file_changed_is_checked_on_ps5() {
    let _l = lock();
    let dir = both();
    let names = dir
        .join(tiny::REPO)
        .join(format!("names/ps5/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&names).expect("PS5's names");
    let review = |edited: &str| {
        std::fs::write(&names, edited).expect("write");
        let mut app = tiny::open_both(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        mine_reviewed(&mut app)
    };
    let added = text.replacen(
        "functions:\n",
        &format!(
            "functions:\n- function: \"{}\"\n  returns: \"int32_t\"\n  sources:\n  - {{\"for\": \
             [\"returns\"], \"kind\": \"measurement\", \"fact\": \"the synthetic module's own \
             source\"}}\n",
            tiny::REVIEW_NO_SUCH
        ),
        1,
    );
    let r = review(&added);
    assert_eq!(outcome(&r, "check"), Outcome::Fail, "{}", said(&r, "check"));
    assert!(
        said(&r, "check").contains(&format!("PS5: new: names/ps5/{}.yaml", tiny::TINY)),
        "{}",
        said(&r, "check")
    );
    // Control: a parameter named anew on PS5 passes, told under PS5.
    let renamed = text.replacen("\"name\": \"data\"", "\"name\": \"bytes\"", 1);
    assert_ne!(renamed, text);
    let ok = review(&renamed);
    std::fs::write(&names, &text).expect("put back");
    assert_eq!(
        outcome(&ok, "check"),
        Outcome::Pass,
        "{}",
        said(&ok, "check")
    );
    let m = ok.mine.expect("mine");
    assert!(
        m.libraries
            .iter()
            .any(|l| l.platform.as_deref() == Some("ps5") && !l.named.is_empty()),
        "{:?}",
        m.libraries
    );
    assert!(
        m.message.contains(&format!("PS5 {}", tiny::TINY)),
        "{}",
        m.message
    );
}

#[test]
fn review_keeps_a_models_reading_distinct_from_a_persons() {
    let _l = lock();
    let (review, app) = reviewed(tiny::PR_MODEL);
    assert_eq!(review.verdict, Verdict::Accept, "{}", review.summary);
    assert_eq!(review.changes.len(), 1);
    let change = &review.changes[0];
    let source_change = change
        .fields
        .iter()
        .find(|f| f.field == "sources")
        .expect("source changed");
    let function = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE));
    let listing = app.listing(app.revision(), &function).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    let insn: String = line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    let model = format!(
        "model-reading example/model libSceTiny.sprx {:#x} {insn}",
        line.address.unwrap()
    );
    assert!(source_change.after.as_deref().unwrap().contains(&model));
    assert!(!source_change
        .before
        .as_deref()
        .unwrap()
        .contains("model-reading"));
    assert!(change.sources.iter().any(|s| s.contains(&model)));
    assert!(review.summary.contains(&model));
    let function_row = app.review_functions(app.revision()).unwrap().remove(0);
    let detail = app
        .review_function_detail(app.revision(), &function_row.id)
        .unwrap();
    let choice = detail
        .choices
        .iter()
        .find(|c| {
            c.sources
                .iter()
                .any(|s| matches!(s.source, atlas_api::Source::ModelReading { .. }))
        })
        .unwrap();
    assert!(choice.sources.iter().any(|s| matches!(&s.source, atlas_api::Source::ModelReading { model, insn: quote, .. } if model == "example/model" && quote == &insn)));
    // Control: a person's renamed parameter has no model attribution.
    let (person, _) = reviewed(tiny::PR_NAME);
    assert!(person
        .changes
        .iter()
        .flat_map(|c| &c.choices)
        .flat_map(|c| &c.sources)
        .all(|s| !matches!(s.source, atlas_api::Source::ModelReading { .. })));
    assert!(!person
        .changes
        .iter()
        .flat_map(|c| &c.sources)
        .any(|s| s.contains("model-reading")));
}

// ATL-107.5: ordinary accepted edits stand in for the later submit_function path. All git
// commands use the GIT_*-clearing helper, in tiny's temporary repository and model worktrees.
#[derive(Default)]
struct BatchPrs {
    calls: Vec<atlas_app::model_batch::PullRequest>,
    fail: bool,
    remote: Option<String>,
}

impl atlas_app::model_batch::PullRequests for BatchPrs {
    fn create(&mut self, request: &atlas_app::model_batch::PullRequest) -> Result<String, String> {
        if let Some(remote) = &self.remote {
            assert_eq!(
                remote_git(
                    remote,
                    &["rev-parse", &format!("refs/heads/{}", request.head)]
                ),
                repo_git(&request.worktree, &["rev-parse", "HEAD"]),
                "the remote must have the current commit before PR creation"
            );
        }
        self.calls.push(request.clone());
        if self.fail {
            Err("synthetic PR failure".into())
        } else {
            Ok("https://example.invalid/orbdata/pull/1".into())
        }
    }
}

fn model_batch(name: &str, limit: usize) -> (atlas_app::model_batch::Batch, atlas_app::api::App) {
    // Reset the synthetic source only. The batch creates and writes its own new branch.
    let _ = open();
    model_batch_at(name, limit, &repo())
}

fn model_batch_at(
    name: &str,
    limit: usize,
    source: &Path,
) -> (atlas_app::model_batch::Batch, atlas_app::api::App) {
    model_batch_on(name, limit, source, "main", None)
}

fn model_batch_on(
    name: &str,
    limit: usize,
    source: &Path,
    base: &str,
    firmware: Option<&str>,
) -> (atlas_app::model_batch::Batch, atlas_app::api::App) {
    let config = atlas_app::model_batch::Config {
        model: "Synthetic Model".into(),
        author_email: "model@example.invalid".into(),
        branch: format!("models/{name}"),
        base: base.into(),
        library: tiny::TINY.into(),
        functions_per_batch: std::num::NonZeroUsize::new(limit).expect("nonzero"),
    };
    let batch = atlas_app::model_batch::Batch::create(source, &source.with_file_name(name), config)
        .expect("a model worktree");
    let mut inputs = tiny::inputs(&support::settings());
    inputs.root = batch.worktree().to_path_buf();
    inputs.firmware = firmware.map(str::to_string);
    let parent = source.parent().expect("review").to_path_buf();
    inputs.modules = parent.join("store");
    inputs.corpora = Some(parent.join("store"));
    inputs.freebsd_pages = vec![
        (parent.join("freebsd"), tiny::TINY_TREE.into()),
        (parent.join("freebsd-older"), tiny::TINY_OLDER_TREE.into()),
    ];
    inputs.review_cache = Some(parent.join(format!("cache-{name}")));
    inputs.xrefs_cache = None;
    inputs.c_cache = None;
    let home = scratch()
        .join(tiny::REVIEW)
        .join(tiny::MINE_HOME)
        .display()
        .to_string();
    inputs.git_env = vec![
        ("HOME".into(), home.clone()),
        ("XDG_CONFIG_HOME".into(), home),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
    ];
    let app = atlas_app::api::App::open(inputs, Some(parent.join("store")), tiny::TINY, name)
        .expect("open the model's project");
    (batch, app)
}

fn model_doc(app: &mut atlas_app::api::App, name: &str, text: &str) -> atlas_api::FunctionId {
    let function = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(name));
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::Doc {
            function: function.clone(),
            param: None,
            text: text.into(),
            source: atlas_api::Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: "0x0".into(),
            },
            also: vec![],
        },
    })
    .expect("ordinary accepted edit");
    function
}

fn batch_git(batch: &atlas_app::model_batch::Batch, args: &[&str]) -> String {
    repo_git(batch.worktree(), args)
}

fn remote_git(remote: &str, args: &[&str]) -> String {
    repo_git(Path::new(remote), args)
}

fn repo_git(root: &Path, args: &[&str]) -> String {
    let out = atlas_testkit::git::git()
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A fresh local bare remote, never GitHub or the source checkout's remote.
fn local_publisher(batch: &atlas_app::model_batch::Batch) -> atlas_app::model_batch::GitPublisher {
    let remote = batch.worktree().with_extension("git");
    batch_git(
        batch,
        &["init", "--quiet", "--bare", remote.to_str().expect("path")],
    );
    atlas_app::model_batch::GitPublisher {
        remote: remote.to_str().expect("path").into(),
    }
}

#[test]
fn unreadable_commit_metadata_keeps_every_function_reviewable_with_valid_path_controls() {
    let _l = lock();
    let (mut batch, mut model) = model_batch("review-unreadable-model", 50);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs::default();
    let first = model_doc(&mut model, tiny::TINY_PAGE, "First reviewable function.");
    batch
        .accepted(&mut model, &first, false, &mut publisher, &mut prs)
        .unwrap();
    let second = model_doc(
        &mut model,
        "sceTinyTakesMode",
        "Second reviewable function.",
    );
    let run = atlas_api::ModelRun {
        model: "Synthetic Model".into(),
        escalations: vec![atlas_api::ModelEscalation {
            model: "synthetic/first".into(),
            reason: atlas_api::ModelEscalationReason::LowConfidence {
                confidence: "0.4".into(),
                threshold: "0.7".into(),
            },
        }],
    };
    batch
        .accepted_with_run(
            &mut model,
            &second,
            false,
            Some(&run),
            &mut publisher,
            &mut prs,
        )
        .unwrap();
    let valid = batch_git(&batch, &["log", "-1", "--format=%B"]);
    let block = atlas_app::model_batch::model_run_trailer(&run).unwrap();
    let pr = batch.worktree().display().to_string();
    let amend = |message: &str| {
        batch_git(
            &batch,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "--amend",
                "-m",
                message,
            ],
        );
    };
    let check = |unreadable, unknown| {
        let (_, reviewer) = reviewed(&pr); // The entire Review job must succeed.
        let functions = reviewer.review_functions(reviewer.revision()).unwrap();
        assert_eq!(functions.len(), 2, "{functions:?}");
        let unchanged = functions.iter().find(|f| f.id.function == first).unwrap();
        assert!(!unchanged.model_run_unreadable);
        assert!(unchanged.model_run.as_ref().unwrap().escalations.is_empty());
        let function = functions.iter().find(|f| f.id.function == second).unwrap();
        assert!(!function.changes.is_empty());
        assert_eq!(function.model_run_unreadable, unreadable);
        let words = atlas_api::words::review_model_run(function);
        assert_eq!(
            words.iter().any(|w| w == "Model record could not be read"),
            unreadable
        );
        if unknown {
            assert!(function.model_run.is_none());
            assert!(words.iter().any(|w| w == "Choosing model unknown"));
        } else if unreadable {
            let fallback = function.model_run.as_ref().unwrap();
            assert_eq!(fallback.model, run.model);
            assert!(fallback.escalations.is_empty());
        } else {
            assert_eq!(function.model_run.as_ref(), Some(&run));
            assert!(words
                .iter()
                .any(|w| w == "Escalated from synthetic/first: confidence 0.4 below 0.7"));
        }
        // The metadata warning must not prevent opening the changed material.
        assert!(!reviewer
            .review_function_detail(reviewer.revision(), &function.id)
            .unwrap()
            .manual
            .is_empty());
    };
    check(false, false);
    for (message, unknown) in [
        (
            valid.replace(block.trim_end(), "Atlas-Model-Run-v1: not-json"),
            false,
        ),
        (format!("{valid}\n{block}"), false),
        (
            valid.replace(
                "\"model\":\"Synthetic Model\"",
                "\"model\":\"synthetic/other\"",
            ),
            false,
        ),
        (
            valid.replace("\"confidence\":\"0.4\"", "\"confidence\":\"NaN\""),
            false,
        ),
        (format!("{valid}\nModel: Synthetic Model"), true),
        (valid.replace("Model: Synthetic Model", "Model:"), true),
        (valid.replace("Model: Synthetic Model\n", ""), true),
        (valid.replace("Platform: ps4", "Platform: invalid"), false),
        (format!("{valid}\nPlatform: ps5"), false),
        (valid.replace("Platform: ps4\n", ""), false),
        (valid.replace("Firmware: 11.00", "Firmware: invalid"), false),
        (format!("{valid}\nFirmware: 9.00"), false),
        (valid.replace("Firmware: 11.00\n", ""), false),
        (valid.replacen("data: ", "unreadable subject: ", 1), false),
    ] {
        amend(&message);
        check(true, unknown);
        // Control for every corruption: the same choices with valid metadata retain the path.
        amend(&valid);
        check(false, false);
    }
}

#[test]
fn a_model_commits_each_function_as_its_author_and_the_limit_opens_one_pr() {
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-limit", 2);
    let source_head = git(&["rev-parse", "HEAD"]);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs {
        remote: Some(publisher.remote.clone()),
        ..Default::default()
    };
    // Control: nothing submitted means no commit and no PR; a batch before its limit stays open.
    let initial = batch_git(&batch, &["rev-parse", "HEAD"]);
    // Control: creating a local batch has not published any branch.
    assert!(remote_git(&publisher.remote, &["for-each-ref"]).is_empty());
    assert!(batch.open_pull_request(&mut publisher, &mut prs).is_err());
    let f = model_doc(&mut app, tiny::TINY_PAGE, "First accepted description.");
    let mut provenance = atlas_api::ModelRun {
        model: "Wrong model".into(),
        escalations: vec![],
    };
    assert!(batch
        .accepted_with_run(
            &mut app,
            &f,
            false,
            Some(&provenance),
            &mut publisher,
            &mut prs
        )
        .unwrap_err()
        .contains("differs"));
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), initial);
    assert!(
        batch_git(&batch, &["status", "--porcelain"]).is_empty(),
        "a mismatched choosing model refuses before saving"
    );
    // Control: matching the batch's model allows this exact pending edit to commit.
    provenance.model = "Synthetic Model".into();
    let first = batch
        .accepted_with_run(
            &mut app,
            &f,
            false,
            Some(&provenance),
            &mut publisher,
            &mut prs,
        )
        .expect("first commit");
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD^"]), initial);
    assert_eq!(
        batch_git(&batch, &["log", "-1", "--format=%an <%ae>"]),
        "Synthetic Model <model@example.invalid>"
    );
    let message = batch_git(&batch, &["log", "-1", "--format=%B"]);
    assert!(
        message.contains("\nPlatform: ps4\nFirmware: 11.00"),
        "{message}"
    );
    assert!(!batch.ended());
    assert!(prs.calls.is_empty());
    assert!(app
        .history(app.revision())
        .expect("history")
        .undo
        .is_empty());
    assert!(
        batch_git(&batch, &["show", "--format=", "HEAD"]).contains("First accepted description.")
    );
    let g = model_doc(&mut app, "sceTinyTakesMode", "Second accepted description.");
    let second = batch
        .accepted(&mut app, &g, false, &mut publisher, &mut prs)
        .expect("second commit");
    assert_ne!(first.commit, second.commit);
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD^"]), first.commit);
    let diff = batch_git(&batch, &["show", "--format=", "HEAD"]);
    assert!(diff.contains("Second accepted description."));
    assert!(!diff.contains("+  doc: \"First accepted description."));
    assert_eq!(batch.function_count(), 2);
    assert!(batch.ended());
    assert_eq!(prs.calls.len(), 1);
    assert_eq!(prs.calls[0].head, "models/model-limit");
    assert_eq!(prs.calls[0].base, "main");
    assert_eq!(prs.calls[0].worktree, batch.worktree());
    assert!(prs.calls[0].body.contains(&f.function));
    assert!(prs.calls[0].body.contains(&g.function));
    batch
        .open_pull_request(&mut publisher, &mut prs)
        .expect("already open");
    assert_eq!(prs.calls.len(), 1);
    // A returned function adds a commit on the same branch and belongs to the same PR.
    model_doc(&mut app, tiny::TINY_PAGE, "Corrected description.");
    batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect("correction");
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD^"]), second.commit);
    assert_eq!(
        batch_git(&batch, &["branch", "--show-current"]),
        "models/model-limit"
    );
    assert_eq!(batch.function_count(), 2);
    assert_eq!(prs.calls.len(), 1);
    let remote_head = remote_git(
        &publisher.remote,
        &["rev-parse", "refs/heads/models/model-limit"],
    );
    assert_eq!(remote_head, batch_git(&batch, &["rev-parse", "HEAD"]));
    assert_ne!(
        remote_head, second.commit,
        "the existing PR receives the correction"
    );
    let contents = remote_git(
        &publisher.remote,
        &["show", &format!("{remote_head}:names/{}.yaml", tiny::TINY)],
    );
    assert!(contents.contains("Corrected description."));
    assert!(!contents.contains("First accepted description."));
    assert_eq!(
        git(&["rev-parse", "HEAD"]),
        source_head,
        "the source branch never moves"
    );
    // The list reads the model's one-commit-per-function identities, including the correction.
    let listed_app = open().with_pull_requests(ListedPulls(vec![atlas_api::PullRequestHead {
        pr: batch.worktree().display().to_string(),
        title: "Synthetic model batch".into(),
        head: remote_head.clone(),
        base: String::new(),
        branch: String::new(),
    }]));
    let listed = listed_app.pull_requests(listed_app.revision()).unwrap();
    assert_eq!(listed[0].functions.len(), 2);
    assert_eq!(
        listed[0]
            .functions
            .iter()
            .find(|r| r.id.function == f)
            .unwrap()
            .head,
        remote_head
    );
    // Control: the second function's last changing commit remains its own.
    assert_eq!(
        listed[0]
            .functions
            .iter()
            .find(|r| r.id.function == g)
            .unwrap()
            .head,
        second.commit
    );
    // Control for author scoping: a later person's Commit on the same App uses the owner.
    model_doc(&mut app, tiny::TINY_PAGE, "A person's later description.");
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::Save { confirmed: vec![] },
    })
    .expect("save");
    mine_reviewed(&mut app);
    ran(&mut app, commit_job(false)).expect("the person's commit");
    assert_eq!(
        batch_git(&batch, &["log", "-1", "--format=%an <%ae>"]),
        format!("{} <{}>", tiny::MINE_AUTHOR_NAME, tiny::MINE_AUTHOR_EMAIL)
    );
}

#[test]
fn library_end_closes_before_the_default_limit_and_a_failed_pr_retries_without_a_commit() {
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-library", 50);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs {
        remote: Some(publisher.remote.clone()),
        fail: true,
        ..Default::default()
    };
    let f = model_doc(&mut app, tiny::TINY_PAGE, "End of this library.");
    let why = batch
        .accepted(&mut app, &f, true, &mut publisher, &mut prs)
        .expect_err("PR failure");
    assert!(why.contains("synthetic PR failure"), "{why}");
    assert!(batch.ended());
    assert_eq!(batch.function_count(), 1);
    let head = batch_git(&batch, &["rev-parse", "HEAD"]);
    // Control: no second commit on retry, and a failed PR has no accepted URL.
    assert!(batch.pull_request().is_none());
    prs.fail = false;
    batch
        .open_pull_request(&mut publisher, &mut prs)
        .expect("retry PR");
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), head);
    assert_eq!(prs.calls.len(), 2);
    assert_eq!(prs.calls[0], prs.calls[1]);
    assert_eq!(
        batch.pull_request(),
        Some("https://example.invalid/orbdata/pull/1")
    );
    let other = model_doc(&mut app, "sceTinyTakesMode", "Another function.");
    assert!(batch
        .accepted(&mut app, &other, false, &mut publisher, &mut prs)
        .is_err());
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), head);
}

#[test]
fn the_model_batch_keeps_the_commit_gate_and_a_refusing_hook_does_not_count() {
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-hook", 1);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs {
        remote: Some(publisher.remote.clone()),
        ..Default::default()
    };
    let f = model_doc(&mut app, tiny::TINY_PAGE, "A checked description.");
    let initial = batch_git(&batch, &["rev-parse", "HEAD"]);
    // The test's hooks live outside .git/hooks and apply only in this temporary repository.
    let hooks = scratch().join("model-hooks");
    std::fs::create_dir_all(&hooks).expect("hooks dir");
    let hook = hooks.join("pre-commit");
    std::fs::write(
        &hook,
        "#!/bin/sh\necho 'synthetic hook refuses' >&2\nexit 1\n",
    )
    .expect("hook");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    batch_git(
        &batch,
        &["config", "core.hooksPath", hooks.to_str().expect("path")],
    );
    let refused = batch.accepted(&mut app, &f, false, &mut publisher, &mut prs);
    batch_git(&batch, &["config", "--unset", "core.hooksPath"]);
    assert!(refused
        .expect_err("hook refusal")
        .contains("synthetic hook refuses"));
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), initial);
    assert_eq!(batch.function_count(), 0);
    assert!(prs.calls.is_empty());
    assert!(
        batch_git(&batch, &["status", "--porcelain"]).is_empty(),
        "a refused commit restores the function's writes and index to HEAD"
    );
    // Control: in a fresh App and batch, the same edit with the passing hook commits once.
    // The failed App still holds its prior save state; the describe loop stops on failure.
    let (mut batch, mut app) = model_batch("model-hook-control", 1);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs {
        remote: Some(publisher.remote.clone()),
        ..Default::default()
    };
    let f = model_doc(&mut app, tiny::TINY_PAGE, "A checked description.");
    batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect("retry accepted function");
    assert_eq!(batch.function_count(), 1);
    assert_eq!(prs.calls.len(), 1);
}

#[test]
fn model_batch_refuses_an_alternate_identity_before_saving_with_base_control() {
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-alternate-image", 50);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs::default();
    let f = model_doc(&mut app, tiny::TINY_PAGE, "A checked description.");
    let initial = batch_git(&batch, &["rev-parse", "HEAD"]);
    let history = app.history(app.revision()).unwrap();
    assert!(!history.undo.is_empty());
    let alternate = atlas_api::FunctionId::in_image(&f.library, &f.function, "alternate.sprx");
    assert_eq!(
        batch
            .accepted(&mut app, &alternate, false, &mut publisher, &mut prs)
            .unwrap_err(),
        "not found: no measured image for alternate.sprx"
    );
    assert_eq!(app.history(app.revision()).unwrap(), history);
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), initial);
    assert!(batch_git(&batch, &["status", "--porcelain"]).is_empty());
    assert_eq!(batch.function_count(), 0);
    assert!(prs.calls.is_empty());

    batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect("base identity commits the pending edit");
    assert_eq!(batch.function_count(), 1);
    assert_ne!(batch_git(&batch, &["rev-parse", "HEAD"]), initial);
    assert!(app.history(app.revision()).unwrap().undo.is_empty());
}

#[test]
fn two_functions_queued_together_cannot_be_committed_as_one_function() {
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-mixed", 50);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs {
        remote: Some(publisher.remote.clone()),
        ..Default::default()
    };
    let initial = batch_git(&batch, &["rev-parse", "HEAD"]);
    let f = model_doc(&mut app, tiny::TINY_PAGE, "First queued function.");
    model_doc(&mut app, "sceTinyTakesMode", "Second queued function.");
    let why = batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect_err("mixed functions");
    assert!(why.contains("outside this function"), "{why}");
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), initial);
    assert_eq!(batch.function_count(), 0);
    assert!(prs.calls.is_empty());
    // The one-function control is exercised by a_model_commits_each_function_as_its_author...
}

#[test]
fn a_batch_refuses_another_project_library_branch_or_head_before_saving() {
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-isolation", 50);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs {
        remote: Some(publisher.remote.clone()),
        ..Default::default()
    };
    let f = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE));
    let wrong = atlas_api::FunctionId::base(tiny::TINY_CALLER, f.function.clone());
    let why = batch
        .accepted(&mut app, &wrong, false, &mut publisher, &mut prs)
        .expect_err("other library");
    assert!(why.contains("one library"), "{why}");
    let mut other = open();
    let why = batch
        .accepted(&mut other, &f, false, &mut publisher, &mut prs)
        .expect_err("other project");
    assert!(why.contains("not open in the model's worktree"), "{why}");
    let initial = batch_git(&batch, &["rev-parse", "HEAD"]);
    batch_git(&batch, &["checkout", "--quiet", "--detach", &initial]);
    assert!(batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .is_err());
    batch_git(&batch, &["checkout", "--quiet", "models/model-isolation"]);
    batch_git(
        &batch,
        &[
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--allow-empty",
            "-m",
            "outside the coordinator",
        ],
    );
    let why = batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect_err("HEAD moved");
    assert!(why.contains("HEAD moved"), "{why}");
    assert_eq!(batch.function_count(), 0);
    assert!(prs.calls.is_empty());
    // Control: put the temporary branch back, and the same function in its own project commits.
    batch_git(&batch, &["reset", "--quiet", "--soft", &initial]);
    model_doc(
        &mut app,
        tiny::TINY_PAGE,
        "On the correct branch and project.",
    );
    batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect("isolated function");
    assert_eq!(batch.function_count(), 1);
}

/// Valid image annotations queued in the working tree, as the ordinary review gate reads them.
fn queued_annotations(
    batch: &atlas_app::model_batch::Batch,
    measured: &serde_json::Value,
    section: &str,
    entries: &[serde_json::Value],
) {
    let mut doc = atlas_choices::annotations::empty(
        tiny::TINY,
        measured["image"]["source_path"]
            .as_str()
            .expect("image path"),
        measured["image"]["sha256"].as_str().expect("image digest"),
    );
    doc.insert(section.into(), entries.into());
    let report = atlas_choices::annotations::check(&doc, Some(measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    let file = batch
        .worktree()
        .join(format!("annotations/ps5/7.00/{}.yaml", tiny::TINY));
    std::fs::create_dir_all(file.parent().expect("annotations directory")).expect("mkdir");
    std::fs::write(file, atlas_choices::annotations::write(&doc, "")).expect("queue annotations");
}

#[test]
fn preexisting_ps5_annotations_are_refused_and_preserved_with_clean_model_save_control() {
    let _l = lock();
    let source = both().join(tiny::REPO);
    let measured = atlas_format::layout::read(&source.join("measured/ps5"), tiny::TINY)
        .expect("PS5 measurement");
    let raw = atlas_measure::module_cache::find(&source.join(tiny::STORE), None, &measured)
        .expect("synthetic PS5 image");
    let image = atlas_image::image::Image::read(raw).expect("PS5 image reads");
    let internals: Vec<_> = image.unexported_starts().take(2).collect();
    assert_eq!(internals.len(), 2);
    let sources = |lines: Vec<atlas_decomp::listing::Line>| {
        let line = lines.iter().find(|line| line.address.is_some()).unwrap();
        serde_json::json!([{"for": ["name"], "kind": "model-reading", "model": "Synthetic Model",
            "image": "libSceTiny.sprx", "at": format!("{:#x}", line.address.unwrap()),
            "insn": atlas_app::reading::instruction(line)}])
    };
    // Locals of two exports and names of two internal functions exercise both scoped kinds.
    for (section, name) in [
        ("locals", "model-ps5-locals"),
        ("functions", "model-ps5-internals"),
    ] {
        let (mut batch, mut app) = model_batch_at(name, 50, &source);
        let mut publisher = local_publisher(&batch);
        let mut prs = BatchPrs::default();
        let f = atlas_api::FunctionId::base(
            tiny::TINY,
            if section == "locals" {
                atlas_shared::nid(tiny::TINY_PAGE)
            } else {
                format!("fn_{:x}", internals[0])
            },
        );
        let at = |name: &str| measured["functions"][atlas_shared::nid(name)]["address"].clone();
        let entries = if section == "locals" {
            [(tiny::TINY_PAGE, "first_local"), ("sceTinyTakesMode", "second_local")]
                .into_iter().map(|(function, name)| {
                    let lines = atlas_decomp::listing::list_export(&image, &atlas_shared::nid(function), &Default::default()).unwrap();
                    serde_json::json!({"function": at(function), "stack": "-0x8", "name": name, "sources": sources(lines)})
                }).collect::<Vec<_>>()
        } else {
            internals.iter().zip(["first_internal", "second_internal"]).map(|(&address, name)| {
                let (end, _) = image.unexported(address).unwrap();
                let lines = atlas_decomp::listing::list_range(&image, address, end, &Default::default()).unwrap();
                serde_json::json!({"address": format!("{address:#x}"), "name": name, "sources": sources(lines)})
            }).collect()
        };
        let initial = batch_git(&batch, &["rev-parse", "HEAD"]);
        queued_annotations(&batch, &measured, section, &entries);
        let file = batch
            .worktree()
            .join(format!("annotations/ps5/7.00/{}.yaml", tiny::TINY));
        let before = std::fs::read(&file).unwrap();
        let review = mine_reviewed(&mut app);
        assert_eq!(
            outcome(&review, "check"),
            Outcome::Pass,
            "{}",
            said(&review, "check")
        );
        assert_eq!(
            review
                .changes
                .iter()
                .filter(
                    |c| matches!(c.kind, ChangeKind::Local | ChangeKind::InternalFunction)
                        && c.function.is_none()
                )
                .count(),
            2
        );
        let why = batch
            .accepted(&mut app, &f, false, &mut publisher, &mut prs)
            .expect_err("two functions must be refused");
        assert!(why.contains("changes outside this run"), "{why}");
        assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), initial);
        assert_eq!(batch.function_count(), 0);
        assert!(prs.calls.is_empty());
        assert_eq!(
            std::fs::read(&file).unwrap(),
            before,
            "the coordinator never discards preexisting annotations"
        );
        // Control: remove our planted file, then submit an ordinary in-memory edit. Unlike
        // externally queued files, the model's own save can be committed in the clean tree.
        std::fs::remove_file(file).unwrap();
        let f = model_doc(
            &mut app,
            tiny::TINY_PAGE,
            "A clean model save after the dirty-tree refusal.",
        );
        batch
            .accepted(&mut app, &f, false, &mut publisher, &mut prs)
            .expect("one function's ordinary edit");
        assert_eq!(batch.function_count(), 1);
    }
}

#[test]
fn failed_publication_retries_completed_batches_and_corrections_without_duplicate_commits() {
    use atlas_app::model_batch::{GitPublisher, Publisher};

    struct Publication {
        git: GitPublisher,
        fail: bool,
        calls: usize,
    }
    impl Publisher for Publication {
        fn publish(&mut self, worktree: &Path, branch: &str) -> Result<(), String> {
            self.calls += 1;
            if self.fail {
                return Err("synthetic publication failure".into());
            }
            self.git.publish(worktree, branch)
        }
    }
    let _l = lock();
    let (mut batch, mut app) = model_batch("model-publish-retry", 1);
    let mut publisher = Publication {
        git: local_publisher(&batch),
        fail: true,
        calls: 0,
    };
    let mut prs = BatchPrs {
        remote: Some(publisher.git.remote.clone()),
        ..Default::default()
    };
    let f = model_doc(
        &mut app,
        tiny::TINY_PAGE,
        "A description waiting for publication.",
    );
    let why = batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect_err("publication failure");
    assert!(why.contains("synthetic publication failure"), "{why}");
    let head = batch_git(&batch, &["rev-parse", "HEAD"]);
    assert!(batch.ended());
    assert_eq!(batch.function_count(), 1);
    assert!(batch.pull_request().is_none());
    assert!(prs.calls.is_empty(), "a PR cannot precede publication");
    assert!(remote_git(&publisher.git.remote, &["for-each-ref"]).is_empty());
    // Control: restoring publication sends the already committed content before opening the PR.
    publisher.fail = false;
    batch
        .open_pull_request(&mut publisher, &mut prs)
        .expect("retry publication");
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), head);
    assert_eq!(prs.calls.len(), 1);
    let branch = "refs/heads/models/model-publish-retry";
    assert_eq!(
        remote_git(&publisher.git.remote, &["rev-parse", branch]),
        head
    );
    let initial_content = remote_git(
        &publisher.git.remote,
        &["show", &format!("{branch}:names/{}.yaml", tiny::TINY)],
    );
    assert!(initial_content.contains("A description waiting for publication."));
    model_doc(
        &mut app,
        tiny::TINY_PAGE,
        "A correction waiting for publication.",
    );
    publisher.fail = true;
    let why = batch
        .accepted(&mut app, &f, false, &mut publisher, &mut prs)
        .expect_err("correction publication failure");
    assert!(why.contains("synthetic publication failure"), "{why}");
    let corrected = batch_git(&batch, &["rev-parse", "HEAD"]);
    assert_ne!(corrected, head);
    assert_eq!(
        remote_git(&publisher.git.remote, &["rev-parse", branch]),
        head,
        "control: an unpublished correction leaves a stale remote"
    );
    publisher.fail = false;
    batch
        .open_pull_request(&mut publisher, &mut prs)
        .expect("retry correction publication");
    assert_eq!(batch_git(&batch, &["rev-parse", "HEAD"]), corrected);
    assert_eq!(
        remote_git(&publisher.git.remote, &["rev-parse", branch]),
        corrected
    );
    let content = remote_git(
        &publisher.git.remote,
        &["show", &format!("{branch}:names/{}.yaml", tiny::TINY)],
    );
    assert!(content.contains("A correction waiting for publication."));
    assert!(!content.contains("A description waiting for publication."));
    assert_eq!(batch.function_count(), 1);
    assert_eq!(prs.calls.len(), 1);
    assert_eq!(publisher.calls, 4);
    batch
        .open_pull_request(&mut publisher, &mut prs)
        .expect("already published and open");
    assert_eq!(publisher.calls, 4);
}

#[test]
fn a_retained_reason_counts_only_while_the_reviewed_heads_local_is_unresolved() {
    retained_reason_counts_only_while_unresolved("ps4", false);
}

#[test]
fn a_ps5_retained_reason_counts_without_a_review_jump_to_c_identity() {
    retained_reason_counts_only_while_unresolved("ps5", false);
}

#[test]
fn a_ps5_names_only_change_counts_a_retained_reason_only_while_unresolved() {
    retained_reason_counts_only_while_unresolved("ps5", true);
}

#[test]
fn a_ps4_names_only_change_counts_a_retained_reason_only_while_unresolved() {
    retained_reason_counts_only_while_unresolved("ps4", true);
}

fn retained_reason_counts_only_while_unresolved(platform: &str, names_only: bool) {
    let _l = lock();
    let mut app = if platform == "ps4" {
        open()
    } else {
        tiny::open_both(both(), &support::settings()).unwrap()
    };
    app.select(atlas_api::Select {
        against: app.revision(),
        selection: atlas_api::Selection {
            platform: platform.into(),
        },
    })
    .unwrap();
    let function = atlas_api::FunctionId::base(
        tiny::TINY,
        atlas_shared::nid(if platform == "ps4" {
            tiny::TINY_MERGED
        } else {
            tiny::TINY_FUNCTION
        }),
    );
    let c = app.function_c(app.revision(), &function).unwrap();
    let (text, storage) = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(atlas_api::Subject::Local { storage }) => Some((t.text.clone(), storage.clone())),
            _ => None,
        })
        .expect("tiny has a real local");
    let local = atlas_api::LocalId {
        function: function.clone(),
        storage,
    };
    let form = app.customize_form(app.revision(), &local).unwrap();
    let reading = app.reading(app.revision(), &function).unwrap();
    let key = reading
        .items
        .iter()
        .find(|i| i.label == text && !i.settled())
        .unwrap()
        .key
        .clone();
    let source = atlas_api::Source::Reading {
        corpus: None,
        image: reading.image,
        at: format!("{:#x}", reading.address),
    };
    let run = |app: &mut atlas_app::api::App, edit| {
        app.command(atlas_api::Command {
            against: app.revision(),
            edit,
        })
        .unwrap();
    };
    run(
        &mut app,
        atlas_api::Edit::ReadingOpen {
            function: function.clone(),
            item: key.clone(),
            reason: Some("Needs another caller".into()),
            source: source.clone(),
        },
    );
    if names_only {
        run(
            &mut app,
            atlas_api::Edit::FunctionName {
                function: function.clone(),
                name: if platform == "ps4" {
                    tiny::TINY_MERGED
                } else {
                    tiny::TINY_FUNCTION
                }
                .into(),
            },
        );
        run(
            &mut app,
            atlas_api::Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source: source.clone(),
                also: vec![],
            },
        );
    }
    run(&mut app, atlas_api::Edit::Save { confirmed: vec![] });
    let commit_saved = || {
        let root = std::env::current_dir().unwrap();
        let home = root.parent().unwrap();
        for args in [
            &["add", "--all"][..],
            &[
                "commit",
                "--quiet",
                "-m",
                "Retain the synthetic reading choices",
            ],
        ] {
            let out = atlas_testkit::git::git()
                .env("HOME", home)
                .env("XDG_CONFIG_HOME", home)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .arg("-C")
                .arg(&root)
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
                .expect("git runs");
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    };
    let document = |app: &mut atlas_app::api::App, text: &str| {
        run(
            app,
            atlas_api::Edit::Doc {
                function: function.clone(),
                param: None,
                text: text.into(),
                source: source.clone(),
                also: vec![],
            },
        );
        run(app, atlas_api::Edit::Save { confirmed: vec![] });
        let unsaved = app.unsaved(app.revision()).unwrap();
        assert!(
            unsaved.files.is_empty(),
            "{unsaved:?} {:?}",
            app.history(app.revision()).unwrap()
        );
    };
    if names_only {
        commit_saved();
        document(&mut app, "Synthetic documentation of an unresolved reading");
    }
    // Control: a reason without the choice still counts, even when review accepts the files.
    let open = mine_reviewed(&mut app);
    assert_eq!(open.open_reading_items(), 1, "{open:?}");
    let detail_reason = |review: &Review, app: &atlas_app::api::App| {
        let change = review
            .changes
            .iter()
            .find(|c| c.function.as_ref() == Some(&function))?;
        app.review_detail(app.revision(), change.id)
            .unwrap()
            .open_items
            .into_iter()
            .find(|i| i.key == key)
    };
    if platform == "ps4" {
        let item = detail_reason(&open, &app).expect("the detail retains the unresolved reason");
        assert_eq!(item.open, Some(true));
        assert!(!item.sources.is_empty());
    }

    if names_only {
        assert_eq!(open.files.len(), 1, "{open:?}");
        assert!(open.files[0].path.starts_with("names/"));
        let export = open
            .changes
            .iter()
            .find(|c| c.kind == ChangeKind::Function)
            .unwrap();
        assert_eq!(export.function.is_some(), platform == "ps4");
    } else {
        let reason = open
            .changes
            .iter()
            .find(|c| c.kind == ChangeKind::ReadingOpen)
            .expect("the reason is reviewed");
        assert_eq!(reason.function.is_some(), platform == "ps4");
    }
    run(
        &mut app,
        atlas_api::Edit::Local(atlas_api::CustomizeLocal {
            local,
            name: "reviewed_local".into(),
            ty: form.ty,
            array: form.array,
            source: source.clone(),
        }),
    );
    run(&mut app, atlas_api::Edit::Save { confirmed: vec![] });
    let reading = app.reading(app.revision(), &function).unwrap();
    let item = reading.items.iter().find(|i| i.key == key).unwrap();
    assert!(item.settled() && item.left_open.is_some());
    if names_only {
        commit_saved();
        document(&mut app, "Synthetic documentation of a settled reading");
    }
    let settled = mine_reviewed(&mut app);
    if names_only {
        assert_eq!(settled.files.len(), 1, "{settled:?}");
        assert!(settled.files[0].path.starts_with("names/"));
    } else {
        assert!(
            settled
                .changes
                .iter()
                .any(|c| c.kind == ChangeKind::ReadingOpen
                    && c.state == atlas_api::ChangeState::Added)
        );
    }
    let retained = settled
        .readings
        .iter()
        .find(|r| r.function == function)
        .and_then(|r| r.items.iter().find(|i| i.key == key))
        .expect("the settled reason remains listed in the review");
    assert!(retained.settled() && retained.left_open.is_some());
    assert_eq!(settled.open_reading_items(), 0, "{settled:?}");
    if platform == "ps4" {
        // Control: settling the local keeps the reason and evidence, but clears its open flag.
        let item = detail_reason(&settled, &app).expect("the detail retains the settled reason");
        assert_eq!(item.open, Some(false));
        assert!(!item.sources.is_empty());
    }
    if platform == "ps4" && !names_only {
        // The function's only reason names something it no longer has: it is counted all the same,
        // and the detail says why.
        let path = std::env::current_dir()
            .unwrap()
            .join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
        let text = std::fs::read_to_string(&path).unwrap();
        let mut doc = atlas_choices::annotations::read(&text).unwrap();
        let address = format!("{:#x}", reading.address);
        let entries = doc["reading_open"].as_array_mut().unwrap();
        let mut own = entries.iter().enumerate();
        let (own, _) = own.find(|(_, e)| e["function"] == address).unwrap();
        assert_eq!(
            entries.iter().filter(|e| e["function"] == address).count(),
            1
        );
        for gone in [
            "variable:vanished_synthetic_variable",
            "local:stack:-0x7f8",
            "global:0xfffffff0",
            "function:0xfffffff0",
            "step:param:99",
        ] {
            doc["reading_open"][own]["item"] = serde_json::json!(gone);
            std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
            let stale = mine_reviewed(&mut app);
            assert_eq!(stale.open_reading_items(), 1, "{stale:?}");
            let change = stale
                .changes
                .iter()
                .find(|c| c.function.as_ref() == Some(&function))
                .unwrap();
            let detail = app.review_detail(app.revision(), change.id).unwrap();
            let item = detail.open_items.iter().find(|i| i.key == gone).unwrap();
            assert_eq!(item.stale, Some(atlas_api::ReadingOpenStatus::Orphan));
            assert_eq!(item.open, Some(true));
        }
    }
}

/// atl-107.77: an edit of a function whose C numbers its variables otherwise than its file writes
/// the reasons under the names of now, and the review of that save says so in one row each. Before
/// that edit the review of the file as it is lists each under its variable's name and writes
/// nothing.
#[test]
fn a_followed_reasons_new_name_is_one_row_of_the_review() {
    let _l = lock();
    let mut app = open();
    let function = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid("fnSevenArgs"));
    let read = app.reading(app.revision(), &function).unwrap();
    let source = atlas_api::Source::Reading {
        corpus: None,
        image: read.image.clone(),
        at: format!("{:#x}", read.address),
    };
    let reason = |key: &str, text: &str| atlas_api::Edit::ReadingOpen {
        function: function.clone(),
        item: key.into(),
        reason: Some(text.into()),
        source: source.clone(),
    };
    let run = |app: &mut atlas_app::api::App, edit| {
        let against = app.revision();
        app.command(atlas_api::Command { against, edit }).unwrap();
    };
    let keys = [1, 2].map(|n| format!("variable:param_{n}"));
    let edits = keys
        .iter()
        .map(|k| reason(k, &format!("Needs caller {}", &k[k.len() - 1..])));
    let edits = edits.collect();
    run(&mut app, atlas_api::Edit::Batch { edits });
    run(&mut app, atlas_api::Edit::Save { confirmed: vec![] });
    // The names an earlier numbering gave them; the second is the first one's name now.
    let path = repo().join(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&path).unwrap();
    let old = text
        .replace("variable:param_1", "variable:param_0")
        .replace("variable:param_2", "variable:param_1");
    assert!(old != text && old.contains("variable:param_0"));
    std::fs::write(&path, &old).unwrap();
    git_as(&["add", "annotations"]);
    let who = [
        "-c",
        "user.name=Synthetic Reviewer",
        "-c",
        "user.email=reviewer@example.invalid",
    ];
    let commit = ["commit", "--quiet", "-m", "Earlier names"];
    git_as(&[&who[..], &commit[..]].concat());

    let mut app = tiny::open(&scratch().join(tiny::REVIEW), &support::settings()).unwrap();
    run(&mut app, reason(&keys[1], "Read again"));
    run(&mut app, atlas_api::Edit::Save { confirmed: vec![] });
    let review = mine_reviewed(&mut app);
    let rows: Vec<_> = review
        .changes
        .iter()
        .filter(|c| c.kind == ChangeKind::ReadingOpen)
        .collect();
    let [renamed, edited] = &rows[..] else {
        panic!("one row for each reason: {rows:?}")
    };
    assert!(
        renamed.is_renamed_reason() && !edited.is_renamed_reason(),
        "{rows:?}"
    );
    assert_eq!(edited.state, atlas_api::ChangeState::Changed);
    let summary = atlas_app::review::summary(&review);
    assert_eq!(
        summary.matches("renamed, same reason").count(),
        1,
        "{summary}"
    );
    for (row, key, text, was) in [
        (renamed, &keys[0], "Needs caller 1", "variable:param_0"),
        (edited, &keys[1], "Read again", "variable:param_1"),
    ] {
        let detail = app.review_detail(app.revision(), row.id).unwrap();
        let item = detail.open_items.iter().find(|i| i.key == *key).unwrap();
        assert_eq!((item.reason.as_str(), item.stale), (text, None));
        assert_eq!((item.open, &item.written), (Some(true), &None));
        assert!(detail.choices.iter().any(|c| c.kind
            == atlas_api::ReviewChoiceKind::ReadingOpen {
                key: key.to_string(),
                was: Some(was.into()),
            }));
    }

    // Control: the file as it was, with no edit of the function. The review lists the reasons
    // under the variables' names and says the file's, and the file stays as it is.
    let touched = old.replace("Needs caller 1", "Reason in other words");
    std::fs::write(&path, &touched).unwrap();
    let mut app = tiny::open(&scratch().join(tiny::REVIEW), &support::settings()).unwrap();
    let review = mine_reviewed(&mut app);
    assert!(review.changes.iter().all(|c| !c.is_renamed_reason()));
    let change = review
        .changes
        .iter()
        .find(|c| c.kind == ChangeKind::ReadingOpen);
    let detail = app
        .review_detail(app.revision(), change.unwrap().id)
        .unwrap();
    for (key, written) in [
        (&keys[0], "variable:param_0"),
        (&keys[1], "variable:param_1"),
    ] {
        let item = detail.open_items.iter().find(|i| i.key == *key).unwrap();
        assert_eq!(item.written.as_deref(), Some(written));
        assert_eq!((item.stale, item.open), (None, Some(true)));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), touched);
}

fn review_sources(annotations: bool, corpus: bool) {
    use serde_json::json;
    let _l = lock();
    let function = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE));
    let source_at = |app: &atlas_app::api::App, function: &atlas_api::FunctionId| {
        let listing = app.listing(app.revision(), function).unwrap();
        let line = listing
            .lines
            .iter()
            .find(|line| line.address.is_some())
            .unwrap();
        let insn: String = line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
            .iter()
            .map(|t| t.text.as_str())
            .collect();
        json!({"kind": "model-reading", "model": "example/model", "image": listing.image.unwrap(),
            "at": format!("{:#x}", line.address.unwrap()), "insn": insn})
    };
    let broken_sources = if corpus {
        vec!["address-not-instruction"]
    } else {
        vec![
            "address-not-instruction",
            "reading-outside-function",
            "reading-instruction-mismatch",
        ]
    };
    for broken in broken_sources {
        for accepted in [false, true] {
            let mut app = open();
            let mut source = source_at(&app, &function);
            if !accepted {
                match broken {
                    "address-not-instruction" => {
                        let listing = app.listing(app.revision(), &function).unwrap();
                        let starts: Vec<_> = listing
                            .lines
                            .iter()
                            .filter_map(|line| line.address)
                            .collect();
                        let at = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap()[0] + 1;
                        source["at"] = json!(format!("{at:#x}"));
                    }
                    "reading-outside-function" => {
                        source = source_at(
                            &app,
                            &atlas_api::FunctionId::base(
                                tiny::TINY,
                                atlas_shared::nid(tiny::TINY_ERRNO),
                            ),
                        )
                    }
                    _ => source["insn"] = json!("invented instruction"),
                }
            }
            let measured = atlas_format::layout::read_library(
                &repo().join(format!("measured/ps4/{}", tiny::TINY)),
            )
            .unwrap();
            if corpus {
                // This corpus is built from our synthetic module, never the owner's store.
                let store = repo().join(tiny::STORE);
                let dir = store.join("ps4/callers/invented-corpus");
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::copy(
                    store.join("ps4/firmware/11.00/system/common/lib/libSceTiny.sprx"),
                    dir.join("eboot.bin"),
                )
                .unwrap();
                source["kind"] = json!("reading");
                source.as_object_mut().unwrap().remove("model");
                source.as_object_mut().unwrap().remove("insn");
                source["corpus"] = json!("invented-corpus");
                source["image"] = json!("eboot.bin");
            }
            if annotations {
                source["for"] = json!(["name"]);
                let fw = measured["image"]["firmware"].as_str().unwrap();
                let path = repo().join(format!("annotations/ps4/{fw}/{}.yaml", tiny::TINY));
                let mut doc = if path.exists() {
                    atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap())
                        .unwrap()
                } else {
                    atlas_choices::annotations::empty(
                        tiny::TINY,
                        measured["image"]["source_path"].as_str().unwrap(),
                        measured["image"]["sha256"].as_str().unwrap(),
                    )
                };
                doc.insert(
                    "locals".into(),
                    json!([{"function": measured["functions"][&function.function]["address"],
                        "stack": "-0x8", "name": "evidence_slot", "sources": [source]}]),
                );
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, atlas_choices::annotations::write(&doc, "")).unwrap();
            } else {
                source["for"] = json!(["doc"]);
                let path = repo().join(format!("names/{}.yaml", tiny::TINY));
                let mut doc =
                    atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
                let entry = doc["functions"]
                    .as_array_mut()
                    .unwrap()
                    .iter_mut()
                    .find(|e| e["function"] == tiny::TINY_PAGE)
                    .unwrap();
                entry["doc"] = json!("A hand-edited synthetic description.");
                entry["sources"].as_array_mut().unwrap().push(source);
                std::fs::write(path, atlas_choices::names::write(&doc, "")).unwrap();
            }
            let r = mine_reviewed(&mut app);
            assert_eq!(
                outcome(&r, "check"),
                if accepted {
                    Outcome::Pass
                } else {
                    Outcome::Fail
                },
                "annotations={annotations}, {broken}: {} files={:?}",
                said(&r, "check"),
                r.files
            );
            if !accepted {
                assert!(said(&r, "check").contains(broken), "{}", said(&r, "check"));
                let head = git(&["rev-parse", "HEAD"]);
                let why = refusal(ran(&mut app, commit_job(false)));
                assert!(why.contains("check") || why.contains("failed"), "{why}");
                assert_eq!(git(&["rev-parse", "HEAD"]), head);
            }
        }
    }
    // Restore the shared synthetic review project for its other tests.
    let _ = open();
}

#[test]
fn review_and_commit_verify_hand_edited_names_sources() {
    review_sources(false, false);
}

#[test]
fn review_and_commit_verify_hand_edited_annotation_sources() {
    review_sources(true, false);
}

#[test]
fn review_and_commit_verify_hand_edited_names_corpus_sources() {
    review_sources(false, true);
}

#[test]
fn review_and_commit_verify_hand_edited_annotation_corpus_sources() {
    review_sources(true, true);
}

#[test]
fn function_marks_reopen_and_returned_exposes_the_comment_on_one_path() {
    use atlas_api::{MarkReview, ReviewMark};
    let _l = lock();
    // A private review identity keeps these decisions apart from the recording's reviews.
    let name = "review-marks-session";
    git(&["branch", name, tiny::PR_NAME]);
    // An opened review with no return must never be fetched by the returned queue.
    let retired = "review-marks-retired";
    git(&["branch", retired, tiny::PR_NAME]);
    let _ = reviewed(retired);
    git(&["branch", "-D", retired]);
    let (_, mut app) = reviewed(name);
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].mark, ReviewMark::Unread);
    let scope = vec![tiny::TINY.to_string()];
    assert!(app
        .reading(app.revision(), &functions[0].id.function)
        .unwrap()
        .complete());
    let ordinary = app.next_function(app.revision(), &scope).unwrap();
    assert!(!ordinary.functions.iter().any(|f| f.id == functions[0].id));
    let mut request = MarkReview {
        against: app.revision(),
        pr: name.into(),
        function: functions[0].id.clone(),
        head: functions[0].head.clone(),
        mark: ReviewMark::Ok,
    };
    let old = request.against;
    app.mark_review(request.clone()).unwrap();
    assert!(matches!(
        app.review_functions(old),
        Err(atlas_api::Refusal::Stale { .. })
    ));
    drop(app);
    let (_, mut app) = reviewed(name);
    assert_eq!(
        app.review_functions(app.revision()).unwrap()[0].mark,
        ReviewMark::Ok
    );
    request.against = app.revision();
    request.mark = ReviewMark::Returned {
        comment: "Explain why this parameter is a path".into(),
    };
    app.mark_review(request.clone()).unwrap();
    drop(app);
    let (_, mut app) = reviewed(name);
    let kept = app.review_functions(app.revision()).unwrap();
    assert_eq!(kept[0].mark, request.mark);
    assert_eq!(
        atlas_app::review::returned(&app).unwrap().functions,
        vec![(
            name.into(),
            functions[0].id.clone(),
            "Explain why this parameter is a path".into()
        )]
    );
    let next = app.next_function(app.revision(), &scope).unwrap();
    assert_eq!(next.functions.len(), 1);
    assert_eq!(next.functions[0].id, functions[0].id);
    assert_eq!(
        next.functions[0].returned,
        vec![atlas_api::FunctionReturn {
            pr: name.into(),
            comment: "Explain why this parameter is a path".into(),
        }]
    );
    assert!(app
        .next_function(app.revision(), &[tiny::TINY.into(), "absent".into()])
        .is_err());
    // Controls: a comment is required; a head the reviewer did not read cannot be approved.
    request.against = app.revision();
    request.mark = ReviewMark::Returned {
        comment: " \n ".into(),
    };
    assert!(app.mark_review(request.clone()).is_err());
    request.mark = ReviewMark::Ok;
    request.head = "unread-head".into();
    assert!(app.mark_review(request.clone()).is_err());
    request.head = functions[0].head.clone();
    request.mark = ReviewMark::Unread;
    app.mark_review(request).unwrap();
    assert!(atlas_app::review::returned(&app)
        .unwrap()
        .functions
        .is_empty());
    // Removing the actual review decision restores bottom-up work and skips this complete export.
    assert_eq!(app.next_function(app.revision(), &scope).unwrap(), ordinary);

    // A deleted reference with an outstanding return cannot block a different live return.
    let other = "review-marks-live";
    git(&["branch", other, tiny::PR_NAME]);
    let (_, mut live) = reviewed(other);
    let f = live.review_functions(live.revision()).unwrap()[0].clone();
    live.mark_review(MarkReview {
        against: live.revision(),
        pr: other.into(),
        function: f.id.clone(),
        head: f.head.clone(),
        mark: ReviewMark::Returned {
            comment: "Review this live function".into(),
        },
    })
    .unwrap();
    let (_, mut old) = reviewed(name);
    old.mark_review(MarkReview {
        against: old.revision(),
        pr: name.into(),
        function: f.id.clone(),
        head: f.head,
        mark: ReviewMark::Returned {
            comment: "This reference will retire".into(),
        },
    })
    .unwrap();
    git(&["branch", "-D", name]);
    assert_eq!(
        atlas_app::review::returned(&live).unwrap().functions,
        vec![(
            other.into(),
            f.id.clone(),
            "Review this live function".into()
        )]
    );
    // Control: removing the remaining current return removes it from the queue.
    let f = live.review_functions(live.revision()).unwrap()[0].clone();
    live.mark_review(MarkReview {
        against: live.revision(),
        pr: other.into(),
        function: f.id,
        head: f.head,
        mark: ReviewMark::Ok,
    })
    .unwrap();
    assert!(atlas_app::review::returned(&live)
        .unwrap()
        .functions
        .is_empty());
}

#[derive(Clone)]
struct ListedPulls(Vec<atlas_api::PullRequestHead>);

impl atlas_app::model_batch::PullRequests for ListedPulls {
    fn create(&mut self, _: &atlas_app::model_batch::PullRequest) -> Result<String, String> {
        Err("this test only lists pull requests".into())
    }
    fn list(
        &mut self,
        _: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        Ok(self.0.clone())
    }
}

#[test]
fn every_open_pull_request_lists_its_functions_and_marks_without_a_service_page_limit() {
    use atlas_api::{MarkReview, ReviewMark};
    let _l = lock();
    let mut pulls = Vec::new();
    for i in 0..35 {
        let pr = format!("listing-{i}");
        git(&["branch", &pr, tiny::PR_NAME]);
        pulls.push(atlas_api::PullRequestHead {
            pr,
            title: format!("Synthetic request {i}"),
            head: git(&["rev-parse", tiny::PR_NAME]).trim().into(),
            base: String::new(),
            branch: String::new(),
        });
    }
    let (_, mut app) = reviewed(&pulls[0].pr);
    app = app.with_pull_requests(ListedPulls(pulls.clone()));
    let listed = app.pull_requests(app.revision()).unwrap();
    assert_eq!(listed.len(), 35);
    assert!(listed
        .iter()
        .all(|p| p.functions.len() == 1 && p.functions[0].mark == ReviewMark::Unread));
    assert_eq!(listed[0].functions[0].name, tiny::TINY_PAGE);
    let function = &listed[0].functions[0];
    app.mark_review(MarkReview {
        against: app.revision(),
        pr: pulls[0].pr.clone(),
        function: function.id.clone(),
        head: function.head.clone(),
        mark: ReviewMark::Returned {
            comment: "Explain this parameter".into(),
        },
    })
    .unwrap();
    let listed = app.pull_requests(app.revision()).unwrap();
    assert!(matches!(
        listed[0].functions[0].mark,
        ReviewMark::Returned { .. }
    ));
    assert!(listed[1..]
        .iter()
        .all(|p| p.functions[0].mark == ReviewMark::Unread));
    // Controls: the service's complete empty list is empty; a moved head is refused, not stale approval.
    let app = app.with_pull_requests(ListedPulls(vec![]));
    assert!(app.pull_requests(app.revision()).unwrap().is_empty());
    pulls[0].head = "moved-head".into();
    let app = app.with_pull_requests(ListedPulls(pulls[..1].to_vec()));
    assert!(app
        .pull_requests(app.revision())
        .unwrap_err()
        .to_string()
        .contains("changed while listing"));
}

#[test]
fn after_detail_defers_alignment_and_keeps_both_texts_with_comparison_control() {
    let _l = lock();
    let (_, app) = reviewed(tiny::PR_ANNOTATIONS);
    let id = app.review_functions(app.revision()).unwrap()[0].id.clone();
    let after = app.review_function_after(app.revision(), &id).unwrap();
    assert!(after.c_rows.is_empty() && after.c.is_empty());
    assert!(!after.before_c.is_empty() && !after.after_c.is_empty());
    assert!(!after.choices.is_empty());
    // The full query at the same revision still computes alignment, in a separate cache entry.
    let mut compared = app.review_function_detail(app.revision(), &id).unwrap();
    assert!(!compared.c_rows.is_empty());
    assert!(!compared.c.is_empty());
    compared.c.clear();
    compared.c_rows.clear();
    assert_eq!(after, compared);
    assert_eq!(
        app.review_function_after(app.revision(), &id).unwrap(),
        after
    );
    let mut missing = id;
    missing.function.function = "fn_deadbeef".into();
    assert!(app.review_function_after(app.revision(), &missing).is_err());
}

/// atl-107.65: a C decomp did not read is not known: no line is said to be gone or new, and it is
/// read again when it is asked for again.
#[test]
fn a_c_that_was_not_read_is_unknown_and_read_when_asked_again() {
    use std::os::unix::fs::PermissionsExt;
    let _l = lock();
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut settings = support::settings();
    let (fails, wrapper) = (dir.join("fails"), dir.join("decomp"));
    let real = settings.decomp.binary.display().to_string();
    let script = format!(
        "#!/bin/sh\n[ -e '{}' ] && exit 3\nexec '{real}' \"$@\"\n",
        fails.display()
    );
    std::fs::write(&wrapper, script).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(&fails, "").unwrap();
    settings.decomp.binary = wrapper;
    let app = tiny::open_review(&scratch().join(tiny::REVIEW), &settings).unwrap();
    let (review, app) = reviewed_by(app, tiny::PR_ANNOTATIONS);
    let functions = app.review_functions(app.revision()).unwrap();
    let id = functions[0].id.clone();
    // Its one function's open items were not read: they are not none.
    assert!(functions.len() == 1 && functions[0].open_items.is_none());
    let why = review.readings_unread.expect("said");
    assert!(why.contains("those of 1 function(s)"), "{why}");
    let compared = || app.review_function_detail(app.revision(), &id).unwrap();
    let unread = compared();
    let both = vec![atlas_api::ReviewSide::Before, atlas_api::ReviewSide::After];
    assert_eq!(unread.c_unread, both, "{:?}", unread.notes);
    assert!(unread.c.is_empty() && unread.c_rows.is_empty());
    // Asked again it is read again, by either thread's sides, and still is not known.
    for _ in 0..3 {
        assert_eq!(compared().c_unread, both);
    }
    // Control: decomp answers again, and the same review has the C a first reading has.
    std::fs::remove_file(&fails).unwrap();
    let read = compared();
    assert!(read.c_unread.is_empty() && !read.c_rows.is_empty());
    let (review, first) = reviewed(tiny::PR_ANNOTATIONS);
    assert_eq!(review.readings_unread, None);
    let functions = first.review_functions(first.revision()).unwrap();
    assert!(functions[0].open_items.is_some());
    let first = first.review_function_detail(first.revision(), &id).unwrap();
    assert_eq!(read, first);
}

/// atl-107.65: a function no library exports has no steps, which is not a reading that failed.
#[test]
fn a_function_with_no_steps_is_read_as_the_others_are() {
    let _l = lock();
    let app = open();
    let callee = tiny::TINY_COPY_ERRNO_CALLEE.0;
    let function = atlas_api::FunctionId::base(tiny::TINY, format!("fn_{callee:x}"));
    // Control: its steps are refused, and its reading is not.
    let steps = app.steps(app.revision(), &function);
    assert!(matches!(steps, Err(atlas_api::Refusal::NotFound { .. })));
    let open = app.reading(app.revision(), &function).unwrap().open();
    assert_eq!(open_items_reviewed(app, &function, None).0, Some(open));
}

/// libc's own step waits where its page disagrees with the code. No reason closes it, so the review
/// does not count it and calls no reason saved for it one of an open step, as nothing else shows it
/// open. Control: the reading's items are counted, and the reason of one is shown as open.
#[test]
fn a_waiting_step_of_libc_s_is_no_open_item_of_a_review() {
    let _l = lock();
    let page = scratch()
        .join(tiny::REVIEW)
        .join("freebsd/lib/libc/sys/sigreturn.2");
    let text = std::fs::read_to_string(&page).unwrap();
    let none = text.replace(".Fn sigreturn \"void *scp\"", ".Fn sigreturn void");
    assert_ne!(none, text);
    std::fs::write(&page, none).unwrap();
    let app = open();
    let function =
        atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_LIBC_PARAMS));
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    assert!(
        matches!(&steps[..], [one] if one.kind == "libc"
            && one.state == atlas_api::StepState::Waiting),
        "{steps:?}"
    );
    let open = app.reading(app.revision(), &function).unwrap().open();
    let step = atlas_api::words::step_key(&steps[0]);
    let (counted, listed) = open_items_reviewed(app, &function, Some(&step));
    std::fs::write(&page, text).unwrap();
    assert!(open > 0);
    assert_eq!(counted, Some(open));
    let shown: Vec<_> = listed.iter().map(|i| (i.key == step, i.open)).collect();
    assert_eq!(shown.len(), 2, "{listed:?}");
    assert!(shown.contains(&(true, Some(false))), "{listed:?}");
    assert!(shown.contains(&(false, Some(true))), "{listed:?}");
}

/// The open items a review counts of `function`, whose pull request leaves one of them open, and the
/// reasons it lists. `planted` is a key the reason is saved under too.
fn open_items_reviewed(
    mut app: atlas_app::api::App,
    function: &atlas_api::FunctionId,
    planted: Option<&str>,
) -> (Option<usize>, Vec<atlas_api::ReviewOpenItem>) {
    let reading = app.reading(app.revision(), function).unwrap();
    let item = reading.items.iter().find(|i| !i.settled()).unwrap();
    for edit in [
        atlas_api::Edit::ReadingOpen {
            function: function.clone(),
            item: item.key.clone(),
            reason: Some("Needs another caller".into()),
            source: atlas_api::Source::Reading {
                corpus: None,
                image: reading.image.clone(),
                at: format!("{:#x}", reading.address),
            },
        },
        atlas_api::Edit::Save { confirmed: vec![] },
    ] {
        let against = app.revision();
        app.command(atlas_api::Command { against, edit }).unwrap();
    }
    if let Some(key) = planted {
        let changed = git_as(&["ls-files", "-o", "-m", "--exclude-standard", "annotations"]);
        let path = repo().join(changed.trim());
        let text = std::fs::read_to_string(&path).unwrap();
        let mut doc = atlas_choices::annotations::read(&text).unwrap();
        let entries = doc["reading_open"].as_array_mut().unwrap();
        let mut entry = entries.last().unwrap().clone();
        entry["item"] = key.into();
        entries.push(entry);
        let preamble = atlas_choices::annotations::preamble(&text);
        std::fs::write(&path, atlas_choices::annotations::write(&doc, &preamble)).unwrap();
    }
    let branch = "pr/open-items";
    git_as(&["checkout", "--quiet", "-b", branch]);
    git_as(&["add", "annotations"]);
    git_as(&["commit", "--quiet", "-m", "A synthetic reason"]);
    git_as(&["checkout", "--quiet", "main"]);
    let (review, app) = reviewed(branch);
    git_as(&["branch", "--quiet", "-D", branch]);
    let functions = app.review_functions(app.revision()).unwrap();
    let own = functions.iter().find(|f| f.id.function == *function);
    let counted = own.unwrap().open_items;
    assert_eq!(review.readings_unread, None);
    let id = &own.unwrap().id;
    let detail = app.review_function_detail(app.revision(), id).unwrap();
    (counted, detail.open_items)
}

#[test]
fn a_functions_annotations_open_as_its_c_before_and_after_through_the_entry_path() {
    let _l = lock();
    let (review, app) = reviewed(tiny::PR_ANNOTATIONS);
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    let function = &functions[0];
    assert_eq!(
        function.id.function.function,
        atlas_shared::nid(tiny::TINY_MERGED)
    );
    assert!(function
        .changes
        .iter()
        .all(|id| review.changes[*id].file.starts_with("annotations/")));
    let detail = app
        .review_function_detail(app.revision(), &function.id)
        .unwrap();
    assert_eq!(function.summary.locals, 1);
    assert!(function.open_items.is_some_and(|count| count > 0));
    let renamed = detail
        .renamed
        .iter()
        .find(|r| r.after == "review_counter")
        .unwrap();
    let choice = &detail.choices[renamed.choice];
    assert!(matches!(
        choice.kind,
        atlas_api::ReviewChoiceKind::Local { .. }
    ));
    assert!(!choice.identifier_lines.is_empty());
    assert!(!choice.identifier_tokens.is_empty());
    for &(line, token) in &choice.identifier_tokens {
        assert!(matches!(
            detail.after_c[line].tokens[token].subject,
            Some(atlas_api::Subject::Local { .. })
        ));
    }
    let reason = detail
        .choices
        .iter()
        .find(|c| matches!(c.kind, atlas_api::ReviewChoiceKind::ReadingOpen { .. }))
        .unwrap();
    assert!(reason.before.is_none());
    assert_eq!(
        reason.after.as_deref(),
        Some("A caller is needed to explain this item.")
    );
    assert!(!reason.sources.is_empty());

    for &line in &choice.identifier_lines {
        assert!(detail.after_c[line]
            .tokens
            .iter()
            .any(|t| t.text == "review_counter"));
    }
    assert!(!choice.sources.is_empty());
    assert!(detail.open_items.iter().any(|i| i.open == Some(true)
        && i.reason == "A caller is needed to explain this item."
        && !i.sources.is_empty()));
    let mut alternate = function.id.clone();
    alternate.function.image = Some("alternate-synthetic.sprx".into());
    let why = app
        .review_function_detail(app.revision(), &alternate)
        .unwrap_err();
    assert!(why.to_string().contains("this review has no such function"));
    // Control: dropping only the image resolved the same review detail above.
    assert!(detail.c_rows.iter().any(|l| l
        .there
        .as_ref()
        .is_some_and(|s| s.contains("review_counter"))));
    assert!(!detail.c_rows.iter().any(|l| l
        .here
        .as_ref()
        .is_some_and(|s| s.contains("review_counter"))));
    let local = review
        .changes
        .iter()
        .find(|c| c.kind == ChangeKind::Local)
        .unwrap();
    assert!(!local.sources.is_empty());
    assert_eq!(
        detail.c,
        app.review_detail(app.revision(), local.id).unwrap().c
    );
    // Controls: a function outside this batch is refused; another image cannot borrow its C.
    let mut missing = function.id.clone();
    missing.function.function = "fn_dead".into();
    assert!(app
        .review_function_detail(app.revision(), &missing)
        .is_err());
    missing = function.id.clone();
    missing.firmware = "0.00".into();
    assert!(app
        .review_function_detail(app.revision(), &missing)
        .is_err());
}

#[test]
fn a_ps5_pull_function_opens_its_own_images_c_without_a_reference_jump() {
    let _l = lock();
    let dir = both();
    let root = dir.join(tiny::REPO);
    let names = root.join(format!("names/ps5/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&names).unwrap();
    repo_git(&root, &["checkout", "--quiet", "-b", "review-ps5-function"]);
    let renamed = text.replacen("\"name\": \"data\"", "\"name\": \"review_bytes\"", 1);
    assert_ne!(renamed, text);
    std::fs::write(&names, renamed).unwrap();
    repo_git(&root, &["add", "--all"]);
    repo_git(
        &root,
        &[
            "-c",
            "user.name=Synthetic Reviewer",
            "-c",
            "user.email=reviewer@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "Rename a PS5 parameter",
        ],
    );
    repo_git(&root, &["checkout", "--quiet", "main"]);
    let mut app = tiny::open_both(dir, &support::settings()).unwrap();
    ran(
        &mut app,
        Job::Review {
            pr: "review-ps5-function".into(),
        },
    )
    .unwrap();
    let review = app.review(app.revision()).unwrap();
    assert!(review.changes.iter().all(|c| c.function.is_none()));
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].id.platform, "ps5");
    let detail = app
        .review_function_detail(app.revision(), &functions[0].id)
        .unwrap();
    assert!(
        detail
            .c_rows
            .iter()
            .any(|l| l.there.as_ref().is_some_and(|s| s.contains("review_bytes"))),
        "{detail:?}"
    );
    // Control: the before side did not have that name, and PS4 cannot stand in for this image.
    assert!(!detail
        .c_rows
        .iter()
        .any(|l| l.here.as_ref().is_some_and(|s| s.contains("review_bytes"))));
    let mut wrong = functions[0].id.clone();
    wrong.platform = "ps4".into();
    assert!(app.review_function_detail(app.revision(), &wrong).is_err());
    // The viewer's selection is not the reviewed function's image: PS4 still opens on PS4
    // when the project viewer has moved to PS5.
    let ps4_names = root.join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&ps4_names).unwrap();
    let renamed = text.replacen("\"name\": \"path\"", "\"name\": \"review_path\"", 1);
    assert_ne!(renamed, text);
    repo_git(&root, &["checkout", "--quiet", "-b", "review-ps4-function"]);
    std::fs::write(&ps4_names, renamed).unwrap();
    repo_git(&root, &["add", "--all"]);
    repo_git(
        &root,
        &[
            "-c",
            "user.name=Synthetic Reviewer",
            "-c",
            "user.email=reviewer@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "Rename a PS4 parameter",
        ],
    );
    repo_git(&root, &["checkout", "--quiet", "main"]);
    app.select(atlas_api::Select {
        against: app.revision(),
        selection: atlas_api::Selection {
            platform: "ps5".into(),
        },
    })
    .unwrap();
    ran(
        &mut app,
        Job::Review {
            pr: "review-ps4-function".into(),
        },
    )
    .unwrap();
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].id.platform, "ps4");
    let detail = app
        .review_function_detail(app.revision(), &functions[0].id)
        .unwrap();
    assert!(
        detail
            .c_rows
            .iter()
            .any(|l| l.there.as_ref().is_some_and(|s| s.contains("review_path"))),
        "{detail:?}"
    );
    assert!(!detail
        .c_rows
        .iter()
        .any(|l| l.here.as_ref().is_some_and(|s| s.contains("review_path"))));
}

/// atl-107.64: who calls a function of the review is asked on the function's own platform, the
/// project open on another.
#[test]
fn who_calls_a_reviewed_ps5_function_is_answered_by_a_project_open_on_ps4() {
    let _l = lock();
    // A project of its own, at the first commit: other tests of this process commit in theirs.
    let own = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let dir: &Path = &own;
    for entry in std::fs::read_dir(both()).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() != tiny::REPO {
            std::os::unix::fs::symlink(entry.path(), dir.join(entry.file_name())).unwrap();
        }
    }
    let root = dir.join(tiny::REPO);
    let from = both().join(tiny::REPO);
    let first = repo_git(&from, &["rev-list", "--max-parents=0", "main"]);
    let (from, to) = (from.to_str().unwrap(), root.to_str().unwrap());
    repo_git(dir, &["clone", "--quiet", "--no-checkout", from, to]);
    repo_git(&root, &["checkout", "--quiet", "-B", "main", &first]);
    let image = |platform: &str| {
        let measured =
            atlas_format::layout::read(&root.join("measured").join(platform), tiny::TINY).unwrap();
        let raw = atlas_measure::module_cache::find(&root.join(tiny::STORE), None, &measured)
            .expect("the synthetic image");
        let image = atlas_image::image::Image::read(raw).unwrap();
        let starts: Vec<u64> = image.unexported_starts().collect();
        (measured, starts)
    };
    let ((_, ps4), (measured, ps5)) = (image("ps4"), image("ps5"));
    // The same function asked in a project open on PS5: what the review is to answer.
    let mut on_ps5 = tiny::open_both(dir, &support::settings()).unwrap();
    on_ps5
        .select(atlas_api::Select {
            against: on_ps5.revision(),
            selection: atlas_api::Selection {
                platform: "ps5".into(),
            },
        })
        .unwrap();
    let (address, expected) = ps5
        .into_iter()
        .filter(|a| !ps4.contains(a))
        .find_map(|a| {
            let id = atlas_api::FunctionId::base(tiny::TINY, format!("fn_{a:x}"));
            let sites = on_ps5.call_sites(on_ps5.revision(), &id).ok()?;
            (sites.count() > 0).then_some((a, sites))
        })
        .expect("an unexported function PS5 alone has, with a caller");
    let mut doc = atlas_choices::annotations::empty(
        tiny::TINY,
        measured["image"]["source_path"].as_str().unwrap(),
        measured["image"]["sha256"].as_str().unwrap(),
    );
    doc.insert(
        "functions".into(),
        serde_json::json!([{"address": format!("{address:#x}"), "name": "synthetic_callee",
            "sources": [{"for": ["name"], "kind": "model-reading", "model": "Synthetic Model",
                "image": "libSceTiny.sprx", "at": format!("{address:#x}"), "insn": "push rbp"}]}]),
    );
    repo_git(
        &root,
        &["checkout", "--quiet", "-b", "review-ps5-callers", "main"],
    );
    let file = root.join(format!("annotations/ps5/7.00/{}.yaml", tiny::TINY));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, atlas_choices::annotations::write(&doc, "")).unwrap();
    repo_git(&root, &["add", "--all"]);
    repo_git(
        &root,
        &[
            "-c",
            "user.name=Synthetic Reviewer",
            "-c",
            "user.email=reviewer@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "Name a PS5 function",
        ],
    );
    repo_git(&root, &["checkout", "--quiet", "main"]);
    let mut app = tiny::open_both(dir, &support::settings()).unwrap();
    assert_eq!(app.project(app.revision()).unwrap().platform, "ps4");
    ran(
        &mut app,
        Job::Review {
            pr: "review-ps5-callers".into(),
        },
    )
    .unwrap();
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1, "{functions:?}");
    let id = &functions[0].id;
    assert_eq!(id.platform, "ps5");
    let sites = app.review_call_sites(app.revision(), id).unwrap();
    assert_eq!(sites, expected);
    // Controls: the project's own platform still answers for itself alone, and a function the
    // review does not have is refused, never looked for on another image.
    assert!(app.call_sites(app.revision(), &id.function).is_err());
    let mut wrong = id.clone();
    wrong.platform = "ps4".into();
    assert!(app.review_call_sites(app.revision(), &wrong).is_err());
}

#[derive(Default)]
struct MergeState {
    pulls: Vec<atlas_api::PullRequestHead>,
    calls: Vec<(String, String)>,
    fail: bool,
}

struct MergeService(std::sync::Arc<Mutex<MergeState>>);

impl atlas_app::model_batch::PullRequests for MergeService {
    fn create(&mut self, _: &atlas_app::model_batch::PullRequest) -> Result<String, String> {
        Err("this test only lists and merges".into())
    }
    fn list(
        &mut self,
        _: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        Ok(self.0.lock().unwrap().pulls.clone())
    }
    fn merge(&mut self, _: &Path, pr: &str, head: &str) -> Result<String, String> {
        let mut state = self.0.lock().unwrap();
        if !state.pulls.iter().any(|p| p.pr == pr && p.head == head) {
            return Err("service refused a moved head".into());
        }
        state.calls.push((pr.into(), head.into()));
        if state.fail {
            return Err("synthetic merge failure".into());
        }
        state.pulls.retain(|p| p.pr != pr);
        Ok(format!("Merged pull request {pr}"))
    }
}

#[test]
fn merge_requires_every_current_function_ok_and_accepts_only_the_reviewed_head() {
    use atlas_api::{MarkReview, MergeReview, ReviewMark};
    let _l = lock();
    let (mut batch, mut model) = model_batch("review-merge", 2);
    let mut publisher = local_publisher(&batch);
    let mut prs = BatchPrs::default();
    let f = model_doc(&mut model, tiny::TINY_PAGE, "First function for review.");
    batch
        .accepted(&mut model, &f, false, &mut publisher, &mut prs)
        .unwrap();
    let g = model_doc(
        &mut model,
        "sceTinyTakesMode",
        "Second function for review.",
    );
    batch
        .accepted(&mut model, &g, false, &mut publisher, &mut prs)
        .unwrap();
    let pr = batch.worktree().display().to_string();
    let head = batch_git(&batch, &["rev-parse", "HEAD"]);
    let state = std::sync::Arc::new(Mutex::new(MergeState {
        pulls: vec![atlas_api::PullRequestHead {
            pr: pr.clone(),
            title: "Synthetic batch".into(),
            head: head.clone(),
            base: String::new(),
            branch: String::new(),
        }],
        ..Default::default()
    }));
    let mut reviewer = open().with_pull_requests(MergeService(state.clone()));
    ran(&mut reviewer, Job::Review { pr: pr.clone() }).unwrap();
    let functions = reviewer.review_functions(reviewer.revision()).unwrap();
    let first = functions.iter().find(|r| r.id.function == f).unwrap();
    let second = functions.iter().find(|r| r.id.function == g).unwrap();
    let request = |app: &atlas_app::api::App, head: &str| MergeReview {
        against: app.revision(),
        pr: pr.clone(),
        head: head.into(),
    };
    let mark = |app: &mut atlas_app::api::App, function: &atlas_api::ReviewFunction, decision| {
        app.mark_review(MarkReview {
            against: app.revision(),
            pr: pr.clone(),
            function: function.id.clone(),
            head: function.head.clone(),
            mark: decision,
        })
        .unwrap();
    };
    let why = reviewer
        .merge_review(request(&reviewer, &head))
        .unwrap_err()
        .to_string();
    assert!(why.contains(&first.name) && why.contains(&second.name) && why.contains("unread"));
    mark(&mut reviewer, first, ReviewMark::Ok);
    mark(
        &mut reviewer,
        second,
        ReviewMark::Returned {
            comment: "Explain the argument".into(),
        },
    );
    let why = reviewer
        .merge_review(request(&reviewer, &head))
        .unwrap_err()
        .to_string();
    assert!(why.contains(&second.name) && why.contains("returned"));
    assert_eq!(
        atlas_app::review::returned(&reviewer).unwrap().functions,
        vec![(pr.clone(), second.id.clone(), "Explain the argument".into())]
    );
    mark(&mut reviewer, second, ReviewMark::Ok);
    assert!(reviewer.pull_requests(reviewer.revision()).unwrap()[0].all_ok());
    // Control: a correction after approval resets only the changed function, before the service is called.
    model_doc(&mut model, tiny::TINY_PAGE, "A corrected first function.");
    batch
        .accepted(&mut model, &f, false, &mut publisher, &mut prs)
        .unwrap();
    let corrected = batch_git(&batch, &["rev-parse", "HEAD"]);
    state.lock().unwrap().pulls[0].head = corrected.clone();
    let why = reviewer
        .merge_review(request(&reviewer, &head))
        .unwrap_err()
        .to_string();
    assert!(why.contains(&first.name) && why.contains("unread"));
    assert!(state.lock().unwrap().calls.is_empty());
    ran(&mut reviewer, Job::Review { pr: pr.clone() }).unwrap();
    let functions = reviewer.review_functions(reviewer.revision()).unwrap();
    assert_eq!(
        functions.iter().find(|r| r.id.function == g).unwrap().mark,
        ReviewMark::Ok
    );
    let changed = functions.iter().find(|r| r.id.function == f).unwrap();
    mark(&mut reviewer, changed, ReviewMark::Ok);
    // A service failure is not acceptance, and the same reviewed head can be retried.
    state.lock().unwrap().fail = true;
    let before = reviewer.revision();
    assert!(reviewer
        .merge_review(request(&reviewer, &corrected))
        .unwrap_err()
        .to_string()
        .contains("synthetic merge failure"));
    assert_eq!(reviewer.revision(), before);
    assert!(!reviewer.review(before).unwrap().merged);
    state.lock().unwrap().fail = false;
    reviewer
        .merge_review(request(&reviewer, &corrected))
        .unwrap();
    assert!(reviewer.review(reviewer.revision()).unwrap().merged);
    assert!(reviewer
        .pull_requests(reviewer.revision())
        .unwrap()
        .is_empty());
    assert_eq!(
        state.lock().unwrap().calls,
        vec![
            (pr.clone(), corrected.clone()),
            (pr.clone(), corrected.clone())
        ]
    );
    assert!(reviewer
        .merge_review(request(&reviewer, &corrected))
        .is_err());
    let names = batch_git(
        &batch,
        &["show", &format!("HEAD:names/{}.yaml", tiny::TINY)],
    );
    let names = atlas_choices::names::read(&names).unwrap();
    assert!(names["functions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| matches!(
            f["function"].as_str(),
            Some(tiny::TINY_PAGE) | Some("sceTinyTakesMode")
        ))
        .all(|f| f["ready"] != true));
}

#[test]
fn merge_refuses_failing_checks_and_reviews_with_no_functions() {
    let _l = lock();
    // Keep a measured changed function beside the contradiction: an unknown export alone
    // has no resolvable review identity and exercises the no-functions guard instead.
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let worktree = dir.join("failing-merge");
    let failing = "synthetic-failing-merge";
    repo_git(
        &repo(),
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            failing,
            worktree.to_str().unwrap(),
            tiny::PR_NAME,
        ],
    );
    let path = worktree.join(format!("names/{}.yaml", tiny::TINY));
    let mut names = atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    names["functions"].as_array_mut().unwrap().push(serde_json::json!({
        "function": tiny::REVIEW_NO_SUCH,
        "returns": "int32_t",
        "sources": [{"for": ["returns"], "kind": "measurement", "fact": "synthetic contradiction"}]
    }));
    std::fs::write(&path, atlas_choices::names::write(&names, "")).unwrap();
    repo_git(&worktree, &["add", "names"]);
    repo_git(
        &worktree,
        &[
            "-c",
            "user.name=Synthetic Reviewer",
            "-c",
            "user.email=reviewer@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "Add synthetic contradiction",
        ],
    );
    for (pr, expected) in [
        (failing, "check fails"),
        (tiny::PR_NEW_FILES, "no changed functions"),
    ] {
        let (review, app) = reviewed(pr);
        let state = std::sync::Arc::new(Mutex::new(MergeState {
            pulls: vec![atlas_api::PullRequestHead {
                pr: pr.into(),
                title: "Synthetic request".into(),
                head: review.head.clone(),
                base: String::new(),
                branch: String::new(),
            }],
            ..Default::default()
        }));
        let mut app = app.with_pull_requests(MergeService(state.clone()));
        for function in app.review_functions(app.revision()).unwrap() {
            app.mark_review(atlas_api::MarkReview {
                against: app.revision(),
                pr: pr.into(),
                function: function.id,
                head: function.head,
                mark: atlas_api::ReviewMark::Ok,
            })
            .unwrap();
        }
        let why = app
            .merge_review(atlas_api::MergeReview {
                against: app.revision(),
                pr: pr.into(),
                head: review.head,
            })
            .unwrap_err()
            .to_string();
        assert!(why.contains(expected), "{why}");
        assert!(state.lock().unwrap().calls.is_empty());
        assert!(!app.review(app.revision()).unwrap().merged);
    }
    // The successful counterpart, including the service call, is exercised by
    // merge_requires_every_current_function_ok_and_accepts_only_the_reviewed_head.
}

#[test]
fn a_ps5_only_project_reviews_its_functions_without_a_ps4_measurement() {
    let _l = lock();
    let dir = both();
    let root = dir.join(tiny::REPO);
    repo_git(&root, &["checkout", "--quiet", "-b", "ps5-only-base"]);
    std::fs::remove_dir_all(root.join("measured/ps4")).unwrap();
    repo_git(&root, &["add", "--all"]);
    let commit = |message: &str| {
        repo_git(
            &root,
            &[
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
        );
    };
    commit("Synthetic PS5-only project");
    repo_git(&root, &["checkout", "--quiet", "-b", "review-ps5-only"]);
    let names = root.join(format!("names/ps5/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&names).unwrap();
    let renamed = text.replacen("\"name\": \"data\"", "\"name\": \"only_ps5_data\"", 1);
    assert_ne!(renamed, text);
    std::fs::write(&names, renamed).unwrap();
    repo_git(&root, &["add", "--all"]);
    commit("Rename a PS5-only parameter");
    repo_git(&root, &["checkout", "--quiet", "ps5-only-base"]);
    std::env::set_current_dir(&root).unwrap();
    let mut inputs = tiny::inputs(&support::settings());
    inputs.platform = Some("ps5".into());
    let mut app = atlas_app::api::App::open(
        inputs,
        Some(PathBuf::from(tiny::STORE)),
        tiny::TINY,
        "ps5-only",
    )
    .unwrap();
    ran(
        &mut app,
        Job::Review {
            pr: "review-ps5-only".into(),
        },
    )
    .unwrap();
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].id.platform, "ps5");
    let detail = app
        .review_function_detail(app.revision(), &functions[0].id)
        .unwrap();
    assert!(
        detail.c_rows.iter().any(|l| l
            .there
            .as_ref()
            .is_some_and(|s| s.contains("only_ps5_data"))),
        "{detail:?}"
    );
    // Control: the before image did not have this name. PS4 is absent, not a substitute.
    assert!(!detail
        .c_rows
        .iter()
        .any(|l| l.here.as_ref().is_some_and(|s| s.contains("only_ps5_data"))));
    assert!(!root.join("measured/ps4").exists());
    repo_git(&root, &["checkout", "--quiet", "main"]);
}

#[test]
fn an_older_firmware_model_submission_reviews_its_own_c_and_returns_its_exact_image() {
    let _l = lock();
    let mut app = open();
    let root = repo();
    let mut measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    let mut bytes =
        atlas_measure::module_cache::find(&root.join(tiny::STORE), None, &measured).unwrap();
    // Distinct image bytes keep the two synthetic firmwares' annotations independent.
    // ELF readers ignore this trailing test marker; both images still contain tiny's C.
    bytes.extend_from_slice(b"synthetic older image");
    measured["image"]["sha256"] = atlas_shared::sha256(&bytes).into();
    measured["image"]["firmware"] = "9.00".into();
    let image = atlas_measure::module_cache::firmware_dir(&root.join(tiny::STORE), "ps4", "9.00")
        .join(
            measured["image"]["source_path"]
                .as_str()
                .unwrap()
                .trim_start_matches('/'),
        );
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::write(image, bytes).unwrap(); // This test's synthetic store, never the owner's.
    repo_git(&root, &["checkout", "--quiet", "-b", "older-model-base"]);
    atlas_format::layout::write(
        &root.join("measured/ps4/firmware/9.00").join(tiny::TINY),
        &measured,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap();
    repo_git(&root, &["add", "measured/ps4/firmware/9.00"]);
    repo_git(
        &root,
        &[
            "-c",
            "user.name=Synthetic Reviewer",
            "-c",
            "user.email=reviewer@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            "Add a synthetic older image",
        ],
    );
    let (mut batch, mut model) =
        model_batch_on("older-model", 50, &root, "older-model-base", Some("9.00"));
    let function = atlas_api::FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_MERGED));
    let code = model.function_c(model.revision(), &function).unwrap();
    let listing = model.listing(model.revision(), &function).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    let source = atlas_api::Source::ModelReading {
        model: "synthetic/model".into(),
        image: listing.image.unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
            .iter()
            .map(|t| t.text.as_str())
            .collect(),
    };
    model
        .command(atlas_api::Command {
            against: model.revision(),
            edit: atlas_api::Edit::FunctionName {
                function: function.clone(),
                name: tiny::TINY_MERGED.into(),
            },
        })
        .unwrap();
    model
        .command(atlas_api::Command {
            against: model.revision(),
            edit: atlas_api::Edit::Doc {
                function: function.clone(),
                param: None,
                text: "Description from the older image.".into(),
                source: source.clone(),
                also: vec![],
            },
        })
        .unwrap();
    model
        .command(atlas_api::Command {
            against: model.revision(),
            edit: atlas_api::Edit::Returns {
                function: function.clone(),
                ty: "int32_t".into(),
                source: source.clone(),
                also: vec![],
            },
        })
        .unwrap();
    let storage = code
        .lines
        .iter()
        .flat_map(|line| &line.tokens)
        .find_map(|token| match &token.subject {
            Some(atlas_api::Subject::Local { storage }) => Some(storage.clone()),
            _ => None,
        })
        .expect("a synthetic local");
    let local = atlas_api::LocalId {
        function: function.clone(),
        storage,
    };
    let form = model.customize_form(model.revision(), &local).unwrap();
    model
        .command(atlas_api::Command {
            against: model.revision(),
            edit: atlas_api::Edit::Local(atlas_api::CustomizeLocal {
                local,
                name: "older_review_counter".into(),
                ty: form.ty,
                array: form.array,
                source,
            }),
        })
        .unwrap();
    let mut publisher = local_publisher(&batch);
    batch
        .accepted(
            &mut model,
            &function,
            false,
            &mut publisher,
            &mut BatchPrs::default(),
        )
        .unwrap();
    let message = batch_git(&batch, &["log", "-1", "--format=%B"]);
    assert!(
        message.contains("\nPlatform: ps4\nFirmware: 9.00"),
        "{message}"
    );
    let pr = batch.worktree().display().to_string();
    ran(&mut app, Job::Review { pr: pr.clone() }).unwrap();
    let review = app.review(app.revision()).unwrap();
    let functions = app.review_functions(app.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    let submitted = &functions[0];
    assert_eq!(submitted.id.firmware, "9.00");
    assert_eq!(submitted.id.function, function);
    assert!(review.changes.iter().any(|c| c.file.starts_with("names/")));
    assert!(submitted.changes.iter().any(|id| review.changes[*id]
        .file
        .starts_with("annotations/ps4/9.00/")));
    let detail = app
        .review_function_detail(app.revision(), &submitted.id)
        .unwrap();
    // The local's choices say the full identity of the function they are of.
    let locals: Vec<_> = detail
        .choices
        .iter()
        .filter(|c| matches!(c.kind, atlas_api::ReviewChoiceKind::Local { .. }))
        .collect();
    assert!(!locals.is_empty());
    assert!(locals
        .iter()
        .all(|c| c.function.as_ref() == Some(&submitted.id)));
    assert!(
        detail.c_rows.iter().any(|line| line
            .there
            .as_ref()
            .is_some_and(|s| s.contains("older_review_counter"))),
        "{detail:?}"
    );
    // Controls: the local name is absent before, and the reference image cannot borrow this review.
    assert!(!detail.c_rows.iter().any(|line| line
        .here
        .as_ref()
        .is_some_and(|s| s.contains("older_review_counter"))));
    let mut wrong = submitted.id.clone();
    wrong.firmware = "11.00".into();
    assert!(app.review_function_detail(app.revision(), &wrong).is_err());
    app.mark_review(atlas_api::MarkReview {
        against: app.revision(),
        pr: pr.clone(),
        function: submitted.id.clone(),
        head: submitted.head.clone(),
        mark: atlas_api::ReviewMark::Returned {
            comment: "Recheck the older local.".into(),
        },
    })
    .unwrap();
    assert_eq!(
        atlas_app::review::returned(&app).unwrap().functions,
        vec![(pr, submitted.id.clone(), "Recheck the older local.".into())]
    );
    repo_git(&root, &["checkout", "--quiet", "main"]);
}

#[test]
fn renaming_a_submitted_callee_clears_the_returned_queue_and_keeps_its_comment_in_history() {
    use atlas_api::{FunctionId, MarkReview, ReviewMark};
    let _l = lock();
    let (batch, model) = model_batch("review-owned-callee", 50);
    let caller = FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_ERRNO));
    // This address belongs to tiny.c's synthetic errno callee, not a console image.
    let at = tiny::TINY_COPY_ERRNO_CALLEE.0;
    let callee = FunctionId::base(tiny::TINY, format!("fn_{at:x}"));
    let listing = model.listing(model.revision(), &callee).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .unwrap();
    let source = serde_json::json!({"for": ["name"], "kind": "model-reading",
        "model": "synthetic/model", "image": listing.image.unwrap(),
        "at": format!("{:#x}", line.address.unwrap()),
        "insn": line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
            .iter().map(|t| t.text.as_str()).collect::<String>()});
    let file = format!("annotations/ps4/11.00/{}.yaml", tiny::TINY);
    let path = batch.worktree().join(&file);
    let mut annotations =
        atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let functions = annotations
        .entry("functions")
        .or_insert_with(|| serde_json::json!([]))
        .as_array_mut()
        .unwrap();
    functions.retain(|f| {
        f["address"]
            .as_str()
            .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
            != Some(at)
    });
    functions.push(serde_json::json!({"address": format!("{at:#x}"),
        "name": "review_errno_callee", "sources": [source]}));
    let write = |doc: &serde_json::Map<String, serde_json::Value>| {
        std::fs::write(&path, atlas_choices::annotations::write(doc, "")).unwrap();
    };
    let commit = |message: &str| {
        batch_git(&batch, &["add", &file]);
        batch_git(
            &batch,
            &[
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
        );
        batch_git(&batch, &["rev-parse", "HEAD"])
    };
    write(&annotations);
    let first = commit(&format!(
        "data: {} {}\n\nModel: synthetic/model\nPlatform: ps4\nFirmware: 11.00",
        tiny::TINY,
        caller.function
    ));
    let pr = batch.worktree().display().to_string();
    let (_, mut reviewer) = reviewed(&pr);
    let functions = reviewer.review_functions(reviewer.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].id.function, caller);
    assert_eq!(functions[0].head, first);
    let detail = reviewer
        .review_function_after(reviewer.revision(), &functions[0].id)
        .unwrap();
    assert_eq!(detail.before_name.as_deref(), Some(tiny::TINY_ERRNO));
    assert!(detail
        .choices
        .iter()
        .any(|c| c.kind == atlas_api::ReviewChoiceKind::Name
            && c.after.as_deref() == Some("review_errno_callee")));
    assert_ne!(detail.before_name.as_deref(), Some("review_errno_callee"));
    let mut wrong = functions[0].id.clone();
    wrong.function = callee.clone();
    assert!(
        reviewer
            .review_function_after(reviewer.revision(), &wrong)
            .is_err(),
        "the owned callee is not the reviewed caller"
    );
    let returned = ReviewMark::Returned {
        comment: "Recheck the callee name.".into(),
    };
    reviewer
        .mark_review(MarkReview {
            against: reviewer.revision(),
            pr: pr.clone(),
            function: functions[0].id.clone(),
            head: first.clone(),
            mark: returned.clone(),
        })
        .unwrap();
    // Control: an unchanged submission really is returned with its comment on the queue path.
    assert_eq!(
        atlas_app::review::returned(&reviewer).unwrap().functions,
        vec![(
            pr.clone(),
            functions[0].id.clone(),
            "Recheck the callee name.".into()
        )]
    );
    let function = annotations["functions"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == "review_errno_callee")
        .unwrap();
    function["name"] = "corrected_errno_callee".into();
    write(&annotations);
    let corrected = commit("Rename the submitted internal callee");
    assert!(atlas_app::review::returned(&reviewer)
        .unwrap()
        .functions
        .is_empty());
    let (_, reviewer) = reviewed(&pr);
    let functions = reviewer.review_functions(reviewer.revision()).unwrap();
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].id.function, caller);
    assert_eq!(functions[0].head, corrected);
    assert_eq!(functions[0].mark, ReviewMark::Unread);
    assert_eq!(functions[0].history[0].head, first);
    assert_eq!(functions[0].history[0].mark, returned);
}

#[test]
fn returned_identity_without_image_keeps_base_refusal_and_comment_with_list_removal_control() {
    use atlas_api::{MarkReview, ReviewMark};
    use atlas_format::layout::{self, Family};
    let _l = lock();
    let name = "review-queue-alternate-export";
    git(&["branch", name, tiny::PR_NAME]);
    let (_, mut reviewer) = reviewed(name);
    let function = reviewer
        .review_functions(reviewer.revision())
        .unwrap()
        .remove(0);
    assert!(function.id.function.image.is_none());
    let comment = "Explain this alternate-image export";
    reviewer
        .mark_review(MarkReview {
            against: reviewer.revision(),
            pr: name.into(),
            function: function.id.clone(),
            head: function.head,
            mark: ReviewMark::Returned {
                comment: comment.into(),
            },
        })
        .unwrap();
    let path = repo().join(format!("measured/ps4/{}", tiny::TINY));
    let original = layout::read_library(&path).unwrap();
    let mut measured = original.clone();
    // Synthetic alternate measurement of the same compiled fixture: no store mutation.
    let alternate = "libSceTiny_queue.sprx";
    measured["other_images"][alternate] = measured["image"].clone();
    measured["other_images"][alternate]["name"] = serde_json::json!(alternate);
    measured["functions"][&function.id.function.function]["only_in"] = serde_json::json!(alternate);
    layout::write(&path, &measured, Family::Library, &|_| "0".repeat(64), None).unwrap();
    // Reopen without tiny::open_review's working-tree reset, retaining the real review cache.
    let queue = atlas_app::api::App::open(
        tiny::inputs(&support::settings()),
        Some(PathBuf::from(tiny::STORE)),
        tiny::TINY,
        tiny::REVIEW_ROOT,
    )
    .unwrap();
    let next = queue
        .next_function(queue.revision(), &[tiny::TINY.into()])
        .unwrap();
    assert!(next.functions.iter().all(|f| f.id != function.id));
    let returned = |next: &atlas_api::NextFunction| {
        next.not_answerable.iter().any(|f| {
            f.id == function.id
                && f.reason.contains("measures no function")
                && f.returned
                    .iter()
                    .any(|r| r.pr == name && r.comment == comment)
        })
    };
    assert!(returned(&next), "{next:?}");
    let mut broken = next;
    broken.not_answerable.clear();
    assert!(
        !returned(&broken),
        "control: dropping the list silently loses the return"
    );
    layout::write(&path, &original, Family::Library, &|_| "0".repeat(64), None).unwrap();
}

/// What the host of one pull request holds: how it lists it, the branch it merges into or why the
/// host does not say, and whether it was asked to merge it.
struct HostedPull {
    listed: atlas_api::PullRequestHead,
    into: Result<String, String>,
    merged: bool,
}

#[derive(Clone)]
struct Hosted(std::sync::Arc<Mutex<HostedPull>>);

impl Hosted {
    /// Pull request `number` of the review project, at `head`, merging into `into`.
    fn new(number: &str, head: &str, into: &str) -> Hosted {
        let root = scratch().join(tiny::REVIEW).join(tiny::REPO);
        if !git(&["remote"]).contains("origin") {
            repo_git(&root, &["remote", "add", "origin", root.to_str().unwrap()]);
        }
        repo_git(
            &root,
            &["update-ref", &format!("refs/pull/{number}/head"), head],
        );
        let pull = atlas_api::PullRequestHead {
            pr: number.into(),
            title: "Synthetic".into(),
            head: head.into(),
            base: into.into(),
            branch: String::new(),
        };
        Hosted(std::sync::Arc::new(Mutex::new(HostedPull {
            listed: pull,
            into: Ok(into.into()),
            merged: false,
        })))
    }

    fn merges_into(&self, branch: &str) {
        let mut state = self.0.lock().unwrap();
        state.listed.base = branch.into();
        state.into = Ok(branch.into());
    }
}

impl atlas_app::model_batch::PullRequests for Hosted {
    fn create(&mut self, _: &atlas_app::model_batch::PullRequest) -> Result<String, String> {
        Err("this test opens no pull request".into())
    }
    fn list(
        &mut self,
        _: &Path,
        _: &dyn Fn() -> bool,
    ) -> Result<Vec<atlas_api::PullRequestHead>, String> {
        Ok(vec![self.0.lock().unwrap().listed.clone()])
    }
    fn base(&mut self, _: &Path, pr: &str, _: &dyn Fn() -> bool) -> Result<String, String> {
        let state = self.0.lock().unwrap();
        assert_eq!(pr, state.listed.pr);
        state.into.clone()
    }
    fn merge(&mut self, _: &Path, _: &str, _: &str) -> Result<String, String> {
        self.0.lock().unwrap().merged = true;
        Ok(String::new())
    }
}

/// A commit with `parent`'s files and nothing changed.
fn went_on(parent: &str) -> String {
    let root = scratch().join(tiny::REVIEW).join(tiny::REPO);
    let who = [
        "-c",
        "user.name=Tiny Owner",
        "-c",
        "user.email=tiny-owner@example.invalid",
    ];
    let tree = format!("{parent}^{{tree}}");
    let mut args = who.to_vec();
    args.extend([
        "commit-tree",
        "-p",
        parent,
        "-m",
        "The branch went on",
        &tree,
    ]);
    repo_git(&root, &args)
}

/// atl-107.64: the review is of the head against a base, so a merge needs both as reviewed: a pull
/// request retargeted, or whose merge base moved, is reviewed again. The control: a branch that
/// only went on keeps the merge base, and the pull request merges.
#[test]
fn a_merge_needs_the_base_that_was_reviewed() {
    let _l = lock();
    let main = git(&["rev-parse", "main"]).trim().to_string();
    let named = git(&["rev-parse", tiny::PR_NAME]).trim().to_string();
    let head = went_on(&named);
    let set = |branch: &str, at: &str| {
        git(&["branch", "--force", branch, at]);
        assert_eq!(git(&["rev-parse", branch]).trim(), at);
    };
    set("merge-into", &main);
    set("merge-elsewhere", &main);
    let host = Hosted::new("41", &head, "merge-into");
    let mut app = open().with_pull_requests(host.clone());
    ran(&mut app, Job::Review { pr: "41".into() }).unwrap();
    let r = app.review(app.revision()).unwrap();
    assert_eq!((r.against.as_str(), &r.base), ("merge-into", &main));
    for f in app.review_functions(app.revision()).unwrap() {
        app.mark_review(atlas_api::MarkReview {
            against: app.revision(),
            pr: "41".into(),
            function: f.id,
            head: f.head,
            mark: atlas_api::ReviewMark::Ok,
        })
        .unwrap();
    }
    let merge = |app: &mut atlas_app::api::App| {
        app.merge_review(atlas_api::MergeReview {
            against: app.revision(),
            pr: "41".into(),
            head: head.clone(),
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
    };
    host.merges_into("merge-elsewhere");
    let why = merge(&mut app).unwrap_err();
    assert!(
        why.contains("now merges into merge-elsewhere") && why.contains("review it again"),
        "{why}"
    );
    host.merges_into("merge-into");
    set("merge-into", &named);
    let why = merge(&mut app).unwrap_err();
    assert!(why.contains("the base of pull request 41 moved"), "{why}");
    assert!(why.contains("review it again"), "{why}");
    assert!(
        !host.0.lock().unwrap().merged,
        "the service was asked to merge"
    );
    set("merge-into", &went_on(&main));
    merge(&mut app).unwrap();
    assert!(host.0.lock().unwrap().merged);
}

/// atl-107.64: one pull request that cannot be read stops the queue of no other. Its returned
/// functions stay in it as last known, and it is told with why. The control: read again, it is not.
#[test]
fn a_pull_request_that_cannot_be_read_keeps_its_returns_and_stops_no_other() {
    let _l = lock();
    let head = git(&["rev-parse", tiny::PR_NAME]).trim().to_string();
    git(&["branch", "--force", "returned-live", tiny::PR_NAME]);
    let host = Hosted::new("42", &head, "main");
    let mut app = open().with_pull_requests(host.clone());
    let mut ids = Vec::new();
    let mut mark = |app: &mut atlas_app::api::App, mark: atlas_api::ReviewMark| {
        for pr in ["42", "returned-live"] {
            ran(app, Job::Review { pr: pr.into() }).unwrap();
            let f = app.review_functions(app.revision()).unwrap()[0].clone();
            ids.push(f.id.clone());
            app.mark_review(atlas_api::MarkReview {
                against: app.revision(),
                pr: pr.into(),
                function: f.id,
                head: f.head,
                mark: mark.clone(),
            })
            .unwrap();
        }
    };
    let comment = "Explain the path".to_string();
    mark(
        &mut app,
        atlas_api::ReviewMark::Returned {
            comment: comment.clone(),
        },
    );
    let ours = |work: &atlas_app::review::ReturnedWork| -> Vec<String> {
        work.functions
            .iter()
            .filter(|(pr, _, said)| (pr == "42" || pr == "returned-live") && *said == comment)
            .map(|(pr, _, _)| pr.clone())
            .collect()
    };
    let read = atlas_app::review::returned(&app).unwrap();
    assert_eq!(ours(&read), ["42", "returned-live"]);
    assert_eq!(read.unread, []);
    // The service away, then a branch that is gone.
    for (into, said) in [
        (
            Err("gh: No such file or directory".to_string()),
            "No such file",
        ),
        (
            Ok("a-branch-that-is-gone".to_string()),
            "a-branch-that-is-gone",
        ),
    ] {
        host.0.lock().unwrap().into = into;
        let away = atlas_app::review::returned(&app).unwrap();
        assert_eq!(away.functions, read.functions);
        assert_eq!(away.unread.len(), 1, "{:?}", away.unread);
        assert_eq!(away.unread[0].pr, "42");
        assert!(away.unread[0].reason.contains(said), "{:?}", away.unread);
        let next = app
            .next_function(app.revision(), &[tiny::TINY.into()])
            .unwrap();
        assert_eq!(next.unread_pull_requests, away.unread);
        assert!(next.counts.returned > 0);
    }
    host.merges_into("main");
    assert_eq!(atlas_app::review::returned(&app).unwrap(), read);
    mark(&mut app, atlas_api::ReviewMark::Unread);
    assert!(ours(&atlas_app::review::returned(&app).unwrap()).is_empty());
}

/// atl-107.64: a names file that is one name on this disk with another of the tree is not laid out,
/// so nothing else of the review reads it: the files check alone says so, rejects, and the service
/// is never asked to merge. The control is the same pull request without that file.
#[test]
fn a_file_that_falls_together_with_another_is_rejected_and_never_merged() {
    let _l = lock();
    let root = scratch().join(tiny::REVIEW).join(tiny::REPO);
    let named = git(&["rev-parse", tiny::PR_NAME]).trim().to_string();
    let file = format!("names/{}.yaml", tiny::TINY);
    let twin = format!("names/{}.yaml", tiny::TINY.to_uppercase());
    let one = root.join(&twin).exists();
    // By an index of its own, told the disk tells names apart: the project's is not touched.
    let index = scratch().join("index-of-the-twin");
    let plumb = |args: &[&str]| {
        let out = atlas_testkit::git::git()
            .env("GIT_INDEX_FILE", &index)
            .arg("-C")
            .arg(&root)
            .args(["-c", "core.ignorecase=false"])
            .args(["-c", "user.name=Tiny Owner"])
            .args(["-c", "user.email=tiny-owner@example.invalid"])
            .args(args)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    plumb(&["read-tree", &named]);
    let blob = plumb(&["rev-parse", &format!("main:{file}")]);
    plumb(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100644,{blob},{twin}"),
    ]);
    let tree = plumb(&["write-tree"]);
    let both = plumb(&["commit-tree", "-p", &named, "-m", "Another spelling", &tree]);
    let listed = plumb(&["ls-tree", "-r", "--name-only", &both]);
    assert!(listed.lines().any(|l| l == file) && listed.lines().any(|l| l == twin));
    for (number, head, rejected) in [("43", &both, one), ("44", &named, false)] {
        let host = Hosted::new(number, head, "main");
        let mut app = open().with_pull_requests(host.clone());
        ran(&mut app, Job::Review { pr: number.into() }).unwrap();
        let r = app.review(app.revision()).unwrap();
        let files = outcome(&r, "files");
        if rejected {
            assert_eq!(files, Outcome::Fail, "{}", r.summary);
            assert!(matches!(r.verdict, Verdict::Reject { .. }), "{}", r.summary);
            assert!(
                r.summary.contains(&format!("{twin}: another path")),
                "{}",
                r.summary
            );
        } else {
            assert_eq!(files, Outcome::Pass, "{}", r.summary);
        }
        for f in app.review_functions(app.revision()).unwrap() {
            app.mark_review(atlas_api::MarkReview {
                against: app.revision(),
                pr: number.into(),
                function: f.id,
                head: f.head,
                mark: atlas_api::ReviewMark::Ok,
            })
            .unwrap();
        }
        let merged = app.merge_review(atlas_api::MergeReview {
            against: app.revision(),
            pr: number.into(),
            head: head.clone(),
        });
        if rejected {
            let why = merged.unwrap_err().to_string();
            assert!(why.contains("a review check fails"), "{why}");
        } else if number == "44" {
            merged.unwrap();
        }
        if rejected || number == "44" {
            assert_eq!(host.0.lock().unwrap().merged, !rejected);
        }
    }
    // Control: the disk of the owner's Mac takes the two for one name.
    if cfg!(target_os = "macos") {
        assert!(one);
    }
}

/// atl-107.65: a function opened after others, or read ahead, answers as it does opened first of a
/// review of its own: the sides kept open and the C shared between threads change nothing of it.
#[test]
fn functions_opened_one_after_another_answer_as_each_does_opened_first() {
    let _l = lock();
    let clone = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let repo = scratch().join(tiny::REVIEW).join(tiny::REPO);
    let at = clone.join("both");
    repo_git(
        &clone,
        &[
            "clone",
            "--quiet",
            repo.to_str().expect("path"),
            at.to_str().expect("path"),
        ],
    );
    for branch in [tiny::PR_NAME, tiny::PR_ANNOTATIONS] {
        repo_git(
            &at,
            &[
                "-c",
                "user.name=Synthetic Reviewer",
                "-c",
                "user.email=reviewer@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "merge",
                "--quiet",
                "--no-ff",
                "-m",
                "both changes",
                &format!("origin/{branch}"),
            ],
        );
    }
    let pr = at.to_str().expect("path");
    let read = |app: &atlas_app::api::App, id: &atlas_api::ReviewFunctionId| {
        let at = app.revision();
        (
            app.review_function_after(at, id).unwrap(),
            app.review_function_detail(at, id).unwrap(),
            app.review_call_sites(at, id),
        )
    };
    let (review, app) = reviewed(pr);
    let ids: Vec<_> = app
        .review_functions(app.revision())
        .unwrap()
        .into_iter()
        .map(|f| f.id)
        .collect();
    assert!(ids.len() > 1, "{ids:?}");
    let after_others: Vec<_> = ids.iter().map(|id| read(&app, id)).collect();
    for (id, kept) in ids.iter().zip(&after_others).rev() {
        let (again, own) = reviewed(pr);
        assert_eq!(&read(&own, id), kept, "{id:?}");
        assert_eq!(again, review);
    }
    // Control: each has C, and not the other's.
    assert!(after_others
        .iter()
        .all(|(after, ..)| !after.after_c.is_empty()));
    assert_ne!(after_others[0].0.after_c, after_others[1].0.after_c);
}
