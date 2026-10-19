// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! orbatlas decision-17, ATL-57: the ERRORS step of a measured errno-wrapper, over the synthetic
//! project of atlas_app::tiny: tiny's sceTinyErrnoWrapper and the page written
//! for it, matched by its name. FreeBSD's ERRORS is proposed, each entry as its constant and the
//! value the function returns; accepted whole or entry by entry; the manual page shows them so. A function that is no
//! errno-wrapper, matched to the same page, is proposed the page's ERRORS as written.
//!
//! ⚠ The project is the working directory while it is open (its paths are relative to it): every
//! test of this binary opens the same one.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{Atlas, CarrySection, Command, Edit, FunctionId, Origin, PageId, Refusal, Source};
use atlas_app::tiny;

fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir =
            std::env::temp_dir().join(format!("atlas-app-kernel-errors-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
            copy: None,
            shells: Vec::new(),
            ps5: None,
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
        dir
    })
}

fn open() -> atlas_app::api::App {
    tiny::open(scratch(), &support::settings()).unwrap_or_else(|e| panic!("{e}"))
}

fn f(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_testkit::nid(name),
    }
}

fn run(a: &mut dyn Atlas, edit: Edit) -> Result<String, Refusal> {
    let against = a.revision();
    a.command(Command { against, edit }).map(|x| x.message)
}

/// `g`'s ERRORS as the session writes its manual page with what the carry chooses now, rendered
/// by the pinned mandoc, one string; and whether it is carried. The project's preview reads the
/// pinned trees alone, which hold no page of tiny's (atlas_app::tiny): the session's page is the
/// one written with the page tiny's FreeBSD tree holds.
fn errors_page(a: &dyn Atlas, g: &FunctionId) -> (String, bool) {
    let carry = a.carry(a.revision(), g).expect("the carry");
    let s = carry
        .sections
        .into_iter()
        .find(|s| s.section == CarrySection::Errors)
        .expect("ERRORS");
    (s.preview.join("\n"), s.carried)
}

#[test]
fn an_errno_wrappers_errors_are_proposed_as_the_values_it_returns() {
    let mut a = open();
    let at = a.revision();
    let w = f(tiny::TINY_ERRNO);
    let steps = a.steps(at, &w).expect("steps");
    let errors = steps
        .steps
        .iter()
        .find(|s| s.kind == "errors")
        .expect("an errors step");
    let take = errors.take.clone().expect("FreeBSD's ERRORS proposed");
    assert_eq!(
        take.value,
        format!(
            "2 errors of {}(2), as the values it returns",
            tiny::TINY_ERRNO_PAGE
        )
    );
    assert_eq!(take.origin, Origin::Freebsd);
    assert_eq!(
        take.edit,
        Edit::Carry {
            function: w.clone(),
            section: CarrySection::Errors,
            carried: true,
            chosen: None,
        }
    );
    let carry = a.carry(at, &w).expect("the carry");
    let s = carry
        .sections
        .iter()
        .find(|s| s.section == CarrySection::Errors)
        .expect("ERRORS");
    assert!(s.by_entry);
    let entries: Vec<(&str, Option<&str>, Option<u32>, bool)> = s
        .paragraphs
        .iter()
        .map(|p| {
            let e = p.error.as_ref().expect("an error");
            (p.id.as_str(), e.constant.as_deref(), e.value, p.default)
        })
        .collect();
    assert_eq!(
        vec![
            (
                "EINVAL",
                Some("ORBIS_KERNEL_ERROR_EINVAL"),
                Some(0x8002_0016),
                true
            ),
            (
                "EAGAIN",
                Some("ORBIS_KERNEL_ERROR_EAGAIN"),
                Some(0x8002_0023),
                true
            ),
            (
                "EFAULT",
                Some("ORBIS_KERNEL_ERROR_EFAULT"),
                Some(0x8002_000e),
                false
            ),
        ],
        entries
    );
    assert_eq!(vec!["y".to_string()], s.paragraphs[2].lacking);
    // FreeBSD's text, its .It left to the error beside it.
    assert!(
        s.paragraphs[0]
            .rendered
            .join(" ")
            .contains("argument is negative"),
        "{:?}",
        s.paragraphs[0].rendered
    );
    // ATL-55.8 follow-up: each entry's Markdown too, cut apart from the one run of mandoc that
    // wrote them all: its own text, no heading of the run's page, no footer. The control: the
    // next entry's Markdown is not this one's.
    let md = |k: usize| s.paragraphs[k].markdown.join("\n");
    assert!(md(0).contains("argument is negative"), "{}", md(0));
    for k in 0..s.paragraphs.len() {
        assert!(
            !md(k).is_empty() && !md(k).contains("# P") && !md(k).contains(" - September"),
            "{}",
            md(k)
        );
    }
    assert!(!md(1).contains("argument is negative"), "{}", md(1));
    assert!(!errors_page(&a, &w).1, "not carried yet");

    // Accepted whole: the entries chosen by default, each the value returned.
    run(&mut a, take.edit.clone()).expect("taken");
    let (after, carried) = errors_page(&a, &w);
    assert!(carried);
    for v in [
        "ORBIS_KERNEL_ERROR_EINVAL (0x80020016)",
        "ORBIS_KERNEL_ERROR_EAGAIN (0x80020023)",
        "orbis/kernel_error.h",
        "The two entries above are FreeBSD's",
    ] {
        assert!(after.contains(v), "{v}: {after}");
    }
    assert!(!after.contains("EFAULT"), "{after}");
    // Entry by entry: one unticked, and it is gone; the others stay.
    run(
        &mut a,
        Edit::Paragraph {
            function: w.clone(),
            section: CarrySection::Errors,
            paragraph: "EAGAIN".into(),
            ticked: false,
        },
    )
    .expect("unticked");
    let (one, _) = errors_page(&a, &w);
    assert!(
        one.contains("ORBIS_KERNEL_ERROR_EINVAL (0x80020016)"),
        "{one}"
    );
    assert!(!one.contains("EAGAIN"), "{one}");
    // The entry naming a parameter the function lacks is refused, and changes nothing.
    let refused = run(
        &mut a,
        Edit::Paragraph {
            function: w.clone(),
            section: CarrySection::Errors,
            paragraph: "EFAULT".into(),
            ticked: true,
        },
    );
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(one, errors_page(&a, &w).0);
    let done = a.steps(a.revision(), &w).expect("steps");
    let errors = done
        .steps
        .iter()
        .find(|s| s.kind == "errors")
        .expect("errors");
    assert_eq!(errors.origin, Some(Origin::Freebsd));
    // Its row counts entries (ATL-55.8 follow-up): what it holds says it is carried entry by entry
    // (the words, and their control, are atlas-ui's `a_row_says_the_value_held`).
    assert!(
        matches!(
            errors.held,
            Some(atlas_api::Held::Pulled {
                by_entry: true,
                paragraphs: 1,
                ..
            })
        ),
        "{:?}",
        errors.held
    );

    // A function that is no errno-wrapper, matched to the same page by a person, is proposed
    // the page's ERRORS as FreeBSD writes it, paragraph by paragraph, never as the values it
    // returns (owner, 2026-10-10: ATL-57 never asked for no proposal here).
    let path = f(tiny::TINY_PAGE);
    let errors_take = |a: &dyn Atlas| {
        a.steps(a.revision(), &path)
            .expect("steps")
            .steps
            .into_iter()
            .find(|s| s.kind == "errors")
            .expect("an errors step")
            .take
    };
    let before = errors_take(&a);
    run(
        &mut a,
        Edit::FreebsdPage {
            function: path.clone(),
            page: PageId {
                name: tiny::TINY_ERRNO_PAGE.into(),
                section: "2".into(),
            },
            source: Source::Reading {
                corpus: None,
                image: "libSceTiny.sprx".into(),
                at: "0x0".into(),
            },
            also: vec![],
        },
    )
    .expect("matched");
    let at = a.revision();
    let take = errors_take(&a).expect("FreeBSD's ERRORS proposed as written");
    assert_eq!(
        take.value,
        format!("ERRORS of {}(2)", tiny::TINY_ERRNO_PAGE),
        "{take:?}"
    );
    assert_eq!(take.origin, Origin::Freebsd);
    assert_eq!(
        take.edit,
        Edit::Carry {
            function: path.clone(),
            section: CarrySection::Errors,
            carried: true,
            chosen: None,
        }
    );
    // Control: the proposal is the matched page's; before the match it was not this one.
    assert_ne!(before.as_ref().map(|t| &t.value), Some(&take.value));
    let carry = a.carry(at, &path).expect("the carry");
    let s = carry
        .sections
        .iter()
        .find(|s| s.section == CarrySection::Errors)
        .expect("ERRORS");
    assert!(!s.by_entry && s.paragraphs.iter().all(|p| p.error.is_none()));
    assert!(!s.paragraphs.is_empty());
}
