// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-120, decision-29 §7: a compare of the version selected with another — a firmware or an SDK
//! arm — over a synthetic second firmware only: two builds of tiny.c (-DTINY_VERSIONS) that export
//! the same functions and differ in one, sceTinyGrows (3 arguments, or 4 with
//! -DTINY_VERSIONS_NEWER), and tiny's gated sceTinySdkGate. ⚠ No real second-firmware data exists
//! (ps4-abi ABI-122).
//!
//! Every behaviour is paired with its control: two identical builds list nothing and mark nothing,
//! and a function with no gate offers no arm.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_app::code::Code;
use atlas_app::compare::{self, Compare};
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const GATE: &str = "sceTinySdkGate";
const SOURCE: &str = "system/common/lib/libSceTiny.sprx";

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
    crate::support::ime::write_doc(&measured.join(LIBRARY), &doc);
    let module = cache.join(fw).join(SOURCE);
    std::fs::create_dir_all(module.parent().expect("a parent")).expect("mkdir");
    std::fs::write(module, &b.module).expect("write");
}

/// The newer build at 11.00 and `older` at 9.00, with the code panel, and Ghidra where given.
fn open(scratch: &Scratch, older: Option<&Build>, ghidra: bool) -> Workbench {
    let (_, newer) = builds();
    let cache = scratch.join("ps4/firmware");
    place(newer, "11.00", &scratch.join("measured/ps4"), &cache);
    if let Some(o) = older {
        place(
            o,
            "9.00",
            &scratch.join("measured/ps4/firmware/9.00"),
            &cache,
        );
    }
    std::fs::create_dir_all(scratch.join("names")).expect("mkdir");
    let path = NamesPath::new(scratch.join(&format!("names/{LIBRARY}.yaml"))).expect("a path");
    let session = Session::open(path, &scratch.join(&format!("measured/ps4/{LIBRARY}")))
        .expect("opens")
        .with_tools(support::tools().clone());
    let mut code = Code::open(&scratch.0, session.measured());
    if ghidra {
        let g = support::settings().decomp;
        assert!(
            g.binary.is_file(),
            "no {}: run `cargo xtask bootstrap`",
            g.binary.display()
        );
        code = code.with_ghidra(g);
    }
    Workbench::new(session).with_code(code)
}

/// What function `name` can be compared with, as offered.
fn offered(wb: &Workbench, name: &str) -> Vec<String> {
    compare::choices(&wb.session, Some(&nid(name)))
        .expect("something to compare with")
        .into_iter()
        .map(|c| c.text)
        .collect()
}

/// The compare of function `name` over the first choice offered, and what it says of itself.
fn compare_first(wb: &Workbench, name: &str) -> (Compare, String) {
    let choices =
        compare::choices(&wb.session, Some(&nid(name))).expect("something to compare with");
    let b = compare::second(&wb.session, &choices[0]);
    let c = compare::start(&wb.session, b, Some(&nid(name))).expect("compared");
    let said = c.summary();
    (c, said)
}

fn code(wb: &Workbench) -> &Code {
    wb.code.as_ref().expect("the code")
}

fn rows(wb: &Workbench, c: &Compare, name: &str) -> Vec<compare::Row> {
    compare::rows(&wb.session, code(wb), c, &nid(name)).expect("both listings")
}

fn c_rows(wb: &Workbench, c: &Compare, name: &str) -> Result<Vec<compare::Row>, String> {
    compare::c_rows(&wb.session, code(wb), c, &nid(name))
}

fn prepare_c(wb: &Workbench, c: &Compare, name: &str) {
    compare::prepare_c(&wb.session, code(wb), c, &nid(name));
}

fn lines(wb: &Workbench, c: &Compare, name: &str) -> Vec<String> {
    compare::lines(&wb.session, c, Some(&nid(name)))
}

// --- AC1: two builds differing in one function ------------------------------------------------------

#[test]
fn two_firmwares_differing_in_one_function_list_it_and_mark_exactly_its_differing_instructions() {
    let scratch = Scratch::new("one");
    let wb = open(&scratch, Some(&builds().0), false);
    assert_eq!(vec!["firmware 9.00"], offered(&wb, GROWS));
    let (mut c, said) = compare_first(&wb, GROWS);
    assert!(
        said.starts_with("= [ps4 11.00] ⇄ [ps4 9.00]: 1 function(s)"),
        "{said}"
    );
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
    let said = lines(&wb, &c, GROWS);
    assert!(
        said[0].starts_with("= [ps4 11.00] ⇄ [ps4 9.00]"),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l == "≠ arity floor: 4 at [ps4 11.00], 3 at [ps4 9.00]"),
        "{said:?}"
    );

    // The listings side by side: exactly the lines with no partner are marked.
    let all = rows(&wb, &c, GROWS);
    let marked: Vec<&compare::Row> = all.iter().filter(|r| r.differs).collect();
    assert!(!marked.is_empty(), "{all:?}");
    assert!(all
        .iter()
        .any(|r| !r.differs && r.a.is_some() && r.b.is_some()));
    for r in &all {
        assert_eq!(r.differs, r.a.is_none() || r.b.is_none(), "{r:?}");
    }
    // The newer build writes its fourth argument: a store the older has no partner for.
    assert!(
        marked
            .iter()
            .any(|r| r.a.as_deref().is_some_and(|t| t.contains("mov")) && r.b.is_none()),
        "{all:?}"
    );

    // A function alike in both: aligned whole, nothing marked, though its addresses may differ.
    let alike = rows(&wb, &c, "sceTinyPassesSecond");
    assert!(alike.iter().all(|r| !r.differs), "{alike:?}");
    assert!(alike.len() > 3);
    assert!(lines(&wb, &c, "sceTinyPassesSecond")
        .iter()
        .any(|l| l == "alike: no measured fact differs"));

    // Only the functions that differ are admitted, then every one again.
    let listed = |c: &Compare| -> Vec<String> {
        wb.marks()
            .rows
            .iter()
            .filter(|r| c.admits(&r.nid))
            .map(|r| r.nid.clone())
            .collect()
    };
    c.only_differing = true;
    assert_eq!(vec![nid(GROWS)], listed(&c));
    c.only_differing = false;
    assert!(listed(&c).len() > 1);
}

#[test]
fn two_identical_builds_list_nothing_and_mark_nothing() {
    let scratch = Scratch::new("same");
    let (_, newer) = builds();
    let wb = open(&scratch, Some(newer), false);
    let (c, _) = compare_first(&wb, GROWS);
    assert!(c.functions.is_empty(), "{:?}", c.functions);
    assert!(c.layouts.is_empty(), "{:?}", c.layouts);
    let all = rows(&wb, &c, GROWS);
    assert!(!all.is_empty());
    assert!(all.iter().all(|r| !r.differs), "{all:?}");
    assert!(lines(&wb, &c, GROWS)
        .iter()
        .any(|l| l == "alike: no measured fact differs"));
}

// --- AC2: two arms of one image ---------------------------------------------------------------------

#[test]
fn two_arms_mark_the_gates_compare_and_branch_and_show_each_arms_facts() {
    let scratch = Scratch::new("arms");
    let wb = open(&scratch, None, false);
    let offered = offered(&wb, GATE);
    assert_eq!(1, offered.len(), "{offered:?}");
    assert!(
        offered[0].starts_with("sdk below 0x05000000"),
        "{offered:?}"
    );
    let (c, _) = compare_first(&wb, GATE);
    assert!(c.is_arms());
    let what = &c.functions[&nid(GATE)];
    assert!(what.iter().any(|w| w.starts_with("stub_calls: [659] at [ps4 11.00 · sdk from 0x05000000], [592] at [ps4 11.00 · sdk below 0x05000000]")), "{what:?}");

    // One listing; exactly the gate's compare and branch are marked.
    let all = rows(&wb, &c, GATE);
    let marked: Vec<String> = all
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
    assert!(all.iter().all(|r| r.b.is_none()));
    // Each arm's facts.
    let said = lines(&wb, &c, GATE);
    assert!(
        said.iter()
            .any(|l| l.starts_with("[ps4 11.00 · sdk from 0x05000000] planted \"0x05000000\"")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l.starts_with("[ps4 11.00 · sdk below 0x05000000] planted \"0x04ffffff\"")),
        "{said:?}"
    );

    // The control: a function with no gate, and one firmware, offers nothing to compare.
    let none = compare::choices(&wb.session, Some(&nid("sceTinyPassesSecond")))
        .expect_err("nothing to compare");
    assert!(none.starts_with("nothing to compare"), "{none}");
}

// --- AC3: the two readings of C ---------------------------------------------------------------------

#[test]
fn the_two_readings_of_c_are_side_by_side_with_the_differing_lines_marked() {
    let scratch = Scratch::new("c");
    let wb = open(&scratch, Some(&builds().0), true);
    let (c, _) = compare_first(&wb, GROWS);
    // Nothing is read until asked for.
    let unread = c_rows(&wb, &c, GROWS).expect_err("not read yet");
    assert!(unread.contains("is not read yet"), "{unread}");
    prepare_c(&wb, &c, GROWS);
    let all = c_rows(&wb, &c, GROWS).expect("both readings of C");
    assert!(all.iter().any(|r| r.differs), "{all:?}");
    assert!(all.iter().any(|r| !r.differs), "{all:?}");
    for r in &all {
        assert_eq!(r.differs, r.a.is_none() || r.b.is_none(), "{r:?}");
    }

    // The control: a function alike in both reads alike.
    prepare_c(&wb, &c, "sceTinyPassesSecond");
    let alike = c_rows(&wb, &c, "sceTinyPassesSecond").expect("both readings of C");
    assert!(
        !alike.is_empty() && alike.iter().all(|r| !r.differs),
        "{alike:?}"
    );
}

#[test]
fn a_side_with_no_c_says_why() {
    let scratch = Scratch::new("noc");
    let wb = open(&scratch, Some(&builds().0), false);
    let (c, _) = compare_first(&wb, GROWS);
    prepare_c(&wb, &c, GROWS);
    let why = c_rows(&wb, &c, GROWS).expect_err("no decompiler was given");
    assert!(why.contains("no C at [ps4 11.00]"), "{why}");
    assert!(why.contains("no decompiler was given"), "{why}");
}

/// For two arms the C is one: the lines holding the gate's constant are marked. The control: a
/// function with no gate marks none, since it offers no arm to compare.
#[test]
fn two_arms_mark_the_gates_constant_in_the_one_c() {
    let scratch = Scratch::new("armc");
    let wb = open(&scratch, None, true);
    let (c, _) = compare_first(&wb, GATE);
    prepare_c(&wb, &c, GATE);
    let all = c_rows(&wb, &c, GATE).expect("the C");
    let marked: Vec<String> = all
        .iter()
        .filter(|r| r.differs)
        .filter_map(|r| r.a.clone())
        .collect();
    assert!(!marked.is_empty(), "{all:?}");
    assert!(marked.iter().all(|t| t.contains("0x5000000")), "{marked:?}");
    assert!(all.iter().all(|r| r.b.is_none()));
}

// --- ATL-55.11, board `Firmware`: the comparison atlas-api answers -------------------------------

/// An invented NID, of a NID's shape: no console exports it.
const ONLY: &str = "AAAAAAAAAAA";

/// The older build with one function taken away and one export only it has.
fn older_changed() -> Build {
    let (older, _) = builds();
    let mut doc = older.doc.clone();
    let functions = doc["functions"].as_object_mut().expect("its functions");
    functions.remove(&nid("sceTinyPassesSecond"));
    let grows = functions[&nid(GROWS)].clone();
    functions.insert(ONLY.into(), grows);
    Build {
        module: older.module.clone(),
        doc,
    }
}

#[test]
fn the_firmware_comparison_says_same_differs_absent_and_only_by_the_measured_facts() {
    use atlas_api::Compared;
    let scratch = Scratch::new("api");
    let wb = open(&scratch, Some(&older_changed()), false);
    let c = compare::firmware_comparison(&wb, "9.00").expect("compared");
    assert_eq!((c.firmware.as_str(), c.other.as_str()), ("11.00", "9.00"));
    let of = |n: &str| {
        c.functions
            .iter()
            .find(|f| f.function.function == n)
            .unwrap_or_else(|| panic!("no {n} in {:?}", c.functions))
    };
    let grows = of(&nid(GROWS));
    assert_eq!(grows.compared, Compared::Differs);
    assert!(
        grows.facts.iter().any(|f| f.fact == "arity floor"
            && f.here.as_deref() == Some("4")
            && f.there.as_deref() == Some("3")),
        "{:?}",
        grows.facts
    );
    assert_eq!(of(&nid("sceTinyPassesSecond")).compared, Compared::Absent);
    let only = of(ONLY);
    assert_eq!(only.compared, Compared::Only);
    // The project's functions first, those only at the other after.
    assert_eq!(c.functions.last().map(|f| f.compared), Some(Compared::Only));
    // The control: a function measured alike is the same, with no fact listed.
    let same: Vec<_> = c
        .functions
        .iter()
        .filter(|f| f.compared == Compared::Same)
        .collect();
    assert!(!same.is_empty(), "{:?}", c.functions);
    assert!(same.iter().all(|f| f.facts.is_empty()));
    assert!(c
        .functions
        .iter()
        .filter(|f| f.compared != Compared::Differs)
        .all(|f| f.facts.is_empty()));
}

#[test]
fn a_firmware_not_measured_or_the_project_s_own_is_refused() {
    let scratch = Scratch::new("apino");
    let wb = open(&scratch, None, false);
    let why = compare::firmware_comparison(&wb, "9.00").expect_err("one firmware measured");
    assert!(why.contains("measured at 11.00 only"), "{why}");
    let own = compare::firmware_comparison(&wb, "11.00").expect_err("its own firmware");
    assert!(own.contains("the project's firmware"), "{own}");
    let code = compare::code_comparison(&wb, &nid(GROWS), "9.00").expect_err("not measured");
    assert!(code.contains("measured at 11.00 only"), "{code}");
    // The control: with 9.00 measured both answer.
    let scratch = Scratch::new("apiyes");
    let wb = open(&scratch, Some(&builds().0), false);
    assert!(compare::firmware_comparison(&wb, "9.00").is_ok());
}

#[test]
fn the_code_comparison_aligns_the_two_cs_and_refuses_a_function_one_side_lacks() {
    let scratch = Scratch::new("apic");
    let wb = open(&scratch, Some(&older_changed()), true);
    let c = compare::code_comparison(&wb, &nid(GROWS), "9.00").expect("both Cs");
    use atlas_api::{Atlas, FunctionId};
    let mut inputs = atlas_app::launch::Inputs::new(&scratch.0, &scratch.0, support::settings());
    inputs.pinned_pages = false;
    let app = atlas_app::api::App::open(inputs, None, LIBRARY, "synthetic").unwrap();
    let base = FunctionId::base(LIBRARY, nid(GROWS));
    let answer = app.code_comparison(app.revision(), &base, "9.00").unwrap();
    assert_eq!(answer, c);
    let fake = atlas_fake::Fake::new(atlas_fake::Recording {
        code_comparisons: vec![((base.clone(), "9.00".into()), Ok(answer))],
        ..Default::default()
    });
    let alternate = FunctionId::in_image(LIBRARY, nid(GROWS), "alternate-synthetic.sprx");
    for api in [&app as &dyn Atlas, &fake] {
        // Control: dropping only the image reads the two measured firmware images.
        assert!(api.code_comparison(api.revision(), &base, "9.00").is_ok());
        let why = api
            .code_comparison(api.revision(), &alternate, "9.00")
            .unwrap_err();
        assert!(why
            .to_string()
            .contains("alternate image not yet supported"));
    }
    assert!(c.lines.iter().any(|l| l.differs), "{:?}", c.lines);
    assert!(c.lines.iter().any(|l| !l.differs), "{:?}", c.lines);
    for l in &c.lines {
        assert_eq!(l.differs, l.here.is_none() || l.there.is_none(), "{l:?}");
    }
    // The control: a function not exported at 9.00 has nothing to align.
    let why = compare::code_comparison(&wb, &nid("sceTinyPassesSecond"), "9.00")
        .expect_err("absent at 9.00");
    assert!(why.contains("not exported at 9.00"), "{why}");
}
