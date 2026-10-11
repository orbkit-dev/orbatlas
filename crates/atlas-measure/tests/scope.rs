// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which titles a caller corpus may hold (ps4-abi decision-10, -13, -31), carried from ps4-abi's
//! tests/callsites.rs with `check_scope`, which moved here from the call-site reader (ATL-5.5). The
//! call sites themselves are atlas-image's tests.

use std::path::Path;

use atlas_image::sce::Platform;
use atlas_measure::corpus::check_scope;

#[test]
fn sony_applications_and_ps4_retail_titles_are_read_and_ps5_titles_refused() {
    let ps4 = |p: &str| check_scope(Path::new(p), Platform::Ps4);
    assert!(ps4("/x/ps4/CUSA00001/eboot.bin").is_ok());
    assert!(ps4("/x/ps4/CUSA00001-patch/eboot.bin").is_ok());
    assert!(ps4("/x/ps4/PPSA00001/eboot.bin").is_err());
    assert!(ps4("/x/ps4/PPSA00001-app0/eboot.bin").is_err());
    assert!(ps4("/x/system_ex/app/NPXS20001/eboot.bin").is_ok());
    assert!(ps4("/x/system/common/lib/libkernel.sprx").is_ok());
}

/// ps4-abi decision-31 (ATL-66.2): PS5 titles are admitted as a class, as callers of PS5 modules
/// only; a PS4 retail title is no caller of PS5 modules. The control is the PS4 test above: the same
/// paths the other way round.
#[test]
fn among_ps5_callers_ps5_titles_are_read_and_ps4_retail_titles_refused() {
    let ps5 = |p: &str| check_scope(Path::new(p), Platform::Ps5);
    assert!(ps5("/x/ps5/PPSA00001/eboot.bin").is_ok());
    assert!(ps5("/x/ps5/PPSA00001-app0/eboot.bin").is_ok());
    let e = ps5("/x/ps5/CUSA00001/eboot.bin").expect_err("a PS4 title");
    assert!(e.contains("nor a PS5 title (PPSA, decision-31)"), "{e}");
    assert!(ps5("/x/system_ex/app/NPXS20001/eboot.bin").is_ok());
    assert!(ps5("/x/system/common/lib/libkernel.sprx").is_ok());
}

/// ps4-abi decision-31 (ATL-66.2): the callers sweep maps an image only with the loader of the
/// platform its corpus is of: a PS5 module among PS4 callers is refused, never run under PS4's
/// spec, and a PS4 module among PS5 callers likewise. The control: each among its own platform's
/// callers is swept with no problem.
#[test]
fn the_sweep_refuses_an_image_of_the_other_platform() {
    use atlas_measure::ceilings::{sweep, Corpus};
    let out = std::env::temp_dir().join(format!("atlas-measure-scope-{}", std::process::id()));
    let ps4 = atlas_testkit::sce::build(&out.join("ps4"), &[]).expect("tiny.c builds");
    let ps5 = atlas_testkit::sce::build_ps5(&out.join("ps5"), &[]).expect("tiny.c, PS5");
    let targets = [atlas_shared::nid("sceTinyPassesSecond")]
        .into_iter()
        .collect();
    let swept = |image: &Path, platform: Platform| {
        let corpus = Corpus {
            images: vec![image.to_path_buf()],
            root: image.parent().expect("a parent").to_path_buf(),
            name: "a test corpus".into(),
            progress: false,
            cache: None,
            platform,
        };
        sweep("libSceTiny", &targets, &corpus, &Default::default()).problems
    };
    let refused = swept(&ps5, Platform::Ps4);
    assert_eq!(1, refused.len(), "{refused:?}");
    assert!(
        refused[0]
            .contains("laid out for ps5, in a corpus of ps4 images: not mapped with ps4's loader"),
        "{refused:?}"
    );
    let refused = swept(&ps4, Platform::Ps5);
    assert!(
        refused[0].contains("laid out for ps4, in a corpus of ps5 images"),
        "{refused:?}"
    );
    assert_eq!(Vec::<String>::new(), swept(&ps4, Platform::Ps4));
    assert_eq!(Vec::<String>::new(), swept(&ps5, Platform::Ps5));
    std::fs::remove_dir_all(&out).ok();
}
