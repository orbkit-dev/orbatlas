// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-15, the owner's case on libkernel: clock_gettime's clock_id, which libc's page declares
//! `clockid_t`, is proposed FreeBSD 11's sys/sys/time.h CLOCK_* before any set is made, a new set
//! named clockid_t, bound to the type. The control: without the pinned pages the parameter has no
//! type, so nothing names the set after it or binds the type. Over a libkernel written for the tests
//! (decision-22, [`measured`]), its callers' constants as the measuring code records them, its names
//! file holding no set.

mod support;

use atlas_app::{NamesPath, Session};
use atlas_choices::constant_sets::Target;
use atlas_shared::nid;
use serde_json::{json, Value};

/// The function whose arg 1 is a pointer and arg 2 an integer, each passed only 0 (ATL-37).
const MUTEX: &str = "cmo1RIYva9o";

/// A libkernel WRITTEN FOR THE TESTS: clock_gettime, an integer and a pointer, its callers passing
/// clock_id 0, 4, 12 and 19, as libkernel's callers pass it; and [`MUTEX`], of three arguments,
/// whose callers pass its pointer arg 1 and its integer arg 2 only 0.
fn measured() -> Value {
    let fact = |v: u64| {
        json!({"value": v, "callers": ["some.sprx:fn_10:0x20"], "source": "written for the tests",
               "assumes": "a test", "method": "written for the tests", "task": "ABI-1"})
    };
    let class = |position: u64, class: &str| {
        json!({"position": position, "class": class, "method": "written for the tests",
               "task": "ABI-1"})
    };
    let site = |at: &str| {
        json!({"id": format!("some.sprx:fn_0:{at}"), "internal": false,
               "image_sha256": "0".repeat(64), "bits": 32, "load": at})
    };
    let values = |position: u64, values: &[&str]| {
        json!({"position": position, "values": values.iter().enumerate()
            .map(|(i, v)| json!({"value": v, "sites": [site(&format!("{:#x}", 0x40 + 0x10 * i))]}))
            .collect::<Vec<_>>()})
    };
    let constants = |arguments: Vec<Value>| {
        json!({"arguments": arguments, "method": "written for the tests",
               "assumes": "a test", "task": "ATL-15"})
    };
    let record = |name_or_nid: &str, arity: u64, classes: Vec<Value>, passed: Value| {
        json!({"nid": name_or_nid, "library": "libkernel", "address": "0x10",
               "arity": {"floor": fact(arity), "ceiling": fact(arity)},
               "float_arity": {"ceiling": fact(0)}, "stack_arity": {"ceiling": fact(0)},
               "classes": classes,
               "variadic": {"value": false, "method": "written for the tests", "task": "ABI-6"},
               "returns": [{"bits": 32, "by": "instruction", "at": "0x11", "ret_at": "0x15",
                            "method": "written for the tests", "task": "ABI-18"}],
               "call_constants": passed, "not_established": {}})
    };
    let clock = nid("clock_gettime");
    json!({"schema": "orbatlas/1", "library": "libkernel",
    "image": {"source_path": "/system/common/lib/libkernel.sprx"},
    "functions": {
        clock.clone(): record(&clock, 2, vec![class(0, "int"), class(1, "pointer")],
            constants(vec![values(0, &["0x0", "0x4", "0xc", "0x13"])])),
        MUTEX: record(MUTEX, 3,
            vec![class(0, "pointer"), class(1, "pointer"), class(2, "int")],
            constants(vec![values(1, &["0x0"]), values(2, &["0x0"])])),
    }})
}

fn kernel(dir: &std::path::Path, pages: bool) -> Session {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let names = dir.join("names/libkernel.yaml");
    let mut s = Session::from_parts(
        NamesPath::new(names).expect("a names path"),
        measured(),
        None,
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_external(&support::ime::ps4libdoc(dir, &["clock_gettime"]))
    .expect("external/ps4libdoc reads");
    if pages {
        for tree in support::settings().trees {
            s = s
                .with_freebsd(tree.checkout().expect("HOME"), &tree.label())
                .expect("cargo xtask bootstrap fetched the tree");
        }
    }
    assert!(s.names().get("constants").is_none(), "{:?}", s.names());
    s
}

#[test]
fn clock_gettime_s_clock_id_is_proposed_freebsd_s_clock_family_and_its_type() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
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

/// ATL-37, the owner's case on libkernel: [`MUTEX`]'s arg 1, measured used as a pointer, whose
/// callers pass only 0 (NULL), and its arg 2, an integer passed only 0, are proposed no set, though
/// a set naming 0 (FreeBSD's CLOCK_*, made here) exists; nor is either listed with a proposal. The
/// control: clock_gettime's clock_id, an integer passed 0, 4 and 12, is proposed the set.
#[test]
fn a_pointer_and_an_argument_passed_only_zero_are_proposed_no_set() {
    use atlas_app::constants::{arg_values, argument, list, Edit};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut s = kernel(&dir, true);
    s.edit_constants(&Edit::New {
        name: "clockid_t".into(),
        kind: "enum".into(),
        base: None,
    })
    .expect("a set");
    s.edit_constants(&Edit::From {
        name: "clockid_t".into(),
        from: Some(("11".into(), "sys/sys/time.h".into(), "CLOCK_".into())),
    })
    .expect("its family");
    let mutex = MUTEX;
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

/// atl-107.57: names bound to an argument are bound to its place in the list, which a float before
/// it moves; the values stay those of its register. The control: with no float the place is the
/// argument's number.
#[test]
fn a_set_is_bound_to_the_place_of_an_argument_past_a_float() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut s = kernel(&dir, false);
    let name = "sceKernelTestTakesValue";
    let n = nid(name);
    let mut doc = measured();
    let mut record = doc["functions"][nid("clock_gettime")].clone();
    record["nid"] = json!(n);
    record
        .as_object_mut()
        .expect("a record")
        .remove("float_arity");
    doc["functions"][&n] = record;
    let path = NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path");
    s = Session::from_parts(path, doc, Some(&s.render()))
        .expect("opens")
        .with_tools(support::tools().clone());
    s.name_function(&n, name).expect("named");
    let mut target = |first: &str| {
        s.set_param(&n, 0, atlas_app::Part::Type, first)
            .expect("typed");
        let a = atlas_app::constants::argument(&s, &n, 0).expect("measured");
        assert!(!a.passed.is_empty(), "its callers' values");
        a.make
            .targets
            .into_iter()
            .find_map(|t| match t {
                Target::Param { param, .. } => Some(param),
                _ => None,
            })
            .expect("a parameter to bind")
    };
    assert_eq!(1, target("double"));
    assert_eq!(0, target("int"));
}

/// atl-107.71: an argument no measurement gives a width takes its declared type's: a function pointer's
/// is an address's. The controls: a narrower type gives its own width, and a signature cut short none.
#[test]
fn a_function_pointer_argument_is_as_wide_as_an_address() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut s = kernel(&dir, false);
    let name = "sceKernelTestTakesHandler";
    let n = nid(name);
    let mut doc = measured();
    let mut record = doc["functions"][nid("clock_gettime")].clone();
    record["nid"] = json!(n);
    record.as_object_mut().expect("a record").remove("widths");
    doc["functions"][&n] = record;
    let path = NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path");
    s = Session::from_parts(path, doc, Some(&s.render()))
        .expect("opens")
        .with_tools(support::tools().clone());
    s.name_function(&n, name).expect("named");
    for (ty, base) in [
        ("void (*)(int32_t)", Some("int64_t")),
        ("int32_t", Some("int32_t")),
        ("void (*)(int32_t", None),
    ] {
        s.set_param(&n, 0, atlas_app::Part::Type, ty)
            .expect("typed");
        let a = atlas_app::constants::argument(&s, &n, 0).expect("measured");
        assert_eq!(base, a.make.base.as_deref(), "{ty}");
    }
}

const TAKES_FORMAT: &str = "sceKernelTestTakesFormat";

/// A function whose callers pass its first parameter, measured at 32 bits, `values`.
fn passing(dir: &atlas_testkit::temp::TempDir, values: [&str; 2]) -> (Session, String) {
    let name = TAKES_FORMAT;
    let n = nid(name);
    let mut doc = measured();
    let mut record = doc["functions"][nid("clock_gettime")].clone();
    record["nid"] = json!(n);
    record["widths"] = json!([{"position": 0, "bits": 32, "method": "sigprobe"}]);
    let mut two = record["call_constants"]["arguments"][0]["values"].clone();
    two.as_array_mut().expect("values").truncate(2);
    for (value, register) in two.as_array_mut().expect("values").iter_mut().zip(values) {
        value["value"] = json!(register);
    }
    record["call_constants"]["arguments"][0]["values"] = two;
    doc["functions"][&n] = record;
    let path = NamesPath::new(dir.join("names/libkernel.yaml")).expect("a names path");
    let mut s = Session::from_parts(path, doc, None)
        .expect("opens")
        .with_tools(support::tools().clone());
    s.name_function(&n, name).expect("named");
    (s, n)
}

/// A set `name` of `base` for the parameter of [`passing`], with 7 named, bound where asked.
fn format_set(s: &mut Session, name: &str, base: Option<&str>, bind: bool) {
    use atlas_app::constants::Edit;
    let source = json!({"kind": "reading", "image": "libkernel.sprx", "at": "0x10"});
    let new = Edit::New {
        name: name.into(),
        kind: "enum".into(),
        base: base.map(Into::into),
    };
    let value = Edit::Value {
        name: name.into(),
        value: 7,
        value_name: "SCE_TINY_SEVEN".into(),
        source: source.clone(),
        name_source: None,
        note: None,
    };
    let bound = Edit::Bind {
        name: name.into(),
        target: Target::Param {
            function: TAKES_FORMAT.into(),
            param: 0,
        },
        source,
    };
    for edit in [new, value].into_iter().chain(bind.then_some(bound)) {
        s.edit_constants(&edit).expect("edited");
    }
}

/// atl-107.88: with no set, a passed value is shown as the base proposed takes it, and that base has the
/// sign of the parameter's type; any other base has its number beside it. With a set, every view
/// reads the value as the set's base does. The control: 7 is one number to all of them.
#[test]
fn a_passed_value_is_shown_as_the_base_takes_it() {
    use atlas_app::constants::{arg_values, argument, list, set_view, Edit};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let (mut s, n) = passing(&dir, ["0x7", "0x80002200"]);
    let name = TAKES_FORMAT;
    let (plain, signed) = ("0x80002200", "-0x7fffde00");
    for (ty, shown, other, reads) in [
        ("uint32_t", plain, "int32_t", signed),
        ("int32_t", signed, "uint32_t", plain),
    ] {
        s.set_param(&n, 0, atlas_app::Part::Type, ty)
            .expect("typed");
        let a = argument(&s, &n, 0).expect("measured");
        assert_eq!(a.make.base.as_deref(), Some(ty));
        assert_eq!(a.passed[1].words, shown);
        assert!(a.passed[1].by_base.contains(&(other.into(), reads.into())));
        assert!(a.passed[0].by_base.is_empty(), "{:?}", a.passed[0]);
        let v = arg_values(&s, &n, 0).expect("passed");
        assert_eq!(v.passed, ["7", shown]);
        let rows = list(&s).arguments;
        let row = rows.iter().find(|r| r.nid == n).expect("listed");
        assert_eq!(row.values, ["7", shown]);
        // A set of the base, over a parameter of the other sign: the base decides.
        s.edit_constants(&Edit::New {
            name: "Format".into(),
            kind: "enum".into(),
            base: Some(other.into()),
        })
        .expect("a set");
        s.edit_constants(&Edit::Bind {
            name: "Format".into(),
            target: Target::Param {
                function: name.into(),
                param: 0,
            },
            source: json!({"kind": "reading", "image": "libkernel.sprx", "at": "0x10"}),
        })
        .expect("bound");
        let a = argument(&s, &n, 0).expect("measured");
        assert_eq!(a.gaps, ["7", reads]);
        assert!(a.passed.iter().all(|p| p.by_base.is_empty()));
        assert_eq!(arg_values(&s, &n, 0).expect("passed").gaps, ["7", reads]);
        let view = set_view(&s, "libkernel", "Format").expect("a set");
        let words: Vec<_> = view.gaps.iter().map(|g| g.words.as_str()).collect();
        let mut expected = ["7", reads];
        expected.sort_by_key(|w| !w.starts_with('-'));
        assert_eq!(words, expected);
        s.edit_constants(&Edit::Remove {
            name: "Format".into(),
        })
        .expect("removed");
    }
}

/// With no set the parameter's type reads what is passed, before the base proposed from the measured
/// width; and a set without a base shows what it does not name so. The controls: the type of the
/// other sign.
#[test]
fn a_value_no_base_reads_is_the_parameter_types() {
    use atlas_app::constants::{arg_values, argument, set_view};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let (mut s, n) = passing(&dir, ["0x7", "0xffffffff"]);
    let typed = |s: &mut Session, ty: &str| {
        s.set_param(&n, 0, atlas_app::Part::Type, ty)
            .expect("typed");
    };
    for (ty, shown) in [("int64_t", "0xffffffff"), ("int32_t", "-1")] {
        typed(&mut s, ty);
        assert_eq!(argument(&s, &n, 0).unwrap().make.base.unwrap(), "int32_t");
        assert_eq!(arg_values(&s, &n, 0).unwrap().passed, ["7", shown]);
    }
    format_set(&mut s, "clockid_t", None, true);
    for (ty, shown) in [("uint32_t", "0xffffffff"), ("int32_t", "-1")] {
        typed(&mut s, ty);
        let gaps = set_view(&s, "libkernel", "clockid_t").unwrap().gaps;
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].words, shown);
    }
}

/// A value above what a set records is counted, keeps the set's gaps open, and no set is proposed as
/// naming all. The control: a value that the set names in its place.
#[test]
fn a_value_beyond_what_a_set_records_is_not_named() {
    use atlas_app::constants::{argument, list, set_view};
    let gaps_done = |s: &Session| {
        let steps = set_view(s, "libkernel", "Format").unwrap().steps.steps;
        let gaps = steps
            .into_iter()
            .find(|s| s.kind == atlas_app::steps::Kind::Gaps)
            .unwrap();
        gaps.state == atlas_app::steps::State::Done
    };
    for (high, named) in [("0x8100090022000000", false), ("0x7", true)] {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let (mut s, n) = passing(&dir, ["0x7", high]);
        s.set_param(&n, 0, atlas_app::Part::Type, "uint64_t")
            .expect("typed");
        format_set(&mut s, "Format", Some("uint64_t"), false);
        let existing = argument(&s, &n, 0).unwrap().make.existing;
        assert_eq!(existing.is_some(), named);
        let rows = list(&s).arguments;
        let row = rows.iter().find(|r| r.nid == n).unwrap();
        assert_eq!(row.passed, if named { 1 } else { 2 });
        s.edit_constants(&atlas_app::constants::Edit::Remove {
            name: "Format".into(),
        })
        .unwrap();
        format_set(&mut s, "Format", Some("uint64_t"), true);
        assert_eq!(gaps_done(&s), named);
    }
}

/// A `#define` in the family panel is what the parameter's type holds it as, and one wider than the
/// type stays itself: it names no 0. The control: the same families for an `int64_t`.
#[test]
fn a_family_is_held_to_the_parameters_type() {
    use atlas_app::constants::family;
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let (mut s, n) = passing(&dir, ["0x0", "0x80000000"]);
    for (ty, top) in [("int32_t", i64::from(i32::MIN)), ("int64_t", 1 << 31)] {
        s.set_param(&n, 0, atlas_app::Part::Type, ty)
            .expect("typed");
        let of = |header: &str, prefix: &str, name: &str| {
            let found = family(&s, "11", header, prefix, Some((&n, 0)));
            let member = found.members.iter().find(|(_, m, _)| m == name);
            let value = member.unwrap_or_else(|| panic!("{found:?}")).0;
            (value, found.covers)
        };
        let (wide, covers) = of("sys/sys/limits.h", "LONG_", "LONG_MIN");
        assert_eq!(wide, i64::MIN, "{ty}");
        assert!(covers.is_empty(), "{covers:?}");
        let (value, covers) = of("sys/sys/reboot.h", "RB_", "RB_BOOTINFO");
        assert_eq!(value, top, "{ty}");
        assert_eq!(covers.len(), 2, "{covers:?}");
    }
}
