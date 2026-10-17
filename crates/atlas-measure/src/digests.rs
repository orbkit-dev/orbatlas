// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The digests build.rs made of the measuring code (decision-26): one per kind of fact, the files
//! of that kind are made at; the sweep's, its cache is keyed by; and all of them together, a
//! project's.

use std::collections::BTreeMap;

use atlas_format::layout::Family;

/// Every kind's digest together, computed by `build.rs`: what a project records as the digest its
/// measured/ is at (`orbatlas.measuring_digest`). A content digest rather than a git revision, so a
/// file regenerated at a later commit that changed nothing it is made from is byte-identical.
pub const MEASURING_DIGEST: &str = env!("ORBATLAS_MEASURING_DIGEST");

/// What `build.rs` hashed, `;`-separated: tests/measuring_sources.rs holds it to the modules the
/// ingest and the sweep reach.
pub const MEASURING_SOURCES: &str = env!("ORBATLAS_MEASURING_SOURCES");

/// Each kind's digest, as build.rs's `KINDS` names it (a corpus's under `callers/`),
/// `<kind>=<digest>;…`: the digest a file of that kind is made at.
pub const KIND_DIGESTS: &str = env!("ORBATLAS_KIND_DIGESTS");

/// Each group of the measuring code (build.rs's `GROUPS`), `<group>=<digest>=<file>,…;…`.
pub const GROUPS: &str = env!("ORBATLAS_GROUPS");

/// The digest of what the sweep of a caller corpus runs (build.rs's `SWEEP`), which its cache is
/// keyed by.
pub const SWEEP_DIGEST: &str = env!("ORBATLAS_SWEEP_DIGEST");

/// Every kind's digest this build makes `family`'s files at, by kind.
pub fn digests(family: Family) -> BTreeMap<String, String> {
    family
        .kinds()
        .iter()
        .map(|k| (k.to_string(), kind_digest(family, k)))
        .collect()
}

/// The digest this build makes `family`'s file of `kind` at. A kind build.rs does not name has
/// none: an empty digest, which no file records.
pub fn kind_digest(family: Family, kind: &str) -> String {
    let name = family.kind_name(kind);
    KIND_DIGESTS
        .split(';')
        .filter_map(|e| e.split_once('='))
        .find(|(k, _)| *k == name)
        .map_or_else(String::new, |(_, d)| d.to_string())
}
