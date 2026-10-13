// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How a function's callers use its result (ps4-abi ABI-28), as the returns step's evidence shows
//! it: in the system modules, and in each caller corpus beside the measurement, the summary
//! atlas-measure counted (`return_use`) and the call sites it counted, each with its first use of
//! the result (`callers[].result_use`). ⚠ Counted, never collapsed into a type: a read bounds the
//! width from below.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::Session;

/// One set of programs' use of the result: the system modules' or a corpus's.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// `system`, or the corpus's id (`cusa-03173`).
    pub corpus: String,
    /// atlas-measure's `return_use`: the counts, its source, method and assumptions.
    pub summary: Value,
    /// The call sites counted: each caller's id (`eboot.bin:fn_2914110:0x2914132`), the sha256 of
    /// its image, and its first use of the result.
    pub sites: Vec<(String, String, Value)>,
}

/// What shows how the result is used.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Uses {
    /// Every set of programs that shows it, the system modules first, then each corpus as the
    /// measurement reads them; empty where none counted a call site's use.
    pub groups: Vec<Group>,
    /// The sha256 of the image the function was measured from: a site in it is the function's
    /// own image's.
    pub own_image: String,
}

impl Uses {
    /// What every set of programs shows, as one fact: atlas-measure's counts of each summed, the
    /// reads widest first (the widest read is the bound from below).
    pub fn fact(&self) -> atlas_api::Fact {
        let n = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
        let sum = |k: &str| self.groups.iter().map(|g| n(&g.summary, k)).sum();
        let mut reads: BTreeMap<u64, u64> = BTreeMap::new();
        for g in &self.groups {
            for (bits, count) in g.summary["reads"].as_object().into_iter().flatten() {
                if let (Ok(bits), Some(count)) = (bits.parse::<u64>(), count.as_u64()) {
                    *reads.entry(bits).or_default() += count;
                }
            }
        }
        atlas_api::Fact::ResultUse {
            sites: sum("sites"),
            corpora: self.groups.iter().map(|g| g.corpus.clone()).collect(),
            reads: reads.into_iter().rev().collect(),
            sign_extended: sum("sign_extended"),
            zero_extended: sum("zero_extended"),
            address: sum("address"),
            overwritten: sum("overwritten"),
            returned: sum("returned"),
            call_before: sum("call_before"),
        }
    }
}

/// How function `nid`'s callers use its result, at the version shown.
pub fn of(session: &Session, nid: &str) -> Uses {
    let declared = session.selection.firmware == session.lib.declared();
    // The system modules' own record: at the declared version the image's measurement before any
    // corpus is laid over it, which takes a corpus's summary where the image has none
    // (atlas_choices::measured::corpus_overlay), counted below as that corpus's.
    let record = if declared {
        &session.lib.image["functions"][nid]
    } else {
        session.record(nid)
    };
    let mut out = Vec::new();
    if let Some(g) = group(atlas_measure::xrefs::SYSTEM, record) {
        out.push(g);
    }
    // The corpora were measured against the declared version's image only.
    if declared {
        for c in &session.lib.corpora {
            let id = c["corpus"]["id"].as_str().unwrap_or_default();
            if let Some(g) = group(id, &c["functions"][nid]) {
                out.push(g);
            }
        }
    }
    Uses {
        groups: out,
        own_image: session
            .shown_measured()
            .ok()
            .and_then(|m| m["image"]["sha256"].as_str())
            .unwrap_or_default()
            .to_string(),
    }
}

/// One set of programs' use, from its record of the function: its summary and the sites it
/// counted; `None` where it has no summary.
fn group(corpus: &str, record: &Value) -> Option<Group> {
    let sites: Vec<(String, String, Value)> = record["callers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["result_use"].is_object())
        .map(|c| {
            (
                c["id"].as_str().unwrap_or_default().to_string(),
                c["image_sha256"].as_str().unwrap_or_default().to_string(),
                c["result_use"].clone(),
            )
        })
        .collect();
    let summary = record["return_use"].clone();
    summary.is_object().then(|| Group {
        corpus: corpus.to_string(),
        summary,
        sites,
    })
}
