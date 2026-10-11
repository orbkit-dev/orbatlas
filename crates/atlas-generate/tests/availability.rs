// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! include/orbis/availability.json held to measured/ (ps4-abi ABI-118, decision-29 §4): the file
//! generated from orbdata's HEAD held to a rule over every measured export (decision-22), and every
//! key against a synthetic second firmware (tiny.c built twice, -DTINY_VERSIONS, as atlas-choices'
//! recorded measurements hold it), each with a planted control: an export missing from the older
//! root, a behaviour difference, arms made identical or different, and ps4libdoc's range from a
//! module table written for the test.

use std::path::PathBuf;
use std::sync::OnceLock;

mod support;

use atlas_format::firmware;
use atlas_generate::availability::{self, availability};
use atlas_generate::roots;
use serde_json::{json, Value};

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

// --- the file generated from orbdata's HEAD: a rule over every export -----------------------------

/// The availability of the data at `root`, as `generate` writes it beside the headers.
fn of(root: &std::path::Path) -> (Value, Vec<roots::Root>) {
    let roots = roots::of_platform(&root.join("measured"), atlas_format::conventions::REFERENCE)
        .expect("roots");
    let newest = roots.last().expect("a root").dir.clone();
    let doc = availability(
        &roots,
        &atlas_generate::generate::measured_libraries(&newest),
        Some(&root.join("external/ps4libdoc")),
        firmware::ROWS,
        "ps4",
    )
    .expect("availability");
    (doc, roots)
}

/// What is wrong with `doc`, the availability of the data at `root` over `roots`: a library of the
/// newest root's measured/ it lists otherwise, an export it adds or leaves out, an image other than
/// the measured one at the newest firmware, an `exists_since` at a firmware no root measures, or
/// a gate other than the record's own.
fn faults(doc: &Value, roots: &[roots::Root]) -> Vec<String> {
    let mut out = Vec::new();
    let newest = roots.last().expect("a root");
    let firmwares: Vec<&str> = roots.iter().map(|r| r.firmware.as_str()).collect();
    let measured = atlas_generate::generate::measured_libraries(&newest.dir);
    let libraries = doc["libraries"].as_object().cloned().unwrap_or_default();
    if measured != libraries.keys().cloned().collect::<Vec<_>>() {
        out.push(format!(
            "libraries: {:?}",
            libraries.keys().collect::<Vec<_>>()
        ));
    }
    for (library, lib) in &libraries {
        let Ok(m) = atlas_generate::generate::measured_for(&newest.dir, library) else {
            out.push(format!("{library}: not measured"));
            continue;
        };
        let exports = lib["exports"].as_object().cloned().unwrap_or_default();
        let nids: Vec<&String> = m["functions"]
            .as_object()
            .map(|f| f.keys().collect())
            .unwrap_or_default();
        if nids != exports.keys().collect::<Vec<_>>() {
            out.push(format!("{library}: the exports"));
        }
        if m["image"]["sha256"] != lib["images"][&newest.firmware]["sha256"] {
            out.push(format!("{library}: the image at {}", newest.firmware));
        }
        for (nid, e) in &exports {
            let since = e["exists_since"]["firmware"].as_str().unwrap_or("");
            if !firmwares.contains(&since) {
                out.push(format!("{library} {nid}: exists since {since}"));
            }
            let thresholds: Vec<&Value> = m["functions"][nid]["sdk_gates"]["gates"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| &x["threshold"])
                .collect();
            let listed: Vec<&Value> = e["gates"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|x| &x["threshold"])
                .collect();
            if thresholds != listed {
                out.push(format!("{library} {nid}: the gates"));
            }
        }
    }
    out
}

/// decision-22, a rule over orbdata's HEAD: the availability generated from it lists every
/// measured export of the newest root and nothing else, each since a firmware a root measures, the
/// image the newest root measured, and each export's own gates; include/orbis/availability.json
/// beside the headers is that document. The control: a planted export, a planted gate and an export
/// taken away are each found.
#[test]
fn every_measured_export_is_listed_with_its_measured_facts() {
    let (doc, roots) = of(&root());
    assert_eq!(availability::SCHEMA, doc["schema"]);
    let on_disk: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("include/orbis/availability.json"))
            .expect("include/orbis/availability.json"),
    )
    .expect("JSON");
    assert_eq!(
        on_disk, doc,
        "the file beside the headers is the generator's"
    );
    assert_eq!(Vec::<String>::new(), faults(&doc, &roots));

    let (library, lib) = doc["libraries"]
        .as_object()
        .and_then(|l| l.iter().next())
        .map(|(k, v)| (k.clone(), v.clone()))
        .expect("a library");
    let first = lib["exports"]
        .as_object()
        .and_then(|e| e.keys().next().cloned())
        .expect("an export");
    let mut planted = doc.clone();
    planted["libraries"][&library]["exports"]["AAAAAAAAAAA"] = json!({});
    assert!(!faults(&planted, &roots).is_empty(), "a planted export");
    let mut gated = doc.clone();
    gated["libraries"][&library]["exports"][&first]["gates"] = json!([{"threshold": "0x01000000"}]);
    assert!(!faults(&gated, &roots).is_empty(), "a planted gate");
    let mut less = doc;
    less["libraries"][&library]["exports"]
        .as_object_mut()
        .expect("exports")
        .remove(&first);
    assert!(!faults(&less, &roots).is_empty(), "an export taken away");
}

/// ps4libdoc's name and range sit in their own key, apart from what is measured: over tiny's
/// recorded measurement with a module table written for the test that lists sceTinySdkGate from
/// 1.05 to 9.00. The control: an export the table does not list has none.
#[test]
fn ps4libdocs_name_and_range_are_apart_from_what_is_measured() {
    let (_, newer) = docs();
    let s = Scratch::new("ps4libdoc");
    std::fs::create_dir_all(s.join("measured")).expect("mkdir");
    std::fs::write(
        s.join(&format!("measured/{LIBRARY}.json")),
        newer.to_string(),
    )
    .expect("write");
    let source = newer["image"]["source_path"]
        .as_str()
        .expect("a source path");
    let table = s.join(&format!(
        "external/ps4libdoc/{}.json",
        source.trim_start_matches('/')
    ));
    std::fs::create_dir_all(table.parent().expect("a parent")).expect("mkdir");
    std::fs::write(
        &table,
        json!({"libraries": [{"library": LIBRARY, "export": true,
                              "symbols": [[atlas_shared::nid(GATE), "1.05-9.00", GATE]]}]})
        .to_string(),
    )
    .expect("write");
    let (doc, _) = of(&s.0);
    let gate = export(&doc, GATE);
    assert_eq!(GATE, gate["ps4libdoc"]["name"], "{gate}");
    assert_eq!("1.05-9.00", gate["ps4libdoc"]["firmware"], "{gate}");
    assert_eq!("11.00", gate["exists_since"]["firmware"]);
    assert_eq!(Value::Null, export(&doc, GROWS)["ps4libdoc"]);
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
