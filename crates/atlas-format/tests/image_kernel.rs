// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel record of an image no measured library reads (ATL-88 stage 2, owner 2026-10-18):
//! `measured/<platform>/images/<image>/kernel.json`, written as a library's `kernel.json` is and
//! read back by the same loader; the name of its directory; and `images/` never taken for a
//! library. Each with its control. Every value is invented.

use std::path::PathBuf;

use atlas_format::image_kernel::{self, dir_names, is_image_path, render};
use atlas_format::layout::{self, Family};
use atlas_format::validate::{check_file, check_image};
use serde_json::{json, Value};

fn record() -> Value {
    json!({
        "image": "libSceOther.sprx",
        "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "stubs": {"method": "m", "assumes": "a", "task": "ATL-88.10",
                  "found": [{"address": "0x1230", "nids": ["BBBBBBBBBBB"], "nr": 54}]},
        "stub_calls": {"method": "m", "assumes": "a", "task": "ATL-88.10",
                       "functions": [], "not_read": []},
        "imports": {"method": "m2", "assumes": "a", "task": "ATL-88.11",
                    "found": [{"nid": "CCCCCCCCCCC", "call": 1, "tail": 0, "indirect": 0,
                               "ref": 0}]},
        "calls": {"method": "m3", "assumes": "a", "task": "ATL-88.23",
                  "found": [], "not_read": []},
        "syscalls": {"method": "m4", "assumes": "a", "task": "ATL-88.24",
                     "found": [], "not_read": []},
        "strings": {"method": "m5", "assumes": "a", "task": "ATL-88.25",
                    "prefixes": ["/dev/"], "found": []},
    })
}

const DIGEST: &str = "1111111111111111111111111111111111111111111111111111111111111111";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!(
            "atlas-format-image-kernel-{name}-{}",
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

/// An image's file is a library's kernel.json, its envelope's `schema` and `image` aside: the same
/// methods table and record, at the digest given. The control: a library's kernel.json of the same
/// record, written by the library writer.
#[test]
fn an_images_file_is_a_librarys_kernel_json_but_its_envelope() {
    let text = render("libSceOther.sprx", &record(), DIGEST).expect("rendered");
    let file: Value = serde_json::from_str(&text).expect("JSON");
    let library = layout::split(
        &json!({"schema": Family::Library.schema(), "library": "libSceOther.sprx",
                "kernel": record()}),
        Family::Library,
        &|_| DIGEST.to_string(),
    )
    .expect("split")
    .remove("kernel")
    .expect("a kernel file");
    for key in ["digest", "kernel", "kind", "methods"] {
        assert_eq!(file[key], library[key], "{key}");
    }
    assert_eq!(file["schema"], image_kernel::FILE_SCHEMA);
    assert_eq!(file["image"], "libSceOther.sprx");
    assert!(file.get("library").is_none());
    assert_eq!(library["schema"], Family::Library.file_schema());
    // The digest a reader of it finds without reading it as a document.
    let d = Scratch::new("digest");
    let path = d.0.join("kernel.json");
    std::fs::write(&path, &text).expect("write");
    assert_eq!(layout::recorded_digest(&path).as_deref(), Some(DIGEST));
}

/// The file reads back into `{schema, image, kernel}`, every method id its text again, and is
/// valid. The controls: a record whose directory names another image, a file of a library's
/// schema and a file naming a library are each refused.
#[test]
fn an_images_file_reads_back_and_is_valid() {
    let text = render("libSceOther.sprx", &record(), DIGEST).expect("rendered");
    let file: Value = serde_json::from_str(&text).expect("JSON");
    let doc = image_kernel::assemble(&file).expect("reads back");
    assert_eq!(
        doc,
        json!({"schema": image_kernel::SCHEMA, "image": "libSceOther.sprx", "kernel": record()})
    );
    assert_eq!(check_image(&doc), vec![]);
    // The same through the directory, the validator's way.
    let d = Scratch::new("valid");
    let dir = image_kernel::dir(&d.0.join("measured/ps4"), "libSceOther.sprx");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("kernel.json"), &text).expect("write");
    assert_eq!(check_file(&dir, None), vec![]);
    assert_eq!(check_file(&dir.join("kernel.json"), None), vec![]);

    // The controls.
    let mut other = doc.clone();
    other["image"] = json!("libSceElse.sprx");
    assert_eq!(check_image(&other)[0].code, "bad-value");
    let mut broken = record();
    broken["stubs"]["found"][0]["nr"] = json!(0x8000_0000_u64);
    let text_broken = render("libSceOther.sprx", &broken, DIGEST).expect("rendered");
    std::fs::write(dir.join("kernel.json"), text_broken).expect("write");
    assert!(!check_file(&dir, None).is_empty());
    let mut as_library = file.clone();
    as_library["schema"] = json!(Family::Library.file_schema());
    assert!(image_kernel::assemble(&as_library).is_err());
    let mut named = file.clone();
    named["library"] = json!("libSceOther");
    assert!(image_kernel::assemble(&named).is_err());
}

/// An image's directory is its file name; where two images of the firmware share one, each is
/// named by its path below the firmware, every `/` a `+`, and its record still names the file. The
/// control: the image whose name no other image has keeps its file name.
#[test]
fn a_clash_of_file_names_names_each_by_its_path() {
    let paths: Vec<String> = [
        "system/common/lib/libSceA.sprx",
        "system/priv/lib/libSceA.sprx",
        "system/priv/lib/libSceB.sprx",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let names = dir_names(&paths);
    assert_eq!(names[&paths[0]], "system+common+lib+libSceA.sprx");
    assert_eq!(names[&paths[1]], "system+priv+lib+libSceA.sprx");
    assert_eq!(names[&paths[2]], "libSceB.sprx");
    let mut rec = record();
    rec["image"] = json!("libSceA.sprx");
    let text = render(&names[&paths[1]], &rec, DIGEST).expect("rendered");
    let doc = image_kernel::assemble(&serde_json::from_str(&text).expect("JSON")).expect("reads");
    assert_eq!(check_image(&doc), vec![]);
}

/// `images/` is no library: neither the libraries of a root nor every measurement of measured/
/// lists it, a library's loader refuses its directory, and none of its files is of a library.
/// The controls: the library beside it is listed and read, and image_kernel lists the image.
#[test]
fn images_is_never_read_as_a_library() {
    let d = Scratch::new("never-a-library");
    let measured = d.0.join("measured");
    let root = layout::root(&measured, "ps4");
    let image = image_kernel::dir(&root, "libSceOther.sprx");
    std::fs::create_dir_all(&image).expect("mkdir");
    std::fs::write(
        image.join("kernel.json"),
        render("libSceOther.sprx", &record(), DIGEST).expect("rendered"),
    )
    .expect("write");
    let doc = json!({"schema": Family::Library.schema(), "library": "libSceTiny",
                     "kernel": record(), "functions": {}});
    layout::write(
        &layout::library_dir(&root, "libSceTiny"),
        &doc,
        Family::Library,
        &|_| DIGEST.to_string(),
        None,
    )
    .expect("written");

    assert_eq!(layout::libraries(&root), ["libSceTiny"]);
    let every: Vec<String> = layout::every(&measured)
        .into_iter()
        .map(|(r, _)| r)
        .collect();
    assert_eq!(every, ["ps4/libSceTiny"]);
    assert!(layout::read_library(&image).is_err());
    assert!(layout::read_library(&root.join("images")).is_err());
    assert!(is_image_path("ps4/images/libSceOther.sprx/kernel.json"));
    assert!(is_image_path(
        "ps4/firmware/9.00/images/libSceOther.sprx/kernel.json"
    ));
    // The controls.
    assert!(layout::read_library(&layout::library_dir(&root, "libSceTiny")).is_ok());
    assert!(!is_image_path("ps4/libSceTiny/kernel.json"));
    assert!(!is_image_path("ps4/firmware/9.00/libSceTiny/kernel.json"));
    assert_eq!(image_kernel::images(&root), ["libSceOther.sprx"]);
    assert_eq!(
        image_kernel::every(&measured),
        ["ps4/images/libSceOther.sprx"]
    );
}
