// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An address the C prints as a number (ATL-48): decomp prints the address of a datum it has no
//! symbol for as a constant, `pthread_once((int4 *)0x61568,fn_16ff0)`. A constant token is the
//! global at that address, or the function that starts there, only where the instructions of its
//! line take that very address ([`crate::effects::Effects::taken`]: `lea r, [rip+a]` on the line,
//! or a call of the line given it in an argument register by such a `lea`) and it lies in the
//! image's writable data or bss, or a function of the image starts there. Never from the number
//! alone: a constant whose line takes no such address, or an address outside those, stays a
//! constant. A `mov r, imm` is a number: the image's code is position-independent, and loads an
//! address of its own only relative to `rip` (a `0` given to a call where a function of the image
//! starts at 0 is no function).

use std::collections::{BTreeMap, BTreeSet};

use atlas_image::image::{Image, Jump};

use crate::c::{constant_value, Call, Pseudo, Said};
use crate::decomp::TokenKind;
use crate::effects::Effects;
use crate::ghidra_facts::Facts;

/// What an address a line's instructions take is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// An address of the image's writable data or bss.
    Datum,
    /// The start of a function of the image, and where it leads.
    Function(Jump),
}

/// What `address` is in `image`, by its segments and its functions: `None` for anything else.
pub fn what(
    image: &Image,
    address: u64,
    destination: &impl Fn(u64) -> Option<Jump>,
) -> Option<Taken> {
    if let Some(j) = destination(address).filter(|j| {
        matches!(
            j,
            Jump::Function { .. } | Jump::Export { .. } | Jump::Import { .. }
        )
    }) {
        return Some(Taken::Function(j));
    }
    image
        .module()
        .segments
        .iter()
        .any(|s| s.writable && !s.executable && s.contains(address))
        .then_some(Taken::Datum)
}

/// Every address each instruction of `effects`' function takes: its own `lea r, [rip+a]`, and
/// for a call each address such a `lea` gives it in an argument register.
pub fn taken_at(effects: &Effects) -> BTreeMap<u64, BTreeSet<u64>> {
    use crate::effects::Value;
    let mut out: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    for (at, a) in &effects.taken {
        out.entry(*at).or_default().insert(*a);
    }
    for c in &effects.calls {
        for v in &c.args {
            if let Value::Address(a) = v {
                out.entry(c.at).or_default().insert(*a);
            }
        }
    }
    out
}

/// Each constant token of `p` whose line's instructions take the address it prints, where that
/// is a datum of the image ([`Taken::Datum`]: the token is that global) or a function's start (the
/// token is that function passed by its address, a call of the line as ATL-25's).
pub fn mark(
    p: &mut Pseudo,
    image: &Image,
    effects: &Effects,
    facts: &Facts,
    destination: impl Fn(u64) -> Option<Jump>,
) {
    let taken = taken_at(effects);
    for line in &mut p.lines {
        let here: BTreeSet<u64> = line
            .addresses
            .iter()
            .filter_map(|a| taken.get(a))
            .flatten()
            .copied()
            .collect();
        if here.is_empty() {
            continue;
        }
        for t in &mut line.tokens {
            if t.kind != TokenKind::Constant
                || t.global.is_some()
                || t.passed.is_some()
                || t.reading.is_some()
            {
                continue;
            }
            let Some(v) = constant_value(&t.text).filter(|v| here.contains(v)) else {
                continue;
            };
            match what(image, v, &destination) {
                Some(Taken::Datum) => t.global = Some(v),
                Some(Taken::Function(jump)) => {
                    let f = facts.functions.get(&v);
                    let said =
                        f.map_or_else(|| Said::Guess("nothing is known of it".into()), Said::of);
                    if !line.calls.iter().any(|c| c.passed == Some(v)) {
                        line.calls.push(Call {
                            name: f.map_or_else(|| t.text.trim().to_string(), |f| f.name.clone()),
                            said,
                            jump: Some(jump),
                            passed: Some(v),
                        });
                    }
                    t.passed = Some(v);
                }
                None => {}
            }
        }
    }
}
