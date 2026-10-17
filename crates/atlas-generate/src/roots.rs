// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Roots (ps4-abi decision-29 §0, §1, decision-26): `measured/<platform>/` is a platform at its
//! reference firmware, and a directory of the same inner shape under it is another root —
//! `firmware/<fw>/` for the platform at another firmware. docs/measure.md, "The layout".
//!
//! ⚠ A reader of one root never reads another: it takes the libraries' directories directly in its
//! root and the directories `callers/` and `hardware/`, and nothing under [`NESTED`]. The few readers of several
//! roots together (`generate`, `check`, `progress`) declare from the newest and record the older
//! ones' differences (ps4-abi decision-29 §3), with what is below.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use atlas_format::measured::{read, Image, Versions};

// The platforms a file may name, firmwares compared and the other firmwares' roots, and what a
// firmware looks like: atlas-shared's (decision-3), which atlas-measure routes a console's run by.
use atlas_format::conventions::{is_firmware, DEFAULT_PLATFORM};
use atlas_format::roots::{compare, firmware_dirs};
use atlas_shared::platforms::is_platform;

/// The subdirectories of a root that hold other roots, which no single-root reader enters.
pub const NESTED: &[&str] = &["firmware"];

/// One root of a platform: the firmware it holds, where it lies, and how a header cites it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub firmware: String,
    pub dir: PathBuf,
    /// The reference root by its path from the repository root (`measured/ps4`), another by its
    /// path there too (`measured/ps4/firmware/9.00`), as ps4-abi decision-29 §1 cites them.
    pub shown: String,
}

impl Root {
    /// How a header or a report names `library`'s measurement in this root: its directory.
    pub fn file(&self, library: &str) -> String {
        format!("{}/{library}/", self.shown)
    }
}

/// The roots of the platform whose reference root is `measured`, at firmware `reference`, oldest
/// first: `measured` itself and each `measured/<platform>/firmware/<fw>/`. A directory there that does not name
/// a firmware, or names the reference's, is refused.
pub fn of_platform(measured: &Path, reference: &str) -> Result<Vec<Root>, String> {
    let shown = shown_dir(measured).unwrap_or_default();
    let mut roots = vec![Root {
        firmware: reference.to_string(),
        dir: measured.to_path_buf(),
        shown: shown.clone(),
    }];
    for fw in firmware_dirs(measured) {
        if !is_firmware(&fw) || fw == reference {
            return Err(format!(
                "{}: not a root of another firmware: a root is measured/<platform>/firmware/<fw>/, <fw> a \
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

/// How a header cites `dir`: its last component, with the one it is in where it is a platform's
/// (`measured/ps4`, `measured/ps5`, `names/ps5`, decision-20, decision-26). `None` for a path with no
/// last component.
pub fn shown_dir(dir: &Path) -> Option<String> {
    let last = dir.file_name()?.to_string_lossy().into_owned();
    let other = crate::platform::Target::of_platform(&last).is_some();
    match (other, dir.parent().and_then(Path::file_name)) {
        (true, Some(parent)) => Some(format!("{}/{last}", parent.to_string_lossy())),
        _ => Some(last),
    }
}

/// The roots of the platform whose reference root is `measured`, whatever platform it is
/// ([`crate::platform::Target::of_dir`]): PS4's at ps4-abi decision-23's firmware, another's at the
/// firmware its first measured library names ([`of_platform_dir`]). Another platform with nothing
/// measured has the one root, `measured` itself, at no firmware.
pub fn of_root(measured: &Path) -> Result<Vec<Root>, String> {
    if crate::platform::Target::of_dir(measured).is_reference() {
        return of_platform(measured, atlas_format::conventions::REFERENCE);
    }
    match crate::generate::measured_libraries(measured).first() {
        Some(library) => of_platform_dir(measured, library).map(|(_, roots)| roots),
        None => Ok(vec![Root {
            firmware: String::new(),
            dir: measured.to_path_buf(),
            shown: shown_dir(measured).unwrap_or_default(),
        }]),
    }
}

/// The roots of the platform whose reference root is `measured` (`measured/ps4/`, `measured/ps5/`),
/// with that platform: PS4's reference firmware is ps4-abi decision-23's, another platform's the firmware
/// its own measurement of `library` names, since no row states one yet (ps4-abi decision-29 §6b).
pub fn of_platform_dir(measured: &Path, library: &str) -> Result<(String, Vec<Root>), String> {
    let platform = measured
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| is_platform(n))
        .unwrap_or(DEFAULT_PLATFORM)
        .to_string();
    let reference = if platform == DEFAULT_PLATFORM {
        atlas_format::conventions::REFERENCE.to_string()
    } else {
        let doc = crate::generate::image_for(measured, library).map_err(|e| e.to_string())?;
        read::<Image>(&doc["image"])
            .and_then(|i| i.firmware)
            .ok_or_else(|| {
                format!(
                    "{}/{library}/: the image names no firmware",
                    measured.display()
                )
            })?
    };
    Ok((platform, of_platform(measured, &reference)?))
}

/// A library's measurement in `root`, as the generator reads it, held to the root's firmware: a file
/// whose image says another firmware is in the wrong root. `None` where the root did not measure it.
pub fn measured_in(root: &Root, library: &str) -> Result<Option<Value>, String> {
    if !atlas_format::layout::has_library(&root.dir, library) {
        return Ok(None);
    }
    let doc = crate::generate::measured_for(&root.dir, library).map_err(|e| e.0)?;
    let firmware = read::<Image>(&doc["image"])
        .and_then(|i| i.firmware)
        .unwrap_or_default();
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

// What is compared of one function between two versions, and how a difference is worded: one
// rule for two firmwares and for two images of one library (ps4-abi ABI-149), atlas_format::facts.
use atlas_format::facts::{differences, facts};

/// Lay over `newest` — the declared version's measurement, at `firmware` — what `older` roots show of
/// each function (ps4-abi decision-29 §3), as `functions.<nid>.versions`: `since`, the lowest firmware that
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

/// The comment lines a declaration carries for what `versions` records (ps4-abi decision-29 §3): none when
/// every version agrees.
pub fn version_lines(record: &Value) -> Vec<String> {
    let v = read::<Versions>(&record["versions"]).unwrap_or_default();
    let mut out = Vec::new();
    if let Some(since) = &v.since {
        let libdoc = match &v.ps4libdoc {
            Some(r) => format!("; ps4libdoc: {r}"),
            None => String::new(),
        };
        out.push(format!("/* available since {since} (measured){libdoc} */"));
    }
    for d in &v.differs {
        out.push(format!(
            "/* differs in firmware {}: {} */",
            d.firmware.as_deref().unwrap_or("?"),
            d.what.as_deref().unwrap_or("?")
        ));
    }
    out.extend(
        image_lines(record)
            .into_iter()
            .map(|l| format!("/* {l} */")),
    );
    out
}

/// What each other image of the library shows of `record` (ps4-abi ABI-149), a sentence each: the same, what
/// differs, absent there, or only there. Empty for a library of one image.
pub fn image_lines(record: &Value) -> Vec<String> {
    use atlas_format::images::Verdict;
    use atlas_format::measured::FunctionRecord;
    let record = record.function();
    let mut out = Vec::new();
    if let Some(image) = &record.only_in {
        out.push(format!(
            "only in {image}: measured there; the library's base image does not export it"
        ));
    }
    for (image, verdict) in atlas_format::images::verdicts(record.other_images.as_ref()) {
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

/// The system image function `nid` of `measured` is only in, if it is only in one (ps4-abi ABI-154), by the
/// role [`atlas_format::images::role`] reads. Such a
/// function resolves only in a process that loads that image, and is declared in its own header,
/// never in the base image's: the one rule the headers, manuals, site and progress ask.
pub fn system_image<'m>(measured: &'m Value, nid: &str) -> Option<&'m str> {
    measured["functions"][nid]["only_in"]
        .as_str()
        .filter(|image| {
            let other =
                read::<atlas_format::measured::OtherImage>(&measured["other_images"][image]);
            atlas_format::images::role(other.as_ref()) == atlas_format::images::Role::System
        })
}

/// The header that declares a system image's own functions, as `#include` names it:
/// `<tree>/<stem>.h` (`libkernel_sys.sprx` → `orbis/libkernel_sys.h` on PS4).
pub fn system_header(target: crate::platform::Target, image: &str) -> String {
    target.header(&format!("{}.h", stem(image)))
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
