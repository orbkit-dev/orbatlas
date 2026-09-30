//! The Atlas trait over the session (ATL-5.10b): every query of atlas-api answered from the
//! workbench, every command applied to it by identity against a revision.
//!
//! The session's views are asked as ps4-abi's serve asked them ([`views`], carried from abi-serve)
//! and their serialised answers translated into atlas-api's types ([`from_serve`], [`shapes`],
//! [`function`], [`code`], moved from xtask's recorders, which translated a live serve's the same
//! way). A command is one or more of those views' edits, as serve took them, and the first refused
//! is its answer, the edit taken back whole. Undo and Redo go through [`crate::history`] over the
//! library's edits ([`crate::Session::edits`]).

pub mod code;
pub mod from_serve;
pub mod function;
pub mod shapes;
pub mod state;
pub mod views;

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use atlas_api::{
    Applied, ArgValues, Atlas, BindTarget, CallAt, CallCard, CarrySection, CarryView, CheckAsk,
    Checked, CodeLine, Command, Configure, Configured, ConstantList, ConstantSet, CustomizeForm,
    Declaration, Edit, EvidenceBlock, Family, FamilyYield, FillIn, FormFor, FunctionC, FunctionId,
    FunctionList, FunctionPages, GlobalProposal, HeaderProposal, History, Layout, Layouts,
    ListGroup, ListQuery, ListRow, Listing, LocalId, ManualPage, PageId, Part, Project,
    ProjectChange, Proposals, Range, Refusal, Revision, Source, SourceForm, SourceLine, StepAt,
    StepList, Steps, Storage, TokenAt, TokenMenu, TrialAsk, Versions, View,
};
use serde_json::{json, Map, Value};

use crate::launch::Inputs;
use crate::workbench::{CardFrom, CodeView, SourceWith, Target, Workbench};
use crate::Edits;
use state::State;
use views::{Answer, Refused};

/// The application: one project's session behind the Atlas trait.
pub struct App {
    state: RefCell<State>,
    history: crate::history::History<Edits>,
    /// The library a query names none of is asked of: the one opened first.
    library: String,
    /// The project's directory as the launcher shows it.
    root: String,
    /// The firmware picked in the settings, where one is.
    firmware: Option<String>,
}

/// A view's refusal as atlas-api's: 404 is what it names not existing; anything else refused,
/// on the field its body names where it names one.
fn refusal(r: Refused) -> Refusal {
    match r.status {
        404 => Refusal::NotFound { why: r.why },
        _ => Refusal::Refused {
            field: r
                .also
                .as_ref()
                .and_then(|a| a["field"].as_str())
                .map(String::from),
            why: r.why,
        },
    }
}

/// A translation that failed: what the view answered is not what atlas-api's type reads.
fn unread(why: String) -> Refusal {
    Refusal::NotFound { why }
}

fn words(p: Part) -> &'static str {
    match p {
        Part::Name => "name",
        Part::Type => "type",
    }
}

/// A source as serve takes it in a request's body: its pick.
fn pick_json(source: &Source) -> Value {
    serde_json::to_value(source).unwrap_or(Value::Null)
}

fn pick_map(source: &Source) -> Map<String, Value> {
    pick_json(source).as_object().cloned().unwrap_or_default()
}

/// A source as a person types it on the line a commit asks for next (names/'s words).
fn typed_words(source: &Source) -> String {
    match source {
        Source::Measurement { fact } => format!("measurement {fact}"),
        other => other.words(),
    }
}

pub fn storage_json(s: &Storage) -> Value {
    match s {
        Storage::Register { register, at } => json!({"register": register, "at": at}),
        Storage::Stack { offset } => json!({"stack": offset}),
    }
}

fn target_of(v: Value) -> Result<Target, Refusal> {
    serde_json::from_value(v).map_err(|e| Refusal::Refused {
        field: None,
        why: format!("a target serve does not take: {e}"),
    })
}

fn carry_slug(s: CarrySection) -> &'static str {
    match s {
        CarrySection::Description => "description",
        CarrySection::ReturnValues => "return-values",
        CarrySection::Errors => "errors",
    }
}

/// The library a layout key names, and the function it is an argument of.
fn layout_library(key: &str) -> Result<FunctionId, Refusal> {
    function::layout_function(key).ok_or_else(|| Refusal::NotFound {
        why: format!("{key} is no layout key <library>:<nid>:arg<n>"),
    })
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

/// One of serve's edits: the view it calls, and the field of the command a refusal with no field
/// of its own is about.
enum Req {
    Commit {
        lib: String,
        nid: String,
        target: Value,
        text: String,
        field: Option<&'static str>,
    },
    /// A commit of a layout's line, and the source for the line it asks next.
    LayoutCommit {
        lib: String,
        key: String,
        target: Value,
        text: String,
        source: Option<Source>,
        field: Option<&'static str>,
    },
    Sourced {
        lib: String,
        nid: String,
        target: Value,
        text: String,
        source: Source,
        also: Vec<String>,
        field: &'static str,
    },
    Annotate {
        lib: String,
        nid: String,
        target: Value,
        text: String,
        source: Source,
        field: Option<&'static str>,
    },
    Local {
        lib: String,
        nid: String,
        at: (usize, usize),
        text: String,
        source: Source,
    },
    Label {
        lib: String,
        nid: String,
        from: views::LabelFrom,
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
        body: Value,
        field: Option<&'static str>,
    },
}

impl Req {
    fn field(&self) -> Option<&'static str> {
        match self {
            Req::Commit { field, .. }
            | Req::LayoutCommit { field, .. }
            | Req::Annotate { field, .. }
            | Req::Constant { field, .. } => *field,
            Req::Sourced { field, .. } => Some(field),
            Req::Local { .. } => Some("name"),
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
            | Req::Local { lib, .. }
            | Req::Label { lib, .. }
            | Req::Split { lib, .. }
            | Req::Merge { lib, .. }
            | Req::TakeName { lib, .. }
            | Req::TakeType { lib, .. }
            | Req::Carry { lib, .. }
            | Req::Paragraph { lib, .. }
            | Req::Ready { lib, .. }
            | Req::Constant { lib, .. } => lib,
        }
    }
}

/// serve's refusal field in atlas-api's words: a pick's field is the command's `source`, and a
/// refusal of serve's text, or with no field, is about the field the request writes.
fn field_of(serve_field: Option<&str>, req_field: Option<&'static str>) -> Option<String> {
    match serve_field {
        Some("kind" | "at" | "line" | "run" | "commit" | "file" | "image" | "chain" | "fact")
        | Some("also") => Some("source".into()),
        Some("text") | None => req_field.map(String::from),
        Some(other) => Some(other.into()),
    }
}

/// An edit's answer in words, as serve's page shows it.
fn message_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "done".into(),
        v => v["message"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| v.to_string()),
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
        let mut state = State::new(inputs, store);
        state.workbench(library).map_err(|r| r.why)?;
        Ok(App {
            state: RefCell::new(state),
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
    fn on(&self, lib: &str, f: impl FnOnce(&mut Workbench) -> Answer) -> Result<Value, Refusal> {
        let mut state = self.state.borrow_mut();
        state.workbench(lib).and_then(f).map_err(refusal)
    }

    /// `f` over the workbench for the code of `lib`, which may be a library nothing measures.
    fn on_code(
        &self,
        lib: &str,
        f: impl FnOnce(&mut Workbench) -> Answer,
    ) -> Result<Value, Refusal> {
        let mut state = self.state.borrow_mut();
        state.code_workbench(lib).and_then(f).map_err(refusal)
    }

    fn root_path(&self) -> PathBuf {
        self.state.borrow().root().to_path_buf()
    }

    /// Every function of `lib`, by its NID, and its name where it has one.
    fn rows(&self, lib: &str) -> Vec<(FunctionId, String)> {
        let Ok(v) = self.on(lib, |wb| {
            views::functions(wb, lib, crate::marks::View::All, "")
        }) else {
            return Vec::new();
        };
        v["rows"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter_map(|r| {
                        let nid = r["nid"].as_str()?;
                        Some((
                            FunctionId {
                                library: lib.into(),
                                function: nid.into(),
                            },
                            r["name"].as_str().unwrap_or(nid).to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The pick the source form offers first for a line of annotations/: the reading of the image
    /// shown at the line's address.
    fn reading_pick(&self, f: &FunctionId, target: &Value) -> Result<Source, String> {
        let t = target_of(target.clone()).map_err(|r| r.to_string())?;
        let form = self
            .on_code(&f.library, |wb| {
                views::annotation_source_form(wb, &f.library, &f.function, t)
            })
            .map_err(|r| r.to_string())?;
        let kind = form["kinds"]
            .as_array()
            .and_then(|k| k.iter().find(|k| k["kind"] == "reading"))
            .ok_or("the form offers no reading")?;
        let level = &kind["level"];
        let picked = level["picked"].as_u64().unwrap_or(0) as usize;
        let set = &level["choices"][picked]["set"];
        match (set["image"].as_str(), set["at"].as_str()) {
            (Some(image), Some(at)) => Ok(Source::Reading {
                image: image.into(),
                at: at.into(),
            }),
            _ => Err("the reading picked names no image and address".into()),
        }
    }

    /// The C of `f` as serve answers it, with the banner of a library nothing measures.
    fn c_of(&self, f: &FunctionId) -> Result<FunctionC, Refusal> {
        let v = self.on_code(&f.library, |wb| views::c(wb, &f.library, &f.function))?;
        let mut c = from_serve::function_c(f, &v).map_err(unread)?;
        if let Ok(u) = self.on_code(&f.library, |wb| {
            views::unmeasured(wb, &f.library, &f.function)
        }) {
            c.banner = u["banner"].as_str().map(String::from);
        }
        Ok(c)
    }

    /// Token `token` of line `line` of the C: what its menu answers.
    fn menu_value(&self, view: CodeView, t: &TokenAt) -> Result<Value, Refusal> {
        let f = &t.function;
        self.on_code(&f.library, |wb| {
            views::token_menu(wb, &f.library, &f.function, view, (t.line, t.token))
        })
    }

    /// The first token of the C that is `local`, and what its menu answers.
    fn local_menu(&self, local: &LocalId) -> Result<(FunctionC, (usize, usize), Value), Refusal> {
        let c = self.c_of(&local.function)?;
        let (i, j, _) = code::token_of(&c, local).ok_or_else(|| Refusal::NotFound {
            why: format!(
                "no token of the C of {} is the local {}",
                local.function.function,
                local.storage.words()
            ),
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

    /// Everything serve answers of one function that its views are drawn from, read once.
    fn reads(&self, f: &FunctionId) -> function::Reads {
        let (lib, nid) = (f.library.as_str(), f.function.as_str());
        let ask = |g: &dyn Fn(&mut Workbench) -> Answer| self.on(lib, |wb| g(wb));
        function::Reads {
            steps: ask(&|wb| views::steps(wb, lib, nid)),
            parameters: ask(&|wb| views::parameters(wb, lib, nid)),
            declaration: ask(&|wb| views::declaration(wb, lib, nid)),
            findings: ask(&|wb| views::findings(wb, lib, nid)),
            callers: ask(&|wb| views::callers(wb, lib, nid)),
            progress: ask(&|wb| views::progress(wb, lib, nid)),
            see_also: ask(&|wb| views::see_also(wb, lib, nid)),
            freebsd: ask(&|wb| views::freebsd(wb, lib, nid)),
            arity: ask(&|wb| views::arity(wb, lib, nid)),
            carry: ask(&|wb| views::freebsd_page(wb, lib, nid)),
        }
    }

    /// The line of annotations/ a form or a check of `of` asks about, and the function it is
    /// asked on, for the subjects that are one.
    fn annotation_of(&self, of: &FormFor) -> Result<Option<(FunctionId, Target)>, Refusal> {
        if let FormFor::Local { local, part } = of {
            // A local by its storage in the function at its address: one a token names, or one
            // value of a merged variable, which no token names alone.
            let c = self.c_of(&local.function)?;
            let t = json!({"kind": "local_source", "function": c.address,
                           "storage": storage_json(&local.storage), "part": words(*part)});
            return Ok(Some((local.function.clone(), target_of(t)?)));
        }
        let on = match of {
            FormFor::Label { function, .. }
            | FormFor::Global { function, .. }
            | FormFor::GlobalField { function, .. } => function.clone(),
            _ => return Ok(None),
        };
        match function::annotation_target(of, None) {
            Some(t) => Ok(Some((on, target_of(t)?))),
            None => Ok(None),
        }
    }

    /// The function and the part serve's function source form is asked with for `of`, where it
    /// is: an API structure's name and a field's name are the structure's of the function it is
    /// an argument of, a field's type a type.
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
            other => {
                return Err(Refusal::NotFound {
                    why: format!("no source form of {}", other.words()),
                })
            }
        })
    }

    fn form_value(&self, of: &FormFor) -> Result<Value, Refusal> {
        if let Some((f, t)) = self.annotation_of(of)? {
            return self.on_code(&f.library, |wb| {
                views::annotation_source_form(wb, &f.library, &f.function, t)
            });
        }
        if let FormFor::ConstantValue { library, set } | FormFor::Binding { library, set } = of {
            let part = if matches!(of, FormFor::Binding { .. }) {
                "binding"
            } else {
                "value"
            };
            return self.on(library, |wb| {
                views::constant_source_form(wb, library, set, part)
            });
        }
        let (f, part) = Self::part_of(of)?;
        self.on(&f.library, |wb| {
            views::source_form(wb, &f.library, &f.function, &part, None)
        })
    }

    /// The source line a step list offers first: its subject's form's first pick.
    fn offered_for(&self, of: FormFor) -> Vec<SourceLine> {
        match self.form_value(&of) {
            Ok(v) => offered(&function::form_of(&of, &v)),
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
        let v = self.on(lib, |wb| views::layout_view_of(wb, lib, key))?;
        shapes::layout(key, name, &v).map_err(unread)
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
        let state = self.state.borrow();
        let settings = match &state.inputs.settings {
            Some(s) => s.clone(),
            None => crate::settings::current()
                .map_err(|why| Refusal::NotFound { why })?
                .clone(),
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
        let mut state = self.state.borrow_mut();
        let library = self.library.clone();
        let wb = state.workbench(&library).ok()?;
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

    /// The edits of serve `edit` is, in order; refused where what it names is not there.
    fn requests(&self, edit: &Edit) -> Result<Vec<Req>, Refusal> {
        let f_of = |f: &FunctionId| (f.library.clone(), f.function.clone());
        Ok(match edit {
            Edit::FunctionName { function, name } => {
                let (lib, nid) = f_of(function);
                vec![Req::Commit {
                    lib,
                    nid,
                    target: json!({"kind": "function_name"}),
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
                    target: json!({"kind": "param", "index": index, "part": words(*part)}),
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
                        target: json!({"kind": "returns"}),
                        text: ty.clone(),
                        field: Some("ty"),
                    },
                    Req::Sourced {
                        lib,
                        nid,
                        target: json!({"kind": "source", "what": "function", "part": "returns"}),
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
                    target: match param {
                        None => json!({"kind": "doc"}),
                        Some(i) => json!({"kind": "doc", "param": i}),
                    },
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
                    target: json!({"kind": "error"}),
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
                        target: json!({"kind": "freebsd_page"}),
                        text: format!("{}({})", page.name, page.section),
                        field: Some("page"),
                    },
                    Req::Sourced {
                        lib,
                        nid,
                        target: json!({"kind": "source", "what": "function",
                                       "part": "freebsd_page"}),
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
                    target: json!({"kind": "arity"}),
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
                    return Err(Refusal::Refused {
                        field: None,
                        why: format!(
                            "{} is {} already",
                            carry_slug(*section),
                            if *carried { "carried" } else { "not carried" }
                        ),
                    });
                }
                let (lib, nid) = f_of(function);
                vec![Req::Carry {
                    lib,
                    nid,
                    slug: carry_slug(*section),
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
                    return Err(Refusal::Refused {
                        field: None,
                        why: format!(
                            "paragraph {paragraph} is {} already",
                            if *ticked { "ticked" } else { "not ticked" }
                        ),
                    });
                }
                let (lib, nid) = f_of(function);
                vec![Req::Paragraph {
                    lib,
                    nid,
                    slug: carry_slug(*section),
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
                        target: json!({"kind": "structure_name"}),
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
                        target: json!({"kind": "field", "index": index, "part": words(*part)}),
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
                let (lib, nid) = f_of(&c.local.function);
                let target = |part: &str| {
                    json!({"kind": "local", "function": address,
                           "storage": storage_json(&c.local.storage), "part": part})
                };
                let mut reqs = vec![Req::Annotate {
                    lib: lib.clone(),
                    nid: nid.clone(),
                    target: target("name"),
                    text: c.name.clone(),
                    source: c.source.clone(),
                    field: Some("name"),
                }];
                if c.ty != form.ty || c.array != form.array {
                    reqs.push(Req::Annotate {
                        lib,
                        nid,
                        target: target("type"),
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
                    .ok_or_else(|| Refusal::NotFound {
                        why: format!("no value of a merged variable is {}", storage.words()),
                    })?;
                let (lib, nid) = f_of(function);
                vec![Req::Local {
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
                    target: json!({"kind": "structure", "size": size}),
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
                    Some(i) => views::LabelFrom::C(i),
                    None if *address == c.address => views::LabelFrom::Shown,
                    None => {
                        return Err(Refusal::NotFound {
                            why: format!(
                                "the C of {} calls no {callee}, and is not at {address:#x}",
                                function.function
                            ),
                        })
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
                    target: json!({"kind": "global", "at": at, "size": size}),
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
                    target: json!({"kind": "global_scalar", "at": at, "size": size,
                                   "part": words(*part)}),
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
                    target: json!({"kind": "global_field", "at": at, "offset": offset,
                                   "size": size, "part": words(*part)}),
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
                json!({"edit": "value", "value": value, "name": name,
                       "source": pick_json(source)}),
                None,
            )],
            Edit::ConstantNew { library, set, kind } => {
                vec![self.constant(library, set, json!({"edit": "new", "kind": kind}), None)]
            }
            Edit::ConstantKind { library, set, kind } => {
                vec![self.constant(library, set, json!({"edit": "kind", "kind": kind}), None)]
            }
            Edit::ConstantFrom { library, set, from } => {
                let body = match from {
                    Some(f) => json!({"edit": "from", "tree": f.tree, "header": f.header,
                                      "prefix": f.prefix}),
                    None => json!({"edit": "from"}),
                };
                vec![self.constant(library, set, body, Some("prefix"))]
            }
            Edit::ConstantRemoveValue {
                library,
                set,
                value,
            } => vec![self.constant(
                library,
                set,
                json!({"edit": "remove-value", "value": value}),
                None,
            )],
            Edit::ConstantBind {
                library,
                set,
                target,
                source,
            } => {
                let mut body = self.bind_target(target);
                body["edit"] = json!("bind");
                body["source"] = pick_json(source);
                vec![self.constant(library, set, body, None)]
            }
            Edit::ConstantUnbind {
                library,
                set,
                target,
            } => {
                let mut body = self.bind_target(target);
                body["edit"] = json!("unbind");
                vec![self.constant(library, set, body, None)]
            }
            Edit::ConstantRemove { library, set } => {
                vec![self.constant(library, set, json!({"edit": "remove"}), None)]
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
                    target: json!({"kind": "see_also"}),
                    text: page.clone(),
                    field: Some("page"),
                }]
            }
            Edit::Ready { function, ready } => {
                let (lib, nid) = f_of(function);
                let p = self.on(&lib, |wb| views::parameters(wb, &lib, &nid))?;
                if p["head"]["ready"].as_bool().unwrap_or(false) == *ready {
                    return Err(Refusal::Refused {
                        field: None,
                        why: format!(
                            "{} is {} already",
                            function.function,
                            if *ready { "ready" } else { "not ready" }
                        ),
                    });
                }
                vec![Req::Ready { lib, nid }]
            }
            Edit::Save { .. } | Edit::Undo | Edit::Redo | Edit::Discard => Vec::new(),
        })
    }

    fn constant(&self, library: &str, set: &str, body: Value, field: Option<&'static str>) -> Req {
        Req::Constant {
            lib: library.into(),
            set: set.into(),
            body,
            field,
        }
    }

    /// What a binding names, as serve's body names it: a function by its name.
    fn bind_target(&self, t: &BindTarget) -> Value {
        match t {
            BindTarget::Type { ty } => json!({ "type": ty }),
            BindTarget::Param { function, param } => {
                json!({"function": self.name_of(function), "param": param})
            }
            BindTarget::Returns { function } => {
                json!({"function": self.name_of(function), "returns": true})
            }
            BindTarget::Field { structure, offset } => {
                json!({"structure": structure, "field": offset})
            }
            BindTarget::LibcParam { function, param } => {
                json!({"function": function, "param": param})
            }
        }
    }

    fn see_also_listed(&self, f: &FunctionId) -> Result<Vec<String>, Refusal> {
        let (lib, nid) = (f.library.as_str(), f.function.as_str());
        let p = self.on(lib, |wb| views::parameters(wb, lib, nid))?;
        Ok(p["head"]["see_also"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// One of serve's edits, made: its answer, or its refusal.
    fn run(&self, req: &Req) -> Result<Value, Refusal> {
        let answer = match req {
            Req::Commit {
                lib,
                nid,
                target,
                text,
                ..
            } => {
                let t = target_of(target.clone())?;
                self.on(lib, |wb| views::commit(wb, lib, nid, t, text))
            }
            Req::LayoutCommit {
                lib,
                key,
                target,
                text,
                source,
                ..
            } => {
                let t = target_of(target.clone())?;
                let first = self.on(lib, |wb| views::layout_commit(wb, lib, key, t, text))?;
                match (first["then"][0].as_object(), source) {
                    (Some(then), Some(source)) => {
                        let t = target_of(Value::Object(then.clone()))?;
                        let words = typed_words(source);
                        self.on(lib, |wb| views::layout_commit(wb, lib, key, t, &words))
                    }
                    _ => Ok(first),
                }
            }
            Req::Sourced {
                lib,
                nid,
                target,
                text,
                source,
                also,
                ..
            } => {
                let t = target_of(target.clone())?;
                let pick = pick_map(source);
                self.on(lib, |wb| views::sourced(wb, lib, nid, t, text, &pick, also))
            }
            Req::Annotate {
                lib,
                nid,
                target,
                text,
                source,
                ..
            } => {
                let t = target_of(target.clone())?;
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| views::annotate(wb, lib, nid, t, text, &with))
            }
            Req::Local {
                lib,
                nid,
                at,
                text,
                source,
            } => {
                let with = SourceWith::Pick(pick_map(source));
                self.on(lib, |wb| {
                    views::local(
                        wb,
                        lib,
                        nid,
                        *at,
                        (crate::Part::Name, text.clone(), true, with),
                    )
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
                let from = match from {
                    views::LabelFrom::C(i) => views::LabelFrom::C(*i),
                    views::LabelFrom::Listing(i) => views::LabelFrom::Listing(*i),
                    views::LabelFrom::Shown => views::LabelFrom::Shown,
                };
                self.on(lib, |wb| views::label(wb, lib, nid, from, text, &with))
            }
            Req::Split { lib, key, at } => self.on(lib, |wb| views::split(wb, lib, key, *at)),
            Req::Merge { lib, key, index } => self.on(lib, |wb| views::merge(wb, lib, key, *index)),
            Req::TakeName {
                lib,
                key,
                field,
                rank,
            } => self.on(lib, |wb| views::take_name(wb, lib, key, *field, *rank)),
            Req::TakeType {
                lib,
                key,
                index,
                rank,
            } => self.on(lib, |wb| views::take_type(wb, lib, key, *index, *rank)),
            Req::Carry { lib, nid, slug } => self.on(lib, |wb| views::carry(wb, lib, nid, slug)),
            Req::Paragraph { lib, nid, slug, id } => {
                self.on(lib, |wb| views::carry_paragraph(wb, lib, nid, slug, id))
            }
            Req::Ready { lib, nid } => self.on(lib, |wb| views::ready(wb, lib, nid)),
            Req::Constant { lib, set, body, .. } => {
                self.on(lib, |wb| views::constant_edit(wb, lib, set, body))
            }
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
        let mut state = self.state.borrow_mut();
        let wb = state.workbench(library).map_err(refusal)?;
        Ok(wb.session.edits())
    }

    fn restore(&self, edits: Edits) -> Result<(), Refusal> {
        let mut state = self.state.borrow_mut();
        let wb = state.workbench(edits.library()).map_err(refusal)?;
        wb.session
            .restore_edits(edits)
            .map_err(|why| Refusal::Refused { field: None, why })
    }

    fn applied(&self, message: String) -> Result<Applied, Refusal> {
        Ok(Applied {
            revision: self.history.revision(),
            message,
        })
    }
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
        let v = self.on_code(&f.library, |wb| {
            views::card(
                wb,
                &f.library,
                &f.function,
                CardFrom::C {
                    line: call.line,
                    call: call.call,
                },
            )
        })?;
        from_serve::card(&v).map_err(unread)
    }

    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        let v = self.menu_value(CodeView::C, token)?;
        let f = &token.function;
        from_serve::menu(f, &v, |t| self.reading_pick(f, t))
            .map(|(m, _)| m)
            .map_err(unread)
    }

    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal> {
        self.at(at)?;
        let (_, _, m) = self.local_menu(local)?;
        let f = &local.function;
        let (_, form) = from_serve::menu(f, &m, |t| self.reading_pick(f, t)).map_err(unread)?;
        form.ok_or_else(|| Refusal::NotFound {
            why: format!("the local {} has no form", local.storage.words()),
        })
    }

    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal> {
        self.at(at)?;
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let v = self.on(lib, |wb| views::steps(wb, lib, nid))?;
        from_serve::steps(function, &v).map_err(unread)
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal> {
        self.at(at)?;
        let (mandoc, version) = self.mandoc()?;
        let file = format!("man/man{}/{}.{}", page.section, page.name, page.section);
        if let Ok(mdoc) = std::fs::read_to_string(self.root_path().join(&file)) {
            return Ok(ManualPage {
                page: page.clone(),
                from: format!("{file}, mandoc {version} -T markdown"),
                markdown: shapes::markdown_of(&mandoc, &mdoc).map_err(unread)?,
            });
        }
        let (label, path, mdoc) = self.freebsd_page(page).ok_or_else(|| Refusal::NotFound {
            why: format!("no page {}({})", page.name, page.section),
        })?;
        Ok(ManualPage {
            page: page.clone(),
            from: format!("{label} {path}, mandoc {version} -T markdown"),
            markdown: shapes::markdown_of(&mandoc, &mdoc).map_err(unread)?,
        })
    }

    fn versions(&self, at: Revision, library: &str) -> Result<Versions, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| views::versions(wb, library, None))?;
        from_serve::versions(library, &v).map_err(unread)
    }

    fn layouts(&self, at: Revision, library: &str) -> Result<Layouts, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| {
            views::layouts(wb, library, crate::layouts::LayoutView::All, "")
        })?;
        shapes::layouts(&v).map_err(unread)
    }

    fn layout(&self, at: Revision, key: &str) -> Result<Layout, Refusal> {
        self.at(at)?;
        Ok(self.layout_findings(key)?.0)
    }

    fn layout_steps(&self, at: Revision, key: &str) -> Result<StepList, Refusal> {
        self.at(at)?;
        let (_, findings) = self.layout_findings(key)?;
        let lib = layout_library(key)?.library;
        let v = self.on(&lib, |wb| views::layout_steps(wb, &lib, key))?;
        let sources = self.offered_for(FormFor::Structure { layout: key.into() });
        shapes::step_list(&v, &findings, sources).map_err(unread)
    }

    fn layout_proposals(
        &self,
        at: Revision,
        key: &str,
        field: Option<usize>,
    ) -> Result<Proposals, Refusal> {
        self.at(at)?;
        let lib = layout_library(key)?.library;
        let names = self.on(&lib, |wb| views::names(wb, &lib, key, field))?;
        let types = match field {
            Some(i) => Some(self.on(&lib, |wb| views::types(wb, &lib, key, i))?),
            None => None,
        };
        shapes::proposals(&names, types.as_ref()).map_err(unread)
    }

    fn module_state(&self, at: Revision, library: &str) -> Result<Vec<Range>, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| views::module_state(wb, library))?;
        shapes::ranges(&v).map_err(unread)
    }

    fn range_steps(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<StepList, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| views::range_steps(wb, library, start, end))?;
        let sources = match self.rows(library).into_iter().next() {
            Some((f, _)) => self
                .reading_pick(&f, &json!({"kind": "global_source", "at": start}))
                .map(|pick| SourceLine {
                    label: pick.words(),
                    pick,
                })
                .into_iter()
                .collect(),
            None => Vec::new(),
        };
        shapes::step_list(&v, &[], sources).map_err(unread)
    }

    fn function_list(&self, at: Revision, q: &ListQuery) -> Result<FunctionList, Refusal> {
        self.at(at)?;
        let root = self.root_path();
        let sets = crate::launch::choices(&root, &crate::launch::under(&root, "sets")).sets;
        let lib = q.library.as_str();
        let view = views::view(q.view.words()).map_err(refusal)?;
        let body = self.on(lib, |wb| views::functions(wb, lib, view, &q.search))?;
        // A set narrows the list to its members, as serve's page narrows it.
        let members: Option<Vec<String>> = match &q.set {
            None => None,
            Some(set) => {
                let s = views::set(&root, set).map_err(refusal)?;
                Some(
                    s["members"]
                        .as_array()
                        .map(|m| {
                            m.iter()
                                .filter(|m| m[0].as_str() == Some(lib))
                                .filter_map(|m| m[1].as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                )
            }
        };
        let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let rows = body["rows"].as_array().cloned().unwrap_or_default();
        let mut groups: Vec<ListGroup> = Vec::new();
        for e in body["entries"].as_array().cloned().unwrap_or_default() {
            match e["kind"].as_str() {
                Some("group") => {
                    let g = s(&e["group"]);
                    groups.push(ListGroup {
                        label: g.replace('_', " "),
                        group: g,
                        rows: vec![],
                    });
                }
                Some("row") => {
                    let Some(row) = e["row"].as_u64().and_then(|i| rows.get(i as usize)) else {
                        continue;
                    };
                    let nid = s(&row["nid"]);
                    if members.as_ref().is_some_and(|m| !m.contains(&nid)) {
                        continue;
                    }
                    let name = row["name"]
                        .as_str()
                        .or(row["known"].as_str())
                        .unwrap_or(&nid)
                        .to_string();
                    if let Some(g) = groups.last_mut() {
                        g.rows.push(ListRow {
                            function: FunctionId {
                                library: q.library.clone(),
                                function: nid,
                            },
                            name,
                            named: row["name"].is_string(),
                            tag: row["tag"].as_str().map(String::from),
                            permille: row["permille"].as_u64().unwrap_or(0) as u32,
                            contradiction: row["contradiction"].as_bool().unwrap_or(false),
                        });
                    }
                }
                _ => {}
            }
        }
        Ok(FunctionList {
            library: q.library.clone(),
            progress: s(&body["progress"]),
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
        let steps = reads.steps.clone()?;
        let s = steps["steps"]
            .get(step.step)
            .cloned()
            .ok_or_else(|| Refusal::NotFound {
                why: format!("no step {} of {}", step.step, step.function.function),
            })?;
        Ok(function::evidence(&s, &reads))
    }

    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal> {
        self.at(at)?;
        let reads = self.reads(&step.function);
        let steps = reads.steps.clone()?;
        let s = steps["steps"]
            .get(step.step)
            .cloned()
            .ok_or_else(|| Refusal::NotFound {
                why: format!("no step {} of {}", step.step, step.function.function),
            })?;
        let carry = reads
            .carry
            .clone()
            .map(|c| function::carry_view(&step.function, &c));
        function::fill_in(step, &s, &reads, carry.as_ref().ok())
    }

    fn carry(&self, at: Revision, function: &FunctionId) -> Result<CarryView, Refusal> {
        self.at(at)?;
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let v = self.on(lib, |wb| views::freebsd_page(wb, lib, nid))?;
        Ok(function::carry_view(function, &v))
    }

    fn source_form(&self, at: Revision, of: &FormFor) -> Result<SourceForm, Refusal> {
        self.at(at)?;
        let v = self.form_value(of)?;
        Ok(function::form_of(of, &v))
    }

    fn check_source(&self, at: Revision, ask: &CheckAsk) -> Result<Checked, Refusal> {
        self.at(at)?;
        let pick: Map<String, Value> = ask
            .pick
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        let of = &ask.of;
        let v = if let Some((f, t)) = self.annotation_of(of)? {
            self.on_code(&f.library, |wb| {
                views::annotation_source_check(wb, &f.library, &f.function, t, &pick)
            })?
        } else if let FormFor::ConstantValue { library, .. } | FormFor::Binding { library, .. } = of
        {
            let part = if matches!(of, FormFor::Binding { .. }) {
                "binding"
            } else {
                "value"
            };
            self.on(library, |wb| {
                views::constant_source_check(wb, library, part, &pick)
            })?
        } else {
            let (f, part) = Self::part_of(of)?;
            self.on(&f.library, |wb| {
                views::source_check(wb, &f.library, &f.function, &part, &ask.also, &pick)
            })?
        };
        function::checked_of(200, &v).unwrap_or_else(|| {
            Err(Refusal::NotFound {
                why: "no check".into(),
            })
        })
    }

    fn constants(&self, at: Revision, library: &str) -> Result<ConstantList, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| views::constants(wb, library))?;
        shapes::constants::list(&v).map_err(unread)
    }

    fn constant_set(&self, at: Revision, library: &str, set: &str) -> Result<ConstantSet, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| views::constant_set(wb, library, set))?;
        let mut sources = self.offered_for(FormFor::ConstantValue {
            library: library.into(),
            set: set.into(),
        });
        sources.extend(self.offered_for(FormFor::Binding {
            library: library.into(),
            set: set.into(),
        }));
        let nid_of = |name: &str| self.nid_of(library, name);
        shapes::constants::set(library, &v, &nid_of, sources).map_err(unread)
    }

    fn constant_family(
        &self,
        at: Revision,
        library: &str,
        family: &Family,
        argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| {
            views::constant_family(
                wb,
                library,
                &family.tree,
                &family.header,
                &family.prefix,
                argument.map(|(f, p)| (f.function.clone(), *p)),
            )
        })?;
        shapes::constants::yields(&v).map_err(unread)
    }

    fn constant_headers(
        &self,
        at: Revision,
        library: &str,
        tree: &str,
        argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| {
            views::constant_headers(wb, library, tree, &argument.0.function, argument.1, None)
        })?;
        shapes::constants::headers(&v).map_err(unread)
    }

    fn arg_values(&self, at: Revision, function: &FunctionId) -> Result<Vec<ArgValues>, Refusal> {
        self.at(at)?;
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let v = self.on(lib, |wb| views::steps(wb, lib, nid))?;
        shapes::constants::arg_values(function, &v).map_err(unread)
    }

    fn project(&self, at: Revision) -> Result<Project, Refusal> {
        self.at(at)?;
        let root = self.root_path();
        let choices = views::choices(&root).map_err(refusal)?;
        let (index, store) = {
            let mut state = self.state.borrow_mut();
            let index = state.site().and_then(views::index).map_err(refusal)?;
            (index, views::store(state.store.as_deref()).ok())
        };
        let store = store
            .map(|s| shapes::project::store(&s))
            .transpose()
            .map_err(unread)?;
        let mut p =
            shapes::project::project(&self.root, &choices, &index, store).map_err(unread)?;
        if let Some(fw) = &self.firmware {
            p.firmware = Some(fw.clone());
        }
        Ok(p)
    }

    fn configure(&mut self, c: Configure) -> Configured {
        self.at(c.against)?;
        let message = match &c.change {
            ProjectChange::Store { path } => {
                let groups = views::store(Some(Path::new(path))).map_err(|r| Refusal::Refused {
                    field: Some("store".into()),
                    why: r.why,
                })?;
                let n = groups["groups"].as_array().map_or(0, Vec::len);
                self.state.borrow_mut().store = Some(PathBuf::from(path));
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
        let name = self.name_of(function);
        let manual = self
            .root_path()
            .join(format!("man/man3/{name}.3"))
            .is_file()
            .then(|| PageId {
                name: name.clone(),
                section: "3".into(),
            });
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let matched = self
            .on(lib, |wb| views::freebsd_page(wb, lib, nid))
            .map(|v| v["matched"].clone())
            .unwrap_or(Value::Null);
        let freebsd = match (matched["name"].as_str(), matched["section"].as_str()) {
            (Some(n), Some(sec)) => {
                let tail = format!("/{n}.{sec}");
                let list = self
                    .on(lib, |wb| views::freebsd(wb, lib, nid))
                    .unwrap_or(Value::Null);
                list.as_array()
                    .into_iter()
                    .flatten()
                    .find(|p| p["page"].as_str().is_some_and(|x| x.ends_with(&tail)))
                    .filter(|p| p["source"]["Ok"].is_string())
                    .map(|_| PageId {
                        name: n.into(),
                        section: sec.into(),
                    })
            }
            _ => None,
        };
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
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let v = self.on_code(lib, |wb| views::code(wb, lib, nid))?;
        let banner = self
            .on_code(lib, |wb| views::unmeasured(wb, lib, nid))
            .ok()
            .and_then(|u| u["banner"].as_str().map(String::from));
        Ok(code::listing(function, &v, banner))
    }

    fn listing_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        let f = &call.function;
        let v = self.on_code(&f.library, |wb| {
            views::card(wb, &f.library, &f.function, CardFrom::Listing(call.line))
        })?;
        from_serve::card(&v).map_err(unread)
    }

    fn listing_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        let v = self.menu_value(CodeView::Listing, token)?;
        let f = &token.function;
        from_serve::menu(f, &v, |t| self.reading_pick(f, t))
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
        let from = match view {
            View::C => views::FollowFrom::C {
                line: call.line,
                call: call.call,
            },
            View::Listing => views::FollowFrom::Listing(call.line),
        };
        let v = self.on_code(&f.library, |wb| {
            views::follow(wb, &f.library, &f.function, from)
        })?;
        code::followed(200, &v)
    }

    fn trial(&self, at: Revision, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        self.at(at)?;
        let c = self.c_of(&ask.local.function)?;
        let (i, j, _) = code::token_of(&c, &ask.local).ok_or_else(|| Refusal::NotFound {
            why: format!(
                "no token of the C is the local {}",
                ask.local.storage.words()
            ),
        })?;
        let f = &ask.local.function;
        let parts = vec![
            (crate::Part::Name, ask.name.clone()),
            (crate::Part::Type, ask.ty.clone()),
        ];
        let v = self.on_code(&f.library, |wb| {
            views::c_trial(wb, &f.library, &f.function, (i, j), &parts)
        })?;
        from_serve::function_c(f, &v)
            .map(|c| c.lines)
            .map_err(unread)
    }

    fn global_proposal(&self, at: Revision, token: &TokenAt) -> Result<GlobalProposal, Refusal> {
        self.at(at)?;
        let f = &token.function;
        let g = self.on(&f.library, |wb| {
            views::global(wb, &f.library, &f.function, (token.line, token.token))
        })?;
        let start = g["start"].as_u64().unwrap_or(0);
        let source = self
            .reading_pick(f, &json!({"kind": "global_source", "at": start}))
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
                let v = {
                    let mut state = self.state.borrow_mut();
                    let wb = state.opened().ok_or_else(|| Refusal::Refused {
                        field: None,
                        why: "no library is open: nothing to save".into(),
                    })?;
                    views::save_edits(wb, &paths)
                };
                self.state.borrow_mut().forget_site();
                let v = v.map_err(|r| Refusal::Refused {
                    field: None,
                    why: r.why,
                })?;
                self.history.saved();
                return self.applied(message_of(&v));
            }
            Edit::Discard => {
                let v = {
                    let mut state = self.state.borrow_mut();
                    let wb = state.opened().ok_or_else(|| Refusal::Refused {
                        field: None,
                        why: "no library is open: nothing to discard".into(),
                    })?;
                    views::discard(wb)
                };
                let v = v.map_err(refusal)?;
                self.history.discarded();
                return self.applied(message_of(&v));
            }
            _ => {}
        }
        let reqs = self.requests(&command.edit)?;
        let library = match reqs.first() {
            Some(r) => r.library().to_string(),
            None => {
                return Err(Refusal::Refused {
                    field: None,
                    why: "an edit of nothing".into(),
                })
            }
        };
        let before = self.edits_of(&library)?;
        let mut messages = Vec::new();
        for r in &reqs {
            match self.run(r) {
                Ok(v) => messages.push(message_of(&v)),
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
