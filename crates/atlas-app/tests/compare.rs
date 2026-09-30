// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-120, decision-29 §7: a compare of the version selected with another — a firmware or an SDK
//! arm — over a synthetic second firmware only: two builds of tiny.c (-DTINY_VERSIONS) that export
//! the same functions and differ in one, sceTinyGrows (3 arguments, or 4 with
//! -DTINY_VERSIONS_NEWER), and tiny's gated sceTinySdkGate. ⚠ No real second-firmware data exists
//! (ABI-122).
//!
//! Every behaviour is paired with its control: two identical builds list nothing and mark nothing,
//! and a function with no gate offers no arm.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_app::code::Code;
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const GATE: &str = "sceTinySdkGate";
const SOURCE: &str = "system/common/lib/libSceTiny.sprx";

fn root() -> PathBuf {
    support::root().to_path_buf()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-compare-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The older build and the newer, exporting the same functions: the module bytes and each one's
/// measurement.
struct Build {
    module: Vec<u8>,
    doc: Value,
}

fn build(dir: &Path, flags: &[&str]) -> Build {
    let mut all = vec![
        "-DTINY_VERSIONS",
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
    ];
    all.extend(flags);
    let module = support::sce_module::build_exporting(dir, &all, &[GROWS]).expect("tiny.c builds");
    let options = atlas_measure::ingest::Options {
        library: LIBRARY.into(),
        firmware: Some("0.00".into()),
        source_path: Some(format!("/{SOURCE}")),
        ..Default::default()
    };
    let doc = atlas_measure::ingest::ingest(&module, &options).expect("ingests");
    Build {
        module: std::fs::read(&module).expect("read"),
        doc,
    }
}

fn builds() -> &'static (Build, Build) {
    static BUILDS: OnceLock<(Build, Build)> = OnceLock::new();
    BUILDS.get_or_init(|| {
        let scratch = Scratch::new("build");
        (
            build(&scratch.join("older"), &[]),
            build(&scratch.join("newer"), &["-DTINY_VERSIONS_NEWER"]),
        )
    })
}

/// `b` at firmware `fw`: its measurement in `measured`, its module in the cache.
fn place(b: &Build, fw: &str, measured: &Path, cache: &Path) {
    let mut doc = b.doc.clone();
    doc["image"]["firmware"] = Value::String(fw.into());
    std::fs::create_dir_all(measured).expect("mkdir");
    std::fs::write(
        measured.join(format!("{LIBRARY}.json")),
        atlas_measure::ingest::render(&doc),
    )
    .expect("write");
    let module = cache.join(fw).join(SOURCE);
    std::fs::create_dir_all(module.parent().expect("a parent")).expect("mkdir");
    std::fs::write(module, &b.module).expect("write");
}

/// The newer build at 11.00 and `older` at 9.00, with the code panel, and Ghidra where given.
fn open(scratch: &Scratch, older: Option<&Build>, ghidra: bool) -> Workbench {
    let (_, newer) = builds();
    let cache = scratch.join("ps4/firmware");
    place(newer, "11.00", &scratch.join("measured"), &cache);
    if let Some(o) = older {
        place(o, "9.00", &scratch.join("measured/firmware/9.00"), &cache);
    }
    std::fs::create_dir_all(scratch.join("names")).expect("mkdir");
    let path = NamesPath::new(scratch.join(&format!("names/{LIBRARY}.yaml"))).expect("a path");
    let session =
        Session::open(path, &scratch.join(&format!("measured/{LIBRARY}.json"))).expect("opens");
    let mut code = Code::open(&cache, session.measured());
    if ghidra {
        let g = support::pins::ghidra(&root().join("pins.toml")).expect("the [ghidra] pin");
        assert!(
            g.binary.is_file(),
            "no {}: run `cargo xtask bootstrap`",
            g.binary.display()
        );
        code = code.with_ghidra(g);
    }
    Workbench::new(session).with_code(code)
}

fn select(wb: &mut Workbench, name: &str) {
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == nid(name))
        .expect("listed");
    wb.select(i);
}

/// What the selection can be compared with, as offered.
fn offered(wb: &Workbench) -> Vec<String> {
    wb.compare_choices()
        .expect("something to compare with")
        .into_iter()
        .map(|c| c.text)
        .collect()
}

/// The compare over the first choice offered.
fn compare_first(wb: &mut Workbench) {
    let choices = wb.compare_choices().expect("something to compare with");
    wb.start_compare(&choices[0]).expect("compared");
    assert!(wb.compare.is_some());
}

// --- AC1: two builds differing in one function ------------------------------------------------------

#[test]
fn two_firmwares_differing_in_one_function_list_it_and_mark_exactly_its_differing_instructions() {
    let scratch = Scratch::new("one");
    let mut wb = open(&scratch, Some(&builds().0), false);
    select(&mut wb, GROWS);
    assert_eq!(vec!["firmware 9.00"], offered(&wb));
    let said = {
        let choices = wb.compare_choices().expect("choices");
        wb.start_compare(&choices[0]).expect("compared")
    };
    assert!(
        said.starts_with("= [ps4 11.00] ⇄ [ps4 9.00]: 1 function(s)"),
        "{said}"
    );
    let c = wb.compare.as_ref().expect("a compare").clone();
    assert_eq!(
        vec![nid(GROWS)],
        c.functions.keys().cloned().collect::<Vec<_>>(),
        "{:?}",
        c.functions
    );
    assert!(
        c.functions[&nid(GROWS)]
            .iter()
            .any(|w| w == "arity floor: 4 at [ps4 11.00], 3 at [ps4 9.00]"),
        "{:?}",
        c.functions
    );
    // A layout that differs is one reached through that function's parameters.
    assert!(
        c.layouts.keys().all(|k| k.contains(&nid(GROWS))),
        "{:?}",
        c.layouts
    );
    // What the compare says of it, as a front end shows it above the listings.
    let lines = wb.compare_lines();
    assert!(
        lines[0].starts_with("= [ps4 11.00] ⇄ [ps4 9.00]"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l == "≠ arity floor: 4 at [ps4 11.00], 3 at [ps4 9.00]"),
        "{lines:?}"
    );

    // The listings side by side: exactly the lines with no partner are marked.
    let rows = wb.compare_rows().expect("both listings");
    let marked: Vec<&atlas_app::compare::Row> = rows.iter().filter(|r| r.differs).collect();
    assert!(!marked.is_empty(), "{rows:?}");
    assert!(rows
        .iter()
        .any(|r| !r.differs && r.a.is_some() && r.b.is_some()));
    for r in &rows {
        assert_eq!(r.differs, r.a.is_none() || r.b.is_none(), "{r:?}");
    }
    // The newer build writes its fourth argument: a store the older has no partner for.
    assert!(
        marked
            .iter()
            .any(|r| r.a.as_deref().is_some_and(|t| t.contains("mov")) && r.b.is_none()),
        "{rows:?}"
    );

    // A function alike in both: aligned whole, nothing marked, though its addresses may differ.
    select(&mut wb, "sceTinyPassesSecond");
    let rows = wb.compare_rows().expect("both listings");
    assert!(rows.iter().all(|r| !r.differs), "{rows:?}");
    assert!(rows.len() > 3);
    assert!(wb
        .compare_lines()
        .iter()
        .any(|l| l == "alike: no measured fact differs"));

    // Only the functions that differ, then every one again.
    wb.toggle_only_differing().expect("a compare");
    let shown: Vec<String> = wb
        .visible()
        .into_iter()
        .map(|i| wb.marks().rows[i].nid.clone())
        .collect();
    assert_eq!(vec![nid(GROWS)], shown);
    wb.toggle_only_differing().expect("a compare");
    assert!(wb.visible().len() > 1);
}

#[test]
fn two_identical_builds_list_nothing_and_mark_nothing() {
    let scratch = Scratch::new("same");
    let (_, newer) = builds();
    let mut wb = open(&scratch, Some(newer), false);
    select(&mut wb, GROWS);
    compare_first(&mut wb);
    let c = wb.compare.as_ref().expect("a compare");
    assert!(c.functions.is_empty(), "{:?}", c.functions);
    assert!(c.layouts.is_empty(), "{:?}", c.layouts);
    let rows = wb.compare_rows().expect("both listings");
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|r| !r.differs), "{rows:?}");
    assert!(wb
        .compare_lines()
        .iter()
        .any(|l| l == "alike: no measured fact differs"));
}

// --- AC2: two arms of one image ---------------------------------------------------------------------

#[test]
fn two_arms_mark_the_gates_compare_and_branch_and_show_each_arms_facts() {
    let scratch = Scratch::new("arms");
    let mut wb = open(&scratch, None, false);
    select(&mut wb, GATE);
    let offered = offered(&wb);
    assert_eq!(1, offered.len(), "{offered:?}");
    assert!(
        offered[0].starts_with("sdk below 0x05000000"),
        "{offered:?}"
    );
    compare_first(&mut wb);
    let c = wb.compare.as_ref().expect("a compare").clone();
    assert!(c.is_arms());
    let what = &c.functions[&nid(GATE)];
    assert!(what.iter().any(|w| w.starts_with("stub_calls: [659] at [ps4 11.00 · sdk from 0x05000000], [592] at [ps4 11.00 · sdk below 0x05000000]")), "{what:?}");

    // One listing; exactly the gate's compare and branch are marked.
    let rows = wb.compare_rows().expect("the listing");
    let marked: Vec<String> = rows
        .iter()
        .filter(|r| r.differs)
        .filter_map(|r| r.a.clone())
        .collect();
    assert_eq!(2, marked.len(), "{marked:?}");
    assert!(
        marked[0].contains("cmp") && marked[0].contains("0x5000000"),
        "{marked:?}"
    );
    assert!(marked[1].contains("jb"), "{marked:?}");
    assert!(rows.iter().all(|r| r.b.is_none()));
    // Each arm's facts.
    let lines = wb.compare_lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("[ps4 11.00 · sdk from 0x05000000] planted \"0x05000000\"")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("[ps4 11.00 · sdk below 0x05000000] planted \"0x04ffffff\"")),
        "{lines:?}"
    );

    // The control: a function with no gate, and one firmware, offers nothing to compare.
    wb.compare = None;
    select(&mut wb, "sceTinyPassesSecond");
    let none = wb.compare_choices().expect_err("nothing to compare");
    assert!(none.starts_with("nothing to compare"), "{none}");
}

// --- AC3: the two readings of C ---------------------------------------------------------------------

#[test]
fn the_two_readings_of_c_are_side_by_side_with_the_differing_lines_marked() {
    let scratch = Scratch::new("c");
    let mut wb = open(&scratch, Some(&builds().0), true);
    select(&mut wb, GROWS);
    compare_first(&mut wb);
    // Nothing is read until asked for.
    let unread = wb.compare_c_rows().expect_err("not read yet");
    assert!(unread.contains("is not read yet"), "{unread}");
    wb.prepare_compare_c();
    let rows = wb.compare_c_rows().expect("both readings of C");
    assert!(rows.iter().any(|r| r.differs), "{rows:?}");
    assert!(rows.iter().any(|r| !r.differs), "{rows:?}");
    for r in &rows {
        assert_eq!(r.differs, r.a.is_none() || r.b.is_none(), "{r:?}");
    }

    // The control: a function alike in both reads alike.
    select(&mut wb, "sceTinyPassesSecond");
    wb.prepare_compare_c();
    let rows = wb.compare_c_rows().expect("both readings of C");
    assert!(
        !rows.is_empty() && rows.iter().all(|r| !r.differs),
        "{rows:?}"
    );
}

#[test]
fn a_side_with_no_c_says_why() {
    let scratch = Scratch::new("noc");
    let mut wb = open(&scratch, Some(&builds().0), false);
    select(&mut wb, GROWS);
    compare_first(&mut wb);
    wb.prepare_compare_c();
    let why = wb.compare_c_rows().expect_err("no decompiler was given");
    assert!(why.contains("no C at [ps4 11.00]"), "{why}");
    assert!(why.contains("no decompiler was given"), "{why}");
}

/// For two arms the C is one: the lines holding the gate's constant are marked. The control: a
/// function with no gate marks none, since it offers no arm to compare.
#[test]
fn two_arms_mark_the_gates_constant_in_the_one_c() {
    let scratch = Scratch::new("armc");
    let mut wb = open(&scratch, None, true);
    select(&mut wb, GATE);
    compare_first(&mut wb);
    wb.prepare_compare_c();
    let rows = wb.compare_c_rows().expect("the C");
    let marked: Vec<String> = rows
        .iter()
        .filter(|r| r.differs)
        .filter_map(|r| r.a.clone())
        .collect();
    assert!(!marked.is_empty(), "{rows:?}");
    assert!(marked.iter().all(|t| t.contains("0x5000000")), "{marked:?}");
    assert!(rows.iter().all(|r| r.b.is_none()));
}
