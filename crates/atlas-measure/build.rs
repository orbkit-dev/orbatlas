// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The digest of everything that decides a number in `measured/`: atlas-probe and atlas-image whole,
//! the modules of atlas-measure, atlas-format, atlas-shared and atlas-external the ingest and the sweep reach,
//! Cargo.lock's pins of the crates that decode an image or write the record, and the compiler
//! (ps4-abi ABI-99, carried from its abi-core/build.rs). It is the ingest's revision, so a file
//! regenerated at a later commit that changed none of these is byte-identical, and the sweep's cache
//! is keyed by it. tests/measuring_sources.rs derives the modules from the code and holds
//! [`MODULES`] to them; pins.toml's `[orbatlas] measuring_digest` pins the result. A listed input
//! that is missing fails the build: an empty file hashed in its place would let the digest stand for
//! code that is not there. A source is hashed without its comments and with its whitespace runs
//! collapsed ([`code`]), and a whole crate's Cargo.toml only by its edition and its dependencies
//! ([`manifest`]), so neither a comment nor a test's dependency moves the digest (decision-7).

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The crates hashed whole, every source under `src/` and their Cargo.toml: the measurement by
/// running (atlas-probe) and the platform's images it runs (atlas-image).
pub const CRATES_WHOLE: &[&str] = &["atlas-probe", "atlas-image"];

/// The modules of the other crates the ingest (`ingest`, `corpus`) and the sweep (`ceilings`)
/// reach, as `<crate>/<module>`, a module's parts in files of their own as `<crate>/<module>/<part>`;
/// `lib` is the crate's root.
pub const MODULES: &[&str] = &[
    "atlas-external/freebsd",
    "atlas-external/freebsd_man",
    "atlas-format/conventions",
    "atlas-format/facts",
    "atlas-format/handed_out",
    "atlas-format/images",
    "atlas-format/measured",
    "atlas-format/schema",
    "atlas-measure/ceilings",
    "atlas-measure/ceilings/cache",
    "atlas-measure/ceilings/image",
    "atlas-measure/ceilings/progress",
    "atlas-measure/ceilings/readings",
    "atlas-measure/corpus",
    "atlas-measure/gates",
    "atlas-measure/globals",
    "atlas-measure/hints",
    "atlas-measure/images",
    "atlas-measure/ingest",
    "atlas-measure/ingest/caller_sdk",
    "atlas-measure/ingest/callers",
    "atlas-measure/ingest/constants",
    "atlas-measure/ingest/derived",
    "atlas-measure/ingest/field_flow",
    "atlas-measure/ingest/flow",
    "atlas-measure/ingest/gates",
    "atlas-measure/ingest/objects",
    "atlas-measure/ingest/ioctl",
    "atlas-measure/ingest/paths",
    "atlas-measure/ingest/record",
    "atlas-measure/ingest/render",
    "atlas-measure/ingest/returned",
    "atlas-measure/ingest/returns",
    "atlas-measure/ingest/stack",
    "atlas-measure/ingest/structures",
    "atlas-measure/ingest/syscalls",
    "atlas-measure/ingest/uses",
    "atlas-measure/ingest/values",
    "atlas-measure/syscall_stub",
    "atlas-measure/variadic",
    "atlas-measure/wrappers",
    "atlas-shared/ioccom",
    "atlas-shared/lib",
    "atlas-shared/sce",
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

/// `source` as the compiler reads it: every comment (line, block, nested, doc) taken out and every
/// run of whitespace outside a string or a character literal made one space. A string's and a
/// literal's text is kept byte for byte, so an edit there still moves the digest.
pub fn code(source: &str) -> Result<String, String> {
    let chars: Vec<char> = source.chars().collect();
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let (mut out, mut i, mut space) = (String::new(), 0, false);
    let emit = |out: &mut String, space: &mut bool, text: &[char]| {
        if *space && !out.is_empty() {
            out.push(' ');
        }
        *space = false;
        out.extend(text);
    };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            space = true;
            i += 1;
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            space = true;
        } else if c == '/' && next == Some('*') {
            let (mut depth, start) = (0usize, i);
            loop {
                match (chars.get(i), chars.get(i + 1)) {
                    (Some('/'), Some('*')) => {
                        depth += 1;
                        i += 2;
                    }
                    (Some('*'), Some('/')) => {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    }
                    (Some(_), _) => i += 1,
                    (None, _) => return Err(format!("a block comment at {start} never ends")),
                }
            }
            space = true;
        } else if (c == 'r' || (c == 'b' && next == Some('r')))
            && !(i > 0 && ident(chars[i - 1]))
            && {
                let j = i + if c == 'b' { 2 } else { 1 };
                let hashes = chars[j..].iter().take_while(|h| **h == '#').count();
                chars.get(j + hashes) == Some(&'"')
            }
        {
            // A raw string: no escapes, ended by a quote and as many hashes as opened it.
            let j = i + if c == 'b' { 2 } else { 1 };
            let hashes = chars[j..].iter().take_while(|h| **h == '#').count();
            let mut end = j + hashes + 1;
            loop {
                if end >= chars.len() {
                    return Err(format!("a raw string at {i} never ends"));
                }
                if chars[end] == '"'
                    && chars[end + 1..]
                        .iter()
                        .take(hashes)
                        .filter(|h| **h == '#')
                        .count()
                        == hashes
                {
                    end += 1 + hashes;
                    break;
                }
                end += 1;
            }
            emit(&mut out, &mut space, &chars[i..end]);
            i = end;
        } else if c == '"' {
            let mut end = i + 1;
            loop {
                match chars.get(end) {
                    Some('\\') => end += 2,
                    Some('"') => break,
                    Some(_) => end += 1,
                    None => return Err(format!("a string at {i} never ends")),
                }
            }
            emit(&mut out, &mut space, &chars[i..=end]);
            i = end + 1;
        } else if c == '\'' {
            // A character literal ('x', '\n', '\u{..}') is kept whole; a lifetime is a quote.
            let end = if next == Some('\\') {
                chars[i + 3..]
                    .iter()
                    .position(|d| *d == '\'')
                    .map(|p| i + 3 + p)
            } else if chars.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            let end = end.unwrap_or(i);
            emit(&mut out, &mut space, &chars[i..=end]);
            i = end + 1;
        } else {
            emit(&mut out, &mut space, &chars[i..=i]);
            i += 1;
        }
    }
    Ok(out)
}

/// What of a whole-hashed crate's Cargo.toml can change a measurement: `[package] edition` and
/// `[dependencies]`, with a `workspace = true` entry or edition read from the workspace's Cargo.toml
/// at `root`, written with sorted keys. `[dev-dependencies]` build only the crate's tests; a table
/// this does not know is refused, so a new kind of input cannot go unhashed.
pub fn manifest(root: &Path, text: &str) -> Result<String, String> {
    let parse = |t: &str| t.parse::<toml::Table>().map_err(|e| e.to_string());
    let crate_toml = parse(text)?;
    let workspace_path = root.join("Cargo.toml");
    let workspace = parse(
        &std::fs::read_to_string(&workspace_path)
            .map_err(|e| format!("{}: {e}", workspace_path.display()))?,
    )?;
    let inherited = |table: &str, key: &str| {
        workspace
            .get("workspace")
            .and_then(|w| w.get(table))
            .and_then(|t| t.get(key))
            .cloned()
            .ok_or_else(|| {
                format!("{key}.workspace = true, and the workspace has no {table}.{key}")
            })
    };
    for key in crate_toml.keys() {
        if !["package", "dependencies", "dev-dependencies"].contains(&key.as_str()) {
            return Err(format!("[{key}]: not a table the digest knows"));
        }
    }
    let edition = match crate_toml.get("package").and_then(|p| p.get("edition")) {
        Some(toml::Value::Table(t)) if t.get("workspace") == Some(&toml::Value::Boolean(true)) => {
            inherited("package", "edition")?
        }
        Some(e) => e.clone(),
        None => return Err("no [package] edition".to_string()),
    };
    let mut dependencies = toml::Table::new();
    if let Some(toml::Value::Table(deps)) = crate_toml.get("dependencies") {
        for (name, spec) in deps {
            let resolved = match spec {
                toml::Value::Table(t)
                    if t.get("workspace") == Some(&toml::Value::Boolean(true)) =>
                {
                    let mut from = match inherited("dependencies", name)? {
                        toml::Value::Table(w) => w,
                        version => toml::Table::from_iter([("version".to_string(), version)]),
                    };
                    for (k, v) in t.iter().filter(|(k, _)| *k != "workspace") {
                        from.insert(k.clone(), v.clone());
                    }
                    toml::Value::Table(from)
                }
                other => other.clone(),
            };
            dependencies.insert(name.clone(), resolved);
        }
    }
    let mut out = format!("edition = {}\n", sorted(&edition));
    out.push_str(&format!(
        "dependencies = {}\n",
        sorted(&toml::Value::Table(dependencies))
    ));
    Ok(out)
}

/// `value` written with its tables' keys sorted, whatever order the file had them in.
fn sorted(value: &toml::Value) -> String {
    match value {
        toml::Value::Table(t) => {
            let mut keys: Vec<&String> = t.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys
                .iter()
                .map(|k| format!("{k:?} = {}", sorted(&t[*k])))
                .collect();
            format!("{{{}}}", inner.join(", "))
        }
        toml::Value::Array(a) => {
            format!("[{}]", a.iter().map(sorted).collect::<Vec<_>>().join(", "))
        }
        other => other.to_string(),
    }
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
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let hashed = if rel.ends_with(".rs") {
            code(&text).map_err(|e| format!("{rel}: {e}"))?
        } else {
            manifest(root, &text).map_err(|e| format!("{rel}: {e}"))?
        };
        named.push((rel, hashed.into_bytes()));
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
