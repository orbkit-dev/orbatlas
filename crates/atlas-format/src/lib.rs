// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! measured/ and a console's facts as their readers read them (decision-8): typed read models of a
//! library's measurement ([`measured::Measured`]: a function record, its floors and ceilings with
//! their bases kept apart, its layouts and gates), of a caller corpus ([`callers::Corpus`]) and of a
//! console's runs ([`hardware::Hardware`], [`runs`]); the conventions they are written in
//! ([`measured`], [`schema`]); the validator every file is held to ([`validate`]); and two
//! measurements of a library compared ([`compare`]).
//!
//! ⚠ A read model loses nothing: what it does not type it keeps (`rest`), so a file the validator
//! accepts, read and written back, is the file (tests/models.rs, over the reference data). A model
//! requires only a fact's number and what identifies it, and the validator the rest, so a reader
//! of a fragment (an overlay's, a test's) reads what is there; [`measured::read`] reads one. The
//! writer is atlas-measure's; it still writes `serde_json::Value`, byte for byte as before.
//!
//! Depends on atlas-shared alone of ours, and sits below atlas-measure, atlas-choices,
//! atlas-generate, atlas-decomp and atlas-app.
#![forbid(unsafe_code)]

pub mod callers;
pub mod compare;
pub mod hardware;
pub mod measured;
pub mod schema;
pub mod validate;

/// A console's runs under hardware/: the manifests, the run ids and the calls each declares.
/// ⚠ Still atlas-shared's (its lib.rs is hashed into the measuring digest); it moves here in the
/// digest batch (ATL-7.7).
pub use atlas_shared::runs;
