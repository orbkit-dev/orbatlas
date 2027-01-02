// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Constants by their names (ATL-90), display only: the token keeps its kind, its address and, in
//! its [`Reading`], the number decomp printed.
//!
//! - [`unflag`]: decomp spells a value of an enum that no member names as an OR of the members
//!   whose bits make it; of a set that is not of flags, that value is shown as its number.
//! - [`read_error_codes`]: a constant that is one of Sony's error codes, wherever it stands
//!   (returned, assigned to any local, compared, passed), by its name in the person's store.

use super::*;
use atlas_choices::error_codes::ErrorCodes;

/// The 32-bit pattern of a constant decomp printed, as a 4-byte value or a 4-byte value sign- or
/// zero-extended to 8 (`0x80bc0107`, `-0x7f43fef9`, `0xffffffff80bc0107`); `None` for any other.
fn word(text: &str) -> Option<u32> {
    let v = constant_value(text)?;
    u32::try_from(v)
        .ok()
        .or_else(|| i32::try_from(v as i64).ok().map(|w| w as u32))
}

/// Each constant of `p` that `codes` names, shown by its name: the token's text the code's name,
/// its [`Reading`] the number decomp printed, where the name was read and its other names. A
/// constant read already (a set's, ATL-27) is left as it reads.
pub(super) fn read_error_codes(p: &mut Pseudo, codes: Option<&ErrorCodes>) {
    let Some(codes) = codes.filter(|c| !c.is_empty()) else {
        return;
    };
    for line in &mut p.lines {
        for t in &mut line.tokens {
            if t.kind != TokenKind::Constant || t.reading.is_some() {
                continue;
            }
            let Some(named) = word(&t.text).and_then(|w| codes.get(w)) else {
                continue;
            };
            let mut words = format!(
                "{} is {}, as decomp printed it: Sony's error code, {} of your store, read there \
                 (display only, ATL-90)",
                named.name, t.text, named.from
            );
            if named.of.is_empty() {
                words = format!(
                    "{} is {}, as decomp printed it: a person's error name, backed by {} (ATL-58)",
                    named.name, t.text, named.from
                );
            }
            if !named.also.is_empty() {
                let also: Vec<String> = named
                    .also
                    .iter()
                    .map(|(n, f)| format!("{n} ({f})"))
                    .collect();
                words.push_str(&format!("; also named {}", also.join(", ")));
            }
            t.reading = Some(Reading {
                number: t.text.clone(),
                words,
            });
            t.text = named.name.clone();
        }
    }
}

/// decomp's spelling of `value`, a constant of no name: decimal within 9 of 0, else hexadecimal.
fn spelled(value: i64) -> String {
    if (-9..10).contains(&value) {
        value.to_string()
    } else if value < 0 {
        format!("-{:#x}", value.unsigned_abs())
    } else {
        format!("{value:#x}")
    }
}

/// Each OR of members of one enum that is not of flags (`(A|B)`, `A|B`), the one constant decomp
/// spelled so, shown as its number: the first member's token the number, with what decomp printed
/// as its [`Reading`], the rest of the OR (and the parentheses decomp put round it) emptied.
pub(super) fn unflag(p: &mut Pseudo, unflagged: &BTreeMap<String, (String, i64)>) {
    if unflagged.is_empty() {
        return;
    }
    for line in &mut p.lines {
        let tokens = &mut line.tokens;
        let mut i = 0;
        while i < tokens.len() {
            let Some((first, _)) = (tokens[i].kind == TokenKind::Constant)
                .then(|| unflagged.get(&tokens[i].text))
                .flatten()
            else {
                i += 1;
                continue;
            };
            // The members after it, each behind a `|` (empty spacing between allowed).
            let mut members = vec![i];
            let mut j = i + 1;
            loop {
                let mut k = j;
                while k < tokens.len() && tokens[k].text.is_empty() {
                    k += 1;
                }
                if k >= tokens.len() || tokens[k].text.trim() != "|" {
                    break;
                }
                let mut m = k + 1;
                while m < tokens.len() && tokens[m].text.is_empty() {
                    m += 1;
                }
                let same = m < tokens.len()
                    && tokens[m].kind == TokenKind::Constant
                    && unflagged
                        .get(&tokens[m].text)
                        .is_some_and(|(e, _)| e == first);
                if !same {
                    break;
                }
                members.push(m);
                j = m + 1;
            }
            if members.len() < 2 {
                i += 1;
                continue;
            }
            let last = *members.last().expect("two members");
            let value = members
                .iter()
                .map(|&m| unflagged[&tokens[m].text].1)
                .fold(0i64, |a, v| a | v);
            let printed: String = tokens[i..=last].iter().map(|t| t.text.as_str()).collect();
            // The parentheses round the OR alone.
            let before = (0..i).rev().find(|&k| !tokens[k].text.is_empty());
            let after = (last + 1..tokens.len()).find(|&k| !tokens[k].text.is_empty());
            let wrapped = match (before, after) {
                (Some(b), Some(a)) if tokens[b].text == "(" && tokens[a].text == ")" => {
                    Some((b, a))
                }
                _ => None,
            };
            let number = spelled(value);
            tokens[i].reading = Some(Reading {
                number: number.clone(),
                words: format!(
                    "{number}: decomp printed {printed}, but {first} is an enum, not a set of \
                     flags, and no member of it names {number} (ATL-90)"
                ),
            });
            tokens[i].text = number;
            for t in &mut tokens[i + 1..=last] {
                t.text.clear();
            }
            if let Some((b, a)) = wrapped {
                tokens[b].text.clear();
                tokens[a].text.clear();
            }
            i = last + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(kind: TokenKind, text: &str) -> CToken {
        CToken::plain(kind, text.into(), None)
    }

    fn pseudo(lines: Vec<Vec<CToken>>) -> Pseudo {
        Pseudo {
            name: "f".into(),
            address: 0,
            said: Said::Guess("test".into()),
            lines: lines
                .into_iter()
                .map(|tokens| CLine {
                    tokens,
                    ..CLine::default()
                })
                .collect(),
            warnings: Vec::new(),
            annotations: Vec::new(),
            values: Vec::new(),
            folds: Vec::new(),
        }
    }

    fn text(p: &Pseudo) -> Vec<String> {
        p.lines.iter().map(CLine::text).collect()
    }

    use TokenKind::{Constant as K, Keyword as W, Operator as O, Syntax as S, Variable as V};

    /// ATL-90: an OR of an enum's members decomp printed for a value none names reads as its
    /// number, the OR kept in the reading. The controls: one member alone stays its name, an OR
    /// of a set of flags (not in `unflagged`) stays the OR, and members of two enums are not one
    /// value.
    #[test]
    fn an_or_of_an_enums_members_reads_as_its_number() {
        let unflagged: BTreeMap<String, (String, i64)> = [
            ("ONE".to_string(), ("E".to_string(), 1)),
            ("TWO".into(), ("E".into(), 2)),
            ("OTHER".into(), ("F".into(), 4)),
        ]
        .into_iter()
        .collect();
        let mut p = pseudo(vec![
            vec![
                tok(V, "x"),
                tok(O, "=="),
                tok(S, "("),
                tok(S, ""),
                tok(K, "TWO"),
                tok(S, ""),
                tok(O, "|"),
                tok(S, ""),
                tok(K, "ONE"),
                tok(S, ""),
                tok(S, ")"),
            ],
            vec![tok(W, "return"), tok(S, " "), tok(K, "ONE")],
            vec![tok(K, "FLAG_A"), tok(O, "|"), tok(K, "FLAG_B")],
            vec![tok(K, "ONE"), tok(O, "|"), tok(K, "OTHER")],
        ]);
        unflag(&mut p, &unflagged);
        assert_eq!(
            vec!["x==3", "return ONE", "FLAG_A|FLAG_B", "ONE|OTHER"],
            text(&p)
        );
        let r = p.lines[0].tokens[4].reading.as_ref().expect("read");
        assert!(r.words.contains("decomp printed TWO|ONE"), "{}", r.words);
    }

    /// ATL-90: a constant that is an error code reads by its name in whatever form decomp printed
    /// it, with where the name was read; the controls: a code the table lacks, and a constant a
    /// set reads already, stay as they are, and no table changes nothing.
    #[test]
    fn an_error_code_reads_by_its_name() {
        let codes = ErrorCodes::of(&[(
            "lib/Sce.Tiny.dll.sprx".into(),
            vec![atlas_choices::cil::Constant {
                namespace: "Sce.Vsh.Common".into(),
                type_name: "ErrorCode".into(),
                outer: String::new(),
                name: "SCE_TINY_ERROR_ONE".into(),
                value: 0x80ff_0001,
                integer: atlas_choices::cil::Integer {
                    bytes: 4,
                    signed: false,
                },
            }],
        )]);
        let mut read = tok(K, "0x80ff0001");
        read.reading = Some(Reading {
            number: "0x80ff0001".into(),
            words: "a set's".into(),
        });
        let lines = || {
            vec![
                vec![tok(V, "uVar1"), tok(O, " = "), tok(K, "0x80ff0001")],
                vec![tok(W, "return"), tok(S, " "), tok(K, "-0x7f00ffff")],
                vec![tok(K, "0xffffffff80ff0001")],
                vec![tok(K, "0x80ff0002")],
                vec![read.clone()],
            ]
        };
        let mut p = pseudo(lines());
        read_error_codes(&mut p, Some(&codes));
        assert_eq!(
            vec![
                "uVar1 = SCE_TINY_ERROR_ONE",
                "return SCE_TINY_ERROR_ONE",
                "SCE_TINY_ERROR_ONE",
                "0x80ff0002",
                "0x80ff0001"
            ],
            text(&p)
        );
        let r = p.lines[1].tokens[2].reading.as_ref().expect("read");
        assert_eq!("-0x7f00ffff", r.number);
        assert!(
            r.words
                .contains("Sce.Vsh.Common.ErrorCode in lib/Sce.Tiny.dll.sprx"),
            "{}",
            r.words
        );
        // ATL-58: the same substitution carries a person's reading rather than claiming an enum.
        let mut chosen = codes.clone();
        let named = chosen.codes.get_mut(&0x80ff_0001).expect("code");
        named.name = "ORBIS_TINY_ERROR_BUSY".into();
        named.of.clear();
        named.from = "reading libSceTiny.sprx at 0x1234".into();
        let mut p = pseudo(lines());
        read_error_codes(&mut p, Some(&chosen));
        assert_eq!("return ORBIS_TINY_ERROR_BUSY", text(&p)[1]);
        let said = &p.lines[1].tokens[2]
            .reading
            .as_ref()
            .expect("reading")
            .words;
        assert!(said.contains("reading libSceTiny.sprx at 0x1234"), "{said}");
        assert!(!said.contains("of your store"), "{said}");
        let mut p = pseudo(lines());
        read_error_codes(&mut p, None);
        assert_eq!(text(&pseudo(lines())), text(&p));
    }
}
