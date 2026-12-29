// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The rows of a family's values as a person types them (ATL-85): each row a value, a name and
//! whether a source is given, held to the rules a set of one's own is held to (decision-24,
//! docs/names-schema.md "Constant sets") before anything is written, so that a refusal is said at
//! the row and the field it is about. A pure function: what a pinned FreeBSD header `#define`s
//! arrives as a closure, as [`crate::constant_sets::check`] takes it.
//!
//! [`parse_value`] is the one rule a value's text is read by: decimal, hex after `0x`, either
//! negative after `-`.
//!
//! ⚠ [`row_refusals`] holds the rows alone: a value or a name the set has already from its
//! FreeBSD family, or from values recorded before, is the set's check's to refuse, or, said at the
//! row as it is typed, [`set_refusals`]'s (a value of a set edited in place).

/// One row as typed: the value's text, the name's text, and whether a source is given for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub value: String,
    pub name: String,
    pub sourced: bool,
}

/// The field of a row a refusal is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Value,
    Name,
    Source,
}

impl Field {
    /// The field's key as a form names it: `value`, `name`, `source`.
    pub fn key(self) -> &'static str {
        match self {
            Field::Value => "value",
            Field::Name => "name",
            Field::Source => "source",
        }
    }
}

/// A refusal of one field of one row: the row's index in the rows given, the field, and why, in
/// words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowRefusal {
    pub row: usize,
    pub field: Field,
    pub why: String,
}

/// A value as typed: decimal (`16`), or hex after `0x` or `0X` (`0x10`), either one negative
/// after a `-` (`-1`, `-0x10`); spaces around it are not part of it. `None` for anything else,
/// and for a value no `i64` holds.
pub fn parse_value(text: &str) -> Option<i64> {
    i64::try_from(number(text)?).ok()
}

/// The number `text` is, whatever its size.
fn number(text: &str) -> Option<i128> {
    let t = text.trim();
    let (digits, negative) = match t.strip_prefix('-') {
        Some(rest) => (rest, true),
        None => (t, false),
    };
    let (digits, radix) = match digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        Some(rest) => (rest, 16),
        None => (digits, 10),
    };
    let mut magnitude: i128 = 0;
    for c in digits.chars() {
        magnitude = magnitude
            .saturating_mul(i128::from(radix))
            .saturating_add(i128::from(c.to_digit(radix)?));
    }
    if digits.is_empty() {
        return None;
    }
    Some(if negative { -magnitude } else { magnitude })
}

/// Every refusal of `rows`, in row order and, within a row, value, name, source. `base` is the
/// set's base, one of [`crate::constant_sets::BASES`] (a value must fit it); `freebsd_define`
/// says where a pinned FreeBSD header `#define`s a name (`sys/sys/errno.h:94`), `None` where none
/// does. An empty row (no value and no name) is skipped. A refusal names its row by index (from
/// 0); its words name another row by its number as the panel shows it (from 1).
pub fn row_refusals(
    rows: &[Row],
    base: &str,
    freebsd_define: &dyn Fn(&str) -> Option<String>,
) -> Vec<RowRefusal> {
    let (lo, hi) = Some(base)
        .filter(|b| crate::constant_sets::BASES.contains(b))
        .and_then(crate::constant_sets::Integer::of)
        .map_or((i128::MIN, i128::MAX), |integer| integer.range());
    let mut refusals = Vec::new();
    let mut values: Vec<(usize, i64)> = Vec::new();
    let mut names: Vec<(usize, &str)> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let v = row.value.trim();
        let n = row.name.trim();
        if v.is_empty() && n.is_empty() {
            continue;
        }
        let x = parse_value(v);
        if v.is_empty() {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Value,
                why: "a value is needed: 16, 0x10 or -1".into(),
            });
        } else if x.is_none() {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Value,
                why: match number(v) {
                    Some(n) if n > 0 => {
                        format!("{v} is too large: a value is at most {:#x}", i64::MAX)
                    }
                    Some(_) => format!("{v} is too small: a value is at least {}", i64::MIN),
                    None => format!("{v:?} is no value: 16, 0x10 or -1"),
                },
            });
        } else if let Some(x) = x {
            let x = x as i128;
            if x < lo || x > hi {
                refusals.push(RowRefusal {
                    row: i,
                    field: Field::Value,
                    why: format!("{x} does not fit {base}, which holds {lo} to {hi}"),
                });
            } else if let Some((m, _)) = values.iter().find(|(_, y)| *y == x as i64) {
                refusals.push(RowRefusal {
                    row: i,
                    field: Field::Value,
                    why: format!("{x} is given already, in row {}", m + 1),
                });
            }
        }
        if let Some(x) = x {
            values.push((i, x));
        }
        if n.is_empty() {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Name,
                why: "a name is needed".into(),
            });
        } else if !crate::names::is_c_identifier(n) {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Name,
                why: format!("{n:?} is no C identifier"),
            });
        } else if let Some(at) = freebsd_define(n) {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Name,
                why: format!("{at} #defines {n}: a name of your own is not one of FreeBSD's"),
            });
        } else if let Some((m, _)) = names.iter().find(|(_, y)| *y == n) {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Name,
                why: format!("{n} is given already, in row {}", m + 1),
            });
        }
        names.push((i, n));
        if !v.is_empty() && !n.is_empty() && !row.sourced {
            refusals.push(RowRefusal {
                row: i,
                field: Field::Source,
                why: "no source is given for this value".into(),
            });
        }
    }
    refusals
}

/// The refusals of `rows`, values of a set that exists, against the set's other values (each its
/// value and its name, FreeBSD's family's included): a value or a name the set has already, at the
/// row's field. `was` is the value a row edits in place, which is not another: its own name and
/// value are free to keep. A row that does not read ([`parse_value`]) is [`row_refusals`]'s.
pub fn set_refusals(rows: &[Row], members: &[(i64, String)], was: Option<i64>) -> Vec<RowRefusal> {
    let others: Vec<&(i64, String)> = members.iter().filter(|(v, _)| Some(*v) != was).collect();
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let n = row.name.trim();
        let x = parse_value(&row.value);
        if let Some((_, name)) = others.iter().find(|(v, _)| Some(*v) == x) {
            out.push(RowRefusal {
                row: i,
                field: Field::Value,
                why: format!("{} is named {name} in the set already", row.value.trim()),
            });
        }
        if let Some((v, _)) = others.iter().find(|(_, m)| !n.is_empty() && m == n) {
            out.push(RowRefusal {
                row: i,
                field: Field::Name,
                why: format!("{n} names {v} in the set already"),
            });
        }
    }
    out
}
