// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Constants read by their parameter (ATL-27): a constant the C passes as a whole argument to a
//! function whose parameter there has a [`ghidra_facts::Reading`] is shown as a character or by
//! a set's names. Display only: the token keeps its kind, its address and, in its
//! [`Reading`](super::Reading), the number decomp printed.

use super::*;
use crate::ghidra_facts::{Readings, Reads};

/// A token's place in the C: its line and its index there.
type At = (usize, usize);

/// One call being read: the function, the argument it is at, and that argument's tokens so far
/// (`None` once it holds anything but one token).
struct Frame {
    callee: Option<String>,
    position: usize,
    argument: Option<Vec<At>>,
}

impl Frame {
    fn holds(&mut self, at: Option<At>) {
        self.argument = match (self.argument.take(), at) {
            (Some(mut a), Some(at)) => {
                a.push(at);
                Some(a)
            }
            _ => None,
        };
    }
}

/// Every constant the C passes as a whole argument to a function it calls by name: the token, the
/// function and the argument's position. Arguments are counted across the lines decomp wraps a
/// call over; an argument that is an expression, a cast or a call holds no constant.
pub(super) fn constant_arguments(lines: &[CLine]) -> Vec<(At, String, usize)> {
    whole_arguments(lines)
        .into_iter()
        .filter(|(at, _, _)| lines[at.0].tokens[at.1].kind == TokenKind::Constant)
        .collect()
}

/// Every token the C passes as a whole argument to a function it calls by name, of any kind (a
/// constant, a variable): the token, the function and the argument's position (ATL-45).
pub(crate) fn whole_arguments(lines: &[CLine]) -> Vec<(At, String, usize)> {
    let mut out = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut callee: Option<String> = None;
    let finish = |f: &Frame, _: &[CLine], out: &mut Vec<(At, String, usize)>| {
        let (Some(name), Some([at])) = (&f.callee, f.argument.as_deref()) else {
            return;
        };
        out.push((*at, name.clone(), f.position));
    };
    for (li, line) in lines.iter().enumerate() {
        for (ti, t) in line.tokens.iter().enumerate() {
            match t.kind {
                TokenKind::Syntax | TokenKind::Operator => {
                    let mut other = false;
                    for c in t.text.chars() {
                        match c {
                            '(' => {
                                if let Some(f) = stack.last_mut() {
                                    f.holds(None);
                                }
                                stack.push(Frame {
                                    callee: callee.take(),
                                    position: 0,
                                    argument: Some(Vec::new()),
                                });
                            }
                            ')' => {
                                if let Some(f) = stack.pop() {
                                    finish(&f, lines, &mut out);
                                }
                            }
                            ',' => {
                                if let Some(f) = stack.last_mut() {
                                    finish(f, lines, &mut out);
                                    f.position += 1;
                                    f.argument = Some(Vec::new());
                                }
                            }
                            c if c.is_whitespace() => {}
                            _ => other = true,
                        }
                    }
                    if other {
                        callee = None;
                        if let Some(f) = stack.last_mut() {
                            f.holds(None);
                        }
                    }
                }
                TokenKind::Comment | TokenKind::Break => {}
                kind => {
                    // A function named and not passed by its address is called by the `(` next.
                    callee =
                        (kind == TokenKind::Function && t.passed.is_none()).then(|| t.text.clone());
                    if let Some(f) = stack.last_mut() {
                        f.holds(Some((li, ti)));
                    }
                }
            }
        }
    }
    out
}

/// A constant as decomp prints it (`0x2e`, `46`, `-1`) as the values a parameter of 32 bits or
/// of 64 may hold: the 64-bit pattern, and where it fits in 32 bits, its sign-extended value.
fn values(text: &str) -> Vec<i64> {
    let Some(v) = constant_value(text) else {
        return Vec::new();
    };
    let mut out = vec![v as i64];
    if let Ok(narrow) = u32::try_from(v) {
        let signed = i64::from(narrow as i32);
        if signed != v as i64 {
            out.push(signed);
        }
    }
    out
}

/// `value` as a C character literal: printable ASCII, and the escapes C spells by a letter, and
/// NUL. `None` for any other value.
pub(super) fn character(value: i64) -> Option<String> {
    let c = u8::try_from(value).ok()?;
    let body = match c {
        0 => "\\0".to_string(),
        b'\t' => "\\t".into(),
        b'\n' => "\\n".into(),
        b'\r' => "\\r".into(),
        b'\'' => "\\'".into(),
        b'\\' => "\\\\".into(),
        0x20..=0x7e => char::from(c).to_string(),
        _ => return None,
    };
    Some(format!("'{body}'"))
}

/// `value` by `set`'s names: an enum's value by its member's name; a flags set's by its member's,
/// else the members it holds OR'd, larger masks first and each bit once, with what no member
/// covers as its number (a gap). `None` where the set names nothing of it.
pub(super) fn by_names(set: &atlas_choices::constant_sets::Set, value: i64) -> Option<String> {
    if let Some(name) = set.name_of(value) {
        return Some(name.to_string());
    }
    if set.kind != "flags" || value == 0 {
        return None;
    }
    let mut members: Vec<&atlas_choices::constant_sets::Member> = set
        .members
        .iter()
        .filter(|m| m.value != 0 && m.value & value == m.value)
        .collect();
    members.sort_by_key(|m| (std::cmp::Reverse(m.value.count_ones()), m.value));
    let mut covered = 0i64;
    let mut taken = Vec::new();
    for m in members {
        if m.value & !covered != 0 {
            covered |= m.value;
            taken.push(m);
        }
    }
    if taken.is_empty() {
        return None;
    }
    taken.sort_by_key(|m| m.value);
    let mut parts: Vec<String> = taken.iter().map(|m| m.name.clone()).collect();
    let gap = value & !covered;
    if gap != 0 {
        parts.push(format!("{gap:#x}"));
    }
    Some(parts.join(" | "))
}

/// Each constant `p` passes as a whole argument to a parameter `readings` reads, shown so: the
/// token's text what it reads as, its [`Reading`] the number decomp printed and why. A value the
/// reading does not cover stays the number.
pub(super) fn read_constants(p: &mut Pseudo, readings: &Readings) {
    if readings.is_empty() {
        return;
    }
    for ((li, ti), function, position) in constant_arguments(&p.lines) {
        let Some(r) = readings.get(&function).and_then(|r| r.get(&position)) else {
            continue;
        };
        let t = &mut p.lines[li].tokens[ti];
        let number = t.text.clone();
        let shown = values(&number).into_iter().find_map(|v| match &r.reads {
            Reads::Character => character(v),
            Reads::Set(set) => by_names(set, v),
        });
        let Some(shown) = shown else { continue };
        t.reading = Some(Reading {
            words: format!(
                "{shown} is {number}, as decomp printed it, read as {}: display only (ATL-27)",
                r.words
            ),
            number,
        });
        t.text = shown;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_choices::constant_sets::{Member, Origin, Set};

    fn tok(kind: TokenKind, text: &str) -> CToken {
        CToken::plain(kind, text.into(), None)
    }

    fn line(tokens: Vec<CToken>) -> CLine {
        CLine {
            tokens,
            ..CLine::default()
        }
    }

    use TokenKind::{Constant as K, Function as F, Operator as O, Syntax as S, Variable as V};

    /// ATL-27: the constants passed as whole arguments, by function and position, a call wrapped
    /// over two lines counted across them. The controls: a constant in an expression, behind a
    /// cast, or in a nested call's argument is that call's or no argument at all, and a function
    /// passed by its address calls nothing.
    #[test]
    fn a_constant_argument_is_found_by_its_function_and_position() {
        let mut passed = tok(F, "f_passed");
        passed.passed = Some(0x10);
        let lines = vec![
            line(vec![
                tok(V, "x"),
                tok(O, " = "),
                tok(F, "strchr"),
                tok(S, "("),
                tok(V, "p"),
                tok(O, ","),
                tok(K, "0x2e"),
                tok(S, ")"),
                tok(S, ";"),
            ]),
            line(vec![
                tok(F, "open"),
                tok(S, "("),
                tok(S, "("),
                tok(V, "char"),
                tok(O, " *"),
                tok(S, ")"),
                tok(K, "0x100"),
                tok(O, ","),
                tok(V, "n"),
                tok(O, " + "),
                tok(K, "1"),
            ]),
            line(vec![
                tok(S, "    "),
                tok(O, ","),
                tok(F, "g"),
                tok(S, "("),
                tok(K, "7"),
                tok(S, ")"),
                tok(O, ","),
                tok(K, "2"),
                tok(S, ")"),
                tok(S, ";"),
            ]),
            line(vec![
                tok(F, "h"),
                tok(S, "("),
                passed,
                tok(O, ","),
                tok(K, "3"),
                tok(S, ")"),
            ]),
        ];
        let found: Vec<(At, String, usize)> = constant_arguments(&lines);
        assert_eq!(
            vec![
                ((0, 6), "strchr".to_string(), 1),
                ((2, 4), "g".to_string(), 0),
                ((2, 7), "open".to_string(), 3),
                ((3, 4), "h".to_string(), 1),
            ],
            found
        );
    }

    fn member(value: i64, name: &str) -> Member {
        Member {
            value,
            name: name.into(),
            origin: Origin::Person {
                sources: serde_json::Value::Null,
            },
        }
    }

    fn oflags(kind: &str) -> Set {
        Set {
            base: None,
            name: "oflags".into(),
            kind: kind.into(),
            from: None,
            members: vec![
                member(0, "O_RDONLY"),
                member(1, "O_WRONLY"),
                member(2, "O_RDWR"),
                member(3, "O_ACCMODE"),
                member(0x200, "O_CREAT"),
            ],
        }
    }

    /// ATL-27: a flags set's value by its member, or its members OR'd with a gap as its number;
    /// an enum's by its member. The controls: a value no member covers, and an enum's value no
    /// member names, are none.
    #[test]
    fn a_value_reads_by_the_names_of_its_set() {
        let flags = oflags("flags");
        assert_eq!(Some("O_RDWR".into()), by_names(&flags, 2));
        assert_eq!(Some("O_RDONLY".into()), by_names(&flags, 0));
        assert_eq!(Some("O_WRONLY | O_CREAT".into()), by_names(&flags, 0x201));
        assert_eq!(Some("O_ACCMODE | O_CREAT".into()), by_names(&flags, 0x203));
        assert_eq!(Some("O_RDWR | 0x1000".into()), by_names(&flags, 0x1002));
        assert_eq!(None, by_names(&flags, 0x1000));
        let e = oflags("enum");
        assert_eq!(Some("O_RDWR".into()), by_names(&e, 2));
        assert_eq!(None, by_names(&e, 0x201));
    }

    /// ATL-27: a character literal for printable ASCII, NUL and C's lettered escapes. The
    /// controls: a byte past ASCII, a negative value and a value past a byte stay numbers.
    #[test]
    fn a_character_reads_as_c_spells_it() {
        assert_eq!(Some("'.'".into()), character(0x2e));
        assert_eq!(Some("'\\0'".into()), character(0));
        assert_eq!(Some("'\\n'".into()), character(10));
        assert_eq!(Some("'\\''".into()), character(0x27));
        for v in [0x80, -1, 0x12e, 7] {
            assert_eq!(None, character(v), "{v}");
        }
    }

    /// ATL-27: the C's constants read by their parameter, each keeping the number and its address.
    /// The controls: a parameter with no reading, and a value the reading does not cover, stay
    /// numbers.
    #[test]
    fn a_constant_shows_its_reading_and_keeps_its_number() {
        let readings: Readings = BTreeMap::from([
            (
                "strchr".to_string(),
                BTreeMap::from([(
                    1,
                    ghidra_facts::Reading {
                        reads: Reads::Character,
                        words: "a character".into(),
                    },
                )]),
            ),
            (
                "open".to_string(),
                BTreeMap::from([(
                    1,
                    ghidra_facts::Reading {
                        reads: Reads::Set(oflags("flags")),
                        words: "the set oflags".into(),
                    },
                )]),
            ),
        ]);
        let call = |f: &str, a: &str, b: &str| {
            let mut k = tok(K, b);
            k.address = Some(0x40);
            line(vec![
                tok(F, f),
                tok(S, "("),
                tok(K, a),
                tok(O, ","),
                k,
                tok(S, ")"),
            ])
        };
        let mut p = c_of_lines(vec![
            call("strchr", "0x2e", "0x2e"),
            call("open", "0x2e", "0x202"),
            call("strchr", "1", "0x80"),
            call("open", "1", "0x1000"),
            call("other", "1", "0x2e"),
        ]);
        read_constants(&mut p, &readings);
        let texts: Vec<String> = p.lines.iter().map(CLine::text).collect();
        assert_eq!(
            vec![
                "strchr(0x2e,'.')",
                "open(0x2e,O_RDWR | O_CREAT)",
                "strchr(1,0x80)",
                "open(1,0x1000)",
                "other(1,0x2e)",
            ],
            texts
        );
        let shown = &p.lines[0].tokens[4];
        assert_eq!(Some(0x40), shown.address);
        assert_eq!(TokenKind::Constant, shown.kind);
        let r = shown.reading.as_ref().expect("a reading");
        assert_eq!("0x2e", r.number);
        assert!(r.words.contains("'.' is 0x2e"), "{}", r.words);
        assert!(p.lines[2].tokens[4].reading.is_none());
    }

    fn c_of_lines(lines: Vec<CLine>) -> Pseudo {
        Pseudo {
            name: "f".into(),
            address: 0,
            said: Said::Guess("test".into()),
            lines,
            warnings: Vec::new(),
            annotations: Vec::new(),
            values: Vec::new(),
            folds: Vec::new(),
        }
    }
}
