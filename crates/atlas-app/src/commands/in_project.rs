// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measure --library <name>` and `measure --all` in a project (ATL-11): the inputs of a library
//! found in the project file and the store, then measured by the per-image form's own path
//! ([`super::measure`]); and every file of measured/ regenerated as ps4-abi's ingest regenerated it
//! (its regen script and check.sh at f6c51e4, carried as atlas-measure's parity test until ATL-11).
//! The rules a library's inputs are found by are docs/measure.md's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_measure::ceilings::Corpus;
use atlas_measure::ingest::{ingest, render};
use atlas_project::pins::{Cache, Tree};
use atlas_project::{Locator, Project, Store};
use serde_json::Value;

use super::measure::{options, Measure};
use super::Io;

/// Where a firmware's system modules lie below `<store>/<platform>/firmware/<fw>`: the images a
/// library is looked for in, and the caller corpus every library is measured with.
pub const SYSTEM_LIB: &str = "system/common/lib";

/// The project pin FreeBSD's syscall table is read at, for a library of libkernel's module.
pub const FREEBSD_PIN: &str = "freebsd-11";

/// The module whose libraries are measured with FreeBSD's syscall table (ps4-abi decision-4), on
/// PS4 alone: PS5 carries no syscall table (decision-20).
const KERNEL_MODULE: &str = "libkernel";

/// PS4, the platform an absent `platform` means.
const PS4: &str = atlas_format::conventions::DEFAULT_PLATFORM;

/// How the system modules of `platform` are named as a caller corpus: PS4's as ps4-abi named them,
/// another platform's with its name.
pub fn callers_name(platform: &str, firmware: &str) -> String {
    if platform == PS4 {
        format!("system modules, /{SYSTEM_LIB}, firmware {firmware}")
    } else {
        format!(
            "system modules, /{SYSTEM_LIB}, {} firmware {firmware}",
            platform.to_uppercase()
        )
    }
}

/// A store group as its images' refusal names it: `firmware 11.00` for PS4's, `ps5 firmware 7.00`
/// for another platform's.
fn words_of(group: &str) -> String {
    let mut parts = group.splitn(3, '/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(PS4), Some("firmware"), Some(fw)) => format!("firmware {fw}"),
        (Some(p), Some("firmware"), Some(fw)) => format!("{p} firmware {fw}"),
        _ => group.to_string(),
    }
}

/// Where a platform's measurements lie below measured/ (ps4-abi decision-29 §1): PS4's in measured/
/// itself, another platform's in `measured/<platform>/`, `""` or `"<platform>/"`.
pub fn platform_dir(platform: &str) -> String {
    if platform == PS4 {
        String::new()
    } else {
        format!("{platform}/")
    }
}

/// What `measure --library` or `measure --all` was asked.
#[derive(Debug, Clone, Default)]
pub struct InProject {
    /// The project's directory.
    pub root: PathBuf,
    /// One library, or every file of measured/ when `None` (`--all`).
    pub library: Option<String>,
    /// The platform measured (`--platform`); the project's when not given ([`default_platform`]).
    /// `--all` measures every platform `store.needs` names a firmware of.
    pub platform: Option<String>,
    /// The firmware whose modules are measured; the platform's reference firmware unless given
    /// ([`Context::reference`]).
    pub firmware: Option<String>,
    /// `--library`: the file written in place of the project's; `--all`: the directory written in
    /// place of the project's measured/.
    pub out: Option<PathBuf>,
    pub stdout: bool,
    /// Compare with what is there and write nothing.
    pub check: bool,
    /// Where each caller image's sweep is kept; `None` recomputes every one.
    pub sweep_cache: Option<PathBuf>,
}

/// A library's inputs, as the per-image form takes them, and what was seen and not measured.
#[derive(Debug, Clone)]
pub struct Found {
    pub measure: Measure,
    pub notes: Vec<String>,
}

impl Found {
    /// The per-image command line these inputs are.
    pub fn command_line(&self) -> String {
        let m = &self.measure;
        let mut line = vec![
            "measure".to_string(),
            "--image".into(),
            m.image.display().to_string(),
            "--library".into(),
            m.library.clone(),
        ];
        if let Some(p) = m.platform.as_ref().filter(|p| p.as_str() != PS4) {
            line.extend(["--platform".into(), p.clone()]);
        }
        if let (Some(from), Some(commit)) = (&m.kernel_arity_from, &m.kernel_arity_commit) {
            line.extend([
                "--kernel-arity-from".into(),
                from.display().to_string(),
                "--kernel-arity-commit".into(),
                commit.clone(),
            ]);
        }
        if let (Some(dir), Some(name)) = (&m.callers, &m.callers_name) {
            line.extend([
                "--callers".into(),
                dir.display().to_string(),
                "--callers-name".into(),
                format!("'{name}'"),
            ]);
        }
        for p in &m.other_images {
            line.extend(["--other-image".into(), p.display().to_string()]);
        }
        for p in &m.system_images {
            line.extend(["--system-image".into(), p.display().to_string()]);
        }
        line.join(" ")
    }
}

/// One image of a firmware's system modules: its file name, its module and the libraries it exports.
#[derive(Debug, Clone)]
struct Image {
    name: String,
    module: Option<String>,
    libraries: Vec<String>,
    /// The platform it is laid out for (`ps4`, `ps5`).
    platform: &'static str,
    /// Each export as `(library, nid)`.
    exports: Vec<(String, String)>,
}

/// A project over its store and the pinned inputs, with each firmware's images read once.
pub struct Context {
    pub project: Project,
    pub store: Store,
    pub cache: Cache,
    pub sweep_cache: Option<PathBuf>,
    images: BTreeMap<String, Vec<Image>>,
}

impl Context {
    /// The project at `root` over the store `locator` finds.
    pub fn open(
        root: &Path,
        locator: &Locator,
        cache: Cache,
        sweep_cache: Option<PathBuf>,
    ) -> Result<Context, String> {
        let project = Project::open(root).map_err(|e| e.to_string())?;
        let store = locator.locate().map_err(|e| e.to_string())?;
        Ok(Context {
            project,
            store,
            cache,
            sweep_cache,
            images: BTreeMap::new(),
        })
    }

    fn project_file(&self) -> String {
        self.project
            .root
            .join(atlas_project::PROJECT_FILE)
            .display()
            .to_string()
    }

    /// The project's measured/.
    pub fn measured(&self) -> PathBuf {
        self.project
            .dir("measured")
            .unwrap_or_else(|| self.project.root.join("measured"))
    }

    /// The platforms the project measures, in [`atlas_shared::platforms::PLATFORMS`]' order: those
    /// `store.needs` names a firmware of (`<platform>/firmware/<fw>`). What `measure --all` covers.
    pub fn platforms(&self) -> Vec<String> {
        platforms_of(&self.project)
    }

    /// `platform`'s reference firmware: PS4's is the reference (ps4-abi decision-23,
    /// `measured/<lib>.json`); another platform's is the first firmware of it `store.needs` names,
    /// the one the project's names are for (docs/ui/redesign.md 11.7), measured into
    /// `measured/<platform>/<lib>.json` (ps4-abi decision-29 §1).
    pub fn reference(&self, platform: &str) -> Result<String, String> {
        if platform == PS4 {
            return Ok(atlas_format::conventions::REFERENCE.to_string());
        }
        firmwares_of(&self.project, platform)
            .into_iter()
            .next()
            .ok_or_else(|| {
                format!(
                    "{}: store.needs names no {platform}/firmware/<fw>, so the project measures \
                     nothing of {platform}",
                    self.project_file()
                )
            })
    }

    /// `platform`'s `firmware`'s system modules, the project needing them and the store holding
    /// them, or why not.
    fn system_lib(&self, platform: &str, firmware: &str) -> Result<PathBuf, String> {
        if !atlas_shared::platforms::is_platform(platform) {
            return Err(format!(
                "{platform:?} is not a platform: {}",
                atlas_shared::platforms::PLATFORMS.join(" or ")
            ));
        }
        let group = format!("{platform}/firmware/{firmware}");
        if !self.project.file.store.needs.contains(&group) {
            return Err(format!(
                "{}: store.needs has no {group}, so the project measures nothing of {}",
                self.project_file(),
                words_of(&group)
            ));
        }
        let dir = self.store.firmware(platform, firmware).join(SYSTEM_LIB);
        if !dir.is_dir() {
            return Err(format!(
                "the store at {} holds no {group}/{SYSTEM_LIB} (add it with `store add-firmware`)",
                self.store.root.display()
            ));
        }
        Ok(dir)
    }

    /// Every image of `dir`, read once per store group (`<platform>/firmware/<fw>`). An image that
    /// does not read (a file of the directory that is no Sony image among them) is refused, naming
    /// it and why: nothing in the store's system modules is left out unsaid.
    fn images(&mut self, group: &str, dir: &Path) -> Result<&[Image], String> {
        if !self.images.contains_key(group) {
            let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect();
            paths.sort();
            let mut images = Vec::new();
            let mut unread = Vec::new();
            for path in paths {
                let read = std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(atlas_image::sce::unwrap_self)
                    .and_then(|elf| {
                        atlas_image::sce::SceImage::parse(&elf).map_err(|e| e.to_string())
                    });
                match read {
                    Ok(sce) => images.push(Image {
                        name: path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        module: sce.module,
                        libraries: sce.libraries,
                        platform: sce.platform.name(),
                        exports: sce
                            .exports
                            .into_iter()
                            .map(|e| (e.library, e.nid))
                            .collect(),
                    }),
                    Err(why) => unread.push(format!("{}: {why}", path.display())),
                }
            }
            if !unread.is_empty() {
                return Err(format!(
                    "{} of the store's images of {} do not read: {}",
                    unread.len(),
                    words_of(group),
                    unread.join("; ")
                ));
            }
            self.images.insert(group.to_string(), images);
        }
        Ok(self.images.get(group).map_or(&[], Vec::as_slice))
    }

    /// The libraries the images of PS4's `firmware`'s system modules export, every one: what can
    /// be measured there (ATL-12).
    pub fn libraries(&mut self, firmware: &str) -> Result<BTreeSet<String>, String> {
        self.libraries_on(PS4, firmware)
    }

    /// The libraries the images of `platform`'s `firmware`'s system modules laid out for that
    /// platform export: what can be measured there.
    pub fn libraries_on(
        &mut self,
        platform: &str,
        firmware: &str,
    ) -> Result<BTreeSet<String>, String> {
        let dir = self.system_lib(platform, firmware)?;
        let group = format!("{platform}/firmware/{firmware}");
        Ok(self
            .images(&group, &dir)?
            .iter()
            .filter(|i| i.platform == platform)
            .flat_map(|i| i.libraries.iter().cloned())
            .collect())
    }

    /// The NIDs each library exports on `platform`'s `firmware`, by library, every image of its
    /// system modules laid out for that platform read once (ATL-66.5: where a function is on
    /// another platform the project holds, before that platform is measured).
    pub fn exports_on(
        &mut self,
        platform: &str,
        firmware: &str,
    ) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
        let dir = self.system_lib(platform, firmware)?;
        let group = format!("{platform}/firmware/{firmware}");
        let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for i in self
            .images(&group, &dir)?
            .iter()
            .filter(|i| i.platform == platform)
        {
            for (library, nid) in &i.exports {
                out.entry(library.clone()).or_default().insert(nid.clone());
            }
        }
        Ok(out)
    }

    /// FreeBSD 11's syscalls.master at the project's pin, and the commit it is recorded by.
    fn kernel_table(&self, library: &str) -> Result<(PathBuf, String), String> {
        let pin = self.project.file.pins.get(FREEBSD_PIN).ok_or_else(|| {
            format!(
                "{library} is of {KERNEL_MODULE}'s module, measured with FreeBSD's syscall table: \
                 {} pins no {FREEBSD_PIN}",
                self.project_file()
            )
        })?;
        let commit = pin
            .commit
            .clone()
            .ok_or_else(|| format!("{}: {FREEBSD_PIN} pins no commit", self.project_file()))?;
        let tree = Tree {
            name: "11".into(),
            commit,
            source: pin.source.clone(),
        };
        let master = self.cache.freebsd(&tree).join("sys/kern/syscalls.master");
        if !master.is_file() {
            return Err(format!(
                "{library} needs FreeBSD's syscall table: no {} (run `cargo xtask bootstrap`)",
                master.display()
            ));
        }
        Ok((master, tree.short().to_string()))
    }

    /// The inputs `library` of `platform`'s `firmware` is measured from (docs/measure.md): the
    /// image named after it, else the image of the module the images exporting it share; that
    /// image's `<stem>_sys.sprx` as a system image and `<stem>ForNeoMode.sprx` as a variant when
    /// either exports it; on PS4, FreeBSD's table for libkernel's module (PS5 has none,
    /// decision-20); the system modules as callers. Only the images laid out for `platform` are
    /// looked at; one laid out for the other is named in a note (a PS5 firmware carries a PS4
    /// image, the 7.00 dump's store.prx). A library no image of the store exports is refused,
    /// naming where it was looked for.
    pub fn find(&mut self, platform: &str, library: &str, firmware: &str) -> Result<Found, String> {
        let dir = self.system_lib(platform, firmware)?;
        let group = format!("{platform}/firmware/{firmware}");
        let all = self.images(&group, &dir)?.to_vec();
        let mut notes = Vec::new();
        for other in all
            .iter()
            .filter(|i| i.platform != platform && i.libraries.iter().any(|l| l == library))
        {
            notes.push(format!(
                "{} also exports {library}, laid out for {}; not measured as {platform}'s",
                other.name, other.platform
            ));
        }
        let images: Vec<Image> = all.into_iter().filter(|i| i.platform == platform).collect();
        let exporters: Vec<&Image> = images
            .iter()
            .filter(|i| i.libraries.iter().any(|l| l == library))
            .collect();
        let at = || format!("{group}/{SYSTEM_LIB}");
        if exporters.is_empty() {
            return Err(format!(
                "{library}: no image of the store's {} exports it (the store is {})",
                at(),
                self.store.root.display()
            ));
        }
        let own = format!("{library}.sprx");
        let base = match exporters.iter().find(|i| i.name == own) {
            Some(i) => (*i).clone(),
            None => {
                let modules: BTreeSet<&str> = exporters
                    .iter()
                    .filter_map(|i| i.module.as_deref())
                    .collect();
                let of_module = match modules.iter().collect::<Vec<_>>().as_slice() {
                    [m] => {
                        let named = format!("{m}.sprx");
                        images
                            .iter()
                            .find(|i| i.name == named && i.module.as_deref() == Some(**m))
                    }
                    _ => None,
                };
                of_module.cloned().ok_or_else(|| {
                    format!(
                        "{library}: no {own} in the store's {}, and the images exporting it ({}) \
                         share no module whose image is there",
                        at(),
                        exporters
                            .iter()
                            .map(|i| i.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })?
            }
        };
        let stem = base.name.trim_end_matches(".sprx").to_string();
        let (system, variant) = (format!("{stem}_sys.sprx"), format!("{stem}ForNeoMode.sprx"));
        let mut measure = Measure {
            image: dir.join(&base.name),
            library: library.to_string(),
            platform: Some(platform.to_string()),
            callers: Some(dir.clone()),
            callers_name: Some(callers_name(platform, firmware)),
            sweep_cache: self.sweep_cache.clone(),
            ..Measure::default()
        };
        for other in exporters.iter().filter(|i| i.name != base.name) {
            if other.module != base.module {
                notes.push(format!(
                    "{} also exports {library}, of another module ({}); not measured",
                    other.name,
                    other.module.as_deref().unwrap_or("none")
                ));
            } else if other.name == system {
                measure.system_images.push(dir.join(&other.name));
            } else if other.name == variant {
                measure.other_images.push(dir.join(&other.name));
            } else {
                notes.push(format!(
                    "{} also exports {library}; neither {system} nor {variant}, so not measured \
                     beside {}",
                    other.name, base.name
                ));
            }
        }
        if base.module.as_deref() == Some(KERNEL_MODULE) {
            if platform == PS4 {
                let (master, commit) = self.kernel_table(library)?;
                measure.kernel_arity_from = Some(master);
                measure.kernel_arity_commit = Some(commit);
            } else {
                notes.push(format!(
                    "{library} is of {KERNEL_MODULE}'s module: {platform} carries no syscall \
                     table (decision-20), so FreeBSD's is not read and what it would give is \
                     recorded as not established"
                ));
            }
        }
        Ok(Found { measure, notes })
    }
}

/// The firmwares of `platform` the project's `store.needs` names (`<platform>/firmware/<fw>`), in
/// its order.
fn firmwares_of(project: &Project, platform: &str) -> Vec<String> {
    project
        .file
        .store
        .needs
        .iter()
        .filter_map(|g| {
            let mut parts = g.splitn(3, '/');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(p), Some("firmware"), Some(fw)) if p == platform => Some(fw.to_string()),
                _ => None,
            }
        })
        .collect()
}

/// The platforms of [`atlas_shared::platforms::PLATFORMS`] the project's `store.needs` names a
/// firmware of, in that order.
fn platforms_of(project: &Project) -> Vec<String> {
    atlas_shared::platforms::PLATFORMS
        .iter()
        .filter(|p| !firmwares_of(project, p).is_empty())
        .map(|p| p.to_string())
        .collect()
}

/// The platform `measure --library` measures when none is given: PS4 where the project needs a
/// PS4 firmware (or none at all), else the first platform it needs a firmware of.
pub fn default_platform(project: &Project) -> String {
    let platforms = platforms_of(project);
    if platforms.is_empty() || platforms.iter().any(|p| p == PS4) {
        PS4.to_string()
    } else {
        platforms[0].clone()
    }
}

/// `measure --library` or `measure --all` in the project `m.root`, over the store `locator` finds
/// and the pinned inputs under `cache`. 0 measured (or, with `check`, current), 1 refused or a
/// difference, 2 usage.
pub fn in_project(m: &InProject, locator: &Locator, cache: Cache, io: &mut Io<'_>) -> i32 {
    if m.library.is_none() {
        if m.stdout {
            io.err("measure --all writes files: --stdout is for --library or --image");
            return super::USAGE;
        }
        if m.firmware.is_some() {
            io.err(
                "measure --all measures every firmware measured/ holds: --firmware is for --library",
            );
            return super::USAGE;
        }
        if m.platform.is_some() {
            io.err(
                "measure --all measures every platform store.needs names a firmware of: \
                 --platform is for --library",
            );
            return super::USAGE;
        }
    }
    let mut ctx = match Context::open(&m.root, locator, cache, m.sweep_cache.clone()) {
        Ok(c) => c,
        Err(e) => {
            io.err(&format!("Error: {e}"));
            return 1;
        }
    };
    match &m.library {
        Some(library) => one(&mut ctx, library, m, io),
        None => all(&mut ctx, m.out.as_deref(), m.check, io),
    }
}

/// Where a library of `platform`'s `firmware` lies below measured/, `reference` the platform's
/// reference firmware ([`Context::reference`]): `<lib>.json` or `firmware/<fw>/<lib>.json` in the
/// platform's root, measured/ for PS4 and `measured/<platform>/` for another (ps4-abi decision-29
/// §1).
pub fn rel_of(platform: &str, library: &str, firmware: &str, reference: &str) -> String {
    let root = platform_dir(platform);
    if firmware == reference {
        format!("{root}{library}.json")
    } else {
        format!("{root}firmware/{firmware}/{library}.json")
    }
}

fn one(ctx: &mut Context, library: &str, m: &InProject, io: &mut Io<'_>) -> i32 {
    let platform = m
        .platform
        .clone()
        .unwrap_or_else(|| default_platform(&ctx.project));
    let reference = match ctx.reference(&platform) {
        Ok(r) => r,
        Err(e) => {
            io.err(&format!("Error: {e}"));
            return 1;
        }
    };
    let firmware = m.firmware.clone().unwrap_or_else(|| reference.clone());
    let found = match ctx.find(&platform, library, &firmware) {
        Ok(f) => f,
        Err(e) => {
            io.err(&format!("Error: {e}"));
            return 1;
        }
    };
    let out = m.out.clone().unwrap_or_else(|| {
        ctx.measured()
            .join(rel_of(&platform, library, &firmware, &reference))
    });
    if !m.check {
        return measure_found(found, &out, m.stdout, io);
    }
    for note in &found.notes {
        io.err(&format!("note: {note}"));
    }
    io.err(&format!("inputs: {}", found.command_line()));
    let text = match measured_text(&found.measure) {
        Ok((text, _)) => text,
        Err(e) => {
            io.err(&format!("Error: {e}"));
            return 1;
        }
    };
    if std::fs::read_to_string(&out).ok().as_deref() == Some(text.as_str()) {
        io.out(&format!("{}: current", out.display()));
        0
    } else {
        io.err(&format!("{}: not what its inputs give now", out.display()));
        1
    }
}

/// `found` measured into `out` (or to `io`'s out with `stdout`) by the per-image form's path, its
/// notes and its per-image command line printed first: `measure --library`, and the desktop's
/// Measure this library (ATL-12), which gives a file beside measured/ that it moves into place.
pub fn measure_found(found: Found, out: &Path, stdout: bool, io: &mut Io<'_>) -> i32 {
    for note in &found.notes {
        io.err(&format!("note: {note}"));
    }
    io.err(&format!("inputs: {}", found.command_line()));
    let per_image = Measure {
        out: Some(out.to_path_buf()),
        stdout,
        ..found.measure
    };
    // A platform's root (measured/ps5/) or a firmware's may not be there yet.
    if let Some(dir) = out.parent().filter(|_| !stdout) {
        if let Err(e) = std::fs::create_dir_all(dir) {
            io.err(&format!("Error: {}: {e}", dir.display()));
            return 1;
        }
    }
    super::measure::measure(&per_image, io)
}

/// The measured file `m` gives, rendered, and its document: the per-image form's path.
fn measured_text(m: &Measure) -> Result<(String, Value), String> {
    let options = options(m)?;
    let doc = ingest(&m.image, &options).map_err(|e| e.to_string())?;
    Ok((render(&doc), doc))
}

/// The `.json` files directly in `dir`, by name without the extension, sorted.
fn json_stems(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".json").map(str::to_string)
        })
        .collect();
    out.sort();
    out
}

/// Every file below `dir`, relative to it with `/`.
fn files(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, root, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// What a caller corpus's file was made from, read back from it (ps4-abi's `ingest-callers
/// --regenerate`): its corpus id and name and its budget.
struct CorpusSpec {
    rel: String,
    id: String,
    name: String,
    budget: Option<u64>,
}

fn corpus_spec(measured: &Path, rel: &str) -> Result<(String, CorpusSpec), String> {
    let path = measured.join(rel);
    let doc: Value = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let field = |v: &Value, what: &str| {
        v.as_str()
            .map(str::to_string)
            .ok_or_else(|| format!("{}: no {what}", path.display()))
    };
    Ok((
        field(&doc["library"], "library")?,
        CorpusSpec {
            rel: rel.to_string(),
            id: field(&doc["corpus"]["id"], "corpus.id")?,
            name: field(&doc["corpus"]["name"], "corpus.name")?,
            budget: doc["budget"].as_u64(),
        },
    ))
}

/// What `--all` writes or compares, file by file.
struct Sink<'s, 'i> {
    to: PathBuf,
    check: bool,
    given: BTreeSet<String>,
    bad: usize,
    written: usize,
    io: &'s mut Io<'i>,
}

impl Sink<'_, '_> {
    fn emit(&mut self, rel: &str, text: &str) {
        self.given.insert(rel.to_string());
        let path = self.to.join(rel);
        if self.check {
            match std::fs::read_to_string(&path) {
                Ok(there) if there == text => {}
                Ok(_) => self.fail(&format!("{}: not what its inputs give now", path.display())),
                Err(_) => self.fail(&format!("{}: missing", path.display())),
            }
            return;
        }
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, text));
        match written {
            Ok(()) => {
                self.written += 1;
                self.io.err(&format!("measure: {}", path.display()));
            }
            Err(e) => self.fail(&format!("{}: {e}", path.display())),
        }
    }

    fn fail(&mut self, line: &str) {
        self.io.err(line);
        self.bad += 1;
    }
}

/// `measure --all`: every file of measured/ regenerated (ps4-abi's ingest, regen script and
/// check.sh): each `<lib>.json` from the store at the reference firmware and each
/// `firmware/<fw>/<lib>.json` at its own, both as `--library` finds their inputs; each
/// `callers/<id>/<lib>.json` from the corpus `<id>` with what its file records of the corpus; and
/// `hardware/` (and each `firmware/<fw>/hardware/`) from the project's hardware/ as `ingest-klog`
/// gives it. Written into `out` (by default the project's measured/), or with `check` compared
/// with it, writing nothing. A file there that nothing gives is reported, never removed.
///
/// Into the project's own measured/, it is the desktop's Regenerate ([`super::jobs::regenerate`]):
/// measured/ is swapped only once every file was made, and the measuring digest is recorded.
fn all(ctx: &mut Context, out: Option<&Path>, check: bool, io: &mut Io<'_>) -> i32 {
    if out.is_none() && !check {
        return super::jobs::regenerate(ctx, io);
    }
    let to = out.map_or_else(|| ctx.measured(), Path::to_path_buf);
    match all_into(ctx, &to, &to, check, &|| false, io) {
        Ran::Done(code) => code,
        Ran::Cancelled => 1,
    }
}

/// How [`all_into`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// 0 every file given (and, with `check`, current), 1 a difference or a failure.
    Done(i32),
    /// `cancelled` answered true between two files: what was written so far is not every file.
    Cancelled,
}

/// The files measured/ holds that `measure --all` regenerates, README.md aside: how many it
/// writes when it succeeds.
pub fn regenerated(ctx: &Context) -> usize {
    let measured = ctx.measured();
    let mut there = BTreeSet::new();
    files(&measured, &measured, &mut there);
    there.remove("README.md");
    there.len()
}

/// `measure --all` written into (or, with `check`, compared with) `to`, every file of the
/// project's measured/ regenerated; a file of `there` that nothing gives is a failure (`there` is
/// `to` for atlas-cli, the project's measured/ for the desktop's Regenerate, which writes into a
/// directory beside it, ATL-12). `cancelled` is asked before each file.
pub fn all_into(
    ctx: &mut Context,
    to: &Path,
    there: &Path,
    check: bool,
    cancelled: &dyn Fn() -> bool,
    io: &mut Io<'_>,
) -> Ran {
    let measured = ctx.measured();
    let mut sink = Sink {
        to: to.to_path_buf(),
        check,
        given: BTreeSet::new(),
        bad: 0,
        written: 0,
        io,
    };
    // PS4 always, as before; every other platform store.needs names a firmware of (ATL-66.3), each
    // from its own root, measured/<platform>/ (ps4-abi decision-29 §1).
    let mut platforms = vec![PS4.to_string()];
    platforms.extend(ctx.platforms().into_iter().filter(|p| p != PS4));
    for platform in &platforms {
        let base = measured.join(platform_dir(platform));
        let reference = match ctx.reference(platform) {
            Ok(r) => r,
            Err(e) => {
                sink.fail(&format!("{}: {e}", base.display()));
                continue;
            }
        };
        // The caller corpora's files, by the library each is of.
        let mut by_library: BTreeMap<String, Vec<CorpusSpec>> = BTreeMap::new();
        let mut committed = BTreeSet::new();
        files(&base.join("callers"), &measured, &mut committed);
        for rel in &committed {
            match corpus_spec(&measured, rel) {
                Ok((library, spec)) => by_library.entry(library).or_default().push(spec),
                Err(e) => {
                    sink.given.insert(rel.clone());
                    sink.fail(&e);
                }
            }
        }
        let mut roots = vec![(reference.clone(), base.clone())];
        for fw in atlas_format::roots::firmware_dirs(&base) {
            let dir = base.join("firmware").join(&fw);
            roots.push((fw, dir));
        }
        for (firmware, dir) in &roots {
            for library in json_stems(dir) {
                if cancelled() {
                    return Ran::Cancelled;
                }
                let rel = rel_of(platform, &library, firmware, &reference);
                let made = ctx
                    .find(platform, &library, firmware)
                    .and_then(|found| {
                        for note in &found.notes {
                            sink.io.err(&format!("note: {library}: {note}"));
                        }
                        measured_text(&found.measure)
                    })
                    .and_then(|(text, doc)| {
                        let faults = atlas_format::validate::check_value(&doc, true);
                        match faults.first() {
                            None => Ok((text, doc)),
                            Some(f) => Err(format!(
                                "{} fault(s), the first {}: {}: {}",
                                faults.len(),
                                f.at,
                                f.code,
                                f.message
                            )),
                        }
                    });
                let doc = match made {
                    Ok((text, doc)) => {
                        sink.emit(&rel, &text);
                        doc
                    }
                    Err(e) => {
                        sink.given.insert(rel.clone());
                        sink.fail(&format!("{}: {e}", measured.join(&rel).display()));
                        continue;
                    }
                };
                if *firmware != reference {
                    continue;
                }
                for spec in by_library.remove(&library).unwrap_or_default() {
                    if cancelled() {
                        return Ran::Cancelled;
                    }
                    match corpus(ctx, platform, &doc, &spec) {
                        Ok(text) => sink.emit(&spec.rel, &text),
                        Err(e) => {
                            sink.given.insert(spec.rel.clone());
                            sink.fail(&format!("{}: {e}", measured.join(&spec.rel).display()));
                        }
                    }
                }
            }
        }
        for (library, specs) in by_library {
            for spec in specs {
                sink.given.insert(spec.rel.clone());
                sink.fail(&format!(
                    "{}: its callee, measured/{}{library}.json, is not measured",
                    measured.join(&spec.rel).display(),
                    platform_dir(platform)
                ));
            }
        }
    }
    let hardware = ctx
        .project
        .dir("hardware")
        .unwrap_or_else(|| ctx.project.root.join("hardware"));
    let external = ctx
        .project
        .dir("external")
        .unwrap_or_else(|| ctx.project.root.join("external"))
        .join("ps4libdoc");
    if cancelled() {
        return Ran::Cancelled;
    }
    match super::klog::given(&hardware, &external) {
        Ok(given) => {
            for g in given {
                for f in &g.faults {
                    sink.fail(&format!("{}:{f}", measured.join(&g.rel).display()));
                }
                sink.emit(&g.rel, &g.text);
            }
        }
        Err(e) => sink.fail(&format!("FAILED  {e}")),
    }
    // measured/README.md is a person's, not an output.
    let mut held = BTreeSet::new();
    files(there, there, &mut held);
    held.remove("README.md");
    let stale: Vec<String> = held.difference(&sink.given).cloned().collect();
    for rel in stale {
        sink.fail(&format!(
            "{}: nothing measure --all regenerates gives this file",
            there.join(&rel).display()
        ));
    }
    let (n, bad) = (sink.given.len(), sink.bad);
    if bad > 0 {
        sink.io.err(&format!("{bad} difference(s) or failure(s)"));
    } else if check {
        sink.io.out(&format!(
            "{}: {n} file(s), each what its inputs give now",
            sink.to.display()
        ));
    } else {
        sink.io.out(&format!(
            "{}: {} file(s) written",
            sink.to.display(),
            sink.written
        ));
    }
    Ran::Done(i32::from(bad > 0))
}

/// `callers/<id>/<lib>.json` for the callee `doc`, from the store's corpus `<platform>/callers/<id>`:
/// a PS5 module's callers are PS5 images only (ps4-abi decision-31).
fn corpus(ctx: &Context, platform: &str, doc: &Value, spec: &CorpusSpec) -> Result<String, String> {
    let dir = ctx.store.callers(platform, &spec.id);
    if !dir.is_dir() {
        return Err(format!(
            "the store at {} holds no {platform}/callers/{}",
            ctx.store.root.display(),
            spec.id
        ));
    }
    let corpus = Corpus {
        progress: true,
        cache: ctx.sweep_cache.clone(),
        platform: atlas_image::sce::Platform::named(platform)
            .ok_or_else(|| format!("{platform:?} is not a platform"))?,
        ..Corpus::scan(&dir, &spec.name)?
    };
    let request = atlas_measure::corpus::Request {
        id: &spec.id,
        corpus: &corpus,
        budget: spec.budget,
    };
    let made = atlas_measure::corpus::ingest(doc, &request)?;
    let faults = atlas_format::validate::check_corpus(&made);
    if let Some(f) = faults.first() {
        return Err(format!(
            "{} fault(s), the first {}: {}: {}",
            faults.len(),
            f.at,
            f.code,
            f.message
        ));
    }
    Ok(render(&made))
}
