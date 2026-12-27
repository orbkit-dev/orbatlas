// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The project the desktop opens (ATL-5.11): a data repository with its `orbatlas.toml`
//! (docs/project-file.md) over the store the [`Locator`] finds, as ps4-abi's serve opened its
//! repository over its store: the modules and the caller corpora of the store, the cross-reference
//! cache and the name hints.

use std::path::{Path, PathBuf};

use atlas_external::program::Program;

use atlas_project::{Locator, Project, Tool};

/// The project file's name, at a data repository's root.
pub use atlas_project::PROJECT_FILE;

use crate::api::App;
use crate::launch::Inputs;
use crate::settings::{Settings, Unlocated};

/// A project opened.
pub struct Opened {
    pub app: App,
    /// The library open first; none where the project measures none yet (ATL-64).
    pub library: Option<String>,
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

/// Resolve the accepted branch explicitly, independently of HEAD and dirty files.
pub fn branch_head(clone: &Path, branch: &str) -> Result<String, String> {
    let reference = format!("refs/heads/{branch}");
    git_out(clone, &["check-ref-format", &reference])?;
    let out = git_out(
        clone,
        &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
    )?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

fn git_out(checkout: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let out = git(checkout)
        .args(args)
        .answered()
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
        .ended()
        .map_err(|e| format!("tar: {e}"))?;
    std::fs::remove_file(&tar).map_err(|e| format!("{}: {e}", tar.display()))?;
    if !status.success() {
        return Err(format!("tar -xf {}: {status}", tar.display()));
    }
    Project::open(into).map_err(|e| e.to_string())
}

/// The library that opens first on `platform` unless one is named: the first `root`'s names
/// directory holds a file for, else the first measured, else none (a project that measures
/// nothing yet, ATL-64).
pub(crate) fn first_library(root: &Path, platform: &str) -> Option<String> {
    let names = crate::launch::under(root, crate::launch::of_platform("names", platform, ""));
    let measured = crate::launch::under(root, crate::launch::of_platform("measured", platform, ""));
    atlas_generate::generate::libraries(&names)
        .into_iter()
        .next()
        .or_else(|| {
            atlas_generate::generate::measured_libraries(&measured)
                .into_iter()
                .next()
        })
}

/// The `(platform, firmware)` of each firmware group a project's `store.needs` names
/// (`<platform>/firmware/<fw>`), in its order: what it measures from.
fn firmware_needs(project: &Project) -> Vec<(String, String)> {
    project
        .file
        .store
        .needs
        .iter()
        .filter_map(|need| {
            let mut parts = need.splitn(3, '/');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(p), Some("firmware"), Some(fw))
                    if atlas_shared::platforms::is_platform(p) =>
                {
                    Some((p.to_string(), fw.to_string()))
                }
                _ => None,
            }
        })
        .collect()
}

/// The firmware a project's names are for on `platform` (docs/ui/redesign.md 11.7): the first
/// firmware of that platform its `store.needs` names, which [`crate::projects`] writes when it
/// makes one; none where it names none.
pub fn firmware_for(project: &Project, platform: &str) -> Option<String> {
    firmware_needs(project)
        .into_iter()
        .find(|(p, _)| p == platform)
        .map(|(_, f)| f)
}

/// The platform a session of the project starts on when none is asked for: PS4 where the project
/// needs or measures anything of PS4, else the platform of the first firmware it needs (a project
/// made for PS5 alone, ATL-66.5). A selection, as the firmware looked at is: nothing of the project
/// fixes it.
pub fn starting_platform(project: &Project, root: &Path) -> String {
    let ps4 = atlas_format::conventions::DEFAULT_PLATFORM;
    let needs = firmware_needs(project);
    let measures_ps4 = !atlas_generate::generate::measured_libraries(&crate::launch::under(
        root,
        crate::launch::of_platform("measured", ps4, ""),
    ))
    .is_empty();
    if measures_ps4 || needs.iter().any(|(p, _)| p == ps4) {
        return ps4.to_string();
    }
    needs
        .into_iter()
        .next()
        .map_or_else(|| ps4.to_string(), |(p, _)| p)
}

/// The project at `dir`, with `library` open (else the first library it names or measures, else
/// none), over the store `locator` finds, with the pinned tools as the front end located them
/// (`settings`, refused only once the project and the store are found); the cross-references and
/// the name hints are kept under `locator`'s home. The session starts on [`starting_platform`].
pub fn open(
    dir: &Path,
    library: Option<&str>,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    open_on(dir, library, None, locator, settings)
}

/// [`open`], the session started on `platform` where one is asked for (ATL-66.5: it opens that
/// platform's measured/ and names/ directories), its names for the firmware the project needs of it.
pub fn open_on(
    dir: &Path,
    library: Option<&str>,
    platform: Option<&str>,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    open_with(
        dir,
        library,
        platform,
        locator,
        settings,
        false,
        Firmware::Needed(None),
    )
}

/// A project for a read-only front end: no persistent cross-reference or decompiler caches.
/// All project and store queries remain the same as the desktop's.
pub fn open_read_only(
    dir: &Path,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    open_read_only_on(dir, None, None, locator, settings)
}

/// A read-only session on the requested platform and a firmware the project needs there.
/// Omitted selectors retain the project's ordinary starting platform and firmware.
pub fn open_read_only_on(
    dir: &Path,
    platform: Option<&str>,
    firmware: Option<&str>,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    open_with(
        dir,
        None,
        platform,
        locator,
        settings,
        true,
        Firmware::Needed(firmware),
    )
}

/// A describe worktree opened on the queue's exact image, including a returned older image.
/// Persistent C/xref caches remain disabled; writes use the ordinary submission/save gates.
pub fn open_description(
    dir: &Path,
    id: &atlas_api::ReviewFunctionId,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    id.function
        .require_base_image()
        .map_err(|e| e.to_string())?;
    open_with(
        dir,
        Some(&id.function.library),
        Some(&id.platform),
        locator,
        settings,
        true,
        Firmware::Description(&id.firmware),
    )
}

/// A session on `platform` and any `firmware` its annotations are of, whichever the project needs.
pub(crate) fn open_recorded(
    dir: &Path,
    platform: &str,
    firmware: &str,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
) -> Result<Opened, String> {
    open_with(
        dir,
        None,
        Some(platform),
        locator,
        settings,
        true,
        Firmware::Description(firmware),
    )
}

/// Session selectors must name a project need; a returned description or a saved
/// annotations file can name an older image.
enum Firmware<'a> {
    Needed(Option<&'a str>),
    Description(&'a str),
}

fn open_with(
    dir: &Path,
    library: Option<&str>,
    platform: Option<&str>,
    locator: &Locator,
    settings: Result<Settings, Unlocated>,
    read_only: bool,
    requested_firmware: Firmware<'_>,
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
    let platform = match platform {
        Some(p) if atlas_shared::platforms::is_platform(p) => p.to_string(),
        Some(p) => {
            return Err(format!(
                "{p} is no platform: one of {}",
                atlas_shared::platforms::PLATFORMS.join(", ")
            ))
        }
        None => starting_platform(&project, &root),
    };
    let requested_firmware = match requested_firmware {
        Firmware::Needed(Some(fw)) => {
            if !firmware_needs(&project)
                .iter()
                .any(|(p, f)| p == &platform && f == fw)
            {
                return Err(format!(
                    "{platform} firmware {fw} is not needed by this project"
                ));
            }
            Some(fw)
        }
        Firmware::Needed(None) => None,
        Firmware::Description(fw) => Some(fw),
    };
    let firmware = requested_firmware
        .map(str::to_string)
        .or_else(|| firmware_for(&project, &platform));
    let library = library
        .map(str::to_string)
        .or_else(|| first_library(&root, &platform));
    let home = locator.home.as_deref();
    let hints = home.map(|h| h.join(super::hints::CACHE));
    let inputs = Inputs {
        corpora: Some(store.root.clone()),
        xrefs_cache: home
            .filter(|_| !read_only)
            .map(atlas_measure::xrefs::cache_dir),
        hints: hints.filter(|h| h.is_dir()),
        home: home.map(Path::to_path_buf),
        sweep_cache: Some(super::measure::sweep_cache(None, home)),
        review_cache: home.map(|h| h.join(crate::commands::review::CACHE)),
        // ATL-84: the callers' C kept across runs, in the app's cache beside the review's.
        c_cache: home
            .filter(|_| !read_only)
            .map(|h| h.join(crate::commands::kept_c::CACHE)),
        ..Inputs::new(root, store.root.clone(), settings)
    };
    // ATL-66.5: the session opens the platform's measured/ and names/ directories.
    let inputs = Inputs {
        platform: Some(platform),
        firmware: requested_firmware.map(str::to_string),
        ..inputs
    };
    let shown = canonical.display().to_string();
    let app = App::opened(inputs, Some(store.root.clone()), library.as_deref(), &shown)?
        .noted(findings.clone())
        .regenerable(digest_note)
        .made_for(firmware);
    Ok(Opened {
        app,
        library,
        store: store.root,
        findings,
    })
}

/// Every platform the project holds (ATL-66.5, decision-20), each with the firmware its names are
/// for there: those its `store.needs` names a firmware of, in the order of the platforms, and PS4
/// with none where it measures PS4 and needs none of it. A project file that does not read holds
/// none.
pub fn held_platforms(root: &Path) -> Vec<(String, Option<String>)> {
    let Ok(project) = Project::open(root) else {
        return Vec::new();
    };
    let needs = firmware_needs(&project);
    let ps4 = atlas_format::conventions::DEFAULT_PLATFORM;
    let measures_ps4 = !atlas_generate::generate::measured_libraries(&crate::launch::under(
        root,
        crate::launch::of_platform("measured", ps4, ""),
    ))
    .is_empty();
    atlas_shared::platforms::PLATFORMS
        .iter()
        .filter_map(|p| match needs.iter().find(|(q, _)| q == p) {
            Some((_, f)) => Some((p.to_string(), Some(f.clone()))),
            None if *p == ps4 && measures_ps4 => Some((p.to_string(), None)),
            None => None,
        })
        .collect()
}

/// `<platform>/firmware/<firmware>` written into the project's `store.needs` (ATL-66.5: a platform
/// joins the project with that firmware), unless it is there; the file validated as it is saved.
pub fn join(root: &Path, platform: &str, firmware: &str) -> Result<(), String> {
    let mut project = Project::open(root).map_err(|e| e.to_string())?;
    let group = format!("{platform}/firmware/{firmware}");
    if !project.file.store.needs.contains(&group) {
        project.file.store.needs.push(group);
        project.save().map_err(|e| e.to_string())?;
    }
    Ok(())
}
