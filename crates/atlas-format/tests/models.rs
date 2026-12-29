// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-8: the typed read models represent measured/ without loss. Every file of the reference
//! data's measured/ (orbdata at its HEAD, decision-22: a rule over all of it, whatever it holds) is
//! read into its model and written back as JSON, and the result is the file, value for value; the
//! reference files are valid besides. The controls: a model that drops what it does not type loses
//! a key, a planted broken file is refused, and a floor and a ceiling do not read as one another.

use std::collections::BTreeMap;

use atlas_format::callers::Corpus;
use atlas_format::hardware::Hardware;
use atlas_format::measured::{self, Bounds, Ceiling, Floor, Measured};
use atlas_format::{identity, image_kernel, reach, schema, validate};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

/// Every measurement of the reference data's measured/, read (a library's or a corpus's files
/// assembled, decision-26; an image's kernel record read back, ATL-88 stage 2), by its path below
/// measured/.
fn reference() -> BTreeMap<String, Value> {
    let measured = atlas_testkit::reference::root().join("measured");
    let mut out: BTreeMap<String, Value> = atlas_format::layout::every(&measured)
        .into_iter()
        .map(|(rel, entry)| {
            let doc = atlas_format::layout::read_entry(&measured, &rel, entry)
                .unwrap_or_else(|e| panic!("{rel}: {e}"));
            (format!("measured/{rel}"), doc)
        })
        .collect();
    for rel in image_kernel::every(&measured) {
        let doc = image_kernel::read(&measured.join(&rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        out.insert(format!("measured/{rel}"), doc);
    }
    // decision-31: each platform's identity files, read back.
    for platform in atlas_shared::platforms::PLATFORMS {
        let root = atlas_format::layout::root(&measured, platform);
        for rel in identity::every(&root) {
            let doc = identity::read(&root.join(&rel))
                .unwrap_or_else(|e| panic!("{platform}/{rel}: {e}"));
            out.insert(format!("measured/{platform}/{rel}"), doc);
        }
        // atl-107.87: and each library's reach file.
        for rel in reach::every(&root) {
            let doc =
                reach::read(&root.join(&rel)).unwrap_or_else(|e| panic!("{platform}/{rel}: {e}"));
            out.insert(format!("measured/{platform}/{rel}"), doc);
        }
    }
    out
}

/// `doc` read as a `T` and written back.
fn round_trip<T: DeserializeOwned + Serialize>(doc: &Value) -> Result<Value, String> {
    let typed: T = serde_json::from_value(doc.clone()).map_err(|e| e.to_string())?;
    serde_json::to_value(&typed).map_err(|e| e.to_string())
}

/// Where `b` first differs from `a`, as a path of keys and indices.
fn first_difference(a: &Value, b: &Value, at: String) -> String {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) if p == q => {}
                    (Some(p), Some(q)) => return first_difference(p, q, format!("{at}.{k}")),
                    (p, q) => return format!("{at}.{k}: {p:?} / {q:?}"),
                }
            }
            at
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .find(|(_, (p, q))| p != q)
            .map_or(at.clone(), |(i, (p, q))| {
                first_difference(p, q, format!("{at}[{i}]"))
            }),
        _ => format!("{at}: {a} / {b}"),
    }
}

#[test]
fn every_reference_file_reads_into_its_model_and_back_unchanged() {
    let files = reference();
    let mut seen = BTreeMap::<&str, usize>::new();
    for (path, doc) in &files {
        // ps4-abi's schema names, read as orbatlas's (decision-11).
        let schema = schema::current(doc["schema"].as_str().unwrap_or(""));
        let back = match schema {
            schema::MEASURED => round_trip::<Measured>(doc),
            schema::CALLERS => round_trip::<Corpus>(doc),
            schema::HARDWARE => round_trip::<Hardware>(doc),
            image_kernel::SCHEMA => round_trip::<image_kernel::ImageKernel>(doc),
            // decision-31: the record of an identity file, in its document.
            identity::SCHEMA | identity::CLASSES_SCHEMA => {
                let record = &doc[identity::KIND];
                let back = if schema == identity::SCHEMA {
                    round_trip::<identity::Identity>(record)
                } else {
                    round_trip::<identity::ClassList>(record)
                };
                back.map(|r| {
                    let mut d = doc.clone();
                    d[identity::KIND] = r;
                    d
                })
            }
            reach::SCHEMA => round_trip::<reach::Reach>(&doc[reach::KIND]).map(|r| {
                let mut d = doc.clone();
                d[reach::KIND] = r;
                d
            }),
            other => panic!("{path}: a schema no model reads: {other:?}"),
        };
        let back = back.unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(
            back == *doc,
            "{path}: the model lost or changed something, first at {}",
            first_difference(doc, &back, String::new())
        );
        *seen.entry(schema).or_default() += 1;
    }
    // Every kind of file is there, so the loop above cannot pass by reading none of one.
    for schema in [schema::MEASURED, schema::CALLERS, schema::HARDWARE] {
        assert!(
            seen.get(schema).is_some_and(|n| *n > 0),
            "{schema}: {seen:?}"
        );
    }
}

/// What the validator finds in `doc`, the measured/ file at `path`, by the schema it names.
fn faults(path: &str, doc: &Value) -> Vec<validate::Fault> {
    let named = schema::current(doc["schema"].as_str().unwrap_or(""));
    if named == schema::HARDWARE {
        let firmware = path
            .strip_prefix("measured/")
            .and_then(|p| p.split_once('/'))
            .and_then(|(_, p)| p.strip_prefix("firmware/"))
            .and_then(|p| p.split('/').next())
            .unwrap_or(atlas_format::conventions::REFERENCE);
        validate::hardware::validate_at(doc, firmware)
    } else if named == schema::CALLERS {
        validate::check_corpus(doc)
    } else if named == image_kernel::SCHEMA {
        validate::check_image(doc)
    } else if named == identity::SCHEMA {
        validate::check_identity_file(doc)
    } else if named == identity::CLASSES_SCHEMA {
        validate::check_classes_file(doc)
    } else if named == reach::SCHEMA {
        validate::check_reach_file(doc)
    } else {
        validate::check_value(doc, true)
    }
}

/// The reference files (orbdata's HEAD, decision-22) are what the validator accepts: the models
/// are held to valid files. A rule over every file, whatever the data holds.
#[test]
fn every_reference_file_is_valid() {
    for (path, doc) in reference() {
        assert_eq!(faults(&path, &doc), Vec::new(), "{path}");
    }
    // decision-31: each platform's identity files held to one another (none at a HEAD from
    // before the kind, which holds no file to hold).
    let measured = atlas_testkit::reference::root().join("measured");
    for platform in atlas_shared::platforms::PLATFORMS {
        let root = atlas_format::layout::root(&measured, platform);
        assert_eq!(
            validate::check_identity_root(&root),
            Vec::new(),
            "{platform}"
        );
    }
}

/// The control: a planted broken copy of one of HEAD's files of each kind (its schema named
/// wrongly), held in memory, is refused, and so is a measured file whose first floor is a string.
#[test]
fn control_a_planted_broken_reference_file_is_refused() {
    let files = reference();
    for kind in [schema::MEASURED, schema::CALLERS, schema::HARDWARE] {
        let (path, doc) = files
            .iter()
            .find(|(_, d)| schema::current(d["schema"].as_str().unwrap_or("")) == kind)
            .unwrap_or_else(|| panic!("no {kind} file at HEAD"));
        let mut broken = doc.clone();
        broken["schema"] = json!("orbatlas-nothing/9");
        assert!(!faults(path, &broken).is_empty(), "{path}");
    }
    let (path, doc) = files
        .iter()
        .find(|(_, d)| {
            schema::current(d["schema"].as_str().unwrap_or("")) == schema::MEASURED
                && d["functions"]
                    .as_object()
                    .is_some_and(|f| f.values().any(|r| r["arity"]["floor"].is_object()))
        })
        .expect("a measured file with a floor");
    let mut broken = doc.clone();
    let record = broken["functions"]
        .as_object_mut()
        .expect("functions")
        .values_mut()
        .find(|r| r["arity"]["floor"].is_object())
        .expect("a floor");
    record["arity"]["floor"]["value"] = json!("two");
    assert!(!faults(path, &broken).is_empty(), "{path}");
}

/// The control on the round trip: a model without its `rest` would drop every key it does not type.
#[test]
fn control_a_model_without_rest_loses_a_key() {
    #[derive(serde::Deserialize, serde::Serialize)]
    struct Narrow {
        value: u64,
        method: String,
    }
    let floor =
        json!({"value": 2, "method": "m", "assumes": "a", "source": "s", "task": "t", "via": "v"});
    assert_eq!(round_trip::<Floor>(&floor), Ok(floor.clone()));
    assert_ne!(round_trip::<Narrow>(&floor), Ok(floor));
}

/// The control on a nullable key: a `null` stays a `null`, and an absent key stays absent.
#[test]
fn a_null_is_not_an_absent_key() {
    let base = json!({"value": 2, "method": "m", "assumes": "a", "source": "s", "task": "t"});
    let mut null = base.clone();
    null["ordinary_run"] = Value::Null;
    let read: Floor = serde_json::from_value(null.clone()).expect("a floor");
    assert_eq!(read.ordinary_run, Some(None));
    assert_eq!(round_trip::<Floor>(&null), Ok(null));
    let read: Floor = serde_json::from_value(base.clone()).expect("a floor");
    assert_eq!(read.ordinary_run, None);
    assert_eq!(round_trip::<Floor>(&base), Ok(base));
}

/// A floor and a ceiling keep their bases apart: a ceiling's call sites are not a floor's, and a
/// count with only a floor has no ceiling.
#[test]
fn a_floor_and_a_ceiling_stay_apart() {
    let bounds: Bounds = serde_json::from_value(json!({
        "floor": {"value": 1, "method": "run", "assumes": "one path", "source": "callee", "task": "ABI-1"},
    }))
    .expect("bounds");
    assert_eq!(bounds.floor.as_ref().map(|f| f.value), Some(1));
    assert!(bounds.ceiling.is_none());
    // The control: a floor is not a ceiling's shape, and a ceiling's callers stay with it.
    let ceiling = json!({"value": 3, "method": "callers", "assumes": "the prototype",
                         "source": "npxs", "task": "ABI-5", "callers": ["a:fn_1:0x2"]});
    let read: Ceiling = serde_json::from_value(ceiling.clone()).expect("a ceiling");
    assert_eq!(read.callers, ["a:fn_1:0x2"]);
    assert_eq!(read.basis.source.as_deref(), Some("npxs"));
    // A key typed is not kept a second time among the rest.
    assert!(read.rest.is_empty(), "{:?}", read.rest);
    let as_floor: Floor = serde_json::from_value(ceiling).expect("the same keys");
    assert_eq!(
        as_floor.rest.get("callers"),
        Some(&json!(["a:fn_1:0x2"])),
        "a floor does not type a ceiling's callers"
    );
}

/// A fragment of a document read as a model: absent, `null` or ill-typed is `None`.
#[test]
fn a_fragment_reads_or_is_none() {
    let doc = json!({"arity": {"ceiling": {"value": 2, "method": "m", "assumes": "a",
                                            "source": "s", "task": "t", "callers": []}},
                     "bad": {"floor": {"value": "two"}}});
    let bounds: Option<Bounds> = measured::read(&doc["arity"]);
    assert_eq!(bounds.and_then(|b| b.ceiling).map(|c| c.value), Some(2));
    assert_eq!(measured::read::<Bounds>(&doc["missing"]), None);
    // The control: a floor whose value is not a number is not read as one.
    assert_eq!(measured::read::<Bounds>(&doc["bad"]), None);
}

/// A record a reader still holds as a `Value` reads as the model ([`FunctionRecord`],
/// [`StructureRecord`]): the classes, the wrapper and the layout's accesses are typed, not kept
/// among the rest. The control: a record with one ill-typed fact establishes nothing, rather than
/// some of its facts, and a null wrapper syscall stays a null.
#[test]
fn a_record_held_as_a_value_reads_as_the_model() {
    use atlas_format::measured::{FunctionRecord, StructureRecord, Wrapper};
    let record = json!({
        "classes": [{"position": 0, "class": "pointer", "method": "m", "task": "t"}],
        "caller_classes": [{"position": 1, "class": "int", "method": "m", "task": "t"}],
        "wrapper": {"value": true, "syscall": 73, "method": "m", "assumes": "a", "task": "t"},
    });
    let f = record.function();
    assert_eq!(f.class_of(0), Some("pointer"));
    assert_eq!(
        f.class_of(1),
        Some("int"),
        "the callers' class where the callee showed none"
    );
    assert_eq!(f.wrapper.as_ref().and_then(Wrapper::wrapped), Some(73));
    assert!(!f.rest.contains_key("classes") && !f.rest.contains_key("wrapper"));
    let layout = json!({"from": {"function_nid": "x", "arg": 1},
                        "accesses": [{"offset": 0, "width": 16, "access": "write", "zero": true}]});
    assert!(layout.structure().accesses[0].is_wide_clear());
    // The controls.
    let mut bad = record.clone();
    bad["classes"][0]["position"] = json!("zero");
    assert_eq!(
        bad.function().class_of(1),
        None,
        "nothing of an ill-typed record is read"
    );
    let mut narrow = layout.clone();
    narrow["accesses"][0]["width"] = json!(8);
    assert!(!narrow.structure().accesses[0].is_wide_clear());
    let mut null = record["wrapper"].clone();
    null["syscall"] = Value::Null;
    let read: Wrapper = serde_json::from_value(null.clone()).expect("a wrapper");
    assert_eq!((read.syscall, read.wrapped()), (Some(None), None));
    assert_eq!(round_trip::<Wrapper>(&null), Ok(null));
}

/// ATL-7.5: a record that does not read as its model is named with the reason, so a reader reports
/// it instead of reading an empty record. The control: the same document with the record well typed
/// names nothing, and an absent `functions` is not a fault.
#[test]
fn a_record_that_does_not_read_as_its_model_is_named() {
    use atlas_format::measured::unreadable;
    let good = json!({
        "functions": {"AAAA": {"classes": [{"position": 0, "class": "int", "method": "m", "task": "t"}]}},
        "structures": {"lib:AAAA:arg0": {"from": {"function_nid": "AAAA", "arg": 0}, "accesses": []}},
    });
    assert_eq!(unreadable(&good), Vec::<(String, String)>::new());
    assert_eq!(unreadable(&json!({})), Vec::<(String, String)>::new());
    let mut bad = good.clone();
    bad["functions"]["AAAA"]["classes"][0]["position"] = json!("zero");
    bad["structures"]["lib:AAAA:arg0"]["accesses"] = json!(7);
    let found = unreadable(&bad);
    let at: Vec<&str> = found.iter().map(|(at, _)| at.as_str()).collect();
    assert_eq!(at, ["functions.AAAA", "structures.lib:AAAA:arg0"]);
    assert!(found.iter().all(|(_, why)| !why.is_empty()), "{found:?}");
}
