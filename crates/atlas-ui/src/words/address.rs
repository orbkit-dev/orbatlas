// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The words of a function opened by its address from the palette (ATL-103): `fn_27d0` or
//! `0x27d0` typed, the function of the library's image it lies in, read as a call followed is.

/// The heading over the row.
pub const HEADING: &str = "At this address";

/// The row's title: `Open fn_27d0 in libSceSysmodule`.
pub fn open(name: &str, library: &str) -> String {
    format!("Open {name} in {library}")
}

/// Under it, where the address is the function's start: `PS4 · starts at 0x27d0, ends at
/// 0x2850 · your step stays`.
pub fn starts(platform: &str, start: u64, end: u64) -> String {
    format!("{platform} · starts at {start:#x}, ends at {end:#x} · your step stays")
}

/// Under it, where the address lies inside the function: `PS4 · 0x27d4 is inside it; it starts
/// at 0x27d0 · your step stays`.
pub fn inside(platform: &str, address: u64, start: u64) -> String {
    format!("{platform} · {address:#x} is inside it; it starts at {start:#x} · your step stays")
}

/// The row of an address in no function: `No function at 0x100000 in libSceTiny`, why under it.
pub fn none(address: u64, library: &str) -> String {
    format!("No function at {address:#x} in {library}")
}

/// The row while the image is read.
pub fn looking(address: u64, library: &str) -> String {
    format!("Looking for {address:#x} in {library}…")
}

/// The address `typed` names, `fn_27d0` or `0x27d0` (either case, at most 16 hex digits); `None`
/// for anything else.
pub fn typed(typed: &str) -> Option<u64> {
    let t = typed.trim();
    let hex = t
        .strip_prefix("fn_")
        .or_else(|| t.strip_prefix("0x"))
        .or_else(|| t.strip_prefix("0X"))?;
    if hex.is_empty() || hex.len() > 16 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::typed;

    #[test]
    fn an_address_is_read_from_fn_or_0x_and_nothing_else() {
        assert_eq!(typed("fn_27d0"), Some(0x27d0));
        assert_eq!(typed(" 0x27D0 "), Some(0x27d0));
        assert_eq!(typed("0X27d0"), Some(0x27d0));
        // The control: a bare number, a name, a prefix alone, a letter that is no hex digit.
        for t in [
            "27d0",
            "fnBumps",
            "0x",
            "fn_",
            "0x27g0",
            "fn_0x27d0",
            "0x12345678901234567",
        ] {
            assert_eq!(typed(t), None, "{t}");
        }
    }
}
