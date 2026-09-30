// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Roots (decision-29 §0, §1): `measured/` is PS4 at the reference firmware, and a directory of the
//! same inner shape under it is another root — `firmware/<fw>/` for PS4 at another firmware, `ps5/`
//! for PS5. docs/measured-schema.md, "Roots".
//!
//! ⚠ A reader of one root never reads another: it takes the files directly in its root and the
//! directories `callers/` and `hardware/`, and nothing under [`NESTED`]. The few readers of several
//! roots together (`generate`, `check`, `progress`) declare from the newest and record the older
//! ones' differences (decision-29 §3), with what is below.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

/// The platforms a file may name (decision-29 §6b: PS5 beside PS4, and nothing else).
pub const PLATFORMS: &[&str] = &["ps4", "ps5"];

// What an absent `platform` means, the pending code of an entry an older version contradicts
// (decision-29 §2), and what a firmware looks like: the names check's, one copy.
pub use atlas_choices::measured::{is_firmware, DEFAULT_PLATFORM, DIFFERS};

/// The subdirectories of a root that hold other roots, which no single-root reader enters.
pub const NESTED: &[&str] = &["firmware", "ps5"];

/// Whether `s` is a platform a file may name.
pub fn is_platform(s: &str) -> bool {
    PLATFORMS.contains(&s)
}

// --- several roots of one platform (ABI-116) --------------------------------------------------------

/// `a` against `b` as firmwares, `<major>.<minor>` compared as numbers: 9.00 is older than 11.00.
pub fn compare(a: &str, b: &str) -> Ordering {
    let key = |s: &str| -> (u32, u32) {
        let (major, minor) = s.split_once('.').unwrap_or((s, ""));
        (major.parse().unwrap_or(0), minor.parse().unwrap_or(0))
    };
    key(a).cmp(&key(b)).then_with(|| a.cmp(b))
}

/// The names of the directories under `measured/firmware/`, sorted as firmwares.
pub fn firmware_dirs(measured: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(measured.join("firmware"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort_by(|a, b| compare(a, b));
    out
}

/// One root of a platform: the firmware it holds, where it lies, and how a header cites it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub firmware: String,
    pub dir: PathBuf,
    /// The reference root by its last component (`measured`), another by its path from the
    /// repository root (`measured/firmware/9.00`), as decision-29 §1 cites them.
    pub shown: String,
}

impl Root {
    /// How a header or a report names `<library>.json` in this root.
    pub fn file(&self, library: &str) -> String {
        format!("{}/{library}.json", self.shown)
    }
}

/// The roots of the platform whose reference root is `measured`, at firmware `reference`, oldest
/// first: `measured` itself and each `measured/firmware/<fw>/`. A directory there that does not name
/// a firmware, or names the reference's, is refused.
pub fn of_platform(measured: &Path, reference: &str) -> Result<Vec<Root>, String> {
    let shown = measured
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut roots = vec![Root {
        firmware: reference.to_string(),
        dir: measured.to_path_buf(),
        shown: shown.clone(),
    }];
    for fw in firmware_dirs(measured) {
        if !is_firmware(&fw) || fw == reference {
            return Err(format!(
                "{}: not a root of another firmware: a root is measured/firmware/<fw>/, <fw> a \
                 firmware other than the reference {reference}, e.g. 9.00 (decision-29 §1)",
                measured.join("firmware").join(&fw).display()
            ));
        }
        roots.push(Root {
            dir: measured.join("firmware").join(&fw),
            shown: format!("{shown}/firmware/{fw}"),
            firmware: fw,
        });
    }
    roots.sort_by(|a, b| compare(&a.firmware, &b.firmware));
    Ok(roots)
}

/// The roots of the platform whose reference root is `measured` (`measured/`, or `measured/ps5/`),
/// with that platform: PS4's reference firmware is decision-23's, another platform's the firmware
/// its own `<library>.json` names, since no row states one yet (decision-29 §6b).
pub fn of_platform_dir(measured: &Path, library: &str) -> Result<(String, Vec<Root>), String> {
    let platform = measured
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_platform(n))
        .unwrap_or(DEFAULT_PLATFORM)
        .to_string();
    let reference = if platform == DEFAULT_PLATFORM {
        crate::firmware::REFERENCE.to_string()
    } else {
        let doc = crate::generate::image_for(measured, library).map_err(|e| e.to_string())?;
        doc["image"]["firmware"]
            .as_str()
            .ok_or_else(|| {
                format!(
                    "{}/{library}.json: the image names no firmware",
                    measured.display()
                )
            })?
            .to_string()
    };
    Ok((platform, of_platform(measured, &reference)?))
}

/// A library's measurement in `root`, as the generator reads it, held to the root's firmware: a file
/// whose image says another firmware is in the wrong root. `None` where the root did not measure it.
pub fn measured_in(root: &Root, library: &str) -> Result<Option<Value>, String> {
    if !root.dir.join(format!("{library}.json")).is_file() {
        return Ok(None);
    }
    let doc = crate::generate::measured_for(&root.dir, library).map_err(|e| e.0)?;
    let firmware = doc["image"]["firmware"].as_str().unwrap_or("");
    if firmware != root.firmware {
        return Err(format!(
            "{}: the image is of firmware {firmware:?}, and this root holds {} (decision-29 §0)",
            root.file(library),
            root.firmware
        ));
    }
    Ok(Some(doc))
}

/// Every older root's measurement of `library`, as `(firmware, document)`, oldest first: the roots
/// before the last, which is the declared one.
pub fn older_measured(roots: &[Root], library: &str) -> Result<Vec<(String, Value)>, String> {
    let mut out = Vec::new();
    for root in roots.iter().take(roots.len().saturating_sub(1)) {
        if let Some(doc) = measured_in(root, library)? {
            out.push((root.firmware.clone(), doc));
        }
    }
    Ok(out)
}

/// What is compared of one function between two versions, and how a difference is worded: one
/// rule for two firmwares and for two images of one library (ABI-149), in [`atlas_choices::facts`].
pub use atlas_choices::facts::{differences, facts};

/// Lay over `newest` — the declared version's measurement, at `firmware` — what `older` roots show of
/// each function (decision-29 §3), as `functions.<nid>.versions`: `since`, the lowest firmware that
/// exports it, and `absent_in`, where an older root lacks it; and `differs`, each fact an older root
/// measured otherwise. `ps4libdoc` is ps4libdoc's range per NID, where known. A function every
/// version agrees on is left as it was, so a single root lays nothing over.
pub fn overlay_versions(
    newest: &mut Value,
    firmware: &str,
    older: &[(String, Value)],
    ps4libdoc: Option<&BTreeMap<String, Option<String>>>,
) {
    let Some(functions) = newest["functions"].as_object_mut() else {
        return;
    };
    for (nid, record) in functions.iter_mut() {
        let mut present = vec![firmware.to_string()];
        let mut absent = Vec::new();
        let mut differs = Vec::new();
        let here = facts(record);
        for (fw, doc) in older {
            let Some(old) = doc["functions"].get(nid) else {
                absent.push(fw.clone());
                continue;
            };
            present.push(fw.clone());
            for what in differences(&here, &facts(old)) {
                differs.push(json!({"firmware": fw, "what": what}));
            }
        }
        if absent.is_empty() && differs.is_empty() {
            continue;
        }
        let mut versions = Map::new();
        if !absent.is_empty() {
            present.sort_by(|a, b| compare(a, b));
            versions.insert("since".into(), json!(present[0]));
            versions.insert("absent_in".into(), json!(absent));
            if let Some(known) = ps4libdoc {
                let range = known.get(nid).cloned().flatten();
                versions.insert(
                    "ps4libdoc".into(),
                    json!(range.unwrap_or_else(|| "not in the dumps".into())),
                );
            }
        }
        if !differs.is_empty() {
            versions.insert("differs".into(), Value::Array(differs));
        }
        record["versions"] = Value::Object(versions);
    }
}

/// The comment lines a declaration carries for what `versions` records (decision-29 §3): none when
/// every version agrees.
pub fn version_lines(record: &Value) -> Vec<String> {
    let v = &record["versions"];
    let mut out = Vec::new();
    if let Some(since) = v["since"].as_str() {
        let libdoc = match v["ps4libdoc"].as_str() {
            Some(r) => format!("; ps4libdoc: {r}"),
            None => String::new(),
        };
        out.push(format!("/* available since {since} (measured){libdoc} */"));
    }
    for d in v["differs"].as_array().into_iter().flatten() {
        out.push(format!(
            "/* differs in firmware {}: {} */",
            d["firmware"].as_str().unwrap_or("?"),
            d["what"].as_str().unwrap_or("?")
        ));
    }
    out.extend(
        image_lines(record)
            .into_iter()
            .map(|l| format!("/* {l} */")),
    );
    out
}

/// What each other image of the library shows of `record` (ABI-149), a sentence each: the same, what
/// differs, absent there, or only there. Empty for a library of one image.
pub fn image_lines(record: &Value) -> Vec<String> {
    use crate::images::Verdict;
    let mut out = Vec::new();
    if let Some(image) = crate::images::only_in(record) {
        out.push(format!(
            "only in {image}: measured there; the library's base image does not export it"
        ));
    }
    for (image, verdict) in crate::images::verdicts(record) {
        match verdict {
            Verdict::Same => out.push(format!(
                "the same in {image}: every fact both images measured agrees"
            )),
            Verdict::Absent => out.push(format!("not in {image}")),
            Verdict::Differs(what) => {
                out.extend(what.iter().map(|w| format!("differs in {image}: {w}")))
            }
        }
    }
    out
}

/// The system image function `nid` of `measured` is only in, if it is only in one (ABI-154), by the
/// role [`crate::images::role`] reads. Such a
/// function resolves only in a process that loads that image, and is declared in its own header,
/// never in the base image's: the one rule the headers, manuals, site and progress ask.
pub fn system_image<'m>(measured: &'m Value, nid: &str) -> Option<&'m str> {
    crate::images::only_in(&measured["functions"][nid])
        .filter(|image| crate::images::role(measured, image) == crate::images::Role::System)
}

/// The header that declares a system image's own functions, as `#include` names it:
/// `orbis/<stem>.h` (`libkernel_sys.sprx` → `orbis/libkernel_sys.h`).
pub fn system_header(image: &str) -> String {
    format!("orbis/{}.h", stem(image))
}

/// An image's file name without its extension.
pub fn stem(image: &str) -> &str {
    image.rsplit_once('.').map_or(image, |(s, _)| s)
}

/// What a header, a page and the site say of a function only `image`, a system image, exports.
pub fn system_only_text(image: &str) -> String {
    format!(
        "system processes only: it resolves only in a process that loads {image} (a system \
         process, or an app given root), never in an app's"
    )
}
