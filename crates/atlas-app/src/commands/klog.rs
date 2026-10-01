// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `ingest-klog`: measured/hardware/ from the console's runs under hardware/, as ps4-abi's command of
//! that name wrote it (carried from its probe-cli at f6c51e4, ATL-7.9). 0 written or current, 1
//! failed, invalid or stale.

use std::path::{Path, PathBuf};

use super::Io;

/// What `ingest-klog` was asked; each path defaults to the data's layout under the working
/// directory.
#[derive(Debug, Clone, Default)]
pub struct IngestKlog {
    /// The runs, by default hardware/.
    pub hardware: Option<PathBuf>,
    /// The reference root's files, by default measured/hardware.
    pub out: Option<PathBuf>,
    pub external: Option<PathBuf>,
    /// The raw captures each klog is held to before anything is read.
    pub raw: Option<PathBuf>,
    pub check: bool,
}

/// `ingest-klog`: measured/hardware/ from the console's runs (ps4-abi decision-9), each run's row of
/// the firmware table deciding its root (ps4-abi decision-29 §6): the reference root's files go to
/// `out`, another row's to `<measured>/firmware/<fw>/hardware` beside it. Every file is validated;
/// a file no run gives any more is stale.
pub fn ingest_klog(k: &IngestKlog, io: &mut Io<'_>) -> i32 {
    let or = |p: &Option<PathBuf>, default: &str| p.clone().unwrap_or_else(|| default.into());
    let dir = or(&k.hardware, "hardware");
    let out = or(&k.out, "measured/hardware");
    let external = or(&k.external, "external/ps4libdoc");
    if let Some(raw) = &k.raw {
        match atlas_measure::hardware::verify_raw(&dir, raw) {
            Ok(n) => io.err(&format!("{n} klog(s) are what their raw capture holds")),
            Err(e) => {
                io.err(&format!("FAILED  {e}"));
                return 1;
            }
        }
    }
    let mut roots = match atlas_measure::hardware::ingest_roots(
        &dir,
        &external,
        atlas_format::firmware::ROWS,
    ) {
        Ok(roots) => roots,
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    };
    let measured = out.parent().map(Path::to_path_buf).unwrap_or_default();
    // Every root present on disk is held to what the runs give, so a root no run reaches is stale.
    roots.entry(String::new()).or_default();
    for fw in atlas_format::roots::firmware_dirs(&measured) {
        roots.entry(format!("firmware/{fw}")).or_default();
    }
    let mut bad = 0;
    for (root, files) in &roots {
        let (dir_out, firmware) = match root.strip_prefix("firmware/") {
            None => (out.clone(), atlas_format::conventions::REFERENCE),
            Some(fw) => (measured.join(root).join("hardware"), fw),
        };
        for (name, text) in files {
            let path = dir_out.join(name);
            let doc: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
            for f in atlas_format::validate::hardware::validate_at(&doc, firmware) {
                io.err(&format!(
                    "{}:{}: {}: {}",
                    path.display(),
                    f.at,
                    f.code,
                    f.message
                ));
                bad += 1;
            }
            if k.check {
                if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                    io.err(&format!("{}: not what the klogs give now", path.display()));
                    bad += 1;
                }
                continue;
            }
            if let Err(e) =
                std::fs::create_dir_all(&dir_out).and_then(|()| std::fs::write(&path, text))
            {
                io.err(&format!("{}: {e}", path.display()));
                return 1;
            }
        }
        for entry in std::fs::read_dir(&dir_out).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") && !files.contains_key(&name) {
                io.err(&format!(
                    "{}: no run gives this file",
                    entry.path().display()
                ));
                bad += 1;
            }
        }
        if !k.check && bad == 0 && (root.is_empty() || !files.is_empty()) {
            io.out(&format!("{}: {} file(s)", dir_out.display(), files.len()));
        }
    }
    i32::from(bad > 0)
}
