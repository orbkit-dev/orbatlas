// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-142: an argument a proven thin wrapper passes unmoved to its syscall has no class or width
//! a measurement of user code could give, and a type names/ sources is said beside what nothing
//! measured. Every record is written here, so each answer is known by construction; each check is
//! paired with the control that lacks what it tests.

mod support;

use std::collections::BTreeMap;

use atlas_choices::names;
use atlas_generate::progress::{self, Entry, Facts, Library, Method};
use atlas_shared::nid;
use serde_json::{json, Map, Value};

fn bound(value: u64) -> Value {
    json!({"value": value, "callers": ["test.sprx:fn_0:0x0"], "source": "a test",
           "assumes": "a test", "method": "a test", "task": "ABI-142"})
}

/// A function of two arguments reaching syscall 73 in their own registers: `value` is the
/// wrapper verdict, `moved` moves argument 1 to the syscall's first register instead, and `nrs` are
/// the syscalls the run reached.
fn wrapper(name: &str, value: bool, moved: bool, nrs: &[u64]) -> Value {
    let mut edges = Vec::new();
    for p in 0..6u64 {
        let (arg, moved) = if moved && p == 0 {
            (1, true)
        } else {
            (p, false)
        };
        edges.push(
            json!({"position": arg, "to": "syscall", "nr": 73, "callee_position": p,
                          "at": "0x14", "moved": moved}),
        );
    }
    let syscalls: Vec<Value> = nrs
        .iter()
        .map(|nr| {
            json!({"nr": nr, "at": "0x14", "kernel_arity": 2, "method": "a test",
                         "task": "ABI-5"})
        })
        .collect();
    json!({"nid": nid(name), "library": "libkernel", "address": "0x10",
           "arity": {"floor": bound(2), "ceiling": bound(2)},
           "float_arity": {"ceiling": bound(0)}, "stack_arity": {"ceiling": bound(0)},
           "flows": {"edges": edges, "method": "a test", "assumes": "a test", "task": "ABI-53"},
           "syscalls": syscalls,
           "wrapper": {"value": value, "syscall": 73, "one_syscall": nrs.len() == 1,
                       "passthrough": !moved, "floor_equals_arity": true, "task": "ABI-5"},
           "not_established": {}})
}

fn measured(functions: &[(&str, Value)]) -> Value {
    let functions: Map<String, Value> =
        functions.iter().map(|(n, r)| (nid(n), r.clone())).collect();
    json!({"schema": "ps4-abi/4", "library": "libkernel", "functions": functions})
}

fn names_doc(text: &str) -> Map<String, Value> {
    names::read(&format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\n{text}",
        names::SCHEMA
    ))
    .expect("a names file")
}

fn library(measured: &Value, names: &Map<String, Value>) -> Library {
    progress::assess(
        &Facts {
            measured,
            corpora: &[],
            console: &BTreeMap::new(),
            names,
            known: &BTreeMap::new(),
            pages: &[],
            others: &atlas_generate::flows::Nothing,
            families: &atlas_choices::names::FamiliesOf(support::pinned().headers()),
        },
        &Default::default(),
    )
}

fn row<'l>(lib: &'l Library, name: &str) -> &'l Entry {
    lib.entries
        .iter()
        .find(|e| e.row.key == nid(name))
        .unwrap_or_else(|| panic!("{name} is a row"))
}

fn whats(e: &Entry) -> Vec<&str> {
    e.row
        .progress
        .elements
        .iter()
        .map(|x| x.what.as_str())
        .collect()
}

/// A proven wrapper's arguments reaching its syscall unmoved leave the denominator, each class and
/// width with the syscall as the reason. The controls: a verdict of no for each of its three
/// conditions (an argument moved, two syscalls, a floor that is not the syscall's arity) keeps
/// every item open, and nothing is left out of them.
#[test]
fn an_argument_a_proven_wrapper_passes_unmoved_is_not_applicable_and_no_other_is() {
    let mut floor = wrapper("sceKernelFloorDiffers", false, false, &[73]);
    floor["wrapper"]["floor_equals_arity"] = json!(false);
    let doc = measured(&[
        (
            "sceKernelMunmap",
            wrapper("sceKernelMunmap", true, false, &[73]),
        ),
        (
            "sceKernelMoved",
            wrapper("sceKernelMoved", false, true, &[73]),
        ),
        (
            "sceKernelTwo",
            wrapper("sceKernelTwo", false, false, &[73, 74]),
        ),
        ("sceKernelFloorDiffers", floor),
    ]);
    let lib = library(&doc, &Map::new());

    let munmap = row(&lib, "sceKernelMunmap");
    assert_eq!(
        vec![
            "arg 0 class: passed unmoved to syscall 73",
            "arg 0 width: passed unmoved to syscall 73",
            "arg 1 class: passed unmoved to syscall 73",
            "arg 1 width: passed unmoved to syscall 73",
        ],
        munmap.row.progress.not_applicable
    );
    assert!(!whats(munmap)
        .iter()
        .any(|w| w.starts_with("arg ") && (w.ends_with("class") || w.ends_with("width"))));

    for control in ["sceKernelMoved", "sceKernelTwo", "sceKernelFloorDiffers"] {
        let e = row(&lib, control);
        assert!(e.row.progress.not_applicable.is_empty(), "{control}");
        for item in ["arg 0 class", "arg 0 width", "arg 1 class", "arg 1 width"] {
            assert!(whats(e).contains(&item), "{control}: {item} is open");
        }
    }
}

/// An item a measurement established stays counted: only what nothing measured leaves.
#[test]
fn a_measured_class_of_a_wrappers_argument_stays_established() {
    let mut record = wrapper("sceKernelMunmap", true, false, &[73]);
    record["widths"] = json!([{"position": 0, "bits": 64, "method": "a test", "at": "0x10"}]);
    let lib = library(&measured(&[("sceKernelMunmap", record)]), &Map::new());
    let e = row(&lib, "sceKernelMunmap");
    assert!(whats(e).contains(&"arg 0 width"));
    assert!(!e
        .row
        .progress
        .not_applicable
        .contains(&"arg 0 width: passed unmoved to syscall 73".to_string()));
    assert!(e
        .row
        .progress
        .not_applicable
        .contains(&"arg 1 width: passed unmoved to syscall 73".to_string()));
}

/// atl-107.81: a return width nothing established is said as the return type's source where a
/// caller is measured, as an argument's width is. The controls: the same type with no source, with
/// one of a kind that backs no return type, and a `void` that a caller's read contradicts, leave it
/// with no way known.
#[test]
fn a_sourced_return_type_is_said_beside_a_width_nothing_established() {
    let width = |returns: &str, (part, kind): (&str, &str), uses: &[Value]| {
        let mut record = wrapper("sceKernelMoved", false, true, &[73]);
        record["returns"] = Value::Null;
        record["return_use"] = Value::Null;
        record["callers"] = uses
            .iter()
            .enumerate()
            .map(|(i, u)| json!({"id": format!("some.sprx:fn_10:0x{i}"), "result_use": u}))
            .collect();
        let doc = measured(&[("sceKernelMoved", record)]);
        let names = names_doc(&format!(
            "functions:\n- function: \"sceKernelMoved\"\n  returns: \"{returns}\"\n  sources:\n  \
             - {{\"for\": [\"{part}\"], \"kind\": \"{kind}\", \"image\": \"libkernel.sprx\", \
             \"at\": \"0x10\"}}\n"
        ));
        let lib = library(&doc, &names);
        let e = row(&lib, "sceKernelMoved");
        let found = e.row.progress.elements.iter();
        let width = found.clone().find(|x| x.what == "return width");
        let width = width.expect("return width").clone();
        assert!(!width.established);
        width.methods
    };
    let unread = [json!({"by": "returned", "at": "0x29"})];
    let sourced = vec![Method::Sourced("reading".into())];
    assert_eq!(sourced, width("void *", ("returns", "reading"), &unread));
    let none_known = |m: Vec<Method>| matches!(m[..], [Method::NoneKnown(_)]);
    assert!(none_known(width("void *", ("doc", "reading"), &unread)));
    assert!(none_known(width(
        "void *",
        ("returns", "sony-name"),
        &unread
    )));
    let read = |bits: u64| json!({"by": "read", "at": "0x29", "bits": bits, "address": false});
    assert!(none_known(width(
        "void",
        ("returns", "reading"),
        &[read(32), read(64)]
    )));
}

/// Where nothing measured a class or a width and names/ gives the parameter a type with a source,
/// the item says the source's kind instead of "none known", and is still not established. The
/// control: the same type with a source that backs only the name says "none known".
#[test]
fn a_sourced_type_is_said_beside_what_nothing_measured() {
    let doc = measured(&[(
        "sceKernelMoved",
        wrapper("sceKernelMoved", false, true, &[73]),
    )]);
    let entry = |parts: &str| {
        names_doc(&format!(
            "functions:\n- function: \"sceKernelMoved\"\n  params:\n  - {{\"name\": \"addr\", \
             \"type\": \"void *\", \"sources\": [{{\"for\": {parts}, \"kind\": \"reading\", \
             \"image\": \"libkernel.sprx\", \"at\": \"0x10\"}}]}}\n"
        ))
    };
    let typed = entry("[\"name\", \"type\"]");
    let lib = library(&doc, &typed);
    let e = row(&lib, "sceKernelMoved");
    let width = e
        .row
        .progress
        .elements
        .iter()
        .find(|x| x.what == "arg 0 width")
        .expect("arg 0 width");
    assert!(!width.established);
    assert_eq!(vec![Method::Sourced("reading".into())], width.methods);
    assert_eq!("sourced (reading), not measured", width.methods_text());
    let class = e
        .row
        .progress
        .elements
        .iter()
        .find(|x| x.what == "arg 0 class")
        .expect("arg 0 class");
    assert!(class.methods.contains(&Method::Sourced("reading".into())));

    let named = entry("[\"name\"]");
    let lib = library(&doc, &named);
    let e = row(&lib, "sceKernelMoved");
    let width = e
        .row
        .progress
        .elements
        .iter()
        .find(|x| x.what == "arg 0 width")
        .expect("arg 0 width");
    assert!(width.methods_text().starts_with("none known"), "{width:?}");
}

/// The other libraries of a test: each name's measurement, with no names.
struct Others(BTreeMap<String, Value>);

impl atlas_generate::flows::Libraries for Others {
    fn with(&self, library: &str, f: &mut dyn FnMut(&atlas_generate::flows::View)) {
        let empty = Map::new();
        if let Some(measured) = self.0.get(library) {
            f(&atlas_generate::flows::View {
                library,
                measured,
                names: &empty,
                known: &|_| None,
            });
        }
    }
}

/// ps4-abi ABI-143: sceFooUnmap, of another library, passes its first argument whole and unmoved to
/// libkernel's sceKernelMunmap, a proven wrapper: through that import it is not applicable, with
/// the chain as the reason. The controls: its second argument arrives narrowed and stays open, and
/// with libkernel not to be opened, both stay open.
#[test]
fn an_argument_passed_to_a_wrapper_of_another_library_is_not_applicable_through_the_import() {
    let import = |position: u64, bits: u64| {
        json!({"position": position, "to": "import", "callee_position": position, "at": "0x30",
               "moved": bits < 64, "bits": bits, "nid": nid("sceKernelMunmap"),
               "library": "libkernel", "target": "0x200"})
    };
    let foo = json!({"schema": "ps4-abi/4", "library": "libSceFoo", "functions": {
        nid("sceFooUnmap"): {"nid": nid("sceFooUnmap"), "library": "libSceFoo", "address": "0x10",
            "arity": {"floor": bound(2), "ceiling": bound(2)},
            "flows": {"edges": [import(0, 64), import(1, 32)], "method": "a test",
                      "assumes": "a test", "task": "ABI-53"},
            "not_established": {}}}});
    let kernel = measured(&[(
        "sceKernelMunmap",
        wrapper("sceKernelMunmap", true, false, &[73]),
    )]);
    let others = Others(BTreeMap::from([("libkernel".to_string(), kernel)]));
    let assess = |others: &dyn atlas_generate::flows::Libraries| {
        progress::assess(
            &Facts {
                measured: &foo,
                corpora: &[],
                console: &BTreeMap::new(),
                names: &Map::new(),
                known: &BTreeMap::new(),
                pages: &[],
                others,
                families: &atlas_choices::names::FamiliesOf(support::pinned().headers()),
            },
            &Default::default(),
        )
    };
    let lib = assess(&others);
    let e = row(&lib, "sceFooUnmap");
    let na = &e.row.progress.not_applicable;
    assert_eq!(2, na.len(), "{na:?}");
    assert!(
        na[0].starts_with(&format!(
            "arg 0 class: argument 0 of {} reaches parameter 0 of {}, whole, at 0x30",
            nid("sceFooUnmap"),
            nid("sceKernelMunmap")
        )) && na[0].ends_with("; there, passed unmoved to syscall 73"),
        "{na:?}"
    );
    assert!(na[1].starts_with("arg 0 width: "));
    assert!(whats(e).contains(&"arg 1 class"));

    let alone = assess(&atlas_generate::flows::Nothing);
    assert!(row(&alone, "sceFooUnmap")
        .row
        .progress
        .not_applicable
        .is_empty());
}
