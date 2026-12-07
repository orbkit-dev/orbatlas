// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The version looked at (ps4-abi decision-29 §7, ABI-119): the bar every view shows, and what may be chosen
//! at each step — a platform, then its measured firmwares, then the arms of the selected function's
//! gates. The selection itself is the session's.

use atlas_choices::scopes::Arm;
use atlas_generate::versions;
use serde::Serialize;

use crate::Session;

/// One version that may be chosen: what a person reads, and the arm it selects, for an arm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub text: String,
    /// The firmware it names, for a firmware.
    pub firmware: Option<String>,
    #[serde(skip)]
    pub arm: Option<Arm>,
}

/// A raw arm as the bar shows it, with the display a person reads, marked as one.
pub fn arm_words(arm: Arm) -> String {
    let shown = match arm {
        (Some(f), _) => format!("from {}", versions::display(f)),
        (None, Some(b)) => format!("below {}", versions::display(b)),
        (None, None) => "every".into(),
    };
    format!("{} ({shown}, a display only)", versions::arm_text(arm))
}

/// The bar (ps4-abi decision-29 §7): `PS4 · 11.00 · SDK every · declared: 11.00 · names/<lib>.yaml`, for the
/// function `nid` selected, if one is.
pub fn bar(session: &Session, nid: Option<&str>) -> String {
    let s = session.selection();
    let sdk = match (s.arm, nid.map(|n| session.gate_arms(n))) {
        (None, Some(arms)) if !arms.is_empty() => "every (the declared arm's facts)".into(),
        (None, _) => "every".into(),
        (Some(a), Some(arms)) if arms.contains(&a) => arm_words(a),
        (Some(a), _) => format!(
            "{} — no arm of this function, which has no such gate",
            versions::arm_text(a)
        ),
    };
    format!(
        "{} · {} · SDK {sdk} · declared: {} · {}",
        s.platform.to_uppercase(),
        s.firmware,
        session.declared(),
        session.names_file()
    )
}

/// The platform's measured firmwares, newest first, the declared one marked.
pub fn firmwares(session: &Session) -> Vec<Choice> {
    let declared = session.declared();
    session
        .firmwares()
        .into_iter()
        .rev()
        .map(|f| Choice {
            text: if f == declared {
                format!("{f} (declared)")
            } else {
                f.clone()
            },
            firmware: Some(f),
            arm: None,
        })
        .collect()
}

/// The arms of function `nid`'s gates, after every SDK, the declared one marked; none for a function
/// with no gate.
pub fn arms(session: &Session, nid: &str) -> Vec<Choice> {
    let arms = session.gate_arms(nid);
    if arms.is_empty() {
        return Vec::new();
    }
    let declared = versions::declared_arm(session.record(nid));
    let mut out = vec![Choice {
        text: "every SDK (the declared arm's facts)".into(),
        firmware: None,
        arm: None,
    }];
    for a in arms {
        let mut text = arm_words(a);
        if Some(a) == declared {
            text.push_str(" (declared)");
        }
        out.push(Choice {
            text,
            firmware: None,
            arm: Some(a),
        });
    }
    out
}

/// The arm whose facts function `nid`'s record holds at the selection: the one selected, else the
/// declared one.
pub fn effective_arm(session: &Session, nid: &str) -> Option<Arm> {
    session
        .selected_arm(nid)
        .or_else(|| versions::declared_arm(session.record(nid)))
}

/// Entry identities selected by the existing resolver over measured SDK arms. A temporary
/// tag preserves array identity when a default and a variant have identical values after
/// `resolve` removes `when`. These tagged copies never enter editing or persistence.
pub(crate) struct EntryScopes<'a> {
    doc: &'a serde_json::Map<String, serde_json::Value>,
    measured: &'a serde_json::Value,
    tagged: serde_json::Map<String, serde_json::Value>,
    resolved: std::collections::BTreeMap<Arm, std::collections::BTreeSet<(String, usize)>>,
}

impl<'a> EntryScopes<'a> {
    const TAG: &'static str = "_atlas_scope_entry";

    pub(crate) fn new(
        doc: &'a serde_json::Map<String, serde_json::Value>,
        measured: &'a serde_json::Value,
    ) -> Self {
        let mut tagged = doc.clone();
        for entries in tagged
            .values_mut()
            .filter_map(serde_json::Value::as_array_mut)
        {
            for (index, entry) in entries.iter_mut().enumerate() {
                if let Some(entry) = entry.as_object_mut() {
                    entry.insert(Self::TAG.into(), index.into());
                }
            }
        }
        Self {
            doc,
            measured,
            tagged,
            resolved: Default::default(),
        }
    }

    pub(crate) fn contains(&mut self, section: &str, entry: &serde_json::Value) -> bool {
        use atlas_choices::{names, scopes};
        use serde_json::Value;

        let Some(entries) = self.doc.get(section).and_then(Value::as_array) else {
            return false;
        };
        let Some(index) = entries
            .iter()
            .position(|e| std::ptr::eq(e, entry))
            .or_else(|| entries.iter().position(|e| e == entry))
        else {
            return false;
        };
        let nid = match section {
            "functions" => entry["function"].as_str().map(atlas_shared::nid),
            "structures" => names::bound_keys(entry)
                .first()
                .and_then(|key| key.split(':').nth(1))
                .map(str::to_string),
            _ => None,
        };
        let mut arms = nid
            .as_deref()
            .map(|nid| versions::arms(&self.measured["functions"][nid]))
            .unwrap_or_default();
        if arms.is_empty() {
            arms.push(scopes::EVERY_SDK);
        }
        let firmware = self.measured["image"]["firmware"]
            .as_str()
            .unwrap_or_default();
        let identity = (section.to_string(), index);
        arms.into_iter().any(|arm| {
            self.resolved
                .entry(arm)
                .or_insert_with(|| {
                    let (resolved, _) = scopes::resolve(&self.tagged, firmware, &|_, _| arm);
                    resolved
                        .iter()
                        .flat_map(|(section, entries)| {
                            entries
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|entry| {
                                    Some((section.clone(), entry[Self::TAG].as_u64()? as usize))
                                })
                        })
                        .collect()
                })
                .contains(&identity)
        })
    }
}

/// Whether the scope resolver selects this entry in any measured SDK arm of this firmware.
pub(crate) fn entry_at_firmware(
    doc: &serde_json::Map<String, serde_json::Value>,
    section: &str,
    entry: &serde_json::Value,
    measured: &serde_json::Value,
) -> bool {
    EntryScopes::new(doc, measured).contains(section, entry)
}

#[cfg(test)]
mod scope_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn identical_default_and_variant_values_keep_distinct_scope_identities() {
        let default = json!({"function": "sceSyntheticScope", "doc": "The same choice."});
        let mut variant = default.clone();
        variant["when"] = json!({"firmware": ["10.00"]});
        let doc = json!({"functions": [default, variant]});
        let doc = doc.as_object().unwrap();
        for (firmware, expected) in [("10.00", [false, true]), ("11.00", [true, false])] {
            let measured = json!({"image": {"firmware": firmware}});
            let mut scopes = EntryScopes::new(doc, &measured);
            for (index, expected) in expected.into_iter().enumerate() {
                assert_eq!(
                    scopes.contains("functions", &doc["functions"][index]),
                    expected
                );
                // Control: cached resolution must preserve the same original entry identity.
                assert_eq!(
                    scopes.contains("functions", &doc["functions"][index]),
                    expected
                );
            }
        }
        assert_eq!(doc["functions"][0], default);
        assert_eq!(doc["functions"][1], variant);
    }
}
