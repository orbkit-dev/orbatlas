// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `ingest-klog`: measured/<platform>/hardware/ from the console's runs under hardware/, as ps4-abi's command of
//! that name wrote it (carried from its probe-cli at f6c51e4, ATL-7.9). 0 written or current, 1
//! failed, invalid or stale.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::Io;

/// What `ingest-klog` was asked; each path defaults to the data's layout under the working
/// directory.
#[derive(Debug, Clone, Default)]
pub struct IngestKlog {
    /// The runs, by default hardware/.
    pub hardware: Option<PathBuf>,
    /// The PS4 reference root's files, by default measured/ps4/hardware. Every other root's are
    /// beside it, below the same measured/, where a PS5 run's function is looked up too.
    pub out: Option<PathBuf>,
    pub external: Option<PathBuf>,
    /// The raw captures each klog is held to before anything is read, `<store>/hardware`. The module
    /// files a value was known from are held to the store beside them.
    pub raw: Option<PathBuf>,
    /// The raw captures each klog is cut from again, the user ids masked (decision-14), before it
    /// is held to them and read.
    pub cut_from: Option<PathBuf>,
    pub check: bool,
}

/// One file the runs give: its path below measured/ (`<platform>/hardware/<lib>.json` for a
/// platform's base firmware, `<platform>/firmware/<fw>/hardware/<lib>.json` for another row), its
/// text, and each fault validation finds.
#[derive(Debug, Clone)]
pub struct Given {
    pub rel: String,
    pub text: String,
    pub faults: Vec<String>,
}

/// Every file the console's runs under `hardware` give (ps4-abi decision-9), each run's row of the
/// firmware table deciding its root (ps4-abi decision-29 §6), each validated: what `ingest-klog`
/// writes and `measure --all` regenerates (one path). What a PS5 run called is held to the library
/// that `measured` has of PS5.
pub fn given(hardware: &Path, external: &Path, measured: &Path) -> Result<Vec<Given>, String> {
    let roots = atlas_measure::hardware::ingest_roots(
        hardware,
        external,
        measured,
        atlas_format::firmware::ROWS,
    )?;
    let mut out = Vec::new();
    for (root, files) in roots {
        for (name, text) in files {
            let doc: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            let faults =
                atlas_format::validate::hardware::validate_at(&doc, root.platform, root.firmware)
                    .into_iter()
                    .map(|f| format!("{}: {}: {}", f.at, f.code, f.message))
                    .collect();
            out.push(Given {
                rel: format!("{}/hardware/{name}", root.dir()),
                text,
                faults,
            });
        }
    }
    Ok(out)
}

/// Every directory of `measured` that holds a console's files, as its path below it: each
/// platform's `hardware` and, where there are any, its `firmware/<fw>/hardware`.
pub fn hardware_dirs(measured: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for platform in atlas_shared::platforms::PLATFORMS {
        out.push(format!("{platform}/hardware"));
        for fw in atlas_format::roots::firmware_dirs(&measured.join(platform)) {
            out.push(format!("{platform}/firmware/{fw}/hardware"));
        }
    }
    out
}

/// `ingest-klog`: measured/ from the console's runs ([`given`]): PS4's reference root's files go to
/// `out`, `<measured>/ps4/hardware`, and every other root's below the same `<measured>`. Every file is
/// validated; a file no run gives any more is stale.
pub fn ingest_klog(k: &IngestKlog, io: &mut Io<'_>) -> i32 {
    let or = |p: &Option<PathBuf>, default: &str| p.clone().unwrap_or_else(|| default.into());
    let dir = or(&k.hardware, "hardware");
    let out = or(&k.out, "measured/ps4/hardware");
    let external = or(&k.external, "external/ps4libdoc");
    if let Some(raw) = &k.cut_from {
        if k.check {
            io.err("FAILED  --cut-from writes the klogs: --check writes nothing");
            return 1;
        }
        match atlas_measure::hardware::cut_from_raw(&dir, raw) {
            Ok(n) => io.err(&format!(
                "{n} klog(s) cut from their raw capture, the user ids masked"
            )),
            Err(e) => {
                io.err(&format!("FAILED  {e}"));
                return 1;
            }
        }
    }
    if let Some(raw) = k.raw.as_ref().or(k.cut_from.as_ref()) {
        match atlas_measure::hardware::verify_raw(&dir, raw) {
            Ok(n) => io.err(&format!("{n} klog(s) are what their raw capture holds")),
            Err(e) => {
                io.err(&format!("FAILED  {e}"));
                return 1;
            }
        }
        match atlas_measure::hardware::without_raw(&dir) {
            Ok(runs) if runs.is_empty() => {}
            Ok(runs) => io.err(&format!(
                "{} klog(s) name no raw capture, so nothing holds them to what the console \
                 printed: {}",
                runs.len(),
                runs.join(", ")
            )),
            Err(e) => {
                io.err(&format!("FAILED  {e}"));
                return 1;
            }
        }
        let store = raw.parent().unwrap_or(Path::new(""));
        match atlas_measure::hardware::verify_images(&dir, store) {
            Ok(0) => {}
            Ok(n) => io.err(&format!("{n} value(s) are what their module file holds")),
            Err(e) => {
                io.err(&format!("FAILED  {e}"));
                return 1;
            }
        }
    }
    // `<measured>/ps4/hardware`: whoever names another directory for PS4's files has no place for
    // another platform's.
    let ps4 = atlas_format::conventions::DEFAULT_PLATFORM;
    let platform_dir = out.parent().map(Path::to_path_buf).unwrap_or_default();
    let whole = out.ends_with(Path::new(ps4).join("hardware"));
    let measured = match whole {
        true => platform_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default(),
        false => "measured".into(),
    };
    let given = match given(&dir, &external, &measured) {
        Ok(given) => given,
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    };
    let place = |rel: &str| -> Option<PathBuf> {
        match rel.strip_prefix(ps4).and_then(|r| r.strip_prefix('/')) {
            Some("hardware") => Some(out.clone()),
            Some(other) => Some(platform_dir.join(other)),
            None => whole.then(|| measured.join(rel)),
        }
    };
    // Every root present on disk is held to what the runs give, so a root no run reaches is stale.
    let mut roots: BTreeMap<PathBuf, BTreeMap<String, &Given>> = BTreeMap::new();
    roots.entry(out.clone()).or_default();
    for fw in atlas_format::roots::firmware_dirs(&platform_dir) {
        roots
            .entry(platform_dir.join("firmware").join(fw).join("hardware"))
            .or_default();
    }
    if whole {
        for rel in hardware_dirs(&measured) {
            roots.entry(place(&rel).unwrap_or_default()).or_default();
        }
    }
    for g in &given {
        let (sub, name) = g.rel.rsplit_once('/').unwrap_or(("", &g.rel));
        let Some(dir_out) = place(sub) else {
            io.err(&format!(
                "FAILED  {} is of another platform than {}: name <measured>/{ps4}/hardware, so \
                 that it has a place",
                g.rel,
                out.display()
            ));
            return 1;
        };
        roots
            .entry(dir_out)
            .or_default()
            .insert(name.to_string(), g);
    }
    let mut bad = 0;
    for (dir_out, files) in &roots {
        for (name, g) in files {
            let path = dir_out.join(name);
            for f in &g.faults {
                io.err(&format!("{}:{f}", path.display()));
                bad += 1;
            }
            if k.check {
                if std::fs::read_to_string(&path).ok().as_deref() != Some(g.text.as_str()) {
                    io.err(&format!("{}: not what the klogs give now", path.display()));
                    bad += 1;
                }
                continue;
            }
            if let Err(e) =
                std::fs::create_dir_all(dir_out).and_then(|()| std::fs::write(&path, &g.text))
            {
                io.err(&format!("{}: {e}", path.display()));
                return 1;
            }
        }
        for entry in std::fs::read_dir(dir_out).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") && !files.contains_key(&name) {
                io.err(&format!(
                    "{}: no run gives this file",
                    entry.path().display()
                ));
                bad += 1;
            }
        }
        if !k.check && bad == 0 && (*dir_out == out || !files.is_empty()) {
            io.out(&format!("{}: {} file(s)", dir_out.display(), files.len()));
        }
    }
    i32::from(bad > 0)
}
