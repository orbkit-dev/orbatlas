// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What atlas-app's tests read: the pinned tools as the application locates them ([`settings`]),
//! SCE modules built from the synthetic C ([`sce_module`]), and the reference data
//! (atlas_testkit::reference, [`root`]). ⚠ A missing input is a failure, never a skip.
#![allow(dead_code)]

use atlas_app::settings::{Settings, Tools};

/// The synthetic modules, built by the pinned LLVM (ps4-abi's abi-core/tests/support/sce_module.rs).
#[allow(unused_imports)]
pub use atlas_testkit::sce as sce_module;

/// The pinned tools, as a front end locates them (`Settings::located`).
pub fn settings() -> Settings {
    tools().settings().unwrap_or_else(|e| panic!("{e}")).clone()
}

/// The pinned tools a session is given, located once for every test of a binary, so what is read
/// through them (the headers laid out, the constant families) is read once.
pub fn tools() -> &'static Tools {
    static TOOLS: std::sync::OnceLock<Tools> = std::sync::OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut settings = Settings::located().unwrap_or_else(|e| panic!("{e}"));
        settings.sce_symbols = sce_symbols();
        Tools::new(settings)
    })
}

/// atlas-testkit's synthetic sce_symbols list (decision-20): a test never reads the pinned one.
pub fn sce_symbols() -> atlas_external::sce_symbols::At {
    let (dir, commit, files) = atlas_testkit::sce_symbols::synthetic();
    atlas_external::sce_symbols::At { dir, commit, files }
}

/// The reference data's directories, extracted once (atlas_testkit::reference::root). ⚠ Read
/// only: a test that changes a file copies it into a scratch directory first.
pub fn root() -> &'static std::path::Path {
    atlas_testkit::reference::root()
}

/// What the tests write for themselves, in place of the reference's (decision-22).
pub mod ime;

/// external/freebsd-man as `atlas-cli external-freebsd-man` writes it from the pinned trees for a
/// data repository that names nothing: FreeBSD's descriptions, generated once per test binary into
/// a directory of its own, never read from the reference.
pub fn freebsd_man() -> &'static std::path::Path {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let root =
            std::env::temp_dir().join(format!("atlas-app-freebsd-man-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        std::fs::create_dir_all(root.join("names")).expect("mkdir");
        let out = root.join(atlas_external::freebsd_doc::DIR);
        let paths = atlas_generate::reader::Paths {
            measured: root.join("measured"),
            names: root.join("names"),
            external: root.join("external/ps4libdoc"),
            freebsd_man: out.clone(),
            include: root.join("include"),
        };
        let files = atlas_generate::outputs::freebsd_man(&paths, &settings().pinned())
            .unwrap_or_else(|e| panic!("{e}"));
        for (name, text) in files {
            let to = out.join(name);
            std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
            std::fs::write(to, text).expect("written");
        }
        out
    })
}

/// decision-25: tiny's shell assemblies ([`atlas_app::tiny::SHELLS`]), atlas-testkit's synthetic
/// CIL, built into `out`, as `cargo xtask record` builds them: what tiny's store holds where a
/// test is held to a recording of it.
pub fn shells(out: &std::path::Path) -> Vec<(String, std::path::PathBuf)> {
    atlas_app::tiny::SHELLS
        .iter()
        .map(|(p, ns, n, members)| {
            let types = [(*ns, *n, *members)];
            let file = atlas_testkit::cil::assembly_file(&out.join("shell"), p, &types)
                .unwrap_or_else(|e| panic!("{e}"));
            (p.to_string(), file)
        })
        .collect()
}

/// Evidence for an edit, taken from this synthetic function's listing.
pub fn reading(app: &dyn atlas_api::Atlas, function: &atlas_api::FunctionId) -> atlas_api::Source {
    let listing = app
        .listing(app.revision(), function)
        .expect("synthetic listing");
    let at = listing
        .lines
        .iter()
        .find_map(|line| line.address)
        .expect("synthetic instruction");
    atlas_api::Source::Reading {
        corpus: None,
        image: listing.image.expect("synthetic image"),
        at: format!("{at:#x}"),
    }
}
