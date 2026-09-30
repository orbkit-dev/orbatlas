// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Headers, manual pages and the site, from measured/, external/ and names/ (ps4-abi decision-14,
//! -17, -33, -34).
//!
//! - [`generate`]: include/orbis, every declaration with its provenance and its asserts.
//! - [`availability`]: include/orbis/availability.json, every export by firmware (decision-29).
//! - [`manuals`]: man/man3, a page for every declared function, linted by mandoc (decision-33).
//! - [`libc_report`], [`libc_versions`]: include/libc-report.md, the unprefixed exports against
//!   FreeBSD's pages (decision-17).
//! - [`progress`], [`versions`], [`candidates`], [`flows`]: what is left to name, and why.
//! - [`reader`], [`site`]: the public site, which never carries Sony's code (decision-34).
//! - [`roots`], [`images`], [`firmware`], [`inputs`]: measured/ as the generator reads it.
//!
//! ⚠ Every pinned input is passed by the caller: the FreeBSD trees, the clang and mandoc
//! ([`Pinned`]). Nothing here reads pins.toml or knows where the cache is (decision-2).
#![forbid(unsafe_code)]

pub mod ascii;
pub mod availability;
pub mod candidates;
pub mod flows;
pub mod generate;
pub mod images;
pub mod inputs;
pub mod libc_report;
pub mod libc_versions;
pub mod manuals;
pub mod outputs;
pub mod progress;
pub mod reader;
pub mod roots;
pub mod site;
pub mod versions;

// decision-3: the firmware table and the ioctl decoder, one copy each, which atlas-measure reads too.
pub use atlas_shared::{firmware, ioccom};

use std::path::{Path, PathBuf};

/// The pinned inputs the generator reads, as the caller located them (at run time atlas-app, from
/// the project's pins; in tests atlas-testkit): every FreeBSD tree in pins.toml's order, the pinned
/// LLVM's `bin` (its clang lays FreeBSD's structures out) and the pinned mandoc, which lints every
/// manual page and renders the site's.
pub struct Pinned {
    pub trees: Vec<atlas_external::Tree>,
    pub bin: PathBuf,
    pub mandoc: PathBuf,
    headers: atlas_choices::headers::PinnedHeaders,
}

impl Pinned {
    pub fn new(trees: Vec<atlas_external::Tree>, bin: PathBuf, mandoc: PathBuf) -> Pinned {
        Pinned {
            headers: atlas_choices::headers::PinnedHeaders::new(trees.clone(), bin.clone()),
            trees,
            bin,
            mandoc,
        }
    }

    /// The trees as the names check looks a `freebsd` source up in them, each structure laid out
    /// once.
    pub fn headers(&self) -> &atlas_choices::headers::PinnedHeaders {
        &self.headers
    }

    /// The constant families, read from the trees themselves by the pinned clang.
    pub fn families(&self) -> atlas_external::constants::Pinned<'_> {
        atlas_external::constants::Pinned {
            trees: &self.trees,
            bin: &self.bin,
        }
    }

    /// The pinned mandoc.
    pub fn mandoc(&self) -> &Path {
        &self.mandoc
    }
}
