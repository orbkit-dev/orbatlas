// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The values a function's result takes, read from the code (ATL-86), as the returns step's
//! evidence shows them and the family panel proposes them: the constants each way out of its
//! code leaves (`returned_values`), and, in the system modules and in each caller corpus beside
//! the measurement, the constants each call site compares the result with
//! (`callers[].result_compared`) and their count (`result_compares`). Which values occur and
//! where, never what they mean.

use std::collections::BTreeMap;

use atlas_api::{Fact, NoValue, ValueSeen, Where};
use atlas_format::measured::{read, ResultCompared, ReturnedValues};
use serde_json::Value;

use crate::Session;

/// One set of programs' compares: the system modules' or a corpus's.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// `system`, or the corpus's id (`cusa-03173`).
    pub corpus: String,
    /// atlas-measure's `result_compares`: the counts, its source, method and assumptions.
    pub summary: Value,
    /// The call sites read: each caller's id (`eboot.bin:fn_a64c30:0xa64c85`), the sha256 of its
    /// image, and what it compares the result with.
    pub sites: Vec<(String, String, ResultCompared)>,
}

/// What shows the values the result takes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Values {
    /// The function's own ways out, where its code was read.
    pub returned: Option<ReturnedValues>,
    /// Why its code was not read, where it was not.
    pub not_read: Option<String>,
    /// The image the function was measured from, by name and sha256: its code's addresses are
    /// that image's, and a call site in it is the function's own image's.
    pub module: String,
    pub own_image: String,
    /// Every set of programs that read a call site after the call, the system modules first.
    pub groups: Vec<Group>,
}

/// An address as measured/ writes one, `0x<hex>`.
pub fn hex(v: &str) -> Option<u64> {
    u64::from_str_radix(v.strip_prefix("0x")?, 16).ok()
}

/// Why a way out leaves no constant, as atlas-api names it; `None` for a word it has none for.
fn no_value(why: &str) -> Option<NoValue> {
    Some(match why {
        "entry" | "no_ret" => NoValue::Entry,
        "call" => NoValue::Call,
        "load" => NoValue::Load,
        "address" => NoValue::Address,
        "computed" => NoValue::Computed,
        "other" => NoValue::Other,
        "paths" => NoValue::Paths,
        "indirect_jump" => NoValue::IndirectJump,
        "jump_out" => NoValue::JumpOut,
        _ => return None,
    })
}

impl Values {
    /// Every value as one fact, each with where it is seen: a returned constant at the
    /// instructions that set it, a compared one at the compares (`site` makes a call site's
    /// place, from its set of programs, its caller's id and the compare's address).
    pub fn fact(&self, site: &dyn Fn(&str, &str, &str, u64) -> Option<Where>) -> Fact {
        let mut returned: BTreeMap<(u64, i64), Vec<Where>> = BTreeMap::new();
        let mut unsettled: BTreeMap<NoValue, u64> = BTreeMap::new();
        for e in self.returned.iter().flat_map(|r| &r.exits) {
            match (&e.none, e.signed, e.bits) {
                (None, Some(value), Some(bits)) => {
                    let at = returned.entry((u64::from(bits), value)).or_default();
                    let place = e
                        .set_at
                        .as_deref()
                        .and_then(hex)
                        .map(|address| Where::Code {
                            module: self.module.clone(),
                            address,
                        });
                    if let Some(place) = place.filter(|p| !at.contains(p)) {
                        at.push(place);
                    }
                }
                (Some(why), _, _) => {
                    if let Some(why) = no_value(why) {
                        *unsettled.entry(why).or_default() += 1;
                    }
                }
                _ => {}
            }
        }
        let mut compared: BTreeMap<(u64, i64), Vec<Where>> = BTreeMap::new();
        let mut sites = 0;
        for g in &self.groups {
            for (id, image, read) in &g.sites {
                sites += 1;
                for c in &read.compared {
                    let at = compared.entry((u64::from(c.bits), c.signed)).or_default();
                    if let Some(place) = hex(&c.at)
                        .and_then(|address| site(&g.corpus, id, image, address))
                        .filter(|p| !at.contains(p))
                    {
                        at.push(place);
                    }
                }
            }
        }
        let seen = |m: BTreeMap<(u64, i64), Vec<Where>>| {
            m.into_iter()
                .map(|((bits, value), at)| ValueSeen { value, bits, at })
                .collect()
        };
        Fact::ResultValues {
            returned: seen(returned),
            unsettled: unsettled.into_iter().collect(),
            compared: seen(compared),
            sites,
            corpora: self.groups.iter().map(|g| g.corpus.clone()).collect(),
        }
    }
}

/// The values function `nid`'s result takes, at the version shown: its own code's at that
/// version, its callers' at the declared one (the corpora are measured against it only).
pub fn of(session: &Session, nid: &str) -> Values {
    let declared = session.selection.firmware == session.lib.declared();
    let record = if declared {
        &session.lib.image["functions"][nid]
    } else {
        session.record(nid)
    };
    let mut groups = Vec::new();
    if let Some(g) = group(atlas_measure::xrefs::SYSTEM, record) {
        groups.push(g);
    }
    if declared {
        for c in &session.lib.corpora {
            let id = c["corpus"]["id"].as_str().unwrap_or_default();
            if let Some(g) = group(id, &c["functions"][nid]) {
                groups.push(g);
            }
        }
    }
    let image = session.shown_measured().ok().map(|m| &m["image"]);
    let text = |k: &str| {
        image
            .and_then(|i| i[k].as_str())
            .unwrap_or_default()
            .to_string()
    };
    Values {
        returned: read(&record["returned_values"]),
        not_read: record["not_established"]["returned_values"]
            .as_str()
            .map(str::to_string),
        module: text("name"),
        own_image: text("sha256"),
        groups,
    }
}

/// One set of programs' compares, from its record of the function: its summary and the sites it
/// read; `None` where it has no summary.
fn group(corpus: &str, record: &Value) -> Option<Group> {
    let summary = record["result_compares"].clone();
    if !summary.is_object() {
        return None;
    }
    let sites = record["callers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some((
                c["id"].as_str()?.to_string(),
                c["image_sha256"].as_str().unwrap_or_default().to_string(),
                read::<ResultCompared>(&c["result_compared"])?,
            ))
        })
        .collect();
    Some(Group {
        corpus: corpus.to_string(),
        summary,
        sites,
    })
}
