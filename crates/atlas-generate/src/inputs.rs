// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the generator reads beside a library's measured file: the caller corpora
//! (`measured/callers/<id>/<lib>.json`, decision-10) and the console's runs under `hardware/`
//! (decision-9, -26), read for display. ⚠ Nothing here checks a run the way the klog ingest does;
//! that is atlas-measure's. The run readers both need are atlas-shared's `runs` (decision-3).

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Every corpus file for `library` under `measured_dir/callers/`, read, in path order.
pub fn read_corpora(measured_dir: &Path, library: &str) -> Result<Vec<Value>, String> {
    let dir = measured_dir.join("callers");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path().join(format!("{library}.json")))
        .filter(|p| p.is_file())
        .collect();
    paths.sort();
    for path in paths {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push(serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?);
    }
    Ok(out)
}

// How a run lies under `hardware/`, every run found there, and what a run called: atlas-shared's
// (decision-3), which atlas-measure's klog ingest reads the runs by.
pub use atlas_shared::runs::{run_calls, run_ids, RunCall, RUN_DIR_SCHEMA, RUN_RECORD, RUN_SCHEMA};
