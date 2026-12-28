// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where the pinned tools are when orbatlas runs (decision-2 amended): every FreeBSD tree, the
//! pinned LLVM's `bin`, mandoc and Ghidra's decomp, as pins.toml pins them and `cargo xtask
//! bootstrap` puts them. A front end locates them ([`Settings::located`]) and hands them to the
//! session ([`Tools`]); nothing below it looks them up.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use atlas_choices::names::{FamiliesOf, HeaderMember, HeaderMembers};
use atlas_decomp::decomp::Decomp;
use atlas_external::constants::Defines;
use atlas_external::Tree;
use atlas_generate::Pinned;
use atlas_project::pins::{self, Cache, Pins};

/// The pinned tools, located.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Every pinned FreeBSD tree, in pins.toml's order.
    pub trees: Vec<Tree>,
    /// The pinned LLVM's `bin`: its clang lays FreeBSD's structures out.
    pub bin: PathBuf,
    pub mandoc: PathBuf,
    /// Ghidra's console decompiler, for the C (a reading aid, ps4-abi decision-25).
    pub decomp: Decomp,
    /// ps4libdoc's bare clone.
    pub ps4libdoc: PathBuf,
    /// zecoxao/sce_symbols's checkout (decision-20), read once by the [`Tools`] holding it.
    pub sce_symbols: atlas_external::sce_symbols::At,
}

/// Why the pinned tools are not located.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unlocated {
    /// A tool or a tree is not where bootstrap puts it.
    MissingTool(PathBuf),
    /// pins.toml, the host or the cache could not say where they are.
    Pins(String),
}

impl fmt::Display for Unlocated {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unlocated::MissingTool(path) => {
                write!(f, "no {}: run `cargo xtask bootstrap`", path.display())
            }
            Unlocated::Pins(why) => f.write_str(why),
        }
    }
}

impl From<Unlocated> for String {
    fn from(u: Unlocated) -> String {
        u.to_string()
    }
}

impl Settings {
    /// `pins` located in `cache`. A tool that is not where bootstrap puts it is
    /// [`Unlocated::MissingTool`].
    pub fn from_pins(pins: &Pins, cache: &Cache) -> Result<Settings, Unlocated> {
        let mut trees = Vec::new();
        for t in &pins.freebsd {
            let dir = cache.freebsd(t);
            if !dir.join(".git").exists() {
                return Err(Unlocated::MissingTool(dir));
            }
            trees.push(Tree {
                name: t.name.clone(),
                commit: t.commit.clone(),
                dir,
            });
        }
        let host = pins::host()
            .ok_or_else(|| Unlocated::Pins("no LLVM is pinned for this host".into()))?;
        let bin = pins::llvm_bin_in(pins, cache)
            .map_err(|_| Unlocated::MissingTool(cache.llvm(&pins.llvm, host).join("bin/clang")))?;
        let mandoc = cache.mandoc(&pins.mandoc).join("bin/mandoc");
        let decomp = Decomp::at(&cache.ghidra(&pins.ghidra));
        for tool in [&mandoc, &decomp.binary] {
            if !tool.is_file() {
                return Err(Unlocated::MissingTool(tool.clone()));
            }
        }
        let names = cache.sce_symbols(&pins.sce_symbols);
        if !names.join(".git").exists() {
            return Err(Unlocated::MissingTool(names));
        }
        Ok(Settings {
            trees,
            bin,
            mandoc,
            decomp,
            ps4libdoc: cache.ps4libdoc(),
            sce_symbols: atlas_external::sce_symbols::At {
                dir: names,
                commit: pins.sce_symbols.commit.clone(),
                files: pins.sce_symbols.files.clone(),
            },
        })
    }

    /// For a front end only: the pins this orbatlas was built with, in the cache under `$HOME`,
    /// with decomp's debug aids where this process names them (`ATLAS_DECOMP_TRACE`,
    /// `ATLAS_DECOMP_KEEP_XML`).
    pub fn located() -> Result<Settings, Unlocated> {
        let pins = Pins::built().map_err(Unlocated::Pins)?;
        let cache = Cache::from_env().map_err(Unlocated::Pins)?;
        let mut settings = Settings::from_pins(&pins, &cache)?;
        settings.decomp.trace = std::env::var_os("ATLAS_DECOMP_TRACE").map(PathBuf::from);
        settings.decomp.keep_xml = std::env::var_os("ATLAS_DECOMP_KEEP_XML").map(PathBuf::from);
        Ok(settings)
    }

    /// What the generator is handed: the trees, clang and mandoc.
    pub fn pinned(&self) -> Pinned {
        Pinned::new(self.trees.clone(), self.bin.clone(), self.mandoc.clone())
    }
}

/// For a front end only: ps5rs's list (atl-107.78), as the pins this orbatlas was built with pin it,
/// in the cache under `$HOME`. `external-ps5rs` alone reads it, so no other command needs it there.
pub fn ps5rs_list() -> Result<atlas_external::ps5rs::At, String> {
    let pins = Pins::built()?.ps5rs;
    Ok(atlas_external::ps5rs::At {
        file: Cache::from_env()?.ps5rs(&pins),
        commit: pins.commit,
        path: pins.path,
        sha256: pins.sha256,
    })
}

/// What a session given no pinned tools says, where it would read one.
pub const NOT_GIVEN: &str = "the session was given no pinned tools";

/// The pinned tools a session reads, with what is read through them (the headers laid out, the
/// constant families) kept once for every library and workbench sharing them; or none, where a
/// session was built without them and every lookup says so ([`NOT_GIVEN`]).
#[derive(Clone, Default)]
pub struct Tools(Option<Arc<Located>>);

struct Located {
    settings: Settings,
    pinned: Pinned,
    /// Each tree's `#define`s, read once as text, by the tree's name (ATL-15).
    defines: std::sync::Mutex<std::collections::BTreeMap<String, Arc<Defines>>>,
    /// sce_symbols read and hashed, once, when a proposal first asks (decision-20).
    names: std::sync::OnceLock<Result<Arc<atlas_external::sce_symbols::List>, String>>,
}

impl fmt::Debug for Tools {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Tools")
            .field(&self.0.as_ref().map(|l| &l.settings))
            .finish()
    }
}

impl Tools {
    /// The tools `settings` locates. sce_symbols' names are read on a thread of their own from
    /// now (decision-20, about 0.3 s), so the first proposal or search that needs them waits at
    /// most for what is left of it.
    pub fn new(settings: Settings) -> Tools {
        let pinned = settings.pinned();
        let tools = Tools(Some(Arc::new(Located {
            settings,
            pinned,
            defines: Default::default(),
            names: Default::default(),
        })));
        let early = tools.clone();
        std::thread::spawn(move || {
            let _ = early.sce_symbols();
        });
        tools
    }

    /// No pinned tools: every lookup says [`NOT_GIVEN`].
    pub fn none() -> Tools {
        Tools(None)
    }

    pub fn settings(&self) -> Result<&Settings, String> {
        self.0
            .as_ref()
            .map(|l| &l.settings)
            .ok_or_else(|| NOT_GIVEN.to_string())
    }

    /// What the generator reads, made once for these tools.
    pub fn pinned(&self) -> Result<&Pinned, String> {
        self.0
            .as_ref()
            .map(|l| &l.pinned)
            .ok_or_else(|| NOT_GIVEN.to_string())
    }

    /// The pinned trees' headers, as check looks a `freebsd` source up in them; with no tools,
    /// lookups that each say so.
    pub fn headers(&self) -> &dyn HeaderMembers {
        match &self.0 {
            Some(l) => l.pinned.headers(),
            None => &NoTools,
        }
    }

    /// The constant families, read from the pinned trees by the pinned clang through
    /// [`Self::headers`]: what check holds a set to, and what the Constants view and the
    /// decompiler read.
    pub fn families(&self) -> FamiliesOf<'_> {
        FamiliesOf(self.headers())
    }

    /// The pinned tree named `name` (`11`).
    pub fn tree(&self, name: &str) -> Option<&Tree> {
        self.settings().ok()?.trees.iter().find(|t| t.name == name)
    }

    /// sce_symbols' names, read and hashed once and kept for every library sharing these tools;
    /// why not, where the checkout cannot be read or there are no tools.
    pub fn sce_symbols(&self) -> Result<Arc<atlas_external::sce_symbols::List>, String> {
        let located = self.0.as_ref().ok_or_else(|| NOT_GIVEN.to_string())?;
        located
            .names
            .get_or_init(|| located.settings.sce_symbols.read().map(Arc::new))
            .clone()
    }

    /// The `#define`s of the pinned tree named `name`, read once for these tools.
    pub fn defines(&self, name: &str) -> Option<Arc<Defines>> {
        let located = self.0.as_ref()?;
        let tree = self.tree(name)?;
        let mut held = located.defines.lock().unwrap_or_else(|e| e.into_inner());
        Some(
            held.entry(name.to_string())
                .or_insert_with(|| Arc::new(Defines::of(tree)))
                .clone(),
        )
    }
}

/// No pinned header can be read: the session was given no tools.
struct NoTools;

impl HeaderMembers for NoTools {
    fn member(&self, _: &str, _: &str) -> Result<HeaderMember, String> {
        Err(NOT_GIVEN.into())
    }

    fn family(
        &self,
        tree: &str,
        header: &str,
        prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        Err(format!(
            "FreeBSD {tree}'s {header} ({prefix}*) is not read: {NOT_GIVEN}"
        ))
    }
}
