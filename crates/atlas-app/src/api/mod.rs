//! The Atlas trait over the session (ATL-5.10b, ATL-6): every query of atlas-api answered from the
//! workbench's own types ([`code`], [`function`], [`layouts`], [`constants`], [`project`] map them),
//! every command applied to it by identity against a revision. A command is one or more of the
//! workbench's edits, and the first refused is its answer, the edit taken back whole. Undo and Redo
//! go through [`crate::history`] over the library's edits ([`crate::Session::edits`]).

mod atlas;
pub mod code;
mod code_pairs;
pub mod constants;
mod demangle;
pub mod function;
mod header;
#[cfg(test)]
#[path = "../../tests/image_writes/documents.rs"]
mod image_document_tests;
mod image_preview;
mod next_function;
use crate::commands::jobs;
pub mod layouts;
pub mod project;
pub(crate) mod reading;
pub(crate) mod reading_follow;
mod reading_open;
mod references;
mod requests;
pub mod result;
mod review;
mod run;
pub mod structures;
pub(crate) mod submit;
#[cfg(test)]
#[path = "../../tests/api/unloaded_library.rs"]
mod unloaded_library_tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_api::{
    Applied, ArgValues, ArgumentDetails, Atlas, BindTarget, CallAt, CallCard, CarryView, CheckAsk,
    Checked, CodeLine, Command, Configure, Configured, ConstantList, ConstantSet, CustomizeForm,
    Declaration, Edit, EvidenceEntry, Family, FamilyYield, FillIn, FormFor, FunctionC, FunctionId,
    FunctionList, FunctionPages, GeneratedFile, GlobalProposal, HeaderPreview, HeaderProposal,
    History, Job, JobId, Layout, Layouts, ListGroup, ListQuery, ListRow, ListView, Listing,
    LocalId, ManualPage, NoteAction, PageId, Part, PreviewFile, Project, ProjectChange,
    ProjectProgress, Proposals, Range, Refusal, Revision, SetKind, Source, SourceForm, SourceLine,
    StartJob, Started, StepAt, StepList, Steps, TokenAt, TokenMenu, TrialAsk, Versions, View,
};
use atlas_choices::entries::Entry;
use atlas_measure::module_cache;
use serde_json::{Map, Value};

use crate::launch::Inputs;
use crate::workbench::{CardFrom, CodeView, On, Shown, SourceWith, Target, Workbench};
use crate::Edits;

/// The width a manual page is rendered at: the preview's and FreeBSD's alike.
pub const MAN_WIDTH: usize = 78;

/// What the application holds between queries: where the project and the store are, the one
/// workbench (opened on the first library a query names, every other one opened by it as a jump
/// opens it).
struct Held {
    inputs: Inputs,
    /// The project's directory, absolute as it was when the project opened: where its jobs run,
    /// whatever the working directory is by then (ATL-66.5: a window that opens another project
    /// enters it while a job of this one may still run).
    at: PathBuf,
    /// The working directory then, which a relative store is resolved against for a job.
    opened_in: PathBuf,
    store: Option<PathBuf>,
    workbench: Option<Workbench>,
    /// The libraries the store's images export at the reference firmware, read once and again
    /// after a job changed the store or measured/ (ATL-12).
    store_libraries: Option<Vec<String>>,
    /// ATL-66.5: a library's measurement on another platform, by (platform, library), and each
    /// other platform's store exports by library, read once each until a job or a selection.
    others: std::collections::HashMap<(String, String), Option<std::sync::Arc<Value>>>,
    other_exports: std::collections::HashMap<String, Option<BTreeMap<String, BTreeSet<String>>>>,
    /// ATL-66.7: a library's names on another platform, by (platform, library), as its file is on
    /// disk, read once until a job or a selection: what is offered to take from there.
    other_names: std::collections::HashMap<(String, String), Option<NamesDoc>>,
    /// ATL-66.8: a library on the session's platform compared with another's, by (platform,
    /// library), made once until a job or a selection: the measurements alone, no names.
    other_facts:
        std::collections::HashMap<(String, String), std::sync::Arc<crate::compare::PlatformFacts>>,
    /// ATL-74: what each platform's measured/ exports, by platform, a set's members found in it,
    /// every measured/ file read whole, read once until a job or a selection.
    set_exports: std::collections::HashMap<String, std::sync::Arc<atlas_choices::sets::Exports>>,
    /// ATL-100.7: the identity kind's files read, until a job or a selection.
    identity: crate::same_code::Read,
    /// ATL-100.7 (decision-31 point 7): each image read for its code, by [`crate::code::image_key`],
    /// for the code compared across platforms; or why it does not read, with its file as it was
    /// then: a file that changed since is read again.
    codes: std::collections::HashMap<String, (crate::code::Stamp, ImageCode)>,
    /// atl-107.73: what the instructions set beside another platform's opened, for one library.
    beside: Option<code_pairs::Beside>,
}

/// An image's bodies, or why the image is not there or does not read.
type ImageCode = Result<std::sync::Arc<crate::same_code::ReadCode>, String>;

/// A names file as read, shared.
type NamesDoc = std::sync::Arc<Map<String, Value>>;

type CodeTrial = (Revision, TrialAsk, Result<Vec<CodeLine>, Refusal>);

/// The application: one project's session behind the Atlas trait.
pub struct App {
    held: RefCell<Held>,
    history: crate::history::History<Edits>,
    code_trials: RefCell<Vec<CodeTrial>>,
    /// The library a query names none of is asked of: the one opened first; none where the
    /// project measures none yet (ATL-64: a new project, a PS5 one before it measures a library).
    library: Option<String>,
    /// The project's directory as the launcher shows it.
    root: String,
    /// The firmware picked in the settings, where one is.
    firmware: Option<String>,
    /// What opening the project noticed ([`crate::commands::project::Opened::findings`]).
    notes: Vec<String>,
    /// The note that says measured/ was made with another measuring digest, which Regenerate
    /// sets right (ATL-12).
    digest_note: Option<usize>,
    /// The long jobs started (ATL-12).
    jobs: jobs::Jobs,
    /// The live preview's outputs, each library's kept by its revision (ATL-17).
    preview: RefCell<crate::preview::Preview>,
    /// What the function view reads of the function last asked about, at the revision it was read
    /// at (ATL-38): its declaration, its step's form and its evidence read it once, not each.
    reads: RefCell<Option<(Revision, FunctionId, std::sync::Arc<function::Reads>)>>,
    /// Set only while a submission's edits are applied: see [`reading_open::Held`].
    reason_reads: reading_open::Reads,
    /// The pull request under review, once a review job has finished (ATL-51).
    review: Option<Box<crate::commands::review::Held>>,
    pull_requests: crate::commands::review::Service,
    /// What the list of pull requests last read of each.
    pub(crate) pulls_read: crate::commands::review::pulls::Kept,
    /// How many times an entry was tried on the platform it would be taken to (atl-107.68).
    takes_tried: std::cell::Cell<usize>,
    /// The list of them as the window is shown it, read on its own thread (atl-107.65).
    pub(crate) listing: crate::commands::review::listing::Listing,
    /// ATL-59.12: what each Find over a library found, by the revision it was found at, the last
    /// few kept.
    found: RefCell<Vec<(Revision, atlas_api::LibraryFound)>>,
    /// ATL-78: the libraries the project's progress said are computing, their marks not built
    /// for the revision they are at: the next ask builds one of them.
    announced: RefCell<BTreeSet<String>>,
    /// ATL-78: each set's list as last counted, shown while a library of it is computing.
    counted_sets: RefCell<BTreeMap<String, Result<atlas_api::FunctionList, String>>>,
}

/// Each library's marks, or why they cannot be built (ATL-78).
pub(crate) type Rows = Vec<(String, Result<std::sync::Arc<crate::marks::Marks>, String>)>;

/// Where a library's NIDs are exported among the platforms a project holds (ATL-66.5).
pub(crate) struct OnWhere {
    current: String,
    held: Vec<String>,
    nids: BTreeMap<String, BTreeSet<String>>,
}

impl OnWhere {
    /// The platforms `nid` is exported on: the session's, and each other that exports it.
    fn of(&self, nid: &str) -> Vec<&str> {
        self.held
            .iter()
            .filter(|p| **p == self.current || self.nids.get(*p).is_some_and(|n| n.contains(nid)))
            .map(String::as_str)
            .collect()
    }

    /// Whether `nid` is where `on` asks: on that platform alone, or on every one held.
    pub(crate) fn admits(&self, on: &atlas_api::OnPlatforms, nid: &str) -> bool {
        let at = self.of(nid);
        match on {
            atlas_api::OnPlatforms::Only { platform } => at == [platform.as_str()],
            atlas_api::OnPlatforms::Both => at.len() == self.held.len(),
        }
    }
}

/// What the query names does not exist.
fn missing(why: impl Into<String>) -> Refusal {
    Refusal::NotFound { why: why.into() }
}

/// The session refused it, with its reason.
fn refused(why: impl Into<String>) -> Refusal {
    Refusal::Refused {
        field: None,
        why: why.into(),
    }
}

/// A field of the source refused, by the pick's key it is about.
fn field_refused(r: crate::source_form::FieldRefusal) -> Refusal {
    Refusal::Refused {
        field: r.field,
        why: r.message,
    }
}

/// What the session answered is not what atlas-api's type holds.
fn unread(why: String) -> Refusal {
    Refusal::NotFound { why }
}

fn words(p: Part) -> &'static str {
    match p {
        Part::Name => "name",
        Part::Type => "type",
    }
}

/// A source as the session takes a pick of its source form.
fn pick_map(source: &Source) -> Map<String, Value> {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.into(), v);
    };
    match source {
        Source::ModelReading {
            model,
            image,
            at,
            insn,
        } => {
            put("kind", "model-reading".into());
            put("model", model.clone().into());
            put("image", image.clone().into());
            put("at", at.clone().into());
            put("insn", insn.clone().into());
        }
        Source::Reading { corpus, image, at } => {
            put("kind", "reading".into());
            if let Some(c) = corpus {
                put("corpus", c.clone().into());
            }
            put("image", image.clone().into());
            put("at", at.clone().into());
        }
        Source::Freebsd { commit, file, line } => {
            put("kind", "freebsd".into());
            put("commit", commit.clone().into());
            put("file", file.clone().into());
            put("line", (*line).into());
        }
        Source::ConsoleRun { run } => {
            put("kind", "console-run".into());
            put("run", run.clone().into());
        }
        Source::ModelRun { model, run, tag } => {
            put("kind", atlas_choices::names::MODEL_RUN.into());
            put("model", model.clone().into());
            put("run", run.clone().into());
            put("tag", tag.clone().into());
        }
        Source::SonyString { image, at, text } => {
            put("kind", "sony-string".into());
            put("image", image.clone().into());
            put("at", at.clone().into());
            put("text", text.clone().into());
        }
        Source::CallSite { corpus, image, at } => {
            put("kind", "call-site".into());
            if let Some(c) = corpus {
                put("corpus", c.clone().into());
            }
            put("image", image.clone().into());
            put("at", at.clone().into());
        }
        Source::ArgumentFlow { chain } => {
            put("kind", "argument-flow".into());
            put("chain", chain.clone().into());
        }
        Source::Measurement { fact } => {
            put("kind", "measurement".into());
            put("fact", fact.clone().into());
        }
        Source::SonyName {
            image,
            platform,
            firmware,
            value,
            of,
            model,
        } => {
            put("kind", atlas_choices::names::SONY_NAME.into());
            put("image", image.clone().into());
            put("platform", platform.clone().into());
            put("firmware", firmware.clone().into());
            put("value", value.clone().into());
            put("enum", of.clone().into());
            if let Some(model) = model {
                put("model", model.clone().into());
            }
        }
        Source::SonyConstant {
            image,
            platform,
            firmware,
            of,
            field,
            value,
            integer,
            model,
        } => {
            put("kind", atlas_choices::names::SONY_CONSTANT.into());
            put("image", image.clone().into());
            put("platform", platform.clone().into());
            put("firmware", firmware.clone().into());
            put("type", of.clone().into());
            put("field", field.clone().into());
            put("value", value.clone().into());
            put("integer", integer.clone().into());
            if let Some(model) = model {
                put("model", model.clone().into());
            }
        }
    }
    m
}

/// A source as a person types it on the line a commit asks for next (names/'s words).
fn typed_words(source: &Source) -> String {
    match source {
        Source::Measurement { fact } => format!("measurement {fact}"),
        other => other.words(),
    }
}

/// The library a layout key names, and the function it is an argument of.
fn layout_subject(key: &str) -> Result<(&str, &str), Refusal> {
    function::layout_subject(key)
        .ok_or_else(|| missing(format!("{key} is no layout key <library>:<nid>:arg<n>")))
}

/// The function and the argument's position a layout key names (`<library>:<nid>:arg<n>`).
fn argument_of(key: &str) -> Option<(String, usize)> {
    let mut it = key.split(':');
    let (_, nid, arg) = (it.next()?, it.next()?, it.next()?);
    Some((nid.to_string(), arg.strip_prefix("arg")?.parse().ok()?))
}

/// Whether [`offered`] would reach past a reused source and a reading to the form's first kind,
/// which may be its call sites (ATL-56.2).
fn needs_sites(form: &SourceForm) -> bool {
    form.reuse.is_empty() && !form.kinds.iter().any(|k| k.kind == "reading")
}

/// A line the source form offers first, as a step list offers it: the first source it reuses,
/// else Code I read as the form first shows it, else its first kind's pick where that is whole.
fn offered(form: &SourceForm) -> Vec<SourceLine> {
    let reading = form
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .map(function::default_pick);
    form.reuse
        .first()
        .map(|r| r.pick.clone())
        .or(reading)
        .or_else(|| function::first_pick(form))
        .and_then(|p| Source::from_pick(&p).ok())
        .map(|pick| SourceLine {
            label: pick.words(),
            pick,
        })
        .into_iter()
        .collect()
}

// --- what a query names: the library current, a function, a layout, the code shown -------------

/// Make `lib` current.
fn library(wb: &mut Workbench, lib: &str) -> Result<(), Refusal> {
    if wb.session.library() != lib {
        wb.open_library(lib).map_err(missing)?;
    }
    Ok(())
}

/// Refused where `lib` measures no function `nid`: a row of its list, read without the list's
/// marks (ATL-38), which an edit makes again.
fn function_of(wb: &mut Workbench, lib: &str, nid: &str) -> Result<(), Refusal> {
    library(wb, lib)?;
    // Public choices retain the declared-version availability rule. An alternate edit has
    // already scoped this document to its complete image view.
    if crate::code::is_own_function(wb.session.measured(), nid) {
        Ok(())
    } else {
        Err(missing(format!("{lib} measures no function {nid}")))
    }
}

/// Refused where `lib` has no layout `key`.
fn layout_of(wb: &mut Workbench, lib: &str, key: &str) -> Result<(), Refusal> {
    library(wb, lib)?;
    if wb.layouts().rows.iter().any(|r| r.key == key) {
        Ok(())
    } else {
        Err(missing(format!("{lib} has no layout {key}")))
    }
}

/// What the code views show of `function` of `lib`: an export by its NID, or `fn_<address>`, a
/// function start the image does not export; in a library nothing measures, read-only
/// (ps4-abi ABI-136.22).
fn show(wb: &mut Workbench, lib: &str, function: &str) -> Result<Shown, Refusal> {
    wb.shown(lib, function).map_err(missing)
}

/// Whether `target` edits annotations/: a name of an unexported function, a local, a global
/// structure or a field of it, or their source.
fn annotates(target: &Target) -> bool {
    matches!(
        target,
        Target::Label { .. }
            | Target::LabelSource { .. }
            | Target::Local { .. }
            | Target::LocalSource { .. }
            | Target::Global { .. }
            | Target::GlobalScalar { .. }
            | Target::GlobalScalarSource { .. }
            | Target::GlobalSource { .. }
            | Target::Structure { .. }
            | Target::StructureSource
            | Target::GlobalField { .. }
            | Target::GlobalFieldSource { .. }
    )
}

impl Held {
    /// Where a job runs (ATL-12).
    fn place(&self) -> jobs::Place {
        let home = self.inputs.home.as_deref();
        let store = self.store.as_ref().map(|s| self.opened_in.join(s));
        jobs::Place::new(
            &self.at,
            store.as_deref(),
            home,
            self.inputs.sweep_cache.as_deref(),
        )
    }

    /// The libraries of the store at `platform`'s `firmware` with no measured/ file of the platform
    /// (ATL-12, ATL-66.5: a PS5 project's are its store's PS5 libraries); none where the project file
    /// or the store cannot say.
    fn unmeasured(&mut self, platform: &str, firmware: &str) -> Vec<String> {
        if self.store_libraries.is_none() {
            let libraries = self
                .place()
                .context()
                .and_then(|mut ctx| ctx.libraries_on(platform, firmware))
                .map(|l| l.into_iter().collect())
                .unwrap_or_default();
            self.store_libraries = Some(libraries);
        }
        let all = self.store_libraries.clone().unwrap_or_default();
        all.into_iter()
            .filter(|l| !atlas_format::layout::is_measured(&self.measured_file(l)))
            .collect()
    }

    /// external/freebsd-man written as names/ on disk now carries it (ATL-36), as `atlas-cli
    /// external-freebsd-man` writes it, through the preview's `transpositions`: what a save does
    /// once the names are written. What to add to the save's message: the files it wrote or
    /// removed, or why it wrote none; nothing where external/ was already what the names carry.
    fn write_transposition(
        &self,
        transpositions: &mut crate::transposition::Transpositions,
    ) -> Result<Option<String>, String> {
        // external/freebsd-man is carried from PS4's names alone: the generator makes a tree per
        // platform (ATL-66.6), and the transposition stays one, PS4's.
        if self.inputs.platform() != atlas_format::conventions::DEFAULT_PLATFORM {
            return Ok(None);
        }
        // PS4's trees: its root of measured/ (decision-26), the names/ PS4's sit at.
        let paths = atlas_generate::reader::Paths {
            measured: self.path("measured/ps4"),
            names: self.path("names"),
            external: self.path("external/ps4libdoc"),
            freebsd_man: self.path(atlas_external::freebsd_doc::DIR),
            include: self.path("include"),
        };
        let Some(workbench) = self.workbench.as_ref() else {
            return Ok(None);
        };
        let tools = workbench.session.tools();
        let written = tools
            .pinned()
            .and_then(|pinned| transpositions.write(&paths, pinned));
        let dir = atlas_external::freebsd_doc::DIR;
        match written {
            Ok(0) => Ok(None),
            Ok(n) => Ok(Some(format!(
                "transposed {dir}: {n} file(s) written or removed"
            ))),
            Err(why) => Err(format!("{dir} not transposed: {why}")),
        }
    }

    /// Set `name`'s members on the session's platform (ATL-74), and those it measures nothing of
    /// (ATL-77): the set's file read each time, resolved against what measured/ holds, read once.
    fn set_members(&mut self, name: &str) -> Result<crate::launch::SetOn, String> {
        let platform = self.inputs.platform().to_string();
        let project = self.exports_on(atlas_format::conventions::DEFAULT_PLATFORM)?;
        let on = self.exports_on(&platform)?;
        let sets = crate::launch::under(&self.inputs.root, "sets");
        crate::launch::members_on(&sets, name, &project, &on)
    }

    /// What `platform`'s measured/ exports, read once until a job or a selection (ATL-74).
    fn exports_on(
        &mut self,
        platform: &str,
    ) -> Result<std::sync::Arc<atlas_choices::sets::Exports>, String> {
        if let Some(e) = self.set_exports.get(platform) {
            return Ok(std::sync::Arc::clone(e));
        }
        let read = std::sync::Arc::new(crate::launch::exports_on(&self.inputs.root, platform)?);
        self.set_exports
            .insert(platform.to_string(), std::sync::Arc::clone(&read));
        Ok(read)
    }

    /// `library`'s directory in measured/ on the platform the workbench opens on (decision-26).
    fn measured_file(&self, library: &str) -> PathBuf {
        let platform = self.inputs.platform();
        let file = crate::launch::of_platform("measured", platform, library);
        crate::launch::under(&self.inputs.root, file)
    }

    /// `said` of `library`, which `platform` does not measure, with the name its native file is
    /// measured under there, if it is (atl-107.91).
    pub(crate) fn unmeasured_said(&self, said: String, platform: &str, library: &str) -> String {
        let root = crate::launch::of_platform("measured", platform, "");
        let root = crate::launch::under(&self.inputs.root, root);
        module_cache::with_native_hint(said, &root, library)
    }

    /// Why `library` does not open: the session's platform does not measure it.
    fn not_measured(&self, library: &str) -> String {
        let said = format!("no library {library} is measured");
        self.unmeasured_said(said, self.inputs.platform(), library)
    }

    /// What was read of other platforms, forgotten: the store or measured/ changed, or the
    /// session moved to another platform.
    fn forget_others(&mut self) {
        self.store_libraries = None;
        self.others.clear();
        self.other_exports.clear();
        self.other_names.clear();
        self.other_facts.clear();
        self.set_exports.clear();
        self.identity.clear();
        self.let_beside_go();
        self.codes.clear();
    }

    /// ATL-100.7 (decision-31): the known functions with the same code as `function` of
    /// `library`, on the session's platform, each NID named where a name is known; none where the
    /// identity kind measures none.
    fn same_code(&mut self, library: &str, function: &str) -> Option<atlas_api::SameCode> {
        let platform = self.inputs.platform().to_string();
        let root = crate::launch::under(
            &self.inputs.root,
            crate::launch::of_platform("measured", &platform, ""),
        );
        let start = match crate::same_code::unexported_start(function) {
            Some(at) => at,
            None => {
                let doc = self.measured_on(&platform, library)?;
                let at = doc["functions"][function]["address"].as_str()?;
                u64::from_str_radix(at.trim_start_matches("0x"), 16).ok()?
            }
        };
        let mut code = self.identity.same(&root, library, start)?;
        crate::same_code::opened(&mut code, &mut |l| self.measured_on(&platform, l));
        crate::same_code::named(&mut code, library, &mut |l, n| self.name_of(l, n));
        Some(code)
    }

    /// ATL-100.7 (decision-31 point 7): the export `nid` of `library` on `other` against this
    /// platform's, from both images; none where either is not measured or does not read.
    fn code_there(
        &mut self,
        library: &str,
        nid: &str,
        other: &str,
    ) -> Option<atlas_api::CodeThere> {
        let platform = self.inputs.platform().to_string();
        let here = self.measured_on(&platform, library)?;
        let here = self.image_code(&here).ok()?;
        let there = self.measured_on(other, library)?;
        let there = self.image_code(&there).ok()?;
        let mut code = crate::same_code::code_there(
            &here,
            crate::same_code::export_at(&here.code, nid, library)?,
            &there,
            crate::same_code::export_at(&there.code, nid, library)?,
        )?;
        crate::same_code::named_there(&mut code, library, &mut |l, n| self.name_of(l, n));
        Some(code)
    }

    /// The image `measured` was measured from read for its code, read once; or why it is not in the
    /// store or does not read, until its file changes.
    fn image_code(&mut self, measured: &Value) -> ImageCode {
        let key = crate::code::image_key(measured);
        let (store, home) = (&self.inputs.modules, self.inputs.home.as_deref());
        let stamp = || crate::code::stamp(store, home, measured);
        match self.codes.get(&key) {
            Some((_, Ok(code))) => return Ok(code.clone()),
            Some((was, Err(why))) if *was == stamp() => return Err(why.clone()),
            _ => {}
        }
        let was = stamp();
        let read = module_cache::find(store, home, measured).and_then(|raw| {
            let path = module_cache::Wanted::of(store, home, measured)?.path;
            let name = path
                .file_name()
                .ok_or_else(|| format!("{} names no file", path.display()))?
                .to_string_lossy()
                .into_owned();
            crate::same_code::ReadCode::read(&name, raw).map(std::sync::Arc::new)
        });
        self.codes.insert(key, (was, read.clone()));
        read
    }

    /// A name for `nid`, exported by `library` where one is measured from its image: the
    /// session's names of the library open, else that library's names file, else ps4libdoc's.
    fn name_of(&mut self, library: Option<&str>, nid: &str) -> Option<String> {
        let named = |doc: &Map<String, Value>| {
            doc.get("functions")?
                .as_array()?
                .iter()
                .filter_map(|e| e["function"].as_str())
                .find(|n| atlas_shared::nid(n) == nid)
                .map(str::to_string)
        };
        if let Some(wb) = &self.workbench {
            if library.is_none_or(|l| l == wb.session.library()) {
                if let Some(n) = named(wb.session.names()) {
                    return Some(n);
                }
            }
        }
        if let Some(l) = library {
            let platform = self.inputs.platform().to_string();
            if let Some(n) = self.names_on(&platform, l).and_then(|d| named(&d)) {
                return Some(n);
            }
        }
        self.workbench
            .as_ref()?
            .code
            .as_ref()?
            .known_name(&Value::Null, nid)
    }

    /// `library`'s measurement on `platform`, as the generator reads it, read once (ATL-66.5);
    /// none where that platform's measured/ has no file of it.
    fn measured_on(&mut self, platform: &str, library: &str) -> Option<std::sync::Arc<Value>> {
        let dir = crate::launch::under(
            &self.inputs.root,
            crate::launch::of_platform("measured", platform, ""),
        );
        self.others
            .entry((platform.to_string(), library.to_string()))
            .or_insert_with(|| {
                if !atlas_format::layout::has_library(&dir, library) {
                    return None;
                }
                atlas_generate::generate::measured_for(&dir, library)
                    .ok()
                    .map(std::sync::Arc::new)
            })
            .clone()
    }

    /// `library`'s names on `platform` as its file is on disk, read once (ATL-66.7); none where
    /// there is no file, or it does not read.
    fn names_on(&mut self, platform: &str, library: &str) -> Option<NamesDoc> {
        let path = crate::launch::under(
            &self.inputs.root,
            crate::launch::of_platform("names", platform, &format!("{library}.yaml")),
        );
        self.other_names
            .entry((platform.to_string(), library.to_string()))
            .or_insert_with(|| {
                // Read as the session reads its own names file (crate::on_disk_at).
                let text = crate::on_disk_at(&path).ok().flatten()?;
                atlas_choices::names::read(&text)
                    .ok()
                    .map(std::sync::Arc::new)
            })
            .clone()
    }

    /// The NIDs `library` exports on `platform` and whether they are measured there: its
    /// measured/ file's, else the store's images of `firmware`'s (ATL-66.5); none where neither
    /// says.
    fn nids_on(
        &mut self,
        platform: &str,
        firmware: Option<&str>,
        library: &str,
    ) -> Option<(BTreeSet<String>, bool)> {
        if let Some(doc) = self.measured_on(platform, library) {
            let nids = doc["functions"]
                .as_object()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            return Some((nids, true));
        }
        if !self.other_exports.contains_key(platform) {
            let read = firmware.and_then(|fw| {
                self.place()
                    .context()
                    .and_then(|mut ctx| ctx.exports_on(platform, fw))
                    .ok()
            });
            self.other_exports.insert(platform.to_string(), read);
        }
        let exports = self.other_exports.get(platform)?.as_ref()?;
        Some((exports.get(library).cloned().unwrap_or_default(), false))
    }

    /// `relative` in the project.
    fn path(&self, relative: &str) -> PathBuf {
        crate::launch::under(&self.inputs.root, relative)
    }

    /// The workbench with `lib` current, opened on the first library asked for.
    fn workbench(&mut self, lib: &str) -> Result<&mut Workbench, Refusal> {
        if atlas_api::SystemImage::of(lib).is_some() || atlas_api::CorpusImage::of(lib).is_some() {
            return Err(missing(format!(
                "{lib} is read only: it names a file of the store and no library of the project, so \
                 there is nothing of it but its code"
            )));
        }
        if self.beside.as_ref().is_some_and(|b| !b.is_of(lib)) {
            self.let_beside_go();
        }
        if self.workbench.is_none() {
            if !atlas_format::layout::is_measured(&self.measured_file(lib)) {
                return Err(missing(self.not_measured(lib)));
            }
            let wb = crate::launch::open_library(lib, &self.inputs).map_err(refused)?;
            self.workbench = Some(wb);
        }
        let opened = match self.workbench.as_mut() {
            Some(wb) => library(wb, lib),
            None => Err(refused("no workbench")),
        };
        if let Err(why) = opened {
            // Only a library with a measured native file is said otherwise than it was refused.
            let root = self.measured_file("");
            return Err(match module_cache::native_hint(&root, lib) {
                Some(_) => missing(self.not_measured(lib)),
                None => why,
            });
        }
        self.workbench
            .as_mut()
            .ok_or_else(|| refused("no workbench"))
    }

    /// The workbench for the code of `lib`: [`Self::workbench`] where it is measured, else the
    /// one open, which shows the code of a library nothing measures read-only at the firmware of
    /// the library a call was followed from (ps4-abi ABI-136.22).
    fn code_workbench(&mut self, lib: &str) -> Result<&mut Workbench, Refusal> {
        if atlas_format::layout::is_measured(&self.measured_file(lib)) {
            return self.workbench(lib);
        }
        if self.workbench.is_none() {
            let said = format!(
                "{lib} is not measured, and no measured library is open: its code is read at \
                 the firmware of a library a call into it is followed from"
            );
            return Err(missing(self.unmeasured_said(
                said,
                self.inputs.platform(),
                lib,
            )));
        }
        self.workbench
            .as_mut()
            .ok_or_else(|| refused("no workbench"))
    }
}

fn set_kind(k: SetKind) -> &'static str {
    match k {
        SetKind::Enum => "enum",
        SetKind::Flags => "flags",
    }
}

impl App {
    pub(crate) fn modules_path(&self) -> std::path::PathBuf {
        self.held.borrow().inputs.modules.clone()
    }

    /// The project at `inputs.root`, with `library` open; `store` where the store is, `root` the
    /// project as the launcher names it.
    pub fn open(
        inputs: Inputs,
        store: Option<PathBuf>,
        library: &str,
        root: &str,
    ) -> Result<App, String> {
        App::opened(inputs, store, Some(library), root)
    }

    /// The C of every function that could not be read is read again when it is asked for.
    pub(crate) fn forget_c_failures(&self) {
        let held = self.held.borrow();
        if let Some(code) = held.workbench.as_ref().and_then(|wb| wb.code.as_ref()) {
            code.forget_failures();
        }
    }

    /// `library` shown, or why it cannot be, in [`App::open`]'s words: a side of a review is asked
    /// of one library after another (atl-107.65).
    pub(crate) fn show(&self, library: &str) -> Result<(), String> {
        let mut held = self.held.borrow_mut();
        if !atlas_format::layout::is_measured(&held.measured_file(library)) {
            return Err(held.not_measured(library));
        }
        held.workbench(library).map(|_| ()).map_err(|r| match r {
            Refusal::NotFound { why } | Refusal::Refused { why, .. } => why,
            r => r.to_string(),
        })
    }

    /// [`App::open`], with no library open where `library` is none (ATL-64): a project that
    /// measures nothing yet answers its project, its store and its jobs, and every query of a
    /// library refuses until one is measured.
    pub fn opened(
        inputs: Inputs,
        store: Option<PathBuf>,
        library: Option<&str>,
        root: &str,
    ) -> Result<App, String> {
        let at = std::fs::canonicalize(&inputs.root).unwrap_or_else(|_| inputs.root.clone());
        let opened_in = std::env::current_dir().unwrap_or_default();
        let mut held = Held {
            at,
            opened_in,
            inputs,
            store,
            workbench: None,
            store_libraries: None,
            others: Default::default(),
            other_exports: Default::default(),
            other_names: Default::default(),
            other_facts: Default::default(),
            set_exports: Default::default(),
            identity: Default::default(),
            codes: Default::default(),
            beside: None,
        };
        if let Some(library) = library {
            held.workbench(library).map_err(|r| match r {
                Refusal::NotFound { why } | Refusal::Refused { why, .. } => why,
                r => r.to_string(),
            })?;
        }
        let app = App {
            held: RefCell::new(held),
            history: crate::history::History::new(Revision(1)),
            code_trials: RefCell::default(),
            library: library.map(str::to_string),
            root: root.to_string(),
            firmware: None,
            notes: Vec::new(),
            digest_note: None,
            jobs: jobs::Jobs::default(),
            preview: RefCell::default(),
            reads: RefCell::default(),
            reason_reads: reading_open::Reads::default(),
            review: None,
            pulls_read: Default::default(),
            takes_tried: Default::default(),
            listing: Default::default(),
            pull_requests: crate::commands::review::Service::new(
                crate::model_batch::GhPullRequests,
            ),
            found: RefCell::default(),
            announced: RefCell::default(),
            counted_sets: RefCell::default(),
        };
        // The transposition of what names/ carries started at once (ATL-53).
        app.with_preview(|_, _| ()).ok();
        Ok(app)
    }

    /// The same application, `note` of its notes the one Regenerate sets right (ATL-12).
    pub fn regenerable(mut self, note: Option<usize>) -> App {
        self.digest_note = note;
        self
    }

    /// Each library whose progress (its marks, ATL-78) was computed again, in order (ATL-31):
    /// what a test counts.
    pub fn progress_computed(&self) -> Vec<String> {
        let held = self.held.borrow();
        held.workbench
            .as_ref()
            .map_or_else(Vec::new, |wb| wb.marks_of.borrow().clone())
    }

    /// Until the progress being computed is computed (ATL-31): what a test or a recording waits
    /// for before it asks [`Atlas::progress`] again. Every library's marks are built (ATL-78).
    pub fn settle_progress(&self) {
        self.preview.borrow_mut().settle();
        if self.library.is_some() {
            if let Ok(Ok(libraries)) = self.with_preview(|p, g| p.libraries(g)) {
                self.library_rows(&libraries, true);
            }
        }
    }

    /// ATL-78: each of `libraries` counted by the session's marks, as its queue counts it (the one
    /// source), or why it cannot be; and those whose marks are not built for the revision they are
    /// at, each shown meanwhile as last built, if ever. An ask builds none it has not said is
    /// computing, so it answers at once after an edit, and of those it has, one (`all`: every
    /// one), so the worker a front end asks on is held for one library at a time.
    pub(crate) fn library_rows(&self, libraries: &[String], all: bool) -> (Rows, Vec<String>) {
        let mut held = self.held.borrow_mut();
        let mut announced = self.announced.borrow_mut();
        let (mut rows, mut computing) = (Vec::new(), Vec::new());
        let mut build = true;
        for library in libraries {
            let kept = held
                .workbench
                .as_ref()
                .and_then(|wb| wb.kept_marks(library));
            if let Some((m, true)) = kept {
                announced.remove(library);
                rows.push((library.clone(), Ok(m)));
                continue;
            }
            if all || (build && announced.contains(library)) {
                build = false;
                announced.remove(library);
                let built = held
                    .workbench(library)
                    .map(|wb| wb.marks())
                    .map_err(|r| r.to_string());
                rows.push((library.clone(), built));
                continue;
            }
            announced.insert(library.clone());
            computing.push(library.clone());
            if let Some((m, _)) = kept {
                rows.push((library.clone(), Ok(m)));
            }
        }
        (rows, computing)
    }

    /// The same application, its names for `firmware` where one is given: the firmware its project
    /// was made for (docs/ui/redesign.md 11.7), shown where no library is measured yet (ATL-64).
    pub fn made_for(mut self, firmware: Option<String>) -> App {
        if firmware.is_some() {
            self.firmware = firmware;
        }
        self
    }

    /// The same application, with what opening its project noticed shown with the project (ATL-13).
    pub fn noted(mut self, notes: Vec<String>) -> App {
        self.notes = notes;
        self
    }

    /// The library opened first, or why there is none: the project measures none yet (ATL-64).
    fn first_library(&self) -> Result<&str, Refusal> {
        self.library
            .as_deref()
            .ok_or_else(|| missing("the project measures no library yet: measure one in Project"))
    }

    fn at(&self, at: Revision) -> Result<(), Refusal> {
        let now = self.history.revision();
        if at == now {
            Ok(())
        } else {
            Err(Refusal::Stale { now })
        }
    }

    /// `f` over the workbench with `lib` current.
    fn on<T>(
        &self,
        lib: &str,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let mut held = self.held.borrow_mut();
        held.workbench(lib).and_then(f)
    }

    /// `f` over the workbench for the code of `lib`, which may be a library nothing measures.
    fn on_code<T>(
        &self,
        lib: &str,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let mut held = self.held.borrow_mut();
        held.code_workbench(lib).and_then(f)
    }

    /// Scope an editing operation to the selected image, using the read resolver's exact view.
    fn on_image<T>(
        &self,
        lib: &str,
        image: Option<&str>,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on(lib, |wb| {
            // Even the base image belongs to the selected firmware, not the declared one.
            // Resolve before entering the editor, whose legacy helpers read measured().
            if image.is_some() || wb.session.selection().firmware != wb.session.declared() {
                let id = run::function_id(lib, "", image);
                let measured = wb.function_measured(&id).map_err(missing)?.as_ref().clone();
                let annotations = wb
                    .session
                    .open_edit_annotations(&measured)
                    .map_err(unread)?;
                wb.editing_image(measured, annotations, f)
            } else {
                f(wb)
            }
        })
    }

    fn on_edit_function<T>(
        &self,
        id: &FunctionId,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        if id.image.is_some() {
            self.on_edit_shown(id, |wb, _| {
                // Public forms require this image's measurement, even when its binary exports
                // a shared NID. Annotation editors need only the already resolved function.
                if wb.session.shown_measured().map_err(unread)?["functions"]
                    .get(&id.function)
                    .is_none()
                {
                    return Err(missing(format!(
                        "{} measures no function {} in its image",
                        id.library, id.function
                    )));
                }
                f(wb)
            })
        } else {
            self.on_image(&id.library, None, |wb| {
                function_of(wb, &id.library, &id.function)?;
                f(wb)
            })
        }
    }

    fn on_edit_shown<T>(
        &self,
        id: &FunctionId,
        f: impl FnOnce(&mut Workbench, &Shown) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on_code(&id.library, |wb| {
            if id.image.is_none() {
                // Legacy menus also inspect store-only, read-only functions.
                let shown = show(wb, &id.library, &id.function)?;
                return f(wb, &shown);
            }
            // Resolve once against the full measurement, before projecting it for editors.
            let shown = wb.shown_function(id).map_err(missing)?;
            let measured = shown.measured(&wb.session).map_err(unread)?.clone();
            let annotations = wb
                .session
                .open_edit_annotations(&measured)
                .map_err(unread)?;
            wb.editing_image(measured, annotations, |wb| f(wb, &shown))
        })
    }

    /// `f` over function `nid` of `lib`.
    fn on_function<T>(
        &self,
        lib: &str,
        nid: &str,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on(lib, |wb| {
            function_of(wb, lib, nid)?;
            f(wb)
        })
    }

    /// `f` over layout `key` of `lib`.
    fn on_layout<T>(
        &self,
        lib: &str,
        key: &str,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let owner = self.layout_identity(key)?;
        self.on_layout_image(lib, key, owner.image.as_deref(), f)
    }

    /// Layout keys carry no image. Write requests supply it beside the key.
    fn on_layout_image<T>(
        &self,
        lib: &str,
        key: &str,
        image: Option<&str>,
        f: impl FnOnce(&mut Workbench) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on_image(lib, image, |wb| {
            layout_of(wb, lib, key)?;
            f(wb)
        })
    }

    /// The read-only resolver retains the full identity through image resolution.
    fn on_shown_function<T>(
        &self,
        id: &FunctionId,
        f: impl FnOnce(&mut Workbench, &Shown) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on_code(&id.library, |wb| {
            let shown = wb.shown_function(id).map_err(missing)?;
            f(wb, &shown)
        })
    }

    /// The function holding `address` in the image `image` of `library`, as that image names it.
    pub(crate) fn function_in_image(
        &self,
        library: &str,
        image: &str,
        address: u64,
    ) -> Result<FunctionId, Refusal> {
        self.on_code(library, |wb| {
            let id = FunctionId::in_image(library, "", image);
            let measured = wb.function_measured(&id).map_err(missing)?;
            let (_, _, jump) = wb
                .code
                .as_ref()
                .ok_or_else(|| missing(Workbench::NO_CODE))?
                .function_around_of(&wb.session, &measured, address)
                .map_err(refused)?
                .ok_or_else(|| {
                    missing(format!("{address:#x} lies in no function of image {image}"))
                })?;
            let start = match jump {
                atlas_decomp::listing::Jump::Export { address, .. }
                | atlas_decomp::listing::Jump::Function { address, .. } => address,
                _ => {
                    return Err(missing(format!(
                        "{address:#x} is no function of image {image}"
                    )))
                }
            };
            let resolved = wb
                .code
                .as_ref()
                .ok_or_else(|| missing(Workbench::NO_CODE))?
                .identity(
                    &wb.session,
                    wb.session.shown_measured().map_err(missing)?,
                    &measured,
                    true,
                    crate::code::IdentityTarget::Address(start),
                )
                .map_err(missing)?;
            Ok(resolved.id)
        })
    }

    /// Where a library's NIDs are exported among the platforms the project holds (ATL-66.5): the
    /// session's platform exports every row; each other's, what [`Held::nids_on`] reads. Read only
    /// where `needed`.
    pub(crate) fn platforms_of(&self, library: &str, needed: bool) -> OnWhere {
        let mut held = self.held.borrow_mut();
        let current = held.inputs.platform().to_string();
        let mut on = OnWhere {
            current: current.clone(),
            held: vec![current.clone()],
            nids: BTreeMap::new(),
        };
        if !needed {
            return on;
        }
        let root = held.inputs.root.clone();
        for (platform, firmware) in crate::commands::project::held_platforms(&root) {
            if platform == current {
                continue;
            }
            let nids = held
                .nids_on(&platform, firmware.as_deref(), library)
                .map(|(n, _)| n)
                .unwrap_or_default();
            on.held.push(platform.clone());
            on.nids.insert(platform, nids);
        }
        on
    }

    pub(crate) fn root_path(&self) -> PathBuf {
        self.held.borrow().inputs.root.clone()
    }

    /// The exact image being described, rather than the newest image used by names/.
    pub fn submitted_function(
        &self,
        function: &FunctionId,
    ) -> Result<atlas_api::ReviewFunctionId, Refusal> {
        let identity = |wb: &mut Workbench| {
            let selection = wb.session.selection();
            let firmware = if function.image.is_some() {
                wb.session.shown_measured().map_err(unread)?["image"]["firmware"]
                    .as_str()
                    .unwrap_or(&selection.firmware)
                    .to_string()
            } else {
                selection.firmware.clone()
            };
            Ok(atlas_api::ReviewFunctionId {
                platform: selection.platform.clone(),
                firmware,
                function: function.clone(),
            })
        };
        if function.image.is_some() {
            self.on_edit_shown(function, |wb, _| identity(wb))
        } else {
            self.on(&function.library, identity)
        }
    }

    /// Every function of `lib`, by its NID, and its name where names/ gives one: the list's rows,
    /// read without its marks (ATL-38), which an edit makes again.
    fn rows(&self, lib: &str) -> Vec<(FunctionId, String)> {
        self.on(lib, |wb| {
            let measured = wb.session.shown_measured().map_err(unread)?;
            Ok(wb
                .session
                .functions()
                .into_iter()
                .filter_map(|r| {
                    let id = crate::code::recorded_function(measured, &r.nid)?;
                    Some((id, r.name.unwrap_or(r.nid)))
                })
                .collect())
        })
        .unwrap_or_default()
    }

    /// The pick the source form offers first for a line of annotations/: the reading of the image
    /// shown at the line's address.
    fn reading_pick(&self, f: &FunctionId, target: &Target) -> Result<Source, String> {
        let form = self
            .on_edit_shown(f, |wb, shown| {
                wb.annotation_source_form(shown, *target).map_err(refused)
            })
            .map_err(|r| r.to_string())?;
        let kind = form
            .kinds
            .iter()
            .find(|k| k.kind == "reading")
            .ok_or("the form offers no reading")?;
        let set = kind
            .level
            .choices
            .get(kind.level.picked)
            .map(|c| &c.set)
            .ok_or("the reading picked names no image and address")?;
        match (set["image"].as_str(), set["at"].as_str()) {
            (Some(image), Some(at)) => Ok(Source::Reading {
                corpus: None,
                image: image.into(),
                at: at.into(),
            }),
            _ => Err("the reading picked names no image and address".into()),
        }
    }

    /// Why the code of `f` is read-only, for a function of a library nothing measures.
    fn banner(&self, f: &FunctionId) -> Option<String> {
        self.on_code(&f.library, |wb| {
            if wb.is_measured(&f.library) {
                return Ok(None);
            }
            Ok(match show(wb, &f.library, &f.function)? {
                Shown::Unmeasured(u) => Some(u.banner),
                _ => None,
            })
        })
        .ok()
        .flatten()
        .map(|said| {
            let held = self.held.borrow();
            held.unmeasured_said(said, held.inputs.platform(), &f.library)
        })
    }

    /// The C of `f`, with the banner of a library nothing measures and the image it is read from.
    fn c_of(&self, f: &FunctionId) -> Result<FunctionC, Refusal> {
        let mut c = self.on_shown_function(f, |wb, shown| {
            let p = wb.decompile(shown).map_err(refused)?;
            let mut c = code::function_c_with(f, &p, |jump| wb.jump_destination(shown, jump))
                .map_err(unread)?;
            c.image = wb.image_read(shown);
            Ok(c)
        })?;
        c.banner = self.banner(f);
        Ok(c)
    }

    /// ATL-84: the C of the caller `f` an earlier run kept, as [`Self::c_of`] shows it; nothing
    /// decompiled.
    pub(crate) fn kept_c_of(&self, f: &FunctionId) -> Result<FunctionC, Refusal> {
        let none = || missing(format!("no C of {} is kept", f.function));
        let mut c = self.on_shown_function(f, |wb, shown| {
            let p = wb.kept_c(&f.library, &f.function).ok_or_else(none)?;
            code::function_c_with(f, &p, |jump| wb.jump_destination(shown, jump)).map_err(unread)
        })?;
        c.banner = Some(crate::workbench::unmeasured_banner(&f.library));
        Ok(c)
    }

    /// ATL-84: whether the kept C of the caller `f` is what decomp is told for now.
    pub(crate) fn kept_current_of(&self, f: &FunctionId) -> Result<bool, Refusal> {
        self.on_shown_function(f, |wb, shown| {
            wb.kept_current(shown)
                .ok_or_else(|| missing(format!("no C of {} is kept", f.function)))
        })
    }

    /// ATL-84: what reading the callers' C kept found wrong, where the workbench is open.
    pub(crate) fn kept_said(&self) -> Option<String> {
        let held = self.held.borrow();
        held.workbench
            .as_ref()
            .and_then(|wb| wb.code.as_ref())
            .and_then(|c| c.kept_said())
    }

    /// Token `token` of line `line` of the code: what its menu answers.
    fn menu_value(
        &self,
        view: CodeView,
        t: &TokenAt,
    ) -> Result<crate::workbench::TokenMenu, Refusal> {
        self.on_edit_shown(&t.function, |wb, shown| {
            wb.token_menu(shown, view, t.line, t.token).map_err(refused)
        })
    }

    /// The first token of the C that is `local`, and what its menu answers.
    fn local_menu(
        &self,
        local: &LocalId,
    ) -> Result<(FunctionC, (usize, usize), crate::workbench::TokenMenu), Refusal> {
        let c = self.c_of(&local.function)?;
        let (i, j, _) = code::token_of(&c, local).ok_or_else(|| {
            missing(format!(
                "no token of the C of {} is the local {}",
                local.function.function,
                local.storage.words()
            ))
        })?;
        let m = self.menu_value(
            CodeView::C,
            &TokenAt {
                function: local.function.clone(),
                line: i,
                token: j,
            },
        )?;
        Ok((c, (i, j), m))
    }

    /// Everything one function's views are drawn from, read once.
    fn reads(&self, f: &FunctionId) -> std::sync::Arc<function::Reads> {
        let now = self.history.revision();
        if let Some((r, g, reads)) = &*self.reads.borrow() {
            if *r == now && g == f {
                return reads.clone();
            }
        }
        let reads = std::sync::Arc::new(self.read_function(f));
        *self.reads.borrow_mut() = Some((now, f.clone(), reads.clone()));
        reads
    }

    fn read_function(&self, f: &FunctionId) -> function::Reads {
        let (lib, nid) = (f.library.as_str(), f.function.as_str());
        // ATL-56.1: the header's block for this function alone, from what the header is
        // generated from now.
        let block = self
            .with_preview(|p, g| p.header_block(g, lib, nid))
            .unwrap_or_else(|r| Err(r.to_string()));
        function::Reads {
            steps: self.on_edit_function(f, |wb| {
                let progress = wb.function_progress(nid);
                let findings = wb.findings(nid);
                Ok(crate::steps::of(
                    &wb.session,
                    nid,
                    progress.as_ref(),
                    &findings,
                ))
            }),
            parameters: self.on_edit_function(f, |wb| Ok(wb.parameters(nid))),
            declaration: self.on_edit_function(f, |wb| {
                Ok(function::Said {
                    header: wb.header_block_of(nid, block),
                    carried: wb.session.carried(nid).ok(),
                    status: wb.status(nid),
                    libc: wb.session.libc_declaration(nid),
                })
            }),
            findings: self.on_edit_function(f, |wb| Ok(wb.findings(nid))),
            callers: self.on_edit_function(f, |wb| wb.sites(nid).map_err(refused)),
            result_use: self.on_edit_function(f, |wb| Ok(crate::result_use::of(&wb.session, nid))),
            result_values: self
                .on_edit_function(f, |wb| Ok(crate::result_values::of(&wb.session, nid))),
            progress: self.on_edit_function(f, |wb| {
                Ok(wb
                    .function_progress(nid)
                    .as_ref()
                    .map(atlas_generate::reader::entry_view))
            }),
            see_also: self.on_edit_function(f, |wb| Ok(wb.see_also_why(nid))),
            freebsd: self.on_edit_function(f, |wb| Ok(wb.freebsd_pages(nid, MAN_WIDTH))),
            arity: self.on_edit_function(f, |wb| {
                wb.session
                    .arity_choice(nid)
                    .ok_or_else(|| refused("nothing measured this function: no arity to choose"))
            }),
            carry: self.on_edit_function(f, |wb| Ok(wb.carry(nid, MAN_WIDTH))),
            flows: self
                .on_edit_function(f, |wb| {
                    let n = wb.parameters(nid).1.len();
                    Ok((0..n)
                        .map(|i| {
                            wb.session
                                .flow_proposals(nid, i)
                                .into_iter()
                                .next()
                                .map(|(name, _)| name)
                        })
                        .collect())
                })
                .unwrap_or_default(),
            prototypes: self
                .on_edit_function(f, |wb| Ok(wb.session.freebsd_proposals(nid)))
                .unwrap_or_default(),
            trees: self
                .on_edit_function(f, |wb| Ok(wb.session.freebsd_trees().to_vec()))
                .unwrap_or_default(),
            library: lib.to_string(),
            libraries: self
                .on_edit_function(f, |wb| Ok(wb.session.images_opened()))
                .unwrap_or_default(),
            return_bits: self
                .on_edit_function(f, |wb| {
                    use atlas_choices::names::{self, MeasuredReturn, ReadReturn};
                    let record = &wb.session.measured()["functions"][nid];
                    let sizes = names::structure_sizes(wb.session.names(), wb.session.measured());
                    let read = wb
                        .session
                        .function_entry(nid)
                        .map(|i| &wb.session.names()["functions"][i])
                        .and_then(|e| names::return_by_reading(e, record, &sizes));
                    if let Some(ReadReturn::Wider { bits, .. }) = read.map(|r| r.claim) {
                        return Ok(Some((bits, None)));
                    }
                    Ok(match atlas_choices::measured::measured_return(record) {
                        Some((MeasuredReturn::Bits(b), rests)) => Some((b, Some(rests))),
                        _ => None,
                    })
                })
                .unwrap_or_default(),
            set_types: self
                .on_edit_function(f, |wb| {
                    Ok(crate::constants::set_types(&wb.session)
                        .into_iter()
                        .map(|(name, kind, base)| atlas_api::SetType {
                            name,
                            kind: if kind == "flags" {
                                atlas_api::SetKind::Flags
                            } else {
                                atlas_api::SetKind::Enum
                            },
                            base,
                        })
                        .collect())
                })
                .unwrap_or_default(),
            error_names: {
                // decision-25 #6: every other platform the project holds, at its firmware.
                let others: Vec<(String, String)> =
                    crate::commands::project::held_platforms(&self.root_path())
                        .into_iter()
                        .filter_map(|(p, fw)| Some((p, fw?)))
                        .collect();
                self.on_edit_function(f, |wb| {
                    Ok(crate::error_names::proposals(&wb.session, f, &others))
                })
                .unwrap_or_default()
            },
        }
    }

    /// The line of annotations/ a form or a check of `of` asks about, and the function it is
    /// asked on, for the subjects that are one.
    fn annotation_of(&self, of: &FormFor) -> Result<Option<(FunctionId, Target)>, Refusal> {
        if let FormFor::Local { local, part } = of {
            // A local by its storage in the function at its address: one a token names, or one
            // value of a merged variable, which no token names alone.
            let c = self.c_of(&local.function)?;
            let storage = code::storage_of(&local.storage).map_err(refused)?;
            return Ok(Some((
                local.function.clone(),
                Target::LocalSource {
                    function: c.address,
                    storage,
                    part: function::part(*part),
                },
            )));
        }
        let on = match of {
            FormFor::Label { function, .. }
            | FormFor::Global { function, .. }
            | FormFor::GlobalField { function, .. } => function.clone(),
            _ => return Ok(None),
        };
        Ok(function::annotation_target(of).map(|t| (on, t)))
    }

    /// Scope a public source form or check to its measured subject. A layout key names a
    /// choice, whose measurement can belong to another image than its function record.
    fn on_form_part<T>(
        &self,
        of: &FormFor,
        f: impl FnOnce(&mut Workbench, &str, &str) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        match of {
            FormFor::Part { function, part } => {
                self.on_edit_function(function, |wb| f(wb, &function.function, part))
            }
            FormFor::Structure { layout } | FormFor::Field { layout, .. } => {
                let (library, nid) = layout_subject(layout)?;
                let part = match of {
                    FormFor::Field {
                        part: Part::Type, ..
                    } => "type",
                    _ => "structure",
                };
                self.on_layout(library, layout, |wb| f(wb, nid, part))
            }
            other => Err(missing(format!("no source form of {}", other.words()))),
        }
    }

    /// The part of a constant set a form or a check of `of` asks about, where it is one.
    fn constant_part(of: &FormFor) -> Option<(&str, &str, &'static str)> {
        match of {
            FormFor::ConstantValue { library, set } => Some((library, set, "value")),
            FormFor::Binding { library, set } => Some((library, set, "binding")),
            FormFor::OwnValue { function } => Some((&function.library, "", "value")),
            _ => None,
        }
    }

    fn form(&self, of: &FormFor) -> Result<crate::source_form::Form, Refusal> {
        self.form_with(of, true)
    }

    /// [`Self::form`], a function's call sites read only with `sites` (ATL-56.2).
    fn form_with(&self, of: &FormFor, sites: bool) -> Result<crate::source_form::Form, Refusal> {
        if let Some((f, t)) = self.annotation_of(of)? {
            return self.on_edit_shown(&f, |wb, shown| {
                wb.annotation_source_form(shown, t).map_err(refused)
            });
        }
        if let FormFor::OwnValue { function } = of {
            return self.on_edit_function(function, |wb| {
                let callers = if sites {
                    wb.sites(&function.function)
                        .map(|s| s.rows.iter().map(crate::xrefs::Row::offer).collect())
                } else {
                    Err(String::new())
                };
                wb.session
                    .own_value_source_form(&function.function, callers)
                    .map_err(refused)
            });
        }
        if let Some((library, set, part)) = Self::constant_part(of) {
            return self.on(library, |wb| {
                wb.session.constant_source_form(set, part).map_err(refused)
            });
        }
        self.on_form_part(of, |wb, nid, part| {
            wb.source_form_with(nid, part, None, sites).map_err(refused)
        })
    }

    /// The source line a step list offers first: its subject's form's first pick. ATL-56.2: the
    /// form is read without its call sites first, which take seconds to read on libkernel, and
    /// again with them only where [`offered`] would reach for them ([`needs_sites`]).
    fn offered_for(&self, of: FormFor) -> Vec<SourceLine> {
        let line = |sites: bool| match self.form_with(&of, sites) {
            Ok(f) => {
                let form = function::form_of(&of, &f);
                (needs_sites(&form), offered(&form))
            }
            Err(_) => (false, Vec::new()),
        };
        match line(false) {
            (true, _) => line(true).1,
            (false, offered) => offered,
        }
    }

    /// Standalone layout requests have no image selector. Their measurement supplies it;
    /// submissions supply their own complete identity instead of calling this fallback.
    fn layout_identity(&self, key: &str) -> Result<FunctionId, Refusal> {
        let (library, nid) = layout_subject(key)?;
        self.on(library, |wb| {
            let measured = wb.session.shown_measured().map_err(missing)?;
            let owner = crate::code::measurement_owner(
                &measured["structures"][key],
                crate::code::measurement_image(measured),
            );
            let image =
                (owner != crate::code::record_image(measured, &Value::Null)).then_some(owner);
            Ok(run::function_id(library, nid, image))
        })
    }

    fn layout_proposals_image(
        &self,
        key: &str,
        field: Option<usize>,
        image: Option<&str>,
    ) -> Result<Proposals, Refusal> {
        let (lib, _) = layout_subject(key)?;
        let (names, types) = self.on_layout_image(lib, key, image, |wb| {
            let m = wb
                .layout_model(key)
                .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
            let what = field.map_or(
                crate::layouts::Named::Structure,
                crate::layouts::Named::Field,
            );
            let names = crate::layouts::name_proposals(&wb.session, &m, what);
            let types = match field {
                Some(i) => crate::layouts::all_type_suggestions(&wb.session, &m, i),
                None => Vec::new(),
            };
            Ok((names, types))
        })?;
        layouts::proposals(&names, &types).map_err(unread)
    }

    fn layout_findings(&self, key: &str) -> Result<(Layout, Vec<String>), Refusal> {
        let owner = self.layout_identity(key)?;
        self.layout_findings_image(key, owner.image.as_deref())
    }

    fn layout_findings_image(
        &self,
        key: &str,
        image: Option<&str>,
    ) -> Result<(Layout, Vec<String>), Refusal> {
        let (lib, _) = layout_subject(key)?;
        self.on_layout_image(lib, key, image, |wb| {
            // Its name from the list the workbench keeps: `Atlas::layouts` would word what is left
            // of every row again (ATL-59: P1).
            let name = wb
                .layouts()
                .rows
                .iter()
                .find(|r| r.key == key)
                .and_then(|r| r.name.clone());
            let m = wb
                .layout_model(key)
                .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
            let grid = wb.layout_grid(key);
            let fields = crate::layouts::field_rows(&wb.session, &wb.marks().faults, &m);
            let findings = wb.layout_findings(key);
            let block = wb.structure_block(key);
            let candidates = match argument_of(key) {
                Some((nid, position)) => wb.session.structure_candidates(&nid, position),
                None => Vec::new(),
            };
            let (mut layout, findings) = layouts::layout(
                key,
                name,
                (block, m.opaque),
                &grid,
                &fields,
                &findings,
                &candidates,
            );
            let entry = wb.session.structure_entry_of(key);
            let judged = |flag: &str| entry.as_ref().is_some_and(|e| e.flag(flag));
            layout.ready = judged("ready");
            layout.unsure = judged("unsure");
            layout.freebsd = layouts::freebsd(&wb.proposal(&m.keys[0]));
            // ATL-55.9: its accesses, where its fields' values go, whose argument it is.
            let measured = wb.session.measured();
            layout.accesses = layouts::accesses(&m);
            layout.uses = layouts::uses(&wb.session, &m);
            layout.image = measured["image"]["name"].as_str().unwrap_or("").to_string();
            // decision-18: or what it returns, `argument` None.
            let of = argument_of(key)
                .map(|(nid, position)| (nid, Some(position)))
                .or_else(|| {
                    atlas_format::handed_out::is_ret_key(key)
                        .then(|| (key.split(':').nth(1).unwrap_or("").to_string(), None))
                });
            layout.of = of.map(|(nid, argument)| atlas_api::LayoutOf {
                name: crate::layouts::function_name(&wb.session, &nid),
                function: run::function_id(lib, &nid, image),
                argument,
            });
            Ok((layout, findings))
        })
    }
    fn name_of(&self, f: &FunctionId) -> String {
        self.rows(&f.library)
            .into_iter()
            .find(|(g, _)| g == f)
            .map_or_else(|| f.function.clone(), |(_, n)| n)
    }

    fn nid_of(&self, library: &str, name: &str) -> Option<FunctionId> {
        self.rows(library)
            .into_iter()
            .find(|(_, n)| n == name)
            .map(|(f, _)| f)
    }

    /// The pinned mandoc, and its version as its path names it.
    /// `f` over the live preview, given the session's names as they are now (ATL-17). Nothing
    /// is written.
    pub(crate) fn with_preview<T>(
        &self,
        f: impl FnOnce(&mut crate::preview::Preview, &crate::preview::Given) -> T,
    ) -> Result<T, Refusal> {
        let mut held = self.held.borrow_mut();
        // ATL-66.5: the platform the session is on's measured/ and names/; the one NID list and
        // FreeBSD's descriptions are both platforms'.
        let platform = held.inputs.platform().to_string();
        let on = |dir: &str| {
            crate::launch::under(
                &held.inputs.root,
                crate::launch::of_platform(dir, &platform, ""),
            )
        };
        let paths = atlas_generate::reader::Paths {
            measured: on("measured"),
            names: on("names"),
            external: held.path("external/ps4libdoc"),
            freebsd_man: held.path(atlas_external::freebsd_doc::DIR),
            include: held.path("include"),
        };
        if held.workbench.is_none() {
            held.workbench(self.first_library()?)?;
        }
        let wb = held
            .workbench
            .as_ref()
            .ok_or_else(|| refused("no workbench"))?;
        let edited = wb.session.edited_names();
        let revisions = wb.session.open_revisions();
        let tools = wb.session.tools();
        let pinned = tools.pinned().map_err(refused)?;
        let given = crate::preview::Given {
            paths: &paths,
            pinned,
            tools,
            edited: &edited,
            revisions: &revisions,
        };
        let mut preview = self.preview.borrow_mut();
        // The first query, or the first since measured/ changed, starts the transposition of
        // what names/ carries on a thread of its own (ATL-53): a save after edits that do not
        // move what it reads finds it made.
        // external/freebsd-man is PS4's names' alone (ATL-66.6: one transposition, PS4's).
        if platform == atlas_format::conventions::DEFAULT_PLATFORM {
            preview
                .transpositions
                .prepare((&paths.names, &edited), &paths, tools);
        }
        Ok(f(&mut preview, &given))
    }

    /// Every contradiction the check finds in `library`'s names (ATL-51): what a save of it is
    /// refused over ([`crate::Session::check_faults`]), the library made current to read it.
    pub(crate) fn library_faults(
        &self,
        library: &str,
    ) -> Result<Vec<atlas_choices::names::Fault>, String> {
        let mut held = self.held.borrow_mut();
        let wb = held.workbench(library).map_err(|r| r.to_string())?;
        let mut faults = wb.session.check_faults()?;
        if let Some(code) = &wb.code {
            faults.extend(crate::code::global_size::object_faults(code, &wb.session));
        }
        Ok(faults)
    }

    /// What of `library`'s names a person read and this tool did not verify, and its sets with
    /// numbers that are not shown, the library made current to read it.
    pub(crate) fn library_not_verified(&self, library: &str) -> Vec<String> {
        let mut held = self.held.borrow_mut();
        let said = held.workbench(library).map(|wb| {
            let path = PathBuf::from(wb.session.names_file());
            let mut said = wb.session.not_verified(&path);
            said.extend(wb.session.numbers_not_shown(&path));
            said
        });
        said.unwrap_or_default()
    }

    /// The contradictions of a saved annotations file, its arrays held to the indexed accesses of
    /// the review side's image (atl-107.48). Where that image is not read, what only they could
    /// support is left out, as a source of the image is.
    pub(crate) fn annotation_faults(
        &self,
        doc: &Map<String, Value>,
        measured: &Value,
    ) -> Vec<atlas_choices::names::Fault> {
        let store = self.held.borrow().inputs.modules.clone();
        crate::global_index::report_from(doc, measured, Some(&store)).faults
    }

    /// Evidence in a saved file, held to the review side's store and symbol context, and the
    /// types of its globals to the sizes its image says (ATL-107.67).
    pub(crate) fn reading_faults(
        &self,
        doc: &Map<String, Value>,
        measured: &Value,
    ) -> Vec<atlas_choices::names::Fault> {
        let mut faults = {
            let held = self.held.borrow();
            crate::reading::faults_at(doc, &[measured], Some(&held.inputs.modules), Some(&held.at))
                .0
        };
        let library = measured["library"].as_str().unwrap_or_default();
        faults.extend(
            self.on(library, |wb| {
                Ok(wb
                    .code
                    .as_ref()
                    .map(|code| crate::code::global_size::faults(code, &wb.session, measured, doc)))
            })
            .ok()
            .flatten()
            .unwrap_or_default(),
        );
        faults
    }

    /// The review job asked of this project (ATL-51): its pull request, the project's place and
    /// inputs, and the review cache they name.
    pub(crate) fn review_ask(
        &self,
        of: crate::commands::review::Of,
    ) -> Result<crate::commands::review::Ask, Refusal> {
        let held = self.held.borrow();
        let cache = held.inputs.review_cache.clone().ok_or_else(|| {
            refused("no review cache: this project was opened with no home to keep reviews under")
        })?;
        Ok(crate::commands::review::Ask {
            of,
            place: held.place(),
            inputs: held.inputs.clone(),
            cache,
            service: self.pull_requests.clone(),
            kept: self.pulls_read.clone(),
            reviewing: self.listing.reviewing.clone(),
        })
    }

    /// The review open stopped where `pulls`, as the host names them now, have another head of its
    /// pull request: its checks are of no use then.
    pub(crate) fn stop_moved(&self, pulls: &[atlas_api::PullRequestReview]) {
        let Some(live) = self.review.as_ref().map(|r| r.live()) else {
            return;
        };
        let moved = |r: &atlas_api::Review| {
            pulls
                .iter()
                .any(|p| p.pull_request.pr == r.pr && p.pull_request.head != r.head)
        };
        let newer = |r: &atlas_api::Review| {
            let named = pulls.iter().find(|p| p.pull_request.pr == r.pr);
            named.map(|p| (p.pull_request.head.clone(), r.head.clone()))
        };
        if live.with(moved) {
            // Just after a push the host may still name the head before it.
            let ask = self.review_ask(crate::commands::review::Of::Pull(String::new()));
            if let (Some((named, reviewed)), Ok(ask)) = (live.with(newer), ask) {
                let root = &ask.place.root;
                if crate::review::git::behind(&ask.cache, root, &named, &reviewed) {
                    return;
                }
            }
            live.stop(crate::review::live::MOVED);
        }
    }

    /// Replace the PR service boundary, for a synthetic project or another hosting adapter.
    pub fn with_pull_requests(
        mut self,
        service: impl crate::model_batch::PullRequests + Send + 'static,
    ) -> Self {
        self.pull_requests = crate::commands::review::Service::new(service);
        self.listing = Default::default();
        self
    }

    /// The pull request under review, or why there is none (ATL-51).
    pub(crate) fn reviewing(&self) -> Result<&crate::commands::review::Held, Refusal> {
        self.review.as_deref().ok_or_else(|| {
            missing("no pull request is under review: Review a pull request… starts one")
        })
    }

    /// Host paths of the edited choice documents, captured before a model save.
    pub(crate) fn unsaved_paths(&self) -> Vec<PathBuf> {
        self.held
            .borrow()
            .workbench
            .as_ref()
            .map(|wb| {
                wb.session
                    .unsaved()
                    .files
                    .into_iter()
                    .map(|f| f.path)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// ATL-107.5: the same Commit gate as a person's, with an explicit author for this job only.
    pub(crate) fn start_commit_as(
        &mut self,
        job: &atlas_api::Job,
        author: Option<(&str, &str)>,
    ) -> Result<atlas_api::Started, Refusal> {
        self.start_commit_files_as(job, author, None)
            .map(|(started, _)| started)
    }

    /// Validate the complete saved tree through the ordinary commit gate, then restrict a
    /// model commit to its edited documents. Generated context remains available to review;
    /// excluded journalled writes are restored before the commit job can stage anything.
    pub(crate) fn start_commit_files_as(
        &mut self,
        job: &atlas_api::Job,
        author: Option<(&str, &str)>,
        files: Option<&BTreeSet<PathBuf>>,
    ) -> Result<(atlas_api::Started, Vec<PathBuf>), Refusal> {
        let atlas_api::Job::Commit {
            per_library,
            edited,
        } = job
        else {
            return Err(refused("expected Commit"));
        };
        let root = self.held.borrow().place().root;
        let mut env = self.held.borrow().inputs.git_env.clone();
        if let Some((name, email)) = author {
            env.extend([
                ("GIT_AUTHOR_NAME".into(), name.into()),
                ("GIT_AUTHOR_EMAIL".into(), email.into()),
            ]);
        }
        let now = crate::commands::review::git::working_changes(&root).map_err(refused)?;
        let (on, mut commits) = self
            .reviewing()?
            .commits(&now, *per_library, edited)
            .map_err(|(field, why)| Refusal::Refused {
                field: field.map(str::to_string),
                why,
            })?;
        let excluded = if let Some(files) = files {
            for (_, paths) in &mut commits {
                paths.retain(|p| files.contains(Path::new(p)));
            }
            if commits.iter().any(|(_, paths)| paths.is_empty()) {
                return Err(refused("no edited choice files to commit"));
            }
            crate::model_batch::transaction::retain_only(&root, files).map_err(refused)?
        } else {
            Vec::new()
        };
        jobs::start_commit(&mut self.jobs, job, root, env, on, commits)
            .map(|started| (started, excluded))
    }

    /// A review job's review kept (ATL-51): the one opened while it ran, or opened now.
    pub(crate) fn keep_review(
        &mut self,
        shown: std::sync::Arc<crate::commands::review::live::Shown>,
    ) -> Result<(), Refusal> {
        if !self.review.as_ref().is_some_and(|held| held.is(&shown)) {
            let held = crate::commands::review::Held::new(shown).map_err(refused)?;
            self.review = Some(Box::new(held));
        }
        Ok(())
    }

    /// How many times the list's marks were built, and how many functions decomp read the C of
    /// (ATL-38): what a test counts.
    pub fn built(&self) -> (usize, usize) {
        let held = self.held.borrow();
        held.workbench.as_ref().map_or((0, 0), |wb| {
            (
                wb.marks_built.get(),
                wb.code.as_ref().map_or(0, |c| c.decompiled_count()),
            )
        })
    }

    /// How many times an entry was tried on the platform it would be taken to, its C read there
    /// (atl-107.68): what a test counts.
    pub fn takes_tried(&self) -> usize {
        self.takes_tried.get()
    }

    /// Each library read again by the preview, in order (ATL-17): what a test counts.
    pub fn previews_generated(&self) -> Vec<String> {
        self.preview.borrow().generated.clone()
    }

    /// Each library whose refusal of its manual pages the preview asked again, in order
    /// (ATL-56.1): what a test counts.
    pub fn preview_refusals(&self) -> Vec<String> {
        self.preview.borrow().refusals.clone()
    }

    /// How many transpositions of external/freebsd-man, and of each of their parts, the session
    /// made (ATL-53): what a test counts.
    pub fn transpositions_made(&self) -> crate::transposition::Made {
        self.preview.borrow_mut().transpositions.made()
    }

    fn mandoc(&self) -> Result<(PathBuf, String), Refusal> {
        let mandoc = self.held.borrow().inputs.settings.mandoc.clone();
        let version = mandoc
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok((mandoc, version))
    }

    /// The FreeBSD page `page` of every tree the session reads that has it, in pins.toml's order
    /// (ATL-59.14): its tree's label, its path in the tree, its mdoc.
    fn freebsd_trees(&self, page: &PageId) -> Vec<(String, String, String)> {
        let tail = format!("/{}.{}", page.name, page.section);
        let mut held = self.held.borrow_mut();
        let Some(library) = self.library.as_deref() else {
            return Vec::new();
        };
        let Ok(wb) = held.workbench(library) else {
            return Vec::new();
        };
        let session = &wb.session;
        let mut out = Vec::new();
        for (label, pages) in session.freebsd_pages() {
            let Some(root) = session.freebsd_root(label) else {
                continue;
            };
            let read = pages
                .values()
                .flatten()
                .filter(|proto| proto.page.ends_with(&tail))
                .find_map(|proto| {
                    let mdoc = std::fs::read_to_string(root.join(&proto.page)).ok()?;
                    Some((label.clone(), proto.page.clone(), mdoc))
                });
            out.extend(read);
        }
        out
    }

    /// The library's edits now, where it is open.
    fn edits_of(&self, library: &str) -> Result<Edits, Refusal> {
        self.on(library, |wb| Ok(wb.session.edits()))
    }

    fn restore(&self, edits: Edits) -> Result<(), Refusal> {
        let library = edits.library().to_string();
        self.on(&library, |wb| {
            wb.session.restore_edits(edits).map_err(refused)
        })
    }

    fn applied(&self, message: String) -> Result<Applied, Refusal> {
        Ok(Applied {
            revision: self.history.revision(),
            message,
        })
    }

    /// A save that refused some files (ATL-62, docs/ui/redesign.md 12.9): the history keeps the
    /// edits that changed a file it refused, in their order, laid over by what was written, and
    /// drops the rest; the report says each edit's outcome and each file refused, with its
    /// contradictions, where each is fixed, and the edit that last changed it. `files` is each
    /// result's library and file, `current` the library open before the save, open again after.
    fn partly_saved(
        &mut self,
        saved: &crate::workbench::Saved,
        files: Vec<Option<(String, crate::FileOf)>>,
        current: &str,
        keep_all: bool,
    ) -> Result<(), Refusal> {
        let mut written: BTreeMap<String, Vec<crate::FileOf>> = BTreeMap::new();
        let mut refused_files: Vec<atlas_api::FileRefused> = Vec::new();
        let mut of_refused: Vec<(String, crate::FileOf)> = Vec::new();
        for ((path, r), file) in saved.results.iter().zip(files) {
            let Some((library, file)) = file else {
                continue;
            };
            match r {
                Ok(()) => written.entry(library).or_default().push(file),
                Err(why) => {
                    let changed = saved.changed_on_disk.contains(path);
                    // check's contradictions in a names file, each with where it is fixed.
                    let faults = if file == crate::FileOf::Names && !changed {
                        self.on(&library, |wb| Ok(wb.api_faults()))
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    refused_files.push(atlas_api::FileRefused {
                        library: library.clone(),
                        file: file.word().into(),
                        platform: match &file {
                            crate::FileOf::Across(p) => Some(p.clone()),
                            _ => None,
                        },
                        path: path.display().to_string(),
                        why: why.clone(),
                        changed_on_disk: changed,
                        faults,
                        edit: None,
                    });
                    of_refused.push((library, file));
                }
            }
        }
        // What each library holds now, for the files of it a save wrote.
        let mut now: BTreeMap<String, Edits> = BTreeMap::new();
        for library in written.keys() {
            if of_refused.iter().any(|(l, _)| l == library) {
                now.insert(library.clone(), self.edits_of(library)?);
            }
        }
        let documents_now = self.edits_of(current)?;
        let written_documents: Vec<_> = written
            .values()
            .flatten()
            .filter(|f| matches!(f, crate::FileOf::Annotations(_)))
            .cloned()
            .collect();
        self.on(current, |_| Ok(()))?;
        let belongs = |library: &str, file: &crate::FileOf, edits: &Edits| {
            matches!(file, crate::FileOf::Annotations(_)) || library == edits.library()
        };
        let keep = |b: &Edits, a: &Edits| {
            keep_all
                || of_refused
                    .iter()
                    .any(|(l, f)| belongs(l, f, b) && b.changed(a, f, None))
        };
        let edits: Vec<atlas_api::SavedEdit> = self
            .history
            .entries()
            .map(|(b, a, said)| atlas_api::SavedEdit {
                said: said.to_string(),
                library: b.library().to_string(),
                saved: !keep(b, a),
            })
            .collect();
        // The edit that last changed each file refused, by its place in Undo's list after the
        // save: the one that changed the entry of its first contradiction, else any change of it.
        let kept: Vec<(&Edits, &Edits)> = self
            .history
            .entries()
            .filter(|(b, a, _)| keep(b, a))
            .map(|(b, a, _)| (b, a))
            .collect();
        for (r, (library, file)) in refused_files.iter_mut().zip(&of_refused) {
            let nid = r
                .faults
                .iter()
                .find_map(|f| f.function.as_ref().map(|g| g.function.clone()));
            let changed = |nid: Option<&str>| {
                kept.iter()
                    .position(|(b, a)| belongs(library, file, b) && b.changed(a, file, nid))
            };
            r.edit = nid
                .as_deref()
                .and_then(|n| changed(Some(n)))
                .or_else(|| changed(None));
        }
        let report = atlas_api::SaveReport {
            edits,
            refused: refused_files,
        };
        if keep_all {
            self.history.refused_save(report);
            return Ok(());
        }
        self.history.saved_but(
            keep,
            |e| {
                e.rebase(&documents_now, &written_documents);
                if let (Some(n), Some(w)) = (now.get(e.library()), written.get(e.library())) {
                    e.rebase(n, w);
                }
            },
            report,
        );
        Ok(())
    }
}

impl App {
    /// The steps of `f`, from its progress entry and its findings.
    fn reads_steps(&self, f: &FunctionId) -> Result<crate::steps::Steps, Refusal> {
        let nid = f.function.as_str();
        self.on_function(&f.library, nid, |wb| {
            let progress = wb.function_progress(nid);
            let findings = wb.findings(nid);
            Ok(crate::steps::of(
                &wb.session,
                nid,
                progress.as_ref(),
                &findings,
            ))
        })
    }
}

impl App {
    /// The functions list's `internal` view (ATL-39): the function starts the image shown does not
    /// export, named in annotations/ and not, each with how many direct calls and jumps reach it;
    /// a search narrows them by name or `fn_<address>`, and a set, whose members are exports, to
    /// none.
    fn internal_list(&self, q: &ListQuery) -> Result<FunctionList, Refusal> {
        let root = self.root_path();
        let sets_dir = crate::launch::under(&root, "sets");
        let sets = crate::launch::choices(&root, &sets_dir).sets;
        let ((rows, unavailable_images), progress, tally) = self.on(&q.library, |wb| {
            let marks = wb.marks();
            Ok((
                {
                    let complete = wb.session.shown_measured().map_err(unread)?;
                    let base = crate::code::record_image(complete, &Value::Null);
                    let mut rows = Vec::new();
                    let mut unavailable = Vec::new();
                    for image in crate::code::function_images(complete, std::iter::empty::<&str>())
                        .map_err(unread)?
                    {
                        let read_image = || -> Result<Vec<_>, String> {
                            let code = wb.code.as_ref().ok_or("no image was opened for code")?;
                            let measured = crate::code::measured_image(complete, &image)?;
                            wb.internal_rows_of(&measured)?
                                .into_iter()
                                .map(|row| {
                                    let id = code
                                        .identity(
                                            &wb.session,
                                            complete,
                                            &measured,
                                            image != base,
                                            crate::code::IdentityTarget::Address(row.address),
                                        )?
                                        .id;
                                    Ok((id, row))
                                })
                                .collect()
                        };
                        match read_image() {
                            Ok(read) => rows.extend(read),
                            Err(reason) => unavailable.push(crate::code::unavailable_image(
                                &wb.session,
                                &image,
                                reason,
                            )),
                        }
                    }
                    (rows, unavailable)
                },
                marks.progress_line(),
                function::tally(&marks.progress),
            ))
        })?;
        let search = q.search.to_lowercase();
        let mut named = Vec::new();
        let mut unnamed = Vec::new();
        for (function, r) in rows {
            let id = function.function.clone();
            let shown = r.name.clone().unwrap_or_else(|| id.clone());
            let found = search.is_empty()
                || shown.to_lowercase().contains(&search)
                || id.contains(&search)
                || demangle::matches(&shown, &search);
            if !found || q.set.is_some() {
                continue;
            }
            let row = ListRow {
                description: r.description,
                function,
                demangled: demangle::name(&shown),
                name: shown,
                named: r.name.is_some(),
                listed: None,
                tag: None,
                permille: 0,
                contradiction: false,
                callers: Some(r.callers),
                left: Vec::new(),
                conflict: None,
            };
            if r.name.is_some() {
                named.push(row);
            } else {
                unnamed.push(row);
            }
        }
        let group = |id: &str, rows: Vec<ListRow>| ListGroup {
            group: id.into(),
            label: format!("internal, {}", id.replace('_', " ")),
            rows,
        };
        Ok(FunctionList {
            library: q.library.clone(),
            progress,
            tally,
            sets,
            groups: vec![group("named", named), group("unnamed", unnamed)],
            libraries: Vec::new(),
            unmeasured: Vec::new(),
            unavailable_images,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(kinds: &[&str]) -> SourceForm {
        SourceForm {
            of: FormFor::Structure {
                layout: "libSceTiny:x:arg0".into(),
            },
            title: String::new(),
            text: None,
            reuse: Vec::new(),
            kinds: kinds
                .iter()
                .map(|k| atlas_api::SourceKind {
                    kind: k.to_string(),
                    label: String::new(),
                    says: String::new(),
                    level: None,
                })
                .collect(),
            backs: Vec::new(),
        }
    }

    /// ATL-56.2: a form with a reading offers it, so its call sites are not read for the step
    /// list's line. The control: a form whose first kind is its call sites, with no reading and
    /// nothing to reuse, needs them.
    #[test]
    fn the_call_sites_are_read_only_where_the_offered_line_reaches_them() {
        assert!(!needs_sites(&form(&["call-site", "reading", "freebsd"])));
        assert!(needs_sites(&form(&["call-site", "freebsd"])));
        assert!(needs_sites(&form(&[])));
    }
}
