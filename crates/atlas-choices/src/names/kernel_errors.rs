// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! orbatlas decision-17: the errors of a function inherited from FreeBSD, measured as an
//! errno-wrapper (ps4-abi ABI-43), are FreeBSD's error numbers, returned as `0x80020000 | errno`.
//! Each the entry lists, or carries from FreeBSD's ERRORS entry by entry, is held to the pinned
//! `sys/sys/errno.h`; an ERRORS carried entry by entry is an errno-wrapper's alone.

use super::*;

/// Every refusal of decision-17 in `names`, measured as `measured`, with `headers` to read errno.h:
/// an ERRORS carried entry by entry on a function that is not a measured errno-wrapper
/// (`carry-errors-not-errno-wrapper`), and an errno-wrapper's error that errno.h does not define,
/// listed or carried (`unknown-errno`). errno.h unread where an error needs it is
/// `errno-not-read`.
pub(super) fn check_kernel_errors(
    f: &mut Faults,
    names: &Map<String, Value>,
    measured: &Value,
    headers: &dyn HeaderMembers,
) {
    let mut errnos = None;
    for entry in check::items(names, "functions")
        .iter()
        .filter_map(Value::as_object)
    {
        let Some(function) = entry.get("function").and_then(Value::as_str) else {
            continue;
        };
        let at = format!("functions.{function}");
        let wrapper = measured["functions"]
            .get(nid(function))
            .is_some_and(atlas_external::errno::is_wrapper);
        // (where, the error as written: a name or a value)
        let mut held: Vec<(String, String)> = Vec::new();
        for (i, c) in check::items(entry, "carry").iter().enumerate() {
            let Some(keys) = c.get("errors").and_then(Value::as_array) else {
                continue;
            };
            let here = format!("{at}.carry[{i}]");
            if !wrapper {
                f.add(
                    &here,
                    "carry-errors-not-errno-wrapper",
                    format!(
                        "ERRORS carried entry by entry, as the values {function} returns, is an \
                         errno-wrapper's, and the measurement shows none: {function} does not \
                         return 0x80020000 | errno (decision-17)"
                    ),
                );
                continue;
            }
            held.extend(keys.iter().filter_map(Value::as_str).map(|k| {
                (
                    here.clone(),
                    atlas_external::freebsd_carry::key_error(k).to_string(),
                )
            }));
        }
        if wrapper {
            for (i, e) in check::items(entry, "errors").iter().enumerate() {
                if let Some(code) = e.get("code").and_then(Value::as_str) {
                    held.push((format!("{at}.errors[{i}]"), code.to_string()));
                }
            }
        }
        if held.is_empty() {
            continue;
        }
        let read = errnos.get_or_insert_with(|| headers.errnos());
        let known = match read {
            Ok(k) => k,
            Err(why) => {
                f.add(
                    &at,
                    "errno-not-read",
                    format!("{function}'s errors are FreeBSD's error numbers, and {why}"),
                );
                continue;
            }
        };
        for (here, code) in held {
            let defined = match code.strip_prefix("0x") {
                Some(hex) => u32::from_str_radix(hex, 16)
                    .ok()
                    .and_then(|v| known.by_value(v))
                    .is_some(),
                None => known.get(&code).is_some(),
            };
            if !defined {
                f.add(
                    here,
                    "unknown-errno",
                    format!(
                        "{code} is no error FreeBSD's sys/sys/errno.h defines: {function} returns \
                         0x80020000 | errno, so each of its errors is one of FreeBSD's error \
                         numbers (decision-17)"
                    ),
                );
            }
        }
    }
}
