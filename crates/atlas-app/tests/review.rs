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
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-review-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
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
    let mut app = open();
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
    let (r, _) = reviewed(tiny::PR_CONTRADICTION);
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
    // Control: the name every check passes adds none.
    let (ok, _) = reviewed(tiny::PR_NAME);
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
    assert!(
        said(&r, "measured").contains("measured/libSceTiny.json: not what its inputs give now"),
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
    if let Some((_, Ok(record))) = perturbed.jobs.last_mut() {
        if let Some(r) = record.review.as_mut() {
            r.review.summary.push_str("perturbed");
        }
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
