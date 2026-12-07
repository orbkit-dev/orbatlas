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

/// Whether an entry's firmware scope includes this measurement. SDK arms do not change
/// the binary's identity. Malformed scopes are diagnosed by the ordinary names check.
pub(crate) fn covers_firmware(
    when: Option<&serde_json::Value>,
    firmware: &serde_json::Value,
) -> bool {
    when.and_then(|w| atlas_choices::scopes::parse_when(w).ok())
        .and_then(|scope| scope.firmware)
        .is_none_or(|firmwares| firmware.as_str().is_some_and(|fw| firmwares.contains(fw)))
}

/// A whole-firmware variant replaces the unscoped default there. SDK-only variants still
/// leave other arms of that firmware to the default; both readings must hold in that binary.
pub(crate) fn entry_at_firmware(
    doc: &serde_json::Map<String, serde_json::Value>,
    section: &str,
    entry: &serde_json::Value,
    firmware: &serde_json::Value,
) -> bool {
    if !covers_firmware(entry.get("when"), firmware) {
        return false;
    }
    let key = match section {
        "functions" => "function",
        "structures" => "structure",
        _ => return true,
    };
    entry.get("when").is_some()
        || !doc
            .get(section)
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .any(|other| {
                other.get(key).is_some()
                    && other[key] == entry[key]
                    && other.get("when").is_some_and(|when| {
                        atlas_choices::scopes::parse_when(when).is_ok_and(|scope| {
                            scope.sdk.is_none() && covers_firmware(Some(when), firmware)
                        })
                    })
            })
}
