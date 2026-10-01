// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-120: the alignment `=` draws, on sequences whose answer is known by construction, each with
//! its control.

use atlas_decomp::compare::{align, normalized_c};
use atlas_format::compare::functions;
use serde_json::json;

fn lines(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_string).collect()
}

#[test]
fn a_line_one_side_adds_is_the_one_marked() {
    let a = lines("push mov store add ret");
    let b = lines("push mov add ret");
    let aligned = align(&a, &b);
    let one_sided: Vec<_> = aligned
        .iter()
        .filter(|(i, j)| i.is_none() || j.is_none())
        .collect();
    assert_eq!(vec![&(Some(2), None)], one_sided);
    // Every line of each side appears once, in order.
    let left: Vec<usize> = aligned.iter().filter_map(|(i, _)| *i).collect();
    let right: Vec<usize> = aligned.iter().filter_map(|(_, j)| *j).collect();
    assert_eq!((0..5).collect::<Vec<_>>(), left);
    assert_eq!((0..4).collect::<Vec<_>>(), right);
    // The control: two identical sides pair every line.
    assert!(align(&a, &a).iter().all(|(i, j)| i.is_some() && i == j));
}

#[test]
fn a_generated_names_address_is_taken_out_and_a_constant_is_not() {
    assert_eq!(
        normalized_c("  FUN_00001234(DAT_000abc, 5);"),
        normalized_c("  FUN_00005678(DAT_000def, 5);")
    );
    // The control: a constant is what the code says, and it is compared.
    assert_ne!(
        normalized_c("  if (v < 0x5000000) {"),
        normalized_c("  if (v < 0x4000000) {")
    );
}

#[test]
fn a_function_is_listed_where_a_fact_differs_or_it_is_exported_in_one_only() {
    let a = json!({"functions": {
        "same": {"arity": {"floor": {"value": 2}}},
        "grows": {"arity": {"floor": {"value": 4}}},
        "later": {"arity": {"floor": {"value": 1}}},
    }});
    let b = json!({"functions": {
        "same": {"arity": {"floor": {"value": 2}}},
        "grows": {"arity": {"floor": {"value": 3}}},
    }});
    let d = functions(&a, &b, "A", "B");
    assert_eq!(vec!["grows", "later"], d.keys().collect::<Vec<_>>());
    assert_eq!(vec!["arity floor: 4 at A, 3 at B"], d["grows"]);
    assert_eq!(vec!["exported at A, absent at B"], d["later"]);
    // The control: a measurement compared with itself lists nothing.
    assert!(functions(&a, &a, "A", "A").is_empty());
}
