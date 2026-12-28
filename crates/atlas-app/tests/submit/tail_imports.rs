//! atl-107.80: a label of an internal function that ends in a jump to an import, in a dry run, in a
//! submission and in the file. decomp refused such a function in a small image, and with it every
//! choice about it.
use super::*;

const LIBRARY: &str = "libSceTail";

/// A project over the synthetic module, its imports near its code or far from it.
fn project(large: bool) -> atlas_testkit::temp::TempDir {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_tail(&root.join("build"), large).unwrap();
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let placed = modules.join(format!("{LIBRARY}.sprx"));
    std::fs::copy(&built, &placed).unwrap();
    let measured = atlas_measure::ingest::ingest(
        &placed,
        &atlas_measure::ingest::Options {
            library: LIBRARY.into(),
            firmware: Some("11.00".into()),
            ..Default::default()
        },
    )
    .unwrap();
    atlas_format::layout::write(
        &root.join("measured/ps4").join(LIBRARY),
        &measured,
        atlas_format::layout::Family::Library,
        &atlas_format::layout::unmeasured,
        None,
    )
    .unwrap();
    root
}

fn open(root: &atlas_testkit::temp::TempDir) -> App {
    let mut inputs = atlas_app::launch::Inputs::new(root, root.join("store"), support::settings());
    inputs.pinned_pages = false;
    App::open(inputs, None, LIBRARY, "synthetic tail jumps").unwrap()
}

/// The internal function of the module that ends in a jump to an import.
fn inside(root: &atlas_testkit::temp::TempDir) -> u64 {
    let raw = std::fs::read(root.join(format!(
        "store/ps4/firmware/11.00/system/common/lib/{LIBRARY}.sprx"
    )))
    .unwrap();
    let image = atlas_image::image::Image::read(raw).unwrap();
    let export = |name: &str| image.export_address(&atlas_shared::nid(name)).unwrap();
    let between = export("sceTailOwn") + 1..export("sceTailCaller");
    let found = image.unexported_starts().find(|a| between.contains(a));
    found.expect("the internal function")
}

#[test]
fn a_label_of_a_function_that_jumps_to_an_import_is_checked_and_saved() {
    // Far from its imports decomp always read the function: the control of the small image.
    for large in [false, true] {
        let root = project(large);
        let mut app = open(&root);
        let at = inside(&root);
        let function = FunctionId::base(LIBRARY, format!("fn_{at:x}"));
        let label = Edit::Label {
            function: function.clone(),
            address: at,
            name: "ask_import".into(),
            source: source(&app, &function),
            prototype: None,
            description: Some("Asks the import for the next value.".into()),
        };
        let mut edits = reasons(&app, &function, false);
        edits.push(label);
        let edits = of_the_resulting_c(&app, &function, edits);
        let batch = SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/model".into(),
            batch: Edit::Batch { edits },
        };
        let file = root.join(format!("annotations/ps4/11.00/{LIBRARY}.yaml"));
        let revision = app.revision();
        let preview = app
            .preview_submit_function(batch.clone())
            .unwrap_or_else(|e| panic!("large {large}: {e:?}"));
        let shown = format!("{preview:?}");
        assert!(shown.contains("ask_import"), "large {large}: {shown}");
        assert_eq!(app.revision(), revision, "a dry run changes nothing");
        assert!(!file.exists(), "a dry run writes nothing");
        app.submit_function(batch)
            .unwrap_or_else(|e| panic!("large {large}: {e:?}"));
        run(
            &mut app,
            Edit::Save {
                confirmed: Vec::new(),
            },
        );
        let saved = std::fs::read_to_string(&file).unwrap();
        assert!(saved.contains("ask_import"), "large {large}: {saved}");
        // Read again from the file, under its name.
        let app = open(&root);
        let c = app.function_c(app.revision(), &function).unwrap();
        let text: String = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .map(|t| t.text.as_str())
            .collect();
        assert!(
            text.contains("ask_import(") && text.contains("0x7001009"),
            "large {large}: {text}"
        );
    }
}
