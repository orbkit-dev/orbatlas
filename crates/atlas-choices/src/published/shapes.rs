// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What is known by its shape and never published (ps4-abi decision-34): a listing's lines,
//! Ghidra's names, instruction bytes, a host's path, a raw capture's line and FreeBSD's prose. One
//! recognizer each, for a generated file (atlas-generate's `site::leaks`) and for a text of names/
//! ([`super::faults`]).

use std::collections::HashSet;
use std::path::Path;

pub const DISASSEMBLY: &str = "disassembly";
pub const GHIDRA_C: &str = "Ghidra's C";
pub const INSTRUCTION_BYTES: &str = "instruction bytes";
pub const HOST_PATH: &str = "a host path";
pub const RAW_KLOG: &str = "a raw console capture";
pub const FREEBSD_TEXT: &str = "FreeBSD's page text";

/// What the recognizers are told beside the text.
pub struct Known<'a> {
    /// This host's own paths, beside those any host may hold.
    pub host: &'a [String],
    /// The text without what a console image is known to hold: a generic root such as `/tmp` in it
    /// is the console's (decision-29 point 1).
    pub masked: &'a dyn Fn(&str) -> String,
    /// Every run of [`SHINGLE`] words of the FreeBSD pages the text may not copy.
    pub freebsd: Option<&'a HashSet<Vec<String>>>,
}

/// Everything in `text` that is not published, each excerpt with its kind.
pub fn found(text: &str, known: &Known) -> Vec<(&'static str, String)> {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    [
        (DISASSEMBLY, disassembly(&tokens)),
        (GHIDRA_C, ghidra_names(text)),
        (INSTRUCTION_BYTES, instruction_bytes(&tokens, text)),
        (HOST_PATH, host_path(text, known.host, known.masked)),
        (RAW_KLOG, raw_klog(text)),
        (
            FREEBSD_TEXT,
            known
                .freebsd
                .map_or_else(Vec::new, |runs| freebsd_texts(text, runs)),
        ),
    ]
    .into_iter()
    .flat_map(|(kind, hits)| hits.into_iter().map(move |hit| (kind, hit)))
    .collect()
}

/// How many words of a FreeBSD page in a row make a copy of its text.
pub const SHINGLE: usize = 8;

/// The words of `text` as they are compared: lowercase, letters and digits only.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Every run of [`SHINGLE`] words of `text`.
pub fn runs(text: &str) -> HashSet<Vec<String>> {
    words(text).windows(SHINGLE).map(<[_]>::to_vec).collect()
}

/// The sections of an mdoc page that hold its prose: all but NAME, LIBRARY, SYNOPSIS and SEE ALSO,
/// which hold names and prototypes a Sony page shares by being about the same call, not by copying.
pub fn prose(page: &str) -> String {
    let mut keep = true;
    let mut out = String::new();
    for line in page.lines() {
        if let Some(section) = line.strip_prefix(".Sh ") {
            let section = section.trim().trim_matches('"');
            keep = !matches!(section, "NAME" | "LIBRARY" | "SYNOPSIS" | "SEE ALSO");
        }
        if keep || line.starts_with(".Dd") || line.starts_with(".Dt") || line.starts_with(".Os") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The prose of the FreeBSD page at `path`, rendered to plain text: what [`runs`] are taken of.
pub fn page_text(path: &Path) -> Result<String, String> {
    let page = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(atlas_external::mdoc::render(&prose(&page))
        .text(80)
        .join("\n"))
}

const MNEMONICS: &[&str] = &[
    "mov", "movzx", "movsx", "movsxd", "movabs", "lea", "push", "pop", "call", "jmp", "ret",
    "test", "cmp", "add", "sub", "xor", "and", "or", "not", "neg", "shl", "shr", "sar", "imul",
    "mul", "idiv", "div", "inc", "dec", "nop", "je", "jne", "jz", "jnz", "ja", "jae", "jb", "jbe",
    "jg", "jge", "jl", "jle", "js", "jns", "cmove", "cmovne", "cmovz", "cmovnz", "sete", "setne",
    "syscall", "leave", "cdqe", "cqo", "movaps", "movups", "vmovaps", "vmovups", "movdqa",
    "movdqu", "pxor", "xorps", "ud2", "int3", "endbr64", "hlt",
];
const BARE: &[&str] = &[
    "ret", "leave", "nop", "syscall", "ud2", "int3", "endbr64", "hlt", "cdqe", "cqo",
];
const REGISTERS: &[&str] = &[
    "rax", "rbx", "rcx", "rdx", "rsi", "rdi", "rbp", "rsp", "eax", "ebx", "ecx", "edx", "esi",
    "edi", "ebp", "esp", "ax", "bx", "cx", "dx", "si", "di", "al", "bl", "cl", "dl", "sil", "dil",
    "rip",
];

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// A listing address (`0x149e0` or bare `149e0` with a digit), optionally quoted or colon-delimited.
fn is_address(token: &str) -> bool {
    // A semicolon separates prose clauses, not an address from its instruction. In particular,
    // an SDK gate's "in <function>; <branch> <bound>" is no listing address column.
    let t = token.trim_matches([
        ':', '(', ')', '[', ']', '{', '}', '"', '\'', '`', '“', '”', '‘', '’',
    ]);
    match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        Some(h) => h.len() >= 3 && is_hex(h),
        None => t.len() >= 4 && is_hex(t) && t.chars().any(|c| c.is_ascii_digit()),
    }
}

fn is_register(token: &str) -> bool {
    let t = token.to_ascii_lowercase();
    REGISTERS.contains(&t.as_str())
        || (t.starts_with('r')
            && t[1..]
                .trim_end_matches(['d', 'w', 'b'])
                .parse::<u8>()
                .is_ok_and(|n| (8..=15).contains(&n)))
        || t.strip_prefix("xmm")
            .or_else(|| t.strip_prefix("ymm"))
            .or_else(|| t.strip_prefix("zmm"))
            .is_some_and(|n| n.parse::<u8>().is_ok())
}

fn operand_number(word: &str) -> bool {
    let word = word.trim_start_matches(['+', '-']);
    word.strip_prefix("0x")
        .or_else(|| word.strip_prefix("0X"))
        .is_some_and(is_hex)
        || (!word.is_empty() && word.chars().all(|c| c.is_ascii_digit()))
}

fn operand_space(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) {
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
}

fn operand_word(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) -> String {
    let mut word = String::new();
    while chars
        .peek()
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
    {
        word.push(chars.next().unwrap());
    }
    word
}

/// Punctuation can close a quoted listing or end a prose sentence, but cannot turn `100%`
/// into an operand. Commas are handled separately by the operand-list grammar.
fn operand_end(c: char) -> bool {
    c.is_whitespace()
        || [
            ',', ';', '.', ':', ')', ']', '}', '!', '?', '"', '\'', '`', '“', '”', '‘', '’', '…',
            '。',
        ]
        .contains(&c)
}

fn is_segment(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "cs" | "ds" | "es" | "fs" | "gs" | "ss"
    )
}

fn is_memory_size(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "qword" | "dword" | "word" | "byte" | "xmmword" | "ymmword" | "zmmword"
    )
}

/// Intel memory: an optional size/PTR and segment, then brackets or a segmented displacement.
/// Segment overrides may also occur inside brackets. Keep the existing size-only and `[` prefixes.
fn intel_memory(
    chars: &mut std::iter::Peekable<impl Iterator<Item = char>>,
    first: &str,
) -> Option<()> {
    let sized = is_memory_size(first);
    let mut word = first.to_owned();
    if sized {
        operand_space(chars);
        word = operand_word(chars);
        if word.eq_ignore_ascii_case("ptr") {
            operand_space(chars);
            word = operand_word(chars);
        }
    }
    operand_space(chars);
    let segmented = is_segment(&word) && chars.peek() == Some(&':');
    if segmented {
        chars.next();
        operand_space(chars);
        if matches!(chars.peek(), Some('+' | '-')) {
            chars.next();
        }
        word = operand_word(chars);
        // A segment qualifies an absolute displacement or memory symbol without brackets too.
        if !word.is_empty() {
            return Some(());
        }
    }
    word.is_empty().then_some(())?;
    if chars.peek() != Some(&'[') {
        return (sized && !segmented).then_some(());
    }
    chars.next();
    operand_space(chars);
    // A bare opening bracket was already recognized as a truncated memory operand.
    if chars.peek().is_none_or(|c| operand_end(*c)) {
        return Some(());
    }
    let mut first_term = true;
    loop {
        operand_space(chars);
        if matches!(chars.peek(), Some('+' | '-')) {
            chars.next();
            operand_space(chars);
        }
        let mut term = operand_word(chars);
        operand_space(chars);
        if first_term && is_segment(&term) && chars.peek() == Some(&':') {
            chars.next();
            operand_space(chars);
            if matches!(chars.peek(), Some('+' | '-')) {
                chars.next();
                operand_space(chars);
            }
            term = operand_word(chars);
            operand_space(chars);
        }
        first_term = false;
        // Inside brackets an identifier is a memory symbol, rather than a bare prose word.
        (!term.is_empty()).then_some(())?;
        if chars.peek() == Some(&'*') {
            chars.next();
            operand_space(chars);
            let factor = operand_word(chars);
            let scale = |word: &str| {
                word.strip_prefix("0x")
                    .or_else(|| word.strip_prefix("0X"))
                    .map_or_else(|| word.parse::<u8>(), |hex| u8::from_str_radix(hex, 16))
                    .is_ok_and(|n| matches!(n, 1 | 2 | 4 | 8))
            };
            ((is_register(&term) && scale(&factor)) || (scale(&term) && is_register(&factor)))
                .then_some(())?;
            operand_space(chars);
        }
        match chars.peek() {
            Some(']') => {
                chars.next();
                return Some(());
            }
            Some('+' | '-') => {}
            _ => return None,
        }
    }
}

struct ListingOperand {
    data: bool,
    explicit_att: bool,
    explicit_hex: bool,
}

/// Parse one operand and retain the evidence contributed by that operand alone.
/// Plain numbers alone cannot distinguish Intel immediates from AT&T absolute addresses.
fn listing_operand(
    chars: &mut std::iter::Peekable<impl Iterator<Item = char>>,
    att: bool,
) -> Option<ListingOperand> {
    operand_space(chars);
    let mut explicit_att = false;
    if att && chars.peek() == Some(&'*') {
        chars.next();
        explicit_att = true;
    }
    let sigil = match chars.peek() {
        Some('%' | '$') if att => chars.next(),
        _ => None,
    };
    explicit_att |= sigil.is_some();
    let sign = matches!(chars.peek(), Some('+' | '-'));
    if sign {
        chars.next();
    }
    let word = operand_word(chars);
    let register = !sign && is_register(&word);
    let number = operand_number(&word);
    let data = if sigil == Some('%') {
        register.then_some(true)?
    } else if sigil == Some('$') {
        number.then_some(false)?
    } else if !att && !sign && (word.is_empty() || is_memory_size(&word) || is_segment(&word)) {
        intel_memory(chars, &word)?;
        true
    } else if att && chars.peek() == Some(&'(') {
        explicit_att = true;
        chars.next();
        // disp(base,index,scale): the commas here belong to memory, not the operand list.
        for field in 0..3 {
            operand_space(chars);
            if field < 2 && chars.peek() == Some(&'%') {
                chars.next();
                is_register(&operand_word(chars)).then_some(())?;
            } else if field == 2 {
                matches!(operand_word(chars).as_str(), "1" | "2" | "4" | "8").then_some(())?;
            } else if field == 1 || chars.peek() != Some(&',') {
                return None;
            }
            operand_space(chars);
            match chars.next() {
                Some(')') => break,
                Some(',') if field < 2 => {}
                _ => return None,
            }
        }
        true
    } else if !att && register {
        true
    } else {
        number.then_some(att)?
    };
    chars
        .peek()
        .is_none_or(|c| operand_end(*c))
        .then_some(ListingOperand {
            data,
            explicit_att,
            explicit_hex: number && (word.starts_with("0x") || word.starts_with("0X")),
        })
}

/// Operands form a comma-separated list in one syntax. Prose or sentence punctuation ends
/// the candidate; only already parsed operands may establish that it was a listing.
fn is_operand_list(tokens: &[&str], mnemonic: &str, has_bytes: bool) -> bool {
    [false, true].into_iter().any(|att| {
        let mut chars = tokens
            .iter()
            .flat_map(|t| t.chars().chain(std::iter::once(' ')))
            .peekable();
        let mut has_data = false;
        let mut explicit_att = false;
        let mut explicit_hex = false;
        let mut count = 0;
        while let Some(operand) = listing_operand(&mut chars, att) {
            has_data |= operand.data;
            explicit_att |= operand.explicit_att;
            explicit_hex |= operand.explicit_hex;
            count += 1;
            operand_space(&mut chars);
            if chars.next() != Some(',') {
                break;
            }
        }
        // A decimal target alone also occurs in English ("At depth 1024 push 1 item").
        // Direct targets need explicit hex or stronger listing syntax/bytes.
        (has_data && (!att || explicit_att))
            || (count > 0
                && (explicit_hex || explicit_att || has_bytes)
                && (matches!(mnemonic, "call" | "push") || mnemonic.starts_with('j')))
    })
}

/// Each instruction line of a listing: an address, perhaps its bytes, a mnemonic and an operand.
fn disassembly(tokens: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..tokens.len() {
        if !is_address(tokens[i]) {
            continue;
        }
        let mut j = i + 1;
        while j < tokens.len() && tokens[j].len() == 2 && is_hex(tokens[j]) {
            j += 1;
        }
        let Some(m) = tokens.get(j).map(|m| {
            m.trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase()
        }) else {
            continue;
        };
        if !MNEMONICS.contains(&m.as_str()) {
            continue;
        }
        if BARE.contains(&m.as_str()) || is_operand_list(&tokens[j + 1..], &m, j > i + 1) {
            out.push(tokens[i..(j + 2).min(tokens.len())].join(" "));
        }
    }
    out
}

/// Ghidra's names for what it could not name: `FUN_00101a20`, `uVar1`, `param_2`, `local_18`,
/// `undefined8`, `CONCAT44`, `unaff_RBX`, `in_RAX`; the first of [`ghidra_names`].
pub fn ghidra(text: &str) -> Option<String> {
    ghidra_names(text).into_iter().next()
}

/// This project's name of a function by its address, `fn_101a20`: the evidence says it on
/// purpose, and no declaration has it for a name.
pub fn address_name(word: &str) -> bool {
    word.strip_prefix("fn_")
        .is_some_and(|s| s.len() >= 3 && is_hex(s) && s.contains(|c: char| c.is_ascii_digit()))
}

/// Every name of `text` that the decompiler made up, in order, each once.
pub fn ghidra_names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let ident = |c: char| c.is_ascii_alphanumeric() || c == '_';
    for word in text.split(|c: char| !ident(c)).filter(|w| !w.is_empty()) {
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        let hex = |s: &str| s.len() >= 2 && is_hex(s);
        let hit = ["FUN_", "DAT_", "LAB_", "PTR_", "SUB_"]
            .iter()
            .any(|p| word.strip_prefix(p).is_some_and(hex))
            || word.strip_prefix("param_").is_some_and(digits)
            || word
                .strip_prefix("local_")
                .is_some_and(|s| !s.is_empty() && is_hex(s))
            || word.find("Stack_").is_some_and(|at| {
                !word[..at].is_empty()
                    && word[..at].chars().all(|c| c.is_ascii_lowercase())
                    && !word[at + 6..].is_empty()
                    && is_hex(&word[at + 6..])
            })
            || word
                .strip_prefix("undefined")
                .is_some_and(|n| matches!(n, "1" | "2" | "4" | "8"))
            || ["CONCAT", "ZEXT", "SEXT"].iter().any(|p| {
                word.strip_prefix(p)
                    .is_some_and(|n| n.len() == 2 && digits(n))
            })
            || word.starts_with("unaff_")
            || word.starts_with("extraout_")
            || word.strip_prefix("in_").is_some_and(|r| {
                r.len() >= 2
                    && r.chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            })
            || word.find("Var").is_some_and(|at| {
                let (head, n) = (&word[..at], &word[at + 3..]);
                let head_ok = head.char_indices().last().is_some_and(|(k, last)| {
                    let lower = &head[..k];
                    lower.chars().all(|c| c.is_ascii_lowercase())
                        && (last.is_ascii_lowercase()
                            || (last.is_ascii_uppercase() && !lower.is_empty()))
                });
                head_ok && digits(n)
            });
        if hit && !out.iter().any(|w| w == word) {
            out.push(word.to_string());
        }
    }
    out
}

/// Bytes as a dump prints them: each run of eight or more two-digit hex tokens in a row, or of
/// four or more of `\x48\x89…`.
fn instruction_bytes(tokens: &[&str], text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 0..=tokens.len() {
        let byte = tokens.get(i).is_some_and(|t| {
            let t = t.trim_end_matches(',');
            let t = t.strip_prefix("0x").unwrap_or(t);
            t.len() == 2 && is_hex(t)
        });
        if !byte {
            if i - from >= 8 {
                out.push(tokens[from..i].join(" "));
            }
            from = i + 1;
        }
    }
    let b = text.as_bytes();
    let escaped = |s: usize| {
        s + 3 < b.len()
            && b[s] == b'\\'
            && b[s + 1] == b'x'
            && b[s + 2].is_ascii_hexdigit()
            && b[s + 3].is_ascii_hexdigit()
    };
    let mut at = 0;
    while at < b.len() {
        let mut end = at;
        while escaped(end) {
            end += 4;
        }
        if end - at >= 16 {
            out.push(text[at..end].to_string());
        }
        at = end.max(at + 1);
    }
    out
}

/// The paths any host may hold: a path under one of these is a host's.
const GENERIC_HOST: &[&str] = &[
    "/Users/",
    "/home/",
    "/private/var/",
    "/var/folders/",
    "/tmp/",
    "~/",
    "C:\\Users",
];

/// Every path of `text` under one of `needles`, each to the next whitespace, those of an earlier
/// needle first and none inside another.
fn paths_under(text: &str, needles: &[&str]) -> Vec<String> {
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for needle in needles {
        for (at, _) in text.match_indices(needle) {
            if found.iter().any(|f| f.contains(&at)) {
                continue;
            }
            let end = text[at..]
                .find(char::is_whitespace)
                .map_or(text.len(), |e| at + e);
            found.push(at..end);
        }
    }
    found.into_iter().map(|f| text[f].to_string()).collect()
}

/// Each path on some host, or on this one (`host`). What `masked` takes out of the text, the strings
/// read from console images, is held only to paths that identify this host: a generic root shared
/// with the console cannot identify a host leak (decision-29 point 1). Every other text is held to
/// all paths.
fn host_path(text: &str, host: &[String], masked: &dyn Fn(&str) -> String) -> Vec<String> {
    let (generic, own): (Vec<&str>, Vec<&str>) = host.iter().map(String::as_str).partition(|p| {
        // These roots belong to consoles too. Specific scratch directories below them, including
        // macOS's /var/folders/..., still identify the host and stay in `own`.
        matches!(p.trim_end_matches('/'), "/tmp" | "/var" | "/var/tmp")
    });
    let mut roots: Vec<&str> = GENERIC_HOST.to_vec();
    roots.extend(&generic);
    let mut out = paths_under(text, &own);
    // Only where a generic needle hits.
    if roots.iter().any(|root| text.contains(root)) {
        let more = paths_under(&masked(text), &roots);
        out.extend(
            more.into_iter()
                .filter(|p| !own.iter().any(|o| p.contains(o))),
        );
    }
    out
}

/// Each line of a raw capture: `HH:MM:SS.mmm <priority>`, as the console's log prints each.
fn raw_klog(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut read = 0;
    let b = text.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let is = |i: usize, c: u8| b.get(i) == Some(&c);
    for at in 0..b.len() {
        if at < read {
            continue;
        }
        if !(d(at) && d(at + 1) && is(at + 2, b':') && d(at + 3) && d(at + 4) && is(at + 5, b':'))
            || !(d(at + 6)
                && d(at + 7)
                && is(at + 8, b'.')
                && d(at + 9)
                && d(at + 10)
                && d(at + 11))
        {
            continue;
        }
        let mut i = at + 12;
        while b.get(i).is_some_and(|c| *c == b' ' || *c == b'\t') {
            i += 1;
        }
        if !is(i, b'<') || !d(i + 1) {
            continue;
        }
        let mut j = i + 1;
        while d(j) {
            j += 1;
        }
        if is(j, b'>') {
            let end = text[at..].find('\n').map_or(text.len(), |e| at + e);
            out.push(text[at..end].to_string());
            read = end;
        }
    }
    out
}

/// Whether `text` is long enough to hold a run of [`SHINGLE`] words.
pub fn has_run(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .nth(SHINGLE - 1)
        .is_some()
}

/// Each stretch of `text` made of runs of [`SHINGLE`] words that are in `forbidden`.
pub fn freebsd_texts(text: &str, forbidden: &HashSet<Vec<String>>) -> Vec<String> {
    if forbidden.is_empty() {
        return Vec::new();
    }
    let w = words(text);
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for (at, run) in w.windows(SHINGLE).enumerate() {
        if !forbidden.contains(run) {
            continue;
        }
        match found.last_mut() {
            Some(last) if at < last.end => last.end = at + SHINGLE,
            _ => found.push(at..at + SHINGLE),
        }
    }
    found.into_iter().map(|f| w[f].join(" ")).collect()
}
