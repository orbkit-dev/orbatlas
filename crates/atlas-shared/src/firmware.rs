// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The firmware table (ps4-abi decision-29 §6): every firmware this repository measures, as the stated way a
//! console run names it (ps4-abi ABI-90). The reference row is ps4-abi decision-23's. `ingest-klog` holds every run
//! to a row and routes its facts by it; docs/hardware-schema.md, "The firmware table". In
//! atlas-shared (decision-3) because atlas-measure routes a run by it and atlas-generate reads it.

use serde_json::{json, Value};

/// The firmware everything in `measured/` itself describes.
pub use crate::measured::REFERENCE;

/// One firmware, as a person stated it from the first stamp its console printed. ⚠ A stated row, not
/// a derivation: no rule from the stamp's string to the firmware's name is claimed, so a stamp that
/// is no row's names no firmware this repository describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// `ps4` or `ps5` ([`crate::roots::PLATFORMS`]).
    pub platform: &'static str,
    /// As `measured/` and the module cache name it, e.g. `11.00`.
    pub firmware: &'static str,
    /// What `sceKernelGetSystemSwVersion` gave, as a run's stamp prints it: the string and the value.
    pub stamp: &'static str,
    pub value: u32,
    /// The SDK a process built for this firmware carries (ps4-abi decision-29 §4, `sdk_since`), observed on
    /// its console. `None`: not yet stated.
    pub sdk: Option<u32>,
}

/// Every stated row. A person adds one in a tool commit, from the first stamp a new console prints.
/// The reference row's `sdk` is not stated: the one value seen (0x11008001, run 2026-09-26-modlist)
/// is GoldHEN's payloader's, printed before the stamp recorded it (ps4-abi ABI-114), and a row states what a
/// process built for the firmware carries.
pub const ROWS: &[Row] = &[Row {
    platform: "ps4",
    firmware: REFERENCE,
    stamp: "11.008.001",
    value: 0x1100_8001,
    sdk: None,
}];

/// The reference row's stamp, as ps4-abi ABI-90 stated it.
pub const REFERENCE_STAMP: (&str, u32) = (ROWS[0].stamp, ROWS[0].value);

/// The row whose stamp is `firmware <string> (0x<hex>)`, in `rows`. Both fields must be the row's:
/// the string alone, or the value alone, is not enough.
pub fn row_of_stamp<'r>(rows: &'r [Row], string: &str, hex: &str) -> Result<&'r Row, String> {
    let value = u32::from_str_radix(hex, 16)
        .map_err(|_| format!("the stamp's firmware value 0x{hex} is not a 32-bit number"))?;
    rows.iter()
        .find(|r| (r.stamp, r.value) == (string, value))
        .ok_or_else(|| {
            format!(
                "the stamp says firmware {string} (0x{value:08x}), which is not the reference \
                 firmware {REFERENCE} nor any other row of the firmware table: {}. A new console's \
                 row is stated in crates/atlas-shared/src/firmware.rs (decision-29 §6)",
                stated(rows)
            )
        })
}

/// The row a run record's `firmware` names in `rows`: the row's firmware as a person wrote it in a
/// flat record, or its stamp's string, which `ps4-abi record` copies into a directory record.
pub fn row_of_record<'r>(rows: &'r [Row], firmware: Option<&str>) -> Result<&'r Row, String> {
    match firmware {
        Some(f) => rows
            .iter()
            .find(|r| f == r.firmware || f == r.stamp)
            .ok_or_else(|| {
                format!(
                    "the record says firmware {f}, which is not the reference firmware {REFERENCE} \
                     nor any other row of the firmware table: {}",
                    stated(rows)
                )
            }),
        None => Err(format!(
            "the record names no firmware, so nothing holds the run to a row of the firmware table \
             (the reference firmware {REFERENCE}, decision-23)"
        )),
    }
}

/// The rows, as a refusal lists them.
fn stated(rows: &[Row]) -> String {
    rows.iter()
        .map(|r| {
            format!(
                "{} {} stamped {} (0x{:08x})",
                r.platform, r.firmware, r.stamp, r.value
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The firmware a stamp names, among the stated [`ROWS`].
pub fn of_stamp(string: &str, hex: &str) -> Result<&'static str, String> {
    row_of_stamp(ROWS, string, hex).map(|r| r.firmware)
}

/// The firmware a run record's `firmware` names, among the stated [`ROWS`].
pub fn of_record(firmware: Option<&str>) -> Result<&'static str, String> {
    row_of_record(ROWS, firmware).map(|r| r.firmware)
}

/// Where the stamp's two fields were read from in the buffer `sceKernelGetSystemSwVersion` filled.
/// ⚠ A reading, not a measurement: the harness took the offsets from a declaration (orbsdk's, then
/// `abi-core/runtime/ps4abi.c`'s), and no run has measured which bytes are the string and which the
/// value. A wrong reading would show in these two fields and nowhere else.
pub fn sw_version_reading() -> Value {
    json!({
        "firmware": "bytes [8, 0x24) read as a NUL-terminated string",
        "sw_version": "bytes [0x24, 0x28) read as a little-endian u32",
        "is": "a reading, not a measurement: the offsets are the harness's declaration of the \
               structure, which no run has measured. A directory run's record copies firmware \
               from here",
        "task": "ABI-90",
    })
}
