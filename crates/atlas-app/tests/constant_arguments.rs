// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-15, the owner's case on ps4-abi's libkernel (the reference data, read only): clock_gettime's
//! clock_id, which libc's page declares `clockid_t`, is proposed FreeBSD 11's sys/sys/time.h CLOCK_*
//! before any set is made, a new set named clockid_t, bound to the type. The control: without the
//! pinned pages the parameter has no type, so nothing names the set after it or binds the type.
//! The owner has since made that set (orbdata 45e6505), so each test starts from the reference's
//! libkernel with every set removed first, through the session's own edit ([`before_any_set`]):
//! what is tested is the proposing, not how far the naming has got.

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
    before_any_set(&mut s);
    s
}

/// `s` with every set its names file holds removed, with its bindings, by the edit a person makes
/// (`Edit::Remove`): libkernel as it was before any set was made.
fn before_any_set(s: &mut Session) {
    let sets: Vec<String> = s
        .names()
        .get("constants")
        .and_then(serde_json::Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|c| c["set"].as_str().map(str::to_string))
        .collect();
    for name in sets {
        s.edit_constants(&atlas_app::constants::Edit::Remove { name: name.clone() })
            .unwrap_or_else(|e| panic!("{name} removed: {e:?}"));
    }
    assert!(s.names().get("constants").is_none(), "{:?}", s.names());
    assert!(s.names().get("bindings").is_none(), "{:?}", s.names());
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

/// ATL-37, the owner's case on libkernel: cmo1RIYva9o's arg 1, measured used as a pointer, whose
/// callers pass only 0 (NULL), and its arg 2, an integer passed only 0, are proposed no set, though
/// a set naming 0 (FreeBSD's CLOCK_*, made here) exists; nor is either listed with a proposal. The
/// control: clock_gettime's clock_id, an integer passed 0, 4 and 12, is proposed the set.
#[test]
fn a_pointer_and_an_argument_passed_only_zero_are_proposed_no_set() {
    use atlas_app::constants::{arg_values, argument, list, Edit};
    let dir = std::env::temp_dir().join(format!("atlas-constant-pointer-{}", std::process::id()));
    let mut s = kernel(&dir, true);
    s.edit_constants(&Edit::New {
        name: "clockid_t".into(),
        kind: "enum".into(),
    })
    .expect("a set");
    s.edit_constants(&Edit::From {
        name: "clockid_t".into(),
        from: Some(("11".into(), "sys/sys/time.h".into(), "CLOCK_".into())),
    })
    .expect("its family");
    let mutex = "cmo1RIYva9o";
    let classes = &s.measured()["functions"][mutex]["classes"];
    assert!(
        classes.as_array().is_some_and(|c| c
            .iter()
            .any(|x| x["position"] == 1 && x["class"] == "pointer")),
        "{classes}"
    );
    let rows = list(&s);
    for position in [1, 2] {
        let v = arg_values(&s, mutex, position).expect("callers pass it a constant");
        assert_eq!(v.passed, vec!["0".to_string()], "arg {position}");
        assert!(v.proposals.is_empty(), "arg {position}: {:?}", v.proposals);
        let a = argument(&s, mutex, position).expect("measured");
        assert!(a.families.is_empty(), "arg {position}: {:?}", a.families);
        assert_eq!(a.make.existing, None);
        let row = rows
            .arguments
            .iter()
            .find(|r| r.nid == mutex && r.position == position)
            .expect("listed");
        assert_eq!(row.proposal, None, "arg {position}");
    }
    // Control: an integer passed more than 0 is proposed the set naming what it is passed.
    let clock = nid("clock_gettime");
    let v = arg_values(&s, &clock, 0).expect("passed constants");
    assert!(
        v.proposals
            .iter()
            .any(|p| p.set == "clockid_t" && p.covers > 0),
        "{:?}",
        v.proposals
    );
    let _ = std::fs::remove_dir_all(&dir);
}
