// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Callers by SDK arm: each caller image's SDK, and the ceilings per arm (ps4-abi ABI-121, decision-29 §5).

use super::*;

pub(super) const TASK_CALLER_SDK: &str = "ABI-121";
pub(super) const M_ARM_CALLERS: &str = "each caller image's SDK read from its process param as libkernel's \
    sceKernelGetCompiledSdkVersion reads it (the block PT_SCE_PROCPARAM maps: a size of at least \
    0x14, ORBI at +8, a word other than 0 at +0xc, the SDK at +0x10); a site counts toward the arm \
    whose interval holds its image's SDK, and each arm's ceiling is decision-7's over its own sites \
    alone. The record's own callers and ceilings are the declared arm's";
pub(super) const A_ARM_CALLERS: &str =
    "that a process runs the arm its own image's SDK selects. Callers are divided only at a gate \
    whose arms differ in a measured fact: where they differ in none, every site counts toward \
    every arm (decision-23). A module has \
    no process param: it runs in whichever process loaded it, so its sites count toward no arm";

/// A half-open interval of the raw SDK value, `None` for an open end (ps4-abi decision-29 §5).
pub(crate) type Arm = (Option<u32>, Option<u32>);

pub(super) fn sdk_bound(v: &Value) -> Option<u32> {
    v.as_str()?
        .strip_prefix("0x")
        .and_then(|h| u32::from_str_radix(h, 16).ok())
}

/// The arms of every gated function whose callers are divided by arm, lowest first, from its
/// `sdk_gates` (ps4-abi ABI-112). A gate whose arms differ in no measured fact (`differs` empty)
/// keeps its callers: each counts toward every arm, so none is divided (owner, 2026-10-12,
/// decision-23).
pub(crate) fn gated_arms(functions: &Map<String, Value>) -> BTreeMap<String, Vec<Arm>> {
    functions
        .iter()
        .filter(|(_, r)| {
            r["sdk_gates"]["differs"]
                .as_array()
                .is_some_and(|d| !d.is_empty())
        })
        .filter_map(|(nid, r)| {
            let arms: Vec<Arm> = r["sdk_gates"]["arms"]
                .as_array()?
                .iter()
                .map(|a| (sdk_bound(&a["sdk"]["from"]), sdk_bound(&a["sdk"]["below"])))
                .collect();
            (!arms.is_empty()).then(|| (nid.clone(), arms))
        })
        .collect()
}

/// The SDK of each caller image `labels` names, by its label: read from its process param
/// ([`crate::gates::process_param_sdk`]), `None` where it has none or cannot be read. The layout
/// read is PS4's (libkernel's at 11.00): on another platform no caller's SDK is read, every one is
/// `None`, and [`apply_other_arms`] says why (decision-20, ATL-66.3).
pub(crate) fn image_sdks(
    corpus: &crate::ceilings::Corpus,
    labels: &BTreeSet<&str>,
) -> BTreeMap<String, Option<u32>> {
    let read = corpus.platform == atlas_image::sce::Platform::Ps4;
    corpus
        .images
        .iter()
        .filter_map(|path| {
            let label = corpus.label(path);
            labels.contains(label.as_str()).then(|| {
                let sdk = read
                    .then(|| std::fs::read(path).ok())
                    .flatten()
                    .and_then(|raw| atlas_image::sce::unwrap_self(raw).ok())
                    .and_then(|elf| crate::gates::process_param_sdk(&elf));
                (label, sdk)
            })
        })
        .collect()
}

/// The sites of a sweep, those at a gated function divided by the arm their image's SDK selects.
pub(crate) struct Split {
    /// Every site of an ungated function, and at a gated one those of its declared (newest) arm.
    pub declared: Vec<crate::ceilings::Site>,
    /// Per gated function, each arm below the declared one with its sites, lowest first.
    pub arms: BTreeMap<String, Vec<(Arm, Vec<crate::ceilings::Site>)>>,
    /// Per gated function, the sites whose image has no process param.
    pub none: BTreeMap<String, Vec<crate::ceilings::Site>>,
}

/// The labels of the images holding a site of a gated function: those whose SDK a split reads.
pub(crate) fn gated_images<'s>(
    sites: &'s [crate::ceilings::Site],
    gated: &BTreeMap<String, Vec<Arm>>,
) -> BTreeSet<&'s str> {
    sites
        .iter()
        .filter(|s| gated.contains_key(&s.nid))
        .map(|s| s.image.as_str())
        .collect()
}

/// `sites` divided by arm; `sdks` holds the SDK of every image [`gated_images`] names.
pub(crate) fn split_by_arm(
    sites: &[crate::ceilings::Site],
    gated: &BTreeMap<String, Vec<Arm>>,
    sdks: &BTreeMap<String, Option<u32>>,
) -> Split {
    let mut split = Split {
        declared: Vec::new(),
        arms: gated
            .iter()
            .map(|(nid, arms)| {
                let below = arms[..arms.len().saturating_sub(1)]
                    .iter()
                    .map(|a| (*a, Vec::new()))
                    .collect();
                (nid.clone(), below)
            })
            .collect(),
        none: BTreeMap::new(),
    };
    for site in sites {
        let Some(arms) = gated.get(&site.nid) else {
            split.declared.push(site.clone());
            continue;
        };
        let Some(v) = sdks.get(&site.image).copied().flatten() else {
            split
                .none
                .entry(site.nid.clone())
                .or_default()
                .push(site.clone());
            continue;
        };
        let i = arms
            .iter()
            .position(|a| a.0.is_none_or(|f| v >= f) && a.1.is_none_or(|b| v < b));
        match i {
            Some(i) if i + 1 < arms.len() => {
                if let Some(arm) = split.arms.get_mut(&site.nid).and_then(|a| a.get_mut(i)) {
                    arm.1.push(site.clone());
                }
            }
            _ => split.declared.push(site.clone()),
        }
    }
    split
}

/// Each gated function's arms below the declared one, with their own callers and ceiling, and the
/// sites that count toward no arm (ps4-abi ABI-121).
pub(crate) fn apply_other_arms(
    functions: &mut Map<String, Value>,
    split: &Split,
    corpus: &crate::ceilings::Corpus,
) {
    for (nid, arms) in &split.arms {
        let declared = split.declared.iter().any(|s| &s.nid == nid);
        let any = declared
            || split.none.contains_key(nid)
            || arms.iter().any(|(_, sites)| !sites.is_empty());
        let Some(record) = functions.get_mut(nid).filter(|_| any) else {
            continue;
        };
        if !declared {
            record["not_established"]["ceiling"] = json!(format!(
                "SDK-gated (sdk_gates): no call site of {} is in an image whose SDK selects the \
                 declared arm, so nothing bounds the declared arm's arity from above; the other \
                 sites are under sdk_arms",
                corpus.name
            ));
        }
        let mut out = Vec::new();
        for (arm, sites) in arms {
            let mut stub = json!({"not_established": {}, "assumptions": {}});
            if record["arity"]["floor"].is_object() {
                stub["arity"] = json!({"floor": record["arity"]["floor"]});
            }
            let mut temp = Map::from_iter([(nid.clone(), stub)]);
            apply_ceilings(&mut temp, sites, corpus);
            let t = &temp[nid.as_str()];
            out.push(json!({
                "sdk": arm_key(*arm),
                "callers": sites.iter().map(|s| s.id()).collect::<Vec<_>>(),
                "ceiling": t["arity"]["ceiling"],
                "not_established": t["not_established"]["ceiling"],
            }));
        }
        let none: Vec<String> = split
            .none
            .get(nid)
            .into_iter()
            .flatten()
            .map(|s| s.id())
            .collect();
        record["sdk_arms"] = json!({
            "arms": out,
            "no_arm": none,
            "method": M_ARM_CALLERS,
            "assumes": A_ARM_CALLERS,
            "task": TASK_CALLER_SDK,
        });
        if !none.is_empty() && corpus.platform != atlas_image::sce::Platform::Ps4 {
            record["not_established"]["sdk_arm"] = json!(format!(
                "{} call site(s) of {} count toward no SDK arm of this gated function and bound \
                 nothing here (decision-29 §5): where a {} process param holds the SDK its image \
                 was built with is not read (the layout read is PS4's, and which word of {}'s \
                 param is the SDK is not established, decision-20): sdk_arms.no_arm",
                none.len(),
                corpus.name,
                corpus.platform.name().to_uppercase(),
                corpus.platform.name().to_uppercase()
            ));
        } else if !none.is_empty() {
            record["not_established"]["sdk_arm"] = json!(format!(
                "{} call site(s) of {} are in images with no process param (a module has none), so \
                 they count toward no SDK arm of this gated function and bound nothing here \
                 (decision-29 §5): sdk_arms.no_arm",
                none.len(),
                corpus.name
            ));
        }
    }
}
