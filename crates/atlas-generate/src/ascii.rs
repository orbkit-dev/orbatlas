// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Prose as the generated files carry it: ASCII only (ps4-abi ABI-140). measured/ keeps its sentences as
//! written; a header or a manual page is read by compilers, viewers and `man` in whatever encoding
//! they guess, and a guessed one turns `⚠` into mojibake. Every writer of include/ and man/ passes
//! its prose through one of these two, and nothing else transliterates.

/// Each character the prose uses, as a C comment spells it and as mdoc escapes it. mandoc renders
/// each escape as the character itself.
const TABLE: &[(char, &str, &str)] = &[
    ('—', "--", "\\(em"),
    ('–', "-", "\\(en"),
    ('…', "...", "..."),
    ('→', "->", "\\(->"),
    ('←', "<-", "\\(<-"),
    ('≠', "!=", "\\(!="),
    ('≤', "<=", "\\(<="),
    ('≥', ">=", "\\(>="),
    ('⚠', "WARNING:", "Warning:"),
];

fn each(text: &str, spell: impl Fn(char) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.push_str(&spell(c));
        }
    }
    out
}

/// `text` as plain ASCII, for a header or any other plain-text file under include/: `—` as `--`,
/// `…` as `...`, `→` as `->`, `≠` as `!=`, `⚠` as `WARNING:`. A character with no spelling here is
/// written `<U+XXXX>`, so the output is ASCII whatever the input.
pub fn plain(text: &str) -> String {
    each(text, |c| match TABLE.iter().find(|t| t.0 == c) {
        Some(t) => t.1.to_string(),
        None => format!("<U+{:04X}>", u32::from(c)),
    })
}

/// `text`, mdoc source already escaped, with every non-ASCII character as an mdoc escape: `—` as
/// `\(em`, `→` as `\(->`, `≠` as `\(!=`, `…` as `...` and `⚠` as `Warning:`. A character with no
/// spelling here is `\[uXXXX]`, which is what mandoc's own input filter makes of it.
pub fn mdoc(text: &str) -> String {
    each(text, |c| match TABLE.iter().find(|t| t.0 == c) {
        Some(t) => t.2.to_string(),
        None => format!("\\[u{:04X}]", u32::from(c)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spelling_is_ascii_and_the_rest_passes_through() {
        let all: String = TABLE.iter().map(|t| t.0).collect::<String>() + "é";
        assert!(plain(&all).is_ascii(), "{}", plain(&all));
        assert!(mdoc(&all).is_ascii(), "{}", mdoc(&all));
        assert_eq!(
            "a -- b ... c -> d != e WARNING: f",
            plain("a — b … c → d ≠ e ⚠ f")
        );
        assert_eq!(
            "a \\(em b ... c \\(-> d \\(!= e Warning: f",
            mdoc("a — b … c → d ≠ e ⚠ f")
        );
        assert_eq!("<U+00E9>", plain("é"));
        assert_eq!("\\[u00E9]", mdoc("é"));
        assert_eq!("plain \\e text", mdoc("plain \\e text"));
    }
}
