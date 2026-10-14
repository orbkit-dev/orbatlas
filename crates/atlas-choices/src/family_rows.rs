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
//! ⚠ The rows alone: a value or a name the set has already from its FreeBSD family, or from
//! values recorded before, is the set's check's to refuse.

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
    let _ = text;
    todo!("contract atl-85a")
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
    let _ = (rows, base, freebsd_define);
    todo!("contract atl-85a")
}
