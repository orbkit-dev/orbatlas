// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `notes`: every function with a person's note in the project of the working directory, read only,
//! by the query the palette's "Functions with a note" asks (`Atlas::notes`, one path), on every
//! platform the project holds: per function its platform, library, name, whether it is ready, and
//! the note whole; `--json` the same as an array. The project is opened as the desktop opens it
//! and nothing is written. 0 read (a project with no note included), 1 the project not opened.

use std::path::Path;

use atlas_api::{Atlas, FunctionNote};

use super::{Io, Locator};
use crate::settings::{Settings, Unlocated};

/// What `notes` is asked.
pub struct Notes {
    /// Only this library's functions.
    pub library: Option<String>,
    /// The functions as a JSON array of atlas-api's `FunctionNote`.
    pub json: bool,
}

/// Every function with a note of the project at `dir`, on each platform it holds (the one it
/// opens on where it holds none yet), in the platforms' order.
pub fn read(
    dir: &Path,
    library: Option<&str>,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Vec<FunctionNote>, String> {
    let held: Vec<Option<String>> = match super::project::held_platforms(dir).as_slice() {
        [] => vec![None],
        held => held.iter().map(|(p, _)| Some(p.clone())).collect(),
    };
    let mut out = Vec::new();
    for platform in held {
        let opened =
            super::project::open_on(dir, None, platform.as_deref(), locator, settings.clone())?;
        let app = &opened.app;
        let notes = app
            .notes(app.revision(), library)
            .map_err(|r| r.to_string())?;
        out.extend(notes);
    }
    Ok(out)
}

/// The notes as `notes` prints them: a line per function (`ps4 libSceTiny sceTinyTakesPath
/// ready`), its note under it, each line indented; or the JSON array.
pub fn words(notes: &[FunctionNote], json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(notes).unwrap_or_default() + "\n";
    }
    if notes.is_empty() {
        return "no function has a note\n".into();
    }
    let mut out = String::new();
    for n in notes {
        let ready = if n.ready { "ready" } else { "not ready" };
        out.push_str(&format!(
            "{} {} {} {ready}\n",
            n.platform, n.function.library, n.name
        ));
        for line in n.note.lines() {
            out.push_str(&format!("    {line}\n"));
        }
    }
    out
}

/// `notes` over the project in the working directory.
pub fn notes(
    n: &Notes,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
    io: &mut Io<'_>,
) -> i32 {
    match read(Path::new("."), n.library.as_deref(), locator, settings) {
        Ok(notes) => {
            io.raw(&words(&notes, n.json));
            0
        }
        Err(e) => {
            io.err(&format!("REFUSED  {e}"));
            1
        }
    }
}
