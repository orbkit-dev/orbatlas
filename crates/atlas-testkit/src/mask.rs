// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-14's mask as ATL-9.2 applied it to the data: the reference (ps4-abi's b2e04c4), which
//! predates it, as orbdata holds it, its console's user id masked. A test that ingests the
//! reference's hardware/ reads [`hardware`]'s copy, and holds the output to the reference's
//! measured/hardware through [`measured`]. These are replacements of the reference's own id, the one
//! data set they are for; atlas-measure's tests/klog_cut.rs holds [`klog`] to the tool's cut over
//! every klog of the reference, and the masked records to the ingest, so the two cannot drift.
//! Depends on nothing, so a front end's tests include this file by its path, as rename.rs.
//!
//! Until the reference moves to orbdata (ATL-9.6), whose data is masked.

use std::path::Path;

/// The reference console's user id as the harness and the shell print it.
const DECIMAL: &str = "1592597760";
const BYTES: &str = "00 1d ed 5e";
const HEX: &str = "5eed1d00";

/// What decision-14 writes in place of the id.
const TOKEN: &str = "<user>";

/// A klog of the reference's, as the cut writes it: scePadInit's decimal and the login list's
/// int32 (`sce.users`' dump) masked.
pub fn klog(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            let line = line.replace(&format!("user id {DECIMAL}"), &format!("user id {TOKEN}"));
            if line.contains("<118>sce.users") {
                line.replace(BYTES, TOKEN)
            } else {
                line
            }
        })
        .collect()
}

/// A run's record of the reference's, as a person masks it: the corroboration's bytes, reads_as and
/// quoted shell line.
pub fn record(text: &str) -> String {
    text.replace(
        &format!("\"bytes\": \"{BYTES}\""),
        &format!("\"bytes\": \"{TOKEN}\""),
    )
    .replace(&format!("user id 0x{HEX}"), &format!("user id {TOKEN}"))
    .replace(&format!("userId = {HEX}"), &format!("userId = {TOKEN}"))
}

/// A measured/hardware file of the reference's, as the masked runs give it: [`record`]'s
/// replacements, the list's `first_fill_dump`, and each run's `log_sha256` of `shas`
/// (`(unmasked, masked)`, from [`hardware`]).
pub fn measured(text: &str, shas: &[(String, String)]) -> String {
    let dump = format!("\"first_fill_dump\": \"{BYTES}");
    let masked_dump = format!("\"first_fill_dump\": \"{TOKEN}");
    shas.iter().fold(
        record(text).replace(&dump, &masked_dump),
        |t, (old, new)| t.replace(old, new),
    )
}

/// The reference's hardware/ at `from` copied to `to`, every klog through [`klog`] and every
/// record through [`record`]: what orbdata's hardware/ holds. Each klog whose bytes changed, as
/// `(sha256 before, sha256 after)` by `sha256`, for [`measured`].
pub fn hardware(
    from: &Path,
    to: &Path,
    sha256: &dyn Fn(&[u8]) -> String,
) -> std::io::Result<Vec<(String, String)>> {
    let mut shas = Vec::new();
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (path, dest) = (entry.path(), to.join(entry.file_name()));
        if path.is_dir() {
            shas.extend(hardware(&path, &dest, sha256)?);
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let masked = match std::str::from_utf8(&bytes) {
            Ok(text) if name.ends_with(".klog") => klog(text),
            Ok(text) if name.ends_with(".json") => record(text),
            _ => {
                std::fs::write(&dest, &bytes)?;
                continue;
            }
        };
        if name.ends_with(".klog") && masked.as_bytes() != bytes.as_slice() {
            shas.push((sha256(&bytes), sha256(masked.as_bytes())));
        }
        std::fs::write(&dest, masked)?;
    }
    Ok(shas)
}
