// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A site's readings as the cache writes them: the register writers, the details and the result's use.

use super::*;

/// A register's last writer, as `measured/` and the cache write it.
pub fn writer_to_json(w: &RegWriter) -> serde_json::Value {
    match *w {
        RegWriter::Instruction {
            at,
            bits,
            source_bits,
        } => {
            serde_json::json!({"by": "instruction", "at": format!("{at:#x}"), "bits": bits, "source_bits": source_bits})
        }
        RegWriter::Callee { call_at } => {
            serde_json::json!({"by": "callee", "call_at": format!("{call_at:#x}")})
        }
        RegWriter::Emulated => serde_json::json!({"by": "emulated_call"}),
    }
}

pub(super) fn hex_u64(v: &serde_json::Value) -> Option<u64> {
    v.as_str().and_then(atlas_format::conventions::address)
}

pub(super) fn writer_from_json(v: &serde_json::Value) -> Option<RegWriter> {
    Some(match v["by"].as_str()? {
        "instruction" => RegWriter::Instruction {
            at: hex_u64(&v["at"])?,
            bits: u8::try_from(v["bits"].as_u64()?).ok()?,
            source_bits: match &v["source_bits"] {
                serde_json::Value::Null => None,
                b => Some(u8::try_from(b.as_u64()?).ok()?),
            },
        },
        "callee" => RegWriter::Callee {
            call_at: hex_u64(&v["call_at"])?,
        },
        "emulated_call" => RegWriter::Emulated,
        _ => return None,
    })
}

pub(super) fn detail_to_json(d: &Detail) -> serde_json::Value {
    serde_json::json!({
        "result": d.result.as_ref().map(result_to_json),
        "address": d.address,
        "zero": d.zero,
        "writers": d.writers.iter().map(|w| w.as_ref().map(writer_to_json)).collect::<Vec<_>>(),
        "buffers": d.buffers.iter().map(|b| serde_json::json!({
            "position": b.position,
            "region": match b.region { Region::Stack => "stack", Region::Module => "module" },
            "incomplete": b.incomplete,
            "writes": b.writes.iter().map(|w| serde_json::json!([w.offset, hex_bytes(&w.bytes), w.at, w.in_callee, w.import])).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

pub(super) fn detail_from_json(v: &serde_json::Value) -> Option<Detail> {
    let list = v["writers"].as_array()?;
    if list.len() != 6 {
        return None;
    }
    let mut writers = [None; 6];
    for (slot, w) in writers.iter_mut().zip(list) {
        *slot = match w {
            serde_json::Value::Null => None,
            w => Some(writer_from_json(w)?),
        };
    }
    let mut buffers = Vec::new();
    for b in v["buffers"].as_array()? {
        let mut writes = Vec::new();
        for w in b["writes"].as_array()? {
            let text = w[1].as_str()?;
            let bytes = (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
                .collect::<Option<Vec<u8>>>()?;
            writes.push(BufferWrite {
                offset: w[0].as_u64()?,
                bytes,
                at: w[2].as_u64()?,
                in_callee: w[3].as_bool()?,
                import: w[4].as_bool()?,
            });
        }
        buffers.push(CallBuffer {
            position: u8::try_from(b["position"].as_u64()?).ok()?,
            region: match b["region"].as_str()? {
                "stack" => Region::Stack,
                "module" => Region::Module,
                _ => return None,
            },
            incomplete: b["incomplete"].as_bool()?,
            writes,
        });
    }
    let result = match &v["result"] {
        serde_json::Value::Null => None,
        r => Some(result_from_json(r)?),
    };
    let flags = |key: &str| -> Option<[bool; 6]> {
        let list = v[key].as_array()?;
        let mut out = [false; 6];
        for (slot, b) in out.iter_mut().zip(list) {
            *slot = b.as_bool()?;
        }
        (list.len() == 6).then_some(out)
    };
    Some(Detail {
        writers,
        buffers,
        result,
        address: flags("address")?,
        zero: flags("zero")?,
    })
}

/// A call's value's first use, as `measured/` and the cache write it (ps4-abi ABI-28).
pub fn result_to_json(u: &ResultUse) -> serde_json::Value {
    match *u {
        ResultUse::Read {
            at,
            bits,
            extend,
            address,
        } => serde_json::json!({
            "by": "read", "at": format!("{at:#x}"), "bits": bits,
            "extend": extend.map(|e| match e { Extend::Sign => "sign", Extend::Zero => "zero" }),
            "address": address,
        }),
        ResultUse::Overwritten { at } => {
            serde_json::json!({"by": "overwritten", "at": format!("{at:#x}")})
        }
        ResultUse::Returned { at } => {
            serde_json::json!({"by": "returned", "at": format!("{at:#x}")})
        }
        ResultUse::CallBefore { call_at } => {
            serde_json::json!({"by": "call_before", "call_at": format!("{call_at:#x}")})
        }
    }
}

pub(super) fn result_from_json(v: &serde_json::Value) -> Option<ResultUse> {
    Some(match v["by"].as_str()? {
        "read" => ResultUse::Read {
            at: hex_u64(&v["at"])?,
            bits: u8::try_from(v["bits"].as_u64()?).ok()?,
            extend: match v["extend"].as_str() {
                None => None,
                Some("sign") => Some(Extend::Sign),
                Some("zero") => Some(Extend::Zero),
                Some(_) => return None,
            },
            address: v["address"].as_bool()?,
        },
        "overwritten" => ResultUse::Overwritten {
            at: hex_u64(&v["at"])?,
        },
        "returned" => ResultUse::Returned {
            at: hex_u64(&v["at"])?,
        },
        "call_before" => ResultUse::CallBefore {
            call_at: hex_u64(&v["call_at"])?,
        },
        _ => return None,
    })
}

/// What a caller compares a call's result with (ATL-86), as `measured/` and the cache write it:
/// each compare (its instruction, the register and width it names, the constant, signed, and
/// what was taken off the result before it, and the jump reading its flags), where the reading
/// stopped on each path, and whether every path was read.
pub fn compared_to_json(a: &AfterCall) -> serde_json::Value {
    use atlas_probe::values::form::{gpr_name, mnemonic};
    let hex = |v: u64| format!("{v:#x}");
    serde_json::json!({
        "compared": a.compared.iter().map(|c| serde_json::json!({
            "at": hex(c.at),
            "register": gpr_name(c.reg.gpr),
            "bits": c.reg.bits,
            "value": hex(c.value),
            "signed": c.signed,
            "offset": hex(c.offset),
            "jump": c.jcc.map(|j| serde_json::json!({
                "at": hex(j.at), "condition": mnemonic(j.cond), "target": hex(j.target),
            })),
        })).collect::<Vec<_>>(),
        "ends": a.ends.iter().map(|e| match *e {
            End::Overwritten { at } => serde_json::json!({"end": "overwritten", "at": hex(at)}),
            End::Call { at } => serde_json::json!({"end": "call", "at": hex(at)}),
            End::Switch { at } => serde_json::json!({"end": "switch", "at": hex(at)}),
            End::Returned { at } => serde_json::json!({"end": "returned", "at": hex(at)}),
            End::PathEnds => serde_json::json!({"end": "path_ends"}),
        }).collect::<Vec<_>>(),
        "complete": a.complete,
    })
}

pub(super) fn compared_from_json(v: &serde_json::Value) -> Option<AfterCall> {
    use atlas_probe::values::compared::{Branch, Compared};
    use atlas_probe::values::form::{cond_of, gpr_of};
    use atlas_probe::values::Reg;
    let compared = v["compared"]
        .as_array()?
        .iter()
        .map(|c| {
            Some(Compared {
                at: hex_u64(&c["at"])?,
                reg: Reg {
                    gpr: gpr_of(c["register"].as_str()?)?,
                    bits: u8::try_from(c["bits"].as_u64()?).ok()?,
                },
                value: hex_u64(&c["value"])?,
                signed: c["signed"].as_i64()?,
                offset: hex_u64(&c["offset"])?,
                jcc: match &c["jump"] {
                    serde_json::Value::Null => None,
                    j => Some(Branch {
                        at: hex_u64(&j["at"])?,
                        cond: cond_of(j["condition"].as_str()?)?,
                        target: hex_u64(&j["target"])?,
                    }),
                },
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let ends = v["ends"]
        .as_array()?
        .iter()
        .map(|e| {
            let at = || hex_u64(&e["at"]);
            Some(match e["end"].as_str()? {
                "overwritten" => End::Overwritten { at: at()? },
                "call" => End::Call { at: at()? },
                "switch" => End::Switch { at: at()? },
                "returned" => End::Returned { at: at()? },
                "path_ends" => End::PathEnds,
                _ => return None,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(AfterCall {
        compared,
        ends,
        complete: v["complete"].as_bool()?,
    })
}
