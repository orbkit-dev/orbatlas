// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Parameter name hints from Sony's own log strings (ps4-abi ABI-42). A caller that logs around a call often
//! passes the same value to the log as to the function, under a word: `mode=%d`. When the value a
//! format specifier consumes is the value the caller passed at position N of the function, in the
//! same run, the word before that specifier is a hint for parameter N.
//!
//! ⚠ A hint is evidence for a person, never a name: it reaches `names/` only when somebody accepts it
//! in the TUI, and then with its source in the parameter's note (ps4-abi decision-1).

use atlas_probe::CallSeen;

const INT_ARGS: usize = 6;

/// One tie: `word` names parameter `position` of the function called at `call_at`, because the
/// log call at `log_at` passed the same value under that word in `string`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hint {
    pub position: usize,
    pub word: String,
    pub string: String,
    pub log_at: u64,
    pub call_at: u64,
}

/// Each integer conversion of a printf-style format, in the order it consumes arguments, with the
/// word written just before it (`mode=%d`, `mode: %d`, `mode %d`), if any. A float conversion
/// consumes a vector register and is skipped; `*` consumes an integer of its own.
pub fn conversions(format: &str) -> Vec<Option<String>> {
    let bytes = format.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // Where the text a word may come from begins: past the previous conversion.
    let mut from = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        if bytes.get(i) == Some(&b'%') {
            i += 1;
            from = i;
            continue;
        }
        // Flags, width, precision and length, then the conversion.
        while let Some(&b) = bytes.get(i) {
            match b {
                b'*' => {
                    out.push(None);
                    i += 1;
                }
                b'-'
                | b'+'
                | b' '
                | b'#'
                | b'0'..=b'9'
                | b'.'
                | b'h'
                | b'l'
                | b'j'
                | b'z'
                | b't'
                | b'L'
                | b'q' => i += 1,
                _ => break,
            }
        }
        let Some(&conversion) = bytes.get(i) else {
            break;
        };
        i += 1;
        let word = word_before(&format[from..start]);
        from = i;
        if matches!(
            conversion,
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' | b'a' | b'A'
        ) {
            continue;
        }
        out.push(word);
    }
    out
}

/// The identifier just before a conversion, past a `=`, a `:` or spaces and an optional `0x`.
fn word_before(text: &str) -> Option<String> {
    let t = text.trim_end();
    let t = t.strip_suffix("0x").unwrap_or(t).trim_end();
    let t = t
        .strip_suffix('=')
        .or_else(|| t.strip_suffix(':'))
        .unwrap_or(t)
        .trim_end();
    let word: String = t
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let word = word.trim_start_matches(|c: char| c.is_ascii_digit());
    (word.len() >= 2 && word.chars().any(|c| c.is_ascii_alphabetic())).then(|| word.to_string())
}

/// Whether two calls passing `value` says anything: zero, small constants, the probe's clobber
/// markers and anything else every run carries do not.
fn distinctive(value: u64) -> bool {
    value > 0xffff && (value & !0xff) != 0x0000_5ecc_cccc_cc00 && value != u64::MAX
}

/// Every hint `calls` — one run of one caller — gives for the call at `call_at` of the function
/// named `name`. Only a log call whose format mentions `name` counts, and only a conversion whose
/// value is the one the call passed at some position.
pub fn tie(calls: &[CallSeen], call_at: u64, name: &str) -> Vec<Hint> {
    let Some(target) = calls.iter().find(|c| c.at == call_at) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for log in calls.iter().filter(|c| c.at != call_at) {
        for (fmt_pos, format) in log.strings.iter().enumerate() {
            let Some(format) = format.as_deref().filter(|f| mentions(f, name)) else {
                continue;
            };
            for (k, word) in conversions(format).into_iter().enumerate() {
                let Some(word) = word else { continue };
                let Some(&value) = log.values.get(fmt_pos + 1 + k) else {
                    break;
                };
                if !distinctive(value) {
                    continue;
                }
                for position in (0..INT_ARGS).filter(|&p| target.values[p] == value) {
                    out.push(Hint {
                        position,
                        word: word.clone(),
                        string: format.to_string(),
                        log_at: log.at,
                        call_at,
                    });
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Whether `text` names `name` as a whole word. A name without the `sce` prefix — `access`,
/// `close` — is an English word too, and counts only as a call: `close(`, `close (`.
pub fn mentions(text: &str, name: &str) -> bool {
    let called = !name.starts_with("sce");
    text.match_indices(name).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let rest = &text[i + name.len()..];
        let after = rest.chars().next();
        !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            && !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            && (!called || rest.trim_start().starts_with('('))
    })
}

/// Every printable, NUL-terminated run of at least eight bytes in `bytes`, with its file offset.
fn strings_in(bytes: &[u8]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\t' | 0x20..=0x7e => {
                start.get_or_insert(i);
            }
            0 => {
                if let Some(s) = start.take() {
                    if i - s >= 8 {
                        out.push((s, String::from_utf8_lossy(&bytes[s..i]).into_owned()));
                    }
                }
            }
            _ => start = None,
        }
    }
    out
}

/// How a caller is run for its hints: with the calls it makes, and up to the first read of a word a
/// relocation left unknown (atl-107.79), so that no hint rests on what the file has there.
pub fn config(import_return: atlas_probe::ImportReturn) -> atlas_probe::ProbeConfig {
    atlas_probe::ProbeConfig {
        import_return,
        trace_calls: true,
        stop_at_unapplied: true,
        ..Default::default()
    }
}

/// What one image shows about the functions `known` names (nid → name): the strings that mention
/// each, with the words beside their conversions, and the hints its callers tie (ps4-abi ABI-42).
pub fn scan_image(
    library: &str,
    known: &std::collections::BTreeMap<String, String>,
    label: &str,
    raw: &[u8],
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    use serde_json::{json, Map, Value};
    use std::collections::{BTreeMap, BTreeSet};
    let elf = atlas_image::sce::unwrap_self(raw.to_vec())?;
    let strings = strings_in(&elf);
    let mut out: Map<String, Value> = Map::new();
    let mut named: BTreeSet<&str> = BTreeSet::new();
    for (nid, name) in known {
        let found: Vec<Value> = strings
            .iter()
            .filter(|(_, s)| mentions(s, name))
            .map(|(offset, s)| {
                json!({"image": label, "offset": format!("{offset:#x}"), "string": s,
                       "words": conversions(s).into_iter().flatten().collect::<Vec<_>>()})
            })
            .collect();
        if !found.is_empty() {
            named.insert(nid.as_str());
            out.insert(
                nid.clone(),
                json!({"name": name, "strings": found, "hints": []}),
            );
        }
    }
    if named.is_empty() {
        return Ok(out);
    }
    let image = atlas_image::callsites::Image::parse(&elf)?;
    let wanted: BTreeSet<usize> = image
        .imports
        .iter()
        .enumerate()
        .filter(|(_, e)| e.library.as_deref() == Some(library) && named.contains(e.nid.as_str()))
        .map(|(i, _)| i)
        .collect();
    let mut by_function: BTreeMap<u64, Vec<(String, u64)>> = BTreeMap::new();
    for s in image.sites(&wanted) {
        if s.class != atlas_image::callsites::Class::Call {
            continue;
        }
        if let Some(f) = s.function {
            by_function
                .entry(f.0)
                .or_default()
                .push((image.imports[s.import].nid.clone(), s.at));
        }
    }
    // ATL-66.3: a PS5 caller mapped with PS5's loader; anything else with PS4's, as before.
    let spec = match atlas_image::sce::platform(&elf) {
        Ok(p) => p.load_spec(),
        Err(_) => atlas_image::sce::load_spec(),
    };
    let module = atlas_probe::Module::parse_with(&elf, &spec).map_err(|e| e.to_string())?;
    let mut prober = atlas_probe::Prober::new(&module);
    for (function, sites) in by_function {
        for import_return in [
            atlas_probe::ImportReturn::Placeholder,
            atlas_probe::ImportReturn::Zero,
            atlas_probe::ImportReturn::Negative,
        ] {
            let Ok(sig) = prober.probe(function, &config(import_return)) else {
                continue;
            };
            for (nid, at) in &sites {
                let name = &known[nid];
                for h in tie(&sig.calls, *at, name) {
                    let entry = &mut out[nid.as_str()]["hints"];
                    let hint = json!({
                        "position": h.position, "word": h.word, "string": h.string,
                        "image": label, "function": format!("fn_{function:x}"),
                        "log_at": format!("{:#x}", h.log_at), "call_at": format!("{:#x}", h.call_at),
                    });
                    if let Some(list) = entry.as_array_mut().filter(|l| !l.contains(&hint)) {
                        list.push(hint);
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_name_the_word_before_each_integer_specifier() {
        let got = conversions("sceFoo error! mode=%d ret=0x%08x ratio=%f count: %zu %s");
        assert_eq!(
            got,
            vec![
                Some("mode".to_string()),
                Some("ret".to_string()),
                Some("count".to_string()),
                None
            ]
        );
        assert_eq!(
            conversions("100%% done %*d"),
            vec![None, Some("done".to_string())]
        );
    }

    #[test]
    fn a_name_is_mentioned_only_as_a_whole_word() {
        assert!(mentions("sceFoo() failed", "sceFoo"));
        assert!(!mentions("sceFooBar failed", "sceFoo"));
        assert!(!mentions("_sceFoo failed", "sceFoo"));
        assert!(mentions("close() socket %d failed", "close"));
        assert!(!mentions("to close %s at line %i", "close"));
    }
}
