//! Shared synthetic images for the gate and cache controls.
use super::*;

pub(super) struct Fixture {
    pub(super) root: TempDir,
    pub(super) owner: Value,
    pub(super) caller: Value,
}

impl Fixture {
    pub(super) fn new() -> Self {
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

    pub(super) fn write_measurement(&self, measured: &Value, platform: &str) {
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

    pub(super) fn app(&self) -> App {
        let mut inputs = atlas_app::launch::Inputs::new(
            &self.root,
            self.root.join("store"),
            support::settings(),
        );
        inputs.pinned_pages = false;
        App::open(inputs, None, tiny::TINY, "synthetic thunk callers").unwrap()
    }

    pub(super) fn persisted_faults(&self, names: &Value) -> Vec<atlas_choices::names::Fault> {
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
