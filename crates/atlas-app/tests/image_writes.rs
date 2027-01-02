//! Image-aware editing through the API and the actual MCP wire, over synthetic modules only.
#[path = "../../atlas-cli/src/mcp.rs"]
mod mcp;
mod support;

use atlas_api::*;
use atlas_app::{api::App, tiny};
use atlas_testkit::temp::TempDir;
use serde_json::json;

const MODEL: &str = "synthetic/image-reader";

fn fixture() -> (TempDir, tiny::ImageReads) {
    fixture_with_layouts(false)
}

fn fixture_with_layouts(layouts: bool) -> (TempDir, tiny::ImageReads) {
    let root = TempDir::new().unwrap();
    let flags = [
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
        "-DTINY_RETURNS_ONE",
    ];
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            flags[0],
            flags[1],
            flags[2],
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
        ],
        &["fnNoArgs", "sceTinyStoresPair", "sceTinyAddedLater"],
        tiny::TINY,
    )
    .unwrap();
    let mut exports = vec![
        "fnBumps",
        "fnNoArgs",
        "sceTinyStoresPair",
        "sceTinySdkViaCallee",
    ];
    if layouts {
        exports.extend(["sceTinyPassesField", "sceTinyPassesFieldComputed"]);
    }
    let alternate =
        atlas_testkit::sce::build_copy_as(&root.join("alternate"), &flags, &exports, tiny::TINY)
            .unwrap();
    let mut fixture = tiny::image_reads(&root, &base, &alternate, &support::settings()).unwrap();
    fixture.export.function = atlas_shared::nid("sceTinySdkViaCallee");
    (root, fixture)
}

/// A reading of the function's first instruction.
fn source(app: &App, function: &FunctionId) -> Source {
    source_where(app, function, |_| true)
}

/// A reading of the instruction that makes the 1 that the function returns (-DTINY_RETURNS_ONE).
fn source_of_one(app: &App, function: &FunctionId) -> Source {
    source_where(app, function, |insn| {
        insn.split_whitespace().eq(["mov", "eax,", "1"])
    })
}

fn source_where(app: &App, function: &FunctionId, wanted: impl Fn(&str) -> bool) -> Source {
    let listing = app.listing(app.revision(), function).unwrap();
    let text = |line: &ListingLine| {
        atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        )
    };
    let mut lines = listing.lines.iter().filter(|l| l.address.is_some());
    let Some(line) = lines.find(|l| wanted(&text(l))) else {
        let all: Vec<_> = listing.lines.iter().map(text).collect();
        panic!("no such instruction: {all:#?}");
    };
    Source::ModelReading {
        model: MODEL.into(),
        image: listing.image.clone().unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: text(line),
    }
}

fn edits(app: &App, f: &FunctionId) -> Vec<Edit> {
    let source = source(app, f);
    let internal = f.function.starts_with("fn_");
    let pair = f.function == atlas_shared::nid("sceTinyStoresPair");
    let mut edits = if internal {
        vec![Edit::Label {
            function: f.clone(),
            address: app.function_c(app.revision(), f).unwrap().address,
            name: "synthetic_alternate_worker".into(),
            source: source.clone(),
            prototype: None,
            description: None,
        }]
    } else {
        vec![
            Edit::FunctionName {
                function: f.clone(),
                name: if pair {
                    "sceTinyStoresPair"
                } else {
                    "sceTinySdkViaCallee"
                }
                .into(),
            },
            Edit::Doc {
                function: f.clone(),
                param: None,
                text: "A synthetic image function.".into(),
                source: source.clone(),
                also: vec!["name".into()],
            },
            Edit::Returns {
                function: f.clone(),
                ty: "uint32_t".into(),
                source: source.clone(),
                also: vec![],
            },
            // This image test submits a usable prototype, rather than a return
            // choice whose unspecified argument list keeps it out of the C.
            Edit::Arity {
                function: f.clone(),
                arity: if pair { 2 } else { 0 },
                source: source.clone(),
                also: vec![],
            },
        ]
    };
    if pair {
        for (index, name) in ["first", "second"].into_iter().enumerate() {
            for (part, text) in [(Part::Type, "uint64_t"), (Part::Name, name)] {
                edits.push(Edit::Param {
                    function: f.clone(),
                    index,
                    part,
                    text: text.into(),
                    source: source.clone(),
                    also: vec![],
                });
            }
        }
    }
    // A real prototype can change which locals exist. Leave open the pending C's
    // reading, as an MCP client does after previewing a signature change.
    let preview = app
        .preview_submit_function(SubmitFunction {
            against: app.revision(),
            function: f.clone(),
            model: MODEL.into(),
            batch: Edit::Batch {
                edits: edits.clone(),
            },
        })
        .unwrap();
    let mut keys: Vec<_> = preview
        .reading
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| i.key)
        .collect();
    if !internal {
        keys.extend(
            preview
                .steps
                .into_iter()
                .flat_map(|steps| steps.steps)
                .filter(|s| {
                    s.form
                        && s.state != StepState::Done
                        && s.state != StepState::Waiting
                        && !["ready", "name", "doc", "returns"].contains(&s.kind.as_str())
                })
                .map(|s| words::step_key(&s)),
        );
    }
    edits.extend(keys.into_iter().map(|item| Edit::ReadingOpen {
        function: f.clone(),
        item,
        reason: Some("Needs a synthetic caller".into()),
        source: source.clone(),
    }));
    edits
}

fn submission(app: &App, function: &FunctionId) -> SubmitFunction {
    SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: MODEL.into(),
        batch: Edit::Batch {
            edits: edits(app, function),
        },
    }
}

fn drop_images(submission: &SubmitFunction) -> SubmitFunction {
    // Remove only identity image fields, retaining the exact same evidence and edit values.
    fn drop(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(o) => {
                if o.contains_key("library") && o.get("function").is_some_and(|v| v.is_string()) {
                    o.remove("image");
                }
                for v in o.values_mut() {
                    drop(v);
                }
            }
            serde_json::Value::Array(a) => {
                for v in a {
                    drop(v);
                }
            }
            _ => {}
        }
    }
    let mut value = json!(submission);
    drop(&mut value);
    serde_json::from_value(value).unwrap()
}

#[test]
fn api_alternate_export_and_internal_submit_with_dropped_image_controls() {
    let (root, mut f) = fixture();
    let base_c = f.app.function_c(f.app.revision(), &f.base).unwrap();
    let base_steps = f.app.steps(f.app.revision(), &f.base).unwrap();
    for id in [&f.export, &f.internal] {
        let submission = submission(&f.app, id);
        let revision = f.app.revision();
        let refused = f.app.submit_function(drop_images(&submission));
        assert!(
            matches!(
                refused,
                Err(SubmitRefusal::Request {
                    why: Refusal::NotFound { .. }
                })
            ),
            "{refused:?}"
        );
        assert_eq!(f.app.revision(), revision);
        assert!(f.app.unsaved(revision).unwrap().is_empty() || id == &f.internal);
        f.app.submit_function(submission).unwrap();
        let c = f.app.function_c(f.app.revision(), id).unwrap();
        assert_eq!(
            c.name,
            if id == &f.export {
                "sceTinySdkViaCallee"
            } else {
                "synthetic_alternate_worker"
            }
        );
        assert_eq!(c.image.as_deref(), id.image.as_deref());
        assert!(f.app.reading(f.app.revision(), id).unwrap().may_submit());
    }
    assert_eq!(f.app.function_c(f.app.revision(), &f.base).unwrap(), base_c);
    assert_eq!(f.app.steps(f.app.revision(), &f.base).unwrap(), base_steps);
    let unsaved = f.app.unsaved(f.app.revision()).unwrap();
    assert!(
        unsaved.files.iter().any(|f| f.file == "names"),
        "{unsaved:?}"
    );
    assert!(
        unsaved.files.iter().any(|f| f.file == "annotations"),
        "{unsaved:?}"
    );
    // Saving and reopening prove the image digest, rather than a temporary read view, owns annotations.
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    let saved = f
        .app
        .history(f.app.revision())
        .unwrap()
        .last_save
        .unwrap_or_default();
    assert!(saved.refused.is_empty(), "{saved:?}");
    assert!(!root.join("annotations/ps4/11.00/libSceTiny.yaml").exists());
    assert!(f.app.unsaved(f.app.revision()).unwrap().is_empty());
    let mut inputs = atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    let reopened = App::opened(inputs, None, None, "synthetic saved images").unwrap();
    assert_eq!(
        reopened
            .function_c(reopened.revision(), &f.internal)
            .unwrap()
            .name,
        "synthetic_alternate_worker"
    );
    assert_eq!(
        reopened.function_c(reopened.revision(), &f.base).unwrap(),
        base_c
    );
}

#[test]
fn alternate_sources_refuse_base_image_evidence_with_own_source_control() {
    let (_root, mut f) = fixture();
    for id in [&f.export, &f.internal] {
        let own = submission(&f.app, id);
        let base_source = source(&f.app, &f.base);
        let mut bad = json!(&own);
        fn replace(v: &mut serde_json::Value, source: &serde_json::Value) {
            match v {
                serde_json::Value::Object(o)
                    if o.get("kind").is_some_and(|k| k == "model-reading") =>
                {
                    *v = source.clone();
                }
                serde_json::Value::Object(o) => {
                    for v in o.values_mut() {
                        replace(v, source);
                    }
                }
                serde_json::Value::Array(a) => {
                    for v in a {
                        replace(v, source);
                    }
                }
                _ => {}
            }
        }
        replace(&mut bad, &json!(base_source));
        let revision = f.app.revision();
        let refused = f.app.submit_function(serde_json::from_value(bad).unwrap());
        assert!(
            matches!(&refused, Err(SubmitRefusal::Items { items }) if items.iter().any(|i| i.source.as_ref() == Some(&base_source))),
            "{refused:?}"
        );
        assert_eq!(f.app.revision(), revision);
        f.app.submit_function(own).unwrap();
    }
}

#[test]
fn mcp_alternate_export_and_internal_submit_with_dropped_image_controls() {
    let (_root, mut f) = fixture();
    for id in [&f.export, &f.internal] {
        let submission = submission(&f.app, id);
        let refused = mcp::submit_tests::submitted(&mut f.app, &drop_images(&submission));
        assert_eq!(refused["isError"], true, "{refused}");
        assert_eq!(refused["structuredContent"]["refusal"], "request");
        let accepted = mcp::submit_tests::submitted(&mut f.app, &submission);
        assert_eq!(accepted["isError"], false, "{accepted}");
        assert!(accepted["structuredContent"]["save"]["refused"]
            .as_array()
            .unwrap()
            .is_empty());
        assert!(f.app.unsaved(f.app.revision()).unwrap().is_empty());
        assert_eq!(
            f.app
                .function_c(f.app.revision(), id)
                .unwrap()
                .image
                .as_deref(),
            id.image.as_deref()
        );
    }
}

#[test]
fn source_forms_and_local_commands_use_the_function_image_with_base_controls() {
    let (_root, mut f) = fixture();
    let base_source = source(&f.app, &f.base);
    let mut locals_edited = 0;
    for id in [&f.export, &f.internal] {
        let c = f.app.function_c(f.app.revision(), id).unwrap();
        let of = if id == &f.export {
            FormFor::Part {
                function: id.clone(),
                part: "name".into(),
            }
        } else {
            FormFor::Label {
                function: id.clone(),
                address: c.address,
            }
        };
        let own = source(&f.app, id);
        let form = f.app.source_form(f.app.revision(), &of).unwrap();
        assert!(json!(form).to_string().contains(id.image.as_ref().unwrap()));
        let check = |source: &Source| {
            f.app
                .check_source(
                    f.app.revision(),
                    &CheckAsk {
                        of: of.clone(),
                        pick: source.pick(),
                        also: vec![],
                    },
                )
                .unwrap()
        };
        assert!(check(&base_source).refused.is_some());
        assert!(check(&own).refused.is_none(), "{:?}", check(&own));
        for (index, storage) in c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter_map(|t| match &t.subject {
                Some(Subject::Local { storage }) => Some(storage.clone()),
                _ => None,
            })
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .take(1)
            .enumerate()
        {
            let local = LocalId {
                function: id.clone(),
                storage,
            };
            let form = f.app.customize_form(f.app.revision(), &local).unwrap();
            let command = Command {
                against: f.app.revision(),
                edit: Edit::Local(CustomizeLocal {
                    local,
                    name: format!("image_value_{index}"),
                    ty: form.ty,
                    array: form.array,
                    source: own.clone(),
                }),
            };
            let mut dropped = command.clone();
            let Edit::Local(value) = &mut dropped.edit else {
                unreachable!()
            };
            value.local.function.image = None;
            assert!(matches!(
                f.app.command(dropped),
                Err(Refusal::NotFound { .. })
            ));
            f.app.command(command).unwrap();
            locals_edited += 1;
        }
    }
    assert!(locals_edited > 0, "a real synthetic local was exercised");
}

fn git(root: &std::path::Path, args: &[&str]) {
    let out = atlas_testkit::git::git()
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn saved_alternate_commits_review_in_their_image_with_dropped_identity_controls() {
    let (root, mut f) = fixture();
    git(&root, &["init", "--quiet", "-b", "synthetic-base"]);
    git(&root, &["config", "user.name", "Synthetic image reviewer"]);
    git(
        &root,
        &["config", "user.email", "image-review@example.invalid"],
    );
    git(&root, &["config", "commit.gpgsign", "false"]);
    git(&root, &["add", "measured"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "Synthetic measurements"],
    );
    git(&root, &["switch", "--quiet", "-c", "synthetic-images"]);
    for id in [&f.export, &f.internal] {
        let submission = submission(&f.app, id);
        f.app.submit_function(submission).unwrap();
        f.app
            .command(Command {
                against: f.app.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .unwrap();
        let saved = f
            .app
            .history(f.app.revision())
            .unwrap()
            .last_save
            .unwrap_or_default();
        assert!(saved.refused.is_empty(), "{saved:?}");
        git(&root, &["add", "names", "annotations"]);
        let message = format!(
            "data: {} {}\n\nModel: {MODEL}\nPlatform: ps4\nFirmware: 11.00\nImage: {}\n",
            id.library,
            id.function,
            id.image.as_ref().unwrap()
        );
        git(&root, &["commit", "--quiet", "-m", &message]);
    }
    git(&root, &["switch", "--quiet", "synthetic-base"]);
    let started = f
        .app
        .start_job(StartJob {
            against: f.app.revision(),
            job: Job::Review {
                pr: "synthetic-images".into(),
            },
        })
        .unwrap();
    while !started.watch.progress().state.ended() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    f.app.finish_job(started.id).unwrap();
    let functions = f.app.review_functions(f.app.revision()).unwrap();
    for id in [&f.export, &f.internal] {
        let reviewed = functions
            .iter()
            .find(|r| r.id.function == *id)
            .expect("submitted image retained by review");
        assert!(
            !reviewed.changes.is_empty(),
            "the image file enters the entry diff"
        );
        let detail = f
            .app
            .review_function_detail(f.app.revision(), &reviewed.id)
            .unwrap();
        assert!(
            detail
                .c_rows
                .iter()
                .any(|r| r
                    .there
                    .as_ref()
                    .is_some_and(|s| s.contains(if id == &f.export {
                        "sceTinySdkViaCallee"
                    } else {
                        "synthetic_alternate_worker"
                    }))),
            "{detail:?}"
        );
        let mut dropped = reviewed.id.clone();
        dropped.function.image = None;
        assert!(matches!(
            f.app.review_function_detail(f.app.revision(), &dropped),
            Err(Refusal::NotFound { .. })
        ));
    }
}

#[test]
fn global_commands_require_the_alternates_own_scan_with_base_scan_and_dropped_image_controls() {
    let (root, mut fixture) = fixture();
    let id = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("fnBumps"),
        "libSceTiny_sys.sprx",
    );
    let c = fixture.app.function_c(fixture.app.revision(), &id).unwrap();
    let at = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .expect("synthetic function reads a global");
    let edit = Edit::GlobalScalar {
        function: id.clone(),
        at,
        size: 4,
        part: Part::Name,
        text: "synthetic_image_counter".into(),
        source: source(&fixture.app, &id),
    };
    // The existing base scan is not a measurement of this alternate's data.
    let revision = fixture.app.revision();
    assert!(fixture
        .app
        .command(Command {
            against: revision,
            edit: edit.clone()
        })
        .is_err());
    assert_eq!(fixture.app.revision(), revision);
    assert!(fixture.app.unsaved(revision).unwrap().is_empty());

    let alternate = atlas_measure::ingest::ingest(
        &root.join("store/ps4/firmware/11.00/system/common/lib/libSceTiny_sys.sprx"),
        &atlas_measure::ingest::Options {
            library: tiny::TINY.into(),
            ..Default::default()
        },
    )
    .unwrap();
    let mut measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    measured["globals"] = alternate["globals"].clone();
    measured["globals"]["only_in"] = json!("libSceTiny_sys.sprx");
    atlas_format::layout::write(
        &root.join("measured/ps4/libSceTiny"),
        &measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs = atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    let mut app = App::opened(inputs, None, None, "synthetic alternate global").unwrap();
    let mut dropped = edit.clone();
    let Edit::GlobalScalar { function, .. } = &mut dropped else {
        unreachable!()
    };
    function.image = None;
    assert!(matches!(
        app.command(Command {
            against: app.revision(),
            edit: dropped
        }),
        Err(Refusal::NotFound { .. })
    ));
    // Control: supplying that image's real scan permits the exact same edit and source.
    app.command(Command {
        against: app.revision(),
        edit,
    })
    .unwrap();
    assert!(json!(app.reading(app.revision(), &id).unwrap())
        .to_string()
        .contains("synthetic_image_counter"));
}

fn shared_export() -> (TempDir, App, FunctionId) {
    let (root, f) = fixture();
    let id = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid("sceTinyStoresPair"),
        "libSceTiny_sys.sprx",
    );
    assert_eq!(
        f.app.function_c(f.app.revision(), &id).unwrap().image,
        id.image
    );
    // The shared export has no public measurement in this image. Its C still owns locals.
    assert!(!f
        .app
        .reading(f.app.revision(), &id)
        .unwrap()
        .items
        .is_empty());
    (root, f.app, id)
}

fn local_id(app: &App, id: &FunctionId) -> LocalId {
    let c = app.function_c(app.revision(), id).unwrap();
    let storage = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => Some(storage.clone()),
            _ => None,
        })
        .expect("shared synthetic export has a local");
    LocalId {
        function: id.clone(),
        storage,
    }
}

fn local_edit(app: &App, id: &FunctionId) -> Edit {
    let local = local_id(app, id);
    let form = app.customize_form(app.revision(), &local).unwrap();
    Edit::Local(CustomizeLocal {
        local,
        name: "shared_image_value".into(),
        ty: form.ty,
        array: form.array,
        source: source(app, id),
    })
}

fn reading_reasons(app: &App, id: &FunctionId) -> Vec<Edit> {
    app.reading(app.revision(), id)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| Edit::ReadingOpen {
            function: id.clone(),
            item: i.key,
            reason: Some("Needs a synthetic caller".into()),
            source: source(app, id),
        })
        .collect()
}

#[test]
fn shared_export_source_form_reuses_the_resolved_image() {
    let (_root, app, id) = shared_export();
    for part in [Part::Name, Part::Type] {
        let of = FormFor::Local {
            local: local_id(&app, &id),
            part,
        };
        let form = app.source_form(app.revision(), &of).unwrap();
        assert!(json!(form.kinds)
            .to_string()
            .contains(id.image.as_ref().unwrap()));
        let own = source(&app, &id);
        let base = source(&app, &FunctionId::base(&id.library, &id.function));
        for (source, accepted) in [(own, true), (base, false)] {
            let check = app
                .check_source(
                    app.revision(),
                    &CheckAsk {
                        of: of.clone(),
                        pick: source.pick(),
                        also: vec![],
                    },
                )
                .unwrap();
            assert_eq!(check.refused.is_none(), accepted, "{check:?}");
        }
    }
}

#[test]
fn shared_export_local_edit_reuses_the_resolved_image() {
    let (_root, mut app, id) = shared_export();
    let edit = local_edit(&app, &id);
    app.command(Command {
        against: app.revision(),
        edit,
    })
    .unwrap();
    assert!(json!(app.reading(app.revision(), &id).unwrap())
        .to_string()
        .contains("shared_image_value"));
}

#[test]
fn shared_export_reading_reason_reuses_the_resolved_image() {
    let (_root, mut app, id) = shared_export();
    let edits = reading_reasons(&app, &id);
    assert!(!edits.is_empty());
    app.command(Command {
        against: app.revision(),
        edit: Edit::Batch { edits },
    })
    .unwrap();
    assert!(app.reading(app.revision(), &id).unwrap().may_submit());
}

#[test]
fn shared_export_annotation_only_submit_needs_no_base_names_measurement() {
    let (root, mut app, id) = shared_export();
    let edits = reading_reasons(&app, &id);
    assert!(!edits.is_empty());
    let submission = SubmitFunction {
        against: app.revision(),
        function: id.clone(),
        model: MODEL.into(),
        batch: Edit::Batch { edits },
    };
    let accepted = mcp::submit_tests::submitted(&mut app, &submission);
    assert_eq!(accepted["isError"], false, "{accepted}");
    assert!(
        accepted["structuredContent"]["save"]["refused"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{accepted}"
    );
    assert!(app.reading(app.revision(), &id).unwrap().may_submit());
    // No names/ choices or borrowed public measurement was needed for annotation acceptance.
    assert!(!root.join("names/libSceTiny.yaml").exists());
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
}

#[test]
fn identical_bytes_keep_base_and_alternate_annotations_separate_in_both_edit_orders() {
    for alternate_first in [false, true] {
        let (root, f) = fixture();
        drop(f);
        let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
        let base_path = modules.join("libSceTiny.sprx");
        let other_path = modules.join("libSceTiny_sys.sprx");
        std::fs::copy(&base_path, &other_path).unwrap();
        let measured = atlas_measure::ingest::ingest(
            &base_path,
            &atlas_measure::ingest::Options {
                library: tiny::TINY.into(),
                system_images: vec![other_path],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            measured["image"]["sha256"],
            measured["other_images"]["libSceTiny_sys.sprx"]["sha256"]
        );
        atlas_format::layout::write(
            &root.join("measured/ps4/libSceTiny"),
            &measured,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
        let open = || {
            let mut inputs =
                atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
            inputs.pinned_pages = false;
            App::opened(inputs, None, None, "identical synthetic images").unwrap()
        };
        let mut app = open();
        let base = FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyStoresPair"));
        let alternate = FunctionId::in_image(&base.library, &base.function, "libSceTiny_sys.sprx");
        let base_file = root.join("annotations/ps4/11.00/libSceTiny.yaml");
        let alternate_file = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
        let order = if alternate_first {
            [&alternate, &base]
        } else {
            [&base, &alternate]
        };
        for (index, id) in order.into_iter().enumerate() {
            let before_base = std::fs::read(&base_file).ok();
            let before_alternate = std::fs::read(&alternate_file).ok();
            let reasons = reading_reasons(&app, id);
            let mut edits = reasons;
            for edit in &mut edits {
                if let Edit::ReadingOpen { reason, .. } = edit {
                    *reason = Some(
                        if id == &base {
                            "Base only"
                        } else {
                            "Alternate only"
                        }
                        .into(),
                    );
                }
            }
            assert!(!edits.is_empty());
            app.command(Command {
                against: app.revision(),
                edit: Edit::Batch { edits },
            })
            .unwrap();
            app.command(Command {
                against: app.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .unwrap();
            assert!(app
                .history(app.revision())
                .unwrap()
                .last_save
                .unwrap_or_default()
                .refused
                .is_empty());
            // Controls: each edit leaves the other image's file byte-for-byte unchanged.
            if id == &alternate {
                assert_eq!(std::fs::read(&base_file).ok(), before_base);
            } else {
                assert_eq!(std::fs::read(&alternate_file).ok(), before_alternate);
            }
            let reopened = open();
            let reading = reopened.reading(reopened.revision(), id).unwrap();
            assert!(reading.items.iter().any(|i| i.left_open.as_deref()
                == Some(if id == &base {
                    "Base only"
                } else {
                    "Alternate only"
                })));
            if index == 0 {
                let other = if id == &base { &alternate } else { &base };
                assert!(reopened
                    .reading(reopened.revision(), other)
                    .unwrap()
                    .items
                    .iter()
                    .all(|i| i.left_open.is_none()));
            }
        }
        assert!(base_file.is_file());
        assert!(alternate_file.is_file());
        for path in [&base_file, &alternate_file] {
            let check = atlas_app::commands::check::Check {
                positional: vec![path.display().to_string()],
                store: Some(root.join("store")),
                no_corpora: true,
                no_hardware: true,
                ..Default::default()
            };
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let run = |out: &mut Vec<u8>, err: &mut Vec<u8>| {
                atlas_app::commands::check::check(
                    &check,
                    &support::settings(),
                    &mut atlas_app::commands::Io { out, err },
                )
            };
            assert_eq!(
                run(&mut out, &mut err),
                0,
                "{}",
                String::from_utf8_lossy(&err)
            );
            // Control: a foreign path cannot borrow the identical digest's measurement.
            let original = std::fs::read_to_string(path).unwrap();
            let mut doc = atlas_choices::annotations::read(&original).unwrap();
            doc["image"]["path"] = json!("/synthetic/foreign.sprx");
            std::fs::write(path, atlas_choices::annotations::write(&doc, "")).unwrap();
            assert_ne!(run(&mut Vec::new(), &mut Vec::new()), 0);
            std::fs::write(path, original).unwrap();
        }
    }
}

#[test]
fn base_only_export_keeps_its_forms_and_edit_with_absent_alternate_control() {
    let (_root, mut f) = fixture();
    let id = FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyAddedLater"));
    let of = FormFor::Part {
        function: id.clone(),
        part: "name".into(),
    };
    f.app.source_form(f.app.revision(), &of).unwrap();
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::FunctionName {
                function: id.clone(),
                name: "sceTinyAddedLater".into(),
            },
        })
        .unwrap();
    let alternate = FunctionId::in_image(&id.library, &id.function, "libSceTiny_sys.sprx");
    assert!(matches!(
        f.app.function_c(f.app.revision(), &alternate),
        Err(Refusal::NotFound { .. })
    ));
    assert!(matches!(
        f.app.source_form(
            f.app.revision(),
            &FormFor::Part {
                function: alternate.clone(),
                part: "name".into()
            }
        ),
        Err(Refusal::NotFound { .. })
    ));
    assert!(matches!(
        f.app.command(Command {
            against: f.app.revision(),
            edit: Edit::FunctionName {
                function: alternate,
                name: "sceTinyAddedLater".into()
            }
        }),
        Err(Refusal::NotFound { .. })
    ));
}

#[test]
fn shared_export_annotation_submit_does_not_validate_unchanged_base_names_in_the_alternate() {
    let (root, mut app, id) = shared_export();
    let base = FunctionId::base(&id.library, &id.function);
    app.command(Command {
        against: app.revision(),
        edit: Edit::Batch {
            edits: vec![
                Edit::FunctionName {
                    function: base.clone(),
                    name: "sceTinyStoresPair".into(),
                },
                Edit::Returns {
                    function: base.clone(),
                    ty: "int32_t".into(),
                    source: source(&app, &base),
                    also: vec![],
                },
                Edit::Doc {
                    function: base.clone(),
                    param: None,
                    text: "Documented in the base image.".into(),
                    source: source(&app, &base),
                    also: vec!["name".into()],
                },
            ],
        },
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    assert!(
        app.unsaved(app.revision()).unwrap().is_empty(),
        "{:?}",
        app.history(app.revision()).unwrap()
    );
    let path = root.join("names/libSceTiny.yaml");
    let before = std::fs::read(&path).unwrap();
    let submission = SubmitFunction {
        against: app.revision(),
        function: id.clone(),
        model: MODEL.into(),
        batch: Edit::Batch {
            edits: reading_reasons(&app, &id),
        },
    };
    let accepted = mcp::submit_tests::submitted(&mut app, &submission);
    assert_eq!(accepted["isError"], false, "{accepted}");
    assert_eq!(std::fs::read(path).unwrap(), before);
}

fn initialize_image_repository(root: &std::path::Path) {
    git(root, &["init", "--quiet", "-b", "synthetic-base"]);
    git(root, &["config", "user.name", "Synthetic image reviewer"]);
    git(
        root,
        &["config", "user.email", "image-review@example.invalid"],
    );
    git(root, &["config", "commit.gpgsign", "false"]);
    git(root, &["add", "measured"]);
    git(root, &["commit", "--quiet", "-m", "Synthetic measurements"]);
}

struct NoPublication;
impl atlas_app::model_batch::Publisher for NoPublication {
    fn publish(&mut self, _: &std::path::Path, _: &str) -> Result<(), String> {
        panic!("a partial synthetic batch must not publish")
    }
}
impl atlas_app::model_batch::PullRequests for NoPublication {
    fn create(&mut self, _: &atlas_app::model_batch::PullRequest) -> Result<String, String> {
        panic!("a partial synthetic batch must not create a PR")
    }
}

#[test]
fn shared_export_batch_accepts_local_edit_and_reading_reasons() {
    let (root, original, id) = shared_export();
    drop(original);
    initialize_image_repository(&root);
    let mut batch = atlas_app::model_batch::Batch::create(
        &root,
        &root.join("model-worktree"),
        atlas_app::model_batch::Config {
            model: MODEL.into(),
            author_email: "model@example.invalid".into(),
            branch: "synthetic-model".into(),
            base: "synthetic-base".into(),
            library: tiny::TINY.into(),
            functions_per_batch: std::num::NonZeroUsize::new(10).unwrap(),
        },
    )
    .unwrap();
    let mut inputs =
        atlas_app::launch::Inputs::new(batch.worktree(), root.join("store"), support::settings());
    inputs.pinned_pages = false;
    inputs.review_cache = Some(root.join("batch-reviews"));
    let mut app = App::opened(inputs, None, None, "synthetic shared export batch").unwrap();
    let local = local_edit(&app, &id);
    app.command(Command {
        against: app.revision(),
        edit: local.clone(),
    })
    .unwrap();
    let reasons = reading_reasons(&app, &id);
    app.command(Command {
        against: app.revision(),
        edit: Edit::Undo,
    })
    .unwrap();
    let mut edits = vec![local];
    edits.extend(reasons);
    app.submit_function(SubmitFunction {
        against: app.revision(),
        function: id.clone(),
        model: MODEL.into(),
        batch: Edit::Batch { edits },
    })
    .unwrap();
    let committed = batch
        .accepted(&mut app, &id, false, &mut NoPublication, &mut NoPublication)
        .expect("the shared export owns its locals and reasons in this image");
    assert!(!committed.commit.is_empty());
    let file = batch
        .worktree()
        .join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    let text = std::fs::read_to_string(file).unwrap();
    let doc = atlas_choices::annotations::read(&text).unwrap();
    assert!(!doc["locals"].as_array().unwrap().is_empty());
    assert!(!doc["reading_open"].as_array().unwrap().is_empty());
    assert!(app.reading(app.revision(), &id).unwrap().may_submit());
    assert!(!batch
        .worktree()
        .join("annotations/ps4/11.00/libSceTiny.yaml")
        .exists());
}

#[test]
fn shared_export_ordinary_correction_review_opens_the_export_in_its_image() {
    let (root, mut app, id) = shared_export();
    initialize_image_repository(&root);
    git(&root, &["switch", "--quiet", "-c", "synthetic-correction"]);
    let local = local_edit(&app, &id);
    app.command(Command {
        against: app.revision(),
        edit: local,
    })
    .unwrap();
    for reason in ["Initial synthetic reading", "Corrected synthetic reading"] {
        let mut edits = reading_reasons(&app, &id);
        assert!(!edits.is_empty());
        for edit in &mut edits {
            if let Edit::ReadingOpen { reason: text, .. } = edit {
                *text = Some(reason.into());
            }
        }
        let applied = app
            .command(Command {
                against: app.revision(),
                edit: Edit::Batch { edits },
            })
            .unwrap();
        let saved = app
            .command(Command {
                against: app.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .unwrap();
        let history = app.history(app.revision()).unwrap();
        assert!(
            history.saved
                && history
                    .last_save
                    .as_ref()
                    .is_none_or(|s| s.refused.is_empty()),
            "{reason}: {applied:?}; {saved:?}; {history:?}"
        );
        assert!(app.unsaved(app.revision()).unwrap().is_empty());
        git(&root, &["add", "annotations"]);
        git(&root, &["commit", "--quiet", "-m", reason]);
    }
    git(&root, &["switch", "--quiet", "synthetic-base"]);
    let job = app
        .start_job(StartJob {
            against: app.revision(),
            job: Job::Review {
                pr: "synthetic-correction".into(),
            },
        })
        .unwrap();
    while !job.watch.progress().state.ended() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app.finish_job(job.id).unwrap();
    let functions = app.review_functions(app.revision()).unwrap();
    let [reviewed] = functions.as_slice() else {
        panic!("{functions:?}")
    };
    assert_eq!(reviewed.id.function, id);
    assert_eq!(reviewed.id.platform, "ps4");
    assert_eq!(reviewed.id.firmware, "11.00");
    let detail = app
        .review_function_detail(app.revision(), &reviewed.id)
        .unwrap();
    assert!(
        detail.c_rows.iter().any(|r| r
            .there
            .as_ref()
            .is_some_and(|s| s.contains("shared_image_value"))),
        "{detail:?}"
    );
    // Control: the former fallback creates an internal identity at an exported address.
    let mut internal = reviewed.id.clone();
    internal.function.function = format!(
        "fn_{:x}",
        app.function_c(app.revision(), &id).unwrap().address
    );
    assert!(app
        .review_function_detail(app.revision(), &internal)
        .is_err());
}

fn open_review(app: &mut App, branch: &str) -> Review {
    let job = app
        .start_job(StartJob {
            against: app.revision(),
            job: Job::Review { pr: branch.into() },
        })
        .unwrap();
    while !job.watch.progress().state.ended() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    app.finish_job(job.id).unwrap();
    app.review(app.revision()).unwrap()
}

#[test]
fn ordinary_names_only_correction_review_opens_the_exports_recorded_image() {
    let (root, mut f) = fixture();
    let id = f.export.clone();
    let Source::ModelReading { image, at, .. } = source(&f.app, &id) else {
        unreachable!()
    };
    let human = Source::Reading {
        corpus: None,
        image,
        at,
    };
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Batch {
                edits: vec![
                    Edit::FunctionName {
                        function: id.clone(),
                        name: "sceTinySdkViaCallee".into(),
                    },
                    Edit::Returns {
                        function: id.clone(),
                        ty: "uint32_t".into(),
                        source: human.clone(),
                        also: vec![],
                    },
                    Edit::Doc {
                        function: id.clone(),
                        param: None,
                        text: "Initial synthetic description.".into(),
                        source: human.clone(),
                        also: vec!["name".into()],
                    },
                ],
            },
        })
        .unwrap();
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    assert!(
        f.app.unsaved(f.app.revision()).unwrap().is_empty(),
        "{:?}",
        f.app.history(f.app.revision()).unwrap()
    );
    let names = std::fs::read_to_string(root.join("names/libSceTiny.yaml")).unwrap();
    let mut names = atlas_choices::names::read(&names).unwrap();
    let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    assert!(atlas_app::reading::faults(&names, &[&measured], None)
        .0
        .is_empty());
    // The same binding rule holds public entry sources to their recorded image too.
    for source in names["functions"][0]["sources"].as_array_mut().unwrap() {
        source["image"] = json!("libSceTiny.sprx");
    }
    assert!(atlas_app::reading::faults(&names, &[&measured], None)
        .0
        .iter()
        .any(|f| f.code == "reading-image-mismatch"));
    initialize_image_repository(&root);
    git(&root, &["add", "names"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "Initial public choices"],
    );
    git(
        &root,
        &["switch", "--quiet", "-c", "synthetic-names-correction"],
    );
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Doc {
                function: id.clone(),
                param: None,
                text: "Corrected synthetic description.".into(),
                source: human,
                also: vec!["name".into()],
            },
        })
        .unwrap();
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    assert!(
        f.app.unsaved(f.app.revision()).unwrap().is_empty(),
        "{:?}",
        f.app.history(f.app.revision()).unwrap()
    );
    assert!(!root.join("annotations").exists());
    git(&root, &["add", "names"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "Correct public description"],
    );
    git(&root, &["switch", "--quiet", "synthetic-base"]);
    let review = open_review(&mut f.app, "synthetic-names-correction");
    assert!(review
        .files
        .iter()
        .all(|file| file.path == "names/libSceTiny.yaml"));
    let functions = f.app.review_functions(f.app.revision()).unwrap();
    let [reviewed] = functions.as_slice() else {
        panic!("{functions:?}")
    };
    assert_eq!(reviewed.id.function, id);
    assert!(reviewed
        .changes
        .iter()
        .all(|change| review.changes[*change].function.as_ref() == Some(&id)));
    let detail = f
        .app
        .review_function_detail(f.app.revision(), &reviewed.id)
        .unwrap();
    assert!(detail.c_rows.iter().any(|row| row.there.is_some()));
    // Control: the former base identity cannot open this alternate-only export.
    let mut dropped = reviewed.id.clone();
    dropped.function.image = None;
    assert!(matches!(
        f.app.review_function_detail(f.app.revision(), &dropped),
        Err(Refusal::NotFound { .. })
    ));
}

#[test]
fn annotation_source_image_binding_agrees_in_gate_check_and_review() {
    let (root, mut app, id) = shared_export();
    let own = reading_reasons(&app, &id);
    assert!(!own.is_empty());
    let base = FunctionId::base(&id.library, &id.function);
    let base_source = source(&app, &base);
    let mut bad = own.clone();
    for edit in &mut bad {
        let Edit::ReadingOpen { source, .. } = edit else {
            unreachable!()
        };
        *source = base_source.clone();
    }
    let revision = app.revision();
    let refused = app.submit_function(SubmitFunction {
        against: revision,
        function: id.clone(),
        model: MODEL.into(),
        batch: Edit::Batch { edits: bad },
    });
    assert!(
        matches!(&refused, Err(SubmitRefusal::Items { items }) if items.iter().any(|item| item.source.as_ref() == Some(&base_source) && item.why.contains("entry's image"))),
        "{refused:?}"
    );
    assert_eq!(app.revision(), revision);
    // Control: the alternate's own source passes the same gate.
    app.submit_function(SubmitFunction {
        against: revision,
        function: id,
        model: MODEL.into(),
        batch: Edit::Batch { edits: own },
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    let file = "annotations/ps4/11.00/libSceTiny_sys.sprx.yaml";
    let path = root.join(file);
    let original = std::fs::read_to_string(&path).unwrap();
    let manuals = root.join(atlas_external::freebsd_doc::DIR);
    std::fs::create_dir_all(&manuals).unwrap();
    std::fs::copy(
        support::freebsd_man().join(atlas_external::freebsd_doc::FILE),
        manuals.join(atlas_external::freebsd_doc::FILE),
    )
    .unwrap();
    initialize_image_repository(&root);
    git(&root, &["add", "external"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "Synthetic manual inputs"],
    );
    for (branch, valid) in [
        ("synthetic-own-source", true),
        ("synthetic-foreign-source", false),
    ] {
        git(
            &root,
            &["switch", "--quiet", "-c", branch, "synthetic-base"],
        );
        let mut doc = atlas_choices::annotations::read(&original).unwrap();
        if !valid {
            for entry in doc["reading_open"].as_array_mut().unwrap() {
                for source in entry["sources"].as_array_mut().unwrap() {
                    let parts = source["for"].clone();
                    *source = json!(base_source);
                    source["for"] = parts;
                }
            }
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
        // A contradictory binding is a fault even without a store, never pending.
        let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
        let (faults, _) = atlas_app::reading::faults(&doc, &[&measured], None);
        assert_eq!(
            faults.iter().any(|f| f.code == "reading-image-mismatch"),
            !valid
        );
        let check = atlas_app::commands::check::Check {
            positional: vec![path.display().to_string()],
            store: Some(root.join("store")),
            no_corpora: true,
            no_hardware: true,
            ..Default::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let exit = atlas_app::commands::check::check(
            &check,
            &support::settings(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        assert_eq!(
            exit,
            if valid { 0 } else { 1 },
            "{}",
            String::from_utf8_lossy(&err)
        );
        if !valid {
            assert!(String::from_utf8_lossy(&err).contains("reading-image-mismatch"));
        }
        git(&root, &["add", "annotations"]);
        git(
            &root,
            &["commit", "--quiet", "-m", "Synthetic annotation source"],
        );
        git(&root, &["switch", "--quiet", "synthetic-base"]);
        let review = open_review(&mut app, branch);
        assert_eq!(
            matches!(review.verdict, Verdict::Accept),
            valid,
            "{review:?}"
        );
        let checked = review.checks.iter().find(|c| c.check == "check").unwrap();
        assert_eq!(
            checked.outcome,
            if valid { Outcome::Pass } else { Outcome::Fail },
            "{checked:?}"
        );
        if !valid {
            assert!(checked
                .lines
                .iter()
                .any(|l| l.contains("reading-image-mismatch")));
        }
    }
}

#[test]
fn alternate_quotations_agree_in_gate_check_and_review_with_base_control() {
    let (root, mut f) = fixture();
    let id = f.export.clone();
    let good = submission(&f.app, &id);
    let mut wrong = json!(good);
    fn corrupt(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(o) => {
                if o.get("kind").and_then(|v| v.as_str()) == Some("model-reading") {
                    o.insert("insn".into(), json!("a wrong synthetic instruction"));
                }
                for value in o.values_mut() {
                    corrupt(value);
                }
            }
            serde_json::Value::Array(a) => {
                for value in a {
                    corrupt(value);
                }
            }
            _ => {}
        }
    }
    corrupt(&mut wrong);
    let refusal = f
        .app
        .submit_function(serde_json::from_value(wrong).unwrap());
    assert!(
        matches!(&refusal, Err(SubmitRefusal::Items { items }) if items.iter().any(|i| i.why.contains("listing prints"))),
        "{refusal:?}"
    );
    f.app.submit_function(good).unwrap();
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    assert!(f.app.unsaved(f.app.revision()).unwrap().is_empty());
    let names = root.join("names/libSceTiny.yaml");
    let original = atlas_choices::names::read(&std::fs::read_to_string(&names).unwrap()).unwrap();
    let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    let store = root.join("store");
    // Control: a base quotation, including its legacy stem spelling, is still verified.
    let base = source(&f.app, &f.base);
    let mut base_doc = serde_json::Map::new();
    base_doc.insert(
        "functions".into(),
        json!([{"function":"fnNoArgs", "sources":[base]}]),
    );
    for spelling in ["libSceTiny", "libSceTiny.sprx"] {
        base_doc["functions"][0]["sources"][0]["image"] = json!(spelling);
        let (faults, pending) = atlas_app::reading::faults(&base_doc, &[&measured], Some(&store));
        assert!(
            faults.is_empty() && pending.is_empty(),
            "{faults:?} {pending:?}"
        );
    }
    // A genuinely different filename is not an alias just because its stem matches.
    base_doc["functions"][0]["sources"][0]["image"] = json!("libSceTiny.prx");
    assert!(
        atlas_app::reading::faults(&base_doc, &[&measured], Some(&store))
            .0
            .iter()
            .any(|f| f.code == "reading-image-mismatch")
    );
    base_doc["functions"][0]["sources"][0]["image"] = json!("libSceTiny.sprx");
    corrupt(&mut base_doc["functions"]);
    assert!(
        atlas_app::reading::faults(&base_doc, &[&measured], Some(&store))
            .0
            .iter()
            .any(|f| f.code == "reading-instruction-mismatch")
    );
    let manuals = root.join(atlas_external::freebsd_doc::DIR);
    std::fs::create_dir_all(&manuals).unwrap();
    std::fs::copy(
        support::freebsd_man().join(atlas_external::freebsd_doc::FILE),
        manuals.join(atlas_external::freebsd_doc::FILE),
    )
    .unwrap();
    initialize_image_repository(&root);
    git(&root, &["add", "external"]);
    git(&root, &["commit", "--quiet", "-m", "Synthetic manuals"]);
    for (branch, valid) in [
        ("synthetic-right-quotation", true),
        ("synthetic-wrong-quotation", false),
    ] {
        git(
            &root,
            &["switch", "--quiet", "-c", branch, "synthetic-base"],
        );
        let mut doc = original.clone();
        if !valid {
            corrupt(&mut doc["functions"]);
        }
        std::fs::create_dir_all(names.parent().unwrap()).unwrap();
        std::fs::write(&names, atlas_choices::names::write(&doc, "")).unwrap();
        let (faults, pending) = atlas_app::reading::faults(&doc, &[&measured], Some(&store));
        assert!(pending.is_empty(), "{pending:?}");
        assert_eq!(
            faults
                .iter()
                .any(|f| f.code == "reading-instruction-mismatch"),
            !valid,
            "{faults:?}"
        );
        let check = atlas_app::commands::check::Check {
            positional: vec![
                names.display().to_string(),
                root.join("measured/ps4/libSceTiny").display().to_string(),
            ],
            store: Some(store.clone()),
            no_corpora: true,
            no_hardware: true,
            ..Default::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let exit = atlas_app::commands::check::check(
            &check,
            &support::settings(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        assert_eq!(
            exit,
            if valid { 0 } else { 1 },
            "{}",
            String::from_utf8_lossy(&err)
        );
        git(&root, &["add", "names"]);
        git(
            &root,
            &["commit", "--quiet", "-m", "Synthetic public quotation"],
        );
        git(&root, &["switch", "--quiet", "synthetic-base"]);
        let review = open_review(&mut f.app, branch);
        let checked = review.checks.iter().find(|c| c.check == "check").unwrap();
        assert_eq!(
            checked.outcome,
            if valid { Outcome::Pass } else { Outcome::Fail },
            "{checked:?}"
        );
        assert_eq!(
            matches!(review.verdict, Verdict::Accept),
            valid,
            "{review:?}"
        );
    }
}

#[test]
fn libraries_share_one_alternate_document_with_separate_base_file_controls() {
    let (root, f) = fixture();
    let internal = f.internal.function.clone();
    drop(f);
    const SECOND: &str = "libSyntheticSecond";
    let measured_root = root.join("measured/ps4");
    let mut second = atlas_format::layout::read(&measured_root, tiny::TINY).unwrap();
    second["library"] = json!(SECOND);
    atlas_format::layout::write(
        &measured_root.join(SECOND),
        &second,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs = atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    let mut app = App::opened(inputs, None, None, "shared synthetic image").unwrap();
    let shared = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    let mut base_files = Vec::new();
    for library in [tiny::TINY, SECOND] {
        let id = FunctionId::base(library, atlas_shared::nid("sceTinyStoresPair"));
        let edits = reading_reasons(&app, &id);
        assert!(!edits.is_empty(), "{id:?}");
        app.command(Command {
            against: app.revision(),
            edit: Edit::Batch { edits },
        })
        .unwrap();
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        assert!(app.unsaved(app.revision()).unwrap().is_empty());
        let path = root.join(format!("annotations/ps4/11.00/{library}.yaml"));
        base_files.push((path.clone(), std::fs::read(path).unwrap()));
    }
    let shared_id = |library| {
        FunctionId::in_image(
            library,
            atlas_shared::nid("sceTinyStoresPair"),
            "libSceTiny_sys.sprx",
        )
    };
    // Seed both libraries' C caches before a shared-document edit.
    for library in [tiny::TINY, SECOND] {
        app.function_c(app.revision(), &shared_id(library)).unwrap();
    }
    let mut expected = Vec::new();
    // Return to the first library too: a previously opened editor cannot save stale contents.
    for (library, function) in [
        (tiny::TINY, atlas_shared::nid("sceTinyStoresPair")),
        (SECOND, atlas_shared::nid("sceTinyStoresPair")),
        (tiny::TINY, internal),
    ] {
        let id = FunctionId::in_image(library, function, "libSceTiny_sys.sprx");
        let address = app.function_c(app.revision(), &id).unwrap().address;
        let mut edits = reading_reasons(&app, &id);
        assert!(!edits.is_empty(), "{id:?}");
        let mut expected_name = None;
        if !id.function.starts_with("fn_") {
            let mut local = local_edit(&app, &id);
            let Edit::Local(edit) = &mut local else {
                unreachable!()
            };
            edit.name = format!("value_from_{library}");
            expected_name = Some(edit.name.clone());
            edits.push(local);
        }
        app.command(Command {
            against: app.revision(),
            edit: Edit::Batch { edits },
        })
        .unwrap();
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        assert!(
            app.unsaved(app.revision()).unwrap().is_empty(),
            "{:?}",
            app.history(app.revision()).unwrap()
        );
        if let Some(name) = expected_name {
            for library in [tiny::TINY, SECOND] {
                let c = app.function_c(app.revision(), &shared_id(library)).unwrap();
                assert!(
                    c.lines
                        .iter()
                        .flat_map(|l| &l.tokens)
                        .any(|t| t.text == name),
                    "{library}: {c:?}"
                );
            }
        }
        let doc =
            atlas_choices::annotations::read(&std::fs::read_to_string(&shared).unwrap()).unwrap();
        assert!(!doc.contains_key("library"));
        expected.push(format!("{address:#x}"));
        for address in &expected {
            assert!(
                doc["reading_open"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["function"] == *address),
                "{doc:?}"
            );
        }
        for (path, bytes) in &base_files {
            assert_eq!(std::fs::read(path).unwrap(), *bytes);
        }
    }
    let check = atlas_app::commands::check::Check {
        positional: vec![shared.display().to_string()],
        store: Some(root.join("store")),
        no_corpora: true,
        no_hardware: true,
        ..Default::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        atlas_app::commands::check::check(
            &check,
            &support::settings(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err
            }
        ),
        0,
        "{}",
        String::from_utf8_lossy(&err)
    );
}

#[test]
fn shared_image_review_resolves_each_entry_in_its_own_library() {
    let (root, f) = fixture();
    drop(f);
    const SECOND: &str = "libSyntheticSecond";
    let measured_root = root.join("measured/ps4");
    let nid = atlas_shared::nid("sceTinyStoresPair");
    let mut first = atlas_format::layout::read(&measured_root, tiny::TINY).unwrap();
    let mut second = first.clone();
    second["library"] = json!(SECOND);
    second["functions"]
        .as_object_mut()
        .unwrap()
        .retain(|n, _| n == &nid);
    first["functions"].as_object_mut().unwrap().remove(&nid);
    for (library, doc) in [(tiny::TINY, first), (SECOND, second)] {
        atlas_format::layout::write(
            &measured_root.join(library),
            &doc,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
    }
    let mut inputs = atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    inputs.review_cache = Some(root.join("reviews"));
    let mut app = App::opened(inputs, None, None, "two libraries in one image").unwrap();
    let id = FunctionId::in_image(SECOND, nid, "libSceTiny_sys.sprx");
    let mut wrong_library = id.clone();
    wrong_library.library = tiny::TINY.into();
    // Control: this export belongs only to the second library's complete measurement.
    assert!(matches!(
        app.function_c(app.revision(), &wrong_library),
        Err(Refusal::NotFound { .. })
    ));
    initialize_image_repository(&root);
    git(
        &root,
        &["switch", "--quiet", "-c", "synthetic-second-library"],
    );
    let mut edits = reading_reasons(&app, &id);
    edits.push(local_edit(&app, &id));
    app.command(Command {
        against: app.revision(),
        edit: Edit::Batch { edits },
    })
    .unwrap();
    app.command(Command {
        against: app.revision(),
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    git(&root, &["add", "annotations"]);
    git(
        &root,
        &["commit", "--quiet", "-m", "Name a second-library local"],
    );
    git(&root, &["switch", "--quiet", "synthetic-base"]);
    let review = open_review(&mut app, "synthetic-second-library");
    let functions = app.review_functions(app.revision()).unwrap();
    let [reviewed] = functions.as_slice() else {
        panic!("{functions:?}")
    };
    assert_eq!(reviewed.id.function, id);
    assert!(reviewed.changes.iter().all(|change| {
        let change = &review.changes[*change];
        change.function.as_ref() == Some(&id) && change.library == SECOND
    }));
    let detail = app
        .review_function_detail(app.revision(), &reviewed.id)
        .unwrap();
    assert!(
        detail.c_rows.iter().any(|r| r
            .there
            .as_ref()
            .is_some_and(|s| s.contains("shared_image_value"))),
        "{detail:?}"
    );
}

#[test]
fn alternate_callee_label_quotation_agrees_in_gate_save_check_and_review() {
    let root = TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let base =
        atlas_testkit::sce::build_copy_as(&root.join("base"), &flags, &["fnNoArgs"], tiny::TINY)
            .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnBumps", "sceTinyStoresPair"],
        tiny::TINY,
    )
    .unwrap();
    let mut f = tiny::image_reads(&root, &base, &alternate, &support::settings()).unwrap();
    f.export.function = atlas_shared::nid("sceTinyStoresPair");
    let id = f.export.clone();
    let bytes =
        std::fs::read(root.join("store/ps4/firmware/11.00/system/common/lib/libSceTiny_sys.sprx"))
            .unwrap();
    let image =
        atlas_image::image::Image::read(atlas_image::sce::unwrap_self(bytes).unwrap()).unwrap();
    let lines =
        atlas_decomp::listing::list_export(&image, &id.function, &Default::default()).unwrap();
    let (at, address) = lines
        .iter()
        .find_map(|line| match line.jump {
            Some(atlas_decomp::listing::Jump::Function { address, .. }) => {
                Some((line.address.unwrap(), address))
            }
            _ => None,
        })
        .expect("synthetic export calls an internal function");
    let callee = FunctionId::in_image(
        &id.library,
        format!("fn_{address:x}"),
        id.image.as_ref().unwrap(),
    );
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Label {
                function: callee.clone(),
                address,
                name: "worker".into(),
                source: source(&f.app, &callee),
                prototype: None,
                description: None,
            },
        })
        .unwrap();
    let listing = f.app.listing(f.app.revision(), &id).unwrap();
    let line = listing
        .lines
        .iter()
        .find(|line| line.address == Some(at))
        .unwrap();
    let quoted = atlas_app::reading::instruction_text(
        line.address,
        line.note_at,
        line.line.tokens.iter().map(|t| t.text.as_str()),
    );
    assert!(quoted.contains("worker"), "{quoted}");
    let mut request = submission(&f.app, &id);
    let Edit::Batch { edits } = &mut request.batch else {
        unreachable!()
    };
    for edit in edits {
        if let Edit::FunctionName { name, .. } = edit {
            *name = "sceTinyStoresPair".into();
        }
    }
    let mut submitted = json!(request);
    fn quote(value: &mut serde_json::Value, at: u64, insn: &str) {
        match value {
            serde_json::Value::Object(o) => {
                if o.get("kind").and_then(|v| v.as_str()) == Some("model-reading") {
                    o.insert("at".into(), json!(format!("{at:#x}")));
                    o.insert("insn".into(), json!(insn));
                }
                for value in o.values_mut() {
                    quote(value, at, insn);
                }
            }
            serde_json::Value::Array(a) => {
                for value in a {
                    quote(value, at, insn);
                }
            }
            _ => {}
        }
    }
    quote(&mut submitted, at, &quoted);
    f.app
        .submit_function(serde_json::from_value(submitted.clone()).unwrap())
        .unwrap();
    f.app
        .command(Command {
            against: f.app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
    assert!(f.app.unsaved(f.app.revision()).unwrap().is_empty());
    let names = root.join("names/libSceTiny.yaml");
    let annotations = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
    let names_text = std::fs::read_to_string(&names).unwrap();
    let label_doc =
        atlas_choices::annotations::read(&std::fs::read_to_string(&annotations).unwrap()).unwrap();
    let manuals = root.join(atlas_external::freebsd_doc::DIR);
    std::fs::create_dir_all(&manuals).unwrap();
    std::fs::copy(
        support::freebsd_man().join(atlas_external::freebsd_doc::FILE),
        manuals.join(atlas_external::freebsd_doc::FILE),
    )
    .unwrap();
    initialize_image_repository(&root);
    git(&root, &["add", "external"]);
    git(&root, &["commit", "--quiet", "-m", "Synthetic manuals"]);
    for (branch, valid) in [
        ("synthetic-with-callee-label", true),
        ("synthetic-without-callee-label", false),
    ] {
        git(
            &root,
            &["switch", "--quiet", "-c", branch, "synthetic-base"],
        );
        let mut doc = label_doc.clone();
        if !valid {
            doc.remove("functions");
        }
        std::fs::create_dir_all(names.parent().unwrap()).unwrap();
        std::fs::create_dir_all(annotations.parent().unwrap()).unwrap();
        std::fs::write(&names, &names_text).unwrap();
        std::fs::write(&annotations, atlas_choices::annotations::write(&doc, "")).unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        let mut gate = App::opened(inputs, None, None, "quotation label control").unwrap();
        let mut request: SubmitFunction = serde_json::from_value(submitted.clone()).unwrap();
        request.against = gate.revision();
        let answer = gate.submit_function(request);
        assert_eq!(answer.is_ok(), valid, "{answer:?}");
        if !valid {
            assert!(
                matches!(answer, Err(SubmitRefusal::Items { items }) if items.iter().any(|i| i.why.contains("listing prints")))
            );
        }
        // CLI check's symbol context is its project working directory. Nextest isolates tests.
        let previous = std::env::current_dir().unwrap();
        std::env::set_current_dir(&root).unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let exit = atlas_app::commands::check::check(
            &atlas_app::commands::check::Check {
                positional: vec![
                    names.display().to_string(),
                    root.join("measured/ps4/libSceTiny").display().to_string(),
                ],
                store: Some(root.join("store")),
                no_corpora: true,
                no_hardware: true,
                ..Default::default()
            },
            &support::settings(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        std::env::set_current_dir(previous).unwrap();
        assert_eq!(
            exit,
            if valid { 0 } else { 1 },
            "{}\n{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        );
        if !valid {
            assert!(String::from_utf8_lossy(&err).contains("reading-instruction-mismatch"));
        }
        git(&root, &["add", "names", "annotations"]);
        git(
            &root,
            &["commit", "--quiet", "-m", "Synthetic callee quotation"],
        );
        git(&root, &["switch", "--quiet", "synthetic-base"]);
        let review = open_review(&mut f.app, branch);
        let checked = review.checks.iter().find(|c| c.check == "check").unwrap();
        assert_eq!(
            checked.outcome,
            if valid { Outcome::Pass } else { Outcome::Fail },
            "{checked:?}"
        );
        if !valid {
            assert!(
                checked
                    .lines
                    .iter()
                    .any(|l| l.contains("reading-instruction-mismatch")),
                "{checked:?}"
            );
        }
    }
}

#[test]
fn shared_annotation_undo_redo_saves_exactly_the_redone_document_with_base_controls() {
    const SECOND: &str = "libSyntheticSecond";
    for alternate in [true, false] {
        let (root, f) = fixture();
        drop(f);
        let measured_root = root.join("measured/ps4");
        let mut second = atlas_format::layout::read(&measured_root, tiny::TINY).unwrap();
        second["library"] = json!(SECOND);
        atlas_format::layout::write(
            &measured_root.join(SECOND),
            &second,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        let mut app = App::opened(inputs, None, None, "path-keyed annotation history").unwrap();
        let id = |library| {
            if alternate {
                FunctionId::in_image(
                    library,
                    atlas_shared::nid("sceTinyStoresPair"),
                    "libSceTiny_sys.sprx",
                )
            } else {
                FunctionId::base(library, atlas_shared::nid("sceTinyStoresPair"))
            }
        };
        let first = id(tiny::TINY);
        let second = id(SECOND);
        // Both readers have caches before editing the document through either library.
        for function in [&first, &second] {
            app.function_c(app.revision(), function).unwrap();
        }
        let edits = |app: &App, function: &FunctionId, name: &str| {
            let mut edits = reading_reasons(app, function);
            edits.push(local_edit_named(app, function, name));
            edits
        };
        app.command(Command {
            against: app.revision(),
            edit: Edit::Batch {
                edits: edits(&app, &first, "first_value"),
            },
        })
        .unwrap();
        let first_state = app.unsaved(app.revision()).unwrap();
        app.command(Command {
            against: app.revision(),
            edit: Edit::Batch {
                edits: edits(&app, &second, "second_value"),
            },
        })
        .unwrap();
        for _ in 0..2 {
            app.command(Command {
                against: app.revision(),
                edit: Edit::Undo,
            })
            .unwrap();
        }
        assert!(
            app.unsaved(app.revision()).unwrap().is_empty(),
            "{:?}",
            app.unsaved(app.revision())
        );
        for function in [&first, &second] {
            let c = app.function_c(app.revision(), function).unwrap();
            assert!(!c.lines.iter().flat_map(|l| &l.tokens).any(|t| [
                "first_value",
                "second_value"
            ]
            .contains(&t.text.as_str())));
        }
        app.command(Command {
            against: app.revision(),
            edit: Edit::Redo,
        })
        .unwrap();
        assert_eq!(
            json!(app.unsaved(app.revision()).unwrap()),
            json!(first_state)
        );
        for (function, has_first) in [(&first, true), (&second, alternate)] {
            let c = app.function_c(app.revision(), function).unwrap();
            assert_eq!(
                c.lines
                    .iter()
                    .flat_map(|l| &l.tokens)
                    .any(|t| t.text == "first_value"),
                has_first,
                "{c:?}"
            );
            assert!(!c
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == "second_value"));
        }
        // Build the exact persisted state independently by applying only the first edit.
        let expected = TempDir::new().unwrap();
        let measured = atlas_format::layout::read(&measured_root, tiny::TINY).unwrap();
        atlas_format::layout::write(
            &expected.join("measured/ps4").join(tiny::TINY),
            &measured,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&expected, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        let mut only_first = App::opened(inputs, None, None, "first edit only").unwrap();
        only_first
            .command(Command {
                against: only_first.revision(),
                edit: Edit::Batch {
                    edits: edits(&only_first, &first, "first_value"),
                },
            })
            .unwrap();
        only_first
            .command(Command {
                against: only_first.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .unwrap();
        assert!(only_first
            .unsaved(only_first.revision())
            .unwrap()
            .is_empty());
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        assert!(app.unsaved(app.revision()).unwrap().is_empty());
        let path = root.join(format!(
            "annotations/ps4/11.00/{}.yaml",
            if alternate {
                "libSceTiny_sys.sprx"
            } else {
                tiny::TINY
            }
        ));
        let doc =
            atlas_choices::annotations::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(doc["locals"].as_array().unwrap().len(), 1);
        assert_eq!(doc["locals"][0]["name"], "first_value");
        assert!(!json!(doc).to_string().contains("second_value"));
        assert!(!root
            .join(format!("annotations/ps4/11.00/{SECOND}.yaml"))
            .exists());
        assert_eq!(
            std::fs::read(&path).unwrap(),
            std::fs::read(expected.join(path.strip_prefix(&root).unwrap())).unwrap()
        );
    }
}

fn local_edit_named(app: &App, function: &FunctionId, name: &str) -> Edit {
    let mut edit = local_edit(app, function);
    let Edit::Local(local) = &mut edit else {
        unreachable!()
    };
    local.name = name.into();
    edit
}

#[test]
fn partial_save_rebases_shared_document_history_across_libraries_with_refusal_control() {
    const SECOND: &str = "libSyntheticSecond";
    for refuse_annotations in [false, true] {
        let (root, f) = fixture();
        drop(f);
        let measured_root = root.join("measured/ps4");
        let mut measured = atlas_format::layout::read(&measured_root, tiny::TINY).unwrap();
        measured["library"] = json!(SECOND);
        atlas_format::layout::write(
            &measured_root.join(SECOND),
            &measured,
            atlas_format::layout::Family::Library,
            &|_| "0".repeat(64),
            None,
        )
        .unwrap();
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        let mut app = App::opened(inputs, None, None, "shared partial save").unwrap();
        let id = |library| {
            FunctionId::in_image(
                library,
                atlas_shared::nid("sceTinyStoresPair"),
                "libSceTiny_sys.sprx",
            )
        };
        let first = id(tiny::TINY);
        let second = id(SECOND);
        let mut edits = reading_reasons(&app, &first);
        edits.push(local_edit_named(&app, &first, "first_value"));
        app.command(Command {
            against: app.revision(),
            edit: Edit::Batch { edits },
        })
        .unwrap();
        let unnamed = FunctionId::in_image(
            SECOND,
            atlas_shared::nid("sceTinySdkViaCallee"),
            "libSceTiny_sys.sprx",
        );
        app.command(Command {
            against: app.revision(),
            edit: Edit::Batch {
                edits: vec![
                    local_edit_named(&app, &second, "second_value"),
                    // Deliberately unsourced: only the names file must fail Save in the success case.
                    Edit::FunctionName {
                        function: unnamed,
                        name: "sceTinySdkViaCallee".into(),
                    },
                ],
            },
        })
        .unwrap();
        // Save while A is selected; the last edit and refused names belong to B.
        app.function_c(app.revision(), &first).unwrap();
        let path = root.join("annotations/ps4/11.00/libSceTiny_sys.sprx.yaml");
        let concurrent = "# synthetic concurrent change\n";
        if refuse_annotations {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, concurrent).unwrap();
        }
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        let history = app.history(app.revision()).unwrap();
        let report = history.last_save.unwrap();
        assert!(report
            .refused
            .iter()
            .any(|r| r.library == SECOND && r.file == "names"));
        assert_eq!(
            report.refused.iter().any(|r| r.file == "annotations"),
            refuse_annotations
        );
        assert_eq!(history.undo.len(), if refuse_annotations { 2 } else { 1 });
        if refuse_annotations {
            let annotation = report
                .refused
                .iter()
                .find(|r| r.file == "annotations")
                .unwrap();
            assert_eq!(
                annotation.edit,
                Some(0),
                "the latest shared edit is through B: {annotation:?}"
            );
        }
        let written = std::fs::read(&path).unwrap();
        app.command(Command {
            against: app.revision(),
            edit: Edit::Undo,
        })
        .unwrap();
        let c = app.function_c(app.revision(), &first).unwrap();
        let expected = if refuse_annotations {
            "first_value"
        } else {
            "second_value"
        };
        assert!(
            c.lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == expected),
            "{c:?}"
        );
        if refuse_annotations {
            app.command(Command {
                against: app.revision(),
                edit: Edit::Undo,
            })
            .unwrap();
        }
        assert!(app.unsaved(app.revision()).unwrap().is_empty());
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), written);
    }
}

#[path = "image_writes/layouts.rs"]
mod public_layouts;

#[path = "image_writes/source_forms.rs"]
mod layout_source_forms;

fn yaml(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            yaml(&path, found);
        } else if path.extension().is_some_and(|e| e == "yaml") {
            found.push(path);
        }
    }
}

/// A reason saved for the shared export, made one of `id` under `key`, and `id` read in a session
/// of its own.
fn planted(root: &std::path::Path, app: &mut App, id: &FunctionId, key: &str) -> Reading {
    let address = app.reading(app.revision(), id).unwrap().address;
    let shared = atlas_shared::nid("sceTinyStoresPair");
    let shared = FunctionId::in_image(tiny::TINY, shared, "libSceTiny_sys.sprx");
    let mut edits = reading_reasons(app, &shared);
    assert!(!edits.is_empty());
    edits.truncate(1);
    edits.push(Edit::Save { confirmed: vec![] });
    for edit in edits {
        let against = app.revision();
        app.command(Command { against, edit }).unwrap();
    }
    let mut files = Vec::new();
    yaml(&root.join("annotations"), &mut files);
    let [path] = &files[..] else {
        panic!("one annotations file: {files:?}")
    };
    let text = std::fs::read_to_string(path).unwrap();
    let mut doc = atlas_choices::annotations::read(&text).unwrap();
    doc["reading_open"][0]["item"] = json!(key);
    doc["reading_open"][0]["function"] = json!(format!("{address:#x}"));
    std::fs::write(path, atlas_choices::annotations::write(&doc, "")).unwrap();
    let mut inputs = atlas_app::launch::Inputs::new(root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    let app = App::opened(inputs, None, None, "a planted reason").unwrap();
    app.reading(app.revision(), id).unwrap()
}

fn orphans(reading: &Reading) -> Vec<&str> {
    let gone = |i: &&ReadingItem| {
        let stale = i.stale.as_ref();
        stale.is_some_and(|s| s.status == ReadingOpenStatus::Orphan)
    };
    reading
        .items
        .iter()
        .filter(gone)
        .map(|i| i.key.as_str())
        .collect()
}

/// An export this image does not measure has no form here to look for a step in, so nothing is said
/// of its reason. Control: a global's reason, which its C can judge.
#[test]
fn a_step_s_reason_of_an_export_unmeasured_in_the_image_is_not_called_gone() {
    for (key, gone) in [("step:doc", false), ("global:0xfffffff0", true)] {
        let (root, mut app, id) = shared_export();
        let read = planted(&root, &mut app, &id, key);
        assert_eq!(read.unlisted_reasons.is_empty(), gone, "{read:?}");
        assert_eq!(orphans(&read), if gone { vec![key] } else { vec![] });
    }
}

/// In the declared firmware the steps of an export only another image has are looked for too.
/// Control: a step its form has keeps its reason.
#[test]
fn a_step_s_reason_is_judged_for_an_export_of_another_image_alone() {
    let nid = atlas_shared::nid("sceTinyPassesField");
    let id = FunctionId::in_image(tiny::TINY, nid, "libSceTiny_sys.sprx");
    for (key, gone) in [("step:param:0", false), ("step:param:99", true)] {
        let (root, mut f) = fixture_with_layouts(true);
        let read = planted(&root, &mut f.app, &id, key);
        assert_eq!(orphans(&read), if gone { vec![key] } else { vec![] });
    }
}

/// Every stale reason is mended through submit_function alone, and the function then leaves the
/// queue. The variadic function has a variable its C never declares: it can be left open too.
#[test]
fn mcp_mends_every_stale_variable_reason_and_the_function_leaves_the_queue() {
    let (root, mut f) = fixture();
    let address =
        atlas_testkit::sce::functions(&root.join("alternate/tiny.so")).unwrap()["fnVariadic"];
    f.internal.function = format!("fn_{address:x}");
    let id = f.internal.clone();
    let first = submission(&f.app, &id);
    let accepted = mcp::submit_tests::submitted(&mut f.app, &first);
    assert_eq!(accepted["isError"], false, "{accepted}");
    let own = source(&f.app, &id);
    let open = || {
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        inputs.review_cache = Some(root.join("reviews"));
        App::opened(inputs, None, None, "synthetic stale reasons").unwrap()
    };
    let queued = |app: &App| {
        app.next_function_selected(
            app.revision(),
            &NextFunctionSelection::Functions(vec![id.clone()]),
            &[],
        )
        .unwrap()
        .functions
        .iter()
        .any(|i| i.id.function == id)
    };
    let mut files = Vec::new();
    yaml(&root.join("annotations"), &mut files);
    let [path] = &files[..] else {
        panic!("one annotations file: {files:?}")
    };
    let read =
        || atlas_choices::annotations::read(&std::fs::read_to_string(path).unwrap()).unwrap();
    let good = read();
    let entries = good["reading_open"].as_array().unwrap();
    let undeclared = entries
        .iter()
        .position(|e| e["item"].as_str().unwrap().contains("stack0x"))
        .expect("the variadic function's undeclared stack area is left open");
    let print = &entries[undeclared]["fingerprint"];
    assert!(print.get("type").is_none(), "no type is invented: {print}");
    assert!(print["first_use"].is_string(), "{print}");
    assert!(!queued(&open()), "a matching fingerprint returns nothing");
    let key = entries[undeclared]["item"].as_str().unwrap().to_string();
    let other = entries
        .iter()
        .filter_map(|e| e["item"].as_str())
        .find(|item| item.starts_with("variable:") && *item != key)
        .expect("another variable is left open")
        .to_string();
    let edit = |key: &str, reason: Option<&str>| Edit::ReadingOpen {
        function: id.clone(),
        item: key.into(),
        reason: reason.map(str::to_string),
        source: own.clone(),
    };
    let gone = "variable:vanished_synthetic_variable";
    let again = Some("Needs a synthetic caller");
    for (status, refused, mended) in [
        (
            ReadingOpenStatus::Moved,
            Some(edit(&key, again)),
            // The reason before them has the function read: the removal makes that reading old.
            vec![edit(&other, again), edit(&key, None), edit(&key, again)],
        ),
        (
            ReadingOpenStatus::Orphan,
            Some(edit(gone, again)),
            // Two reasons of one fingerprint for one variable: both are stale and both go.
            vec![edit(gone, None), edit(&key, None), edit(&key, again)],
        ),
        (ReadingOpenStatus::Unverified, None, vec![edit(&key, again)]),
    ] {
        let mut broken = good.clone();
        let list = broken["reading_open"].as_array_mut().unwrap();
        match status {
            ReadingOpenStatus::Moved => {
                list[undeclared]["fingerprint"]["first_use"] = json!("0xfffffff0");
            }
            ReadingOpenStatus::Orphan => {
                let mut entry = list[undeclared].clone();
                entry["item"] = json!(gone);
                list.push(entry);
            }
            ReadingOpenStatus::Unverified => {
                list[undeclared]
                    .as_object_mut()
                    .unwrap()
                    .remove("fingerprint");
            }
        }
        std::fs::write(path, atlas_choices::annotations::write(&broken, "")).unwrap();
        let mut app = open();
        assert!(queued(&app), "{status:?}");
        let batch = |app: &App, edits: Vec<Edit>| SubmitFunction {
            against: app.revision(),
            function: id.clone(),
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        };
        if let Some(edit) = refused {
            let answer = batch(&app, vec![edit]);
            let answer = mcp::submit_tests::submitted(&mut app, &answer);
            assert_eq!(answer["isError"], true, "{status:?}: {answer}");
            let said = match status {
                ReadingOpenStatus::Orphan => "has no such item",
                _ => "stale",
            };
            assert!(answer.to_string().contains(said), "{answer}");
            assert_eq!(read(), broken, "a refusal writes nothing");
        }
        let answer = batch(&app, mended);
        let answer = mcp::submit_tests::submitted(&mut app, &answer);
        assert_eq!(answer["isError"], false, "{status:?}: {answer}");
        let app = open();
        assert!(app.reading(app.revision(), &id).unwrap().may_submit());
        assert!(!queued(&app), "{status:?}: mended, so it is not returned");
        let saved = read();
        let entry = |doc: &serde_json::Map<String, serde_json::Value>, key: &str| {
            doc["reading_open"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["item"] == key)
                .cloned()
        };
        assert_eq!(entry(&saved, &key), entry(&good, &key), "{status:?}");
        assert_eq!(entry(&saved, gone), None);
    }
}

/// The back-fill in another image's file, which names no library: the variable the C never declares
/// gets the fingerprint its ordinary save had, through a library measured in that image alone.
#[test]
fn a_missing_fingerprint_is_filled_in_another_image_s_file_by_its_library_only() {
    use atlas_app::commands::reading_fingerprints as fill;
    let (root, mut f) = fixture();
    let address =
        atlas_testkit::sce::functions(&root.join("alternate/tiny.so")).unwrap()["fnVariadic"];
    f.internal.function = format!("fn_{address:x}");
    let first = submission(&f.app, &f.internal);
    let accepted = mcp::submit_tests::submitted(&mut f.app, &first);
    assert_eq!(accepted["isError"], false, "{accepted}");
    let files = fill::files(&root, None);
    let [file] = &files[..] else {
        panic!("one annotations file: {files:?}")
    };
    let good = std::fs::read_to_string(&file.0).unwrap();
    assert!(!good.contains("\nlibrary:"), "{good}");
    let mut doc = atlas_choices::annotations::read(&good).unwrap();
    for entry in doc["reading_open"].as_array_mut().unwrap() {
        entry.as_object_mut().unwrap().remove("fingerprint");
    }
    let old = atlas_choices::annotations::write(&doc, &atlas_choices::annotations::preamble(&good));
    assert_ne!(old, good);
    std::fs::write(&file.0, &old).unwrap();
    let mut open = |platform: &str, firmware: &str| {
        let mut inputs =
            atlas_app::launch::Inputs::new(&root, root.join("store"), support::settings());
        inputs.pinned_pages = false;
        inputs.platform = Some(platform.into());
        inputs.firmware = Some(firmware.into());
        App::opened(inputs, None, None, "synthetic back-fill")
    };
    let nowhere = fill::read(&root, file, Some("libSceNowhere"), &mut open).unwrap();
    assert!(nowhere.is_none(), "the image is not of this library");
    assert_eq!(std::fs::read_to_string(&file.0).unwrap(), old);
    for library in [Some(tiny::TINY), None] {
        std::fs::write(&file.0, &old).unwrap();
        let pending = fill::read(&root, file, library, &mut open)
            .unwrap()
            .unwrap();
        let report = pending.finish(false);
        assert_eq!(report.not_saved, None);
        assert!(
            report.unread.is_empty() && report.orphans.is_empty(),
            "{report:?}"
        );
        assert!(report.filled > 0);
        assert_eq!(
            std::fs::read_to_string(&file.0).unwrap(),
            good,
            "{library:?}"
        );
    }
}

/// What another image of the library has as a type holds a set too: a new set takes no name that
/// an internal function there has, and a value it uses is not changed. Each control is the same
/// submission where that image does not name the set.
#[test]
fn a_set_is_held_to_the_annotations_of_another_image_with_unnamed_controls() {
    let (_root, mut fixture) = fixture();
    let app = &mut fixture.app;
    let function = FunctionId::base(tiny::TINY, atlas_shared::nid("sceTinyStoresPair"));
    let ours = source_of_one(app, &function);
    let inside = fixture.internal.clone();
    assert!(inside.image.is_some());
    let user = Edit::Label {
        function: inside.clone(),
        address: app.function_c(app.revision(), &inside).unwrap().address,
        name: "synthetic_mode".into(),
        source: source(app, &inside),
        prototype: Some(InternalPrototype {
            returns: "SceTinyMode".into(),
            params: vec![],
        }),
        description: None,
    };
    let value = |name: &str| Edit::ConstantValue {
        library: tiny::TINY.into(),
        set: "SceTinyMode".into(),
        value: 1,
        name: name.into(),
        source: ours.clone(),
        name_source: None,
        note: None,
        was: None,
    };
    let own = Edit::ConstantOwn {
        library: tiny::TINY.into(),
        set: "SceTinyMode".into(),
        kind: SetKind::Enum,
        base: "uint32_t".into(),
        note: None,
        rows: vec![ValueRow {
            value: "1".into(),
            name: "SCE_TINY_MODE_ONE".into(),
            source: Some(ours.clone()),
            name_source: None,
            note: None,
        }],
        of: Some(OwnFor::Returns {
            function: function.clone(),
        }),
        bind: None,
        source: Some(ours.clone()),
    };
    let run = |app: &mut App, edit: Edit| {
        app.command(Command {
            against: app.revision(),
            edit,
        })
        .unwrap();
    };
    let try_with = |app: &mut App, edit: Edit| {
        let mut edits = edits(app, &function);
        if matches!(edit, Edit::ConstantValue { .. }) {
            edits.retain(|e| !matches!(e, Edit::Returns { .. }));
        }
        edits.push(edit);
        app.submit_function(SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        })
    };
    let refused = |result: SubmitResult, says: &str| match result {
        Err(SubmitRefusal::Items { items }) => assert!(
            items.iter().any(|i| i.why.contains(says)
                && i.why.contains(&inside.function)
                && i.why.contains("libSceTiny_sys.sprx.yaml")),
            "{items:#?}"
        ),
        other => panic!("{other:?}"),
    };
    run(app, user.clone());
    refused(try_with(app, own.clone()), "is a type already");
    run(app, Edit::Undo);
    try_with(app, own).unwrap();
    try_with(app, value("SCE_TINY_MODE_FIRST")).unwrap();
    run(app, Edit::Undo);
    run(app, user);
    refused(
        try_with(app, value("SCE_TINY_MODE_FIRST")),
        "(SCE_TINY_MODE_ONE) is changed",
    );
}
