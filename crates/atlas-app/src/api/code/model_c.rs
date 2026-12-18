//! Model-facing C spellings, shared by describe and MCP.

use std::collections::BTreeSet;

use atlas_api::{
    Atlas, CodeLine, FunctionC, Refusal, Revision, TokenKind, TypeAt, TypeCard, TypeShape,
};
use atlas_choices::constant_sets::respell_many;

// The CLI decompiler's SleighArchitecture::buildTypegrp in pinned sleigh_arch.cc.
// Only widths with an accepted, equivalent C spelling are substituted. In particular,
// float10/16 and code have no such spelling. undefinedN are legacy display aliases.
pub(in crate::api) const TYPES: &[(&str, &str)] = &[
    ("int1", "int8_t"),
    ("int2", "int16_t"),
    ("int4", "int32_t"),
    ("int8", "int64_t"),
    ("uint1", "uint8_t"),
    ("uint2", "uint16_t"),
    ("uint4", "uint32_t"),
    ("uint8", "uint64_t"),
    ("xunknown1", "uint8_t"),
    ("xunknown2", "uint16_t"),
    ("xunknown4", "uint32_t"),
    ("xunknown8", "uint64_t"),
    ("float4", "float"),
    ("float8", "double"),
    ("wchar2", "int16_t"),
    ("wchar4", "int32_t"),
    ("undefined1", "uint8_t"),
    ("undefined2", "uint16_t"),
    ("undefined4", "uint32_t"),
    ("undefined8", "uint64_t"),
];

/// Candidate names to resolve in this function's image before rendering its C.
pub fn model_c_type_names(c: &FunctionC) -> BTreeSet<String> {
    TYPES
        .iter()
        .filter(|(name, _)| {
            c.lines.iter().flat_map(|l| &l.tokens).any(|t| {
                t.kind == TokenKind::Type && respell_many(&t.text, &[(name, "")]) != t.text
            })
        })
        .map(|(name, _)| (*name).into())
        .collect()
}

/// Render C after resolving built-in identity through the ordinary image-scoped type cards.
pub fn model_c(atlas: &dyn Atlas, at: Revision, c: &FunctionC) -> Result<String, Refusal> {
    let types = model_c_type_names(c)
        .into_iter()
        .map(|name| {
            atlas.type_card(
                at,
                &TypeAt {
                    function: c.function.clone(),
                    name,
                },
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(c.lines
        .iter()
        .map(|l| model_c_line(l, &types))
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Only resolved built-ins are respelled; declarations, explicit tags, identifiers,
/// comments, pointer syntax and the rich API values retain their original text.
pub fn model_c_line(line: &CodeLine, types: &[TypeCard]) -> String {
    let names: Vec<_> = TYPES
        .iter()
        .copied()
        .filter(|(name, _)| {
            types
                .iter()
                .any(|t| t.name == *name && t.shape == TypeShape::Base)
        })
        .collect();
    let mut tag = false;
    line.tokens
        .iter()
        .map(|token| {
            let tagged = tag
                || ["struct", "union", "enum"]
                    .iter()
                    .any(|word| respell_many(&token.text, &[(word, "")]) != token.text);
            if !token.text.trim().is_empty() {
                tag = matches!(token.text.trim(), "struct" | "union" | "enum");
            }
            if token.kind == TokenKind::Type && !tagged {
                respell_many(&token.text, &names)
            } else {
                token.text.clone()
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/api/model_c.rs"]
mod tests;
