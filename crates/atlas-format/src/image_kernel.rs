// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel record of an image no measured library reads (ATL-88 stage 2, owner 2026-10-18):
//! `measured/<platform>/images/<image>/kernel.json`, with no `core.json`.
//!
//! The record is a library's `kernel` record, made by the same code at the same digest (the
//! `kernel` kind's), and its file is a library's `kernel.json` written by the same writer
//! ([`crate::layout::split`]) with two keys of its envelope changed: `schema` is [`FILE_SCHEMA`],
//! and `image`, the directory's name, stands where a library's file names its `library`. Read back
//! by the same loader ([`crate::layout::assemble`]) into [`SCHEMA`]'s document: `schema`, `image`
//! and `kernel`. A directory of `images/` holds no `core.json`, so no reader of libraries
//! ([`crate::layout::libraries`]) takes it for one.
//!
//! The directory is the image's file name; where two images of the firmware share a file name,
//! each is named by its path below the firmware's directory, every `/` written as
//! [`PATH_SEPARATOR`] ([`dir_name`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::layout::{self, Family};

/// The directory of a platform's root (and of each `firmware/<fw>/` root) that holds the images.
pub const DIR: &str = "images";

/// The kind of an image's one file.
pub const KIND: &str = "kernel";

/// The schema an image's file names.
pub const FILE_SCHEMA: &str = "orbatlas-image/2";

/// The schema of an image's file read back: `{schema, image, kernel}`.
pub const SCHEMA: &str = "orbatlas-image/1";

/// What a clashing image's directory writes for each `/` of its path below the firmware.
pub const PATH_SEPARATOR: char = '+';

/// An image's file read back (decision-8: a read model that loses nothing).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageKernel {
    pub schema: String,
    pub image: String,
    pub kernel: Value,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The directory of the image `image` in `root`, a platform's root.
pub fn dir(root: &Path, image: &str) -> PathBuf {
    root.join(DIR).join(image)
}

/// The images `root` holds, by their directories, sorted: each that holds a `kernel.json`.
pub fn images(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(root.join(DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| layout::file(&dir(root, n), KIND).is_file())
        .collect();
    out.sort();
    out
}

/// Every image's directory under `measured` (the top of measured/), by its path there with `/`:
/// each platform's root's and each `firmware/<fw>/` root's, sorted. [`layout::every`] lists the
/// rest.
pub fn every(measured: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for platform in subdirs(measured)
        .into_iter()
        .filter(|p| atlas_shared::platforms::is_platform(p))
    {
        let base = layout::root(measured, &platform);
        let mut roots = vec![(platform.clone(), base.clone())];
        for fw in subdirs(&base.join("firmware")) {
            roots.push((
                format!("{platform}/firmware/{fw}"),
                base.join("firmware").join(&fw),
            ));
        }
        for (rel, root) in roots {
            for image in images(&root) {
                out.push(format!("{rel}/{DIR}/{image}"));
            }
        }
    }
    out.sort();
    out
}

fn subdirs(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// Whether `rel`, a path below measured/ with `/`, is of an image's directory: `<platform>/images/…`
/// or `<platform>/firmware/<fw>/images/…`. Such a file is of no library.
pub fn is_image_path(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    if !parts
        .first()
        .is_some_and(|p| atlas_shared::platforms::is_platform(p))
    {
        return false;
    }
    let below = if parts.get(1) == Some(&"firmware") {
        3
    } else {
        1
    };
    parts.get(below) == Some(&DIR) && parts.len() > below + 1
}

/// The directory name of each image of a firmware, by its path below the firmware's directory
/// (with `/`): its file name, or, where another of `paths` has the same file name, the path with
/// each `/` written as [`PATH_SEPARATOR`].
pub fn dir_names(paths: &[String]) -> BTreeMap<String, String> {
    let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for p in paths {
        *count.entry(name(p)).or_default() += 1;
    }
    paths
        .iter()
        .map(|p| {
            let n = name(p);
            let dir = if count.get(&n).copied().unwrap_or(0) > 1 {
                p.replace('/', &PATH_SEPARATOR.to_string())
            } else {
                n
            };
            (p.clone(), dir)
        })
        .collect()
}

/// The text of `image`'s `kernel.json`, its `record` (a library's `kernel` record) written at
/// `digest` (the `kernel` kind's): a library's `kernel.json` as [`layout::split`] writes it, its
/// `schema` [`FILE_SCHEMA`] and its `image` in place of `library`.
pub fn render(image: &str, record: &Value, digest: &str) -> Result<String, String> {
    let doc = json!({
        "schema": Family::Library.schema(),
        "library": image,
        KIND: record,
    });
    let mut files = layout::split(&doc, Family::Library, &|_| digest.to_string())?;
    let mut file = files.remove(KIND).ok_or("no kernel file")?;
    let o = file.as_object_mut().ok_or("a file is an object")?;
    o.remove("library");
    o.insert("image".into(), json!(image));
    o.insert("schema".into(), json!(FILE_SCHEMA));
    Ok(crate::render::render(&file))
}

/// `file`, an image's `kernel.json` parsed, read back as [`layout::assemble`] reads a library's
/// `kernel.json`: `{schema: SCHEMA, image, kernel}`, every method id its text. Refused where its
/// envelope is not an image file's, or the library loader refuses it.
pub fn assemble(file: &Value) -> Result<Value, String> {
    let o = file.as_object().ok_or("an image's file is an object")?;
    if o.get("schema").and_then(Value::as_str) != Some(FILE_SCHEMA) {
        return Err(format!(
            "{KIND}.json: schema {}, not {FILE_SCHEMA}",
            o.get("schema").unwrap_or(&Value::Null)
        ));
    }
    if o.contains_key("library") {
        return Err(format!("{KIND}.json: an image's file names no library"));
    }
    let image = o
        .get("image")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{KIND}.json: no image"))?
        .to_string();
    let digest = o
        .get("digest")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // As a library's files: this one as its kernel.json, every other kind empty.
    let mut as_library = o.clone();
    as_library.remove("image");
    as_library.insert("library".into(), json!(image));
    as_library.insert("schema".into(), json!(Family::Library.file_schema()));
    let mut files: BTreeMap<String, Value> = BTreeMap::new();
    for kind in Family::Library.kinds() {
        files.insert(
            kind.to_string(),
            json!({
                "schema": Family::Library.file_schema(),
                "kind": kind,
                "library": image,
                "digest": digest,
                "methods": {},
            }),
        );
    }
    files.insert(KIND.to_string(), Value::Object(as_library));
    let doc = layout::assemble(&files, Family::Library)?;
    let kept: BTreeSet<&str> = ["schema", "library", KIND].into_iter().collect();
    if let Some(extra) = doc
        .as_object()
        .and_then(|d| d.keys().find(|k| !kept.contains(k.as_str())))
    {
        return Err(format!(
            "{KIND}.json holds {extra}, which no reader of it reads"
        ));
    }
    Ok(json!({
        "schema": SCHEMA,
        "image": image,
        KIND: doc.get(KIND).cloned().ok_or_else(|| format!("{KIND}.json: no kernel record"))?,
    }))
}

/// The image's file in its directory `dir` read back ([`assemble`]).
pub fn read(dir: &Path) -> Result<Value, String> {
    let path = layout::file(dir, KIND);
    std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
        .and_then(|v| assemble(&v))
        .map_err(|e| format!("{}: {e}", path.display()))
}
