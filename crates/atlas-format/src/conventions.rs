// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The conventions measured/ is written in, which atlas-measure writes by and atlas-choices reads by
//! (decision-8, moved from atlas-shared in ATL-7.7): the reference firmware and the default platform, what a firmware
//! is, the one rule for a difference, the raw value's spelling, the floor that rests on the
//! function's own code, and how strong a caller corpus is.

use crate::measured::Floor;

/// The firmware everything in `measured/` itself describes, as `measured/` and the module cache
/// name it. Another row's facts go to `measured/firmware/<fw>/`.
pub const REFERENCE: &str = "11.00";

/// What an absent `platform` means, wherever the key is optional.
pub const DEFAULT_PLATFORM: &str = "ps4";

/// Whether `s` is a firmware as `measured/` and the module cache name one: `<major>.<two digits>`,
/// e.g. `11.00` or `9.00`.
pub fn is_firmware(s: &str) -> bool {
    s.split_once('.').is_some_and(|(major, minor)| {
        !major.is_empty()
            && major.len() <= 2
            && major.bytes().all(|b| b.is_ascii_digit())
            && minor.len() == 2
            && minor.bytes().all(|b| b.is_ascii_digit())
    })
}

/// The one rule for a difference between two versions of a fact (owner, 2026-09-27): both sides
/// measured a value and the values differ. A fact one side did not measure (`None`: absent, or
/// written as null) is missing coverage, not a behaviour difference, and never counts as one. A
/// reader that holds a fact as JSON passes it through [`crate::measured::fact`].
pub fn measured_differ<T: PartialEq + ?Sized>(a: Option<&T>, b: Option<&T>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a != b)
}

/// An address or a value as the files write it, `0x` and hex digits, read; `None` for anything
/// else. The one reader of it.
pub fn address(s: &str) -> Option<u64> {
    let hex = s.strip_prefix("0x")?;
    if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(hex, 16).ok()
}

/// The raw value as the files write it: `0x` and eight hex digits.
pub fn hex32(v: u32) -> String {
    format!("{v:#010x}")
}

/// The floor that rests on nothing but the function's own code and syscall numbers an export
/// corroborates (ps4-abi ABI-89, decision-28): the floor itself where FreeBSD's table raised none of it.
pub fn corroborated_floor(floor: &Floor) -> u64 {
    let Some(table) = &floor.kernel_table else {
        return floor.value;
    };
    let own = table.own_floor.flatten().unwrap_or(0);
    let corroborated = table
        .syscalls
        .iter()
        .filter(|s| matches!(s.corroborated_by, Some(Some(_))))
        .flat_map(|s| s.arguments.iter().map(|a| a + 1))
        .max()
        .unwrap_or(0);
    own.max(corroborated).min(floor.value)
}

/// Whether a corpus is a retail title's, `cusa-<titleid>` (ps4-abi decision-13).
pub fn is_retail(id: &str) -> bool {
    id.starts_with("cusa-")
}

/// How strong a corpus's evidence is, for choosing between files that both have a fact: Sony's
/// applications before retail titles (ps4-abi decision-10). Lower is stronger.
pub fn rank(id: &str) -> (u8, String) {
    (u8::from(is_retail(id)), id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn floor(v: Value) -> Floor {
        crate::measured::read(&v).expect("a floor")
    }

    #[test]
    fn a_firmware_is_major_dot_two_digits() {
        assert!(is_firmware("11.00") && is_firmware("9.00"));
        // The controls: one digit after the dot, none before, a letter.
        assert!(!is_firmware("9.0") && !is_firmware(".00") && !is_firmware("9.0a"));
    }

    #[test]
    fn only_two_measured_values_can_differ() {
        assert!(measured_differ(Some(&1), Some(&2)));
        assert!(!measured_differ(Some(&1), Some(&1)));
        assert!(!measured_differ(None, Some(&2)));
        let fact = crate::measured::fact;
        assert!(!measured_differ(fact(&Value::Null), fact(&json!(2))));
        assert!(measured_differ(fact(&json!([1])), fact(&json!([2]))));
    }

    #[test]
    fn a_kernel_table_floor_rests_on_what_an_export_corroborates() {
        let floor = json!({"value": 3, "kernel_table": {"own_floor": 1, "syscalls": [
            {"nr": 1, "arguments": [2], "corroborated_by": "x"}, {"nr": 2, "arguments": [4]}]}});
        assert_eq!(corroborated_floor(&self::floor(floor)), 3);
        // The control: without the corroboration only the function's own floor stands.
        let bare = json!({"value": 3, "kernel_table": {"own_floor": 1, "syscalls": [
            {"nr": 1, "arguments": [2]}]}});
        assert_eq!(corroborated_floor(&self::floor(bare)), 1);
        assert_eq!(corroborated_floor(&self::floor(json!({"value": 2}))), 2);
        // A null own floor is none, and a null corroboration corroborates nothing.
        let null = json!({"value": 3, "kernel_table": {"own_floor": null, "syscalls": [
            {"nr": 1, "arguments": [2], "corroborated_by": null}]}});
        assert_eq!(corroborated_floor(&self::floor(null)), 0);
    }

    #[test]
    fn an_address_is_0x_and_hex_digits() {
        assert_eq!(address("0x1a920"), Some(0x1a920));
        assert_eq!(address("0xFFFFFFFFFFFFFFFF"), Some(u64::MAX));
        // The controls: no prefix, no digits, a sign, a non-hex digit, too wide.
        for bad in ["1a920", "0x", "0x+1", "0xg", "0x10000000000000000"] {
            assert_eq!(address(bad), None, "{bad}");
        }
    }

    #[test]
    fn sonys_applications_rank_before_a_retail_title() {
        assert!(rank("npxs") < rank("cusa-00001"));
        assert_eq!(hex32(0x8096_0002), "0x80960002");
    }
}
