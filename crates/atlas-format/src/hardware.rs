// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measured/hardware/<lib>.json` (schema `ps4-abi-hw/1`, ps4-abi decision-9): what the writer
//! (atlas-measure's `hardware`) and the validator ([`crate::validate::hardware`]) both compute a
//! file by, the spellings of its bytes and a stepped record's changes, and the file as a reader
//! reads it ([`Hardware`]).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

pub use crate::schema::HARDWARE as SCHEMA;

use crate::measured::{Corroboration, Extent};

/// A word as the klog spells it: eight hex digits.
pub fn hex32(s: &str) -> Option<u32> {
    let s = s.trim();
    (s.len() == 8).then(|| u32::from_str_radix(s, 16).ok())?
}

/// A byte as the klog and a dump spell it: two hex digits.
pub fn hex8(s: &str) -> Option<u8> {
    let s = s.trim();
    (s.len() == 2).then(|| u8::from_str_radix(s, 16).ok())?
}

/// A console model as a person states it in the settings file (ps4-abi decision-29 §6), e.g. `ps4-pro` or
/// `ps4`: lower-case letters and digits in words joined by `-`. Nothing is read from it.
pub fn is_console(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Bytes as a dump is written: two hex digits each, separated by spaces.
pub fn hex_string(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A dump as [`hex_string`] writes it, read back.
pub fn parse_hex_string(s: &str) -> Option<Vec<u8>> {
    s.split_whitespace().map(hex8).collect()
}

/// One step of a stepped observation, as [`compare_steps`] reads it.
pub struct StepBytes {
    pub control: bool,
    pub rc: u32,
    pub dump: Vec<u8>,
}

/// What a stepped observation's steps show against its first, the reference control (ps4-abi ABI-55): the
/// bytes a later control step changed with nothing done, as `[{offset, bytes}]`, and per step the
/// runs of bytes that differ from the reference, `[{offset, bytes, control, step, xor,
/// without_input}]`. A step whose call did not return 0 is not compared (`None`), and no step is when
/// a control step's did not: the reference, or what changes by itself, is then unknown.
pub fn compare_steps(steps: &[StepBytes]) -> (Vec<Value>, Vec<Option<Vec<Value>>>) {
    let controls_ok = steps.iter().filter(|s| s.control).all(|s| s.rc == 0);
    let Some(reference) = steps.first().filter(|_| controls_ok) else {
        return (Vec::new(), steps.iter().map(|_| None).collect());
    };
    let differs = |s: &StepBytes| -> Vec<usize> {
        (0..s.dump.len().max(reference.dump.len()))
            .filter(|i| s.dump.get(*i) != reference.dump.get(*i))
            .collect()
    };
    let runs = |at: &[usize]| -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for &i in at {
            match out.last_mut() {
                Some((o, n)) if *o + *n == i => *n += 1,
                _ => out.push((i, 1)),
            }
        }
        out
    };
    let without: BTreeSet<usize> = steps[1..]
        .iter()
        .filter(|s| s.control)
        .flat_map(differs)
        .collect();
    let without_list: Vec<usize> = without.iter().copied().collect();
    let without_ranges = runs(&without_list)
        .into_iter()
        .map(|(o, n)| json!({"offset": o, "bytes": n}))
        .collect();
    let hex = |d: &[u8], o: usize, n: usize| hex_string(d.get(o..o + n).unwrap_or_default());
    let changed = steps
        .iter()
        .map(|s| {
            (s.rc == 0).then(|| {
                runs(&differs(s))
                    .into_iter()
                    .map(|(o, n)| {
                        let xor: Vec<u8> = (o..o + n)
                            .map(|i| {
                                s.dump.get(i).copied().unwrap_or(0)
                                    ^ reference.dump.get(i).copied().unwrap_or(0)
                            })
                            .collect();
                        json!({
                            "offset": o,
                            "bytes": n,
                            "control": hex(&reference.dump, o, n),
                            "step": hex(&s.dump, o, n),
                            "xor": hex_string(&xor),
                            "without_input": (o..o + n).filter(|i| without.contains(i)).count(),
                        })
                    })
                    .collect()
            })
        })
        .collect();
    (without_ranges, changed)
}

/// One library's console runs: `measured/hardware/<lib>.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hardware {
    pub schema: String,
    pub library: String,
    /// By run id.
    #[serde(default)]
    pub runs: BTreeMap<String, Run>,
    /// The sizes the console measured, by `<library>:<nid>:arg<N>`.
    #[serde(default)]
    pub structures: BTreeMap<String, Sized>,
    /// The read floors, by the same key: never a size.
    #[serde(default)]
    pub read_floors: BTreeMap<String, ReadFloor>,
    /// The calls whose result was void, by the same key: a reason, never a number.
    #[serde(default)]
    pub void: BTreeMap<String, Void>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One run's provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub firmware: String,
    pub harness: Harness,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Run {
    /// The run as a provenance line names it: the binary's sha256 for a run ps4-abi recorded
    /// (ps4-abi decision-26), else orbsdk's commit, and the firmware.
    pub fn shown(&self, id: &str) -> String {
        let by = match &self.harness.binary_sha256 {
            Some(sha) => format!("console binary {}", &sha[..sha.len().min(12)]),
            None => format!("orbsdk {}", self.harness.commit.as_deref().unwrap_or("?")),
        };
        format!("{id} ({by}, firmware {})", self.firmware)
    }
}

/// The program that ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Harness {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary_sha256: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A structure the console sized, or saw written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sized {
    #[serde(default)]
    pub from: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<Size>,
    /// The ranges written, `[first, end]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<Vec<[u64; 2]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corroboration: Option<Vec<Corroboration>>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// An exact size: the bytes the call wrote, from the runs whose control passed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub bytes: u64,
    #[serde(default)]
    pub runs: Vec<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A floor on what the call reads, from a page-boundary search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadFloor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<Extent>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// A call whose result a run judged void: its reason and where it is in the log, never a number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Void {
    #[serde(default)]
    pub runs: Vec<VoidRun>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// One run that judged a call void.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoidRun {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}
