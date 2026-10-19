// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-30: a function's summary card, over a project of atlas_app::tiny of this test's own:
//! tiny_device_init (fn_<addr>), which sceTinyDeviceSize passes to pthread_once, loads
//! "/dev/tiny%d", writes its globals and calls exit with ud2 after it. Each entry leads to a line
//! of the C or to the function it names. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, FunctionId, Summary, SummaryKind};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-summary-card-{}", std::process::id()));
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
}

fn texts(s: &Summary, kind: SummaryKind) -> Vec<String> {
    s.sections
        .iter()
        .filter(|x| x.kind == kind)
        .flat_map(|x| x.entries.iter().map(|e| e.text.clone()))
        .collect()
}

#[test]
fn a_function_s_card_lists_the_facts_of_its_code() {
    let dir = project();
    let app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let at = app.revision();
    let size = FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(tiny::TINY_DEVICE),
    };
    let c = app.function_c(at, &size).unwrap_or_else(|r| panic!("{r}"));
    let init = c
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("the init passed");
    let card = app.summary(at, &init).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(init, card.function);
    assert_eq!(
        vec!["\"/dev/tiny%d\"".to_string()],
        texts(&card, SummaryKind::Strings)
    );
    assert_eq!(
        vec!["exit".to_string()],
        texts(&card, SummaryKind::NoReturn)
    );
    // exit leads to its function, the string to its line.
    let entry = |kind: SummaryKind| {
        card.sections
            .iter()
            .find(|x| x.kind == kind)
            .and_then(|x| x.entries.first())
            .cloned()
            .expect("an entry")
    };
    assert_eq!(
        Some(atlas_shared::nid("exit")),
        entry(SummaryKind::NoReturn).function.map(|f| f.function)
    );
    let line = entry(SummaryKind::Strings).line.expect("its line");
    let ic = app.function_c(at, &init).unwrap_or_else(|r| panic!("{r}"));
    let text: String = ic.lines[line]
        .tokens
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    assert!(text.contains("snprintf"), "{text}");
    // Reached: sceTinyDeviceSize passes it to pthread_once, and leads there.
    assert_eq!(
        vec!["sceTinyDeviceSize passes it to pthread_once".to_string()],
        texts(&card, SummaryKind::Reached)
    );
    assert_eq!(Some(size.clone()), entry(SummaryKind::Reached).function);
    // Its globals: the six it writes (tiny_device_fd, the three cells, the size, the mode).
    assert_eq!(6, texts(&card, SummaryKind::Writes).len(), "{card:#?}");
    for e in card.sections.iter().flat_map(|x| &x.entries) {
        assert!(e.line.is_some() || e.function.is_some(), "{e:?}");
    }

    // The control: sceTinyDeviceSize loads no string, calls nothing that may not return, and
    // nothing of its image reaches it; it reads the size.
    let own = app.summary(at, &size).unwrap_or_else(|r| panic!("{r}"));
    for kind in [
        SummaryKind::Strings,
        SummaryKind::NoReturn,
        SummaryKind::Reached,
    ] {
        assert!(texts(&own, kind).is_empty(), "{kind:?}: {own:#?}");
    }
    assert!(!texts(&own, SummaryKind::Reads).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}
