// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-102's report over images built here; the store is a scratch manifest, never the owner's.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_app::commands::{kernel, Locator};
use atlas_format::{image_kernel, layout};
use atlas_image::{image::Image, sce::SceImage};
use atlas_project::Store;
use atlas_testkit::sce::{build_kernel_calls, build_kernel_syscall};
use serde_json::{json, Value};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "atlas-kernel-listing-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
fn record(path: &Path, name: &str) -> (Vec<u8>, Value) {
    let bytes = std::fs::read(path).unwrap();
    let image = Image::read(bytes.clone()).unwrap();
    let sce = SceImage::parse(&bytes).unwrap();
    let k = atlas_measure::kernel::record(
        &bytes,
        image.module(),
        &sce,
        name,
        &atlas_shared::sha256(&bytes),
    )
    .unwrap();
    (bytes, k)
}
fn write_image(root: &Path, platform: &str, name: &str, k: &Value) {
    let dir = root
        .join("measured")
        .join(platform)
        .join("images")
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kernel.json"),
        image_kernel::render(name, k, &"0".repeat(64)).unwrap(),
    )
    .unwrap();
}
fn import(k: &Value) -> &Value {
    k["imports"]["found"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["nid"] == atlas_shared::nid("syscallStub"))
        .unwrap()
}

#[test]
fn two_functions_and_their_exported_caller_and_a_removed_call_control() {
    for ps5 in [false, true] {
        let s = Scratch::new();
        let platform = if ps5 { "ps5" } else { "ps4" };
        let provider = build_kernel_syscall(&s.0.join("provider"), ps5, true, false).unwrap();
        let (_, stub) = record(&provider, "provider.sprx");
        assert!(stub["stubs"]["found"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["nr"] == 612));
        let path = build_kernel_syscall(&s.0.join("caller"), ps5, false, false).unwrap();
        let (bytes, k) = record(&path, "caller.sprx");
        let parsed = atlas_image::callsites::Image::parse(&bytes).unwrap();
        assert!(parsed
            .imports
            .iter()
            .enumerate()
            .any(|(p, i)| i.nid == atlas_shared::nid("syscallStub") && p != i.index));
        let lines = kernel::import_sites(&bytes, import(&k)).unwrap();
        assert_eq!(
            lines.iter().filter(|l| l.contains("site ")).count(),
            2,
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.contains("caller ")), "{lines:?}");
        assert!(lines.iter().any(|l| l.ends_with(": export")), "{lines:?}");
        assert!(!lines.iter().any(|l| l.contains("MISMATCH")));
        let removed = build_kernel_syscall(&s.0.join("removed"), ps5, false, true).unwrap();
        let (control, control_k) = record(&removed, "control.sprx");
        let lines = kernel::import_sites(&control, import(&k)).unwrap();
        assert_eq!(lines.iter().filter(|l| l.contains("site ")).count(), 1);
        assert!(lines.iter().any(|l| l.ends_with(" MISMATCH")), "{lines:?}");
        assert!(!kernel::import_sites(&control, import(&control_k))
            .unwrap()
            .iter()
            .any(|l| l.contains("MISMATCH")));

        // The complete report joins the measured provider and importer to a scratch store by hash.
        let store = Store::init(&s.0.join("store")).unwrap();
        let stored = store.firmware(platform, "1.00").join("caller.sprx");
        std::fs::create_dir_all(stored.parent().unwrap()).unwrap();
        std::fs::write(&stored, &bytes).unwrap();
        std::fs::write(
            store.root.join("MANIFEST.tsv"),
            format!(
                "{}\n{platform}/firmware/1.00/caller.sprx\t{}\t{}\tsynthetic\n",
                atlas_project::store::HEADER,
                atlas_shared::sha256(&bytes),
                bytes.len()
            ),
        )
        .unwrap();
        let locator = Locator {
            home: None,
            store_var: Some(store.root.clone().into_os_string()),
        };
        write_image(&s.0, platform, "provider.sprx", &stub);
        write_image(&s.0, platform, "caller.sprx", &k);
        write_image(&s.0, platform, "provider-copy.sprx", &stub);
        write_image(&s.0, platform, "caller-copy.sprx", &k);
        let before = std::fs::read(
            s.0.join("measured")
                .join(platform)
                .join("images/caller.sprx/kernel.json"),
        )
        .unwrap();
        let (lines, faults) = kernel::report(&s.0, platform, 612, &locator).unwrap();
        assert!(faults.is_empty(), "{faults:?}");
        assert!(lines.iter().any(|l| l.starts_with("stub provider.sprx")));
        assert!(lines.iter().any(|l| l.starts_with("importer caller.sprx")));
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("stub provider.sprx"))
                .count(),
            1
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("importer caller.sprx"))
                .count(),
            1
        );
        assert_eq!(
            before,
            std::fs::read(
                s.0.join("measured")
                    .join(platform)
                    .join("images/caller.sprx/kernel.json")
            )
            .unwrap()
        );
        let (none, faults) = kernel::report(&s.0, platform, 999, &Locator::default()).unwrap();
        assert!(faults.is_empty());
        assert_eq!(none.len(), 1);
        let mut wrong = k.clone();
        let measured = wrong["imports"]["found"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|i| i["nid"] == atlas_shared::nid("syscallStub"))
            .unwrap();
        measured["call"] = json!(999);
        write_image(&s.0, platform, "caller.sprx", &wrong);
        let (_, faults) = kernel::report(&s.0, platform, 612, &locator).unwrap();
        assert!(
            faults.iter().any(|f| f.ends_with(" MISMATCH")),
            "{faults:?}"
        );
        write_image(&s.0, platform, "caller.sprx", &k);
        // A changed store image cannot masquerade as the measured input.
        std::fs::write(&stored, control).unwrap();
        let (_, faults) = kernel::report(&s.0, platform, 612, &locator).unwrap();
        assert!(faults.iter().any(|f| f.contains("sha256 differs")));
    }
}

#[test]
fn measured_inline_sites_stub_calls_and_names_are_read_without_a_store() {
    let s = Scratch::new();
    let path = build_kernel_calls(&s.0.join("build"), false).unwrap();
    let (_, k) = record(&path, "synthetic.sprx");
    let doc = json!({"schema": layout::Family::Library.schema(), "library": "libSceKernelCalls", "kernel": k});
    let dir = s.0.join("measured/ps4/libSceKernelCalls");
    layout::write(
        &dir,
        &doc,
        layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    let names = s.0.join("names/ps4");
    std::fs::create_dir_all(&names).unwrap();
    std::fs::write(names.join("libSceKernelCalls.yaml"), "schema: \"orbatlas-names/1\"\nlibrary: \"libSceKernelCalls\"\nfunctions:\n- function: \"sceKernelCallsStub54\"\n").unwrap();
    let (lines, faults) = kernel::report(&s.0, "ps4", 54, &Locator::default()).unwrap();
    assert!(faults.is_empty(), "{faults:?}");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("stub ") && l.contains("(sceKernelCallsStub54)")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("stub call ")),
        "{lines:?}"
    );
    let (lines, _) = kernel::report(&s.0, "ps4", 20, &Locator::default()).unwrap();
    assert!(lines.iter().any(|l| l.starts_with("inline ")), "{lines:?}");
    assert!(!lines.iter().any(|l| l.starts_with("stub ")));
    let (lines, _) = kernel::report(&s.0, "ps4", 999, &Locator::default()).unwrap();
    assert_eq!(lines.len(), 1);
    std::fs::remove_file(names.join("libSceKernelCalls.yaml")).unwrap();
    let (lines, _) = kernel::report(&s.0, "ps4", 54, &Locator::default()).unwrap();
    assert!(!lines.iter().any(|l| l.contains("(sceKernelCallsStub54)")));
    let external = s.0.join("external/ps4libdoc");
    std::fs::create_dir_all(&external).unwrap();
    std::fs::write(
        external.join("known-names.json"),
        json!({"names": {atlas_shared::nid("sceKernelCallsStub54"): "sceKernelCallsStub54"}})
            .to_string(),
    )
    .unwrap();
    let (lines, _) = kernel::report(&s.0, "ps4", 54, &Locator::default()).unwrap();
    assert!(lines.iter().any(|l| l.contains("(sceKernelCallsStub54)")));
}
