// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The file as written: keys sorted, short arrays on one line.

use super::*;

/// The longest array of scalars, in bytes of its one-line form, that [`render`] writes on one line.
pub const SHORT_ARRAY: usize = 100;

/// Sorted keys, two-space indent, one trailing newline, UTF-8, and a short array of scalars on one
/// line (ps4-abi ABI-96): `[null, null, null, null, null, null]` rather than eight lines. Everything else is
/// serde_json's pretty form. The same document twice gives the same bytes; that is what lets a
/// reviewer rerun this and diff.
pub fn render(doc: &Value) -> String {
    // serde_json's map is ordered by key unless `preserve_order` is enabled, and nothing in this
    // workspace enables it; abi-core/tests/render.rs holds that true.
    let mut text = String::new();
    render_into(&mut text, doc, 0);
    text.push('\n');
    text
}

pub(super) fn render_into(out: &mut String, value: &Value, depth: usize) {
    let indent = |out: &mut String, depth: usize| {
        for _ in 0..depth {
            out.push_str("  ");
        }
    };
    match value {
        Value::Object(map) if !map.is_empty() => {
            out.push_str("{\n");
            for (i, (key, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                out.push_str(&Value::String(key.clone()).to_string());
                out.push_str(": ");
                render_into(out, v, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push('}');
        }
        Value::Array(items) if !items.is_empty() => {
            if items.iter().all(|v| !v.is_array() && !v.is_object()) {
                let one: Vec<String> = items.iter().map(Value::to_string).collect();
                let line = format!("[{}]", one.join(", "));
                if line.len() <= SHORT_ARRAY {
                    out.push_str(&line);
                    return;
                }
            }
            out.push_str("[\n");
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                indent(out, depth + 1);
                render_into(out, v, depth + 1);
            }
            out.push('\n');
            indent(out, depth);
            out.push(']');
        }
        // An empty object or array, and every scalar, as serde_json writes it.
        other => out.push_str(&other.to_string()),
    }
}
