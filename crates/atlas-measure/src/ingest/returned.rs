// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Return layouts (decision-18): what an export hands out, a pointer into the image's own data,
//! laid out as an argument's layout is, from the accesses every function of the image makes to the
//! range it points into. Keyed `<library>:<nid>:ret`.

use super::*;

use atlas_format::handed_out::{handed_out, ret_key};

pub(super) const TASK_RET: &str = "ATL-59.20";
const M_HANDED_OUT: &str = "the run's last writer of rax before a return is an lea of an address \
    of the image's writable data (returns[], ABI-18; globals, ABI-152), and the candidate range \
    that holds the address (globals.candidates)";
const A_HANDED_OUT: &str = "the run followed one path: a return on another path may hand out \
    something else. The range is the globals scan's candidate, a proposal: what lies past the \
    accesses, or a neighbour the compiler placed beside it, is not told apart";
const M_RET_ACCESS: &str = "atlas-probe's globals scan: one access of a function of the image to \
    an address of the range at or past the returned pointer, by its offset from that pointer \
    (globals.addresses)";
const M_RET_EXTENT: &str = "write extent of the accesses above: the highest offset any function \
    of the image writes, plus the width of that write. An extent, not a sizeof";
const A_RET_EXTENT: &str = "the image's own code, read without running it: a write through a \
    pointer the code computes another way, or a caller's write through the returned pointer, is \
    not seen";
const M_RET_ACCESS_EXTENT: &str = "access extent of the accesses above: the highest offset any \
    function of the image reads or writes, plus the width of that access. An extent, not a sizeof";
const A_RET_ACCESS_EXTENT: &str = "as write_extent, reads included: a lower bound of the size";
const NE_RET_FIELDS: &str = "an offset absent from accesses is one no instruction of the image \
    addresses directly; a caller of the function, or code that reaches it through a pointer, may \
    still access it";
const NE_RET_ZERO: &str =
    "the globals scan reads instructions, not stored values: whether a write \
    stores zero is not seen, so every write's zero is null";
const NE_RET_READS: &str = "write_extent is how far the image's code writes: a field it only \
    reads does not extend it, and access_extent, which reads extend, is kept apart. A structure \
    larger than either is not excluded";
const HOLE_RET_NOTE: &str = "no instruction of the image addresses this range inside the written \
    extent. It may be padding, or a field only a caller or a pointer reaches, and nothing here \
    tells those apart";
const NE_RET_SIZE: &str = "no function of the image writes the range at or past the returned \
    pointer, so there is no write extent; access_extent is a lower bound of the size";

/// Every return layout of `doc`, a measured file whole but these, into its `structures`. A function
/// seen handing out more than one address gets none: no one layout is what it returns.
pub(super) fn return_layouts(doc: &mut Value) {
    let library = doc["library"].as_str().unwrap_or("").to_string();
    let mut by_nid: BTreeMap<String, Vec<atlas_format::handed_out::HandedOut>> = BTreeMap::new();
    for h in handed_out(doc) {
        by_nid.entry(h.nid.clone()).or_default().push(h);
    }
    let mut layouts = Vec::new();
    for (nid, list) in by_nid {
        if let [h] = list.as_slice() {
            layouts.push((ret_key(&library, &nid), record(doc, h)));
        }
    }
    if let Some(structures) = doc["structures"].as_object_mut() {
        for (key, layout) in layouts {
            structures.insert(key, layout);
        }
    }
}

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// The layout of what `h` hands out: every access of the image's functions to
/// `[h.address, h.range.1)`, by its offset from the returned pointer, a read-write as a read and a
/// write; an address taken touches no byte and is left out.
fn record(doc: &Value, h: &atlas_format::handed_out::HandedOut) -> Value {
    let (start, end) = h.range;
    let mut accesses: Vec<Value> = Vec::new();
    let mut below = 0usize;
    for entry in doc["globals"]["addresses"].as_array().into_iter().flatten() {
        let Some(address) = entry["address"]
            .as_str()
            .and_then(atlas_format::conventions::address)
        else {
            continue;
        };
        if !(start <= address && address < end) {
            continue;
        }
        for a in entry["accesses"].as_array().into_iter().flatten() {
            let kinds: &[&str] = match a["access"].as_str() {
                Some("read") => &["read"],
                Some("write") => &["write"],
                Some("read-write") => &["read", "write"],
                _ => &[],
            };
            if kinds.is_empty() {
                continue;
            }
            if address < h.address {
                below += 1;
                continue;
            }
            for kind in kinds {
                accesses.push(json!({
                    "offset": address - h.address, "width": a["width"], "access": kind,
                    "zero": null, "evidence": "static", "at": a["at"], "function": a["function"],
                    "method": M_RET_ACCESS, "task": TASK_RET,
                }));
            }
        }
    }
    accesses.sort_by(|a, b| {
        let key = |v: &Value| {
            (
                v["offset"].as_u64(),
                v["access"].as_str().map(str::to_string),
                v["width"].as_u64(),
                v["at"].as_str().map(str::to_string),
            )
        };
        key(a).cmp(&key(b))
    });
    let reach = |write_only: bool| {
        accesses
            .iter()
            .filter(|a| !write_only || a["access"] == "write")
            .filter_map(|a| a["offset"].as_u64()?.checked_add(a["width"].as_u64()?))
            .max()
    };
    let mut record = Map::new();
    record.insert("from".into(), json!({"function_nid": h.nid, "ret": true}));
    record.insert(
        "handed_out".into(),
        json!({
            "address": hex(h.address), "at": hex(h.at), "function": hex(h.function),
            "range": {"start": hex(start), "end": hex(end)},
            "method": M_HANDED_OUT, "assumes": A_HANDED_OUT, "task": TASK_RET,
        }),
    );
    let mut ne = Map::new();
    ne.insert("fields_complete".into(), json!(NE_RET_FIELDS));
    ne.insert("zero".into(), json!(NE_RET_ZERO));
    if below > 0 {
        ne.insert(
            "below".into(),
            json!(format!(
                "{below} access(es) of the range lie below the returned pointer, from {}: the \
                 pointer may point inside a larger object, or the range may join a neighbour; \
                 the layout begins at the pointer",
                hex(start)
            )),
        );
    }
    if let Some(bytes) = reach(false) {
        record.insert(
            "access_extent".into(),
            json!({"bytes": bytes, "method": M_RET_ACCESS_EXTENT, "assumes": A_RET_ACCESS_EXTENT,
                   "task": TASK_RET}),
        );
    }
    let mut holes = Vec::new();
    match reach(true) {
        Some(bytes) => {
            record.insert(
                "write_extent".into(),
                json!({"bytes": bytes, "method": M_RET_EXTENT, "assumes": A_RET_EXTENT,
                       "task": TASK_RET}),
            );
            let spans: Vec<(u64, u64)> = accesses
                .iter()
                .filter_map(|a| Some((a["offset"].as_u64()?, a["width"].as_u64()?)))
                .collect();
            holes = structures::holes(&spans, bytes)
                .into_iter()
                .map(|(offset, bytes)| json!({"offset": offset, "bytes": bytes, "note": HOLE_RET_NOTE}))
                .collect();
            ne.insert("reads".into(), json!(NE_RET_READS));
        }
        None => {
            ne.insert("write_extent".into(), json!(NE_RET_SIZE));
        }
    }
    record.insert("accesses".into(), Value::Array(accesses));
    record.insert("holes".into(), Value::Array(holes));
    record.insert("not_established".into(), Value::Object(ne));
    Value::Object(record)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A doc whose function `aaaaaaaaaaa` returns, at the lea of each of `returned`, an address
    /// of the range 0x1000..0x1010, which another function writes 4 bytes of at 0x1004.
    fn doc(returned: &[(&str, &str)]) -> Value {
        let mut addresses = vec![json!({"address": "0x1004", "accesses": [
            {"function": "0x300", "at": "0x310", "width": 4, "access": "write"},
        ]})];
        let mut returns = Vec::new();
        for (address, at) in returned {
            addresses.push(json!({"address": address, "accesses": [
                {"function": "0x200", "at": at, "width": 8, "access": "address"},
            ]}));
            returns.push(json!({"by": "instruction", "at": at}));
        }
        json!({
            "library": "lib",
            "functions": {"aaaaaaaaaaa": {"returns": returns}},
            "structures": {},
            "globals": {
                "addresses": addresses,
                "functions": {"0x200": ["lib:aaaaaaaaaaa"]},
                "candidates": {"ranges": [{"start": "0x1000", "end": "0x1010"}]},
            },
        })
    }

    /// One address handed out is a layout, from the other function's write by its offset from
    /// the pointer; the control: a function seen handing out two addresses has none.
    #[test]
    fn one_address_handed_out_is_a_layout_and_two_are_none() {
        let mut one = doc(&[("0x1000", "0x210")]);
        return_layouts(&mut one);
        let layout = &one["structures"]["lib:aaaaaaaaaaa:ret"];
        assert_eq!(layout["accesses"][0]["offset"], 4, "{layout:#}");
        assert_eq!(layout["write_extent"]["bytes"], 8, "{layout:#}");
        assert_eq!(layout["holes"][0]["bytes"], 4, "{layout:#}");
        let mut two = doc(&[("0x1000", "0x210"), ("0x1008", "0x220")]);
        return_layouts(&mut two);
        assert_eq!(json!({}), two["structures"]);
    }
}
