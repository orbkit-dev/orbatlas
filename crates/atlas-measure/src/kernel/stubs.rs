// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The syscall stubs of one image and the direct calls of them (ATL-88.10, the plan's K2b), over
//! every function start of the image, exported or not: the readings the library files make of an
//! export ([`crate::wrappers::stub_number`], [`crate::wrappers::read_stub_calls`]), never made
//! again here.

use std::collections::BTreeMap;

use atlas_image::sce::Export;
use atlas_probe::Module;

use crate::wrappers::{read_stub_calls, stub_number, NotRead, StubCall};

/// A function start of the image: `.eh_frame`'s, or a function export's.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Start {
    pub address: u64,
    /// Its `.eh_frame` extent; else, for an export `.eh_frame` does not list, its `st_size`; `None`
    /// where neither says (an `st_size` of 0).
    pub size: Option<u64>,
    /// The function exports at the address, of every library of the image, sorted, each once.
    pub nids: Vec<String>,
}

/// A stub at a function start: the number it puts in rax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stub {
    pub address: u64,
    pub nids: Vec<String>,
    pub nr: u64,
}

/// A function and the stub calls read in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionStubCalls {
    pub start: Start,
    pub calls: Vec<StubCall>,
}

/// Every function start, sorted by address, each once: `.eh_frame`'s (`functions`, each
/// `[start, end)`) with their extents, and every function export of `exports` not among them with
/// its `st_size`.
pub fn starts(functions: &[(u64, u64)], exports: &[Export]) -> Vec<Start> {
    let mut sizes: BTreeMap<u64, Option<u64>> = BTreeMap::new();
    for (start, end) in functions {
        sizes
            .entry(*start)
            .or_insert(Some(end.saturating_sub(*start)).filter(|s| *s > 0));
    }
    let mut nids: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for e in exports.iter().filter(|e| e.is_function) {
        nids.entry(e.address).or_default().push(e.nid.clone());
        sizes
            .entry(e.address)
            .or_insert(Some(e.size).filter(|s| *s > 0));
    }
    sizes
        .into_iter()
        .map(|(address, size)| {
            let mut nids = nids.remove(&address).unwrap_or_default();
            nids.sort();
            nids.dedup();
            Start {
                address,
                size,
                nids,
            }
        })
        .collect()
}

/// Each start that is a stub, in the order of `starts`.
pub fn stubs(module: &Module, starts: &[Start]) -> Vec<Stub> {
    starts
        .iter()
        .filter_map(|s| {
            Some(Stub {
                address: s.address,
                nids: s.nids.clone(),
                nr: stub_number(module, s.address)?,
            })
        })
        .collect()
}

/// Each start whose stub calls read and hold at least one call, with them; and each start they do
/// not read, with why (a start of no size: [`NotRead::NoSize`]). A start that reads with no stub
/// call is in neither list.
pub fn stub_calls(
    module: &Module,
    starts: &[Start],
) -> (Vec<FunctionStubCalls>, Vec<(Start, NotRead)>) {
    let (mut read, mut not) = (Vec::new(), Vec::new());
    for start in starts {
        match read_stub_calls(module, start.address, start.size.unwrap_or(0)) {
            Ok(calls) if calls.is_empty() => {}
            Ok(calls) => read.push(FunctionStubCalls {
                start: start.clone(),
                calls,
            }),
            Err(why) => not.push((start.clone(), why)),
        }
    }
    (read, not)
}
