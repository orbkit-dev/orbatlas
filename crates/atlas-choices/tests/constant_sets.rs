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

/// sceTinyClockGet measured: two integer arguments, the first passed 15 by two 32-bit sites and
/// used at 32 bits. ⚠ Written here, never under measured/.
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
                "widths": [{"position": 0, "bits": 32, "method": "sigprobe"}],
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

/// The set clockid, of FreeBSD 11's CLOCK_* family, its base recorded (decision-24).
fn clock_set() -> Value {
    json!({"set": "clockid", "kind": "enum", "base": "int32_t",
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
    // A run shows a model the number of a value, which `run_numbers` holds to the run, and never
    // its name or where the set is used.
    let run = |parts: &[&str]| {
        json!([{"for": parts, "kind": "model-run", "model": "synthetic/model",
                                     "run": "synth-a", "tag": "red"}])
    };
    let by_run = |parts: &[&str]| {
        let mut set = with_value(99, "SCE_CLOCK", true);
        set["values"][0]["sources"] = run(parts);
        refused(set, to_arg0("clockid"))
    };
    // Nothing is wrong with the source but the run, which this library does not have.
    let held = by_run(&["value"]);
    assert!(
        held.len() == 1 && held[0].ends_with("run-shows-no-number"),
        "{held:?}"
    );
    let mut bound = to_arg0("clockid");
    bound["sources"] = run(&["binding"]);
    for found in [
        by_run(&["name"]),
        by_run(&["value", "name"]),
        refused(clock_set(), bound),
    ] {
        assert!(found.iter().any(|f| f.ends_with("bad-source")), "{found:?}");
    }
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
    // A type a pinned tree declares may be bound, though no parameter of the file spells it; the
    // set records its base (decision-24), as every set of one's own does.
    let clockid = json!({"set": "clockid", "type": "clockid_t", "sources": [source("binding")]});
    let mut unbased = clock_set();
    unbased.as_object_mut().expect("a set").remove("base");
    assert_eq!(
        refused(unbased, clockid.clone()),
        ["constants[0].base: set-without-base"]
    );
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
            json!({"set": "clockid", "kind": "enum", "base": "int32_t",
                   "values": [{"value": 15, "name": name, "sources": [source("value")]}]}),
            to_arg0("clockid"),
        )
    };
    for name in [
        "CLOCK_REALTIME",
        "PAGE_SIZE",
        "timespecclear",
        "O_RDONLY",
        "O_WRONLY",
        "O_CREAT",
    ] {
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
        0,
        Some("int32_t"),
        record,
    )
    .is_none());
}

/// sceTinyClockGet's names with its first parameter and its return spelling `ty`, the set `set` in
/// the file and no binding.
fn spelled(set: Option<Value>, ty: &str) -> Map<String, Value> {
    let mut doc = names_with(json!({}), json!({}));
    doc.remove("bindings");
    match set {
        Some(s) => doc.insert("constants".into(), json!([s])),
        None => doc.remove("constants"),
    };
    let f = &mut doc["functions"][0];
    f["params"][0]["type"] = json!(ty);
    f["returns"] = json!(ty);
    doc
}

/// The set of a person's own the owner names, SceCommonDialogStatus: 0, 1, 2, its base `base`.
fn status(base: Option<&str>) -> Value {
    let v = |value: i64, name: &str| json!({"value": value, "name": name, "sources": [source("value")]});
    let mut set = json!({"set": "SceCommonDialogStatus", "kind": "enum", "values": [
        v(0, "SCE_COMMON_DIALOG_STATUS_NONE"),
        v(1, "SCE_COMMON_DIALOG_STATUS_RUNNING"),
        v(2, "SCE_COMMON_DIALOG_STATUS_FINISHED"),
    ]});
    if let Some(b) = base {
        set["base"] = json!(b);
    }
    set
}

/// Every fault check finds, as `at: code`.
fn all_faults(doc: &Map<String, Value>, measured: &Value) -> Vec<String> {
    names::check_all(doc, Some(measured), None, &[], support::headers())
        .into_iter()
        .map(|f| format!("{}: {}", f.at, f.code))
        .collect()
}

/// decision-24: a set is a type check sizes by its base, as a parameter's and a return's type. The
/// control: the same spelling with no set of that name is a type this tool cannot size.
#[test]
fn a_set_is_a_type_sized_by_its_base() {
    let m = measured();
    let doc = spelled(Some(status(Some("int32_t"))), "SceCommonDialogStatus");
    let found = all_faults(&doc, &m);
    assert!(
        !found.iter().any(|f| f.contains("unknown-type")),
        "{found:#?}"
    );
    let sizes = names::structure_sizes(&doc, &m);
    assert_eq!(
        Some(4),
        atlas_shared::types::type_size("SceCommonDialogStatus", &sizes)
    );
    assert_eq!(
        Some(names::Passing::Integer),
        names::passing("const SceCommonDialogStatus", &sizes)
    );
    // The control: no set of the name.
    let found = all_faults(&spelled(None, "SceCommonDialogStatus"), &m);
    assert!(
        found.contains(&"functions.sceTinyClockGet.returns: unknown-type".to_string()),
        "{found:#?}"
    );
}

/// decision-24: a base is a fixed-width integer, and each place the set is bound to is measured at
/// its width; one is refused where it is not. The control: the base of the measured width passes.
#[test]
fn a_set_s_base_is_a_fixed_width_integer_its_bindings_are_held_to() {
    let m = measured();
    let with_base = |base: &str| {
        let mut s = clock_set();
        s["base"] = json!(base);
        faults(&names_with(s, to_arg0("clockid")), &m)
    };
    assert_eq!(with_base("int32_t"), Vec::<String>::new());
    assert_eq!(with_base("uint32_t"), Vec::<String>::new());
    assert_eq!(with_base("int"), ["constants[0].base: bad-set"]);
    // A parameter's measured width is the width it is used at: a base narrower is refused, as a
    // type narrower is; a wider one is not.
    assert_eq!(with_base("int16_t"), ["bindings[0]: binding-not-the-base"]);
    assert_eq!(with_base("int64_t"), Vec::<String>::new());
    // A return's width is established: a base of another width is refused.
    let to_return = json!({"set": "clockid", "function": "sceTinyClockGet", "returns": true,
               "sources": [source("binding")]});
    let mut r = m.clone();
    r["functions"][nid("sceTinyClockGet")]["return_use"] =
        json!({"reads": {"32": 3}, "method": "callers' reads of rax"});
    let returned = |base: &str| {
        let mut s = clock_set();
        s["base"] = json!(base);
        faults(&names_with(s, to_return.clone()), &r)
    };
    assert_eq!(returned("int32_t"), Vec::<String>::new());
    assert_eq!(returned("int64_t"), ["bindings[0]: binding-not-the-base"]);
    // atl-107.81: over a mere write of rax the type the entry reads in the code gives the width.
    // The controls: the entry returning the written width, and the callers' reads above.
    r["functions"][nid("sceTinyClockGet")]["return_use"] = Value::Null;
    r["functions"][nid("sceTinyClockGet")]["returns"] =
        json!([{"by": "instruction", "bits": 32, "at": "0x1010", "ret_at": "0x1012"}]);
    let over_a_write = |returns: &str, base: &str| {
        let mut s = clock_set();
        s["base"] = json!(base);
        let mut doc = names_with(s, to_return.clone());
        doc["functions"][0]["returns"] = json!(returns);
        faults(&doc, &r)
    };
    let refused = ["bindings[0]: binding-not-the-base"];
    assert_eq!(over_a_write("int64_t", "int64_t"), Vec::<String>::new());
    assert_eq!(over_a_write("clockid", "int64_t"), Vec::<String>::new());
    assert_eq!(over_a_write("int64_t", "int32_t"), refused);
    // The refusal says which of the two gives the width.
    let said = |returns: &str, base: &str| {
        let mut s = clock_set();
        s["base"] = json!(base);
        let mut doc = names_with(s, to_return.clone());
        doc["functions"][0]["returns"] = json!(returns);
        names::check_all(&doc, Some(&r), None, &[], support::headers())
            .into_iter()
            .find(|f| f.code == "binding-not-the-base")
            .expect("refused")
            .message
    };
    assert!(said("int64_t", "int32_t").contains("returns is read in the code at 64 bits"));
    assert!(said("int32_t", "int64_t").contains("returns is measured at 32 bits"));
    assert_eq!(over_a_write("int32_t", "int64_t"), refused);
    assert_eq!(over_a_write("int32_t", "int32_t"), Vec::<String>::new());
    // A place spelling the set's name is held by its type's rules, the type its base's size.
    let found = all_faults(
        &spelled(Some(status(Some("int16_t"))), "SceCommonDialogStatus"),
        &m,
    );
    assert!(
        found.contains(
            &"functions.sceTinyClockGet.params[0].type: type-narrower-than-the-measured-width"
                .into()
        ),
        "{found:#?}"
    );
    let found = all_faults(
        &spelled(Some(status(Some("int32_t"))), "SceCommonDialogStatus"),
        &m,
    );
    assert!(!found.iter().any(|f| f.contains("narrower")), "{found:#?}");
}

/// decision-24, settled by the owner 2026-10-14: a set of a person's own always records its base;
/// none is read from its bindings, though every one of them is measured at one width. A name a
/// pinned FreeBSD header declares (`clockid_t`) is that header's type, whose typedef is FreeBSD's:
/// it is asked no base. The controls: the set with its base passes, and the FreeBSD-declared one
/// renamed to a name of one's own is asked its base.
#[test]
fn a_set_of_one_s_own_always_records_its_base() {
    let m = measured();
    let mut unbased = clock_set();
    unbased.as_object_mut().expect("a set").remove("base");
    let doc = names_with(unbased.clone(), to_arg0("clockid"));
    // sceTinyClockGet's argument 0 is measured at 32 bits, and no base is read from it.
    assert_eq!(
        constant_sets::sites(&doc, Some(&m), "clockid")
            .iter()
            .map(|s| s.bits)
            .collect::<Vec<_>>(),
        [32]
    );
    let entry = doc["constants"][0].as_object().expect("a set").clone();
    assert_eq!(constant_sets::base_of(&entry), None);
    assert!(constant_sets::bases(&doc).is_empty());
    assert_eq!(faults(&doc, &m), ["constants[0].base: set-without-base"]);
    // The control: its base recorded, it passes and is its base.
    let based = names_with(clock_set(), to_arg0("clockid"));
    assert_eq!(faults(&based, &m), Vec::<String>::new());
    assert_eq!(
        constant_sets::bases(&based)
            .get("clockid")
            .map(String::as_str),
        Some("int32_t")
    );
    // A name a pinned header declares is that header's type: no typedef of ours, no base asked.
    let mut freebsd = unbased;
    freebsd["set"] = json!("clockid_t");
    let doc = names_with(freebsd.clone(), to_arg0("clockid_t"));
    assert_eq!(faults(&doc, &m), Vec::<String>::new());
    // The control: the same set named as no FreeBSD header declares is asked its base.
    freebsd["set"] = json!("clockid_own");
    let doc = names_with(freebsd, to_arg0("clockid_own"));
    assert_eq!(faults(&doc, &m), ["constants[0].base: set-without-base"]);
}

/// decision-24: a set's name is no type the file has already. The control: a name of its own.
#[test]
fn a_set_is_not_named_as_a_type_there_is() {
    let m = measured();
    let mut set = clock_set();
    set["set"] = json!("int32_t");
    set["base"] = json!("int32_t");
    assert!(faults(&names_with(set, to_arg0("int32_t")), &m)
        .contains(&"constants[0].set: set-name-taken".to_string()));
    let mut set = clock_set();
    set["base"] = json!("int32_t");
    assert!(!faults(&names_with(set, to_arg0("clockid")), &m)
        .iter()
        .any(|f| f.ends_with("set-name-taken")));
}

/// decision-24: a binding to a type reaches what a function returns, and a set's own name is bound
/// to it with no binding names/ holds. The control: a return spelled otherwise has no set.
#[test]
fn a_return_spelling_the_set_s_type_reads_its_names() {
    let doc = spelled(Some(status(Some("int32_t"))), "SceCommonDialogStatus");
    let all = constant_sets::with_own_types(&doc);
    assert!(constant_sets::bindings(&doc).is_empty());
    let b = constant_sets::bound_to_returns(&all, "sceTinyClockGet", Some("SceCommonDialogStatus"))
        .expect("bound by its type");
    assert_eq!(b.set, "SceCommonDialogStatus");
    assert!(constant_sets::bound_to_returns(&all, "sceTinyClockGet", Some("int32_t")).is_none());
    // A binding to a type a return alone spells is to something.
    let mut doc = names_with(
        {
            let mut s = clock_set();
            s["base"] = json!("int32_t");
            s
        },
        json!({"set": "clockid", "type": "tiny_status_t", "sources": [source("binding")]}),
    );
    doc["functions"][0]["returns"] = json!("tiny_status_t");
    assert!(!faults(&doc, &measured())
        .iter()
        .any(|f| f.ends_with("binding-to-nothing")));
    doc["functions"][0]["returns"] = json!("int32_t");
    assert!(faults(&doc, &measured())
        .iter()
        .any(|f| f.ends_with("binding-to-nothing")));
}

/// decision-24: a set renamed is renamed wherever names/ spells it, its entry, its bindings and a
/// binding to its type, and every place typed as it; the sources stay. The controls: a word that
/// only contains the name is not it, and a set the file lacks renames nothing.
#[test]
fn a_set_renamed_is_renamed_wherever_it_is_spelled() {
    let mut doc = spelled(Some(status(Some("int32_t"))), "const SceCommonDialogStatus");
    doc["functions"][0]["params"][1]["type"] = json!("SceCommonDialogStatus *");
    doc.insert(
        "bindings".into(),
        json!([{"set": "SceCommonDialogStatus", "type": "SceCommonDialogStatus",
                "sources": [source("binding")]}]),
    );
    assert_eq!(
        constant_sets::spelled(&doc, "SceCommonDialogStatus"),
        vec![
            constant_sets::Spelled::Returns {
                function: "sceTinyClockGet".into()
            },
            constant_sets::Spelled::Param {
                function: "sceTinyClockGet".into(),
                param: 0
            },
        ],
        "a pointer to it is no place its names apply"
    );
    let sources = doc["functions"][0]["sources"].clone();
    assert!(constant_sets::rename(
        &mut doc,
        "SceCommonDialogStatus",
        "SceImeStatus"
    ));
    let f = &doc["functions"][0];
    assert_eq!(f["returns"], json!("const SceImeStatus"));
    assert_eq!(f["params"][0]["type"], json!("const SceImeStatus"));
    assert_eq!(f["params"][1]["type"], json!("SceImeStatus *"));
    assert_eq!(f["sources"], sources, "the sources stay");
    assert_eq!(doc["constants"][0]["set"], json!("SceImeStatus"));
    assert_eq!(doc["bindings"][0]["set"], json!("SceImeStatus"));
    assert_eq!(doc["bindings"][0]["type"], json!("SceImeStatus"));
    assert!(constant_sets::spelled(&doc, "SceCommonDialogStatus").is_empty());
    assert_eq!(constant_sets::spelled(&doc, "SceImeStatus").len(), 2);
    assert!(
        all_faults(&doc, &measured()).is_empty(),
        "{:#?}",
        all_faults(&doc, &measured())
    );
    // Controls.
    assert_eq!(
        constant_sets::respell("SceImeStatusEx", "SceImeStatus", "X"),
        "SceImeStatusEx"
    );
    let before = doc.clone();
    assert!(!constant_sets::rename(&mut doc, "SceNoSuchSet", "X"));
    assert_eq!(before, doc);
}

/// Model sources obey the same field rules on constants and bindings as on other entries.
#[test]
fn model_reading_fields_are_validated_on_values_and_bindings() {
    struct NoFamilies;
    impl atlas_external::constants::Families for NoFamilies {
        fn family(
            &self,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<atlas_external::constants::Family, String> {
            panic!("this synthetic set has no FreeBSD family")
        }
    }
    let source = json!({"kind": "model-reading", "model": "example/model",
        "image": "tiny.oelf", "at": "0x10", "insn": "mov eax, 1"});
    let mut value_source = source.clone();
    value_source["for"] = json!(["name"]);
    let mut binding_source = source;
    binding_source["for"] = json!(["binding"]);
    let sound = names_with(
        json!({"set": "TinyMode", "kind": "enum", "base": "int32_t",
            "values": [{"value": 0, "name": "TINY_NONE", "sources": [value_source]}]}),
        json!({"set": "TinyMode", "function": "sceTinyClockGet", "param": 0,
            "sources": [binding_source]}),
    );
    let check = |doc: &Map<String, Value>| {
        constant_sets::check(
            doc,
            Some(&measured()),
            &NoFamilies,
            &|_| false,
            &|_| None,
            &|_| None,
        )
    };
    assert!(
        check(&sound).is_empty(),
        "sound control: {:?}",
        check(&sound)
    );
    for section in ["constants", "bindings"] {
        for key in ["model", "image", "at", "insn"] {
            for bad in [
                None,
                Some(Value::Null),
                Some(json!("")),
                Some(json!("  ")),
                Some(json!(7)),
                Some(json!([])),
            ] {
                let mut broken = sound.clone();
                let entry = if section == "constants" {
                    &mut broken.get_mut(section).unwrap()[0]["values"][0]
                } else {
                    &mut broken.get_mut(section).unwrap()[0]
                };
                let source = entry["sources"][0].as_object_mut().unwrap();
                if let Some(bad) = bad {
                    source.insert(key.into(), bad);
                } else {
                    source.remove(key);
                }
                assert!(
                    check(&broken)
                        .iter()
                        .any(|(at, code, _)| at.starts_with(section) && *code == "bad-source"),
                    "{section}.{key}: {broken:?}"
                );
            }
        }
        let mut broken = sound.clone();
        let entry = if section == "constants" {
            &mut broken.get_mut(section).unwrap()[0]["values"][0]
        } else {
            &mut broken.get_mut(section).unwrap()[0]
        };
        entry["sources"][0]["at"] = json!("0xzz");
        assert!(
            check(&broken)
                .iter()
                .any(|(at, code, _)| at.starts_with(section) && *code == "bad-source"),
            "{section}: address control"
        );
    }
}

/// A register is one number to each type: `0x80002200` loaded at 32 bits, and all ones at 32 and at
/// 64 bits, as each base reads them, and with no integer known as the load's own width gives it.
#[test]
fn a_passed_value_is_the_number_that_the_base_reads() {
    use constant_sets::{passed, read, Integer, Numbers};
    let site = |bits: u64| json!([{"at": "0x10", "bits": bits}]);
    let value = |v: &str, bits: u64| json!({"value": v, "sites": site(bits)});
    let mut m = measured();
    let record = &mut m["functions"][nid("sceTinyClockGet")];
    let numbers = |record: &Value, base: Option<&str>| -> Numbers {
        read(&passed(record, 0), None, base.and_then(Integer::of))
    };
    let mut hold = |v: &str, bits: u64, expected: &[(&str, i64)]| {
        record["call_constants"]["arguments"][0]["values"] = json!([value(v, bits)]);
        for (base, number) in expected {
            let base = Some(*base).filter(|b| !b.is_empty());
            let read = numbers(record, base);
            assert_eq!(read.values, [(*number, 1)], "{v} at {bits} as {base:?}");
            // What it is shown as is a value that a row of the base takes.
            let row = names_row(constant_sets::value_words(*number));
            let refused =
                atlas_choices::family_rows::row_refusals(&row, base.unwrap_or(""), &|_| None);
            assert!(refused.is_empty(), "{refused:?}");
        }
    };
    hold(
        "0x80002200",
        32,
        &[
            ("uint32_t", 0x8000_2200),
            ("int32_t", -0x7fff_de00),
            ("uint64_t", 0x8000_2200),
            ("int64_t", 0x8000_2200),
            ("uint16_t", 0x2200),
            ("unsigned int", 0x8000_2200),
            ("size_t", 0x8000_2200),
            ("", -0x7fff_de00),
        ],
    );
    hold(
        "0xffffffff",
        32,
        &[
            ("int32_t", -1),
            ("uint32_t", 0xffff_ffff),
            ("int64_t", 0xffff_ffff),
            ("uint8_t", 255),
            ("int8_t", -1),
            ("", -1),
        ],
    );
    let all = "0xffffffffffffffff";
    hold(all, 64, &[("int64_t", -1), ("int32_t", -1), ("", -1)]);
    let beyond = numbers(record, Some("uint64_t"));
    assert_eq!(beyond.beyond, [(u64::MAX, 1)]);
    assert!(beyond.values.is_empty());
    // One number once, however its sites load it.
    let two = json!([value("0xffffffff", 32), value(all, 64)]);
    record["call_constants"]["arguments"][0]["values"] = two;
    assert_eq!(numbers(record, Some("int32_t")).values, [(-1, 2)]);
    for no_integer in ["clockid_t", "void *", "double", "uint8_t [4]"] {
        assert_eq!(Integer::of(no_integer), None, "{no_integer}");
    }
}

fn names_row(value: String) -> [atlas_choices::family_rows::Row; 1] {
    [atlas_choices::family_rows::Row {
        value,
        name: "SCE_TINY_VALUE".into(),
        sourced: true,
    }]
}

/// A family of FreeBSD's records no base, and its `#define`s have the header's own types: a value
/// with the top bit is named whichever way the family gives it. With a base, both are the base's.
/// The controls: a value that no `#define` has is a gap.
#[test]
fn a_family_names_a_value_with_the_top_bit() {
    struct Top;
    impl atlas_external::constants::Families for Top {
        fn family(
            &self,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<atlas_external::constants::Family, String> {
            let top = ("TINY_TOP".to_string(), 0x8000_0000, 1);
            Ok(("FreeBSD 11".into(), "0".repeat(40), vec![top]))
        }
    }
    let mut m = measured();
    for base in [None, Some("int32_t"), Some("uint32_t")] {
        for (value, gaps) in [("0x80000000", 0), ("0x80000001", 1)] {
            let record = &mut m["functions"][nid("sceTinyClockGet")];
            record["call_constants"]["arguments"][0]["values"][0]["value"] = json!(value);
            let mut set = clock_set();
            set.as_object_mut().unwrap().remove("base");
            if let Some(base) = base {
                set["base"] = json!(base);
            }
            let found = constant_sets::argument_values(
                &names_with(set, to_arg0("clockid")),
                &Top,
                "sceTinyClockGet",
                0,
                0,
                Some("clockid_t"),
                &*record,
            );
            assert_eq!(found.unwrap().gaps.len(), gaps, "{value} {base:?}");
        }
    }
}

/// A `#define` wider than the base of its set names nothing that the base holds, and is no part of a
/// negative flags value. The controls: the bit pattern of a number of the base is that number, and
/// a set without a base has the wide one as it is. Such a set names a passed value by either sign,
/// whatever the parameter's type is, as the C does.
#[test]
fn a_define_wider_than_the_base_names_no_value_of_it() {
    struct Wide;
    impl atlas_external::constants::Families for Wide {
        fn family(
            &self,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<atlas_external::constants::Family, String> {
            let all = [
                ("TINY_WIDE", 1 << 32),
                ("TINY_TOP", 1 << 31),
                ("TINY_ONE", 1),
                ("TINY_LEAST", -2),
            ];
            let all = all.map(|(n, v)| (n.to_string(), v, 1)).to_vec();
            Ok(("FreeBSD 11".into(), "0".repeat(40), all))
        }
    }
    let set = |base: Option<&str>| {
        let mut set = clock_set();
        set.as_object_mut().unwrap().remove("base");
        set["kind"] = json!("flags");
        if let Some(base) = base {
            set["base"] = json!(base);
        }
        let names = names_with(set, to_arg0("clockid"));
        constant_sets::sets(&names, &Wide).remove(0).0
    };
    let top = i64::from(i32::MIN);
    let signed = set(Some("int32_t"));
    assert_eq!(signed.name_of(0), None);
    assert_eq!(signed.name_of(1 << 32), Some("TINY_WIDE"));
    assert_eq!(signed.name_of(top), Some("TINY_TOP"));
    let parts = |set: &constant_sets::Set, value: i64| -> Vec<String> {
        set.parts(value).map(|m| m.name.clone()).collect()
    };
    assert_eq!(parts(&signed, top + 1), ["TINY_TOP", "TINY_ONE"]);
    assert_eq!(parts(&set(Some("int64_t")), 1 << 32), ["TINY_WIDE"]);
    assert_eq!(
        set(Some("uint32_t")).name_of(0xffff_fffe),
        Some("TINY_LEAST")
    );
    let none = set(None);
    assert_eq!(none.name_of(1 << 32), Some("TINY_WIDE"));
    let passed = constant_sets::Passed {
        register: 0xffff_fffe,
        narrow: true,
        sites: 1,
    };
    for (ty, unnamed) in [("uint32_t", 0xffff_fff0), ("int32_t", -16)] {
        let ty = constant_sets::Integer::of(ty);
        let read = |register: u64| {
            let passed = constant_sets::Passed { register, ..passed };
            constant_sets::read(&[passed], Some(&none), ty).values
        };
        assert_eq!(read(0xffff_fffe), [(-2, 1)]);
        assert_eq!(read(0xffff_fff0), [(unnamed, 1)]);
    }
}

/// atl-107.98: a family that names one number twice is taken whole where its header says that the two
/// are one constant, and the first name is the one shown. The controls: PTHREAD_CANCEL_, two
/// families under one prefix, is refused with how to go on; a person's name for a number of the
/// family, and two of a person's for one number, are refused as ever.
#[test]
fn a_family_may_give_a_number_a_second_name() {
    let m = measured();
    let family = |header: &str, prefix: &str| {
        json!({"set": "TinyFlags", "kind": "flags", "base": "int32_t",
               "from": {"tree": "11", "header": header, "prefix": prefix}})
    };
    let twice = |set: &Value| -> Vec<String> {
        let doc = names_with(set.clone(), to_arg0("TinyFlags"));
        names::check_all(&doc, Some(&m), None, &[], support::headers())
            .into_iter()
            .filter(|f| f.at.starts_with("constants"))
            .map(|f| format!("{}: {}: {}", f.at, f.code, f.message))
            .collect()
    };
    let map = family("sys/sys/mman.h", "MAP_");
    assert_eq!(twice(&map), [""; 0]);
    assert_eq!(twice(&family("sys/sys/fcntl.h", "O_")), [""; 0]);
    let doc = names_with(map.clone(), to_arg0("TinyFlags"));
    let families = names::FamiliesOf(support::headers());
    let set = constant_sets::sets(&doc, &families).remove(0).0;
    let all: Vec<&str> = set
        .members
        .iter()
        .filter(|m| m.value == 2)
        .map(|m| m.name.as_str())
        .collect();
    assert_eq!(all, ["MAP_PRIVATE", "MAP_COPY"]);
    assert_eq!(set.name_of(2), Some("MAP_PRIVATE"));

    let two = twice(&family("include/pthread.h", "PTHREAD_CANCEL_"));
    assert_eq!(
        two,
        [
            "constants[0].from: value-twice: 0 is named PTHREAD_CANCEL_ENABLE and \
          PTHREAD_CANCEL_DEFERRED, and include/pthread.h does not say that they are one constant: \
          the prefix may hold two families. If a longer prefix has every value of the one you need \
          and none of the other, take it. If not, make a set of your own values, with names that \
          are not FreeBSD's"
        ]
    );
    let value =
        |v: i64, name: &str| json!({"value": v, "name": name, "sources": [source("value")]});
    let mut with = map;
    with["values"] = json!([value(2, "SCE_TINY_MAP")]);
    let own = json!({"set": "TinyFlags", "kind": "flags", "base": "int32_t",
                     "values": [value(2, "SCE_TINY_ONE"), value(2, "SCE_TINY_TWO")]});
    for (set, why) in [
        (
            with,
            "constants[0].values[0]: value-twice: 2 is named MAP_PRIVATE and SCE_TINY_MAP",
        ),
        (
            own,
            "constants[0].values[1]: value-twice: 2 is named SCE_TINY_ONE and SCE_TINY_TWO",
        ),
    ] {
        assert_eq!(twice(&set), [why]);
    }
    // The way on for PTHREAD_CANCEL_, whose two families no longer prefix tells apart: names of
    // one's own are taken, and FreeBSD's are not.
    let by_hand = |prefix: &str| {
        let named = [(0, "ENABLE"), (1, "DISABLE")];
        let values = named.map(|(v, name)| value(v, &format!("{prefix}PTHREAD_CANCEL_{name}")));
        twice(&json!({"set": "TinyFlags", "kind": "enum", "base": "int32_t", "values": values}))
    };
    assert_eq!(by_hand("SCE_"), [""; 0]);
    let refused = by_hand("");
    assert!(
        refused.len() == 2 && refused.iter().all(|f| f.contains(": freebsd-name: ")),
        "{refused:?}"
    );
}

/// A set of one value, `number`, named `name`, with a note where there is one. Its number has a source
/// of its own, and its name the constant `field` of `ty`, `there` by its bits.
fn named_by(
    (number, name, note): (i64, &str, Option<&str>),
    (ty, field, there): (&str, &str, &str),
) -> Value {
    named_by_a((number, name, note), (ty, field, there), "int32_t")
}

/// [`named_by`], the constant of the type `integer`.
fn named_by_a(
    (number, name, note): (i64, &str, Option<&str>),
    (ty, field, there): (&str, &str, &str),
    integer: &str,
) -> Value {
    let mut value = json!({"value": number, "name": name, "sources": [
        {"for": ["value"], "kind": "reading", "image": "tiny.oelf", "at": "0x10"},
        {"for": ["name"], "kind": "sony-constant", "image": "system/common/lib/Sce.Tiny.dll.sprx",
         "platform": "ps4", "firmware": "11.00", "type": ty, "field": field, "value": there,
         "integer": integer}]});
    if let Some(note) = note {
        value["note"] = json!(note);
    }
    json!({"set": "SceTinyKey", "kind": "enum", "base": "int32_t", "values": [value]})
}

/// What check refuses of the constants, with its words.
fn faults_of(set: Value) -> Vec<String> {
    let doc = names_with(set, to_arg0("SceTinyKey"));
    names::check_all(&doc, Some(&measured()), None, &[], support::headers())
        .into_iter()
        .filter(|f| f.at.starts_with("constants"))
        .map(|f| format!("{}: {}: {}", f.at, f.code, f.message))
        .collect()
}

/// atl-107.93: the name of a value may have a second source, a constant in a file of the system,
/// with the number there. Each refusal stands beside the sound entry that it changes one thing of.
#[test]
fn a_name_is_taken_from_a_constant_of_the_system_and_the_number_is_not() {
    const KEYS: &str = "Sce.Tiny.Keys";
    let sound = || named_by((255, "SCE_TINY_KEY_CROSS", None), (KEYS, "Cross", "0xFF"));
    assert_eq!(faults_of(sound()), Vec::<String>::new());
    let one = |set: Value, code: &str, says: &str| {
        let found = faults_of(set);
        assert!(
            matches!(&found[..], [f] if f.contains(code) && f.contains(says)),
            "{code}, {says}: {found:?}"
        );
    };
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut set = sound();
        change(&mut set["values"][0]["sources"]);
        set
    };

    // The number needs its own source, whatever the number there is.
    let alone = changed(&|s| {
        s.as_array_mut().expect("a list").remove(0);
    });
    one(
        alone,
        "missing-source",
        "the number has no source of its own",
    );
    // Nor is a source of another kind, or a reading for the name alone, the number's own. The
    // controls are a model's reading for the number, and a console's run for it (atl-107.119), which
    // `run_numbers` holds to what the run shows.
    let beside = |source: Value| changed(&|s| s[0] = source.clone());
    for (kind, part) in [
        ("sony-string", "value"),
        ("freebsd", "value"),
        ("console-run", "value"),
        ("argument-flow", "value"),
        ("reading", "name"),
        ("model-reading", "name"),
    ] {
        let source = json!({"for": [part], "kind": kind, "image": "tiny.oelf", "at": "0x10",
            "insn": "cmp edi, 0xff", "model": "synthetic/model"});
        let found = faults_of(beside(source));
        assert!(
            found.iter().any(|f| f.contains("missing-source")),
            "{kind} for the {part}: {found:?}"
        );
    }
    let read = json!({"for": ["value", "name"], "kind": "model-reading", "image": "tiny.oelf",
        "at": "0x10", "insn": "cmp edi, 0xff", "model": "synthetic/model"});
    assert_eq!(faults_of(beside(read)), Vec::<String>::new());
    let run = |part: &str| {
        beside(
            json!({"for": [part], "kind": "model-run", "model": "synthetic/model",
            "run": "synth-a", "tag": "red"}),
        )
    };
    // No run is measured here, and that is the one thing left to say of it.
    one(run("value"), "run-shows-no-number", "synth-a is no run");
    let of_name = faults_of(run("name"));
    assert!(
        of_name.iter().any(|f| f.contains("missing-source")),
        "{of_name:?}"
    );
    // One constant gives one name, and nothing but the name.
    let twice = changed(&|s| {
        let again = s[1].clone();
        s.as_array_mut().expect("a list").push(again);
    });
    one(twice, "bad-source", "has more");
    for part in [json!(["value"]), json!(["name", "value"])] {
        let other = changed(&|s| s[1]["for"] = part.clone());
        one(other, "bad-source", "backs the name of a value alone");
    }
    for key in [
        "image", "platform", "firmware", "type", "field", "value", "integer",
    ] {
        let without = changed(&|s| {
            s[1].as_object_mut().expect("a source").remove(key);
        });
        one(without, "bad-source", &format!("names its {key}"));
    }
    for (key, value, says) in [
        ("platform", "ps3", "platform is one of"),
        ("value", "255", "0x and hex digits"),
        ("value", "0x+F", "0x and hex digits"),
        ("value", "0x1FFFFFFFF", "has no room for its value"),
        ("integer", "int", "is the type of the number there"),
        ("model", " ", "no model's id"),
    ] {
        let wrong = changed(&|s| s[1][key] = json!(value));
        one(wrong, "bad-source", says);
    }
    let by_a_model = changed(&|s| s[1]["model"] = json!("synthetic/model"));
    assert_eq!(faults_of(by_a_model), Vec::<String>::new());

    // Another vendor's type, unless the field has a name of Sony's.
    let named =
        |name: &str, ty: &str, field: &str| named_by((255, name, None), (ty, field, "0xFF"));
    one(
        named("SCE_TINY_KEY_CROSS", "System.Net.Sce.Keys", "Cross"),
        "constant-not-sonys",
        "no constant of Sony's",
    );
    let theirs = named("SCE_TINY_KEY_CROSS", "Keys/Inner", "SCE_TINY_KEY_CROSS");
    assert_eq!(faults_of(theirs), Vec::<String>::new());
    // A name of Sony's is taken letter for letter.
    one(
        named("SCE_TINY_KEY_CROSS", KEYS, "SCE_TINY_KEY_CROS"),
        "constant-name-differs",
        "Sony's name is SCE_TINY_KEY_CROS",
    );
    // A name and a number of the form of an error's, whatever the type is called. The controls: the
    // word without the number, and the number without the word.
    let coded = |name: &str, number: i64, there: &str| {
        named_by((number, name, None), ("Sce.Tiny.Codes", name, there))
    };
    one(
        coded("SCE_TINY_ERROR_KEY", 0x80ff_0001, "0x80FF0001"),
        "constant-error-code",
        "is an error code",
    );
    for (name, number, there) in [
        ("SCE_TINY_ERROR_KEY", 2, "0x2"),
        ("SCE_TINY_KEY_TOP", 0x8000_0001, "0x80000001"),
    ] {
        assert_eq!(faults_of(coded(name, number, there)), Vec::<String>::new());
    }

    // Another number there needs a note. In 4 and 8 bytes the same bits are the same number.
    let numbers = |number: i64, note: Option<&str>, (there, integer): (&str, &str)| {
        let constant = (KEYS, "Cross", there);
        named_by_a((number, "SCE_TINY_KEY_CROSS", note), constant, integer)
    };
    for (number, there) in [
        (0x4000, ("0x80", "int32_t")),
        (-1, ("0xFE", "int8_t")),
        (255, ("0xFFFFFFFF", "int32_t")),
        // The type there says what number the bits are, and a word 0xFF is no -1.
        (255, ("0xFF", "int8_t")),
        (-1, ("0xFF", "uint8_t")),
        (-1, ("0xFF", "int32_t")),
        (-2, ("0xFFFE", "uint16_t")),
        (-1, ("0xFFFFFFFF", "int64_t")),
    ] {
        for none in [None, Some(" ")] {
            let set = numbers(number, none, there);
            one(set, "constant-number-differs", "give the value a note");
        }
        let noted = numbers(number, Some("The file counts its own bits."), there);
        assert_eq!(faults_of(noted), Vec::<String>::new());
    }
    let set = numbers(255, None, ("0xFF", "int8_t"));
    one(
        set,
        "constant-number-differs",
        "is -1 (0xFF as int8_t) there, and the value is 255",
    );
    for (number, there) in [
        (-1, ("0xFF", "int8_t")),
        (255, ("0xFF", "uint8_t")),
        (-2, ("0xFFFE", "int16_t")),
        (-1, ("0xFFFFFFFF", "int32_t")),
        (-1, ("0xFFFFFFFF", "uint32_t")),
        (0xffff_ffff, ("0xFFFFFFFF", "int32_t")),
        (-1, ("0xFFFFFFFFFFFFFFFF", "uint64_t")),
        (0, ("0x0", "int32_t")),
    ] {
        assert_eq!(
            faults_of(numbers(number, None, there)),
            Vec::<String>::new(),
            "{number} {there:?}"
        );
    }
}

/// A `sony-constant` source backs the name of a set's value and nothing else of the file. The
/// control is the same entry with a reading in its place.
#[test]
fn a_constant_of_the_system_names_nothing_but_a_value() {
    let set = named_by(
        (255, "SCE_TINY_KEY_CROSS", None),
        ("Sce.Tiny.Keys", "Cross", "0xFF"),
    );
    let constant = set["values"][0]["sources"][1].clone();
    let whole = |doc: &Map<String, Value>| all_faults(doc, &measured());
    let sound = names_with(set, to_arg0("SceTinyKey"));
    let before = whole(&sound);
    for place in ["params", "bindings"] {
        let mut doc = sound.clone();
        let sources = match place {
            "params" => &mut doc["functions"][0]["params"][0]["sources"],
            _ => &mut doc["bindings"][0]["sources"],
        };
        sources
            .as_array_mut()
            .expect("a list")
            .push(constant.clone());
        let added = whole(&doc).into_iter().filter(|f| !before.contains(f));
        let added: Vec<_> = added.collect();
        assert!(
            !added.is_empty() && added.iter().all(|f| f.contains("bad-source")),
            "{place}: {added:?}"
        );
    }
}
