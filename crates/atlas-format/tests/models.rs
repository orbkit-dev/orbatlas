// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-8: the typed read models represent measured/ without loss. Every file of the reference
//! data's measured/ is read into its model and written back as JSON, and the result is the file,
//! value for value; the reference files are valid besides. The controls: a model that drops what it
//! does not type loses a key, and a floor and a ceiling do not read as one another.

use std::collections::BTreeMap;

use atlas_format::callers::Corpus;
use atlas_format::hardware::Hardware;
use atlas_format::measured::{self, Bounds, Ceiling, Floor, Measured};
use atlas_format::{schema, validate};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};

/// Every measured/ file of the reference data, parsed, by path.
fn reference() -> BTreeMap<String, Value> {
    let paths: Vec<String> = atlas_testkit::reference::listed("measured")
        .into_iter()
        .filter(|p| p.ends_with(".json"))
        .collect();
    atlas_testkit::reference::files(&paths)
        .into_iter()
        .map(|(p, bytes)| {
            let v = serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{p}: {e}"));
            (p, v)
        })
        .collect()
}

/// `doc` read as a `T` and written back.
fn round_trip<T: DeserializeOwned + Serialize>(doc: &Value) -> Result<Value, String> {
    let typed: T = serde_json::from_value(doc.clone()).map_err(|e| e.to_string())?;
    serde_json::to_value(&typed).map_err(|e| e.to_string())
}

#[test]
fn every_reference_file_reads_into_its_model_and_back_unchanged() {
    let files = reference();
    let mut seen = BTreeMap::<&str, usize>::new();
    for (path, doc) in &files {
        let schema = doc["schema"].as_str().unwrap_or("");
        let back = match schema {
            schema::MEASURED => round_trip::<Measured>(doc),
            schema::CALLERS => round_trip::<Corpus>(doc),
            schema::HARDWARE => round_trip::<Hardware>(doc),
            other => panic!("{path}: a schema no model reads: {other:?}"),
        };
        let back = back.unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(back == *doc, "{path}: the model lost or changed something");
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

/// The reference files are what the validator accepts: the models are held to valid files.
#[test]
fn every_reference_file_is_valid() {
    for (path, doc) in reference() {
        let faults = if doc["schema"] == schema::HARDWARE {
            let firmware = path
                .strip_prefix("measured/firmware/")
                .and_then(|p| p.split('/').next())
                .unwrap_or(measured::REFERENCE);
            validate::hardware::validate_at(&doc, firmware)
        } else if doc["schema"] == schema::CALLERS {
            validate::check_corpus(&doc)
        } else {
            validate::check_value(&doc, true)
        };
        assert_eq!(faults, Vec::new(), "{path}");
    }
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
