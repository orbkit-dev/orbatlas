// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What atlas-app gives atlas-decomp from the generator and the measurement (ATL-5.8's boundary,
//! ATL-5.10): libc-report's pages over the pinned trees, and the errno template's recogniser over a
//! module built from tiny.c.

mod support;

use atlas_app::generator::{errno_of, LibcReport};
use atlas_choices::names::nid;
use atlas_decomp::ghidra_facts::LibcPages;
use atlas_image::image::Image;

/// Every pinned tree's pages, labelled, as the session reads them.
fn pages() -> Vec<(String, atlas_generate::libc_report::Pages)> {
    support::settings()
        .trees
        .iter()
        .map(|t| {
            let dir = t.checkout().unwrap_or_else(|e| panic!("{e}"));
            let pages = atlas_external::freebsd_man::scan(dir).expect("the tree's pages");
            (t.label(), pages)
        })
        .collect()
}

/// An import from libc itself gets the pinned page's declaration, from the first tree in pins.toml's
/// order. The controls: the same name imported from another library gets none, and so does a name
/// no pinned page makes libc's.
#[test]
fn an_import_from_libc_gets_the_pinned_pages_declaration_and_no_other_does() {
    let pages = pages();
    let report = LibcReport { pages: &pages };
    let d = report
        .unchecked("libSceLibcInternal", "strlen")
        .expect("strlen's page");
    assert!(d.prototype.contains("strlen("), "{}", d.prototype);
    assert_eq!(pages[0].0, d.tree);
    assert_eq!(Some("size_t"), d.returns.as_deref());
    assert_eq!(1, d.params.len(), "{:?}", d.params);
    assert_eq!(None, report.unchecked("libkernel", "strlen"));
    assert_eq!(
        None,
        report.unchecked("libSceLibcInternal", "sceTinyTakesPath")
    );
}

/// The listing's errno recogniser is the measurement's: sceTinyErrnoWrapper's failure path calls the
/// second function it calls, which is where it reads errno. The control: a function that is no
/// errno template is recognised as none.
#[test]
fn the_errno_template_is_recognised_by_the_measurements_rule() {
    let dir = std::env::temp_dir().join(format!("atlas-app-errno-{}", std::process::id()));
    let raw = std::fs::read(support::sce_module::build(&dir, &[]).expect("tiny.c builds"))
        .expect("the module");
    let image = Image::read(raw).expect("tiny's image");
    let at = |name: &str| image.export_address(&nid(name)).expect(name);
    let wrapper = at("sceTinyErrnoWrapper");
    let calls: Vec<u64> = image
        .decode(wrapper, 64)
        .expect("decodes")
        .iter()
        .filter(|i| i.is_call_near())
        .map(|i| i.near_branch_target())
        .collect();
    assert_eq!(calls.get(1).copied(), errno_of(&image, wrapper));
    assert!(errno_of(&image, wrapper).is_some());
    assert_eq!(None, errno_of(&image, at("fnThreeArgs")));
    std::fs::remove_dir_all(&dir).ok();
}
