// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `names/` across versions (ps4-abi decision-29 §2, §2b; ABI-117): an entry's whole-entry `when` variants,
//! held to every root and every SDK arm they cover, and a PS5 entry's opt-in `from: "ps4"`.
//! docs/names-schema.md, "One entry across versions".
//!
//! A version is one root's firmware and one arm of the function's SDK gates. The entry that applies
//! to a version is the variant whose `when` covers it, else the unscoped entry. Each version's
//! entries are checked by [`crate::names::report_plain`] against that version's measurement: a
//! contradiction with the declared version (the newest firmware, the newest arm) or by a variant
//! scoped to the version is refused; one of the unscoped entry with an older version is pending,
//! `differs-in-older-version`.

use std::collections::{BTreeMap, BTreeSet};

use atlas_format::measured::{self as model, Gates, Image, Sdk};
use serde_json::{json, Map, Value};

use crate::measured::DIFFERS;
use crate::names::{self, Fault, HeaderMembers, NotAssessed, Readiness, Report};

/// A half-open interval of the raw 32-bit SDK value, `None` for an open end (ps4-abi decision-29 §5).
pub type Arm = (Option<u32>, Option<u32>);

/// Every SDK value: the one arm of a function with no gate on its run.
pub const EVERY_SDK: Arm = (None, None);

/// What a `when` says: the firmwares it names, or every one; the SDK interval, or every value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub firmware: Option<BTreeSet<String>>,
    pub sdk: Option<Arm>,
}

impl Scope {
    /// Whether the version `(firmware, arm)` lies inside the scope. An arm is inside an interval or
    /// wholly outside it, since both are cut at the gates' thresholds.
    pub fn covers(&self, firmware: &str, arm: Arm) -> bool {
        self.firmware.as_ref().is_none_or(|f| f.contains(firmware))
            && self.sdk.is_none_or(|s| inside(arm, s))
    }

    /// Whether some version lies inside both.
    pub fn overlaps(&self, other: &Scope) -> bool {
        let firmware = match (&self.firmware, &other.firmware) {
            (Some(a), Some(b)) => !a.is_disjoint(b),
            _ => true,
        };
        let sdk = match (self.sdk, other.sdk) {
            (Some(a), Some(b)) => intersect(a, b),
            _ => true,
        };
        firmware && sdk
    }

    /// As a message names it.
    pub fn shown(&self) -> String {
        let mut parts = Vec::new();
        if let Some(f) = &self.firmware {
            parts.push(format!(
                "firmware {}",
                f.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        if let Some(s) = self.sdk {
            parts.push(format!("sdk {}", arm_shown(s)));
        }
        parts.join(" · ")
    }
}

fn inside(arm: Arm, interval: Arm) -> bool {
    let from_ok = match (interval.0, arm.0) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(i), Some(a)) => a >= i,
    };
    let below_ok = match (interval.1, arm.1) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(i), Some(a)) => a <= i,
    };
    from_ok && below_ok
}

fn intersect(a: Arm, b: Arm) -> bool {
    let lo = a.0.max(b.0).unwrap_or(0);
    let hi = match (a.1, b.1) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    };
    hi.is_none_or(|h| lo < h)
}

/// An arm as the files write it: `[from, below)` in raw values.
pub fn arm_shown(arm: Arm) -> String {
    let end =
        |v: Option<u32>| v.map_or_else(|| "open".to_string(), atlas_format::conventions::hex32);
    match arm {
        (None, Some(b)) => format!("below {}", atlas_format::conventions::hex32(b)),
        (Some(f), None) => format!("from {}", atlas_format::conventions::hex32(f)),
        (f, b) if f.is_none() && b.is_none() => "every value".to_string(),
        (f, b) => format!("[{}, {})", end(f), end(b)),
    }
}

fn hex(v: &Value) -> Result<Option<u32>, String> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => s
            .strip_prefix("0x")
            .filter(|h| h.len() == 8)
            .and_then(|h| u32::from_str_radix(h, 16).ok())
            .map(Some)
            .ok_or_else(|| format!("{s:?} is not a raw SDK value, `0x` and eight hex digits")),
        other => Err(format!(
            "{other} is not a raw SDK value, `0x` and eight hex digits"
        )),
    }
}

/// An arm as a measured file writes it, `{from, below}`; `None` where it is not one.
pub fn arm_of(v: &Value) -> Option<Arm> {
    sdk_arm(&model::read::<Sdk>(v)?)
}

/// An SDK range of a measured file as an arm; `None` where a bound is not a raw SDK value.
pub fn sdk_arm(sdk: &Sdk) -> Option<Arm> {
    let bound = |b: &model::Nullable<String>| match b.as_ref().and_then(Option::as_deref) {
        None => Some(None),
        Some(s) => hex(&Value::from(s)).ok(),
    };
    Some((bound(&sdk.from)?, bound(&sdk.below)?))
}

/// The SDK gates of the function `nid` in `measured`, where it has some.
fn gates_of(measured: &Value, nid: &str) -> Option<Gates> {
    model::read(&measured["functions"][nid]["sdk_gates"])
}

/// The `when` of an entry, read and held to its shape: `{"firmware": [...]}` of distinct firmwares,
/// `{"sdk": {"from": ..., "below": ...}}` with one bound at least and `from` below `below`, or both.
pub fn parse_when(v: &Value) -> Result<Scope, String> {
    let map = v.as_object().filter(|m| !m.is_empty()).ok_or(
        "a when is {\"firmware\": [...]}, {\"sdk\": {\"from\": ..., \"below\": ...}} or both",
    )?;
    if let Some(k) = map.keys().find(|k| *k != "firmware" && *k != "sdk") {
        return Err(format!("a when has no key {k:?}: only firmware and sdk"));
    }
    let firmware = match map.get("firmware") {
        None => None,
        Some(Value::Array(list)) if !list.is_empty() => {
            let mut set = BTreeSet::new();
            for f in list {
                let f = f
                    .as_str()
                    .filter(|f| atlas_format::conventions::is_firmware(f))
                    .ok_or_else(|| format!("{f} is not a firmware, e.g. \"9.00\""))?;
                if !set.insert(f.to_string()) {
                    return Err(format!("firmware {f} is named twice"));
                }
            }
            Some(set)
        }
        Some(other) => return Err(format!("{other} is not a non-empty list of firmwares")),
    };
    let sdk = match map.get("sdk") {
        None => None,
        Some(s @ Value::Object(m)) => {
            if let Some(k) = m.keys().find(|k| *k != "from" && *k != "below") {
                return Err(format!(
                    "an sdk interval has no key {k:?}: only from and below"
                ));
            }
            let arm = (hex(&s["from"])?, hex(&s["below"])?);
            match arm {
                (None, None) => {
                    return Err(
                        "an sdk interval with no bound covers every SDK: leave the when out".into(),
                    )
                }
                (Some(f), Some(b)) if f >= b => {
                    return Err(format!(
                        "from {} is not below {}",
                        atlas_format::conventions::hex32(f),
                        atlas_format::conventions::hex32(b)
                    ))
                }
                _ => {}
            }
            Some(arm)
        }
        Some(other) => return Err(format!("{other} is not {{\"from\": ..., \"below\": ...}}")),
    };
    Ok(Scope { firmware, sdk })
}

// --- entries and the version each applies to --------------------------------------------------------

/// Which thing an entry names: a function by its name, a structure by its required ID.
fn identity(section: &str, entry: &Value) -> Option<String> {
    let key = if section == "functions" {
        "function"
    } else {
        "structure"
    };
    if section == "structures" {
        entry.get("id")?.as_str()?;
        return Some(crate::structure_id::key(entry, false));
    }
    entry.get(key)?.as_str().map(str::to_string)
}

/// The at-prefix a fault about the thing carries.
fn at_of(section: &str, name: &str) -> String {
    format!("{section}.{name}")
}

/// The NID whose SDK gates an entry's versions follow: a function's own, a structure's first
/// measured key's (`<library>:<nid>:arg<N>`).
fn gated_nid(section: &str, entry: &Value) -> Option<String> {
    if section == "functions" {
        let name = entry.get("function")?.as_str()?;
        return names::is_c_identifier(name).then(|| atlas_shared::nid(name));
    }
    let key = names::bound_keys(entry).into_iter().next()?;
    key.split(':').nth(1).map(str::to_string)
}

/// The declared arm of the function `nid` in `measured`, the newest (ps4-abi decision-29 §3); [`EVERY_SDK`]
/// with no gate on its run.
pub fn declared_arm(measured: Option<&Value>, nid: Option<&str>) -> Arm {
    measured
        .zip(nid)
        .and_then(|(m, n)| sdk_arm(gates_of(m, n)?.declared.as_ref()?))
        .unwrap_or(EVERY_SDK)
}

/// Every arm of the function `nid` in `measured`, with the arm's own entry (`sdk_gates.arms[]`)
/// where it has gates; one [`EVERY_SDK`] with no entry where it has none.
fn arms_in(measured: &Value, nid: &str) -> Vec<(Arm, Option<model::Arm>)> {
    let arms = gates_of(measured, nid).map(|g| g.arms).unwrap_or_default();
    if arms.is_empty() {
        return vec![(EVERY_SDK, None)];
    }
    arms.into_iter()
        .filter_map(|a| Some((sdk_arm(&a.sdk)?, Some(a))))
        .collect()
}

/// `names` as it applies at `firmware`, each entry's arm chosen by `arm`: for every thing, the
/// variant whose `when` covers the version, else every unscoped entry of it (two of them are left
/// for the check's `duplicate`). `when` is taken off what is kept. Also returned: the things a
/// variant was chosen for, as `functions.<name>` or `structures.<name>`.
pub fn resolve(
    names: &Map<String, Value>,
    firmware: &str,
    arm: &dyn Fn(&str, &Value) -> Arm,
) -> (Map<String, Value>, BTreeSet<String>) {
    let mut out = names.clone();
    let mut scoped = BTreeSet::new();
    let mut default_entries = BTreeMap::new();
    for section in ["functions", "structures"] {
        let Some(list) = names.get(section).and_then(Value::as_array) else {
            continue;
        };
        // For each thing: the index of the variant covering the version, if any.
        let mut chosen: BTreeMap<String, usize> = BTreeMap::new();
        for (i, entry) in list.iter().enumerate() {
            let (Some(name), Some(when)) = (identity(section, entry), entry.get("when")) else {
                continue;
            };
            let Ok(scope) = parse_when(when) else {
                continue;
            };
            if scope.covers(firmware, arm(section, entry)) {
                chosen.entry(name).or_insert(i);
            }
        }
        let mut defaults = Vec::new();
        let kept: Vec<Value> = list
            .iter()
            .enumerate()
            .filter_map(|(i, entry)| {
                let name = identity(section, entry);
                let keep = match (&name, entry.get("when")) {
                    (Some(n), Some(_)) => chosen.get(n) == Some(&i),
                    (Some(n), None) => !chosen.contains_key(n),
                    (None, _) => true,
                };
                if !keep {
                    return None;
                }
                defaults.push(entry.get("when").is_none());
                let mut e = entry.clone();
                if let (Some(obj), Some(n)) = (e.as_object_mut(), &name) {
                    if obj.remove("when").is_some() {
                        scoped.insert(at_of(
                            section,
                            if section == "structures" {
                                entry["structure"].as_str().unwrap_or(n)
                            } else {
                                n
                            },
                        ));
                    }
                }
                Some(e)
            })
            .collect();
        default_entries.insert(section, defaults);
        out.insert(section.into(), Value::Array(kept));
    }
    // A reference in an unscoped choice names the logical default declaration. When a
    // selected variant uses another spelling, project those references to that declaration
    // too. The persisted defaults (including field bindings) remain unchanged.
    let renames: Vec<(String, String)> = names
        .get("structures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.get("when").is_none())
        .filter_map(|default| {
            let key = identity("structures", default)?;
            if !key.starts_with("id:") {
                return None;
            }
            let selected = out
                .get("structures")?
                .as_array()?
                .iter()
                .find(|selected| identity("structures", selected).as_deref() == Some(&key))?;
            let (from, to) = (
                default["structure"].as_str()?,
                selected["structure"].as_str()?,
            );
            (from != to).then(|| (from.into(), to.into()))
        })
        .collect();
    let renames: Vec<_> = renames
        .iter()
        .map(|(from, to)| (from.as_str(), to.as_str()))
        .collect();
    if !renames.is_empty() {
        for (section, entries) in &mut out {
            let Some(entries) = entries.as_array_mut() else {
                continue;
            };
            for (index, entry) in entries.iter_mut().enumerate() {
                if default_entries
                    .get(section.as_str())
                    .is_some_and(|defaults| !defaults[index])
                {
                    continue;
                }
                crate::constant_sets::respell_references(entry, &renames);
                if section == "bindings" {
                    if let Some(to) = entry["structure"].as_str().and_then(|name| {
                        renames
                            .iter()
                            .find(|(from, _)| *from == name)
                            .map(|(_, to)| *to)
                    }) {
                        entry["structure"] = Value::String(to.into());
                    }
                }
            }
        }
    }
    (out, scoped)
}

/// `names` as the declared version of `measured` sees it: its firmware, each function's newest arm.
pub fn resolve_declared(
    names: &Map<String, Value>,
    firmware: &str,
    measured: Option<&Value>,
) -> (Map<String, Value>, BTreeSet<String>) {
    resolve(names, firmware, &|section, entry| {
        declared_arm(measured, gated_nid(section, entry).as_deref())
    })
}

/// The firmware a measurement is of.
/// The platform a measurement is of: its image's `platform`, PS4 where it has none.
pub fn platform_of(measured: &Value) -> String {
    model::read::<Image>(&measured["image"])
        .and_then(|i| i.platform)
        .unwrap_or_else(|| atlas_format::conventions::DEFAULT_PLATFORM.to_string())
}

/// Whether `from` names a platform other than `platform` (ATL-66.7).
fn is_other_platform(from: &Value, platform: &str) -> bool {
    from.as_str()
        .is_some_and(|f| atlas_shared::platforms::is_platform(f) && f != platform)
}

pub fn firmware_of(measured: &Value) -> String {
    model::read::<Image>(&measured["image"])
        .and_then(|i| i.firmware)
        .unwrap_or_else(|| atlas_format::conventions::REFERENCE.to_string())
}

// --- the facts a version shows ------------------------------------------------------------------------

/// A function's facts at one version: [`atlas_format::facts::facts`] of the record, and the arm's own
/// facts where the function has gates.
fn function_facts(record: &Value, arm: Option<&model::Arm>) -> BTreeMap<String, String> {
    let mut out = atlas_format::facts::facts(record);
    if let Some(a) = arm {
        // A null is not measured, and leaves the fact out (crate::measured::measured_differ).
        let facts = [
            ("floor", a.floor.flatten().map(|f| json!(f))),
            ("syscalls", a.syscalls.as_ref().map(|s| json!(s))),
            ("stub_calls", a.stub_calls.as_ref().map(|s| json!(s))),
            ("end", a.end.as_ref().map(|e| json!(e))),
        ];
        for (key, fact) in facts {
            if let Some(fact) = fact {
                out.insert(format!("sdk arm {key}"), fact.to_string());
            }
        }
    }
    out
}

/// A structure's facts at one version: its accesses (offset, width, read or write, zero), its
/// holes and its size.
fn structure_facts(record: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut accesses: Vec<String> = record["accesses"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| json!([a["offset"], a["width"], a["access"], a["zero"]]).to_string())
        .collect();
    accesses.sort();
    accesses.dedup();
    out.insert("accesses".into(), accesses.join(" "));
    out.insert("holes".into(), record["holes"].to_string());
    for extent in ["write_extent", "access_extent"] {
        out.insert(extent.into(), record[extent].to_string());
    }
    out
}

/// Every measured version of the thing an entry names, with whether `scope` covers it and its facts.
fn versions_of(
    section: &str,
    entry: &Value,
    versions: &[(String, &Value)],
    scope: &Scope,
) -> Vec<(bool, BTreeMap<String, String>)> {
    let mut out = Vec::new();
    let nid = gated_nid(section, entry);
    for (fw, doc) in versions {
        if section == "functions" {
            let Some(n) = nid.as_deref() else { continue };
            let Some(record) = doc["functions"].get(n).filter(|r| r.is_object()) else {
                continue;
            };
            for (arm, entry) in arms_in(doc, n) {
                out.push((
                    scope.covers(fw, arm),
                    function_facts(record, entry.as_ref()),
                ));
            }
        } else {
            let keys = names::bound_keys(entry);
            let records: Vec<&Value> = keys
                .iter()
                .filter_map(|k| doc["structures"].get(*k).filter(|r| r.is_object()))
                .collect();
            if records.is_empty() {
                continue;
            }
            let arms = nid
                .as_deref()
                .map_or_else(|| vec![(EVERY_SDK, None)], |n| arms_in(doc, n));
            let mut facts = BTreeMap::new();
            for (k, r) in keys.iter().zip(&records) {
                // What only the code was read doing is no fact of a run, and an older firmware's
                // image is not read: nothing to compare (atl-107.87).
                if crate::reach::is_read_only(r) {
                    continue;
                }
                for (what, v) in structure_facts(r) {
                    facts.insert(format!("{k} {what}"), v);
                }
            }
            for (arm, _) in arms {
                out.push((scope.covers(fw, arm), facts.clone()));
            }
        }
    }
    out
}

/// Whether a scope separates nothing: every version shows the same facts, or the versions it covers
/// show exactly the facts the others show (a firmware scope over a function whose SDK arms differ
/// alike in every firmware).
fn agrees(seen: &[(bool, BTreeMap<String, String>)]) -> bool {
    let set = |covered: bool| -> BTreeSet<&BTreeMap<String, String>> {
        seen.iter()
            .filter(|(c, _)| *c == covered)
            .map(|(_, f)| f)
            .collect()
    };
    let (inside, outside) = (set(true), set(false));
    // Two versions agree where every fact both measured is the same: one side's missing fact is
    // missing coverage, not a difference (crate::measured::measured_differ).
    let alike = |a: &BTreeMap<String, String>, b: &BTreeMap<String, String>| {
        a.iter().all(|(k, v)| b.get(k).is_none_or(|w| w == v))
    };
    let all: Vec<_> = inside.union(&outside).collect();
    all.iter().all(|a| all.iter().all(|b| alike(a, b))) || inside == outside
}

// --- the check of the scopes themselves ---------------------------------------------------------------

/// What is wrong with the `when` and `from` keys of `names`, over `versions` (each root's firmware and
/// its library's measurement): a malformed `when`, a firmware no root measured, an SDK bound that is
/// no gate's threshold on the function's run, two variants whose scopes overlap, two unscoped
/// entries of one thing, a `when` covering no measured version or over facts every version agrees
/// on, and a `from` that names no other platform than the file's own (ATL-66.7, decision-20: an
/// entry taken from the other platform records it; the file's platform is its declared
/// measurement's, [`platform_of`]).
pub fn scope_faults(names: &Map<String, Value>, versions: &[(String, &Value)]) -> Vec<Fault> {
    let mut out = Vec::new();
    let mut add = |at: String, code: &'static str, message: String| {
        out.push(Fault {
            arguments: None,
            at,
            code,
            message,
        })
    };
    let measured: BTreeSet<&str> = versions.iter().map(|(f, _)| f.as_str()).collect();
    let platform = versions.last().map_or(
        atlas_format::conventions::DEFAULT_PLATFORM.to_string(),
        |(_, d)| platform_of(d),
    );
    for section in ["functions", "structures"] {
        let list = names
            .get(section)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let mut groups: BTreeMap<String, Vec<(usize, Option<Scope>)>> = BTreeMap::new();
        for (i, entry) in list.iter().enumerate() {
            let Some(name) = identity(section, entry) else {
                continue;
            };
            let at = at_of(section, &name);
            if let Some(from) = entry.get("from") {
                if !is_other_platform(from, &platform) {
                    add(
                        format!("{at}.from"),
                        "bad-from",
                        format!(
                            "from names the other platform the entry was taken from, not \
                             {from}: this is a {platform} file (decision-20)"
                        ),
                    );
                }
            }
            let Some(when) = entry.get("when") else {
                groups.entry(name).or_default().push((i, None));
                continue;
            };
            let scope = match parse_when(when) {
                Ok(s) => s,
                Err(why) => {
                    add(format!("{at}.when"), "bad-when", why);
                    continue;
                }
            };
            for fw in scope.firmware.iter().flatten() {
                if !measured.contains(fw.as_str()) {
                    add(
                        format!("{at}.when"),
                        "when-firmware-not-measured",
                        format!(
                            "firmware {fw} is no measured root's: the roots are {}. A variant is \
                             held to the measurement of each version it covers (decision-29 §2)",
                            measured.iter().copied().collect::<Vec<_>>().join(", ")
                        ),
                    );
                }
            }
            if let Some((from, below)) = scope.sdk {
                let nid = gated_nid(section, entry);
                let thresholds: BTreeSet<u32> = versions
                    .iter()
                    .flat_map(|(_, doc)| {
                        nid.as_deref()
                            .and_then(|n| gates_of(doc, n))
                            .map(|g| g.gates)
                            .into_iter()
                            .flatten()
                            .filter_map(|g| hex(&Value::from(g.threshold)).ok().flatten())
                            .collect::<Vec<_>>()
                    })
                    .collect();
                for bound in [from, below].into_iter().flatten() {
                    if !thresholds.contains(&bound) {
                        let known = if thresholds.is_empty() {
                            "no gate is measured on its run".to_string()
                        } else {
                            format!(
                                "its run's gates cut at {}",
                                thresholds
                                    .iter()
                                    .map(|t| atlas_format::conventions::hex32(*t))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )
                        };
                        add(
                            format!("{at}.when"),
                            "when-sdk-not-a-gate",
                            format!(
                                "{} is no measured gate's threshold: {known} (ABI-112, \
                                 decision-29 §2)",
                                atlas_format::conventions::hex32(bound)
                            ),
                        );
                    }
                }
            }
            let seen = versions_of(section, entry, versions, &scope);
            if !seen.iter().any(|(covered, _)| *covered) {
                add(
                    format!("{at}.when"),
                    "when-covers-nothing",
                    format!(
                        "{} covers no measured version of {name}: the variant applies nowhere",
                        scope.shown()
                    ),
                );
            } else if agrees(&seen) {
                add(
                    format!("{at}.when"),
                    "when-over-agreeing-facts",
                    format!(
                        "the versions of {name} {} covers show the same facts as the versions it \
                         does not, so the variant is unused: the unscoped entry holds for them \
                         all (decision-29 §2)",
                        scope.shown()
                    ),
                );
            }
            groups.entry(name).or_default().push((i, Some(scope)));
        }
        for (name, entries) in &groups {
            let at = at_of(section, name);
            if entries.iter().filter(|(_, s)| s.is_none()).count() > 1 {
                add(
                    at.clone(),
                    "unscoped-twice",
                    format!(
                        "{name} has two unscoped entries: one is the default for every version, \
                         and a version that differs gets a when variant (decision-29 §2)"
                    ),
                );
            }
            let scoped: Vec<&Scope> = entries.iter().filter_map(|(_, s)| s.as_ref()).collect();
            for (k, a) in scoped.iter().enumerate() {
                for b in &scoped[k + 1..] {
                    if a.overlaps(b) {
                        add(
                            format!("{at}.when"),
                            "overlapping-scopes",
                            format!(
                                "the variants for {} and for {} both cover a version: which one \
                                 applies there is ambiguous",
                                a.shown(),
                                b.shown()
                            ),
                        );
                    }
                }
            }
        }
    }
    out
}

// --- the check over every version ---------------------------------------------------------------------

/// Whether a fault's `at` is about the thing `thing` (`functions.<name>`).
fn about(at: &str, thing: &str) -> bool {
    at == thing || at.strip_prefix(thing).is_some_and(|r| r.starts_with('.'))
}

/// The thing a fault is about, among `things`.
fn thing_of<'t>(at: &str, things: &'t BTreeSet<String>) -> Option<&'t String> {
    things.iter().find(|t| about(at, t))
}

/// The function's record at `arm`, a run of which only the arm's own facts are known: its floor. The
/// record's other run facts are the declared arm's and are taken off, so nothing is held to them.
fn arm_record(record: &Value, arm: &model::Arm) -> Value {
    let mut r = record.clone();
    if let Some(obj) = r.as_object_mut() {
        for key in [
            "arity",
            "float_arity",
            "stack_arity",
            "widths",
            "classes",
            "caller_classes",
            "returns",
            "callers",
            "flows",
            "uses",
            "syscalls",
            "sdk_arms",
        ] {
            obj.remove(key);
        }
        if let Some(floor) = arm.floor.flatten() {
            obj.insert(
                "arity".into(),
                json!({"floor": {"value": floor, "method": "the arm's own run (sdk_gates.arms)"}}),
            );
        }
    }
    r
}

/// `ps4-abi check` over every version (ps4-abi decision-29 §2): `names` against `declared`, the newest
/// root's measurement of the library (with the console's and the corpora, as today), and against
/// each of `older`, each older root's `(firmware, measurement)`; and against every arm of each
/// gated function's run in each. What the declared version contradicts, or what contradicts a
/// variant in a version it covers, is a fault; what an older version or arm contradicts of an
/// unscoped entry is in `differs`, pending. The `when` and `from` keys are held by [`scope_faults`].
pub fn report_versions(
    names: &Map<String, Value>,
    declared: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    older: &[(String, Value)],
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    let read = Versions::of(declared, hardware, corpora, older);
    report_versions_over(
        names, declared, hardware, corpora, older, &read, headers, readiness,
    )
}

/// What the check reads of the declared version's measurements and of each older root's whatever
/// the names say (ATL-38, [`names::Measurements`]): read once by a session, which checks every edit
/// over it with [`report_versions_over`].
#[derive(Debug, Clone)]
pub struct Versions {
    declared: names::Measurements,
    older: Vec<names::Measurements>,
}

impl Versions {
    pub fn of(
        declared: Option<&Value>,
        hardware: Option<&Value>,
        corpora: &[Value],
        older: &[(String, Value)],
    ) -> Versions {
        Versions {
            declared: names::Measurements::of(declared, hardware, corpora),
            older: older
                .iter()
                .map(|(_, doc)| names::Measurements::of(Some(doc), None, &[]))
                .collect(),
        }
    }
}

/// As [`report_versions`], over `read`: [`Versions::of`] the same measurements.
#[allow(clippy::too_many_arguments)]
pub fn report_versions_over(
    names: &Map<String, Value>,
    declared: Option<&Value>,
    hardware: Option<&Value>,
    corpora: &[Value],
    older: &[(String, Value)],
    read: &Versions,
    headers: &dyn HeaderMembers,
    readiness: &dyn Readiness,
) -> Report {
    let firmware = declared.map_or_else(
        || atlas_format::conventions::REFERENCE.to_string(),
        firmware_of,
    );
    let (resolved, _) = resolve_declared(names, &firmware, declared);
    let mut report = names::report_over(
        &resolved,
        &read.declared,
        hardware,
        corpora,
        headers,
        readiness,
    );
    // IDs are unique in the whole file, not just the selected firmware/SDK projection.
    for fault in crate::structure_id::check(names) {
        if !report.faults.contains(&fault) {
            report.faults.push(fault);
        }
    }
    // A text is published as it stands, whichever version reads it: held once, in the whole file.
    report.faults.extend(crate::published::faults(names));
    // The runs are of the version the file declares, so a number is held to them once (atl-107.119).
    // A generator has the runs laid over the measurement alone.
    let laid = || declared?.get(atlas_format::hardware::values::LAID);
    for (at, code, message) in crate::run_numbers::faults(names, hardware.or_else(laid)) {
        report.faults.push(Fault {
            arguments: None,
            at,
            code,
            message,
        });
    }
    let Some(declared) = declared else {
        return report;
    };
    let mut versions: Vec<(String, &Value)> = older.iter().map(|(f, d)| (f.clone(), d)).collect();
    versions.push((firmware.clone(), declared));
    report.faults.extend(scope_faults(names, &versions));
    let refused: BTreeSet<(String, &'static str)> = report
        .faults
        .iter()
        .map(|f| (f.at.clone(), f.code))
        .collect();
    let mut faults = Vec::new();
    let mut differs = Vec::new();
    let mut sort = |f: Fault, scoped: bool, version: &str| {
        let message = format!("{version}: {}: {}", f.code, f.message);
        if scoped {
            faults.push(Fault {
                arguments: f.arguments,
                at: f.at,
                code: f.code,
                message,
            });
        } else if !refused.contains(&(f.at.clone(), f.code)) {
            differs.push(Fault {
                arguments: None,
                at: f.at,
                code: DIFFERS,
                message,
            });
        }
    };
    // Each older root at its declared arms.
    for ((fw, doc), read) in older.iter().zip(&read.older) {
        let (r, scoped) = resolve_declared(names, fw, Some(doc));
        let older_report = names::report_over(&r, read, None, &[], headers, &NotAssessed);
        for f in older_report.faults {
            let s = thing_of(&f.at, &scoped).is_some();
            sort(f, s, &format!("firmware {fw}"));
        }
    }
    // Each root at every other arm of each gated function it names.
    for (fw, doc) in &versions {
        let Some(functions) = doc["functions"].as_object() else {
            continue;
        };
        let named: BTreeSet<String> = names
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|e| identity("functions", e))
            .filter(|n| names::is_c_identifier(n))
            .collect();
        for name in named {
            let nid = atlas_shared::nid(&name);
            let Some(record) = functions.get(&nid) else {
                continue;
            };
            let newest = declared_arm(Some(doc), Some(&nid));
            for (arm, arm_entry) in arms_in(doc, &nid) {
                let Some(arm_entry) = arm_entry.filter(|_| arm != newest) else {
                    continue;
                };
                let thing = at_of("functions", &name);
                let (mut r, scoped) = resolve(names, fw, &|section, e| {
                    if section == "functions" && identity(section, e).as_deref() == Some(&name) {
                        arm
                    } else {
                        declared_arm(Some(doc), gated_nid(section, e).as_deref())
                    }
                });
                if let Some(list) = r.get_mut("functions").and_then(Value::as_array_mut) {
                    list.retain(|e| identity("functions", e).as_deref() == Some(&name));
                }
                let mut at_arm = (*doc).clone();
                at_arm["functions"] = Value::Object(Map::from_iter([(
                    nid.clone(),
                    arm_record(record, &arm_entry),
                )]));
                let arm_report =
                    names::report_plain(&r, Some(&at_arm), None, &[], headers, &NotAssessed);
                for f in arm_report
                    .faults
                    .into_iter()
                    .filter(|f| about(&f.at, &thing))
                {
                    let s = scoped.contains(&thing);
                    sort(f, s, &format!("firmware {fw}, sdk {}", arm_shown(arm)));
                }
            }
        }
    }
    report.faults.extend(faults);
    report.differs.extend(differs);
    report
}

#[cfg(test)]
mod structure_spelling_tests {
    use super::*;

    #[test]
    fn resolving_logical_variants_projects_default_references_with_scoped_and_dropped_id_controls()
    {
        let a = format!("str_{}", "a".repeat(64));
        let b = format!("str_{}", "b".repeat(64));
        let mut doc = json!({"structures":[
            {"structure":"Alpha","id":a,"measured":"layout-a","opaque":true},
            {"structure":"Beta","id":a,"measured":"layout-a","opaque":true,"when":{"firmware":["1.00"]}},
            {"structure":"Beta","id":b,"measured":"layout-b","opaque":true},
            {"structure":"Alpha","id":b,"measured":"layout-b","opaque":true,"when":{"firmware":["1.00"]}}
        ], "functions":[
            {"function":"synthetic","returns":"void (*)(Alpha *, Beta *)"},
            {"function":"scoped","returns":"Beta *","when":{"firmware":["1.00"]}}
        ],"bindings":[{"set":"Synthetic","structure":"Alpha","field":0}]})
            .as_object().unwrap().clone();
        assert!(crate::structure_id::check(&doc).is_empty());
        let (resolved, _) = resolve(&doc, "1.00", &|_, _| EVERY_SDK);
        assert_eq!(
            resolved["functions"][0]["returns"],
            "void (*)(Beta *, Alpha *)"
        );
        assert_eq!(resolved["bindings"][0]["structure"], "Beta");
        // A scoped choice already names its selected declaration and must not be respelled.
        assert_eq!(resolved["functions"][1]["returns"], "Beta *");
        let (default, _) = resolve(&doc, "2.00", &|_, _| EVERY_SDK);
        assert_eq!(
            default["functions"][0]["returns"],
            "void (*)(Alpha *, Beta *)"
        );
        assert_eq!(default["bindings"][0]["structure"], "Alpha");
        for entry in doc["structures"].as_array_mut().unwrap() {
            entry.as_object_mut().unwrap().remove("id");
        }
        let (legacy, _) = resolve(&doc, "1.00", &|_, _| EVERY_SDK);
        assert_ne!(
            legacy["functions"][0]["returns"],
            resolved["functions"][0]["returns"]
        );
    }
}
