// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Variadic or not, exactly, from the prologue. ps4-abi ABI-6, ported in ps4-abi ABI-13.
//!
//! A SysV variadic function must be able to spill the whole floating-point argument area, so the
//! compiler emits `test al,al` and, on the taken side, a `movaps` of **xmm0 through xmm7**. ⚠ The
//! rule is all eight, distinctly: an `%al` test plus *any* `movaps` calls `creat` and `nanosleep`
//! variadic, and they are not. See ps4-abi ABI-6's notes for the six functions of known truth.

use std::collections::BTreeSet;

use serde_json::{json, Map, Value};

/// Far past any save area, and a stop for a scan when the symbol table gives no size. Recorded with
/// the verdict.
pub const INSTRUCTIONS: usize = 64;

const LIMIT_FIXED: &str = "this says variadic or not and NOT how many fixed parameters come before \
    the ellipsis: open and fcntl both spill all eight and both take two. ⚠ Nor is the callee-side \
    arity floor the fixed count for a variadic function — the register save area stores the integer \
    argument registers, so they are all 'used'";
const LIMIT_BUILD: &str = "this reads the prologue clang emitted for Sony's build, so it is a fact \
    about that build rather than about the declared interface. A function variadic in a header that \
    never touches its varargs could in principle compile without a save area; no instance was found \
    and none was looked for";

/// What the scan saw. `test_al` and `spilled` are kept apart from the verdict on purpose: a
/// function with the test and three spills is the case the naive rule gets wrong, and a reader has
/// to see that it was the discriminator that decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub value: bool,
    pub test_al: bool,
    /// Every distinct xmm register seen going to memory inside the window, by number.
    pub spilled: BTreeSet<u8>,
    pub instructions: usize,
    /// The window's byte bound, when the symbol table gave one.
    pub bytes: Option<u64>,
}

fn is_test_al(text: &str) -> bool {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|w| !w.is_empty())
        .collect();
    words == ["test", "al", "al"]
}

/// The register a `movaps`/`vmovaps` stores to memory, when that is what `text` is. Intel syntax,
/// destination first: `vmovaps [rbp-0xd0],xmm0`. A load (`movaps xmm0,[…]`) is not a spill.
fn spilled_register(text: &str) -> Option<u8> {
    let rest = text
        .strip_prefix("vmovaps")
        .or_else(|| text.strip_prefix("movaps"))?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start().strip_prefix('[')?;
    let (inside, after) = rest.split_once(']')?;
    if inside.contains('[') {
        return None;
    }
    let register = after.trim_start().strip_prefix(',')?.trim();
    let n = register.strip_prefix("xmm")?;
    match n.as_bytes() {
        [d @ b'0'..=b'7'] => Some(d - b'0'),
        _ => None,
    }
}

/// The verdict over a listing of `(address, text)` from `start`, bounded by `size` bytes when the
/// symbol table gives one and by `insns` instructions always.
pub fn scan<'a>(
    listing: impl IntoIterator<Item = (u64, &'a str)>,
    start: u64,
    size: Option<u64>,
    insns: usize,
) -> Scan {
    let end = size.filter(|s| *s > 0).map(|s| start + s);
    let mut test_al = false;
    let mut spilled = BTreeSet::new();
    let mut counted = 0;
    for (address, text) in listing {
        if address < start || end.is_some_and(|e| address >= e) || counted >= insns {
            break;
        }
        counted += 1;
        test_al |= is_test_al(text);
        spilled.extend(spilled_register(text));
    }
    Scan {
        value: test_al && spilled.len() == 8,
        test_al,
        spilled,
        instructions: counted,
        bytes: size.filter(|s| *s > 0),
    }
}

/// The `variadic` object for `measured/`, and the two limits for `not_established`.
pub fn measured_record(scan: &Scan) -> (Map<String, Value>, [(&'static str, &'static str); 2]) {
    let bytes = scan
        .bytes
        .map_or_else(String::new, |b| format!(" / {b} byte(s)"));
    let method = format!(
        "prologue read with atlas-probe's disassembler: `test al,al` present AND all eight of \
         xmm0..xmm7 spilled distinctly by movaps/vmovaps within the first {} instruction(s){bytes} \
         of the function. ⚠ The naive form — an %al test plus any movaps — calls creat and \
         nanosleep variadic and is not this rule",
        scan.instructions
    );
    let mut record = Map::new();
    record.insert("value".into(), json!(scan.value));
    record.insert("method".into(), json!(method));
    (
        record,
        [
            ("variadic_fixed_count", LIMIT_FIXED),
            ("variadic_scope", LIMIT_BUILD),
        ],
    )
}
