// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! mdoc(7), the macro language of FreeBSD's manual pages, rendered to lines of text (ps4-abi ABI-66): the
//! subset FreeBSD's section 2 and 3 pages use. mandoc is not in the chain.
//!
//! ⚠ A macro or an escape it does not know is shown as written and listed in [`Page::unknown`], never
//! dropped: a page that silently lost a line would read as complete.
//!
//! The pages are BSD-licensed and read from the pinned trees at run time; nothing rendered here is
//! written anywhere.

/// One rendered line before filling. A blank line has no text and no hang.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    /// Columns before the line, or before its hang.
    pub indent: usize,
    /// What the first line carries before the text — a list's tag or bullet — padded to the body's
    /// indent; the text's continuation lines are indented past it.
    pub hang: String,
    pub text: String,
    /// A display's line, kept as written and never refilled.
    pub literal: bool,
}

/// A page rendered.
#[derive(Debug, Clone, Default)]
pub struct Page {
    /// `.Dt`: `OPEN(2)`.
    pub title: Option<String>,
    /// The names of the NAME section's `.Nm`.
    pub names: Vec<String>,
    /// The `.Nd` line: what the page says the function does, in one line.
    pub description: Option<String>,
    pub lines: Vec<Line>,
    /// Every macro and escape not rendered, each with its line, shown as written in [`Self::lines`].
    pub unknown: Vec<String>,
}

/// The `.Nd` line of a page, rendered.
pub fn description(text: &str) -> Option<String> {
    render(text).description
}

/// The indent of a section's body; a heading sits at 0 and a subsection's at 2.
const BODY: usize = 4;

const NBSP: char = '\u{a0}';

/// The macros that may be called from within a macro line.
const CALLABLE: &[&str] = &[
    "Ac", "Ad", "An", "Ao", "Ap", "Aq", "Ar", "At", "Bc", "Bo", "Bq", "Brc", "Bro", "Brq", "Bsx",
    "Bx", "Cd", "Cm", "Dc", "Do", "Dq", "Dv", "Dx", "Ec", "Em", "Eo", "Er", "Ev", "Fa", "Fc", "Fl",
    "Fn", "Ft", "Fx", "Ic", "In", "Li", "Lk", "Ms", "Mt", "Nm", "No", "Ns", "Nx", "Oc", "Oo", "Op",
    "Ox", "Pa", "Pc", "Pf", "Po", "Pq", "Qc", "Ql", "Qo", "Qq", "Sc", "So", "Sq", "St", "Sx", "Sy",
    "Ta", "Tn", "Ux", "Va", "Vt", "Xc", "Xo", "Xr",
];

/// Macros that change nothing in plain text.
const INERT: &[&str] = &[
    "Dd", "Os", "Bf", "Ef", "Bk", "Ek", "Tg", "ad", "na", "hy", "nh", "ne", "Ud",
];

#[derive(Debug, Clone)]
struct Tok {
    text: String,
    quoted: bool,
}

impl Tok {
    fn is(&self, s: &str) -> bool {
        !self.quoted && self.text == s
    }
}

fn is_macro(t: &Tok) -> bool {
    !t.quoted && CALLABLE.contains(&t.text.as_str())
}

fn closing(t: &Tok) -> bool {
    !t.quoted
        && matches!(
            t.text.as_str(),
            "." | "," | ";" | ":" | "?" | "!" | ")" | "]"
        )
}

fn opening(t: &Tok) -> bool {
    !t.quoted && matches!(t.text.as_str(), "(" | "[")
}

fn delimiter(t: &Tok) -> bool {
    closing(t) || opening(t) || t.is("|")
}

/// A macro line's arguments: double-quoted groups (`""` inside is a quote) or bare words; an
/// escaped space does not split a word.
fn tokens(rest: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
            chars.next();
        }
        let Some(&first) = chars.peek() else { break };
        let mut s = String::new();
        let quoted = first == '"';
        if quoted {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        s.push('"');
                        continue;
                    }
                    break;
                }
                s.push(c);
                if c == '\\' {
                    s.extend(chars.next());
                }
            }
        } else {
            while let Some(&c) = chars.peek() {
                if c == ' ' || c == '\t' {
                    break;
                }
                chars.next();
                s.push(c);
                if c == '\\' {
                    s.extend(chars.next());
                }
            }
        }
        out.push(Tok { text: s, quoted });
    }
    out
}

/// Tabs as spaces to the next stop of eight columns.
fn expand_tabs(s: &str) -> String {
    let mut out = String::new();
    let mut column = 0;
    for c in s.chars() {
        if c == '\t' {
            let n = 8 - column % 8;
            out.push_str(&" ".repeat(n));
            column += n;
        } else {
            out.push(c);
            column += 1;
        }
    }
    out
}

/// A line with its `\"` comment cut off.
fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            if bytes.get(i + 1) == Some(&b'"') {
                return &line[..i];
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    line
}

/// roff's special characters, `\(xx` and `\[name]`.
fn special(name: &str) -> Option<&'static str> {
    Some(match name {
        "em" => "—",
        "en" => "–",
        "hy" | "mi" => "-",
        "lq" => "“",
        "rq" => "”",
        "oq" => "‘",
        "cq" => "’",
        "aq" => "'",
        "dq" => "\"",
        "bu" => "•",
        "co" => "©",
        "rg" => "®",
        "tm" => "™",
        "de" => "°",
        "+-" => "±",
        "mu" => "×",
        "di" => "÷",
        "<=" => "≤",
        ">=" => "≥",
        "!=" => "≠",
        "==" => "≡",
        "->" => "→",
        "<-" => "←",
        "ua" => "↑",
        "da" => "↓",
        "ti" | "ap" => "~",
        "ha" => "^",
        "ga" => "`",
        "aa" => "´",
        "sc" => "§",
        "ps" => "¶",
        "pl" => "+",
        "eq" => "=",
        "sl" => "/",
        "rs" => "\\",
        "ba" | "or" => "|",
        "br" => "│",
        "lB" => "[",
        "rB" => "]",
        "lC" => "{",
        "rC" => "}",
        "la" => "⟨",
        "ra" => "⟩",
        "Fo" => "«",
        "Fc" => "»",
        "ul" => "_",
        "dg" => "†",
        "ss" => "ß",
        "ae" => "æ",
        "pi" => "π",
        "if" => "∞",
        _ => return None,
    })
}

/// mdoc's predefined strings, `\*x`, `\*(xx` and `\*[name]`.
fn string(name: &str) -> Option<&'static str> {
    Some(match name {
        "q" => "\"",
        "Lt" => "<",
        "Gt" => ">",
        "Le" => "≤",
        "Ge" => "≥",
        "Pi" => "π",
        "If" => "∞",
        "Na" => "NaN",
        "Ba" => "|",
        "lq" => "“",
        "rq" => "”",
        "R" => "®",
        "Tm" => "™",
        _ => return None,
    })
}

/// Text with its escapes resolved; one not known is kept as written and reported.
fn unescape(s: &str, unknown: &mut Vec<String>) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // The name after `(` (two characters), `[` (to `]`) or neither (one character), from `at`.
    let name = |at: usize| -> (String, usize) {
        match c.get(at) {
            Some('(') => (c.iter().skip(at + 1).take(2).collect(), at + 3),
            Some('[') => {
                let end = (at + 1..c.len()).find(|&k| c[k] == ']').unwrap_or(c.len());
                (c[at + 1..end].iter().collect(), end + 1)
            }
            Some(&x) => (x.to_string(), at + 1),
            None => (String::new(), at),
        }
    };
    while i < c.len() {
        if c[i] != '\\' {
            out.push(c[i]);
            i += 1;
            continue;
        }
        let Some(&e) = c.get(i + 1) else {
            out.push('\\');
            break;
        };
        let start = i;
        i += 2;
        let resolved: Option<String> = match e {
            'e' | '\\' => Some("\\".into()),
            '-' => Some("-".into()),
            '.' => Some(".".into()),
            '\'' => Some("'".into()),
            '`' => Some("`".into()),
            '&' | '|' | '^' | '%' | ':' | ')' | 'c' => Some(String::new()),
            ' ' | '~' | '0' => Some(NBSP.to_string()),
            'f' => {
                i = name(i).1;
                Some(String::new())
            }
            's' => {
                if matches!(c.get(i), Some('+' | '-')) {
                    i += 1;
                }
                i = match c.get(i) {
                    Some('(' | '[') => name(i).1,
                    Some(d) if d.is_ascii_digit() => i + 1,
                    _ => i,
                };
                Some(String::new())
            }
            '(' | '[' => {
                let (n, next) = name(i - 1);
                i = next;
                special(&n).map(str::to_string)
            }
            '*' => {
                let (n, next) = name(i);
                i = next;
                string(&n).map(str::to_string)
            }
            _ => None,
        };
        match resolved {
            Some(r) => out.push_str(&r),
            None => {
                let raw: String = c[start..i.min(c.len())].iter().collect();
                unknown.push(format!("escape {raw}"));
                out.push_str(&raw);
            }
        }
    }
    out
}

/// Words joined with mdoc's spacing: none before closing punctuation, none after opening, none
/// after `Ns`, none at all while `.Sm off`.
#[derive(Debug, Default)]
struct Words {
    s: String,
    nospace: bool,
    tight: bool,
}

impl Words {
    fn sub(&self) -> Words {
        Words {
            tight: self.tight,
            ..Words::default()
        }
    }

    fn word(&mut self, w: &str) {
        if w.is_empty() {
            return;
        }
        if !self.s.is_empty() && !self.nospace && !self.tight {
            self.s.push(' ');
        }
        self.s.push_str(w);
        self.nospace = false;
    }

    fn attach(&mut self, w: &str) {
        self.s.push_str(w);
        self.nospace = false;
    }

    fn open(&mut self, w: &str) {
        self.word(w);
        self.nospace = true;
    }

    fn take(&mut self) -> String {
        self.nospace = false;
        std::mem::take(&mut self.s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Tag,
    Hang,
    Ohang,
    Inset,
    Bullet,
    Dash,
    Enum,
    Item,
    Column,
}

#[derive(Debug, Clone)]
enum Kind {
    Display {
        literal: bool,
    },
    List {
        kind: ListKind,
        compact: bool,
        count: usize,
    },
}

#[derive(Debug, Clone)]
struct Block {
    kind: Kind,
    /// Where an item's tag or bullet starts.
    base: usize,
    /// Where the body's text starts.
    body: usize,
}

/// A `-width` or `-offset` argument in columns: a scaled number (`6n`), `indent`, a macro's name
/// (`Er`: the width mdoc gives what that macro holds), or a string whose length it is.
fn columns(arg: &str) -> usize {
    match arg {
        "indent" => 6,
        "indent-two" => 12,
        "left" => 0,
        "Ft" => 8,
        "Cm" | "Em" | "Fl" | "Ic" | "Nm" | "Xr" => 10,
        "Ad" | "Ar" | "Cd" | "Dv" | "Fa" | "In" | "Va" | "Vt" => 12,
        "Ev" => 15,
        "Fn" | "Li" | "Sx" => 16,
        "Er" => 17,
        _ => {
            let digits: String = arg.chars().take_while(char::is_ascii_digit).collect();
            let unit = &arg[digits.len()..];
            match digits.parse::<usize>() {
                Ok(n) if matches!(unit, "" | "n" | "m" | "v") => n,
                _ => arg.chars().count() + 2,
            }
        }
    }
    .min(24)
}

fn standard(name: &str) -> Option<&'static str> {
    Some(match name {
        "-ansiC" | "-ansiC-89" => "ANSI X3.159-1989 (“ANSI C89”)",
        "-isoC" | "-isoC-90" => "ISO/IEC 9899:1990 (“ISO C90”)",
        "-isoC-99" => "ISO/IEC 9899:1999 (“ISO C99”)",
        "-isoC-2011" => "ISO/IEC 9899:2011 (“ISO C11”)",
        "-p1003.1" => "IEEE Std 1003.1 (“POSIX.1”)",
        "-p1003.1-88" => "IEEE Std 1003.1-1988 (“POSIX.1”)",
        "-p1003.1-90" => "IEEE Std 1003.1-1990 (“POSIX.1”)",
        "-p1003.1-96" => "ISO/IEC 9945-1:1996 (“POSIX.1”)",
        "-p1003.1-2001" => "IEEE Std 1003.1-2001 (“POSIX.1”)",
        "-p1003.1-2004" => "IEEE Std 1003.1-2004 (“POSIX.1”)",
        "-p1003.1-2008" => "IEEE Std 1003.1-2008 (“POSIX.1”)",
        "-p1003.1b" | "-p1003.1b-93" => "IEEE Std 1003.1b-1993 (“POSIX.1b”)",
        "-p1003.1c" | "-p1003.1c-95" => "IEEE Std 1003.1c-1995 (“POSIX.1c”)",
        "-p1003.1i-95" => "IEEE Std 1003.1i-1995 (“POSIX.1i”)",
        "-p1003.1j-2000" => "IEEE Std 1003.1j-2000 (“POSIX.1j”)",
        "-p1003.2" | "-p1003.2-92" => "IEEE Std 1003.2-1992 (“POSIX.2”)",
        "-susv2" => "Version 2 of the Single UNIX Specification (“SUSv2”)",
        "-susv3" => "Version 3 of the Single UNIX Specification (“SUSv3”)",
        "-susv4" => "Version 4 of the Single UNIX Specification (“SUSv4”)",
        "-svid4" => "System V Interface Definition, Fourth Edition (“SVID4”)",
        "-xpg4" => "X/Open Portability Guide Issue 4 (“XPG4”)",
        "-xpg4.2" => "X/Open Portability Guide Issue 4, Version 2 (“XPG4.2”)",
        "-xsh5" => "X/Open System Interfaces and Headers Issue 5 (“XSH5”)",
        _ => return None,
    })
}

fn att(version: &str) -> Option<String> {
    Some(match version {
        "v1" | "v2" | "v3" | "v4" | "v5" | "v6" | "v7" => {
            format!("Version {} AT&T UNIX", &version[1..])
        }
        "32v" => "AT&T UNIX v32".into(),
        "III" => "AT&T System III UNIX".into(),
        "V" => "AT&T System V UNIX".into(),
        "V.1" | "V.2" | "V.3" | "V.4" => {
            format!("AT&T System V Release {} UNIX", &version[2..])
        }
        _ => return None,
    })
}

fn library(name: &str) -> String {
    let what = match name {
        "libc" => "Standard C Library",
        "libm" => "Math Library",
        "libpthread" => "POSIX Threads Library",
        "libthr" => "1:1 Threading Library",
        "librt" => "POSIX Real-time Library",
        "libutil" => "System Utilities Library",
        _ => return format!("library “{name}”"),
    };
    format!("{what} ({name}, -l{})", name.trim_start_matches("lib"))
}

#[derive(Default)]
struct Renderer {
    page: Page,
    para: Words,
    /// The current item's tag or bullet, for the paragraph's first line.
    hang: Option<String>,
    blocks: Vec<Block>,
    section: String,
    nf: bool,
    /// `.Fo`: the function and its arguments so far.
    fo: Option<(String, Vec<String>)>,
    /// `.Rs`: a reference's parts so far.
    rs: Option<Vec<String>>,
    /// `.It Xo`: a tag spanning lines until `.Xc`.
    tag: Option<Words>,
    xc: bool,
}

impl Renderer {
    fn un(&mut self, t: &Tok) -> String {
        unescape(&t.text, &mut self.page.unknown)
    }

    fn indent(&self) -> usize {
        self.blocks.last().map_or(BODY, |b| b.body)
    }

    fn literal(&self) -> bool {
        self.nf
            || self
                .blocks
                .iter()
                .any(|b| matches!(b.kind, Kind::Display { literal: true }))
    }

    fn push(&mut self, line: Line) {
        self.page.lines.push(line);
    }

    fn emit(&mut self, indent: usize, text: String, literal: bool) {
        self.push(Line {
            indent,
            hang: String::new(),
            text,
            literal,
        });
    }

    fn blank(&mut self) {
        if self
            .page
            .lines
            .last()
            .is_some_and(|l| *l != Line::default())
        {
            self.push(Line::default());
        }
    }

    fn flush(&mut self) {
        let text = self.para.take();
        let text = text.trim().to_string();
        let hang = self.hang.take();
        if text.is_empty() && hang.is_none() {
            return;
        }
        let indent = self.indent();
        match hang {
            Some(h) => {
                let at = indent.saturating_sub(h.chars().count());
                self.push(Line {
                    indent: at,
                    hang: h,
                    text,
                    literal: false,
                });
            }
            None => self.emit(indent, text, false),
        }
    }

    /// Tokens rendered into `w`, calling each callable macro among them.
    fn inline(&mut self, toks: &[Tok], w: &mut Words) {
        let mut i = 0;
        while i < toks.len() {
            if is_macro(&toks[i]) {
                i = self.call(toks, i, w);
            } else {
                self.text(&toks[i], w);
                i += 1;
            }
        }
    }

    fn inline_string(&mut self, toks: &[Tok]) -> String {
        let mut w = self.para.sub();
        self.inline(toks, &mut w);
        w.take()
    }

    fn text(&mut self, t: &Tok, w: &mut Words) {
        let s = self.un(t);
        if closing(t) {
            w.attach(&s);
        } else if opening(t) {
            w.open(&s);
        } else {
            w.word(&s);
        }
    }

    /// Arguments up to the next callable macro, from `j`.
    fn plain(&mut self, toks: &[Tok], mut j: usize, w: &mut Words) -> usize {
        while j < toks.len() && !is_macro(&toks[j]) {
            self.text(&toks[j], w);
            j += 1;
        }
        j
    }

    /// Whether `toks[j]` is an argument: there, not a macro, not punctuation.
    fn argument(toks: &[Tok], j: usize) -> bool {
        toks.get(j).is_some_and(|t| !is_macro(t) && !delimiter(t))
    }

    /// The callable macro at `toks[i]`, into `w`; returns the index after what it consumed.
    fn call(&mut self, toks: &[Tok], i: usize, w: &mut Words) -> usize {
        let name = toks[i].text.clone();
        let mut j = i + 1;
        let enclosure = |n: &str| -> Option<(&'static str, &'static str)> {
            Some(match n {
                "Dq" | "Do" | "Dc" => ("“", "”"),
                "Sq" | "So" | "Sc" | "Ql" => ("‘", "’"),
                "Pq" | "Po" | "Pc" => ("(", ")"),
                "Bq" | "Bo" | "Bc" | "Op" | "Oo" | "Oc" => ("[", "]"),
                "Brq" | "Bro" | "Brc" => ("{", "}"),
                "Aq" | "Ao" | "Ac" => ("⟨", "⟩"),
                "Qq" | "Qo" | "Qc" => ("\"", "\""),
                _ => return None,
            })
        };
        match name.as_str() {
            "Ns" => w.nospace = true,
            "Ap" => {
                w.attach("'");
                w.nospace = true;
            }
            "Pf" => {
                if let Some(t) = toks.get(j) {
                    let s = self.un(t);
                    w.word(&s);
                    w.nospace = true;
                    j += 1;
                }
            }
            "Fn" => {
                if Self::argument(toks, j) {
                    let f = self.un(&toks[j]);
                    j += 1;
                    let mut args = Vec::new();
                    while Self::argument(toks, j) {
                        args.push(self.un(&toks[j]));
                        j += 1;
                    }
                    w.word(&format!("{f}({})", args.join(", ")));
                }
            }
            "Xr" => {
                if Self::argument(toks, j) {
                    let page = self.un(&toks[j]);
                    j += 1;
                    if Self::argument(toks, j) {
                        let section = self.un(&toks[j]);
                        j += 1;
                        w.word(&format!("{page}({section})"));
                    } else {
                        w.word(&page);
                    }
                }
            }
            "Fl" => {
                if !Self::argument(toks, j) {
                    w.word("-");
                }
                while j < toks.len() && !is_macro(&toks[j]) {
                    if delimiter(&toks[j]) {
                        self.text(&toks[j], w);
                    } else {
                        let s = self.un(&toks[j]);
                        w.word(&format!("-{s}"));
                    }
                    j += 1;
                }
            }
            "Ar" | "Pa" | "Nm" if !Self::argument(toks, j) => {
                let s = match name.as_str() {
                    "Ar" => "file ...".to_string(),
                    "Pa" => "~".to_string(),
                    _ => self.page.names.first().cloned().unwrap_or_default(),
                };
                w.word(&s);
                j = self.plain(toks, j, w);
            }
            "In" => {
                if Self::argument(toks, j) {
                    let s = self.un(&toks[j]);
                    w.word(&format!("<{s}>"));
                    j += 1;
                }
            }
            "Lk" => {
                if Self::argument(toks, j) {
                    let url = self.un(&toks[j]);
                    j += 1;
                    if Self::argument(toks, j) {
                        let mut label = w.sub();
                        while Self::argument(toks, j) {
                            self.text(&toks[j], &mut label);
                            j += 1;
                        }
                        w.word(&format!("{}: {url}", label.take()));
                    } else {
                        w.word(&url);
                    }
                }
            }
            "Ux" => w.word("UNIX"),
            "Bx" => {
                let mut s = "BSD".to_string();
                if Self::argument(toks, j) {
                    s = format!("{}BSD", self.un(&toks[j]));
                    j += 1;
                    if Self::argument(toks, j) {
                        s = format!("{s}-{}", self.un(&toks[j]));
                        j += 1;
                    }
                }
                w.word(&s);
            }
            "Fx" | "Nx" | "Ox" | "Dx" | "Bsx" => {
                let os = match name.as_str() {
                    "Fx" => "FreeBSD",
                    "Nx" => "NetBSD",
                    "Ox" => "OpenBSD",
                    "Dx" => "DragonFly",
                    _ => "BSD/OS",
                };
                if Self::argument(toks, j) {
                    let v = self.un(&toks[j]);
                    j += 1;
                    w.word(&format!("{os}{NBSP}{v}"));
                } else {
                    w.word(os);
                }
            }
            "At" => {
                let known = toks.get(j).and_then(|t| att(&t.text));
                match known {
                    Some(s) => {
                        w.word(&s);
                        j += 1;
                    }
                    None => w.word("AT&T UNIX"),
                }
            }
            "St" => {
                if let Some(t) = toks.get(j) {
                    match standard(&t.text) {
                        Some(s) => w.word(s),
                        None => {
                            self.page.unknown.push(format!("standard {}", t.text));
                            w.word(&t.text);
                        }
                    }
                    j += 1;
                }
            }
            "Dq" | "Sq" | "Pq" | "Bq" | "Brq" | "Aq" | "Qq" | "Ql" | "Op" => {
                let mut end = toks.len();
                while end > j && closing(&toks[end - 1]) {
                    end -= 1;
                }
                let inner = self.inline_string(&toks[j..end]);
                let (o, c) = enclosure(&name).unwrap_or(("", ""));
                w.word(&format!("{o}{inner}{c}"));
                j = end;
            }
            "Ao" | "Bo" | "Bro" | "Do" | "Oo" | "Po" | "Qo" | "So" => {
                let (o, _) = enclosure(&name).unwrap_or(("", ""));
                w.open(o);
            }
            "Ac" | "Bc" | "Brc" | "Dc" | "Oc" | "Pc" | "Qc" | "Sc" => {
                let (_, c) = enclosure(&name).unwrap_or(("", ""));
                w.attach(c);
            }
            "Eo" => {
                if Self::argument(toks, j) || toks.get(j).is_some_and(delimiter) {
                    let s = self.un(&toks[j]);
                    w.open(&s);
                    j += 1;
                }
            }
            "Ec" => {
                if let Some(t) = toks.get(j).filter(|t| !is_macro(t)) {
                    let s = self.un(t);
                    w.attach(&s);
                    j += 1;
                }
            }
            "Xo" => {}
            "Xc" => self.xc = true,
            "Ta" => {
                w.attach("  ");
                w.nospace = true;
            }
            "Fc" => {}
            // The font and semantic macros: in plain text, their arguments as words.
            _ => j = self.plain(toks, j, w),
        }
        j
    }

    /// A macro line's tokens appended to the paragraph, or to a tag still open.
    fn append(&mut self, toks: &[Tok]) {
        if let Some(mut w) = self.tag.take() {
            self.inline(toks, &mut w);
            if std::mem::take(&mut self.xc) {
                let tag = w.take();
                self.set_tag(tag);
            } else {
                self.tag = Some(w);
            }
        } else {
            let mut w = std::mem::take(&mut self.para);
            self.inline(toks, &mut w);
            self.para = w;
            self.xc = false;
        }
    }

    fn list(&mut self) -> Option<&mut Block> {
        self.blocks
            .iter_mut()
            .rev()
            .find(|b| matches!(b.kind, Kind::List { .. }))
    }

    /// An item's tag placed: beside the body where it fits, above it where not.
    fn set_tag(&mut self, tag: String) {
        let Some(list) = self.list().cloned() else {
            self.para.word(&tag);
            return;
        };
        let Kind::List { kind, .. } = list.kind else {
            return;
        };
        let width = list.body - list.base;
        match kind {
            ListKind::Tag | ListKind::Hang if tag.chars().count() < width => {
                let pad = width - tag.chars().count();
                self.hang = Some(format!("{tag}{}", " ".repeat(pad)));
            }
            ListKind::Inset => self.para.word(&tag),
            _ => self.emit(list.base, tag, false),
        }
    }

    fn item(&mut self, args: &[Tok]) {
        self.flush();
        let Some(list) = self.list() else {
            self.append(args);
            return;
        };
        let Kind::List {
            kind,
            compact,
            count,
        } = &mut list.kind
        else {
            return;
        };
        *count += 1;
        let (kind, compact, count, width) = (*kind, *compact, *count, list.body - list.base);
        if !compact {
            self.blank();
        }
        match kind {
            ListKind::Tag | ListKind::Hang | ListKind::Ohang | ListKind::Inset => {
                if args.iter().any(|t| t.is("Xo")) {
                    self.tag = Some(self.para.sub());
                    self.append(args);
                } else {
                    let tag = self.inline_string(args);
                    self.set_tag(tag);
                }
            }
            ListKind::Bullet | ListKind::Dash | ListKind::Enum => {
                let mark = match kind {
                    ListKind::Bullet => "•".to_string(),
                    ListKind::Dash => "-".to_string(),
                    _ => format!("{count}."),
                };
                let pad = width.saturating_sub(mark.chars().count()).max(1);
                self.hang = Some(format!("{mark}{}", " ".repeat(pad)));
                self.append(args);
            }
            ListKind::Item | ListKind::Column => self.append(args),
        }
    }

    fn begin_list(&mut self, args: &[Tok]) {
        self.flush();
        let has = |s: &str| args.iter().any(|t| t.is(s));
        let after = |s: &str| {
            args.iter()
                .position(|t| t.is(s))
                .and_then(|i| args.get(i + 1))
                .map(|t| t.text.clone())
        };
        let kind = [
            ("-tag", ListKind::Tag),
            ("-hang", ListKind::Hang),
            ("-ohang", ListKind::Ohang),
            ("-inset", ListKind::Inset),
            ("-diag", ListKind::Inset),
            ("-bullet", ListKind::Bullet),
            ("-dash", ListKind::Dash),
            ("-hyphen", ListKind::Dash),
            ("-enum", ListKind::Enum),
            ("-item", ListKind::Item),
            ("-column", ListKind::Column),
        ]
        .into_iter()
        .find(|(flag, _)| has(flag))
        .map(|(_, k)| k);
        let Some(kind) = kind else {
            self.page
                .unknown
                .push(format!(".Bl without a known list type: {args:?}"));
            return self.begin_display(args);
        };
        let width = match kind {
            ListKind::Tag | ListKind::Hang => after("-width").map_or(8, |w| columns(&w)),
            ListKind::Bullet | ListKind::Dash => 2,
            ListKind::Enum => 4,
            _ => 0,
        };
        let base = self.indent() + after("-offset").map_or(0, |o| columns(&o));
        self.blocks.push(Block {
            kind: Kind::List {
                kind,
                compact: has("-compact"),
                count: 0,
            },
            base,
            body: base + width,
        });
    }

    fn begin_display(&mut self, args: &[Tok]) {
        self.flush();
        let has = |s: &str| args.iter().any(|t| t.is(s));
        if !has("-compact") {
            self.blank();
        }
        let offset = args
            .iter()
            .position(|t| t.is("-offset"))
            .and_then(|i| args.get(i + 1))
            .map_or(0, |o| columns(&o.text));
        let base = self.indent();
        self.blocks.push(Block {
            kind: Kind::Display {
                literal: has("-literal") || has("-unfilled"),
            },
            base,
            body: base + offset,
        });
    }

    /// Close the innermost block that `matches`, and every block inside it.
    fn end(&mut self, matches: fn(&Kind) -> bool) {
        self.flush();
        if let Some(at) = self.blocks.iter().rposition(|b| matches(&b.kind)) {
            self.blocks.truncate(at);
        }
    }

    fn synopsis(&self) -> bool {
        self.section == "SYNOPSIS"
    }

    fn line(&mut self, raw: &str, number: usize) {
        let text = strip_comment(raw).trim_end();
        let control = text.starts_with('.') || text.starts_with('\'');
        if !control {
            return self.text_line(text);
        }
        let body = text[1..].trim_start();
        let toks = tokens(body);
        let Some(first) = toks.first() else { return };
        let name = first.text.clone();
        let args = &toks[1..];
        match name.as_str() {
            _ if INERT.contains(&name.as_str()) => {}
            "Dt" => {
                let parts: Vec<String> = args.iter().map(|t| t.text.clone()).collect();
                self.page.title = Some(match parts.as_slice() {
                    [t, s, ..] => format!("{t}({s})"),
                    _ => parts.join(" "),
                });
            }
            "Sh" | "Ss" => {
                self.flush();
                self.blocks.clear();
                self.fo = None;
                self.nf = false;
                self.blank();
                let heading = self.inline_string(args);
                if name == "Sh" {
                    self.section = heading.clone();
                    self.emit(0, heading, false);
                } else {
                    self.emit(2, heading, false);
                }
            }
            "Pp" | "Lp" | "PP" => {
                self.flush();
                self.blank();
            }
            "br" => self.flush(),
            "sp" => {
                self.flush();
                self.push(Line::default());
            }
            "nf" => {
                self.flush();
                self.nf = true;
            }
            "fi" => {
                self.flush();
                self.nf = false;
            }
            "Sm" => {
                self.para.tight = match args.first() {
                    Some(t) if t.is("off") => true,
                    Some(t) if t.is("on") => false,
                    _ => !self.para.tight,
                }
            }
            "Bd" => self.begin_display(args),
            "Ed" => self.end(|k| matches!(k, Kind::Display { .. })),
            "Bl" => self.begin_list(args),
            "El" => self.end(|k| matches!(k, Kind::List { .. })),
            "It" => self.item(args),
            "Nm" if self.section == "NAME" => {
                for t in args.iter().filter(|t| !delimiter(t) && !is_macro(t)) {
                    let n = self.un(t);
                    self.page.names.push(n);
                }
                self.append(args);
            }
            "Nd" => {
                let d = self.inline_string(args);
                self.page.description = Some(d.clone());
                self.para.word("—");
                self.para.word(&d);
            }
            "In" if self.synopsis() => {
                self.flush();
                let s = args.first().map(|t| self.un(t)).unwrap_or_default();
                let indent = self.indent();
                self.emit(indent, format!("#include <{s}>"), false);
            }
            "Fd" if self.synopsis() => {
                self.flush();
                let s = self.inline_string(args);
                let indent = self.indent();
                self.emit(indent, s, false);
            }
            "Ft" | "Vt" if self.synopsis() => {
                self.flush();
                self.blank();
                let s = self.inline_string(args);
                let indent = self.indent();
                self.emit(indent, s, false);
            }
            "Fn" if self.synopsis() => {
                self.flush();
                let s = self.inline_string(&toks);
                let indent = self.indent();
                self.emit(indent, format!("{s};"), false);
            }
            "Fo" => {
                let f = args.first().map(|t| self.un(t)).unwrap_or_default();
                self.fo = Some((f, Vec::new()));
            }
            "Fa" if self.fo.is_some() => {
                let parts: Vec<String> = args.iter().map(|t| self.un(t)).collect();
                if let Some((_, a)) = self.fo.as_mut() {
                    a.extend(parts);
                }
            }
            "Fc" => self.function_close(args),
            "Rs" => self.rs = Some(Vec::new()),
            "Re" => {
                if let Some(parts) = self.rs.take() {
                    self.para.word(&format!("{}.", parts.join(", ")));
                }
            }
            _ if name.starts_with('%') && self.rs.is_some() => {
                let s = self.inline_string(args);
                if let Some(r) = self.rs.as_mut() {
                    r.push(s);
                }
            }
            "Dl" | "D1" => {
                self.flush();
                let s = self.inline_string(args);
                let indent = self.indent() + 6;
                self.emit(indent, s, name == "Dl");
            }
            "Lb" => {
                let s = args.first().map(|t| library(&t.text)).unwrap_or_default();
                self.para.word(&s);
            }
            "Rv" | "Ex" => self.standard_sentence(&name, args),
            "An" if args
                .first()
                .is_some_and(|t| t.is("-split") || t.is("-nosplit")) => {}
            _ if CALLABLE.contains(&name.as_str()) => {
                if self.literal() {
                    let s = self.inline_string(&toks);
                    let indent = self.indent();
                    self.emit(indent, s, true);
                } else {
                    self.append(&toks);
                }
            }
            _ => {
                // ⚠ Shown as written, never dropped.
                self.flush();
                self.page.unknown.push(format!("line {number}: {text}"));
                let indent = self.indent();
                self.emit(indent, text.to_string(), true);
            }
        }
    }

    /// A line of text, not a macro: in a literal block as it is, else words of the paragraph.
    fn text_line(&mut self, text: &str) {
        if self.literal() {
            self.flush();
            let s = expand_tabs(&unescape(text, &mut self.page.unknown));
            let indent = self.indent();
            self.emit(indent, s, true);
            return;
        }
        if text.trim().is_empty() {
            self.flush();
            self.blank();
            return;
        }
        if text.starts_with(' ') {
            self.flush();
        }
        let s = unescape(text.trim(), &mut self.page.unknown);
        match self.tag.as_mut() {
            Some(t) => t.word(&s),
            None => self.para.word(&s),
        }
    }

    /// `.Fc`: the function `.Fo` opened, with its `.Fa` arguments.
    fn function_close(&mut self, args: &[Tok]) {
        let Some((f, a)) = self.fo.take() else {
            return self.append(args);
        };
        let s = format!("{f}({})", a.join(", "));
        if self.synopsis() {
            self.flush();
            let indent = self.indent();
            self.emit(indent, format!("{s};"), false);
        } else {
            self.para.word(&s);
            self.append(args);
        }
    }

    /// `.Rv` or `.Ex` (`name`): the standard sentence for the functions `args` names, or the page's.
    fn standard_sentence(&mut self, name: &str, args: &[Tok]) {
        let mut fns: Vec<String> = args
            .iter()
            .filter(|t| !t.is("-std"))
            .map(|t| self.un(t))
            .collect();
        if fns.is_empty() {
            fns.extend(self.page.names.first().cloned());
        }
        let s = if name == "Ex" {
            format!(
                "The {} utility exits 0 on success, and >0 if an error occurs.",
                fns.join(", ")
            )
        } else {
            let called: Vec<String> = fns.iter().map(|f| format!("{f}()")).collect();
            let (subject, verb) = match called.as_slice() {
                [one] => (format!("The {one} function"), "returns"),
                [init @ .., last] => (
                    format!("The {} and {last} functions", init.join(", ")),
                    "return",
                ),
                [] => ("The function".into(), "returns"),
            };
            format!(
                "{subject} {verb} the value 0 if successful; otherwise the value -1 is \
                 returned and the global variable errno is set to indicate the error."
            )
        };
        self.para.word(&s);
    }
}

/// A page of mdoc rendered.
pub fn render(text: &str) -> Page {
    let mut r = Renderer::default();
    for (i, line) in text.lines().enumerate() {
        r.line(line, i + 1);
    }
    r.flush();
    while r.page.lines.last() == Some(&Line::default()) {
        r.page.lines.pop();
    }
    r.page
}

impl Page {
    /// The page filled to `width` columns: each paragraph's words wrapped under its indent, a tag
    /// beside its body, a display's lines as written.
    pub fn text(&self, width: usize) -> Vec<String> {
        let mut out = Vec::new();
        for l in &self.lines {
            if l.literal {
                out.push(format!("{}{}", " ".repeat(l.indent), l.text).replace(NBSP, " "));
                continue;
            }
            if l.text.is_empty() && l.hang.is_empty() {
                out.push(String::new());
                continue;
            }
            let rest = " ".repeat(l.indent + l.hang.chars().count());
            let avail = width.saturating_sub(rest.len()).max(20);
            let mut current = format!("{}{}", " ".repeat(l.indent), l.hang);
            let mut used = 0;
            for word in l.text.split(' ').filter(|w| !w.is_empty()) {
                let n = word.chars().count();
                if used > 0 && used + 1 + n > avail {
                    out.push(current.trim_end().replace(NBSP, " "));
                    current = rest.clone();
                    used = 0;
                }
                if used > 0 {
                    current.push(' ');
                    used += 1;
                }
                current.push_str(word);
                used += n;
            }
            out.push(current.trim_end().replace(NBSP, " "));
        }
        out
    }
}
