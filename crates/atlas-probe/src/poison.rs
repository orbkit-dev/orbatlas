// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The values planted in argument registers, and recognising them when they come back.
//!
//! Why these values and not others: sigprobe's doc-1.

/// Integer argument registers, in SysV order.
pub const INT_ARGS: usize = 6;
/// Vector argument registers.
pub const FLOAT_ARGS: usize = 8;

/// `0x0000_5E0i_AiAiAiAi` for `rdi` (i = 0) through `r9` (i = 5). Canonical, far above anything the
/// sandbox maps, and every byte of the low half names the register, so a truncation to 32, 16 or 8
/// bits is still attributable.
pub const fn int(i: usize) -> u64 {
    let b = 0xa0 | i as u64;
    ((0x5e00 | i as u64) << 32) | (b << 24) | (b << 16) | (b << 8) | b
}

/// `0x5EF0_000j_CjCjCjCj` for `xmm0` through `xmm7`: the low 32 bits identify a `float`, the whole
/// 64 a `double`.
pub const fn float(j: usize) -> u64 {
    let b = 0xc0 | j as u64;
    ((0x5ef0_0000 | j as u64) << 32) | (b << 24) | (b << 16) | (b << 8) | b
}

/// Planted in registers that carry no argument, so that one of them reaching a boundary is not
/// mistaken for an argument, and is still recognisable as ours.
pub const NOISE: u64 = 0x0000_5eee_eeee_ee00;

/// `0x0000_5ECC_CCCC_CC0i`: what argument register `i` holds after a call the probe emulated,
/// because the SysV ABI lets a callee destroy it (ps4-abi decision-7). Recognisably neither an argument nor
/// noise, so a register still holding it at a later call site was provably not set since.
pub const fn clobbered(i: usize) -> u64 {
    0x0000_5ecc_cccc_cc00 | i as u64
}

/// `0x0000_5ECC_CCCC_CC1j`: what vector argument register `j` holds after a call the probe emulated,
/// for the same reason as [`clobbered`] (ps4-abi ABI-38).
pub const fn clobbered_float(j: usize) -> u64 {
    0x0000_5ecc_cccc_cc10 | j as u64
}

/// `0x0000_5E55_5555_55kk`: what stack argument slot `k`, above the return address, holds at entry
/// (ps4-abi ABI-31). Recognisably ours and no address anything maps.
pub const fn stack(k: usize) -> u64 {
    0x0000_5e55_5555_5500 | k as u64
}

/// How far a dereference may land from a planted value and still be read as an offset from it.
pub const WINDOW: i64 = 0x10_0000;

/// One observation of a planted value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    /// Register index within its file.
    pub index: usize,
    pub float: bool,
    /// The width it was seen at: 64 whole, or the narrower width it was truncated to.
    pub bits: u8,
}

/// Recognise a value of `size` bytes as a planted one. `ints` are the values currently planted in
/// the integer registers, which differ from [`int`] where a register was re-pointed at a probe.
pub fn recognise(value: u64, size: u8, ints: &[u64; INT_ARGS]) -> Option<Match> {
    let truncations = |v: u64| -> Option<u8> {
        match size {
            8 if value == v => Some(64),
            8 if value == v as u32 as u64 || value == v as u32 as i32 as i64 as u64 => Some(32),
            4 if value as u32 == v as u32 => Some(32),
            2 if value as u16 == v as u16 => Some(16),
            1 if value as u8 == v as u8 => Some(8),
            _ => None,
        }
    };
    for (index, &v) in ints.iter().enumerate() {
        // A probe pointer's low bytes are zero, and zero is everywhere: only planted poison is
        // matched below 32 bits.
        if size < 4 && v != int(index) {
            continue;
        }
        if let Some(bits) = truncations(v) {
            return Some(Match {
                index,
                float: false,
                bits,
            });
        }
    }
    for index in 0..FLOAT_ARGS {
        let v = float(index);
        let bits = match size {
            8 if value == v => 64,
            4 if value as u32 == v as u32 => 32,
            _ => continue,
        };
        return Some(Match {
            index,
            float: true,
            bits,
        });
    }
    None
}

/// Recognise an address as a planted poison value plus an offset. Probe pointers are not matched
/// here: an access to a probe region is reported by the region itself.
pub fn recognise_address(addr: u64) -> Option<(usize, i64, u8)> {
    for i in 0..INT_ARGS {
        let p = int(i);
        for (base, bits) in [
            (p, 64),
            (p as u32 as u64, 32),
            (p as u32 as i32 as i64 as u64, 32),
        ] {
            let off = addr.wrapping_sub(base) as i64;
            if (-WINDOW..WINDOW).contains(&off) {
                return Some((i, off, bits));
            }
        }
    }
    None
}

/// What an overridden argument register is "recognised" by (ps4-abi ABI-30): a value in no family above and
/// produced by nothing, so the 0 or 1 actually planted there is never mistaken for that argument.
pub const fn unrecognisable(i: usize) -> u64 {
    0x0000_5e77_7777_7700 | i as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_truncation_still_names_its_register() {
        let ints: [u64; INT_ARGS] = std::array::from_fn(int);
        for i in 0..INT_ARGS {
            let p = int(i);
            for (value, size, bits) in [
                (p, 8, 64),
                (p as u32 as u64, 8, 32),
                (p as u32 as i32 as i64 as u64, 8, 32),
                (p & 0xffff_ffff, 4, 32),
                (p & 0xffff, 2, 16),
                (p & 0xff, 1, 8),
            ] {
                let m = recognise(value, size, &ints).unwrap();
                assert_eq!(
                    (m.index, m.float, m.bits),
                    (i, false, bits),
                    "{value:#x}/{size}"
                );
            }
        }
    }

    #[test]
    fn floats_and_ints_do_not_collide() {
        let ints: [u64; INT_ARGS] = std::array::from_fn(int);
        for j in 0..FLOAT_ARGS {
            let m = recognise(float(j), 8, &ints).unwrap();
            assert_eq!((m.index, m.float, m.bits), (j, true, 64));
            let m = recognise(float(j) & 0xffff_ffff, 4, &ints).unwrap();
            assert_eq!((m.index, m.float, m.bits), (j, true, 32));
        }
        assert_eq!(recognise(NOISE, 8, &ints), None);
        assert_eq!(recognise(0, 8, &ints), None);
    }

    #[test]
    fn a_poisoned_address_is_attributed_with_its_offset() {
        assert_eq!(recognise_address(int(2) + 0x18), Some((2, 0x18, 64)));
        assert_eq!(recognise_address(int(0) - 8), Some((0, -8, 64)));
        assert_eq!(
            recognise_address((int(3) as u32 as u64) + 4),
            Some((3, 4, 32))
        );
        assert_eq!(recognise_address(0x1234), None);
    }

    #[test]
    fn poison_is_never_inside_the_sandbox() {
        for i in 0..INT_ARGS {
            assert!(int(i) as u32 as u64 >= crate::sandbox::SPACE);
            assert!(int(i) >= crate::sandbox::SPACE);
        }
    }
}
