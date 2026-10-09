//! Braces matched over the lines of the C as drawn (ATL-47): a `{` and its `}`, by a stack over
//! the tokens, a brace in a comment or in a string or character literal left out. Display only.

use atlas_api::{CodeLine, TokenKind};

/// A brace of the C: its line (the C's index) and its token on that line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Brace {
    pub line: usize,
    pub token: usize,
}

/// A `{` and the `}` that closes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub open: Brace,
    pub close: Brace,
}

/// The pair a selected line shows: the brace on that line, and its match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matched {
    pub pair: Pair,
    /// The brace on the selected line.
    pub here: Brace,
    /// Its match, on this line or another.
    pub there: Brace,
}

/// Whether a token's braces count: not a comment's, nor a literal's (a string or a character is a
/// constant, and no other constant holds a brace).
fn counts(kind: TokenKind) -> bool {
    !matches!(kind, TokenKind::Comment | TokenKind::Constant)
}

/// Every pair of the `rows` drawn, each row with its index in the C. A brace no other closes is in
/// no pair.
pub fn pairs(rows: &[(usize, CodeLine)]) -> Vec<Pair> {
    let mut open = Vec::new();
    let mut out = Vec::new();
    for (i, line) in rows {
        for (j, tok) in line.tokens.iter().enumerate() {
            if !counts(tok.kind) {
                continue;
            }
            for ch in tok.text.chars() {
                let at = Brace { line: *i, token: j };
                match ch {
                    '{' => open.push(at),
                    '}' => {
                        if let Some(o) = open.pop() {
                            out.push(Pair { open: o, close: at });
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// The pair line `line` shows when selected, `token` the token selected on it: the brace selected
/// where it is one; else the last brace on the line whose match is on another line (a block's
/// `{`, after `} else`); else the first brace on it. None where the line has no matched brace.
pub fn matched(rows: &[(usize, CodeLine)], line: usize, token: Option<usize>) -> Option<Matched> {
    let mut on_line: Vec<Matched> = Vec::new();
    for p in pairs(rows) {
        if p.open.line == line {
            on_line.push(Matched {
                pair: p,
                here: p.open,
                there: p.close,
            });
        }
        if p.close.line == line {
            on_line.push(Matched {
                pair: p,
                here: p.close,
                there: p.open,
            });
        }
    }
    on_line.sort_by_key(|m| m.here.token);
    if let Some(m) = token.and_then(|j| on_line.iter().find(|m| m.here.token == j)) {
        return Some(*m);
    }
    on_line
        .iter()
        .rev()
        .find(|m| m.there.line != line)
        .or(on_line.first())
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::Token;

    fn tok(text: &str, kind: TokenKind) -> Token {
        Token {
            text: text.into(),
            kind,
            subject: None,
            said: None,
            value: None,
        }
    }

    fn line(tokens: Vec<Token>) -> CodeLine {
        CodeLine {
            tokens,
            calls: Vec::new(),
            addresses: Vec::new(),
        }
    }

    fn rows() -> Vec<(usize, CodeLine)> {
        use TokenKind::*;
        vec![
            (0, line(vec![tok("{", Syntax)])),
            (
                1,
                line(vec![
                    tok("  ", Syntax),
                    tok("if", Keyword),
                    tok(" ", Syntax),
                    tok("{", Syntax),
                ]),
            ),
            (2, line(vec![tok("/* { */", Comment)])),
            (3, line(vec![tok("f", Function), tok("\"}\"", Constant)])),
            (
                4,
                line(vec![
                    tok("}", Syntax),
                    tok(" else ", Keyword),
                    tok("{", Syntax),
                ]),
            ),
            (5, line(vec![tok("x;", Syntax)])),
            (6, line(vec![tok("}", Syntax)])),
            // Line 7 is folded away: not drawn, not in the rows.
            (8, line(vec![tok("}", Syntax)])),
        ]
    }

    #[test]
    fn a_block_matches_and_literals_and_comments_do_not() {
        let r = rows();
        let m = matched(&r, 1, None).expect("the if's {");
        assert_eq!(m.there, Brace { line: 4, token: 0 });
        assert_eq!(
            matched(&r, 4, None).unwrap().there.line,
            6,
            "the else opens a block"
        );
        assert_eq!(
            matched(&r, 4, Some(0)).unwrap().there.line,
            1,
            "the closing brace picked"
        );
        assert_eq!(matched(&r, 0, None).unwrap().there.line, 8);
        // A brace in a comment or a string matches nothing, and is nothing's match.
        assert_eq!(None, matched(&r, 2, None));
        assert_eq!(None, matched(&r, 3, None));
        assert_eq!(None, matched(&r, 5, None), "no brace, nothing");
        // The control: the same braces counted as syntax would match.
        let mut r2 = r.clone();
        r2[2].1.tokens[0].kind = TokenKind::Syntax;
        r2[3].1.tokens[1].kind = TokenKind::Syntax;
        assert!(matched(&r2, 2, None).is_some());
        assert!(matched(&r2, 3, None).is_some());
    }
}
