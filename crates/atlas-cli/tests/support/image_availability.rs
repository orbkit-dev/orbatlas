// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same binary-removal table for MCP and describe's queue consumers.
use atlas_api::{Atlas, FunctionId, UnavailableImage};
use atlas_app::{api::App, launch::Inputs, settings::Settings, tiny};
use std::collections::BTreeSet;

pub(crate) const BASE: &str = "libSceTiny.sprx";
pub(crate) const ALTERNATE: &str = "libSceTiny_sys.sprx";

pub(crate) fn table(mut check: impl FnMut(&App, Option<&str>)) {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
        &["fnBumps", "fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let settings = Settings::located().unwrap();
    let images = tiny::image_reads(&root, &base, &alternate, &settings).unwrap();
    drop(images);
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    let binaries = [BASE, ALTERNATE].map(|name| std::fs::read(modules.join(name)).unwrap());
    for removed in [None, Some(ALTERNATE), Some(BASE)] {
        for (name, raw) in [BASE, ALTERNATE].into_iter().zip(&binaries) {
            std::fs::write(modules.join(name), raw).unwrap();
        }
        if let Some(name) = removed {
            std::fs::remove_file(modules.join(name)).unwrap();
        }
        let mut inputs = Inputs::new(root.path(), root.join("store"), settings.clone());
        inputs.pinned_pages = false;
        inputs.review_cache = Some(root.join("reviews"));
        let app = App::open(inputs, None, tiny::TINY, "synthetic image availability").unwrap();
        check(&app, removed);
    }
}

pub(crate) fn diagnostics(items: &[UnavailableImage], removed: Option<&str>) {
    assert_eq!(items.len(), usize::from(removed.is_some()), "{items:?}");
    if let Some(name) = removed {
        assert_eq!(items[0].library, tiny::TINY);
        assert_eq!(items[0].image, name);
        assert!(items[0].reason.contains(name), "{items:?}");
        assert!(
            (items[0].reason.contains("No ") || items[0].reason.contains("not found")),
            "{items:?}"
        );
    }
}

pub(crate) fn queue(app: &App, removed: Option<&str>) -> BTreeSet<FunctionId> {
    let mut attempted = Vec::new();
    loop {
        let next = app
            .next_function_after(app.revision(), &[tiny::TINY.into()], &attempted)
            .unwrap();
        diagnostics(&next.unavailable_images, removed);
        if next.functions.is_empty() {
            break;
        }
        for f in next.functions {
            assert!(!attempted.contains(&f.id));
            attempted.push(f.id);
        }
    }
    attempted.into_iter().map(|id| id.function).collect()
}

pub(crate) fn readable(rows: &BTreeSet<FunctionId>, removed: Option<&str>) -> BTreeSet<FunctionId> {
    rows.iter()
        .filter(|id| Some(id.image.as_deref().unwrap_or(BASE)) != removed)
        .cloned()
        .collect()
}
