// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The project the desktop opens (ATL-5.11): a data repository with its `orbatlas.toml`
//! (docs/project-file.md) over the store the [`Locator`] finds, as ps4-abi's serve opened its
//! repository over its store: the modules and the caller corpora of the store, the cross-reference
//! cache and the name hints.

use std::path::{Path, PathBuf};

use atlas_project::{Locator, Project, Tool};

/// The project file's name, at a data repository's root.
pub use atlas_project::PROJECT_FILE;

use crate::api::App;
use crate::launch::Inputs;
use crate::settings::{Settings, Unlocated};

/// A project opened.
pub struct Opened {
    pub app: App,
    /// The library open first.
    pub library: String,
    /// The store it reads.
    pub store: PathBuf,
    /// Every way the data, the store and this orbatlas disagree with the project file
    /// (`Project::check`): shown, never a refusal, since the data can still be read and named.
    pub findings: Vec<String>,
}

/// This orbatlas, as `Project::check` compares it: the measuring digest. The commit is provenance
/// and is not compared, so it is not recorded here.
pub fn running() -> Tool {
    Tool {
        commit: String::new(),
        measuring_digest: atlas_measure::ingest::MEASURING_DIGEST.to_string(),
    }
}

/// The data directories a ps4-abi checkout holds, as a project reads them (ps4-abi decision-42 there).
pub const PS4_ABI_DATA: &[&str] = &[
    "measured",
    "names",
    "external",
    "annotations",
    "hardware",
    "sets",
    "include",
    "man",
];

/// `git` in `checkout`, every GIT_* variable of this process cleared.
fn git(checkout: &Path) -> std::process::Command {
    let mut c = atlas_shared::git::git();
    c.arg("-C").arg(checkout);
    c
}

/// The reference data's clone in `cache` and its commit, as the pins this orbatlas was built with
/// pin them (`[reference]`; the clone the cache's `reference`, else under its home): what
/// [`import_ps4_abi`] is handed by `cargo xtask ps4-abi-project` and the front ends' tests.
pub fn reference(cache: &atlas_project::pins::Cache) -> Result<(PathBuf, String), String> {
    let pins = atlas_project::pins::Pins::built()?;
    Ok((cache.reference(&pins.reference), pins.reference.commit))
}

fn git_out(checkout: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = git(checkout)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} in {}: {}",
            args.join(" "),
            checkout.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// A project at `into` made from ps4-abi's committed data at `commit` in the checkout `checkout`:
/// its data directories as that commit holds them (by `git archive`, never the working tree), and
/// an orbatlas.toml recording that commit and the measuring digest its measured/ names. `into`
/// must not exist or be empty. Nothing is written into the checkout.
pub fn import_ps4_abi(checkout: &Path, commit: &str, into: &Path) -> Result<Project, String> {
    if std::fs::read_dir(into).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{}: not empty", into.display()));
    }
    std::fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    let full = String::from_utf8_lossy(&git_out(
        checkout,
        &["rev-parse", "--verify", &format!("{commit}^{{commit}}")],
    )?)
    .trim()
    .to_string();
    let top = String::from_utf8_lossy(&git_out(checkout, &["ls-tree", "--name-only", &full])?)
        .lines()
        .map(str::to_string)
        .collect::<Vec<_>>();
    let dirs: Vec<&str> = PS4_ABI_DATA
        .iter()
        .copied()
        .filter(|d| top.iter().any(|t| t == d))
        .collect();
    if !dirs.contains(&"measured") {
        return Err(format!("{commit}: ps4-abi's tree holds no measured/"));
    }
    let tar = into.join(".ps4-abi.tar");
    let mut args = vec!["archive", "--format=tar", "-o"];
    let tar_arg = tar.display().to_string();
    args.push(&tar_arg);
    args.push(&full);
    args.extend(dirs.iter().copied());
    git_out(checkout, &args)?;
    let status = std::process::Command::new("tar")
        .arg("-xf")
        .arg(&tar)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| format!("tar: {e}"))?;
    std::fs::remove_file(&tar).map_err(|e| format!("{}: {e}", tar.display()))?;
    if !status.success() {
        return Err(format!("tar -xf {}: {status}", tar.display()));
    }
    let digest = measuring_digest_of(&into.join("measured"))?;
    Project::create(
        into,
        Tool {
            commit: full,
            measuring_digest: digest,
        },
    )
    .map_err(|e| e.to_string())
}

/// The one measuring digest every file directly under `measured` names as its tool's revision.
fn measuring_digest_of(measured: &Path) -> Result<String, String> {
    let mut digests = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(measured).map_err(|e| format!("{}: {e}", measured.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "json") || !path.is_file() {
            continue;
        }
        let doc: serde_json::Value = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        // The measuring tool's revision is its digest (`sha256:`); x86jit's is a git commit.
        for tool in doc["tools"].as_array().into_iter().flatten() {
            if let Some(d) = tool["revision"]
                .as_str()
                .and_then(|r| r.strip_prefix("sha256:"))
            {
                digests.insert(d.to_string());
            }
        }
    }
    match digests.len() {
        1 => Ok(digests.into_iter().next().unwrap_or_default()),
        0 => Err(format!("{}: no measured file", measured.display())),
        _ => Err(format!(
            "{}: its files name {} measuring digests: {digests:?}",
            measured.display(),
            digests.len()
        )),
    }
}

/// The libraries `root` holds a names file for, in order: what opens first unless one is named.
fn named_libraries(root: &Path) -> Vec<String> {
    atlas_generate::generate::libraries(&root.join("names"))
}

/// The project at `dir`, with `library` open (else the first library it names), over the store
/// `locator` finds, with the pinned tools as the front end located them (`settings`, refused only
/// once the project and the store are found); the cross-references and the name hints are kept
/// under `locator`'s home.
pub fn open(
    dir: &Path,
    library: Option<&str>,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    let project = Project::open(dir).map_err(|e| e.to_string())?;
    // The session reads the conventional layout (measured/, names/, external/, annotations/).
    for (role, d) in project.file.data.roles() {
        if d != role {
            return Err(format!(
                "{}: {role} is {d}: orbatlas opens a project with its data where \
                 docs/project-file.md puts it by default, for now",
                dir.join(atlas_project::PROJECT_FILE).display()
            ));
        }
    }
    // ps4-abi ABI-136.4: with `dir` the working directory (`.`), every path the application shows is
    // relative to the project; the launcher names it by where it is.
    let canonical = std::fs::canonicalize(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let root = dir.to_path_buf();
    let store = locator.locate().map_err(|e| e.to_string())?;
    let found = project.check(&running(), locator);
    let digest_note = found
        .iter()
        .position(|f| matches!(f, atlas_project::Finding::Digest { .. }));
    let findings: Vec<String> = found.iter().map(|f| f.to_string()).collect();
    let settings = settings?;
    let library = match library {
        Some(l) => l.to_string(),
        None => named_libraries(&root).into_iter().next().ok_or_else(|| {
            format!(
                "{}: names/ names no library; open one with --library <name>",
                canonical.display()
            )
        })?,
    };
    let home = locator.home.as_deref();
    let hints = home.map(|h| h.join(super::hints::CACHE));
    let inputs = Inputs {
        corpora: Some(store.root.join("ps4").join("callers")),
        xrefs_cache: home.map(atlas_measure::xrefs::cache_dir),
        hints: hints.filter(|h| h.is_dir()),
        home: home.map(Path::to_path_buf),
        sweep_cache: Some(super::measure::sweep_cache(None, home)),
        ..Inputs::new(root, store.root.join("ps4").join("firmware"), settings)
    };
    let shown = canonical.display().to_string();
    let app = App::open(inputs, Some(store.root.clone()), &library, &shown)?
        .noted(findings.clone())
        .regenerable(digest_note);
    Ok(Opened {
        app,
        library,
        store: store.root,
        findings,
    })
}
