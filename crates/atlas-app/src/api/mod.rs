//! The Atlas trait over the session (ATL-5.10b, ATL-6): every query of atlas-api answered from the
//! workbench's own types ([`code`], [`function`], [`layouts`], [`constants`], [`project`] map them),
//! every command applied to it by identity against a revision. A command is one or more of the
//! workbench's edits, and the first refused is its answer, the edit taken back whole. Undo and Redo
//! go through [`crate::history`] over the library's edits ([`crate::Session::edits`]).

pub mod code;
pub mod constants;
pub mod function;
pub mod layouts;
pub mod project;

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use atlas_api::{
    Applied, ArgValues, Atlas, BindTarget, CallAt, CallCard, CarryView, CheckAsk, Checked,
    CodeLine, Command, Configure, Configured, ConstantList, ConstantSet, CustomizeForm,
    Declaration, Edit, EvidenceBlock, Family, FamilyYield, FillIn, FormFor, FunctionC, FunctionId,
    FunctionList, FunctionPages, GlobalProposal, HeaderProposal, History, Layout, Layouts,
    ListGroup, ListQuery, ListRow, ListView, Listing, LocalId, ManualPage, PageId, Part, Project,
    ProjectChange, Proposals, Range, Refusal, Revision, SetKind, Source, SourceForm, SourceLine,
    StepAt, StepList, Steps, TokenAt, TokenMenu, TrialAsk, Versions, View,
};
use serde_json::{Map, Value};

use crate::launch::Inputs;
use crate::workbench::{CardFrom, CodeView, On, Shown, SourceWith, Target, Workbench};
use crate::Edits;

/// The width a manual page is rendered at: the preview's and FreeBSD's alike.
pub const MAN_WIDTH: usize = 78;

/// What the application holds between queries: where the project and the store are, the one
/// workbench (opened on the first library a query names, every other one opened by it as a jump
/// opens it), and the reader's summary of the project, read once and again after a save.
struct Held {
    inputs: Inputs,
    store: Option<PathBuf>,
    workbench: Option<Workbench>,
    site: Option<atlas_generate::reader::Site>,
}

/// The application: one project's session behind the Atlas trait.
pub struct App {
    held: RefCell<Held>,
    history: crate::history::History<Edits>,
    /// The library a query names none of is asked of: the one opened first.
    library: String,
    /// The project's directory as the launcher shows it.
    root: String,
    /// The firmware picked in the settings, where one is.
    firmware: Option<String>,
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
        Source::Reading { image, at } => {
            put("kind", "reading".into());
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
        Source::SonyString { image, at, text } => {
            put("kind", "sony-string".into());
            put("image", image.clone().into());
            put("at", at.clone().into());
            put("text", text.clone().into());
        }
        Source::CallSite { image, at } => {
            put("kind", "call-site".into());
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
fn layout_library(key: &str) -> Result<FunctionId, Refusal> {
    function::layout_function(key)
        .ok_or_else(|| missing(format!("{key} is no layout key <library>:<nid>:arg<n>")))
}

/// The function and the argument's position a layout key names (`<library>:<nid>:arg<n>`).
fn argument_of(key: &str) -> Option<(String, usize)> {
    let mut it = key.split(':');
    let (_, nid, arg) = (it.next()?, it.next()?, it.next()?);
    Some((nid.to_string(), arg.strip_prefix("arg")?.parse().ok()?))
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

/// Refused where `lib` measures no function `nid`.
fn function_of(wb: &mut Workbench, lib: &str, nid: &str) -> Result<(), Refusal> {
    library(wb, lib)?;
    if wb.marks().rows.iter().any(|r| r.nid == nid) {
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
/// (ABI-136.22).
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
    /// `relative` in the project.
    fn path(&self, relative: &str) -> PathBuf {
        crate::launch::under(&self.inputs.root, relative)
    }

    /// The workbench with `lib` current, opened on the first library asked for.
    fn workbench(&mut self, lib: &str) -> Result<&mut Workbench, Refusal> {
        if self.workbench.is_none() {
            if !self.path(&format!("measured/{lib}.json")).is_file() {
                return Err(missing(format!("no library {lib} is measured")));
            }
            let wb = crate::launch::open_library(lib, &self.inputs).map_err(refused)?;
            self.workbench = Some(wb);
        }
        let wb = self
            .workbench
            .as_mut()
            .ok_or_else(|| refused("no workbench"))?;
        library(wb, lib)?;
        Ok(wb)
    }

    /// The workbench for the code of `lib`: [`Self::workbench`] where it is measured, else the
    /// one open, which shows the code of a library nothing measures read-only at the firmware of
    /// the library a call was followed from (ABI-136.22).
    fn code_workbench(&mut self, lib: &str) -> Result<&mut Workbench, Refusal> {
        if self.path(&format!("measured/{lib}.json")).is_file() {
            return self.workbench(lib);
        }
        self.workbench.as_mut().ok_or_else(|| {
            missing(format!(
                "{lib} is not measured, and no measured library is open: its code is read at \
                 the firmware of a library a call into it is followed from"
            ))
        })
    }

    /// What the reader computes from the project (the site's own summary), read on first use and
    /// again after [`Self::forget_site`], which a save calls.
    fn site(&mut self) -> Result<&atlas_generate::reader::Site, Refusal> {
        if self.site.is_none() {
            let paths = atlas_generate::reader::Paths {
                measured: self.path("measured"),
                names: self.path("names"),
                external: self.path("external/ps4libdoc"),
                freebsd_man: self.path(atlas_external::freebsd_doc::DIR),
                include: self.path("include"),
            };
            // The check the summary runs holds a set's FreeBSD family to the pinned trees,
            // whatever trees the session reads pages from.
            let own;
            let pinned = match (crate::settings::pinned(), &self.inputs.settings) {
                (Ok(p), _) => p,
                (Err(_), Some(s)) => {
                    own = s.pinned();
                    &own
                }
                (Err(why), None) => return Err(refused(why)),
            };
            self.site = Some(atlas_generate::reader::site(&paths, pinned).map_err(refused)?);
        }
        self.site.as_ref().ok_or_else(|| refused("no summary"))
    }
}

/// One edit of the workbench's: what it changes, and the field of the command a refusal with no
/// field of its own is about.
enum Req {
    Commit {
        lib: String,
        nid: String,
        target: Target,
        text: String,
        field: Option<&'static str>,
    },
    /// A commit of a layout's line, and the source for the line it asks next.
    LayoutCommit {
        lib: String,
        key: String,
        target: Target,
        text: String,
        source: Option<Source>,
        field: Option<&'static str>,
    },
    Sourced {
        lib: String,
        nid: String,
        target: Target,
        text: String,
        source: Source,
        also: Vec<String>,
        field: &'static str,
    },
    Annotate {
        lib: String,
        nid: String,
        target: Target,
        text: String,
        source: Source,
        field: Option<&'static str>,
    },
    /// One value of a merged variable, by the token printing it.
    Value {
        lib: String,
        nid: String,
        at: (usize, usize),
        text: String,
        source: Source,
    },
    Label {
        lib: String,
        nid: String,
        from: LabelFrom,
        text: String,
        source: Source,
    },
    Split {
        lib: String,
        key: String,
        at: u64,
    },
    Merge {
        lib: String,
        key: String,
        index: usize,
    },
    TakeName {
        lib: String,
        key: String,
        field: Option<usize>,
        rank: usize,
    },
    TakeType {
        lib: String,
        key: String,
        index: usize,
        rank: usize,
    },
    Carry {
        lib: String,
        nid: String,
        slug: &'static str,
    },
    Paragraph {
        lib: String,
        nid: String,
        slug: &'static str,
        id: String,
    },
    Ready {
        lib: String,
        nid: String,
    },
    Constant {
        lib: String,
        set: String,
        ask: ConstantAsk,
        field: Option<&'static str>,
    },
    TakeSuggestion {
        lib: String,
        nid: String,
        index: usize,
        rank: usize,
    },
    AcceptFlow {
        lib: String,
        nid: String,
        index: usize,
    },
    BindStructure {
        lib: String,
        nid: String,
        position: usize,
        rank: usize,
    },
    AddField {
        lib: String,
        key: String,
    },
    Opaque {
        lib: String,
        key: String,
    },
}

/// Where a name for an unexported function is typed from: a line of the C, or none, the function
/// shown.
enum LabelFrom {
    C(usize),
    Shown,
}

/// An edit of a constant set, its sources as picks the session reads when it is made.
enum ConstantAsk {
    New(String),
    Kind(String),
    From(Option<(String, String, String)>),
    Value {
        value: i64,
        name: String,
        source: Source,
    },
    RemoveValue(i64),
    Bind {
        target: atlas_choices::constant_sets::Target,
        source: Source,
    },
    Unbind(atlas_choices::constant_sets::Target),
    Remove,
}

impl Req {
    fn field(&self) -> Option<&'static str> {
        match self {
            Req::Commit { field, .. }
            | Req::LayoutCommit { field, .. }
            | Req::Annotate { field, .. }
            | Req::Constant { field, .. } => *field,
            Req::Sourced { field, .. } => Some(field),
            Req::Value { .. } => Some("name"),
            Req::Split { .. } => Some("at"),
            Req::Merge { .. } => Some("index"),
            _ => None,
        }
    }

    fn library(&self) -> &str {
        match self {
            Req::Commit { lib, .. }
            | Req::LayoutCommit { lib, .. }
            | Req::Sourced { lib, .. }
            | Req::Annotate { lib, .. }
            | Req::Value { lib, .. }
            | Req::Label { lib, .. }
            | Req::Split { lib, .. }
            | Req::Merge { lib, .. }
            | Req::TakeName { lib, .. }
            | Req::TakeType { lib, .. }
            | Req::Carry { lib, .. }
            | Req::Paragraph { lib, .. }
            | Req::Ready { lib, .. }
            | Req::Constant { lib, .. }
            | Req::TakeSuggestion { lib, .. }
            | Req::AcceptFlow { lib, .. }
            | Req::BindStructure { lib, .. }
            | Req::AddField { lib, .. }
            | Req::Opaque { lib, .. } => lib,
        }
    }
}

/// The session's refusal field in atlas-api's words: a pick's field is the command's `source`,
/// and a refusal of the text, or with no field, is about the field the edit writes.
fn field_of(session_field: Option<&str>, req_field: Option<&'static str>) -> Option<String> {
    match session_field {
        Some("kind" | "at" | "line" | "run" | "commit" | "file" | "image" | "chain" | "fact")
        | Some("also") => Some("source".into()),
        Some("text") | None => req_field.map(String::from),
        Some(other) => Some(other.into()),
    }
}

fn set_kind(k: SetKind) -> &'static str {
    match k {
        SetKind::Enum => "enum",
        SetKind::Flags => "flags",
    }
}

impl App {
    /// The project at `inputs.root`, with `library` open; `store` where the store is, `root` the
    /// project as the launcher names it.
    pub fn open(
        inputs: Inputs,
        store: Option<PathBuf>,
        library: &str,
        root: &str,
    ) -> Result<App, String> {
        let mut held = Held {
            inputs,
            store,
            workbench: None,
            site: None,
        };
        held.workbench(library).map_err(|r| match r {
            Refusal::NotFound { why } | Refusal::Refused { why, .. } => why,
            r => r.to_string(),
        })?;
        Ok(App {
            held: RefCell::new(held),
            history: crate::history::History::new(Revision(1)),
            library: library.to_string(),
            root: root.to_string(),
            firmware: None,
        })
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
        self.on(lib, |wb| {
            layout_of(wb, lib, key)?;
            f(wb)
        })
    }

    /// `f` over the code of `function` of `lib`, as the code views show it.
    fn on_shown<T>(
        &self,
        lib: &str,
        function: &str,
        f: impl FnOnce(&mut Workbench, &Shown) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.on_code(lib, |wb| {
            let shown = show(wb, lib, function)?;
            f(wb, &shown)
        })
    }

    fn root_path(&self) -> PathBuf {
        self.held.borrow().inputs.root.clone()
    }

    /// Every function of `lib`, by its NID, and its name where names/ gives one.
    fn rows(&self, lib: &str) -> Vec<(FunctionId, String)> {
        self.on(lib, |wb| {
            Ok(wb
                .marks()
                .rows
                .iter()
                .map(|r| {
                    (
                        FunctionId {
                            library: lib.into(),
                            function: r.nid.clone(),
                        },
                        r.name.clone().unwrap_or_else(|| r.nid.clone()),
                    )
                })
                .collect())
        })
        .unwrap_or_default()
    }

    /// The pick the source form offers first for a line of annotations/: the reading of the image
    /// shown at the line's address.
    fn reading_pick(&self, f: &FunctionId, target: &Target) -> Result<Source, String> {
        let form = self
            .on_shown(&f.library, &f.function, |wb, shown| {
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
    }

    /// The C of `f`, with the banner of a library nothing measures.
    fn c_of(&self, f: &FunctionId) -> Result<FunctionC, Refusal> {
        let p = self.on_shown(&f.library, &f.function, |wb, shown| {
            wb.decompile(shown).map_err(refused)
        })?;
        let mut c = code::function_c(f, &p).map_err(unread)?;
        c.banner = self.banner(f);
        Ok(c)
    }

    /// Token `token` of line `line` of the code: what its menu answers.
    fn menu_value(
        &self,
        view: CodeView,
        t: &TokenAt,
    ) -> Result<crate::workbench::TokenMenu, Refusal> {
        self.on_shown(&t.function.library, &t.function.function, |wb, shown| {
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
    fn reads(&self, f: &FunctionId) -> function::Reads {
        let (lib, nid) = (f.library.as_str(), f.function.as_str());
        function::Reads {
            steps: self.on_function(lib, nid, |wb| {
                let marks = wb.marks();
                let findings = wb.findings(nid);
                Ok(crate::steps::of(
                    &wb.session,
                    nid,
                    marks.function_progress(nid),
                    &findings,
                ))
            }),
            parameters: self.on_function(lib, nid, |wb| Ok(wb.parameters(nid))),
            declaration: self.on_function(lib, nid, |wb| {
                Ok(function::Said {
                    header: wb.header_block(nid),
                    status: wb.status(nid),
                    libc: wb.session.libc_declaration(nid),
                })
            }),
            findings: self.on_function(lib, nid, |wb| Ok(wb.findings(nid))),
            callers: self.on_function(lib, nid, |wb| wb.sites(nid).map_err(refused)),
            progress: self.on_function(lib, nid, |wb| {
                Ok(wb
                    .marks()
                    .function_progress(nid)
                    .map(atlas_generate::reader::entry_view))
            }),
            see_also: self.on_function(lib, nid, |wb| Ok(wb.session.see_also_proposals(nid))),
            freebsd: self.on_function(lib, nid, |wb| Ok(wb.freebsd_pages(nid, MAN_WIDTH))),
            arity: self.on_function(lib, nid, |wb| {
                wb.session
                    .arity_choice(nid)
                    .ok_or_else(|| refused("nothing measured this function: no arity to choose"))
            }),
            carry: self.on_function(lib, nid, |wb| Ok(wb.carry(nid, MAN_WIDTH))),
            flows: self
                .on_function(lib, nid, |wb| {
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

    /// The function and the part the function's source form is asked with for `of`, where it is:
    /// an API structure's name and a field's name are the structure's of the function it is an
    /// argument of, a field's type a type.
    fn part_of(of: &FormFor) -> Result<(FunctionId, String), Refusal> {
        Ok(match of {
            FormFor::Part { function, part } => (function.clone(), part.clone()),
            FormFor::Structure { layout }
            | FormFor::Field {
                layout,
                part: Part::Name,
                ..
            } => (layout_library(layout)?, "structure".into()),
            FormFor::Field { layout, .. } => (layout_library(layout)?, "type".into()),
            other => return Err(missing(format!("no source form of {}", other.words()))),
        })
    }

    /// The part of a constant set a form or a check of `of` asks about, where it is one.
    fn constant_part(of: &FormFor) -> Option<(&str, &str, &'static str)> {
        match of {
            FormFor::ConstantValue { library, set } => Some((library, set, "value")),
            FormFor::Binding { library, set } => Some((library, set, "binding")),
            _ => None,
        }
    }

    fn form(&self, of: &FormFor) -> Result<crate::source_form::Form, Refusal> {
        if let Some((f, t)) = self.annotation_of(of)? {
            return self.on_shown(&f.library, &f.function, |wb, shown| {
                wb.annotation_source_form(shown, t).map_err(refused)
            });
        }
        if let Some((library, set, part)) = Self::constant_part(of) {
            return self.on(library, |wb| {
                wb.session.constant_source_form(set, part).map_err(refused)
            });
        }
        let (f, part) = Self::part_of(of)?;
        self.on_function(&f.library, &f.function, |wb| {
            wb.source_form(&f.function, &part, None).map_err(refused)
        })
    }

    /// The source line a step list offers first: its subject's form's first pick.
    fn offered_for(&self, of: FormFor) -> Vec<SourceLine> {
        match self.form(&of) {
            Ok(f) => offered(&function::form_of(&of, &f)),
            Err(_) => Vec::new(),
        }
    }

    fn layout_findings(&self, key: &str) -> Result<(Layout, Vec<String>), Refusal> {
        let f = layout_library(key)?;
        let lib = f.library.as_str();
        let name = self
            .layouts(self.revision(), lib)
            .ok()
            .and_then(|l| l.rows.into_iter().find(|r| r.key == key))
            .and_then(|r| r.name);
        self.on_layout(lib, key, |wb| {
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
            Ok(layouts::layout(
                key,
                name,
                (block, m.opaque),
                &grid,
                &fields,
                &findings,
                &candidates,
            ))
        })
    }

    /// The name function `f` is shown by: names/'s, else ps4libdoc's, else its NID; of its own
    /// library, open or not.
    fn shown_name(&self, f: &FunctionId) -> String {
        self.on(&f.library, |wb| {
            Ok(wb
                .marks()
                .rows
                .iter()
                .find(|r| r.nid == f.function)
                .map(|r| r.shown().to_string()))
        })
        .ok()
        .flatten()
        .unwrap_or_else(|| f.function.clone())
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
    fn mandoc(&self) -> Result<(PathBuf, String), Refusal> {
        let held = self.held.borrow();
        let settings = match &held.inputs.settings {
            Some(s) => s.clone(),
            None => crate::settings::current().map_err(missing)?.clone(),
        };
        let version = settings
            .mandoc
            .parent()
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok((settings.mandoc, version))
    }

    /// The FreeBSD page `page` of the trees the session reads, where one is: its tree's label,
    /// its path in the tree, its mdoc.
    fn freebsd_page(&self, page: &PageId) -> Option<(String, String, String)> {
        let tail = format!("/{}.{}", page.name, page.section);
        let mut held = self.held.borrow_mut();
        let wb = held.workbench(&self.library).ok()?;
        let session = &wb.session;
        for (label, pages) in session.freebsd_pages() {
            let Some(root) = session.freebsd_root(label) else {
                continue;
            };
            for proto in pages.values().flatten() {
                if proto.page.ends_with(&tail) {
                    if let Ok(mdoc) = std::fs::read_to_string(root.join(&proto.page)) {
                        return Some((label.clone(), proto.page.clone(), mdoc));
                    }
                }
            }
        }
        None
    }

    /// The edits `edit` is, in order; refused where what it names is not there.
    fn requests(&self, edit: &Edit) -> Result<Vec<Req>, Refusal> {
        let f_of = |f: &FunctionId| (f.library.clone(), f.function.clone());
        Ok(match edit {
            Edit::FunctionName { function, name } => {
                let (lib, nid) = f_of(function);
                vec![Req::Commit {
                    lib,
                    nid,
                    target: Target::FunctionName,
                    text: name.clone(),
                    field: Some("name"),
                }]
            }
            Edit::Param {
                function,
                index,
                part,
                text,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Sourced {
                    lib,
                    nid,
                    target: Target::Param {
                        index: *index,
                        part: function::part(*part),
                    },
                    text: text.clone(),
                    source: source.clone(),
                    also: also.clone(),
                    field: "text",
                }]
            }
            Edit::Returns {
                function,
                ty,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![
                    Req::Commit {
                        lib: lib.clone(),
                        nid: nid.clone(),
                        target: Target::Returns,
                        text: ty.clone(),
                        field: Some("ty"),
                    },
                    Req::Sourced {
                        lib,
                        nid,
                        target: Target::Source {
                            what: crate::Sourced::Function,
                            part: "returns",
                        },
                        text: String::new(),
                        source: source.clone(),
                        also: also.clone(),
                        field: "source",
                    },
                ]
            }
            Edit::Doc {
                function,
                param,
                text,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Sourced {
                    lib,
                    nid,
                    target: Target::Doc { param: *param },
                    text: text.clone(),
                    source: source.clone(),
                    also: also.clone(),
                    field: "text",
                }]
            }
            Edit::Error {
                function,
                code,
                text,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Sourced {
                    lib,
                    nid,
                    target: Target::Error,
                    text: format!("{code} {text}"),
                    source: source.clone(),
                    also: also.clone(),
                    field: "text",
                }]
            }
            Edit::FreebsdPage {
                function,
                page,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![
                    Req::Commit {
                        lib: lib.clone(),
                        nid: nid.clone(),
                        target: Target::FreebsdPage,
                        text: format!("{}({})", page.name, page.section),
                        field: Some("page"),
                    },
                    Req::Sourced {
                        lib,
                        nid,
                        target: Target::Source {
                            what: crate::Sourced::Function,
                            part: "freebsd_page",
                        },
                        text: String::new(),
                        source: source.clone(),
                        also: also.clone(),
                        field: "source",
                    },
                ]
            }
            Edit::Arity {
                function,
                arity,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Sourced {
                    lib,
                    nid,
                    target: Target::Arity,
                    text: arity.to_string(),
                    source: source.clone(),
                    also: also.clone(),
                    field: "arity",
                }]
            }
            Edit::Carry {
                function,
                section,
                carried,
            } => {
                let view = self.carry(self.revision(), function)?;
                let now = view
                    .sections
                    .iter()
                    .find(|s| s.section == *section)
                    .map(|s| s.carried);
                if now == Some(*carried) {
                    return Err(refused(format!(
                        "{} is {} already",
                        function::slug(*section),
                        if *carried { "carried" } else { "not carried" }
                    )));
                }
                let (lib, nid) = f_of(function);
                vec![Req::Carry {
                    lib,
                    nid,
                    slug: function::slug(*section),
                }]
            }
            Edit::Paragraph {
                function,
                section,
                paragraph,
                ticked,
            } => {
                let view = self.carry(self.revision(), function)?;
                let now = view
                    .sections
                    .iter()
                    .filter(|s| s.section == *section)
                    .flat_map(|s| &s.paragraphs)
                    .find(|p| p.id == *paragraph)
                    .map(|p| p.ticked);
                if now == Some(*ticked) {
                    return Err(refused(format!(
                        "paragraph {paragraph} is {} already",
                        if *ticked { "ticked" } else { "not ticked" }
                    )));
                }
                let (lib, nid) = f_of(function);
                vec![Req::Paragraph {
                    lib,
                    nid,
                    slug: function::slug(*section),
                    id: paragraph.clone(),
                }]
            }
            Edit::Structure {
                layout,
                name,
                source,
            } => {
                let lib = layout_library(layout)?.library;
                let proposed = self
                    .layout_proposals(self.revision(), layout, None)
                    .ok()
                    .and_then(|p| {
                        p.names
                            .into_iter()
                            .find(|n| n.name == *name && n.source == *source)
                    });
                match proposed {
                    Some(n) => vec![Req::TakeName {
                        lib,
                        key: layout.clone(),
                        field: None,
                        rank: n.rank as usize,
                    }],
                    None => vec![Req::LayoutCommit {
                        lib,
                        key: layout.clone(),
                        target: Target::StructureName,
                        text: name.clone(),
                        source: Some(source.clone()),
                        field: Some("name"),
                    }],
                }
            }
            Edit::Field {
                layout,
                index,
                part,
                text,
                source,
            } => {
                let lib = layout_library(layout)?.library;
                let proposals = self
                    .layout_proposals(self.revision(), layout, Some(*index))
                    .ok();
                let taken = proposals.and_then(|p| match part {
                    Part::Name => p
                        .names
                        .into_iter()
                        .find(|n| n.name == *text && n.source == *source)
                        .map(|n| Req::TakeName {
                            lib: lib.clone(),
                            key: layout.clone(),
                            field: Some(*index),
                            rank: n.rank as usize,
                        }),
                    Part::Type => p
                        .types
                        .into_iter()
                        .find(|t| {
                            t.ty == *text
                                && *source
                                    == Source::Measurement {
                                        fact: t.why.clone(),
                                    }
                        })
                        .map(|t| Req::TakeType {
                            lib: lib.clone(),
                            key: layout.clone(),
                            index: *index,
                            rank: t.rank as usize,
                        }),
                });
                match taken {
                    Some(r) => vec![r],
                    None => vec![Req::LayoutCommit {
                        lib,
                        key: layout.clone(),
                        target: Target::Field {
                            index: *index,
                            part: function::part(*part),
                        },
                        text: text.clone(),
                        source: Some(source.clone()),
                        field: Some("text"),
                    }],
                }
            }
            Edit::Split { layout, at } => vec![Req::Split {
                lib: layout_library(layout)?.library,
                key: layout.clone(),
                at: *at,
            }],
            Edit::Merge { layout, index } => vec![Req::Merge {
                lib: layout_library(layout)?.library,
                key: layout.clone(),
                index: *index,
            }],
            Edit::Local(c) => {
                let form = self.customize_form(self.revision(), &c.local)?;
                let address = self.c_of(&c.local.function)?.address;
                let storage = code::storage_of(&c.local.storage).map_err(refused)?;
                let (lib, nid) = f_of(&c.local.function);
                let target = |part: crate::Part| Target::Local {
                    function: address,
                    storage,
                    part,
                };
                let mut reqs = vec![Req::Annotate {
                    lib: lib.clone(),
                    nid: nid.clone(),
                    target: target(crate::Part::Name),
                    text: c.name.clone(),
                    source: c.source.clone(),
                    field: Some("name"),
                }];
                if c.ty != form.ty || c.array != form.array {
                    reqs.push(Req::Annotate {
                        lib,
                        nid,
                        target: target(crate::Part::Type),
                        text: c.declared(),
                        source: c.source.clone(),
                        field: Some("type"),
                    });
                }
                reqs
            }
            Edit::Value {
                function,
                storage,
                name,
                source,
            } => {
                let c = self.c_of(function)?;
                let at = c
                    .values
                    .iter()
                    .position(|v| v.storage.as_ref() == Some(storage))
                    .and_then(|k| {
                        c.lines.iter().enumerate().find_map(|(i, l)| {
                            l.tokens
                                .iter()
                                .position(|t| t.value == Some(k))
                                .map(|j| (i, j))
                        })
                    })
                    .ok_or_else(|| {
                        missing(format!(
                            "no value of a merged variable is {}",
                            storage.words()
                        ))
                    })?;
                let (lib, nid) = f_of(function);
                vec![Req::Value {
                    lib,
                    nid,
                    at,
                    text: name.clone(),
                    source: source.clone(),
                }]
            }
            Edit::ImageStructure {
                function,
                name,
                size,
                source,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Annotate {
                    lib,
                    nid,
                    target: Target::Structure { size: *size },
                    text: name.clone(),
                    source: source.clone(),
                    field: Some("name"),
                }]
            }
            Edit::Label {
                function,
                address,
                name,
                source,
            } => {
                let c = self.c_of(function)?;
                let callee = format!("fn_{address:x}");
                let line = c.lines.iter().position(|l| {
                    l.calls
                        .iter()
                        .any(|k| k.target.as_ref().is_some_and(|t| t.function == callee))
                });
                let from = match line {
                    Some(i) => LabelFrom::C(i),
                    None if *address == c.address => LabelFrom::Shown,
                    None => {
                        return Err(missing(format!(
                            "the C of {} calls no {callee}, and is not at {address:#x}",
                            function.function
                        )))
                    }
                };
                let (lib, nid) = f_of(function);
                vec![Req::Label {
                    lib,
                    nid,
                    from,
                    text: name.clone(),
                    source: source.clone(),
                }]
            }
            Edit::Global {
                function,
                at,
                size,
                name,
                source,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Annotate {
                    lib,
                    nid,
                    target: Target::Global {
                        at: *at,
                        size: *size,
                    },
                    text: name.clone(),
                    source: source.clone(),
                    field: Some("name"),
                }]
            }
            Edit::GlobalScalar {
                function,
                at,
                size,
                part,
                text,
                source,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Annotate {
                    lib,
                    nid,
                    target: Target::GlobalScalar {
                        at: *at,
                        size: *size,
                        part: function::part(*part),
                    },
                    text: text.clone(),
                    source: source.clone(),
                    field: Some(words(*part)),
                }]
            }
            Edit::GlobalField {
                function,
                at,
                offset,
                size,
                part,
                text,
                source,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Annotate {
                    lib,
                    nid,
                    target: Target::GlobalField {
                        at: *at,
                        offset: *offset,
                        size: *size,
                        part: function::part(*part),
                    },
                    text: text.clone(),
                    source: source.clone(),
                    field: Some(words(*part)),
                }]
            }
            Edit::ConstantValue {
                library,
                set,
                value,
                name,
                source,
            } => vec![self.constant(
                library,
                set,
                ConstantAsk::Value {
                    value: *value,
                    name: name.clone(),
                    source: source.clone(),
                },
                None,
            )],
            Edit::ConstantNew { library, set, kind } => {
                vec![self.constant(library, set, ConstantAsk::New(set_kind(*kind).into()), None)]
            }
            Edit::ConstantKind { library, set, kind } => vec![self.constant(
                library,
                set,
                ConstantAsk::Kind(set_kind(*kind).into()),
                None,
            )],
            Edit::ConstantFrom { library, set, from } => vec![self.constant(
                library,
                set,
                ConstantAsk::From(
                    from.as_ref()
                        .map(|f| (f.tree.clone(), f.header.clone(), f.prefix.clone())),
                ),
                Some("prefix"),
            )],
            Edit::ConstantRemoveValue {
                library,
                set,
                value,
            } => vec![self.constant(library, set, ConstantAsk::RemoveValue(*value), None)],
            Edit::ConstantBind {
                library,
                set,
                target,
                source,
            } => vec![self.constant(
                library,
                set,
                ConstantAsk::Bind {
                    target: self.bind_target(target),
                    source: source.clone(),
                },
                None,
            )],
            Edit::ConstantUnbind {
                library,
                set,
                target,
            } => vec![self.constant(
                library,
                set,
                ConstantAsk::Unbind(self.bind_target(target)),
                None,
            )],
            Edit::ConstantRemove { library, set } => {
                vec![self.constant(library, set, ConstantAsk::Remove, None)]
            }
            Edit::SeeAlso {
                function,
                page,
                listed,
            } => {
                let fill = self.see_also_listed(function)?;
                if fill.contains(page) == *listed {
                    return Err(Refusal::Refused {
                        field: Some("page".into()),
                        why: format!(
                            "{page} is {} under SEE ALSO already",
                            if *listed { "listed" } else { "not listed" }
                        ),
                    });
                }
                let (lib, nid) = f_of(function);
                vec![Req::Commit {
                    lib,
                    nid,
                    target: Target::SeeAlso,
                    text: page.clone(),
                    field: Some("page"),
                }]
            }
            Edit::Ready { function, ready } => {
                let (lib, nid) = f_of(function);
                let now = self.on_function(&lib, &nid, |wb| Ok(wb.parameters(&nid).0.ready))?;
                if now == *ready {
                    return Err(refused(format!(
                        "{} is {} already",
                        function.function,
                        if *ready { "ready" } else { "not ready" }
                    )));
                }
                vec![Req::Ready { lib, nid }]
            }
            Edit::TakeSuggestion {
                function,
                index,
                rank,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::TakeSuggestion {
                    lib,
                    nid,
                    index: *index,
                    rank: *rank as usize,
                }]
            }
            Edit::AcceptFlow { function, index } => {
                let (lib, nid) = f_of(function);
                vec![Req::AcceptFlow {
                    lib,
                    nid,
                    index: *index,
                }]
            }
            Edit::BindStructure { layout, rank } => {
                let lib = layout_library(layout)?.library;
                let (nid, position) = argument_of(layout).ok_or_else(|| {
                    missing(format!(
                        "{layout} is no argument's layout: <library>:<nid>:arg<n>"
                    ))
                })?;
                vec![Req::BindStructure {
                    lib,
                    nid,
                    position,
                    rank: *rank as usize,
                }]
            }
            Edit::AddField { layout } => vec![Req::AddField {
                lib: layout_library(layout)?.library,
                key: layout.clone(),
            }],
            Edit::Opaque { layout, opaque } => {
                let now = self.layout(self.revision(), layout)?.opaque;
                if now == *opaque {
                    return Err(refused(format!(
                        "{layout} is {} already",
                        if *opaque { "opaque" } else { "laid out" }
                    )));
                }
                vec![Req::Opaque {
                    lib: layout_library(layout)?.library,
                    key: layout.clone(),
                }]
            }
            Edit::Save { .. } | Edit::Undo | Edit::Redo | Edit::Discard => Vec::new(),
        })
    }

    fn constant(
        &self,
        library: &str,
        set: &str,
        ask: ConstantAsk,
        field: Option<&'static str>,
    ) -> Req {
        Req::Constant {
            lib: library.into(),
            set: set.into(),
            ask,
            field,
        }
    }

    /// What a binding names, as names/ writes it: a function by its name.
    fn bind_target(&self, t: &BindTarget) -> atlas_choices::constant_sets::Target {
        use atlas_choices::constant_sets::Target as T;
        match t {
            BindTarget::Type { ty } => T::Type(ty.clone()),
            BindTarget::Param { function, param } => T::Param {
                function: self.name_of(function),
                param: *param,
            },
            BindTarget::Returns { function } => T::Returns {
                function: self.name_of(function),
            },
            BindTarget::Field { structure, offset } => T::Field {
                structure: structure.clone(),
                offset: *offset,
            },
            BindTarget::LibcParam { function, param } => T::LibcParam {
                function: function.clone(),
                param: param.clone(),
            },
        }
    }

    fn see_also_listed(&self, f: &FunctionId) -> Result<Vec<String>, Refusal> {
        self.on_function(&f.library, &f.function, |wb| {
            Ok(wb.parameters(&f.function).0.see_also)
        })
    }

    /// One of the workbench's edits, made: its message, or its refusal.
    fn run(&self, req: &Req) -> Result<String, Refusal> {
        let answer = match req {
            Req::Commit {
                lib,
                nid,
                target,
                text,
                ..
            } => self.on_function(lib, nid, |wb| {
                wb.commit(On::Function(nid), *target, text)
                    .map(|c| c.message)
                    .map_err(refused)
            }),
            Req::LayoutCommit {
                lib,
                key,
                target,
                text,
                source,
                ..
            } => self.on_layout(lib, key, |wb| {
                let on = On::Layout(key);
                let first = wb.commit(on, *target, text).map_err(refused)?;
                match (first.then, source) {
                    (Some((then, _)), Some(source)) => wb
                        .commit(on, then, &typed_words(source))
                        .map(|c| c.message)
                        .map_err(refused),
                    _ => Ok(first.message),
                }
            }),
            Req::Sourced {
                lib,
                nid,
                target,
                text,
                source,
                also,
                ..
            } => self.on_function(lib, nid, |wb| {
                wb.sourced(nid, *target, text, &pick_map(source), also)
                    .map(|c| c.message)
                    .map_err(field_refused)
            }),
            Req::Annotate {
                lib,
                nid,
                target,
                text,
                source,
                ..
            } => {
                if !annotates(target) {
                    return Err(refused(
                        "annotate edits annotations/ only: a name of an unexported function, a \
                         local, a global structure or its field, or its source",
                    ));
                }
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    wb.commit_annotation(&shown, *target, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Value {
                lib,
                nid,
                at,
                text,
                source,
            } => {
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    let (function, storage) =
                        wb.value_target(&shown, at.0, at.1).map_err(refused)?;
                    let target = Target::Local {
                        function,
                        storage,
                        part: crate::Part::Name,
                    };
                    wb.commit_annotation(&shown, target, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Label {
                lib,
                nid,
                from,
                text,
                source,
            } => {
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    let shown = show(wb, lib, nid)?;
                    let address = match from {
                        LabelFrom::C(line) => wb.label_target_c(&shown, *line),
                        LabelFrom::Shown => wb.label_target(&shown, usize::MAX),
                    }
                    .map_err(refused)?;
                    wb.commit_annotation(&shown, Target::Label { address }, text, &with)
                        .map(|c| c.committed.message)
                        .map_err(field_refused)
                })
            }
            Req::Split { lib, key, at } => {
                self.on_layout(lib, key, |wb| wb.split(key, *at).map_err(refused))
            }
            Req::Merge { lib, key, index } => {
                self.on_layout(lib, key, |wb| wb.merge(key, *index).map_err(refused))
            }
            Req::TakeName {
                lib,
                key,
                field,
                rank,
            } => self.on_layout(lib, key, |wb| {
                let what = field.map_or(crate::layouts::Named::Structure, |i| {
                    crate::layouts::Named::Field(i)
                });
                wb.take_name(key, what, *rank).map_err(refused)
            }),
            Req::TakeType {
                lib,
                key,
                index,
                rank,
            } => self.on_layout(lib, key, |wb| {
                wb.take_type(key, *index, *rank).map_err(refused)
            }),
            Req::Carry { lib, nid, slug } => self.on_function(lib, nid, |wb| {
                let s = crate::carry::section_of(slug).ok_or_else(|| {
                    missing(format!(
                        "no section {slug:?}: description, return-values, errors"
                    ))
                })?;
                let carried = wb.session.toggle_carry(nid, s).map_err(|r| refused(r.0))?;
                Ok(if carried {
                    format!("{s} carried from FreeBSD's page")
                } else {
                    format!("{s} no longer carried")
                })
            }),
            Req::Paragraph { lib, nid, slug, id } => self.on_function(lib, nid, |wb| {
                let s = crate::carry::section_of(slug).ok_or_else(|| {
                    missing(format!(
                        "no section {slug:?}: description, return-values, errors"
                    ))
                })?;
                let ticked = wb
                    .session
                    .toggle_paragraph(nid, s, id)
                    .map_err(|r| refused(r.0))?;
                Ok(if ticked {
                    format!("{s}: paragraph {id} carried")
                } else {
                    format!("{s}: paragraph {id} no longer carried")
                })
            }),
            Req::Ready { lib, nid } => {
                self.on_function(lib, nid, |wb| wb.toggle_ready(nid).map_err(refused))
            }
            Req::TakeSuggestion {
                lib,
                nid,
                index,
                rank,
            } => self.on_function(lib, nid, |wb| {
                let name = wb
                    .session
                    .take_suggestion(nid, *index, *rank)
                    .map_err(|r| refused(r.0))?;
                Ok(format!(
                    "arg {index} named {name}, with its origins' sources"
                ))
            }),
            Req::AcceptFlow { lib, nid, index } => self.on_function(lib, nid, |wb| {
                wb.session
                    .accept_flow(nid, *index)
                    .map_err(|r| refused(r.0))?;
                Ok(format!(
                    "arg {index} named from its flow, the chain its source"
                ))
            }),
            Req::BindStructure {
                lib,
                nid,
                position,
                rank,
            } => self.on_function(lib, nid, |wb| {
                let structure = wb
                    .session
                    .bind_structure(nid, *position, *rank)
                    .map_err(|r| refused(r.0))?;
                Ok(format!("arg {position} bound to {structure}"))
            }),
            Req::AddField { lib, key } => self.on_layout(lib, key, |wb| {
                wb.session.add_field(key).map_err(|r| refused(r.0))?;
                Ok("a field added after the last, named by its offset".into())
            }),
            Req::Opaque { lib, key } => self.on_layout(lib, key, |wb| {
                wb.session.toggle_opaque(key).map_err(|r| refused(r.0))?;
                Ok("opaque toggled: a judgement in names/, saved with a save".into())
            }),
            Req::Constant { lib, set, ask, .. } => self.on(lib, |wb| {
                let edit = constant_edit(&wb.session, set, ask)?;
                wb.session.edit_constants(&edit).map_err(|r| refused(r.0))?;
                Ok(crate::constants::said(&edit))
            }),
        };
        answer.map_err(|r| match r {
            Refusal::Refused { field, why } => Refusal::Refused {
                field: field_of(field.as_deref(), req.field()),
                why,
            },
            other => other,
        })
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
}

/// The edit of set `name` `ask` is, its source read by the session from its pick as a
/// function's is.
fn constant_edit(
    session: &crate::Session,
    name: &str,
    ask: &ConstantAsk,
) -> Result<crate::constants::Edit, Refusal> {
    use crate::constants::Edit as E;
    let name = name.to_string();
    let source = |part: &str, s: &Source| {
        session
            .source_of(part, &[], &pick_map(s), &|_| None)
            .map(|(s, _)| s)
            .map_err(|r| refused(r.message))
    };
    Ok(match ask {
        ConstantAsk::New(kind) => E::New {
            name,
            kind: kind.clone(),
        },
        ConstantAsk::Kind(kind) => E::Kind {
            name,
            kind: kind.clone(),
        },
        ConstantAsk::From(from) => E::From {
            name,
            from: from.clone(),
        },
        ConstantAsk::Value {
            value,
            name: value_name,
            source: s,
        } => E::Value {
            name,
            value: *value,
            value_name: value_name.clone(),
            source: source("value", s)?,
        },
        ConstantAsk::RemoveValue(value) => E::RemoveValue {
            name,
            value: *value,
        },
        ConstantAsk::Bind { target, source: s } => E::Bind {
            name,
            target: target.clone(),
            source: source("binding", s)?,
        },
        ConstantAsk::Unbind(target) => E::Unbind {
            name,
            target: target.clone(),
        },
        ConstantAsk::Remove => E::Remove { name },
    })
}

impl Atlas for App {
    fn revision(&self) -> Revision {
        self.history.revision()
    }

    fn functions(&self) -> Vec<(FunctionId, String)> {
        self.rows(&self.library)
    }

    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        self.at(at)?;
        self.c_of(function)
    }

    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        let f = &call.function;
        let card = self.on_shown(&f.library, &f.function, |wb, shown| {
            wb.card(
                shown,
                CardFrom::C {
                    line: call.line,
                    call: call.call,
                },
            )
            .map_err(refused)
        })?;
        Ok(code::card(&card))
    }

    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        let m = self.menu_value(CodeView::C, token)?;
        let f = &token.function;
        code::menu(f, &m, |t| self.reading_pick(f, t))
            .map(|(m, _)| m)
            .map_err(unread)
    }

    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal> {
        self.at(at)?;
        let (_, _, m) = self.local_menu(local)?;
        let f = &local.function;
        let (_, form) = code::menu(f, &m, |t| self.reading_pick(f, t)).map_err(unread)?;
        form.ok_or_else(|| missing(format!("the local {} has no form", local.storage.words())))
    }

    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal> {
        self.at(at)?;
        Ok(function::steps(function, &self.reads_steps(function)?))
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal> {
        self.at(at)?;
        let (mandoc, version) = self.mandoc()?;
        let file = format!("man/man{}/{}.{}", page.section, page.name, page.section);
        if let Ok(mdoc) = std::fs::read_to_string(self.root_path().join(&file)) {
            return Ok(ManualPage {
                page: page.clone(),
                from: format!("{file}, mandoc {version} -T markdown"),
                markdown: project::markdown_of(&mandoc, &mdoc).map_err(unread)?,
            });
        }
        let (label, path, mdoc) = self
            .freebsd_page(page)
            .ok_or_else(|| missing(format!("no page {}({})", page.name, page.section)))?;
        Ok(ManualPage {
            page: page.clone(),
            from: format!("{label} {path}, mandoc {version} -T markdown"),
            markdown: project::markdown_of(&mandoc, &mdoc).map_err(unread)?,
        })
    }

    fn versions(&self, at: Revision, library: &str) -> Result<Versions, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            let choice = |id: String, text: String| atlas_api::Choice { id, text };
            Ok(Versions {
                library: library.into(),
                bar: crate::versions::bar(&wb.session, None),
                platforms: wb
                    .session
                    .platforms()
                    .into_iter()
                    .map(|p| choice(p.clone(), p.to_uppercase()))
                    .collect(),
                firmwares: crate::versions::firmwares(&wb.session)
                    .into_iter()
                    .filter_map(|c| Some(choice(c.firmware?, c.text)))
                    .collect(),
                arms: Vec::new(),
            })
        })
    }

    fn layouts(&self, at: Revision, library: &str) -> Result<Layouts, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            let l = wb.layouts();
            let order = crate::workbench::grouped(0..l.rows.len(), |i| {
                (l.rows[i].group, l.rows[i].permille)
            });
            Ok(layouts::layouts(&l, &order, wb.marks().progress_line()))
        })
    }

    fn layout(&self, at: Revision, key: &str) -> Result<Layout, Refusal> {
        self.at(at)?;
        Ok(self.layout_findings(key)?.0)
    }

    fn layout_steps(&self, at: Revision, key: &str) -> Result<StepList, Refusal> {
        self.at(at)?;
        let (_, findings) = self.layout_findings(key)?;
        let lib = layout_library(key)?.library;
        let steps = self.on_layout(&lib, key, |wb| {
            wb.layout_steps(key)
                .ok_or_else(|| missing(format!("{key}: no measured layout")))
        })?;
        let sources = self.offered_for(FormFor::Structure { layout: key.into() });
        layouts::step_list(&steps, &findings, sources).map_err(unread)
    }

    fn layout_proposals(
        &self,
        at: Revision,
        key: &str,
        field: Option<usize>,
    ) -> Result<Proposals, Refusal> {
        self.at(at)?;
        let lib = layout_library(key)?.library;
        let (names, types) = self.on_layout(&lib, key, |wb| {
            let m = wb
                .layout_model(key)
                .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
            let what = field.map_or(crate::layouts::Named::Structure, |i| {
                crate::layouts::Named::Field(i)
            });
            let names = crate::layouts::name_proposals(&wb.session, &m, what);
            let types = match field {
                Some(i) => crate::layouts::all_type_suggestions(&wb.session, &m, i),
                None => Vec::new(),
            };
            Ok((names, types))
        })?;
        layouts::proposals(&names, &types).map_err(unread)
    }

    fn module_state(&self, at: Revision, library: &str) -> Result<Vec<Range>, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            Ok(layouts::ranges(&wb.session.module_ranges()))
        })
    }

    fn range_steps(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<StepList, Refusal> {
        self.at(at)?;
        let steps = self.on(library, |wb| wb.range_steps(start, end).map_err(refused))?;
        let sources = match self.rows(library).into_iter().next() {
            Some((f, _)) => self
                .reading_pick(&f, &Target::GlobalSource { at: start })
                .map(|pick| SourceLine {
                    label: pick.words(),
                    pick,
                })
                .into_iter()
                .collect(),
            None => Vec::new(),
        };
        layouts::step_list(&steps, &[], sources).map_err(unread)
    }

    fn function_list(&self, at: Revision, q: &ListQuery) -> Result<FunctionList, Refusal> {
        use crate::marks::View as V;
        use atlas_generate::progress::Group;
        self.at(at)?;
        let root = self.root_path();
        let sets_dir = crate::launch::under(&root, "sets");
        let sets = crate::launch::choices(&root, &sets_dir).sets;
        let lib = q.library.as_str();
        let view = match q.view {
            ListView::All => V::All,
            ListView::Sce => V::Sce,
            ListView::Named => V::Named,
            ListView::Unnamed => V::Unnamed,
            ListView::Contradiction => V::Contradiction,
        };
        let marks = self.on(lib, |wb| Ok(wb.marks()))?;
        // A set narrows the list to its members.
        let members: Option<Vec<String>> = match &q.set {
            None => None,
            Some(set) => Some(
                crate::launch::set(&root, &sets_dir, set)
                    .map_err(missing)?
                    .members
                    .into_iter()
                    .filter(|(l, _)| l == lib)
                    .map(|(_, n)| n)
                    .collect(),
            ),
        };
        let admitted = marks
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| view.admits(r) && (q.search.is_empty() || r.matches(&q.search)));
        let shown = crate::workbench::grouped(admitted.map(|(i, _)| i), |i| {
            (marks.rows[i].group, marks.rows[i].permille)
        });
        let groups = Group::ALL
            .into_iter()
            .map(|group| {
                let id = function::group_id(group);
                ListGroup {
                    label: id.replace('_', " "),
                    group: id.into(),
                    rows: shown
                        .iter()
                        .map(|i| &marks.rows[*i])
                        .filter(|r| r.group == group)
                        .filter(|r| members.as_ref().is_none_or(|m| m.contains(&r.nid)))
                        .map(|r| ListRow {
                            function: FunctionId {
                                library: q.library.clone(),
                                function: r.nid.clone(),
                            },
                            name: r.shown().to_string(),
                            named: r.name.is_some(),
                            tag: r.tag.clone(),
                            permille: r.permille,
                            contradiction: r.contradiction,
                        })
                        .collect(),
                }
            })
            .collect();
        Ok(FunctionList {
            library: q.library.clone(),
            progress: marks.progress_line(),
            sets,
            groups,
        })
    }

    fn declaration(&self, at: Revision, function: &FunctionId) -> Result<Declaration, Refusal> {
        self.at(at)?;
        function::declaration(function, &self.reads(function))
    }

    fn step_evidence(&self, at: Revision, step: &StepAt) -> Result<Vec<EvidenceBlock>, Refusal> {
        self.at(at)?;
        let reads = self.reads(&step.function);
        let steps = reads.steps.as_ref().map_err(Clone::clone)?;
        let s = steps.steps.get(step.step).ok_or_else(|| {
            missing(format!(
                "no step {} of {}",
                step.step, step.function.function
            ))
        })?;
        Ok(function::evidence(s, &reads))
    }

    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal> {
        self.at(at)?;
        let reads = self.reads(&step.function);
        let steps = reads.steps.as_ref().map_err(Clone::clone)?;
        let s = steps.steps.get(step.step).ok_or_else(|| {
            missing(format!(
                "no step {} of {}",
                step.step, step.function.function
            ))
        })?;
        let carry = reads
            .carry
            .as_ref()
            .ok()
            .map(|c| function::carry_view(&step.function, c));
        function::fill_in(step, s, &reads, carry.as_ref())
    }

    fn carry(&self, at: Revision, function: &FunctionId) -> Result<CarryView, Refusal> {
        self.at(at)?;
        let c = self.on_function(&function.library, &function.function, |wb| {
            Ok(wb.carry(&function.function, MAN_WIDTH))
        })?;
        Ok(function::carry_view(function, &c))
    }

    fn source_form(&self, at: Revision, of: &FormFor) -> Result<SourceForm, Refusal> {
        self.at(at)?;
        let f = self.form(of)?;
        Ok(function::form_of(of, &f))
    }

    fn check_source(&self, at: Revision, ask: &CheckAsk) -> Result<Checked, Refusal> {
        self.at(at)?;
        let pick: Map<String, Value> = ask
            .pick
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        let of = &ask.of;
        let c = if let Some((f, t)) = self.annotation_of(of)? {
            self.on_shown(&f.library, &f.function, |wb, shown| {
                Ok(wb.check_annotation_source(shown, &t, &pick))
            })?
        } else if let Some((library, _, part)) = Self::constant_part(of) {
            self.on(library, |wb| {
                if !crate::source_form::CONSTANT_PARTS.contains(&part) {
                    return Err(refused(format!(
                        "{part:?} is no part of a set: value or binding"
                    )));
                }
                Ok(wb.session.check_pick(part, &[], &pick, &|_| None))
            })?
        } else {
            let (f, part) = Self::part_of(of)?;
            self.on_function(&f.library, &f.function, |wb| {
                wb.check_source(&f.function, &part, &ask.also, &pick)
                    .map_err(refused)
            })?
        };
        Ok(function::checked(&c))
    }

    fn constants(&self, at: Revision, library: &str) -> Result<ConstantList, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            Ok(constants::list(&crate::constants::list(&wb.session)))
        })
    }

    fn constant_set(&self, at: Revision, library: &str, set: &str) -> Result<ConstantSet, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| {
            crate::constants::set_view(&wb.session, set).map_err(|r| missing(r.0))
        })?;
        let mut sources = self.offered_for(FormFor::ConstantValue {
            library: library.into(),
            set: set.into(),
        });
        sources.extend(self.offered_for(FormFor::Binding {
            library: library.into(),
            set: set.into(),
        }));
        let nid_of = |name: &str| self.nid_of(library, name);
        constants::set(library, &v, &nid_of, sources).map_err(unread)
    }

    fn constant_family(
        &self,
        at: Revision,
        library: &str,
        family: &Family,
        argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            Ok(constants::yields(&crate::constants::family(
                &wb.session,
                &family.tree,
                &family.header,
                &family.prefix,
                argument.map(|(f, p)| (f.function.as_str(), *p)),
            )))
        })
    }

    fn constant_headers(
        &self,
        at: Revision,
        library: &str,
        tree: &str,
        argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            Ok(constants::headers(&crate::constants::headers(
                &wb.session,
                tree,
                &argument.0.function,
                argument.1,
                None,
            )))
        })
    }

    fn arg_values(&self, at: Revision, function: &FunctionId) -> Result<Vec<ArgValues>, Refusal> {
        self.at(at)?;
        constants::arg_values(function, &self.reads_steps(function)?).map_err(unread)
    }

    fn project(&self, at: Revision) -> Result<Project, Refusal> {
        self.at(at)?;
        let root = self.root_path();
        let choices = crate::launch::choices(&root, &crate::launch::under(&root, "sets"));
        let (index, store) = {
            let mut held = self.held.borrow_mut();
            let index = held.site()?.index.clone();
            (index, project::store(held.store.as_deref()).ok())
        };
        let mut p = project::project(&self.root, &choices, &index, store);
        if let Some(fw) = &self.firmware {
            p.firmware = Some(fw.clone());
        }
        Ok(p)
    }

    fn configure(&mut self, c: Configure) -> Configured {
        self.at(c.against)?;
        let message = match &c.change {
            ProjectChange::Store { path } => {
                let store =
                    project::store(Some(Path::new(path))).map_err(|why| Refusal::Refused {
                        field: Some("store".into()),
                        why,
                    })?;
                let n = store.groups.len();
                self.held.borrow_mut().store = Some(PathBuf::from(path));
                format!("the store at {path}: {n} group(s)")
            }
            ProjectChange::Firmware { platform, firmware } => {
                let p = self.project(c.against)?;
                if *platform != p.platform || !p.firmwares.iter().any(|f| f.id == *firmware) {
                    return Err(Refusal::Refused {
                        field: Some("firmware".into()),
                        why: format!("the store holds no {platform} {firmware}"),
                    });
                }
                self.firmware = Some(firmware.clone());
                format!("reading {platform} {firmware}")
            }
        };
        let edits = self.edits_of(&self.library)?;
        self.history.edited(edits.clone(), edits, message.clone());
        self.applied(message)
    }

    fn pages_of(&self, at: Revision, function: &FunctionId) -> Result<FunctionPages, Refusal> {
        self.at(at)?;
        // Its page is written under the name it is shown by, in whichever library it is: names/'s,
        // else ps4libdoc's (ATL-6).
        let name = self.shown_name(function);
        let manual = self
            .root_path()
            .join(format!("man/man3/{name}.3"))
            .is_file()
            .then(|| PageId {
                name: name.clone(),
                section: "3".into(),
            });
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let freebsd = self
            .on_function(lib, nid, |wb| {
                let Some(m) = wb.carry(nid, MAN_WIDTH).matched else {
                    return Ok(None);
                };
                let tail = format!("/{}.{}", m.name, m.section);
                Ok(wb
                    .freebsd_pages(nid, MAN_WIDTH)
                    .iter()
                    .find(|p| p.manual.page.ends_with(&tail))
                    .filter(|p| p.manual.source.is_ok())
                    .map(|_| PageId {
                        name: m.name.clone(),
                        section: m.section.clone(),
                    }))
            })
            .unwrap_or(None);
        Ok(FunctionPages {
            function: function.clone(),
            manual,
            freebsd,
        })
    }

    fn history(&self, at: Revision) -> Result<History, Refusal> {
        self.at(at)?;
        Ok(self.history.summary())
    }

    fn listing(&self, at: Revision, function: &FunctionId) -> Result<Listing, Refusal> {
        self.at(at)?;
        let lines = self.on_shown(&function.library, &function.function, |wb, shown| {
            wb.code_lines(shown).map_err(refused)
        })?;
        Ok(code::listing(function, &lines, self.banner(function)))
    }

    fn listing_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        let f = &call.function;
        let card = self.on_shown(&f.library, &f.function, |wb, shown| {
            wb.card(shown, CardFrom::Listing(call.line))
                .map_err(refused)
        })?;
        Ok(code::card(&card))
    }

    fn listing_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        let m = self.menu_value(CodeView::Listing, token)?;
        let f = &token.function;
        code::menu(f, &m, |t| self.reading_pick(f, t))
            .map(|(m, _)| m)
            .map_err(unread)
    }

    fn follow(
        &self,
        at: Revision,
        view: View,
        call: &CallAt,
    ) -> Result<atlas_api::Followed, Refusal> {
        self.at(at)?;
        let f = &call.function;
        let place = self.on_shown(&f.library, &f.function, |wb, shown| {
            match view {
                View::C => wb.follow_c(shown, call.line, call.call),
                View::Listing => wb.follow(shown, call.line),
            }
            .map_err(refused)
        })?;
        Ok(code::followed(place))
    }

    fn trial(&self, at: Revision, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        self.at(at)?;
        let c = self.c_of(&ask.local.function)?;
        let (i, j, _) = code::token_of(&c, &ask.local).ok_or_else(|| {
            missing(format!(
                "no token of the C is the local {}",
                ask.local.storage.words()
            ))
        })?;
        let f = &ask.local.function;
        let parts = vec![
            (crate::Part::Name, ask.name.clone()),
            (crate::Part::Type, ask.ty.clone()),
        ];
        let p = self.on_shown(&f.library, &f.function, |wb, shown| {
            wb.trial_local(shown, (i, j), &parts).map_err(refused)
        })?;
        code::function_c(f, &p).map(|c| c.lines).map_err(unread)
    }

    fn global_proposal(&self, at: Revision, token: &TokenAt) -> Result<GlobalProposal, Refusal> {
        self.at(at)?;
        let f = &token.function;
        let g = self.on(&f.library, |wb| {
            let shown = show(wb, &f.library, &f.function)?;
            wb.global_target(&shown, token.line, token.token)
                .map_err(refused)
        })?;
        let source = self
            .reading_pick(f, &Target::GlobalSource { at: g.start })
            .ok()
            .map(|pick| SourceLine {
                label: pick.words(),
                pick,
            });
        Ok(code::global(&g, source))
    }

    fn command(&mut self, command: Command) -> Result<Applied, Refusal> {
        self.at(command.against)?;
        match &command.edit {
            Edit::Undo => {
                let (edits, message, _) = self.history.undo(command.against)?;
                self.restore(edits)?;
                return self.applied(message);
            }
            Edit::Redo => {
                let (edits, message, _) = self.history.redo(command.against)?;
                self.restore(edits)?;
                return self.applied(message);
            }
            Edit::Save { confirmed } => {
                let paths: Vec<PathBuf> = confirmed.iter().map(PathBuf::from).collect();
                let saved = {
                    let mut held = self.held.borrow_mut();
                    let wb = held
                        .workbench
                        .as_mut()
                        .ok_or_else(|| refused("no library is open: nothing to save"))?;
                    wb.save(&paths)
                };
                self.held.borrow_mut().site = None;
                if !saved.changed_on_disk.is_empty() {
                    // The files refused: what a front end offers to overwrite.
                    return Err(refused(saved.message));
                }
                self.history.saved();
                return self.applied(saved.message);
            }
            Edit::Discard => {
                let discarded = {
                    let mut held = self.held.borrow_mut();
                    let wb = held
                        .workbench
                        .as_mut()
                        .ok_or_else(|| refused("no library is open: nothing to discard"))?;
                    wb.discard().map_err(refused)
                }?;
                self.history.discarded();
                return self.applied(discarded.message);
            }
            _ => {}
        }
        let reqs = self.requests(&command.edit)?;
        let library = match reqs.first() {
            Some(r) => r.library().to_string(),
            None => return Err(refused("an edit of nothing")),
        };
        let before = self.edits_of(&library)?;
        let mut messages = Vec::new();
        for r in &reqs {
            match self.run(r) {
                Ok(m) => messages.push(m),
                Err(refused) => {
                    self.restore(before)?;
                    return Err(refused);
                }
            }
        }
        let after = self.edits_of(&library)?;
        let message = messages.join(" · ");
        self.history.edited(before, after, message.clone());
        self.applied(message)
    }
}

impl App {
    /// The steps of `f`, from its progress entry and its findings.
    fn reads_steps(&self, f: &FunctionId) -> Result<crate::steps::Steps, Refusal> {
        let nid = f.function.as_str();
        self.on_function(&f.library, nid, |wb| {
            let marks = wb.marks();
            let findings = wb.findings(nid);
            Ok(crate::steps::of(
                &wb.session,
                nid,
                marks.function_progress(nid),
                &findings,
            ))
        })
    }
}
