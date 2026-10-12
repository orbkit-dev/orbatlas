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

use atlas_format::schema::ARM_FACTS;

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
                let present = atlas_format::measured::fact;
                atlas_format::conventions::measured_differ(present(x), present(y))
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

// ---- ATL-55.11, board `Firmware`: another firmware beside the project's, for reading only.

/// The project's firmware (the declared one, whose names these are) beside `other`, or why they
/// cannot be compared: `other` is the project's own, or the library is not measured at it.
fn sides<'s>(session: &'s Session, other: &str) -> Result<(String, &'s Value, &'s Value), String> {
    let here = session.declared();
    if other == here {
        return Err(format!(
            "{other} is the project's firmware: another one is compared with it"
        ));
    }
    let measured = session.firmwares();
    let (Some(a), Some(b)) = (session.measured_at(&here), session.measured_at(other)) else {
        return Err(format!(
            "{} is measured at {} only, not at {other}",
            session.library(),
            measured.join(", ")
        ));
    };
    Ok((here, a, b))
}

/// Every fact both sides measured and measured otherwise, by atlas-format's one rule
/// (`facts::facts`, a fact one side did not measure never differs).
pub(crate) fn facts_differ(a: &Value, b: &Value) -> Vec<atlas_api::FactDiffers> {
    let (fa, fb) = (atlas_format::facts::facts(a), atlas_format::facts::facts(b));
    fa.iter()
        .filter_map(|(k, x)| {
            fb.get(k)
                .filter(|y| *y != x)
                .map(|y| atlas_api::FactDiffers {
                    fact: k.clone(),
                    here: Some(x.clone()),
                    there: Some(y.clone()),
                })
        })
        .collect()
}

/// `library`'s functions at the project's firmware beside `other` (atlas-api's
/// `firmware_comparison`): the function list's order, then those only at `other`, NID order.
pub fn firmware_comparison(
    wb: &crate::workbench::Workbench,
    other: &str,
) -> Result<atlas_api::FirmwareComparison, String> {
    use atlas_api::{Compared, ComparedFunction, FunctionId};
    let session = &wb.session;
    let library = session.library().to_string();
    let (here, a, b) = sides(session, other)?;
    let marks = wb.marks();
    let id = |nid: &str| FunctionId {
        library: library.clone(),
        function: nid.to_string(),
    };
    let mut functions: Vec<ComparedFunction> = marks
        .rows
        .iter()
        .filter(|r| !a["functions"][&r.nid].is_null())
        .map(|r| {
            let (ra, rb) = (&a["functions"][&r.nid], &b["functions"][&r.nid]);
            let (compared, facts) = if rb.is_null() {
                (Compared::Absent, Vec::new())
            } else {
                let facts = facts_differ(ra, rb);
                let c = if facts.is_empty() {
                    Compared::Same
                } else {
                    Compared::Differs
                };
                (c, facts)
            };
            ComparedFunction {
                function: id(&r.nid),
                name: r.shown().to_string(),
                named: r.name.is_some(),
                compared,
                facts,
            }
        })
        .collect();
    let only = b["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(nid, _)| a["functions"][nid.as_str()].is_null());
    for (nid, _) in only {
        functions.push(ComparedFunction {
            function: id(nid),
            name: session
                .known_name(nid)
                .map_or_else(|| nid.clone(), |k| k.name.clone()),
            named: false,
            compared: Compared::Only,
            facts: Vec::new(),
        });
    }
    Ok(atlas_api::FirmwareComparison {
        library,
        firmware: here,
        other: other.to_string(),
        functions,
    })
}

/// Function `nid`'s C at the project's firmware beside its C at `other`, aligned line by line
/// ([`code_rows`], as two platforms' are), each side decompiled once and kept with the code.
pub fn code_comparison(
    wb: &crate::workbench::Workbench,
    nid: &str,
    other: &str,
) -> Result<atlas_api::CodeComparison, String> {
    let session = &wb.session;
    let (here, a, b) = sides(session, other)?;
    for (doc, fw) in [(a, &here), (b, &other.to_string())] {
        if doc["functions"].get(nid).is_none() {
            return Err(format!("{nid} is not exported at {fw}"));
        }
    }
    let code = wb
        .code
        .as_ref()
        .ok_or_else(|| format!("no image of {} was found: no C", session.library()))?;
    let tag = |firmware: &str| {
        Selection {
            firmware: firmware.to_string(),
            arm: None,
            ..session.selection().clone()
        }
        .tag()
    };
    let rows = code_rows(session, code, (a, &tag(&here)), (b, &tag(other)), nid)?;
    Ok(atlas_api::CodeComparison {
        function: atlas_api::FunctionId {
            library: session.library().to_string(),
            function: nid.to_string(),
        },
        firmware: here,
        other: other.to_string(),
        lines: rows
            .into_iter()
            .map(|r| atlas_api::ComparedLine {
                here: r.a,
                there: r.b,
                differs: r.differs,
            })
            .collect(),
    })
}

// ---- ATL-66.8 (decision-20): a library on the session's platform beside another platform's.

/// The layouts `doc` measures reached through function `nid`'s arguments, by where
/// (`arg0`): its structures keyed `<library>:<nid>:<where>`.
pub(crate) fn layouts_of<'d>(doc: &'d Value, nid: &str) -> BTreeMap<String, &'d Value> {
    let library = doc["library"].as_str().unwrap_or("");
    let prefix = format!("{library}:{nid}:");
    doc["structures"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.strip_prefix(&prefix)?.to_string(), v)))
        .collect()
}

/// Every layout of `doc` by the function it is reached through and where: one pass over its
/// structures, for a list of every function.
fn layouts_by_function(doc: &Value) -> BTreeMap<&str, BTreeMap<String, &Value>> {
    let library = doc["library"].as_str().unwrap_or("");
    let mut out: BTreeMap<&str, BTreeMap<String, &Value>> = BTreeMap::new();
    for (k, v) in doc["structures"].as_object().into_iter().flatten() {
        let Some(rest) = k.strip_prefix(library).and_then(|r| r.strip_prefix(':')) else {
            continue;
        };
        if let Some((nid, at)) = rest.split_once(':') {
            out.entry(nid).or_default().insert(at.to_string(), v);
        }
    }
    out
}

/// One function's measured facts on both sides, by atlas-format's one rule (`facts::facts`,
/// `facts::layout`, a fact one side did not measure never differs): its record's, then each
/// layout's reached through it (`arg0 access_extent`). A side with no record has no facts.
pub(crate) fn facts_on_both(
    here: (&Value, &BTreeMap<String, &Value>),
    there: (&Value, &BTreeMap<String, &Value>),
) -> Vec<atlas_api::FactOnBoth> {
    let side = |(record, layouts): (&Value, &BTreeMap<String, &Value>)| {
        let mut out = BTreeMap::new();
        if record.is_null() {
            return out;
        }
        out.extend(atlas_format::facts::facts(record));
        for (at, layout) in layouts {
            for (k, v) in atlas_format::facts::layout(*layout) {
                out.insert(format!("{at} {k}"), v);
            }
        }
        out
    };
    let (mut a, mut b) = (side(here), side(there));
    let keys: std::collections::BTreeSet<String> = a.keys().chain(b.keys()).cloned().collect();
    keys.into_iter()
        .map(|fact| {
            let (x, y) = (a.remove(&fact), b.remove(&fact));
            let differs = matches!((&x, &y), (Some(x), Some(y)) if x != y);
            atlas_api::FactOnBoth {
                fact,
                here: x,
                there: y,
                differs,
            }
        })
        .collect()
}

/// The facts of [`facts_on_both`] that differ, as a side on another platform says them.
pub(crate) fn differing(facts: Vec<atlas_api::FactOnBoth>) -> Vec<atlas_api::FactDiffers> {
    facts
        .into_iter()
        .filter(|f| f.differs)
        .map(|f| atlas_api::FactDiffers {
            fact: f.fact,
            here: f.here,
            there: f.there,
        })
        .collect()
}

/// The other platform of a comparison: its id, its firmware, its measurement of the library and
/// its names file, as atlas-app's `Held` reads them.
pub(crate) struct OtherPlatform<'o> {
    pub platform: &'o str,
    pub firmware: Option<&'o str>,
    pub measured: &'o Value,
    pub names: Option<&'o serde_json::Map<String, Value>>,
}

/// Per NID either measurement exports, how it compares on the two and its facts on both: what a
/// platform comparison reads of the measurements, made once while neither changes.
pub(crate) type PlatformFacts = BTreeMap<String, (atlas_api::Compared, Vec<atlas_api::FactOnBoth>)>;

/// Every function of `a` (the session's platform) and of `b` (the other) compared by
/// [`facts_on_both`]: `Absent` from `b`, `Only` in `b`, else `Differs` where a fact differs.
pub(crate) fn platform_facts(a: &Value, b: &Value) -> PlatformFacts {
    use atlas_api::Compared;
    let (la, lb) = (layouts_by_function(a), layouts_by_function(b));
    let none = BTreeMap::new();
    let mut out = PlatformFacts::new();
    let nids = [a, b].into_iter().flat_map(|d| {
        d["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, _)| k)
    });
    for nid in nids {
        if out.contains_key(nid) {
            continue;
        }
        let (ra, rb) = (&a["functions"][nid], &b["functions"][nid]);
        let facts = facts_on_both(
            (ra, la.get(nid.as_str()).unwrap_or(&none)),
            (rb, lb.get(nid.as_str()).unwrap_or(&none)),
        );
        let compared = if rb.is_null() {
            Compared::Absent
        } else if ra.is_null() {
            Compared::Only
        } else if facts.iter().any(|f| f.differs) {
            Compared::Differs
        } else {
            Compared::Same
        };
        out.insert(nid.clone(), (compared, facts));
    }
    out
}

/// `library` on the session's platform beside `other`'s (atlas-api's `platform_comparison`),
/// from the measurements' [`platform_facts`]: the function list's order, then those only on
/// `other`, NID order.
pub(crate) fn platform_comparison(
    wb: &crate::workbench::Workbench,
    platform: &str,
    firmware: Option<&str>,
    other: &OtherPlatform<'_>,
    facts: &PlatformFacts,
) -> atlas_api::PlatformComparison {
    use atlas_api::{Compared, FunctionId, PlatformFunction};
    let session = &wb.session;
    let library = session.library().to_string();
    let id = |nid: &str| FunctionId {
        library: library.clone(),
        function: nid.to_string(),
    };
    let marks = wb.marks();
    let mut functions: Vec<PlatformFunction> = marks
        .rows
        .iter()
        .filter_map(|r| {
            let (compared, facts) = facts.get(&r.nid).filter(|(c, _)| *c != Compared::Only)?;
            Some(PlatformFunction {
                function: id(&r.nid),
                name: r.shown().to_string(),
                named: r.name.is_some(),
                compared: *compared,
                facts: facts.clone(),
            })
        })
        .collect();
    // Named on the other platform: its names/, by the NID each name hashes to.
    let named_there: BTreeMap<String, String> = other
        .names
        .map(|n| {
            atlas_choices::entries::Names::functions_of(n)
                .into_iter()
                .map(|e| (e.nid(), e.function))
                .collect()
        })
        .unwrap_or_default();
    for (nid, (_, f)) in facts.iter().filter(|(_, (c, _))| *c == Compared::Only) {
        let (name, named) = match named_there.get(nid) {
            Some(n) => (n.clone(), true),
            None => (
                session
                    .known_name(nid)
                    .map_or_else(|| nid.clone(), |k| k.name.clone()),
                false,
            ),
        };
        functions.push(PlatformFunction {
            function: id(nid),
            name,
            named,
            compared: Compared::Only,
            facts: f.clone(),
        });
    }
    atlas_api::PlatformComparison {
        library,
        platform: platform.to_string(),
        firmware: firmware.map(str::to_string),
        other: other.platform.to_string(),
        other_firmware: other.firmware.map(str::to_string),
        functions,
    }
}

/// Function `nid`'s C in the image `da` was measured from beside its C in `db`'s, each read
/// once and kept with the code, aligned line by line after the C is normalised (two firmwares'
/// or two platforms'); `ta` and `tb` say the sides in a refusal.
pub(crate) fn code_rows(
    session: &Session,
    code: &Code,
    (da, ta): (&Value, &str),
    (db, tb): (&Value, &str),
    nid: &str,
) -> Result<Vec<Row>, String> {
    let address = |doc: &Value, t: &str| {
        doc["functions"][nid]["address"]
            .as_str()
            .and_then(|a| u64::from_str_radix(a.trim_start_matches("0x"), 16).ok())
            .ok_or_else(|| format!("{nid} is not exported at {t}"))
    };
    let (a, b) = (address(da, ta)?, address(db, tb)?);
    let side = |doc: &Value, at: u64, t: &str| -> Result<Vec<String>, String> {
        code.decompile_of(session, doc, at)
            .map(|p| p.lines.iter().map(|l| l.text()).collect())
            .map_err(|e| format!("no C at {t}: {e}"))
    };
    let (ca, cb) = (side(da, a, ta)?, side(db, b, tb)?);
    let norm = |c: &[String]| -> Vec<String> {
        c.iter()
            .map(|t| atlas_decomp::compare::normalized_c(t))
            .collect()
    };
    Ok(atlas_decomp::compare::align(&norm(&ca), &norm(&cb))
        .into_iter()
        .map(|(i, j)| Row {
            a: i.map(|i| ca[i].clone()),
            b: j.map(|j| cb[j].clone()),
            differs: i.is_none() || j.is_none(),
        })
        .collect())
}

/// Function `nid`'s C on the session's platform beside its C on `other` (atlas-api's
/// `platform_code`), by [`code_rows`].
pub(crate) fn platform_code(
    wb: &crate::workbench::Workbench,
    nid: &str,
    platform: &str,
    other: &OtherPlatform<'_>,
) -> Result<atlas_api::CodeComparison, String> {
    let session = &wb.session;
    let code = wb
        .code
        .as_ref()
        .ok_or_else(|| format!("no image of {} was found: no C", session.library()))?;
    let rows = code_rows(
        session,
        code,
        (session.measured(), platform),
        (other.measured, other.platform),
        nid,
    )?;
    Ok(atlas_api::CodeComparison {
        function: atlas_api::FunctionId {
            library: session.library().to_string(),
            function: nid.to_string(),
        },
        firmware: platform.to_string(),
        other: other.platform.to_string(),
        lines: rows
            .into_iter()
            .map(|r| atlas_api::ComparedLine {
                here: r.a,
                there: r.b,
                differs: r.differs,
            })
            .collect(),
    })
}
