// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decomp's printed markup, read: tokens, their addresses, and what a load said.

use super::*;

/// `name` as a C identifier, which `map addr` parses it as: an unnamed import's NID holds `-` and
/// `+`, each written `_` (ps4-abi ABI-82).
pub fn identifier(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() || out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

pub(super) fn warnings_in(out: &str) -> impl Iterator<Item = String> + '_ {
    out.lines()
        .filter(|l| l.starts_with("WARNING"))
        .map(str::to_string)
}

/// `Function <name>: 0x<address>`, as `lo fu` and `load addr` print it.
pub(super) fn loaded(out: &str) -> Option<(String, u64)> {
    out.lines().find_map(|l| {
        let rest = l.strip_prefix("Function ")?;
        let (name, at) = rest.rsplit_once(": 0x")?;
        Some((name.to_string(), u64::from_str_radix(at.trim(), 16).ok()?))
    })
}

pub(super) fn loaded_at(out: &str) -> Option<u64> {
    loaded(out).map(|(_, a)| a)
}

pub(super) fn loaded_name(out: &str) -> Option<String> {
    loaded(out).map(|(n, _)| n)
}

/// Address → name of every `<symbol>` of the XML [`atlas_image::ghidra_image::binary_image`] writes.
pub(crate) fn symbols(xml: &str) -> BTreeMap<u64, String> {
    xml.lines()
        .filter_map(|l| {
            let rest = l.strip_prefix("<symbol ")?;
            let at = rest.split("offset=\"0x").nth(1)?.split('"').next()?;
            let name = rest.split("name=\"").nth(1)?.split('"').next()?;
            Some((u64::from_str_radix(at, 16).ok()?, unescape(name)))
        })
        .collect()
}

/// `xml` with the `<symbol>` at each address of `names` given that name instead.
pub(crate) fn rename_symbols(xml: &str, names: &BTreeMap<u64, String>) -> String {
    let mut out = String::with_capacity(xml.len() + 32 * names.len());
    for line in xml.split_inclusive('\n') {
        let renamed = symbols(line)
            .into_iter()
            .next()
            .and_then(|(at, _)| names.get(&at))
            .and_then(|new| {
                let (head, rest) = line.split_once("name=\"")?;
                Some((head, new, rest.split_once('"')?.1))
            });
        match renamed {
            Some((head, new, tail)) => {
                out.extend([head, "name=\"", &escape(new), "\"", tail]);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// `s` as an attribute holds it; [`unescape`] reads it back.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(super) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let entity = &rest[1..end];
        let c = match entity {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            e => e
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| e.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The tokens of `print C xml`'s markup: the text of every element holding only text, and a break
/// for every `<break>`, without the breaks before the first token and after the last. `None` when
/// the markup holds no `<function>`.
pub fn tokens(markup: &str) -> Option<Vec<Token>> {
    let start = markup.find("<function")?;
    let end = markup.rfind("</function>")?;
    let body = markup.get(start..end)?;
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let close = rest.find('>')?;
        let tag = &rest[..close];
        rest = &rest[close + 1..];
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let (element, attrs) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
        let element = element.trim_end_matches('/');
        if tag.ends_with('/') {
            if element == "break" {
                let indent = attribute(attrs, "indent")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                out.push(Token {
                    kind: TokenKind::Break,
                    text: format!("\n{}", " ".repeat(indent)),
                    varref: None,
                    op: None,
                    address: None,
                    field: None,
                    taken: None,
                });
            }
            continue;
        }
        // An element holding only text is a token; any other is a container.
        let closing = format!("</{element}>");
        let Some(text_end) = rest.find('<') else {
            break;
        };
        if !rest[text_end..].starts_with(&closing) {
            continue;
        }
        let text = unescape(&rest[..text_end]);
        rest = &rest[text_end + closing.len()..];
        if text.is_empty() {
            continue;
        }
        let color = attribute(attrs, "color").and_then(|c| {
            c.strip_prefix("0x")
                .map_or_else(|| c.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
        });
        out.push(Token {
            kind: TokenKind::of(color, element),
            text,
            varref: attribute(attrs, "varref")
                .and_then(|v| u64::from_str_radix(v.strip_prefix("0x")?, 16).ok()),
            op: attribute(attrs, "opref")
                .and_then(|v| u64::from_str_radix(v.strip_prefix("0x")?, 16).ok()),
            address: None,
            field: (element == "field")
                .then(|| {
                    let name = unescape(attribute(attrs, "name")?);
                    let off = attribute(attrs, "off")?;
                    let off = off
                        .strip_prefix("0x")
                        .map_or_else(|| off.parse().ok(), |h| u64::from_str_radix(h, 16).ok())?;
                    Some((name, off))
                })
                .flatten(),
            taken: None,
        });
    }
    let first = out.iter().position(|t| t.kind != TokenKind::Break)?;
    let last = out.iter().rposition(|t| t.kind != TokenKind::Break)?;
    Some(out.drain(first..=last).collect())
}

/// Each p-code op of `print raw`'s answer, by its sequence number: the address of the instruction it
/// was lifted from. A line `0x0000054b:f:\t<op>` is op `0xf` of the instruction at `0x54b`.
pub fn op_addresses(raw: &str) -> BTreeMap<u64, u64> {
    raw.lines()
        .filter_map(|l| {
            let (head, _) = l.split_once('\t')?;
            let (at, seq) = head.strip_suffix(':')?.split_once(':')?;
            Some((
                u64::from_str_radix(seq, 16).ok()?,
                u64::from_str_radix(at.strip_prefix("0x")?, 16).ok()?,
            ))
        })
        .collect()
}

/// [`tokens`], each token that prints an op given the address of its instruction from `ops`
/// ([`op_addresses`]). A token whose op `ops` does not list keeps no address: nothing is guessed.
pub fn tokens_at(markup: &str, ops: &BTreeMap<u64, u64>) -> Option<Vec<Token>> {
    let mut out = tokens(markup)?;
    for t in &mut out {
        t.address = t.op.and_then(|op| ops.get(&op).copied());
    }
    Some(out)
}

/// Each p-code op of `print raw`'s answer that takes the address of a place of the image, by its
/// sequence number: the address (ATL-25). decomp holds a symbol used by its address as a `PTRSUB`
/// of the null base, printed `#0x0 -> #0x16ff0`; a `PTRSUB` of any other base is a field of what
/// that base points to, and a copy of a constant is a number, and neither is listed.
pub fn op_references(raw: &str) -> BTreeMap<u64, u64> {
    raw.lines()
        .filter_map(|l| {
            let (head, op) = l.split_once('\t')?;
            let (_, seq) = head.strip_suffix(':')?.split_once(':')?;
            let (_, value) = op.split_once(" = ")?;
            let offset = value.trim().strip_prefix("#0x0 -> #0x")?;
            Some((
                u64::from_str_radix(seq, 16).ok()?,
                u64::from_str_radix(offset, 16).ok()?,
            ))
        })
        .collect()
}

/// [`tokens_at`] over `print raw`'s answer `raw`, each token that names what its op takes the
/// address of ([`op_references`]) given that address: a name, never an operator or punctuation.
pub fn tokens_of(markup: &str, raw: &str) -> Option<Vec<Token>> {
    let refs = op_references(raw);
    let mut out = tokens_at(markup, &op_addresses(raw))?;
    for t in &mut out {
        if matches!(
            t.kind,
            TokenKind::Global | TokenKind::Function | TokenKind::Variable
        ) {
            t.taken = t.op.and_then(|op| refs.get(&op).copied());
        }
    }
    Some(out)
}

pub(super) fn attribute<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let at = attrs.find(&key)?;
    let rest = &attrs[at + key.len()..];
    rest.split('"').next()
}
