//! Plain vocabulary shared by the GUI and text clients.
use super::argument;

// ---- free text --------------------------------------------------------------------------------

/// `text` in plain words: decision and task ids taken off, a check's code taken off, and the
/// internal terms of section 3 said in the redesign's words.
pub fn plain(text: &str) -> String {
    let mut s = without_codes(&precise(text));
    s = layout_keys(&s);
    s = bounds(&s);
    s = numbered(&s, "an arity of ", |n| format!("an argument count of {n}"));
    s = numbered(&s, "arg ", argument);
    for (from, to) in PHRASES {
        s = replace_phrase(&s, from, to);
    }
    for (from, to) in WORDS {
        s = replace_word(&s, from, to);
    }
    s = bare_dirs(&s);
    tidy(&s)
}

/// `text` with decision and task ids taken off and nothing else changed: the precise wording a
/// hover shows.
pub fn precise(text: &str) -> String {
    let mut s = text.to_string();
    let mut found = false;
    while let Some((start, end, possessive)) = find_reference(&s) {
        found = true;
        let (left, right) = (&s[..start], &s[end..]);
        s = if possessive {
            format!("{left}the{right}")
        } else {
            join_around(left, right)
        };
    }
    if found {
        tidy(&s)
    } else {
        s
    }
}

/// Phrases first, longest and most particular before the words they hold.
const PHRASES: &[(&str, &str)] = &[
    ("no floor .. no ceiling", "nothing measured yet"),
    ("a person's freebsd_page", "a page you chose"),
    ("= floor", "= the least the code shows"),
    ("= ceiling", "= the most the code allows"),
    ("no integer ceiling", "the most integer arguments not known"),
    ("no float ceiling", "the most float arguments not known"),
    ("no stack ceiling", "the most stack arguments not known"),
    ("within floor ", "within the least count, "),
    ("Ghidra's guess", "not named yet: the decompiler's guess"),
    ("Ghidra's C", "the decompiler's C"),
    ("Ghidra", "the decompiler"),
    ("exact integer arity", "exact argument count"),
    ("integer ceiling", "most integer arguments"),
    ("float ceiling", "most float arguments"),
    ("stack ceiling", "most stack arguments"),
    ("no arity ceiling", "the most arguments not known"),
    ("arity ceiling", "most arguments"),
    ("a ceiling", "an upper bound"),
    ("no ceiling", "no upper bound"),
    ("Customize variable", "Rename or retype"),
    ("Name it…", "Name…"),
    ("Name it as a scalar", "Name it as one value"),
    ("in annotations/ (this image only)", "for reading only"),
    ("annotations/, this image only", "for reading only"),
    ("annotations/ · this image only", "for reading only"),
    (", in annotations/", ", for reading only"),
    ("in annotations/", "for reading only"),
    ("from annotations/", "of your reading"),
    ("this image only", "for reading only"),
    ("ours, from names/", "yours: goes to the header"),
    ("written into names/", "written for the header"),
    ("take it into names/", "take it for the header"),
    ("into names/", "for the header"),
    ("written in names/", "written"),
    ("in names/", "for the header"),
    ("from names/", "from what goes to the header"),
    ("the names/ structure", "the header's structure"),
    (
        "bind it to the structure a caller's argument binds",
        "make it the structure a caller's argument is",
    ),
    ("bind it to the", "make it the"),
    ("a set is named", "a family of names is named"),
    ("of measured/", "of the measurement"),
    ("from measured/", "from the measurement"),
    ("linked by libc", "not yours: libc declares it"),
    ("· in progress ·", "· later ·"),
    ("system processes only", "not yours: system processes only"),
    ("the listing", "the assembly"),
    ("The listing", "The assembly"),
];

/// Whole words, after the phrases.
const WORDS: &[(&str, &str)] = &[
    ("arity", "argument count"),
    ("Arity", "Argument count"),
    ("arities", "argument counts"),
    ("exhausted", "your move"),
    ("untouched", "later"),
    ("contradicts", "conflicts with"),
    ("contradiction", "conflict"),
    ("ceiling", "upper bound"),
    ("ceilings", "upper bounds"),
    ("floor", "lower bound"),
    ("floors", "lower bounds"),
    ("carry", "pull"),
    ("Carry", "Pull"),
    ("carried", "pulled"),
    ("carries", "pulls"),
    ("listing", "assembly"),
    ("Listing", "Assembly"),
];

/// An API structure's key (`libSceTiny:pl1SObUN+Jg:arg0`, its argument counted from 0) in
/// words: `the structure of pl1SObUN+Jg's argument 1`.
pub fn layout_key(key: &str) -> Option<String> {
    let mut parts = key.split(':');
    let (library, nid, arg) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || library.is_empty() || nid.is_empty() {
        return None;
    }
    // decision-18: what a function hands out.
    if arg == "ret" {
        return Some(format!("what {nid} returns"));
    }
    let n: usize = arg.strip_prefix("arg")?.parse().ok()?;
    Some(format!("the structure of {nid}'s {}", argument(n)))
}

/// An API structure no name names, as a list's row says it, short: `pl1SObUN+Jg · argument 1`
/// (the function, its argument counted from 1), or `what pl1SObUN+Jg returns`.
pub fn layout_row(key: &str) -> Option<String> {
    let mut parts = key.split(':');
    let (_, nid, arg) = (parts.next()?, parts.next()?, parts.next()?);
    if arg == "ret" {
        return Some(format!("what {nid} returns"));
    }
    let n: usize = arg.strip_prefix("arg")?.parse().ok()?;
    Some(format!("{nid} · {}", argument(n)))
}

/// Every API structure's key in `s` said by [`layout_key`], what a function returns too.
pub fn layout_keys(s: &str) -> String {
    ret_keys(&arg_keys(s))
}

/// Every `<library>:<nid>:ret` in `s` said by [`layout_key`] (decision-18).
fn ret_keys(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(":ret") {
        let end = i + 4;
        let whole = rest[end..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
        let start = rest[..i]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "_+-:".contains(c)))
            .map_or(0, |k| k + 1);
        match whole.then(|| layout_key(&rest[start..end])).flatten() {
            Some(words) => {
                out.push_str(&rest[..start]);
                out.push_str(&words);
            }
            None => out.push_str(&rest[..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Every argument's layout key in `s` said by [`layout_key`].
fn arg_keys(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(":arg") {
        let start = rest[..i]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "_+-:".contains(c)))
            .map_or(0, |k| k + 1);
        let digits = rest[i + 4..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let end = i + 4 + digits;
        match (digits > 0)
            .then(|| layout_key(&rest[start..end]))
            .flatten()
        {
            Some(words) => {
                out.push_str(&rest[..start]);
                out.push_str(&words);
            }
            None => out.push_str(&rest[..end.max(i + 4)]),
        }
        rest = &rest[end.max(i + 4)..];
    }
    out.push_str(rest);
    out
}

/// `prefix` followed by a number `n`, said by `say(n)`: `arg 0` as `argument 1`.
fn numbered(s: &str, prefix: &str, say: impl Fn(usize) -> String) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(prefix) {
        let before_ok = rest[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '_');
        let after = &rest[i + prefix.len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if before_ok && !digits.is_empty() {
            out.push_str(&rest[..i]);
            let n: usize = digits.parse().unwrap_or(0);
            if prefix == "arg " {
                out.push_str(&say(n));
            } else {
                // `an arity of 2..6`: the range said whole.
                let tail = &after[digits.len()..];
                if let Some(upper) = tail.strip_prefix("..") {
                    let hi: String = upper.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if !hi.is_empty() {
                        out.push_str(&format!("an argument count of {n} to {hi}"));
                        rest = &upper[hi.len()..];
                        continue;
                    }
                }
                out.push_str(&say(n));
            }
            rest = &after[digits.len()..];
        } else {
            out.push_str(&rest[..i + prefix.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The measured bounds of an argument count: `floor 2 .. no ceiling` as `at least 2`, `floor 1 ..
/// ceiling 3` as `1 to 3`, `measured floor 2 .. no ceiling` as `the code shows at least 2`.
fn bounds(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("floor ") {
        let after = &rest[i + 6..];
        let lo: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        let tail = &after[lo.len()..];
        if lo.is_empty() {
            out.push_str(&rest[..i + 6]);
            rest = after;
            continue;
        }
        let measured = rest[..i].ends_with("measured ");
        let head = if measured {
            &rest[..i - "measured ".len()]
        } else {
            &rest[..i]
        };
        if let Some(t) = tail.strip_prefix(" .. no ceiling") {
            out.push_str(head);
            if measured {
                out.push_str(&format!("the code shows at least {lo}"));
            } else {
                out.push_str(&format!("at least {lo}"));
            }
            rest = t;
        } else if let Some(t) = tail.strip_prefix(" .. ceiling ") {
            let hi: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            out.push_str(head);
            if measured {
                out.push_str(&format!("the code shows {lo} to {hi}"));
            } else {
                out.push_str(&format!("{lo} to {hi}"));
            }
            rest = &t[hi.len()..];
        } else {
            out.push_str(&rest[..i + 6]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// `from` replaced by `to`; a phrase ending in a directory (`in names/`) only where no file's
/// path goes on from it.
fn replace_phrase(s: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((i, end)) = find_spaced(rest, from) {
        let after = rest[end..].chars().next();
        out.push_str(&rest[..i]);
        let path = from.ends_with('/')
            && after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
        out.push_str(if path { &rest[i..end] } else { to });
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Where `phrase` is in `s`, a space of it matching a run of whitespace (a backend line wrapped in
/// its source): its start and its end.
fn find_spaced(s: &str, phrase: &str) -> Option<(usize, usize)> {
    let first = phrase.split(' ').next().filter(|w| !w.is_empty())?;
    let mut from = 0;
    while let Some(at) = s[from..].find(first) {
        let start = from + at;
        let mut i = start;
        let mut ok = true;
        for (k, word) in phrase.split(' ').enumerate() {
            if k > 0 {
                let ws = s[i..]
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .map(char::len_utf8)
                    .sum::<usize>();
                if ws == 0 {
                    ok = false;
                    break;
                }
                i += ws;
            }
            if !s[i..].starts_with(word) {
                ok = false;
                break;
            }
            i += word.len();
        }
        if ok {
            return Some((start, i));
        }
        from = start + first.len();
    }
    None
}

/// `from` as a whole word replaced by `to`.
fn replace_word(s: &str, from: &str, to: &str) -> String {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(from) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + from.len()..].chars().next();
        out.push_str(&rest[..i]);
        if word(before) || word(after) {
            out.push_str(from);
        } else {
            out.push_str(to);
        }
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    out
}

/// `names/` and `annotations/` where they are not the start of a file's path.
fn bare_dirs(s: &str) -> String {
    let mut s = s.to_string();
    for (dir, to) in [
        ("names/", "what goes to the header"),
        ("annotations/", "what is for reading only"),
        ("measured/", "the measurement"),
    ] {
        let mut out = String::new();
        let mut rest = s.as_str();
        while let Some(i) = rest.find(dir) {
            let before = rest[..i].chars().next_back();
            let after = rest[i + dir.len()..].chars().next();
            out.push_str(&rest[..i]);
            let path = after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
                || before.is_some_and(|c| c.is_alphanumeric() || c == '/' || c == '_');
            out.push_str(if path { dir } else { to });
            rest = &rest[i + dir.len()..];
        }
        out.push_str(rest);
        s = out;
    }
    s
}

/// A check's code taken off where it begins a clause: `bad-see-also: `, `carry-unmatched: `, and
/// a path into the file it is about (`constants[0].from: `, `bindings[1]: `).
fn without_codes(s: &str) -> String {
    let mut out = String::new();
    let clauses: Vec<&str> = s.split(": ").collect();
    let mut dropped = true;
    for (k, clause) in clauses.iter().copied().enumerate() {
        let last = k + 1 == clauses.len();
        let after_ident = k == 0 || dropped || !clauses[k - 1].contains(' ');
        let code = !last
            && after_ident
            && clause.contains('-')
            && clause.chars().all(|c| c.is_ascii_lowercase() || c == '-')
            && !clause.starts_with('-')
            && !clause.ends_with('-');
        let path = !last
            && after_ident
            && clause.contains('[')
            && clause.ends_with(|c: char| c == ']' || c.is_ascii_lowercase())
            && clause
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "[]._".contains(c))
            && clause
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_lowercase());
        if code || path {
            dropped = true;
            continue;
        }
        dropped = false;
        if k > 0 && !out.is_empty() {
            out.push_str(": ");
        }
        out.push_str(clause);
    }
    out
}

/// The next decision or task id of `s`: its start, its end, and whether `'s` follows it. An id
/// is `decision-N`, `ABI-N` or `ATL-N` (`N` a number, dots allowed), `orbatlas ` or `ps4-abi `
/// before it taken with it.
fn find_reference(s: &str) -> Option<(usize, usize, bool)> {
    let b = s.as_bytes();
    for head in ["decision-", "ABI-", "ATL-"] {
        let mut from = 0;
        while let Some(at) = s[from..].find(head) {
            let start = from + at;
            let mut end = start + head.len();
            let digits = end;
            while end < b.len()
                && (b[end].is_ascii_digit()
                    || (b[end] == b'.' && end + 1 < b.len() && b[end + 1].is_ascii_digit()))
            {
                end += 1;
            }
            let word_before =
                start > 0 && (b[start - 1].is_ascii_alphanumeric() || b[start - 1] == b'-');
            if end == digits || word_before {
                from = start + head.len();
                continue;
            }
            let mut start = start;
            for p in ["orbatlas ", "ps4-abi "] {
                if s[..start].ends_with(p) {
                    start -= p.len();
                }
            }
            let possessive = s[end..].starts_with("'s ");
            let end = if possessive { end + 2 } else { end };
            return Some((start, end, possessive));
        }
    }
    None
}

/// `left` and `right` joined where an id between them was taken off, the punctuation it leaves
/// tidied: `()` gone, a list's separator gone with its item.
fn join_around(left: &str, right: &str) -> String {
    let mut left = left.trim_end_matches([' ', '\t']).to_string();
    let mut right = right.to_string();
    if left.ends_with('(') {
        if let Some(r) = right.strip_prefix(')') {
            left.pop();
            left = left.trim_end().to_string();
            right = r.to_string();
        } else if let Some(r) = right
            .strip_prefix(", ")
            .or_else(|| right.strip_prefix("; "))
        {
            right = r.to_string();
        }
    } else if right.starts_with(')') {
        for sep in [",", ";", " ·"] {
            if let Some(l) = left.strip_suffix(sep) {
                left = l.to_string();
            }
        }
    } else if left.is_empty() || left.ends_with('\n') || left.ends_with('.') || left.ends_with(':')
    {
        for sep in [", ", "; ", " · ", ","] {
            if let Some(r) = right.strip_prefix(sep) {
                right = r.to_string();
                break;
            }
        }
        if (left.ends_with('.') || left.is_empty()) && right.starts_with('.') {
            right.remove(0);
        }
    } else if right.is_empty() || right.starts_with('\n') {
        for sep in [",", ";", " ·", ":"] {
            if let Some(l) = left.strip_suffix(sep) {
                left = l.to_string();
            }
        }
    } else if let Some(r) = right.strip_prefix(" · ") {
        if left.ends_with(" ·") {
            right = r.to_string();
        }
    }
    let glue = !left.is_empty()
        && !right.is_empty()
        && !left.ends_with([' ', '(', '\n'])
        && !right.starts_with([' ', ')', ']', ',', '.', ';', ':', '!', '?', '\n', '"']);
    if glue {
        format!("{left} {right}")
    } else {
        format!("{left}{right}")
    }
}

/// Spaces doubled by what was taken off, made one; a line left empty at the end, gone.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = '\0';
    for c in s.chars() {
        if c == ' ' && prev == ' ' {
            continue;
        }
        out.push(c);
        prev = c;
    }
    let out = out.replace(" ,", ",").replace("( ", "(");
    // ` .` closed up, never the ` ..` of a range.
    let mut closed = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let dot = |k: usize| chars.get(k) == Some(&'.');
        if *c == ' ' && dot(i + 1) && !dot(i + 2) {
            continue;
        }
        closed.push(*c);
    }
    closed.trim_end_matches(['\n', ' ']).to_string()
}
