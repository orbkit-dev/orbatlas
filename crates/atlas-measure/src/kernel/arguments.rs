// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One call site's arguments read out of the states its paths reach it in (ATL-88.22, the plan's
//! K3e): each position a watched row lists ([`super::watched`]), read as its row says, into a value
//! or the reason it is not established, then grouped over the paths. Decision-27 D9 (a frame slot
//! wider than an int-array's entry that covers whole entries is split into them, little-endian) and
//! D10 (a constant where a call's result is expected is that constant), decision-28 points 5
//! (`an-address`) and 12 (a register's load of part of a wider slot stays `load`: that is
//! atlas-probe's `held`, untouched here).
//!
//! ⚠ What it assumes: a position's register holds the argument as the System V ABI passes it
//! (rdi, rsi, rdx, rcx, r8, r9); an ioctl command is read in its low 32 bits, the upper half not
//! read; what a register or slot holds is what `held` says, nothing inferred past it.

use std::collections::BTreeMap;

use atlas_image::strings::NoString;
use atlas_probe::values::held::{Held, State, Why};
use atlas_probe::values::{low, Gpr, Reg};

use crate::kernel::watched::Reading;

/// What the image gives about an address: atlas-image's strings over its module, or a map in a
/// test.
pub trait Bytes {
    fn c_string(&self, address: u64) -> Result<String, NoString>;
    fn words(&self, address: u64, count: usize, width: u8) -> Result<Vec<u64>, NoString>;
}

impl Bytes for atlas_probe::Module {
    fn c_string(&self, address: u64) -> Result<String, NoString> {
        atlas_image::strings::c_string(self, address)
    }
    fn words(&self, address: u64, count: usize, width: u8) -> Result<Vec<u64>, NoString> {
        atlas_image::strings::words(self, address, count, width)
    }
}

/// What a call on the path called (K3f builds the map from the image's sites).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Callee {
    /// An import, by its NID and what its name says of its library and module.
    Import {
        nid: String,
        library: Option<String>,
        module: Option<String>,
    },
    /// A direct call of an address of the image.
    Direct { target: u64 },
    /// Through a register or memory no site names.
    Indirect,
}

/// Where an int-array lies.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    Stack,
    Image { address: u64 },
}

/// A position's value, established.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Value {
    Integer {
        value: u64,
        bits: u8,
    },
    Command {
        value: u32,
    },
    String {
        text: String,
        address: u64,
    },
    Array {
        entries: Vec<u64>,
        width: u8,
        place: Place,
    },
    FromCall {
        at: u64,
        callee: Callee,
    },
    /// An `Any` position holding an image address at which no string reads.
    Address {
        address: u64,
    },
}

/// The plan's 4.5 codes, each with what it is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    Entry,
    Call {
        at: u64,
    },
    CallResult {
        at: u64,
    },
    Load {
        at: u64,
    },
    Computed {
        at: u64,
    },
    Other {
        at: u64,
    },
    FrameLost {
        at: u64,
    },
    /// The instruction that last wrote the register, where the path wrote it.
    Stack {
        at: Option<u64>,
    },
    Writable {
        address: u64,
    },
    NotAString {
        address: u64,
    },
    OutsideImage {
        address: u64,
    },
    Null,
    NotAPointer,
    CountNotConstant,
    CountTooLarge {
        count: u64,
    },
    EntryNotStored,
    /// An address (in the image, or the frame's: no address) where an integer is expected
    /// (decision-28 point 5).
    AnAddress {
        address: Option<u64>,
    },
    /// A syscall's number at or above `0x80000000` (decision-28 point 6): the instruction that
    /// wrote rax, where the path wrote it.
    NotANumber {
        at: Option<u64>,
    },
}

impl Reason {
    /// The code the record writes (atlas-format's `validate::REASONS`), and the address it is
    /// about where it has one.
    pub fn code(self) -> (&'static str, Option<u64>) {
        match self {
            Reason::Entry => ("entry", None),
            Reason::Call { at } => ("call", Some(at)),
            Reason::CallResult { at } => ("call-result", Some(at)),
            Reason::Load { at } => ("load", Some(at)),
            Reason::Computed { at } => ("computed", Some(at)),
            Reason::Other { at } => ("other", Some(at)),
            Reason::FrameLost { at } => ("frame-lost", Some(at)),
            Reason::Stack { at } => ("stack", at),
            Reason::Writable { address } => ("writable", Some(address)),
            Reason::NotAString { address } => ("not-a-string", Some(address)),
            Reason::OutsideImage { address } => ("outside-image", Some(address)),
            Reason::Null => ("null", None),
            Reason::NotAPointer => ("not-a-pointer", None),
            Reason::CountNotConstant => ("count-not-constant", None),
            Reason::CountTooLarge { .. } => ("count-too-large", None),
            Reason::EntryNotStored => ("entry-not-stored", None),
            Reason::AnAddress { address } => ("an-address", address),
            Reason::NotANumber { at } => ("not-a-number", at),
        }
    }
}

/// A position not established: why, and for an int-array's entry, which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NotEstablished {
    pub reason: Reason,
    pub index: Option<u32>,
}

/// One position of a site, read over every path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    pub position: u8,
    pub reading: Reading,
    /// Each value once, sorted, with how many paths give it.
    pub values: Vec<(Value, u64)>,
    pub not_established: Vec<(NotEstablished, u64)>,
}

/// An int-array's count is at most this.
pub const COUNT_MAX: u64 = 32;

/// The register of each position, as the System V ABI passes the first six integer arguments.
pub const POSITION_REGISTERS: [Gpr; 6] = [Gpr::Rdi, Gpr::Rsi, Gpr::Rdx, Gpr::Rcx, Gpr::R8, Gpr::R9];

/// The reason of a register not known (the plan's K3e rule 1).
pub fn why(w: Why) -> Reason {
    match w {
        Why::Entry => Reason::Entry,
        Why::Call { at } => Reason::Call { at },
        Why::Load { at } => Reason::Load { at },
        Why::Computed { at } => Reason::Computed { at },
        Why::Other { at } => Reason::Other { at },
        Why::FrameLost { at } => Reason::FrameLost { at },
    }
}

fn no(reason: Reason) -> NotEstablished {
    NotEstablished {
        reason,
        index: None,
    }
}

/// Why nothing reads at an image address.
fn no_string(e: NoString, address: u64) -> Reason {
    match e {
        NoString::Writable => Reason::Writable { address },
        NoString::NotAString => Reason::NotAString { address },
        NoString::OutsideImage => Reason::OutsideImage { address },
    }
}

/// A pointer position holding what is not an address: 0, another constant, a call's result, or
/// not known.
fn not_an_address(h: Held) -> Reason {
    match h {
        Held::Const { value: 0, .. } => Reason::Null,
        Held::Const { .. } => Reason::NotAPointer,
        Held::Result { call, .. } => Reason::CallResult { at: call },
        Held::Unknown(w) => why(w),
        // Addresses are read before this.
        Held::Image { address } => Reason::AnAddress {
            address: Some(address),
        },
        Held::Frame { .. } => Reason::AnAddress { address: None },
    }
}

/// An integer read out of `h`, or why not: a call's result is `call-result`, an address
/// `an-address`.
fn integer(h: Held) -> Result<u64, Reason> {
    match h {
        Held::Const { value, .. } => Ok(value),
        Held::Result { call, .. } => Err(Reason::CallResult { at: call }),
        Held::Image { address } => Err(Reason::AnAddress {
            address: Some(address),
        }),
        Held::Frame { .. } => Err(Reason::AnAddress { address: None }),
        Held::Unknown(w) => Err(why(w)),
    }
}

/// Position `position` of `state` (the state just before the site) read as `reading`.
pub fn read(
    state: &State,
    position: u8,
    reading: Reading,
    bytes: &dyn Bytes,
    calls: &BTreeMap<u64, Callee>,
) -> Result<Value, NotEstablished> {
    let Some(&g) = POSITION_REGISTERS.get(usize::from(position)) else {
        return Err(no(Reason::Entry));
    };
    let at = |bits: u8| state.read(Reg { gpr: g, bits });
    let whole = at(64);
    // An address where an integer is expected, whatever the width read (decision-28 point 5).
    let address = match whole {
        Held::Image { address } => Some(Reason::AnAddress {
            address: Some(address),
        }),
        Held::Frame { .. } => Some(Reason::AnAddress { address: None }),
        _ => None,
    };
    match reading {
        Reading::Integer { bits } => {
            if let Some(r) = address {
                return Err(no(r));
            }
            integer(at(bits))
                .map(|value| Value::Integer { value, bits })
                .map_err(no)
        }
        Reading::IoctlCommand => {
            if let Some(r) = address {
                return Err(no(r));
            }
            integer(at(32))
                .map(|value| Value::Command {
                    value: value as u32,
                })
                .map_err(no)
        }
        Reading::FromCall { bits } => {
            if let Some(r) = address {
                return Err(no(r));
            }
            match at(bits) {
                Held::Result { call, .. } => Ok(Value::FromCall {
                    at: call,
                    callee: calls.get(&call).cloned().unwrap_or(Callee::Indirect),
                }),
                Held::Const { value, .. } => Ok(Value::Integer { value, bits }),
                h => Err(no(not_an_address(h))),
            }
        }
        Reading::String => match whole {
            Held::Image { address } => bytes
                .c_string(address)
                .map(|text| Value::String { text, address })
                .map_err(|e| no(no_string(e, address))),
            Held::Frame { .. } => Err(no(Reason::Stack {
                at: state.written(g),
            })),
            h => Err(no(not_an_address(h))),
        },
        Reading::IntArray { count, width } => {
            let n = match POSITION_REGISTERS
                .get(usize::from(count))
                .map(|c| state.read(Reg::r32(*c)))
            {
                Some(Held::Const { value, .. }) => value,
                _ => return Err(no(Reason::CountNotConstant)),
            };
            if n > COUNT_MAX {
                return Err(no(Reason::CountTooLarge { count: n }));
            }
            int_array(state, whole, n as usize, width, bytes)
        }
        Reading::Any => match whole {
            Held::Const { value, .. } => Ok(Value::Integer { value, bits: 64 }),
            Held::Image { address } => Ok(bytes
                .c_string(address)
                .map(|text| Value::String { text, address })
                .unwrap_or(Value::Address { address })),
            Held::Frame { .. } => Err(no(Reason::Stack {
                at: state.written(g),
            })),
            Held::Result { call, .. } => Ok(Value::FromCall {
                at: call,
                callee: calls.get(&call).cloned().unwrap_or(Callee::Indirect),
            }),
            Held::Unknown(w) => Err(no(why(w))),
        },
    }
}

/// `n` entries of `width` bits at the pointer `pointer` holds (K3e rule 6).
fn int_array(
    state: &State,
    pointer: Held,
    n: usize,
    width: u8,
    bytes: &dyn Bytes,
) -> Result<Value, NotEstablished> {
    match pointer {
        Held::Image { address } => bytes
            .words(address, n, width)
            .map(|entries| Value::Array {
                entries,
                width,
                place: Place::Image { address },
            })
            .map_err(|e| no(no_string(e, address))),
        Held::Frame { offset } => {
            let slots = state.slots();
            let w = i64::from(width / 8);
            let mut entries = Vec::with_capacity(n);
            for i in 0..n {
                let e = offset + i as i64 * w;
                let index = Some(i as u32);
                let entry = slots.iter().find_map(|&(s, b, h)| {
                    let b = i64::from(b);
                    let whole = s == e && b == w;
                    // D9: a wider slot covering whole entries, split little-endian.
                    let covering = b > w
                        && s <= e
                        && e + w <= s + b
                        && (s - offset).rem_euclid(w) == 0
                        && b % w == 0;
                    (whole || covering).then_some((s, h))
                });
                match entry {
                    Some((s, Held::Const { value, .. })) => {
                        entries.push(low(value >> (8 * (e - s)) as u32, width));
                    }
                    Some((_, h)) => {
                        let reason = match h {
                            Held::Unknown(w) => why(w),
                            other => not_an_address(other),
                        };
                        return Err(NotEstablished { reason, index });
                    }
                    None => {
                        return Err(NotEstablished {
                            reason: Reason::EntryNotStored,
                            index,
                        })
                    }
                }
            }
            Ok(Value::Array {
                entries,
                width,
                place: Place::Stack,
            })
        }
        h => Err(no(not_an_address(h))),
    }
}

/// Every position of `readings` read out of every state, each state with how many paths reach the
/// site in it (atlas-probe's `paths::states_to`), grouped: each value and each reason once, with
/// how many paths give it, both sorted.
pub fn arguments(
    states: &[(State, u64)],
    readings: &[(u8, Reading)],
    bytes: &dyn Bytes,
    calls: &BTreeMap<u64, Callee>,
) -> Vec<Argument> {
    readings
        .iter()
        .map(|&(position, reading)| {
            let mut values: BTreeMap<Value, u64> = BTreeMap::new();
            let mut not: BTreeMap<NotEstablished, u64> = BTreeMap::new();
            for (s, paths) in states {
                match read(s, position, reading, bytes, calls) {
                    Ok(v) => *values.entry(v).or_default() += paths,
                    Err(n) => *not.entry(n).or_default() += paths,
                }
            }
            Argument {
                position,
                reading,
                values: values.into_iter().collect(),
                not_established: not.into_iter().collect(),
            }
        })
        .collect()
}
