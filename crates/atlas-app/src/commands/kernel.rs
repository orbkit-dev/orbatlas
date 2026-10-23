// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `kernel --syscall` (ATL-102): measured syscall sites and the importers' sites read on demand.
//! Nothing is written. Upward direct calls stop at exports, roots, cycles, or eight edges.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_format::{image_kernel, layout};
use atlas_image::callsites::{Class, Image};
use atlas_project::Store;
use serde_json::Value;

use super::{Io, Locator};

pub const CALLER_DEPTH: usize = 8;

fn entries<'a>(v: &'a Value, section: &str, key: &str) -> &'a [Value] {
    v[section][key].as_array().map_or(&[], Vec::as_slice)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("?")
}

struct Record {
    doc: Value,
}

fn personal_names(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc = atlas_choices::names::read(&s).map_err(|e| format!("{}: {e:?}", path.display()))?;
    Ok(doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f["function"].as_str())
        .map(|n| (atlas_shared::nid(n), n.to_string()))
        .collect())
}

fn records(root: &Path, platform: &str) -> Result<(Vec<Record>, BTreeMap<String, String>), String> {
    let measured = layout::root(&root.join("measured"), platform);
    if !measured.is_dir() {
        return Err(format!("{}: no measurements", measured.display()));
    }
    let mut global: BTreeMap<String, String> =
        atlas_external::ps4libdoc::known_names("", "", &root.join("external/ps4libdoc"))?
            .into_iter()
            .map(|(id, k)| (id, k.name))
            .collect();
    let names_dir = root.join("names").join(platform);
    match std::fs::read_dir(&names_dir) {
        Ok(entries) => {
            let mut paths = entries
                .map(|e| e.map(|e| e.path()))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            paths.sort();
            for path in paths
                .into_iter()
                .filter(|p| p.extension().is_some_and(|e| e == "yaml"))
            {
                global.extend(personal_names(&path)?);
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", names_dir.display())),
    }
    let mut out = Vec::new();
    for library in layout::libraries(&measured) {
        let doc = layout::read(&measured, &library)?;
        let names = atlas_external::ps4libdoc::known_names_of(
            &library,
            &doc,
            &root.join("external/ps4libdoc"),
        )?;
        for (id, name) in names {
            global.entry(id).or_insert(name.name);
        }
        out.push(Record { doc });
    }
    for image in image_kernel::images(&measured) {
        out.push(Record {
            doc: image_kernel::read(&image_kernel::dir(&measured, &image))?,
        });
    }
    // Several libraries can measure the same image. Keep differing records visible: in
    // particular, never hide contradictory import counts behind a matching image hash.
    let mut seen = BTreeSet::new();
    out.retain(|r| {
        seen.insert(atlas_shared::sha256(
            &serde_json::to_vec(&r.doc["kernel"]).expect("JSON value"),
        ))
    });
    Ok((out, global))
}

fn named(nids: &Value, names: &BTreeMap<String, String>) -> String {
    nids.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|n| {
            names
                .get(n)
                .map_or_else(|| n.to_string(), |name| format!("{n} ({name})"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Every direct caller, including the stopping reason. References are not direct callers.
fn callers(
    image: &Image<'_>,
    exports: &BTreeSet<u64>,
    function: u64,
    path: &mut BTreeSet<u64>,
    depth: usize,
    out: &mut Vec<String>,
) {
    let indent = "  ".repeat(depth + 2);
    let reason = if exports.contains(&function) {
        Some("export")
    } else if path.contains(&function) {
        Some("cycle")
    } else if depth == CALLER_DEPTH {
        Some("depth limit")
    } else {
        None
    };
    if let Some(reason) = reason {
        out.push(format!("{indent}fn_{function:x}: {reason}"));
        return;
    }
    let (_, direct) = image.sites_and_direct(&BTreeSet::new(), &BTreeSet::from([function]));
    let direct: Vec<_> = direct
        .into_iter()
        .filter(|s| matches!(s.class, Class::Call | Class::Tail))
        .collect();
    if direct.is_empty() {
        out.push(format!("{indent}fn_{function:x}: no direct callers"));
    }
    path.insert(function);
    for site in direct {
        out.push(format!(
            "{indent}caller {:#x} {} {}",
            site.at,
            site.class.name(),
            function_word(site.function)
        ));
        if let Some((start, _)) = site.function {
            callers(image, exports, start, path, depth + 1, out);
        }
    }
    path.remove(&function);
}

fn function_word(f: Option<(u64, u64)>) -> String {
    f.map_or_else(|| "function unknown".into(), |(s, _)| format!("fn_{s:x}"))
}

fn importer(
    store: &Store,
    manifest: &[atlas_project::store::Row],
    platform: &str,
    kernel: &Value,
    import: &Value,
) -> Result<Vec<String>, String> {
    let hash = text(kernel, "sha256");
    let prefix = format!("{platform}/firmware/");
    let row = manifest
        .iter()
        .find(|r| r.sha256 == hash && r.path.starts_with(&prefix))
        .ok_or_else(|| format!("no store image matching sha256 {hash}"))?;
    let path = store.root.join(&row.path);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if atlas_shared::sha256(&bytes) != hash {
        return Err(format!(
            "{}: sha256 differs from measured image",
            path.display()
        ));
    }
    let bytes = atlas_image::sce::unwrap_self(bytes)?;
    import_sites(&bytes, import)
}

/// Import positions, not symbol table indices, select the one measured (library, NID).
pub fn import_sites(bytes: &[u8], import: &Value) -> Result<Vec<String>, String> {
    let image = Image::parse(bytes)?;
    let wanted: BTreeSet<usize> = image
        .imports
        .iter()
        .enumerate()
        .filter(|(_, i)| {
            i.nid == text(import, "nid") && i.library.as_deref() == import["library"].as_str()
        })
        .map(|(p, _)| p)
        .collect();
    if wanted.is_empty() {
        return Err(format!(
            "measured import {} of {} is absent",
            text(import, "nid"),
            text(import, "library")
        ));
    }
    let sites = image.sites(&wanted);
    let exports = atlas_image::sce::SceImage::parse(bytes)
        .map_err(|e| e.to_string())?
        .exports
        .into_iter()
        .filter(|e| e.is_function)
        .map(|e| e.address)
        .collect();
    let mut out = Vec::new();
    let mut counts = BTreeMap::from([("call", 0u64), ("tail", 0), ("indirect", 0), ("ref", 0)]);
    for site in sites {
        *counts.get_mut(site.class.name()).expect("known class") += 1;
        out.push(format!(
            "  site {:#x} {} {}",
            site.at,
            site.class.name(),
            function_word(site.function)
        ));
        if let Some((start, _)) = site.function {
            callers(&image, &exports, start, &mut BTreeSet::new(), 0, &mut out);
        }
    }
    for (class, actual) in counts {
        let expected = import[class]
            .as_u64()
            .ok_or_else(|| format!("import has no {class} count"))?;
        out.push(format!(
            "  {class}: {actual} (measured {expected}){}",
            if actual == expected { "" } else { " MISMATCH" }
        ));
    }
    Ok(out)
}

/// The read-only report; faults leave the measured portion visible and are returned separately.
pub fn report(
    root: &Path,
    platform: &str,
    nr: u64,
    locator: &Locator,
) -> Result<(Vec<String>, Vec<String>), String> {
    if !atlas_shared::platforms::is_platform(platform) {
        return Err(format!("unknown platform {platform}"));
    }
    let (records, names) = records(root, platform)?;
    let mut out = vec![format!(
        "{platform} syscall {nr}; caller depth {CALLER_DEPTH}"
    )];
    let mut targets = BTreeSet::new();
    for r in &records {
        let k = &r.doc["kernel"];
        let image = text(k, "image");
        for stub in entries(k, "stubs", "found")
            .iter()
            .filter(|s| s["nr"].as_u64() == Some(nr))
        {
            out.push(format!(
                "stub {image} {} {}",
                text(stub, "address"),
                named(&stub["nids"], &names)
            ));
            for nid in stub["nids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                targets.insert(nid.to_string());
            }
        }
        for site in entries(k, "syscalls", "found").iter().filter(|s| {
            s["values"]
                .as_array()
                .is_some_and(|v| v.iter().any(|v| v["nr"].as_u64() == Some(nr)))
        }) {
            out.push(format!(
                "inline {image} {} function {}",
                text(site, "at"),
                text(site, "function")
            ));
        }
        for f in entries(k, "stub_calls", "functions") {
            for c in f["calls"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|c| c["nr"].as_u64() == Some(nr))
            {
                out.push(format!(
                    "stub call {image} {} function {} stub {}",
                    text(c, "at"),
                    text(f, "function"),
                    text(c, "stub")
                ));
            }
        }
    }
    let mut faults = Vec::new();
    let mut store = None;
    for r in &records {
        let k = &r.doc["kernel"];
        for i in entries(k, "imports", "found")
            .iter()
            .filter(|i| targets.contains(text(i, "nid")))
        {
            out.push(format!(
                "importer {} {} {}",
                text(k, "image"),
                text(i, "library"),
                text(i, "nid")
            ));
            let read = (|| {
                if store.is_none() {
                    let s = locator.locate().map_err(|e| e.to_string())?;
                    let rows = s.manifest().map_err(|e| e.to_string())?;
                    store = Some((s, rows));
                }
                let (s, rows) = store.as_ref().expect("located store");
                importer(s, rows, platform, k, i)
            })();
            match read {
                Ok(lines) => {
                    faults.extend(
                        lines
                            .iter()
                            .filter(|l| l.ends_with(" MISMATCH"))
                            .map(|l| format!("{} {}:{l}", text(k, "image"), text(i, "nid"))),
                    );
                    out.extend(lines);
                }
                Err(e) => faults.push(format!("{} {}: {e}", text(k, "image"), text(i, "nid"))),
            }
        }
    }
    Ok((out, faults))
}

/// 0 reported with matching counts, 1 an input unread or counts differ.
pub fn kernel(nr: u64, platform: Option<&str>, locator: &Locator, io: &mut Io<'_>) -> i32 {
    match report(Path::new("."), platform.unwrap_or("ps4"), nr, locator) {
        Ok((lines, faults)) => {
            for line in lines {
                io.out(&line);
            }
            for fault in &faults {
                io.err(&format!("FAILED  {fault}"));
            }
            i32::from(!faults.is_empty())
        }
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}
