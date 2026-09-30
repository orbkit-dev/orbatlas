// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library shipped as more than one image (ABI-149): libSceGnmDriverForNeoMode.sprx exports the
//! libraries libSceGnmDriver.sprx does, by the same NIDs. The header speaks for the base image; each
//! other image is measured beside it on every regeneration, and every fact compared, and recorded in
//! the base file under `other_images`. ⚠ A difference is recorded as one and never merged into the
//! base image's facts.
//!
//! Both sides are measured from the callee alone, with no caller corpus: what callers show is a fact
//! about the callers and the NID, not about either image, so it is not what differs between them.
//!
//! An other image has a [`Role`] (ABI-154): a variant, loaded in place of the base image in some
//! mode (the Neo driver), or a system image, loaded only by a system process (libkernel_sys.sprx).
//! What only a system image exports is declared in a header of its own
//! ([`crate::roots::system_image`]).
//!
//! This is the generator's side: what a measured file records of its other images, read. Measuring
//! and recording them is the ingest's (atlas-measure).

// What an other image is, and what a measured file records of it: atlas-shared's (decision-3),
// which atlas-measure records by.
pub use atlas_shared::images::{only_in, role, verdicts, Role, Verdict};
