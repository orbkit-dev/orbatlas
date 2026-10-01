// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-15, the owner's case on ps4-abi's libkernel (the reference data, read only): clock_gettime's
//! clock_id, which libc's page declares `clockid_t`, is proposed FreeBSD 11's sys/sys/time.h CLOCK_*
//! before any set is made, a new set named clockid_t, bound to the type. The control: without the
//! pinned pages the parameter has no type, so nothing names the set after it or binds the type.

mod support;

use atlas_app::{NamesPath, Session};
use atlas_choices::constant_sets::Target;
use atlas_shared::nid;

fn kernel(dir: &std::path::Path, pages: bool) -> Session {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let names = dir.join("names/libkernel.yaml");
    std::fs::copy(support::root().join("names/libkernel.yaml"), &names).expect("copy");
    let mut s = Session::open(
        NamesPath::new(names).expect("a names path"),
        &support::root().join("measured/libkernel.json"),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_external(&support::root().join("external/ps4libdoc"))
    .expect("external/ps4libdoc reads");
    if pages {
        for tree in support::settings().trees {
            s = s
                .with_freebsd(tree.checkout().expect("HOME"), &tree.label())
                .expect("cargo xtask bootstrap fetched the tree");
        }
    }
    s
}

#[test]
fn clock_gettime_s_clock_id_is_proposed_freebsd_s_clock_family_and_its_type() {
    let dir = std::env::temp_dir().join(format!("atlas-constant-arguments-{}", std::process::id()));
    let s = kernel(&dir, true);
    let clock = nid("clock_gettime");
    let a = atlas_app::constants::argument(&s, &clock, 0).expect("clock_gettime is measured");
    assert_eq!(a.row.ty.as_deref(), Some("clockid_t"));
    assert!(a.row.set.is_none(), "a set is bound already");
    assert!(!a.passed.is_empty(), "its callers pass it no constant");
    let time = a
        .families
        .iter()
        .find(|f| f.family.1 == "sys/sys/time.h" && f.family.2 == "CLOCK_")
        .expect("CLOCK_* of sys/sys/time.h is proposed");
    assert!(!time.covers.is_empty(), "{time:?}");
    assert_eq!(a.make.name, "clockid_t");
    assert_eq!(
        a.make.from,
        Some(("11".into(), "sys/sys/time.h".into(), "CLOCK_".into()))
    );
    assert_eq!(a.make.targets[0], Target::Type("clockid_t".into()));
    let list = atlas_app::constants::list(&s);
    let row = list
        .arguments
        .iter()
        .find(|r| r.nid == clock && r.position == 0)
        .expect("listed");
    assert_eq!(row.proposal.as_deref(), Some("CLOCK_*"));
    // Control: with no page read, the parameter has no type to name or bind the set by.
    let s = kernel(&dir, false);
    let a = atlas_app::constants::argument(&s, &clock, 0).expect("measured");
    assert_eq!(a.row.ty, None);
    assert_ne!(a.make.name, "clockid_t");
    assert!(!a.make.targets.contains(&Target::Type("clockid_t".into())));
    let _ = std::fs::remove_dir_all(&dir);
}
