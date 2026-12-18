// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-45, the human-assisted split, over tiny.c built with -DTINY_SPLIT: sceTinySplitsRegister
//! keeps two calls' results one after the other in one register, which decomp merges into one
//! variable; sceTinySplitsSlot uses one stack slot for a size ioctl writes and then for a mode
//! another call is given, its address passed to both. The definitions and the ranges are read
//! from the instructions; a split goes to decomp as a symbol limited by its first-use address, and
//! a slot's ranges are shown by the display only. ⚠ A missing decomp is a failure, never a skip.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use atlas_choices::annotations::{Annotations, Local, Storage};
use atlas_decomp::c::{c_of, given, Pseudo};
use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::effects;
use atlas_decomp::ghidra_facts::Facts;
use atlas_decomp::split;
use atlas_image::ghidra_image::{binary_image, BinaryImage};
use atlas_image::image::{Image, Naming};
use atlas_testkit::{nid, sha256};

const REGISTER: &str = "sceTinySplitsRegister";
const SLOT: &str = "sceTinySplitsSlot";
/// What tiny.c's split functions call by name.
const CALLED: [&str; 2] = ["ioctl", "open"];

fn ghidra() -> Decomp {
    Decomp::at(&atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}")))
}

struct Built {
    raw: Vec<u8>,
    image: BinaryImage,
}

/// tiny.c built with the split functions exported, and its image as decomp reads it.
fn built() -> &'static Built {
    static BUILT: OnceLock<Built> = OnceLock::new();
    BUILT.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let flags = [
            "-DTINY_DEVICE",
            "-DTINY_SPLIT",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ];
        let also = [REGISTER, SLOT, CALLED[0], CALLED[1]];
        let module = atlas_testkit::sce::build_exporting(&dir, &flags, &also)
            .unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(module).expect("tiny.oelf");
        let _ = std::fs::remove_dir_all(dir);
        let naming = Naming {
            names: atlas_testkit::sce::EXPORTS
                .iter()
                .chain(&also)
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        };
        let image = binary_image(&Image::read(raw.clone()).expect("its image"), &naming);
        Built { raw, image }
    })
}

/// The address of the function `name` reads: an export's, or for [`SLOT`] the hidden function the
/// export calls (tiny_split_slot), where the slot is.
fn export(name: &str) -> u64 {
    if name == SLOT {
        let e = effects::of(
            &Image::read(built().raw.clone()).expect("its image"),
            exported(SLOT),
        )
        .expect("effects");
        return e
            .calls
            .iter()
            .find_map(|c| match c.jump {
                Some(atlas_image::image::Jump::Function { address, .. }) => Some(address),
                _ => None,
            })
            .expect("sceTinySplitsSlot calls tiny_split_slot");
    }
    exported(name)
}

fn exported(name: &str) -> u64 {
    let nid = nid(name);
    atlas_image::sce::SceImage::parse(&built().raw)
        .expect("an SCE image")
        .exports
        .iter()
        .find(|e| e.nid == nid && e.is_function)
        .unwrap_or_else(|| panic!("{name} is exported"))
        .address
}

/// The C of `name` with a person's `locals` in annotations/, as a person reads it: decomp's,
/// then [`split::show`].
fn read(name: &str, locals: Vec<Local>) -> Pseudo {
    read_with(
        name,
        Annotations {
            locals,
            ..Annotations::default()
        },
    )
}

fn read_with(name: &str, a: Annotations) -> Pseudo {
    let b = built();
    let at = export(name);
    let facts = Facts::default();
    let g = given(Some(Ok(a)), None, &facts);
    let mut d = Decompiler::new(ghidra());
    let sha = sha256(&b.raw);
    d.open_annotated(
        &sha,
        b.image.clone(),
        Vec::new(),
        BTreeSet::new(),
        g.decomp.clone(),
    );
    let decompiled = d.decompile(&sha, at).unwrap_or_else(|e| panic!("{e}"));
    let mut p = c_of(&decompiled, &facts, &serde_json::json!({}), &g, |_| None);
    let e = effects::of(&Image::read(b.raw.clone()).expect("its image"), at).expect("effects");
    split::show(&mut p, Some(&e), &facts, &g);
    p
}

fn text(p: &Pseudo) -> String {
    p.lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}

fn panel_of(p: &Pseudo, name: &str, variable: &str) -> split::Panel {
    let e = effects::of(
        &Image::read(built().raw.clone()).expect("its image"),
        export(name),
    )
    .expect("effects");
    let (line, token) = p
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text == variable && t.address.is_some())
                .map(|j| (i, j))
        })
        .unwrap_or_else(|| panic!("no use of {variable}:\n{}", text(p)));
    split::panel(p, &e, &Facts::default(), &[], line, token).expect("a panel")
}

fn local(storage: Storage, name: &str, ty: Option<&str>, range: Option<(u64, u64)>) -> Local {
    Local {
        function: 0,
        storage,
        name: name.into(),
        ty: ty.map(str::to_string),
        range,
    }
}

/// The locals of `name`, each its function's.
fn of(name: &str, mut locals: Vec<Local>) -> Vec<Local> {
    for l in &mut locals {
        l.function = export(name);
    }
    locals
}

/// The declarations of the C: its lines of no instruction holding a `;`.
fn declarations(p: &Pseudo) -> Vec<String> {
    p.lines
        .iter()
        .filter(|l| l.addresses.is_empty() && l.text().contains(';'))
        .map(|l| l.text().trim().to_string())
        .collect()
}

/// Criteria 3 and 4 on a register: decomp merges the two calls' results into one variable, and
/// its panel lists two definitions, each a call's result at its own address, each with its two
/// uses as the first argument of fn_be0, each keyed by decomp's own value, so that a split goes to
/// decomp. Split by a name for each, typed apart, the C declares two variables and uses each from
/// its definition on. The control: no split, one declaration.
#[test]
fn a_register_reused_for_two_values_splits_into_two_declarations() {
    let plain = read(REGISTER, Vec::new());
    let c = text(&plain);
    let merged = plain
        .values
        .first()
        .expect("a merged variable")
        .variable
        .clone();
    assert_eq!(2, plain.values.len(), "{c}");
    assert_eq!(
        1,
        declarations(&plain)
            .iter()
            .filter(|d| d.ends_with(&format!("{merged};")))
            .count(),
        "the control: one declaration\n{c}"
    );
    let panel = panel_of(&plain, REGISTER, &merged);
    assert_eq!(2, panel.definitions.len(), "{panel:#?}");
    for d in &panel.definitions {
        assert_eq!("RAX", d.register);
        assert!(d.what.ends_with("()"), "a call's result: {}", d.what);
        assert_eq!(2, d.uses.len(), "{d:?}");
        assert!(d.uses.iter().all(|u| u.what.ends_with(" arg0")), "{d:?}");
        assert!(d.decomp, "decomp keeps it in a register: {d:?}");
        assert!(
            plain.values.iter().any(|v| v.storage == d.key),
            "keyed by decomp's value: {d:?}"
        );
    }
    assert!(panel.definitions[0].at < panel.definitions[1].at);
    assert!(panel.unplaced.is_empty(), "{panel:#?}");

    let key = |i: usize| panel.definitions[i].key.expect("a key");
    let split = read(
        REGISTER,
        of(
            REGISTER,
            vec![
                local(key(0), "handle", Some("int64_t"), None),
                local(key(1), "count", Some("uint64_t"), None),
            ],
        ),
    );
    let c = text(&split);
    let d = declarations(&split);
    assert!(d.iter().any(|l| l.ends_with("handle;")), "{c}");
    assert!(d.iter().any(|l| l.ends_with("count;")), "{c}");
    assert!(!c.contains(&merged), "{c}");
    assert!(c.contains("handle = fn_"), "{c}");
    assert!(c.contains("count = fn_"), "{c}");
    let first = c.find("handle = ").expect("handle");
    let second = c.find("count = ").expect("count");
    assert!(first < second, "each from its definition on:\n{c}");
}

/// A name several definitions share is one variable (criterion 5): decomp is told it once per
/// definition, under names of its own, and the C shows the person's name, declared once. The
/// control: the aliases decomp printed are gone.
#[test]
fn definitions_sharing_a_name_are_declared_once() {
    let plain = read(REGISTER, Vec::new());
    let merged = plain.values[0].variable.clone();
    let panel = panel_of(&plain, REGISTER, &merged);
    let keys: Vec<Storage> = panel
        .definitions
        .iter()
        .map(|d| d.key.expect("a key"))
        .collect();
    let both = read(
        REGISTER,
        of(
            REGISTER,
            keys.iter()
                .map(|k| local(*k, "value", Some("int64_t"), None))
                .collect(),
        ),
    );
    let c = text(&both);
    assert_eq!(
        1,
        declarations(&both)
            .iter()
            .filter(|d| d.ends_with("value;"))
            .count(),
        "{c}"
    );
    assert!(!c.contains(atlas_decomp::c::ALIAS), "{c}");
    assert_eq!(4, c.matches("fn_be0(value,").count(), "{c}");
}

#[test]
fn display_only_register_name_keeps_its_definition_identity_with_omission_control() {
    let plain = read(REGISTER, Vec::new());
    let panel = panel_of(&plain, REGISTER, &plain.values[0].variable);
    let definition = panel
        .definitions
        .iter()
        .find(|d| {
            d.key.is_some()
                && !plain
                    .lines
                    .iter()
                    .flat_map(|l| &l.tokens)
                    .any(|t| t.address.is_some() && t.local == d.key)
        })
        .expect("a definition absent from the merged local's storage");
    let storage = definition.key.unwrap();
    let given = given(
        Some(Ok(Annotations {
            locals: of(REGISTER, vec![local(storage, "display_value", None, None)]),
            ..Default::default()
        })),
        None,
        &Facts::default(),
    );
    let image = Image::read(built().raw.clone()).unwrap();
    let effects = effects::of(&image, export(REGISTER)).unwrap();
    // Keep decomp's merged C: the display must resolve the requested definition itself.
    let mut shown = plain.clone();
    split::show(&mut shown, Some(&effects), &Facts::default(), &given);
    let named: Vec<_> = shown
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter(|t| t.text == "display_value")
        .collect();
    assert!(
        named.iter().any(|t| t.address.is_some()),
        "{}",
        text(&shown)
    );
    assert!(
        named.iter().any(|t| t.address.is_none()),
        "{}",
        text(&shown)
    );
    assert!(
        named
            .iter()
            .all(|t| t.local == Some(storage) && t.local_range.is_none() && t.display.is_some()),
        "{named:?}"
    );

    let mut control = plain;
    split::show(
        &mut control,
        Some(&effects),
        &Facts::default(),
        &Default::default(),
    );
    assert!(!text(&control).contains("display_value"));
    assert!(!control
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .any(|t| { t.address.is_some() && t.local == Some(storage) }));
}

/// Criteria 4 and 6 on a stack slot whose address is passed to calls: its panel lists two ranges,
/// a size ioctl writes (_IOR, 8 bytes: uint64_t) and a mode written as 4 bytes, each with its
/// address span, the calls it is passed to beside. Named, each range's tokens show its name by
/// their instructions, each range is declared under the slot, every token renamed is marked
/// display only, and no line's instructions change. The control: unnamed, the slot alone.
#[test]
fn a_stack_slot_used_twice_shows_two_ranges_by_the_display() {
    let plain = read(SLOT, Vec::new());
    let c = text(&plain);
    let slot = plain
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text.contains("Stack_") && t.address.is_some())
        .unwrap_or_else(|| panic!("a stack slot:\n{c}"))
        .text
        .clone();
    let panel = panel_of(&plain, SLOT, &slot);
    assert!(matches!(panel.storage, Storage::Stack { .. }));
    assert_eq!(2, panel.ranges.len(), "{panel:#?}");
    let (size, mode) = (&panel.ranges[0], &panel.ranges[1]);
    assert_eq!(
        Some("uint64_t"),
        size.inferred.as_ref().map(|(t, _)| t.as_str()),
        "{size:?}"
    );
    assert!(
        size.inferred
            .as_ref()
            .is_some_and(|(_, why)| why.contains("ioctl")),
        "{size:?}"
    );
    assert_eq!(
        Some("uint32_t"),
        mode.inferred.as_ref().map(|(t, _)| t.as_str()),
        "{mode:?}"
    );
    assert!(size.to < mode.from, "{panel:#?}");
    assert_eq!(
        2,
        panel.taken.len(),
        "ioctl and tiny_split_mode take its address: {panel:#?}"
    );
    assert!(panel.taken[0].what.starts_with("ioctl arg2"), "{panel:#?}");

    let storage = panel.storage;
    let named = read(
        SLOT,
        of(
            SLOT,
            vec![
                local(
                    storage,
                    "size",
                    Some("uint64_t"),
                    Some((size.from, size.to)),
                ),
                local(storage, "mode", Some("int32_t"), Some((mode.from, mode.to))),
            ],
        ),
    );
    let c2 = text(&named);
    assert!(c2.contains("ioctl(param_1,0x4008800a,&size)"), "{c2}");
    assert!(c2.contains("(&mode);"), "{c2}");
    let d = declarations(&named);
    assert!(d.iter().any(|l| l.starts_with("uint64_t size;")), "{c2}");
    assert!(d.iter().any(|l| l.starts_with("int32_t mode;")), "{c2}");
    assert!(
        d.iter().any(|l| l.ends_with(&format!("{slot};"))),
        "the slot's own stays:\n{c2}"
    );
    for t in named.lines.iter().flat_map(|l| &l.tokens) {
        if t.text == "size" || t.text == "mode" {
            assert!(
                t.display
                    .as_ref()
                    .is_some_and(|w| w.contains("display only")),
                "{t:?}"
            );
        }
    }
    // The line -> address map stays right: the lines of instructions are the same, in order.
    let addresses = |p: &Pseudo| -> Vec<Vec<u64>> {
        p.lines
            .iter()
            .filter(|l| !l.addresses.is_empty())
            .map(|l| l.addresses.clone())
            .collect()
    };
    assert_eq!(addresses(&plain), addresses(&named));
    // The control.
    assert!(!c.contains("size") && !c.contains("mode"), "{c}");
}

/// A range's name is the display's alone: decomp is never told it, so its C is decomp's. The
/// control: a whole-slot name is told to decomp.
#[test]
fn a_range_is_never_told_to_decomp() {
    let plain = read(SLOT, Vec::new());
    let slot_token = plain
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text.contains("Stack_") && t.address.is_some())
        .expect("a slot")
        .clone();
    let storage = slot_token.local.expect("kept");
    let a = Annotations {
        locals: of(SLOT, vec![local(storage, "size", None, Some((1, 2)))]),
        ..Annotations::default()
    };
    let g = given(Some(Ok(a)), None, &Facts::default());
    assert!(g.decomp.renames.is_empty(), "{:?}", g.decomp.renames);
    assert_eq!(1, g.ranges.len());
    let a = Annotations {
        locals: of(SLOT, vec![local(storage, "size", None, None)]),
        ..Annotations::default()
    };
    let g = given(Some(Ok(a)), None, &Facts::default());
    assert_eq!(1, g.decomp.renames.values().flatten().count());
    let _ = BTreeMap::<u8, u8>::new();
}

/// A single address-taken slot is a real union in decomp, with alternatives of different widths.
/// Without the union annotation neither member appears; removing kind refuses the overlap.
#[test]
fn an_address_taken_slot_is_told_a_union() {
    let plain = read(SLOT, Vec::new());
    let slot = plain
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text.contains("Stack_") && t.address.is_some())
        .expect("a slot");
    assert!(!text(&plain).contains("scratch.size"));
    let doc = serde_json::json!({"structures": [{"id":"str_11009358995380489fb809bbfaeddf0fb6a495d3d1739d817d6b8c14bc6ade4b", "name": "Scratch", "kind": "union", "fields": [
        {"offset": 0, "size": 8, "name": "size", "type": "uint64_t"},
        {"offset": 0, "size": 4, "name": "mode", "type": "uint32_t"}
    ]}]});
    let mut a = Annotations::of(doc.as_object().unwrap());
    a.locals = of(
        SLOT,
        vec![local(
            slot.local.unwrap(),
            "scratch",
            Some("union Scratch"),
            None,
        )],
    );
    let named = read_with(SLOT, a.clone());
    let c = text(&named);
    assert!(c.contains("Scratch scratch;"), "{c}");
    assert!(c.contains("scratch.size"), "{c}");
    assert!(c.contains("scratch.mode"), "{c}");
    let declaration = named
        .lines
        .iter()
        .find(|l| l.text().trim() == "Scratch scratch;")
        .unwrap()
        .clone();
    let mut twice = named.clone();
    twice.lines.push(declaration);
    let g = given(Some(Ok(a.clone())), None, &Facts::default());
    let mut control = twice.clone();
    split::show(&mut control, None, &Facts::default(), &Default::default());
    assert_eq!(
        2,
        control
            .lines
            .iter()
            .filter(|l| l.text().trim() == "Scratch scratch;")
            .count()
    );
    split::show(&mut twice, None, &Facts::default(), &g);
    assert_eq!(
        1,
        twice
            .lines
            .iter()
            .filter(|l| l.text().trim() == "Scratch scratch;")
            .count()
    );
    let Storage::Stack { offset } = slot.local.unwrap() else {
        panic!("a stack slot")
    };
    let mut overlap = a.clone();
    overlap.locals.extend(of(
        SLOT,
        vec![local(
            Storage::Stack { offset: offset + 4 },
            "other",
            Some("uint32_t"),
            None,
        )],
    ));
    assert!(given(Some(Ok(overlap)), None, &Facts::default())
        .notes
        .iter()
        .any(|n| n.contains("overlaps")));
    let mut separate = a.clone();
    separate.locals.extend(of(
        SLOT,
        vec![local(
            Storage::Stack { offset: offset + 8 },
            "other",
            Some("uint32_t"),
            None,
        )],
    ));
    assert!(!given(Some(Ok(separate)), None, &Facts::default())
        .notes
        .iter()
        .any(|n| n.contains("overlaps")));
    a.structures[0].union = false;
    let refused = text(&read_with(SLOT, a));
    assert!(
        !refused.contains("scratch.size") && !refused.contains("scratch.mode"),
        "{refused}"
    );
}
