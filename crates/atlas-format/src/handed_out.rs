// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Module state a function hands out (decision-18, ps4-abi ABI-136.9): an export whose return value
//! is a pointer into the image's own data. The one reading of it, over a measured file's `globals`
//! and its functions' `returns`: atlas-measure builds a measured return layout,
//! `<library>:<nid>:ret`, from it, and atlas-app says which range of module state is API by it.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::conventions::address;

/// One export that hands out a pointer into module state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandedOut {
    /// The export's NID, of the measured library.
    pub nid: String,
    /// Where the function starts, as the globals scan keys it.
    pub function: u64,
    /// The `lea` that last wrote rax before a return the run took.
    pub at: u64,
    /// The address it took: what the returned pointer holds.
    pub address: u64,
    /// The candidate range of module state (ps4-abi ABI-152) that holds `address`, `[start, end)`.
    pub range: (u64, u64),
}

/// The key of the layout measured of what `nid` of `library` returns (decision-18).
pub fn ret_key(library: &str, nid: &str) -> String {
    format!("{library}:{nid}:ret")
}

/// Whether `key` is a measured return layout's, `<library>:<nid>:ret`.
pub fn is_ret_key(key: &str) -> bool {
    let parts: Vec<&str> = key.split(':').collect();
    parts.len() == 3 && !parts[0].is_empty() && !parts[1].is_empty() && parts[2] == "ret"
}

/// Every export of `measured` (one `measured/<lib>.json`) that hands out a pointer into module
/// state: an address of the image's writable data is taken (`lea`) at an instruction that is the
/// last writer of rax before a return of one of the functions at that start, and a candidate range
/// holds the address. In NID order, then by address: a function that hands out more than one
/// address is listed with each.
pub fn handed_out(measured: &Value) -> Vec<HandedOut> {
    let globals = &measured["globals"];
    // Each instruction a return's value comes from, with the export it returns from.
    let mut returned: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
    for (nid, record) in measured["functions"].as_object().into_iter().flatten() {
        for r in record["returns"].as_array().into_iter().flatten() {
            if r["by"].as_str() != Some("instruction") {
                continue;
            }
            if let Some(at) = r["at"].as_str().and_then(address) {
                returned.entry(at).or_default().push(nid);
            }
        }
    }
    let ranges: Vec<(u64, u64)> = globals["candidates"]["ranges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Some((address(r["start"].as_str()?)?, address(r["end"].as_str()?)?)))
        .collect();
    let mut found: BTreeMap<&str, Vec<HandedOut>> = BTreeMap::new();
    for entry in globals["addresses"].as_array().into_iter().flatten() {
        let Some(target) = entry["address"].as_str().and_then(address) else {
            continue;
        };
        for access in entry["accesses"].as_array().into_iter().flatten() {
            if access["access"].as_str() != Some("address") {
                continue;
            }
            let (Some(function), Some(at)) = (
                access["function"].as_str().and_then(address),
                access["at"].as_str().and_then(address),
            ) else {
                continue;
            };
            let Some(nids) = returned.get(&at) else {
                continue;
            };
            // The exports at the function's start, as the scan names them: one of them returns it.
            let at_start: Vec<&str> = globals["functions"][format!("{function:#x}")]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| e.as_str()?.split_once(':').map(|(_, n)| n))
                .collect();
            let Some(range) = ranges
                .iter()
                .copied()
                .find(|(s, e)| *s <= target && target < *e)
            else {
                continue;
            };
            for nid in nids.iter().filter(|n| at_start.contains(n)) {
                let list = found.entry(nid).or_default();
                if !list.iter().any(|h| h.address == target) {
                    list.push(HandedOut {
                        nid: nid.to_string(),
                        function,
                        at,
                        address: target,
                        range,
                    });
                }
            }
        }
    }
    found.into_values().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn measured(returns_at: &str) -> Value {
        json!({
            "library": "lib",
            "functions": {"aaaaaaaaaaa": {"returns": [{"by": "instruction", "at": returns_at}]}},
            "globals": {
                "addresses": [{"address": "0x1004", "accesses": [
                    {"function": "0x200", "at": "0x210", "width": 8, "access": "address"},
                ]}],
                "functions": {"0x200": ["lib:aaaaaaaaaaa"]},
                "candidates": {"ranges": [{"start": "0x1000", "end": "0x1010"}]},
            },
        })
    }

    /// The lea that writes the return value hands the range out; the control: a return written
    /// by another instruction hands nothing out.
    #[test]
    fn a_returned_lea_hands_out_its_range() {
        let found = handed_out(&measured("0x210"));
        assert_eq!(
            vec![HandedOut {
                nid: "aaaaaaaaaaa".into(),
                function: 0x200,
                at: 0x210,
                address: 0x1004,
                range: (0x1000, 0x1010),
            }],
            found
        );
        assert!(handed_out(&measured("0x214")).is_empty());
    }

    /// Only `<library>:<nid>:ret` is a return layout's key; the control: an argument's is not.
    #[test]
    fn a_ret_key_is_told_from_an_arguments() {
        assert_eq!("lib:aaaaaaaaaaa:ret", ret_key("lib", "aaaaaaaaaaa"));
        assert!(is_ret_key("lib:aaaaaaaaaaa:ret"));
        assert!(!is_ret_key("lib:aaaaaaaaaaa:arg0"));
        assert!(!is_ret_key("lib::ret"));
    }
}
