// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The identity kind's files of a platform (ATL-100.5, decision-31 layout (e)), over a firmware
//! directory of the identity images (ATL-100.1): the class file, a library's file of the image it
//! is measured from, an image's file for the other, each at the identity kind's digest, held by
//! atlas-format's validator to one another; the other platform's image and a file that is no image
//! noted and read into no class; the same files whatever the order. Each with its control. Every
//! value is invented.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_format::identity as model;
use atlas_image::sce::Platform;
use atlas_measure::identity::file::{self, Made};
use atlas_testkit::sce::{build_identity, IdentitySide, Opt};
use serde_json::Value;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

const LIB: &str = "system/common/lib";

/// A firmware directory: identity_a and identity_b of PS4 in `system/common/lib`, identity_b of
/// PS5 in `system/priv/lib` under its own name, and a text file beside them.
fn firmware(name: &str) -> (Scratch, PathBuf) {
    let s = Scratch(std::env::temp_dir().join(format!(
        "atlas-measure-identity-file-{name}-{}",
        std::process::id()
    )));
    std::fs::remove_dir_all(&s.0).ok();
    let fw = s.0.join("fw");
    let put = |side, ps5, to: &str| {
        let built = build_identity(&s.0.join(format!("build-{to}")), side, ps5, Opt::O1)
            .expect("the identity image builds");
        let to = fw.join(to);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(built, to).unwrap();
    };
    put(IdentitySide::A, false, &format!("{LIB}/identity_a.sprx"));
    put(IdentitySide::B, false, &format!("{LIB}/identity_b.sprx"));
    put(IdentitySide::B, true, "system/priv/lib/identity_ps5.sprx");
    std::fs::write(fw.join(LIB).join("readme.txt"), "not an image").unwrap();
    (s, fw)
}

fn paths(fw: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for dir in [LIB, "system/priv/lib"] {
        for e in std::fs::read_dir(fw.join(dir)).unwrap().flatten() {
            out.push(format!("{dir}/{}", e.file_name().to_string_lossy()));
        }
    }
    out.sort();
    out
}

/// identity_a measured as the library libSceIdentityA.
fn libraries() -> BTreeMap<String, BTreeSet<String>> {
    [(
        format!("{LIB}/identity_a.sprx"),
        ["libSceIdentityA".to_string()].into_iter().collect(),
    )]
    .into_iter()
    .collect()
}

/// `made`'s files read back, the class file apart.
fn read_back(made: &Made) -> (Value, Vec<(String, Value)>) {
    let mut classes = None;
    let mut files = Vec::new();
    for (rel, text) in &made.files {
        let doc = model::assemble(&serde_json::from_str(text).expect("JSON")).expect("reads back");
        if *rel == file::classes_rel() {
            classes = Some(doc);
        } else {
            files.push((rel.clone(), doc));
        }
    }
    (classes.expect("a class file"), files)
}

/// The files: the class file, the library's of identity_a, the image's of identity_b, each at the
/// identity kind's digest and valid with the others; the PS5 image and the text file noted. The
/// controls: a class member's file taken away is refused, and a library whose image is not read
/// as the platform's is refused.
#[test]
fn a_platforms_files_are_the_class_file_and_each_images() {
    let (_s, fw) = firmware("files");
    let made = file::platform(&fw, &paths(&fw), Platform::Ps4, "11.00", &libraries())
        .expect("the files are made");
    let rels: Vec<&str> = made.files.keys().map(String::as_str).collect();
    assert_eq!(
        rels,
        [
            "identity/classes.json",
            "images/identity_b.sprx/identity.json",
            "libSceIdentityA/identity.json",
        ]
    );
    assert_eq!(made.images, 2);
    assert_eq!(made.notes.len(), 2, "{:?}", made.notes);
    assert!(made
        .notes
        .iter()
        .any(|n| n.contains("identity_ps5.sprx is laid out for ps5")));
    assert!(made
        .notes
        .iter()
        .any(|n| n.contains("readme.txt is no Sony image")));
    let digest =
        atlas_measure::ingest::kind_digest(atlas_format::layout::Family::Library, "identity");
    assert!(!digest.is_empty());
    for (rel, text) in &made.files {
        let v: Value = serde_json::from_str(text).unwrap();
        assert_eq!(v["digest"], digest.as_str(), "{rel}");
    }
    let (classes, files) = read_back(&made);
    assert_eq!(classes["identity"]["platform"], "ps4");
    assert_eq!(classes["identity"]["firmware"], "11.00");
    assert!(classes["identity"]["counts"]["classes"].as_u64().unwrap() > 0);
    assert_eq!(
        atlas_format::validate::check_identity_files(&classes, &files),
        Vec::new()
    );
    // The controls.
    let without_b: Vec<(String, Value)> = files
        .iter()
        .filter(|(rel, _)| !rel.contains("identity_b"))
        .cloned()
        .collect();
    assert!(!atlas_format::validate::check_identity_files(&classes, &without_b).is_empty());
    let mut ps5_library = libraries();
    ps5_library.insert(
        "system/priv/lib/identity_ps5.sprx".into(),
        ["libSceIdentityB".to_string()].into_iter().collect(),
    );
    let err = file::platform(&fw, &paths(&fw), Platform::Ps4, "11.00", &ps5_library)
        .expect_err("a library of an image not read");
    assert!(err.contains("identity_ps5.sprx"), "{err}");
}

/// The files do not depend on the order the images are listed in (the order is the control), and
/// the PS5 image read as PS5's is in no PS4 class.
#[test]
fn the_files_do_not_depend_on_the_order_of_the_images() {
    let (_s, fw) = firmware("order");
    let forward = paths(&fw);
    let mut backward = forward.clone();
    backward.reverse();
    let a = file::platform(&fw, &forward, Platform::Ps4, "11.00", &libraries()).unwrap();
    let b = file::platform(&fw, &backward, Platform::Ps4, "11.00", &libraries()).unwrap();
    assert_eq!(a.files, b.files);
    let ps5 = file::platform(&fw, &forward, Platform::Ps5, "7.00", &BTreeMap::new()).unwrap();
    assert_eq!(ps5.images, 1);
    let (classes, _) = read_back(&ps5);
    assert_eq!(classes["identity"]["counts"]["classes"], 0);
}
