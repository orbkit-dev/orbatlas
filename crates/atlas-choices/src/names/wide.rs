// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! No `wchar_t` in Sony's API (ATL-43): its width is the toolchain's, not Sony's. Sony's own target,
//! `x86_64-scei-ps4`, has a 2-byte unsigned `wchar_t`; the FreeBSD target the headers are compiled
//! for has a 4-byte one. A header that spells it is wrong for one of them whichever is used, so
//! names/ never spells it, in any position: a return, a parameter, a field, an object, a binding.

use super::*;

/// The code of the refusal.
pub const WIDE_CHAR_CODE: &str = "wide-char-type";

/// What the refusal tells the person to write instead.
pub const WIDE_CHAR_HINT: &str = "Sony's 16-bit wide character is char16_t (wchar_t is 4 bytes on \
                                  the FreeBSD target, 2 on Sony's x86_64-scei-ps4)";

/// Every name the pinned FreeBSD trees give a type whose typedef chain reaches `wchar_t`: the type
/// itself, the names under it (`___wchar_t`, the machine's; `__wchar_t`, the spelling other
/// systems' headers use), and the types the trees build on it: `<stdatomic.h>`'s atomic type and
/// `<iconv.h>`'s hooks, whose parameters are wide characters. A test holds the list to every
/// `typedef` of the pinned trees that names one of these.
pub const WIDE_CHAR_NAMES: &[&str] = &[
    "wchar_t",
    "__wchar_t",
    "___wchar_t",
    "atomic_wchar_t",
    "iconv_wide_char_hook",
    "iconv_wchar_mb_to_wc_fallback",
    "iconv_wchar_wc_to_mb_fallback",
];

/// Whether `spelling` spells `wchar_t` anywhere in it: as the type, qualified, through a pointer,
/// as an array's element, in a function pointer's parameters, or as a typedef whose chain reaches
/// it ([`WIDE_CHAR_NAMES`]). A word is compared whole: `wchar_type` is not `wchar_t`.
pub fn spells_wchar_t(spelling: &str) -> bool {
    spelling
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|word| WIDE_CHAR_NAMES.contains(&word))
}

/// Every type of `names` that spells `wchar_t`, refused: a function's return and each parameter's
/// type, a structure's fields, an object's type and a binding's type.
pub(super) fn check_wide_chars(f: &mut Faults, names: &Map<String, Value>) {
    let mut refuse = |at: String, spelling: &Value| {
        if let Some(s) = spelling.as_str().filter(|s| spells_wchar_t(s)) {
            f.add(
                at,
                WIDE_CHAR_CODE,
                format!("{s:?} spells wchar_t. {WIDE_CHAR_HINT}"),
            );
        }
    };
    let named = |section: &str, key: &str, i: usize, entry: &Value| match entry
        .get(key)
        .and_then(Value::as_str)
    {
        Some(name) => format!("{section}.{name}"),
        None => format!("{section}[{i}]"),
    };
    for (i, entry) in items(names, "functions").iter().enumerate() {
        let at = named("functions", "function", i, entry);
        if let Some(r) = entry.get("returns") {
            refuse(format!("{at}.returns"), r);
        }
        for (p, param) in items_of(entry, "params").iter().enumerate() {
            if let Some(t) = param.get("type") {
                refuse(format!("{at}.params[{p}].type"), t);
            }
        }
    }
    for (i, entry) in items(names, "structures").iter().enumerate() {
        let at = named("structures", "structure", i, entry);
        for (n, field) in items_of(entry, "fields").iter().enumerate() {
            if let Some(t) = field.get("type") {
                refuse(format!("{at}.fields[{n}].type"), t);
            }
        }
    }
    for section in ["objects", "bindings"] {
        for (i, entry) in items(names, section).iter().enumerate() {
            if let Some(t) = entry.get("type") {
                refuse(format!("{section}[{i}].type"), t);
            }
        }
    }
}

fn items_of<'v>(entry: &'v Value, key: &str) -> &'v [Value] {
    entry
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}
