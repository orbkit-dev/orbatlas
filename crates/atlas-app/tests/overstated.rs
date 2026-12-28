// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-98: the interface never shows evidence as stronger than it is. A floor FreeBSD's syscall
//! table raised says how much of it is exact (ps4-abi decision-28), and a flow proposal cites only that; a
//! ceiling names its corpus; a FreeBSD page's parameters are counted by class. Each check has its
//! control: the same record with the syscall corroborated, or with the ceiling from the image.

use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::{json, Value};

mod support;

const RETAIL: &str = "1 call site(s) in 1 caller image(s) of retail title CUSA00001 \
    (measured/ps4/callers/cusa-00001/libkernel)";

/// A libkernel record whose floor of 2 FreeBSD's row for syscall 532 raised from nothing, the
/// syscall `corroborated_by` the given export, and whose position 1 reaches syscall 7's second
/// parameter unmoved.
fn raised(corroborated_by: Option<&str>, ceiling: Option<&str>) -> Value {
    let mut r = json!({
        "address": "0x10",
        "arity": {"floor": {"value": 2, "source": "the callee itself at 0x10",
                            "method": "a test", "assumes": "a test", "task": "ABI-1",
                            "kernel_table": {"own_floor": null, "method": "a test",
                                "assumes": "a test", "task": "ABI-89",
                                "syscalls": [{"nr": 532, "kernel_arity": 6, "arguments": [0, 1],
                                              "freebsd_name": "wait6",
                                              "corroborated_by": corroborated_by}]}}},
        "flows": {"edges": [{"position": 1, "moved": false, "to": "syscall", "nr": 7,
                             "callee_position": 1, "at": "0x20"}]},
    });
    if let Some(source) = ceiling {
        r["arity"]["ceiling"] = json!({"value": 2, "source": source, "callers": ["0x99"],
            "method": "a test", "assumes": "a test", "task": "ABI-7"});
    }
    r
}

fn session(dir: &std::path::Path, functions: Value) -> Session {
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let master = dir.join("syscalls.master");
    std::fs::write(
        &master,
        "7\tAUE_WAIT4\tSTD\t{ int wait4(int pid, int *status, int options, \
         struct rusage *rusage); }\n",
    )
    .expect("write");
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "image": {"name": "libkernel.sprx"}, "functions": functions});
    Session::from_parts(
        NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        None,
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_syscalls(&master, "abc123")
    .expect("the table reads")
}

struct Dir(atlas_testkit::temp::TempDir);

impl Dir {
    fn new(_name: &str) -> Dir {
        let d = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        Dir(d)
    }
}

/// The evidence panel shows what the table gave: the function's own floor, the row, and that no
/// export corroborates it, and how much of the floor is exact. The control is the same floor with
/// the syscall corroborated: it names the export and claims the whole floor.
#[test]
fn a_floor_the_syscall_table_raised_shows_its_rows_and_what_is_exact() {
    let dir = Dir::new("floor");
    let (weak, strong) = (nid("sceTestWeak"), nid("sceTestStrong"));
    let wait6 = nid("wait6");
    let s = session(
        &dir.0,
        json!({weak.clone(): raised(None, None), strong.clone(): raised(Some(&wait6), None),
               wait6.clone(): {"address": "0x40", "syscalls": [{"nr": 532}]}}),
    );
    let shown = s.function_evidence(&weak).join("\n");
    assert!(
        shown.contains("the function's own code gives nothing"),
        "{shown}"
    );
    assert!(
        shown.contains("syscall 532 (FreeBSD's wait6, arity 6)"),
        "{shown}"
    );
    assert!(shown.contains("UNCORROBORATED"), "{shown}");
    assert!(shown.contains("only 0 of this floor is exact"), "{shown}");
    let findings = format!("{:?}", s.function_findings(&weak));
    assert!(
        findings.contains("0 exact, uncorroborated above"),
        "{findings}"
    );

    let shown = s.function_evidence(&strong).join("\n");
    assert!(
        shown.contains(&format!("corroborated by the export {wait6}")),
        "{shown}"
    );
    assert!(!shown.contains("UNCORROBORATED"), "control: {shown}");
    assert!(
        !shown.contains("of this floor is exact"),
        "control: {shown}"
    );
    let findings = format!("{:?}", s.function_findings(&strong));
    assert!(findings.contains("raised it, corroborated"), "{findings}");
}

/// atl-107.82: the counts offered, the count a person sets and the arguments asked for go by the floor
/// that holds, never by the one only FreeBSD's table gives, which the bounds name. The control is the
/// same floor corroborated: 1 is refused and both arguments are asked for.
#[test]
fn a_count_is_offered_and_set_by_the_floor_that_holds() {
    let dir = Dir::new("offered");
    let (weak, strong) = ("sceTestWeak", "sceTestStrong");
    let wait6 = nid("wait6");
    let mut s = session(
        &dir.0,
        json!({nid(weak): raised(None, None), nid(strong): raised(Some(&wait6), None),
               wait6.clone(): {"address": "0x40", "syscalls": [{"nr": 532}]}}),
    );
    for name in [weak, strong] {
        s.name_function(&nid(name), name).expect("named");
    }
    let table = "FreeBSD's syscall table gives 2 for the same syscall number";
    let offered = s.arity_choice(&nid(weak)).expect("measured");
    assert_eq!(Some(&0), offered.values.first());
    assert!(offered.bounds.contains(table), "{}", offered.bounds);
    assert_eq!(Some(2), offered.table);
    assert_eq!(0, s.arguments_of(&nid(weak)).len());
    assert_eq!(Ok(true), s.set_arity(&nid(weak), "1"));
    assert_eq!(1, s.arguments_of(&nid(weak)).len());
    let shown = s.param_measure(&nid(weak), 1);
    assert!(shown.contains("nothing corroborates"), "{shown}");

    let offered = s.arity_choice(&nid(strong)).expect("measured");
    assert_eq!(Some(&2), offered.values.first());
    assert!(!offered.bounds.contains("FreeBSD"), "{}", offered.bounds);
    assert_eq!(None, offered.table, "control");
    assert_eq!(2, s.arguments_of(&nid(strong)).len());
    let why = s.set_arity(&nid(strong), "1").expect_err("refused").0;
    assert!(
        why.contains("1 lies outside what is measured, floor 2"),
        "{why}"
    );
    let shown = s.param_measure(&nid(strong), 1);
    assert!(shown.contains("within floor 2"), "control: {shown}");

    // The same in the facts the findings carry and in the rows of the parameters.
    let wb = atlas_app::workbench::Workbench::new(s);
    let counted = |name: &str| {
        let facts = wb.findings(&nid(name)).into_iter().flat_map(|f| f.facts);
        facts
            .filter_map(|f| match f {
                atlas_api::Fact::Count {
                    of: atlas_api::Registers::Integer,
                    floor,
                    table,
                    ..
                } => Some((floor, table)),
                _ => None,
            })
            .next()
    };
    assert_eq!(Some((Some(0), Some(2))), counted(weak));
    assert_eq!(Some((Some(2), None)), counted(strong), "control");
    let seen = |name: &str| -> Vec<bool> {
        let (_, rows) = wb.parameters(&nid(name));
        rows.iter().map(|p| p.seen).collect()
    };
    assert_eq!(vec![false], seen(weak));
    assert_eq!(vec![true, true], seen(strong), "control");
}

/// A ceiling names where it came from: a retail title's reads as the retail title's. The control
/// is a ceiling from the image's own callers, which names no corpus.
#[test]
fn every_ceiling_names_its_source() {
    let dir = Dir::new("ceiling");
    let (retail, own) = (nid("sceTestRetail"), nid("sceTestOwn"));
    let mut float = raised(Some("x"), Some(RETAIL));
    float["float_arity"]["ceiling"] = json!({"value": 0, "source": RETAIL, "callers": []});
    let s = session(
        &dir.0,
        json!({retail.clone(): float,
               own.clone(): raised(Some("x"), Some("3 call site(s) in the system modules"))}),
    );
    let shown = s.function_evidence(&retail).join("\n");
    assert!(
        shown.contains("ceiling 2 — from 1 call site(s) in 1 caller image(s) of retail"),
        "{shown}"
    );
    assert!(
        shown.contains("float ceiling 0 — from 1 call site(s)"),
        "{shown}"
    );
    let findings = format!("{:?}", s.function_findings(&retail));
    assert!(findings.contains("ceiling 2 from cusa-00001"), "{findings}");
    let findings = format!("{:?}", s.function_findings(&own));
    assert!(!findings.contains(" from "), "control: {findings}");
}

/// An unmoved register is proposed a name only below what the generator treats as exact: a floor
/// the table raised without corroboration does not count, and the chain never says "below the
/// measured floor" for it. With the callers' ceiling, the chain cites the ceiling and its corpus.
/// The control is the same record corroborated, whose chain cites the floor.
#[test]
fn a_flow_proposal_cites_only_an_exact_floor() {
    let dir = Dir::new("flow");
    let (bare, capped, corroborated) = (nid("sceTestBare"), nid("sceTestCapped"), nid("sceTestOk"));
    let wait6 = nid("wait6");
    let s = session(
        &dir.0,
        json!({bare.clone(): raised(None, None),
               capped.clone(): raised(None, Some(RETAIL)),
               corroborated.clone(): raised(Some(&wait6), None),
               wait6.clone(): {"address": "0x40", "syscalls": [{"nr": 532}]}}),
    );
    assert!(
        s.flow_proposals(&bare, 1).is_empty(),
        "{:?}",
        s.flow_proposals(&bare, 1)
    );
    let chain = |nid: &str| -> String {
        let p = s.flow_proposals(nid, 1);
        assert_eq!(1, p.len(), "{p:?}");
        assert_eq!("status", p[0].0);
        p[0].1["chain"].as_str().unwrap_or_default().to_string()
    };
    let c = chain(&capped);
    assert!(!c.contains("measured floor"), "{c}");
    assert!(
        c.contains("below the callers' ceiling 2 (1 caller(s), from measured/ps4/callers/cusa-00001/libkernel)"),
        "{c}"
    );
    let c = chain(&corroborated);
    assert!(c.contains("below the measured floor 2"), "control: {c}");
}

/// A FreeBSD page's parameters are counted by class: a `double` goes in a vector register and
/// takes no integer position, so integer argument 0 is the page's second parameter. The control:
/// integer argument 1 does not exist on the page, and nothing is suggested for it.
#[test]
fn a_page_s_parameters_map_to_positions_by_class() {
    let dir = Dir::new("class");
    let pages = dir.0.join("tree/lib/libm");
    std::fs::create_dir_all(&pages).expect("mkdir");
    std::fs::write(
        pages.join("scaled.3"),
        ".Sh SYNOPSIS\n.Ft int\n.Fn scaled \"double factor\" \"int *out\"\n.Sh DESCRIPTION\n",
    )
    .expect("write");
    let f = nid("scaled");
    let record = json!({"address": "0x10",
        "arity": {"floor": {"value": 1, "source": "a test"}, "ceiling": {"value": 1, "source": "a test", "callers": []}},
        "float_arity": {"floor": {"value": 1, "source": "a test"}, "ceiling": {"value": 1, "source": "a test", "callers": []}},
        "classes": [{"position": 0, "class": "pointer"}],
        "variadic": {"value": false}});
    std::fs::create_dir_all(dir.0.join("names")).expect("mkdir");
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"scaled\"\n",
        atlas_choices::names::SCHEMA
    );
    let s = Session::from_parts(
        NamesPath::new(dir.0.join("names/libkernel.yaml")).expect("a names path"),
        json!({"schema": "ps4-abi/4", "library": "libkernel", "functions": {f.clone(): record}}),
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_freebsd(&dir.0.join("tree"), "FreeBSD test @ abc123")
    .expect("the page reads");
    assert!(s.freebsd_proposal(&f).is_some(), "the page agrees");
    let names: Vec<String> = s.suggestions(&f, 0).into_iter().map(|x| x.name).collect();
    assert_eq!(vec!["out".to_string()], names);
    assert!(
        s.suggestions(&f, 1).is_empty(),
        "control: no second integer"
    );
}
