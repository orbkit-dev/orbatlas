// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The pinned tools as the application locates them at run time (decision-2 amended): pins.toml as
//! this orbatlas was built with it, in the cache `cargo xtask bootstrap` fills.

use atlas_app::settings::Settings;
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
    assert_eq!(Ok(&s), atlas_app::settings::current());

    let empty = std::env::temp_dir().join(format!("atlas-app-no-cache-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("mkdir");
    let refused = Settings::from_pins(&pins, &Cache::at(&empty)).expect_err("nothing is there");
    assert!(refused.contains("cargo xtask bootstrap"), "{refused}");
    std::fs::remove_dir_all(&empty).ok();
}
