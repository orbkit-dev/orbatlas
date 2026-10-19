// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Classes of the same code (ATL-100.4, decision-31; layout (e), ATL-100.5): over the identity
//! images (ATL-100.1) in both layouts, each known function's copy found at the level its
//! references allow, the fixed point following the helpers, the floor counted, an ambiguous class
//! said, the classes written once with their first member an export, and nothing depending on the
//! order of the images; and over bodies made here, the fixed point's bound. Each check with its
//! control. Every value is invented.

#[path = "support/identity.rs"]
#[allow(dead_code)]
mod support;

use std::collections::BTreeMap;

use atlas_format::identity::{Address, Class, ClassCounts, ClassList, Difference, Function, Level};
use atlas_image::sce::Platform;
use atlas_measure::identity::{classes, Body, Classes, ImageCode, Reference, Target};
use atlas_shared::nid;
use support::{pair, Built, LAYOUTS};

/// The level of `b`'s function `name` (the 2nd image) against `a`'s (the 1st), and the references
/// that keep it from the level above, each `here` b's target and `there` a's.
fn level(c: &Classes, a: &Built, b: &Built, name: &str, of: &str) -> (Level, Vec<Difference>) {
    c.level_of(1, b.at(name), 0, a.at(of))
        .unwrap_or_else(|| panic!("{name} and {of} are not of one shape"))
}

fn listed(classes: &Classes, index: usize, at: u64) -> Option<Function> {
    classes
        .listed(index)
        .into_iter()
        .find(|l| l.start == Address(at))
}

/// The class the function at `at` of the `index`th image is written in.
fn class(c: &Classes, index: usize, at: u64) -> Class {
    let id = c.class_of(index, at).expect("in a class");
    c.class_list()
        .into_iter()
        .find(|k| k.id == id)
        .expect("the class is written")
}

/// identity_b's copy of identity_mix, moved behind its padding and not exported, is identical to
/// identity_a's export, the first member of their class, which names it; and so are its copies of
/// identity_measure (the same import), identity_greet (a string of the same text) and
/// identity_via (the same export, by NID). The control: identity_via_other, calling another
/// export, is the same instructions only, each differing call listed with both targets.
#[test]
fn a_static_copy_is_identical_across_images() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        for name in [
            "identity_mix",
            "identity_measure",
            "identity_greet",
            "identity_via",
        ] {
            let (l, differs) = level(&c, &a, &b, name, name);
            assert_eq!(l, Level::Identical, "{layout} {name}: {differs:?}");
            assert!(differs.is_empty(), "{layout} {name}");
            let k = class(&c, 1, b.at(name));
            assert_eq!(k.first.image, "identity_a.sprx", "{layout} {name}");
            assert_eq!(k.first.at, Address(a.at(name)), "{layout} {name}");
            assert_eq!(k.first.nids, vec![nid(name)], "{layout} {name}");
            let l = listed(&c, 1, b.at(name)).expect("listed");
            assert_eq!(l.class, Some(k.id), "{layout} {name}");
            assert_eq!(l.level, None, "{layout} {name}: identical writes no level");
            assert!(l.differs.is_empty(), "{layout} {name}");
        }
        let (l, differs) = level(&c, &a, &b, "identity_via_other", "identity_via");
        assert_eq!(l, Level::SameInstructions, "{layout}: {differs:?}");
        assert_eq!(differs.len(), 2, "{layout}: {differs:?}");
        for d in &differs {
            assert_eq!(
                d.here,
                Target::Export {
                    nids: vec![nid("identity_callee_other")],
                    address: Address(b.at("identity_callee_other"))
                },
                "{layout}"
            );
            assert_eq!(
                d.there,
                Target::Export {
                    nids: vec![nid("identity_callee")],
                    address: Address(a.at("identity_callee"))
                },
                "{layout}"
            );
        }
    }
}

/// identity_measure_other calls identity_len where identity_a's identity_measure calls strlen:
/// the same instructions, not the same references, both calls listed. The control: identity_b's
/// identity_measure, which calls strlen, is identical.
#[test]
fn an_import_named_differently_is_not_same_references() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let (l, differs) = level(&c, &a, &b, "identity_measure_other", "identity_measure");
        assert_eq!(l, Level::SameInstructions, "{layout}");
        assert!(
            differs.iter().all(
                |d| matches!(&d.here, Target::Import { nid: n, .. } if *n == nid("identity_len"))
                    && matches!(&d.there, Target::Import { nid: n, .. } if *n == nid("strlen"))
            ),
            "{layout}: {differs:?}"
        );
        assert_eq!(differs.len(), 2, "{layout}");
        // As its file writes it: the level and the differences against the first member.
        let f = listed(&c, 1, b.at("identity_measure_other")).expect("listed");
        assert_eq!(f.level, Some(Level::SameInstructions), "{layout}");
        assert_eq!(f.differs, differs, "{layout}");
        let (l, _) = level(&c, &a, &b, "identity_measure", "identity_measure");
        assert_eq!(l, Level::Identical, "{layout}");
    }
}

/// identity_b's identity_count touches its own global: across images a datum is never the same,
/// so the copy is the same references, the two accesses listed as data. The control: in
/// identity_a, identity_count_alias touches identity_count's own global and is identical to it.
#[test]
fn a_global_keeps_it_from_identical_across_images() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let (l, differs) = level(&c, &a, &b, "identity_count", "identity_count");
        assert_eq!(l, Level::SameReferences, "{layout}");
        assert_eq!(differs.len(), 2, "{layout}: {differs:?}");
        assert!(
            differs
                .iter()
                .all(|d| matches!((&d.here, &d.there), (Target::Data(_), Target::Data(_)))),
            "{layout}: {differs:?}"
        );
        let alias = c
            .level_of(0, a.at("identity_count_alias"), 0, a.at("identity_count"))
            .expect("one shape");
        assert_eq!(alias.0, Level::Identical, "{layout}: {alias:?}");
        // The alias is no export, and is listed in the export's class, identical to it.
        let l = listed(&c, 0, a.at("identity_count_alias")).expect("listed");
        assert!(l.exported.is_empty(), "{layout}");
        assert_eq!(l.class, c.class_of(0, a.at("identity_count")), "{layout}");
        assert_eq!(l.level, None, "{layout}");
    }
}

/// A string is compared by its text: identity_b's identity_greet passes "identity says hello" at
/// another address and is identical; the control: identity_greet_other passes another text and
/// is the same references, the string listed with both targets.
#[test]
fn a_string_is_compared_by_its_text() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let (l, differs) = level(&c, &a, &b, "identity_greet_other", "identity_greet");
        assert_eq!(l, Level::SameReferences, "{layout}");
        assert!(
            matches!(&differs[..], [Difference { here: h @ Target::String(_), there: t @ Target::String(_), .. }]
                if b.body("identity_greet_other").text(h) == Some("identity says other")
                    && a.body("identity_greet").text(t) == Some("identity says hello")),
            "{layout}: {differs:?}"
        );
    }
}

/// identity_outer calls identity_helper, which nothing exports: identity_b's copy calls its own
/// copy of the helper, the two helpers are one class, so the outer functions are identical. The
/// control: identity_outer_other calls a helper of other code, and is the same references only.
#[test]
fn the_fixed_point_follows_helpers() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let (l, _) = level(&c, &a, &b, "identity_outer", "identity_outer");
        assert_eq!(l, Level::Identical, "{layout}");
        let (l, differs) = level(&c, &a, &b, "identity_outer_other", "identity_outer");
        assert_eq!(l, Level::SameReferences, "{layout}: {differs:?}");
        assert!(
            differs.iter().all(|d| d.here
                == Target::Function(Address(b.at("identity_helper_other")))
                && d.there == Target::Function(Address(a.at("identity_helper")))),
            "{layout}: {differs:?}"
        );
        // Within identity_b the two outer functions call two helpers: the same references.
        let within = c
            .level_of(1, b.at("identity_outer_other"), 1, b.at("identity_outer"))
            .expect("one shape");
        assert_eq!(within.0, Level::SameReferences, "{layout}");
        // A helper nothing exports, in no class with an export, is in no class written.
        assert_eq!(c.class_of(1, b.at("identity_helper")), None, "{layout}");
        assert!(listed(&c, 1, b.at("identity_helper")).is_none(), "{layout}");
    }
}

/// Bodies under the floor are counted by length and not listed, although their copies are there
/// (identity_zero, identity_floor15, identity_floor3); the control: identity_floor16, at the
/// floor, is listed with its copy.
#[test]
fn a_short_function_is_counted_not_listed() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        for name in ["identity_zero", "identity_floor15", "identity_floor3"] {
            assert!(listed(&c, 1, b.at(name)).is_none(), "{layout} {name}");
            assert!(listed(&c, 0, a.at(name)).is_none(), "{layout} {name}");
            assert_eq!(c.class_of(1, b.at(name)), None, "{layout} {name}");
        }
        let l = listed(&c, 1, b.at("identity_floor16")).expect("listed");
        assert!(l.class.is_some() && l.level.is_none(), "{layout}: {l:?}");
        let counts = c.counts(1).expect("an image");
        let short: u64 = counts.short_by_length.values().sum();
        assert_eq!(short, counts.short, "{layout}");
        let under = b.code.bodies.values().filter(|x| x.under_floor()).count() as u64;
        assert_eq!(short, under, "{layout}: {counts:?}");
        let by = |k: &str| counts.short_by_length[k];
        assert!(by("0-7") >= 1 && by("8-15") >= 1, "{layout}: {counts:?}");
        assert!(by("16-31") >= 1, "{layout}: identity_floor3, {counts:?}");
        assert_eq!(counts.short_by_length.len(), 8, "{layout}: every bucket");
        assert_eq!(counts.read, b.code.bodies.len() as u64, "{layout}");
        assert_eq!(counts.listed, c.listed(1).len() as u64, "{layout}");
    }
}

/// identity_a exports one body under two names: its class names two NID sets, and so an
/// ambiguous match, said where the class is written. The control: identity_mix's class names one.
#[test]
fn an_ambiguous_class_says_how_many() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let twin = class(&c, 1, b.at("identity_twin"));
        assert_eq!(twin.nid_sets, 2, "{layout}: {twin:?}");
        assert_eq!(
            c.class_of(0, a.at("identity_twin_one")),
            Some(twin.id),
            "{layout}"
        );
        assert_eq!(class(&c, 1, b.at("identity_mix")).nid_sets, 1, "{layout}");
    }
}

/// A function that is only a jump is listed with where it goes, whatever its length; the
/// controls: `jmp *%rdi` and a call followed by a return are not listed.
#[test]
fn a_function_that_only_jumps_is_listed() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        for name in [
            "identity_jumps_internal",
            "identity_jumps_export",
            "identity_jumps_plt",
            "identity_jumps_slot",
        ] {
            let l = listed(&c, 0, a.at(name)).expect("listed");
            assert!(l.jump_only.is_some(), "{layout} {name}");
        }
        for name in ["identity_jumps_register", "identity_calls"] {
            assert!(listed(&c, 0, a.at(name)).is_none(), "{layout} {name}");
        }
    }
}

/// Every class is written once: its first member an export, first by image and address among the
/// class's exports; every other member once, at its level against the first, which is the level
/// its own image's listing says; the ids the classes' places. The control: a class with its first
/// member made another export of it is no longer in atlas-format's order.
#[test]
fn every_class_is_written_once_against_its_first_member() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let list = c.class_list();
        assert!(!list.is_empty(), "{layout}");
        let index = |name: &str| images.iter().position(|i| i.name == name).unwrap();
        for (i, k) in list.iter().enumerate() {
            assert_eq!(k.id, i as u64, "{layout}");
            assert!(!k.first.nids.is_empty(), "{layout}: {k:?}");
            for (m, at) in k.members() {
                let f = listed(&c, index(&m.image), m.at.0).expect("a member is listed");
                assert_eq!(f.class, Some(k.id), "{layout}");
                match at {
                    None => assert_eq!(f.level, None, "{layout}: the first"),
                    Some(Level::Identical) => assert_eq!(f.level, None, "{layout}"),
                    Some(l) => assert_eq!(f.level, Some(l), "{layout}"),
                }
                if !m.nids.is_empty() {
                    assert!(m.key() >= k.first.key(), "{layout}: {k:?}");
                }
            }
        }
        let mut record = ClassList {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            method: "m".into(),
            assumes: "a".into(),
            task: "ATL-100.5".into(),
            counts: ClassCounts {
                images: 2,
                classes: 0,
                members: 0,
            },
            classes: list.clone(),
            rest: Default::default(),
        };
        record.sort();
        assert_eq!(record.classes, list, "{layout}: in the file's order");
        let value = record.to_value().unwrap();
        assert_eq!(
            atlas_format::validate::check_classes(&value),
            Vec::new(),
            "{layout}"
        );
        // The control: the twin's class, its first member swapped for its other export.
        let mut swapped = record.clone();
        let twin = c.class_of(0, a.at("identity_twin_one")).unwrap() as usize;
        let k = &mut swapped.classes[twin];
        let other = k
            .identical
            .iter()
            .position(|m| !m.nids.is_empty())
            .expect("the twin's other export");
        std::mem::swap(&mut k.first, &mut k.identical[other]);
        assert!(
            !atlas_format::validate::check_classes(&swapped.to_value().unwrap()).is_empty(),
            "{layout}"
        );
    }
}

/// Every image's listing as image name → listing, and the classes.
fn by_name(images: &[ImageCode]) -> (BTreeMap<String, Vec<Function>>, Vec<Class>) {
    let c = classes(images);
    (
        images
            .iter()
            .enumerate()
            .map(|(i, img)| (img.name.clone(), c.listed(i)))
            .collect(),
        c.class_list(),
    )
}

/// The images given in two orders list the same and write the same classes (the order is the
/// control).
#[test]
fn the_result_does_not_depend_on_image_order() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let ab = by_name(&[a.code.clone(), b.code.clone()]);
        let ba = by_name(&[b.code.clone(), a.code.clone()]);
        assert!(ab.0.values().all(|l| !l.is_empty()), "{layout}");
        assert!(!ab.1.is_empty(), "{layout}");
        assert_eq!(ab, ba, "{layout}");
    }
}

/// One platform's images are classed together and two platforms' never: identity_b on PS5 is no
/// copy of identity_a on PS4 (decision-31 point 7); the control: identity_b on PS4 is.
#[test]
fn two_platforms_are_not_classed_together() {
    let (a4, b4) = pair(false);
    let (_, b5) = pair(true);
    let mixed = [a4.code.clone(), b5.code.clone()];
    let c = classes(&mixed);
    assert_eq!(c.class_of(1, b5.at("identity_mix")), None);
    assert!(c
        .level_of(1, b5.at("identity_mix"), 0, a4.at("identity_mix"))
        .is_none());
    let one = [a4.code.clone(), b4.code.clone()];
    let c = classes(&one);
    assert!(c.class_of(1, b4.at("identity_mix")).is_some());
}

// --- the fixed point's bound, over bodies made here ---------------------------------------------

/// A body of the shape `shape` at `start` calling `calls`, as functions of its image.
fn made(start: u64, shape: u8, calls: Option<u64>) -> Body {
    Body {
        start,
        end: start + 0x20,
        instructions: 8,
        shape: [shape; 32],
        references: calls
            .map(|c| Reference {
                offset: 4,
                target: Target::Function(Address(c)),
            })
            .into_iter()
            .collect(),
        strings: BTreeMap::new(),
        jump_only: None,
    }
}

/// An image of a chain of `depth` functions, each calling the next, the first exported as `top`,
/// the last of the shape `last`.
fn chain(name: &str, depth: usize, last: u8) -> ImageCode {
    let mut bodies = BTreeMap::new();
    for i in 0..depth {
        let start = 0x1000 + 0x40 * i as u64;
        let (shape, calls) = if i + 1 == depth {
            (last, None)
        } else {
            (1, Some(start + 0x40))
        };
        bodies.insert(start, made(start, shape, calls));
    }
    let mut exports = BTreeMap::new();
    exports.insert(0x1000, vec![(nid("top"), "libSceChain".to_string())]);
    ImageCode {
        name: name.to_string(),
        platform: Platform::Ps4,
        exports,
        functions: depth,
        bodies,
        not_read: BTreeMap::new(),
        no_extent_exports: Vec::new(),
    }
}

/// Two chains whose last functions differ: the difference reaches the top one round per call, so
/// within the bound the tops are the same references; past it the fixed point stops with the tops
/// still in one class, and they are never identical by it: the same references, the call not
/// settled listed. The control: two equal chains within the bound are identical.
#[test]
fn a_class_still_splitting_at_the_bound_is_never_identical() {
    use atlas_measure::identity::classes::MAX_ROUNDS;
    let within = MAX_ROUNDS - 4;
    let short = [chain("one", within, 2), chain("two", within, 3)];
    let c = classes(&short);
    let (l, _) = c.level_of(1, 0x1000, 0, 0x1000).expect("one shape");
    assert_eq!(l, Level::SameReferences);
    assert!(c.rounds() <= MAX_ROUNDS);
    let long = [
        chain("one", MAX_ROUNDS + 8, 2),
        chain("two", MAX_ROUNDS + 8, 3),
    ];
    let c = classes(&long);
    let (l, differs) = c.level_of(1, 0x1000, 0, 0x1000).expect("one shape");
    assert_eq!(l, Level::SameReferences);
    assert!(
        matches!(&differs[..], [d] if matches!((&d.here, &d.there), (Target::Function(_), Target::Function(_)))),
        "{differs:?}"
    );
    assert!(c.rounds() > MAX_ROUNDS);
    // The functions below the top, not settled, are never identical to their copies either.
    let (l, _) = c.level_of(1, 0x1040, 0, 0x1040).expect("one shape");
    assert_eq!(l, Level::SameReferences);
    let equal = [chain("one", within, 2), chain("two", within, 2)];
    let c = classes(&equal);
    let (l, _) = c.level_of(1, 0x1000, 0, 0x1000).expect("one shape");
    assert_eq!(l, Level::Identical);
}

/// What the classes make of each image is the identity kind's model as atlas-format holds it: a
/// record of each image's counts and listed functions passes its validator, in the order the file
/// writes it. The control: the same record with one function's level removed is refused.
#[test]
fn what_the_classes_make_is_the_identity_model() {
    use atlas_format::identity::Identity;
    use atlas_format::validate::check_identity;
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        for (i, image) in images.iter().enumerate() {
            let record = Identity {
                image: image.name.clone(),
                sha256: "0".repeat(64),
                method: "m".into(),
                assumes: "a".into(),
                task: "ATL-100.5".into(),
                counts: c.counts(i).expect("an image"),
                functions: c.listed(i),
                rest: Default::default(),
            };
            let mut sorted = record.clone();
            sorted.sort();
            assert_eq!(
                sorted, record,
                "{layout} {}: in the file's order",
                image.name
            );
            let value = record.to_value().expect("serialises");
            let faults = check_identity(&value);
            assert!(faults.is_empty(), "{layout} {}: {faults:?}", image.name);
            if i == 1 {
                let mut broken = record.clone();
                let f = broken
                    .functions
                    .iter_mut()
                    .find(|f| f.level.is_some())
                    .expect("a function below identical");
                f.level = None;
                assert!(
                    !check_identity(&broken.to_value().expect("serialises")).is_empty(),
                    "{layout} {}",
                    image.name
                );
            }
        }
    }
}
