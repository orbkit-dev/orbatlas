// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library's kernel record (ATL-88.12, the plan's K2d; decision-26's `kernel` kind): the ingest
//! of kernel_calls.c (ATL-88.8) in both layouts writes it, its file holds it alone, it is valid and
//! the same twice, and it holds the planted stubs, stub calls and import sites. Each with its
//! control. Every value is invented.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_format::layout::Family;
use atlas_format::validate::{check_kernel, check_value};
use atlas_measure::ingest::{files, ingest, Options};
use atlas_shared::nid;
use atlas_testkit::sce::{build_kernel_calls, KERNEL_CALLS_MODULE};
use serde_json::{json, Value};

const LAYOUTS: [(&str, bool); 2] = [("ps4", false), ("ps5", true)];

fn scratch() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "atlas-measure-kernel-scan-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn measured(module: &Path) -> Value {
    ingest(
        module,
        &Options {
            library: KERNEL_CALLS_MODULE.to_string(),
            firmware: Some("11.00".into()),
            source_path: Some("/system/common/lib/libSceKernelCalls.sprx".into()),
            ..Options::default()
        },
    )
    .expect("kernel_calls.c ingests")
}

fn built(ps5: bool) -> (PathBuf, Value) {
    let dir = scratch();
    let module = build_kernel_calls(&dir, ps5).expect("kernel_calls.c builds");
    let doc = measured(&module);
    (module, doc)
}

fn hex(v: &Value) -> u64 {
    u64::from_str_radix(v.as_str().expect("an address").trim_start_matches("0x"), 16).expect("hex")
}

#[test]
fn the_scan_is_valid_and_the_same_twice() {
    for (layout, ps5) in LAYOUTS {
        let (module, doc) = built(ps5);
        let kernel = &doc["kernel"];
        assert_eq!(check_kernel(kernel), vec![], "{layout}");
        assert_eq!(check_value(&doc, false), vec![], "{layout}");
        let again = measured(&module);
        assert_eq!(again["kernel"], *kernel, "{layout}");
        // The control: a record broken one way is refused.
        let mut broken = kernel.clone();
        broken["stubs"]["found"][0]["nr"] = json!(0x8000_0000u64);
        assert!(!check_kernel(&broken).is_empty(), "{layout}");
        let _ = std::fs::remove_dir_all(module.parent().expect("a directory"));
    }
}

#[test]
fn the_kernel_file_holds_the_record_and_nothing_else() {
    let (module, doc) = built(false);
    let files = files(&doc, Family::Library).expect("the files");
    let kernel: Value = serde_json::from_str(&files["kernel"]).expect("kernel.json is JSON");
    assert_eq!(kernel["kind"], "kernel");
    let keys: Vec<&str> = kernel
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        vec!["digest", "kernel", "kind", "library", "methods", "schema"]
    );
    // The control: no other kind's file holds it, and the files assemble back into the document.
    for (kind, text) in &files {
        if kind != "kernel" {
            assert!(!text.contains("\"kernel\""), "{kind}.json holds the record");
        }
    }
    let parsed = files
        .iter()
        .map(|(k, t)| (k.clone(), serde_json::from_str(t).expect("JSON")))
        .collect();
    let back = atlas_format::layout::assemble(&parsed, Family::Library).expect("assembles");
    assert_eq!(back["kernel"], doc["kernel"]);
    let _ = std::fs::remove_dir_all(module.parent().expect("a directory"));
}

#[test]
fn the_record_holds_the_planted_stubs_calls_and_sites() {
    for (layout, ps5) in LAYOUTS {
        let (module, doc) = built(ps5);
        let k = &doc["kernel"];
        let stubs: Vec<(Vec<String>, u64)> = k["stubs"]["found"]
            .as_array()
            .expect("found")
            .iter()
            .map(|s| {
                let nids = s["nids"]
                    .as_array()
                    .map(|n| n.iter().map(|x| x.as_str().unwrap().to_string()).collect())
                    .unwrap_or_default();
                (nids, s["nr"].as_u64().unwrap())
            })
            .collect();
        let mut sorted = stubs.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            vec![(vec![], 4), (vec![nid("sceKernelCallsStub54")], 54)],
            "{layout}"
        );
        let functions = k["stub_calls"]["functions"].as_array().expect("functions");
        let call54 = functions
            .iter()
            .find(|f| f["nids"] == json!([nid("sceKernelCallsCallStub54")]))
            .unwrap_or_else(|| panic!("{layout}: sceKernelCallsCallStub54 listed"));
        assert_eq!(call54["calls"][0]["nr"], 54);
        assert_eq!(
            call54["calls"][0]["unchanged"],
            json!(["rdi", "rsi", "rdx", "rcx", "r8", "r9"])
        );
        let stub54 = k["stubs"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["nr"] == 54)
            .unwrap();
        assert_eq!(hex(&call54["calls"][0]["stub"]), hex(&stub54["address"]));
        let not_read = k["stub_calls"]["not_read"].as_array().expect("not_read");
        let reason = |name: &str| {
            not_read
                .iter()
                .find(|f| f["nids"] == json!([nid(name)]))
                .map(|f| f["reason"].clone())
        };
        assert_eq!(
            reason("sceKernelCallsStubLoop"),
            Some(json!("backward-branch"))
        );
        assert_eq!(reason("sceKernelCallsSwitch"), Some(json!("indirect-jump")));
        assert_eq!(reason("sceKernelCallsCallStub54"), None);
        let open = k["imports"]["found"]
            .as_array()
            .expect("found")
            .iter()
            .find(|u| u["nid"] == nid("open"))
            .expect("open is imported");
        assert_eq!(
            (&open["library"], &open["call"], &open["tail"]),
            (&json!("libkernel"), &json!(12), &json!(1)),
            "{layout}"
        );
        let _ = std::fs::remove_dir_all(module.parent().expect("a directory"));
    }
}

/// ATL-88 stage 2: the file of an image no library reads (`images/<image>/kernel.json`) holds the
/// record a library's ingest makes of that image, by the same code at the kernel kind's digest, in
/// both layouts. The control: an image laid out for the other platform is not read as this one's.
#[test]
fn an_images_file_holds_the_record_a_library_of_it_holds() {
    use atlas_image::sce::Platform;
    for (layout, ps5) in LAYOUTS {
        let (module, doc) = built(ps5);
        let platform = if ps5 { Platform::Ps5 } else { Platform::Ps4 };
        let atlas_measure::kernel::ImageFile::Made(text) =
            atlas_measure::kernel::image_file(&module, "the-dir", platform).expect("made")
        else {
            panic!("{layout}: not made");
        };
        let file: Value = serde_json::from_str(&text).expect("JSON");
        let back = atlas_format::image_kernel::assemble(&file).expect("reads back");
        assert_eq!(back["image"], "the-dir", "{layout}");
        assert_eq!(back["kernel"], doc["kernel"], "{layout}");
        assert_eq!(
            atlas_format::validate::check_image(&json!({
                "schema": back["schema"], "image": doc["kernel"]["image"], "kernel": back["kernel"]
            })),
            vec![],
            "{layout}"
        );
        assert_eq!(
            file["digest"],
            atlas_measure::ingest::kind_digest(Family::Library, "kernel"),
            "{layout}"
        );
        // The control.
        let other = if ps5 { Platform::Ps4 } else { Platform::Ps5 };
        let refused = atlas_measure::kernel::image_file(&module, "the-dir", other).expect("read");
        assert_eq!(
            refused,
            atlas_measure::kernel::ImageFile::OtherPlatform(platform),
            "{layout}"
        );
        // And a file that is no Sony image is said so.
        let junk = module.with_extension("junk");
        std::fs::write(&junk, b"not an image").expect("write");
        assert!(matches!(
            atlas_measure::kernel::image_file(&junk, "junk", platform),
            Ok(atlas_measure::kernel::ImageFile::NotAnImage(_))
        ));
    }
}
