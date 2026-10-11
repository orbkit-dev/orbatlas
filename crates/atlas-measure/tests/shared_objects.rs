// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-48 AC1: a caller passing one object to two imports in one run is recorded on both layouts,
//! with its call sites. tiny.c built with `TINY_SHARED_CALLER` has the caller, `tiny_opens_one`,
//! and the control, `tiny_opens_two`, which passes one object to each import. Both imports are named
//! by NIDs this test chose, as its own library's.

use std::collections::BTreeSet;
use std::path::PathBuf;

use atlas_measure::ceilings::{sweep, Corpus, Site};
use atlas_probe::ProbeConfig;
use atlas_shared::nid;
use serde_json::{json, Map, Value};

const LIBRARY: &str = "libSceTiny";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The caller module built and swept for the two imports: the scratch it lies in, and every site.
fn swept() -> (Scratch, Vec<Site>) {
    let dir = std::env::temp_dir().join(format!("ps4-abi-shared-{}", std::process::id()));
    let scratch = Scratch(dir.clone());
    let (init, open) = (nid("sceTinyParamInit"), nid("sceTinyOpen"));
    let module = atlas_testkit::sce::build(
        &dir.join("build"),
        &[
            "-DTINY_SHARED_CALLER",
            // The call sites' containing functions are read from the unwind table's index.
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            &format!("-DTINY_INIT_SYM=\"{init}#A#A\""),
            &format!("-DTINY_OPEN_SYM=\"{open}#A#A\""),
        ],
    )
    .expect("tiny.c builds with the caller");
    let images = dir.join("callers/app");
    std::fs::create_dir_all(&images).expect("mkdir");
    std::fs::copy(module, images.join("eboot.bin")).expect("copy");
    let corpus = Corpus::scan(&dir.join("callers"), "tiny's own callers").expect("scans");
    let targets: BTreeSet<String> = [init, open].into();
    let swept = sweep(LIBRARY, &targets, &corpus, &ProbeConfig::default());
    assert!(swept.problems.is_empty(), "{:?}", swept.problems);
    assert!(swept.incomplete.is_empty(), "{:?}", swept.incomplete);
    (scratch, swept.sites)
}

/// Each function's floor, as the ingest measured it: init takes one argument, open two.
fn floors(init: u64, open: u64) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(
        nid("sceTinyParamInit"),
        json!({"arity": {"floor": {"value": init}}}),
    );
    m.insert(
        nid("sceTinyOpen"),
        json!({"arity": {"floor": {"value": open}}}),
    );
    m
}

fn corpus() -> Corpus {
    Corpus {
        images: Vec::new(),
        root: PathBuf::new(),
        name: "tiny's own callers".into(),
        progress: false,
        cache: None,
        platform: atlas_image::sce::Platform::Ps4,
    }
}

#[test]
fn one_buffer_passed_to_two_imports_is_recorded_on_both_and_two_buffers_are_not() {
    let (_scratch, sites) = swept();
    let (init, open) = (nid("sceTinyParamInit"), nid("sceTinyOpen"));
    // Four calls, two in each caller, all reached.
    assert_eq!(4, sites.len(), "{sites:#?}");
    assert!(sites.iter().all(Site::reached), "{sites:#?}");
    let functions: BTreeSet<u64> = sites.iter().map(|s| s.function).collect();
    assert_eq!(2, functions.len());
    // In one caller both calls share the object; in the control neither does.
    let sharing: Vec<&Site> = sites.iter().filter(|s| !s.shared.is_empty()).collect();
    assert_eq!(2, sharing.len(), "{sites:#?}");
    assert_eq!(sharing[0].function, sharing[1].function);
    let by_nid = |n: &str| {
        sharing
            .iter()
            .find(|s| s.nid == n)
            .copied()
            .expect("a site")
    };
    let (i, o) = (by_nid(&init), by_nid(&open));
    assert_eq!(1, i.shared.len(), "{:?}", i.shared);
    let s = &i.shared[0];
    assert_eq!(
        (0, open.as_str(), 1, o.at, "stack"),
        (
            s.position,
            s.nid.as_str(),
            s.other_position,
            s.other_at,
            s.region.as_str()
        )
    );
    assert_eq!(1, o.shared.len(), "{:?}", o.shared);
    assert_eq!(
        (1, init.as_str(), 0, i.at),
        (
            o.shared[0].position,
            o.shared[0].nid.as_str(),
            o.shared[0].other_position,
            o.shared[0].other_at
        )
    );

    // What measured/ records: the pair on both layouts, each naming the other and the call sites.
    let mut structures = Map::new();
    atlas_measure::ingest::apply_shared_objects(
        &mut structures,
        &floors(1, 2),
        &sites,
        LIBRARY,
        &corpus(),
    );
    let init_key = format!("{LIBRARY}:{init}:arg0");
    let open_key = format!("{LIBRARY}:{open}:arg1");
    assert_eq!(
        BTreeSet::from([init_key.clone(), open_key.clone()]),
        structures.keys().cloned().collect::<BTreeSet<_>>()
    );
    let with = &structures[&init_key]["shared_objects"]["with"];
    assert_eq!(json!(open_key), with[0]["key"]);
    assert_eq!(json!(1), with[0]["sites"]);
    assert_eq!(json!(i.id()), with[0]["call_sites"][0]["caller"]);
    assert_eq!(json!(o.id()), with[0]["call_sites"][0]["other"]);
    assert_eq!(
        json!(init_key),
        structures[&open_key]["shared_objects"]["with"][0]["key"]
    );
    // The file is valid with it: a measured document around these records.
    let doc = json!({
        "schema": "ps4-abi/4", "library": LIBRARY, "module": LIBRARY,
        "image": {"name": "tiny.oelf", "source_path": "/tiny.oelf", "sha256": "0".repeat(64),
                  "firmware": "1.00"},
        "tools": [{"name": "a test", "revision": format!("sha256:{}", "0".repeat(64)),
                   "note": "records made by a test"}],
        "pins": [], "functions": {}, "structures": structures,
    });
    let shared_faults = |doc: &Value| -> Vec<String> {
        atlas_format::validate::check_value(doc, false)
            .into_iter()
            .filter(|f| f.at.contains("shared_objects"))
            .map(|f| format!("{}: {}", f.at, f.code))
            .collect()
    };
    assert_eq!(Vec::<String>::new(), shared_faults(&doc));
    // The validator's control: a pair naming its own layout, and a count below what is listed.
    let mut wrong = doc.clone();
    wrong["structures"][&init_key]["shared_objects"]["with"][0]["key"] = json!(init_key);
    wrong["structures"][&open_key]["shared_objects"]["with"][0]["sites"] = json!(0);
    let faults = shared_faults(&wrong);
    for at in [
        format!("{init_key}.shared_objects.with[0].key"),
        format!("{open_key}.shared_objects.with[0].sites"),
        format!("{open_key}.shared_objects.with[0].call_sites"),
    ] {
        assert!(faults.iter().any(|f| f.contains(&at)), "{at}: {faults:?}");
    }

    // The control on the floor: open measured to take one argument, so its second register is no
    // argument, and nothing is recorded.
    let mut structures = Map::new();
    atlas_measure::ingest::apply_shared_objects(
        &mut structures,
        &floors(1, 1),
        &sites,
        LIBRARY,
        &corpus(),
    );
    assert!(structures.is_empty(), "{structures:#?}");
}
