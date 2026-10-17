// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measure`: one image of a library into its measured file, as ps4-abi's `ingest` wrote it
//! (carried from its probe-cli at f6c51e4), through atlas-measure; and `validate`, every measured
//! file held to the schema.

use std::path::{Path, PathBuf};

use atlas_measure::ceilings::Corpus;
use atlas_measure::ingest::{ingest, render, KernelTable, Options};
use atlas_measure::ImportReturn;

use super::Io;

/// What `measure` was asked.
#[derive(Debug, Clone, Default)]
pub struct Measure {
    pub image: PathBuf,
    pub library: String,
    /// The platform the image is filed as (`--platform`): one laid out for the other is refused.
    /// `None`: the platform it is laid out for.
    pub platform: Option<String>,
    pub module: Option<String>,
    pub firmware: Option<String>,
    pub source_path: Option<String>,
    /// `placeholder`, `zero` or `negative`.
    pub import_return: Option<String>,
    pub budget: Option<u64>,
    /// FreeBSD's syscalls.master and the commit it is at, both or neither.
    pub kernel_arity_from: Option<PathBuf>,
    pub kernel_arity_commit: Option<String>,
    /// The caller images and how the corpus is named, both or neither.
    pub callers: Option<PathBuf>,
    pub callers_name: Option<String>,
    pub other_images: Vec<PathBuf>,
    pub system_images: Vec<PathBuf>,
    /// Where each caller image's sweep is kept; `None` recomputes every one.
    pub sweep_cache: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub stdout: bool,
}

/// The sweep's cache: `given` (a front end's `$ORBATLAS_SWEEP_CACHE`), by default
/// `<home>/.cache/ps4-abi-sweep` (ps4-abi's, keyed by the measuring digest, so the two never read
/// each other's entries).
pub fn sweep_cache(given: Option<PathBuf>, home: Option<&Path>) -> PathBuf {
    given.unwrap_or_else(|| {
        home.map(Path::to_path_buf)
            .unwrap_or_default()
            .join(".cache/ps4-abi-sweep")
    })
}

/// What a call through an import leaves in rax, by its name on the command line.
pub fn import_return(value: &str) -> Result<ImportReturn, String> {
    match value {
        "placeholder" => Ok(ImportReturn::Placeholder),
        "zero" => Ok(ImportReturn::Zero),
        "negative" => Ok(ImportReturn::Negative),
        other => Err(format!(
            "--import-return takes placeholder, zero or negative, not {other}"
        )),
    }
}

/// The ingest's options from `m`, or why they are a usage error.
pub fn options(m: &Measure) -> Result<Options, String> {
    let mut options = Options {
        library: m.library.clone(),
        module: m.module.clone(),
        firmware: m.firmware.clone(),
        source_path: m.source_path.clone(),
        budget: m.budget,
        ..Options::default()
    };
    options.platform = match m.platform.as_deref() {
        None => None,
        Some(p) => Some(atlas_image::sce::Platform::named(p).ok_or_else(|| {
            format!(
                "--platform takes {}, not {p}",
                atlas_shared::platforms::PLATFORMS.join(" or ")
            )
        })?),
    };
    if let Some(r) = &m.import_return {
        options.import_return = import_return(r)?;
    }
    options.kernel_table = match (&m.kernel_arity_from, &m.kernel_arity_commit) {
        (Some(path), Some(commit)) => {
            Some(KernelTable::read(path, commit).map_err(|e| e.to_string())?)
        }
        (None, None) => None,
        _ => {
            return Err(
                "--kernel-arity-from and --kernel-arity-commit go together: a table \
                        without its pin is not a measurement input"
                    .into(),
            )
        }
    };
    options.callers = match (&m.callers, &m.callers_name) {
        (Some(dir), Some(name)) => Some(Corpus {
            progress: true,
            cache: m.sweep_cache.clone(),
            ..Corpus::scan(dir, name)?
        }),
        (None, None) => None,
        _ => {
            return Err(
                "--callers and --callers-name go together: a corpus must say what it is".into(),
            )
        }
    };
    options.other_images = m.other_images.clone();
    options.system_images = m.system_images.clone();
    Ok(options)
}

/// `measure`: the library's directory of files written to `out` (by default
/// `measured/<platform>/<library>/`, decision-26), each kind's file written where its bytes differ
/// from the one there; or, with `stdout`, the document they assemble into written to `io`'s out.
/// 0 measured, 1 refused, 2 usage.
pub fn measure(m: &Measure, io: &mut Io<'_>) -> i32 {
    let options = match options(m) {
        Ok(o) => o,
        Err(e) => {
            io.err(&e);
            return super::USAGE;
        }
    };
    let doc = match ingest(&m.image, &options) {
        Ok(doc) => doc,
        Err(e) => {
            io.err(&format!("Error: {e}"));
            return 1;
        }
    };
    if m.stdout {
        io.raw(&render(&doc));
        return 0;
    }
    let platform = doc["image"]["platform"]
        .as_str()
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    let out = m.out.clone().unwrap_or_else(|| {
        atlas_format::layout::library_dir(
            &atlas_format::layout::root(Path::new("measured"), platform),
            &options.library,
        )
    });
    let family = atlas_format::layout::Family::Library;
    let digest = |k: &str| atlas_measure::ingest::kind_digest(family, k);
    if let Err(e) = atlas_format::layout::write(&out, &doc, family, &digest, None) {
        io.err(&format!("Error: writing {}: {e}", out.display()));
        return 1;
    }
    io.out(&format!(
        "{}: {} function(s), {} structure(s), {}",
        out.display(),
        doc["functions"].as_object().map_or(0, |m| m.len()),
        doc["structures"].as_object().map_or(0, |m| m.len()),
        atlas_format::schema::MEASURED_FILES
    ));
    0
}

/// `validate`: every file held to the schema, every fault reported. 0 every file valid, 1 one
/// rejected. `under_measured` holds each to measured/'s rules whatever its path.
pub fn validate(files: &[String], under_measured: bool, io: &mut Io<'_>) -> i32 {
    let mut bad = 0;
    for file in files {
        let faults =
            atlas_format::validate::check_file(Path::new(file), under_measured.then_some(true));
        for f in &faults {
            let at = if f.at.is_empty() {
                file.clone()
            } else {
                format!("{file}:{}", f.at)
            };
            io.err(&format!("{at}: {}: {}", f.code, f.message));
        }
        if faults.is_empty() {
            io.out(&format!("{file}: ok"));
        } else {
            bad += 1;
        }
    }
    if bad > 0 {
        io.err(&format!("{bad} file(s) rejected"));
    }
    i32::from(bad > 0)
}
