// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The values a result takes, read from the code (ATL-86): the constants each way out of a
//! function leaves in `rax` (`returned_values`), and the constants each caller compares the
//! result with (`callers[].result_compared`, counted in `result_compares`). Which values occur
//! and where, never what they mean.

use super::*;

use atlas_probe::values::compared::End;
use atlas_probe::values::returned::NoConstant;
use atlas_probe::values::walk::{self, Exit, MAX_FUNCTIONS, MAX_LENGTH, MAX_PATHS};

pub(super) const TASK_VALUES: &str = "ATL-86";

/// The method of `returned_values`. A test holds it to the walk's bounds.
pub(super) fn m_returned() -> String {
    format!(
        "read from the instruction stream, not from a run: the function's code over its extent (its \
         st_size, else the .eh_frame entry starting there) and the code of every function a direct \
         jump out of it lands at the start of (a tail jump, as sdk_gates reads one), at most \
         {MAX_FUNCTIONS} functions; from each ret reachable from the entry, every path walked \
         back, splitting where several instructions lead to one, until rax is settled (the last \
         instruction that wrote it: a constant moved, xor'ed or computed from constants, or a \
         call, a load, an address, an instruction not followed) or the path reaches the entry. No \
         instruction twice on one path, at most {MAX_PATHS} paths per ret and {MAX_LENGTH} \
         instructions per path (\"paths\" where a bound cut the walk). An indirect jump, and a \
         direct jump to where no function starts, are ways out whose value is not read"
    )
}

const A_RETURNED: &str = "each path is one the code can take: which of them a caller's arguments \
    select is not read, so a constant here may be one no call returns. A value a callee left, or one \
    read from memory, is no constant here, whatever it is. A call leaves the caller-saved registers \
    as its callee chose (System V) and keeps the others. These are the values that occur and where, \
    not what they mean";

/// The method of `result_compares`. A test holds it to the walk's bounds.
pub(super) fn m_compared() -> String {
    format!(
        "read from the caller's code after the call, not from the run: from the instruction after \
         each call site a run reached, every path through the caller's function (its .eh_frame \
         extent), both ways at each conditional jump, the result held in rax and in every \
         register it is moved into (a write of 8 or 16 bits holds it in the bits written only), \
         until it is overwritten, a call or a ret takes it, a switch reads it (an \
         indirect jump, or memory indexed by it), or the path leaves the function or comes back \
         onto itself. A compare is a cmp of a holder with an immediate, a test of one \
         with itself, or an add, sub, inc or dec of one whose flags a conditional jump reads, each \
         with that jump; what such arithmetic takes off wraps at its own width, and a compare no \
         result can make equal is left out. No instruction twice on a path, at most {MAX_PATHS} paths and \
         {MAX_LENGTH} instructions per path (complete false where a bound cut the walk)"
    )
}

const A_COMPARED: &str = "each path is one the code can take. A compare says the result was \
    tested against the constant where the jump reads it, not what the constant means; an ordering \
    jump (jl, ja) tests a range the constant bounds. A table a switch reads is not followed, so \
    the values its cases take are not here";

fn hex(v: u64) -> String {
    format!("{v:#x}")
}

/// One way out, as `returned_values.exits` writes it.
fn exit_json(way: &walk::Way) -> Value {
    let mut out = json!({"at": hex(way.at), "in": hex(way.function)});
    let none = |out: &mut Value, why: &str, at: Option<u64>| {
        out["none"] = json!(why);
        if let Some(at) = at {
            out["set_at"] = json!(hex(at));
        }
    };
    match way.exit {
        Exit::Constant {
            at,
            bits,
            value,
            signed,
        } => {
            out["value"] = json!(hex(value));
            out["signed"] = json!(signed);
            out["bits"] = json!(bits);
            out["set_at"] = json!(hex(at));
        }
        Exit::NoConstant(why) => match why {
            NoConstant::NoRet => none(&mut out, "no_ret", None),
            NoConstant::Entry => none(&mut out, "entry", None),
            NoConstant::Call { at } => none(&mut out, "call", Some(at)),
            NoConstant::Load { at } => none(&mut out, "load", Some(at)),
            NoConstant::Address { at } => none(&mut out, "address", Some(at)),
            NoConstant::Computed { at } => none(&mut out, "computed", Some(at)),
            NoConstant::Other { at } => none(&mut out, "other", Some(at)),
        },
        Exit::Paths => none(&mut out, "paths", None),
        Exit::IndirectJump => none(&mut out, "indirect_jump", None),
        Exit::JumpOut { to } => {
            none(&mut out, "jump_out", None);
            out["to"] = json!(hex(to));
        }
    }
    out
}

/// `returned_values` of the export: every way out of its code and what each leaves in `rax`, or
/// in `not_established` why its code was not read.
pub(super) fn returned_values(
    record: &mut Value,
    module: &Module,
    export: &sce::Export,
    reader: &SdkReader,
) {
    let read = reader
        .extent(export.address)
        .and_then(|size| walk::returns(module, export.address, size, &|at| reader.extent(at)));
    match read {
        Some(ways) => {
            record["returned_values"] = json!({
                "exits": ways.iter().map(exit_json).collect::<Vec<_>>(),
                "method": m_returned(),
                "assumes": A_RETURNED,
                "task": TASK_VALUES,
            });
        }
        None => {
            record["not_established"]["returned_values"] = json!(
                "the function's code was not read: it has no extent (no st_size and no .eh_frame \
                 entry starting at its address), or it does not decode over its extent, so no way \
                 out of it is known"
            );
        }
    }
}

/// `result_compares`: over the call sites a run reached, how many were read after the call, and
/// each constant the result is compared with, by how many sites. `None` where no site was read.
pub(super) fn result_compares(
    sites: &[&crate::ceilings::Site],
    corpus: &crate::ceilings::Corpus,
) -> Option<Value> {
    let read: Vec<&walk::AfterCall> = sites.iter().filter_map(|s| s.compared.as_ref()).collect();
    if read.is_empty() {
        return None;
    }
    let mut values: BTreeMap<(u8, u64), (i64, usize)> = BTreeMap::new();
    let mut compared = 0;
    for a in &read {
        let here: BTreeSet<(u8, u64, i64)> = a
            .compared
            .iter()
            .map(|c| (c.reg.bits, c.value, c.signed))
            .collect();
        compared += usize::from(!here.is_empty());
        for (bits, value, signed) in here {
            values.entry((bits, value)).or_insert((signed, 0)).1 += 1;
        }
    }
    let switch = read
        .iter()
        .filter(|a| a.ends.iter().any(|e| matches!(e, End::Switch { .. })))
        .count();
    Some(json!({
        "sites": read.len(),
        "unread": sites.len() - read.len(),
        "compared": compared,
        "values": values.iter().map(|((bits, value), (signed, n))| json!({
            "value": hex(*value), "signed": signed, "bits": bits, "sites": n,
        })).collect::<Vec<_>>(),
        "switch": switch,
        "incomplete": read.iter().filter(|a| !a.complete).count(),
        "source": format!("{} call site(s) of {}", read.len(), corpus.name),
        "method": m_compared(),
        "assumes": A_COMPARED,
        "task": TASK_VALUES,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The methods state the bounds the walk applies.
    #[test]
    fn the_methods_state_the_bounds() {
        for m in [m_returned(), m_compared()] {
            assert!(m.contains(&format!("at most {MAX_PATHS} paths")), "{m}");
            assert!(
                m.contains(&format!("{MAX_LENGTH} instructions per path")),
                "{m}"
            );
        }
        assert!(m_returned().contains(&format!("at most {MAX_FUNCTIONS} functions")));
    }
}
