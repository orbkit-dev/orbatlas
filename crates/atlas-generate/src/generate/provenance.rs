// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Provenance: how a fact is attributed in a comment (its method and task, or a refusal), the
//! comment's wrapping, and the image a record was measured in.

use super::*;

pub(super) fn short(sha: &str) -> String {
    format!("{}…", sha.chars().take(12).collect::<String>())
}

/// `method` and `task` off one fact, refusing a fact that cannot be attributed: one that is absent
/// among them.
pub(super) fn fact(
    at: &str,
    basis: Option<&Basis>,
    what: &str,
) -> Result<(String, String), Refused> {
    attributed(
        at,
        basis.and_then(|b| b.method.as_deref()),
        basis.and_then(|b| b.task.as_deref()),
        what,
    )
}

/// As [`fact`], for a fact that carries its method and task outside a [`Basis`].
pub(super) fn attributed(
    at: &str,
    method: Option<&str>,
    task: Option<&str>,
    what: &str,
) -> Result<(String, String), Refused> {
    let method = method.filter(|s| !s.is_empty());
    let task = task.filter(|s| !s.is_empty());
    let Some(method) = method else {
        return refuse(format!(
            "{at}: {what} carries no method, so no declaration can name where it came from"
        ));
    };
    let Some(task) = task else {
        return refuse(format!(
            "{at}: {what} carries no task. ⚠ A number with no task in its provenance makes the \
             generated comment an assertion about ourselves rather than something a stranger can \
             check; add it in the tool that measured it, do not print a comment with a hole"
        ));
    };
    Ok((method.to_string(), task.to_string()))
}

/// A comment body at a readable width, counted in characters. Not cosmetic: a provenance comment
/// nobody reads because it is one 400-column line has stopped working. Wrapped as the header spells
/// it ([`crate::ascii::plain`]), so `⚠`'s `WARNING:` counts at its width.
pub(super) fn wrap(text: &str, width: usize, prefix: &str) -> Vec<String> {
    let len = |s: &str| s.chars().count();
    let mut out = Vec::new();
    let mut line = prefix.to_string();
    for word in crate::ascii::plain(text).split_whitespace() {
        if len(&line) + 1 + len(word) > width && line != prefix {
            out.push(std::mem::replace(&mut line, format!("{prefix}{word}")));
        } else {
            if line != prefix {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    out.push(line);
    out
}

/// One wrapped C comment block.
pub(super) fn comment(text: &str) -> Vec<String> {
    let lines = wrap(text, 105, " * ");
    let mut out = vec![format!("/*{}", &lines[0][2..])];
    out.extend(lines[1..].iter().cloned());
    out.push(" */".into());
    out
}

/// `_Static_assert(cond, "…")` with the message wrapped as adjacent string literals. ⚠ The message
/// carries the whole method, untruncated: it is read at the moment a build fails. A text a console
/// returned is quoted in it, so what ends a C string is escaped.
pub(super) fn assertion(condition: &str, message: &str) -> Vec<String> {
    let mut lines = vec![format!("_Static_assert({condition},")];
    let message = message.replace('\\', "\\\\").replace('"', "\\\"");
    // `??` begins a trigraph in standard C: `??/` is a backslash.
    let message = message.replace("??", "?\\?").replace("??", "?\\?");
    let parts = wrap(&message, 104, "");
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate() {
        if i == last {
            lines.push(format!("               \"{part}\");"));
        } else {
            lines.push(format!("               \"{part} \""));
        }
    }
    lines
}

/// An optional string as prose writes it, as [`text`] writes a key: `null` where it is absent.
pub(super) fn said(s: &Option<String>) -> String {
    s.clone().unwrap_or_else(|| "null".to_string())
}

/// The image `measured` was measured from.
pub(super) fn base_image(measured: &Value) -> Image {
    model::read(&measured["image"]).unwrap_or_default()
}

/// `measured`'s other image `name` (ps4-abi ABI-149).
pub(super) fn other_image(measured: &Value, name: &str) -> OtherImage {
    model::read(&measured["other_images"][name]).unwrap_or_default()
}

/// The tools that measured `measured`.
pub(super) fn tools(measured: &Value) -> Vec<Tool> {
    model::read(&measured["tools"]).unwrap_or_default()
}

pub(super) fn image_line(measured: &Value) -> String {
    image_line_of(measured, None)
}

/// The image a record was measured in: the base image's, or the other image `only_in` it is.
pub(super) fn image_line_of(measured: &Value, only_in: Option<&str>) -> String {
    let image = match only_in {
        Some(other) => other_image(measured, other).image,
        None => base_image(measured),
    };
    format!(
        "image {}, firmware {}, sha256 {}",
        said(&image.name),
        said(&image.firmware),
        short(image.sha256.as_deref().unwrap_or(""))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message that quotes a text stays one C string: what ends a string in it is escaped. The
    /// control is the message without a quotation, which is written as it is.
    #[test]
    fn a_quoted_text_does_not_end_the_message_of_an_assertion() {
        let written = |message| assertion("1", message)[1].trim().to_string();
        assert_eq!(
            written(r#"it returned "a\b" there"#),
            r#""it returned \"a\\b\" there");"#
        );
        assert_eq!(written("a ??/ b ???/ c?"), r#""a ?\?/ b ?\?\?/ c?");"#);
        assert_eq!(written("it returned 0x3"), r#""it returned 0x3");"#);
    }
}
