// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use super::*;
use serde_json::json;

#[test]
fn read_key_invalidates_changed_identity_digest_and_revision_with_unchanged_control() {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let measured = json!({
        "library":"synthetic", "functions":{},
        "image":{"source_path":"base.sprx","sha256":"same bytes", "platform":"ps4","firmware":"1.00"}
    });
    let session = || {
        Session::from_parts(
            crate::NamesPath::new(root.join("names/synthetic.yaml")).unwrap(),
            measured.clone(),
            None,
        )
        .unwrap()
    };
    let first = session();
    let key = Code::key(&first, &measured, &BTreeSet::new());
    assert!(Code::is_current(&first, &measured, &key));
    for (field, value) in [
        ("source_path", "alternate.sprx"),
        ("sha256", "changed bytes"),
        ("platform", "ps5"),
        ("firmware", "2.00"),
    ] {
        let mut changed = measured.clone();
        changed["image"][field] = json!(value);
        assert!(!Code::is_current(&first, &changed, &key), "{field}");
    }
    assert!(!Code::is_current(&session(), &measured, &key));
    assert!(Code::is_current(&first, &measured, &key));
}

#[test]
fn identical_bytes_keep_each_images_facts_with_same_image_hit_control() {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_cells(&root.join("build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let base = modules.join("libSceCells.sprx");
    std::fs::copy(&built, &base).unwrap();
    std::fs::copy(&built, modules.join("libSceCells_sys.sprx")).unwrap();
    let mut measured = atlas_measure::ingest::ingest(
        &base,
        &atlas_measure::ingest::Options {
            library: "libSceCells".into(),
            ..Default::default()
        },
    )
    .unwrap();
    measured["other_images"] = json!({"libSceCells_sys.sprx":{
        "name":"libSceCells_sys.sprx", "source_path":"system/common/lib/libSceCells_sys.sprx",
        "sha256":measured["image"]["sha256"], "firmware":"1.00"
    }});
    let base = measured_image(&measured, "libSceCells.sprx").unwrap();
    let other = measured_image(&measured, "libSceCells_sys.sprx").unwrap();
    let session = Session::from_parts(
        crate::NamesPath::new(root.join("names/libSceCells.yaml")).unwrap(),
        measured.clone(),
        None,
    )
    .unwrap();
    for views in [
        [base.as_ref(), other.as_ref()],
        [other.as_ref(), base.as_ref()],
    ] {
        let code = Code::open(&root.join("store"), &measured)
            .with_ghidra(crate::settings::Settings::located().unwrap().decomp);
        let first = code.facts_of(&session, views[0]).unwrap();
        let second = code.facts_of(&session, views[1]).unwrap();
        // These are observably different facts, despite equal image bytes.
        assert_ne!(first.functions, second.functions);
        assert!(Arc::ptr_eq(
            &first,
            &code.facts_of(&session, views[0]).unwrap()
        ));
        assert!(Arc::ptr_eq(
            &second,
            &code.facts_of(&session, views[1]).unwrap()
        ));
    }
}

/// jumps.c's module in a store of its own, and its measurement.
fn jumps_measured() -> (atlas_testkit::temp::TempDir, serde_json::Value) {
    let root = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let built = atlas_testkit::sce::build_jumps(&root.join("build")).unwrap();
    let modules = root.join("store/ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let placed = modules.join("libSceJumps.sprx");
    std::fs::copy(&built, &placed).unwrap();
    let options = atlas_measure::ingest::Options {
        library: "libSceJumps".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).unwrap();
    (root, measured)
}

/// atl-107.86: the listing the application shows has the cases only a table leads to, and a source holds
/// that quotes one, or a jump into them as the listing prints it now and as it did before. The controls:
/// another function's instruction and another text are refused, and the branches alone list no case.
#[test]
fn a_case_only_a_table_leads_to_is_listed_and_quoted() {
    let (root, measured) = jumps_measured();
    let names = crate::NamesPath::new(root.join("names/libSceJumps.yaml")).unwrap();
    let session = Session::from_parts(names, measured.clone(), None).unwrap();
    let code = Code::open(&root.join("store"), &measured);
    let lines = |name: &str| code.lines(&session, &atlas_testkit::nid(name)).unwrap();
    let find = |name: &str, what: &str| {
        let lines = lines(name);
        let line = lines
            .iter()
            .find(|l| l.address.is_some() && l.text().contains(what));
        let line = line.unwrap_or_else(|| panic!("{name}: {what}"));
        (line.address.unwrap(), crate::reading::instruction(line))
    };
    let holds = |name: &str, (at, insn): (u64, &str)| {
        let start = lines(name).iter().find_map(|l| l.address);
        let source = json!({"kind":"model-reading", "model":"synthetic", "image":"libSceJumps.sprx",
            "at":format!("{at:#x}"), "insn":insn});
        let about = crate::reading::ReadingAbout::Code;
        let verdict = code.reading_verdict(&session, &source, Ok(start), about, None);
        matches!(verdict, crate::corpus_source::Verdict::Holds)
    };
    let (case, insn) = find("sceJumpsEarly", "0x7003501");
    assert!(holds("sceJumpsEarly", (case, &insn)));
    assert!(!holds("sceJumpsEarly", (case, "mov eax, 0x7003502")));
    let (other, theirs) = find("sceJumpsNext", "0x7005e01");
    assert!(!holds("sceJumpsEarly", (other, &theirs)));
    assert!(holds("sceJumpsNext", (other, &theirs)));

    let (jump, now) = find("sceJumpsHoist", "jmp    .L");
    let before = now.replace(".L", "0x");
    assert!(holds("sceJumpsHoist", (jump, &now)), "{now}");
    assert!(holds("sceJumpsHoist", (jump, &before)), "{before}");

    let image = Image::read(std::fs::read(root.join("build/jumps.oelf")).unwrap()).unwrap();
    let nid = atlas_testkit::nid("sceJumpsEarly");
    let alone = listing::list_export(&image, &nid, &Naming::default()).unwrap();
    assert!(alone.iter().all(|l| l.address != Some(case)), "the control");
}

/// atl-107.86: no byte of a table that lies in the code can be cited, in its function or behind it, or
/// is listed as a caller's code or as an assembly range; and the jump of a case is cited as the listing
/// prints it, behind the table too. The controls: the first bytes of each table do decode, and the
/// instruction before each is cited.
#[test]
fn a_table_among_the_code_is_no_source_and_a_case_beside_it_is_one() {
    let (root, measured) = jumps_measured();
    let names = crate::NamesPath::new(root.join("names/libSceJumps.yaml")).unwrap();
    let session = Session::from_parts(names, measured.clone(), None).unwrap();
    let code = Code::open(&root.join("store"), &measured);
    let path = root.join("build/jumps.oelf");
    let raw = std::fs::read(&path).unwrap();
    let functions = atlas_image::callsites::Image::parse(&raw)
        .unwrap()
        .functions();
    let image = Arc::new(Image::read(raw.clone()).unwrap());
    let tables = Tables::new(Arc::clone(&image), &functions);
    let naming = Naming::default();
    for name in ["sceJumpsWithin", "sceJumpsWithout", "sceJumpsAfter"] {
        let start = image.export_address(&atlas_testkit::nid(name)).unwrap();
        let end = functions.iter().find(|f| f.0 == start).unwrap().1;
        let verdict = |at: u64, insn: &str| {
            let source = json!({"kind":"model-reading", "model":"synthetic",
                "image":"libSceJumps.sprx", "at":format!("{at:#x}"), "insn":insn});
            let about = crate::reading::ReadingAbout::Code;
            code.reading_verdict(&session, &source, Ok(Some(start)), about, None)
        };
        let jumps = tables.jumps(start, &Default::default());
        let table = jumps[0].1.as_ref().expect(name);
        let to = table.at + 4 * table.targets.len() as u64;
        let mut decoded = 0;
        for at in table.at..to {
            let one = listing::list_range_prefix(&image, at, at + 15, &naming, 1).unwrap();
            let Some(line) = one.iter().find(|l| l.address.is_some()) else {
                continue;
            };
            decoded += usize::from(at == table.at);
            let verdict = verdict(at, &crate::reading::instruction(line));
            let refused = matches!(
                verdict,
                crate::corpus_source::Verdict::Refused {
                    code: "address-not-instruction",
                    ..
                }
            );
            assert!(refused, "{name} {at:#x}");
        }
        assert_eq!(1, decoded, "the control: {name}");

        let lines = code.lines(&session, &atlas_testkit::nid(name)).unwrap();
        for line in lines.iter().filter(|l| l.address.is_some()) {
            let (at, insn) = (line.address.unwrap(), crate::reading::instruction(line));
            let holds = verdict(at, &insn);
            assert!(
                matches!(holds, crate::corpus_source::Verdict::Holds),
                "{name} {insn}"
            );
        }
        let text: String = lines.iter().map(|l| l.text() + "\n").collect();
        assert_eq!(
            name != "sceJumpsAfter",
            text.contains("jmp    .L"),
            "{text}"
        );

        let range = atlas_api::AssemblyRange {
            library: "libSceJumps".into(),
            image: None,
            address: start,
            count: Some(100),
            end: None,
        };
        let listed = code.assembly_range(&session, &measured, &range).unwrap();
        assert!(listed
            .lines
            .iter()
            .all(|l| !(table.at..to).contains(&l.address)));
        assert!(
            listed.lines.iter().any(|l| l.address < table.at),
            "the control"
        );
        assert!(listed.note.contains(listing::NO_CODE), "{}", listed.note);

        let caller = atlas_measure::xrefs::Image {
            corpus: "modules".into(),
            label: "libSceJumps.sprx".into(),
            path: path.clone(),
            sha256: atlas_shared::sha256(&raw),
        };
        let lines = crate::xrefs::caller_listing(&caller, start, end, &naming).unwrap();
        let says = |l: &listing::Line| l.text().contains("a jump table, no code");
        assert_eq!(table.at < end, lines.iter().any(says), "{name}");
    }
}

/// atl-107.76: opening an image reads no jump table; a function decomp read wrong is what asks for
/// them, and they stay with the image when it is opened in decomp again for what a person changed.
#[test]
fn jump_tables_are_read_when_a_reading_is_wrong_and_kept_with_the_image() {
    let (root, measured) = jumps_measured();
    let session = || {
        let names = crate::NamesPath::new(root.join("names/libSceJumps.yaml")).unwrap();
        Session::from_parts(names, measured.clone(), None).unwrap()
    };
    let code = Code::open(&root.join("store"), &measured)
        .with_ghidra(crate::settings::Settings::located().unwrap().decomp);
    let tables = || {
        let images = code.images.borrow();
        let opened = images[&image_key(&measured)].opened.as_ref().ok().unwrap();
        Arc::clone(&opened.tables)
    };
    let first = session();
    code.open_image(&first, &measured);
    let kept = tables();
    assert_eq!((0, false), kept.asked());
    let c = |session: &Session, name: &str| {
        let at = code
            .with_image_of(session, &measured, Vec::new(), |image, _| {
                Ok(image.export_address(&atlas_testkit::nid(name)))
            })
            .unwrap()
            .expect("exported");
        let c = code.decompile_of(session, &measured, at).unwrap();
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .map(|t| t.text.as_str())
            .collect::<String>()
    };
    assert!(c(&first, "sceJumpsPlain").contains("0x7000a00"));
    assert_eq!((0, false), kept.asked(), "read right");
    let byte = c(&first, "sceJumpsByte");
    assert!(
        byte.contains("0x7000b03") && !byte.contains("0x7005e0"),
        "{byte}"
    );
    let asked = kept.asked();
    assert!(asked.1, "{asked:?}");
    let second = session();
    code.open_image(&second, &measured);
    assert!(Arc::ptr_eq(&kept, &tables()));
    assert_eq!(byte, c(&second, "sceJumpsByte"));
    assert_eq!(asked, kept.asked());
}

#[test]
fn image_view_retains_only_facts_of_its_image_with_base_control() {
    let base = json!({
        "library":"synthetic", "image":{"source_path":"base.sprx","sha256":"base", "platform":"ps4","firmware":"1.00"},
        "module":"base", "globals":{"addresses":[{"address":"0x100"}]},
        "objects":{"base":{}}, "kernel":{"calls":[1]}, "caller_relocations":{"images":[1]},
        "functions":{"base":{"address":"0x10"}, "alternate":{"only_in":"other.sprx","address":"0x20"}},
        "structures":{"base":{},"alternate":{"only_in":"other.sprx"}},
        "other_images":{"other.sprx":{"name":"other.sprx","source_path":"other.sprx","sha256":"other","module":"other"}}
    });
    let other = measured_image(&base, "other.sprx").unwrap();
    for field in [
        "globals",
        "objects",
        "kernel",
        "caller_relocations",
        "other_images",
    ] {
        assert!(other.get(field).is_none(), "{field}");
        assert!(
            measured_image(&base, "base.sprx")
                .unwrap()
                .get(field)
                .is_some(),
            "{field}"
        );
    }
    for field in ["functions", "structures"] {
        assert!(other[field].get("base").is_none());
        assert!(other[field].get("alternate").is_some());
        let base_view = measured_image(&base, "base.sprx").unwrap();
        assert!(base_view[field].get("base").is_some());
        assert!(base_view[field].get("alternate").is_none());
    }
    let mut elsewhere = base.clone();
    elsewhere["functions"]
        .as_object_mut()
        .unwrap()
        .remove("base");
    elsewhere["other_images"]["other.sprx"]["task"] = json!("ABI-154");
    let empty_base = measured_image(&elsewhere, "base.sprx").unwrap();
    assert!(empty_base.get("globals").is_none());
    assert!(base.get("globals").is_some());
    let elsewhere_view = measured_image(&elsewhere, "other.sprx").unwrap();
    for field in ["globals", "objects", "kernel", "caller_relocations"] {
        assert_eq!(elsewhere_view.get(field), elsewhere.get(field), "{field}");
        assert!(empty_base.get(field).is_none(), "{field}");
    }
    // All exports happening to belong to an alternate is not provenance for the scans.
    elsewhere["other_images"]["other.sprx"]
        .as_object_mut()
        .unwrap()
        .remove("task");
    assert!(measured_image(&elsewhere, "base.sprx")
        .unwrap()
        .get("globals")
        .is_some());
    assert!(measured_image(&elsewhere, "other.sprx")
        .unwrap()
        .get("globals")
        .is_none());
    // A section's explicit image wins over the document provenance, in either direction.
    elsewhere["kernel"]["image"] = json!("other.sprx");
    assert!(measured_image(&elsewhere, "other.sprx")
        .unwrap()
        .get("kernel")
        .is_some());
    assert!(measured_image(&elsewhere, "base.sprx")
        .unwrap()
        .get("kernel")
        .is_none());
    elsewhere["other_images"]["other.sprx"]["task"] = json!("ABI-154");
    elsewhere["kernel"]["image"] = json!("base.sprx");
    assert!(measured_image(&elsewhere, "base.sprx")
        .unwrap()
        .get("kernel")
        .is_some());
    assert!(measured_image(&elsewhere, "other.sprx")
        .unwrap()
        .get("kernel")
        .is_none());
    assert_eq!(other["image"]["sha256"], "other");
    assert_eq!(other["module"], "other");
    assert_eq!(other["image"]["firmware"], "1.00");
    assert!(measured_image(&base, "missing.sprx").is_err());
}
