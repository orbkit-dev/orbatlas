//! The CLI's actual wire over tiny and the recorded API, without adding backend test
//! dependencies to the front end (decision-6). Every check has a repaired/removal control.
#[path = "../../atlas-cli/src/mcp.rs"]
mod mcp;
mod support;

use atlas_api::*;
use atlas_app::{api::App, tiny};
use atlas_testkit::{git::git, temp::TempDir};
use mcp::submit_tests::submitted;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MODEL: &str = "synthetic/model";

struct Fixture {
    temp: TempDir,
    previous: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        Self::with_array_globals(false)
    }

    fn with_array_globals(arrays: bool) -> Self {
        Self::with(arrays, false)
    }

    /// `shells`: the store holds each platform's shell assembly, whose table names error codes.
    fn with(arrays: bool, shells: bool) -> Self {
        let previous = std::env::current_dir().unwrap();
        let temp = TempDir::new().unwrap();
        let out = temp.path().join("build");
        let apart = out.join("unmeasured");
        let (mut flags, mut also) = tiny::flags();
        if arrays {
            flags.push("-DTINY_ARRAY_GLOBAL".into());
            also.push("sceTinyArrayBytes");
        }
        let flags: Vec<_> = flags.iter().map(String::as_str).collect();
        let modules = tiny::Modules {
            copy: None,
            shells: if shells {
                support::shells(&out)
            } else {
                Vec::new()
            },
            ps5: None,
            tiny: support::sce_module::build_exporting(&out, &flags, &also).unwrap(),
            caller: support::sce_module::build_caller(&out).unwrap(),
            unmeasured: support::sce_module::build_exporting_as(
                &apart,
                &[],
                &[],
                tiny::TINY_UNMEASURED,
            )
            .unwrap(),
            outer: support::sce_module::build_caller_as(
                &apart,
                tiny::TINY_OUTER,
                tiny::TINY_UNMEASURED,
            )
            .unwrap(),
        };
        tiny::build(temp.path(), &modules, &support::settings()).unwrap();
        Self { temp, previous }
    }

    fn repo(&self) -> PathBuf {
        self.temp.path().join(tiny::REPO)
    }
    fn open(&self) -> App {
        tiny::open(self.temp.path(), &support::settings()).unwrap()
    }
    fn names(&self) -> PathBuf {
        self.repo().join("names/libSceTiny.yaml")
    }
    fn annotations(&self) -> PathBuf {
        self.repo().join("annotations/ps4/11.00/libSceTiny.yaml")
    }
    fn git(&self, args: &[&str]) -> Vec<u8> {
        let output = git().current_dir(self.repo()).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }
    fn commit(&self) {
        self.git(&[
            "-c",
            "user.name=Synthetic MCP",
            "-c",
            "user.email=mcp@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "Synthetic control",
        ]);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::env::set_current_dir(&self.previous).unwrap();
    }
}

fn function() -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_FUNCTION))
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

fn submission(app: &App) -> SubmitFunction {
    let function = function();
    let source = source(app, &function);
    let mut keys: Vec<_> = app
        .reading(app.revision(), &function)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| i.key)
        .collect();
    keys.extend(
        app.steps(app.revision(), &function)
            .unwrap()
            .steps
            .into_iter()
            .filter(|s| {
                s.form
                    && s.state != StepState::Done
                    && s.state != StepState::Waiting
                    && !["ready", "name", "returns", "doc"].contains(&s.kind.as_str())
            })
            .map(|s| words::step_key(&s)),
    );
    let mut edits: Vec<_> = keys
        .into_iter()
        .map(|item| Edit::ReadingOpen {
            function: function.clone(),
            item,
            reason: Some("Needs a synthetic caller".into()),
            source: source.clone(),
        })
        .collect();
    edits.insert(
        0,
        Edit::FunctionName {
            function: function.clone(),
            name: tiny::TINY_FUNCTION.into(),
        },
    );
    edits.push(Edit::Returns {
        function: function.clone(),
        ty: "int32_t".into(),
        source: source.clone(),
        also: vec![],
    });
    edits.push(Edit::Doc {
        function: function.clone(),
        param: None,
        text: "Describes a synthetic MCP submission.".into(),
        source,
        also: vec![],
    });
    SubmitFunction {
        against: app.revision(),
        function,
        model: MODEL.into(),
        batch: Edit::Batch { edits },
    }
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        if !path.exists() {
            return;
        }
        for entry in std::fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().into(),
                    std::fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    for dir in ["names", "annotations"] {
        visit(root, &root.join(dir), &mut out);
    }
    out
}

/// The real MCP gate and save use the editor's rule. Tiny's state getter reads two adjacent
/// four-byte fields: a two-word array fits; scalar and byte-array retypings are the controls.
#[test]
fn array_global_submission_saves_and_scalar_or_wrong_elements_refuse() {
    check_array_global(
        "sceTinyStateGet",
        "uint32_t [2]",
        8,
        &["uint64_t", "uint8_t [8]"],
        &[0, 1],
    );
}

#[test]
fn byte_array_global_submission_reopens_as_element_accesses_with_mapping_control() {
    check_array_global(
        "sceTinyArrayBytes",
        "uint8_t [152]",
        152,
        &["uint32_t [38]"],
        &[0, 32, 151],
    );
}

#[test]
fn nested_array_global_submission_reopens_as_flat_storage_with_mapping_control() {
    check_array_global(
        "sceTinyStateGet",
        "uint32_t [1][2]",
        8,
        &["uint64_t"],
        &[0, 1],
    );
}

fn check_array_global(function: &str, ty: &str, size: u64, refused: &[&str], elements: &[u64]) {
    let fixture = Fixture::with_array_globals(true);
    let mut app = fixture.open();
    let owner = FunctionId::base(tiny::TINY, atlas_shared::nid(function));
    let address = app
        .function_c(app.revision(), &owner)
        .unwrap()
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| match t.subject {
            Some(Subject::Global { address }) => Some(address),
            _ => None,
        })
        .min()
        .expect("tiny state reads module data");
    // The array is over them, so a reason saved for one is of nothing the function has.
    let covered = |key: &str| {
        let at = key.strip_prefix("global:0x");
        let at = at.and_then(|at| u64::from_str_radix(at, 16).ok());
        at.is_some_and(|at| at > address && at < address + size)
    };
    let make = |app: &App, ty: &str, with_covered: bool| {
        let source = source(app, &owner);
        let mut keys: Vec<_> = app
            .reading(app.revision(), &owner)
            .unwrap()
            .items
            .into_iter()
            .filter(|i| !i.settled() && (with_covered || !covered(&i.key)))
            .map(|i| i.key)
            .collect();
        keys.extend(
            app.steps(app.revision(), &owner)
                .unwrap()
                .steps
                .into_iter()
                .filter(|s| {
                    s.form
                        && s.state != StepState::Done
                        && s.state != StepState::Waiting
                        && s.kind != "ready"
                })
                .map(|s| words::step_key(&s)),
        );
        let mut edits: Vec<_> = keys
            .into_iter()
            .map(|item| Edit::ReadingOpen {
                function: owner.clone(),
                item,
                reason: Some("Needs a synthetic caller".into()),
                source: source.clone(),
            })
            .collect();
        edits.push(Edit::GlobalVariable {
            function: owner.clone(),
            at: address,
            size,
            name: "g_synthetic_state_array".into(),
            ty: Some(ty.into()),
            source,
            structure: None,
        });
        SubmitFunction {
            against: app.revision(),
            function: owner.clone(),
            model: MODEL.into(),
            batch: Edit::Batch { edits },
        }
    };
    let before = files(&fixture.repo());
    let revision = app.revision();
    for ty in refused {
        let request = make(&app, ty, false);
        let result = submitted(&mut app, &request);
        assert_eq!(result["isError"], true, "{result}");
        assert!(
            result.to_string().contains("access-inside-a-scalar"),
            "{result}"
        );
        if *ty == "uint8_t [8]" {
            for text in ["4-byte read", "uint8_t", "structure"] {
                assert!(result.to_string().contains(text), "{result}");
            }
        }
        assert_eq!(app.revision(), revision);
        assert_eq!(files(&fixture.repo()), before);
    }
    // Control: with the reasons of the globals it covers, the submission is refused for those edits,
    // in the same words whether the array is listed after them or before.
    let turned = |mut request: SubmitFunction| {
        let Edit::Batch { edits } = &mut request.batch else {
            unreachable!()
        };
        edits.reverse();
        request
    };
    let all = make(&app, ty, true);
    for request in [all.clone(), turned(all)] {
        let result = submitted(&mut app, &request);
        assert_eq!(result["isError"], true, "{result}");
        let Edit::Batch { edits } = &request.batch else {
            unreachable!()
        };
        let mut expected = Vec::new();
        for (path, edit) in edits.iter().enumerate() {
            if matches!(edit, Edit::ReadingOpen { item, .. } if covered(item)) {
                expected.push(json!([path]));
            }
        }
        let items = result["structuredContent"]["items"].as_array().unwrap();
        let mut paths: Vec<_> = items.iter().map(|i| i["item"]["path"].clone()).collect();
        paths.sort_by_key(|p| p[0].as_u64());
        assert!(!expected.is_empty());
        assert_eq!(paths, expected, "{result}");
        for item in items {
            let why = item["why"].as_str().unwrap();
            assert!(
                why.contains("has no such item: leave this reason out"),
                "{why}"
            );
        }
        assert_eq!(files(&fixture.repo()), before);
    }
    // The reason of the global the array starts at is of what the array settles, and is kept: it
    // too may be listed after the array.
    let request = turned(make(&app, ty, false));
    let answer = app.preview_submit_function(request).unwrap();
    assert_eq!(answer.refusal, None);
    let own = format!("global:{address:#x}");
    let own = answer.reading.items.iter().find(|i| i.key == own).unwrap();
    assert!(own.settled() && own.left_open.is_some(), "{own:?}");
    let request = make(&app, ty, false);
    let result = submitted(&mut app, &request);
    assert_eq!(result["isError"], false, "{result}");
    assert!(result["structuredContent"]["save"]["refused"]
        .as_array()
        .unwrap()
        .is_empty());
    let text = std::fs::read_to_string(fixture.annotations()).unwrap();
    assert!(text.contains(ty), "{text}");
    let reopened = fixture.open();
    let c_text = |app: &App| {
        app.function_c(app.revision(), &owner)
            .unwrap()
            .lines
            .iter()
            .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let c = c_text(&reopened);
    for element in elements {
        assert!(
            c.contains(&format!("g_synthetic_state_array[{element}]"))
                || c.contains(&format!("g_synthetic_state_array[{element:#x}]")),
            "{c}"
        );
    }
    assert!(!c.contains("*g_synthetic_state_array"), "{c}");
    // Remove only the saved mapping: the same binary loses every named array access.
    let mut document = atlas_choices::annotations::read(&text).unwrap();
    document.insert("globals".into(), json!([]));
    std::fs::write(
        fixture.annotations(),
        atlas_choices::annotations::write(&document, ""),
    )
    .unwrap();
    let unmapped = c_text(&fixture.open());
    assert!(!unmapped.contains("g_synthetic_state_array["), "{unmapped}");
}

#[test]
fn accepted_submission_saves_both_files_without_changing_head_or_index_with_git_control() {
    let fixture = Fixture::new();
    fixture.git(&["init"]);
    fixture.git(&["add", "."]);
    fixture.commit();
    let head = fixture.git(&["rev-parse", "HEAD"]);
    let index = std::fs::read(fixture.repo().join(".git/index")).unwrap();
    let before = files(&fixture.repo());
    let mut app = fixture.open();
    let submission = submission(&app);
    let result = submitted(&mut app, &submission);
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(
        result["structuredContent"]["batch"],
        json!(submission.batch)
    );
    assert!(result["structuredContent"]["changes"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["file"] == "names"));
    assert!(result["structuredContent"]["changes"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["file"] == "annotations"));
    assert!(result["structuredContent"]["save"]["refused"]
        .as_array()
        .unwrap()
        .is_empty());
    assert_ne!(files(&fixture.repo()), before);
    let names = std::fs::read_to_string(fixture.names()).unwrap();
    assert!(names.contains("Describes a synthetic MCP submission."));
    assert!(names.contains(MODEL));
    let annotations = std::fs::read_to_string(fixture.annotations()).unwrap();
    assert!(annotations.contains("Needs a synthetic caller"));
    assert!(annotations.contains(MODEL));
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    let answer = &result["structuredContent"];
    let steps = app.steps(app.revision(), &submission.function).unwrap();
    let expected_open: Vec<_> = steps.steps.iter().filter(|s| s.takes_reason()).collect();
    assert!(!expected_open.is_empty());
    assert_eq!(
        answer["open"]["names"].as_array().unwrap().len(),
        expected_open.len()
    );
    for (row, step) in answer["open"]["names"]
        .as_array()
        .unwrap()
        .iter()
        .zip(expected_open)
    {
        assert_eq!(row["key"], words::step_key(step));
        assert_eq!(row["label"], words::step_row_label(step));
        assert_eq!(row["value"], words::step_row_value(step, step.state));
        assert_eq!(row["notes"], json!(step.notes));
    }
    assert_eq!(fixture.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(
        std::fs::read(fixture.repo().join(".git/index")).unwrap(),
        index
    );
    let reopened = fixture.open();
    assert!(reopened
        .reading(reopened.revision(), &submission.function)
        .unwrap()
        .may_submit());
    // Planted staging and commit prove that the two invariants detect each git mutation.
    fixture.git(&["add", "names", "annotations"]);
    assert_ne!(
        std::fs::read(fixture.repo().join(".git/index")).unwrap(),
        index
    );
    fixture.commit();
    assert_ne!(fixture.git(&["rev-parse", "HEAD"]), head);
}

/// libc's own step waits where its page disagrees with the code, and no reason closes it: the answer
/// does not say that it is open. Control: a reason under its key is refused.
#[test]
fn a_waiting_step_of_libc_s_is_not_answered_as_open() {
    let fixture = Fixture::new();
    let page = fixture.temp.path().join("freebsd/lib/libc/sys/sigreturn.2");
    let text = std::fs::read_to_string(&page).unwrap();
    let none = text.replace(".Fn sigreturn \"void *scp\"", ".Fn sigreturn void");
    assert_ne!(none, text);
    std::fs::write(&page, none).unwrap();
    let mut app = fixture.open();
    let function = FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_LIBC_PARAMS));
    let steps = app.steps(app.revision(), &function).unwrap().steps;
    assert!(
        matches!(&steps[..], [one] if one.kind == "libc" && one.state == StepState::Waiting),
        "{steps:?}"
    );
    let source = source(&app, &function);
    let reason = |item: String| Edit::ReadingOpen {
        function: function.clone(),
        item,
        reason: Some("Needs a synthetic caller".into()),
        source: source.clone(),
    };
    let items = app.reading(app.revision(), &function).unwrap().items;
    let open = items.iter().filter(|i| !i.settled());
    let edits: Vec<_> = open.map(|i| reason(i.key.clone())).collect();
    let submission = |app: &App, edits: Vec<Edit>| SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: MODEL.into(),
        batch: Edit::Batch { edits },
    };
    let mut refused = edits.clone();
    refused.push(reason(words::step_key(&steps[0])));
    let request = submission(&app, refused);
    let result = submitted(&mut app, &request);
    assert_eq!(result["isError"], true, "{result}");
    assert!(result.to_string().contains("not an open reading item"));
    let request = submission(&app, edits);
    let result = submitted(&mut app, &request);
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["open"]["names"], json!([]));
}

#[test]
fn missing_items_wrong_model_and_ready_refuse_unchanged_and_write_nothing_with_repaired_control() {
    let fixture = Fixture::new();
    let mut app = fixture.open();
    let accepted = submission(&app);
    let mut incomplete = accepted.clone();
    if let Edit::Batch { edits } = &mut incomplete.batch {
        edits.retain(|e| !matches!(e, Edit::ReadingOpen { .. }));
    }
    let expected_open = app.reading(app.revision(), &accepted.function).unwrap();
    let mut wrong = accepted.clone();
    wrong.model = "synthetic/other-model".into();
    let mut ready = accepted.clone();
    if let Edit::Batch { edits } = &mut ready.batch {
        edits.push(Edit::Ready {
            function: accepted.function.clone(),
            ready: true,
        });
    }
    for (i, request) in [incomplete, wrong, ready].into_iter().enumerate() {
        let before = files(&fixture.repo());
        let at = app.revision();
        let expected = app.submit_function(request.clone()).unwrap_err();
        let result = submitted(&mut app, &request);
        assert_eq!(result["isError"], true);
        assert_eq!(result["structuredContent"], json!(expected));
        let SubmitRefusal::Items { items } = expected else {
            panic!("structured item refusal");
        };
        match i {
            0 => {
                for item in expected_open.items.iter().filter(|i| !i.settled()) {
                    assert!(items.iter().any(|issue| issue.item
                        == SubmitItem::Reading {
                            key: item.key.clone()
                        }));
                }
                assert!(items
                    .iter()
                    .any(|issue| matches!(issue.item, SubmitItem::Step { .. })));
                assert!(items.len() > 1, "every missing item, not just the first");
            }
            1 => assert!(items.iter().any(|issue| matches!(&issue.source,
                Some(Source::ModelReading { model, .. }) if model == MODEL))),
            2 => assert!(items.iter().any(|issue| issue.why.contains("ready"))),
            _ => unreachable!(),
        }
        assert_eq!(app.revision(), at);
        assert!(app.history(at).unwrap().undo.is_empty());
        assert_eq!(files(&fixture.repo()), before);
    }
    // Repair all three: sourced reasons, the correct explicit model and no ready edit.
    assert_eq!(submitted(&mut app, &accepted)["isError"], false);
    assert!(app
        .reading(app.revision(), &accepted.function)
        .unwrap()
        .may_submit());
}

#[test]
fn changed_on_disk_writes_nothing_and_forgets_only_the_submission_with_no_race_control() {
    for earlier_edit in [false, true] {
        let fixture = Fixture::new();
        let mut app = fixture.open();
        let page = FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE));
        if earlier_edit {
            app.command(Command {
                against: app.revision(),
                edit: Edit::Note {
                    function: page.clone(),
                    text: "Earlier pending synthetic choice".into(),
                },
            })
            .unwrap();
        }
        let pending_before = app.unsaved(app.revision()).unwrap();
        let history_before = app.history(app.revision()).unwrap();
        let request = submission(&app);
        let steps_before = app.steps(app.revision(), &request.function).unwrap().steps;
        let reading_before = app.reading(app.revision(), &request.function).unwrap();
        let c_before = app.function_c(app.revision(), &request.function).unwrap();
        let before = files(&fixture.repo());
        app.submit_function(request.clone()).unwrap();
        // The owner changes names after acceptance, while annotations would pass Save.
        let original = std::fs::read_to_string(fixture.names()).unwrap();
        let entry = format!("- function: \"{}\"\n", tiny::TINY_PAGE);
        assert!(original.contains(&entry));
        let changed = original
            .replacen(
                &entry,
                &format!("{entry}  note: \"Owner's synthetic concurrent choice\"\n"),
                1,
            )
            .into_bytes();
        std::fs::write(fixture.names(), &changed).unwrap();
        let result = app.save_submission(app.revision()).unwrap();
        assert!(result.rolled_back);
        assert!(result.written.is_empty());
        assert_eq!(result.not_written.len(), 2);
        assert!(result
            .save
            .refused
            .iter()
            .any(|r| r.file == "names" && r.changed_on_disk));
        assert!(result.save.refused.iter().any(|r| r.file == "annotations"));
        let mut expected = before;
        expected.insert(PathBuf::from("names/libSceTiny.yaml"), changed.clone());
        assert_eq!(
            files(&fixture.repo()),
            expected,
            "no file is written, including passing annotations"
        );
        assert_eq!(app.unsaved(app.revision()).unwrap(), pending_before);
        assert_eq!(app.history(app.revision()).unwrap(), history_before);
        assert!(app.history(app.revision()).unwrap().redo.is_empty());
        assert_eq!(
            app.steps(app.revision(), &request.function).unwrap().steps,
            steps_before
        );
        assert_eq!(
            app.reading(app.revision(), &request.function).unwrap(),
            reading_before
        );
        assert_eq!(
            app.function_c(app.revision(), &request.function).unwrap(),
            c_before
        );
        assert!(app
            .command(Command {
                against: app.revision(),
                edit: Edit::Redo
            })
            .is_err());
        if earlier_edit {
            // Retained history still belongs to the earlier edit alone.
            app.command(Command {
                against: app.revision(),
                edit: Edit::Undo,
            })
            .unwrap();
            assert!(app.unsaved(app.revision()).unwrap().is_empty());
            app.command(Command {
                against: app.revision(),
                edit: Edit::Redo,
            })
            .unwrap();
            assert_eq!(app.unsaved(app.revision()).unwrap(), pending_before);
        } else {
            assert!(app
                .command(Command {
                    against: app.revision(),
                    edit: Edit::Undo
                })
                .is_err());
            app.command(Command {
                against: app.revision(),
                edit: Edit::Note {
                    function: page,
                    text: "Later synthetic choice".into(),
                },
            })
            .unwrap();
        }
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        let history = app.history(app.revision()).unwrap();
        assert!(
            history
                .last_save
                .unwrap()
                .refused
                .iter()
                .any(|r| r.file == "names" && r.changed_on_disk),
            "rollback retains the old baseline; later Save cannot silently overwrite the owner"
        );
        assert_eq!(std::fs::read(fixture.names()).unwrap(), changed);
        assert_eq!(files(&fixture.repo()), expected);
    }
    // Control: absent an owner write, the identical submission persists both files.
    let fixture = Fixture::new();
    let mut app = fixture.open();
    let request = submission(&app);
    let result = submitted(&mut app, &request);
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(result["structuredContent"]["rolled_back"], false);
    assert_eq!(
        result["structuredContent"]["written"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(std::fs::read_to_string(fixture.names())
        .unwrap()
        .contains("Describes a synthetic MCP submission."));
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
}

#[test]
fn a_write_failure_retains_changes_and_reports_no_rollback_with_successful_retry_control() {
    for (earlier_edit, new_names_file, block_names) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let fixture = Fixture::new();
        if new_names_file {
            std::fs::remove_file(fixture.names()).unwrap();
        }
        let mut app = fixture.open();
        if earlier_edit {
            app.command(Command {
                against: app.revision(),
                edit: Edit::Note {
                    function: FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_PAGE)),
                    text: "Earlier pending synthetic choice".into(),
                },
            })
            .unwrap();
        }
        let request = submission(&app);
        let before = files(&fixture.repo());
        // These paths are not choice files; preflight passes. Only the writers fail.
        let blocked: Vec<_> = std::iter::once(fixture.annotations())
            .chain(block_names.then(|| fixture.names()))
            .map(|path| {
                let blocked = path.parent().unwrap().join(format!(
                    ".{}.saving-{}",
                    path.file_name().unwrap().to_str().unwrap(),
                    std::process::id()
                ));
                std::fs::create_dir(&blocked).unwrap();
                blocked
            })
            .collect();
        let result = submitted(&mut app, &request);
        let answer = &result["structuredContent"];
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(
            answer["rolled_back"], false,
            "a refusal alone is not rollback: {result}"
        );
        assert_eq!(
            answer["written"].as_array().unwrap().len(),
            usize::from(!block_names)
        );
        assert_eq!(
            answer["not_written"].as_array().unwrap().len(),
            1 + usize::from(block_names)
        );
        assert!(answer["not_written"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| Path::new(path.as_str().unwrap())
                .ends_with("annotations/ps4/11.00/libSceTiny.yaml")));
        assert!(answer["save"]["refused"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["file"] == "annotations"));
        assert_eq!(
            answer["surviving_changes"],
            json!(app.unsaved(app.revision()).unwrap())
        );
        assert!(
            !app.unsaved(app.revision()).unwrap().is_empty(),
            "the submission stays in the session"
        );
        assert!(!app.history(app.revision()).unwrap().undo.is_empty());
        assert!(app.history(app.revision()).unwrap().redo.is_empty());
        if block_names {
            assert_eq!(
                files(&fixture.repo()),
                before,
                "even an I/O failure with zero writes is not undone"
            );
        } else {
            assert!(Path::new(answer["written"][0].as_str().unwrap())
                .ends_with("names/libSceTiny.yaml"));
            assert_ne!(
                Some(std::fs::read(fixture.names()).unwrap()),
                before.get(&PathBuf::from("names/libSceTiny.yaml")).cloned()
            );
            assert!(std::fs::read_to_string(fixture.names())
                .unwrap()
                .contains("Describes a synthetic MCP submission."));
        }
        assert_eq!(
            std::fs::read(fixture.annotations()).unwrap(),
            before[&PathBuf::from("annotations/ps4/11.00/libSceTiny.yaml")]
        );
        for path in blocked {
            std::fs::remove_dir(path).unwrap();
        }
        // Control: ordinary Save retries retained edits successfully without resubmitting.
        app.command(Command {
            against: app.revision(),
            edit: Edit::Save { confirmed: vec![] },
        })
        .unwrap();
        assert!(app.unsaved(app.revision()).unwrap().is_empty());
        assert!(std::fs::read_to_string(fixture.names())
            .unwrap()
            .contains("Describes a synthetic MCP submission."));
        assert_ne!(
            std::fs::read(fixture.annotations()).unwrap(),
            before[&PathBuf::from("annotations/ps4/11.00/libSceTiny.yaml")]
        );
    }
}

#[test]
fn open_returns_cannot_excuse_an_unsavable_file_with_typed_returns_control() {
    let fixture = Fixture::new();
    let mut app = fixture.open();
    let mut request = submission(&app);
    let Edit::Batch { edits } = &mut request.batch else {
        unreachable!()
    };
    edits.retain(|e| !matches!(e, Edit::Returns { .. }));
    edits.push(Edit::ReadingOpen {
        function: request.function.clone(),
        item: "step:returns".into(),
        reason: Some("Return type needs a synthetic caller".into()),
        source: source(&app, &request.function),
    });
    let before = files(&fixture.repo());
    let at = app.revision();
    let preview = app.preview_submit_function(request.clone()).unwrap();
    assert!(
        preview.reading.may_submit(),
        "the file check must apply even when reading allows submission"
    );
    let refusal = preview
        .refusal
        .expect("Save's missing return type refuses the trial");
    let SubmitRefusal::Items { items } = &refusal else {
        panic!("file issues")
    };
    assert!(items.iter().any(|i| i.why.contains("missing-returns")
        && matches!(&i.item, SubmitItem::Choice { key } if key.contains("names/libSceTiny.yaml") && key.contains("sceTinyPassesSecond"))), "{items:?}");
    assert_eq!(app.submit_function(request.clone()).unwrap_err(), refusal);
    for result in [
        submitted(&mut app, &request),
        mcp::submit_tests::previewed(&mut app, &request, false),
    ] {
        assert_eq!(result["isError"], true, "{result}");
        assert!(result["structuredContent"]
            .to_string()
            .contains("missing-returns"));
        assert!(result["structuredContent"]
            .to_string()
            .contains("names/libSceTiny.yaml"));
    }
    assert_eq!(app.revision(), at);
    assert!(app.history(at).unwrap().undo.is_empty());
    assert_eq!(files(&fixture.repo()), before);
    // Repair only the missing choice, removing its now-obsolete open reason.
    let repaired = submission(&app);
    assert!(app
        .preview_submit_function(repaired.clone())
        .unwrap()
        .refusal
        .is_none());
    assert_eq!(submitted(&mut app, &repaired)["isError"], false);
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    assert!(std::fs::read_to_string(fixture.names())
        .unwrap()
        .contains("int32_t"));
}

#[test]
fn dry_run_wire_keeps_files_revision_and_git_with_refusal_error_and_real_save_controls() {
    let fixture = Fixture::new();
    fixture.git(&["init"]);
    fixture.git(&["add", "."]);
    fixture.commit();
    let head = fixture.git(&["rev-parse", "HEAD"]);
    let index = std::fs::read(fixture.repo().join(".git/index")).unwrap();
    let before = files(&fixture.repo());
    let mut app = fixture.open();
    let at = app.revision();
    let submission = submission(&app);
    let c = app.function_c(at, &submission.function).unwrap();
    let reading = app.reading(at, &submission.function).unwrap();
    for rw in [false, true] {
        let preview = mcp::submit_tests::previewed(&mut app, &submission, rw);
        assert_eq!(preview["isError"], false, "{preview}");
        assert_eq!(preview["structuredContent"]["accepted"], true);
        assert!(preview["structuredContent"]["c"].is_string());
        assert!(preview["structuredContent"]["function_steps"]["names"].is_object());
        assert!(preview["structuredContent"].get("applied").is_none());
        let mut refused = submission.clone();
        refused.batch = Edit::Batch {
            edits: vec![Edit::Ready {
                function: submission.function.clone(),
                ready: true,
            }],
        };
        let preview = mcp::submit_tests::previewed(&mut app, &refused, rw);
        let real_refusal = app.submit_function(refused).unwrap_err();
        let mut gate = preview["structuredContent"].clone();
        for field in ["dry_run", "c", "function_steps"] {
            gate.as_object_mut().unwrap().remove(field);
        }
        assert_eq!(gate, json!(real_refusal));
        let mut missing = submission.clone();
        missing.function.function = "fn_deadbeef".into();
        let preview = mcp::submit_tests::previewed(&mut app, &missing, rw);
        assert_eq!(
            preview["structuredContent"],
            json!(app.submit_function(missing).unwrap_err())
        );
        assert_eq!(app.revision(), at);
        assert!(app.history(at).unwrap().undo.is_empty());
        assert_eq!(app.function_c(at, &submission.function).unwrap(), c);
        assert_eq!(app.reading(at, &submission.function).unwrap(), reading);
        assert_eq!(files(&fixture.repo()), before);
        assert_eq!(fixture.git(&["rev-parse", "HEAD"]), head);
        assert_eq!(
            std::fs::read(fixture.repo().join(".git/index")).unwrap(),
            index
        );
    }
    let applied = submitted(&mut app, &submission);
    assert_eq!(applied["isError"], false, "{applied}");
    assert_ne!(app.revision(), at);
    assert_ne!(
        files(&fixture.repo()),
        before,
        "control: applying over the same wire saves changes"
    );
}

/// A text that says how its fact was learned, or holds Sony's code: refused in every text that is
/// published, with the words to change.
const LEARNED: &str = "It reads address 0x98 first.";
const BYTES: &str = "One of 0x39, 0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88.";

/// atl-107.97: a submission's own text that no generated file may publish is refused by the dry run
/// and by the submission, at the edit that writes it, with its words and what to write instead.
/// The control: the same submission with a near text is accepted and saved.
#[test]
fn a_text_no_file_may_publish_is_refused_at_its_edit_with_a_near_text_control() {
    let fixture = Fixture::new();
    let mut app = fixture.open();
    let request = submission(&app);
    let before = files(&fixture.repo());
    let with = |text: &str, edit: fn(FunctionId, String, Source) -> Edit| {
        let mut request = request.clone();
        let source = source(&app, &request.function);
        let Edit::Batch { edits } = &mut request.batch else {
            unreachable!()
        };
        if matches!(
            edit(request.function.clone(), String::new(), source.clone()),
            Edit::Doc { .. }
        ) {
            edits.retain(|e| !matches!(e, Edit::Doc { .. }));
        }
        edits.push(edit(request.function.clone(), text.into(), source));
        request
    };
    let doc = |function, text, source| Edit::Doc {
        function,
        param: None,
        text,
        source,
        also: vec![],
    };
    let returns = |function, text, source| Edit::ReturnsDoc {
        function,
        text,
        source,
        also: vec![],
    };
    let mut refused = Vec::new();
    for (text, words, instead) in [
        (LEARNED, "`address 0x98`", "`offset 0x98`"),
        (BYTES, "`0x39, 0x80, 0x82", "`0x39, and 0x80 to 0x87`"),
    ] {
        refused.push((with(text, doc), words, instead));
        refused.push((with(text, returns), words, instead));
    }
    let near = with("It reads offset 0x98, one of 0x39, and 0x80 to 0x88.", doc);
    for (request, words, instead) in refused {
        let at = app.revision();
        let preview = app.preview_submit_function(request.clone()).unwrap();
        let refusal = preview.refusal.expect("the text is refused");
        let SubmitRefusal::Items { items } = &refusal else {
            panic!("{refusal:?}")
        };
        let edit = items
            .iter()
            .find(|i| i.why.contains("not-publishable"))
            .unwrap_or_else(|| panic!("{items:?}"));
        assert!(matches!(&edit.item, SubmitItem::Edit { .. }), "{edit:?}");
        assert!(
            edit.why.contains(words) && edit.why.contains(instead),
            "{edit:?}"
        );
        assert_eq!(app.submit_function(request).unwrap_err(), refusal);
        assert_eq!(app.revision(), at);
        assert_eq!(files(&fixture.repo()), before);
    }
    assert_eq!(submitted(&mut app, &near)["isError"], false);
    assert!(std::fs::read_to_string(fixture.names())
        .unwrap()
        .contains("It reads offset 0x98"));
}

/// atl-107.97: with such a text in the file already, in every place that is published, a
/// submission of another text is held to what it changes and is saved, so that each function's text
/// can be repaired by itself. The controls: a person's save holds the whole file and names every
/// text, a submission that adds one is refused for its own alone, and near texts pass both.
#[test]
fn a_submission_is_held_to_the_texts_it_changes_and_a_save_to_the_whole_file() {
    let fixture = Fixture::new();
    let clean = std::fs::read_to_string(fixture.names()).unwrap();
    // One text in every place, each with a source where its place asks for one.
    let write = |prose: &str, evidence: &str, note: &str| {
        let mut doc = atlas_choices::names::read(&clean).unwrap();
        let entry = &mut doc["functions"][0];
        let backed = json!({"for": ["returns_doc", "errors"], "kind": "reading",
            "image": "libSceTiny.sprx", "at": "0x0"});
        entry["returns_doc"] = json!(prose);
        entry["errors"] = json!([{"code": "0x80B80002", "text": prose}]);
        entry["note"] = json!(note);
        entry["sources"].as_array_mut().unwrap().push(backed);
        let field = &mut doc["structures"][0]["fields"][0];
        field["note"] = json!(evidence);
        let value = &mut doc["constants"][0]["values"][0];
        assert!(value["sources"].is_array(), "{value}");
        value["note"] = json!(note);
        value["sources"].as_array_mut().unwrap().push(json!({
            "for": ["name"], "kind": "sony-string", "image": "libSceTiny.sprx", "at": "0x10",
            "text": evidence}));
        std::fs::write(fixture.names(), atlas_choices::names::write(&doc, "")).unwrap();
    };
    let places = [
        ".returns_doc",
        ".errors[0].text",
        ".fields[0].note",
        "constants[0].values[0].sources[",
    ];
    let near = "It reads offset 0x98 of 0x39, and 0x80 to 0x88.";
    write(&format!("{LEARNED} {BYTES}"), BYTES, LEARNED);
    let mut app = fixture.open();
    // A person's edit elsewhere is taken, and the save of the file is refused.
    let planted = std::fs::read_to_string(fixture.names()).unwrap();
    let named = atlas_choices::names::read(&clean).unwrap()["functions"][0]["function"].clone();
    let against = app.revision();
    app.command(Command {
        against,
        edit: Edit::Note {
            function: FunctionId::base(tiny::TINY, atlas_shared::nid(named.as_str().unwrap())),
            text: "Another edit.".into(),
        },
    })
    .unwrap();
    let against = app.revision();
    app.command(Command {
        against,
        edit: Edit::Save { confirmed: vec![] },
    })
    .ok();
    assert_eq!(planted, std::fs::read_to_string(fixture.names()).unwrap());
    let report = app.history(app.revision()).unwrap().last_save.unwrap();
    let why = json!(report.refused).to_string();
    assert!(why.contains("not-publishable"), "{why}");
    let doc = atlas_choices::names::read(&planted).unwrap();
    let old = atlas_choices::published::faults(&doc);
    for place in places {
        assert!(old.iter().any(|f| f.at.contains(place)), "{place}: {old:?}");
    }
    drop(app);

    // A submission that copies the page the file names is refused for that text alone.
    let mut doc = atlas_choices::names::read(&planted).unwrap();
    doc["functions"][0]["see_also"] = json!(["clock_gettime(2)"]);
    std::fs::write(fixture.names(), atlas_choices::names::write(&doc, "")).unwrap();
    let mut app = fixture.open();
    let request = submission(&app);
    let mut copying = request.clone();
    let Edit::Batch { edits } = &mut copying.batch else {
        unreachable!()
    };
    for edit in edits.iter_mut() {
        if let Edit::Doc { text, .. } = edit {
            *text =
                "Function of the synthetic test module stores clock_id in the first word.".into();
        }
    }
    let preview = app.preview_submit_function(copying.clone()).unwrap();
    let refusal = preview.refusal.expect("its own text is refused");
    let SubmitRefusal::Items { items } = &refusal else {
        panic!("{refusal:?}")
    };
    let [own] = items.as_slice() else {
        panic!("{items:?}")
    };
    assert!(own.why.contains("FreeBSD's own words"), "{own:?}");
    assert_eq!(app.submit_function(copying).unwrap_err(), refusal);
    assert!(app
        .preview_submit_function(request.clone())
        .unwrap()
        .refusal
        .is_none());
    assert_eq!(submitted(&mut app, &request)["isError"], false);
    let saved = std::fs::read_to_string(fixture.names()).unwrap();
    assert!(saved.contains("Describes a synthetic MCP submission."));
    assert!(saved.contains("address 0x98"), "the old text is left");
    drop(app);

    write(near, near, LEARNED);
    let mut app = fixture.open();
    let request = submission(&app);
    assert_eq!(submitted(&mut app, &request)["isError"], false);
    assert!(std::fs::read_to_string(fixture.names())
        .unwrap()
        .contains("Describes a synthetic MCP submission."));
}

/// decision-25 amended 2026-12-31: function_steps shows the table's one name of each code of the
/// function, with the source that an error_name edit cites once the model's id is added: the edit
/// made of it alone is taken by the gate. The controls: the other name of the table is never shown,
/// a function of no such code shows none, and neither does a store with no table.
#[test]
fn function_steps_shows_the_tables_name_of_the_functions_codes_alone() {
    let named = |name: &str| FunctionId::base(tiny::TINY, atlas_shared::nid(name));
    let steps = |app: &App, function: &FunctionId| {
        let asked = json!({"name": "function_steps",
            "arguments": {"library": function.library, "function": function.function}});
        let answer = mcp::Server::new(app).call(&asked).unwrap();
        let text = answer["content"][0]["text"].as_str().unwrap();
        let (_, body) = text.split_once('\n').unwrap();
        serde_json::from_str::<serde_json::Value>(body).unwrap_or_else(|e| panic!("{e}: {text}"))
    };
    let fixture = Fixture::with(false, true);
    let app = fixture.open();
    let function = named(tiny::TINY_ERRORS);
    let shown = steps(&app, &function);
    assert!(
        !shown.to_string().contains(tiny::TINY_ERROR_UNUSED.0),
        "{shown}"
    );
    let rows = shown["error_names"].as_array().unwrap();
    assert_eq!(1, rows.len(), "{shown}");
    let row = &rows[0];
    assert_eq!(row["name"], tiny::TINY_ERROR_ONE.0);
    assert_eq!(row["in_errors"], true);
    assert!(row["named_now"].is_null(), "{row}");

    let mut source = row["source"].clone();
    source["model"] = json!(MODEL);
    let edit = json!({"edit": "error_name", "function": function, "code": row["code"],
        "name": row["name"], "source": source});
    let request = SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: MODEL.into(),
        batch: Edit::Batch {
            edits: vec![serde_json::from_value(edit).unwrap()],
        },
    };
    let refusal = app.preview_submit_function(request).unwrap().refusal;
    let said = json!(refusal).to_string();
    assert!(
        !said.contains("error_name") && !said.contains("SonyName"),
        "{said}"
    );

    let other = steps(&app, &named(tiny::TINY_PAGE));
    assert!(other.get("error_names").is_none(), "{other}");
    drop(app);
    drop(fixture);
    let fixture = Fixture::new();
    let bare = steps(&fixture.open(), &function);
    assert!(bare.get("error_names").is_none(), "{bare}");
}

/// atl-107.93: `sony_constants` answers with a line for each constant, which a value's `name_source`
/// takes once the model's id is added, and says how many there are. It has 20 at most, and the lines
/// of a further page are none. The controls are malformed asks.
#[test]
fn sony_constants_answers_with_twenty_at_most() {
    use atlas_testkit::cil::{assembly_of, Member, TypeOf};
    let fixture = Fixture::new();
    let names: Vec<String> = (0..25).map(|i| format!("Mode{i}")).collect();
    let members: Vec<Member> = (0..25)
        .map(|i| Member::new(&names[i], i as u64, 1))
        .collect();
    let file = assembly_of(&[TypeOf {
        namespace: "Sce.Tiny",
        name: "Modes",
        inside: None,
        members: &members,
    }]);
    let to = fixture.temp.path().join("store/ps4/firmware/11.00");
    let to = to.join(tiny::SHELL_DIR);
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(to.join("Sce.Tiny.Modes.dll.sprx"), file).unwrap();
    let app = fixture.open();
    let ask = |more: serde_json::Value| {
        let mut arguments = json!({"library": tiny::TINY});
        let more = more.as_object().unwrap().clone();
        arguments.as_object_mut().unwrap().extend(more);
        mcp::Server::new(&app).call(&json!({"name": "sony_constants", "arguments": arguments}))
    };
    let lines = |more| -> Vec<String> {
        let answer = ask(more).unwrap();
        assert_eq!(answer["isError"], false, "{answer}");
        let text = answer["content"][0]["text"].as_str().unwrap();
        text.lines().skip(1).map(String::from).collect()
    };
    let all = lines(json!({"words": "mode tiny"}));
    assert_eq!(all.len(), 21, "{all:?}");
    assert!(all[0].starts_with("20 of 25 constants; there is no next page"));
    assert!(lines(json!({"words": "mode tiny", "start_line": 22})).is_empty());
    let one = lines(json!({"words": "mode", "value": "0x7"}));
    assert_eq!((one.len(), one[0].as_str()), (2, "1 of 1 constants"));
    let whole = lines(json!({"words": "Sce.Tiny.Modes Mode7"}));
    assert!(whole[0].starts_with("1 of 1 constants; left out of the search"));
    assert!(whole[0].ends_with(": Sce"), "{}", whole[0]);
    assert_eq!(whole[1], one[1]);
    let line: serde_json::Value = serde_json::from_str(&one[1]).unwrap();
    assert_eq!(line["name_is_sonys"], false);
    let source: Source = serde_json::from_value(line["name_source"].clone()).unwrap();
    assert!(
        matches!(&source, Source::SonyConstant { of, field, value, model: None, .. }
            if of == "Sce.Tiny.Modes" && field == "Mode7" && value == "0x7"),
        "{source:?}"
    );
    let (_, why) = ask(json!({"value": "seven"})).unwrap_err();
    assert!(why.contains("value needs a number"), "{why}");
    assert_eq!(ask(json!({})).unwrap()["isError"], true);
}
