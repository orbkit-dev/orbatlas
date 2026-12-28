// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a global nothing writes points at (ATL-28): a word of the image's initialised data that a
//! relocation fills with an address, read from the image with that relocation applied, shown
//! beside the global's token as a comment: `pcRam0000000000058040 /* → "vm.…" */`, or after the
//! field of a person's structure that names it, `trcmem_total.name /* → "vm.…" */` (ATL-40). Display only
//! (decision-25), and never guessed: a cell any measured access or a line of the C writes, a cell
//! of zero fill (.bss), a cell no relocation fills, a cell of an image whose globals nothing
//! measured, and an address that is no string, no function and no other datum of the image show
//! nothing.

use std::collections::BTreeMap;

use atlas_image::ghidra_image::BinaryImage;
use atlas_image::image::Image;
use atlas_image::strings::Strings;
use serde_json::Value;

use crate::c::{CToken, Pseudo, Reading};
use crate::decomp::TokenKind;
use crate::ghidra_facts::Facts;

/// What a cell's value is the address of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Points {
    /// A string of the image's read-only bytes, as C spells it (quoted, escaped, cut short).
    String(String),
    /// A function of the image, by the name the C gives it.
    Function(String),
    /// Another datum of the image's writable data, by its address.
    Global(u64),
}

impl Points {
    /// As the comment shows it.
    pub fn shown(&self) -> String {
        match self {
            Points::String(s) | Points::Function(s) => s.clone(),
            Points::Global(at) => format!("&{at:#x}"),
        }
    }
}

/// A cell nothing writes, its value and what that is the address of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub address: u64,
    pub value: u64,
    pub points: Points,
    /// What it rests on, for a person.
    pub words: String,
}

/// How long a string is shown before it is cut short.
const SHOWN: usize = 48;

/// Each word of the image a relocation fills with an address of the image itself, and that
/// address, read from `written`, the image as decomp is given it, relocated at load base 0
/// ([`atlas_image::ghidra_image`]): not a word filled with an import, nor one left unapplied.
pub fn relocated(image: &Image, written: &BinaryImage) -> BTreeMap<u64, u64> {
    let chunks = chunks(&written.xml);
    let mut out = BTreeMap::new();
    for r in &image.module().relocations {
        let at = r.offset;
        if image.got().contains_key(&at) || written.unapplied.iter().any(|u| u.offset == at) {
            continue;
        }
        let word = chunks.iter().find_map(|(base, bytes)| {
            let i = usize::try_from(at.checked_sub(*base)?).ok()?;
            let b: [u8; 8] = bytes.get(i..i + 8)?.try_into().ok()?;
            Some(u64::from_le_bytes(b))
        });
        if let Some(v) = word {
            out.insert(at, v);
        }
    }
    out
}

/// The `<bytechunk>`s of decomp's XML image, each run of adjoining ones as one: address and bytes.
fn chunks(xml: &str) -> Vec<(u64, Vec<u8>)> {
    let mut out: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<bytechunk ") {
        rest = &rest[i..];
        let Some(close) = rest.find('>') else { break };
        let head = &rest[..close];
        let base = head
            .split("offset=\"0x")
            .nth(1)
            .and_then(|h| h.split('"').next())
            .and_then(|h| u64::from_str_radix(h, 16).ok());
        let Some(end) = rest.find("</bytechunk>") else {
            break;
        };
        let hex: Vec<u8> = rest[close + 1..end]
            .bytes()
            .filter(u8::is_ascii_hexdigit)
            .collect();
        rest = &rest[end..];
        let digit = |c: u8| char::from(c).to_digit(16).unwrap_or(0) as u8;
        let bytes = hex.chunks(2).map(|p| digit(p[0]) << 4 | digit(p[1]));
        let Some(base) = base else { continue };
        // One run where a chunk ends at the next: a segment is cut around a word only the loader
        // knows (atl-107.79), and a word beside it may lie across the cut.
        match out.last_mut() {
            Some((at, held)) if at.checked_add(held.len() as u64) == Some(base) => {
                held.extend(bytes);
            }
            _ => out.push((base, bytes.collect())),
        }
    }
    out
}

/// The NUL-terminated string at `address` of the image's read-only bytes, as C spells it: printable
/// ASCII and C's lettered escapes, at least one character, `*/` broken so the comment holds.
/// `None` for anything else.
pub fn c_string(image: &Image, address: u64) -> Option<String> {
    let text = Strings::of(image).nul_terminated(address).ok()?;
    let mut out = String::from("\"");
    for (i, b) in text.iter().enumerate() {
        if i == SHOWN {
            out.push('…');
            break;
        }
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\t' => out.push_str("\\t"),
            b'\r' => out.push_str("\\r"),
            b'/' if i > 0 && text[i - 1] == b'*' => out.push_str("\\/"),
            0x20..=0x7e => out.push(char::from(*b)),
            _ => return None,
        }
    }
    out.push('"');
    Some(out)
}

/// The accesses `measured`'s globals (ABI-76) record to the 8 bytes from `address`, an access
/// before them counted where its width reaches them: each kind and where. `None` where nothing measured the image's globals.
fn accesses(measured: &Value, address: u64) -> Option<Vec<(String, String)>> {
    let addresses = measured.get("globals")?.get("addresses")?.as_array()?;
    let mut out = Vec::new();
    for a in addresses {
        let Some(at) = a["address"]
            .as_str()
            .and_then(|h| h.strip_prefix("0x"))
            .and_then(|h| u64::from_str_radix(h, 16).ok())
        else {
            continue;
        };
        if at >= address + 8 || at + 8 <= address {
            continue;
        }
        for x in a["accesses"].as_array().into_iter().flatten() {
            // An access before the cell reaches it only as wide as it is; one of no width (an
            // address taken) only where it is the cell's.
            let reaches = match x["width"].as_u64() {
                Some(w) => at + w > address,
                None => at == address,
            };
            if at < address && !reaches {
                continue;
            }
            out.push((
                x["access"].as_str().unwrap_or("").to_string(),
                x["at"].as_str().unwrap_or("").to_string(),
            ));
        }
    }
    Some(out)
}

/// The cell at `address`, where the image's initialised data holds it, a relocation fills it with
/// an address of the image, no access `measured` records writes it, and that address is a string,
/// a function or another datum of the image; else `None`. `facts` names the functions.
pub fn cell(image: &Image, measured: &Value, facts: &Facts, address: u64) -> Option<Cell> {
    let seg = image
        .module()
        .segments
        .iter()
        .find(|s| s.contains(address))?;
    // Initialised: the 8 bytes lie in the file's bytes of the segment, not its zero fill.
    let offset = address - seg.vaddr;
    if seg.executable || offset + 8 > seg.data.len() as u64 {
        return None;
    }
    let value = *facts.relocated.get(&address)?;
    let seen = accesses(measured, address)?;
    if seen
        .iter()
        .any(|(kind, _)| kind == "write" || kind == "read-write")
    {
        return None;
    }
    let points = if let Some(f) = facts.functions.get(&value) {
        Points::Function(f.name.clone())
    } else if image.unexported(value).is_some() {
        Points::Function(format!("fn_{value:x}"))
    } else if let Some(s) = c_string(image, value) {
        Points::String(s)
    } else {
        let to = image.module().segments.iter().find(|s| s.contains(value))?;
        if !to.writable || to.executable {
            return None;
        }
        Points::Global(value)
    };
    let taken: Vec<&str> = seen
        .iter()
        .filter(|(kind, _)| kind == "address")
        .map(|(_, at)| at.as_str())
        .collect();
    let mut words = format!(
        "the word at {address:#x}, initialised data of the image, filled by a relocation of the \
         image with {value:#x} as a loader at load base 0 fills it; no access measured/ records \
         writes it (ABI-76)"
    );
    if !taken.is_empty() {
        words.push_str(&format!(
            "; its address is taken at {}, and what is written through an address is not seen",
            taken.join(", ")
        ));
    }
    Some(Cell {
        address,
        value,
        points,
        words,
    })
}

/// Whether `rest`, what follows a global's token, goes on into a member of it: `.`, `->` or `[`.
fn member_follows(rest: &[CToken]) -> bool {
    rest.iter()
        .find(|t| !(t.kind == TokenKind::Syntax && t.text.trim().is_empty()))
        .is_some_and(|t| matches!(t.text.trim(), "." | "->" | "["))
}

/// Whether line `li`'s token `ti` is written there: an assignment's left side, or `++`/`--`'s
/// operand.
fn written(p: &Pseudo, li: usize, ti: usize) -> bool {
    let tokens = &p.lines[li].tokens;
    let solid = |t: &&CToken| !(t.kind == TokenKind::Syntax && t.text.trim().is_empty());
    let next = tokens[ti + 1..].iter().find(solid).map(|t| t.text.trim());
    let before = tokens[..ti].iter().rev().find(solid).map(|t| t.text.trim());
    let assigns = |op: &str| {
        op.ends_with('=') && !matches!(op, "==" | "!=" | "<=" | ">=") || matches!(op, "++" | "--")
    };
    next.is_some_and(assigns) || before.is_some_and(|op| matches!(op, "++" | "--"))
}

/// Each global token of `p` naming a [`cell`] no line of `p` writes either, followed by a comment
/// showing what it points at; the comment's [`Reading`] holds the value and what it rests on.
pub fn show(p: &mut Pseudo, image: &Image, measured: &Value, facts: &Facts) {
    let mut named: Vec<(usize, usize, u64)> = Vec::new();
    for (li, l) in p.lines.iter().enumerate() {
        for (ti, t) in l.tokens.iter().enumerate() {
            let Some(a) = t.global else { continue };
            // A global, or a field of a person's structure (ATL-40): the comment goes after
            // what names the cell, `cache.name /* → "vm.…" */`, never after a structure whose
            // field the next token names.
            let field = t.kind == TokenKind::Variable;
            // ATL-42: `(char *)&var + 0xc` names the address, not the cell at `var`.
            let address_of = ti > 0 && l.tokens[ti - 1].text == crate::c::ADDRESS_OF;
            if t.kind == TokenKind::Global && !member_follows(&l.tokens[ti + 1..]) && !address_of
                || field
            {
                named.push((li, ti, a));
            }
        }
    }
    let writes: Vec<u64> = named
        .iter()
        .filter(|(li, ti, _)| written(p, *li, *ti))
        .map(|(_, _, a)| *a)
        .collect();
    let mut cells = std::collections::BTreeMap::new();
    // Last first, so each insertion leaves the indices before it.
    for (li, ti, a) in named.into_iter().rev() {
        // A line writing a global inside the cell; one before it reaches it only as wide as it
        // is, which the measured accesses say.
        if writes.iter().any(|w| (a..a + 8).contains(w)) {
            continue;
        }
        let c = cells
            .entry(a)
            .or_insert_with(|| cell(image, measured, facts, a));
        let Some(c) = c else { continue };
        let mut comment = CToken::plain(
            TokenKind::Comment,
            format!(" /* → {} */", c.points.shown()),
            None,
        );
        comment.reading = Some(Reading {
            number: format!("{:#x}", c.value),
            words: format!(
                "{} is what {} points at: {}, and no line of this C writes it; display only \
                 (ATL-28)",
                c.points.shown(),
                p.lines[li].tokens[ti].text,
                c.words
            ),
        });
        p.lines[li].tokens.insert(ti + 1, comment);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// ATL-28: the accesses to a cell are those inside its 8 bytes and those before it as wide
    /// as reaches it. The controls: a 4-byte write ending where the cell starts, an address
    /// taken before it, and an image whose globals nothing measured (none at all).
    #[test]
    fn an_access_reaches_a_cell_by_its_width() {
        let measured = json!({"globals": {"addresses": [
            {"address": "0x3c", "accesses": [{"access": "write", "at": "0x10", "width": 4}]},
            {"address": "0x3e", "accesses": [{"access": "address", "at": "0x14", "width": null}]},
            {"address": "0x40", "accesses": [{"access": "read", "at": "0x18", "width": 8}]},
            {"address": "0x44", "accesses": [{"access": "write", "at": "0x1c", "width": 4}]},
            {"address": "0x3a", "accesses": [{"access": "write", "at": "0x20", "width": 8}]},
        ]}});
        let seen = accesses(&measured, 0x40).expect("measured");
        let at: Vec<&str> = seen.iter().map(|(_, at)| at.as_str()).collect();
        assert_eq!(vec!["0x18", "0x1c", "0x20"], at);
        assert_eq!(None, accesses(&json!({"functions": {}}), 0x40));
    }

    /// ATL-28: decomp's XML image reads back into its chunks' addresses and bytes. The control:
    /// a chunk with no address is none.
    #[test]
    fn decomps_image_reads_back_into_its_chunks() {
        let xml = "<binaryimage arch=\"x\">\n\
            <bytechunk space=\"ram\" offset=\"0x10\" readonly=\"true\">\n0102\nff\n</bytechunk>\n\
            <bytechunk space=\"ram\" readonly=\"false\">\n00\n</bytechunk>\n\
            <bytechunk space=\"ram\" offset=\"0x4000\" readonly=\"false\">\nab\n</bytechunk>\n\
            </binaryimage>\n";
        assert_eq!(
            vec![(0x10, vec![1, 2, 0xff]), (0x4000, vec![0xab])],
            chunks(xml)
        );
    }

    /// atl-107.79: chunks that adjoin read back as one run, so a word across the cut around one only
    /// the loader knows is read whole. The control: a gap of a byte keeps them apart.
    #[test]
    fn adjoining_chunks_read_back_as_one() {
        let xml = |second: &str| {
            format!(
                "<bytechunk space=\"ram\" offset=\"0x10\" readonly=\"true\">\n01\n</bytechunk>\n\
                 <bytechunk space=\"ram\" offset=\"{second}\" readonly=\"false\">\n02\n</bytechunk>\n"
            )
        };
        assert_eq!(vec![(0x10, vec![1, 2])], chunks(&xml("0x11")));
        assert_eq!(vec![(0x10, vec![1]), (0x12, vec![2])], chunks(&xml("0x12")));
    }

    /// atl-107.79: the text shown beside a cell is not read out of a word only the loader knows. The
    /// control: the same bytes in the image as built.
    #[test]
    fn a_cells_text_is_not_read_out_of_a_word_only_the_loader_knows() {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let built = atlas_testkit::sce::build_cells(&dir).unwrap_or_else(|e| panic!("{e}"));
        let raw = std::fs::read(built).expect("the module");
        let image = Image::read(raw.clone()).expect("its image");
        let (text, _) = Strings::of(&image)
            .all()
            .into_iter()
            .find(|(_, t)| t.len() >= 8)
            .expect("a text of a word's length");
        assert!(c_string(&image, text).is_some());
        // Each relocation's entry made one of type 16 at the text, until the image reads it so.
        let planted = image
            .module()
            .relocations
            .iter()
            .flat_map(|r| (0..raw.len() - 24).filter(|&i| raw[i..i + 8] == r.offset.to_le_bytes()))
            .find_map(|i| {
                let mut raw = raw.clone();
                raw[i..i + 8].copy_from_slice(&text.to_le_bytes());
                raw[i + 8..i + 16].copy_from_slice(&16u64.to_le_bytes());
                Image::read(raw).ok().filter(|p| p.loader_words() == [text])
            })
            .expect("a relocation to plant");
        assert_eq!(None, c_string(&planted, text));
        assert_eq!(None, c_string(&planted, text + 3));
    }

    /// ATL-28: a global is written on a line where it is an assignment's left side or `++`'s
    /// operand. The controls: read on the right, and compared with `==`, it is not.
    #[test]
    fn a_global_is_written_on_the_left_of_an_assignment() {
        let tok = |kind, text: &str| CToken::plain(kind, text.into(), None);
        let line = |tokens: Vec<CToken>| crate::c::CLine {
            tokens,
            ..Default::default()
        };
        let g = || tok(TokenKind::Global, "pcRam0000000000000040");
        let p = Pseudo {
            name: "f".into(),
            address: 0,
            said: crate::c::Said::Guess("test".into()),
            lines: vec![
                line(vec![
                    g(),
                    tok(TokenKind::Operator, " = "),
                    tok(TokenKind::Constant, "0"),
                ]),
                line(vec![
                    g(),
                    tok(TokenKind::Operator, " += "),
                    tok(TokenKind::Constant, "1"),
                ]),
                line(vec![tok(TokenKind::Operator, "++"), g()]),
                line(vec![
                    tok(TokenKind::Variable, "x"),
                    tok(TokenKind::Operator, " = "),
                    g(),
                ]),
                line(vec![
                    g(),
                    tok(TokenKind::Operator, " == "),
                    tok(TokenKind::Constant, "0"),
                ]),
            ],
            warnings: Vec::new(),
            annotations: Vec::new(),
            values: Vec::new(),
            folds: Vec::new(),
        };
        let at = |li: usize| {
            p.lines[li]
                .tokens
                .iter()
                .position(|t| t.kind == TokenKind::Global)
                .expect("the global")
        };
        let w: Vec<bool> = (0..5).map(|li| written(&p, li, at(li))).collect();
        assert_eq!(vec![true, true, true, false, false], w);
    }
}
