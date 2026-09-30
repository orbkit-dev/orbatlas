// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-132, decision-32: where the store lies never reaches a measurement. The firmware and the
//! console path are read from the part of an image's path below `<platform>/firmware/`, and the
//! sweep cache is keyed by what lies below the corpus's root, so tiny.c's module ingested from two
//! stores at different places gives the same bytes and the second reads the first's cache entries.
//! The store itself (its manifest, its listing) is atlas-project's.

use std::path::{Path, PathBuf};

use atlas_measure::ingest::placement;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ps4-abi-store-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

#[test]
fn an_image_in_a_store_is_placed_by_what_lies_below_its_platform() {
    let placed = |p: &str| placement(Path::new(p));
    let want = (
        Some("11.00".to_string()),
        Some("/system/common/lib/libkernel.sprx".to_string()),
    );
    assert_eq!(
        want,
        placed("/a/store/ps4/firmware/11.00/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        want,
        placed("/elsewhere/deeper/ps4/firmware/11.00/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        (
            Some("7.00".to_string()),
            Some("/system/common/lib/libkernel.sprx".to_string())
        ),
        placed("/s/ps5/firmware/7.00/system/common/lib/libkernel.sprx")
    );
    // Controls: the old module cache, a firmware that is not a version, and a path with no
    // platform are no placement.
    assert_eq!(
        (None, None),
        placed("/h/.cache/ps4-abi-modules/11.00/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        (None, None),
        placed("/s/ps4/firmware/latest/system/common/lib/libkernel.sprx")
    );
    assert_eq!(
        (None, None),
        placed("/s/firmware/11.00/system/common/lib/libkernel.sprx")
    );
}

/// tiny's module and its caller at `<root>/ps4/firmware/1.00/<dir>`, ingested with the caller corpus
/// swept through `cache`; the rendered file, and how many entries the cache then holds.
fn ingest_at(root: &Path, dir: &str, cache: &Path, built: &(PathBuf, PathBuf)) -> (String, usize) {
    let lib = root.join("ps4/firmware/1.00").join(dir);
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&built.0, lib.join("libSceTiny.sprx")).expect("placed");
    std::fs::copy(&built.1, lib.join("libSceTinyCaller.sprx")).expect("placed");
    let corpus = atlas_measure::ceilings::Corpus {
        cache: Some(cache.to_path_buf()),
        ..atlas_measure::ceilings::Corpus::scan(&lib, "test system").expect("scans")
    };
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        callers: Some(corpus),
        ..Default::default()
    };
    let doc =
        atlas_measure::ingest::ingest(&lib.join("libSceTiny.sprx"), &options).expect("ingests");
    let entries = walk(cache);
    (atlas_measure::ingest::render(&doc), entries)
}

fn walk(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten()
            .map(|e| {
                if e.path().is_dir() {
                    walk(&e.path())
                } else {
                    1
                }
            })
            .sum()
    })
}

#[test]
fn two_stores_at_different_places_give_the_same_file_and_share_the_sweep_cache() {
    let s = Scratch::new("places");
    let built = (
        atlas_testkit::sce::build(&s.0.join("build"), &[]).expect("tiny.c builds"),
        atlas_testkit::sce::build_caller(&s.0.join("build")).expect("the caller builds"),
    );
    let cache = s.0.join("sweep");
    let (first, entries) = ingest_at(&s.0.join("one"), "system/common/lib", &cache, &built);
    assert!(
        entries > 0,
        "the sweep kept nothing, so the cache is not tested"
    );
    let (second, again) = ingest_at(
        &s.0.join("two/far/away"),
        "system/common/lib",
        &cache,
        &built,
    );
    assert_eq!(first, second, "the store's place reached the file");
    assert_eq!(
        entries, again,
        "the store's place reached the sweep cache key"
    );
    assert!(first.contains("\"revision\": \"1.00/system/common/lib/libSceTiny.sprx\""));
    // Control: the same bytes at another console path are another file, so the comparison above
    // sees a difference where there is one.
    let (other, _) = ingest_at(&s.0.join("three"), "system/priv/lib", &cache, &built);
    assert_ne!(first, other);
}
