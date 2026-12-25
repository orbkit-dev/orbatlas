// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-32: the console candidate list. Every input is a synthetic `measured/` tree whose answer is
//! chosen here, and every check is paired with a control that changes one thing and shows the
//! answer move: a planted out-buffer appears, one a console sizes disappears, a caller more
//! reorders the list, a `names/` binding lifts one to the top.

mod support;

use std::path::PathBuf;

use atlas_generate::candidates::{collect, render, Basis, NamesNeed, Report, Setup};
use atlas_shared::nid;
use serde_json::{json, Value};

const LIB: &str = "libSceTest";
const OUT_A: &str = "sceTestGetA";
const OUT_B: &str = "sceTestGetB";
const SETUP: &str = "sceTestOpen";

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

fn key(name: &str, arg: u64) -> String {
    format!("{LIB}:{}:arg{arg}", nid(name))
}

fn write_access(offset: i64, width: u64) -> Value {
    json!({"offset": offset, "width": width, "access": "write", "zero": false, "evidence": "observed", "at": "0x10", "method": "synthetic"})
}

fn read_access(offset: i64, width: u64) -> Value {
    json!({"offset": offset, "width": width, "access": "read", "zero": null, "evidence": "observed", "at": "0x10", "method": "synthetic"})
}

fn callers(n: usize) -> Value {
    Value::Array(
        (0..n)
            .map(|i| json!({"id": format!("caller.sprx:fn_{i}:0x{i:x}")}))
            .collect(),
    )
}

/// The tree every test starts from: `sceTestGetA` writes 12 bytes through arg1 and has 1 caller,
/// `sceTestGetB` writes 16 bytes through arg0 and has 3; each caller of B called `sceTestOpen`
/// first. Both names are in `external/ps4libdoc/known-names.json`, so both are named.
struct World {
    measured: Value,
    corpora: Vec<(String, Value)>,
    hardware: Option<Value>,
    names: Option<String>,
}

impl World {
    fn new() -> Self {
        let (a, b) = (nid(OUT_A), nid(OUT_B));
        let mut functions = serde_json::Map::new();
        functions.insert(a.clone(), json!({"nid": a, "callers": callers(1)}));
        functions.insert(
            b.clone(),
            json!({"nid": b, "callers": callers(3), "usage": {"sites": 3,
                "before": [{"nid": nid(SETUP), "count": 3, "sample": "caller.sprx:fn_0:0x0"}]}}),
        );
        let mut structures = serde_json::Map::new();
        structures.insert(
            key(OUT_A, 1),
            json!({"from": {"function_nid": a, "arg": 1},
                   "accesses": [write_access(0, 8), write_access(8, 4)], "holes": []}),
        );
        structures.insert(
            key(OUT_B, 0),
            json!({"from": {"function_nid": b, "arg": 0},
                   "accesses": [write_access(0, 16)], "holes": []}),
        );
        World {
            measured: json!({"library": LIB, "image": {"source_path": "/synthetic"},
                              "functions": functions, "structures": structures}),
            corpora: Vec::new(),
            hardware: None,
            names: None,
        }
    }

    fn structure(&mut self, name: &str, arg: u64, record: Value) {
        let mut record = record;
        record["from"] = json!({"function_nid": nid(name), "arg": arg});
        self.measured["structures"][key(name, arg)] = record;
        let f = &mut self.measured["functions"][nid(name)];
        if f.is_null() {
            *f = json!({"nid": nid(name), "callers": []});
        }
    }

    fn report(&self) -> Report {
        let s = Scratch::new("world");
        let measured = s.0.join("measured/ps4");
        let names = s.0.join("names");
        let external = s.0.join("external");
        for dir in [&measured, &names, &external] {
            std::fs::create_dir_all(dir).expect("mkdir");
        }
        let write = |path: PathBuf, v: &Value| {
            std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
            std::fs::write(path, serde_json::to_string_pretty(v).expect("json")).expect("write");
        };
        support::write_library(&measured, &self.measured);
        for (id, doc) in &self.corpora {
            support::write_corpus(&measured, id, doc);
        }
        if let Some(hw) = &self.hardware {
            write(measured.join("hardware").join(format!("{LIB}.json")), hw);
        }
        if let Some(text) = &self.names {
            std::fs::write(names.join(format!("{LIB}.yaml")), text).expect("names");
        }
        let known: serde_json::Map<String, Value> = [OUT_A, OUT_B, SETUP]
            .iter()
            .map(|n| (nid(n), json!(n)))
            .collect();
        write(external.join("known-names.json"), &json!({"names": known}));
        collect(&measured, &names, &external).expect("collects")
    }
}

fn order(r: &Report) -> Vec<String> {
    r.candidates.iter().map(|c| c.key.clone()).collect()
}

#[test]
fn the_callee_writes_are_the_list_ranked_by_callers() {
    let r = World::new().report();
    assert_eq!(vec![key(OUT_B, 0), key(OUT_A, 1)], order(&r));
    let b = &r.candidates[0];
    assert_eq!((1, Some(OUT_B)), (b.rank, b.function.as_deref()));
    assert_eq!(
        Basis::CalleeWrote {
            extent: 16,
            writes: 1
        },
        b.basis
    );
    assert_eq!(vec![("system".to_string(), 3)], b.callers);
    let a = &r.candidates[1];
    assert_eq!(
        Basis::CalleeWrote {
            extent: 12,
            writes: 2
        },
        a.basis
    );
    // The setup is the import callers called first, named.
    assert_eq!(
        Some(Setup {
            corpus: "system".into(),
            sites: 3,
            before: vec![(SETUP.to_string(), 3)]
        }),
        b.setup
    );
    assert_eq!(None, a.setup);
}

#[test]
fn control_a_caller_more_reorders_the_list() {
    let mut w = World::new();
    w.measured["functions"][nid(OUT_A)]["callers"] = callers(4);
    assert_eq!(vec![key(OUT_A, 1), key(OUT_B, 0)], order(&w.report()));
}

#[test]
fn a_corpus_counts_its_callers_npxs_before_a_retail_title() {
    let mut w = World::new();
    for (id, n) in [("cusa-00001", 1), ("npxs", 4)] {
        let mut f = serde_json::Map::new();
        f.insert(nid(OUT_A), json!({"callers": callers(n)}));
        w.corpora.push((
            id.into(),
            json!({"library": LIB, "functions": f, "structures": {}}),
        ));
    }
    let r = w.report();
    assert_eq!(vec![key(OUT_A, 1), key(OUT_B, 0)], order(&r));
    assert_eq!(
        vec![
            ("system".to_string(), 1),
            ("npxs".to_string(), 4),
            ("cusa-00001".to_string(), 1)
        ],
        r.candidates[0].callers
    );
    assert_eq!(6, r.candidates[0].total_callers());
}

#[test]
fn a_console_size_takes_it_off_the_list() {
    let mut w = World::new();
    w.hardware = Some(
        json!({"structures": {key(OUT_B, 0): {"size": {"bytes": 16}}},
                             "read_floors": {}, "void": {}}),
    );
    let r = w.report();
    assert_eq!(vec![key(OUT_A, 1)], order(&r));
    assert_eq!(vec![key(OUT_B, 0)], r.sized);
}

#[test]
fn control_a_read_floor_or_a_void_run_is_no_size() {
    let mut w = World::new();
    w.hardware = Some(json!({
        "structures": {},
        "read_floors": {key(OUT_B, 0): {"floor": {"bytes": 96}}},
        "void": {key(OUT_A, 1): {"runs": [{"run": "2026-01-01-x", "tag": "t", "reason": "r"}]}},
    }));
    let r = w.report();
    assert_eq!(vec![key(OUT_B, 0), key(OUT_A, 1)], order(&r));
    assert!(r.sized.is_empty());
    assert_eq!(
        Some("read floor 96 B only, never a size"),
        r.candidates[0].console.as_deref()
    );
    assert_eq!(
        Some("void in 2026-01-01-x"),
        r.candidates[1].console.as_deref()
    );
}

#[test]
fn a_planted_write_appears_and_a_read_does_not() {
    const C: &str = "sceTestPlanted";
    let mut w = World::new();
    w.structure(C, 2, json!({"accesses": [read_access(0, 4)], "holes": []}));
    let r = w.report();
    assert_eq!(2, r.candidates.len(), "a read is no out-buffer");
    assert_eq!(1, r.not_out);
    w.structure(
        C,
        2,
        json!({"accesses": [read_access(0, 4), write_access(4, 4)], "holes": []}),
    );
    let r = w.report();
    assert_eq!(3, r.candidates.len());
    let c = r
        .candidates
        .iter()
        .find(|c| c.key == key(C, 2))
        .expect("planted");
    assert_eq!(
        Basis::CalleeWrote {
            extent: 8,
            writes: 1
        },
        c.basis
    );
    assert_eq!(None, c.function, "no ps4libdoc name for it");
    assert_eq!(0, r.not_out);
}

#[test]
fn below_the_pointer_is_left_off() {
    const C: &str = "sceTestStack";
    let mut w = World::new();
    w.structure(
        C,
        0,
        json!({"kind": "below_pointer", "accesses": [write_access(-8, 8)], "holes": []}),
    );
    let r = w.report();
    assert_eq!(2, r.candidates.len());
    assert_eq!(1, r.below_pointer);
    // Control: the same write at +0 is a candidate.
    w.structure(C, 0, json!({"accesses": [write_access(0, 8)], "holes": []}));
    let r = w.report();
    assert_eq!(3, r.candidates.len());
    assert_eq!(0, r.below_pointer);
}

fn caller_writes(values: &[&str], import_nonzero: bool) -> Value {
    let mut writes: Vec<Value> = values
        .iter()
        .enumerate()
        .map(|(i, v)| json!({"offset": i * 8, "width": 8, "sites": 2, "values": [v]}))
        .collect();
    if import_nonzero {
        writes.push(json!({"offset": 64, "width": 8, "sites": 2, "values": ["0038103900000000"], "import_value": true}));
    }
    json!({"sites": 2, "writes": writes})
}

#[test]
fn callers_that_only_cleared_it_put_it_on_the_list_below_callee_writes() {
    const C: &str = "sceTestCleared";
    let mut w = World::new();
    w.structure(
        C,
        1,
        json!({"accesses": [], "holes": [],
        "caller_writes": caller_writes(&["0000000000000000", "0000000000000000"], true)}),
    );
    w.measured["functions"][nid(C)]["callers"] = callers(9);
    let r = w.report();
    // More callers than either, and still last: callers alone are weaker than a callee's write.
    assert_eq!(vec![key(OUT_B, 0), key(OUT_A, 1), key(C, 1)], order(&r));
    assert_eq!(
        Basis::CallersCleared {
            bytes: 16,
            sites: 2
        },
        r.candidates[2].basis
    );
}

#[test]
fn control_a_caller_value_that_is_not_zero_is_no_out_buffer() {
    const C: &str = "sceTestInput";
    let mut w = World::new();
    w.structure(
        C,
        1,
        json!({"accesses": [], "holes": [],
        "caller_writes": caller_writes(&["0000000000000000", "80808080"], false)}),
    );
    let r = w.report();
    assert_eq!(2, r.candidates.len());
    assert_eq!(1, r.not_out);
}

#[test]
fn a_names_binding_lifts_a_candidate_over_callers() {
    let mut w = World::new();
    w.names = Some(format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIB}\"\n\nfunctions:\n\nstructures:\n- structure: \"SceTestA\"\n  id: \"str_e3934f06b7202e269ec254d097b4874ced869b21c4a7a84c56e193d20eb63143\"\n  measured: \"{}\"\n",
        key(OUT_A, 1)
    ));
    let r = w.report();
    assert_eq!(vec![key(OUT_A, 1), key(OUT_B, 0)], order(&r));
    assert_eq!(
        NamesNeed::Structure("SceTestA".into()),
        r.candidates[0].names
    );
    // Control: a names file that binds nothing leaves the order to the callers.
    w.names = Some(format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIB}\"\n\nfunctions:\n\nstructures:\n"
    ));
    assert_eq!(vec![key(OUT_B, 0), key(OUT_A, 1)], order(&w.report()));
}

#[test]
fn a_declared_parameter_ranks_below_a_bound_structure_and_above_nothing() {
    let mut w = World::new();
    w.names = Some(format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIB}\"\n\nfunctions:\n- function: \"{OUT_A}\"\n  params:\n  - {{\"type\": \"void *\"}}\n  - {{\"type\": \"uint32_t *\"}}\n"
    ));
    let r = w.report();
    assert_eq!(vec![key(OUT_A, 1), key(OUT_B, 0)], order(&r));
    assert_eq!(NamesNeed::Param("uint32_t *".into()), r.candidates[0].names);
    // Control: the same declaration at another position does not reach arg1.
    w.names = Some(format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIB}\"\n\nfunctions:\n- function: \"{OUT_A}\"\n  params:\n  - {{\"type\": \"void *\"}}\n"
    ));
    assert_eq!(vec![key(OUT_B, 0), key(OUT_A, 1)], order(&w.report()));
}

/// A declared parameter is the argument it is passed as: a float before it takes no register, so
/// the third in the list is arg1. The control: with an integer in the float's place it is arg2.
#[test]
fn a_parameter_declared_after_a_float_is_its_argument() {
    let mut w = World::new();
    let mut need = |first: &str| {
        w.names = Some(format!(
            "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIB}\"\n\nfunctions:\n- function: \"{OUT_A}\"\n  params:\n  - {{\"type\": \"{first}\"}}\n  - {{\"type\": \"void *\"}}\n  - {{\"type\": \"uint32_t *\"}}\n"
        ));
        w.report().candidates[0].names.clone()
    };
    assert_eq!(NamesNeed::Param("uint32_t *".into()), need("double"));
    assert_eq!(NamesNeed::Param("void *".into()), need("int"));
}

#[test]
fn what_the_run_reached_marks_it_and_nothing_reached_is_unknown() {
    let mut w = World::new();
    w.measured["functions"][nid(OUT_A)]["syscalls"] = json!([{"nr": 5}]);
    w.measured["functions"][nid(OUT_A)]["flows"] = json!({"edges": [
        {"to": "import", "nid": nid(SETUP)}, {"to": "syscall", "nr": 54}, {"to": "internal"}]});
    let r = w.report();
    let a = r
        .candidates
        .iter()
        .find(|c| c.key == key(OUT_A, 1))
        .expect("A");
    assert_eq!(vec![5, 54], a.syscalls);
    assert_eq!(vec![SETUP.to_string()], a.imports);
    let b = r
        .candidates
        .iter()
        .find(|c| c.key == key(OUT_B, 0))
        .expect("B");
    assert!(b.syscalls.is_empty() && b.imports.is_empty());
    let text = render(&r);
    let line = |k: &str| {
        text.lines()
            .find(|l| l.contains(&nid(k)))
            .expect("a line")
            .split('\t')
            .collect::<Vec<_>>()
    };
    assert_eq!(
        format!("MAY ACT: syscall 5,54; import {SETUP}"),
        line(OUT_A)[8]
    );
    assert_eq!("unknown", line(OUT_B)[8]);
}

#[test]
fn every_line_has_every_column_and_says_its_rank() {
    let text = render(&World::new().report());
    let header = atlas_generate::candidates::HEADER.split('\t').count();
    let rows: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .skip(1)
        .collect();
    assert_eq!(2, rows.len());
    for (i, row) in rows.iter().enumerate() {
        let cols: Vec<&str> = row.split('\t').collect();
        assert_eq!(header, cols.len(), "{row}");
        assert_eq!((i + 1).to_string(), cols[0]);
        assert!(cols[10].starts_with(&format!("#{}: ", i + 1)), "{row}");
    }
}
