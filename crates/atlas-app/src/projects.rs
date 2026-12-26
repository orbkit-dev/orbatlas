// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What opens and makes projects on the real backend (ATL-64, ATL-66.5): atlas-api's [`Projects`],
//! answered as atlas-fake's `FakeProjects` answers it over recordings, each refusal naming its
//! field (`directory`, `store`, `firmware`); and [`Closed`], the window's [`Atlas`] while no
//! project is open, which answers only what a store or a dump holds and what a name hashes to.
//!
//! A project made here is the data directory `Project::create` writes, its `store.needs` the
//! firmware group picked (`<platform>/firmware/<fw>`): what it measures from, and the firmware its
//! names are for on that platform (docs/ui/redesign.md 11.7,
//! [`crate::commands::project::firmware_for`]). The platform is the session's selection, as the
//! firmware looked at is: the new project's session starts on the one picked, and nothing written
//! fixes it. The store's path is the person's and is not written into it (docs/project-file.md).

use std::path::{Path, PathBuf};

#[allow(clippy::wildcard_imports)]
use atlas_api::*;
use atlas_project::{Locator, Tool};

use crate::settings::{Settings, Unlocated};

/// What every query of [`Closed`] says: there is no project to ask.
pub const NO_PROJECT: &str = "no project is open: open one, or start a new one";

/// The commit a new project's file records: no orbatlas has made any of its data yet. The commit is
/// provenance only, never compared (docs/project-file.md), and the format asks for 40 hex digits.
pub const NO_COMMIT: &str = "0000000000000000000000000000000000000000";

fn refused(field: &str, why: impl Into<String>) -> Refusal {
    Refusal::Refused {
        field: Some(field.into()),
        why: why.into(),
    }
}

/// The projects the desktop opens and makes, over the store `locator` finds and the pinned tools
/// `settings` locates.
pub struct AppProjects {
    locator: Locator,
    settings: Result<Settings, Unlocated>,
    /// Where a directory typed relative is looked for: the directory the window was started in.
    base: PathBuf,
    /// Whether a project opened becomes the working directory, as the desktop's first one does
    /// (ps4-abi ABI-136.4: nothing it shows names where it lies).
    enter: bool,
}

impl AppProjects {
    /// Projects under `base`, the working directory left as it is.
    pub fn new(
        locator: Locator,
        settings: Result<Settings, Unlocated>,
        base: impl Into<PathBuf>,
    ) -> AppProjects {
        AppProjects {
            locator,
            settings,
            base: base.into(),
            enter: false,
        }
    }

    /// The same, each project opened becoming the working directory: the desktop's.
    pub fn entering(mut self) -> AppProjects {
        self.enter = true;
        self
    }

    fn path(&self, typed: &str) -> PathBuf {
        atlas_project::locate::typed_path(typed, self.locator.home.as_deref(), &self.base)
    }

    /// The project at `dir` opened over the store `locator` finds, its session on `platform` where
    /// one is asked for (else the one it starts on), entered where the desktop asks;
    /// one that does not open leaves the working directory as it was.
    fn opened(
        &self,
        dir: &Path,
        platform: Option<&str>,
        locator: &Locator,
    ) -> Result<Box<dyn Atlas>, Refusal> {
        let before = if self.enter {
            let before =
                std::env::current_dir().map_err(|e| refused("directory", e.to_string()))?;
            std::env::set_current_dir(dir)
                .map_err(|e| refused("directory", format!("{}: {e}", dir.display())))?;
            Some(before)
        } else {
            None
        };
        let at = if self.enter { Path::new(".") } else { dir };
        match crate::commands::project::open_on(at, None, platform, locator, self.settings.clone())
        {
            Ok(o) => Ok(Box::new(o.app)),
            Err(why) => {
                if let Some(b) = before {
                    std::env::set_current_dir(b).ok();
                }
                Err(refused("directory", why))
            }
        }
    }
}

impl Projects for AppProjects {
    fn open(&mut self, root: &str) -> Result<Box<dyn Atlas>, Refusal> {
        let root = root.trim();
        if root.is_empty() {
            return Err(refused("directory", "a directory for the project"));
        }
        let dir = self.path(root);
        atlas_project::Project::open(&dir).map_err(|e| refused("directory", e.to_string()))?;
        self.opened(&dir, None, &self.locator)
    }

    fn create(&mut self, new: &NewProject) -> Result<Box<dyn Atlas>, Refusal> {
        let root = new.root.trim();
        if root.is_empty() {
            return Err(refused("directory", "a directory for the project"));
        }
        let dir = self.path(root);
        if dir.join(atlas_project::PROJECT_FILE).exists() {
            return Err(refused(
                "directory",
                format!("{root} is a project already: open it"),
            ));
        }
        let platform = if new.platform.is_empty() {
            atlas_format::conventions::DEFAULT_PLATFORM.to_string()
        } else {
            new.platform.clone()
        };
        if !atlas_shared::platforms::is_platform(&platform) {
            return Err(refused(
                "firmware",
                format!(
                    "{platform} is no platform: one of {}",
                    atlas_shared::platforms::PLATFORMS.join(", ")
                ),
            ));
        }
        // The store given, else the one configured; a project needs one to open its libraries.
        let locator = match new.store.as_deref().map(str::trim) {
            Some(path) if !path.is_empty() => Locator {
                home: self.locator.home.clone(),
                store_var: Some(self.path(path).into_os_string()),
            },
            _ => self.locator.clone(),
        };
        let store = locator
            .locate()
            .map_err(|e| refused("store", e.to_string()))?;
        let held =
            crate::api::project::store(Some(&store.root)).map_err(|w| refused("store", w))?;
        let offered: Vec<String> = held
            .firmwares()
            .into_iter()
            .filter(|(p, _)| *p == platform)
            .map(|(_, f)| f)
            .collect();
        let firmware = match &new.firmware {
            Some(f) if offered.contains(f) => Some(f.clone()),
            Some(f) => {
                return Err(refused(
                    "firmware",
                    format!("the store holds no {platform} {f}"),
                ))
            }
            None => offered.first().cloned(),
        };
        let tool = Tool {
            commit: NO_COMMIT.into(),
            measuring_digest: crate::commands::project::running().measuring_digest,
        };
        let mut project = atlas_project::Project::create(&dir, tool)
            .map_err(|e| refused("directory", e.to_string()))?;
        if let Some(fw) = &firmware {
            project.file.store.needs = vec![format!("{platform}/firmware/{fw}")];
            project
                .save()
                .map_err(|e| refused("directory", e.to_string()))?;
        }
        self.opened(&dir, Some(&platform), &locator)
    }
}

/// The window's [`Atlas`] while no project is open (ATL-64, board `States`): every question of a
/// project refused as not found, so the window says No project is open; what a store holds is read
/// (a new project's store is checked as it is typed) and what a name hashes to answered.
pub struct Closed;

fn none<T>() -> Result<T, Refusal> {
    Err(Refusal::NotFound {
        why: NO_PROJECT.into(),
    })
}

impl Atlas for Closed {
    fn revision(&self) -> Revision {
        Revision(1)
    }

    fn functions(&self) -> Vec<(FunctionId, String)> {
        Vec::new()
    }

    fn store_at(&self, _at: Revision, path: &str) -> Result<Store, Refusal> {
        crate::api::project::store(Some(Path::new(path))).map_err(|why| refused("store", why))
    }

    fn dump_at(&self, _at: Revision, path: &str) -> Result<DumpRead, Refusal> {
        crate::commands::store::dump_at(Path::new(path)).map_err(|why| refused("dump", why))
    }

    fn nid_of(&self, _at: Revision, name: &str) -> Result<String, Refusal> {
        Ok(atlas_shared::nid(name))
    }

    fn select(&mut self, _select: Select) -> Result<Applied, Refusal> {
        none()
    }

    fn other_sides(
        &self,
        _at: Revision,
        _function: &FunctionId,
    ) -> Result<Vec<OtherSide>, Refusal> {
        none()
    }

    fn function_c(&self, _at: Revision, _function: &FunctionId) -> Result<FunctionC, Refusal> {
        none()
    }

    fn call_card(&self, _at: Revision, _call: &CallAt) -> Result<CallCard, Refusal> {
        none()
    }

    fn token_menu(&self, _at: Revision, _token: &TokenAt) -> Result<TokenMenu, Refusal> {
        none()
    }

    fn customize_form(&self, _at: Revision, _local: &LocalId) -> Result<CustomizeForm, Refusal> {
        none()
    }

    fn next_function(
        &self,
        _at: Revision,
        _libraries: &[String],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        none()
    }

    fn reading(
        &self,
        at: atlas_api::Revision,
        function: &atlas_api::FunctionId,
    ) -> Result<atlas_api::Reading, atlas_api::Refusal> {
        let _ = (at, function);
        none()
    }

    fn steps(&self, _at: Revision, _function: &FunctionId) -> Result<Steps, Refusal> {
        none()
    }

    fn manual(&self, _at: Revision, _page: &PageId) -> Result<ManualPage, Refusal> {
        none()
    }

    fn versions(&self, _at: Revision, _library: &str) -> Result<Versions, Refusal> {
        none()
    }

    fn layouts(&self, _at: Revision, _library: &str) -> Result<Layouts, Refusal> {
        none()
    }

    fn layout(&self, _at: Revision, _key: &str) -> Result<Layout, Refusal> {
        none()
    }

    fn layout_steps(&self, _at: Revision, _key: &str) -> Result<StepList, Refusal> {
        none()
    }

    fn layout_proposals(
        &self,
        _at: Revision,
        _key: &str,
        _field: Option<usize>,
    ) -> Result<Proposals, Refusal> {
        none()
    }

    fn try_edits(&self, _at: Revision, _trial: &EditTrial) -> Result<Tried, Refusal> {
        none()
    }

    fn module_state(&self, _at: Revision, _library: &str) -> Result<Vec<Range>, Refusal> {
        none()
    }

    fn range_steps(
        &self,
        _at: Revision,
        _library: &str,
        _start: u64,
        _end: u64,
    ) -> Result<StepList, Refusal> {
        none()
    }

    fn range_detail(
        &self,
        _at: Revision,
        _library: &str,
        _start: u64,
        _end: u64,
    ) -> Result<RangeDetail, Refusal> {
        none()
    }

    fn function_list(&self, _at: Revision, _query: &ListQuery) -> Result<FunctionList, Refusal> {
        none()
    }

    fn declaration(&self, _at: Revision, _function: &FunctionId) -> Result<Declaration, Refusal> {
        none()
    }

    fn step_evidence(&self, _at: Revision, _step: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal> {
        none()
    }

    fn fill_in(&self, _at: Revision, _step: &StepAt) -> Result<FillIn, Refusal> {
        none()
    }

    fn carry(&self, _at: Revision, _function: &FunctionId) -> Result<CarryView, Refusal> {
        none()
    }

    fn source_form(&self, _at: Revision, _of: &FormFor) -> Result<SourceForm, Refusal> {
        none()
    }

    fn check_source(&self, _at: Revision, _ask: &CheckAsk) -> Result<Checked, Refusal> {
        none()
    }

    fn constants(&self, _at: Revision, _library: &str) -> Result<ConstantList, Refusal> {
        none()
    }

    fn constant_set(
        &self,
        _at: Revision,
        _library: &str,
        _set: &str,
    ) -> Result<ConstantSet, Refusal> {
        none()
    }

    fn value_rows(
        &self,
        _at: Revision,
        _ask: &atlas_api::RowsAsk,
    ) -> Result<atlas_api::RowsChecked, Refusal> {
        none()
    }

    fn constant_family(
        &self,
        _at: Revision,
        _library: &str,
        _family: &Family,
        _argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal> {
        none()
    }

    fn constant_argument(
        &self,
        _at: Revision,
        _argument: &(FunctionId, usize),
    ) -> Result<ArgumentDetails, Refusal> {
        none()
    }

    fn constant_headers(
        &self,
        _at: Revision,
        _library: &str,
        _tree: &str,
        _argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal> {
        none()
    }

    fn arg_values(&self, _at: Revision, _function: &FunctionId) -> Result<Vec<ArgValues>, Refusal> {
        none()
    }

    fn project(&self, _at: Revision) -> Result<Project, Refusal> {
        none()
    }

    fn progress(&self, _at: Revision) -> Result<ProjectProgress, Refusal> {
        none()
    }

    fn notes(
        &self,
        _at: Revision,
        _library: Option<&str>,
    ) -> Result<Vec<atlas_api::FunctionNote>, Refusal> {
        none()
    }

    fn configure(&mut self, _configure: Configure) -> Configured {
        none()
    }

    fn pages_of(&self, _at: Revision, _function: &FunctionId) -> Result<FunctionPages, Refusal> {
        none()
    }

    fn history(&self, _at: Revision) -> Result<History, Refusal> {
        none()
    }

    fn unsaved(&self, _at: Revision) -> Result<Unsaved, Refusal> {
        none()
    }

    fn listing(&self, _at: Revision, _function: &FunctionId) -> Result<Listing, Refusal> {
        none()
    }

    fn listing_card(&self, _at: Revision, _call: &CallAt) -> Result<CallCard, Refusal> {
        none()
    }

    fn listing_menu(&self, _at: Revision, _token: &TokenAt) -> Result<TokenMenu, Refusal> {
        none()
    }

    fn follow(&self, _at: Revision, _view: View, _call: &CallAt) -> Result<Followed, Refusal> {
        none()
    }

    fn trial(&self, _at: Revision, _ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        none()
    }

    fn split_panel(&self, _at: Revision, _local: &LocalId) -> Result<SplitPanel, Refusal> {
        none()
    }

    fn global_proposal(&self, _at: Revision, _token: &TokenAt) -> Result<GlobalProposal, Refusal> {
        none()
    }

    fn type_card(&self, _at: Revision, _ty: &TypeAt) -> Result<TypeCard, Refusal> {
        none()
    }

    fn summary(&self, _at: Revision, _function: &FunctionId) -> Result<Summary, Refusal> {
        none()
    }

    fn pointer_targets(
        &self,
        _at: Revision,
        _view: View,
        _token: &TokenAt,
    ) -> Result<Vec<atlas_api::PointerTarget>, Refusal> {
        none()
    }
    fn pointer_accesses(
        &self,
        _at: Revision,
        _target: &atlas_api::PointerTarget,
    ) -> Result<Vec<atlas_api::PointerAccess>, Refusal> {
        none()
    }

    fn touches(&self, _at: Revision, _library: &str, _address: u64) -> Result<Touches, Refusal> {
        none()
    }

    fn function_at(
        &self,
        _at: Revision,
        _library: &str,
        _address: u64,
    ) -> Result<atlas_api::FunctionAt, Refusal> {
        none()
    }

    fn call_sites(
        &self,
        _at: Revision,
        _function: &FunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        none()
    }

    fn kept_c(&self, _at: Revision, _function: &FunctionId) -> Result<FunctionC, Refusal> {
        none()
    }

    fn kept_current(&self, _at: Revision, _function: &FunctionId) -> Result<bool, Refusal> {
        none()
    }

    fn library_find(&self, _at: Revision, _ask: &FindAsk) -> Result<LibraryFound, Refusal> {
        none()
    }

    fn internal(&self, _at: Revision, _function: &FunctionId) -> Result<Internal, Refusal> {
        none()
    }

    fn image_structures(
        &self,
        _at: Revision,
        _function: &FunctionId,
    ) -> Result<ImageStructures, Refusal> {
        none()
    }

    fn image_structure(&self, _at: Revision, _of: &StructureAt) -> Result<ImageStructure, Refusal> {
        none()
    }

    fn field_type_size(&self, _at: Revision, _of: &TypeSizeAt) -> Result<Option<u64>, Refusal> {
        none()
    }

    fn header(&self, _at: Revision, _library: &str) -> Result<HeaderPreview, Refusal> {
        none()
    }

    fn preview_page(&self, _at: Revision, _path: &str) -> Result<PreviewFile, Refusal> {
        none()
    }

    fn preview_url(&self, _at: Revision, _function: &FunctionId) -> Result<String, Refusal> {
        none()
    }

    fn result(&self, _at: Revision, _function: &FunctionId) -> Result<FunctionResult, Refusal> {
        none()
    }

    fn preview_edit(&self, _at: Revision, _edit: &Edit) -> Result<EditPreview, Refusal> {
        none()
    }

    fn review(&self, _at: Revision) -> Result<Review, Refusal> {
        none()
    }

    fn pull_requests(&self, _at: Revision) -> Result<Vec<PullRequestReview>, Refusal> {
        none()
    }
    fn review_functions(&self, _at: Revision) -> Result<Vec<ReviewFunction>, Refusal> {
        none()
    }
    fn review_function_detail(
        &self,
        _at: Revision,
        _function: &ReviewFunctionId,
    ) -> Result<ReviewDetail, Refusal> {
        none()
    }
    fn review_call_sites(
        &self,
        _at: Revision,
        _function: &ReviewFunctionId,
    ) -> Result<CallSites, Refusal> {
        none()
    }
    fn mark_review(&mut self, _mark: MarkReview) -> Result<Applied, Refusal> {
        none()
    }
    fn merge_review(&mut self, _merge: MergeReview) -> Result<Applied, Refusal> {
        none()
    }

    fn review_detail(&self, _at: Revision, _change: usize) -> Result<ReviewDetail, Refusal> {
        none()
    }

    fn command(&mut self, _command: Command) -> Result<Applied, Refusal> {
        none()
    }

    fn start_job(&mut self, _start: StartJob) -> Result<Started, Refusal> {
        none()
    }

    fn finish_job(&mut self, _id: JobId) -> Result<Applied, Refusal> {
        none()
    }

    fn firmware_comparison(
        &self,
        _at: Revision,
        _library: &str,
        _other: &str,
    ) -> Result<FirmwareComparison, Refusal> {
        none()
    }

    fn code_comparison(
        &self,
        _at: Revision,
        _function: &FunctionId,
        _other: &str,
    ) -> Result<CodeComparison, Refusal> {
        none()
    }

    fn platform_comparison(
        &self,
        _at: Revision,
        _library: &str,
        _other: &str,
    ) -> Result<atlas_api::PlatformComparison, Refusal> {
        none()
    }

    fn platform_code(
        &self,
        _at: Revision,
        _function: &FunctionId,
        _other: &str,
    ) -> Result<CodeComparison, Refusal> {
        none()
    }
}
