//! A function's measured image belongs to one firmware, including names source validation.
use std::path::Path;

use atlas_app::{commands, reading, NamesPath, Session};
use atlas_testkit::temp::TempDir;
use serde_json::{json, Value};

const LIBRARY: &str = "libSyntheticFirmware";
const FUNCTION: &str = "sceTinyGrows";
const BASE: &str = "libSyntheticFirmware.sprx";
const ALTERNATE: &str = "libSyntheticFirmware_sys.sprx";

struct Fixture {
    root: TempDir,
    older: Value,
    newer: Value,
}

impl Fixture {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let flags = [
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_VERSIONS",
        ];
        let old_base = atlas_testkit::sce::build_copy_as(
            &root.join("old-base"),
            &flags,
            &["fnNoArgs"],
            LIBRARY,
        )
        .unwrap();
        let old_alternate = atlas_testkit::sce::build_copy_as(
            &root.join("old-alternate"),
            &flags,
            &[FUNCTION],
            LIBRARY,
        )
        .unwrap();
        let new_base = atlas_testkit::sce::build_copy_as(
            &root.join("new-base"),
            &[flags[0], flags[1], flags[2], "-DTINY_VERSIONS_NEWER"],
            &[FUNCTION],
            LIBRARY,
        )
        .unwrap();
        let measure = |firmware: &str, base: &Path| {
            let modules = root.join(format!("store/ps4/firmware/{firmware}"));
            std::fs::create_dir_all(&modules).unwrap();
            std::fs::copy(base, modules.join(BASE)).unwrap();
            // Deliberately identical alternate bytes at both firmware paths.
            std::fs::copy(&old_alternate, modules.join(ALTERNATE)).unwrap();
            atlas_measure::ingest::ingest(
                &modules.join(BASE),
                &atlas_measure::ingest::Options {
                    library: LIBRARY.into(),
                    firmware: Some(firmware.into()),
                    system_images: vec![modules.join(ALTERNATE)],
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let older = measure("10.00", &old_base);
        let newer = measure("11.00", &new_base);
        for (dir, doc) in [
            ("measured/ps4", &newer),
            ("measured/ps4/firmware/10.00", &older),
        ] {
            atlas_format::layout::write(
                &root.join(dir).join(LIBRARY),
                doc,
                atlas_format::layout::Family::Library,
                &atlas_format::layout::unmeasured,
                None,
            )
            .unwrap();
        }
        Self { root, older, newer }
    }

    fn source(&self, firmware: &str, image: &str) -> Value {
        let bytes = std::fs::read(
            self.root
                .join(format!("store/ps4/firmware/{firmware}/{image}")),
        )
        .unwrap();
        let image_bytes = atlas_image::sce::unwrap_self(bytes).unwrap();
        let parsed = atlas_image::image::Image::read(image_bytes).unwrap();
        let lines = atlas_decomp::listing::list_export(
            &parsed,
            &atlas_shared::nid(FUNCTION),
            &Default::default(),
        )
        .unwrap();
        let line = lines.iter().find(|line| line.address.is_some()).unwrap();
        json!({"kind": "model-reading", "model": "synthetic/firmware-reader", "image": image,
            "at": format!("{:#x}", line.address.unwrap()), "insn": reading::instruction(line), "for": ["doc", "returns"]})
    }

    fn names(&self, firmware: &[&str], source: Value) -> Value {
        json!({"schema": atlas_choices::names::SCHEMA, "library": LIBRARY,
            "functions": [{"function": FUNCTION, "when": {"firmware": firmware},
                "doc": "A synthetic firmware reading.", "returns": "uint32_t", "sources": [source]}]})
    }

    fn save_and_check(&self, names: &Value, accepted: bool) {
        let names_path = self.root.join(format!("names/{LIBRARY}.yaml"));
        std::fs::create_dir_all(names_path.parent().unwrap()).unwrap();
        std::fs::write(
            &names_path,
            atlas_choices::names::write(names.as_object().unwrap(), ""),
        )
        .unwrap();
        let mut session = Session::open(
            NamesPath::new(names_path.clone()).unwrap(),
            &self.root.join(format!("measured/ps4/{LIBRARY}")),
        )
        .unwrap()
        .with_images(self.root.join("store"), None);
        let saved = session.resave();
        assert_eq!(
            saved.iter().all(|(_, result)| result.is_ok()),
            accepted,
            "{saved:?}"
        );
        if !accepted {
            assert!(
                format!("{saved:?}").contains("reading-image-mismatch"),
                "{saved:?}"
            );
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = commands::check::check(
            &commands::check::Check {
                positional: vec![
                    names_path.display().to_string(),
                    self.root
                        .join(format!("measured/ps4/{LIBRARY}"))
                        .display()
                        .to_string(),
                ],
                older: vec![self
                    .root
                    .join(format!("measured/ps4/firmware/10.00/{LIBRARY}"))
                    .display()
                    .to_string()],
                store: Some(self.root.join("store")),
                no_corpora: true,
                no_hardware: true,
                ..Default::default()
            },
            &atlas_app::settings::Settings::located().unwrap(),
            &mut commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        );
        assert_eq!(status == 0, accepted, "{text}");
        assert!(!text.contains("reading-not-verified"), "{text}");
        if !accepted {
            assert!(text.contains("reading-image-mismatch"), "{text}");
        }
    }
}

#[test]
fn scoped_readings_save_and_check_in_each_firmwares_image_with_foreign_image_control() {
    let f = Fixture::new();
    let old = f.source("10.00", ALTERNATE);
    let new = f.source("11.00", BASE);
    f.save_and_check(&f.names(&["10.00"], old.clone()), true);
    f.save_and_check(&f.names(&["11.00"], new.clone()), true);
    let mut both = f.names(&["10.00"], old.clone());
    both["functions"]
        .as_array_mut()
        .unwrap()
        .push(f.names(&["11.00"], new.clone())["functions"][0].clone());
    f.save_and_check(&both, true);
    // The usual unscoped declared entry is replaced by the 10.00 variant there.
    both["functions"][1].as_object_mut().unwrap().remove("when");
    f.save_and_check(&both, true);
    // Control: citing the 11.00 base image for the 10.00 variant contradicts its owner.
    f.save_and_check(&f.names(&["10.00"], new), false);
    // A single entry covering both firmwares must satisfy both, whichever document is first.
    let names = f.names(&["10.00", "11.00"], old);
    for measurements in [[&f.older, &f.newer], [&f.newer, &f.older]] {
        let (faults, pending) = reading::faults(
            names.as_object().unwrap(),
            &measurements,
            Some(&f.root.join("store")),
        );
        assert!(pending.is_empty(), "{pending:?}");
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert_eq!(faults[0].code, "reading-image-mismatch");
    }
}

#[test]
fn a_multi_firmware_reading_verifies_every_binary_with_missing_firmware_control() {
    let f = Fixture::new();
    // The alternate is unchanged at both firmwares. Retain its own measured record at 11.00
    // to model a function exported only by that image at both versions.
    let mut newer = f.newer.clone();
    let nid = atlas_shared::nid(FUNCTION);
    newer["functions"][&nid] = f.older["functions"][&nid].clone();
    let names = f.names(&["10.00", "11.00"], f.source("10.00", ALTERNATE));
    for measurements in [[&f.older, &newer], [&newer, &f.older]] {
        let (faults, pending) = reading::faults(
            names.as_object().unwrap(),
            &measurements,
            Some(&f.root.join("store")),
        );
        assert!(
            faults.is_empty() && pending.is_empty(),
            "{faults:?} {pending:?}"
        );
    }
    // Controls: either firmware losing its binary is reported, even if the other verifies.
    for firmware in ["10.00", "11.00"] {
        let path = f
            .root
            .join(format!("store/ps4/firmware/{firmware}/{ALTERNATE}"));
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        for measurements in [[&f.older, &newer], [&newer, &f.older]] {
            let (faults, pending) = reading::faults(
                names.as_object().unwrap(),
                &measurements,
                Some(&f.root.join("store")),
            );
            assert!(faults.is_empty(), "{faults:?}");
            assert_eq!(pending.len(), 1, "{pending:?}");
            assert_eq!(pending[0].code, "reading-not-verified");
        }
        std::fs::write(path, bytes).unwrap();
    }
}

#[test]
fn a_reading_without_measurements_stays_unverified_with_absent_source_control() {
    let mut names = json!({"functions": [{"function": "sceSyntheticUnknown", "sources": [{
        "kind": "model-reading", "model": "synthetic/firmware-reader", "image": "synthetic.sprx",
        "at": "0x10", "insn": "ret", "for": ["doc"]
    }]}]});
    let (faults, pending) = reading::faults(names.as_object().unwrap(), &[], None);
    assert!(faults.is_empty());
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].code, "reading-not-verified");
    names["functions"][0]
        .as_object_mut()
        .unwrap()
        .remove("sources");
    let (faults, pending) = reading::faults(names.as_object().unwrap(), &[], None);
    assert!(faults.is_empty() && pending.is_empty());
}
