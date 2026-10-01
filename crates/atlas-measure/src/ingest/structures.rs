// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Layouts: one record per pointer argument the run accessed through, and the holes in it.

use super::*;

/// Every range in `[0, extent)` that no access reached. ⚠ A read counts as touching: a hole is
/// what nothing at all was seen at, which is narrower than the gaps between the writes.
pub fn holes(accesses: &[(u64, u64)], extent: u64) -> Vec<(u64, u64)> {
    let mut touched = vec![false; usize::try_from(extent).unwrap_or(0)];
    for &(offset, width) in accesses {
        for i in offset..offset.saturating_add(width).min(extent) {
            if let Some(t) = usize::try_from(i).ok().and_then(|i| touched.get_mut(i)) {
                *t = true;
            }
        }
    }
    let mut out = Vec::new();
    let mut start = None;
    for (i, &hit) in touched.iter().chain(std::iter::once(&true)).enumerate() {
        let i = i as u64;
        match (hit, start) {
            (false, None) => start = Some(i),
            (true, Some(s)) => {
                out.push((s, i - s));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// One record per pointer argument the run accessed through, keyed by where it was observed. ⚠ The
/// key is not a type name: a type name is a choice and lives in names/ (ps4-abi decision-1).
///
/// ⚠ A pointer argument accessed BELOW the pointer gets no record: the object does not begin at
/// the pointer (rfork_thread's stack argument, written at -8, is a stack top), and a record here
/// would invite a layout for it. What was seen is returned instead, for the function's
/// not_established, raw enough that ps4-abi ABI-17 can turn it into a record later.
pub(super) fn structure_records(nid: &str, library: &str, report: &Value) -> Vec<(String, Value)> {
    let mut by_arg: BTreeMap<u64, Vec<&Value>> = BTreeMap::new();
    for field in report["fields"].as_array().into_iter().flatten() {
        let arg = field["arg"].as_u64().unwrap_or(u64::MAX);
        by_arg.entry(arg).or_default().push(field);
    }
    let extents: BTreeMap<u64, u64> = report["written_extents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["arg"].as_u64()?, e["bytes"].as_u64()?)))
        .collect();
    let mut out = Vec::new();
    for (arg, fields) in by_arg {
        if fields
            .iter()
            .any(|f| f["offset"].as_i64().is_some_and(|o| o < 0))
        {
            out.push((
                format!("{library}:{nid}:arg{arg}"),
                below_pointer_record(nid, arg, &fields),
            ));
            continue;
        }
        let mut accesses: Vec<Value> = fields
            .iter()
            .map(|f| {
                json!({
                    "offset": f["offset"], "width": f["width"], "access": f["access"],
                    "zero": f["zero"], "evidence": f["evidence"], "at": f["at"],
                    "method": M_ACCESS, "task": TASK,
                })
            })
            .collect();
        accesses.sort_by(|a, b| {
            let key = |v: &Value| {
                (
                    v["offset"].as_u64(),
                    v["access"].as_str().map(str::to_string),
                    v["width"].as_u64(),
                    // As a string, the way the Python this reproduces compared it.
                    v["at"].as_str().map(str::to_string),
                )
            };
            key(a).cmp(&key(b))
        });
        let mut record = Map::new();
        record.insert("from".into(), json!({"function_nid": nid, "arg": arg}));
        let mut ne = Map::new();
        ne.insert("fields_complete".into(), json!(NE_FIELDS));
        let mut found_holes = Vec::new();
        // ps4-abi ABI-151: how far any access reached, reads included, apart from how far the call wrote.
        if let Some(reach) = accesses
            .iter()
            .filter_map(|a| a["offset"].as_u64()?.checked_add(a["width"].as_u64()?))
            .max()
        {
            record.insert(
                "access_extent".into(),
                json!({"bytes": reach, "method": M_ACCESS_EXTENT, "assumes": A_ACCESS_EXTENT,
                       "task": TASK_ACCESS_EXTENT}),
            );
        }
        if let Some(&extent) = extents.get(&arg) {
            record.insert(
                "write_extent".into(),
                json!({"bytes": extent, "method": M_EXTENT, "assumes": A_EXTENT, "task": TASK}),
            );
            let spans: Vec<(u64, u64)> = accesses
                .iter()
                .filter_map(|a| Some((a["offset"].as_u64()?, a["width"].as_u64()?)))
                .collect();
            found_holes = holes(&spans, extent)
                .into_iter()
                .map(|(offset, bytes)| json!({"offset": offset, "bytes": bytes, "note": HOLE_NOTE}))
                .collect();
            ne.insert("reads".into(), json!(NE_READS));
        } else {
            ne.insert("write_extent".into(), json!(NE_SIZE));
        }
        record.insert("accesses".into(), Value::Array(accesses));
        record.insert("holes".into(), Value::Array(found_holes));
        record.insert("not_established".into(), Value::Object(ne));
        out.push((format!("{library}:{nid}:arg{arg}"), Value::Object(record)));
    }
    out
}

pub(super) const NE_BELOW: &str =
    "the argument was accessed below the pointer, so what it points to does not \
    begin at the pointer: a stack top, an interior pointer, or something else nothing here tells \
    apart. There is no size and no layout, and names/ may not declare a structure over it";

/// ps4-abi ABI-17: an argument accessed at a negative offset, as a record of its own kind. The accesses keep
/// their signed offsets, and there is no size and no hole: an extent from zero would be false.
pub(super) fn below_pointer_record(nid: &str, arg: u64, fields: &[&Value]) -> Value {
    let mut accesses: Vec<Value> = fields
        .iter()
        .map(|f| {
            json!({
                "offset": f["offset"], "width": f["width"], "access": f["access"],
                "zero": f["zero"], "evidence": f["evidence"], "at": f["at"],
                "method": M_ACCESS, "task": TASK,
            })
        })
        .collect();
    accesses.sort_by_key(|a| {
        (
            a["offset"].as_i64(),
            a["access"].as_str().map(str::to_string),
            a["width"].as_u64(),
            a["at"].as_str().map(str::to_string),
        )
    });
    json!({
        "from": {"function_nid": nid, "arg": arg},
        "kind": "below_pointer",
        "accesses": accesses,
        "holes": [],
        "not_established": {"size": NE_BELOW, "fields_complete": NE_FIELDS},
    })
}
