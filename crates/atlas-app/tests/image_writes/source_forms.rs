//! Public source forms follow the measured layout, independently of function measurements.
use super::*;

const BASE_IMAGE: &str = "libSceTiny.sprx";
const ALTERNATE_IMAGE: &str = "libSceTiny_sys.sprx";

fn measured_layout() -> (
    TempDir,
    serde_json::Value,
    FunctionId,
    String,
    Source,
    Source,
) {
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
        &["fnNoArgs", tiny::TINY_LAYOUT_FUNCTION],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnBumps", "fnNoArgs", tiny::TINY_LAYOUT_FUNCTION],
        tiny::TINY,
    )
    .unwrap();
    let fixture = tiny::image_reads(&root, &base, &alternate, &support::settings()).unwrap();
    let function = FunctionId::in_image(
        tiny::TINY,
        atlas_shared::nid(tiny::TINY_LAYOUT_FUNCTION),
        ALTERNATE_IMAGE,
    );
    let key = format!("{}:{}:arg0", function.library, function.function);
    let measured = atlas_format::layout::read(&root.join("measured/ps4"), tiny::TINY).unwrap();
    assert!(measured["functions"][&function.function].is_object());
    assert!(measured["functions"][&function.function]
        .get("only_in")
        .is_none());
    assert!(measured["structures"][&key].is_object());
    assert!(measured["structures"][&key].get("only_in").is_none());
    let own = source(&fixture.app, &function);
    let base = source(
        &fixture.app,
        &FunctionId::base(&function.library, &function.function),
    );
    (root, measured, function, key, own, base)
}

fn open_measurement(root: &std::path::Path, measured: &serde_json::Value) -> App {
    atlas_format::layout::write(
        &root.join("measured/ps4").join(tiny::TINY),
        measured,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap();
    let mut inputs = atlas_app::launch::Inputs::new(root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    App::opened(inputs, None, None, "synthetic layout source forms").unwrap()
}

fn layout_forms(key: &str) -> [FormFor; 3] {
    [
        FormFor::Structure { layout: key.into() },
        FormFor::Field {
            layout: key.into(),
            index: 0,
            part: Part::Name,
        },
        FormFor::Field {
            layout: key.into(),
            index: 0,
            part: Part::Type,
        },
    ]
}

fn ask(of: &FormFor, source: &Source) -> CheckAsk {
    CheckAsk {
        of: of.clone(),
        pick: source.pick(),
        also: vec![],
    }
}

fn assert_image(form: &SourceForm, image: &str) {
    let level = form
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .unwrap()
        .level
        .as_ref()
        .unwrap();
    assert_eq!(
        level.choices[level.picked]
            .set
            .get("image")
            .map(String::as_str),
        Some(image)
    );
}

fn assert_missing(result: Result<impl std::fmt::Debug, Refusal>, key: &str) {
    let Err(Refusal::NotFound { why }) = result else {
        panic!("expected a missing-layout refusal: {result:?}");
    };
    assert!(why.contains("has no layout") && why.contains(key), "{why}");
}

#[test]
fn layout_source_forms_use_alternate_without_its_function_measurement_with_removal_controls() {
    let (root, mut measured, function, key, own, base) = measured_layout();
    // Both binaries export the function, but only the base owns its function record.
    // Retain a layout measurement solely in the alternate.
    measured["structures"][&key]["only_in"] = json!(ALTERNATE_IMAGE);
    let app = open_measurement(&root, &measured);
    assert_eq!(
        app.layout(app.revision(), &key)
            .unwrap()
            .of
            .unwrap()
            .function,
        function
    );
    for of in layout_forms(&key) {
        assert_image(
            &app.source_form(app.revision(), &of).unwrap(),
            ALTERNATE_IMAGE,
        );
        let checked = app.check_source(app.revision(), &ask(&of, &own)).unwrap();
        assert!(checked.refused.is_none(), "{checked:?}");
        assert!(
            checked
                .line
                .as_deref()
                .is_some_and(|line| line.contains(ALTERNATE_IMAGE)),
            "{checked:?}"
        );
        let foreign = app.check_source(app.revision(), &ask(&of, &base)).unwrap();
        assert!(foreign.refused.is_some(), "{foreign:?}");
    }
    let function_form = FormFor::Part {
        function: function.clone(),
        part: "returns".into(),
    };
    let missing_function = format!(
        "{} measures no function {} in its image",
        function.library, function.function
    );
    for refusal in [
        app.source_form(app.revision(), &function_form).unwrap_err(),
        app.check_source(app.revision(), &ask(&function_form, &own))
            .unwrap_err(),
    ] {
        assert_eq!(
            refusal,
            Refusal::NotFound {
                why: missing_function.clone()
            }
        );
    }
    // Control: supplying that same function's alternate measurement permits function forms.
    let mut with_function = measured.clone();
    with_function["functions"][&function.function]["only_in"] = json!(ALTERNATE_IMAGE);
    with_function["functions"][&function.function]["address"] = json!(own.pick()["at"]);
    let with_function = open_measurement(&root, &with_function);
    assert_image(
        &with_function
            .source_form(with_function.revision(), &function_form)
            .unwrap(),
        ALTERNATE_IMAGE,
    );
    let checked = with_function
        .check_source(with_function.revision(), &ask(&function_form, &own))
        .unwrap();
    assert!(checked.refused.is_none(), "{checked:?}");

    // Controls: neither a removed layout nor an unknown key may use the function record.
    measured["structures"].as_object_mut().unwrap().remove(&key);
    let absent = open_measurement(&root, &measured);
    for missing in [
        &key,
        &format!("{}:{}:arg999", function.library, function.function),
    ] {
        assert_missing(absent.layout(absent.revision(), missing), missing);
        for of in layout_forms(missing) {
            assert_missing(absent.source_form(absent.revision(), &of), missing);
            assert_missing(
                absent.check_source(absent.revision(), &ask(&of, &own)),
                missing,
            );
        }
    }
    // The failed requests restore the image scope, leaving the base function form available.
    let base_form = FormFor::Part {
        function: FunctionId::base(&function.library, &function.function),
        part: "returns".into(),
    };
    assert_image(
        &app.source_form(app.revision(), &base_form).unwrap(),
        BASE_IMAGE,
    );
}

#[test]
fn shared_layout_source_forms_keep_base_image_with_alternate_only_control() {
    let (root, mut measured, function, key, own, base) = measured_layout();
    // The ordinary merged measurement of a layout found in both binaries keeps its base choice.
    for (image, valid, invalid) in [(BASE_IMAGE, &base, &own), (ALTERNATE_IMAGE, &own, &base)] {
        if image == ALTERNATE_IMAGE {
            measured["structures"][&key]["only_in"] = json!(ALTERNATE_IMAGE);
        }
        let app = open_measurement(&root, &measured);
        let expected = if image == BASE_IMAGE {
            FunctionId::base(&function.library, &function.function)
        } else {
            function.clone()
        };
        assert_eq!(
            app.layout(app.revision(), &key)
                .unwrap()
                .of
                .unwrap()
                .function,
            expected
        );
        for of in layout_forms(&key) {
            assert_image(&app.source_form(app.revision(), &of).unwrap(), image);
            let checked = app.check_source(app.revision(), &ask(&of, valid)).unwrap();
            assert!(checked.refused.is_none(), "{checked:?}");
            assert!(app
                .check_source(app.revision(), &ask(&of, invalid))
                .unwrap()
                .refused
                .is_some());
        }
    }
}
