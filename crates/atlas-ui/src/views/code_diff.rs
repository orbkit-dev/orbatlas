//! What an edit changes in a function's C (ATL-55.7; owner, 2026-10-16: "too much is green"): the
//! C before against the C after, read as code, not as text. One comparison for the after-edit
//! marks and for a pending edit's preview ([`changes`]).
//!
//! The decompiler names its own variables by their order (`iVar1`, `uVar2`, `xVar3`), so a C
//! decompiled again renumbers them wherever a variable comes or goes: each generated name of the C
//! after is first matched to the one of the C before that stands at the same places (the lines
//! that read the same with every generated name taken away), and a line that reads the same under
//! that matching is not changed, wherever it stands (the declarations' order is the decompiler's).
//! A line that is changed is marked at its tokens where it keeps its shape (the same tokens, its
//! operators and keywords the same, only names, types, constants or what a token claims differ),
//! and whole where its shape changed. orbatlas's own comments (a prototype's reason, the callees
//! recovered) are compared as what they say, however they wrap, and marked apart from the code.

use std::collections::{BTreeMap, BTreeSet};

use atlas_api::{CodeLine, Token, TokenKind};

/// The longest common subsequence of `a` and `b` (step_model's), the lines the two begin and end
/// with alike taken first, so an edit that leaves most of the C as it was costs little.
fn kept<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (na, nb) = (a.len() - tail, b.len() - tail);
    let mut out: Vec<(usize, usize)> = (0..head).map(|k| (k, k)).collect();
    out.extend(
        super::step_model::common(&a[head..na], &b[head..nb])
            .into_iter()
            .map(|(i, j)| (i + head, j + head)),
    );
    out.extend((0..tail).map(|k| (na + k, nb + k)));
    out
}

/// What changed, by the lines and tokens of the C after.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeChange {
    /// Lines of code whose shape changed: marked whole.
    pub lines: Vec<usize>,
    /// Tokens changed on lines that keep their shape: `(line, token)`.
    pub tokens: Vec<(usize, usize)>,
    /// Lines of a comment of orbatlas's own whose words changed: marked apart from the code.
    pub comments: Vec<usize>,
}

impl CodeChange {
    /// Whole lines, as a preview that marks every line using what it names gives them.
    pub fn of_lines(lines: Vec<usize>) -> CodeChange {
        CodeChange {
            lines,
            ..Default::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.tokens.is_empty() && self.comments.is_empty()
    }

    /// Every line of code marked, whole or at a token, in order (the comments not among them).
    pub fn code_lines(&self) -> Vec<usize> {
        let set: BTreeSet<usize> = self
            .lines
            .iter()
            .copied()
            .chain(self.tokens.iter().map(|(i, _)| *i))
            .collect();
        set.into_iter().collect()
    }

    /// Whether token `j` of line `i` is marked on its own.
    pub fn token(&self, i: usize, j: usize) -> bool {
        self.tokens.contains(&(i, j))
    }

    /// What changed in words, after "Changed by …: " or before "change": one name at its places
    /// where every token marked prints it, else the lines of code; then orbatlas's own comments.
    /// `None` where nothing changed.
    pub fn words(&self, lines: &[CodeLine]) -> Option<String> {
        let plural = |n: usize, one: &str, many: &str| {
            if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            }
        };
        let texts: BTreeSet<&str> = self
            .tokens
            .iter()
            .filter_map(|(i, j)| lines.get(*i)?.tokens.get(*j))
            .map(|t| t.text.trim())
            .collect();
        let code = match (self.lines.is_empty(), self.tokens.len(), texts.len()) {
            (true, 0, _) => None,
            (true, n, 1) => Some(format!(
                "{} at {}",
                texts.iter().next().copied().unwrap_or_default(),
                plural(n, "place", "places")
            )),
            _ => Some(plural(self.code_lines().len(), "line", "lines")),
        };
        let said = (!self.comments.is_empty()).then(|| {
            format!(
                "what orbatlas's own comment says ({}, marked at the edge)",
                plural(self.comments.len(), "line", "lines")
            )
        });
        match (code, said) {
            (Some(c), Some(s)) => Some(format!("{c}, and {s}")),
            (c, s) => c.or(s),
        }
    }
}

/// A name the decompiler makes of its own and numbers by order: `iVar1`, `uVar3`, `pSVar2`,
/// `ppuVar4`, `xVar3`.
pub fn generated(name: &str) -> bool {
    let Some(at) = name.find("Var") else {
        return false;
    };
    let (head, tail) = (&name[..at], &name[at + 3..]);
    let head_ok = match head.char_indices().last() {
        None => false,
        Some((k, last)) => {
            let lower = &head[..k];
            lower.chars().all(|c| c.is_ascii_lowercase())
                && (last.is_ascii_lowercase() || (last.is_ascii_uppercase() && !lower.is_empty()))
        }
    };
    head_ok && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit())
}

/// A line that holds a comment and nothing else.
fn comment_line(line: &CodeLine) -> bool {
    line.tokens.iter().any(|t| t.kind == TokenKind::Comment)
        && line
            .tokens
            .iter()
            .all(|t| t.kind == TokenKind::Comment || t.text.trim().is_empty())
}

/// A token as compared: its text, what it claims (`said`), and whether it is a generated name.
#[derive(Clone, Debug)]
struct Tok<'a> {
    at: usize,
    text: &'a str,
    kind: TokenKind,
    said: Option<&'a str>,
    generated: bool,
}

/// A line's tokens that are not blank.
fn toks(line: &CodeLine) -> Vec<Tok<'_>> {
    line.tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.text.trim().is_empty())
        .map(|(at, t): (usize, &Token)| Tok {
            at,
            text: t.text.trim(),
            kind: t.kind,
            said: t.said.as_ref().map(|s| s.words.as_str()),
            generated: is_name(t.kind) && generated(t.text.trim()),
        })
        .collect()
}

fn is_name(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::Variable | TokenKind::Parameter)
}

/// Whether a token of this kind may differ on a line that keeps its shape.
fn may_differ(kind: TokenKind) -> bool {
    !matches!(
        kind,
        TokenKind::Operator | TokenKind::Syntax | TokenKind::Keyword
    )
}

/// A local's declaration: its type's tokens, its name, `;`.
fn declaration(toks: &[Tok<'_>]) -> bool {
    match toks {
        [ty @ .., name, end] => {
            end.text == ";"
                && is_name(name.kind)
                && !ty.is_empty()
                && ty
                    .iter()
                    .all(|t| matches!(t.kind, TokenKind::Type | TokenKind::Operator))
        }
        _ => false,
    }
}

/// A line's key: its tokens' texts and claims, each generated name through `name`.
fn key(toks: &[Tok<'_>], name: &dyn Fn(&str) -> String) -> Vec<String> {
    toks.iter()
        .map(|t| {
            let text = if t.generated {
                name(t.text)
            } else {
                t.text.to_string()
            };
            match t.said {
                Some(s) => format!("{text}\u{1}{s}"),
                None => text,
            }
        })
        .collect()
}

/// The comment blocks of `lines` (runs of lines holding a comment alone), each with what it
/// says, its words joined however they wrap.
fn comment_blocks(lines: &[CodeLine]) -> Vec<(Vec<usize>, String)> {
    let mut out: Vec<(Vec<usize>, String)> = Vec::new();
    let mut last: Option<usize> = None;
    for (i, l) in lines.iter().enumerate() {
        if !comment_line(l) {
            continue;
        }
        let words: String = l
            .tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        match out.last_mut() {
            Some((at, said)) if last == Some(i.wrapping_sub(1)) => {
                at.push(i);
                said.push(' ');
                said.push_str(&words);
            }
            _ => out.push((vec![i], words)),
        }
        last = Some(i);
    }
    out
}

/// What `after` changes of `before`, by the lines and tokens of `after` (the module's rules).
pub fn changes(before: &[CodeLine], after: &[CodeLine]) -> CodeChange {
    let mut out = CodeChange::default();
    // orbatlas's own comments, by what they say.
    let said_before: BTreeSet<String> =
        comment_blocks(before).into_iter().map(|(_, s)| s).collect();
    for (at, said) in comment_blocks(after) {
        if !said_before.contains(&said) {
            out.comments.extend(at);
        }
    }
    // The code: its lines, the comments left out.
    let code = |lines: &[CodeLine]| -> Vec<usize> {
        (0..lines.len())
            .filter(|&i| !comment_line(&lines[i]))
            .collect()
    };
    let (old_at, new_at) = (code(before), code(after));
    let old: Vec<Vec<Tok<'_>>> = old_at.iter().map(|&i| toks(&before[i])).collect();
    let new: Vec<Vec<Tok<'_>>> = new_at.iter().map(|&i| toks(&after[i])).collect();
    // Each generated name of `after` matched to the one of `before` at the same places: the lines
    // that read the same with every generated name taken away, paired in order, vote.
    let wild = |_: &str| "\u{0}".to_string();
    let old_wild: Vec<Vec<String>> = old.iter().map(|t| key(t, &wild)).collect();
    let new_wild: Vec<Vec<String>> = new.iter().map(|t| key(t, &wild)).collect();
    let mut votes: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    // A declaration says nothing of which is which: the decompiler declares its locals in the
    // order of their numbers.
    for (i, j) in kept(&old_wild, &new_wild) {
        if declaration(&old[i]) {
            continue;
        }
        for (a, b) in old[i].iter().zip(&new[j]) {
            if a.generated && b.generated {
                *votes.entry((a.text, b.text)).or_default() += 1;
            }
        }
    }
    let mut ranked: Vec<((&str, &str), usize)> = votes.into_iter().collect();
    ranked.sort_by(|(x, n), (y, m)| m.cmp(n).then(x.cmp(y)));
    let mut to_old: BTreeMap<&str, &str> = BTreeMap::new();
    let mut taken: BTreeSet<&str> = BTreeSet::new();
    for ((a, b), _) in ranked {
        if !to_old.contains_key(b) && !taken.contains(a) {
            to_old.insert(b, a);
            taken.insert(a);
        }
    }
    // A generated name of `after` matched to none reads as itself, unless that name of `before`
    // is another's now: then as a name `before` has not.
    let rename = |n: &str| match to_old.get(n) {
        Some(a) => a.to_string(),
        None if taken.contains(n) => format!("\u{2}{n}"),
        None => n.to_string(),
    };
    let same = |n: &str| n.to_string();
    let old_keys: Vec<Vec<String>> = old.iter().map(|t| key(t, &same)).collect();
    let new_keys: Vec<Vec<String>> = new.iter().map(|t| key(t, &rename)).collect();
    let known: BTreeSet<&Vec<String>> = old_keys.iter().collect();
    // Each changed line paired with a line of `before` of its shape: one between the same two
    // kept lines first, else any line of `before` that is kept by none.
    let mut kept = kept(&old_keys, &new_keys);
    let paired: BTreeSet<usize> = kept.iter().map(|(i, _)| *i).collect();
    kept.push((old.len(), new.len()));
    let shaped = |i: usize, j: usize| {
        old[i].len() == new[j].len()
            && old[i]
                .iter()
                .zip(&new[j])
                .all(|(a, b)| a.text == b.text || (a.kind == b.kind && may_differ(a.kind)))
    };
    let alike = |i: usize, j: usize| {
        old_keys[i]
            .iter()
            .zip(&new_keys[j])
            .filter(|(a, b)| a == b)
            .count()
    };
    let mut used: BTreeSet<usize> = BTreeSet::new();
    let (mut i0, mut j0) = (0, 0);
    for (ki, kj) in kept {
        for j in j0..kj {
            if known.contains(&new_keys[j]) {
                continue;
            }
            let line = new_at[j];
            let best = |from: &mut dyn Iterator<Item = usize>| {
                from.filter(|&i| !used.contains(&i) && !paired.contains(&i) && shaped(i, j))
                    .max_by_key(|&i| (alike(i, j), std::cmp::Reverse(i)))
            };
            let partner = best(&mut (i0..ki)).or_else(|| best(&mut (0..old.len())));
            match partner {
                Some(i) => {
                    used.insert(i);
                    for (k, (a, b)) in old_keys[i].iter().zip(&new_keys[j]).enumerate() {
                        if a != b {
                            out.tokens.push((line, new[j][k].at));
                        }
                    }
                }
                None => out.lines.push(line),
            }
        }
        (i0, j0) = (ki + 1, kj + 1);
    }
    out.tokens.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::Said;

    /// A line of the C from its tokens, each `kind:text` (`v` a variable, `p` a parameter, `t` a
    /// type, `f` a function, `c` a constant, `o` an operator, `k` a keyword, `m` a comment, `s`
    /// syntax), split at spaces; a leading `|` keeps the line's indentation as one blank token.
    fn line(spec: &str) -> CodeLine {
        let mut tokens = Vec::new();
        for (n, part) in spec.split(' ').enumerate() {
            if n > 0 {
                tokens.push(tok(TokenKind::Syntax, " "));
            }
            let (k, text) = part.split_once(':').unwrap_or(("s", part));
            let kind = match k {
                "v" => TokenKind::Variable,
                "p" => TokenKind::Parameter,
                "t" => TokenKind::Type,
                "f" => TokenKind::Function,
                "c" => TokenKind::Constant,
                "o" => TokenKind::Operator,
                "k" => TokenKind::Keyword,
                "m" => TokenKind::Comment,
                _ => TokenKind::Syntax,
            };
            tokens.push(tok(kind, text));
        }
        CodeLine {
            tokens,
            calls: Vec::new(),
            addresses: Vec::new(),
        }
    }

    fn tok(kind: TokenKind, text: &str) -> Token {
        Token {
            text: text.into(),
            kind,
            said: None,
            subject: None,
            value: None,
        }
    }

    fn c(lines: &[&str]) -> Vec<CodeLine> {
        lines.iter().map(|l| line(l)).collect()
    }

    /// An invented function of the shape a decompiled C has: a signature, its declarations,
    /// orbatlas's comment, and statements over three generated locals.
    const BEFORE: &[&str] = &[
        "m:/* m:not m:named m:yet m:*/",
        "t:int4 f:sceInventedRun ( t:int4 p:param_1 )",
        "{",
        "t:int4 v:iVar1 ;",
        "t:int8 v:lVar2 ;",
        "t:int4 v:iVar3 ;",
        "m:/* m:prototype: m:ours, m:from m:measured/ m:*/",
        "v:lVar2 o:= f:fn_100 ( p:param_1 ) ;",
        "v:iVar1 o:= c:0x80020001 ;",
        "k:if ( v:lVar2 o:== c:0 ) {",
        "v:iVar3 o:= f:fn_200 ( p:param_1 , c:0 ) ;",
        "v:iVar1 o:= v:iVar3 ;",
        "}",
        "k:return v:iVar1 ;",
        "}",
    ];

    /// The same C decompiled again with its locals renumbered (iVar1 → iVar2, lVar2 → lVar3,
    /// iVar3 → iVar1) and declared in another order.
    const RENUMBERED: &[&str] = &[
        "m:/* m:not m:named m:yet m:*/",
        "t:int4 f:sceInventedRun ( t:int4 p:param_1 )",
        "{",
        "t:int4 v:iVar1 ;",
        "t:int4 v:iVar2 ;",
        "t:int8 v:lVar3 ;",
        "m:/* m:prototype: m:ours, m:from m:measured/ m:*/",
        "v:lVar3 o:= f:fn_100 ( p:param_1 ) ;",
        "v:iVar2 o:= c:0x80020001 ;",
        "k:if ( v:lVar3 o:== c:0 ) {",
        "v:iVar1 o:= f:fn_200 ( p:param_1 , c:0 ) ;",
        "v:iVar2 o:= v:iVar1 ;",
        "}",
        "k:return v:iVar2 ;",
        "}",
    ];

    #[test]
    fn generated_names_are_the_decompilers_numbered_ones() {
        for n in [
            "iVar1", "uVar3", "xVar12", "pSVar2", "ppuVar4", "pfVar1", "auVar5",
        ] {
            assert!(generated(n), "{n}");
        }
        // The control: names a person or the C's own spelling gives.
        for n in [
            "Var1", "iVar", "result", "param_1", "local_28", "IVar1", "iVarX", "my_Var1",
        ] {
            assert!(!generated(n), "{n}");
        }
    }

    /// A C decompiled again whose generated names renumbered and whose declarations moved is not
    /// changed. The control: the same C with one statement's constant changed marks that token
    /// alone, and one whose statement changed shape marks that line whole.
    #[test]
    fn a_renumbering_of_generated_names_is_no_change() {
        let change = changes(&c(BEFORE), &c(RENUMBERED));
        assert!(change.is_empty(), "{change:?}");
        assert_eq!(change.words(&c(RENUMBERED)), None);
        // The controls.
        let mut constant = RENUMBERED.to_vec();
        constant[8] = "v:iVar2 o:= c:0x80020002 ;";
        let after = c(&constant);
        let change = changes(&c(BEFORE), &after);
        let at = after[8]
            .tokens
            .iter()
            .position(|t| t.text == "0x80020002")
            .expect("the constant");
        assert_eq!(change.tokens, vec![(8, at)]);
        assert!(change.lines.is_empty() && change.comments.is_empty());
        assert_eq!(
            change.words(&after).as_deref(),
            Some("0x80020002 at 1 place")
        );
        let mut shape = RENUMBERED.to_vec();
        shape[11] = "v:iVar2 o:= v:iVar1 o:+ c:1 ;";
        let change = changes(&c(BEFORE), &c(&shape));
        assert_eq!(change.lines, vec![11]);
        assert!(change.tokens.is_empty());
        assert_eq!(change.words(&c(&shape)).as_deref(), Some("1 line"));
    }

    /// A local a person renamed is marked at its uses, the declaration's name with them, and said
    /// as the name at its places; the C renumbered around it at the same time changes nothing
    /// more. The control: renamed in the C before as well, nothing is marked.
    #[test]
    fn a_renamed_local_is_marked_at_its_places() {
        let renamed: Vec<String> = RENUMBERED
            .iter()
            .map(|l| l.replace("v:iVar2 ", "v:result "))
            .collect();
        let after: Vec<&str> = renamed.iter().map(String::as_str).collect();
        let after = c(&after);
        let change = changes(&c(BEFORE), &after);
        assert!(change.lines.is_empty(), "{change:?}");
        let marked: Vec<&str> = change
            .tokens
            .iter()
            .map(|(i, j)| after[*i].tokens[*j].text.as_str())
            .collect();
        assert_eq!(marked, vec!["result"; 4]);
        assert_eq!(change.words(&after).as_deref(), Some("result at 4 places"));
        // The control.
        let before: Vec<String> = BEFORE
            .iter()
            .map(|l| l.replace("v:iVar1 ", "v:result "))
            .collect();
        let before: Vec<&str> = before.iter().map(String::as_str).collect();
        assert!(changes(&c(&before), &after).is_empty());
    }

    /// A function named: its name in the signature is marked where what it claims changed, and
    /// the comment orbatlas writes over the prototype is marked apart, as what it says changed,
    /// however it wraps. The controls: the comment rewrapped alone marks nothing, and the name
    /// with the same claim is not marked.
    #[test]
    fn a_function_named_marks_its_name_and_the_comment_apart() {
        let claimed = |lines: &mut [CodeLine], words: &str| {
            let t = lines[1]
                .tokens
                .iter_mut()
                .find(|t| t.kind == TokenKind::Function)
                .expect("the name");
            t.said = Some(Said {
                kind: "x".into(),
                mark: "◐".into(),
                words: words.into(),
            });
        };
        let mut before = c(BEFORE);
        claimed(&mut before, "ours, from measured/");
        let mut text = RENUMBERED.to_vec();
        text[6] = "m:/* m:prototype: m:from m:names/,";
        text.insert(7, "m:a m:person's m:declaration m:*/");
        let mut after = c(&text);
        claimed(&mut after, "ours, from names/");
        let change = changes(&before, &after);
        let name = after[1]
            .tokens
            .iter()
            .position(|t| t.kind == TokenKind::Function)
            .expect("the name");
        assert_eq!(change.tokens, vec![(1, name)]);
        assert_eq!(change.comments, vec![6, 7]);
        assert!(change.lines.is_empty());
        assert_eq!(
            change.words(&after).as_deref(),
            Some(
                "sceInventedRun at 1 place, and what orbatlas's own comment says (2 lines, \
                 marked at the edge)"
            )
        );
        // The controls.
        let mut wrapped = RENUMBERED.to_vec();
        wrapped[6] = "m:/* m:prototype: m:ours,";
        wrapped.insert(7, "m:from m:measured/ m:*/");
        let mut after = c(&wrapped);
        claimed(&mut after, "ours, from measured/");
        assert!(changes(&before, &after).is_empty());
    }

    /// A local the decompiler adds renumbers the ones after it: the added one's lines are changed,
    /// the others' are not. The control: the renumbered lines are marked when the names are
    /// compared as text.
    #[test]
    fn a_local_added_marks_its_own_lines_alone() {
        let more = vec![
            "m:/* m:not m:named m:yet m:*/",
            "t:int4 f:sceInventedRun ( t:int4 p:param_1 )",
            "{",
            "t:int4 v:iVar1 ;",
            "t:int4 v:iVar2 ;",
            "t:int8 v:lVar3 ;",
            "t:int4 v:iVar4 ;",
            "m:/* m:prototype: m:ours, m:from m:measured/ m:*/",
            "v:lVar3 o:= f:fn_100 ( p:param_1 ) ;",
            "v:iVar2 o:= c:0x80020001 ;",
            "k:if ( v:lVar3 o:== c:0 ) {",
            "v:iVar1 o:= f:fn_200 ( p:param_1 , c:0 ) ;",
            "v:iVar4 o:= f:fn_300 ( ) ;",
            "v:iVar2 o:= v:iVar1 ;",
            "}",
            "k:return v:iVar2 ;",
            "}",
        ];
        let change = changes(&c(BEFORE), &c(&more));
        assert_eq!(change.code_lines(), vec![6, 12], "{change:?}");
        assert!(change.comments.is_empty());
        // The control: as text, every line naming a renumbered local differs.
        let text = |lines: &[CodeLine]| -> Vec<String> {
            lines
                .iter()
                .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
                .collect()
        };
        let before = text(&c(BEFORE));
        let as_text = text(&c(&more))
            .iter()
            .filter(|l| !before.contains(l))
            .count();
        assert!(as_text > 2, "{as_text}");
    }
}
