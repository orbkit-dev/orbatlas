// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A manual page states facts, not how they were learned (ps4-abi ABI-141): one rule, for a
//! section of a generated page (atlas-generate's `manuals::how_learned`) and for a text of names/
//! that goes into one ([`super::faults`]).

pub const TASK: &str = "a task";
pub const DECISION: &str = "a decision";
pub const METHOD: &str = "a method";
pub const ADDRESS: &str = "an address";
pub const NID: &str = "the NID";
pub const RUN: &str = "a run";
pub const FIRMWARE: &str = "a firmware";

/// The function a page is of, as far as the rule reads it.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    pub nid: &'a str,
    /// The library, or the page's LIBRARY section, which names it.
    pub library: &'a str,
}

/// The words that say which method a text means, before `method`: a thing the function works with
/// or on (`compression method`), not how a fact was learned. Every other `method` is refused.
pub const NAMED_METHODS: &[&str] = &[
    "access",
    "allocation",
    "authentication",
    "blending",
    "class",
    "compression",
    "conversion",
    "decompression",
    "decryption",
    "encoding",
    "encryption",
    "filter",
    "filtering",
    "hash",
    "hashing",
    "input",
    "instance",
    "interpolation",
    "object",
    "padding",
    "payment",
    "request",
    "resampling",
    "rounding",
    "scaling",
    "sort",
    "sorting",
    "static",
    "synchronization",
    "transfer",
    "verification",
    "virtual",
];

/// Whether `word` holds a run of `n` ASCII digits starting at byte `at`.
fn digits(word: &[u8], at: usize, n: usize) -> bool {
    word.len() >= at + n && word[at..at + n].iter().all(u8::is_ascii_digit)
}

/// Whether `w`, in section `name`, is a value an errno-wrapper returns, `0x80020016`: ERRORS writes
/// each of its errors so (decision-17), a value, not an address.
fn sce_error(name: &str, w: &str) -> bool {
    name == "ERRORS"
        && w.len() == 10
        && (w.starts_with("0x8") || w.starts_with("0X8"))
        && w[3..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Each way `body`, in the page's section `name`, says how a fact was learned, as (what, the words
/// that say it): a task, a decision, a method, an address, the NID outside LIBRARY, a run, a
/// firmware outside HISTORY. `before` is the word the page writes before `body`, empty where a
/// macro's own stands there.
///
/// EVIDENCE is how each fact was learned, on purpose (ATL-34). `0x80020000`, SCE's error base, and
/// an SCE error code (`0x8` and seven hex digits, a kernel error or another facility's, such as
/// `0x80B80002`) in ERRORS are values the function returns, not addresses. A hexadecimal number is
/// an address where the words before it place something there (`at 0x690`, `address 0x690`);
/// elsewhere it is a value a description may give, such as a size (`0x28 bytes`). A version is a
/// firmware after that word; elsewhere it is behaviour a description may state, such as what a
/// function does for a program of SDK 3.00. On a page of an HTTP library a method is the
/// request's, such as GET, and one of [`NAMED_METHODS`] says which method it is, such as an input
/// method, how a person types a text. A date alone is behaviour, such as the first day a clock counts from; a run's name goes on after its date.
pub fn how_learned(
    name: &str,
    body: &str,
    before: &str,
    page: &Page,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if name == "EVIDENCE" {
        return out;
    }
    let named = |before: &str| NAMED_METHODS.iter().any(|m| before.eq_ignore_ascii_case(m));
    let http = page.library.contains("libSceHttp");
    let mut before = before;
    for word in body
        .split(|c: char| c.is_whitespace() || "\"(),;:".contains(c))
        .filter(|w| !w.is_empty())
    {
        let w = word.trim_end_matches('.');
        let b = w.as_bytes();
        let lower = w.to_ascii_lowercase();
        let what = if w.starts_with("ABI-") && digits(b, 4, 1) {
            Some(TASK)
        } else if w.starts_with("decision-") && digits(b, 9, 1) {
            Some(DECISION)
        } else if lower.starts_with("method") && !http && !named(before) {
            Some(METHOD)
        } else if lower.starts_with("0x")
            && ["at", "address"]
                .iter()
                .any(|p| before.eq_ignore_ascii_case(p))
            && w != "0x80020000"
            && !sce_error(name, w)
        {
            Some(ADDRESS)
        } else if name != "LIBRARY" && !w.is_empty() && w == page.nid {
            Some(NID)
        } else if digits(b, 0, 4)
            && b.get(4) == Some(&b'-')
            && digits(b, 5, 2)
            && w.matches('-').count() > 2
        {
            Some(RUN)
        } else if name != "HISTORY"
            && before.eq_ignore_ascii_case("firmware")
            && b.iter().position(|&c| c == b'.').is_some_and(|dot| {
                (1..=2).contains(&dot) && digits(b, 0, dot) && digits(b, dot + 1, 2)
            })
        {
            Some(FIRMWARE)
        } else {
            None
        };
        if let Some(what) = what {
            // The word before is what makes a number an address and a version a firmware.
            let words = match what {
                ADDRESS | FIRMWARE => format!("{before} {w}"),
                _ => w.to_string(),
            };
            out.push((what, words));
        }
        before = word;
    }
    out
}
