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

/// What a user id the harness printed is written as in a cut klog, in a dump and in a run's record
/// (decision-14, docs/klog-cut.md). In a dump it stands for four bytes of unknown value.
pub const USER_TOKEN: &str = "<user>";

/// A dump that may hold masked user ids ([`USER_TOKEN`]), read back: each byte, `None` for the
/// four bytes a token stands for. Any other word that is not two hex digits is refused.
pub fn parse_dump(s: &str) -> Option<Vec<Option<u8>>> {
    let mut out = Vec::new();
    for word in s.split_whitespace() {
        if word == USER_TOKEN {
            out.extend([None; 4]);
        } else {
            out.push(Some(hex8(word)?));
        }
    }
    Some(out)
}

/// A dump as [`parse_dump`] reads it: two hex digits a byte, [`USER_TOKEN`] for each four masked
/// bytes.
pub fn dump_string(bytes: &[Option<u8>]) -> String {
    let mut words = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            Some(b) => {
                words.push(format!("{b:02x}"));
                i += 1;
            }
            None => {
                words.push(USER_TOKEN.to_string());
                i += 4;
            }
        }
    }
    words.join(" ")
}

/// `line` with every user id written as text replaced by [`USER_TOKEN`], by the cut's text rules
/// and nothing else (decision-14, docs/klog-cut.md):
///
/// 1. the number right after the words `user id `: decimal digits, or `0x` and hex digits. A
///    negative number (-1, no user) is not one.
/// 2. the hex digits right after `userId = `, as the console's shell prints the active user.
///
/// A text already masked is its own mask.
pub fn mask_text(line: &str) -> String {
    let id = mask_after(line, "user id ", |rest| match rest.strip_prefix("0x") {
        Some(hex) => match hex.bytes().take_while(u8::is_ascii_hexdigit).count() {
            0 => 0,
            n => n + 2,
        },
        None => rest.bytes().take_while(u8::is_ascii_digit).count(),
    });
    mask_after(&id, "userId = ", |rest| {
        rest.bytes().take_while(u8::is_ascii_hexdigit).count()
    })
}

/// `line` with the first `len(rest)` bytes after each `words` replaced by [`USER_TOKEN`], where
/// that is not 0.
fn mask_after(line: &str, words: &str, len: impl Fn(&str) -> usize) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(words) {
        let after = &rest[i + words.len()..];
        let n = len(after);
        out.push_str(&rest[..i + words.len()]);
        if n > 0 {
            out.push_str(USER_TOKEN);
        }
        rest = &after[n..];
    }
    out.push_str(rest);
    out
}

/// Whether `text` holds a user id the text rules of [`mask_text`] mask, in any line.
pub fn holds_user_id(text: &str) -> bool {
    text.lines().any(|l| mask_text(l) != l)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// decision-14: a dump reads `<user>` as four masked bytes and writes them back as it read
    /// them; the control: any other word that is not two hex digits is refused.
    #[test]
    fn a_dump_holds_hex_bytes_and_masked_user_ids_only() {
        let text = "<user> ff ff ff ff aa";
        let bytes = parse_dump(text).expect("a masked dump");
        assert_eq!(9, bytes.len());
        assert_eq!([None; 4], bytes[..4]);
        assert_eq!(Some(0xaa), bytes[8]);
        assert_eq!(text, dump_string(&bytes));
        assert_eq!(
            Some(vec![Some(0xc7), Some(0xaf)]),
            parse_dump("c7 af"),
            "the control: hex alone"
        );
        for bad in ["<usr> ff", "<USER>", "zz", "c7af", "<user>ff"] {
            assert_eq!(None, parse_dump(bad), "{bad}");
        }
        assert_eq!(
            None,
            parse_hex_string("<user> ff"),
            "a plain hex dump holds no token"
        );
    }

    /// decision-14's text rules: the number after `user id ` (decimal or 0x), the hex after
    /// `userId = `, and nothing else; a masked text is its own mask.
    #[test]
    fn the_text_rules_mask_the_id_and_nothing_else() {
        for (raw, masked) in [
            (
                "scePadInit rc 0x00000000, user id 1592597760, handle 1592597760",
                "scePadInit rc 0x00000000, user id <user>, handle 1592597760",
            ),
            ("user id 0x5eed1d00", "user id <user>"),
            (
                "ActiveUserChanged : From : [BLUE(userId = 5eed1d00)]",
                "ActiveUserChanged : From : [BLUE(userId = <user>)]",
            ),
        ] {
            assert_eq!(masked, mask_text(raw));
            assert_eq!(masked, mask_text(masked), "its own mask");
            assert!(holds_user_id(raw) && !holds_user_id(masked));
        }
        // The controls: no user, prose, a handle and an rc are kept.
        for kept in [
            "user id -1, handle -1",
            "a non-sentinel user id (not -1), and a handle > 0",
            "rc 0x80960002, handle 63046912",
            "userId = -1",
        ] {
            assert_eq!(kept, mask_text(kept));
            assert!(!holds_user_id(kept));
        }
    }
}
