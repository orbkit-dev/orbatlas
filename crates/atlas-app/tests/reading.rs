// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Evidence addresses and quoted instructions over the testkit's own module. Every refusal
//! has the same reading with its broken part repaired as its control.

use atlas_app::{
    code::Code,
    reading,
    workbench::{Target, Workbench},
    NamesPath, Session,
};
use atlas_decomp::listing;
use atlas_image::image::Image;
use atlas_shared::nid;
use serde_json::{json, Value};

struct Fixture {
    root: std::path::PathBuf,
    measured: Value,
    image: Image,
    _temp: atlas_testkit::temp::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self::on("ps4")
    }

    fn on(platform: &str) -> Self {
        Self::with_flags(platform, &[])
    }

    fn with_flags(platform: &str, extra: &[&str]) -> Self {
        Self::exporting(platform, extra, &[])
    }

    fn exporting(platform: &str, extra: &[&str], also: &[&str]) -> Self {
        let temp = atlas_testkit::temp::TempDir::new().unwrap();
        let root = temp.path().to_path_buf();
        let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
        let flags: Vec<_> = flags.iter().copied().chain(extra.iter().copied()).collect();
        let path = if platform == "ps5" {
            atlas_testkit::sce::build_ps5_exporting(&root.join("build"), &flags, also)
        } else {
            atlas_testkit::sce::build_exporting(&root.join("build"), &flags, also)
        }
        .unwrap();
        let raw = std::fs::read(path).unwrap();
        let image = Image::read(raw.clone()).unwrap();
        let functions: serde_json::Map<String, Value> = image
            .exports()
            .iter()
            .flat_map(|(at, nids)| {
                nids.iter()
                    .map(move |nid| (nid.clone(), json!({"address": format!("{at:#x}")})))
            })
            .collect();
        let measured = json!({"schema": "orbatlas/1", "library": "libSceTiny", "image": {"name": "libSceTiny.sprx", "source_path": "/libSceTiny.sprx", "platform": platform, "firmware": "test", "sha256": atlas_shared::sha256(&raw)}, "functions": functions});
        let store = root.join(format!("{platform}/firmware/test"));
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join("libSceTiny.sprx"), raw).unwrap();
        Self {
            root,
            measured,
            image,
            _temp: temp,
        }
    }

    fn workbench(&self) -> Workbench {
        let path = NamesPath::new(self.root.join("names/libSceTiny.yaml")).unwrap();
        let names = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny", "functions": (["sceTinyTakesPath", "fnNoArgs", "sceTinySdkViaCallee", "sceTinySdkGatedCallee", "sceKernelGetCompiledSdkVersion", "sceTinyConditionalTail", "sceTinyDirectTail", "sceTinyDirectAddress", "sceTinyDirectOperand", "sceTinyDirectOver", "sceTinySdkIndirect"].into_iter().filter(|name| self.measured["functions"].get(nid(name)).is_some()).map(|name| json!({"function": name})).collect::<Vec<_>>())});
        let text = atlas_choices::names::write(names.as_object().unwrap(), "");
        let session = Session::from_parts(path, self.measured.clone(), Some(&text))
            .unwrap()
            .with_annotations(&self.root.join("annotations"))
            .unwrap();
        Workbench::new(session).with_code(Code::open(&self.root, &self.measured))
    }

    fn lines(&self, name: &str) -> Vec<listing::Line> {
        listing::list_export(&self.image, &nid(name), &Default::default()).unwrap()
    }

    fn source(&self, name: &str, model: bool) -> Value {
        let lines = self.lines(name);
        let line = lines.iter().find(|l| l.address.is_some()).unwrap();
        let mut source = json!({"kind": "reading", "image": "libSceTiny.sprx", "at": format!("{:#x}", line.address.unwrap())});
        if model {
            source["kind"] = json!("model-reading");
            source["model"] = json!("example/model");
            source["insn"] = json!(reading::instruction(line));
        }
        source
    }

    /// A model's reading of the instruction at `at`, quoted as a listing of it alone prints it.
    fn model_at(&self, at: u64) -> Value {
        let segment = self.image.module().segment_at(at).unwrap();
        let end = segment.vaddr + segment.memsz;
        let lines =
            listing::list_range_prefix(&self.image, at, end, &Default::default(), 1).unwrap();
        let line = lines.iter().find(|l| l.address == Some(at)).unwrap();
        json!({"kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
            "at": format!("{at:#x}"), "insn": reading::instruction(line)})
    }

    fn check(&self, function: &str, source: &Value, accepted: bool, field: &str) {
        let mut wb = self.workbench();
        let checked = wb
            .check_source(&nid(function), "doc", &[], source.as_object().unwrap())
            .unwrap();
        assert_eq!(checked.refused.is_none(), accepted, "{source}: {checked:?}");
        if !accepted {
            assert_eq!(checked.refused.unwrap().field.as_deref(), Some(field));
        }
        let address = self.image.export_address(&nid(function)).unwrap();
        let local = Target::LocalSource {
            function: address,
            storage: atlas_choices::annotations::Storage::Stack { offset: -8 },
            part: atlas_app::Part::Name,
        };
        let checked = wb.check_annotation_source(
            &atlas_app::workbench::Shown::Export(nid("fnNoArgs")),
            &local,
            source.as_object().unwrap(),
        );
        assert_eq!(checked.refused.is_none(), accepted, "local: {checked:?}");
        let before = wb.session.names().clone();
        let result = wb.sourced(
            &nid(function),
            Target::Doc { param: None },
            "A synthetic description.",
            source.as_object().unwrap(),
            &[],
        );
        assert_eq!(result.is_ok(), accepted, "{source}: {result:?}");
        if !accepted {
            assert_eq!(wb.session.names(), &before);
        }
        let mut source = source.clone();
        source["for"] = json!(["doc", "returns"]);
        let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny", "functions": [{"function": function, "doc": "A synthetic description.", "returns": "int32_t", "sources": [source]}]});
        let (faults, pending) = reading::faults(
            doc.as_object().unwrap(),
            &[&self.measured],
            Some(&self.root),
        );
        assert!(pending.is_empty(), "{pending:?}");
        assert_eq!(faults.is_empty(), accepted, "{faults:?}");
        let names = self.root.join("check.yaml");
        let measured = self.root.join("measured.json");
        std::fs::write(
            &names,
            atlas_choices::names::write(doc.as_object().unwrap(), ""),
        )
        .unwrap();
        std::fs::write(&measured, self.measured.to_string()).unwrap();
        let check = atlas_app::commands::check::Check {
            positional: vec![names.display().to_string(), measured.display().to_string()],
            no_corpora: true,
            no_hardware: true,
            store: Some(self.root.clone()),
            ..Default::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = atlas_app::commands::check::check(
            &check,
            &atlas_app::settings::Settings::located().unwrap(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        assert_eq!(
            status == 0,
            accepted,
            "{}\n{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        );
    }
}

#[test]
fn fixtures_in_one_process_have_fresh_directories_and_remove_only_their_own_files() {
    let first = Fixture::new();
    let first_path = first.root.clone();
    let stale = first.root.join("annotations/from-an-earlier-fixture");
    std::fs::create_dir_all(stale.parent().unwrap()).unwrap();
    std::fs::write(&stale, "synthetic stale annotation").unwrap();
    let second = Fixture::new();
    let second_path = second.root.clone();
    assert_ne!(first_path, second_path);
    assert!(!second.root.join("annotations").exists());
    // Control: the first fixture still holds the planted file; creating another never clears it.
    assert!(stale.exists());
    // Exercise the formerly order-dependent refusal with another fixture alive in this process.
    save_quote_with_refused_names(true);
    drop(first);
    assert!(!first_path.exists());
    assert!(second_path.exists());
    drop(second);
    assert!(!second_path.exists());
}

#[test]
fn person_and_model_readings_require_instruction_starts() {
    let f = Fixture::new();
    for model in [false, true] {
        let good = f.source("sceTinyTakesPath", model);
        f.check("sceTinyTakesPath", &good, true, "");
        let lines = f.lines("sceTinyTakesPath");
        let addresses: Vec<_> = lines.iter().filter_map(|l| l.address).collect();
        let pair = addresses.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
        let mut broken = good.clone();
        broken["at"] = json!(format!("{:#x}", pair[0] + 1));
        f.check("sceTinyTakesPath", &broken, false, "at");
        // Control: repair that address and its quote using the listing's instruction.
        broken["at"] = json!(format!("{:#x}", pair[0]));
        if model {
            broken["insn"] = json!(reading::instruction(
                lines.iter().find(|l| l.address == Some(pair[0])).unwrap()
            ));
        }
        f.check("sceTinyTakesPath", &broken, true, "");
        broken["at"] = json!("0xffffffffffffffff");
        f.check("sceTinyTakesPath", &broken, false, "at");
        f.check("sceTinyTakesPath", &good, true, "");
    }
}

/// atl-107.78: a reading that quotes a callee by its NID holds once the listing knows the name. The
/// controls: the NID of another name, and the name of another function.
#[test]
fn a_symbol_quoted_by_its_nid_holds_where_the_listing_prints_its_name() {
    let f = Fixture::new();
    let (function, callee) = ("sceTinySdkViaCallee", "sceTinySdkGatedCallee");
    let good = f.source(function, true);
    // This listing is made with no names, as before a list named the callee.
    let texts = f.lines(function).into_iter().map(|l| {
        let text = reading::normalize_instruction(&reading::instruction(&l));
        (l.address, text)
    });
    let (at, insn) = texts
        .clone()
        .find(|(_, text)| text.split(' ').any(|word| word == nid(callee)))
        .unwrap_or_else(|| panic!("no call by a NID: {:?}", texts.collect::<Vec<_>>()));
    let quoted = |symbol: &str| {
        let mut source = good.clone();
        source["at"] = json!(format!("{:#x}", at.unwrap()));
        source["insn"] = json!(insn.replace(&nid(callee), symbol));
        source
    };
    // The project's listing prints the name.
    let named = quoted(callee);
    let checked = f
        .workbench()
        .check_source(&nid(function), "doc", &[], named.as_object().unwrap())
        .unwrap();
    assert!(checked.refused.is_none(), "{checked:?}");
    f.check(function, &quoted(&nid(callee)), true, "");
    f.check(function, &quoted(&nid("sceTinyOther")), false, "insn");
    f.check(function, &quoted("sceTinyOther"), false, "insn");
}

/// atl-107.85: the other forms a NID is printed in, an operand's brackets and the two NIDs of one
/// address, hold too once the listing knows the name. The control is another NID in its place.
#[test]
fn a_nid_in_brackets_or_beside_another_holds_where_the_listing_prints_a_name() {
    let (function, callee) = ("sceTinySdkIndirect", "sceTinySdkGatedCallee");
    let one = Fixture::exporting("ps4", &["-DTINY_SDK_REACH"], &[function]);
    // Its address exported under a second NID.
    let second = "sceTinySecondName";
    let alias = format!("-Wl,--defsym={second}={callee}");
    let two = Fixture::exporting("ps4", &["-DTINY_SDK_REACH", &alias], &[function, second]);
    for (f, pair) in [(one, false), (two, true)] {
        // This listing is made with no names, as before a list named the callee.
        let line = f
            .lines(function)
            .into_iter()
            .find(|l| reading::instruction(l).contains(&nid(callee)))
            .unwrap();
        let insn = reading::instruction(&line);
        assert!(insn.contains('['), "{insn}");
        assert_eq!(insn.contains('/'), pair, "{insn}");
        let mut source = f.source(function, true);
        source["at"] = json!(format!("{:#x}", line.address.unwrap()));
        source["insn"] = json!(insn);
        f.check(function, &source, true, "");
        source["insn"] = json!(insn.replace(&nid(callee), &nid("sceTinyOther")));
        let checked = f
            .workbench()
            .check_source(&nid(function), "doc", &[], source.as_object().unwrap())
            .unwrap();
        let why = checked.refused.expect("another NID").message;
        // The listing does print a name there.
        assert!(
            why.contains("the listing prints") && !why.contains(&nid(callee)),
            "{why}"
        );
    }
}

#[test]
fn overflowing_addresses_are_refused_by_direct_edits_and_file_check() {
    let f = Fixture::new();
    for model in [false, true] {
        let good = f.source("sceTinyTakesPath", model);
        for at in ["0x10000000000000000", "0xffffffffffffffffffffffffffffffff"] {
            let mut broken = good.clone();
            broken["at"] = json!(at);
            if model {
                broken["insn"] = json!("invented instruction");
            }
            f.check("sceTinyTakesPath", &broken, false, "at");
            f.check("sceTinyTakesPath", &good, true, "");
        }
    }
}

#[test]
fn save_and_take_verify_hand_edited_sources_and_leave_refused_changes_unwritten() {
    let f = Fixture::new();
    let function = "sceTinyTakesPath";
    let good = f.source(function, true);
    let lines = f.lines(function);
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let interior = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap()[0] + 1;
    let mut interior_source = good.clone();
    interior_source["at"] = json!(format!("{interior:#x}"));
    let mut invented = good.clone();
    invented["insn"] = json!("invented instruction");
    for (source, code) in [
        (interior_source, "address-not-instruction"),
        (f.source("fnNoArgs", true), "reading-outside-function"),
        (invented, "reading-instruction-mismatch"),
    ] {
        // A hand-edited file and its repaired control, through both save and take.
        for (mut source, accepted) in [(source, false), (good.clone(), true)] {
            source["for"] = json!(["doc", "returns"]);
            let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny",
                "functions": [{"function": function, "returns": "int32_t", "doc": "Synthetic words.", "sources": [source]}]});
            let path = f.root.join("names/libSceTiny.yaml");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
            std::fs::write(&path, &text).unwrap();
            let mut session = Session::from_parts(
                NamesPath::new(&path).unwrap(),
                f.measured.clone(),
                Some(&text),
            )
            .unwrap()
            .with_images(f.root.clone(), None);
            session
                .set_note(&nid(function), "Make the loaded file dirty.")
                .unwrap();
            let saved = session.save();
            assert_eq!(saved.is_ok(), accepted, "{saved:?}");
            if !accepted {
                let why = saved.unwrap_err().0;
                assert!(why.contains(code), "{why}");
                assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
                assert!(session.any_dirty());
            }
            let mut session = f.workbench().session.with_images(f.root.clone(), None);
            let mut offer = atlas_app::take::offer(
                &nid(function),
                "ps5",
                doc.as_object().unwrap(),
                &f.measured,
                None,
                &[],
            )
            .unwrap();
            assert!(offer.entry["sources"].as_array().unwrap().is_empty());
            let mut probe = Session::from_parts(
                NamesPath::new(&path).unwrap(),
                f.measured.clone(),
                Some(&text),
            )
            .unwrap()
            .with_images(f.root.clone(), None);
            probe.take_entry(&nid(function), &offer).unwrap();
            assert!(!probe.choice_reading(&nid(function)).is_empty());
            // Control: bypass cross-platform sanitization deliberately. The ordinary gate
            // must still refuse an invalid retained source, and accept its local repair.
            offer
                .entry
                .insert("sources".into(), doc["functions"][0]["sources"].clone());
            let before = session.names().clone();
            let taken = session.take_entry(&nid(function), &offer);
            assert_eq!(taken.is_ok(), accepted, "{taken:?}");
            if !accepted {
                assert!(taken.unwrap_err().0.contains(code));
                assert_eq!(session.names(), &before);
            }
        }
    }
}

#[test]
fn annotation_save_verifies_sources_before_writing() {
    let f = Fixture::new();
    let name = "sceTinyErrnoWrapper";
    let target = f
        .lines(name)
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some(address),
            _ => None,
        })
        .unwrap();
    let (end, _) = f.image.unexported(target).unwrap();
    let lines = listing::list_range(&f.image, target, end, &Default::default()).unwrap();
    let line = lines.iter().find(|line| line.address.is_some()).unwrap();
    let mut good = f.source(name, true);
    good["at"] = json!(format!("{:#x}", line.address.unwrap()));
    good["insn"] = json!(reading::instruction(line));
    good["for"] = json!(["doc"]);
    let mut invented = good.clone();
    invented["insn"] = json!("invented instruction");
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let mut interior = good.clone();
    interior["at"] = json!(format!(
        "{:#x}",
        starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap()[0] + 1
    ));
    let mut unrelated = f.source("fnNoArgs", true);
    unrelated["for"] = json!(["doc"]);
    for bad in [invented, interior, unrelated] {
        for (source, accepted) in [(bad, false), (good.clone(), true)] {
            let mut session = f.workbench().session.with_images(f.root.clone(), None);
            let path = session.annotations_path(&f.measured).unwrap();
            let before = std::fs::read(&path).ok();
            session
                .set_description(target, "A synthetic worker.", Some(source))
                .unwrap();
            let result = session.save_all_overwriting(&[]);
            assert_eq!(result.len(), 1, "{result:?}");
            assert_eq!(result[0].1.is_ok(), accepted, "{result:?}");
            if !accepted {
                assert_eq!(std::fs::read(path).ok(), before);
                assert!(session.any_dirty());
            }
        }
    }
}

#[test]
fn reading_open_file_sources_keep_instruction_scope_and_data_rules() {
    let f = Fixture::new();
    let name = "sceTinyTakesPath";
    let function = f.image.export_address(&nid(name)).unwrap();
    let lines = f.lines(name);
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    let good = f.source(name, true);
    let mut invented = good.clone();
    invented["insn"] = json!("invented instruction");
    let mut interior = good.clone();
    interior["at"] = json!(format!("{:#x}", pair[0] + 1));
    let unrelated = f.source("fnNoArgs", true);
    let data = f
        .image
        .module()
        .segments
        .iter()
        .find(|s| !s.executable && s.memsz > 0)
        .unwrap()
        .vaddr;
    let mut bytes = good.clone();
    bytes["at"] = json!(format!("{data:#x}"));
    let measured = f.root.join("measured.json");
    std::fs::write(&measured, f.measured.to_string()).unwrap();
    let path = f.root.join("reading-open.yaml");
    for item in ["local:stack:-8".to_string(), format!("global:{data:#x}")] {
        let data_fault = (!item.starts_with("global:")).then_some("address-not-instruction");
        for (broken, code) in [
            (invented.clone(), Some("reading-instruction-mismatch")),
            (interior.clone(), Some("address-not-instruction")),
            (unrelated.clone(), Some("reading-outside-function")),
            (bytes.clone(), data_fault),
        ] {
            // Repair only the citation: each control retains the same reason and owner.
            for (mut source, expected) in [(broken, code), (good.clone(), None)] {
                source["for"] = json!(["reason"]);
                let mut doc = atlas_choices::annotations::empty(
                    "libSceTiny",
                    "/libSceTiny.sprx",
                    f.measured["image"]["sha256"].as_str().unwrap(),
                );
                doc.insert(
                    "reading_open".into(),
                    json!([{
                        "function": format!("{function:#x}"), "item": item,
                        "reason": "Needs a synthetic caller", "sources": [source],
                    }]),
                );
                let (faults, pending) = reading::faults(&doc, &[&f.measured], Some(&f.root));
                assert!(pending.is_empty(), "{pending:?}");
                assert_eq!(faults.len(), usize::from(expected.is_some()), "{faults:?}");
                if let Some(code) = expected {
                    assert_eq!(faults[0].code, code, "{faults:?}");
                    assert_eq!(faults[0].at, "reading_open[0].sources[0]");
                }
                std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
                let check = atlas_app::commands::check::Check {
                    positional: vec![path.display().to_string(), measured.display().to_string()],
                    no_corpora: true,
                    no_hardware: true,
                    store: Some(f.root.clone()),
                    ..Default::default()
                };
                let (mut out, mut err) = (Vec::new(), Vec::new());
                let status = atlas_app::commands::check::check(
                    &check,
                    &atlas_app::settings::Settings::located().unwrap(),
                    &mut atlas_app::commands::Io {
                        out: &mut out,
                        err: &mut err,
                    },
                );
                assert_eq!(
                    status == 0,
                    expected.is_none(),
                    "{}\n{}",
                    String::from_utf8_lossy(&out),
                    String::from_utf8_lossy(&err)
                );
                if let Some(code) = expected {
                    assert!(String::from_utf8_lossy(&err).contains(code));
                }
            }
        }
    }
}

#[test]
fn take_checks_accompanying_structure_evidence_by_name_and_rolls_back() {
    let mut f = Fixture::new();
    let function = "sceTinyTakesPath";
    let function_nid = nid(function);
    let key = format!("libSceTiny:{function_nid}:arg0");
    f.measured["structures"] = json!({key.clone(): {
        "from": {"function_nid": function_nid, "arg": 0},
        "write_extent": {"bytes": 4, "method": "synthetic", "assumes": "synthetic", "task": "ATL-107.7"},
        "accesses": [{"offset": 0, "width": 4, "access": "write", "zero": false, "evidence": "synthetic", "at": f.source(function, false)["at"]}]
    }});
    let starts: Vec<_> = f.lines(function).iter().filter_map(|l| l.address).collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    for field in [false, true] {
        for (address, accepted) in [(pair[0] + 1, false), (pair[0], true)] {
            let mut source = f.source(function, false);
            source["at"] = json!(format!("{address:#x}"));
            let mut structure_source = f.source(function, false);
            let mut field_source = structure_source.clone();
            if field {
                field_source = source;
            } else {
                structure_source = source;
            }
            structure_source["for"] = json!(["structure"]);
            field_source["for"] = json!(["name", "type"]);
            let structure = json!({"id":"str_fb3116a96c447b51b6c06e436b4272a008a49722df0083a497ba5b68cbabdb72", "structure": "Shape", "measured": key, "sources": [structure_source],
                "fields": [{"offset": 0, "name": "word", "type": "uint32_t", "sources": [field_source]}]});
            let mut function_source = f.source(function, false);
            function_source["for"] = json!(["doc", "returns"]);
            let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny",
                "functions": [{"function": function, "returns": "int32_t", "doc": "Synthetic words.", "sources": [function_source]}],
                "structures": [structure]});
            let (faults, pending) =
                reading::faults(doc.as_object().unwrap(), &[&f.measured], Some(&f.root));
            assert!(pending.is_empty(), "{pending:?}");
            assert_eq!(faults.is_empty(), accepted, "{faults:?}");
            let mut baseline = doc.as_object().unwrap().clone();
            baseline.remove("structures");
            let text = atlas_choices::names::write(&baseline, "");
            let path = f.root.join("names/libSceTiny.yaml");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
            let mut session = Session::from_parts(
                NamesPath::new(&path).unwrap(),
                f.measured.clone(),
                Some(&text),
            )
            .unwrap()
            .with_images(f.root.clone(), None);
            // A pre-existing edit must survive a refused take along with the revision.
            session.set_note(&function_nid, "Keep this edit.").unwrap();
            let before = session.render();
            let revision = session.revision();
            let mut offer = atlas_app::take::offer(
                &function_nid,
                "ps5",
                doc.as_object().unwrap(),
                &f.measured,
                None,
                &[],
            )
            .unwrap();
            assert_eq!(offer.structures.len(), 1);
            assert!(offer.structures[0]["sources"]
                .as_array()
                .unwrap()
                .is_empty());
            assert!(offer.structures[0]["fields"][0]["sources"]
                .as_array()
                .unwrap()
                .is_empty());
            let mut probe = Session::from_parts(
                NamesPath::new(&path).unwrap(),
                f.measured.clone(),
                Some(&text),
            )
            .unwrap()
            .with_images(f.root.clone(), None);
            probe.take_entry(&nid(function), &offer).unwrap();
            assert!(!probe.choice_reading(&nid(function)).is_empty());
            // Control: deliberately keep the original citations to exercise the gate's
            // check and rollback for both a structure's name and its field evidence.
            offer
                .entry
                .insert("sources".into(), doc["functions"][0]["sources"].clone());
            offer.structures[0].insert("sources".into(), doc["structures"][0]["sources"].clone());
            offer.structures[0]["fields"][0]["sources"] =
                doc["structures"][0]["fields"][0]["sources"].clone();
            let taken = session.take_entry(&function_nid, &offer);
            assert_eq!(taken.is_ok(), accepted, "{taken:?}");
            if accepted {
                assert!(session.check_faults().unwrap().is_empty());
                session.save().unwrap();
                assert!(session.render().contains("Shape"));
            } else {
                assert!(taken.unwrap_err().0.contains("address-not-instruction"));
                assert!(
                    faults.iter().all(|f| f.at.starts_with("structures.Shape.")),
                    "{faults:?}"
                );
                assert_eq!(session.render(), before);
                assert_eq!(session.revision(), revision);
                assert!(session.any_dirty());
            }
        }
    }
}

#[test]
fn models_may_read_the_function_and_direct_callees_but_not_unrelated_or_transitive_ones() {
    let f = Fixture::new();
    for name in ["sceTinySdkViaCallee", "sceTinySdkGatedCallee"] {
        f.check("sceTinySdkViaCallee", &f.source(name, true), true, "");
    }
    for name in ["sceTinyTakesPath", "sceKernelGetCompiledSdkVersion"] {
        f.check("sceTinySdkViaCallee", &f.source(name, true), false, "at");
        // Same address and instruction, now describing the function containing it.
        f.check(name, &f.source(name, true), true, "");
        f.check("sceTinySdkViaCallee", &f.source(name, false), true, "");
    }
}

/// ATL-107.66: a conditional jump to another function's start makes it a direct callee, as an
/// unconditional one does. Outside stay the function jumped into the middle of and the one only
/// the callee calls; without the jump the callee is outside too.
#[test]
fn a_conditional_jump_to_a_functions_start_makes_it_a_direct_callee() {
    use listing::Jump;
    let own = "sceTinyConditionalTail";
    for platform in ["ps4", "ps5"] {
        let mut f = Fixture::exporting(platform, &["-DTINY_CONDITIONAL_TAIL"], &[own]);
        let jumps = |lines: &[listing::Line]| -> Vec<(u64, Jump)> {
            lines
                .iter()
                .filter_map(|l| Some((l.address?, l.jump.clone()?)))
                .collect()
        };
        let led = jumps(&f.lines(own));
        let [(_, Jump::Local(_)), (
            site,
            Jump::Function {
                address: callee,
                end,
                ..
            },
        ), (_, Jump::Address(middle)), (_, Jump::Export { address: back, .. })] = led[..]
        else {
            panic!("inside, a start, a middle, its own start: {led:?}")
        };
        assert_eq!(Some(back), f.image.export_address(&nid(own)));
        let called = listing::list_range(&f.image, callee, end, &Default::default()).unwrap();
        let [(
            _,
            Jump::Function {
                address: second, ..
            },
        )] = jumps(&called)[..]
        else {
            panic!("the callee calls one function: {called:?}")
        };
        f.check(own, &f.model_at(callee), true, "");
        for outside in [middle, second] {
            f.check(own, &f.model_at(outside), false, "at");
        }

        // Control: the same module with that jump taken away.
        let path = f
            .root
            .join(format!("{platform}/firmware/test/libSceTiny.sprx"));
        let mut raw = std::fs::read(&path).unwrap();
        let segment = f.image.module().segment_at(site).unwrap();
        let code = segment.data[(site - segment.vaddr) as usize..][..6].to_vec();
        let size = if code[0] == 0x0f { 6 } else { 2 };
        let window = &segment.data[(site - segment.vaddr) as usize - 5..][..5 + size];
        let found: Vec<_> = raw
            .windows(window.len())
            .enumerate()
            .filter(|(_, w)| *w == window)
            .map(|(i, _)| i + 5)
            .collect();
        let [offset] = found[..] else {
            panic!("the jump's bytes appear once: {found:?}")
        };
        raw[offset..offset + size].fill(0x90);
        std::fs::write(&path, &raw).unwrap();
        f.measured["image"]["sha256"] = json!(atlas_shared::sha256(&raw));
        f.image = Image::read(raw).unwrap();
        f.check(own, &f.model_at(callee), false, "at");
        f.check(own, &f.model_at(site), true, "");
    }
}

/// ATL-107.63: which site makes a function a direct callee. The accepted one is a jump that is the
/// function's last instruction. Each refused function has a site of the image's scan inside its
/// listing that names the same callee, and is no call of its own: an address taken, a constant the
/// scan reads as a call, and a call of the function after it, which the listing reads on over.
#[test]
fn a_last_tail_jump_makes_a_direct_callee_and_three_sites_that_are_no_call_of_its_own_do_not() {
    use atlas_image::callsites::{self, Class};
    let owns = [
        "sceTinyDirectTail",
        "sceTinyDirectAddress",
        "sceTinyDirectOperand",
        "sceTinyDirectOver",
    ];
    for platform in ["ps4", "ps5"] {
        let f = Fixture::exporting(platform, &["-DTINY_DIRECT_CALLS"], &owns);
        let raw = std::fs::read(
            f.root
                .join(format!("{platform}/firmware/test/libSceTiny.sprx")),
        )
        .unwrap();
        let start = |name: &str| f.image.export_address(&nid(name)).unwrap();
        let tail = f.lines("sceTinyDirectTail");
        let Some(listing::Jump::Function {
            address: callee, ..
        }) = tail.last().unwrap().jump
        else {
            panic!("the last instruction jumps to a function: {tail:?}")
        };
        let parsed = callsites::Image::parse(&raw).unwrap();
        let (_, sites) = parsed.sites_and_direct(&Default::default(), &[callee].into());
        let source = f.model_at(callee);
        // The function, its site's class, whether its listing has an instruction there, and
        // whether the site is its own.
        for (own, class, listed, owned, accepted) in [
            (owns[0], Class::Tail, true, true, true),
            (owns[1], Class::Ref, true, true, false),
            (owns[2], Class::Call, false, true, false),
            (owns[3], Class::Call, true, false, false),
        ] {
            let lines: Vec<_> = f.lines(own).iter().filter_map(|l| l.address).collect();
            let within = lines[0]..=*lines.last().unwrap();
            let [site] = sites
                .iter()
                .filter(|s| within.contains(&s.at))
                .collect::<Vec<_>>()[..]
            else {
                panic!("{own}: one site in its listing: {sites:?}")
            };
            assert_eq!(site.class, class, "{own}");
            assert_eq!(lines.contains(&site.at), listed, "{own}");
            assert_eq!(
                site.function.map(|f| f.0) == Some(start(own)),
                owned,
                "{own}"
            );
            f.check(own, &source, accepted, "at");
        }
    }
}

#[test]
fn exports_without_unwind_bounds_keep_model_scope_and_the_original_refusal() {
    let f = Fixture::with_flags(
        "ps4",
        &["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"],
    );
    let raw = std::fs::read(f.root.join("ps4/firmware/test/libSceTiny.sprx")).unwrap();
    assert!(atlas_image::callsites::Image::parse(&raw)
        .unwrap()
        .functions()
        .is_empty());
    let own = "sceTinySdkViaCallee";
    let unrelated = f.source("sceTinyTakesPath", true);
    let checked = f
        .workbench()
        .check_source(&nid(own), "doc", &[], unrelated.as_object().unwrap())
        .unwrap();
    let refused = checked.refused.unwrap();
    let start = f.image.export_address(&nid(own)).unwrap();
    assert_eq!(refused.field.as_deref(), Some("at"));
    assert_eq!(
        refused.message,
        format!(
            "{} is outside function {start:#x} and its direct callees",
            unrelated["at"].as_str().unwrap()
        )
    );
    // Controls retain the same export listing and quotation, changing only its subject
    // or the model restriction; direct callees still pass without unwind bounds.
    f.check("sceTinyTakesPath", &unrelated, true, "");
    f.check(own, &f.source("sceTinyTakesPath", false), true, "");
    f.check(own, &f.source("sceTinySdkGatedCallee", true), true, "");
}

#[test]
fn model_instruction_normalizes_whitespace_with_operand_and_interior_address_controls() {
    let f = Fixture::new();
    let mut source = f.source("sceTinyTakesPath", true);
    // Pick an instruction with operands, so both operand and whitespace controls matter.
    let lines = f.lines("sceTinyTakesPath");
    let line = lines
        .iter()
        .find(|l| l.address.is_some() && reading::instruction(l).contains(','))
        .unwrap();
    source["at"] = json!(format!("{:#x}", line.address.unwrap()));
    source["insn"] = json!(reading::instruction(line));
    f.check("sceTinyTakesPath", &source, true, "");
    let printed = source["insn"].as_str().unwrap().to_string();
    let raw: String = line
        .spans
        .iter()
        .take(line.note_at.unwrap_or(usize::MAX))
        .skip(1)
        .map(|s| s.text.as_str())
        .collect();
    assert_ne!(
        raw,
        reading::normalize_instruction(&printed),
        "control: listing alignment differs from single spaces"
    );
    for quote in [
        reading::normalize_instruction(&printed),
        raw,
        format!(" \t{} \n", printed.replace(' ', " \t  ")),
    ] {
        source["insn"] = json!(quote);
        f.check("sceTinyTakesPath", &source, true, "");
    }
    source["insn"] = json!(printed);
    let mut interior = source.clone();
    interior["at"] = json!(format!("{:#x}", line.address.unwrap() + 1));
    f.check("sceTinyTakesPath", &interior, false, "at");
    let registers = line.of(listing::SpanKind::Register);
    let operand = registers.first().expect("an operand register");
    assert_ne!(*operand, "r15");
    for changed in [
        printed.to_uppercase(),
        printed.replace(", ", ","),
        "nop".into(),
        printed.replacen(operand, "r15", 1),
    ] {
        assert_ne!(changed, printed);
        let mut broken = source.clone();
        broken["insn"] = json!(changed);
        f.check("sceTinyTakesPath", &broken, false, "insn");
        f.check("sceTinyTakesPath", &source, true, "");
    }
}

#[test]
fn corpus_readings_share_the_instruction_start_rule() {
    let f = Fixture::new();
    let dir = f.root.join("ps4/callers/invented-corpus");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        f.root.join("ps4/firmware/test/libSceTiny.sprx"),
        dir.join("eboot.bin"),
    )
    .unwrap();
    let good = f.source("sceTinyTakesPath", false);
    let addresses: Vec<_> = f
        .lines("sceTinyTakesPath")
        .iter()
        .filter_map(|l| l.address)
        .collect();
    let pair = addresses.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    let check = |address: u64, accepted: bool| {
        let mut source = good.clone();
        source["corpus"] = json!("invented-corpus");
        source["image"] = json!("eboot.bin");
        source["at"] = json!(format!("{address:#x}"));
        let doc = json!({"functions": [{"function": "sceTinyTakesPath", "sources": [source]}]});
        let (faults, pending) = atlas_app::commands::check::corpus_faults(
            doc.as_object().unwrap(),
            Some(&f.root),
            "ps4",
        );
        assert!(pending.is_empty(), "{pending:?}");
        assert_eq!(faults.is_empty(), accepted, "{faults:?}");
    };
    check(pair[0] + 1, false);
    check(pair[0], true);
    check(u64::MAX, false);
    check(pair[0], true);
}

#[test]
fn save_checks_corpus_readings_in_names_and_annotations() {
    let f = Fixture::new();
    let corpus = f.root.join("ps4/callers/invented-corpus");
    std::fs::create_dir_all(&corpus).unwrap();
    std::fs::copy(
        f.root.join("ps4/firmware/test/libSceTiny.sprx"),
        corpus.join("eboot.bin"),
    )
    .unwrap();
    let function = "sceTinyTakesPath";
    let starts: Vec<_> = f.lines(function).iter().filter_map(|l| l.address).collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    for annotations in [false, true] {
        for (address, accepted) in [(pair[0] + 1, false), (pair[0], true)] {
            let source = json!({"kind": "reading", "corpus": "invented-corpus",
                "image": "eboot.bin", "at": format!("{address:#x}"), "for": ["doc", "returns"]});
            let mut session = f.workbench().session.with_images(f.root.clone(), None);
            let path = if annotations {
                let target = f
                    .lines("sceTinyErrnoWrapper")
                    .iter()
                    .find_map(|line| match line.jump {
                        Some(listing::Jump::Function { address, .. }) => Some(address),
                        _ => None,
                    })
                    .unwrap();
                let mut source = source;
                source["for"] = json!(["doc"]);
                session
                    .set_description(
                        target,
                        "A description read in the synthetic corpus.",
                        Some(source),
                    )
                    .unwrap();
                session.annotations_path(&f.measured).unwrap()
            } else {
                let path = f.root.join("names/libSceTiny.yaml");
                let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny",
                    "functions": [{"function": function, "returns": "int32_t", "doc": "Synthetic words.", "sources": [source]}]});
                let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, &text).unwrap();
                session = Session::from_parts(
                    NamesPath::new(&path).unwrap(),
                    f.measured.clone(),
                    Some(&text),
                )
                .unwrap()
                .with_images(f.root.clone(), None);
                session
                    .set_note(&nid(function), "Make the names file dirty.")
                    .unwrap();
                path
            };
            let before = std::fs::read(&path).ok();
            let saved = session.save_all();
            assert_eq!(saved.len(), 1, "{saved:?}");
            assert_eq!(saved[0].1.is_ok(), accepted, "{saved:?}");
            if !accepted {
                assert!(
                    saved[0]
                        .1
                        .as_ref()
                        .unwrap_err()
                        .to_string()
                        .contains("address-not-instruction"),
                    "{saved:?}"
                );
                assert_eq!(std::fs::read(&path).ok(), before);
                assert!(session.any_dirty());
            }
        }
    }
}

#[test]
fn a_model_reading_needs_the_described_functions_address() {
    let mut f = Fixture::new();
    let name = "sceTinyTakesPath";
    let mut source = f.source(name, true);
    source["for"] = json!(["doc"]);
    let address = f.measured["functions"][nid(name)]["address"].take();
    let checked = f
        .workbench()
        .check_source(&nid(name), "doc", &[], source.as_object().unwrap())
        .unwrap();
    assert_eq!(checked.refused.unwrap().field.as_deref(), Some("at"));
    let doc = json!({"functions": [{"function": name, "sources": [source.clone()]}]});
    let (faults, pending) =
        reading::faults(doc.as_object().unwrap(), &[&f.measured], Some(&f.root));
    assert!(pending.is_empty());
    assert!(faults.iter().any(|f| f.code == "reading-outside-function"));
    // Control: keep the exact image, address and quotation, and restore the function's location.
    f.measured["functions"][nid(name)]["address"] = address;
    f.check(name, &source, true, "");
}

#[test]
fn a_models_quote_uses_the_annotations_callee_label_without_normalizing_it() {
    let f = Fixture::new();
    let name = "sceTinyErrnoWrapper";
    let lines = f.lines(name);
    let (at, target) = lines
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some((line.address.unwrap(), address)),
            _ => None,
        })
        .expect("a call to an internal function");
    let naming = listing::Naming {
        image: atlas_image::image::Naming {
            labels: [(target, "leaf".to_string())].into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let named = listing::list_export(&f.image, &nid(name), &naming).unwrap();
    let line = named.iter().find(|line| line.address == Some(at)).unwrap();
    let mut doc = atlas_choices::annotations::empty(
        "libSceTiny",
        "/libSceTiny.sprx",
        f.measured["image"]["sha256"].as_str().unwrap(),
    );
    doc.insert(
        "functions".into(),
        json!([{"address": format!("{target:#x}"), "name": "leaf"}]),
    );
    doc.insert("locals".into(), json!([{"function": format!("{:#x}", f.image.export_address(&nid(name)).unwrap()), "stack": "-0x8", "name": "slot", "sources": [{"for": ["name"], "kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx", "at": format!("{at:#x}"), "insn": reading::instruction(line)}]}]));
    let (faults, pending) = reading::faults(&doc, &[&f.measured], Some(&f.root));
    assert!(pending.is_empty(), "{pending:?}");
    assert!(faults.is_empty(), "{faults:?}");
    // Control: keep the exact quote, and take away the label the listing printed.
    doc["functions"][0]["name"] = json!("renamed");
    let (faults, pending) = reading::faults(&doc, &[&f.measured], Some(&f.root));
    assert!(pending.is_empty(), "{pending:?}");
    assert!(
        faults
            .iter()
            .any(|f| f.code == "reading-instruction-mismatch"),
        "{faults:?}"
    );
}

#[test]
fn one_save_accepts_a_model_quote_of_a_newly_named_callee() {
    let f = Fixture::new();
    let function = "sceTinyErrnoWrapper";
    let (at, target) = f
        .lines(function)
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some((line.address.unwrap(), address)),
            _ => None,
        })
        .unwrap();
    let path = f.root.join("names/libSceTiny.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let initial = atlas_choices::names::write(
        json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny"})
            .as_object()
            .unwrap(),
        "",
    );
    for accepted in [false, true] {
        std::fs::remove_file(f.root.join("annotations/ps4/test/libSceTiny.yaml")).ok();
        std::fs::write(&path, &initial).unwrap();
        let session = Session::from_parts(
            NamesPath::new(&path).unwrap(),
            f.measured.clone(),
            Some(&initial),
        )
        .unwrap()
        .with_images(f.root.clone(), None)
        .with_annotations(&f.root.join("annotations"))
        .unwrap();
        let annotation_path = session.annotations_path(&f.measured).unwrap();
        assert!(!annotation_path.exists(), "the callee has never been saved");
        let mut wb = Workbench::new(session).with_code(Code::open(&f.root, &f.measured));
        wb.session.name_function(&nid(function), function).unwrap();
        wb.session.set_label(target, "worker").unwrap();
        wb.session
            .type_label_source(target, &format!("reading libSceTiny.sprx {target:#x}"))
            .unwrap();
        wb.session.set_returns(&nid(function), "int32_t").unwrap();
        let code = Code::open(&f.root, &f.measured);
        let lines = code.lines(&wb.session, &nid(function)).unwrap();
        let quote =
            reading::instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
        assert!(quote.contains("worker"), "{quote}");
        let source = json!({"kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
            "at": format!("{at:#x}"), "insn": quote});
        wb.sourced(
            &nid(function),
            Target::Doc { param: None },
            "Calls the worker.",
            source.as_object().unwrap(),
            &["returns".into()],
        )
        .unwrap();
        if !accepted {
            // Control: keep the citation and take away the pending label it quotes.
            wb.session.set_label(target, "renamed").unwrap();
            wb.session
                .type_label_source(target, &format!("reading libSceTiny.sprx {target:#x}"))
                .unwrap();
        }
        let saved = wb.session.save_all();
        assert_eq!(saved.len(), 2, "{saved:?}");
        let names_result = &saved.iter().find(|(file, _)| file == &path).unwrap().1;
        assert_eq!(names_result.is_ok(), accepted, "{saved:?}");
        if accepted {
            assert!(saved.iter().all(|(_, result)| result.is_ok()), "{saved:?}");
            assert!(!wb.session.any_dirty());
            let saved_names = std::fs::read_to_string(&path).unwrap();
            assert!(saved_names.contains(&quote));
            let saved_annotations = std::fs::read_to_string(annotation_path).unwrap();
            assert!(saved_annotations.contains("worker"));
        } else {
            assert!(
                names_result
                    .as_ref()
                    .unwrap_err()
                    .to_string()
                    .contains("reading-instruction-mismatch"),
                "{saved:?}"
            );
            assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
            assert!(wb.session.any_dirty());
        }
    }
}

/// Each refusal is paired with repairing only the annotation save: the quote is unchanged.
fn save_quote_with_refused_annotation(concurrent: bool, dependent: bool) {
    let f = Fixture::new();
    let function = "sceTinyErrnoWrapper";
    let (mut at, target) = f
        .lines(function)
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some((line.address.unwrap(), address)),
            _ => None,
        })
        .unwrap();
    if !dependent {
        at = f
            .lines(function)
            .iter()
            .filter_map(|line| line.address)
            .find(|other| *other != at)
            .unwrap();
    }
    let path = f.root.join("names/libSceTiny.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let initial = atlas_choices::names::write(
        json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny"})
            .as_object()
            .unwrap(),
        "",
    );
    std::fs::write(&path, &initial).unwrap();
    let session = Session::from_parts(
        NamesPath::new(&path).unwrap(),
        f.measured.clone(),
        Some(&initial),
    )
    .unwrap()
    .with_images(f.root.clone(), None)
    .with_annotations(&f.root.join("annotations"))
    .unwrap();
    let annotation_path = session.annotations_path(&f.measured).unwrap();
    let mut wb = Workbench::new(session).with_code(Code::open(&f.root, &f.measured));
    wb.session.name_function(&nid(function), function).unwrap();
    wb.session.set_label(target, "worker").unwrap();
    let source_label = |wb: &mut Workbench| {
        wb.session
            .type_label_source(target, &format!("reading libSceTiny.sprx {target:#x}"))
            .unwrap();
    };
    if concurrent {
        source_label(&mut wb);
    }
    wb.session.set_returns(&nid(function), "int32_t").unwrap();
    let code = Code::open(&f.root, &f.measured);
    let lines = code.lines(&wb.session, &nid(function)).unwrap();
    let quote = reading::instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
    assert_eq!(quote.contains("worker"), dependent, "{quote}");
    let source = json!({"kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
        "at": format!("{at:#x}"), "insn": quote});
    wb.sourced(
        &nid(function),
        Target::Doc { param: None },
        "Calls the worker.",
        source.as_object().unwrap(),
        &["returns".into()],
    )
    .unwrap();
    let planted = concurrent.then(|| {
        let doc = atlas_choices::annotations::empty(
            "libSceTiny",
            "/libSceTiny.sprx",
            f.measured["image"]["sha256"].as_str().unwrap(),
        );
        let text = atlas_choices::annotations::write(&doc, "# concurrent edit\n");
        std::fs::create_dir_all(annotation_path.parent().unwrap()).unwrap();
        std::fs::write(&annotation_path, &text).unwrap();
        text
    });
    let saved = wb.session.save_all();
    assert_eq!(saved.len(), 2, "{saved:?}");
    let result = |file: &std::path::Path| &saved.iter().find(|(p, _)| p == file).unwrap().1;
    let annotation_refusal = result(&annotation_path).as_ref().unwrap_err();
    if concurrent {
        assert!(
            matches!(
                annotation_refusal,
                atlas_app::SaveRefusal::ChangedOnDisk { .. }
            ),
            "{saved:?}"
        );
    } else {
        assert!(
            annotation_refusal.to_string().contains("missing-source"),
            "{saved:?}"
        );
    }
    if dependent {
        assert!(
            result(&path)
                .as_ref()
                .unwrap_err()
                .to_string()
                .contains("reading-instruction-mismatch"),
            "names must not persist a quote of a refused label: {saved:?}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    } else {
        assert!(
            result(&path).is_ok(),
            "unrelated names still save: {saved:?}"
        );
        assert!(std::fs::read_to_string(&path).unwrap().contains(&quote));
    }
    assert_eq!(std::fs::read_to_string(&annotation_path).ok(), planted);
    assert!(wb.session.any_dirty(), "refused edits remain pending");

    // Passing control: repair the missing source or confirm the disk change, keeping the quote.
    source_label(&mut wb);
    let confirmed = if concurrent {
        vec![annotation_path.clone()]
    } else {
        Vec::new()
    };
    let saved = wb.session.save_all_overwriting(&confirmed);
    assert!(saved.iter().all(|(_, result)| result.is_ok()), "{saved:?}");
    assert!(!wb.session.any_dirty());
    assert!(std::fs::read_to_string(&path).unwrap().contains(&quote));
    assert!(std::fs::read_to_string(&annotation_path)
        .unwrap()
        .contains("worker"));
    let text = std::fs::read_to_string(&path).unwrap();
    let reopened = Session::from_parts(
        NamesPath::new(&path).unwrap(),
        f.measured.clone(),
        Some(&text),
    )
    .unwrap()
    .with_images(f.root.clone(), None)
    .with_annotations(&f.root.join("annotations"))
    .unwrap();
    assert!(
        reopened.check_faults().unwrap().is_empty(),
        "the saved quote still holds after reopening"
    );
}

#[test]
fn save_withholds_names_when_a_quoted_annotation_has_no_source() {
    save_quote_with_refused_annotation(false, true);
}

#[test]
fn save_withholds_names_when_a_quoted_annotation_changed_on_disk() {
    save_quote_with_refused_annotation(true, true);
}

#[test]
fn save_keeps_unrelated_names_when_an_annotation_has_no_source() {
    save_quote_with_refused_annotation(false, false);
}

#[test]
fn save_keeps_unrelated_names_when_an_annotation_changed_on_disk() {
    save_quote_with_refused_annotation(true, false);
}

/// The mirror of `save_quote_with_refused_annotation`: a local quotes a new export name.
/// Repairing only the names refusal must let the unchanged quotation save.
fn save_quote_with_refused_names(dependent: bool) {
    let f = Fixture::new();
    let function = "sceTinySdkViaCallee";
    let callee = "sceTinySdkGatedCallee";
    let callee_at = f.image.export_address(&nid(callee)).unwrap();
    let call = f.lines(function).into_iter().find(|line| {
        matches!(line.jump, Some(listing::Jump::Export { address, .. }) if address == callee_at)
    }).unwrap();
    let at = if dependent {
        call.address.unwrap()
    } else {
        f.lines(function)
            .iter()
            .filter_map(|line| line.address)
            .find(|at| Some(*at) != call.address)
            .unwrap()
    };
    let path = f.root.join("names/libSceTiny.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let initial = atlas_choices::names::write(
        json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny"})
            .as_object()
            .unwrap(),
        "",
    );
    std::fs::write(&path, &initial).unwrap();
    let session = Session::from_parts(
        NamesPath::new(&path).unwrap(),
        f.measured.clone(),
        Some(&initial),
    )
    .unwrap()
    .with_images(f.root.clone(), None)
    .with_annotations(&f.root.join("annotations"))
    .unwrap();
    let annotation_path = session.annotations_path(&f.measured).unwrap();
    let mut wb = Workbench::new(session).with_code(Code::open(&f.root, &f.measured));
    wb.session.name_function(&nid(callee), callee).unwrap();
    wb.sourced(
        &nid(callee),
        Target::Returns,
        "int32_t",
        f.source(callee, false).as_object().unwrap(),
        &[],
    )
    .unwrap();
    let lines = Code::open(&f.root, &f.measured)
        .lines(&wb.session, &nid(function))
        .unwrap();
    let quote = reading::instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
    assert_eq!(quote.contains(callee), dependent, "{quote}");
    let address = f.image.export_address(&nid(function)).unwrap();
    let storage = atlas_choices::annotations::Storage::Stack { offset: -8 };
    wb.session
        .set_local(address, storage, atlas_app::Part::Name, "result")
        .unwrap();
    let source = json!({"kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
        "at": format!("{at:#x}"), "insn": quote});
    wb.annotation_sourced(
        &atlas_app::workbench::Shown::Export(nid(function)),
        Target::LocalSource {
            function: address,
            storage,
            part: atlas_app::Part::Name,
        },
        source.as_object().unwrap(),
    )
    .unwrap();
    let faults = wb.session.check_faults().unwrap();
    assert!(
        faults.is_empty(),
        "the pending names must pass before the disk edit: {faults:?}"
    );
    let planted = format!("# concurrent edit\n{initial}");
    std::fs::write(&path, &planted).unwrap();
    let saved = wb.session.save_all();
    assert_eq!(saved.len(), 2, "{saved:?}");
    let result = |file: &std::path::Path| &saved.iter().find(|(p, _)| p == file).unwrap().1;
    assert!(
        matches!(
            result(&path),
            Err(atlas_app::SaveRefusal::ChangedOnDisk { .. })
        ),
        "{saved:?}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), planted);
    if dependent {
        assert!(
            result(&annotation_path)
                .as_ref()
                .unwrap_err()
                .to_string()
                .contains("reading-instruction-mismatch"),
            "{saved:?}"
        );
        assert!(
            !annotation_path.exists(),
            "a refused quote must stay unwritten"
        );
    } else {
        assert!(
            result(&annotation_path).is_ok(),
            "unrelated annotations still save: {saved:?}"
        );
        assert!(std::fs::read_to_string(&annotation_path)
            .unwrap()
            .contains(&quote));
    }
    assert!(wb.session.any_dirty(), "refused edits remain pending");

    // Passing control: confirm the names file, keeping the local and its quotation unchanged.
    let saved = wb.session.save_all_overwriting(std::slice::from_ref(&path));
    assert!(saved.iter().all(|(_, result)| result.is_ok()), "{saved:?}");
    assert!(!wb.session.any_dirty());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(callee));
    assert!(std::fs::read_to_string(&annotation_path)
        .unwrap()
        .contains(&quote));
    let mut reopened = Session::from_parts(
        NamesPath::new(&path).unwrap(),
        f.measured.clone(),
        Some(&text),
    )
    .unwrap()
    .with_images(f.root.clone(), None)
    .with_annotations(&f.root.join("annotations"))
    .unwrap();
    // Force annotation validation after reopening without changing the saved source.
    let another = atlas_choices::annotations::Storage::Stack { offset: -16 };
    reopened
        .set_local(address, another, atlas_app::Part::Name, "reopened_result")
        .unwrap();
    reopened
        .type_local_source(
            address,
            another,
            atlas_app::Part::Name,
            &format!("reading libSceTiny.sprx {address:#x}"),
        )
        .unwrap();
    let saved = reopened.save_all();
    assert!(saved.iter().all(|(_, result)| result.is_ok()), "{saved:?}");
}

#[test]
fn save_withholds_annotations_when_a_quoted_names_file_changed_on_disk() {
    save_quote_with_refused_names(true);
}

#[test]
fn save_keeps_unrelated_annotations_when_a_names_file_changed_on_disk() {
    save_quote_with_refused_names(false);
}

/// A clean file supplies a saved export name or internal label, but is edited externally
/// before its dependent quote is saved. Restoring only that disk file repairs the refusal.
fn save_quote_with_clean_dependency(names: bool) {
    let f = Fixture::new();
    let (function, callee) = if names {
        ("sceTinySdkViaCallee", "sceTinySdkGatedCallee")
    } else {
        ("sceTinyErrnoWrapper", "worker")
    };
    let (at, target) = f
        .lines(function)
        .iter()
        .find_map(|line| match &line.jump {
            Some(listing::Jump::Export { address, .. })
                if names && Some(*address) == f.image.export_address(&nid(callee)) =>
            {
                Some((line.address.unwrap(), *address))
            }
            Some(listing::Jump::Function { address, .. }) if !names => {
                Some((line.address.unwrap(), *address))
            }
            _ => None,
        })
        .unwrap();
    let path = f.root.join("names/libSceTiny.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let empty_names = atlas_choices::names::write(
        json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny"})
            .as_object()
            .unwrap(),
        "",
    );
    std::fs::write(&path, &empty_names).unwrap();
    let open = || {
        Session::from_parts(
            NamesPath::new(&path).unwrap(),
            f.measured.clone(),
            Some(&std::fs::read_to_string(&path).unwrap()),
        )
        .unwrap()
        .with_images(f.root.clone(), None)
        .with_annotations(&f.root.join("annotations"))
        .unwrap()
    };
    let mut session = open();
    let annotation_path = session.annotations_path(&f.measured).unwrap();
    if names {
        session.name_function(&nid(callee), callee).unwrap();
        session.set_returns(&nid(callee), "int32_t").unwrap();
        let mut source = f.source(callee, false);
        source["for"] = json!(["returns"]);
        session
            .set_source(&nid(callee), atlas_app::Sourced::Function, source)
            .unwrap();
    } else {
        session.set_label(target, callee).unwrap();
        session
            .type_label_source(target, &format!("reading libSceTiny.sprx {target:#x}"))
            .unwrap();
    }
    let saved = session.save_all();
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(saved[0].1.is_ok(), "{saved:?}");
    assert!(!session.any_dirty());
    let dependency = if names { &path } else { &annotation_path };
    let original = std::fs::read_to_string(dependency).unwrap();
    let empty_annotations = atlas_choices::annotations::write(
        &atlas_choices::annotations::empty(
            "libSceTiny",
            "/libSceTiny.sprx",
            f.measured["image"]["sha256"].as_str().unwrap(),
        ),
        "",
    );
    let removed = if names {
        &empty_names
    } else {
        &empty_annotations
    };

    // Both removing the naming entry and deleting the whole file must drop its cached naming.
    for delete in [false, true] {
        std::fs::write(dependency, &original).unwrap();
        if names {
            std::fs::remove_file(&annotation_path).ok();
        } else {
            std::fs::write(&path, &empty_names).unwrap();
        }
        let session = open();
        assert!(!session.any_dirty());
        let mut wb = Workbench::new(session).with_code(Code::open(&f.root, &f.measured));
        let lines = Code::open(&f.root, &f.measured)
            .lines(&wb.session, &nid(function))
            .unwrap();
        let quote =
            reading::instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
        assert!(quote.contains(callee), "{quote}");
        let source = json!({"kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
            "at": format!("{at:#x}"), "insn": quote});
        if names {
            let address = f.image.export_address(&nid(function)).unwrap();
            let storage = atlas_choices::annotations::Storage::Stack { offset: -8 };
            wb.session
                .set_local(address, storage, atlas_app::Part::Name, "result")
                .unwrap();
            wb.annotation_sourced(
                &atlas_app::workbench::Shown::Export(nid(function)),
                Target::LocalSource {
                    function: address,
                    storage,
                    part: atlas_app::Part::Name,
                },
                source.as_object().unwrap(),
            )
            .unwrap();
        } else {
            wb.session.name_function(&nid(function), function).unwrap();
            wb.session.set_returns(&nid(function), "int32_t").unwrap();
            wb.sourced(
                &nid(function),
                Target::Doc { param: None },
                "Calls the worker.",
                source.as_object().unwrap(),
                &["returns".into()],
            )
            .unwrap();
        }
        let candidate = if names { &annotation_path } else { &path };
        let before = std::fs::read(candidate).ok();
        if delete {
            std::fs::remove_file(dependency).unwrap();
        } else {
            std::fs::write(dependency, removed).unwrap();
        }
        let saved = wb.session.save_all();
        assert_eq!(saved.len(), 1, "the dependency is clean: {saved:?}");
        assert_eq!(&saved[0].0, candidate);
        assert!(
            saved[0]
                .1
                .as_ref()
                .unwrap_err()
                .to_string()
                .contains("reading-instruction-mismatch"),
            "{saved:?}"
        );
        assert_eq!(std::fs::read(candidate).ok(), before);
        assert_eq!(
            std::fs::read_to_string(dependency).ok(),
            (!delete).then(|| removed.clone()),
            "save must leave the external change alone"
        );
        assert!(
            wb.session.any_dirty(),
            "the quote remains available to repair"
        );

        // Passing control: repair only disk, leaving the quote and session's cached data alone.
        std::fs::write(dependency, &original).unwrap();
        let saved = wb.session.save_all();
        assert_eq!(saved.len(), 1, "{saved:?}");
        assert!(saved[0].1.is_ok(), "{saved:?}");
        assert!(!wb.session.any_dirty());
        assert!(std::fs::read_to_string(candidate).unwrap().contains(&quote));
        assert_eq!(std::fs::read_to_string(dependency).unwrap(), original);
        let mut reopened = open();
        assert!(reopened.check_faults().unwrap().is_empty());
        // Force annotation validation after reopening without changing the saved source.
        let address = f.image.export_address(&nid(function)).unwrap();
        let storage = atlas_choices::annotations::Storage::Stack { offset: -16 };
        reopened
            .set_local(address, storage, atlas_app::Part::Name, "reopened_result")
            .unwrap();
        reopened
            .type_local_source(
                address,
                storage,
                atlas_app::Part::Name,
                &format!("reading libSceTiny.sprx {address:#x}"),
            )
            .unwrap();
        let saved = reopened.save_all();
        assert!(saved.iter().all(|(_, result)| result.is_ok()), "{saved:?}");
    }
}

#[test]
fn save_withholds_annotations_when_a_clean_names_file_loses_the_quoted_name() {
    save_quote_with_clean_dependency(true);
}

#[test]
fn save_withholds_names_when_a_clean_annotation_file_loses_the_quoted_label() {
    save_quote_with_clean_dependency(false);
}

#[test]
fn save_refusals_cascade_from_annotations_through_names_to_another_annotation() {
    let f = Fixture::new();
    let measured_dir = f.root.join("measured/ps4");
    let raw = std::fs::read(f.root.join("ps4/firmware/test/libSceTiny.sprx")).unwrap();
    let mut newer = f.measured.clone();
    newer["image"]["firmware"] = json!("11.00");
    let mut older = newer.clone();
    older["image"]["firmware"] = json!("9.00");
    // Distinct synthetic images with the same code: a trailing byte changes the image identity.
    let mut old_raw = raw.clone();
    old_raw.push(0);
    older["image"]["sha256"] = json!(atlas_shared::sha256(&old_raw));
    for (doc, dir, bytes) in [
        (&newer, measured_dir.clone(), &raw),
        (&older, measured_dir.join("firmware/9.00"), &old_raw),
    ] {
        atlas_format::layout::write(
            &dir.join("libSceTiny"),
            doc,
            atlas_format::layout::Family::Library,
            &atlas_format::layout::unmeasured,
            None,
        )
        .unwrap();
        let store = f.root.join(format!(
            "ps4/firmware/{}",
            doc["image"]["firmware"].as_str().unwrap()
        ));
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(store.join("libSceTiny.sprx"), bytes).unwrap();
    }
    let path = f.root.join("names/libSceTiny.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let initial = atlas_choices::names::write(
        json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny"})
            .as_object()
            .unwrap(),
        "",
    );
    std::fs::write(&path, &initial).unwrap();
    let session = Session::open(
        NamesPath::new(&path).unwrap(),
        &measured_dir.join("libSceTiny"),
    )
    .unwrap()
    .with_images(f.root.clone(), None)
    .with_annotations(&f.root.join("annotations"))
    .unwrap();
    let new_path = session.annotations_path(&newer).unwrap();
    let old_path = session.annotations_path(&older).unwrap();
    let mut wb = Workbench::new(session).with_code(Code::open(&f.root, &newer));
    let function = "sceTinyErrnoWrapper";
    let (at, target) = f
        .lines(function)
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some((line.address.unwrap(), address)),
            _ => None,
        })
        .unwrap();
    wb.session.name_function(&nid(function), function).unwrap();
    wb.session.set_label(target, "worker").unwrap();
    wb.session.set_returns(&nid(function), "int32_t").unwrap();
    let lines = Code::open(&f.root, &newer)
        .lines(&wb.session, &nid(function))
        .unwrap();
    let quote = reading::instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
    assert!(quote.contains("worker"), "{quote}");
    let source = json!({"kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
        "at": format!("{at:#x}"), "insn": quote});
    wb.sourced(
        &nid(function),
        Target::Doc { param: None },
        "Calls the worker.",
        source.as_object().unwrap(),
        &["returns".into()],
    )
    .unwrap();
    let callee = "sceTinySdkGatedCallee";
    let caller = "sceTinySdkViaCallee";
    wb.session.name_function(&nid(callee), callee).unwrap();
    wb.sourced(
        &nid(callee),
        Target::Returns,
        "int32_t",
        f.source(callee, false).as_object().unwrap(),
        &[],
    )
    .unwrap();
    let lines = Code::open(&f.root, &older)
        .lines(&wb.session, &nid(caller))
        .unwrap();
    let call = lines.iter().find(|line| matches!(line.jump,
        Some(listing::Jump::Export { address, .. }) if Some(address) == f.image.export_address(&nid(callee)))).unwrap();
    let quote = reading::instruction(call);
    assert!(quote.contains(callee), "{quote}");
    wb.session
        .select(atlas_generate::versions::Selection {
            platform: "ps4".into(),
            firmware: "9.00".into(),
            arm: None,
        })
        .unwrap();
    // The unscoped names quotation applies to both binaries. Its older listing needs its
    // own worker label too; 11.00's pending annotation cannot supply 9.00's context.
    wb.session.set_label(target, "worker").unwrap();
    wb.session
        .type_label_source(target, &format!("reading libSceTiny.sprx {target:#x}"))
        .unwrap();
    let address = f.image.export_address(&nid(caller)).unwrap();
    let storage = atlas_choices::annotations::Storage::Stack { offset: -8 };
    wb.session
        .set_local(address, storage, atlas_app::Part::Name, "result")
        .unwrap();
    wb.session
        .type_local_source(
            address,
            storage,
            atlas_app::Part::Name,
            &format!(
                "model-reading example/model libSceTiny.sprx {:#x} {quote}",
                call.address.unwrap()
            ),
        )
        .unwrap();
    let faults = wb.session.check_faults().unwrap();
    assert!(
        faults.is_empty(),
        "only the annotation seeds the refusal: {faults:?}"
    );
    let saved = wb.session.save_all();
    assert_eq!(saved.len(), 3, "{saved:?}");
    let result = |file: &std::path::Path| &saved.iter().find(|(p, _)| p == file).unwrap().1;
    assert!(
        result(&new_path)
            .as_ref()
            .unwrap_err()
            .to_string()
            .contains("missing-source"),
        "{saved:?}"
    );
    for file in [&path, &old_path] {
        assert!(
            result(file)
                .as_ref()
                .unwrap_err()
                .to_string()
                .contains("reading-instruction-mismatch"),
            "{saved:?}"
        );
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    assert!(!new_path.exists());
    assert!(!old_path.exists());
    assert!(wb.session.any_dirty());
    // Passing control: repair only the seed refusal, preserving both dependent quotations.
    wb.session
        .select(atlas_generate::versions::Selection {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            arm: None,
        })
        .unwrap();
    wb.session
        .type_label_source(target, &format!("reading libSceTiny.sprx {target:#x}"))
        .unwrap();
    let saved = wb.session.save_all();
    assert_eq!(saved.len(), 3, "{saved:?}");
    assert!(saved.iter().all(|(_, result)| result.is_ok()), "{saved:?}");
    assert!(!wb.session.any_dirty());
    assert!(std::fs::read_to_string(old_path).unwrap().contains(&quote));
    let reopened = Session::open(
        NamesPath::new(&path).unwrap(),
        &measured_dir.join("libSceTiny"),
    )
    .unwrap()
    .with_images(f.root.clone(), None)
    .with_annotations(&f.root.join("annotations"))
    .unwrap();
    assert!(reopened.check_faults().unwrap().is_empty());
}

#[test]
fn a_type_without_an_instance_offers_its_existing_evidence_to_the_field_editor() {
    use atlas_app::workbench::{structures::Change, Shown, SourceWith};
    let f = Fixture::new();
    let lines = f.lines("fnTwoArgs");
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let interior = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap()[0] + 1;
    let shown = Shown::Export(nid("fnNoArgs"));
    let mut wb = f.workbench();
    let source = f.source("fnNoArgs", false);
    wb.commit_annotation(
        &shown,
        Target::Structure { size: interior + 8 },
        "Shape",
        &SourceWith::Pick(source.as_object().unwrap().clone()),
    )
    .unwrap();
    let view = wb.image_structure(&shown, "Shape").unwrap();
    let function = atlas_api::FunctionId::base("libSceTiny", nid("fnNoArgs"));
    let mut table = atlas_app::api::structures::view(&function, view);
    assert!(table.instances.is_empty());
    let reading_at = table
        .reading_at
        .take()
        .expect("the type's existing evidence");
    for (basis, accepted) in [
        (Some(reading_at), true),
        (None, false),
        (Some(reading_at), true),
    ] {
        table.reading_at = basis;
        let source = serde_json::to_value(table.reading(interior, 4)).unwrap();
        let before = wb.session.edits();
        let result = wb.restructure(
            &shown,
            "Shape",
            Change::Field {
                offset: interior,
                size: 4,
                name: "word".into(),
                ty: Some("uint32_t".into()),
                pick: source.as_object().unwrap().clone(),
            },
        );
        assert_eq!(result.is_ok(), accepted, "{result:?}");
        let file =
            atlas_app::FileOf::Annotations(wb.session.annotations_path(&f.measured).unwrap());
        if !accepted {
            assert!(!before.changed(&wb.session.edits(), &file, None));
        }
        wb.session.restore_edits(before).unwrap();
    }
}

#[test]
fn a_types_fallback_does_not_relabel_evidence_from_another_image() {
    let f = Fixture::new();
    let wb = f.workbench();
    let path = wb.session.annotations_path(&f.measured).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    for model in [false, true] {
        let source = f.source("fnNoArgs", model);
        for (image, expected) in [
            ("libSceTiny.sprx", true),
            ("other.sprx", false),
            ("libSceTiny.sprx", true),
        ] {
            let mut cited = source.clone();
            cited["for"] = json!(["structure"]);
            cited["image"] = json!(image);
            let mut doc = atlas_choices::annotations::empty(
                "libSceTiny",
                "/libSceTiny.sprx",
                f.measured["image"]["sha256"].as_str().unwrap(),
            );
            doc.insert(
                "structures".into(),
                json!([{"id":"str_fb3116a96c447b51b6c06e436b4272a008a49722df0083a497ba5b68cbabdb72", "name": "Shape", "size": 16, "fields": [], "sources": [cited]}]),
            );
            std::fs::write(&path, atlas_choices::annotations::write(&doc, "")).unwrap();
            let wb = f.workbench();
            let view = wb
                .image_structure(
                    &atlas_app::workbench::Shown::Export(nid("fnNoArgs")),
                    "Shape",
                )
                .unwrap();
            assert_eq!(view.reading_at.is_some(), expected, "{image}");
        }
    }
}

#[test]
fn data_readings_accept_bytes_or_instruction_starts_and_refuse_interiors_or_unmapped_addresses() {
    use atlas_app::workbench::{Shown, SourceWith};
    let f = Fixture::new();
    let shown = Shown::Export(nid("sceTinyTakesPath"));
    let data = f
        .image
        .module()
        .segments
        .iter()
        .find(|s| !s.executable && s.memsz > 0)
        .unwrap()
        .vaddr;
    let lines = f.lines("sceTinyTakesPath");
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    let mut measured = f.measured.clone();
    measured["structures"] = json!({"synthetic-layout":{"only_in":"libSceTiny.sprx"}});
    measured["objects"] = json!({(nid("syntheticData")):{"only_in":"libSceTiny.sprx"}});
    for model in [false, true] {
        let mut source = f.source("sceTinyTakesPath", model);
        if model {
            source["insn"] = json!(reading::instruction(
                lines
                    .iter()
                    .find(|line| line.address == Some(pair[0]))
                    .unwrap()
            ));
        }
        // Each broken address is repaired without changing the subject or source kind.
        for (address, accepted) in [
            (data, true),
            (pair[0] + 1, false),
            (pair[0], true),
            (u64::MAX, false),
            (data, true),
        ] {
            source["at"] = json!(format!("{address:#x}"));
            let mut wb = f.workbench();
            for target in [
                Target::GlobalSource { at: data },
                Target::GlobalScalarSource {
                    at: data,
                    part: atlas_app::Part::Name,
                },
                Target::GlobalFieldSource {
                    at: data,
                    offset: 0,
                    part: atlas_app::Part::Name,
                },
                Target::StructureSource,
            ] {
                let checked =
                    wb.check_annotation_source(&shown, &target, source.as_object().unwrap());
                assert_eq!(checked.refused.is_none(), accepted, "{source}: {checked:?}");
                if !accepted {
                    assert_eq!(checked.refused.unwrap().field.as_deref(), Some("at"));
                }
            }
            let before = wb.session.edits();
            let result = wb.commit_annotation(
                &shown,
                Target::Structure { size: 16 },
                "Shape",
                &SourceWith::Pick(source.as_object().unwrap().clone()),
            );
            assert_eq!(result.is_ok(), accepted, "{source}: {result:?}");
            if !accepted {
                let file = atlas_app::FileOf::Annotations(
                    wb.session.annotations_path(&f.measured).unwrap(),
                );
                assert!(!before.changed(&wb.session.edits(), &file, None));
            }
            // File validation selects the same rule for every data subject, including fields.
            let mut cited = source.clone();
            cited["for"] = json!(["name"]);
            for section in ["globals", "structures", "objects", "constants"] {
                for nested in [false, true] {
                    let mut entry = json!({"sources": [cited.clone()]});
                    if nested {
                        entry = json!({"fields": [entry]});
                    }
                    // Even a decoder-only document identifies the entry's owner explicitly.
                    if section == "structures" {
                        entry["structure"] = json!("Shape");
                        entry["measured"] = json!("synthetic-layout");
                    } else if section == "objects" {
                        entry["nid"] = json!(nid("syntheticData"));
                    }
                    let mut doc = json!({"schema":atlas_choices::names::SCHEMA, "library":"libSceTiny", section: [entry]});
                    if section == "globals" {
                        doc["schema"] = json!(atlas_choices::annotations::SCHEMA);
                        doc["image"] = json!({"path":"/libSceTiny.sprx", "sha256":f.measured["image"]["sha256"]});
                    }
                    let (faults, pending) =
                        reading::faults(doc.as_object().unwrap(), &[&measured], Some(&f.root));
                    assert!(pending.is_empty(), "{pending:?}");
                    assert_eq!(
                        faults.is_empty(),
                        accepted,
                        "{section}: {source}: {faults:?}"
                    );
                }
            }
        }
        // The same mapped data address cannot back a function's behaviour.
        source["at"] = json!(format!("{data:#x}"));
        f.check("sceTinyTakesPath", &source, false, "at");
        f.check(
            "sceTinyTakesPath",
            &f.source("sceTinyTakesPath", model),
            true,
            "",
        );
    }
}

#[test]
fn a_models_code_reading_of_data_keeps_instruction_and_scope_checks() {
    use atlas_app::workbench::Shown;
    let f = Fixture::new();
    let shown = Shown::Export(nid("sceTinySdkViaCallee"));
    let target = Target::GlobalSource { at: 0x10000 };
    let wb = f.workbench();
    let check = |source: &Value, accepted| {
        let checked = wb.check_annotation_source(&shown, &target, source.as_object().unwrap());
        assert_eq!(checked.refused.is_none(), accepted, "{source}: {checked:?}");
    };
    let good = f.source("sceTinySdkGatedCallee", true);
    check(&good, true);
    let mut broken = good.clone();
    broken["insn"] = json!("nop");
    check(&broken, false);
    check(&good, true);
    check(&f.source("sceTinyTakesPath", true), false);
    check(&good, true);
}

#[test]
fn corpus_data_readings_use_the_same_subject_and_address_rule() {
    let f = Fixture::new();
    let dir = f.root.join("ps4/callers/invented-corpus");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(
        f.root.join("ps4/firmware/test/libSceTiny.sprx"),
        dir.join("eboot.bin"),
    )
    .unwrap();
    let data = f
        .image
        .module()
        .segments
        .iter()
        .find(|s| !s.executable && s.memsz > 0)
        .unwrap()
        .vaddr;
    let lines = f.lines("sceTinyTakesPath");
    let starts: Vec<_> = lines.iter().filter_map(|line| line.address).collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    for (section, address, accepted) in [
        ("globals", data, true),
        ("globals", pair[0] + 1, false),
        ("globals", pair[0], true),
        ("globals", u64::MAX, false),
        ("globals", data, true),
        ("functions", data, false),
        ("functions", pair[0], true),
    ] {
        let source = json!({"kind": "reading", "corpus": "invented-corpus", "image": "eboot.bin", "at": format!("{address:#x}")});
        let doc = json!({"schema":atlas_choices::annotations::SCHEMA,
            "image":{"path":"/eboot.bin", "sha256":f.measured["image"]["sha256"]},
            section: [{"sources": [source]}]});
        let (faults, pending) = atlas_app::commands::check::corpus_faults(
            doc.as_object().unwrap(),
            Some(&f.root),
            "ps4",
        );
        assert!(pending.is_empty(), "{pending:?}");
        assert_eq!(
            faults.is_empty(),
            accepted,
            "{section}: {address:#x}: {faults:?}"
        );
    }
}

#[test]
fn a_constant_binding_to_function_parameters_keeps_the_instruction_rule() {
    let f = Fixture::new();
    let data = f
        .image
        .module()
        .segments
        .iter()
        .find(|s| !s.executable && s.memsz > 0)
        .unwrap()
        .vaddr;
    for model in [false, true] {
        let good = f.source("sceTinyTakesPath", model);
        let mut broken = good.clone();
        broken["at"] = json!(format!("{data:#x}"));
        for (source, accepted) in [(&good, true), (&broken, false), (&good, true)] {
            let wb = f.workbench();
            let checked = wb.check_pick("binding", &[], source.as_object().unwrap(), &|_| None);
            assert_eq!(checked.refused.is_none(), accepted, "{checked:?}");
            let doc = json!({"bindings": [{"function": "sceTinyTakesPath", "param": 0, "sources": [source]}]});
            let (faults, pending) =
                reading::faults(doc.as_object().unwrap(), &[&f.measured], Some(&f.root));
            assert!(pending.is_empty(), "{pending:?}");
            assert_eq!(faults.is_empty(), accepted, "{faults:?}");
        }
    }
}

#[test]
fn ps5_names_quotes_load_the_ps5_annotations_callee_label() {
    let f = Fixture::on("ps5");
    let name = "sceTinyErrnoWrapper";
    let (at, target) = f
        .lines(name)
        .iter()
        .find_map(|line| match line.jump {
            Some(listing::Jump::Function { address, .. }) => Some((line.address.unwrap(), address)),
            _ => None,
        })
        .unwrap();
    let naming = listing::Naming {
        image: atlas_image::image::Naming {
            labels: [(target, "worker".into())].into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let lines = listing::list_export(&f.image, &nid(name), &naming).unwrap();
    let quoted = reading::instruction(lines.iter().find(|line| line.address == Some(at)).unwrap());
    assert!(quoted.contains("worker"), "{quoted}");
    let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny",
        "functions": [{"function": name, "returns": "int32_t", "doc": "Synthetic words.", "sources": [{"for": ["doc", "returns"],
            "kind": "model-reading", "model": "example/model", "image": "libSceTiny.sprx",
            "at": format!("{at:#x}"), "insn": quoted}]}]});
    let names = f.root.join("names/ps5/libSceTiny.yaml");
    std::fs::create_dir_all(names.parent().unwrap()).unwrap();
    std::fs::write(
        &names,
        atlas_choices::names::write(doc.as_object().unwrap(), ""),
    )
    .unwrap();
    let measured = f.root.join("measured.json");
    std::fs::write(&measured, f.measured.to_string()).unwrap();
    // PS4 holds the quoted name throughout. Only PS5's annotation is changed by the control.
    let mut annotations = atlas_choices::annotations::empty(
        "libSceTiny",
        "/libSceTiny.sprx",
        f.measured["image"]["sha256"].as_str().unwrap(),
    );
    for (platform, label, accepted) in [
        ("ps4", "worker", true),
        ("ps5", "worker", true),
        ("ps5", "renamed", false),
        ("ps5", "worker", true),
    ] {
        annotations.insert(
            "functions".into(),
            json!([{"address": format!("{target:#x}"), "name": label}]),
        );
        let path = f
            .root
            .join(format!("annotations/{platform}/test/libSceTiny.yaml"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, atlas_choices::annotations::write(&annotations, "")).unwrap();
        if platform == "ps4" {
            continue;
        }
        // The CLI's project symbol context is its working directory.
        let before = std::env::current_dir().unwrap();
        std::env::set_current_dir(&f.root).unwrap();
        let check = atlas_app::commands::check::Check {
            positional: vec![names.display().to_string(), measured.display().to_string()],
            no_corpora: true,
            no_hardware: true,
            store: Some(f.root.clone()),
            ..Default::default()
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let status = atlas_app::commands::check::check(
            &check,
            &atlas_app::settings::Settings::located().unwrap(),
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err,
            },
        );
        std::env::set_current_dir(before).unwrap();
        assert_eq!(
            status == 0,
            accepted,
            "{}\n{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        );
        if !accepted {
            assert!(String::from_utf8_lossy(&err).contains("reading-instruction-mismatch"));
        }
    }
}

fn binding_app(f: &Fixture) -> atlas_app::api::App {
    let mut source = f.source("sceTinySdkViaCallee", false);
    source["for"] = json!(["name"]);
    let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceTiny",
        "functions": [{"function": "sceTinySdkViaCallee", "returns": "int32_t", "params": [{"name": "mode", "type": "int32_t"}]}],
        "structures": [{"id":"str_fb3116a96c447b51b6c06e436b4272a008a49722df0083a497ba5b68cbabdb72", "structure": "Shape", "size": 4, "fields": [{"offset": 0, "size": 4, "name": "mode", "type": "int32_t"}]}],
        "constants": [{"set": "TinyMode", "kind": "enum", "base": "int32_t", "values": [{"value": 0, "name": "TINY_NONE", "sources": [source]}]}]});
    let path = f.root.join("names/libSceTiny.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        atlas_choices::names::write(doc.as_object().unwrap(), ""),
    )
    .unwrap();
    atlas_format::layout::write(
        &f.root.join("measured/ps4/libSceTiny"),
        &f.measured,
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let mut inputs = atlas_app::launch::Inputs::new(
        &f.root,
        &f.root,
        atlas_app::settings::Settings::located().unwrap(),
    );
    inputs.pinned_pages = false;
    atlas_app::api::App::open(inputs, Some(f.root.clone()), "libSceTiny", "synthetic").unwrap()
}

/// The exact edit is first previewed (and rolled back), then submitted through Atlas.
fn check_binding(f: &Fixture, target: atlas_api::BindTarget, source: Value, accepted: bool) {
    use atlas_api::{Atlas, Command, Edit, EditTrial, TrialOf};
    let mut app = binding_app(f);
    let function = atlas_api::FunctionId::base("libSceTiny", nid("sceTinySdkViaCallee"));
    let edit = Edit::ConstantBind {
        library: "libSceTiny".into(),
        set: "TinyMode".into(),
        target,
        source: serde_json::from_value(source).unwrap(),
    };
    let at = app.revision();
    let before = app.constant_set(at, "libSceTiny", "TinyMode").unwrap();
    let preview = app.try_edits(
        at,
        &EditTrial {
            of: TrialOf::Code { function },
            edits: vec![edit.clone()],
        },
    );
    assert_eq!(preview.is_ok(), accepted, "preview: {preview:?}");
    assert_eq!(app.revision(), at);
    assert_eq!(
        app.constant_set(at, "libSceTiny", "TinyMode").unwrap(),
        before
    );
    let applied = app.command(Command { against: at, edit });
    assert_eq!(applied.is_ok(), accepted, "edit: {applied:?}");
    if !accepted {
        assert_eq!(app.revision(), at);
        assert_eq!(
            app.constant_set(at, "libSceTiny", "TinyMode").unwrap(),
            before
        );
    }
}

#[test]
fn atlas_api_refuses_overflowing_reading_addresses_in_preview_and_edit() {
    let f = Fixture::new();
    let target = atlas_api::BindTarget::Param {
        function: atlas_api::FunctionId::base("libSceTiny", nid("sceTinySdkViaCallee")),
        param: 0,
    };
    for model in [false, true] {
        let good = f.source("sceTinySdkViaCallee", model);
        let mut broken = good.clone();
        broken["at"] = json!("0x10000000000000000");
        if model {
            broken["insn"] = json!("invented instruction");
        }
        check_binding(&f, target.clone(), good.clone(), true);
        check_binding(&f, target.clone(), broken, false);
        check_binding(&f, target.clone(), good, true);
    }
}

#[test]
fn function_bindings_preview_and_edit_keep_the_models_function_and_callee_scope() {
    use atlas_api::{BindTarget, FunctionId};
    let f = Fixture::new();
    let function = FunctionId::base("libSceTiny", nid("sceTinySdkViaCallee"));
    for target in [
        BindTarget::Param {
            function: function.clone(),
            param: 0,
        },
        BindTarget::Returns { function },
    ] {
        for (name, accepted) in [
            ("sceTinySdkViaCallee", true),
            ("sceTinyTakesPath", false),
            ("sceTinySdkGatedCallee", true),
            ("sceKernelGetCompiledSdkVersion", false),
            ("sceTinySdkViaCallee", true),
        ] {
            let source = f.source(name, true);
            let doc = json!({"bindings": [{"function": "sceTinySdkViaCallee", "param": 0, "sources": [source]}]});
            let (faults, pending) =
                reading::faults(doc.as_object().unwrap(), &[&f.measured], Some(&f.root));
            assert!(pending.is_empty(), "{pending:?}");
            assert_eq!(faults.is_empty(), accepted, "{faults:?}");
            check_binding(&f, target.clone(), source, accepted);
        }
        // A person keeps the instruction rule without the model's scope restriction.
        check_binding(&f, target, f.source("sceTinyTakesPath", false), true);
    }
}

#[test]
fn field_bindings_preview_edit_and_file_check_accept_data_and_refuse_interiors() {
    let f = Fixture::new();
    let data = f
        .image
        .module()
        .segments
        .iter()
        .find(|s| !s.executable && s.memsz > 0)
        .unwrap()
        .vaddr;
    let starts: Vec<_> = f
        .lines("sceTinySdkViaCallee")
        .iter()
        .filter_map(|line| line.address)
        .collect();
    let pair = starts.windows(2).find(|p| p[1] > p[0] + 1).unwrap();
    let mut measured = f.measured.clone();
    measured["structures"] = json!({"synthetic-layout":{"only_in":"libSceTiny.sprx"}});
    for model in [false, true] {
        let good = f.source("sceTinySdkViaCallee", model);
        for (address, accepted) in [
            (data, true),
            (pair[0] + 1, false),
            (u64::MAX, false),
            (data, true),
        ] {
            let mut source = good.clone();
            source["at"] = json!(format!("{address:#x}"));
            let doc = json!({"schema":atlas_choices::names::SCHEMA, "library":"libSceTiny",
                    "structures":[{"id":"str_fb3116a96c447b51b6c06e436b4272a008a49722df0083a497ba5b68cbabdb72", "structure":"Shape", "measured":"synthetic-layout"}],
                    "bindings": [{"structure": "Shape", "field": 0, "sources": [source]}]});
            let (faults, pending) =
                reading::faults(doc.as_object().unwrap(), &[&measured], Some(&f.root));
            assert!(pending.is_empty(), "{pending:?}");
            assert_eq!(faults.is_empty(), accepted, "{faults:?}");
            check_binding(
                &f,
                atlas_api::BindTarget::Field {
                    structure: "Shape".into(),
                    offset: 0,
                },
                source,
                accepted,
            );
        }
    }
}

#[test]
fn outside_stub_listing_and_evidence_share_alignment_bounds_and_quotes() {
    use atlas_api::AssemblyRange;
    for platform in ["ps4", "ps5"] {
        let f = Fixture::with_flags(platform, &["-DTINY_OUTSIDE_CODE"]);
        let path = f
            .root
            .join(format!("{platform}/firmware/test/libSceTiny.sprx"));
        let (stub, following) = atlas_app::tiny::outside_stub(&path).unwrap();
        assert!(!f.image.exports().contains_key(&stub));
        let raw = std::fs::read(path).unwrap();
        let parsed = atlas_image::callsites::Image::parse(&raw).unwrap();
        assert!(!parsed
            .functions()
            .iter()
            .any(|&(s, e)| s <= stub && stub < e));
        let wb = f.workbench();
        let code = wb.code.as_ref().unwrap();
        let mut range = AssemblyRange {
            library: "libSceTiny".into(),
            image: None,
            address: stub,
            count: Some(2),
            end: None,
        };
        let ask = |range: &AssemblyRange| code.assembly_range(&wb.session, &f.measured, range);
        let shown = ask(&range).unwrap();
        assert_eq!(shown.lines.len(), 2);
        assert_eq!(shown.lines[0].address, stub);
        assert!(reading::normalize_instruction(&shown.lines[0].instruction).starts_with("mov eax,"));
        assert!(shown.lines.iter().all(|l| l.function_start.is_none()));
        assert_eq!(shown.next_address, Some(stub + 6));
        assert!(shown.note.contains("cut after 2 instructions"));
        let mut source = f.source("sceTinyTakesPath", true);
        source["at"] = json!(format!("{stub:#x}"));
        source["insn"] = json!(shown.lines[0].instruction);
        f.check("sceTinyTakesPath", &source, true, "");
        for address in [stub + 1, u64::MAX] {
            range.address = address;
            assert!(ask(&range).is_err(), "{address:#x}");
            let mut bad = source.clone();
            bad["at"] = json!(format!("{address:#x}"));
            f.check("sceTinyTakesPath", &bad, false, "at");
        }
        let mut bad = source.clone();
        bad["insn"] = json!("mov eax, 1");
        f.check("sceTinyTakesPath", &bad, false, "insn");
        f.check("sceTinyTakesPath", &source, true, "");
        range.address = stub + 8; // the conditional branch following test eax,eax
        range.count = Some(1);
        let branch = ask(&range).unwrap();
        assert!(branch.lines[0].instruction.starts_with("jne "));
        let mut branch_source = source.clone();
        branch_source["at"] = json!(format!("{:#x}", range.address));
        branch_source["insn"] = json!(branch.lines[0].instruction);
        f.check("sceTinyTakesPath", &branch_source, true, "");
        range.count = Some(200);
        assert_eq!(
            ask(&range).unwrap().lines[0],
            branch.lines[0],
            "target spelling survives a larger window"
        );
        range.address = stub;
        range.count = None;
        let default = ask(&range).unwrap();
        assert_eq!(default.lines.len(), 64);
        assert!(default.note.contains("cut after 64"));
        range.count = Some(u32::MAX);
        let capped = ask(&range).unwrap();
        assert_eq!(capped.lines.len(), 200);
        assert!(capped.note.contains("cut after 200"));
        // Control: narrowing the range removes the capped tail and exposes its boundary.
        range.count = None;
        range.end = Some(stub + 5);
        let narrow = ask(&range).unwrap();
        assert_eq!(narrow.lines.len(), 1);
        assert_eq!(narrow.lines[0], shown.lines[0]);
        range.end = Some(stub + 6);
        assert_eq!(ask(&range).unwrap().lines, shown.lines);
        range.address = following - 2;
        range.end = Some(u64::MAX);
        let boundary = ask(&range).unwrap();
        assert_eq!(boundary.lines.len(), 2);
        assert!(boundary
            .lines
            .iter()
            .all(|l| l.address < following && l.function_start.is_none()));
        assert!(boundary
            .note
            .contains(&format!("function begins at {following:#x}")));
        // Starting explicitly at the following function labels its ownership.
        range.address = following;
        range.count = Some(1);
        range.end = None;
        assert_eq!(
            ask(&range).unwrap().lines[0].function_start,
            Some(following)
        );
        let segment = f
            .image
            .module()
            .segments
            .iter()
            .find(|s| s.executable)
            .unwrap();
        let segment_end = segment.vaddr + segment.memsz;
        let mut tail_start = parsed.functions().iter().map(|f| f.1).max().unwrap();
        let tail_last = loop {
            let tail = listing::list_range_prefix(
                &f.image,
                tail_start,
                segment_end,
                &Default::default(),
                4000,
            )
            .unwrap();
            let addresses: Vec<_> = tail.iter().filter_map(|line| line.address).collect();
            let last = *addresses
                .last()
                .expect("synthetic segment has decoded tail padding");
            if addresses.len() < 4000 {
                break last;
            }
            tail_start = last;
        };
        range.address = tail_last;
        range.count = None;
        range.end = Some(u64::MAX);
        let tail = ask(&range).unwrap();
        assert_eq!(tail.lines.len(), 1);
        assert!(tail.lines.iter().all(|l| l.address < segment_end));
        assert!(tail.note.contains(&format!("segment end {segment_end:#x}")));
        assert_eq!(tail.next_address, None);
        // Control: the first byte beyond this executable segment is not a code start.
        range.address = segment_end;
        assert!(ask(&range).is_err());
        range.address = following;
        range.end = None;
        range.count = Some(0);
        assert!(ask(&range).is_err());
        range.count = Some(1);
        range.end = Some(following + 1);
        assert!(ask(&range).is_err());
        range.count = None;
        range.end = Some(following);
        assert!(ask(&range).is_err());
    }
}

#[test]
fn bounded_range_quotes_of_measured_local_branches_pass_the_gate() {
    let f = Fixture::new();
    let wb = f.workbench();
    let canonical = f.lines("sceTinySdkGatedCallee");
    let line = canonical
        .iter()
        .find(|line| line.address.is_some() && reading::instruction(line).contains(".L"))
        .expect("synthetic function has a branch to a local label");
    let address = line.address.unwrap();
    let range = atlas_api::AssemblyRange {
        library: "libSceTiny".into(),
        image: None,
        address,
        count: Some(1),
        end: None,
    };
    let shown = wb
        .code
        .as_ref()
        .unwrap()
        .assembly_range(&wb.session, &f.measured, &range)
        .unwrap();
    assert!(
        !shown.lines[0].instruction.contains(".L"),
        "bounded ranges spell targets independently of their window"
    );
    let mut source = f.source("sceTinySdkViaCallee", true);
    source["at"] = json!(format!("{address:#x}"));
    source["insn"] = json!(shown.lines[0].instruction);
    f.check("sceTinySdkViaCallee", &source, true, "");
    source["insn"] = json!("jne 0xffffffffffffffffh");
    f.check("sceTinySdkViaCallee", &source, false, "insn");
    source["insn"] = json!(reading::instruction(line));
    f.check("sceTinySdkViaCallee", &source, true, "");
}
