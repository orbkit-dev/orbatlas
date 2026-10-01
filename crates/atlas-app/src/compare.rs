// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The version selected beside a second one (ps4-abi decision-29 §7, ABI-120): another firmware of the
//! platform, or another SDK arm of the selected function's gates. What differs per function and per
//! layout is atlas-format's `compare`, the two listings or readings of C aligned atlas-decomp's;
//! this holds which two versions, and lays them side by side. Nothing of either is written anywhere.

use std::collections::BTreeMap;

use atlas_choices::scopes::Arm;
use atlas_generate::versions::{self, Selection};
use serde::Serialize;
use serde_json::Value;

use crate::code::Code;
use crate::versions::{arm_words, effective_arm, Choice};
use crate::Session;

/// Two versions compared, and what differs between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compare {
    /// The version selected when the compare started, and the second one.
    pub a: Selection,
    pub b: Selection,
    /// Per NID, and per layout key, every way the two differ; entries alike are left out.
    pub functions: BTreeMap<String, Vec<String>>,
    pub layouts: BTreeMap<String, Vec<String>>,
    /// The function list shows only the functions that differ.
    pub only_differing: bool,
}

impl Compare {
    /// Two arms of one image: the code is one.
    pub fn is_arms(&self) -> bool {
        self.a.firmware == self.b.firmware
    }

    /// `= a ⇄ b: N function(s) and M layout(s) differ`.
    pub fn summary(&self) -> String {
        format!(
            "= {} ⇄ {}: {} function(s) and {} layout(s) differ",
            self.a.tag(),
            self.b.tag(),
            self.functions.len(),
            self.layouts.len()
        )
    }

    /// Whether the function list shows function `nid`.
    pub fn admits(&self, nid: &str) -> bool {
        !self.only_differing || self.functions.contains_key(nid)
    }
}

/// One row of the side-by-side view: each side's line, and whether it differs (for two arms, the
/// one listing's line, and whether it is the gate's compare or branch).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub a: Option<String>,
    pub b: Option<String>,
    pub differs: bool,
}

/// The facts of an arm that are compared: those the gate's `differs` can name.
const ARM_FACTS: [&str; 4] = ["floor", "syscalls", "stub_calls", "end"];

/// The versions the selection can be compared with — the platform's other firmwares, then function
/// `nid`'s other arms — or why there is none.
pub fn choices(session: &Session, nid: Option<&str>) -> Result<Vec<Choice>, String> {
    let now = session.selection().clone();
    let mut options: Vec<Choice> = session
        .firmwares()
        .into_iter()
        .rev()
        .filter(|f| *f != now.firmware)
        .map(|f| Choice {
            text: format!("firmware {f}"),
            firmware: Some(f),
            arm: None,
        })
        .collect();
    if let Some(nid) = nid {
        let here = effective_arm(session, nid);
        for arm in session.gate_arms(nid) {
            if Some(arm) != here {
                options.push(Choice {
                    text: format!("sdk {}", arm_words(arm)),
                    firmware: None,
                    arm: Some(arm),
                });
            }
        }
    }
    if options.is_empty() {
        return Err(format!(
            "nothing to compare {} with: one firmware measured, and the selected function has no \
             SDK gate",
            now.tag()
        ));
    }
    Ok(options)
}

/// The version `choice` names beside the selection: its firmware, or its arm.
pub fn second(session: &Session, choice: &Choice) -> Selection {
    let now = session.selection().clone();
    match (choice.arm, &choice.firmware) {
        (Some(a), _) => Selection {
            arm: Some(a),
            ..now
        },
        (None, Some(f)) => Selection {
            firmware: f.clone(),
            ..now
        },
        (None, None) => now,
    }
}

/// The selection compared with `b`, for function `nid` where two arms are compared.
pub fn start(session: &Session, b: Selection, nid: Option<&str>) -> Result<Compare, String> {
    let a = session.selection().clone();
    let (mut functions, mut layouts) = (BTreeMap::new(), BTreeMap::new());
    if a.firmware != b.firmware {
        let (Some(da), Some(db)) = (
            session.measured_at(&a.firmware),
            session.measured_at(&b.firmware),
        ) else {
            return Err(format!(
                "{} is not measured at both {} and {}",
                session.library(),
                a.tag(),
                b.tag()
            ));
        };
        let (ta, tb) = (a.tag(), b.tag());
        functions = atlas_format::compare::functions(da, db, &ta, &tb);
        layouts = atlas_format::compare::layouts(da, db, &ta, &tb);
    } else if let Some(nid) = nid {
        let record = session.record(nid);
        let arm_a = effective_arm(session, nid);
        let (fa, fb) = (
            arm_a.and_then(|x| versions::arm_record(record, x)),
            b.arm.and_then(|x| versions::arm_record(record, x)),
        );
        let tag = |arm: Option<Arm>| Selection { arm, ..a.clone() }.tag();
        let what: Vec<String> = ARM_FACTS
            .iter()
            .filter_map(|k| {
                let (x, y) = (fa?.get(*k)?, fb?.get(*k)?);
                // Only a fact both arms measured can differ.
                atlas_measure::gates::measured_differ(x, y)
                    .then(|| format!("{k}: {x} at {}, {y} at {}", tag(arm_a), tag(b.arm)))
            })
            .collect();
        if !what.is_empty() {
            functions.insert(nid.to_string(), what);
        }
    }
    let a = Selection {
        arm: if a.firmware == b.firmware {
            nid.and_then(|n| effective_arm(session, n))
        } else {
            a.arm
        },
        ..a
    };
    Ok(Compare {
        a,
        b,
        functions,
        layouts,
        only_differing: false,
    })
}

/// The two measurements compared.
fn docs<'s>(session: &'s Session, c: &Compare) -> Result<(&'s Value, &'s Value), String> {
    let at = |s: &Selection| {
        session
            .measured_at(&s.firmware)
            .ok_or_else(|| format!("{} is not measured at {}", session.library(), s.tag()))
    };
    Ok((at(&c.a)?, at(&c.b)?))
}

/// Function `nid`'s two listings side by side, aligned after addresses are taken out, each row
/// marked where it differs; for two arms the one listing, its gate's compare and branch marked.
pub fn rows(session: &Session, code: &Code, c: &Compare, nid: &str) -> Result<Vec<Row>, String> {
    let (da, db) = docs(session, c)?;
    let absent = |s: &Selection| format!("not exported at {}", s.tag());
    if da["functions"].get(nid).is_none() {
        return Err(absent(&c.a));
    }
    let la = code.lines_of(session, da, nid)?;
    if c.is_arms() {
        let marked = atlas_decomp::compare::gate_lines(&la, &da["functions"][nid]);
        return Ok(la
            .iter()
            .enumerate()
            .map(|(i, l)| Row {
                a: Some(l.text()),
                b: None,
                differs: marked.contains(&i),
            })
            .collect());
    }
    if db["functions"].get(nid).is_none() {
        return Err(absent(&c.b));
    }
    let lb = code.lines_of(session, db, nid)?;
    let aligned = atlas_decomp::compare::listings(
        &la,
        atlas_decomp::compare::range(&la),
        &lb,
        atlas_decomp::compare::range(&lb),
    );
    Ok(aligned
        .into_iter()
        .map(|(i, j, differs)| Row {
            a: i.map(|i| la[i].text()),
            b: j.map(|j| lb[j].text()),
            differs,
        })
        .collect())
}

/// Each side's function address, where it is exported.
fn addresses(session: &Session, c: &Compare, nid: &str) -> Result<(u64, Option<u64>), String> {
    let (da, db) = docs(session, c)?;
    let hex = |v: &Value| {
        v.as_str()
            .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
    };
    let a = hex(&da["functions"][nid]["address"]).ok_or("no address on the first side")?;
    Ok((a, hex(&db["functions"][nid]["address"])))
}

/// Read both sides' C of function `nid` where it was not read yet. A failure is kept with the C and
/// said by [`c_rows`].
pub fn prepare_c(session: &Session, code: &Code, c: &Compare, nid: &str) {
    let (Ok((da, db)), Ok((a, b))) = (docs(session, c), addresses(session, c, nid)) else {
        return;
    };
    let _ = code.decompile_of(session, da, a);
    if let Some(b) = b {
        let _ = code.decompile_of(session, db, b);
    }
}

/// Function `nid`'s two readings of C side by side, the lines that differ marked; for two arms the
/// one C, its lines holding a gate's constant marked. Or why a side has none.
pub fn c_rows(session: &Session, code: &Code, c: &Compare, nid: &str) -> Result<Vec<Row>, String> {
    let (da, db) = docs(session, c)?;
    let (a, b) = addresses(session, c, nid)?;
    let side = |doc: &Value, at: u64, s: &Selection| -> Result<Vec<String>, String> {
        match code.decompiled_of(session, doc, at) {
            Some(Ok(p)) => Ok(p.lines.iter().map(|l| l.text()).collect()),
            Some(Err(e)) => Err(format!("no C at {}: {e}", s.tag())),
            None => Err(format!("the C at {} is not read yet", s.tag())),
        }
    };
    let ca = side(da, a, &c.a)?;
    if c.is_arms() {
        let record = &da["functions"][nid];
        let constants: Vec<String> = record["sdk_gates"]["gates"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|g| {
                ["constant", "threshold"]
                    .iter()
                    .filter_map(|k| g[*k].as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .map(|h| {
                let v = u64::from_str_radix(h.trim_start_matches("0x"), 16).unwrap_or(0);
                format!("{v:#x}")
            })
            .collect();
        return Ok(ca
            .into_iter()
            .map(|t| Row {
                differs: constants.iter().any(|k| t.contains(k.as_str())),
                a: Some(t),
                b: None,
            })
            .collect());
    }
    let b = b.ok_or_else(|| format!("not exported at {}", c.b.tag()))?;
    let cb = side(db, b, &c.b)?;
    let na: Vec<String> = ca
        .iter()
        .map(|t| atlas_decomp::compare::normalized_c(t))
        .collect();
    let nb: Vec<String> = cb
        .iter()
        .map(|t| atlas_decomp::compare::normalized_c(t))
        .collect();
    Ok(atlas_decomp::compare::align(&na, &nb)
        .into_iter()
        .map(|(i, j)| Row {
            a: i.map(|i| ca[i].clone()),
            b: j.map(|j| cb[j].clone()),
            differs: i.is_none() || j.is_none(),
        })
        .collect())
}

/// What the compare says of function `nid`: how many differ, then each way it differs, else that it
/// is alike; for two arms, each arm's facts; then each layout reached through its parameters.
pub fn lines(session: &Session, c: &Compare, nid: Option<&str>) -> Vec<String> {
    let mut out = vec![format!(
        "= {} ⇄ {} · {} function(s), {} layout(s) differ",
        c.a.tag(),
        c.b.tag(),
        c.functions.len(),
        c.layouts.len(),
    )];
    let Some(nid) = nid else {
        return out;
    };
    if c.is_arms() {
        let record = session.record(nid);
        for arm in [c.a.arm, c.b.arm].into_iter().flatten() {
            if let Some(f) = versions::arm_record(record, arm) {
                out.push(format!(
                    "{} planted {} · floor {} · syscalls {} · stub calls {} · ended {}",
                    Selection {
                        arm: Some(arm),
                        ..c.a.clone()
                    }
                    .tag(),
                    f["planted"],
                    f["floor"],
                    f["syscalls"],
                    f["stub_calls"],
                    f["end"]
                ));
            }
        }
    }
    match c.functions.get(nid) {
        Some(what) => out.extend(what.iter().map(|w| format!("≠ {w}"))),
        None => out.push("alike: no measured fact differs".into()),
    }
    // A layout reached through one of its parameters.
    for (key, what) in c
        .layouts
        .iter()
        .filter(|(k, _)| k.contains(&format!(":{nid}:")))
    {
        out.extend(what.iter().map(|w| format!("≠ {key}: {w}")));
    }
    out
}
