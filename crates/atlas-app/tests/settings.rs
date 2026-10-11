// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pinned tools as the application locates them at run time (decision-2 amended): pins.toml as
//! this orbatlas was built with it, in the cache `cargo xtask bootstrap` fills.

use atlas_app::settings::{Settings, Unlocated};
use atlas_project::pins::{Cache, Pins};

/// Every pinned tree, clang, mandoc and decomp are where bootstrap puts them, and the generator is
/// handed the same trees. The control: the same pins in an empty cache are refused, naming
/// bootstrap, rather than located at a guess.
#[test]
fn the_pinned_tools_are_located_in_the_cache_and_an_empty_cache_is_refused() {
    let pins = Pins::built().expect("pins.toml");
    let s = Settings::from_pins(&pins, &Cache::from_env().expect("HOME")).expect("located");
    assert_eq!(pins.freebsd.len(), s.trees.len());
    for (t, pin) in s.trees.iter().zip(&pins.freebsd) {
        assert_eq!((&t.name, &t.commit), (&pin.name, &pin.commit));
        assert!(t.checkout().is_ok(), "{}", t.dir.display());
    }
    assert!(s.bin.join("clang").is_file());
    assert!(s.mandoc.is_file());
    assert!(s.decomp.binary.is_file() && s.decomp.sleighhome.is_dir());
    assert_eq!(s.trees, s.pinned().trees);

    let empty = std::env::temp_dir().join(format!("atlas-app-no-cache-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("mkdir");
    let refused = Settings::from_pins(&pins, &Cache::at(&empty)).expect_err("nothing is there");
    assert!(
        matches!(&refused, Unlocated::MissingTool(p) if p.starts_with(&empty)),
        "{refused:?}"
    );
    assert!(
        refused.to_string().contains("cargo xtask bootstrap"),
        "{refused}"
    );
    std::fs::remove_dir_all(&empty).ok();
}

/// A session's lookups go through the tools it was given: with none, a constant family and a
/// header member each say so; the control, the located tools, read the same family.
#[test]
fn the_tools_a_session_was_given_are_what_it_reads_and_none_say_so() {
    use atlas_app::settings::{Tools, NOT_GIVEN};
    use atlas_external::constants::Families;
    let none = Tools::none();
    let why = none
        .families()
        .family("11", "sys/sys/time.h", "CLOCK_")
        .expect_err("no tools");
    assert!(why.contains(NOT_GIVEN), "{why}");
    assert!(none.headers().member("x", "y.h:1").is_err());
    assert!(none.settings().is_err() && none.tree("11").is_none());
    let pins = Pins::built().expect("pins.toml");
    let located =
        Tools::new(Settings::from_pins(&pins, &Cache::from_env().expect("HOME")).expect("located"));
    let (_, _, members) = located
        .families()
        .family("11", "sys/sys/time.h", "CLOCK_")
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(members.iter().any(|(n, _, _)| n == "CLOCK_REALTIME"));
    assert!(located.tree("11").is_some());
}

/// ATL-65: the sce_symbols checkout a front end locates is the pin's: its commit, which the name
/// step's source shows, and its directory. The control: a pin moved to another commit is looked for
/// at that commit's directory, and refused there, so the commit shown comes from the pin alone.
#[test]
fn the_sce_symbols_located_are_at_the_pins_commit() {
    let pins = Pins::built().expect("pins.toml");
    let cache = Cache::from_env().expect("HOME");
    let s = Settings::from_pins(&pins, &cache).expect("located");
    assert_eq!(s.sce_symbols.commit, pins.sce_symbols.commit);
    assert_eq!(s.sce_symbols.dir, cache.sce_symbols(&pins.sce_symbols));
    assert_eq!(s.sce_symbols.files, pins.sce_symbols.files);
    let mut moved = pins.clone();
    moved.sce_symbols.commit = "1".repeat(40);
    let refused = Settings::from_pins(&moved, &cache).expect_err("not fetched at that commit");
    assert!(
        matches!(&refused, Unlocated::MissingTool(p) if p.ends_with("ps4-abi-sce-symbols-111111111111")),
        "{refused:?}"
    );
}
