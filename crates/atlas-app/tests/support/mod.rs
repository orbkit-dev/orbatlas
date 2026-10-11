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
