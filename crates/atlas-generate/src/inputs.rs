// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the generator reads beside a library's measured file: the caller corpora
//! (`measured/<platform>/callers/<id>/<lib>/`, ps4-abi decision-10, decision-26) and the console's runs under `hardware/`
//! (ps4-abi decision-9, -26), read for display. ⚠ Nothing here checks a run the way the klog ingest does;
//! that is atlas-measure's. The run readers both need are atlas-shared's `runs` (decision-3).

use std::path::Path;

use serde_json::Value;

/// What every caller corpus under `measured_dir/callers/` shows of `library`, each corpus's files
/// assembled (decision-26), in the corpora's order.
pub fn read_corpora(measured_dir: &Path, library: &str) -> Result<Vec<Value>, String> {
    atlas_format::layout::corpora_of(measured_dir, library)
        .iter()
        .map(|id| {
            atlas_format::layout::read_corpus(&atlas_format::layout::corpus_dir(
                measured_dir,
                id,
                library,
            ))
        })
        .collect()
}
