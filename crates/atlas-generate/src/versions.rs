// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The versions a function is measured at (ps4-abi decision-29 §7): a platform's firmwares, one root each
//! (`crate::roots`), and a gated function's SDK arms (`crate::gates`). What the workbench selects, the tag
//! every fact carries, and what differs across the range, which progress counts as missing elements
//! (ps4-abi ABI-119). docs/progress.md, "Over the range".
//!
//! ⚠ One rule for what a version is and which entry applies there: `atlas_choices::scopes` (ps4-abi ABI-117), whose
//! arms, `when` and pending `differs-in-older-version` this reads and never re-derives. What is its
//! own here is the selection, its tag, and the measured facts that differ, as progress counts them.
//!
//! No rule from a raw SDK value to a version string is claimed: `display` is for a person's eye only,
//! and says so wherever it is shown.

use std::collections::BTreeMap;

use atlas_format::measured::{self as model, Gates};
use serde_json::{json, Map, Value};

use crate::progress::Method;
use atlas_choices::names::Fault;
use atlas_choices::scopes::Arm;

/// What the workbench is looking at: a platform, one of its measured firmwares, and perhaps one SDK arm of
/// the selected function's gates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub platform: String,
    pub firmware: String,
    pub arm: Option<Arm>,
}

impl Selection {
    /// The reference: PS4 at ps4-abi decision-23's firmware, every SDK. Every launch starts here (owner).
    pub fn reference() -> Selection {
        Selection {
            platform: atlas_format::conventions::DEFAULT_PLATFORM.into(),
            firmware: atlas_format::conventions::REFERENCE.into(),
            arm: None,
        }
    }

    /// `[ps4 11.00]`, `[ps4 11.00 · sdk below 0x05000000]`.
    pub fn tag(&self) -> String {
        tag(&self.platform, &self.firmware, self.arm)
    }
}

/// The scope tag of a fact measured on `platform` at `firmware`, on `arm` where the function is
/// gated.
pub fn tag(platform: &str, firmware: &str, arm: Option<Arm>) -> String {
    match arm {
        Some(a) => format!("[{platform} {firmware} · sdk {}]", arm_text(a)),
        None => format!("[{platform} {firmware}]"),
    }
}

/// An arm as raw values, as `atlas_choices::scopes` writes it: `below 0x05000000`, `from 0x05000000`,
/// `[0x07000000, 0x08000000)`.
pub fn arm_text(arm: Arm) -> String {
    atlas_choices::scopes::arm_shown(arm)
}

/// A raw value as a person reads a version, `0x05000000` as `5.00`: a display only, never a rule
/// (ps4-abi decision-29 §5).
pub fn display(value: u32) -> String {
    format!("{:x}.{:02x}", value >> 24, (value >> 16) & 0xff)
}

/// `{from, below}` as an arm; `None` where it is not one.
pub fn parse_arm(sdk: &Value) -> Option<Arm> {
    atlas_choices::scopes::arm_of(sdk)
}

/// The SDK gates of a function's record, where it has some.
fn gates(record: &Value) -> Option<Gates> {
    model::read(&record["sdk_gates"])
}

/// An arm as the files write it.
pub fn arm_json(arm: Arm) -> Value {
    let hex =
        |v: Option<u32>| v.map_or(Value::Null, |v| json!(atlas_format::conventions::hex32(v)));
    json!({"from": hex(arm.0), "below": hex(arm.1)})
}

/// The arms of a function's gates, lowest first; empty for a function with none.
pub fn arms(record: &Value) -> Vec<Arm> {
    gates(record)
        .into_iter()
        .flat_map(|g| g.arms)
        .filter_map(|a| atlas_choices::scopes::sdk_arm(&a.sdk))
        .collect()
}

/// The arm the record's own facts are, the newest (ps4-abi decision-29 §5); `None` for no gate.
pub fn declared_arm(record: &Value) -> Option<Arm> {
    atlas_choices::scopes::sdk_arm(gates(record)?.declared.as_ref()?)
}

/// The measured facts of one arm: `{sdk, planted, floor, syscalls, stub_calls, end}`.
pub fn arm_record(record: &Value, arm: Arm) -> Option<&Value> {
    record["sdk_gates"]["arms"]
        .as_array()?
        .iter()
        .find(|a| parse_arm(&a["sdk"]) == Some(arm))
}

/// The `when` a variant scoped to `firmware` (unless it is the declared one) and `arm` carries
/// (ps4-abi decision-29 §2); `None` where the selection is every version the unscoped entry covers.
pub fn when_for(firmware: &str, declared: &str, arm: Option<Arm>) -> Option<Value> {
    let mut when = Map::new();
    if firmware != declared {
        when.insert("firmware".into(), json!([firmware]));
    }
    if let Some(a) = arm {
        when.insert("sdk".into(), arm_json(a));
    }
    (!when.is_empty()).then_some(Value::Object(when))
}

/// Whether the `when` of a names entry covers `firmware` at `arm` (the function's declared arm where
/// none is chosen, `atlas_choices::scopes::EVERY_SDK` with no gate): `atlas_choices::scopes`' rule.
pub fn covers(when: &Value, firmware: &str, arm: Arm) -> bool {
    atlas_choices::scopes::parse_when(when).is_ok_and(|s| s.covers(firmware, arm))
}

/// What `when` says, for an editor's title: `every version`, `when firmware 9.00`,
/// `when sdk below 0x05000000`.
pub fn when_words(when: Option<&Value>) -> String {
    match when.map(atlas_choices::scopes::parse_when) {
        None => "every version".into(),
        Some(Ok(scope)) => format!("when {}", scope.shown()),
        Some(Err(e)) => format!("when (malformed: {e})"),
    }
}

/// Each pending `differs-in-older-version` fault of a check over every version
/// (`atlas_choices::scopes::report_versions`' `differs`), with the tag of the version it is about, read from
/// the version its message begins with: `firmware 9.00`, or `firmware 11.00, sdk below 0x05000000`.
pub fn pending(differs: &[Fault], platform: &str) -> Vec<(String, Fault)> {
    differs
        .iter()
        .map(|f| {
            let version = f.message.split(": ").next().unwrap_or("");
            let version = version.trim_start_matches("firmware ");
            let tag = match version.split_once(", sdk ") {
                Some((fw, arm)) => format!("[{platform} {fw} · sdk {arm}]"),
                None => format!("[{platform} {version}]"),
            };
            (tag, f.clone())
        })
        .collect()
}

/// One way a version in the range differs from the declared one, for one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// The version's tag.
    pub version: String,
    pub what: String,
    /// `a person: scope it with when`, or `none known` where only the availability data can carry
    /// it (ps4-abi decision-29 §7).
    pub method: Method,
    /// A `when` variant covers the version: established.
    pub covered: bool,
}

/// The facts a names entry can say otherwise in a `when` variant; every other fact that differs
/// (a syscall, a stub call, how the run ended, whether it is exported) only the availability data
/// can carry.
fn scopable(fact: &str) -> bool {
    !(fact.starts_with("syscalls")
        || fact.starts_with("stub")
        || fact == "end"
        || fact == "exported"
        || fact == "sdk gates")
}

fn method_for(fact: &str, scope: &str) -> Method {
    if scopable(fact) {
        Method::Person(format!("scope it with `when` for {scope}"))
    } else {
        Method::NoneKnown(format!(
            "only the availability data carries it (decision-29 §4): {fact} is no part of a names \
             entry"
        ))
    }
}

/// The `when` of every names entry of function `nid`.
fn whens<'n>(names: &'n Map<String, Value>, nid: &str) -> Vec<&'n Value> {
    names
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| {
            e["function"]
                .as_str()
                .is_some_and(|n| atlas_shared::nid(n) == nid)
        })
        .filter_map(|e| e.get("when"))
        .collect()
}

/// What differs, for function `nid`, between its declared record and each older root's
/// (`older`: firmware and that root's measurement), and between its declared SDK arm and each other
/// arm: every fact [`crate::roots::facts`] compares, an export an older root lacks, and, with
/// `with_arms`, each fact the gate's `differs` names. `platform` and `declared` tag the versions.
pub fn function_differences(
    names: &Map<String, Value>,
    nid: &str,
    record: &Value,
    platform: &str,
    declared: &str,
    older: &[(String, Value)],
    with_arms: bool,
) -> Vec<Difference> {
    let scoped = whens(names, nid);
    let covered = |fw: &str, arm: Arm| scoped.iter().any(|w| covers(w, fw, arm));
    let mut out = Vec::new();
    let here = atlas_format::facts::facts(record);
    for (fw, doc) in older {
        let version = tag(platform, fw, None);
        let Some(old) = doc["functions"].get(nid) else {
            out.push(Difference {
                version,
                what: format!("not exported at {fw} (available since a newer firmware)"),
                method: method_for("exported", &format!("firmware {fw}")),
                covered: false,
            });
            continue;
        };
        // The one rule for a fact that differs between roots: `crate::roots::differences`, which
        // the headers' comments and `ps4-abi progress` use too.
        let arm = atlas_choices::scopes::declared_arm(Some(doc), Some(nid));
        for what in atlas_format::facts::differences(&here, &atlas_format::facts::facts(old)) {
            let key = here
                .keys()
                .find(|k| what.starts_with(&format!("{k} ")))
                .cloned()
                .unwrap_or_default();
            out.push(Difference {
                version: version.clone(),
                method: method_for(&key, &format!("firmware {fw}")),
                covered: scopable(&key) && covered(fw, arm),
                what,
            });
        }
    }
    if !with_arms {
        return out;
    }
    let (Some(decl), Some(declared_facts)) = (
        declared_arm(record),
        declared_arm(record).and_then(|a| arm_record(record, a)),
    ) else {
        return out;
    };
    let differs: Vec<String> = gates(record).and_then(|g| g.differs).unwrap_or_default();
    for arm in arms(record).into_iter().filter(|a| *a != decl) {
        let Some(facts) = arm_record(record, arm) else {
            continue;
        };
        for fact in &differs {
            let (was, now) = (&facts[fact.as_str()], &declared_facts[fact.as_str()]);
            let present = atlas_format::measured::fact;
            if !atlas_format::conventions::measured_differ(present(was), present(now)) {
                continue;
            }
            out.push(Difference {
                version: tag(platform, declared, Some(arm)),
                what: format!("{fact} {was} (declared arm {}: {now})", arm_text(decl)),
                method: method_for(fact, &format!("sdk {}", arm_text(arm))),
                covered: scopable(fact) && covered(declared, arm),
            });
        }
    }
    out
}

/// Every function's differences over the range, by NID, for a measurement whose functions are the
/// declared version's; functions that differ nowhere are left out. `with_arms` as
/// [`function_differences`].
pub fn differences(
    names: &Map<String, Value>,
    measured: &Value,
    platform: &str,
    declared: &str,
    older: &[(String, Value)],
    with_arms: bool,
) -> BTreeMap<String, Vec<Difference>> {
    differences_of(names, measured, platform, declared, older, with_arms, None)
}

/// As [`differences`], of function `only` alone where it is given (ATL-38).
pub fn differences_of(
    names: &Map<String, Value>,
    measured: &Value,
    platform: &str,
    declared: &str,
    older: &[(String, Value)],
    with_arms: bool,
    only: Option<&str>,
) -> BTreeMap<String, Vec<Difference>> {
    measured["functions"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(nid, _)| only.is_none_or(|o| o == nid.as_str()))
        .filter_map(|(nid, record)| {
            let d = function_differences(names, nid, record, platform, declared, older, with_arms);
            (!d.is_empty()).then(|| (nid.clone(), d))
        })
        .collect()
}
