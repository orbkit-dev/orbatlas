// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-42: a structure of an image's annotations/ edited as a type, field by field, over
//! structures.c's module (one sysctl MIB cache, as libkernel's fn_16ff0 fills one), measured by the
//! ingest and read by the pinned decomp. The structure laid with its name field alone: its field
//! table shows the gap after it, and the C names the gap's bytes `field_0x8` and the MIB's address
//! `(char *)&var + 0xc`; the gap proposes the length from its write and the MIB as `int32_t [11]`
//! from the internal function's `int32_t *mibp` it is passed to; each taken in one edit, and the C
//! shows `.len` and `.mib`. The controls: a field across an access, a type that does not fill its
//! field and a duplicate name, each refused at its field and nothing changed; split, merge and
//! remove each one edit. ⚠ A missing decomp or toolchain is a failure, never a skip.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::structures::Change;
use atlas_app::workbench::{On, Shown, SourceWith, Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_shared::nid;
use serde_json::json;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const IMAGE: &str = "libSceStructures.sprx";
const SIZE: u64 = 0x38;

fn placed(dir: &Path) -> serde_json::Value {
    let module =
        support::sce_module::build_structures(&dir.join("build")).expect("structures.c builds");
    let placed = dir.join("ps4/firmware/1.00/system/common/lib").join(IMAGE);
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceStructures".into(),
        firmware: Some("1.00".into()),
        source_path: Some(format!("/system/common/lib/{IMAGE}")),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&placed, &options).expect("ingests")
}

fn workbench(dir: &Path, measured: &serde_json::Value) -> Workbench {
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let library = measured["library"].as_str().expect("a library");
    let path = NamesPath::new(dir.join(format!("names/{library}.yaml"))).expect("a names path");
    let session = Session::from_parts(path, measured.clone(), None)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let known = atlas_testkit::sce::STRUCTURES_EXPORTS
        .iter()
        .map(|n| (nid(n), n.to_string()))
        .collect();
    let code = Code::open(dir, session.measured())
        .with_names(known)
        .with_ghidra(support::settings().decomp);
    Workbench::new(session).with_code(code)
}

/// The cache: where sceStructuresInit reads 8 bytes.
fn cache(measured: &serde_json::Value) -> u64 {
    let init = measured["functions"][nid("sceStructuresInit")]["address"].clone();
    measured["globals"]["addresses"]
        .as_array()
        .expect("globals measured")
        .iter()
        .find(|a| {
            a["accesses"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|x| x["function"] == init && x["access"] == "read" && x["width"] == 8)
        })
        .and_then(|a| {
            a["address"]
                .as_str()
                .and_then(atlas_choices::names::parse_address)
        })
        .expect("the name read")
}

fn c(wb: &Workbench, shown: &Shown) -> String {
    wb.decompile(shown).expect("the C");
    atlas_app::code::c_text(wb.c(shown), None).join("\n")
}

fn reading(at: u64) -> serde_json::Map<String, serde_json::Value> {
    json!({"kind": "reading", "image": IMAGE, "at": format!("{at:#x}")})
        .as_object()
        .expect("an object")
        .clone()
}

fn named(wb: &mut Workbench, shown: &Shown, target: Target, text: &str) {
    let on = On::Code(shown);
    let (then, offered) = wb
        .commit(on, target, text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .then
        .expect("a source is asked for");
    wb.commit(on, then, &offered).expect("sourced");
}

/// The unexported function sceStructuresInit calls.
fn lookup(wb: &Workbench, shown: &Shown) -> u64 {
    use atlas_decomp::listing::Jump;
    wb.decompile(shown)
        .expect("the C")
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find_map(|c| match c.jump {
            Some(Jump::Function { address, .. }) => Some(address),
            _ => None,
        })
        .expect("an internal function called")
}

#[test]
fn a_structure_s_gap_is_made_fields_its_accesses_and_a_prototype_propose() {
    let dir = std::env::temp_dir().join(format!("atlas-app-structures-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _s = Scratch(dir.clone());
    let measured = placed(&dir);
    let at = cache(&measured);
    let mut wb = workbench(&dir, &measured);
    let shown = wb
        .shown("libSceStructures", &nid("sceStructuresInit"))
        .expect("listed");

    let code_at = wb.shown_address(&shown).expect("synthetic function start");
    // Laid with its name field alone, its variable a name of its own.
    named(&mut wb, &shown, Target::Global { at, size: SIZE }, "Cache");
    named(
        &mut wb,
        &shown,
        Target::GlobalField {
            at,
            offset: 0,
            size: 8,
            part: Part::Name,
        },
        "name",
    );
    wb.place_instance(&shown, at, "Cache", "total", 1, &reading(code_at))
        .expect("total");
    // The internal function typed: its second parameter is the MIB's.
    let f = lookup(&wb, &shown);
    wb.commit_annotation(
        &shown,
        Target::Label { address: f },
        "structures_lookup",
        &SourceWith::Pick(reading(f)),
    )
    .expect("labelled");
    let prototype = atlas_choices::annotations::Prototype {
        returns: "int32_t".into(),
        params: vec![
            ("const char *".into(), "name".into()),
            ("int32_t *".into(), "mibp".into()),
        ],
    };
    wb.type_unexported(&shown, f, Some(prototype), &reading(f))
        .expect("typed");

    // The C before: the gap's bytes by their offset, the MIB's address as one into the variable.
    let before = c(&wb, &shown);
    println!("{before}");
    assert!(before.contains("(char *)&total✎ + 0xc"), "{before}");
    assert!(
        before.contains("total✎.field_0x8") || before.contains("total✎ + 0x8"),
        "{before}"
    );
    assert!(!before.contains("unnamed8"), "{before}");
    let p = wb.decompile(&shown).expect("the C");
    let off = p
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text == "0xc" && t.reading.is_some())
        .expect("the offset token");
    assert_eq!(Some(at + 0xc), off.global);
    assert!(
        off.reading
            .as_ref()
            .is_some_and(|r| r.words.contains("no field of it begins there")),
        "{off:?}"
    );

    // The field table: the name, then one gap; the gap proposes the length and the MIB.
    let v = wb.image_structure(&shown, "Cache").expect("the structure");
    assert_eq!(
        vec![(0, 8, Some("name".to_string())), (8, 0x30, None)],
        v.rows
            .iter()
            .map(|r| (r.offset, r.size, r.name.clone()))
            .collect::<Vec<_>>()
    );
    assert_eq!(vec![("total".to_string(), at, 1)], v.instances);
    let gap = &v.rows[1];
    let len = gap
        .proposals
        .iter()
        .find(|p| p.offset == 8)
        .unwrap_or_else(|| panic!("+0x8: {:?}", gap.proposals));
    assert_eq!((4, None), (len.size, len.ty.clone()), "{len:?}");
    let mib = gap
        .proposals
        .iter()
        .find(|p| p.offset == 0xc && p.ty.is_some())
        .unwrap_or_else(|| panic!("+0xc: {:?}", gap.proposals));
    assert_eq!(
        (44, "mib", Some("int32_t [11]")),
        (mib.size, mib.name.as_str(), mib.ty.as_deref())
    );
    assert!(
        mib.fact.contains("structures_lookup's int32_t *mibp"),
        "{}",
        mib.fact
    );

    // The controls, each refused at its field, nothing changed.
    let field = |offset, size, name: &str, ty: Option<&str>| Change::Field {
        offset,
        size,
        name: name.into(),
        ty: ty.map(String::from),
        pick: reading(code_at),
    };
    let refused = wb
        .restructure(&shown, "Cache", field(4, 8, "across", None))
        .expect_err("a field across the name's read");
    assert_eq!(Some("+0x4".to_string()), refused.field, "{refused:?}");
    let refused = wb
        .restructure(&shown, "Cache", field(0xc, 40, "mib", Some("int32_t [11]")))
        .expect_err("44 bytes in 40");
    assert_eq!(Some("+0xc".to_string()), refused.field, "{refused:?}");
    assert!(refused.message.contains("bad-size"), "{refused:?}");
    let refused = wb
        .restructure(&shown, "Cache", field(8, 4, "name", None))
        .expect_err("a name twice");
    assert_eq!(Some("+0x8".to_string()), refused.field, "{refused:?}");
    assert!(refused.message.contains("duplicate"), "{refused:?}");
    assert_eq!(
        v.rows,
        wb.image_structure(&shown, "Cache").expect("again").rows,
        "nothing changed"
    );

    // Taken: each one edit; the C names both.
    let take = |p: &atlas_app::workbench::structures::FieldProposal, name: &str| Change::Field {
        offset: p.offset,
        size: p.size,
        name: name.into(),
        ty: p.ty.clone(),
        pick: reading(p.at),
    };
    wb.restructure(&shown, "Cache", take(mib, "mib"))
        .expect("the MIB");
    wb.restructure(&shown, "Cache", take(len, "len"))
        .expect("the length");
    let after = c(&wb, &shown);
    println!("{after}");
    assert!(after.contains("total✎.mib✎"), "{after}");
    assert!(after.contains("total✎.len✎"), "{after}");
    assert!(!after.contains("(char *)&total"), "{after}");
    let v = wb.image_structure(&shown, "Cache").expect("the structure");
    assert_eq!(
        vec!["name", "len", "mib"],
        v.rows
            .iter()
            .filter_map(|r| r.name.as_deref())
            .collect::<Vec<_>>()
    );
    assert!(v.rows.iter().all(|r| r.sourced), "{:?}", v.rows);
    assert!(v.faults.is_empty(), "{:?}", v.faults);

    // Split, merge, remove: each one edit and back.
    wb.restructure(
        &shown,
        "Cache",
        Change::Split {
            offset: 0xc,
            at: 0x10,
            name: "rest".into(),
            pick: reading(code_at),
        },
    )
    .expect_err("no access begins at +0x10: the MIB is passed whole");
    wb.restructure(&shown, "Cache", Change::Remove { offset: 8 })
        .expect("removed");
    assert!(wb
        .image_structure(&shown, "Cache")
        .expect("the structure")
        .rows
        .iter()
        .any(|r| r.offset == 8 && r.name.is_none()));
    wb.restructure(&shown, "Cache", take(len, "len"))
        .expect("the length again");
    wb.restructure(&shown, "Cache", Change::Merge { offset: 8 })
        .expect("len and mib made one");
    let merged = wb.image_structure(&shown, "Cache").expect("the structure");
    assert!(
        merged
            .rows
            .iter()
            .any(|r| r.offset == 8 && r.size == 0x30 && r.ty.is_none()),
        "{:?}",
        merged.rows
    );
    wb.restructure(
        &shown,
        "Cache",
        Change::Split {
            offset: 8,
            at: 0xc,
            name: "mib".into(),
            pick: reading(code_at),
        },
    )
    .expect("split where the MIB's address is taken");
    wb.restructure(&shown, "Cache", take(mib, "mib"))
        .expect("the MIB typed again");
    let saved = wb.save(&[]);
    let file = dir.join("annotations/ps4/1.00/libSceStructures.yaml");
    let written =
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}: {}", saved.message));
    let doc = atlas_choices::annotations::read(&written).expect("reads");
    let report = atlas_choices::annotations::check(&doc, Some(&measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(written.contains("\"type\":\"int32_t [11]\""), "{written}");
}

#[test]
fn an_empty_union_offers_a_reused_slots_members_before_any_is_added() {
    let dir = std::env::temp_dir().join(format!("atlas-app-empty-union-{}", std::process::id()));
    let _s = Scratch(dir.clone());
    let module = atlas_testkit::sce::build_exporting(
        &dir.join("build"),
        &[
            "-DTINY_DEVICE",
            "-DTINY_SPLIT",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &["sceTinySplitsSlot", "ioctl", "open"],
    )
    .expect("synthetic slot module builds");
    let placed = dir.join("ps4/firmware/1.00/system/common/lib").join(IMAGE);
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(module, &placed).expect("placed");
    let measured = atlas_measure::ingest::ingest(
        &placed,
        &atlas_measure::ingest::Options {
            library: "libSceTiny".into(),
            firmware: Some("1.00".into()),
            source_path: Some(format!("/system/common/lib/{IMAGE}")),
            ..Default::default()
        },
    )
    .expect("ingests");
    let mut wb = workbench(&dir, &measured);
    let export = wb
        .shown("libSceTiny", &nid("sceTinySplitsSlot"))
        .expect("export");
    let function = lookup(&wb, &export);
    let shown = wb
        .shown("libSceTiny", &format!("fn_{function:x}"))
        .expect("slot function");
    let plain = wb.decompile(&shown).expect("the C");
    let storage = plain
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text.contains("Stack_") && t.address.is_some())
        .and_then(|t| t.local)
        .expect("a stack slot");
    wb.commit_annotation(
        &shown,
        Target::Structure { size: 8 },
        "Scratch",
        &SourceWith::Pick(reading(function)),
    )
    .expect("empty type");
    wb.restructure(&shown, "Scratch", Change::Kind { union: true })
        .expect("union");
    // Without a typed instance there is no slot evidence to propose.
    assert!(wb
        .image_structure(&shown, "Scratch")
        .expect("unbound union")
        .rows
        .is_empty());
    for (part, text) in [(Part::Name, "scratch"), (Part::Type, "union Scratch")] {
        wb.commit_annotation(
            &shown,
            Target::Local {
                function,
                storage,
                part,
            },
            text,
            &SourceWith::Pick(reading(function)),
        )
        .expect("typed slot");
    }
    let view = wb
        .image_structure(&shown, "Scratch")
        .expect("empty union table");
    assert!(
        view.rows.iter().all(|r| r.name.is_none()),
        "{:?}",
        view.rows
    );
    let proposals: Vec<_> = view.rows.iter().flat_map(|r| &r.proposals).collect();
    for (name, ty, size) in [("count", "uint64_t", 8), ("count_", "uint32_t", 4)] {
        let p = proposals
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("{proposals:#?}"));
        assert_eq!((0, size, Some(ty)), (p.offset, p.size, p.ty.as_deref()));
        assert!(
            p.fact.contains("scratch:") && p.fact.contains("slot range"),
            "{p:?}"
        );
    }
    let p = proposals[0];
    wb.restructure(
        &shown,
        "Scratch",
        Change::Member {
            old_name: None,
            name: p.name.clone(),
            size: p.size,
            ty: p.ty.clone(),
            pick: reading(p.at),
        },
    )
    .expect("first proposal taken without inventing a member");
    let taken = wb.image_structure(&shown, "Scratch").expect("member table");
    assert_eq!(1, taken.rows.iter().filter(|r| r.name.is_some()).count());
    assert!(!taken
        .rows
        .iter()
        .flat_map(|r| &r.proposals)
        .any(|other| other.name == p.name && other.ty == p.ty));
}
