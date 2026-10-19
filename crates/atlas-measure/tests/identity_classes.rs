// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Classes of the same code (ATL-100.4, decision-31): over the identity images (ATL-100.1) in both
//! layouts, each known function's copy found at the level its references allow, the fixed point
//! following the helpers, the floor counted, an ambiguous class said, and nothing depending on the
//! order of the images; and over bodies made here, the fixed point's bound. Each check with its
//! control. Every value is invented.

#[path = "support/identity.rs"]
#[allow(dead_code)]
mod support;

use std::collections::BTreeMap;

use atlas_format::identity::{Address, Difference, Export, Function, Level, Same};
use atlas_image::sce::Platform;
use atlas_measure::identity::{classes, Body, Classes, ImageCode, Reference, Target};
use atlas_shared::nid;
use support::{pair, Built, LAYOUTS};

/// The `same` of the function `name` of `built`, the `index`th image of `classes`.
fn same(classes: &Classes, index: usize, built: &Built, name: &str) -> Vec<Same> {
    classes.same(index, built.at(name))
}

/// The one member of `same` at `at` of the image `image`.
fn member<'s>(same: &'s [Same], image: &str, at: u64) -> &'s Same {
    let found: Vec<&Same> = same
        .iter()
        .filter(|s| s.image == image && s.at == Address(at))
        .collect();
    assert_eq!(found.len(), 1, "{image} {at:#x} in {same:#?}");
    found[0]
}

fn listed(classes: &Classes, index: usize, at: u64) -> Option<Function> {
    classes
        .listed(index)
        .into_iter()
        .find(|l| l.start == Address(at))
}

fn names(nids: &[Export]) -> Vec<String> {
    nids.iter().map(|e| e.nid.clone()).collect()
}

/// identity_b's copy of identity_mix, moved behind its padding and not exported, is identical to
/// identity_a's export, which it names; and so are its copies of identity_measure (the same
/// import), identity_greet (a string of the same text) and identity_via (the same export, by
/// NID). The control: identity_via_other, calling another export, is the same instructions only,
/// each differing call listed with both targets.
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
            let s = same(&c, 1, &b, name);
            let m = member(&s, "identity_a.sprx", a.at(name));
            assert_eq!(m.level, Level::Identical, "{layout} {name}: {m:?}");
            assert_eq!(names(&m.nids), vec![nid(name)], "{layout} {name}");
            assert!(m.differs.is_empty(), "{layout} {name}");
            assert!(listed(&c, 1, b.at(name)).is_some(), "{layout} {name}");
        }
        let s = same(&c, 1, &b, "identity_via_other");
        let m = member(&s, "identity_a.sprx", a.at("identity_via"));
        assert_eq!(m.level, Level::SameInstructions, "{layout}: {m:?}");
        assert_eq!(m.differs.len(), 2, "{layout}: {m:?}");
        for d in &m.differs {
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
        let at = a.at("identity_measure");
        let other = same(&c, 1, &b, "identity_measure_other");
        let m = member(&other, "identity_a.sprx", at);
        assert_eq!(m.level, Level::SameInstructions, "{layout}");
        assert!(
            m.differs.iter().all(
                |d| matches!(&d.here, Target::Import { nid: n, .. } if *n == nid("identity_len"))
                    && matches!(&d.there, Target::Import { nid: n, .. } if *n == nid("strlen"))
            ),
            "{layout}: {m:?}"
        );
        assert_eq!(m.differs.len(), 2, "{layout}");
        let same_import = same(&c, 1, &b, "identity_measure");
        assert_eq!(
            member(&same_import, "identity_a.sprx", at).level,
            Level::Identical,
            "{layout}"
        );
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
        let s = same(&c, 1, &b, "identity_count");
        let m = member(&s, "identity_a.sprx", a.at("identity_count"));
        assert_eq!(m.level, Level::SameReferences, "{layout}");
        assert_eq!(m.differs.len(), 2, "{layout}: {m:?}");
        assert!(
            m.differs
                .iter()
                .all(|d| matches!((&d.here, &d.there), (Target::Data(_), Target::Data(_)))),
            "{layout}: {m:?}"
        );
        let alias = same(&c, 0, &a, "identity_count_alias");
        let m = member(&alias, "identity_a.sprx", a.at("identity_count"));
        assert_eq!(m.level, Level::Identical, "{layout}: {m:?}");
        // The alias is no export, and is listed as the same code as one.
        let l = listed(&c, 0, a.at("identity_count_alias")).expect("listed");
        assert!(l.exported.is_empty(), "{layout}");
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
        let at = a.at("identity_greet");
        let s = same(&c, 1, &b, "identity_greet_other");
        let m = member(&s, "identity_a.sprx", at);
        assert_eq!(m.level, Level::SameReferences, "{layout}");
        assert!(
            matches!(&m.differs[..], [Difference { here: h @ Target::String(_), there: t @ Target::String(_), .. }]
                if b.body("identity_greet_other").text(h) == Some("identity says other")
                    && a.body("identity_greet").text(t) == Some("identity says hello")),
            "{layout}: {m:?}"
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
        let at = a.at("identity_outer");
        let s = same(&c, 1, &b, "identity_outer");
        assert_eq!(
            member(&s, "identity_a.sprx", at).level,
            Level::Identical,
            "{layout}"
        );
        let s = same(&c, 1, &b, "identity_outer_other");
        let m = member(&s, "identity_a.sprx", at);
        assert_eq!(m.level, Level::SameReferences, "{layout}: {m:?}");
        assert!(
            m.differs.iter().all(|d| d.here
                == Target::Function(Address(b.at("identity_helper_other")))
                && d.there == Target::Function(Address(a.at("identity_helper")))),
            "{layout}: {m:?}"
        );
        // Within identity_b the two outer functions call two helpers: the same references.
        let m = member(&s, "identity_b.sprx", b.at("identity_outer"));
        assert_eq!(m.level, Level::SameReferences, "{layout}");
        // A helper nothing exports, in no class with an export, is known to nobody.
        assert!(!c.known(1, b.at("identity_helper")), "{layout}");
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
        }
        let l = listed(&c, 1, b.at("identity_floor16")).expect("listed");
        assert_eq!(l.same[0].level, Level::Identical, "{layout}");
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

/// identity_a exports one body under two names: identity_b's one copy names two NID sets, and so
/// an ambiguous match (each export names its twin alone: atlas-format counts the NID sets of `same`,
/// not the function's own). The control: identity_b's copy of identity_mix names one.
#[test]
fn an_ambiguous_class_says_how_many() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let images = [a.code.clone(), b.code.clone()];
        let c = classes(&images);
        let twin = listed(&c, 1, b.at("identity_twin")).expect("listed");
        assert_eq!(twin.classes, Some(2), "{layout}: {twin:?}");
        let one = listed(&c, 0, a.at("identity_twin_one")).expect("listed");
        // Its own NIDs are not counted: its twin is the one other set its `same` names.
        assert_eq!(one.classes, Some(1), "{layout}");
        assert_eq!(
            listed(&c, 1, b.at("identity_mix")).expect("listed").classes,
            Some(1),
            "{layout}"
        );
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

/// Every image's listing as image name → listing.
fn by_name(images: &[ImageCode]) -> BTreeMap<String, Vec<Function>> {
    let c = classes(images);
    images
        .iter()
        .enumerate()
        .map(|(i, img)| (img.name.clone(), c.listed(i)))
        .collect()
}

/// The images given in two orders list the same (the order is the control).
#[test]
fn the_result_does_not_depend_on_image_order() {
    for (layout, ps5) in LAYOUTS {
        let (a, b) = pair(ps5);
        let ab = by_name(&[a.code.clone(), b.code.clone()]);
        let ba = by_name(&[b.code.clone(), a.code.clone()]);
        assert!(ab.values().all(|l| !l.is_empty()), "{layout}");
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
    assert!(c.same(1, b5.at("identity_mix")).is_empty());
    let one = [a4.code.clone(), b4.code.clone()];
    let c = classes(&one);
    assert!(!c.same(1, b4.at("identity_mix")).is_empty());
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
    let s = c.same(1, 0x1000);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].level, Level::SameReferences);
    assert!(c.rounds() <= MAX_ROUNDS);
    let long = [
        chain("one", MAX_ROUNDS + 8, 2),
        chain("two", MAX_ROUNDS + 8, 3),
    ];
    let c = classes(&long);
    let s = c.same(1, 0x1000);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].level, Level::SameReferences);
    assert!(
        matches!(&s[0].differs[..], [d] if matches!((&d.here, &d.there), (Target::Function(_), Target::Function(_)))),
        "{s:?}"
    );
    assert!(c.rounds() > MAX_ROUNDS);
    // Nothing below the top is known: their classes are not settled.
    assert!(!c.known(1, 0x1040));
    let equal = [chain("one", within, 2), chain("two", within, 2)];
    let c = classes(&equal);
    let s = c.same(1, 0x1000);
    assert_eq!(s[0].level, Level::Identical);
}

/// What the classes make of each image is the identity kind's model as atlas-format holds it: a
/// record of each image's counts and listed functions passes its validator, in the order the file
/// writes it. The control: the same record with one `classes` miscounted is refused.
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
                task: "ATL-100.4".into(),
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
            let mut broken = record.clone();
            let f = broken
                .functions
                .iter_mut()
                .find(|f| f.classes.is_some())
                .expect("a function with copies");
            f.classes = f.classes.map(|n| n + 1);
            assert!(
                !check_identity(&broken.to_value().expect("serialises")).is_empty(),
                "{layout} {}",
                image.name
            );
        }
    }
}
