// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How the pairs are made of two listings, and what they leave held.

use super::*;
use crate::{settings::Settings, tiny};
use atlas_api::Atlas;
use atlas_measure::identity::body::{of_bytes, Names};
use atlas_measure::identity::{ImageCode, Target};

#[path = "project.rs"]
mod project;

struct Nothing;

impl Names for Nothing {
    fn target(&self, address: u64, _: bool) -> (Target, Option<String>) {
        (Target::Data(atlas_format::identity::Address(address)), None)
    }
    fn import_slot(&self, _: u64) -> bool {
        false
    }
}

fn code(start: u64, bytes: &[u8]) -> ReadCode {
    ReadCode::of(ImageCode {
        name: "libSceInvented.sprx".into(),
        platform: atlas_image::sce::Platform::Ps4,
        exports: BTreeMap::new(),
        functions: 1,
        bodies: BTreeMap::from([(start, of_bytes(bytes, start, &Nothing).unwrap())]),
        not_read: BTreeMap::new(),
        no_extent_exports: Vec::new(),
    })
}

fn at(start: u64, offsets: &[u64]) -> Vec<(u64, InstructionAt)> {
    let insn = |o: &u64| InstructionAt {
        at: hex(start + o),
        insn: "nop".into(),
    };
    offsets.iter().map(|o| (*o, insn(o))).collect()
}

/// A call and a load whose displacements differ are the same instructions, at the same offsets. The
/// control: a jump to the same place in its short and its long form is other code, so instructions
/// of other lengths are never set side by side.
#[test]
fn displacements_keep_the_pairs_and_another_length_is_other_code() {
    // call rel32; mov eax, [rip+disp32]; ret
    let of = |call: u8, load: u8| {
        [
            &[0xe8, call, 1, 0, 0][..],
            &[0x8b, 0x05, load, 2, 0, 0],
            &[0xc3],
        ]
        .concat()
    };
    let (a, b) = (code(0x100, &of(1, 2)), code(0x940, &of(7, 9)));
    let c = crate::same_code::code_there(&a, 0x100, &b, 0x940).unwrap();
    assert!(c.level.is_some());
    assert_eq!(
        vec![0, 5],
        c.differs.iter().map(|d| d.offset).collect::<Vec<_>>()
    );
    // jmp to the ret, two bytes and five.
    let (short, long) = (
        code(0x100, &[0xeb, 0, 0xc3]),
        code(0x100, &[0xe9, 0, 0, 0, 0, 0xc3]),
    );
    let c = crate::same_code::code_there(&short, 0x100, &long, 0x100).unwrap();
    assert_eq!(None, c.level);
}

#[test]
fn listings_that_do_not_line_up_refuse_the_answer() {
    let differs = BTreeSet::from([5]);
    let made = paired(at(0x100, &[0, 5]), at(0x940, &[0, 5]), &differs).unwrap();
    let shown: Vec<_> = made
        .iter()
        .map(|p| (p.here.at.as_str(), p.there.at.as_str(), p.differs))
        .collect();
    assert_eq!(
        vec![("0x100", "0x940", false), ("0x105", "0x945", true)],
        shown
    );
    // The controls: an instruction elsewhere, and one missing.
    assert!(paired(at(0x100, &[0, 5]), at(0x940, &[0, 4]), &differs).is_err());
    assert!(paired(at(0x100, &[0, 5]), at(0x940, &[0]), &differs).is_err());
}

/// What the pairs opened is let go of when another library is asked about. The control: it is held
/// while the library stays, and what the session itself holds is kept.
#[test]
fn what_the_pairs_opened_goes_with_the_library() {
    let settings = Settings::located().unwrap();
    let project = project::build(&settings, project::CHANGES, true);
    let app = tiny::open_both(&project.both, &settings).unwrap();
    let revision = app.revision();
    let f = FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TAKE_REFUSED));
    // The session's own image, opened by its listing.
    app.listing(revision, &f).unwrap();
    let held = || {
        let held = app.held.borrow();
        let there = held.beside.as_ref().map(|b| b.there.len());
        (held.images_held(), there)
    };
    let before = held();
    let first = app.code_pairs(revision, &f, "ps5").unwrap();
    let during = held();
    assert_eq!((2, Some(1)), (during.0 .0.len(), during.1));
    assert_eq!(before.0 .1.len() + 1, during.0 .1.len());
    // Asked again, the same library: nothing more, nothing less.
    assert_eq!(first, app.code_pairs(revision, &f, "ps5").unwrap());
    app.listing(revision, &f).unwrap();
    assert_eq!(during, held());
    let caller = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid(tiny::SET_CALLER));
    app.steps(revision, &caller).unwrap();
    let after = held();
    assert_eq!((&before.0 .0, None), (&after.0 .0, after.1));
    let opened: Vec<_> = during.0 .1.difference(&before.0 .1).collect();
    assert!(before.0 .1.is_subset(&after.0 .1));
    assert!(opened.iter().all(|k| !after.0 .1.contains(*k)));
    // And read again when asked again.
    assert_eq!(first, app.code_pairs(revision, &f, "ps5").unwrap());
}

/// Of the other side's measurement only what its listing needs is kept: which image it is of and
/// where its functions start. The control: the session's own measurement holds the facts.
#[test]
fn the_other_sides_facts_are_not_kept() {
    let settings = Settings::located().unwrap();
    let project = project::build(&settings, project::CHANGES, true);
    let app = tiny::open_both(&project.both, &settings).unwrap();
    let nid = atlas_shared::nid(tiny::TAKE_REFUSED);
    let f = FunctionId::base(tiny::TINY, nid.as_str());
    app.code_pairs(app.revision(), &f, "ps5").unwrap();
    let held = app.held.borrow();
    let own = held.workbench.as_ref().unwrap().session.measured();
    assert!(own["functions"][&nid]["arity"].is_object());
    let there = &held.beside.as_ref().unwrap().there["ps5"].1;
    let kept = there.measured();
    assert!(kept["functions"][&nid]["address"].is_string());
    let mut records = kept["functions"].as_object().unwrap().values();
    assert!(records.all(|r| r.as_object().unwrap().values().all(|v| v.is_string())));
    assert!(kept.get("structures").is_none());
}
