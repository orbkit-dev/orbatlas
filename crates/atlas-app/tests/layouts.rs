// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-68, doc-5 §7: a measured layout — the byte grid, a split offered only where `check` would
//! accept the field it makes, a type only from an access under the field, FreeBSD's layout only
//! where every access agrees, the list, the definition and the block, an access followed into its
//! code, every bound key, every status by its mark, and a console's numbers beside the image's.
//! Each check has its control; every test works on a project of its own, its measurements written
//! for the tests (support::ime, decision-22).

mod support;

use std::path::{Path, PathBuf};

use atlas_app::layouts::{self, Go, LayoutView, Tone};
use atlas_app::workbench::{On, Target, Workbench};
use atlas_app::{NamesPath, Part, Session, Sourced};
use atlas_shared::nid;
use serde_json::{json, Value};

/// SceImeParam: 96 bytes, three 32-byte clears and one 4-byte value store at 0.
const PARAM: &str = "libSceIme:WmYDzdC4EHI:arg0";
/// sceKernelGetSocPowerConsumption's first argument: 24 bytes, six 4-byte stores, three of zero.
const SOC: &str = "libkernel:CA5jcDb2vYI:arg0";
/// sceKernelNanosleep's rmtp: one 16-byte clear, struct timespec (ps4-abi ABI-69).
const RMTP: &str = "libkernel:QvsZxomvUHs:arg1";

/// A scratch directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-layouts-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// libSceIme with the synthetic names document, which binds SceImeParam.
fn ime(dir: &Path) -> Session {
    support::ime::project(dir);
    let path = NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path");
    Session::open(path, &dir.join("measured/ps4/libSceIme"))
        .expect("opens")
        .with_tools(support::tools().clone())
}

/// libSceIme with SceImeParam bound again from scratch: one run of filler over its 96 bytes.
fn ime_filler(dir: &Path) -> Session {
    let mut s = ime(dir);
    let mut doc = s.names().clone();
    doc["structures"] = json!([]);
    std::fs::write(
        dir.join("names/libSceIme.yaml"),
        atlas_choices::names::write(&doc, ""),
    )
    .expect("write");
    s = Session::open(
        NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path"),
        &dir.join("measured/ps4/libSceIme"),
    )
    .expect("opens")
    .with_tools(support::tools().clone());
    s.name_structure(PARAM, "SceImeParam").expect("named");
    s.type_source(
        PARAM,
        Sourced::Structure,
        &["structure"],
        "reading libSceIme.sprx 0x5a7",
    )
    .expect("sourced");
    s
}

/// A libkernel WRITTEN FOR THE TESTS (decision-22), as the measuring code writes its records, every
/// address invented: sceKernelGetSocPowerConsumption's first argument written for 24 bytes, six
/// 4-byte stores of which those at 4 and 16 are values and the rest zero; and sceKernelNanosleep, a
/// thin wrapper over syscall 240, whose rmtp is one 16-byte clear, as struct timespec is laid out.
fn kernel_measured() -> Value {
    let soc = nid("sceKernelGetSocPowerConsumption");
    let nanosleep = nid("sceKernelNanosleep");
    let fact = |v: u64| {
        json!({"value": v, "source": "the callee itself (written for the tests)",
               "assumes": "the run followed one path", "method": "written for the tests",
               "task": "ABI-1"})
    };
    let access = |offset: u64, width: u64, zero: bool, at: &str| {
        json!({"offset": offset, "width": width, "access": "write", "zero": zero,
               "evidence": "observed", "at": at, "method": "written for the tests",
               "task": "ABI-1"})
    };
    let extent = |bytes: u64| {
        json!({"bytes": bytes, "method": "write extent of the accesses above (written for the tests)",
               "assumes": "the object begins at the pointer the function was given",
               "task": "ABI-1"})
    };
    let stores: Vec<Value> = [
        (0, true, "0x228b0"),
        (4, false, "0x228c3"),
        (8, true, "0x228b4"),
        (12, true, "0x228b8"),
        (16, false, "0x228d0"),
        (20, true, "0x228bc"),
    ]
    .into_iter()
    .map(|(o, z, at)| access(o, 4, z, at))
    .collect();
    json!({"schema": "orbatlas/1", "library": "libkernel", "module": "libkernel",
        "image": {"firmware": "11.00", "name": "libkernel.sprx", "sha256": "3a".repeat(32),
                  "source_path": "/system/common/lib/libkernel.sprx"},
        "functions": {
            soc.clone(): {"nid": soc, "library": "libkernel", "address": "0x22890",
                "arity": {"floor": fact(1)},
                "classes": [{"position": 0, "class": "pointer", "method": "written for the tests",
                             "task": "ABI-1"}],
                "not_established": {}},
            nanosleep.clone(): {"nid": nanosleep, "library": "libkernel", "address": "0x14ba0",
                "arity": {"floor": fact(2)},
                "classes": [{"position": 1, "class": "pointer", "method": "written for the tests",
                             "task": "ABI-1"}],
                "wrapper": {"value": true, "syscall": 240, "method": "written for the tests",
                            "task": "ABI-5"},
                "not_established": {}}},
        "structures": {
            SOC: {"from": {"function_nid": soc, "arg": 0}, "write_extent": extent(24),
                  "accesses": stores, "holes": []},
            RMTP: {"from": {"function_nid": nanosleep, "arg": 1}, "write_extent": extent(16),
                   "accesses": [access(0, 16, true, "0x14bb9")], "holes": []}}})
}

/// The libkernel written for the tests, with ps4libdoc's names of its two functions, the pinned
/// trees' pages, syscalls and headers, and LLVM.
fn kernel(dir: &Path) -> Session {
    let ps4libdoc = support::ime::ps4libdoc(
        dir,
        &["sceKernelGetSocPowerConsumption", "sceKernelNanosleep"],
    );
    let path = NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path");
    let trees = support::settings().trees;
    let mut session = Session::from_parts(path, kernel_measured(), None)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_external(&ps4libdoc)
        .expect("external/ps4libdoc reads");
    let first = trees[0].checkout().expect("HOME");
    session = session
        .with_syscalls(&first.join("sys/kern/syscalls.master"), trees[0].short())
        .expect("cargo xtask bootstrap fetched the tree");
    for tree in &trees {
        session = session
            .with_freebsd(tree.checkout().expect("HOME"), &tree.label())
            .expect("the tree's pages");
    }
    session.with_freebsd_headers(trees, support::settings().bin)
}

/// A libkernel of one function and the layouts given, with an empty names document: a planted
/// measurement, for a control.
fn planted(dir: &Path, structures: Value) -> Session {
    let fns = json!({nid("sceKernelGetSocPowerConsumption"): {
        "nid": nid("sceKernelGetSocPowerConsumption"), "library": "libkernel", "address": "0x10",
        "not_established": {}}});
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel", "functions": fns,
                          "structures": structures});
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        None,
    )
    .expect("opens")
    .with_tools(support::tools().clone())
}

/// Refused where `key` is no layout the session lists.
fn listed(wb: &Workbench, key: &str) {
    assert!(
        wb.session.structures().iter().any(|r| r.key == key),
        "{key} is measured"
    );
}

/// The grid of layout `key` as text.
fn grid(wb: &Workbench, key: &str) -> Vec<String> {
    let m = wb.layout_model(key).expect("a layout");
    layouts::grid_text(&m, &wb.layout_grid(key))
}

/// The grid's row at `offset`, one string per lane and FreeBSD's line under it: the 48 columns of
/// its 16 cells, each cell a separator and two characters.
fn map_row(wb: &Workbench, key: &str, offset: u64) -> Vec<String> {
    let lines = grid(wb, key);
    let label = format!("+{offset:04x} ");
    let y = lines
        .iter()
        .position(|l| l.starts_with(&label))
        .unwrap_or_else(|| panic!("no row {label:?}: {lines:#?}"));
    let cells = |l: &str| l.chars().skip(6).take(48).collect::<String>();
    let mut out = vec![cells(&lines[y])];
    for l in &lines[y + 1..] {
        if !l.starts_with("      ") && !l.starts_with("  F   ") {
            break;
        }
        out.push(cells(l));
    }
    out
}

/// The symbol of each cell of a lane: its second column.
fn symbols(lane: &str) -> String {
    lane.chars().skip(1).step_by(3).collect()
}

/// The findings of layout `key`, as text.
fn findings(wb: &Workbench, key: &str) -> Vec<String> {
    wb.layout_findings(key)
        .into_iter()
        .map(|i| i.text)
        .collect()
}

/// The suggestions for field `i`, as `<rank> <type>  (<why>)`.
fn types(wb: &Workbench, key: &str, i: usize) -> Vec<String> {
    let m = wb.layout_model(key).expect("a layout");
    layouts::all_type_suggestions(&wb.session, &m, i)
        .into_iter()
        .map(|t| format!("{} {}  ({})", t.rank, t.ty, t.why))
        .collect()
}

// --- AC1: the byte grid ---------------------------------------------------------------------------

/// SceImeParam: three 32-byte clears as bands — six rows of ▒, one run of it a row, broken only by
/// the field boundary at 4 — and the value store at 0 in its own lane under them. The control: the
/// same record with the store at 32 not of zero is W there, never a band.
#[test]
fn the_grid_has_sce_ime_param_as_bands_and_one_value_store() {
    let dir = Scratch::new("param");
    let wb = Workbench::new(ime(&dir.0));
    listed(&wb, PARAM);
    let first = map_row(&wb, PARAM, 0);
    assert_eq!(2, first.len(), "a band, then the value store: {first:?}");
    // One band: every column ▒ after the first separator, but the field boundary at byte 4.
    let band: String = first[0].chars().skip(1).collect();
    assert_eq!(47, band.chars().count(), "{band:?}");
    assert_eq!(1, band.matches('│').count(), "{band:?}");
    assert!(band.chars().all(|c| c == '▒' || c == '│'), "{band:?}");
    assert_eq!(first[0].chars().nth(12), Some('│'), "a field begins at 4");
    assert_eq!("WWWW", symbols(&first[1]).trim_end());
    for row in 1..6 {
        let lanes = map_row(&wb, PARAM, row * 16);
        assert_eq!(1, lanes.len(), "row {row}: {lanes:?}");
        assert_eq!("▒".repeat(16), symbols(&lanes[0]), "row {row}");
    }
    assert!(
        !grid(&wb, PARAM).iter().any(|l| l.starts_with("+0060 ")),
        "96 bytes, six rows"
    );
    // The grid as data: the clears first, each a clear.
    let rows = wb.layout_grid(PARAM);
    let m = wb.layout_model(PARAM).expect("a layout");
    assert!(rows[0].lanes[0]
        .iter()
        .all(|c| c.access.is_some_and(|a| m.accesses[a].clear)));

    let mut measured: Value = support::ime::measured();
    for a in measured["structures"][PARAM]["accesses"]
        .as_array_mut()
        .expect("accesses")
    {
        if a["offset"] == 32 {
            a["zero"] = json!(false);
        }
    }
    let text_names = std::fs::read_to_string(dir.0.join("names/libSceIme.yaml")).expect("read");
    let control = Session::from_parts(
        NamesPath::new(dir.0.join("names/libSceIme.yaml")).expect("a names path"),
        measured,
        Some(&text_names),
    )
    .expect("opens")
    .with_tools(support::tools().clone());
    let wb = Workbench::new(control);
    listed(&wb, PARAM);
    assert_eq!("W".repeat(16), symbols(&map_row(&wb, PARAM, 32)[0]));
    assert_eq!("▒".repeat(16), symbols(&map_row(&wb, PARAM, 64)[0]));
}

/// sceKernelGetSocPowerConsumption's arg0 in the libkernel written for the tests:
/// 0 0 0 0 W W W W 0 … over 24
/// bytes, in one lane, the rest of the second row blank. The control: the same layout with the
/// store at 4 taken out has those four bytes untouched, `·`.
#[test]
fn the_grid_has_soc_power_writes_and_zero_writes() {
    let dir = Scratch::new("soc");
    let session = kernel(&dir.0);
    let record = session.measured()["structures"][SOC].clone();
    let wb = Workbench::new(session);
    listed(&wb, SOC);
    let first = map_row(&wb, SOC, 0);
    assert_eq!(
        1,
        first.len(),
        "disjoint accesses share one lane: {first:?}"
    );
    assert_eq!("0000WWWW00000000", symbols(&first[0]));
    let second = map_row(&wb, SOC, 16);
    assert_eq!("WWWW0000        ", symbols(&second[0]));
    let context = layouts::definition_context(&wb.session, SOC).join(" · ");
    assert!(
        context.contains("sceKernelGetSocPowerConsumption"),
        "{context}"
    );
    assert!(context.contains("24 B · write extent"), "{context}");

    let mut record = record;
    record["accesses"]
        .as_array_mut()
        .expect("accesses")
        .retain(|a| a["offset"] != 4);
    let wb = Workbench::new(planted(&Scratch::new("soc-hole").0, json!({SOC: record})));
    listed(&wb, SOC);
    assert_eq!("0000····00000000", symbols(&map_row(&wb, SOC, 0)[0]));
}

// --- AC2: a split only where check would accept the field -------------------------------------------

/// SceImeParam as one run of filler: a split is offered at 4, where the value store ends, and
/// splits there; at 32, where only a clear begins, it is offered nowhere, and splitting there
/// changes nothing. The rule is `check`'s: a named field planted at 32 is refused as
/// field-not-at-an-access-start.
#[test]
fn a_split_is_offered_at_an_access_and_never_at_a_clear() {
    let dir = Scratch::new("split");
    let mut wb = Workbench::new(ime_filler(&dir.0));
    listed(&wb, PARAM);
    let m = wb.layout_model(PARAM).expect("a layout");
    let offered: Vec<u64> = (0..96)
        .filter(|b| layouts::split_check(&m, *b).is_ok())
        .collect();
    assert_eq!(vec![4], offered, "only where the value store ends");

    // The control: at 32 the cursor says why not, and the split does nothing.
    let (field, split) = layouts::cursor(&m, 32);
    assert_eq!("in unmeasured0 (uint8_t[96])", field);
    assert_eq!(
        Err("no split at +0x20: only the 32-byte clear at +32 (0x5a2) reaches it".to_string()),
        split
    );
    let before = wb.session.names().clone();
    let refused = wb.split(PARAM, 32).expect_err("a clear");
    assert_eq!(before, *wb.session.names());
    assert!(
        refused.contains("a clear is the evidence of an extent"),
        "{refused}"
    );
    // And check refuses a named field there, for the same reason.
    let mut s = ime_filler(&Scratch::new("split-check").0);
    s.replace_fields(
        PARAM,
        vec![
            json!({"offset": 0, "name": "unmeasured0", "type": "uint8_t[32]",
                   "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": "a test"}]}),
            json!({"offset": 32, "name": "x", "type": "uint32_t",
                   "sources": [{"for": ["name", "type"], "kind": "reading",
                                "image": "libSceIme.sprx", "at": "0x5a2"}]}),
            json!({"offset": 36, "name": "unmeasured36", "type": "uint8_t[60]",
                   "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": "a test"}]}),
        ],
    )
    .expect("planted");
    assert!(s
        .faults()
        .iter()
        .any(|f| f.code == "field-not-at-an-access-start" && f.at.contains("fields[1]")));

    // At 4 it is offered, and the split makes two runs of filler that check accepts.
    assert_eq!(
        ("in unmeasured0 (uint8_t[96])".to_string(), Ok(())),
        layouts::cursor(&m, 4)
    );
    let said = wb.split(PARAM, 4).expect("splits");
    let m = wb.layout_model(PARAM).expect("a layout");
    let spans: Vec<(u64, u64)> = m.fields.iter().filter_map(layouts::span).collect();
    assert_eq!(vec![(0, 4), (4, 96)], spans, "{said}");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    // The boundary is in the grid.
    assert_eq!(Some('│'), map_row(&wb, PARAM, 0)[0].chars().nth(12));
}

/// On sceKernelGetSocPowerConsumption's layout every split offered is at an access start, and a
/// field typed there from its access is accepted by check. The control: taken where no access
/// begins — a type typed by hand at a split made by merging — check refuses.
#[test]
fn every_split_offered_makes_a_field_check_accepts() {
    let dir = Scratch::new("soc-split");
    let record: Value = {
        let s = kernel(&Scratch::new("soc-read").0);
        s.measured()["structures"][SOC].clone()
    };
    let mut s = planted(&dir.0, json!({SOC: record}));
    s.name_function(
        &nid("sceKernelGetSocPowerConsumption"),
        "sceKernelGetSocPowerConsumption",
    )
    .expect("named");
    s.name_structure(SOC, "SocPower").expect("named");
    s.type_source(
        SOC,
        Sourced::Structure,
        &["structure"],
        "reading libkernel.sprx 0x228c3",
    )
    .expect("sourced");
    let mut wb = Workbench::new(s);
    listed(&wb, SOC);
    let m = wb.layout_model(SOC).expect("a layout");
    let offered: Vec<u64> = (0..24)
        .filter(|b| layouts::split_check(&m, *b).is_ok())
        .collect();
    assert_eq!(vec![4, 8, 12, 16, 20], offered);
    // Split at each, from the end, then type every field from its access, signed where chosen.
    for at in offered.iter().rev() {
        wb.split(SOC, *at).expect("splits");
    }
    let m = wb.layout_model(SOC).expect("a layout");
    assert_eq!(6, m.fields.len());
    for i in 0..6 {
        let offered = types(&wb, SOC, i).join("\n");
        assert!(offered.contains("1 uint32_t  (4-byte "), "{offered}");
        assert!(offered.contains("2 int32_t  (4-byte "), "{offered}");
        wb.take_type(SOC, i, if i == 1 { 2 } else { 1 })
            .expect("typed");
    }
    let m = wb.layout_model(SOC).expect("a layout");
    let typed: Vec<&str> = m.fields.iter().filter_map(|f| f["type"].as_str()).collect();
    assert_eq!(
        vec!["uint32_t", "int32_t", "uint32_t", "uint32_t", "uint32_t", "uint32_t"],
        typed
    );
    assert_eq!("field4", m.fields[1]["name"]);
    assert!(
        m.fields[1]["sources"][1]["fact"]
            .as_str()
            .is_some_and(|f| f.contains("0x228c3") && f.contains("signedness")),
        "{:?}",
        m.fields[1]
    );
    let faults: Vec<_> = wb
        .session
        .faults()
        .into_iter()
        .filter(|f| f.at.starts_with("structures."))
        .collect();
    assert!(faults.is_empty(), "{faults:?}");

    // The control: merge fields 1 and 2 into 8 bytes of filler, then type them by hand as two
    // halves at 4 and 6 — 6 is no access start, and check says so.
    let said = wb.merge(SOC, 1).expect("merges");
    let m = wb.layout_model(SOC).expect("a layout");
    assert_eq!("uint8_t[8]", m.fields[1]["type"], "{said}");
    assert_eq!(
        None,
        layouts::type_suggestions(&m, 1)
            .into_iter()
            .find(|s| s.width == 8)
    );
    let mut fields = m.fields.clone();
    fields.splice(
        1..2,
        [
            json!({"offset": 4, "name": "a", "type": "uint16_t",
                   "sources": [{"for": ["name", "type"], "kind": "reading",
                                "image": "libkernel.sprx", "at": "0x228c3"}]}),
            json!({"offset": 6, "name": "b", "type": "uint16_t[3]",
                   "sources": [{"for": ["name", "type"], "kind": "reading",
                                "image": "libkernel.sprx", "at": "0x228c3"}]}),
        ],
    );
    wb.session.replace_fields(SOC, fields).expect("replaced");
    assert!(wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "field-not-at-an-access-start"));
}

/// A type is suggested only where an access begins at the field. The control: the filler over
/// SceImeParam's clears has no suggestion, and taking one there changes nothing.
#[test]
fn a_type_is_suggested_only_from_an_access_under_the_field() {
    let dir = Scratch::new("types");
    let mut wb = Workbench::new(ime_filler(&dir.0));
    listed(&wb, PARAM);
    let offered = types(&wb, PARAM, 0);
    assert!(
        offered.contains(&"1 uint32_t  (4-byte write at +0, 0x5a7)".to_string()),
        "{offered:?}"
    );
    assert!(offered.contains(&"2 int32_t  (4-byte write at +0, 0x5a7)".to_string()));
    wb.take_type(PARAM, 0, 1).expect("typed");
    let m = wb.layout_model(PARAM).expect("a layout");
    let spans: Vec<(u64, u64)> = m.fields.iter().filter_map(layouts::span).collect();
    assert_eq!(vec![(0, 4), (4, 96)], spans);
    assert_eq!("field0", m.fields[0]["name"]);
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());

    // The control: the filler at 4 — only clears reach it.
    assert!(types(&wb, PARAM, 1).is_empty());
    let before = wb.session.names().clone();
    let refused = wb.take_type(PARAM, 1, 1).expect_err("no suggestion");
    assert_eq!(before, *wb.session.names());
    assert!(refused.contains("no type suggestion 1"), "{refused}");
}

// --- AC3: FreeBSD's layout, only where every access agrees ---------------------------------------

/// sceKernelNanosleep's rmtp in the libkernel written for the tests: struct timespec is proposed, under the grid, and
/// taken once the structure is named, with `freebsd` sources at the header's lines, which check
/// accepts. The control, [`no_freebsd_layout_where_an_access_disagrees`].
#[test]
fn freebsd_timespec_is_proposed_for_rmtp_and_taken_with_freebsd_sources() {
    let dir = Scratch::new("rmtp");
    let mut wb = Workbench::new(kernel(&dir.0));
    listed(&wb, RMTP);
    let found = findings(&wb, RMTP);
    assert!(
        found
            .iter()
            .any(|l| l.contains("FreeBSD proposes struct timespec")),
        "{found:?}"
    );
    let lane: String = map_row(&wb, RMTP, 0)
        .into_iter()
        .find(|l| l.contains('┊'))
        .unwrap_or_default();
    assert!(
        lane.contains("┊tv_sec") && lane.contains("┊tv_nsec"),
        "{lane}"
    );
    // The name, then its source, as a person commits them.
    let named = wb
        .commit(On::Layout(RMTP), Target::StructureName, "SceKernelTimespec")
        .expect("named");
    let (then, prefill) = named.then.expect("a source is asked for");
    assert_eq!("", prefill);
    let done = wb
        .commit(On::Layout(RMTP), then, "reading libkernel.sprx 0x14bb9")
        .expect("sourced");
    assert_eq!(None, done.then, "{}", done.message);
    let said = wb.take_freebsd(RMTP).expect("taken");
    assert!(
        said.contains("taken from FreeBSD: struct timespec"),
        "{said}"
    );
    let m = wb.layout_model(RMTP).expect("a layout");
    let names: Vec<&str> = m.fields.iter().filter_map(|f| f["name"].as_str()).collect();
    assert_eq!(vec!["tv_sec", "tv_nsec"], names);
    for f in &m.fields {
        let s = &f["sources"][0];
        assert_eq!("freebsd", s["kind"]);
        assert!(
            atlas_choices::names::is_freebsd_header_source(s),
            "{s}: a header's line"
        );
    }
    let faults: Vec<_> = wb
        .session
        .faults()
        .into_iter()
        .filter(|f| f.at.starts_with("structures.SceKernelTimespec"))
        .collect();
    assert!(faults.is_empty(), "{faults:?}");
    let rows = layouts::field_rows(&wb.session, &wb.marks().faults, &m);
    assert_eq!("int64_t", rows[0].ty);
    assert!(matches!(rows[0].type_status, '◐' | '●'), "{rows:?}");
    assert_eq!("tv_nsec", rows[1].name);
}

/// The control: the same rmtp measured with one 16-byte store of something else, which straddles
/// tv_sec's end: nothing is proposed, nothing is under the grid, and taking FreeBSD's writes nothing.
#[test]
fn no_freebsd_layout_where_an_access_disagrees() {
    let dir = Scratch::new("rmtp-stored");
    let nanosleep = nid("sceKernelNanosleep");
    let wrapper = json!({"nid": nanosleep, "library": "libkernel", "address": "0x10",
        "arity": {"floor": {"value": 2, "source": "a test", "assumes": "a test",
                            "method": "a test", "task": "ABI-1"}},
        "wrapper": {"value": true, "syscall": 240}, "not_established": {}});
    let stored = json!({"from": {"function_nid": nanosleep, "arg": 1},
        "write_extent": {"bytes": 16, "method": "a test", "assumes": "a test", "task": "ABI-1"},
        "accesses": [{"offset": 0, "width": 16, "access": "write", "zero": false,
                      "evidence": "a test", "at": "0x10"}]});
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "functions": {nanosleep.clone(): wrapper}, "structures": {RMTP: stored}});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelNanosleep\"\n",
        atlas_choices::names::SCHEMA
    );
    let trees = support::settings().trees;
    let master = trees[0]
        .checkout()
        .expect("HOME")
        .join("sys/kern/syscalls.master");
    let mut s = Session::from_parts(
        NamesPath::new(dir.0.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_syscalls(&master, trees[0].short())
    .expect("the pinned tree")
    .with_freebsd_headers(trees, support::settings().bin);
    s.name_structure(RMTP, "SceKernelTimespec").expect("named");
    let mut wb = Workbench::new(s);
    listed(&wb, RMTP);
    let found = findings(&wb, RMTP);
    assert!(
        found.iter().any(|l| l.contains("FreeBSD proposes nothing")),
        "{found:?}"
    );
    assert!(found.iter().any(|l| l.contains("straddles")), "{found:?}");
    assert!(!grid(&wb, RMTP).iter().any(|l| l.contains('┊')));
    let before = wb.session.names().clone();
    let refused = wb.take_freebsd(RMTP).expect_err("disagrees");
    assert_eq!(before, *wb.session.names());
    assert!(refused.contains("straddles the end of tv_sec"), "{refused}");
}

// --- the list, the definition, the block, the findings ----------------------------------------------

/// The list: `✓` bound, `·` unbound, `▫` no extent; a search admits by a function's name; the
/// views all, with extent, bound, unbound (the list shown and its filters are the front end's,
/// decision-10; what each admits is computed here). The control: every view and search admits a
/// row the others hide, and an empty search admits every row.
#[test]
fn the_list_marks_searches_and_narrows_the_layouts() {
    let dir = Scratch::new("list");
    let wb = Workbench::new(ime(&dir.0));
    listed(&wb, PARAM);
    let layouts = wb.layouts();
    let total = support::ime::LAYOUTS;
    assert_eq!(total, layouts.rows.len());
    let row = |key: &str| {
        layouts
            .rows
            .iter()
            .find(|r| r.key == key)
            .cloned()
            .expect("listed")
    };
    let param = row(PARAM);
    assert_eq!(
        ('✓', Some("SceImeParam")),
        (param.mark(), param.name.as_deref())
    );
    let panel = row(&format!("libSceIme:{}:arg1", nid("sceImeGetPanelSize")));
    assert_eq!(('·', Some(4)), (panel.mark(), panel.extent));
    assert_eq!("sceImeGetPanelSize", panel.function);
    let open = row(&format!("libSceIme:{}:arg0", nid("sceImeOpen")));
    assert_eq!(('▫', None), (open.mark(), open.extent));
    let admitted = |view: LayoutView, search: &str| -> Vec<String> {
        layouts
            .rows
            .iter()
            .filter(|r| view.admits(r) && (search.is_empty() || r.matches(search)))
            .map(|r| r.key.clone())
            .collect()
    };
    let count = |view: LayoutView| admitted(view, "").len();
    assert_eq!(LayoutView::WithExtent, LayoutView::All.next());
    let extent = count(LayoutView::WithExtent);
    assert_eq!(1, count(LayoutView::Bound), "bound: SceImeParam");
    assert_eq!(total - 1, count(LayoutView::Unbound), "unbound");
    assert_eq!(total, count(LayoutView::All));
    assert!(extent > 1 && extent < total, "{extent}");
    let panelsize = admitted(LayoutView::All, "panelsize");
    assert_eq!(3, panelsize.len());
    assert!(!panelsize.iter().any(|k| k == PARAM));
    assert_eq!(total, admitted(LayoutView::All, "").len());
}

/// The definition is the generator's, each part after its mark, and the block has every
/// `_Static_assert`. The control: an unbound layout's definition and block say the header carries
/// nothing.
#[test]
fn the_definition_and_the_block_are_the_generators() {
    let dir = Scratch::new("bar");
    let wb = Workbench::new(ime(&dir.0));
    let definition = wb
        .session
        .structure_definition(PARAM)
        .expect("bound")
        .marked();
    assert_eq!(
        "struct ●SceImeParam { ●uint32_t ●size; ◐uint8_t ◐unmeasured4◐[92]; };",
        definition
    );
    let context = layouts::definition_context(&wb.session, PARAM).join(" · ");
    assert!(
        context.starts_with("libSceIme:WmYDzdC4EHI:arg0 · arg 0 of sceImeParamInit · 96 B"),
        "{context}"
    );
    let block = wb.structure_block(PARAM).join("\n");
    assert!(
        block.contains("_Static_assert(sizeof(SceImeParam) == 96,"),
        "{block}"
    );
    assert!(block.contains("_Static_assert(offsetof(SceImeParam, size) == 0,"));
    assert!(block.contains("_Static_assert(offsetof(SceImeParam, unmeasured4) == 4,"));

    let unbound = "libSceIme:ziPDcIjO0Vk:arg1";
    assert!(wb.session.structure_definition(unbound).is_err());
    assert!(wb.structure_block(unbound)[0].starts_with("○ the header carries no block"));
}

/// Two layouts bound to one structure: the grid marks each access by its key, and the findings list
/// the other key as the same layout, leading to its function. The control: one key bound, no digit.
#[test]
fn every_bound_key_is_overlaid_and_listed() {
    let dir = Scratch::new("bound");
    let one = json!({"from": {"function_nid": nid("sceKernelGetSocPowerConsumption"), "arg": 0},
        "write_extent": {"bytes": 8, "method": "a test", "assumes": "a test", "task": "ABI-1"},
        "accesses": [{"offset": 0, "width": 4, "access": "write", "zero": false,
                      "evidence": "a test", "at": "0x10", "method": "a test", "task": "ABI-1"}]});
    let mut two = one.clone();
    two["accesses"][0]["offset"] = json!(4);
    two["from"]["arg"] = json!(1);
    let first = "libkernel:CA5jcDb2vYI:arg0";
    let second = "libkernel:CA5jcDb2vYI:arg1";
    let mut s = planted(&dir.0, json!({first: one, second: two}));
    s.name_structure(first, "Pair").expect("named");
    let wb = Workbench::new(s);
    listed(&wb, first);
    assert_eq!("WWWW····        ", symbols(&map_row(&wb, first, 0)[0]));
    assert!(!map_row(&wb, first, 0)[0].contains('1'));
    // Bound to both: the grid marks each by its key's digit.
    let entry = wb.session.names()["structures"][0].clone();
    let mut doc = wb.session.names().clone();
    let mut e = entry.clone();
    e["measured"] = json!([first, second]);
    e["sources"] = json!([{"for": ["binding"], "key": second, "kind": "reading",
                           "image": "libkernel.sprx", "at": "0x10"}]);
    doc["structures"] = json!([e]);
    let names = atlas_choices::names::write(&doc, "");
    let measured = wb.session.measured().clone();
    let s = Session::from_parts(
        NamesPath::new(dir.0.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone());
    let wb = Workbench::new(s);
    listed(&wb, first);
    let row = &map_row(&wb, first, 0)[0];
    assert!(row.contains("W1") && row.contains("W2"), "{row}");
    let found = wb.layout_findings(first);
    assert!(
        found.iter().any(|i| i
            .text
            .contains("[1] this layout: libkernel:CA5jcDb2vYI:arg0")),
        "{found:?}"
    );
    let other = found
        .iter()
        .find(|i| i.text.contains("[2] bound: libkernel:CA5jcDb2vYI:arg1"))
        .expect("the other key");
    // Where it leads is answered; going there is the front end's (decision-10).
    let go = other.go.clone().expect("it leads to its function");
    let (library, to) = match &go {
        Go::Code { library, nid, .. } | Go::Function { library, nid } => (library, nid),
    };
    assert_eq!(
        ("libkernel", nid("sceKernelGetSocPowerConsumption")),
        (library.as_str(), to.clone())
    );
}

// --- every status has a mark; the contradictions ---------------------------------------------------

/// Every status reads by its mark: the list's `✓ · ▫ ⚠`, the definition's and the fields' `◐ ● ✗`,
/// a contradiction's `⚠` at its field. The control: no `⚠` or `✗` until a name loses its source.
#[test]
fn every_status_of_a_layout_has_a_mark() {
    let dir = Scratch::new("marks");
    let mut wb = Workbench::new(ime(&dir.0));
    listed(&wb, PARAM);
    let marks: Vec<char> = wb.layouts().rows.iter().map(|r| r.mark()).collect();
    assert!(marks.contains(&'✓') && marks.contains(&'·') && marks.contains(&'▫'));
    assert!(!marks.contains(&'⚠'));
    let m = wb.layout_model(PARAM).expect("a layout");
    let rows = layouts::field_rows(&wb.session, &wb.marks().faults, &m);
    assert_eq!(('●', '●'), (rows[0].name_status, rows[0].type_status));
    assert_eq!(('◐', '◐'), (rows[1].name_status, rows[1].type_status));
    assert!(rows.iter().all(|r| r.faults.is_empty()));
    assert!(!wb
        .session
        .structure_definition(PARAM)
        .expect("bound")
        .marked()
        .contains('✗'));
    assert!(wb.marks().faults.is_empty());

    wb.session
        .set_field(PARAM, 0, Part::Name, "wide")
        .expect("set");
    let row = wb
        .layouts()
        .rows
        .iter()
        .find(|r| r.key == PARAM)
        .cloned()
        .expect("listed");
    assert_eq!('⚠', row.mark());
    assert!(wb
        .session
        .structure_definition(PARAM)
        .expect("bound")
        .marked()
        .contains("●uint32_t ✗wide;"));
    let m = wb.layout_model(PARAM).expect("a layout");
    let rows = layouts::field_rows(&wb.session, &wb.marks().faults, &m);
    assert_eq!('✗', rows[0].name_status);
    assert_eq!(vec!["missing-source"], rows[0].faults);
    assert_eq!(1, wb.marks().faults.len());
}

// --- a console's numbers beside the image's (ps4-abi decision-9) ---------------------------------------------

/// The measured document a console's run lays over: a 24-byte write extent, and a console that
/// wrote `exact` bytes and read at least `floor`.
fn with_console(dir: &Path, exact: u64, floor: u64) -> Session {
    let soc = nid("sceKernelGetSocPowerConsumption");
    let record = json!({"from": {"function_nid": soc, "arg": 0},
        "write_extent": {"bytes": 24, "method": "write extent of the accesses above: a test",
                 "assumes": "a test", "task": "ABI-1"},
        "accesses": [{"offset": 20, "width": 4, "access": "write", "zero": false,
                      "evidence": "a test", "at": "0x10"}]});
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "functions": {soc.clone(): {"nid": soc, "library": "libkernel", "address": "0x10",
                                    "not_established": {}}},
        "structures": {SOC: record}});
    let hardware = json!({"library": "libkernel",
        "runs": {"run-a": {"harness": {"commit": "abc"}, "firmware": "11.00"}},
        "structures": {SOC: {"from": {"function_nid": soc, "arg": 0},
            "size": {"bytes": exact, "method": "console, two fills: a test", "assumes": "a test",
                     "task": "ABI-8", "runs": ["run-a"]},
            "written": [[0, exact]]}},
        "read_floors": {SOC: {"floor": {"bytes": floor, "method": "console, page-boundary search",
                                        "assumes": "a test", "task": "ABI-9"}}}});
    let doc = atlas_choices::measured::hardware_overlay(Some(&measured), Some(&hardware));
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        doc,
        None,
    )
    .expect("opens")
    .with_tools(support::tools().clone())
}

/// A console's exact size and its read floor are given beside the image's extent, each with how it
/// was measured and whether they agree, and neither replaces the other. The control: a console that
/// wrote less than the image, and a read floor past the console's size, are each a disagreement,
/// with neither taken.
#[test]
fn a_consoles_size_and_read_floor_are_given_beside_the_images() {
    let dir = Scratch::new("console");
    let wb = Workbench::new(with_console(&dir.0, 72, 48));
    listed(&wb, SOC);
    let found = findings(&wb, SOC).join("\n");
    for line in [
        "extent   24 B · write extent of the accesses above (ABI-1)",
        "console  72 B exact · console, two fills",
        "measured/ps4/hardware/libkernel.json, console run(s) run-a",
        "≤ image 24 B, a floor, within the console's 72 B",
        "≥ 48 B read on a console (ABI-9): a floor on reads",
        "≤ reads within the console's exact 72 B",
    ] {
        assert!(found.contains(line), "{line:?}:\n{found}");
    }
    assert!(!found.contains("they disagree"), "{found}");

    let wb = Workbench::new(with_console(&Scratch::new("console-less").0, 16, 96));
    listed(&wb, SOC);
    let items = wb.layout_findings(SOC);
    let disagree: Vec<&str> = items
        .iter()
        .filter(|i| i.tone == Tone::Unsourced)
        .map(|i| i.text.as_str())
        .collect();
    assert!(
        disagree
            .iter()
            .any(|l| l.contains("⚠ image 24 B > console 16 B: they disagree")),
        "{disagree:?}"
    );
    assert!(
        disagree
            .iter()
            .any(|l| l.contains("⚠ reads 96 B > console 16 B: they disagree")),
        "{disagree:?}"
    );
}
