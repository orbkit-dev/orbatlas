// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A FreeBSD prototype held to a measurement (ps4-abi decision-15): where a page's parameters go on
//! x86-64, and each measured fact the page contradicts. [`crate::freebsd_man`] reads the pages;
//! this module compares them. It is outside the measuring digest (ps4-abi ABI-147): nothing the ingest or
//! the sweep reaches names it, so a fix to the comparison is not a measuring change.

use crate::freebsd_man::{Param, Prototype};

/// Whether a type is passed in a vector register: a `float` or a `double`, not through a pointer.
/// The one rule a names entry is classed by too (ps4-abi ABI-97, `names::is_vector`).
pub fn is_float(spelling: &str) -> bool {
    let words: Vec<&str> = spelling.split_whitespace().collect();
    !spelling.contains('*')
        && !spelling.contains('[')
        && words.iter().any(|w| *w == "float" || *w == "double")
        // `long double` is x87's, passed in memory, never in a vector register (ps4-abi ABI-111).
        && !words.contains(&"long")
}

/// Where a parameter goes, as far as its spelling says (ps4-abi ABI-111): an integer register, a vector
/// register, or somewhere this tool does not work out — a structure or a union passed by value, whose
/// registers depend on its members, or a `long double`, passed in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Integer,
    Vector,
    Unknown,
}

/// The [`Place`] of a FreeBSD prototype's parameter type.
pub fn place(spelling: &str) -> Place {
    if is_pointer(spelling) || one_integer_aggregate(spelling) {
        return Place::Integer;
    }
    let words: Vec<&str> = spelling.split_whitespace().collect();
    if words.contains(&"struct") || words.contains(&"union") {
        return Place::Unknown;
    }
    if words.contains(&"double") && words.contains(&"long") {
        return Place::Unknown;
    }
    if is_float(spelling) {
        Place::Vector
    } else {
        Place::Integer
    }
}

/// The one integer-position rule, for a FreeBSD page and a names entry alike (ps4-abi ABI-111): which of
/// `places`, a parameter list's in order, is integer argument `position`. The integer parameters
/// are counted alone, a vector one taking no integer position (ps4-abi ABI-98); from a parameter whose place
/// is unknown on, no parameter has a known position.
pub fn integer_index_of(places: impl IntoIterator<Item = Place>, position: usize) -> Option<usize> {
    let mut n = 0;
    for (i, place) in places.into_iter().enumerate() {
        match place {
            Place::Vector => {}
            Place::Unknown => return None,
            Place::Integer if n == position => return Some(i),
            Place::Integer => n += 1,
        }
    }
    None
}

/// Which of `types`, a prototype's parameter types in order, is integer argument `position`, by
/// [`integer_index_of`] over each type's [`place`].
pub fn integer_index<'t>(
    types: impl IntoIterator<Item = &'t str>,
    position: usize,
) -> Option<usize> {
    integer_index_of(types.into_iter().map(place), position)
}

/// The typedefs FreeBSD's `sys/sys/_pthreadtypes.h` makes pointers, the same in every pinned tree
/// (a test reads them there).
pub const PTHREAD_POINTERS: &[&str] = &[
    "pthread_t",
    "pthread_attr_t",
    "pthread_mutex_t",
    "pthread_mutexattr_t",
    "pthread_cond_t",
    "pthread_condattr_t",
    "pthread_rwlock_t",
    "pthread_rwlockattr_t",
    "pthread_barrier_t",
    "pthread_barrierattr_t",
    "pthread_spinlock_t",
    "pthread_addr_t",
];

/// The typedefs FreeBSD's `sys/sys/signal.h` makes pointers, the same in every pinned tree (a test
/// reads them there): `sig_t` is `__sighandler_t *` (ps4-abi ABI-147).
pub const SIGNAL_POINTERS: &[&str] = &["sig_t"];

/// Whether a type is an address: a pointer, an array, or a function pointer. `jmp_buf`, `sigjmp_buf`
/// and x86-64's `va_list` are typedefs of arrays, so they are passed as pointers too, and so is every
/// pthread and signal typedef FreeBSD makes a pointer, and `caddr_t`, `sys/sys/types.h`'s `char *`.
pub fn is_pointer(ty: &str) -> bool {
    ty.contains('*')
        || ty.contains('[')
        || ty.split_whitespace().any(|w| {
            matches!(
                w,
                "jmp_buf" | "sigjmp_buf" | "va_list" | "__va_list" | "caddr_t" | "c_caddr_t"
            ) || PTHREAD_POINTERS.contains(&w)
                || SIGNAL_POINTERS.contains(&w)
        })
}

/// The aggregates FreeBSD passes by value that are one eightbyte of INTEGER class, so one integer
/// register on amd64 (ps4-abi ABI-147): `union sigval` is an `int` and a `void *`. Every pinned tree's
/// header is held to that by a test, which lays each out with the pinned clang.
pub const ONE_INTEGER_AGGREGATES: &[&str] = &["union sigval"];

/// Whether `spelling` names one of [`ONE_INTEGER_AGGREGATES`], qualifiers aside.
fn one_integer_aggregate(spelling: &str) -> bool {
    let bare = spelling
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile"))
        .collect::<Vec<_>>()
        .join(" ");
    ONE_INTEGER_AGGREGATES.contains(&bare.as_str())
}

/// Where the stack arguments of a prototype's integer parameters `ints` contradict the measured
/// `stack_arity`: those after the sixth go on the stack, one eightbyte each.
pub fn stack_disagreements(ints: &[&Param], record: &serde_json::Value) -> Vec<String> {
    stack_lines((ints.len() as u64).saturating_sub(6), record, false)
}

/// [`stack_disagreements`] of a count of `stack` arguments, where a `variadic` prototype's `...` may
/// supply what a floor above its named parameters counts.
fn stack_lines(stack: u64, record: &serde_json::Value, variadic: bool) -> Vec<String> {
    let mut out = Vec::new();
    let s_arity = &record["stack_arity"];
    if let Some(f) = s_arity["floor"]["value"]
        .as_u64()
        .filter(|&f| stack < f && !variadic)
    {
        out.push(format!(
            "{stack} stack argument(s), below the measured stack floor of {f}"
        ));
    }
    if let Some(c) = s_arity["ceiling"]["value"].as_u64().filter(|&c| stack > c) {
        out.push(format!(
            "{stack} stack argument(s), above the measured stack ceiling of {c}"
        ));
    }
    out
}

/// What a return type is, for the width check of `F` (ps4-abi ABI-75).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnWidth {
    Void,
    Bits(u64),
}

/// The width of a FreeBSD return type on x86-64: `void`, a 32-bit integer, or a 64-bit integer or
/// pointer. `None` for a type this list does not size, which `F` refuses rather than guesses.
pub fn return_width(ty: &str) -> Option<ReturnWidth> {
    let ty = ty
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile"))
        .collect::<Vec<_>>()
        .join(" ");
    if ty == "void" {
        return Some(ReturnWidth::Void);
    }
    if is_pointer(&ty) {
        return Some(ReturnWidth::Bits(64));
    }
    match ty.as_str() {
        "int" | "unsigned int" | "unsigned" | "u_int" | "int32_t" | "uint32_t" | "pid_t"
        | "uid_t" | "gid_t" => Some(ReturnWidth::Bits(32)),
        "long" | "unsigned long" | "u_long" | "size_t" | "ssize_t" | "off_t" | "int64_t"
        | "uint64_t" | "intptr_t" | "uintptr_t" | "time_t" => Some(ReturnWidth::Bits(64)),
        _ => None,
    }
}

/// Whether the return type `ty` agrees with a function's measured `returns` (ps4-abi ABI-18), or why not.
/// A type of N bits agrees where every return measured is the function's own write of N bits.
/// `void` agrees where every return measured is `by: none`, nothing written since entry, or where
/// the function never returns (a forwarder of shape `call-ud2`, ps4-abi ABI-71). A return passed through
/// from a callee or a syscall has no width measured, so it agrees with nothing.
pub fn return_disagreement(ty: &str, record: &serde_json::Value) -> Option<String> {
    let Some(width) = return_width(ty) else {
        return Some(format!("the return type `{ty}` has no known width"));
    };
    if record["forwarder"]["shape"] == "call-ud2" {
        return (width != ReturnWidth::Void).then(|| {
            format!("the return type `{ty}`, and the function never returns (call-ud2, ABI-71)")
        });
    }
    let returns: Vec<&serde_json::Value> =
        record["returns"].as_array().into_iter().flatten().collect();
    if returns.is_empty() {
        return Some("no return was measured".into());
    }
    for r in returns {
        let by = r["by"].as_str().unwrap_or("?");
        let fits = match width {
            ReturnWidth::Void => by == "none",
            ReturnWidth::Bits(b) => by == "instruction" && r["bits"].as_u64() == Some(b),
        };
        if !fits {
            let seen = match r["bits"].as_u64() {
                Some(bits) => format!("a {bits}-bit write"),
                None => format!("`by: {by}`"),
            };
            return Some(format!(
                "the return type `{ty}` and the return measured at {} ({seen})",
                r["ret_at"].as_str().unwrap_or("?")
            ));
        }
    }
    None
}

/// Where a page's prototype contradicts the measurement of a function, each as a line naming the
/// fact (ps4-abi decision-15). Empty when every fact measured agrees; a fact not measured contradicts
/// nothing. `record` is a function's record in `measured/`, overlaid with its corpora.
pub fn disagreements(proto: &Prototype, record: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    // ps4-abi ABI-111: a parameter whose place is unknown leaves every register after it unknown, so the
    // page cannot be held to the measurement at all, and is no proposal.
    if let Some(p) = proto.params.iter().find(|p| place(&p.ty) == Place::Unknown) {
        out.push(format!(
            "parameter `{}` is a structure or a union passed by value, or a long double: which \
             registers the page's parameters take is not worked out here",
            p.ty
        ));
        return out;
    }
    let ints: Vec<&Param> = proto
        .params
        .iter()
        .filter(|p| place(&p.ty) == Place::Integer)
        .collect();
    let floats = proto.params.len() - ints.len();
    let n = ints.len() as u64;
    // ps4-abi ABI-147: a floor above a variadic page's named parameters counts what its `...` supplies. On
    // amd64 an argument after `...` travels where a fixed one of its class would, so a callee
    // reading it from that register implements the variadic prototype.
    let variadic = proto.variadic;
    let arity = &record["arity"];
    if let Some(f) = arity["floor"]["value"]
        .as_u64()
        .filter(|&f| n < f && !variadic)
    {
        out.push(format!(
            "{n} integer parameter(s), below the measured floor of {f}"
        ));
    }
    // The ceilings count registers: six integer, eight float. What is past them is the stack's.
    if let Some(c) = arity["ceiling"]["value"].as_u64().filter(|&c| n.min(6) > c) {
        out.push(format!(
            "{n} integer parameter(s), above the measured ceiling of {c}"
        ));
    }
    let stack = n.saturating_sub(6) + (floats as u64).saturating_sub(8);
    out.extend(stack_lines(stack, record, variadic));
    let f_arity = &record["float_arity"];
    if let Some(c) = f_arity["ceiling"]["value"]
        .as_u64()
        .filter(|&c| (floats as u64).min(8) > c)
    {
        out.push(format!(
            "{floats} float parameter(s), above the measured float ceiling of {c}"
        ));
    }
    if let Some(f) = f_arity["floor"]["value"]
        .as_u64()
        .filter(|&f| (floats as u64) < f && !variadic)
    {
        out.push(format!(
            "{floats} float parameter(s), below the measured float floor of {f}"
        ));
    }
    // A callee measured variadic contradicts a page that is not. The reverse is [`remarks`]': a
    // callee without the save area takes the `...` as fixed arguments, which calls it correctly.
    if record["variadic"]["value"].as_bool() == Some(true) && !variadic {
        out.push("the page is not variadic and the measurement says it is".into());
    }
    let class = |i: usize| {
        ["classes", "caller_classes"].iter().find_map(|key| {
            record[*key]
                .as_array()
                .into_iter()
                .flatten()
                .find(|c| c["position"].as_u64() == Some(i as u64))
                .and_then(|c| c["class"].as_str())
                .filter(|c| matches!(*c, "pointer" | "int"))
        })
    };
    for (i, p) in ints.iter().enumerate() {
        // A union of an integer and a pointer is either, so no use contradicts it.
        if one_integer_aggregate(&p.ty) {
            continue;
        }
        match class(i) {
            Some("pointer") if !is_pointer(&p.ty) => out.push(format!(
                "parameter {i} is `{}`, and a use showed a pointer",
                p.ty
            )),
            Some("int") if is_pointer(&p.ty) => out.push(format!(
                "parameter {i} is `{}`, and a use showed an integer",
                p.ty
            )),
            _ => {}
        }
    }
    out
}

/// What a page that agrees leaves for a person to know, each as a line (ps4-abi ABI-147): today a variadic
/// page over a callee measured not variadic, which takes the `...` as fixed arguments. Such a callee
/// is called correctly through the page's prototype on amd64, but it reads no argument past those
/// its registers hold, and a `va_list` of its own is not there.
pub fn remarks(proto: &Prototype, record: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    if proto.variadic && record["variadic"]["value"].as_bool() == Some(false) {
        let fixed = record["arity"]["floor"]["value"].as_u64();
        let named = proto
            .params
            .iter()
            .filter(|p| place(&p.ty) == Place::Integer)
            .count() as u64;
        let what = match fixed.filter(|&f| f > named) {
            Some(f) => format!(
                ", reading {} integer argument(s) past the page's {named} named",
                f - named
            ),
            None => String::new(),
        };
        out.push(format!(
            "the page is variadic and the function is not: it takes the `...` as fixed arguments{what}, \
             which amd64 passes in the same registers"
        ));
    }
    out
}
