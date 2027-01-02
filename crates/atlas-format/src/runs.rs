// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A console's runs as they lie under `hardware/` (ps4-abi decision-9, -26): every run's record and
//! where the files it names are, and what a run called, read for display. atlas-measure's klog
//! ingest reads the runs by [`manifests`] and holds each to its log; atlas-generate reads them for
//! display (decision-8).
//!
//! A PS4 run lies in `hardware/` itself and a PS5 run in `hardware/ps5/` (ps4-abi decision-29 §6), and
//! whoever reads runs says of which platform: a run of one never backs an entry of the other
//! (atl-107.120).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::conventions::DEFAULT_PLATFORM;
use atlas_shared::platforms::PLATFORMS;

/// A run's record's schemas: [`crate::schema`]'s, with every other schema's name.
pub use crate::schema::{RUN_DIR_SCHEMA, RUN_SCHEMA};
/// A directory run's record, and its cut log, by name inside `hardware/<run>/`.
pub const RUN_RECORD: &str = "run.json";
pub const RUN_LOG: &str = "run.klog";
/// What marks a line as the harness's own: its klog priority and prefix.
pub const MARK: &str = "<118>sce.";
/// [`MARK`] in the log of a PS5, which puts no tag before a program's line.
pub const UNTAGGED_MARK: &str = "sce.";
/// Everything after this on a line is the harness author's prose, never data.
pub const PROSE: &str = "   <- ";

/// How a run lies under `hardware/`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// `<run>.json` and the klog it names, beside it ([`RUN_SCHEMA`]).
    Flat,
    /// `<run>/run.json`, `<run>/run.klog` and the experiment's source ([`RUN_DIR_SCHEMA`]).
    Dir,
}

/// The directory of `platform`'s runs, where `hardware` is the project's: PS4's is that itself.
pub fn dir_of(hardware: &Path, platform: &str) -> PathBuf {
    match platform {
        DEFAULT_PLATFORM => hardware.to_path_buf(),
        other => hardware.join(other),
    }
}

/// [`dir_of`] as the repository names it: `hardware/`, `hardware/ps5/`.
pub fn shown_dir(platform: &str) -> String {
    match platform {
        DEFAULT_PLATFORM => "hardware/".into(),
        other => format!("hardware/{other}/"),
    }
}

/// A run's record: where it is, where the files it names are, and the id its place gives it.
pub struct Manifest {
    pub path: PathBuf,
    /// The directory the record's `log` and `source` are relative to.
    pub dir: PathBuf,
    pub id: String,
    pub layout: Layout,
    /// The platform whose runs lie where this one does.
    pub platform: &'static str,
}

impl Manifest {
    /// Where a file of the run lies, as the repository names it.
    pub fn shown(&self, file: &str) -> String {
        let dir = shown_dir(self.platform);
        match self.layout {
            Layout::Flat => format!("{dir}{file}"),
            Layout::Dir => format!("{dir}{}/{file}", self.id),
        }
    }
}

/// Every run under `hardware`, of every platform, in the order of their ids. An id is one run's: a
/// source cites a run by it alone, so two platforms with the same one are refused.
pub fn manifests(hardware: &Path) -> Result<Vec<Manifest>, String> {
    let mut out = Vec::new();
    for platform in PLATFORMS {
        out.extend(manifests_of(hardware, platform)?);
    }
    out.sort_by(|a, b| a.id.cmp(&b.id).then(a.path.cmp(&b.path)));
    let twice = out
        .windows(2)
        .find(|w| w[0].id == w[1].id && w[0].platform != w[1].platform);
    match twice {
        Some(w) => Err(format!(
            "{} and {}: a run's id is one run's, whatever its platform",
            w[0].path.display(),
            w[1].path.display()
        )),
        None => Ok(out),
    }
}

/// Every run of `platform` under `hardware`, flat or a directory, in the order of their ids. A
/// platform but PS4 may have no directory there, and then it has no runs.
pub fn manifests_of(hardware: &Path, platform: &'static str) -> Result<Vec<Manifest>, String> {
    let dir = &dir_of(hardware, platform);
    let mut out = Vec::new();
    if platform != DEFAULT_PLATFORM && !dir.exists() {
        return Ok(out);
    }
    let others = |name: &str| name != DEFAULT_PLATFORM && PLATFORMS.contains(&name);
    for path in std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
    {
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if path.extension().is_some_and(|x| x == "json") {
            out.push(Manifest {
                path,
                dir: dir.to_path_buf(),
                id,
                layout: Layout::Flat,
                platform,
            });
        } else if platform == DEFAULT_PLATFORM && others(&id) {
            continue;
        } else if path.join(RUN_RECORD).is_file() {
            let id = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            out.push(Manifest {
                path: path.join(RUN_RECORD),
                dir: path,
                id,
                layout: Layout::Dir,
                platform,
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id).then(a.path.cmp(&b.path)));
    Ok(out)
}

/// The platform of [`PLATFORMS`] that `platform` names.
fn stated(platform: &str) -> Option<&'static str> {
    PLATFORMS.iter().copied().find(|p| *p == platform)
}

/// The runs of `platform` under `hardware`, none where they cannot be read.
fn readable(hardware: &Path, platform: &str) -> Vec<Manifest> {
    stated(platform)
        .and_then(|p| manifests_of(hardware, p).ok())
        .unwrap_or_default()
}

/// The id of every run of `platform` recorded under `hardware` (`hardware/<run>.json` of [`RUN_SCHEMA`], or
/// `hardware/<run>/run.json` of [`RUN_DIR_SCHEMA`]), sorted: a run's id begins with its date, so the
/// last is the most recent. What a doc's source may cite (ps4-abi decision-24). A directory that cannot be
/// read has none.
pub fn run_ids(hardware: &Path, platform: &str) -> Vec<String> {
    let mut out: Vec<String> = readable(hardware, platform)
        .iter()
        .filter_map(|m| {
            let doc: Value = serde_json::from_str(&std::fs::read_to_string(&m.path).ok()?).ok()?;
            let schema = match m.layout {
                Layout::Flat => RUN_SCHEMA,
                Layout::Dir => RUN_DIR_SCHEMA,
            };
            doc["schema"]
                .as_str()
                .is_some_and(|s| crate::schema::accepts(s, schema))
                .then(|| doc["run"].as_str().map(str::to_string))
                .flatten()
        })
        .collect();
    out.sort();
    out
}

/// One tag of one run that called a function: what the workbench shows as the run's findings for it
/// (ps4-abi decision-26). Read for display: nothing here is checked the way atlas-measure's klog ingest checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunCall {
    pub run: String,
    pub tag: String,
    pub function: String,
    /// `None` where the record does not say (a directory run's call made without a table).
    pub library: Option<String>,
    /// `two-fills`, `read-extent-search`, or `call` for a call that measures nothing.
    pub method: String,
    pub task: Option<String>,
    /// The klog, as the repository names it.
    pub log: String,
    /// Each line of the tag: its number in the klog and its data, the author's prose cut off.
    pub lines: Vec<(usize, String)>,
}

/// Every tag of every run of `platform` under `hardware` whose record names the function it called: a flat run's
/// targets, a directory run's targets and calls. A run whose record or log cannot be read has none.
pub fn run_calls(hardware: &Path, platform: &str) -> Vec<RunCall> {
    let mut out = Vec::new();
    for m in readable(hardware, platform) {
        let Some(doc) = std::fs::read_to_string(&m.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            continue;
        };
        let Some(log) = doc["log"].as_str() else {
            continue;
        };
        let text = std::fs::read_to_string(m.dir.join(log)).unwrap_or_default();
        let lines = run_lines(&text);
        let sections: &[(&str, bool)] = match m.layout {
            Layout::Flat => &[("targets", true)],
            Layout::Dir => &[("targets", true), ("calls", false)],
        };
        for (section, measures) in sections {
            for (tag, t) in doc[*section].as_object().into_iter().flatten() {
                let Some(function) = t["function"].as_str() else {
                    continue;
                };
                out.push(RunCall {
                    run: m.id.clone(),
                    tag: tag.clone(),
                    function: function.to_string(),
                    library: t["library"].as_str().map(str::to_string),
                    method: if *measures {
                        t["method"].as_str().unwrap_or("").to_string()
                    } else {
                        "call".into()
                    },
                    task: t["task"].as_str().map(str::to_string),
                    log: m.shown(log),
                    lines: lines
                        .iter()
                        .filter(|(_, t, _)| t == tag)
                        .map(|(n, _, d)| (*n, d.clone()))
                        .collect(),
                });
            }
        }
    }
    out
}

/// What a line of a cut klog has after the harness's mark: `<tag> <data>`. A PS4's klog puts `<118>`
/// before the mark; a PS5's does not, and its line begins with it (atl-107.120).
pub fn harness_line(line: &str) -> Option<&str> {
    match line.split_once(MARK) {
        Some((_, body)) => Some(body),
        None => line.strip_prefix(UNTAGGED_MARK),
    }
}

/// Each line of a klog with the harness's mark as (line number, tag, data), the prose cut off. Lenient,
/// for display: atlas-measure's `hardware::parse` is what the ingest holds a klog to.
fn run_lines(text: &str) -> Vec<(usize, String, String)> {
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let body = harness_line(l)?;
            let (tag, data) = body.split_once(' ').unwrap_or((body, ""));
            let data = data.split(PROSE).next().unwrap_or("").trim();
            Some((i + 1, tag.to_string(), data.to_string()))
        })
        .collect()
}

/// A run's record, written by a person, with its `schema` named as orbatlas names it
/// ([`crate::schema::current`], ATL-9.3): the one value replaced in the text, every other byte kept.
/// `None` where it names orbatlas's schema already; refused where the text is not a record whose
/// schema is a string spelled once as `"schema": "<name>"`.
pub fn record_renamed(text: &str) -> Result<Option<String>, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let found = doc["schema"]
        .as_str()
        .ok_or_else(|| "no schema".to_string())?;
    let current = crate::schema::current(found);
    if current == found {
        return Ok(None);
    }
    let spelled = format!("\"schema\": \"{found}\"");
    if text.matches(&spelled).count() != 1 {
        return Err(format!("the schema is not spelled once as {spelled}"));
    }
    let out = text.replacen(&spelled, &format!("\"schema\": \"{current}\""), 1);
    let mut back: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    back["schema"] = Value::from(found);
    if back != doc {
        return Err("renaming the schema changed more than the schema".into());
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ATL-9.3: a record's schema renamed in its text, every other byte kept; one named by
    /// orbatlas is current. The controls: a schema spelled other than once, and a text that is no
    /// record, are refused.
    #[test]
    fn a_records_schema_is_renamed_and_nothing_else() {
        let text =
            "{\n  \"schema\": \"ps4-abi-hw-run/1\",\n  \"run\": \"r\"  ,\"note\": \"x\"\n}\n";
        let out = record_renamed(text).expect("renamed").expect("changed");
        assert_eq!(text.replace("ps4-abi-hw-run/1", RUN_SCHEMA), out);
        assert_eq!(Ok(None), record_renamed(&out));
        let twice = "{\"schema\": \"ps4-abi-hw-run/2\", \"note\": \"\\\"schema\\\": \\\"ps4-abi-hw-run/2\\\"\"}";
        assert!(
            record_renamed(twice).is_ok(),
            "an escaped quote is not the spelling"
        );
        let spaced = "{\"schema\" : \"ps4-abi-hw-run/2\"}";
        assert!(record_renamed(spaced).is_err());
        assert!(record_renamed("not json").is_err());
    }
}
