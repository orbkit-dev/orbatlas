// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-12: atlas-fake's committed recording of tiny's stale project (recordings/stale.json) is
//! what atlas-app answers: the project with its digest note and Regenerate, and each job. Its own
//! binary, since the project is the working directory while it is open (tests/atlas.rs opens
//! tiny's own).

mod support;

use atlas_api::Atlas;
use atlas_app::tiny;
use atlas_fake::replay::{ask, differences, Questions};
use atlas_fake::Fake;

#[test]
fn atlas_fake_answers_the_stale_project_s_jobs_as_atlas_app_does() {
    let dir = std::env::temp_dir().join(format!("atlas-app-stale-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<std::path::PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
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
    let settings = support::settings();
    tiny::build(&dir, &modules, &settings).unwrap_or_else(|e| panic!("{e}"));
    let stale = tiny::stale(&dir).unwrap_or_else(|e| panic!("{e}"));
    let committed = Fake::stale().recording().clone();
    let q = Questions::of(&committed);
    assert_eq!(q.jobs, tiny::stale_jobs(), "the recording asks other jobs");
    let mut open =
        || -> Result<Box<dyn Atlas>, String> { Ok(Box::new(tiny::open_stale(&stale, &settings)?)) };
    let asked = ask(&q, &mut open).unwrap_or_else(|e| panic!("{e}"));
    std::env::set_current_dir(std::env::temp_dir()).ok();
    std::fs::remove_dir_all(&dir).ok();
    let d = differences(&committed, &asked);
    assert!(
        d.is_empty(),
        "atlas-app answers otherwise (run `cargo xtask record`):\n{}",
        d.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
    // Control: a job's answer perturbed is caught, and only it.
    let mut perturbed = committed;
    perturbed.jobs[0].1 = Err(atlas_api::Refusal::Refused {
        field: None,
        why: "perturbed".into(),
    });
    let d = differences(&perturbed, &asked);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].starts_with("jobs[0]"), "{d:?}");
}
