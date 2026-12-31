// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Headers, manual pages and the site, from measured/, external/ and names/ (ps4-abi decision-14,
//! -17, -33, -34).
//!
//! - [`platform`]: the tree of each platform, include/orbis and include/prospero (decision-20).
//! - [`generate`]: include/<tree>, every declaration with its provenance and its asserts, and a
//!   library's constant sets after its prototypes (decision-19): FreeBSD's family by its header, a
//!   person's names as `#define`.
//! - [`kernel_error`]: include/<tree>/kernel_error.h, Sony's kernel errors as FreeBSD's error numbers
//!   (decision-17).
//! - [`availability`]: include/<tree>/availability.json, every export by firmware (ps4-abi decision-29).
//! - [`kernel_summary`]: include/<tree>/kernel-interfaces.json and its CSVs, the syscall numbers and
//!   ioctl commands the measured libraries reach (ATL-88).
//! - [`manuals`]: man/<tree>/man3, a page for every declared function, linted by mandoc (ps4-abi decision-33).
//! - [`libc_report`], [`libc_versions`]: include/libc-report.md, the unprefixed exports against
//!   FreeBSD's pages (ps4-abi decision-17).
//! - [`progress`], [`versions`], [`candidates`], [`flows`]: what is left to name, and why.
//! - [`archive`]: the headers as one reproducible tar.gz, which the site offers (ATL-18).
//! - [`reader`], [`site`]: the public site, which never carries Sony's code (ps4-abi decision-34);
//!   [`type_pages`]: a page for every type it uses (ATL-35).
//! - [`names_dir`]: names/ with the files a session holds edited read in place of the disk's (ATL-17).
//! - [`roots`], [`inputs`]: measured/ as the generator reads it (the firmware table, the other
//!   images and the runs are atlas-shared's, decision-3).
//!
//! ⚠ Every pinned input is passed by the caller: the FreeBSD trees, the clang and mandoc
//! ([`Pinned`]). Nothing here reads pins.toml or knows where the cache is (decision-2).
#![forbid(unsafe_code)]

pub mod archive;
pub mod ascii;
pub mod availability;
pub mod candidates;
pub mod common;
pub mod compile;
pub mod flows;
pub mod generate;
pub mod inputs;
pub mod kernel_error;
pub mod kernel_summary;
pub mod libc_report;
pub mod libc_versions;
pub mod manuals;
pub mod names_dir;
pub mod outputs;
pub mod platform;
pub mod progress;
pub mod reader;
pub mod roots;
pub mod site;
pub mod type_pages;
pub mod versions;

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
    types: atlas_external::freebsd_layout::PinnedTypes,
}

impl Pinned {
    pub fn new(trees: Vec<atlas_external::Tree>, bin: PathBuf, mandoc: PathBuf) -> Pinned {
        Pinned {
            headers: atlas_choices::headers::PinnedHeaders::new(trees.clone(), bin.clone()),
            types: atlas_external::freebsd_layout::PinnedTypes::new(trees.clone(), bin.clone()),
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

    /// The constant families, read from the trees themselves by the pinned clang, each once: the
    /// lookup the check reads them by ([`Self::headers`]).
    pub fn families(&self) -> atlas_choices::names::FamiliesOf<'_> {
        atlas_choices::names::FamiliesOf(&self.headers)
    }

    /// The trees' types as the decompiler's carried prototypes resolve them, each laid out once:
    /// what the site's type pages describe FreeBSD's types by (ATL-35).
    pub fn types(&self) -> &atlas_external::freebsd_layout::PinnedTypes {
        &self.types
    }

    /// The pinned tree named `name` (`11`).
    pub fn tree(&self, name: &str) -> Option<&atlas_external::Tree> {
        self.trees.iter().find(|t| t.name == name)
    }

    /// The pinned mandoc.
    pub fn mandoc(&self) -> &Path {
        &self.mandoc
    }
}

/// The standard Unlicense, applied to generated outputs except third-party material.
pub const UNLICENSE: &str = include_str!("UNLICENSE");
