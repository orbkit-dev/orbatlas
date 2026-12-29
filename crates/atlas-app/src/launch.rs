// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What there is to open, and a workbench opened with every input the repository pins: what the TUI
//! did before a person saw anything, kept for `ps4-abi serve`'s Launcher (ps4-abi ABI-139).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::code::Code;
use crate::settings::{Settings, Tools};
use crate::workbench::Workbench;
use crate::xrefs::{Config, Xrefs};
use crate::{NamesPath, Session};

/// A measured library, and whether it has a names file yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Library {
    pub library: String,
    pub named: bool,
}

/// Every library measured under `root`'s measured/ and every set in `sets`, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    pub libraries: Vec<Library>,
    pub sets: Vec<String>,
}

/// What there is to open under `root`: every measured library of PS4, whether it has a names file
/// yet, and every set in `sets`.
pub fn choices(root: &Path, sets: &Path) -> Choices {
    choices_on(root, sets, atlas_format::conventions::DEFAULT_PLATFORM)
}

/// The data directories every platform has a directory of its own in, PS4's too (decision-26):
/// measured/. names/ keeps PS4's at its root.
pub const PER_PLATFORM: &[&str] = &["measured"];

/// `relative` in the directory of `platform`'s data `dir` (`measured`, `names`): measured/'s is
/// `measured/<platform>/` (decision-26); names/' PS4's is the directory itself, another platform's
/// `names/<platform>/` (decision-20, ps4-abi decision-29 §1).
pub fn of_platform(dir: &str, platform: &str, relative: &str) -> PathBuf {
    let mut p = PathBuf::from(dir);
    if platform != atlas_format::conventions::DEFAULT_PLATFORM || PER_PLATFORM.contains(&dir) {
        p.push(platform);
    }
    if !relative.is_empty() {
        p.push(relative);
    }
    p
}

/// What `platform`'s measured/ directory exports (ATL-74): every function it holds, with the
/// libraries that measure it, and external/ps4libdoc's tables. Every file read whole, so the
/// application keeps it until measured/ changes.
pub fn exports_on(root: &Path, platform: &str) -> Result<atlas_choices::sets::Exports, String> {
    let measured = under(root, of_platform("measured", platform, ""));
    atlas_choices::sets::Exports::load(
        &measured,
        &atlas_generate::generate::measured_libraries(&measured),
        &under(root, "external/ps4libdoc"),
    )
}

/// Set `name` of `sets`, its entries resolved against `exports`; refused where an entry names no
/// export measured there or listed by ps4libdoc.
pub(crate) fn resolved(
    sets: &Path,
    name: &str,
    exports: &atlas_choices::sets::Exports,
) -> Result<Vec<atlas_choices::sets::Resolved>, String> {
    let set = atlas_choices::sets::load(sets, name)?;
    let (resolved, faults) = atlas_choices::sets::resolve(&set, exports);
    if faults.is_empty() {
        Ok(resolved)
    } else {
        Err(faults.join("\n"))
    }
}

/// A set's members on a platform (ATL-74), and the entries none of its libraries measures
/// (ATL-77).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetOn {
    /// `(library, nid)`.
    pub members: BTreeSet<(String, String)>,
    /// Each entry no library of the platform measures, by the name that hashes to it, else its
    /// NID, in the set's order.
    pub unmeasured: Vec<String>,
}

/// Set `name`'s members on a platform (ATL-74: a set's list): its entries resolved against
/// `project`, the default platform's exports, as every reader of a set resolves them (refused as
/// [`set`] refuses), and each export among the libraries `on` measures, the entry's own where it
/// names one; an entry that platform measures nothing of is counted among `unmeasured`
/// (ATL-77). On the default platform `on` is `project`, and the members are [`Set::members`].
pub fn members_on(
    sets: &Path,
    name: &str,
    project: &atlas_choices::sets::Exports,
    on: &atlas_choices::sets::Exports,
) -> Result<SetOn, String> {
    let resolved = resolved(sets, name, project)?;
    let mut set = SetOn::default();
    for r in &resolved {
        let measured: Vec<&String> = on
            .measured
            .get(&r.nid)
            .into_iter()
            .flatten()
            .filter(|l| r.entry.library.as_ref().is_none_or(|want| want == *l))
            .collect();
        if measured.is_empty() {
            set.unmeasured
                .push(r.name.clone().unwrap_or_else(|| r.nid.clone()));
        }
        set.members
            .extend(measured.into_iter().map(|l| (l.clone(), r.nid.clone())));
    }
    Ok(set)
}

/// What there is to open under `root` on `platform` (ATL-66.5): every library its measured/
/// directory holds, whether its names directory has a file for it yet, and every set in `sets`.
pub fn choices_on(root: &Path, sets: &Path, platform: &str) -> Choices {
    let measured = under(root, of_platform("measured", platform, ""));
    let libraries = atlas_generate::generate::measured_libraries(&measured)
        .into_iter()
        .map(|library| Library {
            named: under(
                root,
                of_platform("names", platform, &format!("{library}.yaml")),
            )
            .is_file(),
            library,
        })
        .collect();
    Choices {
        libraries,
        sets: atlas_choices::sets::names_in(sets),
    }
}

/// A set resolved against what is measured (ps4-abi ABI-129): its members, `(library, nid)`, and the
/// library that exports most of them, which opens first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Set {
    pub name: String,
    pub library: String,
    pub members: BTreeSet<(String, String)>,
}

/// Set `name` of `sets`, resolved against `root`'s measured/ and external/ps4libdoc; refused where a
/// function of it is not measured, or none is.
pub fn set(root: &Path, sets: &Path, name: &str) -> Result<Set, String> {
    let exports = exports_on(root, atlas_format::conventions::DEFAULT_PLATFORM)?;
    let resolved = resolved(sets, name, &exports)?;
    let mut counts = BTreeMap::<String, usize>::new();
    for r in &resolved {
        for library in &r.measured {
            *counts.entry(library.clone()).or_default() += 1;
        }
    }
    let library = counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(l, _)| l.clone())
        .ok_or_else(|| format!("set {name}: no function of it is measured here"))?;
    Ok(Set {
        name: name.to_string(),
        library,
        members: atlas_choices::sets::members(&resolved),
    })
}

/// Where a workbench reads what the repository pins and the store holds.
#[derive(Debug, Clone)]
pub struct Inputs {
    /// The repository: external/ps4libdoc, FreeBSD's descriptions.
    pub root: PathBuf,
    /// The store the modules are read from, `<store>/<platform>/firmware/<firmware>` (ps4-abi
    /// decision-32, ATL-66.2).
    pub modules: PathBuf,
    /// The store whose caller corpora (`<store>/<platform>/callers`) are indexed, and the
    /// cross-reference cache; `None` indexes the system modules alone and keeps nothing.
    pub corpora: Option<PathBuf>,
    pub xrefs_cache: Option<PathBuf>,
    /// Where `ps4-abi hints` writes each library's name hints (ps4-abi ABI-42), when it has.
    pub hints: Option<PathBuf>,
    /// The version to start at, else the reference (ps4-abi decision-29 §7).
    pub platform: Option<String>,
    pub firmware: Option<String>,
    /// FreeBSD pages read beside the pinned trees', each a tree's root and its label: a test's own
    /// page for its own module, where no pinned tree has one.
    pub freebsd_pages: Vec<(PathBuf, String)>,
    /// How long Ghidra's decomp may take to start, or to read one function, before it is killed
    /// and the C says why (ps4-abi ABI-136.5).
    pub decomp_timeout: std::time::Duration,
    /// The pinned tools, as the front end located them ([`Settings::located`]).
    pub settings: Settings,
    /// Whether the pinned trees' pages, syscalls, headers and descriptions are read; a project
    /// that brings its own page ([`Self::freebsd_pages`], the synthetic one) reads none of them,
    /// and is still checked against the pinned trees' headers and constant families.
    pub pinned_pages: bool,
    /// The home directory, where an image the store lacks is shown as `~/…`.
    pub home: Option<PathBuf>,
    /// Where a measuring job keeps each caller image's sweep (ATL-12); `None` recomputes every one.
    pub sweep_cache: Option<PathBuf>,
    /// Where a review fetches and lays out a pull request (ATL-51); `None` reviews none.
    pub review_cache: Option<PathBuf>,
    /// ATL-84: where the callers' C is kept across runs (`~/.cache/orbatlas-c`, [`crate::commands::kept_c`]);
    /// `None` keeps none.
    pub c_cache: Option<PathBuf>,
    /// atl-107.65: the C read by the projects a review opens at one side's root, each function's
    /// once; `None` shares none.
    pub shared_c: Option<crate::code::SharedC>,
    /// What git is given beside the environment for a commit from the review (ATL-72): nothing
    /// for the person, whose own HOME, identity and hooks git reads; a test's HOME and fixed
    /// dates, so no configuration of the machine is read and a synthetic commit is the same
    /// every time.
    pub git_env: Vec<(String, String)>,
}

impl Inputs {
    /// What a workbench over the repository at `root` reads: the pinned tools `settings` locates,
    /// the modules in `modules`, and nothing else.
    pub fn new(
        root: impl Into<PathBuf>,
        modules: impl Into<PathBuf>,
        settings: Settings,
    ) -> Inputs {
        Inputs {
            root: root.into(),
            modules: modules.into(),
            corpora: None,
            xrefs_cache: None,
            hints: None,
            platform: None,
            firmware: None,
            freebsd_pages: Vec::new(),
            decomp_timeout: atlas_decomp::decomp::DEFAULT_TIMEOUT,
            settings,
            pinned_pages: true,
            home: None,
            sweep_cache: None,
            review_cache: None,
            c_cache: None,
            shared_c: None,
            git_env: Vec::new(),
        }
    }

    /// The platform the workbench opens on: the one asked for, else PS4.
    pub fn platform(&self) -> &str {
        self.platform
            .as_deref()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
    }
}

/// `relative` under `root`, and `relative` itself where `root` is the working directory: a path a
/// front end may show, which never names where the repository lies on the host (ps4-abi ABI-136.4).
pub fn under(root: &Path, relative: impl AsRef<Path>) -> PathBuf {
    if root.as_os_str().is_empty() || root == Path::new(".") {
        relative.as_ref().to_path_buf()
    } else {
        root.join(relative)
    }
}

/// [`open`] over `library`'s names file and measurement in `inputs.root`: `names/<library>.yaml`
/// beside `measured/ps4/<library>/`; on another platform (`inputs.platform`, ATL-66.5) its own
/// directories', `names/ps5/` and `measured/ps5/`, the session opened on that platform. With
/// `inputs.root` the working directory, every path the workbench shows (the bar, a save, the
/// header's provenance) is relative to the repository, so no front end is answered where it lies
/// on the host (ps4-abi ABI-136.4).
pub fn open_library(library: &str, inputs: &Inputs) -> Result<Workbench, String> {
    let platform = inputs.platform();
    let names = under(
        &inputs.root,
        of_platform("names", platform, &format!("{library}.yaml")),
    );
    let measured = under(&inputs.root, of_platform("measured", platform, library));
    if !atlas_format::layout::is_measured(&measured) {
        let root = under(&inputs.root, of_platform("measured", platform, ""));
        return Err(atlas_measure::module_cache::with_native_hint(
            format!("no library {library} is measured"),
            &root,
            library,
        ));
    }
    open(&names, &measured, inputs)
}

/// The pinned FreeBSD trees a workbench reads pages, syscalls and headers from: none for a project
/// that brings its own page.
fn pinned_trees(inputs: &Inputs) -> Vec<atlas_external::Tree> {
    if inputs.pinned_pages {
        inputs.settings.trees.clone()
    } else {
        Vec::new()
    }
}

/// The session of [`open`]: `names` beside `measured` with what `check` holds a names file to
/// (ps4libdoc's names, every pinned FreeBSD tree's pages, syscalls and headers, FreeBSD's
/// descriptions, the annotations), at the reference. What a save is checked against.
pub fn session(names: &Path, measured: &Path, inputs: &Inputs) -> Result<Session, String> {
    let root = &inputs.root;
    let settings = &inputs.settings;
    let path = NamesPath::new(names)?;
    let mut session = Session::open(path, measured)?.with_tools(Tools::new(settings.clone()));
    // ATL-59.5: the images, whose strings may name an export no list names.
    session = session.with_images(inputs.modules.clone(), inputs.home.clone());
    // ps4-abi decision-38: a person's names for the code of each image, beside names/.
    session = session.with_annotations(&under(root, atlas_choices::annotations::DIR))?;
    let external = under(root, "external/ps4libdoc");
    if external.is_dir() {
        session = session.with_external(&external)?;
    }
    // ps4-abi decision-15, ABI-49: FreeBSD's manual pages from every tree pins.toml pins, in its order.
    let trees = pinned_trees(inputs);
    // ps4-abi ABI-53: the syscall table of the first tree, for the names an argument's flow proposes.
    if let Some(tree) = trees.first() {
        let master = tree.checkout()?.join("sys/kern/syscalls.master");
        session = session.with_syscalls(&master, tree.short())?;
    }
    // ps4-abi decision-20: every tree's headers, laid out by the pinned LLVM, propose a layout's fields.
    let llvm = settings.bin.clone();
    session = session.with_freebsd_headers(trees.clone(), llvm);
    for tree in &trees {
        let dir = tree.checkout()?.to_path_buf();
        session = session.with_freebsd(&dir, &tree.label())?;
    }
    for (dir, label) in &inputs.freebsd_pages {
        session = session.with_freebsd(dir, label)?;
    }
    // ps4-abi decision-24: FreeBSD's descriptions, as `ps4-abi generate` reads them.
    // ps4-abi decision-40: a tree given beside the pinned ones (serve's fixtures) is matched and carried from
    // as they are, pinned at the commit its label names.
    let mut docs = atlas_external::freebsd_doc::Docs::load(
        &trees,
        &under(root, atlas_external::freebsd_doc::DIR),
    );
    for (dir, label) in &inputs.freebsd_pages {
        let commit = label.rsplit(' ').next().unwrap_or_default().to_string();
        docs = docs.and_then(|d| d.with_tree(dir, label, &commit));
    }
    // decision-17: the error numbers are the pinned FreeBSD's, whatever pages are read.
    let docs = docs.map(|mut d| {
        if d.errnos.is_none() {
            d.errnos = settings
                .trees
                .first()
                .and_then(|t| t.errnos().ok())
                .map(std::sync::Arc::new);
        }
        d
    });
    Ok(session.with_docs(docs))
}

/// A workbench over `names` beside `measured`, with every input `inputs` names: ps4libdoc's names,
/// every pinned FreeBSD tree's pages, syscalls and headers, FreeBSD's descriptions, the name hints,
/// the code of the image in the store with Ghidra's decompiler, and the cross-references; at the
/// version asked for, else the reference.
pub fn open(names: &Path, measured: &Path, inputs: &Inputs) -> Result<Workbench, String> {
    let root = &inputs.root;
    let settings = &inputs.settings;
    let mut session = session(names, measured, inputs)?;
    let external = under(root, "external/ps4libdoc");
    let mut code = Code::open(&inputs.modules, session.measured()).with_home(inputs.home.clone());
    for tree in pinned_trees(inputs) {
        code = code.with_syscalls(&tree.label(), tree.syscalls()?);
    }
    // ps4-abi decision-29 §7: every opening starts at the reference, unless it names another version.
    if inputs.platform.is_some() || inputs.firmware.is_some() {
        let mut to = session.selection().clone();
        if let Some(platform) = &inputs.platform {
            if *platform != to.platform {
                session.select_platform(platform)?;
                to = session.selection().clone();
            }
        }
        if let Some(fw) = &inputs.firmware {
            to.firmware = fw.clone();
        }
        session.select(to)?;
    }
    // ps4-abi ABI-42: name hints, when `ps4-abi hints` has written them for this library.
    if let Some(dir) = &inputs.hints {
        let library = session.measured()["library"]
            .as_str()
            .unwrap_or("")
            .to_string();
        session = session.with_hints_dir(dir);
        let hints = dir.join(format!("{library}.json"));
        if hints.is_file() {
            session = session.with_hints(&hints)?;
        }
    }
    if external.is_dir() {
        // No library and no module file: only the lists of known names, each hashed.
        let known = atlas_external::known::known_names("", "", &external)?;
        code = code.with_known(known);
    }
    // ps4-abi ABI-82: the C, read by the pinned Ghidra decompiler when first asked for (ps4-abi decision-25).
    code = code
        .with_ghidra(settings.decomp.clone())
        .with_timeout(inputs.decomp_timeout)
        .with_kept(inputs.c_cache.as_deref())
        .with_shared(inputs.shared_c.clone());
    let xrefs = Xrefs::new(Config {
        modules: inputs.modules.clone(),
        corpora: inputs.corpora.clone(),
        cache: inputs.xrefs_cache.clone(),
        measured_dir: Some(
            measured
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
        ),
    });
    Ok(Workbench::new(session)
        .with_mandoc(&settings.mandoc)
        .with_code(code)
        .with_xrefs(xrefs))
}
