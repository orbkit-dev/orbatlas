// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The format's names and rules that the validator and the writer both hold to: the schemas, the
//! corpus ids, the errno function, the usage window, an ioctl's direction as written, and the
//! facts of an SDK gate's arms and the rule for which of them differ.
//!
//! atlas-measure's writer names them from here, so they are in the measuring digest (build.rs).

/// The measured/<lib>.json versions the validator knows.
pub const MEASURED: &str = "ps4-abi/4";

/// A caller corpus file, `measured/callers/<id>/<lib>.json` (ps4-abi decision-10).
pub const CALLERS: &str = "ps4-abi-callers/2";

/// A console's runs, `measured/hardware/<lib>.json` (ps4-abi decision-9).
pub const HARDWARE: &str = "ps4-abi-hw/1";

/// The decision that admits PS4 retail titles as a class; every retail corpus file names it.
pub const RETAIL_DECISION: &str = "decision-13";

/// Whether `id` names a corpus the way ps4-abi decision-10 lays them out: lower-case letters, digits and
/// dashes. A retail title's corpus is `cusa-<titleid>`.
pub fn valid_corpus_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The function an errno wrapper's failure path calls: `__error`, checked by its NID (ps4-abi ABI-92).
pub const ERRNO_FUNCTION: &str = "__error";

/// How many imports each side of a call site a usage record keeps (ps4-abi ABI-54).
pub const USAGE_WINDOW: usize = 3;

/// An ioctl command's direction as the files write it: `void`, `out`, `in` or `in_out`.
pub fn direction_name(direction: atlas_shared::ioccom::Direction) -> &'static str {
    use atlas_shared::ioccom::Direction;
    match direction {
        Direction::Void => "void",
        Direction::Out => "out",
        Direction::In => "in",
        Direction::InOut => "in_out",
    }
}

/// The facts of an arm that are compared across a gate, as `sdk_gates.differs` names them (ps4-abi
/// ABI-112).
pub const ARM_FACTS: &[&str] = &["floor", "syscalls", "stub_calls", "end"];

/// The facts among `facts` in which two of `arms` differ by
/// [`measured_differ`](crate::conventions::measured_differ), in that order.
pub fn arms_differ<'k>(arms: &[serde_json::Value], facts: &[&'k str]) -> Vec<&'k str> {
    use crate::conventions::measured_differ;
    facts
        .iter()
        .copied()
        .filter(|k| {
            arms.iter().enumerate().any(|(i, a)| {
                arms[i + 1..]
                    .iter()
                    .any(|b| measured_differ(&a[*k], &b[*k]))
            })
        })
        .collect()
}
