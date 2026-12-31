// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The one block a generated header opens with (ATL-34): what it was generated from, read from the
//! data repository itself, so the same data gives the same header on every machine.
//!
//! ⚠ The orbatlas commit is the one the project file records (`orbatlas.toml`'s `[orbatlas] commit`,
//! the orbatlas the data was made with), never this build's: a build's own commit would change every
//! header with every commit of orbatlas, and the recorded outputs with it. orbabi.toml records the
//! orbatlas that generated a tree.

use super::*;
use atlas_external::program::Program;

/// What a header says it was generated from: the data repository's commit, whether the data differs
/// from it, and the orbatlas its project file records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stamp {
    /// `orbatlas.toml`'s `[orbatlas] commit`, where the data root has one.
    pub orbatlas: Option<String>,
    /// The data repository's `HEAD`, where the data root is the top of a git repository.
    pub orbdata: Option<String>,
    /// A data directory differs from `HEAD`, or a names file is edited and not saved.
    pub uncommitted: bool,
}

/// No stamp: what a header generated only for its refusals, or by [`header_text`], says.
pub static NO_STAMP: Stamp = Stamp {
    orbatlas: None,
    orbdata: None,
    uncommitted: false,
};

/// The data directories a header is generated from, where the project file names none.
const DATA: &[&str] = &["measured", "names", "external", "hardware"];

impl Stamp {
    /// The stamp of the data `names` is part of: names/'s parent, above a platform's subdirectory.
    pub fn of(names: NamesDir) -> Stamp {
        let target = crate::platform::Target::of_dir(names.dir);
        let dir = if target.is_reference() {
            names.dir
        } else {
            names.dir.parent().unwrap_or(names.dir)
        };
        let root = match dir.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => std::path::PathBuf::from("."),
        };
        let project: Option<toml::Table> = std::fs::read_to_string(root.join("orbatlas.toml"))
            .ok()
            .and_then(|t| t.parse().ok());
        let orbatlas = project
            .as_ref()
            .and_then(|p| p.get("orbatlas")?.get("commit")?.as_str())
            .map(str::to_string);
        let dirs: Vec<String> = project
            .as_ref()
            .and_then(|p| p.get("data")?.as_table().cloned())
            .map(|d| {
                d.values()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_else(|| DATA.iter().map(|d| d.to_string()).collect());
        let git = |args: &[&str]| -> Option<String> {
            let out = atlas_shared::git::git()
                .arg("-C")
                .arg(&root)
                .args(args)
                .answered()
                .ok()?;
            out.status
                .success()
                .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        // Only a root that is the top of its repository: a data directory inside another repository
        // (a test's, under target/) is not that repository's commit.
        let top = git(&["rev-parse", "--show-toplevel"]).map(std::path::PathBuf::from);
        let is_top = match (top.and_then(|t| t.canonicalize().ok()), root.canonicalize()) {
            (Some(t), Ok(r)) => t == r,
            _ => false,
        };
        let orbdata = is_top
            .then(|| git(&["rev-parse", "--verify", "HEAD"]))
            .flatten();
        let mut uncommitted = false;
        if orbdata.is_some() {
            let mut args = vec!["status", "--porcelain", "--"];
            args.extend(dirs.iter().map(String::as_str));
            uncommitted = git(&args).is_none_or(|s| !s.is_empty());
        }
        // An edit not saved is a change the save makes: the preview says what generate says after it.
        uncommitted |= names.edited.into_iter().flatten().any(|(library, text)| {
            std::fs::read_to_string(names.dir.join(format!("{library}.yaml")))
                .ok()
                .as_deref()
                != Some(text.as_str())
        });
        Stamp {
            orbatlas,
            orbdata,
            uncommitted,
        }
    }

    /// The data and the orbatlas that a file was generated from: what [`Self::line`] says before a
    /// measurement's own digest, and all that a file which holds no measurement says.
    pub fn made_from(&self) -> String {
        let data = match &self.orbdata {
            Some(c) if self.uncommitted => format!("orbdata {c} with uncommitted changes"),
            Some(c) => format!("orbdata {c}"),
            None => "orbdata at no commit (not the top of a git repository)".to_string(),
        };
        let by = match &self.orbatlas {
            Some(c) => format!("orbatlas {c}"),
            None => "an orbatlas no orbatlas.toml records".to_string(),
        };
        format!("generated by orbatlas from {data}, measured by {by}")
    }

    /// What the header's first line says it was generated from, with `measured`'s measuring digest
    /// (its `tools[]` entry for orbatlas).
    pub fn line(&self, measured: &Value) -> String {
        let digest = digest(measured).map_or_else(
            || "no measuring digest recorded".to_string(),
            |d| format!("measuring digest {d}"),
        );
        let with: Vec<String> = tools(measured)
            .into_iter()
            .filter(|t| t.name != "orbatlas")
            .map(|t| format!("{} {}", t.name, said(&t.revision)))
            .collect();
        let with = if with.is_empty() {
            String::new()
        } else {
            format!(" with {}", with.join(", "))
        };
        format!("{} at {digest}{with}", self.made_from())
    }
}

/// The measuring digest `measured` was made at: its orbatlas tool's revision, less `sha256:`.
pub(super) fn digest(measured: &Value) -> Option<String> {
    tools(measured)
        .into_iter()
        .find(|t| t.name == "orbatlas")
        .and_then(|t| t.revision)
        .map(|r| r.trim_start_matches("sha256:").to_string())
}

/// A header's first lines: its file and what it was generated from, wrapped, the comment opened.
pub(super) fn opening(file: &str, stamp: &Stamp, measured: &Value) -> Vec<String> {
    let mut out = wrap(
        &format!("include/{file} — {}.", stamp.line(measured)),
        104,
        " * ",
    );
    out[0] = format!("/*{}", &out[0][2..]);
    out
}

/// `paragraphs` as the block a header opens with, wrapped as [`banner`]'s and closed.
pub(crate) fn comment_lines(paragraphs: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for p in paragraphs {
        if !out.is_empty() {
            out.push(" *".into());
        }
        out.extend(wrap(p, 104, " * "));
    }
    if let Some(first) = out.first_mut() {
        *first = format!("/*{}", &first[2..]);
    }
    out.push(" */".into());
    out
}

/// The one block a header opens with (ATL-34): its file and what it was generated from, what is
/// measured and what is chosen, where the evidence is, and how it is generated again; `extra` (a
/// sentence each, its own paragraph) after it. Unwrapped lines, ` * `-prefixed, closed by ` */`.
pub(super) fn banner(
    file: &str,
    stamp: &Stamp,
    measured: &Value,
    image: &Image,
    names_path: Option<&str>,
    library: &str,
    extra: &[String],
) -> Vec<String> {
    let regenerate = format!("atlas-cli generate --library {library}");
    let mut out = opening(file, stamp, measured);
    out.push(" *".into());
    let names = names_path.map_or_else(
        || "Nothing here is named by a person.".to_string(),
        |n| format!("Names and types are a person's choices, sourced in {n}."),
    );
    out.extend(wrap(
        &format!(
            "Counts, widths, offsets and sizes are measured from Sony's binaries ({} firmware {}, \
             sha256 {}). {names} The evidence for each declaration is on the site, {}/{}, and in \
             its manual page's EVIDENCE. Do not edit: regenerate with {regenerate}.",
            said(&image.name),
            said(&image.firmware),
            said(&image.sha256),
            crate::reader::SITE,
            crate::reader::library_url(library),
        ),
        104,
        " * ",
    ));
    for e in extra {
        out.push(" *".into());
        out.extend(wrap(e, 104, " * "));
    }
    out.push(" */".into());
    out
}
