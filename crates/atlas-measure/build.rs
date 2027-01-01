// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The digests of everything that decides a number in `measured/`, one per kind of fact
//! (decision-26): atlas-probe and atlas-image whole, the modules of atlas-measure, atlas-format,
//! atlas-shared and atlas-external the ingest and the sweep reach, Cargo.lock's pins of the crates
//! that decode an image or write the record, and the compiler (ps4-abi ABI-99, carried from its
//! abi-core/build.rs).
//!
//! The code is cut into [`GROUPS`], each hashed apart: `base`, what every fact is made by (the run,
//! the image, the ingest that loops over the exports and the format the files are written in), and
//! a group per part only some kinds of fact come from. A module is a group's only where what it
//! computes ends up in the facts of the kinds that list that group and in no other's; a module
//! whose output reaches every kind is `base`'s. Each kind of [`KINDS`] is made from the groups it
//! lists, and reads the files of the kinds it names (a caller corpus's files read the callee's
//! `core` and `gates`): its digest is that of its groups and of the kinds it reads, so a file is
//! never kept when anything it is made from changed, and a change to one kind's own group leaves
//! every other kind's digest as it was. The sweep's cache is keyed by the digest of what the sweep of a
//! caller corpus reaches, [`SWEEP`]. Each is the files' revision, so a file regenerated at a later
//! commit that changed none of its groups is byte-identical. tests/measuring_sources.rs derives
//! the modules from the code and holds [`GROUPS`] to them; pins.toml's `[measuring]` pins each
//! kind's digest. A listed input that is missing fails the build: an empty file hashed in its place
//! would let the digest stand for code that is not there. A source is hashed without its comments
//! and with its whitespace runs collapsed ([`code`]), and a whole crate's Cargo.toml only by its
//! edition and its dependencies ([`manifest`]), so neither a comment nor a test's dependency moves
//! a digest (decision-7).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The crates hashed whole, every source under `src/` and their Cargo.toml: the measurement by
/// running (atlas-probe) and the platform's images it runs (atlas-image). Their files are `base`'s
/// but for the modules another group lists.
pub const CRATES_WHOLE: &[&str] = &["atlas-probe", "atlas-image"];

/// The groups of the measuring code, each as the modules it holds, `<crate>/<module>`, a module's
/// parts in files of their own as `<crate>/<module>/<part>`; `lib` is the crate's root. `base` also
/// holds [`CRATES_WHOLE`], [`CRATES`]' pins and the compiler.
pub const GROUPS: &[(&str, &[&str])] = &[
    (
        "base",
        &[
            "atlas-external/freebsd",
            "atlas-external/freebsd_man",
            "atlas-format/conventions",
            "atlas-format/facts",
            "atlas-format/handed_out",
            "atlas-format/images",
            "atlas-format/layout",
            "atlas-format/measured",
            "atlas-format/render",
            "atlas-format/schema",
            "atlas-measure/digests",
            "atlas-measure/images",
            "atlas-measure/ingest",
            "atlas-shared/ioccom",
            "atlas-shared/lib",
            "atlas-shared/platforms",
            "atlas-shared/sce",
        ],
    ),
    // The sweep of a caller corpus: every call site run, its readings and their cache.
    (
        "sweep",
        &[
            "atlas-measure/ceilings",
            "atlas-measure/ceilings/cache",
            "atlas-measure/ceilings/image",
            "atlas-measure/ceilings/progress",
            "atlas-measure/ceilings/readings",
        ],
    ),
    // The reading of the values a result takes from the code (ATL-86), which the sweep runs at each
    // call site and the values kind at each export.
    (
        "walk",
        &[
            "atlas-probe/values",
            "atlas-probe/values/compared",
            "atlas-probe/values/form",
            "atlas-probe/values/returned",
            "atlas-probe/values/walk",
        ],
    ),
    // What the callers show: the sites recorded, their ceilings, and their split by SDK arm.
    (
        "callers",
        &[
            "atlas-measure/ingest/caller_sdk",
            "atlas-measure/ingest/callers",
        ],
    ),
    // The SDK gates (decision-23): read from the code, each arm run.
    (
        "gates",
        &["atlas-measure/gates", "atlas-measure/ingest/gates"],
    ),
    // A function's own facts beside its run: its record, floors over paths, flows, syscalls,
    // wrappers, returns, uses, the constants it passes, the variadic verdict, the objects.
    (
        "core",
        &[
            "atlas-measure/ingest/constants",
            "atlas-measure/ingest/derived",
            "atlas-measure/ingest/flow",
            "atlas-measure/ingest/ioctl",
            "atlas-measure/ingest/objects",
            "atlas-measure/ingest/paths",
            "atlas-measure/ingest/record",
            "atlas-measure/ingest/returns",
            "atlas-measure/ingest/stack",
            "atlas-measure/ingest/syscalls",
            "atlas-measure/ingest/uses",
            "atlas-measure/syscall_stub",
            "atlas-measure/variadic",
            "atlas-measure/wrappers",
        ],
    ),
    // The image's global state (ps4-abi ABI-152).
    ("globals", &["atlas-measure/globals", "atlas-probe/globals"]),
    // The kernel interfaces the image uses (ATL-88 stage 2): its stubs, stub calls and import sites;
    // and (stage 3) the paths to a call site and what the registers and the frame hold along them.
    (
        "kernel",
        &[
            "atlas-format/image_kernel",
            "atlas-image/strings",
            "atlas-measure/kernel",
            "atlas-measure/kernel/arguments",
            "atlas-measure/kernel/imports",
            "atlas-measure/kernel/sites",
            "atlas-measure/kernel/stubs",
            "atlas-measure/kernel/watched",
            "atlas-probe/values/held",
            "atlas-probe/values/paths",
        ],
    ),
    // The layouts reached through an argument or handed out by a return (decision-18).
    (
        "structures",
        &[
            "atlas-measure/hints",
            "atlas-measure/ingest/field_flow",
            "atlas-measure/ingest/returned",
            "atlas-measure/ingest/structures",
        ],
    ),
    // The values a result takes (ATL-86): the exits' constants, the compares counted.
    ("values", &["atlas-measure/ingest/values"]),
    // A caller corpus beyond the system modules, its own files (ps4-abi decision-10).
    ("corpus", &["atlas-measure/corpus"]),
    // The same code across images (decision-31, ATL-100): a function's body, the classes of the
    // same code, the platform's files, and their model.
    (
        "identity",
        &[
            "atlas-format/identity",
            "atlas-measure/identity",
            "atlas-measure/identity/body",
            "atlas-measure/identity/classes",
            "atlas-measure/identity/file",
        ],
    ),
    // What the code reaches through each argument (atl-107.87): the reading, its values, how many
    // registers an import takes, a library's file, and their model.
    (
        "reach",
        &[
            "atlas-format/reach",
            "atlas-measure/reach",
            "atlas-measure/reach/ceiling",
            "atlas-measure/reach/copy",
            "atlas-measure/reach/file",
            "atlas-measure/reach/value",
            "atlas-measure/reach/walk",
            "atlas-measure/reach/walk/lengths",
            "atlas-measure/reach/walk/own",
        ],
    ),
];

/// Each kind of fact's file, as a digest names it (a corpus's kinds under `callers/`): the groups it
/// is made from, and the kinds whose files it reads. The kinds of a library and of a corpus are
/// atlas-format's `layout::LIBRARY_KINDS` and `layout::CORPUS_KINDS`; `identity` (decision-31) is a
/// platform's files beside them, atlas-format's `identity`, and `reach` (atl-107.87) a library's
/// file beside them, atlas-format's `reach`.
pub const KINDS: &[(&str, &[&str], &[&str])] = &[
    ("core", &["base", "sweep", "callers", "gates", "core"], &[]),
    ("gates", &["base", "core", "gates"], &[]),
    ("globals", &["base", "globals"], &[]),
    // Its stubs and stub calls are read as the library files read an export's (core's wrappers).
    ("kernel", &["base", "core", "kernel"], &[]),
    (
        "structures",
        &[
            "base",
            "sweep",
            "callers",
            "gates",
            "core",
            "globals",
            "structures",
        ],
        &[],
    ),
    (
        "values",
        &["base", "sweep", "walk", "callers", "gates", "values"],
        &[],
    ),
    (
        "callers/core",
        &["base", "sweep", "callers", "gates", "core", "corpus"],
        &["core", "gates"],
    ),
    (
        "callers/structures",
        &[
            "base",
            "sweep",
            "callers",
            "gates",
            "core",
            "structures",
            "corpus",
        ],
        &["core", "gates"],
    ),
    (
        "callers/values",
        &[
            "base", "sweep", "walk", "callers", "gates", "values", "corpus",
        ],
        &["core", "gates"],
    ),
    // A body's strings are read by atlas-image's one reader of them (the kernel group's) and its
    // one jump by the walk's flow (atlas-probe's form, the walk group's): both groups are listed,
    // so the identity kind moves with them and they stay where they are.
    ("identity", &["base", "walk", "kernel", "identity"], &[]),
    // An import takes as many registers as the ceiling of its record in `core` allows.
    ("reach", &["base", "reach"], &["core"]),
];

/// The modules the sweep of a caller corpus reaches, beside the whole crates (all of whose files it
/// may run, the walk of the values a result takes among them): its cache is keyed by their digest,
/// so an entry is read only by the code that wrote it, and an edit of the ingest leaves it warm.
pub const SWEEP: &[&str] = &[
    "atlas-format/conventions",
    "atlas-format/images",
    "atlas-format/measured",
    "atlas-format/schema",
    "atlas-measure/ceilings",
    "atlas-measure/ceilings/cache",
    "atlas-measure/ceilings/image",
    "atlas-measure/ceilings/progress",
    "atlas-measure/ceilings/readings",
    "atlas-shared/ioccom",
    "atlas-shared/lib",
    "atlas-shared/sce",
];

/// Every module the groups list, of the crates not hashed whole.
pub fn modules() -> Vec<&'static str> {
    GROUPS
        .iter()
        .flat_map(|(_, m)| m.iter().copied())
        .filter(|m| !CRATES_WHOLE.iter().any(|c| m.starts_with(&format!("{c}/"))))
        .collect()
}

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

/// What the digests were made of.
pub struct Measuring {
    /// Every kind's digest together ([`combined`]): what a project records as the digest its
    /// measured/ is at.
    pub digest: String,
    /// Each input's name, in the order hashed: a path relative to the workspace root, a
    /// `Cargo.lock:<name> <version>` entry, or `rustc`.
    pub sources: Vec<String>,
    /// The files and directories whose change must rerun this script.
    pub watched: Vec<PathBuf>,
    /// Each group's digest and its inputs' names.
    pub groups: BTreeMap<String, (String, Vec<String>)>,
    /// Each kind's digest, by the name [`KINDS`] gives it.
    pub kinds: BTreeMap<String, String>,
    /// The digest of what the sweep reaches ([`SWEEP`]).
    pub sweep: String,
}

/// The sha256 of `named`, each a name and its bytes, in its order, as hex.
fn hash(named: &[(String, Vec<u8>)]) -> String {
    let mut hash = Sha256::new();
    for (rel, bytes) in named {
        hash.update(rel.as_bytes());
        hash.update([0]);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    hex(&hash.finalize())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// The sha256 of `text`, as hex.
fn sha256(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// The digest of `groups`' digests, named by `what`.
fn of_groups(
    what: &str,
    groups: &[&str],
    digests: &BTreeMap<String, (String, Vec<String>)>,
) -> Result<String, String> {
    let mut text = format!("{what}\n");
    for g in groups {
        let (d, _) = digests
            .get(*g)
            .ok_or_else(|| format!("{what}: no group {g}"))?;
        text.push_str(&format!("{g} {d}\n"));
    }
    Ok(sha256(&text))
}

/// Every kind's digest together, as a project records it.
pub fn combined(kinds: &BTreeMap<String, String>) -> String {
    let lines: String = kinds.iter().map(|(k, d)| format!("{k} {d}\n")).collect();
    sha256(&format!("orbatlas measuring\n{lines}"))
}

/// The source file of `module`, `<crate>/<module>`, under `crates`.
fn module_file(crates: &Path, module: &str) -> Result<PathBuf, String> {
    let (name, module) = module
        .split_once('/')
        .ok_or_else(|| format!("{module}: not <crate>/<module>"))?;
    Ok(crates.join(name).join("src").join(format!("{module}.rs")))
}

/// The digests of the workspace at `root`, built with the compiler `toolchain` names.
pub fn measure(root: &Path, toolchain: &str) -> Result<Measuring, String> {
    let crates = root.join("crates");
    let mut by_group: Vec<(&str, Vec<PathBuf>)> = Vec::new();
    // A whole crate's module another group lists is that group's.
    let mut claimed = Vec::new();
    for (group, modules) in GROUPS.iter().filter(|(g, _)| *g != "base") {
        let _ = group;
        for m in modules.iter() {
            if CRATES_WHOLE.iter().any(|c| m.starts_with(&format!("{c}/"))) {
                claimed.push(module_file(&crates, m)?);
            }
        }
    }
    for (group, modules) in GROUPS {
        let mut files = Vec::new();
        if *group == "base" {
            for name in CRATES_WHOLE {
                let src = crates.join(name).join("src");
                let mut all = Vec::new();
                rust_files(&src, &mut all)?;
                if all.is_empty() {
                    return Err(format!("{}: no sources", src.display()));
                }
                files.extend(all.into_iter().filter(|f| !claimed.contains(f)));
                files.push(crates.join(name).join("Cargo.toml"));
            }
        }
        for m in modules.iter() {
            files.push(module_file(&crates, m)?);
        }
        by_group.push((group, files));
    }
    let lock_path = root.join("Cargo.lock");
    let lock =
        std::fs::read_to_string(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    let mut groups = BTreeMap::new();
    let mut all_named = Vec::new();
    let mut pinned = Vec::new();
    let mut every: Vec<(String, Vec<u8>)> = Vec::new();
    let mut tail: Vec<(String, Vec<u8>)> = Vec::new();
    for (group, files) in by_group {
        // Relative names, sorted, so a digest does not depend on where the checkout lives.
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
        all_named.extend(named.iter().map(|(rel, _)| rel.clone()));
        every.extend(named.iter().cloned());
        if group == "base" {
            for name in CRATES {
                let blocks = locked(&lock, name);
                if blocks.is_empty() {
                    return Err(format!("Cargo.lock: no package {name}"));
                }
                for (version, block) in blocks {
                    let entry = (
                        format!("Cargo.lock:{name} {version}"),
                        block.as_bytes().to_vec(),
                    );
                    pinned.push(entry.0.clone());
                    tail.push(entry.clone());
                    named.push(entry);
                }
            }
            named.push(("rustc".to_string(), toolchain.as_bytes().to_vec()));
            tail.push(("rustc".to_string(), toolchain.as_bytes().to_vec()));
        }
        let digest = hash(&named);
        groups.insert(
            group.to_string(),
            (digest, named.into_iter().map(|(rel, _)| rel).collect()),
        );
    }
    let mut kinds: BTreeMap<String, String> = BTreeMap::new();
    for (kind, of, reads) in KINDS {
        let mut text = of_groups(&format!("orbatlas kind {kind}"), of, &groups)?;
        for r in reads.iter() {
            let d = kinds
                .get(*r)
                .ok_or_else(|| format!("{kind} reads {r}, which no kind before it is"))?;
            text = sha256(&format!("{text}\nreads {r} {d}\n"));
        }
        kinds.insert(kind.to_string(), text);
    }
    // The sweep's: the whole crates, every file of them, and the modules SWEEP lists.
    let swept: Vec<String> = SWEEP
        .iter()
        .map(|m| module_file(&crates, m))
        .collect::<Result<Vec<_>, String>>()?
        .iter()
        .map(|p| {
            p.strip_prefix(root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    let mut sweep_named: Vec<(String, Vec<u8>)> = every
        .iter()
        .filter(|(rel, _)| {
            swept.contains(rel)
                || CRATES_WHOLE
                    .iter()
                    .any(|c| rel.starts_with(&format!("crates/{c}/")))
        })
        .cloned()
        .collect();
    for m in &swept {
        if !sweep_named.iter().any(|(rel, _)| rel == m) {
            return Err(format!("SWEEP lists {m}, which no group hashes"));
        }
    }
    sweep_named.sort();
    sweep_named.extend(tail);
    let sweep = hash(&sweep_named);
    all_named.sort();
    let mut sources = all_named;
    sources.extend(pinned);
    sources.push("rustc".to_string());
    let mut watched: Vec<PathBuf> = sources
        .iter()
        .filter(|rel| !rel.starts_with("Cargo.lock:") && *rel != "rustc")
        .map(|rel| root.join(rel))
        .collect();
    for name in CRATES_WHOLE {
        watched.push(crates.join(name).join("src"));
    }
    watched.push(lock_path);
    Ok(Measuring {
        digest: combined(&kinds),
        sources,
        watched,
        groups,
        kinds,
        sweep,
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
    let kinds: Vec<String> = measuring
        .kinds
        .iter()
        .map(|(k, d)| format!("{k}={d}"))
        .collect();
    println!("cargo:rustc-env=ORBATLAS_KIND_DIGESTS={}", kinds.join(";"));
    let groups: Vec<String> = measuring
        .groups
        .iter()
        .map(|(g, (d, files))| format!("{g}={d}={}", files.join(",")))
        .collect();
    println!("cargo:rustc-env=ORBATLAS_GROUPS={}", groups.join(";"));
    println!("cargo:rustc-env=ORBATLAS_SWEEP_DIGEST={}", measuring.sweep);
    Ok(())
}
