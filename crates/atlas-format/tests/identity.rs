// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The identity kind's model and files (decision-31, layout (e); ATL-100.3, ATL-100.5): the
//! records read into their typed models and written back are the records; a library's, an image's
//! and the platform's class file are the library writer's file of a kind, read back by the library
//! loader and valid; a planted broken copy is refused; a library's directory reads and validates
//! the same with or without its identity file; and a platform's files written into a root are held
//! to one another. Every value is invented.

use std::path::{Path, PathBuf};

use atlas_format::identity::{
    self, bucket, ClassList, Identity, Level, Owner, Target, SHORT_BUCKETS,
};
use atlas_format::layout::{self, Family};
use atlas_format::validate::{
    check_classes_file, check_file, check_identity, check_identity_file, check_identity_root, Fault,
};
use serde_json::{json, Value};

mod identity_record;
use identity_record as record;

const DIGEST: &str = "1111111111111111111111111111111111111111111111111111111111111111";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!(
            "atlas-format-identity-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).expect("mkdir");
        Scratch(d)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The records read into the models and written back are the records, and sorting them changes
/// nothing: they are in the files' order. The control: records out of order are sorted back.
#[test]
fn the_models_read_and_write_the_records() {
    let model = Identity::of(&record::valid()).expect("reads");
    assert_eq!(model.to_value().expect("writes"), record::valid());
    assert_eq!(model.functions[0].class, Some(0));
    assert_eq!(model.functions[1].level(), Some(Level::Identical));
    assert_eq!(
        model.functions[2].jump_only,
        Some(Target::Function(identity::Address(0x31b40)))
    );
    assert_eq!(model.functions[2].level(), None);
    let other = Identity::of(&record::other()).expect("reads");
    assert_eq!(other.functions[0].level, Some(Level::SameReferences));
    let mut sorted = model.clone();
    sorted.sort();
    assert_eq!(sorted, model);
    let mut shuffled = model.clone();
    shuffled.functions.reverse();
    shuffled.counts.listed = 0;
    assert_ne!(shuffled, model);
    shuffled.sort();
    assert_eq!(shuffled, model);

    let list = ClassList::of(&record::classes()).expect("reads");
    assert_eq!(list.to_value().expect("writes"), record::classes());
    let members: Vec<(String, Option<Level>)> = list.classes[0]
        .members()
        .map(|(m, l)| (format!("{} {}", m.image, m.at), l))
        .collect();
    assert_eq!(
        members,
        vec![
            ("libSceTiny.sprx 0x6150".to_string(), None),
            ("libSceTiny.sprx 0x6360".to_string(), Some(Level::Identical)),
            (
                "libSceOther.sprx 0x2000".to_string(),
                Some(Level::SameReferences)
            ),
            (
                "libSceUpper.sprx 0x3000".to_string(),
                Some(Level::SameInstructions)
            ),
        ]
    );
    let mut sorted = list.clone();
    sorted.sort();
    assert_eq!(sorted, list);
    let mut miscounted = list.clone();
    miscounted.classes[0].id = 9;
    miscounted.classes[0].nid_sets = 0;
    miscounted.counts.members = 0;
    assert_ne!(miscounted, list);
    miscounted.sort();
    assert_eq!(miscounted, list);
}

#[test]
fn the_buckets_cover_every_length_once() {
    assert_eq!(bucket(0), "0-7");
    assert_eq!(bucket(7), "0-7");
    assert_eq!(bucket(8), "8-15");
    assert_eq!(bucket(15), "8-15");
    assert_eq!(bucket(16), "16-31");
    assert_eq!(bucket(1023), "256-1023");
    assert_eq!(bucket(1024), "1024-");
    assert_eq!(bucket(u64::MAX), "1024-");
    for b in SHORT_BUCKETS {
        let low: u64 = b.split('-').next().unwrap().parse().unwrap();
        assert_eq!(bucket(low), *b);
    }
    assert!(identity::at_floor(16, 4));
    assert!(!identity::at_floor(15, 4));
    assert!(!identity::at_floor(16, 3));
}

/// A library's file is the library writer's file of a kind: its methods table holds each text
/// once and the record names it by id; read back, every id is its text again and it is valid.
#[test]
fn a_librarys_file_reads_back_and_is_valid() {
    let text =
        identity::render(Owner::Library("libSceTiny"), &record::valid(), DIGEST).expect("rendered");
    let file: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(file["schema"], Family::Library.file_schema());
    assert_eq!(file["kind"], identity::KIND);
    assert_eq!(file["library"], "libSceTiny");
    assert_eq!(file["digest"], DIGEST);
    let method = layout::method_id("m");
    assert_eq!(file["methods"][&method], "m");
    assert_eq!(file["identity"]["method"], method);
    assert!(file.get("kernel").is_none());

    let doc = identity::assemble(&file).expect("reads back");
    assert_eq!(
        doc,
        json!({"schema": identity::SCHEMA, "library": "libSceTiny", "identity": record::valid()})
    );
    assert_eq!(check_identity_file(&doc), Vec::<Fault>::new());

    let d = Scratch::new("library");
    let path = identity::library_file(&d.0.join("measured/ps4"), "libSceTiny");
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    std::fs::write(&path, &text).expect("write");
    assert_eq!(layout::recorded_digest(&path).as_deref(), Some(DIGEST));
    assert_eq!(check_file(&path, None), Vec::<Fault>::new());
}

/// An image's file names its image where a library's names its library, with an image file's
/// schema, and its directory names the record's image. The controls: one of another directory,
/// one naming both, one of the wrong schema.
#[test]
fn an_images_file_reads_back_and_is_valid() {
    let text = identity::render(Owner::Image("libSceTiny.sprx"), &record::valid(), DIGEST)
        .expect("rendered");
    let file: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(file["schema"], atlas_format::image_kernel::FILE_SCHEMA);
    assert_eq!(file["image"], "libSceTiny.sprx");
    assert!(file.get("library").is_none());
    let doc = identity::assemble(&file).expect("reads back");
    assert_eq!(doc["image"], "libSceTiny.sprx");
    assert_eq!(check_identity_file(&doc), Vec::<Fault>::new());
    let d = Scratch::new("image");
    let path = identity::image_file(&d.0.join("measured/ps4"), "libSceTiny.sprx");
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    std::fs::write(&path, &text).expect("write");
    assert_eq!(check_file(&path, None), Vec::<Fault>::new());
    // A clash named by its path ends in the record's image.
    let mut clash = doc.clone();
    clash["image"] = json!("system+priv+lib+libSceTiny.sprx");
    assert_eq!(check_identity_file(&clash), Vec::<Fault>::new());

    // The controls.
    let mut other = doc.clone();
    other["image"] = json!("libSceElse.sprx");
    assert_eq!(check_identity_file(&other)[0].code, "bad-value");
    let mut both = doc.clone();
    both["library"] = json!("libSceTiny");
    assert_eq!(check_identity_file(&both)[0].code, "bad-value");
    let mut named = file.clone();
    named["library"] = json!("libSceTiny");
    assert!(identity::assemble(&named).is_err());
    let mut as_library = file.clone();
    as_library["schema"] = json!(Family::Library.file_schema());
    assert!(identity::assemble(&as_library).is_err());
    let mut schema = doc.clone();
    schema["schema"] = json!("orbatlas-identity/0");
    assert_eq!(check_identity_file(&schema)[0].code, "bad-schema-version");
}

/// The class file names its platform, with a library file's schema, and reads back into the class
/// file's document, valid; its path is no library's. The controls: one naming a library too, one
/// of another platform than its record, and a class file read as an image's.
#[test]
fn the_class_file_reads_back_and_is_valid() {
    let text =
        identity::render(Owner::Platform("ps4"), &record::classes(), DIGEST).expect("rendered");
    let file: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(file["schema"], Family::Library.file_schema());
    assert_eq!(file["platform"], "ps4");
    assert!(file.get("library").is_none());
    let doc = identity::assemble(&file).expect("reads back");
    assert_eq!(doc, record::classes_doc(record::classes()));
    assert_eq!(check_classes_file(&doc), Vec::<Fault>::new());
    let d = Scratch::new("classes");
    let path = identity::classes_file(&d.0.join("measured/ps4"));
    assert!(path.ends_with("measured/ps4/identity/classes.json"));
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    std::fs::write(&path, &text).expect("write");
    assert_eq!(check_file(&path, None), Vec::<Fault>::new());
    assert!(identity::is_classes_path("ps4/identity/classes.json"));
    assert!(identity::is_classes_path("ps5/identity/classes.json"));
    assert!(!identity::is_classes_path("ps4/libkernel/identity.json"));
    assert!(!identity::is_classes_path("ps3/identity/classes.json"));
    // The controls.
    let mut both = file.clone();
    both["library"] = json!("libSceTiny");
    assert!(identity::assemble(&both).is_err());
    let mut other = doc.clone();
    other["platform"] = json!("ps5");
    assert_eq!(check_classes_file(&other)[0].code, "bad-value");
    assert!(!check_identity_file(&doc).is_empty());
}

/// A planted broken copy is refused through the file, the validator's way: a record of the wrong
/// level, a method id its table lacks, a table entry nothing names, a key the kind does not read,
/// a planted fingerprint. The control: the file as written passes (above).
#[test]
fn a_planted_broken_copy_is_refused() {
    let d = Scratch::new("broken");
    let path = identity::library_file(&d.0.join("measured/ps4"), "libSceTiny");
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    let good: Value = serde_json::from_str(
        &identity::render(Owner::Library("libSceTiny"), &record::other(), DIGEST).unwrap(),
    )
    .unwrap();
    let plant = |edit: &dyn Fn(&mut Value)| {
        let mut file = good.clone();
        edit(&mut file);
        std::fs::write(&path, atlas_format::render::render(&file)).expect("write");
        check_file(&path, None)
    };
    let faults = plant(&|f| f["identity"]["functions"][0]["level"] = json!("same"));
    assert_eq!(faults[0].code, "bad-value", "{faults:?}");
    let faults = plant(&|f| f["identity"]["method"] = json!("000000000000"));
    assert_eq!(faults[0].code, "bad-files", "{faults:?}");
    let faults = plant(&|f| f["methods"]["000000000000"] = json!("unused"));
    assert_eq!(faults[0].code, "bad-files", "{faults:?}");
    let faults = plant(&|f| f["extra"] = json!({}));
    assert_eq!(faults[0].code, "bad-files", "{faults:?}");
    let faults = plant(&|f| f["kernel"] = json!({}));
    assert_eq!(faults[0].code, "bad-files", "{faults:?}");
    let faults = plant(&|f| f["digest"] = json!("1"));
    assert_eq!(faults[0].code, "bad-files", "{faults:?}");
    let faults = plant(&|f| {
        f["identity"]["image"] = json!(DIGEST.replace('1', "a"));
    });
    assert!(faults.iter().any(|f| f.code == "fingerprint"), "{faults:?}");
    // The control: the file as written.
    assert_eq!(plant(&|_| {}), Vec::<Fault>::new());
}

/// The kind is beside a library's directory's kinds, not one of them: a library's measurement
/// reads and validates the same with an identity.json beside its files as without one. The
/// control: the identity file itself is held.
#[test]
fn a_librarys_directory_reads_the_same_with_or_without_its_identity_file() {
    let example: Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/data/measured-schema-example.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut doc = example.clone();
    doc["schema"] = json!(Family::Library.schema());
    let d = Scratch::new("directory");
    let dir = layout::library_dir(&d.0.join("ps4"), "libSceExample");
    layout::write(&dir, &doc, Family::Library, &layout::unmeasured, None).expect("written");
    let before = layout::read_library(&dir).expect("reads");
    assert_eq!(check_file(&dir, Some(false)), Vec::<Fault>::new());

    let path = layout::file(&dir, identity::KIND);
    let text = identity::render(Owner::Library("libSceExample"), &record::valid(), DIGEST).unwrap();
    std::fs::write(&path, &text).unwrap();
    assert_eq!(layout::read_library(&dir).expect("reads"), before);
    assert_eq!(check_file(&dir, Some(false)), Vec::<Fault>::new());
    assert_eq!(check_file(&path, Some(false)), Vec::<Fault>::new());
    assert_eq!(layout::libraries(&d.0.join("ps4")), vec!["libSceExample"]);

    // The control: a broken identity file is refused on its own.
    let mut broken = record::valid();
    broken["counts"]["listed"] = json!(7);
    let text = identity::render(Owner::Library("libSceExample"), &broken, DIGEST).unwrap();
    std::fs::write(&path, &text).unwrap();
    assert!(!check_file(&path, Some(false)).is_empty());
    assert_eq!(check_file(&dir, Some(false)), Vec::<Fault>::new());
}

/// `root`'s identity files as the writer lays them out: the class file, libSceTiny's as the
/// library libSceTiny's, the other two as images' no library reads.
fn write_root(root: &Path) {
    let put = |path: PathBuf, text: String| {
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(path, text).expect("write");
    };
    put(
        identity::classes_file(root),
        identity::render(Owner::Platform("ps4"), &record::classes(), DIGEST).unwrap(),
    );
    put(
        identity::library_file(root, "libSceTiny"),
        identity::render(Owner::Library("libSceTiny"), &record::valid(), DIGEST).unwrap(),
    );
    // The library's directory is one with its core.json.
    std::fs::write(layout::file(&root.join("libSceTiny"), "core"), "{}").unwrap();
    for r in [record::other(), record::third()] {
        let image = r["image"].as_str().unwrap().to_string();
        put(
            identity::image_file(root, &image),
            identity::render(Owner::Image(&image), &r, DIGEST).unwrap(),
        );
    }
}

/// A platform's files written into its root are found ([`identity::every`]) and held to one
/// another. The controls: a member's file taken away, and the class file taken away.
#[test]
fn a_platforms_files_are_held_to_one_another() {
    let d = Scratch::new("root");
    let root = d.0.join("measured/ps4");
    write_root(&root);
    assert_eq!(
        identity::every(&root),
        vec![
            "identity/classes.json",
            "images/libSceOther.sprx/identity.json",
            "images/libSceUpper.sprx/identity.json",
            "libSceTiny/identity.json",
        ]
    );
    assert_eq!(check_identity_root(&root), Vec::<Fault>::new());
    std::fs::remove_file(identity::image_file(&root, "libSceUpper.sprx")).unwrap();
    let faults = check_identity_root(&root);
    assert!(
        faults
            .iter()
            .any(|f| f.code == "contradiction" && f.at.contains("libSceUpper.sprx 0x3000")),
        "{faults:#?}"
    );
    std::fs::remove_file(identity::classes_file(&root)).unwrap();
    let faults = check_identity_root(&root);
    assert_eq!(faults[0].code, "missing-key", "{faults:#?}");
    // A root with no identity file has nothing to hold.
    assert_eq!(
        check_identity_root(&d.0.join("measured/ps5")),
        Vec::<Fault>::new()
    );
    // The single record's rules are check_identity's.
    assert!(check_identity(&record::valid()).is_empty());
}
