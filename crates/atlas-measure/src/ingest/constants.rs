// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The constants callers pass, and those the function's own code passes (ps4-abi ABI-160).

use super::*;

pub(super) const TASK_CONSTANTS: &str = "ABI-160";
pub(super) const M_CONSTANTS: &str = "the caller run to each call site, as for callers[] and flows: at the \
call, an integer argument register the caller's own code loaded with a constant (a mov of an \
immediate, or a zeroing xor or sub of the register with itself, at 32 or 64 bits, or a mov from a \
register holding one) and nothing wrote since. The value is the register's at the call; bits is the \
width the load wrote, and a 32-bit load zero-extends";
pub(super) const A_CONSTANTS: &str =
    "the run followed one path, so a constant another path passes is not \
seen. A value computed, read from memory, passed on or narrower than 32 bits is no constant here \
and is not recorded: an argument with no value listed is silence, not a claim that it varies. What \
the value means is not measured";

/// One constant one call site passed at one position of one function (ps4-abi ABI-160).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ConstantSite {
    pub nid: String,
    pub position: u8,
    pub value: u64,
    /// The site's id, `<image>:fn_<function>:<address>`, as callers[] names it.
    pub id: String,
    pub image_sha256: String,
    /// The call is this image's own, to another of its exports, found by the caller's own run; not
    /// one of callers[].
    pub internal: bool,
    pub bits: u8,
    pub load: u64,
}

pub(super) fn hex_field(v: &Value) -> Option<u64> {
    v.as_str().and_then(address)
}

/// The constants `report`'s run passed to another export of this image (ps4-abi ABI-160): every call whose
/// target is an export, each NID at that address, each position holding a constant.
pub(super) fn internal_constants(
    report: &Value,
    callees: &Callees,
    image: &str,
    image_sha256: &str,
    function: u64,
) -> Vec<ConstantSite> {
    let mut out = Vec::new();
    for c in report["calls"].as_array().into_iter().flatten() {
        let (Some(target), Some(at)) = (hex_field(&c["target"]), hex_field(&c["at"])) else {
            continue;
        };
        let Some(nids) = callees.exports.get(&target) else {
            continue;
        };
        for (p, pos) in c["positions"].as_array().into_iter().flatten().enumerate() {
            let k = &pos["constant"];
            let (Some(value), Some(bits), Some(load)) = (
                hex_field(&k["value"]),
                k["bits"].as_u64(),
                hex_field(&k["at"]),
            ) else {
                continue;
            };
            for nid in nids {
                out.push(ConstantSite {
                    nid: nid.clone(),
                    position: p as u8,
                    value,
                    id: format!("{image}:fn_{function:x}:{at:#x}"),
                    image_sha256: image_sha256.to_string(),
                    internal: true,
                    bits: bits as u8,
                    load,
                });
            }
        }
    }
    out
}

/// The constants the caller corpus's reached sites passed (ps4-abi ABI-160).
pub(crate) fn swept_constants(sites: &[crate::ceilings::Site]) -> Vec<ConstantSite> {
    sites
        .iter()
        .filter(|s| s.reached())
        .flat_map(|s| {
            s.constants.iter().map(|c| ConstantSite {
                nid: s.nid.clone(),
                position: c.position,
                value: c.value,
                id: s.id(),
                image_sha256: s.image_sha256.clone(),
                internal: false,
                bits: c.bits,
                load: c.load,
            })
        })
        .collect()
}

/// Per function and argument, the distinct constants passed, each with the sites that passed it
/// (ps4-abi ABI-160). A function no site passed a constant gets no record.
pub(crate) fn apply_call_constants(
    functions: &mut Map<String, Value>,
    mut sites: Vec<ConstantSite>,
) {
    sites.sort();
    sites.dedup();
    type ByValue<'s> = BTreeMap<u64, Vec<&'s ConstantSite>>;
    let mut by: BTreeMap<&str, BTreeMap<u8, ByValue>> = BTreeMap::new();
    for s in &sites {
        by.entry(s.nid.as_str())
            .or_default()
            .entry(s.position)
            .or_default()
            .entry(s.value)
            .or_default()
            .push(s);
    }
    for (nid, positions) in by {
        let Some(record) = functions.get_mut(nid) else {
            continue;
        };
        let arguments: Vec<Value> = positions
            .iter()
            .map(|(position, values)| {
                json!({
                    "position": position,
                    "values": values.iter().map(|(value, at)| json!({
                        "value": format!("{value:#x}"),
                        "sites": at.iter().map(|s| json!({
                            "id": s.id, "image_sha256": s.image_sha256, "internal": s.internal,
                            "bits": s.bits, "load": format!("{:#x}", s.load),
                        })).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        record["call_constants"] = json!({
            "arguments": arguments,
            "method": M_CONSTANTS,
            "assumes": A_CONSTANTS,
            "task": TASK_CONSTANTS,
        });
    }
}
