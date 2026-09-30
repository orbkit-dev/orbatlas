// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Measures a library into measured/: the probe's runs over an image ([`ingest`]), the call sites of
//! every caller corpus ([`ceilings`], [`corpus`]), and a console's runs cut from its klog
//! ([`hardware`]). Carried from ps4-abi's abi-core (ATL-5.7). The platform's images are
//! atlas-image's, the running is atlas-probe's, FreeBSD's syscall table and ps4libdoc's names
//! atlas-external's, and the format and the validator every file is held to atlas-format's
//! (decision-8).
//!
//! ⚠ Every input is passed by the caller: the image, the corpora, the FreeBSD table, the klogs, the
//! external/ tree. Nothing here reads pins.toml or knows where the store is.
#![forbid(unsafe_code)]

pub mod ceilings;
pub mod corpus;
pub mod gates;
pub mod globals;
pub mod hardware;
pub mod hints;
pub mod images;
pub mod ingest;
pub mod variadic;
pub mod wrappers;

// decision-8: the validator is atlas-format's. Re-exported until atlas-app's call sites
// (commands/measure.rs, tests/flow.rs) name atlas-format after ATL-6.
pub use atlas_format::validate;
// decision-3: the firmware table and the roots' platforms, which atlas-generate reads too.
pub use atlas_shared::{firmware, roots};
// What a call through an import leaves in rax: an ingest option a caller names (atlas-app's
// `measure --import-return`), which may not hold atlas-probe itself.
pub use atlas_probe::ImportReturn;
