//! A function's measured image belongs to one firmware, including names source validation.
use std::path::Path;

use atlas_api::{
    Atlas, Command, Edit, FunctionId, Source, StepState, SubmitFunction, SubmitRefusal,
};
use atlas_app::{api::App, commands, reading, NamesPath, Session};

mod support;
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
    function: &'static str,
}

impl Fixture {
    fn new() -> Self {
        Self::for_function(FUNCTION)
    }

    fn for_function(function: &'static str) -> Self {
        Self::with_older_base(function, "fnNoArgs")
    }

    /// `older` is what the older firmware's base image exports.
    fn with_older_base(function: &'static str, older: &str) -> Self {
        let root = TempDir::new().unwrap();
        let flags = [
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_VERSIONS",
        ];
        let mut exports = vec![function];
        let sdk = function == "sceTinySdkGate";
        if sdk {
            exports.push("sceKernelGetCompiledSdkVersion");
        }
        let old_base =
            atlas_testkit::sce::build_copy_as(&root.join("old-base"), &flags, &[older], LIBRARY)
                .unwrap();
        let old_alternate = atlas_testkit::sce::build_copy_as(
            &root.join("old-alternate"),
            &flags,
            &exports,
            LIBRARY,
        )
        .unwrap();
        let new_base = atlas_testkit::sce::build_copy_as(
            &root.join("new-base"),
            &[flags[0], flags[1], flags[2], "-DTINY_VERSIONS_NEWER"],
            &exports,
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
        let mut older = measure("10.00", &old_base);
        let newer = measure("11.00", &new_base);
        if sdk {
            // Ingesting a base records alternate exports but does not measure their runs.
            // Supply the alternate's own measured SDK arms in the complete library document.
            let alternate = atlas_measure::ingest::ingest(
                &root.join(format!("store/ps4/firmware/10.00/{ALTERNATE}")),
                &atlas_measure::ingest::Options {
                    library: LIBRARY.into(),
                    firmware: Some("10.00".into()),
                    ..Default::default()
                },
            )
            .unwrap();
            let nid = atlas_shared::nid(function);
            older["functions"][&nid] = alternate["functions"][&nid].clone();
            older["functions"][&nid]["only_in"] = json!(ALTERNATE);
        }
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
        Self {
            root,
            older,
            newer,
            function,
        }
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
            &atlas_shared::nid(self.function),
            &Default::default(),
        )
        .unwrap();
        let line = lines.iter().find(|line| line.address.is_some()).unwrap();
        json!({"kind": "model-reading", "model": "synthetic/firmware-reader", "image": image,
            "at": format!("{:#x}", line.address.unwrap()), "insn": reading::instruction(line), "for": ["doc", "returns"]})
    }

    fn names(&self, firmware: &[&str], source: Value) -> Value {
        json!({"schema": atlas_choices::names::SCHEMA, "library": LIBRARY,
            "functions": [{"function": self.function, "when": {"firmware": firmware},
                "doc": "A synthetic firmware reading.", "returns": "uint32_t", "sources": [source]}]})
    }

    fn write_names(&self, names: &Value) -> std::path::PathBuf {
        let path = self.root.join(format!("names/{LIBRARY}.yaml"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            atlas_choices::names::write(names.as_object().unwrap(), ""),
        )
        .unwrap();
        path
    }

    fn gate(&self, names: &Value, firmware: &str) -> bool {
        self.write_names(names);
        let mut inputs = atlas_app::launch::Inputs::new(
            &self.root,
            self.root.join("store"),
            support::settings(),
        );
        inputs.pinned_pages = false;
        inputs.firmware = Some(firmware.into());
        let mut app = App::open(inputs, None, LIBRARY, "firmware source agreement").unwrap();
        let function = if firmware == "10.00" {
            FunctionId::in_image(LIBRARY, atlas_shared::nid(self.function), ALTERNATE)
        } else {
            FunctionId::base(LIBRARY, atlas_shared::nid(self.function))
        };
        let source: Source = serde_json::from_value(
            self.source(firmware, if firmware == "10.00" { ALTERNATE } else { BASE }),
        )
        .unwrap();
        let mut keys: Vec<_> = app
            .reading(app.revision(), &function)
            .unwrap()
            .items
            .into_iter()
            .filter(|item| !item.settled())
            .map(|item| item.key)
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
                        && s.kind != "ready"
                })
                .map(|s| atlas_api::words::step_key(&s)),
        );
        assert!(
            !keys.is_empty(),
            "the fixture must exercise a nonempty submission"
        );
        let result = app.submit_function(SubmitFunction {
            against: app.revision(),
            function: function.clone(),
            model: "synthetic/firmware-reader".into(),
            batch: Edit::Batch {
                edits: keys
                    .into_iter()
                    .map(|item| Edit::ReadingOpen {
                        function: function.clone(),
                        item,
                        reason: Some("A synthetic follow-up reading".into()),
                        source: source.clone(),
                    })
                    .collect(),
            },
        });
        if result.is_ok() {
            app.command(Command {
                against: app.revision(),
                edit: Edit::Save { confirmed: vec![] },
            })
            .unwrap();
            true
        } else if let Err(SubmitRefusal::Items { items }) = result {
            assert!(
                items.iter().any(|issue| issue.source.is_some()),
                "{items:?}"
            );
            false
        } else {
            panic!("expected a structured source verdict: {result:?}");
        }
    }

    fn save_and_check(&self, names: &Value, accepted: bool) {
        let names_path = self.write_names(names);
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
fn scoped_layout_readings_use_bound_keys_at_each_firmware_with_foreign_image_controls() {
    let f = Fixture::for_function("sceTinyPassesField");
    let key = format!("{LIBRARY}:{}:arg0", atlas_shared::nid(f.function));
    for (firmware, image, other_firmware, other_image) in [
        ("10.00", ALTERNATE, "11.00", BASE),
        ("11.00", BASE, "10.00", ALTERNATE),
    ] {
        for valid in [true, false] {
            let mut source = if valid {
                f.source(firmware, image)
            } else {
                f.source(other_firmware, other_image)
            };
            source["for"] = json!(["structure"]);
            let names = json!({"schema":atlas_choices::names::SCHEMA, "library":LIBRARY, "structures":[{"id":"str_19586a163d908499d7e70a75558885a680584c185b60dd7aadd1be3774561407",
                "structure":"SyntheticScopedLayout", "measured":[key], "opaque":true,
                "when":{"firmware":[firmware]}, "sources":[source]
            }]});
            // Exercise source ownership independently of the schema's refusal of redundant
            // layout variants: these binaries measure equal layouts in different images.
            for measurements in [[&f.older, &f.newer], [&f.newer, &f.older]] {
                let (faults, pending) = reading::faults(
                    names.as_object().unwrap(),
                    &measurements,
                    Some(&f.root.join("store")),
                );
                assert!(pending.is_empty(), "{pending:?}");
                assert_eq!(
                    faults
                        .iter()
                        .any(|fault| fault.code == "reading-image-mismatch"),
                    !valid,
                    "{faults:?}"
                );
                if valid {
                    assert!(faults.is_empty(), "{faults:?}");
                }
            }
        }
    }
}

#[test]
fn standalone_layout_writes_and_forms_use_selected_firmware_with_declared_firmware_control() {
    use atlas_api::{CheckAsk, FormFor, Part};
    let f = Fixture::for_function("sceTinyPassesField");
    let key = format!("{LIBRARY}:{}:arg0", atlas_shared::nid(f.function));
    assert_eq!(f.older["structures"][&key]["only_in"], ALTERNATE);
    assert!(f.newer["structures"][&key].is_object());
    assert!(f.newer["structures"][&key].get("only_in").is_none());
    for (firmware, image, other_firmware, other_image) in [
        ("10.00", ALTERNATE, "11.00", BASE),
        ("11.00", BASE, "10.00", ALTERNATE),
    ] {
        let mut inputs =
            atlas_app::launch::Inputs::new(&f.root, f.root.join("store"), support::settings());
        inputs.pinned_pages = false;
        inputs.firmware = Some(firmware.into());
        let mut app = App::open(inputs, None, LIBRARY, "selected firmware layout").unwrap();
        let own: Source = serde_json::from_value(f.source(firmware, image)).unwrap();
        let foreign: Source =
            serde_json::from_value(f.source(other_firmware, other_image)).unwrap();
        let layout = app.layout(app.revision(), &key).unwrap();
        assert_eq!(
            layout.image.trim_end_matches(".sprx"),
            image.trim_end_matches(".sprx")
        );
        assert_eq!(
            layout.of.unwrap().function.image.as_deref(),
            (firmware == "10.00").then_some(ALTERNATE)
        );
        // Warm both caches before making a command; all later operations retain this view.
        app.layout_proposals(app.revision(), &key, Some(0)).unwrap();
        app.layout_steps(app.revision(), &key).unwrap();
        for of in [
            FormFor::Structure {
                layout: key.clone(),
            },
            FormFor::Field {
                layout: key.clone(),
                index: 0,
                part: Part::Name,
            },
            FormFor::Field {
                layout: key.clone(),
                index: 0,
                part: Part::Type,
            },
        ] {
            app.source_form(app.revision(), &of).unwrap();
            for (source, valid) in [(&own, true), (&foreign, false)] {
                let checked = app
                    .check_source(
                        app.revision(),
                        &CheckAsk {
                            of: of.clone(),
                            pick: source.pick(),
                            also: vec![],
                        },
                    )
                    .unwrap();
                assert_eq!(checked.refused.is_none(), valid, "{firmware}: {checked:?}");
            }
        }
        for field in [None, Some(Part::Name), Some(Part::Type)] {
            let edit = |source| match field {
                None => Edit::Structure {
                    layout: key.clone(),
                    name: "SyntheticSelectedLayout".into(),
                    source,
                },
                Some(part) => Edit::Field {
                    layout: key.clone(),
                    index: 0,
                    part,
                    text: if part == Part::Name {
                        "selected_field"
                    } else {
                        "uint32_t"
                    }
                    .into(),
                    source,
                },
            };
            let at = app.revision();
            assert!(app
                .command(Command {
                    against: at,
                    edit: edit(foreign.clone())
                })
                .is_err());
            assert_eq!(app.revision(), at);
            app.command(Command {
                against: at,
                edit: edit(own.clone()),
            })
            .unwrap();
        }
        let layout = app.layout(app.revision(), &key).unwrap();
        assert_eq!(layout.name.as_deref(), Some("SyntheticSelectedLayout"));
        assert_eq!(layout.fields[0].name, "selected_field");
        assert_eq!(layout.fields[0].ty, "uint32_t");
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

#[test]
fn unscoped_base_evidence_is_refused_at_submit_with_firmware_scoped_control() {
    let f = Fixture::new();
    let mut names = f.names(&["11.00"], f.source("11.00", BASE));
    f.save_and_check(&names, true);
    assert!(f.gate(&names, "11.00"));
    // Control: extending this exact base reading to 10.00 contradicts its alternate owner.
    names["functions"][0]
        .as_object_mut()
        .unwrap()
        .remove("when");
    f.save_and_check(&names, false);
    assert!(!f.gate(&names, "11.00"));
}

#[test]
fn split_sdk_variants_replace_the_default_with_uncovered_arm_control() {
    let f = Fixture::for_function("sceTinySdkGate");
    let nid = atlas_shared::nid(f.function);
    let arms = atlas_generate::versions::arms(&f.older["functions"][&nid]);
    assert_eq!(arms.len(), 2, "the synthetic SDK gate must be measured");
    let mut names = f.names(&["11.00"], f.source("11.00", BASE));
    names["functions"][0]
        .as_object_mut()
        .unwrap()
        .remove("when");
    for arm in arms {
        let mut variant = f.names(&["10.00"], f.source("10.00", ALTERNATE))["functions"][0].clone();
        variant["when"]["sdk"] = atlas_generate::versions::arm_json(arm);
        names["functions"].as_array_mut().unwrap().push(variant);
    }
    f.save_and_check(&names, true);
    assert!(f.gate(&names, "11.00"));
    // Either missing variant leaves its SDK arm to the default's contradictory base reading.
    for removed in [1, 2] {
        let mut uncovered = names.clone();
        uncovered["functions"]
            .as_array_mut()
            .unwrap()
            .remove(removed);
        f.save_and_check(&uncovered, false);
        assert!(!f.gate(&uncovered, "11.00"));
    }
}

#[test]
fn gate_save_and_check_agree_for_each_entry_scope_and_source_with_mutation_controls() {
    let f = Fixture::new();
    // A small exhaustive property: each source paired with each measured firmware scope.
    // For every entry, all three paths must agree; the foreign image is the rejecting control.
    for scope in [vec!["10.00"], vec!["11.00"], vec!["10.00", "11.00"], vec![]] {
        for (source_firmware, image) in [("10.00", ALTERNATE), ("11.00", BASE)] {
            let mut names = f.names(&scope, f.source(source_firmware, image));
            if scope.is_empty() {
                names["functions"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("when");
            }
            let expected = scope.len() == 1 && scope[0] == source_firmware;
            f.save_and_check(&names, expected);
            let selected = if scope == ["10.00"] { "10.00" } else { "11.00" };
            assert_eq!(
                f.gate(&names, selected),
                expected,
                "scope={scope:?}, image={image}"
            );
        }
    }
}

/// The steps a saved reason is looked for in are those of the function's own firmware and image:
/// the export takes three arguments in the older one, its image given or not, and four in the
/// declared one. Control: the last argument each has keeps its reason, and the same key is an
/// orphan of the older one alone.
#[test]
fn a_step_s_reason_is_judged_by_the_form_of_the_function_s_firmware_and_image() {
    let f = Fixture::new();
    let both = Fixture::with_older_base(FUNCTION, FUNCTION);
    let nid = atlas_shared::nid(f.function);
    let open = |f: &Fixture, firmware: &str| {
        let mut inputs =
            atlas_app::launch::Inputs::new(&f.root, f.root.join("store"), support::settings());
        inputs.pinned_pages = false;
        inputs.firmware = Some(firmware.into());
        App::open(inputs, None, LIBRARY, "steps of a firmware").unwrap()
    };
    let alone = FunctionId::in_image(LIBRARY, &nid, ALTERNATE);
    let base = FunctionId::base(LIBRARY, &nid);
    for (f, firmware, image, function, arity) in [
        (&f, "10.00", ALTERNATE, &alone, 3),
        (&both, "10.00", BASE, &base, 3),
        (&f, "11.00", BASE, &base, 4),
    ] {
        let mut app = open(f, firmware);
        let steps = app.steps(app.revision(), function).unwrap().steps;
        let keys: Vec<_> = steps.iter().map(atlas_api::words::step_key).collect();
        assert!(
            keys.contains(&format!("step:param:{}", arity - 1)),
            "{keys:?}"
        );
        assert!(!keys.contains(&format!("step:param:{arity}")), "{keys:?}");
        let first = steps.iter().find(|s| s.takes_reason()).unwrap();
        let reason = Edit::ReadingOpen {
            function: function.clone(),
            item: atlas_api::words::step_key(first),
            reason: Some("A synthetic follow-up reading".into()),
            source: serde_json::from_value(f.source(firmware, image)).unwrap(),
        };
        for edit in [reason, Edit::Save { confirmed: vec![] }] {
            let against = app.revision();
            app.command(Command { against, edit }).unwrap();
        }
        let saved = atlas_app::commands::reading_fingerprints::files(&f.root, None);
        let [file] = &saved[..] else {
            panic!("one annotations file: {saved:?}")
        };
        let good = std::fs::read_to_string(&file.0).unwrap();
        for index in [2, 3] {
            let key = format!("step:param:{index}");
            let mut doc = atlas_choices::annotations::read(&good).unwrap();
            doc["reading_open"][0]["item"] = json!(key);
            std::fs::write(&file.0, atlas_choices::annotations::write(&doc, "")).unwrap();
            let app = open(f, firmware);
            let read = app.reading(app.revision(), function).unwrap();
            let item = read.items.iter().find(|i| i.key == key);
            let orphan = item.and_then(|i| i.stale.as_ref()).map(|s| s.status);
            let expected = (index >= arity).then_some(atlas_api::ReadingOpenStatus::Orphan);
            assert_eq!(orphan, expected, "{firmware}: {key}");
        }
        std::fs::remove_file(&file.0).unwrap();
    }
}
