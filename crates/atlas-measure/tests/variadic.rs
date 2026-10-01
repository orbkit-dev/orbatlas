// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The eight-register discriminator, and the naive form it exists to reject. ps4-abi ABI-6, ported in
//! ps4-abi ABI-13; names are the Python's. The compiler-built check of the same rule is in `ingest.rs`.

use atlas_measure::variadic::{measured_record, scan, Scan, INSTRUCTIONS};

/// The prologue of a real variadic function, as probe-core's disassembler prints it.
fn prologue(test_al: bool) -> Vec<(u64, String)> {
    let mut out = vec![
        (0x00, "push rbp".to_string()),
        (0x01, "mov rbp,rsp".to_string()),
        (0x08, "mov [rbp-0xc8],rsi".to_string()),
        (0x2d, "je short 0x55".to_string()),
    ];
    if test_al {
        out.push((0x2b, "test al,al".to_string()));
    }
    out
}

fn with(
    mut lines: Vec<(u64, String)>,
    extra: impl IntoIterator<Item = (u64, String)>,
) -> Vec<(u64, String)> {
    lines.extend(extra);
    lines.push((0x100, "ret".to_string()));
    lines.sort();
    lines
}

fn spills(n: u64) -> Vec<(u64, String)> {
    (0..n)
        .map(|i| {
            (
                0x2f + 7 * i,
                format!("movaps [rbp-{:#x}],xmm{i}", 0xa0 - 0x10 * i),
            )
        })
        .collect()
}

fn run(listing: &[(u64, String)], size: Option<u64>) -> Scan {
    scan(
        listing.iter().map(|(a, t)| (*a, t.as_str())),
        0,
        size,
        INSTRUCTIONS,
    )
}

#[test]
fn test_all_eight_distinct_spills_behind_a_test_of_al_is_variadic() {
    let result = run(&with(prologue(true), spills(8)), None);
    assert!(result.value);
    assert_eq!(8, result.spilled.len());
}

/// ⚠ THE point of the task. Three spills behind a test of %al is what creat and nanosleep look
/// like, and the naive rule — an %al test plus any movaps — calls them variadic.
#[test]
fn test_the_naive_any_movaps_form_would_get_this_wrong() {
    let result = run(&with(prologue(true), spills(3)), None);
    assert!(
        !result.value,
        "three distinct xmm registers is not the rule"
    );
    assert!(
        result.test_al,
        "the naive form's first condition IS met here"
    );
    assert_eq!(
        3,
        result.spilled.len(),
        "and so is its second: there are movaps"
    );
}

#[test]
fn test_seven_distinct_spills_is_not_enough() {
    assert!(!run(&with(prologue(true), spills(7)), None).value);
}

/// Distinctly, not eight times: a loop or an unrolled copy could store one register repeatedly.
#[test]
fn test_eight_spills_of_fewer_than_eight_distinct_registers_is_not_enough() {
    let repeated = (0..8).map(|i| (0x2f + 7 * i, "movaps [rbp-0xa0],xmm0".to_string()));
    assert!(!run(&with(prologue(true), repeated), None).value);
}

/// The %al test is what makes the save area conditional.
#[test]
fn test_eight_spills_with_no_test_of_al_is_not_variadic() {
    assert!(!run(&with(prologue(false), spills(8)), None).value);
}

/// ⚠ These modules are built with AVX: libkernel's `open` spills with vmovaps.
#[test]
fn test_the_avx_spelling_counts() {
    let avx = (0..8).map(|i| {
        (
            0x2f + 8 * i,
            format!("vmovaps [rbp-{:#x}],xmm{i}", 0xd0 - 0x10 * i),
        )
    });
    assert!(run(&with(prologue(true), avx), None).value);
}

/// The window is the function, by its symbol size where there is one.
#[test]
fn test_a_spill_outside_the_window_does_not_count() {
    let result = run(&with(prologue(true), spills(8)), Some(0x30));
    assert!(!result.value);
    assert_eq!(Some(0x30), result.bytes);
}

/// `movaps xmm0,[rbp-0x10]` is a load into xmm0, not a spill.
#[test]
fn test_a_load_from_an_xmm_register_is_not_a_spill() {
    let loads = (0..8).map(|i| (0x2f + 7 * i, format!("movaps xmm{i},[rbp-0x10]")));
    assert!(!run(&with(prologue(true), loads), None).value);
}

#[test]
fn test_both_limits_travel_with_every_verdict() {
    let (record, limits) = measured_record(&run(&with(prologue(true), spills(8)), None));
    assert_eq!(true, record["value"]);
    let method = record["method"].as_str().expect("method");
    assert!(method.contains("all eight of xmm0..xmm7"));
    assert!(method.contains("naive form"));
    let limit = |key: &str| {
        limits
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
            .expect(key)
    };
    assert!(limit("variadic_fixed_count").contains("fixed parameters"));
    assert!(limit("variadic_scope").contains("about that build"));
}

/// xmm8 and above are not argument registers, and `xmm10` must not read as `xmm1`.
#[test]
fn a_spill_of_xmm8_or_above_is_not_an_argument_register() {
    let high = (0..8).map(|i| (0x2f + 7 * i, format!("movaps [rbp-0x10],xmm{}", 8 + i)));
    let result = run(&with(prologue(true), high), None);
    assert!(result.spilled.is_empty(), "{:?}", result.spilled);
}
