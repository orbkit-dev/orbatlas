// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! include/orbis/availability.json held to measured/ (ps4-abi ABI-118, decision-29 §4): the committed file
//! against the one reference root, and every key against a synthetic second firmware (tiny.c built
//! twice, -DTINY_VERSIONS, as atlas-choices' recorded measurements hold it), each with a planted control: an
//! export missing from the older root, a behaviour difference, and arms made identical or different.

use std::path::PathBuf;
use std::sync::OnceLock;

mod support;

use atlas_format::firmware;
use atlas_generate::availability::{self, availability};
use atlas_generate::roots;
use serde_json::Value;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const LATER: &str = "sceTinyAddedLater";
const GATE: &str = "sceTinySdkGate";

fn root() -> PathBuf {
    support::root().to_path_buf()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-availability-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
    fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

// --- the committed file, over the one reference root ------------------------------------------------

fn committed() -> Value {
    let roots = roots::of_platform(
        &root().join("measured"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("roots");
    let doc = availability(
        &roots,
        &atlas_generate::generate::measured_libraries(&root().join("measured")),
        Some(&root().join("external/ps4libdoc")),
        firmware::ROWS,
        "ps4",
    )
    .expect("availability");
    // The committed file as orbatlas writes it (decision-11).
    let on_disk: Value = serde_json::from_str(&atlas_testkit::rename::renamed_output(
        &std::fs::read_to_string(root().join("include/orbis/availability.json"))
            .expect("include/orbis/availability.json"),
    ))
    .expect("JSON");
    assert_eq!(on_disk, doc, "the committed file is the generator's");
    doc
}

fn measured(library: &str) -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(root().join(format!("measured/{library}.json")))
            .expect("committed"),
    )
    .expect("JSON")
}

/// With one root, every export exists since 11.00 and is as declared since 11.00; ps4libdoc's range
/// sits in its own key; every measured export is listed and nothing else.
#[test]
fn with_one_root_every_export_is_since_the_reference() {
    let doc = committed();
    assert_eq!(availability::SCHEMA, doc["schema"]);
    assert_eq!("11.00", doc["declared"]);
    let libraries = doc["libraries"].as_object().expect("libraries");
    assert_eq!(
        atlas_generate::generate::measured_libraries(&root().join("measured")),
        libraries.keys().cloned().collect::<Vec<_>>()
    );
    for (library, lib) in libraries {
        let m = measured(library);
        let exports = lib["exports"].as_object().expect("exports");
        let nids: Vec<&String> = m["functions"]
            .as_object()
            .expect("functions")
            .keys()
            .collect();
        assert_eq!(nids, exports.keys().collect::<Vec<_>>(), "{library}");
        assert_eq!(m["image"]["sha256"], lib["images"]["11.00"]["sha256"]);
        for (nid, e) in exports {
            assert_eq!("11.00", e["exists_since"]["firmware"], "{library} {nid}");
            assert_eq!(
                format!("measured/{library}.json"),
                e["exists_since"]["image"],
                "{library} {nid}"
            );
            assert_eq!("11.00", e["as_declared_since"], "{library} {nid}");
            assert_eq!(
                Value::Null,
                e["sdk_since"],
                "the reference row states no SDK"
            );
            assert!(e.get("absent_in").is_none() && e["differs"] == serde_json::json!([]));
            // Held to the record's own gates: each threshold, and for one gate its arms' differs.
            let g = &m["functions"][nid]["sdk_gates"];
            let thresholds: Vec<&Value> = g["gates"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| &x["threshold"])
                .collect();
            let listed: Vec<&Value> = e["gates"]
                .as_array()
                .expect("gates")
                .iter()
                .map(|x| &x["threshold"])
                .collect();
            assert_eq!(thresholds, listed, "{library} {nid}");
            if thresholds.len() == 1 {
                let differs = !g["differs"].as_array().expect("differs").is_empty();
                assert_eq!(
                    Value::Bool(differs),
                    e["gates"][0]["arms_differ"],
                    "{library} {nid}"
                );
            }
        }
    }
    // ps4libdoc's name and range, apart from what is measured.
    let modlist =
        &doc["libraries"]["libkernel"]["exports"][atlas_shared::nid("sceKernelGetModuleList")];
    assert_eq!("sceKernelGetModuleList", modlist["ps4libdoc"]["name"]);
    assert!(modlist["ps4libdoc"]["firmware"].is_string(), "{modlist}");
}

/// sceKernelGetModuleList's gate (ps4-abi ABI-85, ABI-112): 592 below 0x05000000, 659 from it.
#[test]
fn the_module_list_gate_is_listed_with_its_measured_arms() {
    let doc = committed();
    let e = &doc["libraries"]["libkernel"]["exports"][atlas_shared::nid("sceKernelGetModuleList")];
    assert_eq!(
        serde_json::json!([{
            "threshold": "0x05000000",
            "at": "0x2c7f3",
            "in": "0x2c7b0",
            "arms_differ": true,
            "what": ["stub_calls [592] below 0x05000000, [659] from it"],
        }]),
        e["gates"]
    );
    let m = measured("libkernel");
    assert_eq!(
        serde_json::json!(["stub_calls"]),
        m["functions"][atlas_shared::nid("sceKernelGetModuleList")]["sdk_gates"]["differs"]
    );
}

// --- a synthetic second firmware -----------------------------------------------------------------

/// The older build (sceTinyGrows 3 arguments, no sceTinyAddedLater) as 9.00, and the newer as
/// 11.00: atlas-choices' recorded measurements (its tests/recorded/, ps4-abi's ingest at digest
/// 559afa7d over tiny.c), read from there rather than copied. The ingest is atlas-measure's.
fn docs() -> &'static (Value, Value) {
    static DOCS: OnceLock<(Value, Value)> = OnceLock::new();
    DOCS.get_or_init(|| {
        let read = |text: &str| serde_json::from_str(text).expect("recorded JSON");
        (
            read(include_str!(
                "../../atlas-choices/tests/recorded/tiny-9.00.json"
            )),
            read(include_str!(
                "../../atlas-choices/tests/recorded/tiny-11.00.json"
            )),
        )
    })
}

/// The availability of libSceTiny over `newer` at 11.00 and, if given, `older` at 9.00.
fn over(newer: &Value, older: Option<&Value>) -> Value {
    let s = Scratch::new("roots");
    std::fs::create_dir_all(s.join("measured")).expect("mkdir");
    std::fs::write(
        s.join(&format!("measured/{LIBRARY}.json")),
        newer.to_string(),
    )
    .expect("write");
    if let Some(older) = older {
        std::fs::create_dir_all(s.join("measured/firmware/9.00")).expect("mkdir");
        std::fs::write(
            s.join(&format!("measured/firmware/9.00/{LIBRARY}.json")),
            older.to_string(),
        )
        .expect("write");
    }
    let roots = roots::of_platform(&s.join("measured"), atlas_format::conventions::REFERENCE)
        .expect("roots");
    let doc =
        availability(&roots, &[LIBRARY.into()], None, firmware::ROWS, "ps4").expect("availability");
    // The rendering is the document, one export a line.
    let rendered = availability::render(&doc);
    assert_eq!(doc, serde_json::from_str::<Value>(&rendered).expect("JSON"));
    doc
}

fn export<'d>(doc: &'d Value, name: &str) -> &'d Value {
    &doc["libraries"][LIBRARY]["exports"][atlas_shared::nid(name)]
}

#[test]
fn an_export_the_older_root_lacks_exists_since_the_newer() {
    let (older, newer) = docs();
    let doc = over(newer, Some(older));
    assert_eq!(
        serde_json::json!(["9.00", "11.00"]),
        doc["roots"]
            .as_array()
            .map(|r| r.iter().map(|x| x["firmware"].clone()).collect::<Vec<_>>())
            .map(Value::from)
            .expect("roots")
    );
    let later = export(&doc, LATER);
    assert_eq!("11.00", later["exists_since"]["firmware"]);
    assert_eq!(serde_json::json!(["9.00"]), later["absent_in"]);
    assert_eq!("11.00", later["as_declared_since"]);
    // The control: an export both roots have exists since the older, cited by its root's path.
    let gate = export(&doc, GATE);
    assert_eq!(
        serde_json::json!({"firmware": "9.00", "image": "measured/firmware/9.00/libSceTiny.json"}),
        gate["exists_since"]
    );
    assert!(gate.get("absent_in").is_none());
    assert_eq!("9.00", doc["lowest_measured"]);
}

#[test]
fn a_behaviour_difference_moves_as_declared_since_above_exists_since() {
    let (older, newer) = docs();
    let doc = over(newer, Some(older));
    let grows = export(&doc, GROWS);
    assert_eq!("9.00", grows["exists_since"]["firmware"]);
    assert_eq!("11.00", grows["as_declared_since"]);
    assert_eq!(
        serde_json::json!([{"firmware": "9.00", "what": "arity floor 3 (declared: 4)"}]),
        grows["differs"]
    );
    // The control: where the roots agree, the two are equal and nothing differs.
    let gate = export(&doc, GATE);
    assert_eq!("9.00", gate["as_declared_since"]);
    assert_eq!(serde_json::json!([]), gate["differs"]);
    // And with the one root, both are 11.00.
    let alone = over(newer, None);
    assert_eq!("11.00", export(&alone, GROWS)["exists_since"]["firmware"]);
    assert_eq!("11.00", export(&alone, GROWS)["as_declared_since"]);
}

/// `doc` with sceTinySdkGate's lower arm given the upper arm's facts, and then `edit` applied to the
/// lower arm; `differs` recomputed as the ingest writes it.
fn planted(doc: &Value, edit: impl Fn(&mut Value)) -> Value {
    let mut d = doc.clone();
    let g = &mut d["functions"][atlas_shared::nid(GATE)]["sdk_gates"];
    let upper = g["arms"][1].clone();
    for key in ["floor", "syscalls", "stub_calls", "end"] {
        g["arms"][0][key] = upper[key].clone();
    }
    edit(&mut g["arms"][0]);
    let differs: Vec<&str> = ["floor", "syscalls", "stub_calls", "end"]
        .into_iter()
        .filter(|k| g["arms"][0][*k] != g["arms"][1][*k])
        .collect();
    g["differs"] = serde_json::json!(differs);
    d
}

#[test]
fn arms_differ_follows_the_arms_measured_facts() {
    let (_, newer) = docs();
    // As built: 592 and no floor below 0x05000000, 659 and a floor of 2 from it.
    let gate = export(&over(newer, None), GATE)["gates"][0].clone();
    assert_eq!("0x05000000", gate["threshold"]);
    assert_eq!(Value::Bool(true), gate["arms_differ"]);
    let what: Vec<&str> = gate["what"]
        .as_array()
        .expect("what")
        .iter()
        .map(|w| w.as_str().expect("a string"))
        .collect();
    // The floor, null below, is missing coverage and not a difference (owner, 2026-09-27).
    assert_eq!(2, what.len(), "{what:?}");
    assert!(what[0].starts_with("syscalls [592] below"), "{what:?}");
    assert!(what[1].starts_with("stub_calls [592] below"), "{what:?}");

    // The control: the arms planted identical, and the gate does not raise a minimum.
    let same = planted(newer, |_| {});
    let gate = export(&over(&same, None), GATE)["gates"][0].clone();
    assert_eq!(Value::Bool(false), gate["arms_differ"]);
    assert!(gate.get("what").is_none(), "{gate}");
    // A planted difference in one fact alone is listed alone.
    let ends = planted(newer, |arm| arm["end"] = Value::from("fault at 0x0"));
    let gate = export(&over(&ends, None), GATE)["gates"][0].clone();
    assert_eq!(Value::Bool(true), gate["arms_differ"]);
    assert_eq!(1, gate["what"].as_array().expect("what").len(), "{gate}");
    assert!(
        gate["what"][0]
            .as_str()
            .expect("what")
            .starts_with("end \"fault at 0x0\" below"),
        "{gate}"
    );
}
