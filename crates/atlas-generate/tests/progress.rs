// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-104: the completeness model. Every input is written for the tests (decision-22: no
//! entry of orbdata's): libSceIme's measurement (tests/ime) and the test names document, with one
//! thing planted per test; each check is paired with
//! the control that lacks the plant and shows the answer move.

mod ime;
mod support;

use std::collections::BTreeMap;

use atlas_choices::names;
use atlas_choices::names::Kind;
use atlas_external::freebsd_man::{Param, Prototype};
use atlas_generate::progress::{self, Entry, Group, Inputs, Library, Method};
use atlas_shared::nid;
use serde_json::{json, Map, Value};

const PARAM_KEY: &str = "libSceIme:WmYDzdC4EHI:arg0";

struct World {
    measured: Value,
    corpora: Vec<Value>,
    hardware: Option<Value>,
    names: Map<String, Value>,
    pages: Vec<(String, BTreeMap<String, Vec<Prototype>>)>,
}

impl World {
    fn new() -> World {
        let mut measured = ime::measured();
        others(&mut measured);
        let corpora = vec![corpus_calling_update(&measured)];
        let names = names::read(
            &std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
                .expect("the test names document"),
        )
        .expect("a names file");
        World {
            measured,
            corpora,
            hardware: None,
            names,
            pages: Vec::new(),
        }
    }

    fn library(&self) -> Library {
        progress::library(&Inputs {
            measured: &self.measured,
            corpora: &self.corpora,
            hardware: self.hardware.as_ref(),
            names: &self.names,
            known: &BTreeMap::new(),
            pages: &self.pages,
            headers: support::pinned().headers(),
            others: &atlas_generate::flows::Nothing,
        })
    }

    fn function(&mut self, name: &str) -> &mut Map<String, Value> {
        self.names["functions"]
            .as_array_mut()
            .and_then(|f| f.iter_mut().find(|e| e["function"] == name))
            .and_then(Value::as_object_mut)
            .expect("the entry")
    }

    /// Bounds a test writes over one function's measurement: an integer ceiling, and float and
    /// stack ceilings of 0.
    fn bound(&mut self, name: &str, arity: u64) {
        let b = |v: u64| {
            json!({"value": v, "callers": ["test.sprx:fn_0:0x0"], "source": "a test",
                   "assumes": "a test wrote it", "method": "by hand", "task": "ABI-104"})
        };
        let record = &mut self.measured["functions"][nid(name)];
        record["arity"]["ceiling"] = b(arity);
        record["float_arity"] = json!({"ceiling": b(0)});
        record["stack_arity"] = json!({"ceiling": b(0)});
    }
}

/// A record of `name` written for the tests: its address, a 32-bit return, not variadic, and no
/// arity (as a run that reached no argument register leaves it).
fn unbounded(name: &str, address: &str) -> Value {
    json!({"nid": nid(name), "library": "libSceIme", "address": address,
           "returns": [{"by": "instruction", "bits": 32, "at": "0x10", "ret_at": "0x14",
                        "import_value": false, "thread_value": false, "method": "a test",
                        "assumes": "a test", "task": "ABI-18", "source_bits": null}],
           "variadic": {"value": false, "method": "a test", "task": "ABI-6"},
           "assumptions": {"ceiling_from_first_call": null, "import_call_returns": "placeholder"},
           "not_established": {"arity": "written for the tests"}})
}

/// The exports these tests need beside the four the test names document names, laid over
/// libSceIme's measurement written for the tests: sceImeUpdate, which a corpus calls
/// ([`corpus_calling_update`]); InitializeImeModule, exported without the sce prefix; and
/// sceImeKeyboardOpen, an integer and a pointer, whose second parameter reaches a layout that is
/// read and never written ([`STRING_KEY`]).
fn others(measured: &mut Value) {
    let functions = measured["functions"].as_object_mut().expect("functions");
    functions.insert(nid("sceImeUpdate"), unbounded("sceImeUpdate", "0x1600"));
    functions.insert(
        nid("InitializeImeModule"),
        unbounded("InitializeImeModule", "0x1700"),
    );
    let mut keyboard = unbounded("sceImeKeyboardOpen", "0x1800");
    keyboard["arity"] = json!({"floor": {"value": 2, "source": "the callee itself at 0x1800",
        "assumes": "one path", "method": "a test", "task": "ABI-1"}});
    keyboard["classes"] = json!([
        {"position": 0, "class": "int", "method": "a test", "task": "ABI-1"},
        {"position": 1, "class": "pointer", "method": "a test", "task": "ABI-1"}]);
    keyboard["widths"] = json!([
        {"position": 0, "bits": 32, "method": "a test", "task": "ABI-1"},
        {"position": 1, "bits": 64, "method": "a test", "task": "ABI-1"}]);
    functions.insert(nid("sceImeKeyboardOpen"), keyboard);
    measured["structures"][STRING_KEY] = json!({
        "from": {"function_nid": nid("sceImeKeyboardOpen"), "arg": 1},
        "access_extent": {"bytes": 1, "method": "access extent of the accesses above",
                          "assumes": "the object begins there", "task": "ABI-151"},
        "accesses": [{"offset": 0, "width": 1, "access": "read", "zero": null,
                      "evidence": "observed", "at": "0x1810", "method": "a test",
                      "task": "ABI-1"}],
        "holes": [],
        "not_established": {"fields": "written for the tests"}});
}

/// A caller corpus written for the tests, of `measured`'s image, in which one caller calls
/// sceImeUpdate.
fn corpus_calling_update(measured: &Value) -> Value {
    json!({"library": "libSceIme",
           "callee": {"firmware": "11.00", "image_sha256": measured["image"]["sha256"],
                      "measured": "measured/libSceIme.json"},
           "corpus": {"id": "npxs", "images": 1, "name": "a corpus written for the tests"},
           "functions": {nid("sceImeUpdate"): {
               "callers": [{"id": "some.sprx:fn_10:0x20", "image_sha256": "1".repeat(64),
                            "accepted": true, "first_call": true}]}}})
}

fn row<'l>(lib: &'l Library, key: &str) -> &'l Entry {
    let found: Vec<&Entry> = lib.entries.iter().filter(|e| e.row.key == key).collect();
    assert_eq!(1, found.len(), "{key} is one row");
    found[0]
}

fn element<'e>(entry: &'e Entry, what: &str) -> &'e progress::Element {
    entry
        .row
        .progress
        .elements
        .iter()
        .find(|e| e.what == what)
        .unwrap_or_else(|| panic!("{what} in {:?}", entry.row.progress.elements))
}

fn methods(entry: &Entry) -> Vec<&Method> {
    entry
        .row
        .progress
        .missing()
        .flat_map(|e| e.methods.iter())
        .collect()
}

/// A console run of SceImeParam's 96 bytes, planted.
fn console_size() -> Value {
    json!({
        "schema": "ps4-abi-hardware/1",
        "library": "libSceIme",
        "runs": {"planted": {"firmware": "11.00", "harness": {"binary_sha256": "0".repeat(64)}}},
        "structures": {PARAM_KEY: {
            "from": {"function_nid": "WmYDzdC4EHI", "arg": 0},
            "size": {"bytes": 96, "runs": ["planted"], "method": "a test planted it",
                     "assumes": "nothing", "task": "ABI-104"},
            "written": [[0, 96]]
        }}
    })
}

#[test]
fn a_planted_console_size_raises_a_structures_percentage_and_removes_the_two_fills() {
    let mut world = World::new();
    let before = world.library();
    let layout = row(&before, PARAM_KEY);
    assert!(!element(layout, "console size").established);
    assert!(methods(layout).contains(&&Method::ConsoleTwoFills));
    let function = row(&before, &nid("sceImeParamInit"));
    assert!(methods(function).contains(&&Method::ConsoleTwoFills));

    world.hardware = Some(console_size());
    let after = world.library();
    let sized = row(&after, PARAM_KEY);
    assert!(element(sized, "console size").established);
    assert!(!methods(sized).contains(&&Method::ConsoleTwoFills));
    assert!(sized.row.progress.percent() > layout.row.progress.percent());
    assert!(sized.faults.is_empty(), "{:?}", sized.faults);
    let function = row(&after, &nid("sceImeParamInit"));
    assert!(!methods(function).contains(&&Method::ConsoleTwoFills));
}

#[test]
fn the_exact_declaration_is_the_generators_verdict() {
    let mut world = World::new();
    let open = nid("sceImeOpen");
    let lib = world.library();
    let pending = row(&lib, &open);
    let declared = element(pending, "exact declaration");
    assert!(!declared.established);
    assert!(matches!(declared.methods[0], Method::Follows(_)));
    assert!(!element(pending, "integer ceiling").established);

    world.bound("sceImeOpen", 1);
    let lib = world.library();
    let exact = row(&lib, &open);
    assert!(element(exact, "exact declaration").established);
    assert!(element(exact, "integer ceiling").established);
    assert!(element(exact, "exact integer arity").established);
    // The generator agrees, over the same planted bounds.
    let d =
        atlas_generate::generate::function_declaration(&world.measured, &world.names, &open, None)
            .expect("declared");
    assert!(!d.is_unspecified(), "{}", d.text());
    let close = atlas_generate::generate::function_declaration(
        &world.measured,
        &world.names,
        &nid("sceImeClose"),
        None,
    )
    .expect("declared");
    assert!(close.is_unspecified(), "{}", close.text());
}

#[test]
fn a_function_is_exhausted_only_when_its_callers_leave_nothing_but_a_person() {
    let mut world = World::new();
    let update = nid("sceImeUpdate");
    let lib = world.library();
    let e = row(&lib, &update);
    assert!(e.row.progress.exhausted(), "{:?}", e.row.progress);
    assert_eq!(Group::Exhausted, e.group);
    assert!(!methods(e).contains(&&Method::CorpusOrConsole));

    // The control: nobody calls it, so a corpus or a console run could still bound it.
    for corpus in &mut world.corpora {
        if let Some(record) = corpus["functions"].get_mut(&update) {
            record.as_object_mut().map(|r| r.remove("callers"));
        }
    }
    world.measured["functions"][&update]
        .as_object_mut()
        .map(|r| r.remove("callers"));
    let lib = world.library();
    let e = row(&lib, &update);
    assert!(methods(e).contains(&&Method::CorpusOrConsole));
    assert!(!e.row.progress.exhausted());
    assert_ne!(Group::Exhausted, e.group);
}

fn page(params: Vec<Param>) -> Vec<(String, BTreeMap<String, Vec<Prototype>>)> {
    let proto = Prototype {
        name: "sceImeOpen".into(),
        returns: Some("int".into()),
        params,
        variadic: false,
        page: "planted.3".into(),
        line: 7,
    };
    vec![(
        "planted".into(),
        BTreeMap::from([("sceImeOpen".to_string(), vec![proto])]),
    )]
}

#[test]
fn a_freebsd_page_that_agrees_is_a_method_and_one_that_disagrees_is_not() {
    let mut world = World::new();
    // Its parameter left unnamed, so a page may propose the name.
    world.function("sceImeOpen")["params"][0]
        .as_object_mut()
        .expect("a parameter")
        .remove("name");
    world.pages = page(vec![Param {
        ty: "void *".into(),
        name: Some("param".into()),
    }]);
    let lib = world.library();
    let open = row(&lib, &nid("sceImeOpen"));
    let name = element(open, "arg 0 name");
    assert!(name
        .methods
        .contains(&Method::FreeBsdPage("planted.3:7".into())));
    assert!(Method::FreeBsdPage(String::new()).available());

    // The control: a page with no parameter disagrees with a floor of 1, so it proposes nothing.
    world.pages = page(Vec::new());
    let lib = world.library();
    let open = row(&lib, &nid("sceImeOpen"));
    assert!(!element(open, "arg 0 name")
        .methods
        .iter()
        .any(|m| matches!(m, Method::FreeBsdPage(_))));
}

#[test]
fn every_measured_function_and_layout_is_one_row_in_one_group() {
    let world = World::new();
    let lib = world.library();
    let functions = world.measured["functions"]
        .as_object()
        .expect("functions")
        .len();
    let layouts: std::collections::BTreeSet<String> = std::iter::once(&world.measured)
        .chain(&world.corpora)
        .flat_map(|d| d["structures"].as_object().into_iter().flatten())
        .map(|(k, _)| k.clone())
        .collect();
    assert_eq!(
        functions,
        lib.entries
            .iter()
            .filter(|e| e.row.kind == Kind::Function)
            .count()
    );
    assert_eq!(
        layouts.len(),
        lib.entries
            .iter()
            .filter(|e| e.row.kind == Kind::Structure)
            .count()
    );
    let grouped: usize = Group::ALL.iter().map(|g| lib.count(*g)).sum();
    assert_eq!(lib.entries.len(), grouped);
    assert_eq!(0, lib.count(Group::Contradicts));
    assert_eq!(0, lib.count(Group::Ready));
    // The person's part: a function a person began is in progress, one nobody named untouched.
    assert_eq!(
        Group::InProgress,
        row(&lib, &nid("sceImeGetPanelSize")).group
    );
    assert_eq!(Group::Untouched, row(&lib, "AAAAAAAAAAB").group);
}

#[test]
fn a_contradicting_entry_is_in_contradicts_and_the_consistent_one_is_not() {
    let mut world = World::new();
    let size = nid("sceImeGetPanelSize");
    assert_ne!(Group::Contradicts, row(&world.library(), &size).group);
    // Two parameters where the floor is three: check's fewer-than-the-floor.
    world.function("sceImeGetPanelSize")["params"]
        .as_array_mut()
        .expect("params")
        .pop();
    let lib = world.library();
    let e = row(&lib, &size);
    assert_eq!(Group::Contradicts, e.group);
    assert!(e.faults.iter().any(|f| f.code == "fewer-than-the-floor"));
    // Only that entry.
    assert_eq!(1, lib.count(Group::Contradicts));
}

#[test]
fn ready_is_the_persons_mark_and_check_reports_what_it_still_misses() {
    let mut world = World::new();
    let close = nid("sceImeClose");
    assert_eq!(Group::InProgress, row(&world.library(), &close).group);
    world
        .function("sceImeClose")
        .insert("ready".into(), json!(true));
    let lib = world.library();
    let e = row(&lib, &close);
    // ATL-54: marked, and declared sceImeClose() with unspecified arguments: a fault of the entry.
    assert_eq!(Group::Contradicts, e.group);
    assert!(e.row.ready);
    let report = support::report(&world.names, Some(&world.measured), None, &world.corpora);
    assert!(report
        .missing
        .iter()
        .any(|m| m.at == "functions.sceImeClose.ready"
            && m.code == "ready-but-missing"
            && m.message.starts_with("integer ceiling: ")));
    // ATL-54: the header declares sceImeClose() with unspecified arguments, so the mark is a
    // fault, the generator's verdict, and the only one.
    let faults: Vec<(&str, &str)> = report
        .faults
        .iter()
        .map(|f| (f.at.as_str(), f.code))
        .collect();
    assert_eq!(
        vec![("functions.sceImeClose.ready", "ready-but-unspecified")],
        faults
    );
    assert!(
        report.faults[0]
            .message
            .contains("the names entry lists no parameter"),
        "{}",
        report.faults[0].message
    );
    // The control: without the mark, nothing is reported as missing, and nothing is a fault.
    world.function("sceImeClose").remove("ready");
    let report = support::report(&world.names, Some(&world.measured), None, &world.corpora);
    assert!(report.missing.is_empty(), "{:?}", report.missing);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

#[test]
fn check_refuses_ready_on_a_contradicting_entry_and_anything_but_true() {
    let mut world = World::new();
    world
        .function("sceImeGetPanelSize")
        .insert("ready".into(), json!(true));
    let report = support::report(&world.names, Some(&world.measured), None, &world.corpora);
    assert!(
        !report
            .faults
            .iter()
            .any(|f| f.code == "ready-with-a-contradiction"),
        "a consistent entry may be marked: {:?}",
        report.faults
    );
    world.function("sceImeGetPanelSize")["params"]
        .as_array_mut()
        .expect("params")
        .pop();
    let report = support::report(&world.names, Some(&world.measured), None, &world.corpora);
    assert!(report
        .faults
        .iter()
        .any(|f| f.code == "ready-with-a-contradiction"
            && f.at == "functions.sceImeGetPanelSize.ready"));
    assert!(report.missing.is_empty());

    let mut world = World::new();
    world
        .function("sceImeClose")
        .insert("ready".into(), json!(false));
    let report = support::report(&world.names, Some(&world.measured), None, &world.corpora);
    assert!(report.faults.iter().any(|f| f.code == "bad-ready"));
}

/// libSceIme's measurement with ps4libdoc's names planted for one unprefixed export and one sce
/// export, over `pages`.
fn with_known(world: &World, pages: &[(String, BTreeMap<String, Vec<Prototype>>)]) -> Library {
    let known: BTreeMap<String, String> = [
        (
            nid("InitializeImeModule"),
            "InitializeImeModule".to_string(),
        ),
        (nid("sceImeParamInit"), "sceImeParamInit".to_string()),
    ]
    .into();
    progress::library(&Inputs {
        measured: &world.measured,
        corpora: &world.corpora,
        hardware: None,
        names: &world.names,
        known: &known,
        pages,
        headers: support::pinned().headers(),
        others: &atlas_generate::flows::Nothing,
    })
}

/// A pinned tree with a page for `name` only.
fn page_for(name: &str) -> Vec<(String, BTreeMap<String, Vec<Prototype>>)> {
    let proto = Prototype {
        name: name.into(),
        returns: Some("int".into()),
        params: Vec::new(),
        variadic: false,
        page: "planted.3".into(),
        line: 7,
    };
    vec![(
        "planted".into(),
        BTreeMap::from([(name.to_string(), vec![proto])]),
    )]
}

/// ps4-abi ABI-145: an unprefixed export a pinned tree has a page for is linked by libc: out of the naming
/// queue's counts and mean, no person's part, and the tree's verdict is libc-report's own.
#[test]
fn a_name_a_pinned_page_makes_libcs_is_linked_by_libc_and_leaves_the_queue() {
    let world = World::new();
    let pages = page_for("InitializeImeModule");
    let lib = with_known(&world, &pages);
    let libc = row(&lib, &nid("InitializeImeModule"));
    assert_eq!(Group::Linked, libc.group);
    assert_eq!((0, 0), libc.row.progress.person());
    assert!(!libc
        .row
        .progress
        .elements
        .iter()
        .any(|e| e.what == "exact declaration"));
    let record = atlas_choices::measured::corpus_overlay(&world.measured, &world.corpora)
        ["functions"][nid("InitializeImeModule")]
    .clone();
    let expected = atlas_generate::libc_report::verdicts(
        pages.iter().map(|(l, p)| (l.as_str(), p)),
        "InitializeImeModule",
        &record,
    );
    assert_eq!(Some(&expected), libc.row.libc.as_ref());
    assert!(progress::next_text(libc).starts_with("linked by libc: planted "));
    // Out of the queue: the counts, the entries and the mean are the other rows'.
    assert_eq!(1, lib.count(Group::Linked));
    assert_eq!(lib.entries.len() - 1, lib.queued());
    let others: Vec<f64> = lib
        .entries
        .iter()
        .filter(|e| e.group != Group::Linked)
        .map(|e| e.row.progress.percent())
        .collect();
    let mean = others.iter().sum::<f64>() / others.len() as f64;
    assert!((mean - lib.mean_percent()).abs() < 1e-9);
    let text = progress::render(&lib, true);
    assert!(
        text.contains(&format!("{} entries;", lib.entries.len() - 1)),
        "{text}"
    );
    assert!(text.contains("linked by libc 1"), "{text}");
    // An sce name is never libc's, whatever a tree holds.
    let sce = row(&lib, &nid("sceImeParamInit"));
    assert_ne!(Group::Linked, sce.group);
    assert!(sce.row.progress.person().1 > 0);
}

/// AC4's control: the same unprefixed export with no page in any tree is Sony's own (ps4-abi decision-19),
/// in the naming queue with a person's part and a declaration to reach.
#[test]
fn an_unprefixed_name_no_tree_has_a_page_for_stays_in_the_naming_queue() {
    let world = World::new();
    let lib = with_known(&world, &page_for("somethingElse"));
    let own = row(&lib, &nid("InitializeImeModule"));
    assert_ne!(Group::Linked, own.group);
    assert!(own.row.libc.is_none());
    assert!(own.row.progress.person().1 > 0);
    assert!(own
        .row
        .progress
        .elements
        .iter()
        .any(|e| e.what == "exact declaration"));
    assert_eq!(0, lib.count(Group::Linked));
    assert_eq!(lib.entries.len(), lib.queued());
}

#[test]
fn ready_is_written_after_the_name_and_read_back() {
    let mut world = World::new();
    let plain = names::write(&world.names, "");
    assert!(!plain.contains("ready"));
    world
        .function("sceImeClose")
        .insert("ready".into(), json!(true));
    let text = names::write(&world.names, "");
    assert!(
        text.contains("- function: \"sceImeClose\"\n  ready: true\n"),
        "{text}"
    );
    let back = names::read(&text).expect("reads");
    assert_eq!(world.names, back);
}

/// The evidence (ATL-34: what the header's comment carried) says an entry is marked ready, and only
/// then: a function's and a structure's.
#[test]
fn the_evidence_says_an_entry_is_marked_ready_and_only_then() {
    let mut world = World::new();
    let evidence = |w: &World| {
        let measured = atlas_choices::measured::corpus_overlay(&w.measured, &w.corpora);
        let mut out = atlas_generate::generate::function_provenance_of(
            &measured,
            &w.names,
            &atlas_shared::nid("sceImeClose"),
            &Default::default(),
            "names/libSceIme.yaml",
            "measured/libSceIme.json",
        )
        .expect("sceImeClose's provenance")
        .sentences;
        out.extend(
            atlas_generate::generate::structure_evidence(
                &w.names["structures"][0],
                &measured,
                "names/libSceIme.yaml",
                &atlas_shared::types::Sizes::default(),
            )
            .expect("SceImeParam's evidence"),
        );
        out.join("\n")
    };
    assert!(!evidence(&world).contains("MARKED READY"));
    world
        .function("sceImeClose")
        .insert("ready".into(), json!(true));
    let text = evidence(&world);
    assert!(
        text.starts_with("MARKED READY in names/libSceIme.yaml"),
        "{text}"
    );
    assert_eq!(1, text.matches("MARKED READY").count());

    // A structure too.
    world.names["structures"][0]
        .as_object_mut()
        .expect("SceImeParam")
        .insert("ready".into(), json!(true));
    let text = evidence(&world);
    assert_eq!(2, text.matches("MARKED READY").count(), "{text}");
}

/// A layout reached through sceImeKeyboardOpen's second parameter, which nothing writes: its size is
/// offered to a console read-extent run until a page says it is a string.
const STRING_KEY: &str = "libSceIme:eaFXjfJv3xs:arg1";

/// sceImeKeyboardOpen's progress, with a planted page whose second parameter is `ty` (None: no page).
fn keyboard(ty: Option<&str>) -> Library {
    let world = World::new();
    let name = "sceImeKeyboardOpen";
    let known: BTreeMap<String, String> = [(nid(name), name.to_string())].into();
    let pages: Vec<(String, BTreeMap<String, Vec<Prototype>>)> = ty
        .map(|ty| {
            let proto = Prototype {
                name: name.into(),
                returns: Some("int".into()),
                params: vec![
                    Param {
                        ty: "int".into(),
                        name: Some("user".into()),
                    },
                    Param {
                        ty: ty.into(),
                        name: Some("text".into()),
                    },
                ],
                variadic: false,
                page: "planted.2".into(),
                line: 9,
            };
            vec![(
                "planted".into(),
                BTreeMap::from([(name.to_string(), vec![proto])]),
            )]
        })
        .unwrap_or_default();
    progress::library(&Inputs {
        measured: &world.measured,
        corpora: &world.corpora,
        hardware: None,
        names: &world.names,
        known: &known,
        pages: &pages,
        headers: support::pinned().headers(),
        others: &atlas_generate::flows::Nothing,
    })
}

/// The elements of `entry` about the string layout.
fn string_elements(entry: &Entry) -> Vec<&progress::Element> {
    entry
        .row
        .progress
        .elements
        .iter()
        .filter(|e| e.what.starts_with(STRING_KEY))
        .collect()
}

#[test]
fn a_const_char_pointer_on_an_agreeing_page_has_no_size_and_no_console_run() {
    let function = nid("sceImeKeyboardOpen");
    let lib = keyboard(Some("const char * restrict"));
    let layout = row(&lib, STRING_KEY);
    assert!(
        layout.row.progress.elements.is_empty(),
        "{:?}",
        layout.row.progress.elements
    );
    assert_eq!(
        vec![format!(
            "{STRING_KEY}: a string, planted.2:9 says const char *: no size, no fields, no console run"
        )],
        layout.row.progress.not_applicable
    );
    let open = row(&lib, &function);
    assert!(
        string_elements(open).is_empty(),
        "{:?}",
        string_elements(open)
    );
    assert_eq!(1, open.row.progress.not_applicable.len());
    assert!(!methods(open).contains(&&Method::ConsoleReadExtent));
    assert!(progress::render_entry(&lib, "sceImeKeyboardOpen")
        .contains("not applicable: libSceIme:eaFXjfJv3xs:arg1: a string"));

    // The controls: no page, and a page whose `char *` a function may write, leave the size and
    // the console run where they were.
    for ty in [None, Some("char *"), Some("const unsigned char *")] {
        let lib = keyboard(ty);
        let layout = row(&lib, STRING_KEY);
        assert!(layout.row.progress.not_applicable.is_empty(), "{ty:?}");
        assert!(!element(layout, "size").established);
        assert!(
            methods(layout).contains(&&Method::ConsoleReadExtent),
            "{ty:?}"
        );
        let open = row(&lib, &function);
        assert!(!string_elements(open).is_empty(), "{ty:?}");
        assert!(open.row.progress.not_applicable.is_empty(), "{ty:?}");
        assert!(
            methods(open).contains(&&Method::ConsoleReadExtent),
            "{ty:?}"
        );
    }
}

#[test]
fn only_const_char_pointer_is_a_string() {
    for ty in [
        "const char *",
        "const char*",
        "char const *",
        "const char * restrict",
        "const char *__restrict",
    ] {
        assert!(progress::is_const_c_string(ty), "{ty}");
    }
    for ty in [
        "char *",
        "const unsigned char *",
        "const char **",
        "const char *const *",
        "const void *",
        "const char",
        "const char[]",
    ] {
        assert!(!progress::is_const_c_string(ty), "{ty}");
    }
}

/// ps4-abi ABI-111: one rule for what contradicts an entry, in check's `ready` and in the progress groups,
/// over the corpora and the console as well as the names. A corpus whose callers bound
/// sceImeGetPanelSize below its floor, and a console run that wrote fewer bytes of SceImeParam than
/// the image did, each make its entry, marked ready, refused by check and grouped Contradicts. The
/// controls: a corpus bound at the floor, and the console's 96 bytes, make neither.
#[test]
fn a_corpus_or_a_console_contradiction_refuses_ready_and_groups_the_entry_alike() {
    let corpus = |ceiling: u64, sha: &Value| {
        json!({"corpus": {"id": "planted"}, "library": "libSceIme",
               "callee": {"image_sha256": sha},
               "functions": {nid("sceImeGetPanelSize"): {"arity": {"ceiling": {"value": ceiling}}}}})
    };
    let judged = |world: &World, at: &str, key: &str| {
        let report = support::report(
            &world.names,
            Some(&world.measured),
            world.hardware.as_ref(),
            &world.corpora,
        );
        let refused = report
            .faults
            .iter()
            .any(|f| f.code == "ready-with-a-contradiction" && f.at == at);
        (refused, row(&world.library(), key).group)
    };

    let mut world = World::new();
    let size = nid("sceImeGetPanelSize");
    world
        .function("sceImeGetPanelSize")
        .insert("ready".into(), json!(true));
    let sha = world.measured["image"]["sha256"].clone();
    let floor = world.measured["functions"][&size]["arity"]["floor"]["value"]
        .as_u64()
        .expect("a floor");
    // A ceiling of the image's own, so the corpus's is not laid over it: the corpus's disagreement
    // is then the only fault about the entry, and nothing under its names prefix.
    world.bound("sceImeGetPanelSize", floor);
    world.corpora.push(corpus(floor - 1, &sha));
    let at = "functions.sceImeGetPanelSize.ready";
    assert_eq!((true, Group::Contradicts), judged(&world, at, &size));
    world.corpora.pop();
    world.corpora.push(corpus(floor, &sha));
    assert_eq!((false, Group::Ready), judged(&world, at, &size));

    let mut world = World::new();
    // Opaque, so no field of it lies past the console's bytes: the console's disagreement is then
    // the only fault about the entry.
    let param = world.names["structures"][0]
        .as_object_mut()
        .expect("SceImeParam");
    param.remove("fields");
    param.insert("opaque".into(), json!(true));
    param.insert("ready".into(), json!(true));
    let mut short = console_size();
    short["structures"][PARAM_KEY]["size"]["bytes"] = json!(8);
    short["structures"][PARAM_KEY]["written"] = json!([[0, 8]]);
    world.hardware = Some(short);
    let at = "structures.SceImeParam.ready";
    assert_eq!((true, Group::Contradicts), judged(&world, at, PARAM_KEY));
    world.hardware = Some(console_size());
    let (refused, _) = judged(&world, at, PARAM_KEY);
    assert!(!refused);
}
