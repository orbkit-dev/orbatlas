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
struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    fn new(_name: &str) -> Scratch {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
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

/// A chain is itself published prose. Direct, internal and import proposals must persist the
/// same source projection the generator uses, while old free-text chains remain readable.
#[test]
fn structure_chains_store_published_sources_and_read_legacy_chains() {
    let dir = Scratch::new("published-chains");
    let measured = measured(&dir.0);
    let mut names = session(&dir.0, measured.clone()).names().clone();
    let parameter = &mut names["functions"][2]["params"][0];
    let source = json!({
        "for": ["name", "type"], "kind": "model-reading", "model": "synthetic/model",
        "image": "tiny.oelf", "at": "0x250", "insn": "mov eax, 1"
    });
    parameter["sources"] = json!([source]);
    let local = atlas_choices::names::describe_source(&source);
    let published = atlas_choices::names::describe_published_source(&source);
    assert!(local.contains("mov eax, 1"));
    assert!(!published.contains("mov eax, 1"));
    assert_ne!(local, published);
    let open = |doc: Value, names: &serde_json::Map<String, Value>| {
        Session::from_parts(
            NamesPath::new(dir.0.join("names/libSceTiny.yaml")).unwrap(),
            doc,
            Some(&atlas_choices::names::write(names, "")),
        )
        .unwrap()
        .with_tools(support::tools().clone())
    };
    for route in ["direct", "internal", "import"] {
        let mut doc = measured.clone();
        let layout = if route == "direct" {
            key("sceTinyPassesField")
        } else {
            let function = nid("sceTinyPassesFieldComputed");
            doc["functions"][&function]["flows"]["edges"] = json!([{
                "position": 0, "moved": true, "bits": 64, "callee_position": 0,
                "to": route, "nids": [nid("sceTinyPassesField")],
                "nid": nid("sceTinyPassesField"), "library": "libSceTiny", "at": "0x300"
            }]);
            key("sceTinyPassesFieldComputed")
        };
        // Give the publication fixture an explicit extent, so the generator emits evidence
        // rather than the opaque declaration used for a layout without a measured size.
        doc["structures"][&layout]["write_extent"] = json!({
            "bytes": 24, "method": "synthetic publication fixture", "assumes": "a test",
            "task": "ATL-107.42"
        });
        let mut s = open(doc.clone(), &names);
        let proposals = s.structure_proposals(&layout);
        let (name, proposal) = proposals
            .iter()
            .find(|(n, _)| n == "SceTinyObject")
            .unwrap();
        let chain = proposal["chain"].as_str().unwrap();
        assert!(chain.contains(&published), "{route}: {chain}");
        assert!(!chain.contains("mov eax, 1"), "{route}: {chain}");
        s.take_structure_name(&layout, name, proposal.clone())
            .unwrap();
        let rendered = s.render();
        let reopened = Session::from_parts(
            NamesPath::new(dir.0.join("names/libSceTiny.yaml")).unwrap(),
            doc.clone(),
            Some(&rendered),
        )
        .unwrap();
        assert_eq!(
            reopened.names()["functions"][2]["params"][0]["sources"][0],
            source
        );
        let entry = &reopened.names()["structures"][reopened.structure_entry(&layout).unwrap()];
        assert_eq!(&entry["sources"][0], proposal);
        let evidence = atlas_generate::generate::structure_evidence(
            entry,
            &doc,
            "names/libSceTiny.yaml",
            &atlas_shared::types::Sizes::default(),
        )
        .unwrap()
        .join("\n");
        assert!(
            evidence.contains(chain) && evidence.contains(&published),
            "{evidence}"
        );
        assert!(!evidence.contains("mov eax, 1"));
        // Control: removing the type's evidence removes every route's proposal.
        let mut unsourced = names.clone();
        unsourced["functions"][2]["params"][0]["sources"] = json!([]);
        assert!(open(doc.clone(), &unsourced)
            .structure_proposals(&layout)
            .is_empty());

        // Legacy chains are arbitrary prose, not a new schema or a migration requirement.
        let mut legacy = proposal.clone();
        legacy["chain"] = json!(chain.replace(&published, &local));
        s.set_source(&layout, Sourced::Structure, legacy.clone())
            .unwrap();
        let rendered = s.render();
        let reopened = Session::from_parts(
            NamesPath::new(dir.0.join("names/libSceTiny.yaml")).unwrap(),
            doc,
            Some(&rendered),
        )
        .unwrap();
        let entry = &reopened.names()["structures"][reopened.structure_entry(&layout).unwrap()];
        assert_eq!(entry["sources"][0], legacy);
        assert!(entry["sources"][0]["chain"]
            .as_str()
            .unwrap()
            .contains("mov eax, 1"));
    }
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
