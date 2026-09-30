// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What atlas-app's tests read: the pinned tools as the application locates them ([`settings`]),
//! SCE modules built from the synthetic C ([`sce_module`]), and the reference data
//! (atlas_testkit::reference, [`root`]). ⚠ A missing input is a failure, never a skip.
#![allow(dead_code)]

use atlas_app::settings::Settings;

/// The synthetic modules, built by the pinned LLVM (ps4-abi's abi-core/tests/support/sce_module.rs).
#[allow(unused_imports)]
pub use atlas_testkit::sce as sce_module;

/// The pinned tools, as the running application locates them (`atlas_app::settings::current`).
pub fn settings() -> Settings {
    atlas_app::settings::current()
        .unwrap_or_else(|e| panic!("{e}"))
        .clone()
}

/// The reference data's directories, extracted once (atlas_testkit::reference::root). ⚠ Read
/// only: a test that changes a file copies it into a scratch directory first.
pub fn root() -> &'static std::path::Path {
    atlas_testkit::reference::root()
}
