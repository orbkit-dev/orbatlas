// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How the pairs are made of two listings, and what they leave held.

use super::*;
use crate::{settings::Settings, tiny};
use atlas_api::Atlas;
use atlas_measure::identity::body::{of_bytes, Names};
use atlas_measure::identity::Target;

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

fn code(start: u64, bytes: &[u8]) -> ImageCode {
    ImageCode {
        name: "libSceInvented.sprx".into(),
        platform: atlas_image::sce::Platform::Ps4,
        exports: BTreeMap::new(),
        functions: 1,
        bodies: BTreeMap::from([(start, of_bytes(bytes, start, &Nothing).unwrap())]),
        not_read: BTreeMap::new(),
        no_extent_exports: Vec::new(),
    }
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
    let (_dir, both) = project::build(&settings, project::CHANGES, true);
    let app = tiny::open_both(&both, &settings).unwrap();
    let revision = app.revision();
    let f = FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TAKE_REFUSED));
    // The session's own image, opened by its listing.
    app.listing(revision, &f).unwrap();
    let held = || {
        let h = app.held.borrow().holds(tiny::TINY, "ps5");
        (h.codes, h.images, h.across, h.documents)
    };
    let before = held();
    let first = app.code_pairs(revision, &f, "ps5").unwrap();
    let during = held();
    assert_eq!(2, during.0.len());
    assert_eq!(before.1.len() + 1, during.1.len());
    assert!(before.2.is_none() && during.2.is_some());
    assert!(during.3.len() > before.3.len());
    // Asked again, the same library: nothing more, nothing less.
    assert_eq!(first, app.code_pairs(revision, &f, "ps5").unwrap());
    app.listing(revision, &f).unwrap();
    assert_eq!(during, held());
    let caller = FunctionId::base(tiny::TINY_CALLER, atlas_shared::nid(tiny::SET_CALLER));
    app.steps(revision, &caller).unwrap();
    let after = held();
    assert_eq!((&before.0, &before.2), (&after.0, &after.2));
    assert!(
        before.1.is_subset(&after.1)
            && during.1.difference(&before.1).all(|k| !after.1.contains(k))
    );
    assert!(during.3.difference(&before.3).all(|d| !after.3.contains(d)));
    assert!(app.held.borrow().beside.is_none());
    // And read again when asked again.
    assert_eq!(first, app.code_pairs(revision, &f, "ps5").unwrap());
}
