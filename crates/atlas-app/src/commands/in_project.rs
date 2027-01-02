// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `measure --library <name>` and `measure --all` in a project (ATL-11): the inputs of a library
//! found in the project file and the store, then measured by the per-image form's own path
//! ([`super::measure`]); and every file of measured/ regenerated as ps4-abi's ingest regenerated it
//! (its regen script and check.sh at f6c51e4, carried as atlas-measure's parity test until ATL-11).
//! The rules a library's inputs are found by are docs/measure.md's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use atlas_format::layout::Family;
use atlas_measure::ceilings::Corpus;
use atlas_measure::ingest::{files, ingest};
use atlas_measure::module_cache;
use atlas_measure::reach::Ceilings;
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

/// Where a platform's measurements lie below measured/: `"<platform>/"`, PS4's like any other's
/// (decision-26).
pub fn platform_dir(platform: &str) -> String {
    format!("{platform}/")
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
    /// `--all`: the files of this kind alone. Only [`ALONE`] is made apart from the others.
    pub kind: Option<String>,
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
    /// `measured/ps4/<lib>/`); another platform's is the first firmware of it `store.needs` names,
    /// the one the project's names are for (docs/ui/redesign.md 11.7), measured into
    /// `measured/<platform>/<lib>/` (ps4-abi decision-29 §1, decision-26).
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

    /// The inputs `library` of `platform`'s `firmware` is measured from (docs/measure.md): its own
    /// image ([`module_cache::own_image`]: on PS5 its native file before the plain one), else the
    /// image of the module the images exporting it share; that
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
        let files: Vec<&str> = exporters.iter().map(|i| i.name.as_str()).collect();
        let own_image = module_cache::own_image(library, &files, |_| true);
        let base = match exporters
            .iter()
            .find(|i| Some(i.name.as_str()) == own_image)
        {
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
        // The library is measured as asked. That PS5 programs load another file, whose library has
        // another name, is said, never acted on.
        let native = format!("{library}{}", module_cache::NATIVE);
        if let Some(i) = images.iter().find(|i| i.name == native) {
            if !i.libraries.iter().any(|l| l == library) {
                notes.push(format!(
                    "{native} is the file that a PS5 program loads, and it exports {}, not \
                     {library}: measure that name for the native library. {} is what is measured \
                     here",
                    i.libraries.join(", "),
                    base.name
                ));
            }
        }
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
        if let Some(kind) = m.kind.as_deref().filter(|k| *k != ALONE) {
            io.err(&format!(
                "--kind {kind}: only the files of {ALONE} are made without the others"
            ));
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
        None if m.kind.is_some() => reach_alone(&mut ctx, m.out.as_deref(), m.check, io),
        None => all(&mut ctx, m.out.as_deref(), m.check, io),
    }
}

/// Where a library of `platform`'s `firmware` lies below measured/, `reference` the platform's
/// reference firmware ([`Context::reference`]): its directory `<platform>/<lib>`, or
/// `<platform>/firmware/<fw>/<lib>` for another firmware (decision-26).
pub fn rel_of(platform: &str, library: &str, firmware: &str, reference: &str) -> String {
    let root = platform_dir(platform);
    if firmware == reference {
        format!("{root}{library}")
    } else {
        format!("{root}firmware/{firmware}/{library}")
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
    let files = match measured_files(&found.measure) {
        Ok((files, _)) => files,
        Err(e) => {
            io.err(&format!("Error: {e}"));
            return 1;
        }
    };
    let differ: Vec<String> = files
        .iter()
        .filter(|(kind, text)| {
            std::fs::read_to_string(atlas_format::layout::file(&out, kind))
                .ok()
                .as_deref()
                != Some(text.as_str())
        })
        .map(|(kind, _)| format!("{kind}.json"))
        .collect();
    if differ.is_empty() {
        io.out(&format!("{}: current", out.display()));
        0
    } else {
        io.err(&format!(
            "{}: not what its inputs give now: {}",
            out.display(),
            differ.join(", ")
        ));
        1
    }
}

/// `found` measured into its directory `out` (or to `io`'s out with `stdout`) by the per-image
/// form's path, its notes and its per-image command line printed first: `measure --library`, and
/// the desktop's Measure this library (ATL-12), which gives a directory beside measured/ that it
/// moves into place.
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
    super::measure::measure(&per_image, io)
}

/// The files `m` gives, each kind's rendered, and its document: the per-image form's path.
fn measured_files(m: &Measure) -> Result<(BTreeMap<String, String>, Value), String> {
    let options = options(m)?;
    let doc = ingest(&m.image, &options).map_err(|e| e.to_string())?;
    Ok((
        files(&doc, Family::Library).map_err(|e| e.to_string())?,
        doc,
    ))
}

/// Every file below `dir`, relative to it with `/`.
fn listed(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            listed(&path, root, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// What a caller corpus's files were made from, read back from its `core.json` (ps4-abi's
/// `ingest-callers --regenerate`): its corpus id and name and its budget. `rel` is its directory
/// below measured/.
struct CorpusSpec {
    rel: String,
    id: String,
    name: String,
    budget: Option<u64>,
}

fn corpus_spec(measured: &Path, rel: &str) -> Result<(String, CorpusSpec), String> {
    let path = atlas_format::layout::file(&measured.join(rel), "core");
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

/// The kinds of `family` whose file in `dir` is missing or records a digest other than the one
/// this orbatlas makes it at (decision-26), for digest diagnostics only.
pub fn stale_kinds(dir: &Path, family: Family) -> BTreeSet<String> {
    let recorded = atlas_format::layout::recorded_digests(dir, family);
    family
        .kinds()
        .iter()
        .filter(|k| {
            recorded.get(**k).map(String::as_str)
                != Some(atlas_measure::ingest::kind_digest(family, k).as_str())
        })
        .map(|k| k.to_string())
        .collect()
}

/// Every file of a library's or a corpus's directory under `measured` (the top of measured/),
/// by its path there, whose digest is not this orbatlas's of its kind, or that is missing
/// (decision-26), for store checks only. A console's files carry no digest.
pub fn stale_files(measured: &Path) -> Vec<String> {
    use atlas_format::layout::Entry;
    let mut out = Vec::new();
    for (rel, entry) in atlas_format::layout::every(measured) {
        let family = match entry {
            Entry::Library => Family::Library,
            Entry::Corpus => Family::Corpus,
            Entry::Hardware => continue,
        };
        for kind in stale_kinds(&measured.join(&rel), family) {
            out.push(format!("{rel}/{kind}.json"));
        }
    }
    // ATL-88 stage 2: an image's kernel.json, at the kernel kind's digest.
    for rel in atlas_format::image_kernel::every(measured) {
        let file = format!("{rel}/{}.json", atlas_format::image_kernel::KIND);
        if image_stale(&measured.join(&file)) {
            out.push(file);
        }
    }
    // decision-31: each platform's identity files, at the identity kind's digest, and each that
    // its root's libraries and images call for there: a library's, an image's beside its
    // kernel.json, the class file.
    for platform in atlas_shared::platforms::PLATFORMS {
        let root = atlas_format::layout::root(measured, platform);
        let libraries = atlas_format::layout::libraries(&root);
        if libraries.is_empty() {
            continue;
        }
        use atlas_measure::identity::file;
        let mut rels: BTreeSet<String> = atlas_format::identity::every(&root).into_iter().collect();
        rels.extend(libraries.iter().map(|l| file::library_rel(l)));
        rels.extend(
            atlas_format::image_kernel::images(&root)
                .iter()
                .map(|d| file::image_rel(d)),
        );
        rels.insert(file::classes_rel());
        for rel in rels {
            if identity_stale(&root.join(&rel)) {
                out.push(format!("{}{rel}", platform_dir(platform)));
            }
        }
        // atl-107.87: and each library's reach file, at the reach kind's digest.
        for library in &libraries {
            let rel = atlas_format::reach::library_rel(library);
            if reach_stale(&root.join(&rel)) {
                out.push(format!("{}{rel}", platform_dir(platform)));
            }
        }
    }
    out.sort();
    out
}

/// Whether the image's `kernel.json` at `path` is missing or records a digest other than the one
/// this orbatlas makes a `kernel` file at (a library's and an image's alike).
fn image_stale(path: &Path) -> bool {
    atlas_format::layout::recorded_digest(path)
        != Some(atlas_measure::ingest::kind_digest(
            Family::Library,
            atlas_format::image_kernel::KIND,
        ))
}

/// Every file below `dir`, its path there with `/`, sorted: the images of a firmware of the store.
pub(crate) fn store_files(dir: &Path) -> Vec<String> {
    let mut out = BTreeSet::new();
    listed(dir, dir, &mut out);
    out.into_iter().collect()
}

/// The measurement in `dir`, a library's or a corpus's directory, its files assembled.
pub fn read_measured(dir: &Path) -> Result<Value, String> {
    atlas_format::layout::read_any(dir)
}

/// What `--all` writes, keeps or compares, file by file.
struct Sink<'s, 'i> {
    to: PathBuf,
    there: PathBuf,
    check: bool,
    given: BTreeSet<String>,
    bad: usize,
    written: usize,
    kept: usize,
    io: &'s mut Io<'i>,
}

impl<'a, 'b> Sink<'a, 'b> {
    fn new(to: &Path, there: &Path, check: bool, io: &'a mut Io<'b>) -> Sink<'a, 'b> {
        Sink {
            to: to.to_path_buf(),
            there: there.to_path_buf(),
            check,
            given: BTreeSet::new(),
            bad: 0,
            written: 0,
            kept: 0,
            io,
        }
    }

    /// `text` as the file `rel`: compared with it (`check`), or written where it differs.
    fn emit(&mut self, rel: &str, text: &str) {
        self.given.insert(rel.to_string());
        let path = self.to.join(rel);
        let there = std::fs::read(self.there.join(rel)).ok();
        if self.check {
            match there {
                Some(there) if there == text.as_bytes() => {}
                Some(_) => self.fail(&format!("{}: not what its inputs give now", path.display())),
                None => self.fail(&format!("{}: missing", path.display())),
            }
            return;
        }
        if there.as_deref() == Some(text.as_bytes()) {
            self.keep(rel);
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

    /// The equal file `rel` kept as it is, linked into staging when the run writes beside it.
    /// No bytes are rewritten and the final directory swap retains the original file's mtime.
    fn keep(&mut self, rel: &str) {
        self.given.insert(rel.to_string());
        self.kept += 1;
        if self.to == self.there {
            return;
        }
        let (from, to) = (self.there.join(rel), self.to.join(rel));
        let linked = to
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::hard_link(&from, &to));
        if let Err(e) = linked {
            self.fail(&format!("{}: {e}", from.display()));
        }
    }

    /// Every produced kind compared, with stale-digest diagnostics under `check` only.
    fn emit_kinds(&mut self, rel: &str, files: &BTreeMap<String, String>, family: Family) {
        for (kind, text) in files {
            let file = format!("{rel}/{kind}.json");
            self.emit_kind(&file, text, family, kind);
        }
    }

    /// Digests explain a check failure; only the bytes decide whether a produced file is written.
    fn emit_kind(&mut self, file: &str, text: &str, family: Family, kind: &str) {
        if self.check {
            let recorded = atlas_format::layout::recorded_digest(&self.there.join(file));
            let digest = atlas_measure::ingest::kind_digest(family, kind);
            if recorded.as_deref() != Some(digest.as_str()) {
                self.given.insert(file.to_string());
                self.fail(&format!(
                    "{}: stale: made at digest {}, and this orbatlas makes it at {digest} \
                     (decision-26)",
                    self.to.join(file).display(),
                    recorded.as_deref().unwrap_or("none"),
                ));
                return;
            }
        }
        self.emit(file, text);
    }

    fn fail(&mut self, line: &str) {
        self.io.err(line);
        self.bad += 1;
    }

    /// What came of the run, said: 1 where anything failed or differs, else 0.
    fn end(self) -> i32 {
        let (n, bad) = (self.given.len(), self.bad);
        if bad > 0 {
            self.io.err(&format!("{bad} difference(s) or failure(s)"));
        } else if self.check {
            self.io.out(&format!(
                "{}: {n} file(s), each what its inputs give now",
                self.to.display()
            ));
        } else {
            self.io.out(&format!(
                "{}: {} file(s) written, {} kept as they were",
                self.to.display(),
                self.written,
                self.kept
            ));
        }
        i32::from(bad > 0)
    }
}

/// `measure --all`: every file of measured/ regenerated (ps4-abi's ingest, regen script and
/// check.sh), each platform's under `measured/<platform>/` (decision-26): each library's directory
/// from the store at the reference firmware and each `firmware/<fw>/<lib>/` at its own, both as
/// `--library` finds their inputs; each `callers/<id>/<lib>/` from the corpus `<id>` with what its
/// `core.json` records of the corpus; and each platform's `hardware/` (and `firmware/<fw>/hardware/`)
/// from the project's hardware/ as `ingest-klog` gives it. Every file is produced through the same
/// path as `check`, then written only if its bytes differ. Equal files retain their bytes and
/// mtimes. Written into `out` (by default the project's measured/), or with `check` compared with
/// it, writing nothing, a stale digest said so. A file nothing gives is reported, never removed.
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
/// writes or keeps when it succeeds.
pub fn regenerated(ctx: &Context) -> usize {
    let measured = ctx.measured();
    let mut there = BTreeSet::new();
    listed(&measured, &measured, &mut there);
    there.remove("README.md");
    there.len()
}

/// `measure --all` written into (or, with `check`, compared with) `to`, every file of the
/// project's measured/ regenerated or kept; a file of `there` that nothing gives is a failure
/// (`there` is `to` for atlas-cli, the project's measured/ for the desktop's Regenerate, which
/// writes into a directory beside it and links there what it keeps, ATL-12). `cancelled` is asked
/// before each library and corpus.
pub fn all_into(
    ctx: &mut Context,
    to: &Path,
    there: &Path,
    check: bool,
    cancelled: &dyn Fn() -> bool,
    io: &mut Io<'_>,
) -> Ran {
    let measured = ctx.measured();
    let mut sink = Sink::new(to, there, check, io);
    for platform in &measured_platforms(ctx) {
        let base = atlas_format::layout::root(&measured, platform);
        let reference = match ctx.reference(platform) {
            Ok(r) => r,
            Err(e) => {
                sink.fail(&format!("{}: {e}", base.display()));
                continue;
            }
        };
        // The caller corpora's directories, by the library each is of.
        let mut by_library: BTreeMap<String, Vec<CorpusSpec>> = BTreeMap::new();
        for (id, library) in atlas_format::layout::corpora(&base) {
            let rel = format!("{}callers/{id}/{library}", platform_dir(platform));
            match corpus_spec(&measured, &rel) {
                Ok((_, spec)) => by_library.entry(library).or_default().push(spec),
                Err(e) => {
                    sink.given.insert(format!("{rel}/core.json"));
                    sink.fail(&e);
                }
            }
        }
        let mut roots = vec![(reference.clone(), base.clone())];
        for fw in atlas_format::roots::firmware_dirs(&base) {
            let dir = base.join("firmware").join(&fw);
            roots.push((fw, dir));
        }
        // The images the reference firmware's libraries' kernel records were read from, each by
        // its file name, with the libraries read from it; `None` once a library's is not known
        // (it failed).
        let mut held: Option<Held> = Some(Held::new());
        // How many registers the reference firmware's functions take, for the reach files; `None`
        // once a library's measurement failed.
        let mut ceilings = Some(Ceilings::default());
        for (firmware, dir) in &roots {
            for library in atlas_format::layout::libraries(dir) {
                if cancelled() {
                    return Ran::Cancelled;
                }
                let rel = rel_of(platform, &library, firmware, &reference);
                let at_reference = *firmware == reference;
                let mut hold = |image: Option<&str>| {
                    if at_reference {
                        held = match (held.take(), image) {
                            (Some(mut h), Some(i)) => {
                                h.entry(i.to_string()).or_default().insert(library.clone());
                                Some(h)
                            }
                            _ => None,
                        };
                    }
                };
                let corpora = if at_reference {
                    by_library.remove(&library).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let made = ctx
                    .find(platform, &library, firmware)
                    .and_then(|found| {
                        for note in &found.notes {
                            sink.io.err(&format!("note: {library}: {note}"));
                        }
                        measured_files(&found.measure)
                    })
                    .and_then(|(files, doc)| valid(doc).map(|doc| (files, doc)));
                let doc = match made {
                    Ok((files, doc)) => {
                        hold(doc["kernel"]["image"].as_str());
                        if let Some(c) = ceilings.as_mut().filter(|_| at_reference) {
                            c.add(&library, &doc, firmware);
                        }
                        sink.emit_kinds(&rel, &files, Family::Library);
                        doc
                    }
                    Err(e) => {
                        hold(None);
                        if at_reference {
                            ceilings = None;
                        }
                        for kind in Family::Library.kinds() {
                            sink.given.insert(format!("{rel}/{kind}.json"));
                        }
                        sink.fail(&format!("{}: {e}", measured.join(&rel).display()));
                        continue;
                    }
                };
                for spec in corpora {
                    if cancelled() {
                        return Ran::Cancelled;
                    }
                    match corpus(ctx, platform, &doc, &spec) {
                        Ok(files) => sink.emit_kinds(&spec.rel, &files, Family::Corpus),
                        Err(e) => {
                            for kind in Family::Corpus.kinds() {
                                sink.given.insert(format!("{}/{kind}.json", spec.rel));
                            }
                            sink.fail(&format!("{}: {e}", measured.join(&spec.rel).display()));
                        }
                    }
                }
            }
        }
        if images_into(
            ctx,
            &mut sink,
            platform,
            &reference,
            held.as_ref(),
            cancelled,
        ) == Some(Ran::Cancelled)
        {
            return Ran::Cancelled;
        }
        if cancelled() {
            return Ran::Cancelled;
        }
        identity_into(ctx, &mut sink, platform, &reference, held.as_ref());
        if reach_into(
            ctx,
            &mut sink,
            platform,
            &reference,
            ceilings.as_ref(),
            cancelled,
        ) == Some(Ran::Cancelled)
        {
            return Ran::Cancelled;
        }
        for (library, specs) in by_library {
            for spec in specs {
                for kind in Family::Corpus.kinds() {
                    sink.given.insert(format!("{}/{kind}.json", spec.rel));
                }
                sink.fail(&format!(
                    "{}: its callee, measured/{}{library}/, is not measured",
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
    // A console's runs: measured/<platform>/hardware/ (decision-26, atl-107.120). What a PS5 run
    // called is held to PS5's own libraries as this run has made them.
    match super::klog::given(&hardware, &external, to) {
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
    listed(there, there, &mut held);
    held.remove("README.md");
    let stale: Vec<String> = held.difference(&sink.given).cloned().collect();
    for rel in stale {
        sink.fail(&format!(
            "{}: nothing measure --all regenerates gives this file",
            there.join(&rel).display()
        ));
    }
    Ran::Done(sink.end())
}

/// ATL-88 stage 2 (owner 2026-10-18): `measured/<platform>/images/<image>/kernel.json` for every
/// image of `platform`'s `reference` firmware in the store, below every directory of it, that no
/// library's kernel record was read from (`held`, the file names of `system/common/lib`'s images
/// the reference root's libraries' records name). Each named by atlas-format's
/// `image_kernel::dir_names`, made by the kernel kind's code at its digest
/// (`atlas_measure::kernel::image_file`), produced every run and compared like every other file. An image laid out for the other
/// platform (ps4-abi decision-29 §6b) and a file that is no Sony image are each named in a note and
/// given no file. Where a library's record is
/// not known (`held` is `None`, the library failed), nothing is made, so an image is never written
/// because its library failed, and the files there are kept. `Some(Ran::Cancelled)` where
/// `cancelled` answered true.
fn images_into(
    ctx: &Context,
    sink: &mut Sink<'_, '_>,
    platform: &str,
    reference: &str,
    held: Option<&Held>,
    cancelled: &dyn Fn() -> bool,
) -> Option<Ran> {
    use atlas_format::image_kernel;
    let base = format!("{}{}", platform_dir(platform), image_kernel::DIR);
    let file_of = |dir: &str| format!("{base}/{dir}/{}.json", image_kernel::KIND);
    let Some(held) = held else {
        let root = atlas_format::layout::root(&sink.there, platform);
        for dir in image_kernel::images(&root) {
            sink.keep(&file_of(&dir));
        }
        return None;
    };
    let Some(loader) = atlas_image::sce::Platform::named(platform) else {
        sink.fail(&format!("{platform:?} is not a platform"));
        return None;
    };
    let firmware = ctx.store.firmware(platform, reference);
    let paths = store_files(&firmware);
    if paths.is_empty() {
        sink.fail(&format!(
            "the store at {} holds no image of {platform}/firmware/{reference}",
            ctx.store.root.display()
        ));
        return None;
    }
    let names = image_kernel::dir_names(&paths);
    for path in &paths {
        let read_by_a_library = path
            .strip_prefix(&format!("{SYSTEM_LIB}/"))
            .is_some_and(|name| held.contains_key(name));
        if read_by_a_library {
            continue;
        }
        let dir = &names[path];
        let file = file_of(dir);
        if cancelled() {
            return Some(Ran::Cancelled);
        }
        use atlas_measure::kernel::ImageFile;
        match atlas_measure::kernel::image_file(&firmware.join(path), dir, loader).and_then(
            |made| match made {
                ImageFile::Made(text) => valid_image(&text).map(|()| ImageFile::Made(text)),
                other => Ok(other),
            },
        ) {
            Ok(ImageFile::Made(text)) => {
                sink.emit_kind(&file, &text, Family::Library, image_kernel::KIND)
            }
            Ok(ImageFile::OtherPlatform(other)) => sink.io.err(&format!(
                "note: {path} of {platform}/firmware/{reference} is laid out for {}; not read as \
                 {platform}'s (ps4-abi decision-29 §6b)",
                other.name()
            )),
            Ok(ImageFile::NotAnImage(why)) => sink.io.err(&format!(
                "note: {path} of {platform}/firmware/{reference} is no Sony image ({why}); it has \
                 no kernel record"
            )),
            Err(e) => {
                sink.given.insert(file.clone());
                sink.fail(&format!("{}: {e}", sink.to.join(&file).display()));
            }
        }
    }
    None
}

/// The image file `text` where it reads back and the validator finds no fault in it, else why.
fn valid_image(text: &str) -> Result<(), String> {
    let doc = serde_json::from_str::<Value>(text)
        .map_err(|e| e.to_string())
        .and_then(|v| atlas_format::image_kernel::assemble(&v))?;
    match atlas_format::validate::check_image(&doc).first() {
        None => Ok(()),
        Some(f) => Err(format!("{}: {}: {}", f.at, f.code, f.message)),
    }
}

/// The images of `system/common/lib` the reference firmware's libraries' kernel records were read
/// from, each by its file name, with the libraries measured from it.
type Held = BTreeMap<String, BTreeSet<String>>;

/// Whether the identity file at `path` is missing or records a digest other than the one this
/// orbatlas makes the `identity` kind at.
fn identity_stale(path: &Path) -> bool {
    atlas_format::layout::recorded_digest(path)
        != Some(atlas_measure::ingest::kind_digest(
            Family::Library,
            atlas_format::identity::KIND,
        ))
}

/// The platforms `measure --all` covers: PS4 always, and every other `store.needs` names a firmware
/// of (ATL-66.3), each from its own root, `measured/<platform>/` (decision-26).
fn measured_platforms(ctx: &Context) -> Vec<String> {
    let mut platforms = vec![PS4.to_string()];
    platforms.extend(ctx.platforms().into_iter().filter(|p| p != PS4));
    platforms
}

/// The kind whose files `measure --all --kind` makes alone: read from the image and, of the other
/// kinds' files, the `core` ones as they are.
pub const ALONE: &str = atlas_format::reach::KIND;

/// Whether the reach file at `path` is missing or records a digest other than the one this
/// orbatlas makes the kind at.
fn reach_stale(path: &Path) -> bool {
    atlas_format::layout::recorded_digest(path)
        != Some(atlas_measure::ingest::kind_digest(
            Family::Library,
            atlas_format::reach::KIND,
        ))
}

/// atl-107.87: `reach.json` of each library measured of `platform`'s `reference` firmware, read
/// from the image its other files are measured from, its imports held to `ceilings` (those of every
/// library's `core` as this run gives it, or as it is in measured/ where only these files are
/// made), and held to the validator before it is written. Where they are not all known (`None`, a
/// library failed), nothing is made, the files there are kept, and that is said.
/// `Some(Ran::Cancelled)` where `cancelled` answered true.
fn reach_into(
    ctx: &mut Context,
    sink: &mut Sink<'_, '_>,
    platform: &str,
    reference: &str,
    ceilings: Option<&Ceilings>,
    cancelled: &dyn Fn() -> bool,
) -> Option<Ran> {
    use atlas_format::reach;
    let root = atlas_format::layout::root(&ctx.measured(), platform);
    let Some(ceilings) = ceilings else {
        for rel in reach::every(&atlas_format::layout::root(&sink.there, platform)) {
            sink.keep(&format!("{}{rel}", platform_dir(platform)));
        }
        sink.fail(&format!(
            "Error: {platform}: no {}.json made: a library's measurement failed, so how many \
             registers its functions take is not known",
            reach::KIND
        ));
        return None;
    };
    if cancelled() {
        return Some(Ran::Cancelled);
    }
    let of = |library: String| {
        let found = ctx.find(platform, &library, reference);
        (library, found.map(|found| found.measure.image))
    };
    let images: Vec<_> = atlas_format::layout::libraries(&root)
        .into_iter()
        .map(of)
        .collect();
    let make = |(library, image): &(String, Result<PathBuf, String>)| {
        let image = image.as_ref().map_err(Clone::clone)?;
        let text = atlas_measure::reach::file::library(image, library, ceilings)?;
        valid_reach(&text).map(|()| text)
    };
    side_by_side(&images, make, |(library, _), made| {
        let rel = format!("{}{}", platform_dir(platform), reach::library_rel(library));
        match made {
            Ok(text) => sink.emit_kind(&rel, &text, Family::Library, reach::KIND),
            Err(e) => {
                sink.given.insert(rel.clone());
                sink.fail(&format!("{}: {e}", sink.to.join(&rel).display()));
            }
        }
        !cancelled()
    })
    .then_some(Ran::Cancelled)
}

/// The stack of a thread that measures, a main thread's: the reading calls itself as deep as the code
/// goes, and a full stack ends the command without naming the library.
const STACK: usize = 8 << 20;

/// `make` of each of `all`, at most four at once, and `done` with each in the order of `all`, in this
/// thread, as soon as it and those before it are made. Whether `done` ended it: it answers false, and
/// none that was not begun is made.
fn side_by_side<T: Sync, R: Send>(
    all: &[T],
    make: impl Fn(&T) -> R + Sync,
    mut done: impl FnMut(&T, R) -> bool,
) -> bool {
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let (next, ended) = (AtomicUsize::new(0), AtomicBool::new(false));
    let (send, made) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let send = send.clone();
            let (next, ended, make) = (&next, &ended, &make);
            let work = move || {
                while !ended.load(Ordering::Relaxed) {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(one) = all.get(n) else { break };
                    if send.send((n, make(one))).is_err() {
                        break;
                    }
                }
            };
            std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, work)
                .expect("a thread starts");
        }
        drop(send);
        let mut waiting = BTreeMap::new();
        let mut given = 0;
        for (n, one) in made {
            waiting.insert(n, one);
            while let Some(one) = waiting.remove(&given) {
                if !done(&all[given], one) {
                    ended.store(true, Ordering::Relaxed);
                    return true;
                }
                given += 1;
            }
        }
        false
    })
}

/// The reach file `text` where it reads back and the validator finds no fault in it, else why.
fn valid_reach(text: &str) -> Result<(), String> {
    let doc = serde_json::from_str::<Value>(text)
        .map_err(|e| e.to_string())
        .and_then(|v| atlas_format::reach::assemble(&v))?;
    match atlas_format::validate::check_reach_file(&doc).first() {
        None => Ok(()),
        Some(f) => Err(format!("{}: {}: {}", f.at, f.code, f.message)),
    }
}

/// `measure --all --kind reach`: every library's `reach.json` as [`all`] makes it and no other
/// file, in a minute. Into the project's own measured/, this orbatlas's measuring digest is
/// recorded where no other file is left stale: what [`super::jobs::regenerate`] records.
fn reach_alone(ctx: &mut Context, out: Option<&Path>, check: bool, io: &mut Io<'_>) -> i32 {
    let measured = ctx.measured();
    let to = out.map_or_else(|| measured.clone(), Path::to_path_buf);
    let mut sink = Sink::new(&to, &to, check, io);
    for platform in &measured_platforms(ctx) {
        let root = atlas_format::layout::root(&measured, platform);
        let given = ctx
            .reference(platform)
            .and_then(|reference| Ok((Ceilings::read(&root, &reference)?, reference)));
        match given {
            Ok((ceilings, reference)) => {
                let ceilings = Some(&ceilings);
                reach_into(ctx, &mut sink, platform, &reference, ceilings, &|| false);
            }
            Err(e) => sink.fail(&format!("Error: {platform}: {e}")),
        }
    }
    let code = sink.end();
    if code == 0 && !check && out.is_none() {
        let stale = stale_files(&measured);
        if let Some(first) = stale.first() {
            io.err(&format!(
                "{} other file(s) are not this orbatlas's, the first {first}: measure --all",
                stale.len()
            ));
        } else if let Err(e) = super::jobs::record_digest(&ctx.project.root) {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    }
    code
}

/// decision-31 (ATL-100.5, layout (e)): the identity kind's files of `platform`'s `reference`
/// firmware, `measured/<platform>/identity/classes.json`, each library's `identity.json` (of the
/// image its kernel record was read from, `held`) and each `images/<image>/identity.json`, made
/// together from every image of the firmware in the store (atlas-measure's
/// `identity::file::platform`), since each class spans them: produced every run and compared,
/// writing only different bytes; with `check` a stale digest is said so. What is made is held to the
/// validator, the files to one another, before any is written. Where a library's record is not
/// known (`held` is `None`), nothing is made and the files there are kept.
fn identity_into(
    ctx: &Context,
    sink: &mut Sink<'_, '_>,
    platform: &str,
    reference: &str,
    held: Option<&Held>,
) {
    use atlas_format::identity as model;
    use atlas_measure::identity::file;
    let base = platform_dir(platform);
    let root = atlas_format::layout::root(&sink.there, platform);
    let there = model::every(&root);
    let Some(held) = held else {
        for rel in &there {
            sink.keep(&format!("{base}{rel}"));
        }
        return;
    };
    let mut expected: BTreeSet<String> = held
        .values()
        .flatten()
        .map(|l| file::library_rel(l))
        .collect();
    // Each image this run gave a kernel.json (the images of the store's firmware no library
    // reads, as they are now).
    let images = format!("{base}{}/", atlas_format::image_kernel::DIR);
    let kernel = format!("/{}.json", atlas_format::image_kernel::KIND);
    expected.extend(
        sink.given
            .iter()
            .filter_map(|g| g.strip_prefix(&images)?.strip_suffix(&kernel))
            .map(file::image_rel),
    );
    expected.insert(file::classes_rel());
    let Some(loader) = atlas_image::sce::Platform::named(platform) else {
        sink.fail(&format!("{platform:?} is not a platform"));
        return;
    };
    let firmware = ctx.store.firmware(platform, reference);
    let paths = store_files(&firmware);
    let libraries: Held = held
        .iter()
        .map(|(name, libs)| (format!("{SYSTEM_LIB}/{name}"), libs.clone()))
        .collect();
    let made = file::platform(&firmware, &paths, loader, reference, &libraries)
        .and_then(|made| valid_identity(&made).map(|()| made));
    let made = match made {
        Ok(m) => m,
        Err(e) => {
            for rel in expected.iter().chain(&there) {
                sink.given.insert(format!("{base}{rel}"));
            }
            sink.fail(&format!("{}: {e}", root.join(model::DIR).display()));
            return;
        }
    };
    for note in &made.notes {
        sink.io.err(&format!(
            "note: identity: {platform}/firmware/{reference}: {note}"
        ));
    }
    for (rel, text) in &made.files {
        sink.emit_kind(&format!("{base}{rel}"), text, Family::Library, model::KIND);
    }
}

/// The files `made` where each reads back and the validator finds no fault in them, held to one
/// another; else the first fault.
fn valid_identity(made: &atlas_measure::identity::file::Made) -> Result<(), String> {
    let classes_rel = atlas_measure::identity::file::classes_rel();
    let mut classes = None;
    let mut files = Vec::new();
    for (rel, text) in &made.files {
        let doc = serde_json::from_str::<Value>(text)
            .map_err(|e| e.to_string())
            .and_then(|v| atlas_format::identity::assemble(&v))
            .map_err(|e| format!("{rel}: {e}"))?;
        if *rel == classes_rel {
            classes = Some(doc);
        } else {
            files.push((rel.clone(), doc));
        }
    }
    let classes = classes.ok_or("no class file made")?;
    let faults = atlas_format::validate::check_identity_files(&classes, &files);
    match faults.first() {
        None => Ok(()),
        Some(f) => Err(format!(
            "{} fault(s), the first {}: {}: {}",
            faults.len(),
            f.at,
            f.code,
            f.message
        )),
    }
}

/// `doc` where the validator finds no fault in it, else the first fault.
fn valid(doc: Value) -> Result<Value, String> {
    let faults = atlas_format::validate::check_value(&doc, true);
    match faults.first() {
        None => Ok(doc),
        Some(f) => Err(format!(
            "{} fault(s), the first {}: {}: {}",
            faults.len(),
            f.at,
            f.code,
            f.message
        )),
    }
}

/// `callers/<id>/<lib>/`'s files for the callee `doc`, from the store's corpus
/// `<platform>/callers/<id>`: a PS5 module's callers are PS5 images only (ps4-abi decision-31).
fn corpus(
    ctx: &Context,
    platform: &str,
    doc: &Value,
    spec: &CorpusSpec,
) -> Result<BTreeMap<String, String>, String> {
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
    files(&made, Family::Corpus).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::side_by_side;

    /// What is made side by side is given in order, whichever is made first, and none after the one
    /// that ended it. The control: where none does, all are given.
    #[test]
    fn what_is_made_side_by_side_is_given_in_order() {
        let all: Vec<u64> = (0..12).collect();
        let given = |end: u64| {
            let mut given = Vec::new();
            let make = |n: &u64| {
                // The first of each four is the last made.
                std::thread::sleep(std::time::Duration::from_millis(8 - n % 4 * 2));
                n * 10
            };
            let ended = side_by_side(&all, make, |n, made| {
                given.push((*n, made));
                *n != end
            });
            (given, ended)
        };
        let whole: Vec<(u64, u64)> = all.iter().map(|n| (*n, n * 10)).collect();
        assert_eq!(given(99), (whole.clone(), false));
        assert_eq!(given(5), (whole[..6].to_vec(), true));
    }
}
