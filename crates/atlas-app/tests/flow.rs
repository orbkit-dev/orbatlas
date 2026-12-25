// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-53: a name proposed for an argument by where it goes, over a module built from
//! abi-core/tests/synthetic/tiny.c, so the flow is known by construction.

mod support;

use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::{json, Value};

/// tiny.c's module, measured, and a names file naming sceTinyTakesPath's parameter `path`.
fn session(dir: &std::path::Path) -> Session {
    session_measured(dir, |_| {})
}

/// [`session`], the measurement changed by `edit` first.
fn session_measured(dir: &std::path::Path, edit: impl FnOnce(&mut Value)) -> Session {
    let module = support::sce_module::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("n/a: built from tests/synthetic/tiny.c".into()),
        source_path: Some("tests/synthetic/tiny.c".into()),
        ..Default::default()
    };
    let mut measured = atlas_measure::ingest::ingest(&module, &options).expect("ingests");
    edit(&mut measured);
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n- function: \"sceTinyTakesPath\"\n  \
         returns: \"int32_t\"\n  params:\n  - {{\"name\": \"path\", \"type\": \"const char *\", \
         \"sources\": [{{\"for\": [\"name\", \"type\"], \"kind\": \"reading\", \"image\": \
         \"tiny.oelf\", \"at\": \"0x250\"}}]}}\n  sources:\n  - {{\"for\": [\"returns\"], \"kind\": \
         \"measurement\", \"fact\": \"a test\"}}\n",
        atlas_choices::names::SCHEMA
    );
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    Session::from_parts(path, measured, Some(&names))
        .expect("opens")
        .with_tools(support::tools().clone())
}

/// sceTinyPassesSecond's second argument reaches sceTinyTakesPath's `path`: the name is proposed
/// at position 1 with the chain, and accepting it writes the chain as an argument-flow source the
/// check accepts. The control: sceTinyPassesComputed computes what it passes, and nothing is
/// proposed for either of its arguments.
#[test]
fn a_passed_argument_is_proposed_its_callees_name_and_a_computed_one_nothing() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut s = session(&dir);
    let passes = nid("sceTinyPassesSecond");
    let proposals = s.flow_proposals(&passes, 1);
    assert_eq!(1, proposals.len(), "{proposals:?}");
    let (name, source) = &proposals[0];
    assert_eq!("path", name);
    assert_eq!("argument-flow", source["kind"]);
    let chain = source["chain"].as_str().expect("a chain");
    assert!(
        chain.contains("reaches parameter 0 of sceTinyTakesPath")
            && chain.contains("its names entry, whose name and type: reading tiny.oelf 0x250"),
        "{chain}"
    );
    assert!(s.flow_proposals(&passes, 0).is_empty());
    let computed = nid("sceTinyPassesComputed");
    assert!(s.flow_proposals(&computed, 0).is_empty());
    assert!(s.flow_proposals(&computed, 1).is_empty());

    s.name_function(&passes, "sceTinyPassesSecond")
        .expect("names");
    s.set_returns(&passes, "int32_t").expect("returns");
    s.set_source(
        &passes,
        atlas_app::Sourced::Function,
        json!({"for": ["returns"], "kind": "measurement", "fact": "a test"}),
    )
    .expect("sourced");
    s.add_param(&passes).expect("a parameter");
    s.add_param(&passes).expect("a parameter");
    s.accept_flow(&passes, 1).expect("accepted");
    let i = s.function_entry(&passes).expect("an entry");
    let param: &Value = &s.names()["functions"][i]["params"][1];
    // ps4-abi ABI-143: a whole pass proposes the callee parameter's sourced type with the name.
    assert_eq!(
        ("path", "const char *"),
        (
            param["name"].as_str().unwrap_or(""),
            param["type"].as_str().unwrap_or("")
        )
    );
    assert!(param["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .any(|x| x["kind"] == "argument-flow" && x["for"] == json!(["name", "type"])));
    assert!(!s
        .faults()
        .iter()
        .any(|f| f.at.contains("sceTinyPassesSecond.params[1]")
            && f.message.contains("backs the name")));
    assert!(s.accept_flow(&computed, 1).is_err());
    std::fs::remove_dir_all(&dir).ok();
}

/// The session of [`session`] with sceTinyPassesSecond named and its return sourced, and a FreeBSD
/// page for it, built here, naming its second parameter `second`.
fn with_page(dir: &std::path::Path, second: &str) -> Session {
    let root = dir.join("freebsd");
    let man = root.join("lib/libc/sys");
    std::fs::create_dir_all(&man).expect("mkdir");
    std::fs::write(
        man.join("sceTinyPassesSecond.2"),
        format!(
            ".Sh SYNOPSIS\n.Ft int\n.Fn sceTinyPassesSecond \"int32_t a\" \"const char *{second}\"\n"
        ),
    )
    .expect("write");
    let mut s = session(dir)
        .with_freebsd(&root, "FreeBSD 11 @ 0123456789ab")
        .expect("pages");
    let passes = nid("sceTinyPassesSecond");
    s.name_function(&passes, "sceTinyPassesSecond")
        .expect("names");
    s.set_returns(&passes, "int32_t").expect("returns");
    s.set_source(
        &passes,
        atlas_app::Sourced::Function,
        json!({"for": ["returns"], "kind": "measurement", "fact": "a test"}),
    )
    .expect("sourced");
    s.add_param(&passes).expect("a parameter");
    s.add_param(&passes).expect("a parameter");
    s
}

/// ATL-53: a suggestion two FreeBSD trees' pages back is taken with both pages' notes, each a
/// clause of its own, joined by "; " so neither runs into the other ("…accepted by a person; name
/// and type proposed…"). The control: one page's suggestion is taken with its note alone, nothing
/// joined to it.
#[test]
fn the_notes_of_a_suggestion_taken_read_as_clauses_of_their_own() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let passes = nid("sceTinyPassesSecond");
    let note = |s: &Session| -> String {
        let i = s.function_entry(&passes).expect("an entry");
        s.names()["functions"][i]["params"][1]["note"]
            .as_str()
            .expect("a note")
            .to_string()
    };

    let mut one = with_page(&dir.join("one"), "path");
    assert_eq!("path", one.take_suggestion(&passes, 1, 1).expect("taken"));
    let alone = note(&one);
    assert!(alone.ends_with("accepted by a person"), "{alone}");
    assert!(
        !alone.contains("; "),
        "the control joined something: {alone}"
    );

    let two = with_page(&dir.join("two"), "path");
    let other = dir.join("two/freebsd9");
    let man = other.join("lib/libc/sys");
    std::fs::create_dir_all(&man).expect("mkdir");
    std::fs::write(
        man.join("sceTinyPassesSecond.2"),
        ".Sh SYNOPSIS\n.Ft int\n.Fn sceTinyPassesSecond \"int32_t a\" \"const char *path\"\n",
    )
    .expect("write");
    let mut two = two
        .with_freebsd(&other, "FreeBSD 9 @ 89abcdef0123")
        .expect("pages");
    let notes: Vec<String> = two.suggestions(&passes, 1)[0]
        .backing
        .iter()
        .filter_map(|b| b.note.clone())
        .collect();
    assert_eq!(2, notes.len(), "{notes:?}");
    assert_eq!("path", two.take_suggestion(&passes, 1, 1).expect("taken"));
    let joined = note(&two);
    assert_eq!(notes.join("; "), joined);
    assert!(
        joined.contains("accepted by a person; name and type proposed from"),
        "{joined}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi ABI-62: FreeBSD's page and the flow to sceTinyTakesPath both name the second argument `path`:
/// one suggestion, two origins, no conflict. Taking it writes the name, the page's type and both
/// sources, and the check accepts the file. The control: a page naming it `name` gives two
/// suggestions, the page's ranked first, both marked conflicting; and a name set without a
/// suggestion's source is refused by the check.
#[test]
fn agreeing_origins_make_one_suggestion_and_differing_ones_a_conflict() {
    use atlas_app::Origin;
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let passes = nid("sceTinyPassesSecond");

    let mut s = with_page(&dir.join("agree"), "path");
    let list = s.suggestions(&passes, 1);
    assert_eq!(1, list.len(), "{list:#?}");
    let one = &list[0];
    assert_eq!(
        ("path", 1, false),
        (one.name.as_str(), one.rank, one.conflict)
    );
    assert_eq!(vec![Origin::FreeBsdPage, Origin::FlowNames], one.origins());
    assert_eq!(Some("const char *"), one.ty.as_deref());
    assert_eq!(
        json!({"for": ["name", "type"], "kind": "freebsd", "commit": "0123456789ab",
               "at": "lib/libc/sys/sceTinyPassesSecond.2:3"}),
        one.backing[0].source
    );
    assert_eq!("argument-flow", one.backing[1].source["kind"]);

    assert_eq!("a", s.take_suggestion(&passes, 0, 1).expect("taken"));
    assert_eq!("path", s.take_suggestion(&passes, 1, 1).expect("taken"));
    assert!(s.take_suggestion(&passes, 1, 2).is_err());
    let i = s.function_entry(&passes).expect("an entry");
    let param: Value = s.names()["functions"][i]["params"][1].clone();
    assert_eq!(
        (Some("path"), Some("const char *")),
        (param["name"].as_str(), param["type"].as_str())
    );
    assert_eq!(
        Some(vec![
            one.backing[0].source.clone(),
            one.backing[1].source.clone()
        ]),
        param["sources"].as_array().cloned()
    );
    assert!(s.faults().is_empty(), "{:?}", s.faults());
    s.save().expect("the check accepts it");

    // The control of the check: the same name typed, with no source, is refused.
    s.set_param(&passes, 1, atlas_app::Part::Name, "path")
        .expect("set");
    assert!(s
        .faults()
        .iter()
        .any(|f| f.at.contains("sceTinyPassesSecond.params[1]") && f.code == "missing-source"));

    // The control of the merge: the page and the flow differ.
    let s = with_page(&dir.join("differ"), "name");
    let list = s.suggestions(&passes, 1);
    let shown: Vec<(&str, usize, bool, Vec<Origin>)> = list
        .iter()
        .map(|x| (x.name.as_str(), x.rank, x.conflict, x.origins()))
        .collect();
    assert_eq!(
        vec![
            ("name", 1, true, vec![Origin::FreeBsdPage]),
            ("path", 2, true, vec![Origin::FlowNames]),
        ],
        shown
    );
    assert!(s.param_evidence(&passes, 1).contains(
        "suggests 1 const char * name (FreeBSD 11 @ 0123456789ab) | 2 const char * path (flow to names/) \
         ⚠ they differ"
    ));
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi ABI-144: sceTinyPassesComputed passes `p + a` to sceTinyTakesPath: the ingest records a derived
/// edge from each of its two arguments, which gives context — the parameter `path`, `const char *`,
/// after arithmetic — in the evidence, the workbench's parameters and progress, and never a name.
/// The control: sceTinyPassesSecond passes its second argument unchanged, which is a flow (ps4-abi ABI-53)
/// and no derived edge.
#[test]
fn an_argument_reaching_a_call_after_arithmetic_is_context_and_never_a_name() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let s = session(&dir);
    let computed = nid("sceTinyPassesComputed");
    let record = &s.measured()["functions"][&computed];
    let edges = record["derived_flows"]["edges"]
        .as_array()
        .expect("derived edges");
    let positions: Vec<u64> = edges
        .iter()
        .filter_map(|e| e["position"].as_u64())
        .collect();
    assert_eq!(vec![0, 1], positions, "{edges:#?}");
    for e in edges {
        assert_eq!(json!([0, 1]), e["args"], "{e:#?}");
        assert_eq!(json!([nid("sceTinyTakesPath")]), e["nids"]);
        assert_eq!(0, e["callee_position"]);
        assert!(!e["via"].as_array().expect("via").is_empty());
    }
    let derived_faults = |doc: &Value| {
        atlas_format::validate::check_value(doc, false)
            .into_iter()
            .filter(|f| f.at.contains("derived_flows"))
            .count()
    };
    assert_eq!(0, derived_faults(s.measured()));
    // The validator's control: an instruction that is no address is refused.
    let mut planted = s.measured().clone();
    planted["functions"][&computed]["derived_flows"]["edges"][0]["via"] = json!(["add"]);
    assert_eq!(1, derived_faults(&planted));
    for position in [0, 1] {
        let context = s.derived_context(&computed, position);
        assert_eq!(1, context.len(), "{context:?}");
        assert!(
            context[0].starts_with(
                "reaches sceTinyTakesPath parameter 0 path const char * after arithmetic"
            ) && context[0].contains("weaker than an unmoved flow"),
            "{context:?}"
        );
        assert!(s.suggestions(&computed, position).is_empty());
        assert!(s
            .param_evidence(&computed, position)
            .contains("derived: reaches"));
    }
    let progress = s.progress(&[]);
    let row = progress
        .entries
        .iter()
        .find(|e| e.row.key == computed)
        .expect("a row");
    let class = row
        .row
        .progress
        .elements
        .iter()
        .find(|e| e.what == "arg 1 class");
    {
        let class = class.expect("arg 1 class");
        assert!(!class.established, "{class:?}");
        assert!(class
            .methods_text()
            .contains("derived: reaches sceTinyTakesPath"));
    }
    // The site's "still open" card is the same text, from the same progress.
    let view = atlas_generate::reader::entry_view(row);
    assert!(
        view.open
            .iter()
            .any(|o| o.what == "arg 1 class" && o.methods.contains("derived: reaches")),
        "{:?}",
        view.open
    );

    let passes = nid("sceTinyPassesSecond");
    assert!(s.measured()["functions"][&passes]["derived_flows"].is_null());
    assert!(s.derived_context(&passes, 1).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi ABI-144: sceTinyIoctlPair stores its arguments into the 16-byte structure an ioctl passes: each is
/// proposed as a field of it, at its offset, with the direction, in the evidence and in progress, and
/// no name is. The control: sceTinyStoresPair stores the same pair where no ioctl reads it.
#[test]
fn an_argument_stored_into_an_ioctls_structure_is_proposed_as_a_field() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let s = session(&dir);
    let pair = nid("sceTinyIoctlPair");
    for (position, offset) in [(0, "offset 0"), (1, "offset 8")] {
        let context = s.ioctl_context(&pair, position);
        assert_eq!(1, context.len(), "{context:?}");
        assert!(
            context[0].starts_with(&format!(
                "a field at {offset} (64 bits) of the 16-byte structure"
            )) && context[0].contains("_IOW(0x80, 2, 16)")
                && context[0].contains("the kernel reads 16 byte(s)"),
            "{context:?}"
        );
        assert!(s
            .param_evidence(&pair, position)
            .contains("ioctl field: a field at"));
        assert!(s.suggestions(&pair, position).is_empty());
    }
    let progress = s.progress(&[]);
    let row = progress
        .entries
        .iter()
        .find(|e| e.row.key == pair)
        .expect("a row");
    let view = atlas_generate::reader::entry_view(row);
    assert!(
        view.open
            .iter()
            .any(|o| o.methods.contains("ioctl field: a field at offset 8")),
        "{:?}",
        view.open
    );
    let control = nid("sceTinyStoresPair");
    assert!(s.ioctl_context(&control, 0).is_empty());
    assert!(s.ioctl_context(&control, 1).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

/// ATL-37: sceTinyPassesSecond named and nothing else, its entry holding no parameter: taking arg
/// 1's suggestion adds arg 0 unnamed and names arg 1 `path`, with the type and both origins'
/// sources, in one edit the check accepts; the flow is taken the same way. The controls: past the
/// measured ceiling (2, set here) nothing is added and the names stay as they were; and an arity
/// chosen below the position refuses it too.
#[test]
fn a_suggestion_is_taken_into_a_parameter_the_entry_lacks_within_the_ceiling() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let root = dir.join("freebsd");
    let man = root.join("lib/libc/sys");
    std::fs::create_dir_all(&man).expect("mkdir");
    std::fs::write(
        man.join("sceTinyPassesSecond.2"),
        ".Sh SYNOPSIS\n.Ft int\n.Fn sceTinyPassesSecond \"int32_t a\" \"const char *path\"\n",
    )
    .expect("write");
    let passes = nid("sceTinyPassesSecond");
    // The integer arity measured floor 1 .. ceiling 2, so a person may choose 1 or 2.
    let ceiling = |m: &mut Value| {
        let bound = |v: u64| {
            json!({"value": v, "callers": ["tiny.c"], "source": "tiny.c, by construction",
                   "assumes": "tiny.c declares it", "method": "written by the test",
                   "task": "ATL-37"})
        };
        m["functions"][&passes]["arity"]["floor"] = bound(1);
        m["functions"][&passes]["arity"]["ceiling"] = bound(2);
    };
    let fresh = |at: &str| {
        let mut s = session_measured(&dir.join(at), ceiling)
            .with_freebsd(&root, "FreeBSD 11 @ 0123456789ab")
            .expect("pages");
        s.name_function(&passes, "sceTinyPassesSecond")
            .expect("names");
        s
    };
    let params = |s: &Session| {
        let i = s.function_entry(&passes).expect("an entry");
        s.names()["functions"][i]["params"].clone()
    };

    let mut s = fresh("take");
    assert!(params(&s).is_null());
    assert_eq!(Some(2), s.params_missing(&passes, 1).ok());
    // Control: past the ceiling nothing is added, and a take there is refused leaving the names
    // as they were.
    let why = s.params_missing(&passes, 2).expect_err("past the ceiling");
    assert!(why.0.contains("past what is measured"), "{}", why.0);
    let before = s.names().clone();
    assert!(s.take_suggestion(&passes, 2, 1).is_err());
    assert_eq!(before, *s.names());

    assert_eq!("path", s.take_suggestion(&passes, 1, 1).expect("taken"));
    let list = params(&s);
    assert_eq!(2, list.as_array().map_or(0, Vec::len), "{list:#}");
    assert!(list[0]["name"].is_null(), "{list:#}");
    assert_eq!(
        (Some("path"), Some("const char *")),
        (list[1]["name"].as_str(), list[1]["type"].as_str())
    );
    assert!(!s
        .faults()
        .iter()
        .any(|f| f.at.contains("params[1]") && f.code == "missing-source"));

    // The flow, on a fresh entry alike.
    let mut s = fresh("flow");
    s.accept_flow(&passes, 1).expect("accepted");
    assert_eq!(params(&s)[1]["name"], "path");

    // Control: an arity chosen as 1 has no arg 1 to add.
    let mut s = fresh("arity");
    s.set_arity(&passes, "1").expect("within the bounds");
    let before = s.names().clone();
    let why = s
        .take_suggestion(&passes, 1, 1)
        .expect_err("past the arity chosen");
    assert!(why.0.contains("arity chosen is 1"), "{}", why.0);
    assert!(s.accept_flow(&passes, 1).is_err());
    assert_eq!(before, *s.names());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn parameter_edits_add_missing_slots_with_the_same_bounds_as_a_take() {
    use atlas_app::Part;

    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let passes = nid("sceTinyPassesSecond");
    let mut s = session_measured(&dir, |m| {
        m["functions"][&passes]["arity"]["floor"]["value"] = json!(1);
        m["functions"][&passes]["arity"]["ceiling"]["value"] = json!(2);
    });
    let before = s.names().clone();
    let why = s.set_param(&passes, 1, Part::Name, "path").unwrap_err();
    assert!(why.0.contains("name the function first"), "{}", why.0);
    assert_eq!(s.names(), &before);

    s.name_function(&passes, "sceTinyPassesSecond").unwrap();
    let before = s.names().clone();
    for (part, text) in [(Part::Name, "path"), (Part::Type, "int")] {
        let why = s.set_param(&passes, 2, part, text).unwrap_err();
        assert!(why.0.contains("past what is measured"), "{}", why.0);
        assert_eq!(s.names(), &before);
    }
    s.set_arity(&passes, "1").unwrap();
    let before = s.names().clone();
    for (part, text) in [(Part::Name, "path"), (Part::Type, "int")] {
        let why = s.set_param(&passes, 1, part, text).unwrap_err();
        assert!(why.0.contains("arity chosen is 1"), "{}", why.0);
        assert_eq!(s.names(), &before);
    }
    // Unknown types and huge indices cannot allocate unbounded unnamed slots.
    for (index, ty) in [(0, "InventedType"), (usize::MAX, "int")] {
        assert!(s.set_param(&passes, index, Part::Type, ty).is_err());
        assert_eq!(s.names(), &before);
    }

    s.set_arity(&passes, "2").unwrap();
    s.set_param(&passes, 1, Part::Name, "path").unwrap();
    let at = s.function_entry(&passes).unwrap();
    let params = &s.names()["functions"][at]["params"];
    assert_eq!(params.as_array().unwrap().len(), 2);
    assert!(params[0]["name"].is_null());
    assert_eq!(params[1]["name"], "path");

    // The integer-position Take stays conservative after a float is introduced.
    s.set_param(&passes, 0, Part::Type, "double").unwrap();
    let before = s.names().clone();
    let why = s.params_missing(&passes, 2).unwrap_err();
    assert!(
        why.0.contains("not passed in integer register"),
        "{}",
        why.0
    );
    assert_eq!(s.names(), &before);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// atl-107.57: the take a step offers after a float names the parameter's place in the list, not
/// the argument's number: over (double, void *, void *) and a page (int32_t a, const char *second),
/// argument 0's take fills the second in the list and argument 1's the third, and the double stays
/// as it was. The control: with no float the place is the number.
#[test]
fn a_take_after_a_float_fills_the_argument_it_was_offered_for() {
    use atlas_app::{workbench::Workbench, Part};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let passes = nid("sceTinyPassesSecond");
    let taken = |at: &str, mixed: bool| -> Vec<(Option<String>, String)> {
        let mut s = with_page(&dir.join(at), "second");
        if mixed {
            s.add_param(&passes).expect("a parameter");
            s.set_param(&passes, 0, Part::Type, "double")
                .expect("typed");
        }
        let mut wb = Workbench::new(s);
        for argument in 0..2 {
            let progress = wb.function_progress(&passes);
            let step = atlas_app::steps::of(&wb.session, &passes, progress.as_ref(), &[])
                .steps
                .into_iter()
                .find(|s| s.kind == atlas_app::steps::Kind::Param && s.position == Some(argument))
                .expect("the argument's step");
            let function = atlas_api::FunctionId::base("libSceTiny", passes.clone());
            let edit = atlas_app::api::function::take(&function, &step.take.expect("a take")).edit;
            let atlas_api::Edit::TakeSuggestion { index, rank, .. } = edit else {
                panic!("{edit:?}");
            };
            assert_eq!(argument + usize::from(mixed), index);
            wb.session
                .take_suggestion(&passes, index, rank as usize)
                .expect("taken");
        }
        let i = wb.session.function_entry(&passes).expect("an entry");
        wb.session.names()["functions"][i]["params"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|p| {
                (
                    p["name"].as_str().map(str::to_string),
                    p["type"].as_str().unwrap_or("").to_string(),
                )
            })
            .collect()
    };
    let page = [
        (Some("a".to_string()), "int32_t".to_string()),
        (Some("second".to_string()), "const char *".to_string()),
    ];
    let mixed = taken("mixed", true);
    assert_eq!((None, "double".to_string()), mixed[0]);
    assert_eq!(page, mixed[1..]);
    assert_eq!(page.to_vec(), taken("plain", false));
}

/// atl-107.57: a flow reaches a callee's register, so the name it proposes is that of the callee's
/// integer argument, never of a float before it in the list. The control: with an integer there,
/// the register is that parameter's.
#[test]
fn a_flow_into_a_callee_with_a_float_takes_the_name_of_the_register() {
    use atlas_app::{Part, Sourced};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let takes = nid("sceTinyTakesPath");
    let proposed = |at: &str, first: &str| {
        let mut s = session(&dir.join(at));
        s.add_param(&takes).expect("a parameter");
        for (i, name, ty) in [(0, "scale", first), (1, "path", "const char *")] {
            s.set_param(&takes, i, Part::Type, ty).expect("typed");
            s.set_param(&takes, i, Part::Name, name).expect("named");
            s.set_source(
                &takes,
                Sourced::Param(i),
                json!({"for": ["name", "type"], "kind": "measurement", "fact": "a test"}),
            )
            .expect("sourced");
        }
        s.flow_proposals(&nid("sceTinyPassesSecond"), 1)
            .into_iter()
            .map(|(name, _)| name)
            .next()
    };
    assert_eq!(Some("path"), proposed("float", "double").as_deref());
    assert_eq!(Some("scale"), proposed("integer", "long").as_deref());
}

/// atl-107.57: a type nothing can place after them leaves the parameters before it their numbers.
/// Over (double, void *, SceUnknownThing or an array by value) and a page (int32_t a, const char
/// *second), argument 0's card and its take are the second parameter's, and the double stays as it
/// was. A parameter after it that has a name is offered no take over it. The control: a plain
/// integer in the float's place, whose card and take are the first parameter's.
#[test]
fn a_take_before_a_type_with_no_place_leaves_the_float() {
    use atlas_app::{workbench::Workbench, Part};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let passes = nid("sceTinyPassesSecond");
    // The place of argument 0's card row; the takes offered for arguments 0 and 1; and the types
    // of the list once argument 0's is taken.
    let run = |at: &str, first: &str, last: &str, named: bool| {
        let mut s = with_page(&dir.join(at), "second");
        s.add_param(&passes).expect("a parameter");
        for (i, ty) in [(0, first), (1, "void *"), (2, last)] {
            s.set_param(&passes, i, Part::Type, ty).expect("typed");
        }
        if named {
            s.set_param(&passes, 2, Part::Name, "own").expect("named");
        }
        let mut wb = Workbench::new(s);
        let (_, rows) = wb.parameters(&passes);
        let row = rows.iter().find(|r| r.argument == Some(0)).expect("a row");
        assert_eq!("a", row.suggestions[0].name);
        let progress = wb.function_progress(&passes);
        let steps = atlas_app::steps::of(&wb.session, &passes, progress.as_ref(), &[]).steps;
        let take = |argument| {
            let step = steps
                .iter()
                .find(|s| s.kind == atlas_app::steps::Kind::Param && s.position == Some(argument))
                .expect("the argument's step");
            step.take.as_ref().map(|t| match t.taking {
                atlas_app::steps::Taking::Suggestion { index, rank } => (index, rank),
                _ => panic!("no suggestion"),
            })
        };
        let taken = [take(0), take(1)];
        let (index, rank) = taken[0].expect("argument 0's take");
        wb.session
            .take_suggestion(&passes, index, rank)
            .expect("taken");
        let i = wb.session.function_entry(&passes).expect("an entry");
        let types: Vec<String> = wb.session.names()["functions"][i]["params"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|p| p["type"].as_str().unwrap_or("").to_string())
            .collect();
        (row.position, taken.map(|t| t.map(|(i, _)| i)), types)
    };
    for (at, last) in [("unknown", "SceUnknownThing"), ("array", "int[4]")] {
        let (row, takes, types) = run(at, "double", last, false);
        assert_eq!((1, [Some(1), Some(2)]), (row, takes), "{last}");
        assert_eq!(vec!["double", "int32_t", last], types);
    }
    let (_, takes, _) = run("named", "double", "SceUnknownThing", true);
    assert_eq!([Some(1), None], takes);
    let (row, takes, types) = run("control", "long", "SceUnknownThing", false);
    assert_eq!((0, [Some(0), Some(1)]), (row, takes));
    assert_eq!(vec!["int32_t", "void *", "SceUnknownThing"], types);
}
