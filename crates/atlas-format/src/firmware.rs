// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The firmware table (ps4-abi decision-29 §6): every firmware this repository measures, as the stated way a
//! console run names it (ps4-abi ABI-90) and the words a dump of it carries (ATL-66.2). The reference row is
//! ps4-abi decision-23's. `ingest-klog` holds every run to a row and routes its facts by it; `store
//! add-firmware` holds a dump to one where a row states what the dump carries; docs/hardware-schema.md, "The
//! firmware table". In atlas-format (decision-8) because atlas-measure routes a run by it and atlas-generate
//! reads it.

use serde_json::{json, Value};

use crate::conventions::{DEFAULT_PLATFORM, REFERENCE};

/// How the file name of a PS5 library's native build ends. PS5's libSceSysmodule loads that file for
/// a PS5 program, and the plain `<name>.sprx` for a PS4 program. PS4 has no such file.
pub const NATIVE: &str = ".native.sprx";

/// One firmware, as a person stated it from the first stamp its console printed or the first dump of
/// it. ⚠ A stated row, not a derivation: no rule from the stamp's string, or from a word a dump
/// carries, to the firmware's name is claimed, so a stamp or a dump that is no row's names no
/// firmware this repository describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// `ps4` or `ps5` ([`atlas_shared::platforms::PLATFORMS`]).
    pub platform: &'static str,
    /// As `measured/` and the store name it, e.g. `11.00`.
    pub firmware: &'static str,
    /// What `sceKernelGetSystemSwVersion` gave, as a run's stamp prints it: the string and the value.
    /// `None`: no console run of this firmware has printed one, so no run is held to the row.
    pub stamp: Option<(&'static str, u32)>,
    /// The SDK a process built for this firmware carries (ps4-abi decision-29 §4, `sdk_since`), observed on
    /// its console. `None`: not yet stated.
    pub sdk: Option<u32>,
    /// What the firmware's own images carry in their param block (the module param a module's
    /// `PT_SCE_MODULEPARAM` maps, the process param an executable's `PT_SCE_PROCPARAM` maps), read
    /// from a dump of it: `(offset in the block, the u32 there)`, as the most images of the dump carry
    /// them (ATL-66.2). A dump whose images carry these words most is a dump of this firmware. What
    /// the words mean is not claimed. Empty: no dump of it was read.
    pub carried: &'static [(u32, u32)],
}

/// Every stated row. A person adds one in a tool commit, from the first stamp a new console prints
/// or the first dump of a firmware.
///
/// The reference row's `sdk` is not stated: the one value seen (0x11008001, run 2026-09-26-modlist)
/// is GoldHEN's payloader's, printed before the stamp recorded it (ps4-abi ABI-114), and a row states what a
/// process built for the firmware carries. Its `carried` word was read from the store's 11.00 dump
/// (2026-10-11): 387 of its 413 module params carry 0x11008001 at +0x10, the others older words.
///
/// PS5 7.00 (ATL-66.2) is read from the first PS5 dump (owner, 2026-10-11) and from nothing else: no
/// console run has printed a stamp for it, so it has none, and no `sdk` is stated. 521 of its 537
/// images carry a module param (version 3 at +0xc): 0x10590001 at +0x10 in every one, 0x07000044 at
/// +0x14 in 505 of them (the others 0x07000002 to 0x07000038). 14 carry a process param (version 5),
/// the same two words in 13 of them; 2 carry neither. libkernel names the sysctls
/// `kern.sdk_version` and `kern.ps4_sdk_version`; which word is which is not read.
///
/// PS5 13.60 (ATL-66.9) is read from the owner's dump (2026-12-15) and replaces 7.00 as the base
/// PS5 firmware ([`base`]); the older dump's row stays. Its stamp is what the first run on a PS5
/// printed (orbsdk, 2027-01-01, atl-107.120): `sceKernelGetSystemSwVersion` answers 13.590.001 on a
/// console whose system software is 13.60, as it answers 11.008.001 on a PS4 with 11.00. No `sdk` is
/// stated. The store holds 551 files; `store add-firmware` reported 522
/// of its 550 images carrying 0x13590001 at +0x10 and 0x13600007 at +0x14 in their param. Its
/// `system/common/lib/store.prx` is a PS4 image, as in 7.00. These counts and words are the owner's
/// report, not a new reading of the store; what the words mean is not claimed.
pub const ROWS: &[Row] = &[
    Row {
        platform: "ps4",
        firmware: REFERENCE,
        stamp: Some(("11.008.001", 0x1100_8001)),
        sdk: None,
        carried: &[(0x10, 0x1100_8001)],
    },
    Row {
        platform: "ps5",
        firmware: "7.00",
        stamp: None,
        sdk: None,
        carried: &[(0x10, 0x1059_0001), (0x14, 0x0700_0044)],
    },
    Row {
        platform: "ps5",
        firmware: PS5_BASE,
        stamp: Some(("13.590.001", 0x1359_0001)),
        sdk: None,
        carried: &[(0x10, 0x1359_0001), (0x14, 0x1360_0007)],
    },
];

/// PS5's base firmware (ATL-66.9).
const PS5_BASE: &str = "13.60";

/// The base firmware of `platform`: the one whose files lie in `measured/<platform>/` itself, where
/// another firmware's lie below `firmware/<fw>/`. PS4's is the reference firmware (ps4-abi decision-23).
pub fn base(platform: &str) -> Option<&'static str> {
    match platform {
        DEFAULT_PLATFORM => Some(REFERENCE),
        "ps5" => Some(PS5_BASE),
        _ => None,
    }
}

/// Where the facts of a run go: the root of its platform and firmware (ps4-abi decision-29 §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Root {
    pub platform: &'static str,
    pub firmware: &'static str,
}

impl Root {
    /// The root of `row`'s platform and firmware.
    pub fn of(row: &Row) -> Root {
        Root {
            platform: row.platform,
            firmware: row.firmware,
        }
    }

    /// Whether it is of its platform's base firmware.
    pub fn is_base(&self) -> bool {
        base(self.platform) == Some(self.firmware)
    }

    /// Its directory below `measured/`: `ps5`, or `ps4/firmware/9.00`.
    pub fn dir(&self) -> String {
        match self.is_base() {
            true => self.platform.to_string(),
            false => format!("{}/firmware/{}", self.platform, self.firmware),
        }
    }
}

/// The reference row's stamp, as ps4-abi ABI-90 stated it.
pub const REFERENCE_STAMP: (&str, u32) = match ROWS[0].stamp {
    Some(s) => s,
    None => panic!("the reference row has a stamp"),
};

/// The row of `platform` whose stamp is `firmware <string> (0x<hex>)`, in `rows`. Both fields must
/// be the row's: the string alone, or the value alone, is not enough. A row with no stamp is no
/// run's, and a row of another platform is not this run's (atl-107.120).
pub fn row_of_stamp<'r>(
    rows: &'r [Row],
    platform: &str,
    string: &str,
    hex: &str,
) -> Result<&'r Row, String> {
    let value = u32::from_str_radix(hex, 16)
        .map_err(|_| format!("the stamp's firmware value 0x{hex} is not a 32-bit number"))?;
    let stamped = |r: &&Row| r.stamp == Some((string, value));
    let of = |r: &&Row| r.platform == platform;
    if let Some(row) = rows.iter().filter(of).find(stamped) {
        return Ok(row);
    }
    let said = format!("the stamp says firmware {string} (0x{value:08x})");
    Err(match rows.iter().find(stamped) {
        Some(other) => another(&said, other, platform),
        None => format!(
            "{said}, which is not the reference \
             firmware {REFERENCE} nor any other row of the firmware table: {}. A new console's \
             row is stated in crates/atlas-format/src/firmware.rs (decision-29 §6)",
            stated(rows)
        ),
    })
}

/// The row of `platform` a run record's `firmware` names in `rows`: the row's firmware as a person
/// wrote it in a flat record, or its stamp's string, which `ps4-abi record` copies into a directory
/// record. Only a row with a stamp is a run's: a firmware no console run has stamped names no run's
/// row. The platform is the run's place's: both platforms have a firmware 9.00.
pub fn row_of_record<'r>(
    rows: &'r [Row],
    platform: &str,
    firmware: Option<&str>,
) -> Result<&'r Row, String> {
    let Some(f) = firmware else {
        return Err(format!(
            "the record names no firmware, so nothing holds the run to a row of the firmware table \
             (the reference firmware {REFERENCE}, decision-23)"
        ));
    };
    let named = |r: &&Row| r.stamp.is_some_and(|(s, _)| s == f || f == r.firmware);
    let of = |r: &&Row| r.platform == platform;
    if let Some(row) = rows.iter().filter(of).find(named) {
        return Ok(row);
    }
    let said = format!("the record says firmware {f}");
    Err(match rows.iter().find(named) {
        Some(other) => another(&said, other, platform),
        None => format!(
            "{said}, which is not the reference firmware {REFERENCE} \
             nor any other row of the firmware table: {}",
            stated(rows)
        ),
    })
}

/// Why `other`, a row of another platform, is not the row of a run of `platform`.
fn another(said: &str, other: &Row, platform: &str) -> String {
    format!(
        "{said}, the {} row {}, and the run is a {} run: a run of one platform is never the \
         other's (atl-107.120)",
        other.platform.to_uppercase(),
        other.firmware,
        platform.to_uppercase()
    )
}

/// The row of `platform` in `rows` whose `carried` words are all among `words`, the `(offset, u32)`
/// of the param block the most images of a dump carry (ATL-66.2); `None` where no row states them.
pub fn row_of_dump<'r>(rows: &'r [Row], platform: &str, words: &[(u32, u32)]) -> Option<&'r Row> {
    rows.iter().find(|r| {
        r.platform == platform
            && !r.carried.is_empty()
            && r.carried.iter().all(|w| words.contains(w))
    })
}

/// The rows, as a refusal lists them.
fn stated(rows: &[Row]) -> String {
    rows.iter()
        .map(|r| match r.stamp {
            Some((s, v)) => format!("{} {} stamped {s} (0x{v:08x})", r.platform, r.firmware),
            None => format!("{} {} (no run stamped it)", r.platform, r.firmware),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The firmware of `platform` a stamp names, among the stated [`ROWS`].
pub fn of_stamp(platform: &str, string: &str, hex: &str) -> Result<&'static str, String> {
    row_of_stamp(ROWS, platform, string, hex).map(|r| r.firmware)
}

/// The firmware of `platform` a run record's `firmware` names, among the stated [`ROWS`].
pub fn of_record(platform: &str, firmware: Option<&str>) -> Result<&'static str, String> {
    row_of_record(ROWS, platform, firmware).map(|r| r.firmware)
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
