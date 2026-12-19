//! Thunk signature evidence, using only import-bound synthetic modules and broken controls.
#[path = "../../atlas-cli/src/mcp.rs"]
mod mcp;
mod support;

use atlas_api::*;
use atlas_app::{api::App, tiny};
use atlas_testkit::temp::TempDir;
use serde_json::{json, Value};

const MODEL: &str = "synthetic/thunk-reader";
const CALLER_IMAGE: &str = "libSceTinyCaller.sprx";

struct Fixture {
    root: TempDir,
    owner: Value,
    caller: Value,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let owner = atlas_testkit::sce::build_exporting(
            &root.join("build-owner"),
            &[
                "-DTINY_SIGNATURE_THUNKS",
                "-fasynchronous-unwind-tables",
                "-Wl,--eh-frame-hdr",
            ],
            &[
                "sceTinyThunk",
                "sceTinyThunkTwo",
                "sceTinyThunkTrailing",
                "sceTinyThunkAlias",
            ],
        )
        .unwrap();
        let caller = atlas_testkit::sce::build_thunk_caller(&root.join("build-caller")).unwrap();
        let dir = root.join("store/ps4/firmware/11.00/system/common/lib");
        std::fs::create_dir_all(&dir).unwrap();
        let measure = |binary: &std::path::Path, library: &str| {
            let path = dir.join(format!("{library}.sprx"));
            std::fs::copy(binary, &path).unwrap();
            atlas_measure::ingest::ingest(
                &path,
                &atlas_measure::ingest::Options {
                    library: library.into(),
                    firmware: Some("11.00".into()),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let fixture = Self {
            owner: measure(&owner, tiny::TINY),
            caller: measure(&caller, tiny::TINY_CALLER),
            root,
        };
        fixture.write_measurement(&fixture.owner, "ps4");
        fixture.write_measurement(&fixture.caller, "ps4");
        fixture
    }

    fn write_measurement(&self, measured: &Value, platform: &str) {
        atlas_format::layout::write(
            &self
                .root
                .join(format!("measured/{platform}"))
                .join(measured["library"].as_str().unwrap()),
            measured,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
    }

    fn app(&self) -> App {
        let mut inputs = atlas_app::launch::Inputs::new(
            &self.root,
            self.root.join("store"),
            support::settings(),
        );
        inputs.pinned_pages = false;
        App::open(inputs, None, tiny::TINY, "synthetic thunk callers").unwrap()
    }

    fn persisted_faults(&self, names: &Value) -> Vec<atlas_choices::names::Fault> {
        let text = atlas_choices::names::write(names.as_object().unwrap(), "");
        let session = atlas_app::Session::from_parts(
            atlas_app::NamesPath::new(self.root.join("names/libSceTiny.yaml")).unwrap(),
            self.owner.clone(),
            Some(&text),
        )
        .unwrap()
        .with_images(self.root.join("store"), None)
        .with_annotations(&self.root.join("annotations"))
        .unwrap();
        session.check_faults().unwrap()
    }
}

fn function(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
}

fn source(app: &App, library: &str, name: &str) -> Source {
    let listing = app
        .listing(
            app.revision(),
            &FunctionId::base(library, atlas_shared::nid(name)),
        )
        .unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| {
            line.address.is_some()
                && line
                    .line
                    .tokens
                    .iter()
                    .any(|token| token.text.trim() == "test")
        })
        .or_else(|| listing.lines.iter().find(|line| line.address.is_some()))
        .unwrap();
    Source::ModelReading {
        model: MODEL.into(),
        image: listing.image.unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
    }
}

fn ask(app: &App, function: &FunctionId, part: &str, source: &Source) -> Checked {
    app.check_source(
        app.revision(),
        &CheckAsk {
            of: FormFor::Part {
                function: function.clone(),
                part: part.into(),
            },
            pick: source.pick(),
            also: vec![],
        },
    )
    .unwrap()
}

fn submission(app: &App, f: &FunctionId, mut edits: Vec<Edit>) -> SubmitFunction {
    if !edits
        .iter()
        .any(|edit| matches!(edit, Edit::FunctionName { .. }))
    {
        let name = ["sceTinyThunk", "sceTinyThunkTwo", "sceTinyThunkTrailing"]
            .into_iter()
            .find(|name| atlas_shared::nid(name) == f.function)
            .unwrap();
        edits.insert(
            0,
            Edit::FunctionName {
                function: f.clone(),
                name: name.into(),
            },
        );
    }
    SubmitFunction {
        against: app.revision(),
        function: f.clone(),
        model: MODEL.into(),
        batch: Edit::Batch { edits },
    }
}

fn returns(f: &FunctionId, source: &Source) -> Edit {
    Edit::Returns {
        function: f.clone(),
        ty: "int32_t".into(),
        source: source.clone(),
        also: vec![],
    }
}

fn accepted_edits(app: &App, f: &FunctionId, caller: &Source) -> Vec<Edit> {
    let own = source(app, tiny::TINY, "sceTinyThunk");
    let mut edits = vec![
        Edit::FunctionName {
            function: f.clone(),
            name: "sceTinyThunk".into(),
        },
        Edit::Doc {
            function: f.clone(),
            param: None,
            text: "A synthetic import thunk.".into(),
            source: own.clone(),
            also: vec!["name".into()],
        },
        returns(f, caller),
        Edit::Arity {
            function: f.clone(),
            arity: 1,
            source: caller.clone(),
            also: vec![],
        },
        Edit::Param {
            function: f.clone(),
            index: 0,
            part: Part::Name,
            text: "out".into(),
            source: caller.clone(),
            also: vec![],
        },
        Edit::Param {
            function: f.clone(),
            index: 0,
            part: Part::Type,
            text: "int32_t *".into(),
            source: caller.clone(),
            also: vec![],
        },
    ];
    let preview = app
        .preview_submit_function(submission(app, f, edits.clone()))
        .unwrap();
    let keys = preview
        .reading
        .items
        .iter()
        .filter(|i| !i.settled())
        .map(|i| i.key.clone())
        .chain(
            preview
                .steps
                .iter()
                .flat_map(|steps| &steps.steps)
                .filter(|s| {
                    s.form
                        && s.state != StepState::Done
                        && s.state != StepState::Waiting
                        && s.kind != "ready"
                })
                .map(words::step_key),
        );
    edits.extend(keys.map(|item| Edit::ReadingOpen {
        function: f.clone(),
        item,
        reason: Some("Synthetic evidence still needed".into()),
        source: own.clone(),
    }));
    edits
}

fn image_mismatch(result: SubmitResult) {
    let Err(SubmitRefusal::Items { items }) = result else {
        panic!("expected refusal: {result:?}")
    };
    assert!(
        items
            .iter()
            .any(|i| i.why.contains("is not the entry's image")),
        "{items:?}"
    );
}

#[test]
fn signature_forms_and_gate_require_a_thunk_and_its_import_bound_caller() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let thunk = function("sceTinyThunk");
    let caller = source(&app, tiny::TINY_CALLER, "sceTinyThunkCaller");
    for part in ["returns", "arity", "0.type", "0.name"] {
        let checked = ask(&app, &thunk, part, &caller);
        assert!(checked.refused.is_none(), "{part}: {checked:?}");
    }
    // Same image has the import, but these functions do not call this NID.
    for name in [
        "sceTinyCallerOne",
        "sceTinyThunkTwoCaller",
        "sceTinyThunkAliasCaller",
    ] {
        let other = source(&app, tiny::TINY_CALLER, name);
        assert!(ask(&app, &thunk, "returns", &other).refused.is_some());
        image_mismatch(app.submit_function(submission(
            &app,
            &thunk,
            vec![returns(&thunk, &other)],
        )));
    }
    // The control really calls its export, whose two instructions must not qualify.
    for (name, caller) in [
        ("sceTinyThunkTwo", "sceTinyThunkTwoCaller"),
        ("sceTinyThunkTrailing", "sceTinyThunkTrailingCaller"),
    ] {
        let two = function(name);
        let other = source(&app, tiny::TINY_CALLER, caller);
        let own = source(&app, tiny::TINY, name);
        assert!(ask(&app, &two, "returns", &own).refused.is_none());
        image_mismatch(app.submit_function(submission(&app, &two, vec![returns(&two, &other)])));
    }
    for part in ["name", "doc", "returns_doc", "0.doc"] {
        let checked = ask(&app, &thunk, part, &caller);
        assert!(checked.refused.is_some(), "{part}: {checked:?}");
    }
    let mixed = app
        .check_source(
            app.revision(),
            &CheckAsk {
                of: FormFor::Part {
                    function: thunk.clone(),
                    part: "returns".into(),
                },
                pick: caller.pick(),
                also: vec!["name".into()],
            },
        )
        .unwrap();
    assert!(mixed.refused.is_some());
    image_mismatch(app.submit_function(submission(
        &app,
        &thunk,
        vec![Edit::Doc {
            function: thunk.clone(),
            param: None,
            text: "Cannot cite a caller.".into(),
            source: caller.clone(),
            also: vec![],
        }],
    )));
    let mut forged = caller.clone();
    if let Source::ModelReading { insn, .. } = &mut forged {
        *insn = "nop".into();
    }
    assert!(ask(&app, &thunk, "returns", &forged).refused.is_some());
    let edits = accepted_edits(&app, &thunk, &caller);
    app.submit_function(submission(&app, &thunk, edits))
        .unwrap();
}

#[test]
fn caller_signature_is_saved_and_published_with_its_image_through_mcp() {
    let fixture = Fixture::new();
    let mut app = fixture.app();
    let f = function("sceTinyThunk");
    let caller = source(&app, tiny::TINY_CALLER, "sceTinyThunkCaller");
    let edits = accepted_edits(&app, &f, &caller);
    let result = mcp::submit_tests::submitted(&mut app, &submission(&fixture.app(), &f, edits));
    assert_eq!(result["isError"], false, "{result}");
    let names = atlas_choices::names::read(
        &std::fs::read_to_string(fixture.root.join("names/libSceTiny.yaml")).unwrap(),
    )
    .unwrap();
    let persisted = fixture.persisted_faults(&Value::Object(names.clone()));
    assert!(persisted.is_empty(), "{persisted:?}");
    let sources =
        atlas_app::reading::faults(&names, &[&fixture.owner], Some(&fixture.root.join("store")));
    // Without project measurements a foreign image is still refused, never trusted from the source.
    assert!(sources.0.iter().any(|f| f.code == "reading-image-mismatch"));
    let function = names["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["function"] == "sceTinyThunk")
        .unwrap();
    assert_eq!(function["returns"], "int32_t");
    assert_eq!(function["arity"]["value"], 1);
    assert_eq!(function["params"][0]["type"], "int32_t *");
    for entry in [&function["arity"], &function["params"][0]] {
        assert!(entry["sources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|source| source["image"] == CALLER_IMAGE));
    }
    let published = atlas_choices::names::describe_published_sources(function);
    assert!(
        published.iter().any(|s| s.contains(CALLER_IMAGE)),
        "{published:?}"
    );
    let mut removed = function.clone();
    for source in removed["sources"].as_array_mut().unwrap() {
        source["image"] = "libSceTiny.sprx".into();
    }
    assert!(!atlas_choices::names::describe_published_sources(&removed)
        .iter()
        .any(|s| s.contains(CALLER_IMAGE)));
    let paths = atlas_generate::reader::Paths {
        measured: fixture.root.join("measured"),
        names: fixture.root.join("names"),
        external: fixture.root.join("external/ps4libdoc"),
        freebsd_man: fixture.root.join(atlas_external::freebsd_doc::DIR),
        include: fixture.root.join("include"),
    };
    let pinned = support::settings().pinned();
    for (name, text) in
        atlas_generate::outputs::trees(&paths, &pinned, atlas_format::firmware::ROWS).unwrap()
    {
        let path = paths.include.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let site = atlas_generate::outputs::site(&paths, &pinned, &[]).unwrap();
    let url = atlas_generate::reader::function_url(tiny::TINY, "sceTinyThunk");
    let page = String::from_utf8_lossy(&site[&url]);
    let evidence = published
        .iter()
        .find(|source| source.contains(CALLER_IMAGE))
        .unwrap();
    assert!(page.contains(evidence), "{page}");
    let mut without = names.clone();
    without["functions"] = json!([removed]);
    std::fs::write(
        fixture.root.join("names/libSceTiny.yaml"),
        atlas_choices::names::write(&without, ""),
    )
    .unwrap();
    let site = atlas_generate::outputs::site(&paths, &pinned, &[]).unwrap();
    let page = String::from_utf8_lossy(&site[&url]);
    assert!(!page.contains(evidence));
    std::fs::write(
        fixture.root.join("names/libSceTiny.yaml"),
        atlas_choices::names::write(&names, ""),
    )
    .unwrap();
    // Reopening validates the persisted choices through the same gate.
    let reopened = fixture.app();
    let steps = reopened.steps(reopened.revision(), &f).unwrap();
    assert!(
        steps
            .steps
            .iter()
            .filter(|s| s.form && ["returns", "arity", "param"].contains(&s.kind.as_str()))
            .all(|s| s.held.is_some() && matches!(s.state, StepState::Done | StepState::Waiting)),
        "{steps:#?}"
    );
    let declaration = reopened.declaration(reopened.revision(), &f).unwrap();
    assert!(declaration
        .sources
        .iter()
        .any(|source| source.text.contains(CALLER_IMAGE)));
}

#[test]
fn persisted_signature_exception_excludes_names_documentation_and_bindings() {
    let fixture = Fixture::new();
    let app = fixture.app();
    let caller = source(&app, tiny::TINY_CALLER, "sceTinyThunkCaller");
    let source_for = |part: &str| {
        let mut source = serde_json::to_value(&caller).unwrap();
        source["for"] = json!([part]);
        source
    };
    let names = |entry: Value| json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY, "functions": [entry]});
    for (part, accepted) in [
        ("returns", true),
        ("name", false),
        ("doc", false),
        ("returns_doc", false),
    ] {
        let doc = names(
            json!({"function": "sceTinyThunk", "returns": "int32_t", "sources": [source_for(part)]}),
        );
        let faults = fixture.persisted_faults(&doc);
        assert_eq!(
            !faults.iter().any(|f| f.code == "reading-image-mismatch"),
            accepted,
            "{part}: {faults:?}"
        );
    }
    for (part, accepted) in [("name", true), ("type", true), ("doc", false)] {
        let doc = names(
            json!({"function": "sceTinyThunk", "params": [{"name": "out", "type": "int32_t *", "sources": [source_for(part)]}]}),
        );
        let faults = fixture.persisted_faults(&doc);
        assert_eq!(
            !faults.iter().any(|f| f.code == "reading-image-mismatch"),
            accepted,
            "param {part}: {faults:?}"
        );
    }
    let mut doc = names(json!({"function": "sceTinyThunk"}));
    doc["constants"] = json!([{"set": "SyntheticResults", "kind": "enum", "base": "int32_t"}]);
    doc["bindings"] = json!([{"set": "SyntheticResults", "function": "sceTinyThunk", "returns": true, "sources": [source_for("binding")]}]);
    let faults = fixture.persisted_faults(&doc);
    assert!(
        faults.iter().any(|f| f.code == "reading-image-mismatch"),
        "{faults:?}"
    );
    doc["bindings"][0]["sources"][0] = json!({"kind": "reading", "for": ["binding"], "image": "libSceTiny.sprx", "at": fixture.owner["functions"][&atlas_shared::nid("sceTinyThunk")]["address"]});
    let faults = fixture.persisted_faults(&doc);
    assert!(
        !faults.iter().any(|f| f.code == "reading-image-mismatch"),
        "{faults:?}"
    );
}

#[test]
fn caller_in_another_firmware_or_platform_keeps_the_image_mismatch() {
    let fixture = Fixture::new();
    let f = function("sceTinyThunk");
    let app = fixture.app();
    let caller = source(&app, tiny::TINY_CALLER, "sceTinyThunkCaller");
    assert!(ask(&app, &f, "returns", &caller).refused.is_none());
    for (platform, firmware) in [("ps4", "10.00"), ("ps5", "11.00")] {
        std::fs::remove_dir_all(fixture.root.join("measured/ps4/libSceTinyCaller")).unwrap();
        let mut other = fixture.caller.clone();
        other["image"]["platform"] = json!(platform);
        other["image"]["firmware"] = json!(firmware);
        // Plant the mismatching identity in the selected tree too: path selection alone
        // cannot prove the platform. Both binaries exist, so missing bytes cannot refuse it.
        fixture.write_measurement(&other, "ps4");
        let foreign = fixture.root.join(format!(
            "store/{platform}/firmware/{firmware}/system/common/lib"
        ));
        std::fs::create_dir_all(&foreign).unwrap();
        std::fs::copy(
            fixture
                .root
                .join("store/ps4/firmware/11.00/system/common/lib/libSceTinyCaller.sprx"),
            foreign.join(CALLER_IMAGE),
        )
        .unwrap();
        let mut app = fixture.app();
        image_mismatch(app.submit_function(submission(&app, &f, vec![returns(&f, &caller)])));
        // Restore the exact same caller's measurement as the positive control.
        fixture.write_measurement(&fixture.caller, "ps4");
        assert!(ask(&fixture.app(), &f, "returns", &caller)
            .refused
            .is_none());
    }
}

#[test]
fn the_same_nid_bound_to_another_library_is_not_this_exports_caller() {
    let fixture = Fixture::new();
    let f = function("sceTinyThunk");
    let caller = source(&fixture.app(), tiny::TINY_CALLER, "sceTinyThunkCaller");
    assert!(ask(&fixture.app(), &f, "returns", &caller)
        .refused
        .is_none());
    let path = fixture
        .root
        .join("store/ps4/firmware/11.00/system/common/lib/libSceTinyCaller.sprx");
    let original = std::fs::read(&path).unwrap();
    let mut changed = original.clone();
    let from = b"libSceTiny\0";
    let to = b"libSynTiny\0";
    let positions: Vec<_> = changed
        .windows(from.len())
        .enumerate()
        .filter_map(|(i, bytes)| (bytes == from).then_some(i))
        .collect();
    assert!(!positions.is_empty());
    for at in positions {
        changed[at..at + to.len()].copy_from_slice(to);
    }
    std::fs::write(&path, &changed).unwrap();
    let mut measured = fixture.caller.clone();
    measured["image"]["sha256"] = atlas_shared::sha256(&changed).into();
    fixture.write_measurement(&measured, "ps4");
    let mut app = fixture.app();
    image_mismatch(app.submit_function(submission(&app, &f, vec![returns(&f, &caller)])));
    std::fs::write(path, original).unwrap();
    fixture.write_measurement(&fixture.caller, "ps4");
    assert!(ask(&fixture.app(), &f, "returns", &caller)
        .refused
        .is_none());
}
