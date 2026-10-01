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
