// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A console's runs as they lie under `hardware/` (ps4-abi decision-9, -26): every run's record and
//! where the files it names are, and what a run called, read for display. atlas-measure's klog
//! ingest reads the runs by [`manifests`] and holds each to its log; atlas-generate reads them for
//! display (decision-8).

use std::path::{Path, PathBuf};

use serde_json::Value;

/// A run's record's schemas: [`crate::schema`]'s, with every other schema's name.
pub use crate::schema::{RUN_DIR_SCHEMA, RUN_SCHEMA};
/// A directory run's record, and its cut log, by name inside `hardware/<run>/`.
pub const RUN_RECORD: &str = "run.json";
pub const RUN_LOG: &str = "run.klog";
/// What marks a line as the harness's own: its klog priority and prefix.
pub const MARK: &str = "<118>sce.";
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

/// A run's record: where it is, where the files it names are, and the id its place gives it.
pub struct Manifest {
    pub path: PathBuf,
    /// The directory the record's `log` and `source` are relative to.
    pub dir: PathBuf,
    pub id: String,
    pub layout: Layout,
}

impl Manifest {
    /// Where a file of the run lies, as the repository names it.
    pub fn shown(&self, file: &str) -> String {
        match self.layout {
            Layout::Flat => format!("hardware/{file}"),
            Layout::Dir => format!("hardware/{}/{file}", self.id),
        }
    }
}

/// Every run under `dir`, flat or a directory, in the order of their ids.
pub fn manifests(dir: &Path) -> Result<Vec<Manifest>, String> {
    let mut out = Vec::new();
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
            });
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
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id).then(a.path.cmp(&b.path)));
    Ok(out)
}

/// The id of every run recorded under `dir` (`hardware/<run>.json` of [`RUN_SCHEMA`], or
/// `hardware/<run>/run.json` of [`RUN_DIR_SCHEMA`]), sorted: a run's id begins with its date, so the
/// last is the most recent. What a doc's source may cite (ps4-abi decision-24). A directory that cannot be
/// read has none.
pub fn run_ids(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = manifests(dir)
        .unwrap_or_default()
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

/// Every tag of every run under `dir` whose record names the function it called: a flat run's
/// targets, a directory run's targets and calls. A run whose record or log cannot be read has none.
pub fn run_calls(dir: &Path) -> Vec<RunCall> {
    let mut out = Vec::new();
    for m in manifests(dir).unwrap_or_default() {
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

/// Each `<118>sce.<tag>` line of a klog as (line number, tag, data), the prose cut off. Lenient,
/// for display: atlas-measure's `hardware::parse` is what the ingest holds a klog to.
fn run_lines(text: &str) -> Vec<(usize, String, String)> {
    text.lines()
        .enumerate()
        .filter_map(|(i, l)| {
            let (_, body) = l.split_once(MARK)?;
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
