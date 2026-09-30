// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The firmware table (decision-29 §6): every firmware this repository measures, as the stated way a
//! console run names it (ABI-90). The reference row is decision-23's. `ingest-klog` holds every run
//! to a row and routes its facts by it; docs/hardware-schema.md, "The firmware table".

// The firmware everything in `measured/` itself describes, as `measured/` and the module cache name
// it; another row's facts go to `measured/firmware/<fw>/`. The names check's, one copy.
pub use atlas_choices::measured::REFERENCE;

/// One firmware, as a person stated it from the first stamp its console printed. ⚠ A stated row, not
/// a derivation: no rule from the stamp's string to the firmware's name is claimed, so a stamp that
/// is no row's names no firmware this repository describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// `ps4` or `ps5` (`crate::roots::PLATFORMS`).
    pub platform: &'static str,
    /// As `measured/` and the module cache name it, e.g. `11.00`.
    pub firmware: &'static str,
    /// What `sceKernelGetSystemSwVersion` gave, as a run's stamp prints it: the string and the value.
    pub stamp: &'static str,
    pub value: u32,
    /// The SDK a process built for this firmware carries (decision-29 §4, `sdk_since`), observed on
    /// its console. `None`: not yet stated.
    pub sdk: Option<u32>,
}

/// Every stated row. A person adds one in a tool commit, from the first stamp a new console prints.
/// The reference row's `sdk` is not stated: the one value seen (0x11008001, run 2026-09-26-modlist)
/// is GoldHEN's payloader's, printed before the stamp recorded it (ABI-114), and a row states what a
/// process built for the firmware carries.
pub const ROWS: &[Row] = &[Row {
    platform: "ps4",
    firmware: REFERENCE,
    stamp: "11.008.001",
    value: 0x1100_8001,
    sdk: None,
}];
