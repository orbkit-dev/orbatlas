// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-65: the cross-references of a function of tiny.c's module list the sites tiny_caller.c and
//! tiny itself make, and a caller's code opens at the call with what the ceiling run saw there.
//! fnNoArgs, which nothing calls, is the control.

mod support;

use std::path::Path;

use atlas_app::workbench::Workbench;
use atlas_app::xrefs::{Config, Sites, Xrefs};
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;

/// tiny and its caller in a module cache and a corpus under `dir`, tiny measured with its callers
/// swept over the system modules, and the workbench over it with the cross-references looking there.
fn wb(dir: &Path) -> Workbench {
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let tiny = support::sce_module::build(&dir.join("build"), &flags).expect("tiny.c builds");
    let caller = support::sce_module::build_caller(&dir.join("build")).expect("the caller builds");
    let modules = dir.join("ps4/firmware");
    let lib = modules.join("1.00/system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("placed");
    std::fs::copy(&caller, lib.join("libSceTinyCaller.sprx")).expect("placed");
    let app_dir = dir.join("corpora/npxs/NPXS99999");
    std::fs::create_dir_all(&app_dir).expect("mkdir");
    std::fs::copy(&caller, app_dir.join("eboot.bin")).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        callers: Some(atlas_measure::ceilings::Corpus::scan(&lib, "test system").expect("scans")),
        ..Default::default()
    };
    let measured =
        atlas_measure::ingest::ingest(&lib.join("libSceTiny.sprx"), &options).expect("ingests");
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None).expect("opens");
    Workbench::new(session).with_xrefs(Xrefs::new(Config {
        modules,
        corpora: Some(dir.join("corpora")),
        cache: Some(dir.join("ps4-abi-xrefs")),
        measured_dir: None,
    }))
}

fn select(wb: &mut Workbench, name: &str) {
    let i = wb
        .session
        .functions()
        .iter()
        .position(|r| r.nid == nid(name))
        .expect("listed");
    wb.select(i);
}

/// The caller at row `i` of `sites`, as text.
fn caller(wb: &mut Workbench, sites: &Sites, i: usize) -> Vec<String> {
    let nid = wb.selected_nid().expect("selected");
    let xrefs = wb.xrefs.as_mut().expect("cross-references");
    xrefs
        .caller(&wb.session, &nid, &sites.rows[i])
        .expect("a caller")
        .text()
}

#[test]
fn the_sites_are_listed_and_a_callers_code_opens_at_the_call() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-session-xrefs-{}", std::process::id()));
    let mut wb = wb(&dir);
    select(&mut wb, "sceTinyTakesPath");
    let sites = wb.sites().expect("the index builds");
    assert!(
        sites.title().starts_with("6 site(s) of"),
        "{}",
        sites.title()
    );
    assert!(sites.built.is_some(), "the first listing builds the index");
    let rows: Vec<&str> = sites.rows.iter().map(|r| r.text.as_str()).collect();
    // System first: tiny's own two calls, then the caller module's two, which the sweep ran; then the
    // corpus's two, over which nothing was measured.
    assert_eq!(
        2,
        rows.iter().filter(|r| r.contains("(own image)")).count(),
        "{rows:?}"
    );
    assert_eq!(2, sites.rows.iter().filter(|r| r.own).count());
    assert_eq!(
        2,
        rows.iter()
            .filter(|r| r.contains("● run") && r.contains("libSceTinyCaller.sprx"))
            .count(),
        "{rows:?}"
    );
    assert_eq!(
        2,
        rows.iter()
            .filter(|r| r.contains("○") && r.contains("NPXS99999/eboot.bin"))
            .count(),
        "{rows:?}"
    );

    // The first caller module row: its code, the call marked, the run above it.
    assert!(rows[2].contains("libSceTinyCaller.sprx"), "{rows:?}");
    let text = caller(&mut wb, &sites, 2);
    let joined = text.join("\n");
    assert!(text[0].contains("libSceTinyCaller.sprx"), "{joined}");
    assert!(
        joined.contains("the arguments at the call, as the ceiling run saw them"),
        "{joined}"
    );
    let marked: Vec<&String> = text.iter().filter(|l| l.starts_with("▶ ")).collect();
    assert_eq!(1, marked.len(), "{joined}");
    assert!(
        marked[0].contains("call") && marked[0].contains(&nid("sceTinyTakesPath")),
        "{joined}"
    );
    // A corpus row: no run reached it.
    assert!(rows[4].contains("NPXS99999/eboot.bin"), "{rows:?}");
    let text = caller(&mut wb, &sites, 4);
    let joined = text.join("\n");
    assert!(joined.contains("NPXS99999/eboot.bin"), "{joined}");
    assert!(joined.contains("no run reached it"), "{joined}");
    assert_eq!(1, text.iter().filter(|l| l.starts_with("▶ ")).count());
    // The index is built once: a second listing reads it.
    assert!(wb.sites().expect("lists").built.is_none());

    // The control: an export nothing calls lists nothing.
    select(&mut wb, "fnNoArgs");
    let none = wb.sites().expect("lists");
    assert!(none.rows.is_empty());
    assert!(none.title().starts_with("0 site(s) of"), "{}", none.title());
    std::fs::remove_dir_all(&dir).ok();
}
