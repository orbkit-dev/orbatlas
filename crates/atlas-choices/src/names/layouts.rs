// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A structure bound to several layouts (ps4-abi decision-22): its keys, its size and the extents that
//! may give it.

use super::*;

/// The measured keys a structure entry is bound to: `measured` is one key or a list of them. Empty
/// when it is neither, which [`check`] refuses.
pub fn bound_keys(entry: &Value) -> Vec<&str> {
    keys_of(entry.get("measured"))
}

pub(super) fn keys_of(measured: Option<&Value>) -> Vec<&str> {
    match measured {
        Some(Value::String(key)) => vec![key.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The write extent of a layout when it may give a structure's size (ps4-abi ABI-151): a console's exact
/// one (ps4-abi decision-9), or the image's where the function wrote as far as any access reached. A read
/// past the writes leaves the write extent an output's reach, not the object's, and the access
/// extent only a lower bound, which is never the size.
pub fn sizing_extent(record: &impl StructureRecord) -> Option<u64> {
    let record = record.structure();
    let write = record.write_extent.as_ref()?;
    let (write, console) = (write.bytes, write.console.is_some());
    match access_extent(record.as_ref()) {
        Some(reach) if reach > write && !console => None,
        _ => Some(write),
    }
}

/// How far any access through a layout reached, reads included (ps4-abi ABI-151): a lower bound of the size.
pub fn access_extent(record: &impl StructureRecord) -> Option<u64> {
    record.structure().access_extent.as_ref().map(|e| e.bytes)
}

/// The size of a structure bound to `records` (ps4-abi decision-22), with the key that gives it, or `None`
/// when no bound layout has an extent that may give it ([`sizing_extent`]). An extent measured from
/// writes is a lower bound, so the size is the largest; a console's exact size (ps4-abi decision-9), where
/// one is measured, is the size. Every other write extent must fit inside it: each that does not is
/// returned as a contradiction.
pub fn bound_size(records: &[(&str, &Structure)]) -> Result<Option<(u64, String)>, Vec<String>> {
    let console = |r: &Structure| r.write_extent.as_ref().is_some_and(|e| e.console.is_some());
    let extents: Vec<(&str, u64, bool)> = records
        .iter()
        .filter_map(|(key, r)| {
            let bytes = sizing_extent(*r)?;
            Some((*key, bytes, console(r)))
        })
        .collect();
    let consoles: Vec<&(&str, u64, bool)> = extents.iter().filter(|e| e.2).collect();
    let chosen =
        match consoles.first() {
            Some(first) => {
                let wrong: Vec<String> = consoles
                    .iter()
                    .filter(|c| c.1 != first.1)
                    .map(|c| {
                        format!(
                            "a console measured {} exactly {} bytes and {} exactly {} bytes",
                            first.0, first.1, c.0, c.1
                        )
                    })
                    .collect();
                if !wrong.is_empty() {
                    return Err(wrong);
                }
                Some(**first)
            }
            // The first of the largest, in the order the entry binds them.
            None => extents
                .iter()
                .copied()
                .fold(None, |best: Option<(&str, u64, bool)>, e| match best {
                    Some(b) if b.1 >= e.1 => Some(b),
                    _ => Some(e),
                }),
        };
    let Some((key, size, console)) = chosen else {
        return Ok(None);
    };
    // Every write extent, one that may not give the size included. An access past the size is the
    // names check's own refusal, access by access (`access-past-the-size`).
    let past: Vec<String> = records
        .iter()
        .filter_map(|(k, r)| Some((*k, r.write_extent.as_ref()?.bytes)))
        .filter(|e| e.1 > size)
        .map(|e| {
            format!(
                "the extent measured at {} is {} bytes, past the {size} bytes {} gives{}",
                e.0,
                e.1,
                key,
                if console { " exactly on a console" } else { "" }
            )
        })
        .collect();
    if past.is_empty() {
        Ok(Some((size, key.to_string())))
    } else {
        Err(past)
    }
}

/// The size of the structure `entry` declares over `measured`, by [`bound_size`]'s rule, when every
/// key it binds is measured and the extents agree. Where the reading of the code reaches past the
/// runs, the one its fields were laid out by ([`crate::reach::settle`]), their types sized by
/// `sizes`.
pub fn structure_size(entry: &Value, measured: &Value, sizes: &impl TypeSizes) -> Option<u64> {
    let records = crate::reach::bound(entry, measured, sizes)?;
    let records: Vec<(&str, &Structure)> = records.iter().map(|(k, r)| (*k, r)).collect();
    bound_size(&records).ok()?.map(|(size, _)| size)
}
