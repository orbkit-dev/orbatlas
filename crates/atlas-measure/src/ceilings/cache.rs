// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The sweep's cache: an image's sites keyed by its bytes and the measuring digest, written and read back.

use super::*;

/// Everything that decides an image's result: the measuring code and the emulator it runs on, the
/// library and the NIDs asked about, the image's own bytes, and the probe's configuration, all of
/// it, so a field added to [`ProbeConfig`] enters the key without anyone remembering to (ps4-abi ABI-99).
/// A change to any of them is a different key, so an entry written under another is never read.
pub(super) fn cache_key(
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    image_sha: &str,
    image_name: &str,
) -> String {
    // The name is in the key because a site carries it: the same bytes under another path are
    // another site.
    let material = format!(
        "ps4-abi sweep 16\n{}\n{}\n{library}\n{}\n{image_sha}\n{image_name}\n{base:?}",
        crate::ingest::MEASURING_DIGEST,
        atlas_probe::report::X86JIT_REVISION,
        targets.iter().cloned().collect::<Vec<_>>().join(","),
    );
    atlas_shared::sha256(material.as_bytes())
}

pub(super) fn site_to_json(s: &Site) -> serde_json::Value {
    let mode = |m: Option<(usize, usize)>| m.map(|(a, b)| serde_json::json!([a, b]));
    serde_json::json!({
        "nid": s.nid, "image": s.image, "image_sha256": s.image_sha256, "function": s.function,
        "at": s.at, "modes": [mode(s.modes[0]), mode(s.modes[1])], "float_modes": s.float_modes, "stack_modes": s.stack_modes,
        "first_call": s.first_call, "planted": s.planted,
        "detail": s.detail.as_ref().map(detail_to_json),
        "shared": s.shared.iter().map(|x| serde_json::json!([x.position, x.nid, x.other_position, x.other_at, x.region])).collect::<Vec<_>>(),
        "neighbours": s.neighbours.as_ref().map(|n| serde_json::json!([n.before, n.after])),
        "constants": s.constants.iter().map(|c| serde_json::json!([c.position, c.value, c.bits, c.load])).collect::<Vec<_>>(),
        "compared": s.compared.as_ref().map(compared_to_json),
    })
}

/// What `measured/` records of a corpus's incomplete relocations (ps4-abi ABI-95): every image whose
/// relocations the sandbox does not all apply, and what the sweep did with it.
pub fn incomplete_record(incomplete: &[Incomplete]) -> serde_json::Value {
    serde_json::json!({
        "task": "ABI-95",
        "method": "each caller image's relocations applied as atlas-probe applies them; a relocation of \
                   a type it does not apply, or of one it applies that lands nowhere (a symbol past \
                   its import region, or a target nothing maps), leaves the file's bytes where a \
                   loader would have written a word, and every run watches reads of those words",
        "rule": "an image with a relocation applied nowhere is not run; in one whose other \
                 relocations are all applied, a call site is left out when a run its readings come \
                 from read an unapplied relocation's word, and every other site counts",
        "images": incomplete.iter().map(incomplete_to_json).collect::<Vec<_>>(),
    })
}

/// An image's incomplete relocations, as `measured/` and the cache write them (ps4-abi ABI-95).
pub fn incomplete_to_json(i: &Incomplete) -> serde_json::Value {
    serde_json::json!({
        "image": i.image,
        "image_sha256": i.image_sha256,
        "not_applied_by_type": i.unsupported.iter().map(|(t, n)| (t.to_string(), serde_json::json!(n))).collect::<serde_json::Map<_, _>>(),
        "applied_nowhere": i.nowhere,
        "refused": i.refused,
        "excluded_sites": i.excluded.iter().map(|e| serde_json::json!({
            "site": e.site,
            "nid": e.nid,
            "read": e.read.iter().map(|a| format!("{a:#x}")).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

pub(super) fn incomplete_from_json(v: &serde_json::Value) -> Option<Incomplete> {
    Some(Incomplete {
        image: v["image"].as_str()?.to_string(),
        image_sha256: v["image_sha256"].as_str()?.to_string(),
        unsupported: v["not_applied_by_type"]
            .as_object()?
            .iter()
            .map(|(t, n)| Some((t.parse().ok()?, n.as_u64()? as usize)))
            .collect::<Option<_>>()?,
        nowhere: v["applied_nowhere"].as_u64()? as usize,
        refused: v["refused"].as_bool()?,
        excluded: v["excluded_sites"]
            .as_array()?
            .iter()
            .map(|e| {
                Some(Excluded {
                    site: e["site"].as_str()?.to_string(),
                    nid: e["nid"].as_str()?.to_string(),
                    read: e["read"]
                        .as_array()?
                        .iter()
                        .map(hex_u64)
                        .collect::<Option<_>>()?,
                })
            })
            .collect::<Option<_>>()?,
    })
}

pub(super) fn image_to_json(r: &ImageSweep) -> serde_json::Value {
    serde_json::json!({
        "sites": r.sites.iter().map(site_to_json).collect::<Vec<_>>(),
        "incomplete": r.incomplete.as_ref().map(incomplete_to_json),
    })
}

pub(super) fn image_from_json(v: &serde_json::Value) -> Option<ImageSweep> {
    Some(ImageSweep {
        sites: v["sites"]
            .as_array()?
            .iter()
            .map(site_from_json)
            .collect::<Option<_>>()?,
        incomplete: match &v["incomplete"] {
            serde_json::Value::Null => None,
            i => Some(incomplete_from_json(i)?),
        },
    })
}

pub(super) fn site_from_json(v: &serde_json::Value) -> Option<Site> {
    let mode = |m: &serde_json::Value| -> Option<Option<(usize, usize)>> {
        if m.is_null() {
            return Some(None);
        }
        Some(Some((m[0].as_u64()? as usize, m[1].as_u64()? as usize)))
    };
    let float_mode = |m: &serde_json::Value| -> Option<Option<usize>> {
        if m.is_null() {
            return Some(None);
        }
        Some(Some(m.as_u64()? as usize))
    };
    Some(Site {
        nid: v["nid"].as_str()?.to_string(),
        image: v["image"].as_str()?.to_string(),
        image_sha256: v["image_sha256"].as_str()?.to_string(),
        function: v["function"].as_u64()?,
        at: v["at"].as_u64()?,
        modes: [mode(&v["modes"][0])?, mode(&v["modes"][1])?],
        float_modes: [
            float_mode(&v["float_modes"][0])?,
            float_mode(&v["float_modes"][1])?,
        ],
        stack_modes: [
            float_mode(&v["stack_modes"][0])?,
            float_mode(&v["stack_modes"][1])?,
        ],
        first_call: v["first_call"].as_bool()?,
        planted: match &v["planted"] {
            serde_json::Value::Null => None,
            p => Some(p.as_str()?.to_string()),
        },
        detail: match &v["detail"] {
            serde_json::Value::Null => None,
            d => Some(detail_from_json(d)?),
        },
        shared: v["shared"]
            .as_array()?
            .iter()
            .map(|x| {
                Some(Shared {
                    position: u8::try_from(x[0].as_u64()?).ok()?,
                    nid: x[1].as_str()?.to_string(),
                    other_position: u8::try_from(x[2].as_u64()?).ok()?,
                    other_at: x[3].as_u64()?,
                    region: x[4].as_str()?.to_string(),
                })
            })
            .collect::<Option<Vec<_>>>()?,
        neighbours: match &v["neighbours"] {
            serde_json::Value::Null => None,
            n => {
                let list = |side: &serde_json::Value| {
                    side.as_array()?
                        .iter()
                        .map(|x| x.as_str().map(str::to_string))
                        .collect::<Option<Vec<_>>>()
                };
                Some(Neighbours {
                    before: list(&n[0])?,
                    after: list(&n[1])?,
                })
            }
        },
        constants: v["constants"]
            .as_array()?
            .iter()
            .map(|c| {
                Some(CallConstant {
                    position: u8::try_from(c[0].as_u64()?).ok()?,
                    value: c[1].as_u64()?,
                    bits: u8::try_from(c[2].as_u64()?).ok()?,
                    load: c[3].as_u64()?,
                })
            })
            .collect::<Option<Vec<_>>>()?,
        compared: match &v["compared"] {
            serde_json::Value::Null => None,
            c => Some(compared_from_json(c)?),
        },
    })
}

/// An image's sites from the cache when an entry for exactly this input exists, else computed and
/// written there at once. An unreadable entry is recomputed, never trusted; a failure is not kept.
pub(super) fn cached_image(
    corpus: &Corpus,
    library: &str,
    targets: &BTreeSet<String>,
    base: &ProbeConfig,
    path: &Path,
) -> (Result<ImageSweep, String>, bool) {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return (Err(e.to_string()), false),
    };
    // ⚠ A panic in one image — a defect in the probe, found by some function nobody has run
    // before — is that image's reported failure, never a lost worker and a hung sweep.
    let measure = || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sweep_image(
                library,
                targets,
                base,
                corpus.platform,
                &corpus.label(path),
                &bytes,
            )
        }))
        .unwrap_or_else(|p| {
            let why = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Err(format!("the probe panicked: {why}"))
        })
    };
    let Some(dir) = &corpus.cache else {
        return (measure(), false);
    };
    let key = cache_key(
        library,
        targets,
        base,
        &atlas_shared::sha256(&bytes),
        &corpus.label(path),
    );
    let file = dir.join(format!("{key}.json"));
    if let Some(found) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| image_from_json(&v))
    {
        return (Ok(found), true);
    }
    let found = measure();
    if let Ok(found) = &found {
        let text = image_to_json(found).to_string();
        let tmp = dir.join(format!("{key}.tmp{}", std::process::id()));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    }
    (found, false)
}
