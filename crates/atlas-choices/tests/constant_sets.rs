// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-161, decision-41: constant sets. A names file's sets and bindings refused where
//! docs/names-schema.md says, each against the sound one; the gap between what callers pass
//! (ps4-abi ABI-160) and what a bound set names. FreeBSD's families are read from the pinned tree by the
//! pinned clang (atlas-external's tests hold that reading). The measurement is tiny.c built with
//! `TINY_CONSTANT_CALLER` as ps4-abi ABI-160's ingest writes it (sceTinyClockGet's argument 0 passed 15 at
//! two sites), written here in measured/'s shape: the ingest is atlas-measure's (ATL-5.7).

mod support;

use atlas_choices::constant_sets;
use atlas_choices::names;
use atlas_shared::nid;
use serde_json::{json, Map, Value};

const FREEBSD_11: &str = "5ed7eb0d97ba4436218e810f61bd059acba984c2";

/// sceTinyClockGet measured: two integer arguments, the first passed 15 by two 32-bit sites.
/// ⚠ Written here, never under measured/.
fn measured() -> Value {
    let site = |at: &str| json!({"caller": "tiny.oelf", "at": at, "bits": 32});
    json!({
        "schema": "ps4-abi/4",
        "library": "libSceTiny",
        "image": {"name": "libSceTiny.sprx", "source_path": "tests/synthetic/tiny.c",
                  "sha256": "7".repeat(64), "firmware": "n/a: built from tests/synthetic/tiny.c"},
        "functions": {
            nid("sceTinyClockGet"): {
                "nid": nid("sceTinyClockGet"), "library": "libSceTiny", "address": "0x1000",
                "call_constants": {"arguments": [
                    {"position": 0, "values": [{"value": "0xf", "sites": [site("0x2010"), site("0x2040")]}]}
                ]},
            },
        },
        "structures": {},
    })
}

fn source(what: &str) -> Value {
    json!({"for": [what], "kind": "freebsd", "commit": FREEBSD_11, "at": "sys/sys/time.h:401"})
}

/// A names file naming sceTinyClockGet, with the set `set` bound to its argument 0.
fn names_with(set: Value, binding: Value) -> Map<String, Value> {
    let text =         "schema: \"ps4-abi-names/1\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n- function: \
         \"sceTinyClockGet\"\n  returns: \"int32_t\"\n  params:\n  - {\"name\": \"clock\", \"type\": \
         \"int32_t\", \"sources\": [{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \
         \"tiny.oelf\", \"at\": \"0x0\"}]}\n  - {\"name\": \"ts\", \"type\": \"void *\", \"sources\": \
         [{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \"tiny.oelf\", \"at\": \
         \"0x0\"}]}\n  sources:\n  - {\"for\": [\"returns\"], \"kind\": \"reading\", \"image\": \
         \"tiny.oelf\", \"at\": \"0x0\"}\n";
    let mut doc = names::read(text).expect("a names file");
    doc.insert("constants".into(), json!([set]));
    doc.insert("bindings".into(), json!([binding]));
    doc
}

fn clock_set() -> Value {
    json!({"set": "clockid", "kind": "enum",
           "from": {"tree": "11", "header": "sys/sys/time.h", "prefix": "CLOCK_"}})
}

fn to_arg0(set: &str) -> Value {
    json!({"set": set, "function": "sceTinyClockGet", "param": 0, "sources": [source("binding")]})
}

/// The constant-set faults check finds, as `at: code`.
fn faults(doc: &Map<String, Value>, measured: &Value) -> Vec<String> {
    names::check_all(doc, Some(measured), None, &[], support::headers())
        .into_iter()
        .filter(|f| f.at.starts_with("constants") || f.at.starts_with("bindings"))
        .map(|f| format!("{}: {}", f.at, f.code))
        .collect()
}

/// AC2: FreeBSD 11's CLOCK_* family, by the pinned clang, with CLOCK_PROCESS_CPUTIME_ID 15 at
/// sys/sys/time.h:401; a prefix nothing defines yields nothing, and a function-like macro is none.
/// AC1: the file format round-trips the two sections, check passes a sound set and binding, and
/// refuses each thing docs/names-schema.md lists, each against the sound one.
#[test]
fn check_refuses_what_a_constant_set_may_not_say() {
    let m = measured();
    let sound = names_with(clock_set(), to_arg0("clockid"));
    assert_eq!(
        sound,
        names::read(&names::write(&sound, "")).expect("reads back")
    );
    assert!(faults(&sound, &m).is_empty(), "{:#?}", faults(&sound, &m));

    let refused = |set: Value, binding: Value| faults(&names_with(set, binding), &m);
    let with_value = |value: i64, name: &str, sourced: bool| {
        let mut set = clock_set();
        let mut v = json!({"value": value, "name": name});
        if sourced {
            v["sources"] = json!([source("value")]);
        }
        set["values"] = json!([v]);
        set
    };
    // A person's value FreeBSD's family names already, and a name it has.
    assert!(
        refused(with_value(15, "SCE_CLOCK", true), to_arg0("clockid"))
            .iter()
            .any(|f| f.ends_with("value-twice"))
    );
    assert!(
        refused(with_value(99, "CLOCK_REALTIME", true), to_arg0("clockid"))
            .iter()
            .any(|f| f.ends_with("name-twice"))
    );
    // A value of Sony's own on top is sound; unsourced it is not.
    assert!(refused(with_value(99, "SCE_CLOCK", true), to_arg0("clockid")).is_empty());
    assert!(
        refused(with_value(99, "SCE_CLOCK", false), to_arg0("clockid"))
            .iter()
            .any(|f| f.ends_with("missing-source"))
    );
    // A prefix the header defines nothing by.
    let mut nothing = clock_set();
    nothing["from"]["prefix"] = json!("CLOCK_NOSUCH_");
    assert!(refused(nothing, to_arg0("clockid"))
        .iter()
        .any(|f| f.ends_with("prefix-matches-nothing")));
    // A binding to a parameter, a type, a set that do not exist, and one with no source.
    let mut param = to_arg0("clockid");
    param["param"] = json!(5);
    assert!(refused(clock_set(), param)
        .iter()
        .any(|f| f.ends_with("binding-to-nothing")));
    let ty = json!({"set": "clockid", "type": "no_such_type_t", "sources": [source("binding")]});
    assert!(refused(clock_set(), ty)
        .iter()
        .any(|f| f.ends_with("binding-to-nothing")));
    assert!(refused(clock_set(), to_arg0("nosuch"))
        .iter()
        .any(|f| f.ends_with("unknown-set")));
    let mut unsourced = to_arg0("clockid");
    unsourced.as_object_mut().expect("object").remove("sources");
    assert!(refused(clock_set(), unsourced)
        .iter()
        .any(|f| f.ends_with("missing-source")));
    // A type a pinned tree declares may be bound, though no parameter of the file spells it.
    let clockid = json!({"set": "clockid", "type": "clockid_t", "sources": [source("binding")]});
    assert!(refused(clock_set(), clockid).is_empty());
    // A type the file's parameters spell may be bound.
    let int = json!({"set": "clockid", "type": "int32_t", "sources": [source("binding")]});
    assert!(refused(clock_set(), int).is_empty());
}

/// decision-19: a name of a person's is written as a `#define` beside FreeBSD's headers, so one a
/// pinned FreeBSD header defines is refused, wherever the tree installs it and macro or constant
/// alike: CLOCK_REALTIME (sys/time.h), PAGE_SIZE (machine/param.h), timespecclear (a function-like
/// macro of sys/time.h). The control: a name of the person's own FreeBSD defines nowhere passes.
#[test]
fn check_refuses_a_name_of_one_s_own_that_freebsd_defines() {
    let m = measured();
    let own = |name: &str| {
        names_with(
            json!({"set": "clockid", "kind": "enum",
                   "values": [{"value": 15, "name": name, "sources": [source("value")]}]}),
            to_arg0("clockid"),
        )
    };
    for name in ["CLOCK_REALTIME", "PAGE_SIZE", "timespecclear"] {
        assert_eq!(
            faults(&own(name), &m),
            ["constants[0].values[0].name: freebsd-name"],
            "{name}"
        );
    }
    let why = names::check_all(&own("PAGE_SIZE"), Some(&m), None, &[], support::headers())
        .into_iter()
        .find(|f| f.code == "freebsd-name")
        .expect("refused")
        .message;
    assert!(
        why.starts_with("FreeBSD 11 @ 5ed7eb0d97ba sys/amd64/include/param.h #defines PAGE_SIZE"),
        "{why}"
    );
    assert_eq!(faults(&own("SCE_TINY_CLOCK_15"), &m), Vec::<String>::new());
}

/// AC3: bound to the set FreeBSD's family gives, the 15 callers pass is named and nothing is a gap;
/// bound to a person's set without it, 15 is the gap. (What the progress view shows of it is the
/// workbench's, above this crate.)
#[test]
fn a_value_callers_pass_that_the_bound_set_does_not_name_is_a_gap_on_the_argument() {
    let m = measured();
    let (trees, bin) = (
        atlas_testkit::pins::trees::<atlas_external::Tree>(),
        support::bin(),
    );
    let record = &m["functions"][nid("sceTinyClockGet")];
    let values = |doc: &Map<String, Value>| {
        constant_sets::argument_values(
            doc,
            &atlas_external::constants::Pinned::new(trees.clone(), bin.clone()),
            "sceTinyClockGet",
            0,
            Some("int32_t"),
            record,
        )
        .expect("a set is bound")
    };
    let named = names_with(clock_set(), to_arg0("clockid"));
    let v = values(&named);
    assert_eq!(vec![(15, 2)], v.passed);
    assert!(v.gaps.is_empty(), "{v:#?}");
    assert_eq!(Some("CLOCK_PROCESS_CPUTIME_ID"), v.set.name_of(15));
    let own = json!({"set": "clockid", "kind": "enum",
                     "values": [{"value": 1, "name": "ONE", "sources": [source("value")]}]});
    let gapped = names_with(own, to_arg0("clockid"));
    assert_eq!(vec![(15, 2)], values(&gapped).gaps);
    // Control: with no binding, no set gives the argument's values.
    let mut unbound = named.clone();
    unbound.insert("bindings".into(), json!([]));
    assert!(constant_sets::argument_values(
        &unbound,
        &atlas_external::constants::Pinned::new(trees.clone(), bin.clone()),
        "sceTinyClockGet",
        0,
        Some("int32_t"),
        record,
    )
    .is_none());
}
