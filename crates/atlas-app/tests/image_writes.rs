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
    let root = TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            flags[0],
            flags[1],
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
        ],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnBumps", "fnNoArgs", "sceTinySdkViaCallee"],
        tiny::TINY,
    )
    .unwrap();
    let mut fixture = tiny::image_reads(&root, &base, &alternate, &support::settings()).unwrap();
    fixture.export.function = atlas_shared::nid("sceTinySdkViaCallee");
    (root, fixture)
}

fn source(app: &App, function: &FunctionId) -> Source {
    let listing = app.listing(app.revision(), function).unwrap();
    let line = listing.lines.iter().find(|l| l.address.is_some()).unwrap();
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

fn edits(app: &App, f: &FunctionId) -> Vec<Edit> {
    let source = source(app, f);
    let internal = f.function.starts_with("fn_");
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
                name: "sceTinySdkViaCallee".into(),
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
        ]
    };
    let mut keys: Vec<_> = app
        .reading(app.revision(), f)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| i.key)
        .collect();
    if !internal {
        keys.extend(
            app.steps(app.revision(), f)
                .unwrap()
                .steps
                .into_iter()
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
