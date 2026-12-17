// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library shipped as more than one image (ps4-abi ABI-149), on a synthetic pair: tiny.c built twice by
//! tests/support/sce_module.rs (-DTINY_VERSIONS), the second with one argument more in sceTinyGrows
//! and an export of its own, sceTinyAddedLater (-DTINY_VERSIONS_NEWER). The base image is laid out
//! as the store lays out a module, and the second beside it under another name, as
//! libSceGnmDriverForNeoMode.sprx lies beside libSceGnmDriver.sprx.
//!
//! Every behaviour is paired with its control: the planted difference is recorded as one and the
//! base image's facts are unchanged; the same image twice differs nowhere.

use std::path::PathBuf;
use std::sync::OnceLock;

use atlas_format::validate::check_value;
use atlas_measure::ingest::{ingest, Options};
use atlas_shared::nid;
use serde_json::{json, Value};

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const LATER: &str = "sceTinyAddedLater";
const NEO: &str = "libSceTinyForNeoMode.sprx";

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Self {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

/// The base build (3 arguments, no sceTinyAddedLater) and the other (4, and the extra export).
fn modules() -> &'static (Vec<u8>, Vec<u8>) {
    static MODULES: OnceLock<(Vec<u8>, Vec<u8>)> = OnceLock::new();
    MODULES.get_or_init(|| {
        let scratch = Scratch::new("build");
        let base = atlas_testkit::sce::build_exporting(
            &scratch.join("base"),
            &["-DTINY_VERSIONS"],
            &[GROWS],
        )
        .expect("the base tiny.c");
        let other = atlas_testkit::sce::build_exporting(
            &scratch.join("other"),
            &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
            &[GROWS, LATER],
        )
        .expect("the other tiny.c");
        (
            std::fs::read(base).expect("read"),
            std::fs::read(other).expect("read"),
        )
    })
}

/// `base` and `other` laid out as the store lays out /system/common/lib, the base measured with the
/// other beside it.
fn measure(dir: &Scratch, base: &[u8], other: &[u8]) -> Value {
    measure_as(dir, base, other, NEO, false)
}

/// As [`measure`], the other image named `name`, given as a system image (ps4-abi ABI-154) where `system`.
fn measure_as(dir: &Scratch, base: &[u8], other: &[u8], name: &str, system: bool) -> Value {
    let lib = dir.join("ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::write(lib.join("libSceTiny.sprx"), base).expect("write");
    std::fs::write(lib.join(name), other).expect("write");
    let (other_images, system_images) = if system {
        (Vec::new(), vec![lib.join(name)])
    } else {
        (vec![lib.join(name)], Vec::new())
    };
    let options = Options {
        library: LIBRARY.into(),
        other_images,
        system_images,
        ..Options::default()
    };
    ingest(&lib.join("libSceTiny.sprx"), &options).expect("the ingest runs")
}

fn verdict<'d>(doc: &'d Value, name: &str) -> &'d Value {
    &doc["functions"][nid(name)]["other_images"][NEO]
}

/// AC1, AC4, AC5: the other image is recorded with its path and sha256, each function's facts are
/// compared, the planted difference is recorded as one and never merged, and the export only the
/// other image has is recorded with that image.
#[test]
fn a_second_image_is_compared_fact_by_fact_and_its_differences_kept_apart() {
    let (base, other) = modules();
    let dir = Scratch::new("pair");
    let doc = measure(&dir, base, other);
    assert!(
        check_value(&doc, true).is_empty(),
        "{:#?}",
        check_value(&doc, true)
    );
    let image = &doc["other_images"][NEO];
    assert_eq!(NEO, image["name"]);
    assert_eq!(
        "/system/common/lib/libSceTinyForNeoMode.sprx",
        image["source_path"]
    );
    assert_eq!(atlas_shared::sha256(other), image["sha256"]);
    assert_eq!(
        "libSceTiny.sprx", doc["image"]["name"],
        "the file speaks for the base image"
    );
    // The planted difference: recorded as one, the base image's floor unchanged.
    let grows = verdict(&doc, GROWS);
    assert_eq!(false, grows["equal"], "{grows}");
    assert!(
        grows["differs"]
            .as_array()
            .expect("differs")
            .iter()
            .any(|d| d == "arity floor 4 (declared: 3)"),
        "{grows}"
    );
    assert_eq!(3, doc["functions"][nid(GROWS)]["arity"]["floor"]["value"]);
    // Its control: a function both builds share is the same.
    assert_eq!(json!({"equal": true}), *verdict(&doc, "fnNoGapArg"));
    // The export only the other image has, with the image it is in.
    let later = &doc["functions"][nid(LATER)];
    assert_eq!(NEO, later["only_in"], "{later}");
    assert!(later["other_images"].is_null());
    // The same pair the other way round: the base's export is absent from the other image.
    let dir = Scratch::new("swapped");
    let swapped = measure(&dir, other, base);
    let back = swapped["functions"][nid(LATER)]["other_images"][NEO].clone();
    assert_eq!(json!({"exported": false}), back);
    assert!(check_value(&swapped, true).is_empty());
}

/// The control of the comparison: the same image twice differs nowhere.
#[test]
fn the_same_image_twice_differs_nowhere() {
    let (base, _) = modules();
    let dir = Scratch::new("twice");
    let doc = measure(&dir, base, base);
    for (nid, record) in doc["functions"].as_object().expect("functions") {
        assert_eq!(json!({"equal": true}), record["other_images"][NEO], "{nid}");
    }
    for (key, record) in doc["structures"].as_object().expect("structures") {
        if record["accesses"].as_array().is_some_and(|a| !a.is_empty()) {
            assert_eq!(json!({"equal": true}), record["other_images"][NEO], "{key}");
        }
    }
}

/// A verdict is refused when it names no listed image, or says it differs without saying what.
#[test]
fn a_verdict_that_hides_its_difference_is_refused() {
    let (base, other) = modules();
    let dir = Scratch::new("refused");
    let doc = measure(&dir, base, other);
    let codes = |d: &Value| -> Vec<&'static str> {
        check_value(d, true).into_iter().map(|f| f.code).collect()
    };
    let mut bare = doc.clone();
    bare["functions"][nid(GROWS)]["other_images"][NEO] = json!({"equal": false});
    assert_eq!(vec!["bad-verdict"], codes(&bare));
    let mut stranger = doc.clone();
    stranger["other_images"]
        .as_object_mut()
        .expect("other_images")
        .remove(NEO);
    assert!(codes(&stranger).contains(&"unknown-image"));
    // A difference merged into the base facts is what this refuses to hide: the floor stays 3.
    assert_eq!(3, doc["functions"][nid(GROWS)]["arity"]["floor"]["value"]);
}

// --- ps4-abi ABI-154: a system image, and what only it exports --------------------------------------------

const SYS: &str = "libSceTiny_sys.sprx";

/// A role that is neither is refused.
#[test]
fn an_other_image_without_a_known_role_is_refused() {
    let (base, other) = modules();
    let dir = Scratch::new("role");
    let mut doc = measure_as(&dir, base, other, SYS, true);
    doc["other_images"][SYS]["role"] = json!("app");
    let codes: Vec<&str> = check_value(&doc, true)
        .into_iter()
        .map(|f| f.code)
        .collect();
    assert_eq!(vec!["bad-role"], codes);
}

/// A library the base image does not export, and a system image does (libkernel_devtoollog): it is
/// measured from the system image, the file speaks for the base, and every record is only there. The
/// control: without the system image the ingest refuses the library.
#[test]
fn a_library_only_a_system_image_ships_is_measured_there() {
    let dir = Scratch::new("elsewhere");
    let built = atlas_testkit::sce::build_exporting_as(
        &dir.join("build"),
        &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
        &[GROWS, LATER],
        "libSceTinySys",
    )
    .expect("the system tiny.c");
    let (base, _) = modules();
    let lib = dir.join("ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::write(lib.join("libSceTiny.sprx"), base).expect("write");
    std::fs::copy(&built, lib.join(SYS)).expect("copy");
    let options = Options {
        library: "libSceTinySys".into(),
        system_images: vec![lib.join(SYS)],
        ..Options::default()
    };
    let doc = ingest(&lib.join("libSceTiny.sprx"), &options).expect("the ingest runs");
    assert!(
        check_value(&doc, true).is_empty(),
        "{:#?}",
        check_value(&doc, true)
    );
    assert_eq!("libSceTiny.sprx", doc["image"]["name"]);
    assert_eq!(atlas_shared::sha256(base), doc["image"]["sha256"]);
    assert_eq!("system", doc["other_images"][SYS]["role"]);
    let functions = doc["functions"].as_object().expect("functions");
    assert!(functions.contains_key(&nid(LATER)));
    assert!(functions.values().all(|r| r["only_in"] == SYS));
    // The control: the base image alone does not export the library.
    let alone = Options {
        system_images: Vec::new(),
        ..options
    };
    assert!(ingest(&lib.join("libSceTiny.sprx"), &alone).is_err());
}

// --- atlas-generate's recorded measurements (ATL-5.9) ----------------------------------------------

/// `doc` cut as the recordings were: to the recording's top-level keys, functions and layouts, and
/// only the measuring tool's digest and note allowed to differ. The executor revision is checked.
fn cut_like(mut doc: Value, like: &Value) -> Value {
    let top = like.as_object().expect("an object");
    doc.as_object_mut()
        .expect("an object")
        .retain(|k, _| top.contains_key(k));
    for key in ["functions", "structures"] {
        let keep = like[key].as_object().expect(key);
        doc[key]
            .as_object_mut()
            .expect(key)
            .retain(|k, _| keep.contains_key(k));
    }
    doc["tools"][0] = like["tools"][0].clone();
    doc
}

/// atlas-generate's tests read three measurements regenerated by `cargo xtask record`
/// over the builds above (its tests/recorded/images-*.json): the other image as a variant, as a
/// system image, and libSceTinySys, which only the system image exports.
/// This ingest, cut the same way, gives each back but for the measuring digest.
/// The control: the variant's measurement is not the
/// system image's recording, which differs from it in the role alone.
#[test]
fn atlas_generates_recorded_measurements_are_what_this_ingest_gives() {
    recorded_measurements(false);
}

#[test]
#[ignore = "writes synthetic recordings: cargo xtask record"]
fn record_synthetic_measurements() {
    assert_eq!(
        std::env::var("ORBATLAS_RECORD").as_deref(),
        Ok("synthetic-measurements")
    );
    recorded_measurements(true);
}

fn recorded_measurements(write: bool) {
    // Accept the historical schema spelling as well (decision-11).
    let read = |text: &str| -> Value {
        serde_json::from_str(&atlas_testkit::rename::renamed(text)).expect("recorded JSON")
    };
    let variant = read(include_str!(
        "../../atlas-generate/tests/recorded/images-variant.json"
    ));
    let system = read(include_str!(
        "../../atlas-generate/tests/recorded/images-system.json"
    ));
    let elsewhere = read(include_str!(
        "../../atlas-generate/tests/recorded/images-elsewhere.json"
    ));
    let (base, other) = modules();
    let dir = Scratch::new("recorded");
    let as_variant = measure_as(&dir, base, other, NEO, false);
    check_or_record("variant", &as_variant, &variant, write);
    let dir = Scratch::new("recorded-system");
    let as_system = measure_as(&dir, base, other, SYS, true);
    check_or_record("system", &as_system, &system, write);
    let dir = Scratch::new("recorded-elsewhere");
    let built = atlas_testkit::sce::build_exporting_as(
        &dir.join("build"),
        &["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"],
        &[GROWS, LATER],
        "libSceTinySys",
    )
    .expect("the system tiny.c");
    let lib = dir.join("ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::write(lib.join("libSceTiny.sprx"), base).expect("write");
    std::fs::copy(&built, lib.join(SYS)).expect("copy");
    let options = Options {
        library: "libSceTinySys".into(),
        system_images: vec![lib.join(SYS)],
        ..Options::default()
    };
    let doc = ingest(&lib.join("libSceTiny.sprx"), &options).expect("the ingest runs");
    check_or_record("elsewhere", &doc, &elsewhere, write);
    // The control.
    assert!(cut_like(as_variant, &system) != system);
}

fn check_or_record(name: &str, doc: &Value, want: &Value, write: bool) {
    let mut projected = cut_like(doc.clone(), want);
    if write {
        projected["tools"] = doc["tools"].clone();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../atlas-generate/tests/recorded/images-{name}.json"
        ));
        let mut text = Vec::new();
        let formatter = serde_json::ser::PrettyFormatter::with_indent(b" ");
        let mut serializer = serde_json::Serializer::with_formatter(&mut text, formatter);
        serde::Serialize::serialize(&projected, &mut serializer).expect("serialize measurement");
        std::fs::write(path, text).expect("write synthetic measurement");
    } else {
        assert_eq!(&projected, want, "{name}");
        // The measuring digest may differ; a missing executor revision may not.
        projected["tools"][1]["revision"] = Value::Null;
        assert_ne!(&projected, want);
    }
}
