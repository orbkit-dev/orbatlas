// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-6 (ATL-5.11's finding): a function's manual page is found in whichever library it is, not
//! only the one open: the page of sceKernelGetCompiledSdkVersion, called from libSceRandom, is
//! libkernel's. Since ATL-17 a page is the one `atlas-cli manuals` would write now, under the name
//! the headers declare it by, and man/ on disk is not read. Over a project of atlas_app::tiny of
//! this test's own, open on libSceTinyCaller. Every check with its control.

mod support;

use std::path::PathBuf;

use atlas_api::{Atlas, FunctionId, PageId};
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-pages-of-{}", std::process::id()));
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

fn nid(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(name),
    }
}

#[test]
fn a_function_s_page_is_found_in_another_library_as_the_generator_writes_it() {
    let dir = project();
    let repo = dir.join(tiny::REPO);
    // A page on disk for a function no header declares: never read.
    let page = repo.join(format!("man/man3/{}.3", tiny::TINY_FUNCTION));
    std::fs::create_dir_all(page.parent().expect("man/man3")).expect("man/man3");
    std::fs::write(&page, ".Dd x\n.Dt X 3\n.Os\n.Sh NAME\n").expect("the page");
    std::env::set_current_dir(&repo).expect("the project");
    let app = atlas_app::api::App::open(
        tiny::inputs(&support::settings()),
        Some(PathBuf::from(tiny::STORE)),
        tiny::TINY_CALLER,
        "tiny",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    // The library open is the caller's: the function is another library's.
    assert!(app
        .functions()
        .iter()
        .all(|(f, _)| f.library == tiny::TINY_CALLER));
    let at = app.revision();
    let pages = app.pages_of(at, &nid(tiny::TINY_PAGE)).expect("its pages");
    assert_eq!(
        pages.manual,
        Some(PageId {
            name: tiny::TINY_PAGE.into(),
            section: "3".into(),
        })
    );
    // Control: a function ps4libdoc names but no header declares has no page, though man/ on
    // disk holds one under its name.
    let passes = nid(tiny::TINY_FUNCTION);
    assert_eq!(app.pages_of(at, &passes).expect("its pages").manual, None);
    // Control: a function nothing names has none.
    let unnamed = FunctionId {
        library: tiny::TINY.into(),
        function: "daSK3+x2RDQ".into(),
    };
    assert_eq!(app.pages_of(at, &unnamed).expect("its pages").manual, None);
    std::fs::remove_dir_all(&dir).ok();
}
