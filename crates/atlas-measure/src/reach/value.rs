// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the reading knows a register or a frame slot to hold: an address by what it is counted
//! from, a constant and the possible steps of an index; a number; or nothing. Whatever it is, it
//! names every argument it may have been made from: a value is made from none only where that is
//! shown, never where the reading does not know.

use atlas_format::reach::MAX_STEPS;

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// The arguments a value was made from, a bit each.
pub type From = u16;

/// The bit of a value made from an address of the stack.
pub const FRAME: From = 1 << 15;

/// The unknown multiple a value holds beside its constant: of one of these, none a multiple of
/// another, ascending, zero filled. All zero: none, the value is exact. One: any amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Steps([u64; MAX_STEPS]);

impl Steps {
    pub const NONE: Steps = Steps([0; MAX_STEPS]);

    pub fn any() -> Steps {
        Steps::of([1])
    }

    /// The steps `all`, those that a smaller one covers left out; more than [`MAX_STEPS`] are their
    /// greatest common divisor.
    pub fn of(all: impl IntoIterator<Item = u64>) -> Steps {
        let mut v: Vec<u64> = all.into_iter().filter(|s| *s != 0).collect();
        v.sort_unstable();
        v.dedup();
        let mut kept: Vec<u64> = Vec::new();
        for s in v {
            if !kept.iter().any(|k| s % k == 0) {
                kept.push(s);
            }
        }
        if kept.len() > MAX_STEPS {
            kept = vec![kept.iter().copied().fold(0, gcd)];
        }
        let mut out = [0; MAX_STEPS];
        for (to, from) in out.iter_mut().zip(kept) {
            *to = from;
        }
        Steps(out)
    }

    pub fn list(&self) -> Vec<u64> {
        self.0.into_iter().filter(|s| *s != 0).collect()
    }

    pub fn is_exact(&self) -> bool {
        *self == Steps::NONE
    }

    pub fn is_any(&self) -> bool {
        self.0[0] == 1
    }

    /// The steps of a sum of a value of each.
    pub fn plus(self, other: Steps) -> Steps {
        if self.is_exact() {
            return other;
        }
        if other.is_exact() {
            return self;
        }
        let (a, b) = (self.list(), other.list());
        Steps::of(a.iter().flat_map(|x| b.iter().map(|y| gcd(*x, *y))))
    }

    /// The steps of a value that is one of either, whose constants are `apart`.
    fn either(self, other: Steps, apart: u64) -> Steps {
        let both = self.list().into_iter().chain(other.list());
        Steps::of(both.map(|s| gcd(s, apart)).chain([apart]))
    }

    fn times(self, by: u64) -> Steps {
        Steps::of(self.list().into_iter().map(|s| s.wrapping_mul(by)))
    }
}

/// What an address is counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Base {
    /// Nothing: a number.
    Number,
    /// What the function is given in a register: an argument, from 0, or one of the registers after
    /// them that no convention passes anything in (`walk`'s `INPUTS`).
    Argument(u8),
    /// The stack pointer at the function's entry.
    Frame,
    /// The stack pointer the function aligned.
    Aligned,
    /// The image: the constant is the address.
    Image,
}

/// What a register or a slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value {
    /// `base + offset + n * s`, `s` one of `steps`.
    Known {
        base: Base,
        offset: i64,
        steps: Steps,
        /// What its index was made from, beside `base`. A constant is made from nothing.
        from: From,
    },
    /// Anything; made from the arguments of `from`.
    Unknown { from: From },
}

impl Value {
    pub const UNKNOWN: Value = Value::Unknown { from: 0 };

    pub fn number(n: i64) -> Value {
        Value::exact(Base::Number, n)
    }

    pub fn exact(base: Base, offset: i64) -> Value {
        Value::Known {
            base,
            offset,
            steps: Steps::NONE,
            from: 0,
        }
    }

    fn known(base: Base, offset: i64, steps: Steps, from: From) -> Value {
        if base == Base::Number && steps.is_any() {
            return Value::Unknown { from };
        }
        Value::Known {
            base,
            offset,
            steps,
            from: if steps.is_exact() { 0 } else { from },
        }
    }

    /// The number it is, where it is one exactly.
    pub fn as_number(self) -> Option<i64> {
        match self {
            Value::Known {
                base: Base::Number,
                offset,
                steps,
                ..
            } if steps.is_exact() => Some(offset),
            _ => None,
        }
    }

    /// Everything it was made from.
    pub fn from(self) -> From {
        match self {
            Value::Known { base, from, .. } => {
                from | match base {
                    Base::Argument(a) => 1 << a,
                    Base::Frame | Base::Aligned => FRAME,
                    Base::Number | Base::Image => 0,
                }
            }
            Value::Unknown { from } => from,
        }
    }

    /// Nothing known of it but what it was made from.
    pub fn forgotten(self) -> Value {
        Value::Unknown { from: self.from() }
    }

    /// Either value: what both agree on, two offsets from one base a step apart.
    pub fn either(self, other: Value) -> Value {
        match (self, other) {
            (a, b) if a == b => a,
            (
                Value::Known {
                    base,
                    offset,
                    steps,
                    from,
                },
                Value::Known {
                    base: b,
                    offset: o,
                    steps: s,
                    from: f,
                },
            ) if base == b => Value::known(
                base,
                offset,
                steps.either(s, offset.wrapping_sub(o).unsigned_abs()),
                from | f,
            ),
            (a, b) => Value::Unknown {
                from: a.from() | b.from(),
            },
        }
    }

    pub fn plus(self, other: Value) -> Value {
        use Value::{Known, Unknown};
        let all = self.from() | other.from();
        // An address of the frame or of the image and what is none of the frame: still one, the
        // rest its index.
        let own = |v: Value, index: Value| match v {
            Known {
                base: base @ (Base::Frame | Base::Aligned | Base::Image),
                offset,
                from,
                ..
            } if index.from() & FRAME == 0 => Some(Value::known(
                base,
                offset,
                Steps::any(),
                from | index.from(),
            )),
            _ => None,
        };
        match (self, other) {
            (
                Known {
                    base,
                    offset,
                    steps,
                    from,
                },
                Known {
                    base: b,
                    offset: o,
                    steps: s,
                    from: f,
                },
            ) if base == Base::Number || b == Base::Number => Value::known(
                if base == Base::Number { b } else { base },
                offset.wrapping_add(o),
                steps.plus(s),
                from | f,
            ),
            (
                Known {
                    base, offset, from, ..
                },
                Unknown { from: 0 },
            )
            | (
                Unknown { from: 0 },
                Known {
                    base, offset, from, ..
                },
            ) => Value::known(base, offset, Steps::any(), from),
            (a, b) => match (own(a, b), own(b, a)) {
                (Some(v), None) | (None, Some(v)) => v,
                _ => Unknown { from: all },
            },
        }
    }

    pub fn minus(self, other: Value) -> Value {
        match other {
            Value::Known {
                base: Base::Number, ..
            } => self.plus(other.times(-1)),
            Value::Unknown { from: 0 } => self.plus(other),
            // A distance between two addresses, or an address less an argument that is a number.
            _ => Value::Unknown {
                from: self.from() | other.from(),
            },
        }
    }

    /// A multiple; of an address it is a number, a multiple of `by`.
    pub fn times(self, by: i64) -> Value {
        match (self, by) {
            (v, 1) => v,
            (_, 0) => Value::number(0),
            (
                Value::Known {
                    base: Base::Number,
                    offset,
                    steps,
                    from,
                },
                _,
            ) => Value::known(
                Base::Number,
                offset.wrapping_mul(by),
                steps.times(by.unsigned_abs()),
                from,
            ),
            _ => Value::known(Base::Number, 0, Steps::of([by.unsigned_abs()]), self.from()),
        }
    }

    /// Its low 32 bits, the rest zero: a number stays one; those of an address are made from it.
    pub fn low(self) -> Value {
        match self {
            Value::Known {
                base: Base::Number,
                offset,
                steps,
                from,
            } => Value::known(
                Base::Number,
                if steps.is_exact() {
                    i64::from(offset as u32)
                } else {
                    offset
                },
                steps,
                from,
            ),
            _ => self.forgotten(),
        }
    }

    /// Its low 32 bits, their sign carried up.
    pub fn signed_low(self) -> Value {
        match self.low().as_number() {
            Some(n) => Value::number(i64::from(n as i32)),
            None => self.low(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset: i64, steps: &[u64]) -> Value {
        Value::known(
            Base::Argument(0),
            offset,
            Steps::of(steps.iter().copied()),
            0,
        )
    }

    #[test]
    fn a_join_keeps_what_both_ways_agree_on() {
        assert_eq!(at(8, &[]).either(at(8, &[])), at(8, &[]));
        assert_eq!(at(8, &[]).either(at(32, &[])), at(8, &[24]));
        // Two elements' sizes at one offset are both possible; at two offsets, what divides all.
        assert_eq!(at(8, &[120]).either(at(8, &[128])), at(8, &[120, 128]));
        assert_eq!(at(8, &[120]).either(at(24, &[120])), at(8, &[8]));
        // Two objects: neither, and made from both.
        let other = Value::exact(Base::Argument(3), 8);
        assert_eq!(at(8, &[]).either(other), Value::Unknown { from: 0b1001 });
        assert_eq!(
            at(8, &[]).either(Value::UNKNOWN),
            Value::Unknown { from: 1 }
        );
    }

    #[test]
    fn steps_hold_none_that_another_covers_and_never_grow_past_their_number() {
        assert_eq!(Steps::of([24, 8, 12]).list(), [8, 12]);
        assert_eq!(Steps::of([0, 0]), Steps::NONE);
        assert!(Steps::of([7, 1]).is_any());
        assert_eq!(Steps::of([12, 20, 28, 44]).list(), [12, 20, 28, 44]);
        assert_eq!(Steps::of([12, 20, 28, 44, 52]).list(), [4]);
    }

    #[test]
    fn an_amount_nothing_bounds_is_any_step_and_a_scaled_one_is_a_multiple() {
        assert_eq!(at(4, &[]).plus(Value::UNKNOWN), at(4, &[1]));
        assert_eq!(at(4, &[]).plus(Value::UNKNOWN.times(16)), at(4, &[16]));
        assert_eq!(at(4, &[]).minus(Value::number(12)), at(-8, &[]));
        // The other argument as an index: scaled it is one, unscaled either may be the pointer.
        let index = Value::exact(Base::Argument(1), 0);
        assert_eq!(
            at(4, &[]).plus(index.times(16)),
            Value::known(Base::Argument(0), 4, Steps::of([16]), 0b10)
        );
        assert_eq!(at(4, &[]).plus(index), Value::Unknown { from: 0b11 });
        // A frame address and an argument: an index into the frame, made from the argument.
        let frame = Value::exact(Base::Frame, -64);
        let indexed = Value::known(Base::Frame, -64, Steps::any(), 0b10);
        assert_eq!(frame.plus(index), indexed);
        assert_eq!(indexed.from(), 0b10 | FRAME);
        // The argument less the frame address, added back: which of the two is not known.
        let apart = index.minus(frame);
        assert_eq!(frame.plus(apart), Value::Unknown { from: 0b10 | FRAME });
    }

    #[test]
    fn the_low_half_of_an_address_is_no_address() {
        // But it is made from it still, and so is every multiple.
        assert_eq!(at(4, &[]).low(), Value::Unknown { from: 1 });
        assert_eq!(at(4, &[]).times(1 << 16).from(), 1);
        assert_eq!(at(4, &[]).times(0), Value::number(0));
        assert_eq!(at(4, &[]).signed_low().from(), 1);
        assert_eq!(Value::number(-1).low(), Value::number(0xffff_ffff));
        assert_eq!(Value::number(0xffff_ffff).signed_low(), Value::number(-1));
        assert_eq!(Value::number(-1).low().as_number(), Some(0xffff_ffff));
    }
}
