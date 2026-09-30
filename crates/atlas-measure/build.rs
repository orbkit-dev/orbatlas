// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The digest of everything that decides a number in `measured/`: atlas-probe and atlas-image whole,
//! the modules of atlas-measure, atlas-shared and atlas-external the ingest and the sweep reach,
//! Cargo.lock's pins of the crates that decode an image or write the record, and the compiler
//! (ps4-abi ABI-99, carried from its abi-core/build.rs). It is the ingest's revision, so a file
//! regenerated at a later commit that changed none of these is byte-identical, and the sweep's cache
//! is keyed by it. tests/measuring_sources.rs derives the modules from the code and holds
//! [`MODULES`] to them; pins.toml's `[orbatlas] measuring_digest` pins the result. A listed input
//! that is missing fails the build: an empty file hashed in its place would let the digest stand for
//! code that is not there.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The crates hashed whole, every source under `src/` and their Cargo.toml: the measurement by
/// running (atlas-probe) and the platform's images it runs (atlas-image).
pub const CRATES_WHOLE: &[&str] = &["atlas-probe", "atlas-image"];

/// The modules of the other crates the ingest (`ingest`, `corpus`) and the sweep (`ceilings`)
/// reach, as `<crate>/<module>`; `lib` is the crate's root.
pub const MODULES: &[&str] = &[
    "atlas-external/freebsd",
    "atlas-external/freebsd_man",
    "atlas-measure/ceilings",
    "atlas-measure/corpus",
    "atlas-measure/gates",
    "atlas-measure/globals",
    "atlas-measure/hints",
    "atlas-measure/images",
    "atlas-measure/ingest",
    "atlas-measure/variadic",
    "atlas-measure/wrappers",
    "atlas-shared/facts",
    "atlas-shared/images",
    "atlas-shared/ioccom",
    "atlas-shared/lib",
    "atlas-shared/measured",
];

/// The crates whose pinned version in Cargo.lock decides a measurement: they decode the image and
/// its instructions, run it, or write the NIDs, the sha256s and the record.
pub const CRATES: &[&str] = &[
    "iced-x86",
    "object",
    "x86jit-core",
    "serde_json",
    "sha1",
    "sha2",
];

/// What the digest was made of.
pub struct Measuring {
    pub digest: String,
    /// Each input's name, in the order hashed: a path relative to the workspace root, a
    /// `Cargo.lock:<name> <version>` entry, or `rustc`.
    pub sources: Vec<String>,
    /// The files and directories whose change must rerun this script.
    pub watched: Vec<PathBuf>,
}

fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_dir() {
            rust_files(&path, into)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
    Ok(())
}

/// Cargo.lock's `[[package]]` blocks named `name`, each as `(version, block)`.
fn locked<'a>(lock: &'a str, name: &str) -> Vec<(&'a str, &'a str)> {
    lock.split("[[package]]")
        .filter_map(|block| {
            let mut fields = block.lines().filter_map(|l| l.split_once(" = "));
            let named = fields
                .clone()
                .any(|(k, v)| k == "name" && v == format!("\"{name}\""));
            let version = fields.find(|(k, _)| *k == "version")?.1.trim_matches('"');
            named.then_some((version, block.trim()))
        })
        .collect()
}

/// The lines of `rustc -vV` that name the compiler, not the host it runs on.
pub fn toolchain(verbose_version: &str) -> Result<String, String> {
    let lines: Vec<&str> = verbose_version
        .lines()
        .filter(|l| l.starts_with("release:") || l.starts_with("commit-hash:"))
        .collect();
    if lines.len() != 2 {
        return Err(format!(
            "rustc -vV: no release and commit-hash in {verbose_version:?}"
        ));
    }
    Ok(lines.join("\n"))
}

/// The digest of the workspace at `root`, built with the compiler `toolchain` names.
pub fn measure(root: &Path, toolchain: &str) -> Result<Measuring, String> {
    let crates = root.join("crates");
    let mut files = Vec::new();
    for name in CRATES_WHOLE {
        let src = crates.join(name).join("src");
        let before = files.len();
        rust_files(&src, &mut files)?;
        if files.len() == before {
            return Err(format!("{}: no sources", src.display()));
        }
        files.push(crates.join(name).join("Cargo.toml"));
    }
    for m in MODULES {
        let (name, module) = m
            .split_once('/')
            .ok_or_else(|| format!("{m}: not <crate>/<module>"))?;
        files.push(crates.join(name).join("src").join(format!("{module}.rs")));
    }
    // Relative names, sorted, so the digest does not depend on where the checkout lives.
    let mut named = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .map_err(|_| format!("{}: outside {}", path.display(), root.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        named.push((rel, bytes));
    }
    named.sort();
    let lock_path = root.join("Cargo.lock");
    let lock =
        std::fs::read_to_string(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    for name in CRATES {
        let blocks = locked(&lock, name);
        if blocks.is_empty() {
            return Err(format!("Cargo.lock: no package {name}"));
        }
        for (version, block) in blocks {
            named.push((
                format!("Cargo.lock:{name} {version}"),
                block.as_bytes().to_vec(),
            ));
        }
    }
    named.push(("rustc".to_string(), toolchain.as_bytes().to_vec()));

    let mut hash = Sha256::new();
    for (rel, bytes) in &named {
        hash.update(rel.as_bytes());
        hash.update([0]);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    let digest = hash.finalize().iter().fold(String::new(), |mut s, b| {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
        s
    });
    let mut watched: Vec<PathBuf> = named
        .iter()
        .filter(|(rel, _)| !rel.starts_with("Cargo.lock:") && rel != "rustc")
        .map(|(rel, _)| root.join(rel))
        .collect();
    for name in CRATES_WHOLE {
        watched.push(crates.join(name).join("src"));
    }
    watched.push(lock_path);
    Ok(Measuring {
        digest,
        sources: named.into_iter().map(|(rel, _)| rel).collect(),
        watched,
    })
}

fn main() -> Result<(), String> {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?);
    // crates/atlas-measure's grandparent, so a path strips to a name relative to the workspace.
    let root = here
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| format!("{}: no workspace above it", here.display()))?;
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let out = std::process::Command::new(&rustc)
        .arg("-vV")
        .output()
        .map_err(|e| format!("{rustc} -vV: {e}"))?;
    let measuring = measure(root, &toolchain(&String::from_utf8_lossy(&out.stdout))?)?;
    for path in &measuring.watched {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    println!("cargo:rerun-if-env-changed=RUSTC");
    println!(
        "cargo:rustc-env=ORBATLAS_MEASURING_DIGEST={}",
        measuring.digest
    );
    println!(
        "cargo:rustc-env=ORBATLAS_MEASURING_SOURCES={}",
        measuring.sources.join(";")
    );
    Ok(())
}
