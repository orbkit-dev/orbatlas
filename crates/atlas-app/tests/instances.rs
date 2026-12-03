// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-40: a structure is a type, and many globals are instances of it, each with its own name.
//! Over instances.c's module (two MibCaches, as libkernel's fn_16ff0 fills two sysctl MIB caches),
//! measured by the ingest and read by the pinned decomp: the structure laid over the first and its
//! fields named; the variable given its own name; the second proposed as an instance of it from
//! its accesses, and placed; the C shows both by their own names with the structure's fields, and
//! what each name field points at after `.name`; the file saved holds the structure once and two
//! instances, and the check accepts it. The controls: an instance where the structure does not fit
//! the accesses is refused; a buffer accessed otherwise is proposed no instance. ⚠ A missing decomp
//! or toolchain is a failure, never a skip.

mod support;

use std::path::{Path, PathBuf};
use std::time::Instant;

use atlas_app::code::Code;
use atlas_app::workbench::global_names::Takes;
use atlas_app::workbench::{On, Shown, Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_shared::nid;
use serde_json::json;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const IMAGE: &str = "libSceInstances.sprx";
const SIZE: u64 = 0x38;

/// instances.c's module placed in a module cache under `dir`, and its measurement.
fn placed(dir: &Path) -> serde_json::Value {
    let module =
        support::sce_module::build_instances(&dir.join("build")).expect("instances.c builds");
    let placed = dir.join("ps4/firmware/1.00/system/common/lib").join(IMAGE);
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceInstances".into(),
        firmware: Some("1.00".into()),
        source_path: Some(format!("/system/common/lib/{IMAGE}")),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&placed, &options).expect("ingests")
}

/// A workbench over `measured` with annotations/ under `dir`, the exports known by name.
fn workbench(dir: &Path, measured: &serde_json::Value) -> Workbench {
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceInstances.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured.clone(), None)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let known = atlas_testkit::sce::INSTANCES_EXPORTS
        .iter()
        .map(|n| (nid(n), n.to_string()))
        .collect();
    let code = Code::open(dir, session.measured())
        .with_names(known)
        .with_ghidra(support::settings().decomp);
    Workbench::new(session).with_code(code)
}

/// Where the two caches begin: the addresses sceInstancesInit reads 8 bytes at, in order.
fn caches(measured: &serde_json::Value) -> (u64, u64) {
    let init = measured["functions"][nid("sceInstancesInit")]["address"].clone();
    let mut at: Vec<u64> = measured["globals"]["addresses"]
        .as_array()
        .expect("globals measured")
        .iter()
        .filter(|a| {
            a["accesses"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|x| x["function"] == init && x["access"] == "read" && x["width"] == 8)
        })
        .filter_map(|a| {
            a["address"]
                .as_str()
                .and_then(atlas_choices::names::parse_address)
        })
        .collect();
    at.sort_unstable();
    assert_eq!(2, at.len(), "two names read: {at:x?}");
    assert_eq!(SIZE, at[1] - at[0], "the caches lie one after the other");
    (at[0], at[1])
}

fn c(wb: &Workbench, shown: &Shown) -> String {
    atlas_app::code::c_text(wb.c(shown), None).join("\n")
}

/// `text` typed for `target`, and the reading offered for the source it asks for next.
fn named(wb: &mut Workbench, shown: &Shown, target: Target, text: &str) {
    let on = On::Code(shown);
    let (then, offered) = wb
        .commit(on, target, text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .then
        .expect("a source is asked for");
    wb.commit(on, then, &offered).expect("sourced");
}

fn reading(wb: &Workbench, shown: &Shown) -> serde_json::Map<String, serde_json::Value> {
    let at = wb
        .code_lines(shown)
        .unwrap()
        .iter()
        .find_map(|line| line.address)
        .unwrap();
    json!({"kind": "reading", "image": IMAGE, "at": format!("{at:#x}")})
        .as_object()
        .expect("an object")
        .clone()
}

/// The first token of the C shown naming `address`: its line and its index.
fn token_of(wb: &Workbench, shown: &Shown, address: u64) -> (usize, usize) {
    let p = wb.decompile(shown).expect("the C");
    p.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.global == Some(address))
                .map(|j| (i, j))
        })
        .unwrap_or_else(|| panic!("no token of {address:#x}: {}", c(wb, shown)))
}

#[test]
fn two_globals_are_instances_of_one_structure_each_with_its_own_name() {
    let dir = std::env::temp_dir().join(format!("atlas-app-instances-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _s = Scratch(dir.clone());
    let measured = placed(&dir);
    let (total, avail) = caches(&measured);
    let mut wb = workbench(&dir, &measured);
    let shown = wb
        .shown("libSceInstances", &nid("sceInstancesInit"))
        .expect("listed");
    let before = c(&wb, &{
        wb.decompile(&shown).expect("the C");
        shown.clone()
    });
    assert!(before.contains("Ram"), "{before}");

    // The structure over the first, named as its type, and its fields: the name, the count, the MIB.
    named(
        &mut wb,
        &shown,
        Target::Global {
            at: total,
            size: SIZE,
        },
        "MibCache",
    );
    for (offset, size, name) in [(0, 8, "name"), (8, 4, "count"), (0xc, 44, "mib")] {
        let field = Target::GlobalField {
            at: total,
            offset,
            size,
            part: Part::Name,
        };
        named(&mut wb, &shown, field, name);
    }
    // Its variable given a name of its own, the structure kept.
    let message = wb
        .place_instance(
            &shown,
            total,
            "MibCache",
            "budget_total",
            1,
            &reading(&wb, &shown),
        )
        .expect("renamed");
    assert!(message.contains("an instance of MibCache"), "{message}");
    assert_eq!(
        Some(("budget_total".to_string(), "MibCache".to_string(), 1)),
        wb.session.instance(total)
    );

    // The second, selected in the C, is proposed an instance of MibCache from its accesses.
    let (line, token) = token_of(&wb, &shown, avail);
    let p = wb.global_target(&shown, line, token).expect("a proposal");
    assert_eq!(
        vec![("MibCache".to_string(), SIZE, 3)],
        p.structures,
        "the structures a global may be an instance of"
    );
    let proposed = p
        .names
        .iter()
        .find(|n| matches!(n.takes, Takes::Instance { .. }))
        .unwrap_or_else(|| panic!("no instance proposed: {:?}", p.names));
    assert_eq!(
        Takes::Instance {
            at: avail,
            structure: "MibCache".into(),
            count: 1
        },
        proposed.takes
    );
    assert!(
        proposed.fact.starts_with("an instance of MibCache?")
            && proposed.fact.contains(&nid("sceInstancesInit"))
            && proposed.fact.contains("budget_total"),
        "{}",
        proposed.fact
    );
    // The control: four bytes on, the structure does not fit the accesses: refused, nothing laid.
    let refused = wb
        .place_instance(
            &shown,
            avail + 4,
            "MibCache",
            "budget_off",
            1,
            &reading(&wb, &shown),
        )
        .expect_err("does not fit");
    assert!(
        format!("{refused:?}").contains("access-across-the-range"),
        "{refused:?}"
    );
    assert_eq!(None, wb.session.instance(avail + 4));
    // Taken: one edit, timed.
    let started = Instant::now();
    wb.place_instance(
        &shown,
        avail,
        "MibCache",
        "budget_avail",
        1,
        &reading(&wb, &shown),
    )
    .expect("placed");
    let placed_in = started.elapsed();
    let started = Instant::now();
    wb.decompile(&shown).expect("the C again");
    println!(
        "ATL-40: an instance placed in {placed_in:?}, the C read again in {:?}",
        started.elapsed()
    );

    // Both by their own names, each with the structure's fields, what each name points at after
    // `.name`, and each field token the address it names.
    let text = c(&wb, &shown);
    println!("{text}");
    for (variable, string) in [
        ("budget_total", "vm.budget.total"),
        ("budget_avail", "vm.budget.avail"),
    ] {
        assert!(
            text.contains(&format!("{variable}✎.name✎ /* → \"{string}\" */")),
            "{variable}: {text}"
        );
        assert!(text.contains(&format!("{variable}✎.count✎")), "{text}");
        assert!(
            !text.contains(&format!("{variable}✎ /* →")),
            "the comment follows the field: {text}"
        );
    }
    assert!(!text.contains("MibCache✎."), "{text}");
    let p = wb.decompile(&shown).expect("the C");
    let tokens: Vec<_> = p.lines.iter().flat_map(|l| &l.tokens).collect();
    for address in [total + 8, avail + 8] {
        assert!(
            tokens
                .iter()
                .any(|t| t.text == "count" && t.person && t.global == Some(address)),
            "{address:#x}: {text}"
        );
    }
    // The type decomp is told once, under a name of its own here: no variable is named MibCache.
    let card = wb.type_described(&shown, "MibCache").expect("described");
    assert!(card.is_some(), "MibCache is described");

    // The control: a buffer read as two ints is proposed no instance of MibCache.
    let peek = wb
        .shown("libSceInstances", &nid("sceInstancesPeek"))
        .expect("listed");
    let p = wb.decompile(&peek).expect("the C");
    let (line, token) = p
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.global.is_some())
                .map(|j| (i, j))
        })
        .expect("the buffer");
    let none = wb.global_target(&peek, line, token).expect("a proposal");
    assert!(
        !none
            .names
            .iter()
            .any(|n| matches!(n.takes, Takes::Instance { .. })),
        "{:?}",
        none.names
    );

    // Saved: the structure once, two instances of it, each its own name; the check accepts it.
    let saved = wb.save(&[]);
    let file = dir.join("annotations/ps4/1.00/libSceInstances.yaml");
    let written =
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}: {}", saved.message));
    assert_eq!(
        1,
        written.matches("\"name\":\"MibCache\"").count(),
        "{written}"
    );
    assert_eq!(
        2,
        written.matches("\"type\":\"MibCache\"").count(),
        "{written}"
    );
    assert!(!written.contains("\"structure\":"), "{written}");
    let doc = atlas_choices::annotations::read(&written).expect("reads");
    let report = atlas_choices::annotations::check(&doc, Some(&measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

/// ATL-59.21: Module state proposes padding for the bytes no field claims and no code touches.
/// MibCache laid over the first cache with its MIB as `int32_t [10]` (libkernel's SysctlMibCache
/// is so) leaves +0x34 to +0x38, which no access through either instance touches and which round
/// +0x34 up to the structure's 56 bytes, a multiple of 8: proposed as `uint8_t [4]` under its
/// mechanical name, its source the measurement; taken in one edit, saved, and the check accepts
/// it, filler beginning where no access began (decision-21). The controls: the gaps the code
/// touches propose no padding, and a named `int32_t` there is refused by the check.
#[test]
fn bytes_no_code_touches_are_proposed_as_padding_and_the_check_takes_them() {
    use atlas_app::workbench::structures::Change;
    let dir = std::env::temp_dir().join(format!("atlas-app-padding-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _s = Scratch(dir.clone());
    let measured = placed(&dir);
    let (total, avail) = caches(&measured);
    let mut wb = workbench(&dir, &measured);
    let shown = wb
        .shown("libSceInstances", &nid("sceInstancesInit"))
        .expect("listed");
    named(
        &mut wb,
        &shown,
        Target::Global {
            at: total,
            size: SIZE,
        },
        "MibCache",
    );
    for (offset, size, name) in [(0, 8, "name"), (8, 4, "count"), (0xc, 40, "mib")] {
        let field = Target::GlobalField {
            at: total,
            offset,
            size,
            part: Part::Name,
        };
        named(&mut wb, &shown, field, name);
    }
    wb.place_instance(
        &shown,
        avail,
        "MibCache",
        "budget_avail",
        1,
        &reading(&wb, &shown),
    )
    .expect("placed");
    let view = wb.image_structure(&shown, "MibCache").expect("its table");
    let padding: Vec<_> = view
        .rows
        .iter()
        .flat_map(|r| &r.proposals)
        .filter(|p| p.padding.is_some())
        .collect();
    assert_eq!(1, padding.len(), "{:#?}", view.rows);
    let p = padding[0].clone();
    assert_eq!(
        (0x34, 4, "pad_34", Some("uint8_t [4]"), Some(8)),
        (
            p.offset,
            p.size,
            p.name.as_str(),
            p.ty.as_deref(),
            p.padding
        )
    );
    // The control: every gap the code touches proposes fields, never padding.
    assert!(view
        .rows
        .iter()
        .filter(|r| r.name.is_none() && !r.accesses.is_empty())
        .all(|r| r.proposals.iter().all(|p| p.padding.is_none())));

    // The control of the check: a named int32_t where no access began is refused.
    let at = |name: &str, ty: &str, pick: serde_json::Value| Change::Field {
        offset: 0x34,
        size: 4,
        name: name.into(),
        ty: Some(ty.into()),
        pick: pick.as_object().expect("a pick").clone(),
    };
    let refused = wb
        .restructure(
            &shown,
            "MibCache",
            at(
                "spare",
                "int32_t",
                serde_json::Value::Object(reading(&wb, &shown)),
            ),
        )
        .expect_err("no access began there");
    assert_eq!(Some("+0x34"), refused.field.as_deref());
    assert!(
        refused.message.contains("field-not-at-an-access-start"),
        "{}",
        refused.message
    );

    // The control of the source: a measurement backs no name of a person's choosing.
    let chosen = wb
        .restructure(
            &shown,
            "MibCache",
            at(
                "pad",
                "uint8_t [4]",
                json!({"kind": "measurement", "fact": p.fact}),
            ),
        )
        .expect_err("a measurement names nothing");
    assert_eq!(Some("kind"), chosen.field.as_deref(), "{}", chosen.message);

    // Taken as proposed: one edit, its source the measurement.
    wb.restructure(
        &shown,
        "MibCache",
        at(
            &p.name,
            "uint8_t [4]",
            json!({"kind": "measurement", "fact": p.fact}),
        ),
    )
    .expect("padding taken");
    let taken = wb.image_structure(&shown, "MibCache").expect("its table");
    assert!(taken.faults.is_empty(), "{:?}", taken.faults);
    assert!(taken
        .rows
        .iter()
        .all(|r| r.proposals.iter().all(|p| p.padding.is_none())));
    let saved = wb.save(&[]);
    let file = dir.join("annotations/ps4/1.00/libSceInstances.yaml");
    let written =
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}: {}", saved.message));
    assert!(written.contains("\"name\":\"pad_34\""), "{written}");
    let doc = atlas_choices::annotations::read(&written).expect("reads");
    let report = atlas_choices::annotations::check(&doc, Some(&measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

/// ATL-92: every proposed element must exclude loaded pointers, even after array expansion.
#[test]
fn instance_suggestions_exclude_neighbouring_pointers_in_each_element() {
    use atlas_app::pointer_access::{Access, Direction};

    let dir = std::env::temp_dir().join(format!("atlas-instance-pointers-{}", std::process::id()));
    let _s = Scratch(dir.clone());
    let mut measured = placed(&dir);
    let (total, avail) = caches(&measured);
    // A third copy of the second cache's synthetic cross-references permits array expansion.
    let extra: Vec<_> = measured["globals"]["addresses"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| {
            let at = atlas_choices::names::parse_address(a["address"].as_str()?)?;
            (avail..avail + SIZE).contains(&at).then(|| {
                let mut a = a.clone();
                a["address"] = format!("{:#x}", at + SIZE).into();
                a
            })
        })
        .collect();
    measured["globals"]["addresses"]
        .as_array_mut()
        .unwrap()
        .retain(|a| {
            atlas_choices::names::parse_address(a["address"].as_str().unwrap()).unwrap()
                < avail + SIZE
        });
    measured["globals"]["addresses"]
        .as_array_mut()
        .unwrap()
        .extend(extra);
    let mut wb = workbench(&dir, &measured);
    let shown = wb
        .shown("libSceInstances", &nid("sceInstancesInit"))
        .unwrap();
    named(
        &mut wb,
        &shown,
        Target::Global {
            at: total,
            size: SIZE,
        },
        "MibCache",
    );
    for (offset, size, name) in [(0, 8, "name"), (8, 4, "count"), (0xc, 44, "mib")] {
        named(
            &mut wb,
            &shown,
            Target::GlobalField {
                at: total,
                offset,
                size,
                part: Part::Name,
            },
            name,
        );
    }
    let propose = |pointers: &[Access]| {
        wb.session
            .instance_proposals(&measured, avail, pointers, IMAGE)
            .into_iter()
            .filter_map(|p| match p.takes {
                Takes::Instance { at, count, .. } if at == avail => Some(count),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(vec![2], propose(&[]), "control: both in-place elements fit");
    let pointer = |global| Access {
        global,
        loaded_at: 0x2000,
        function: 0x2000,
        at: 0x2007,
        offset: 0x18,
        width: 8,
        direction: Direction::Read,
    };
    assert!(
        propose(&[pointer(avail + 8)]).is_empty(),
        "a neighbouring pointer cannot become a field"
    );
    assert_eq!(
        vec![1],
        propose(&[pointer(avail + SIZE + 8)]),
        "array expansion stops before the pointer"
    );
    assert_eq!(
        vec![2],
        propose(&[pointer(avail + 2 * SIZE)]),
        "control: a pointer past the array does not exclude it"
    );
}
