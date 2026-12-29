// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The rows of a family's values as typed (ATL-85), each refused at its row and field. The names
//! a FreeBSD header defines are given here by a closure of invented places; every rule is held on
//! several rows, each with a control: the same row as it is accepted.

use std::cell::RefCell;

use atlas_choices::family_rows::{parse_value, row_refusals, set_refusals, Field, Row, RowRefusal};

fn row(value: &str, name: &str, sourced: bool) -> Row {
    Row {
        value: value.into(),
        name: name.into(),
        sourced,
    }
}

/// Where the closure says a FreeBSD header defines a name: two names, each at a place of its own.
fn freebsd(name: &str) -> Option<String> {
    match name {
        "EINVAL" => Some("sys/sys/errno.h:61".into()),
        "O_RDONLY" => Some("sys/sys/fcntl.h:104".into()),
        _ => None,
    }
}

fn refusals(rows: &[Row], base: &str) -> Vec<RowRefusal> {
    row_refusals(rows, base, &freebsd)
}

fn refused(row: usize, field: Field, why: &str) -> RowRefusal {
    RowRefusal {
        row,
        field,
        why: why.into(),
    }
}

const NO_VALUE: &str = "is no value: 16, 0x10 or -1";

#[test]
fn a_value_is_decimal_hex_or_negative() {
    for (text, value) in [
        ("16", 16),
        (" 0x10 ", 16),
        ("0X1f", 31),
        ("0xABCdef", 0xabcdef),
        ("-1", -1),
        ("-0x10", -16),
        ("0", 0),
        ("-0", 0),
        ("007", 7),
        ("\t42\n", 42),
        ("9223372036854775807", i64::MAX),
        ("-9223372036854775808", i64::MIN),
        ("0x7fffffffffffffff", i64::MAX),
        ("-0x8000000000000000", i64::MIN),
    ] {
        assert_eq!(parse_value(text), Some(value), "{text:?}");
    }
}

#[test]
fn control_anything_else_is_no_value() {
    for text in [
        "sixteen",
        "",
        "  ",
        "-",
        "0x",
        "-0x",
        "+16",
        "1 6",
        "- 1",
        "0x-1",
        "--1",
        "1.0",
        "1e3",
        "0x1g",
        "0b101",
        "1_000",
        "9223372036854775808",
        "-9223372036854775809",
        "0x8000000000000000",
        "0xffffffffffffffff",
    ] {
        assert_eq!(parse_value(text), None, "{text:?}");
    }
}

#[test]
fn rows_with_a_value_a_name_and_a_source_are_not_refused() {
    let rows = [
        row("0", "TINY_STATUS_NONE", true),
        row("1", "TINY_STATUS_RUNNING", true),
        row("0x2", "TINY_STATUS_FINISHED", true),
        row("-1", "TINY_STATUS_ERROR", true),
    ];
    assert_eq!(refusals(&rows, "int32_t"), vec![]);
    assert_eq!(refusals(&[], "int32_t"), vec![]);
}

#[test]
fn an_empty_row_is_skipped() {
    let rows = [
        row("", "", false),
        row("  ", "\t", false),
        row("", "", true),
    ];
    assert_eq!(refusals(&rows, "int32_t"), vec![]);
    // The rows keep their indices: the refused one is the fourth.
    let rows = [
        row("", "", false),
        row("1", "TINY_A", true),
        row(" ", " ", false),
        row("two", "TINY_B", true),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![refused(3, Field::Value, &format!("\"two\" {NO_VALUE}"))]
    );
}

#[test]
fn a_value_that_does_not_parse_is_refused_at_its_row() {
    let rows = [
        row("sixteen", "TINY_A", true),
        row("1", "TINY_B", true),
        row("+3", "TINY_C", true),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![
            refused(0, Field::Value, &format!("\"sixteen\" {NO_VALUE}")),
            refused(2, Field::Value, &format!("\"+3\" {NO_VALUE}")),
        ]
    );
    // A name with no value: the value is needed, and the source is not asked for.
    assert_eq!(
        refusals(&[row(" ", "TINY_A", false)], "int32_t"),
        vec![refused(
            0,
            Field::Value,
            "a value is needed: 16, 0x10 or -1"
        )]
    );
}

#[test]
fn a_value_that_does_not_fit_the_base_is_refused() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "128",
            "int8_t",
            "128 does not fit int8_t, which holds -128 to 127",
        ),
        (
            "-129",
            "int8_t",
            "-129 does not fit int8_t, which holds -128 to 127",
        ),
        (
            "256",
            "uint8_t",
            "256 does not fit uint8_t, which holds 0 to 255",
        ),
        (
            "-1",
            "uint8_t",
            "-1 does not fit uint8_t, which holds 0 to 255",
        ),
        (
            "0x8000",
            "int16_t",
            "32768 does not fit int16_t, which holds -32768 to 32767",
        ),
        (
            "65536",
            "uint16_t",
            "65536 does not fit uint16_t, which holds 0 to 65535",
        ),
        (
            "0xffffffff",
            "int32_t",
            "4294967295 does not fit int32_t, which holds -2147483648 to 2147483647",
        ),
        (
            "-0x80000001",
            "int32_t",
            "-2147483649 does not fit int32_t, which holds -2147483648 to 2147483647",
        ),
        (
            "0x100000000",
            "uint32_t",
            "4294967296 does not fit uint32_t, which holds 0 to 4294967295",
        ),
        (
            "-1",
            "uint64_t",
            "-1 does not fit uint64_t, which holds 0 to 18446744073709551615",
        ),
    ];
    for (value, base, why) in cases {
        assert_eq!(
            refusals(&[row(value, "TINY_A", true)], base),
            vec![refused(0, Field::Value, why)],
            "{value} in {base}"
        );
    }
}

#[test]
fn control_a_value_at_the_edge_of_the_base_fits() {
    let cases: &[(&str, &str)] = &[
        ("127", "int8_t"),
        ("-128", "int8_t"),
        ("255", "uint8_t"),
        ("0", "uint8_t"),
        ("-0x8000", "int16_t"),
        ("0xffff", "uint16_t"),
        ("2147483647", "int32_t"),
        ("-2147483648", "int32_t"),
        ("0xffffffff", "uint32_t"),
        ("-9223372036854775808", "int64_t"),
        ("0x7fffffffffffffff", "int64_t"),
        ("0x7fffffffffffffff", "uint64_t"),
    ];
    for (value, base) in cases {
        assert_eq!(
            refusals(&[row(value, "TINY_A", true)], base),
            vec![],
            "{value} in {base}"
        );
    }
    // A base that is none of the fixed-width integers holds no value to its range here: the
    // base is refused at its own field.
    for base in ["int", "clockid_t", ""] {
        assert_eq!(
            refusals(&[row("0xffffffffff", "TINY_A", true)], base),
            vec![],
            "{base:?}"
        );
    }
}

#[test]
fn a_value_given_twice_is_refused_at_the_second() {
    let rows = [
        row("1", "TINY_A", true),
        row("2", "TINY_B", true),
        row("0x1", "TINY_C", true),
        row("", "", false),
        row(" 1 ", "TINY_D", true),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![
            refused(2, Field::Value, "1 is given already, in row 1"),
            refused(4, Field::Value, "1 is given already, in row 1"),
        ]
    );
    let rows = [
        row("-1", "TINY_A", true),
        row("3", "TINY_B", true),
        row("-0x1", "TINY_C", true),
        row("3", "TINY_D", true),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![
            refused(2, Field::Value, "-1 is given already, in row 1"),
            refused(3, Field::Value, "3 is given already, in row 2"),
        ]
    );
}

#[test]
fn control_a_value_refused_otherwise_is_said_so_first() {
    // Each field is refused once, by the first rule that refuses it: a value that does not fit
    // is said not to fit, even given twice; it is still the first of its value.
    let rows = [row("300", "TINY_A", true), row("300", "TINY_B", true)];
    assert_eq!(
        refusals(&rows, "uint8_t"),
        vec![
            refused(
                0,
                Field::Value,
                "300 does not fit uint8_t, which holds 0 to 255"
            ),
            refused(
                1,
                Field::Value,
                "300 does not fit uint8_t, which holds 0 to 255"
            ),
        ]
    );
    let rows = [row("300", "TINY_A", true), row("0x12c", "TINY_B", true)];
    assert_eq!(
        refusals(&rows, "uint16_t"),
        vec![refused(1, Field::Value, "300 is given already, in row 1")]
    );
}

#[test]
fn a_name_given_twice_is_refused_at_the_second() {
    let rows = [
        row("1", "TINY_A", true),
        row("2", "TINY_B", true),
        row("3", " TINY_A ", true),
        row("4", "TINY_B", true),
        row("5", "TINY_a", true),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![
            refused(2, Field::Name, "TINY_A is given already, in row 1"),
            refused(3, Field::Name, "TINY_B is given already, in row 2"),
        ]
    );
}

#[test]
fn a_name_is_a_c_identifier() {
    for name in ["1TINY", "TINY-A", "TINY A", "tiny.a", "é", "TINY$"] {
        assert_eq!(
            refusals(&[row("1", name, true)], "int32_t"),
            vec![refused(
                0,
                Field::Name,
                &format!("{:?} is no C identifier", name.trim())
            )],
            "{name:?}"
        );
    }
    assert_eq!(
        refusals(&[row("1", "  ", false)], "int32_t"),
        vec![refused(0, Field::Name, "a name is needed")]
    );
}

#[test]
fn control_an_identifier_is_a_name() {
    let rows = [
        row("1", "_TINY", true),
        row("2", "a", true),
        row("3", "Tiny9_x", true),
        row("4", "  _ ", true),
    ];
    assert_eq!(refusals(&rows, "int32_t"), vec![]);
}

#[test]
fn a_name_a_freebsd_header_defines_is_refused() {
    let rows = [
        row("1", "TINY_A", true),
        row("22", "EINVAL", true),
        row("0", " O_RDONLY", true),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![
            refused(
                1,
                Field::Name,
                "sys/sys/errno.h:61 #defines EINVAL: a name of your own is not one of FreeBSD's"
            ),
            refused(
                2,
                Field::Name,
                "sys/sys/fcntl.h:104 #defines O_RDONLY: a name of your own is not one of FreeBSD's"
            ),
        ]
    );
}

#[test]
fn control_the_closure_says_which_names_freebsd_defines() {
    // The same rows with a closure that knows none.
    let rows = [row("22", "EINVAL", true), row("0", "O_RDONLY", true)];
    assert_eq!(row_refusals(&rows, "int32_t", &|_| None), vec![]);
    // It is asked of a C identifier only, trimmed.
    let asked = RefCell::new(Vec::new());
    let ask = |n: &str| {
        asked.borrow_mut().push(n.to_string());
        None
    };
    row_refusals(
        &[
            row("1", " TINY_A ", true),
            row("2", "1TINY", true),
            row("", "", true),
        ],
        "int32_t",
        &ask,
    );
    assert_eq!(asked.into_inner(), vec!["TINY_A".to_string()]);
}

#[test]
fn a_value_and_a_name_with_no_source_are_refused_at_the_source() {
    let rows = [
        row("1", "TINY_A", true),
        row("2", "TINY_B", false),
        row("3", "TINY_C", false),
    ];
    assert_eq!(
        refusals(&rows, "int32_t"),
        vec![
            refused(1, Field::Source, "no source is given for this value"),
            refused(2, Field::Source, "no source is given for this value"),
        ]
    );
    // Asked even when the value or the name is refused.
    assert_eq!(
        refusals(&[row("x", "1y", false)], "int32_t"),
        vec![
            refused(0, Field::Value, &format!("\"x\" {NO_VALUE}")),
            refused(0, Field::Name, "\"1y\" is no C identifier"),
            refused(0, Field::Source, "no source is given for this value"),
        ]
    );
}

#[test]
fn control_a_row_missing_its_value_or_its_name_is_not_asked_a_source() {
    assert_eq!(
        refusals(&[row("1", "", false)], "int32_t"),
        vec![refused(0, Field::Name, "a name is needed")]
    );
    assert_eq!(
        refusals(&[row("", "TINY_A", false)], "int32_t"),
        vec![refused(
            0,
            Field::Value,
            "a value is needed: 16, 0x10 or -1"
        )]
    );
}

#[test]
fn every_refusal_is_given_in_row_and_field_order() {
    let rows = [
        row("1", "TINY_A", true),
        row("1", "EINVAL", false),
        row("", "", false),
        row("0x100", "TINY_A", true),
        row("q", "", true),
    ];
    assert_eq!(
        refusals(&rows, "uint8_t"),
        vec![
            refused(1, Field::Value, "1 is given already, in row 1"),
            refused(
                1,
                Field::Name,
                "sys/sys/errno.h:61 #defines EINVAL: a name of your own is not one of FreeBSD's"
            ),
            refused(1, Field::Source, "no source is given for this value"),
            refused(
                3,
                Field::Value,
                "256 does not fit uint8_t, which holds 0 to 255"
            ),
            refused(3, Field::Name, "TINY_A is given already, in row 1"),
            refused(4, Field::Value, &format!("\"q\" {NO_VALUE}")),
            refused(4, Field::Name, "a name is needed"),
        ]
    );
}

/// A value of a set that exists, edited in place, is held to the set's other values: a value or a
/// name another value has is refused at its field. The controls: the value edited keeps its own
/// value and name, and a set with no such value refuses nothing.
#[test]
fn a_value_edited_in_place_is_held_to_the_set_s_other_values() {
    let members: Vec<(i64, String)> = [(0, "TINY_NONE"), (1, "TINY_RUNNING"), (2, "TINY_DONE")]
        .iter()
        .map(|(v, n)| (*v, n.to_string()))
        .collect();
    assert_eq!(
        set_refusals(&[row("1", "TINY_DONE", true)], &members, Some(0)),
        vec![
            refused(
                0,
                Field::Value,
                "1 is named TINY_RUNNING in the set already"
            ),
            refused(0, Field::Name, "TINY_DONE names 2 in the set already"),
        ]
    );
    // Controls: its own value and name, a new name, a new value.
    for r in [
        row("0", "TINY_NONE", true),
        row("0", "TINY_STATUS_NONE", true),
        row("7", "TINY_NONE", true),
    ] {
        assert!(set_refusals(&[r], &members, Some(0)).is_empty());
    }
    // Control: with no value edited, the set's own value is another's.
    assert_eq!(
        set_refusals(&[row("0", "TINY_X", true)], &members, None),
        vec![refused(
            0,
            Field::Value,
            "0 is named TINY_NONE in the set already"
        )]
    );
}

/// A number that no value of names/ holds is said to be too large or too small. The control: a word
/// is no value.
#[test]
fn a_number_out_of_reach_is_said_to_be_so() {
    let greatest = "is too large: a value is at most 0x7fffffffffffffff";
    let least = "is too small: a value is at least -9223372036854775808";
    let huge = "9".repeat(60);
    for (text, why) in [
        (
            "0x8100090022000000",
            format!("0x8100090022000000 {greatest}"),
        ),
        (huge.as_str(), format!("{huge} {greatest}")),
        (
            "-9223372036854775809",
            format!("-9223372036854775809 {least}"),
        ),
        ("0x81g", format!("\"0x81g\" {NO_VALUE}")),
    ] {
        let found = refusals(&[row(text, "TINY_A", true)], "uint64_t");
        assert_eq!(found, vec![refused(0, Field::Value, &why)]);
    }
}
