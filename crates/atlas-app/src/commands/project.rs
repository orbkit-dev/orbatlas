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

/// `git` in `checkout`, every GIT_* variable of this process cleared.
fn git(checkout: &Path) -> std::process::Command {
    let mut c = atlas_shared::git::git();
    c.arg("-C").arg(checkout);
    c
}

/// The reference data's clone in `cache`, where the pins this orbatlas was built with put it
/// (`[reference]`; the clone the cache's `reference`, else under its home), and the commit its HEAD
/// is now, 40 digits (decision-22: no commit is pinned; the committed HEAD is read, never the
/// working tree): what [`checkout`] is handed by the front ends' tests and `cargo xtask
/// record-spike`. A missing clone, or one with no commit, is refused.
pub fn reference(cache: &atlas_project::pins::Cache) -> Result<(PathBuf, String), String> {
    let pins = atlas_project::pins::Pins::built()?;
    let dir = cache.reference(&pins.reference);
    if !dir.join(".git").exists() {
        return Err(format!(
            "{}: no clone of {} ({}); clone it there or set ORBATLAS_REFERENCE to one",
            dir.display(),
            pins.reference.repository,
            pins.reference.source
        ));
    }
    let head = head(&dir)?;
    Ok((dir, head))
}

/// The commit `clone`'s HEAD is, 40 digits, as git resolves it (every GIT_* variable cleared).
pub fn head(clone: &Path) -> Result<String, String> {
    let out = git_out(clone, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    let head = String::from_utf8_lossy(&out).trim().to_string();
    if head.len() == 40 && head.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(head)
    } else {
        Err(format!("{}: HEAD is {head:?}", clone.display()))
    }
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

/// The project a data repository commits, at `commit` in its clone `clone`, written to `into`: the
/// commit's files (by `git archive`, never the working tree), its orbatlas.toml among them. A commit
/// without an orbatlas.toml at its root is not a project and is refused. `into` must not exist or
/// be empty. Nothing is written into the clone.
pub fn checkout(clone: &Path, commit: &str, into: &Path) -> Result<Project, String> {
    if std::fs::read_dir(into).is_ok_and(|mut d| d.next().is_some()) {
        return Err(format!("{}: not empty", into.display()));
    }
    let full = String::from_utf8_lossy(&git_out(
        clone,
        &["rev-parse", "--verify", &format!("{commit}^{{commit}}")],
    )?)
    .trim()
    .to_string();
    let top = String::from_utf8_lossy(&git_out(clone, &["ls-tree", "--name-only", &full])?)
        .lines()
        .map(str::to_string)
        .collect::<Vec<_>>();
    if !top.iter().any(|t| t == PROJECT_FILE) {
        return Err(format!(
            "{commit} in {}: no {PROJECT_FILE}, so not a project",
            clone.display()
        ));
    }
    std::fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
    let tar = into.join(".checkout.tar");
    let tar_arg = tar.display().to_string();
    git_out(clone, &["archive", "--format=tar", "-o", &tar_arg, &full])?;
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
    Project::open(into).map_err(|e| e.to_string())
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
        review_cache: home.map(|h| h.join(crate::commands::review::CACHE)),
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
