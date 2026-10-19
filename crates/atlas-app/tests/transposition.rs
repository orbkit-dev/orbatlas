// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-36: a FreeBSD page carried in the session is transposed at once, through `atlas-cli
//! external-freebsd-man`'s own code, in memory: the preview carries it before anything is written,
//! never refused as not transposed; the save writes external/freebsd-man/ as the command writes
//! it, so `external-freebsd-man --check` is clean after it. Over the synthetic project of
//! atlas_app::tiny, in a scratch directory of its own that the test saves into. Each check with
//! its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, CarrySection, Command, Edit, FunctionId, PageId, Source};
use atlas_app::commands::external::FreebsdMan;
use atlas_app::commands::Io;
use atlas_app::tiny;

/// The project, built in a directory of this binary's.
fn scratch() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-transposition-{}", std::process::id()));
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

/// `atlas-cli external-freebsd-man --check` in the project (the working directory): its code, and
/// what it said.
fn check() -> (i32, String) {
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let f = FreebsdMan {
        check: true,
        ..FreebsdMan::default()
    };
    let code = atlas_app::commands::external::freebsd_man(
        &f,
        &support::settings(),
        &mut Io {
            out: &mut o,
            err: &mut e,
        },
    );
    (code, String::from_utf8_lossy(&e).into_owned())
}

fn command(a: &mut dyn Atlas, edit: Edit) -> String {
    let against = a.revision();
    a.command(Command { against, edit })
        .unwrap_or_else(|r| panic!("{r}"))
        .message
}

/// Carrying stat(2)'s DESCRIPTION into a function previews its manual page with FreeBSD's text and
/// no manual step; the control, external/ on disk, has no transposed section until the save. After
/// the save `--check` is clean; the control, the section the save wrote taken away again, is
/// reported stale by `--check`.
#[test]
fn a_page_carried_in_the_session_is_transposed_at_once_and_written_on_save() {
    let dir = scratch();
    // The pinned trees' pages read, as a project reads them (tiny's own read only its synthetic
    // tree's).
    let repo = dir.join(tiny::REPO);
    std::env::set_current_dir(&repo).expect("the project");
    let inputs = atlas_app::launch::Inputs {
        pinned_pages: true,
        ..tiny::inputs(&support::settings())
    };
    let mut a = atlas_app::api::App::open(inputs, Some(tiny::STORE.into()), tiny::TINY, "tiny")
        .unwrap_or_else(|e| panic!("{e}"));
    // ATL-53: the transposition of names/ as opened is made at once, on its thread.
    assert_eq!(
        a.transpositions_made(),
        atlas_app::transposition::Made {
            whole: 1,
            base: 1,
            carried: 1,
            constants: 1
        },
        "made as the project opened"
    );
    let tree = support::settings()
        .trees
        .iter()
        .find(|t| t.name == "11")
        .cloned()
        .expect("FreeBSD 11 is pinned");
    let function = FunctionId {
        library: tiny::TINY.into(),
        function: atlas_testkit::nid(tiny::TINY_PAGE),
    };
    let page = PageId {
        name: "stat".into(),
        section: "2".into(),
    };
    command(
        &mut a,
        Edit::FreebsdPage {
            function: function.clone(),
            page,
            source: Source::Freebsd {
                commit: tree.commit.clone(),
                file: "lib/libc/sys/stat.2".into(),
                line: 1,
            },
            also: vec![],
        },
    );
    let manual = |a: &dyn Atlas| {
        a.manual(
            a.revision(),
            &PageId {
                name: tiny::TINY_PAGE.into(),
                section: "3".into(),
            },
        )
        .unwrap_or_else(|r| panic!("the manual page: {r}"))
        .markdown
    };
    manual(&a);
    let matched = a.transpositions_made();
    // ATL-53: an edit of what the transposition does not read transposes nothing: a doc of the
    // function that matches the page.
    command(
        &mut a,
        Edit::Doc {
            function: function.clone(),
            param: None,
            text: "Takes a path.".into(),
            source: Source::Freebsd {
                commit: tree.commit.clone(),
                file: "lib/libc/sys/stat.2".into(),
                line: 1,
            },
            also: vec![],
        },
    );
    let documented = manual(&a);
    assert!(documented.contains("Takes a path."), "{documented}");
    assert_eq!(
        a.transpositions_made(),
        matched,
        "a doc transposed something"
    );
    command(
        &mut a,
        Edit::Carry {
            function,
            section: CarrySection::Description,
            carried: true,
            chosen: None,
        },
    );
    let section = format!(
        "{}/sections/{}/lib/libc/sys/stat.2",
        atlas_external::freebsd_doc::DIR,
        tree.short()
    );
    // The control: nothing is transposed on disk, which the preview read before ATL-36.
    assert!(!Path::new(&section).exists(), "{section}");
    let after = manual(&a);
    assert_ne!(after, documented, "the carried section is on the page");
    assert!(after.contains("FreeBSD"), "{after}");
    // The control: the carry is transposed again, and only its part; the stale part from before
    // it, which carried nothing, is not what the page read.
    let carried = a.transpositions_made();
    assert_eq!(
        carried,
        atlas_app::transposition::Made {
            whole: matched.whole + 1,
            carried: matched.carried + 1,
            ..matched
        },
        "what the carry made"
    );
    let header = a.header(a.revision(), tiny::TINY).expect("the headers");
    assert_eq!(header.refused, None, "the generator refuses nothing");
    // Not saved, external/ is stale: --check names the section the names in the session carry
    // only once they are saved, so it is clean of it now and the files are written by the save.
    let saved = command(&mut a, Edit::Save { confirmed: vec![] });
    assert!(saved.contains("transposed"), "{saved}");
    assert!(Path::new(&section).is_file(), "{section}");
    // The save writes the transposition the session made: it makes none (ATL-53).
    assert_eq!(
        a.transpositions_made(),
        carried,
        "the save transposed again"
    );
    let (code, said) = check();
    assert_eq!(code, 0, "--check after the save: {said}");
    // The control: the transposition taken away, --check reports it.
    std::fs::remove_file(&section).expect("removed");
    let (code, said) = check();
    assert_eq!(code, 1);
    assert!(said.contains("stat.2"), "{said}");
    // A save writes it again, though no names file changed.
    let saved = command(&mut a, Edit::Save { confirmed: vec![] });
    assert!(saved.contains("transposed"), "{saved}");
    assert_eq!(check().0, 0);
    drop(a);
    std::env::set_current_dir(std::env::temp_dir()).ok();
    std::fs::remove_dir_all(&dir).ok();
}
