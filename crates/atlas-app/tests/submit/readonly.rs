//! Read-only constants stay open without blocking unrelated function edits.
use super::*;

fn fixture(
    platform: &str,
) -> (
    atlas_testkit::temp::TempDir,
    std::path::PathBuf,
    App,
    FunctionId,
) {
    let dir = project_with_readonly(true);
    let root = tiny::both(&dir).unwrap();
    let app = open(&root, platform);
    let so = if platform == "ps5" {
        "build/ps5/tiny.so"
    } else {
        "build/tiny.so"
    };
    let functions = support::sce_module::functions(&dir.join(so)).unwrap();
    let at = functions["tiny_readonly_worker"];
    let function = FunctionId::base(tiny::TINY, format!("fn_{at:x}"));
    (dir, root, app, function)
}

fn open(root: &std::path::Path, platform: &str) -> App {
    let mut app = tiny::open_both(root, &support::settings()).unwrap();
    if platform == "ps5" {
        app.select(Select {
            against: app.revision(),
            selection: Selection {
                platform: platform.into(),
            },
        })
        .unwrap();
    }
    app
}

fn preview(app: &App, function: &FunctionId, edits: Vec<Edit>) -> SubmitPreviewResult {
    app.preview_submit_function(SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    })
}

fn readonly_submission(platform: &str) {
    let (_dir, root, mut app, function) = fixture(platform);
    let before = app.reading(app.revision(), &function).unwrap();
    let global = before
        .items
        .iter()
        .find(|i| i.key.starts_with("global:"))
        .unwrap_or_else(|| {
            panic!(
                "expected a global in {before:?}: {:?}",
                app.function_c(app.revision(), &function)
            )
        });
    assert!(!global.settled());
    assert!(!before.may_submit());
    let at =
        atlas_format::conventions::address(global.key.strip_prefix("global:").unwrap()).unwrap();
    // The fixture really loads read-only data, absent from the writable-global scan.
    let firmware = if platform == "ps4" { "11.00" } else { "7.00" };
    let binary = root.join(format!(
        "store/{platform}/firmware/{firmware}/system/common/lib/libSceTiny.sprx"
    ));
    let image = atlas_image::image::Image::read(
        atlas_image::sce::unwrap_self(std::fs::read(binary).unwrap()).unwrap(),
    )
    .unwrap();
    assert!(image
        .module()
        .segments
        .iter()
        .any(|s| !s.writable && (s.vaddr..s.vaddr + s.memsz).contains(&at)));
    let c = app.function_c(app.revision(), &function).unwrap();
    let token = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(line, l)| {
            l.tokens
                .iter()
                .position(|t| t.subject == Some(Subject::Global { address: at }))
                .map(|token| TokenAt {
                    function: function.clone(),
                    line,
                    token,
                })
        })
        .unwrap();
    let why = app
        .global_proposal(app.revision(), &token)
        .unwrap_err()
        .to_string();
    assert!(
        why.contains(&format!("no measured access touches {at:#x}")),
        "{why}"
    );
    let source = source(&app, &function);
    let label = Edit::Label {
        function: function.clone(),
        address: c.address,
        name: "synthetic_readonly_worker".into(),
        source: source.clone(),
        prototype: None,
        description: None,
    };
    let local = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find_map(|t| match &t.subject {
            Some(Subject::Local { storage }) => Some(LocalId {
                function: function.clone(),
                storage: storage.clone(),
            }),
            _ => None,
        })
        .unwrap_or_else(|| panic!("fixture has an editable local: {c:?}"));
    let form = app.customize_form(app.revision(), &local).unwrap();
    let local = Edit::Local(CustomizeLocal {
        local,
        name: "synthetic_input".into(),
        ty: form.ty,
        array: form.array,
        source: source.clone(),
    });
    let reasons = reasons(&app, &function, false);
    let selected = NextFunctionSelection::Functions(vec![function.clone()]);
    let queued = |app: &App| {
        app.next_function_selected(app.revision(), &selected, &[])
            .unwrap()
    };
    assert!(queued(&app)
        .functions
        .iter()
        .any(|i| i.id.function == function));
    // Exercise target lookup for Label and Local separately, plus a reason-only batch.
    for edit in [Some(label), Some(local), None] {
        let expected = match &edit {
            Some(Edit::Label { name, .. }) => Some(name.clone()),
            Some(Edit::Local(value)) => Some(value.name.clone()),
            _ => None,
        };
        let mut edits = reasons.clone();
        edits.extend(edit);
        // Control: without this constant's reason, both preview and real submit refuse it.
        let missing: Vec<_> = edits
            .iter()
            .filter(|e| {
                !matches!(e,
            Edit::ReadingOpen { item, .. } if item == &global.key)
            })
            .cloned()
            .collect();
        let refused = preview(&app, &function, missing.clone()).unwrap();
        assert!(
            matches!(refused.refusal, Some(SubmitRefusal::Items { ref items })
            if items.iter().any(|i| i.item == SubmitItem::Reading { key: global.key.clone() }))
        );
        let found = issues(submit(&mut app, &function, missing));
        assert!(found.iter().any(|i| i.item
            == SubmitItem::Reading {
                key: global.key.clone()
            }));
        // A global edit still reaches its own domain refusal in both paths.
        let mut global_edit = edits.clone();
        global_edit.push(Edit::GlobalVariable {
            function: function.clone(),
            at,
            size: 4,
            name: "g_synthetic_constant".into(),
            ty: Some("int32_t".into()),
            source: source.clone(),
            structure: None,
        });
        let refused = preview(&app, &function, global_edit.clone()).unwrap();
        assert!(
            matches!(refused.refusal, Some(SubmitRefusal::Items { ref items })
            if items.iter().any(|i| matches!(i.item, SubmitItem::Edit { .. }) && i.why.contains("no measured access touches")))
        );
        assert!(issues(submit(&mut app, &function, global_edit))
            .iter()
            .any(|i| matches!(i.item, SubmitItem::Edit { .. })
                && i.why.contains("no measured access touches")));
        let revision = app.revision();
        let history = app.history(revision).unwrap();
        let pending = preview(&app, &function, edits.clone()).unwrap();
        assert!(pending.refusal.is_none(), "{pending:?}");
        assert!(pending.reading.may_submit());
        if let Some(name) = &expected {
            assert!(pending.c.contains(name), "{}", pending.c);
        }
        assert_eq!(app.revision(), revision);
        assert_eq!(app.history(revision).unwrap(), history);
        assert_eq!(app.reading(revision, &function).unwrap(), before);
        submit(&mut app, &function, edits).unwrap();
        if let Some(name) = &expected {
            let c = app.function_c(app.revision(), &function).unwrap();
            assert!(c
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == *name));
        }
        let after = app.reading(app.revision(), &function).unwrap();
        let retained = after.items.iter().find(|i| i.key == global.key).unwrap();
        assert!(!retained.settled());
        assert!(retained.left_open.is_some());
        assert!(after.may_submit());
        assert!(!queued(&app)
            .functions
            .iter()
            .any(|i| i.id.function == function));
        run(&mut app, Edit::Undo);
        assert_eq!(app.reading(app.revision(), &function).unwrap(), before);
        assert!(queued(&app)
            .functions
            .iter()
            .any(|i| i.id.function == function));
    }
}

#[test]
fn readonly_global_ps4_all_submit_paths_and_queue_with_controls() {
    readonly_submission("ps4");
}

#[test]
fn readonly_global_ps5_all_submit_paths_and_queue_with_controls() {
    readonly_submission("ps5");
}

fn missing_measurement(platform: &str) {
    let (_dir, root, app, function) = fixture(platform);
    let edits = reasons(&app, &function, false);
    let path = root
        .join(tiny::REPO)
        .join(format!("measured/{platform}/{}", tiny::TINY));
    let original = atlas_format::layout::read_library(&path).unwrap();
    let mut missing = original.clone();
    missing.as_object_mut().unwrap().remove("globals");
    let write = |doc: &serde_json::Value| {
        atlas_format::layout::write(
            &path,
            doc,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap()
    };
    write(&missing);
    let mut broken = open(&root, platform);
    let refused = preview(&broken, &function, edits.clone()).unwrap_err();
    assert!(
        matches!(refused, SubmitRefusal::Request { why } if why.to_string().contains("records no global state"))
    );
    let refused = submit(&mut broken, &function, edits.clone()).unwrap_err();
    assert!(
        matches!(refused, SubmitRefusal::Request { why } if why.to_string().contains("records no global state"))
    );
    // Repaired measurement: exactly the same request passes, despite no access to the constant.
    write(&original);
    let mut app = open(&root, platform);
    assert!(preview(&app, &function, edits.clone())
        .unwrap()
        .refusal
        .is_none());
    submit(&mut app, &function, edits).unwrap();
}

#[test]
fn readonly_global_ps4_missing_measurement_still_refuses_with_repaired_control() {
    missing_measurement("ps4");
}

#[test]
fn readonly_global_ps5_missing_measurement_still_refuses_with_repaired_control() {
    missing_measurement("ps5");
}
