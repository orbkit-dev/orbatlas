// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-77, doc-5 §7.4: a layout is named from the function whose argument it is, a field from where
//! its contents go and from the log string printing them, and a field is typed `void *` where its
//! contents reach a pointer parameter. Over a module built from abi-core/tests/synthetic/tiny.c, so
//! every flow is known by construction; each with a control.

mod support;

use atlas_app::layouts::{self, Named};
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session, Sourced};
use atlas_shared::nid;
use serde_json::{json, Value};

/// A scratch directory of its own, removed when dropped.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-field-names-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn key(name: &str) -> String {
    format!("libSceTiny:{}:arg0", nid(name))
}

/// tiny.c's module, measured.
fn measured(dir: &std::path::Path) -> Value {
    let module = support::sce_module::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&module, &options).expect("ingests")
}

/// A function entry with one parameter, both backed by a reading.
fn entry(function: &str, name: &str, ty: &str) -> String {
    format!(
        "- function: \"{function}\"\n  returns: \"int32_t\"\n  params:\n  - {{\"name\": \"{name}\", \
         \"type\": \"{ty}\", \"sources\": [{{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \
         \"image\": \"tiny.oelf\", \"at\": \"0x250\"}}]}}\n  sources:\n  - {{\"for\": [\"returns\"], \
         \"kind\": \"measurement\", \"fact\": \"a test\"}}\n"
    )
}

/// The measurement given, and a names file naming sceTinyTakesMode's parameter `mode`,
/// sceTinyTakesBuffer's `buffer`, and typing sceTinyPassesField's `SceTinyObject *`.
fn session(dir: &std::path::Path, measured: Value) -> Session {
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n{}{}{}",
        atlas_choices::names::SCHEMA,
        entry("sceTinyTakesMode", "mode", "int32_t"),
        entry("sceTinyTakesBuffer", "buffer", "const char *"),
        entry("sceTinyPassesField", "object", "SceTinyObject *"),
    );
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    Session::from_parts(path, measured, Some(&names))
        .expect("opens")
        .with_tools(support::tools().clone())
}

/// Refused where `key` is no layout the session lists.
fn listed(wb: &Workbench, key: &str) {
    assert!(
        wb.session.structures().iter().any(|r| r.key == key),
        "{key} is measured"
    );
}

/// The structure entry bound to `key`.
fn bound(wb: &Workbench, key: &str) -> Value {
    let i = wb.session.structure_entry(key).expect("bound");
    wb.session.names()["structures"][i].clone()
}

/// The faults `check` finds in the structure entries.
fn structure_faults(wb: &Workbench) -> Vec<String> {
    wb.session
        .faults()
        .into_iter()
        .filter(|f| f.at.starts_with("structures"))
        .map(|f| format!("{}: {} {}", f.at, f.code, f.message))
        .collect()
}

/// The names proposed for `what`, as `p<rank> <name>  (<what proposed it>)`.
fn proposed(wb: &Workbench, key: &str, what: Named) -> Vec<String> {
    let m = wb.layout_model(key).expect("a model");
    layouts::name_proposals(&wb.session, &m, what)
        .into_iter()
        .map(|p| format!("p{} {}  ({})", p.rank, p.name, p.what))
        .collect()
}

/// The types suggested for field `i`, as `<rank> <type>  (<why>)`.
fn types(wb: &Workbench, key: &str, i: usize) -> Vec<String> {
    let m = wb.layout_model(key).expect("a model");
    layouts::all_type_suggestions(&wb.session, &m, i)
        .into_iter()
        .map(|t| format!("{} {}  ({})", t.rank, t.ty, t.why))
        .collect()
}

/// The whole path: the layout named SceTinyObject from sceTinyPassesField's typed parameter; the
/// field at +4 named `mode` from its flow into sceTinyTakesMode (and proposed again by the log
/// string printing it); the field at +8 typed `void *` because it reaches sceTinyTakesBuffer's
/// pointer parameter, and named `buffer` from that flow. Each proposal taken writes its chain, and
/// `check` accepts the result.
#[test]
fn a_layout_and_its_fields_are_named_from_where_their_contents_go() {
    let dir = Scratch::new("screen");
    let mut wb = Workbench::new(session(&dir.0, measured(&dir.0)));
    let passes = key("sceTinyPassesField");
    listed(&wb, &passes);

    let names = proposed(&wb, &passes, Named::Structure);
    assert!(
        names.contains(&"p1 SceTinyObject  (argument-flow)".to_string()),
        "{names:?}"
    );
    let said = wb.take_name(&passes, Named::Structure, 1).expect("named");
    assert!(said.contains("named SceTinyObject"), "{said}");
    let entry = bound(&wb, &passes);
    assert_eq!("SceTinyObject", entry["structure"]);
    let source = &entry["sources"][0];
    assert_eq!(
        (json!(["structure"]), json!("argument-flow")),
        (source["for"].clone(), source["kind"].clone())
    );
    let chain = source["chain"].as_str().expect("a chain");
    assert!(
        chain.contains("argument 0 of sceTinyPassesField")
            && chain.contains("typed SceTinyObject * in names/libSceTiny.yaml"),
        "{chain}"
    );

    // +4: split there, take the 4-byte read's type, and the names its contents propose.
    wb.split(&passes, 4).expect("split");
    wb.take_type(&passes, 1, 1).expect("typed");
    let names = proposed(&wb, &passes, Named::Field(1));
    assert!(
        names.contains(&"p1 mode  (flow to sceTinyTakesMode #0)".to_string()),
        "{names:?}"
    );
    assert!(
        names.contains(&"p2 mode  (Sony's log string)".to_string()),
        "{names:?}"
    );
    // The findings list where the fields' contents went and the string printing one.
    let findings: Vec<String> = wb
        .layout_findings(&passes)
        .into_iter()
        .map(|i| i.text)
        .collect();
    assert!(
        findings.iter().any(|l| l.contains("the fields' contents")),
        "{findings:?}"
    );
    assert!(
        findings.iter().any(|l| l.contains("printed as mode")),
        "{findings:?}"
    );
    // No void * for a 4-byte integer that reaches an integer parameter.
    assert!(!types(&wb, &passes, 1).iter().any(|t| t.contains("void *")));
    wb.take_name(&passes, Named::Field(1), 1).expect("named");
    let field = &bound(&wb, &passes)["fields"][1];
    assert_eq!(
        (json!(4), json!("mode")),
        (field["offset"].clone(), field["name"].clone())
    );
    let named = field["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .find(|s| s["for"] == json!(["name"]))
        .expect("the name's source");
    assert_eq!("argument-flow", named["kind"]);
    assert!(
        named["chain"]
            .as_str()
            .is_some_and(|c| c.contains("reach parameter 0 of sceTinyTakesMode")
                && c.contains("that parameter is mode")),
        "{named}"
    );

    // +8: the path reaches sceTinyTakesBuffer's pointer parameter.
    let offered = types(&wb, &passes, 2);
    assert!(
        offered.iter().any(|t| t.starts_with(
            "3 void *  (passed to sceTinyTakesBuffer #0, a pointer by measured libSceTiny/core.json's"
        )),
        "{offered:?}"
    );
    wb.take_type(&passes, 2, 3).expect("typed");
    let field = &bound(&wb, &passes)["fields"][2];
    assert_eq!(
        (json!(8), json!("void *")),
        (field["offset"].clone(), field["type"].clone())
    );
    wb.take_name(&passes, Named::Field(2), 1).expect("named");
    let field = &bound(&wb, &passes)["fields"][2];
    assert_eq!("buffer", field["name"]);
    assert_eq!(Vec::<String>::new(), structure_faults(&wb));
}

/// The controls. The layout of sceTinyPassesFieldComputed, whose fields reach nothing unchanged and
/// whose parameter names/ does not type, is proposed no name and no `void *`. The same field of
/// sceTinyPassesField is no `void *` when its callee's parameter is not measured a pointer, nor when
/// only a caller's stored import address says so (ps4-abi ABI-68's stand-in, removed). And taking a
/// proposal where nothing is proposed changes nothing.
#[test]
fn nothing_is_proposed_where_nothing_arrives_and_the_stand_in_is_gone() {
    let dir = Scratch::new("controls");
    let doc = measured(&dir.0);
    let passes = key("sceTinyPassesField");
    let computed = key("sceTinyPassesFieldComputed");
    let s = session(&dir.0, doc.clone());
    let all = [computed.clone()];
    assert!(s.field_proposals(&all, 4).is_empty());
    assert!(s.field_proposals(&all, 8).is_empty());
    assert_eq!(None, s.field_pointer(&all, 8));
    assert!(s.structure_proposals(&computed).is_empty());
    // The positive, in the same session: the same questions of sceTinyPassesField.
    let ours = [passes.clone()];
    assert!(!s.field_proposals(&ours, 4).is_empty());
    assert!(s.field_pointer(&ours, 8).is_some());
    // No flow reaches a structure's first bytes; offset 0 proposes nothing.
    assert!(s.field_proposals(&ours, 0).is_empty());

    // A field of three: filler, the 8 bytes at +8, filler.
    let fields = json!([
        {"offset": 0, "name": "unmeasured0", "type": "uint8_t[8]",
         "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": "a test"}]},
        {"offset": 8, "name": "field8", "type": "uint64_t",
         "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": "a test"}]},
        {"offset": 16, "name": "unmeasured16", "type": "uint8_t[8]",
         "sources": [{"for": ["name", "type"], "kind": "measurement", "fact": "a test"}]}]);
    let void = |doc: Value| {
        let mut s = session(&dir.0, doc);
        s.name_structure(&passes, "SceTinyObject").expect("named");
        s.replace_fields(&passes, fields.as_array().cloned().unwrap_or_default())
            .expect("fields");
        let m = layouts::model(&s, &passes);
        layouts::all_type_suggestions(&s, &m, 1)
            .into_iter()
            .any(|t| t.ty == "void *")
    };
    assert!(void(doc.clone()), "the positive: the flow and the class");
    let mut not_pointer = doc.clone();
    not_pointer["functions"][nid("sceTinyTakesBuffer")]["classes"] = json!([]);
    assert!(!void(not_pointer), "a callee not measured a pointer");
    let mut stand_in = doc.clone();
    let layout = &mut stand_in["structures"][&passes];
    layout
        .as_object_mut()
        .expect("a layout")
        .remove("field_flows");
    layout["caller_writes"] = json!({"writes": [{"offset": 8, "width": 8, "sites": 3,
        "values": [], "by_callee": false, "import_value": true}], "sites": 3});
    assert!(!void(stand_in), "a caller's stored import address alone");

    let mut wb = Workbench::new(session(&dir.0, doc));
    listed(&wb, &computed);
    assert!(proposed(&wb, &computed, Named::Structure).is_empty());
    let before = wb.session.names().clone();
    let refused = wb
        .take_name(&computed, Named::Structure, 1)
        .expect_err("nothing");
    assert!(refused.contains("no name proposal 1"), "{refused}");
    assert_eq!(before, *wb.session.names());
}

/// AC3: a person may type an `argument-flow` source for a structure's name, and its chain is
/// required. The controls: the kind with no chain is refused, and a measurement still names nothing.
#[test]
fn an_argument_flow_may_be_typed_for_a_name_with_its_chain() {
    let dir = Scratch::new("typed");
    let computed = key("sceTinyPassesFieldComputed");
    let mut s = session(&dir.0, measured(&dir.0));
    s.name_structure(&computed, "SceTinyComputed")
        .expect("named");
    let refused = s
        .type_source(
            &computed,
            Sourced::Structure,
            &["structure"],
            "argument-flow",
        )
        .expect_err("no chain");
    assert!(refused.0.contains("argument-flow chain"), "{}", refused.0);
    let refused = s
        .type_source(
            &computed,
            Sourced::Structure,
            &["structure"],
            "measurement a fact",
        )
        .expect_err("a measurement names nothing");
    assert!(refused.0.contains("argument-flow"), "{}", refused.0);
    s.type_source(
        &computed,
        Sourced::Structure,
        &["structure"],
        "argument-flow the argument of sceTinyPassesFieldComputed",
    )
    .expect("typed");
    let i = s.structure_entry(&computed).expect("bound");
    let source = &s.names()["structures"][i]["sources"][0];
    assert_eq!("argument-flow", source["kind"]);
    assert_eq!(
        "the argument of sceTinyPassesFieldComputed",
        source["chain"]
    );
    assert!(!s
        .faults()
        .iter()
        .any(|f| f.at.starts_with("structures") && f.code == "bad-source"));
}
