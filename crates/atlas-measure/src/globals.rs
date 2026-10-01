// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An image's global state (ps4-abi ABI-152, decision-38): every address of its writable data that its code
//! accesses, with the functions that access it, each access's width and direction, and the
//! candidate ranges nearby addresses the same functions access form. probe-core reads the
//! instruction stream (`atlas_probe::globals`); this names the functions by the image's own tables.
//!
//! Not part of the ABI and never in a header: the evidence a person needs to name a module's state
//! (ps4-abi decision-38's annotations). ⚠ A candidate is a proposal, never a structure.

use std::collections::{BTreeMap, BTreeSet};

use atlas_probe::globals::{self, DataAccess, Via};
use atlas_probe::Module;
use serde_json::{json, Value};

use atlas_image::sce::SceImage;

pub const TASK: &str = "ABI-152";
const METHOD: &str = "atlas-probe's globals scan: each function's bytes, from .eh_frame_hdr's \
    table (the exports' addresses and sizes where it has none), decoded linearly, and every memory \
    operand whose address is RIP-relative, or based on a register the function just loaded from a \
    slot the image's relocations fill with an address of its own data, or set by an lea of one, \
    that lands in a writable segment; lea is an address taken. Nothing is run";
const ASSUMES: &str = "the listing is the code: a register loaded on one path and used on another \
    is not followed, and an address computed any other way (an index, a pointer read from memory, \
    a callee's) is not seen, so an address absent here may still be accessed. A range's function is \
    where its bytes lie, not who called it";
const M_CANDIDATES: &str = "accessed spans sorted by address, joined where the gap between two is \
    at most GAP bytes and a function accesses both (probe_core::globals::candidates); a lone \
    address is none";
const A_CANDIDATES: &str = "⚠ a proposal for a person, never a structure: two globals the \
    compiler placed side by side that one function uses both look exactly like this, and one \
    structure's fields no function shares look like two";

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// The `globals` record of the image `elf` (parsed as `module` and `image`), or `None` where its
/// code reaches no writable data.
pub fn record(elf: &[u8], module: &Module, image: &SceImage) -> Option<Value> {
    let mut ranges = atlas_image::callsites::Image::parse(elf)
        .map(|i| i.functions())
        .unwrap_or_default();
    let from_table = !ranges.is_empty();
    if !from_table {
        let exported: BTreeSet<(u64, u64)> = image
            .exports
            .iter()
            .filter(|e| e.is_function && e.size > 0)
            .map(|e| (e.address, e.address + e.size))
            .collect();
        ranges = exported.into_iter().collect();
    }
    let scan = globals::scan(module, &ranges);
    if scan.accesses.is_empty() {
        return None;
    }
    let mut by_address: BTreeMap<u64, Vec<Value>> = BTreeMap::new();
    let mut functions: BTreeSet<u64> = BTreeSet::new();
    for a in &scan.accesses {
        functions.insert(a.function);
        let mut entry = json!({
            "function": hex(a.function),
            "at": hex(a.at),
            "width": a.width,
            "access": a.access.name(),
        });
        match a.via {
            Via::RipRelative => entry["via"] = json!("rip"),
            Via::Relocated { slot } => {
                entry["via"] = json!("relocated");
                entry["slot"] = json!(hex(slot));
            }
            Via::Lea { at } => {
                entry["via"] = json!("lea");
                entry["lea"] = json!(hex(at));
            }
        }
        by_address.entry(a.target).or_default().push(entry);
    }
    // Each function by the exports at its address, of every library the image exports.
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in image.exports.iter().filter(|e| e.is_function) {
        if functions.contains(&e.address) {
            names
                .entry(hex(e.address))
                .or_default()
                .push(format!("{}:{}", e.library, e.nid));
        }
    }
    for list in names.values_mut() {
        list.sort();
        list.dedup();
    }
    let candidates: Vec<Value> = globals::candidates(&scan.accesses)
        .into_iter()
        .map(|c| {
            json!({
                "start": hex(c.start),
                "end": hex(c.end),
                "addresses": c.addresses,
                "functions": c.functions.iter().map(|f| hex(*f)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let reads = |k: DataAccess| scan.accesses.iter().filter(|a| a.access == k).count();
    let mut out = json!({
        "addresses": by_address.into_iter().map(|(address, accesses)| json!({
            "address": hex(address), "accesses": accesses,
        })).collect::<Vec<_>>(),
        "functions": names,
        "counts": {
            "functions_scanned": ranges.len(),
            "read": reads(DataAccess::Read),
            "write": reads(DataAccess::Write),
            "read-write": reads(DataAccess::ReadWrite),
            "address": reads(DataAccess::Address),
        },
        "ranges_from": if from_table { ".eh_frame_hdr" } else { "exports" },
        "candidates": {
            "ranges": candidates,
            "gap": globals::GAP,
            "method": M_CANDIDATES,
            "assumes": A_CANDIDATES,
        },
        "method": METHOD,
        "assumes": ASSUMES,
        "task": TASK,
    });
    if !scan.undecoded.is_empty() {
        out["not_established"] = json!({
            "undecoded": scan.undecoded.iter().map(|(f, at)| format!("{} at {}", hex(*f), hex(*at))).collect::<Vec<_>>(),
        });
    }
    Some(out)
}
