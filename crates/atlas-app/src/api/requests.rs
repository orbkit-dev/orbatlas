// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The edits atlas-api's commands ask, each as the workbench's requests ([`Req`]), and each
//! request run on the workbench.

use super::*;

/// One edit of the workbench's: what it changes, and the field of the command a refusal with no
/// field of its own is about.
pub(crate) enum Req {
    InImage {
        image: String,
        request: Box<Req>,
    },
    ReadingOpen {
        lib: String,
        nid: String,
        item: String,
        reason: Option<String>,
        source: Source,
    },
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
    /// ATL-45: a local split, its parts as annotations/ writes them.
    SplitLocal {
        lib: String,
        nid: String,
        parts: Vec<crate::annotations::SplitPart>,
        source: Source,
    },
    Label {
        lib: String,
        nid: String,
        from: LabelFrom,
        text: String,
        source: Source,
        /// ATL-39: the prototype typed with the name, where one was.
        prototype: Option<atlas_api::InternalPrototype>,
        description: Option<String>,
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
        chosen: Option<Vec<String>>,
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
        ready: bool,
    },
    /// decision-25: an error code's name in Sony's image, with its source, and the source of a
    /// code returned that the list does not hold yet.
    ErrorName {
        lib: String,
        nid: String,
        value: u32,
        name: String,
        source: Value,
        returned: Option<Value>,
    },
    /// The person's note on the function, or none.
    Note {
        lib: String,
        nid: String,
        text: String,
    },
    /// ATL-76: `params: []`, the function declared `(void)`.
    NoArguments {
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
        opaque: bool,
    },
    StructureSize {
        lib: String,
        key: String,
        size: u64,
        source: Source,
    },
    StructureReady {
        lib: String,
        key: String,
        ready: bool,
    },
    StructureUnsure {
        lib: String,
        key: String,
        unsure: bool,
    },
    RemoveField {
        lib: String,
        key: String,
        index: usize,
    },
    TakeFreebsd {
        lib: String,
        key: String,
    },
    /// ATL-66.7: the other platform's entry taken, as it was offered when the command was made.
    Take {
        lib: String,
        nid: String,
        from: String,
        offer: Box<crate::take::Offer>,
    },
    /// ATL-73: this platform's entry taken into `to`'s names, as it was offered.
    TakeThere {
        lib: String,
        nid: String,
        to: String,
        offer: Box<crate::take::Offer>,
    },
    /// A data object's name or type, in names/ by its NID (ATL-16).
    Object {
        lib: String,
        nid: String,
        object: (String, Option<String>),
        name: String,
        ty: Option<String>,
        structure: Option<atlas_api::NewStructure>,
        source: Source,
    },
    /// An instance of a structure of the image's annotations/ placed at `at` (ATL-40).
    Instance {
        lib: String,
        nid: String,
        at: u64,
        structure: String,
        name: String,
        count: u64,
        source: Source,
    },
    /// A variable of its own at `at`, its name and its type in one edit; an empty name takes the
    /// global there away.
    Variable {
        lib: String,
        nid: String,
        at: u64,
        size: u64,
        name: String,
        ty: Option<String>,
        source: Source,
        structure: Option<atlas_api::NewStructure>,
    },
    /// A structure of the image's annotations/ changed (ATL-42).
    Restructure {
        lib: String,
        nid: String,
        structure: String,
        change: atlas_api::StructureChange,
    },
    /// Two adjacent candidate ranges `(start, middle, end)` merged into one structure.
    MergeRanges {
        lib: String,
        nid: String,
        range: (u64, u64, u64),
        text: String,
        source: Source,
    },
}

/// Where a name for an unexported function is typed from: a line of the C, or none, the function
/// shown.
pub(crate) enum LabelFrom {
    /// The function at the address, by the line of the C that calls or passes it.
    C(usize, u64),
    Shown,
}

/// An edit of a constant set, its sources as picks the session reads when it is made.
pub(crate) enum ConstantAsk {
    /// A new set: its kind, and its base where it is given (decision-24).
    New(String, Option<String>),
    Kind(String),
    /// Its base changed (decision-24), with the source it rests on.
    Base {
        base: String,
        source: Source,
    },
    From(Option<(String, String, String)>),
    Value {
        value: i64,
        name: String,
        source: Source,
        name_source: Option<Source>,
        note: Option<String>,
    },
    /// The person's note on the set (ATL-85), or none.
    Note(Option<String>),
    RemoveValue(i64),
    Bind {
        target: atlas_choices::constant_sets::Target,
        source: Source,
    },
    Unbind(atlas_choices::constant_sets::Target),
    Remove,
    /// The set renamed (decision-24: wherever names/ spells it).
    Rename(String),
}

impl Req {
    pub(crate) fn field(&self) -> Option<&'static str> {
        match self {
            Req::InImage { request, .. } => request.field(),
            Req::Commit { field, .. }
            | Req::LayoutCommit { field, .. }
            | Req::Annotate { field, .. }
            | Req::Constant { field, .. } => *field,
            Req::Sourced { field, .. } => Some(field),
            Req::Value { .. } | Req::SplitLocal { .. } => Some("name"),
            Req::Split { .. } => Some("at"),
            Req::Merge { .. } => Some("index"),
            Req::MergeRanges { .. } => Some("name"),
            Req::Object { .. } | Req::Instance { .. } => Some("name"),
            _ => None,
        }
    }

    /// The function an edit that may give a global a type is made on: the globals of its image
    /// are held to the sizes the image says (ATL-107.67).
    pub(crate) fn types_global(&self) -> Option<FunctionId> {
        match self {
            Req::InImage { image, request } => request.types_global().map(|mut id| {
                id.image = Some(image.clone());
                id
            }),
            Req::Annotate {
                lib,
                nid,
                target:
                    Target::Global { .. } | Target::GlobalScalar { .. } | Target::Structure { .. },
                ..
            }
            | Req::Commit {
                lib,
                nid,
                target:
                    Target::Global { .. } | Target::GlobalScalar { .. } | Target::Structure { .. },
                ..
            }
            | Req::Object { lib, nid, .. }
            | Req::Instance { lib, nid, .. }
            | Req::Variable { lib, nid, .. }
            | Req::Restructure { lib, nid, .. }
            | Req::MergeRanges { lib, nid, .. } => Some(FunctionId::base(lib, nid)),
            _ => None,
        }
    }

    /// Whether it only saves or removes a reason for an open item.
    pub(super) fn is_reason(&self) -> bool {
        match self {
            Req::InImage { request, .. } => request.is_reason(),
            _ => matches!(self, Req::ReadingOpen { .. }),
        }
    }

    pub(crate) fn library(&self) -> &str {
        match self {
            Req::InImage { request, .. } => request.library(),
            Req::ReadingOpen { lib, .. }
            | Req::Commit { lib, .. }
            | Req::LayoutCommit { lib, .. }
            | Req::Sourced { lib, .. }
            | Req::Annotate { lib, .. }
            | Req::Value { lib, .. }
            | Req::SplitLocal { lib, .. }
            | Req::Label { lib, .. }
            | Req::Split { lib, .. }
            | Req::Merge { lib, .. }
            | Req::TakeName { lib, .. }
            | Req::TakeType { lib, .. }
            | Req::Carry { lib, .. }
            | Req::Paragraph { lib, .. }
            | Req::Ready { lib, .. }
            | Req::ErrorName { lib, .. }
            | Req::Note { lib, .. }
            | Req::NoArguments { lib, .. }
            | Req::Take { lib, .. }
            | Req::TakeThere { lib, .. }
            | Req::Constant { lib, .. }
            | Req::TakeSuggestion { lib, .. }
            | Req::AcceptFlow { lib, .. }
            | Req::BindStructure { lib, .. }
            | Req::AddField { lib, .. }
            | Req::Opaque { lib, .. }
            | Req::StructureSize { lib, .. }
            | Req::StructureReady { lib, .. }
            | Req::StructureUnsure { lib, .. }
            | Req::RemoveField { lib, .. }
            | Req::TakeFreebsd { lib, .. }
            | Req::Object { lib, .. }
            | Req::Instance { lib, .. }
            | Req::Variable { lib, .. }
            | Req::Restructure { lib, .. }
            | Req::MergeRanges { lib, .. } => lib,
        }
    }
}

/// The session's refusal field in atlas-api's words: a pick's field is the command's `source`,
/// and a refusal of the text, or with no field, is about the field the edit writes.
pub(crate) fn field_of(
    session_field: Option<&str>,
    req_field: Option<&'static str>,
) -> Option<String> {
    match session_field {
        Some("kind" | "at" | "line" | "run" | "commit" | "file" | "image" | "chain" | "fact")
        | Some("also") => Some("source".into()),
        Some("text") | None => req_field.map(String::from),
        Some(other) => Some(other.into()),
    }
}

/// A reason for a key that is no item and no step of the form a person fills in.
const NOT_OPEN: &str = "this is not an open reading item or form step of this function";

impl App {
    /// The edits `edit` is, in order; refused where what it names is not there.
    pub(crate) fn requests(&self, edit: &Edit) -> Result<Vec<Req>, Refusal> {
        self.requests_in(edit, None)
    }

    /// Submission supplies the image for public layout keys, which deliberately have none.
    pub(super) fn requests_in(
        &self,
        edit: &Edit,
        submission: Option<&FunctionId>,
    ) -> Result<Vec<Req>, Refusal> {
        let of_image = submission.and_then(|s| submit::constants::in_its_image(edit, s));
        let edit = of_image.as_ref().unwrap_or(edit);
        let function = edit_context(edit);
        // Copies and nested constant bindings retain their image guards.
        if function.is_none() && !matches!(edit, Edit::Batch { .. }) {
            edit.require_base_image()?;
        }
        if let Some(function) = function.filter(|f| f.image.is_some()) {
            self.on_edit_shown(function, |_, _| Ok(()))?;
        }
        // An omitted image in a submission is an explicit base selection. Only a
        // standalone layout command may use the image its measurement records.
        let layout = match edit {
            Edit::Structure { layout, .. }
            | Edit::Field { layout, .. }
            | Edit::Split { layout, .. }
            | Edit::Merge { layout, .. }
            | Edit::BindStructure { layout, .. }
            | Edit::AddField { layout, .. }
            | Edit::Opaque { layout, .. }
            | Edit::StructureSize { layout, .. }
            | Edit::StructureReady { layout, .. }
            | Edit::StructureUnsure { layout, .. }
            | Edit::RemoveField { layout, .. }
            | Edit::TakeFreebsd { layout, .. }
            | Edit::MoveToStructures { layout }
                if submission.is_none() =>
            {
                Some(self.layout_identity(layout)?)
            }
            _ => None,
        };
        let image = function
            .or(submission)
            .or(layout.as_ref())
            .and_then(|f| f.image.as_deref());
        let requests = self.resolve_requests(edit, image, submission)?;
        Ok(match image {
            Some(image) => requests
                .into_iter()
                .map(|request| Req::InImage {
                    image: image.to_string(),
                    request: Box::new(request),
                })
                .collect(),
            None => requests,
        })
    }

    fn resolve_requests(
        &self,
        edit: &Edit,
        image: Option<&str>,
        submission: Option<&FunctionId>,
    ) -> Result<Vec<Req>, Refusal> {
        match edit {
            Edit::Batch { edits } => {
                if edits.is_empty() {
                    return Err(refused("an edit of nothing"));
                }
                let mut requests = Vec::new();
                for edit in edits {
                    let next = self.requests_in(edit, submission)?;
                    if next.is_empty() {
                        return Err(refused("a group cannot save, discard, undo or redo"));
                    }
                    requests.extend(next);
                }
                if requests
                    .iter()
                    .any(|r| r.library() != requests[0].library())
                {
                    return Err(refused("one edit changes one library"));
                }
                Ok(requests)
            }

            Edit::FunctionName { .. }
            | Edit::Param { .. }
            | Edit::Returns { .. }
            | Edit::Arity { .. }
            | Edit::Variadic { .. }
            | Edit::NoArguments { .. }
            | Edit::Ready { .. }
            | Edit::Note { .. }
            | Edit::TakeSuggestion { .. }
            | Edit::AcceptFlow { .. } => self.function_requests(edit),
            Edit::Doc { .. }
            | Edit::ReturnsDoc { .. }
            | Edit::Error { .. }
            | Edit::ErrorName { .. }
            | Edit::FreebsdPage { .. }
            | Edit::Carry { .. }
            | Edit::Paragraph { .. }
            | Edit::SeeAlso { .. } => self.page_requests(edit),
            Edit::Structure { .. }
            | Edit::Field { .. }
            | Edit::Split { .. }
            | Edit::Merge { .. }
            | Edit::BindStructure { .. }
            | Edit::AddField { .. }
            | Edit::Opaque { .. }
            | Edit::StructureSize { .. }
            | Edit::StructureReady { .. }
            | Edit::StructureUnsure { .. }
            | Edit::RemoveField { .. }
            | Edit::TakeFreebsd { .. } => self.layout_requests(edit, image),
            Edit::MoveToStructures { layout } => self.move_requests(layout, image),
            Edit::Take { function, from } => self.take_requests(function, from),
            Edit::TakeThere { function, to } => self.take_there_requests(function, to),
            Edit::ReadingOpen {
                function,
                item,
                reason,
                source,
            } => {
                // Whatever is saved can be removed, listed or not: a later edit of the batch may be
                // what makes it an orphan. A new reason is taken for what is shown open, alone.
                let saved = reason.is_none() && self.has_saved_reason(function, item)?;
                if !saved && item.starts_with("step:") {
                    let steps = self.reason_steps(function)?;
                    let step = steps
                        .iter()
                        .find(|s| atlas_api::words::step_key(s) == *item);
                    if step.is_none() && reason.is_some() {
                        self.key_present(function, item)?;
                    }
                    let form = |s: &atlas_api::Step| s.form && s.kind != "ready";
                    if !step.is_some_and(|s| s.takes_reason() || (reason.is_none() && form(s))) {
                        return Err(refused(NOT_OPEN));
                    }
                } else if !saved {
                    let items = self.reason_items(function)?;
                    // Whether a listed key is stale is asked where the reason is applied: an
                    // earlier edit of the same batch may remove the stale reason.
                    match items.iter().find(|i| i.key == *item) {
                        Some(i) if i.settled() && reason.is_some() => {
                            return Err(refused(format!(
                                "{}: there is nothing to leave open, so it takes no reason",
                                atlas_api::words::reading_label(i)
                            )));
                        }
                        Some(_) => {}
                        None => {
                            if reason.is_some() && atlas_api::can_leave(item) {
                                self.key_present(function, item)?;
                            }
                            return Err(refused(NOT_OPEN));
                        }
                    }
                }
                if reason.as_ref().is_some_and(|r| {
                    let reason = crate::annotations::normalize_reading_open_reason(r);
                    reason.is_empty() || reason.contains(['\n', '\r'])
                }) {
                    return Err(Refusal::Refused {
                        field: Some("reason".into()),
                        why: "give a nonempty reason on one line".into(),
                    });
                }
                Ok(vec![Req::ReadingOpen {
                    lib: function.library.clone(),
                    nid: function.function.clone(),
                    item: item.clone(),
                    reason: reason.clone(),
                    source: source.clone(),
                }])
            }
            Edit::Local(_)
            | Edit::Value { .. }
            | Edit::SplitLocal { .. }
            | Edit::ImageStructure { .. }
            | Edit::Label { .. }
            | Edit::Global { .. }
            | Edit::GlobalScalar { .. }
            | Edit::GlobalVariable { .. }
            | Edit::GlobalInstance { .. }
            | Edit::GlobalField { .. }
            | Edit::Restructure { .. }
            | Edit::Object { .. }
            | Edit::MergeRanges { .. } => self.code_requests(edit),
            Edit::ConstantValue { .. }
            | Edit::ConstantNew { .. }
            | Edit::ConstantKind { .. }
            | Edit::ConstantBase { .. }
            | Edit::ConstantFrom { .. }
            | Edit::ConstantRemoveValue { .. }
            | Edit::ConstantBind { .. }
            | Edit::ConstantUnbind { .. }
            | Edit::ConstantRemove { .. }
            | Edit::ConstantRename { .. }
            | Edit::ConstantMake { .. }
            | Edit::ConstantOwn { .. } => self.constant_requests(edit, image),
            // Save, undo, redo and discard are the history's, not the workbench's.
            Edit::Save { .. } | Edit::Undo | Edit::Redo | Edit::Discard => Ok(Vec::new()),
        }
    }

    /// A function's edit: its name, parameters, returns, arity, readiness, a suggestion or a flow
    /// taken.
    fn function_requests(&self, edit: &Edit) -> Result<Vec<Req>, Refusal> {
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
            Edit::Variadic {
                function,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Sourced {
                    lib,
                    nid,
                    target: Target::Variadic,
                    text: true.to_string(),
                    source: source.clone(),
                    also: also.clone(),
                    field: "variadic",
                }]
            }
            Edit::NoArguments { function } => {
                let (lib, nid) = f_of(function);
                vec![Req::NoArguments { lib, nid }]
            }
            Edit::Ready { function, ready } => {
                let (lib, nid) = f_of(function);
                self.on_edit_function(function, |wb| Ok(wb.parameters(&nid).0.ready))?;
                vec![Req::Ready {
                    lib,
                    nid,
                    ready: *ready,
                }]
            }
            Edit::Note { function, text } => {
                let (lib, nid) = f_of(function);
                vec![Req::Note {
                    lib,
                    nid,
                    text: text.clone(),
                }]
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
            _ => return Err(refused("not a function's edit")),
        })
    }

    /// A function's page: its doc, errors, FreeBSD page, the sections carried from it, see also.
    fn page_requests(&self, edit: &Edit) -> Result<Vec<Req>, Refusal> {
        let f_of = |f: &FunctionId| (f.library.clone(), f.function.clone());
        Ok(match edit {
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
            Edit::ReturnsDoc {
                function,
                text,
                source,
                also,
            } => {
                let (lib, nid) = f_of(function);
                vec![Req::Sourced {
                    lib,
                    nid,
                    target: Target::ReturnsDoc,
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
            // decision-25: Sony's name of a code it returns, as its proposal made it.
            Edit::ErrorName {
                function,
                code,
                name,
                source,
                returned,
            } => {
                let (lib, nid) = f_of(function);
                let Some(value) = atlas_choices::names::error_value(code) else {
                    return Err(refused(format!(
                        "{code} is no error code: 0x followed by 8 hex digits at most"
                    )));
                };
                if !matches!(
                    source,
                    Source::SonyName { .. } | Source::Reading { .. } | Source::ModelReading { .. }
                ) {
                    return Err(refused(
                        "an error code's name needs Sony's image or a reading of the C (decision-25 amended)"
                            .to_string(),
                    ));
                }
                let backing = |s: &Source, part: &str| {
                    let mut m = pick_map(s);
                    m.insert("for".into(), serde_json::json!([part]));
                    Value::Object(m)
                };
                vec![Req::ErrorName {
                    lib,
                    nid,
                    value,
                    name: name.clone(),
                    source: backing(source, "name"),
                    returned: returned.as_ref().map(|r| backing(r, "code")),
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
            Edit::Carry {
                function,
                section,
                carried,
                chosen,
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
                    chosen: chosen.clone(),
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
            _ => return Err(refused("not an edit of a function's page")),
        })
    }

    /// A layout's edit: its structure, a field, a split or a merge, a structure bound, a field
    /// added, opaque.
    fn layout_requests(&self, edit: &Edit, image: Option<&str>) -> Result<Vec<Req>, Refusal> {
        Ok(match edit {
            Edit::Structure {
                layout,
                name,
                source,
            } => vec![self.structure_request(layout, name, source, image)?],
            Edit::Field {
                layout,
                index,
                part,
                text,
                source,
            } => vec![self.field_request(layout, *index, *part, text, source, image)?],
            Edit::Split { layout, at } => vec![Req::Split {
                lib: layout_subject(layout)?.0.to_string(),
                key: layout.clone(),
                at: *at,
            }],
            Edit::Merge { layout, index } => vec![Req::Merge {
                lib: layout_subject(layout)?.0.to_string(),
                key: layout.clone(),
                index: *index,
            }],
            Edit::BindStructure { layout, rank } => {
                let lib = layout_subject(layout)?.0.to_string();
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
                lib: layout_subject(layout)?.0.to_string(),
                key: layout.clone(),
            }],
            Edit::Opaque { layout, opaque } => {
                self.layout_findings_image(layout, image)?;
                vec![Req::Opaque {
                    lib: layout_subject(layout)?.0.to_string(),
                    key: layout.clone(),
                    opaque: *opaque,
                }]
            }
            Edit::StructureSize {
                layout,
                size,
                source,
            } => {
                self.layout_findings_image(layout, image)?;
                vec![Req::StructureSize {
                    lib: layout_subject(layout)?.0.to_string(),
                    key: layout.clone(),
                    size: *size,
                    source: source.clone(),
                }]
            }
            Edit::StructureReady { layout, ready } => {
                self.layout_findings_image(layout, image)?;
                vec![Req::StructureReady {
                    lib: layout_subject(layout)?.0.to_string(),
                    key: layout.clone(),
                    ready: *ready,
                }]
            }
            Edit::StructureUnsure { layout, unsure } => {
                self.layout_findings_image(layout, image)?;
                vec![Req::StructureUnsure {
                    lib: layout_subject(layout)?.0.to_string(),
                    key: layout.clone(),
                    unsure: *unsure,
                }]
            }
            Edit::RemoveField { layout, index } => {
                let l = self.layout_findings_image(layout, image)?.0;
                if l.name.is_some() && !l.fields.iter().any(|f| f.index == *index) {
                    return Err(Refusal::Refused {
                        field: Some("index".into()),
                        why: format!("the structure has no field {index}"),
                    });
                }
                vec![Req::RemoveField {
                    lib: layout_subject(layout)?.0.to_string(),
                    key: layout.clone(),
                    index: *index,
                }]
            }
            Edit::TakeFreebsd { layout } => vec![Req::TakeFreebsd {
                lib: layout_subject(layout)?.0.to_string(),
                key: layout.clone(),
            }],
            _ => return Err(refused("not a layout's edit")),
        })
    }

    /// decision-18: an image structure a function hands out moved to Structures, as two edits of
    /// their own: the structure named over the return layout `layout`, with the source it was laid
    /// with, and the function's return type a pointer to it, sourced by the measurement.
    fn move_requests(&self, layout: &str, image: Option<&str>) -> Result<Vec<Req>, Refusal> {
        let lib = layout_subject(layout)?.0.to_string();
        let m = self.on_layout_image(&lib, layout, image, |wb| {
            wb.session.moving(layout).map_err(refused)
        })?;
        let source = layouts::source(&m.source).map_err(refused)?;
        let function = run::function_id(&lib, &m.nid, image);
        let mut out = Vec::new();
        if let Some(name) = &m.function_name {
            out.extend(self.function_requests(&Edit::FunctionName {
                function: function.clone(),
                name: name.clone(),
            })?);
        }
        out.extend(self.layout_requests(
            &Edit::Structure {
                layout: layout.to_string(),
                name: m.name.clone(),
                source,
            },
            image,
        )?);
        out.extend(self.function_requests(&Edit::Returns {
            function,
            ty: format!("{} *", m.name),
            source: Source::Measurement {
                fact: format!(
                    "the lea at {} last writes rax before its return: it returns {:#x}, where \
                     {} is laid (measured: {lib}/structures.json structures.{layout}, decision-18)",
                    m.at, m.address, m.name
                ),
            },
            also: Vec::new(),
        })?);
        Ok(out)
    }

    /// A structure's name: a proposal taken where it is one, else the line committed.
    fn structure_request(
        &self,
        layout: &str,
        name: &str,
        source: &Source,
        image: Option<&str>,
    ) -> Result<Req, Refusal> {
        let lib = layout_subject(layout)?.0.to_string();
        let proposed = self
            .layout_proposals_image(layout, None, image)
            .ok()
            .and_then(|p| {
                p.names
                    .into_iter()
                    .find(|n| n.name == *name && n.source == *source)
            });
        Ok(match proposed {
            Some(n) => Req::TakeName {
                lib,
                key: layout.to_string(),
                field: None,
                rank: n.rank as usize,
            },
            None => Req::LayoutCommit {
                lib,
                key: layout.to_string(),
                target: Target::StructureName,
                text: name.to_string(),
                source: Some(source.clone()),
                field: Some("name"),
            },
        })
    }

    /// A field's name or type: a proposal taken where it is one, else the line committed.
    fn field_request(
        &self,
        layout: &str,
        index: usize,
        part: Part,
        text: &str,
        source: &Source,
        image: Option<&str>,
    ) -> Result<Req, Refusal> {
        let lib = layout_subject(layout)?.0.to_string();
        let proposals = self.layout_proposals_image(layout, Some(index), image).ok();
        let taken = proposals.and_then(|p| match part {
            Part::Name => p
                .names
                .into_iter()
                .find(|n| n.name == *text && n.source == *source)
                .map(|n| Req::TakeName {
                    lib: lib.clone(),
                    key: layout.to_string(),
                    field: Some(index),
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
                    key: layout.to_string(),
                    index,
                    rank: t.rank as usize,
                }),
        });
        Ok(taken.unwrap_or_else(|| Req::LayoutCommit {
            lib,
            key: layout.to_string(),
            target: Target::Field {
                index,
                part: function::part(part),
            },
            text: text.to_string(),
            source: Some(source.clone()),
            field: Some("text"),
        }))
    }

    /// An edit made on the code: a local, a value, a structure of the image, a label, a global.
    fn code_requests(&self, edit: &Edit) -> Result<Vec<Req>, Refusal> {
        Ok(match edit {
            Edit::Local(c) => self.local_requests(c)?,
            Edit::Value {
                function,
                storage,
                name,
                source,
            } => vec![self.value_request(function, storage, name, source)?],
            Edit::SplitLocal {
                function,
                parts,
                source,
            } => {
                let parts = parts
                    .iter()
                    .map(|p| {
                        Ok(crate::annotations::SplitPart {
                            storage: code::storage_of(&p.storage).map_err(|why| {
                                Refusal::Refused {
                                    field: Some("name".into()),
                                    why,
                                }
                            })?,
                            range: p.range,
                            name: p.name.clone(),
                            ty: p.ty.clone(),
                        })
                    })
                    .collect::<Result<Vec<_>, Refusal>>()?;
                vec![Req::SplitLocal {
                    lib: function.library.clone(),
                    nid: function.function.clone(),
                    parts,
                    source: source.clone(),
                }]
            }
            Edit::ImageStructure {
                function,
                name,
                size,
                source,
            } => vec![annotate(
                function,
                Target::Structure { size: *size },
                name,
                source,
                "name",
            )],
            Edit::Label {
                function,
                address,
                name,
                source,
                prototype,
                description,
            } => vec![self.label_request(
                function,
                *address,
                name,
                source,
                prototype.clone(),
                description.clone(),
            )?],
            Edit::Global {
                function,
                at,
                size,
                name,
                source,
            } => vec![annotate(
                function,
                Target::Global {
                    at: *at,
                    size: *size,
                },
                name,
                source,
                "name",
            )],
            Edit::GlobalScalar {
                function,
                at,
                size,
                part,
                text,
                source,
            } => vec![annotate(
                function,
                Target::GlobalScalar {
                    at: *at,
                    size: *size,
                    part: function::part(*part),
                },
                text,
                source,
                words(*part),
            )],
            Edit::GlobalField {
                function,
                at,
                offset,
                size,
                part,
                text,
                source,
            } => vec![annotate(
                function,
                Target::GlobalField {
                    at: *at,
                    offset: *offset,
                    size: *size,
                    part: function::part(*part),
                },
                text,
                source,
                words(*part),
            )],
            Edit::GlobalInstance {
                function,
                at,
                structure,
                name,
                count,
                source,
            } => vec![Req::Instance {
                lib: function.library.clone(),
                nid: function.function.clone(),
                at: *at,
                structure: structure.clone(),
                name: name.clone(),
                count: *count,
                source: source.clone(),
            }],
            Edit::GlobalVariable {
                function,
                at,
                size,
                name,
                ty,
                source,
                structure,
            } => vec![Req::Variable {
                lib: function.library.clone(),
                nid: function.function.clone(),
                at: *at,
                size: *size,
                name: name.clone(),
                ty: ty.clone(),
                source: source.clone(),
                structure: structure.clone(),
            }],
            Edit::Restructure {
                function,
                structure,
                change,
            } => vec![Req::Restructure {
                lib: function.library.clone(),
                nid: function.function.clone(),
                structure: structure.clone(),
                change: change.clone(),
            }],
            Edit::Object {
                function,
                nid,
                library,
                name,
                ty,
                structure,
                source,
            } => vec![Req::Object {
                lib: function.library.clone(),
                nid: function.function.clone(),
                object: (nid.clone(), library.clone()),
                name: name.clone(),
                ty: ty.clone(),
                structure: structure.clone(),
                source: source.clone(),
            }],
            Edit::MergeRanges {
                function,
                start,
                middle,
                end,
                name,
                source,
            } => vec![Req::MergeRanges {
                lib: function.library.clone(),
                nid: function.function.clone(),
                range: (*start, *middle, *end),
                text: name.clone(),
                source: source.clone(),
            }],
            _ => return Err(refused("not an edit of the code")),
        })
    }

    /// A local's name, and its type where it changes.
    fn local_requests(&self, c: &atlas_api::CustomizeLocal) -> Result<Vec<Req>, Refusal> {
        let form = self.customize_form(self.revision(), &c.local)?;
        let address = self.c_of(&c.local.function)?.address;
        let storage = code::storage_of(&c.local.storage).map_err(refused)?;
        let target = |part: crate::Part| Target::Local {
            function: address,
            storage,
            part,
        };
        let mut reqs = vec![annotate(
            &c.local.function,
            target(crate::Part::Name),
            &c.name,
            &c.source,
            "name",
        )];
        if c.ty != form.ty || c.array != form.array {
            reqs.push(annotate(
                &c.local.function,
                target(crate::Part::Type),
                &c.declared(),
                &c.source,
                "type",
            ));
        }
        Ok(reqs)
    }

    /// One value of a merged variable named, found by the token that prints it.
    fn value_request(
        &self,
        function: &FunctionId,
        storage: &atlas_api::Storage,
        name: &str,
        source: &Source,
    ) -> Result<Req, Refusal> {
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
        Ok(Req::Value {
            lib: function.library.clone(),
            nid: function.function.clone(),
            at,
            text: name.to_string(),
            source: source.clone(),
        })
    }

    /// A label of the function at `address`: by the C's line that calls it, or the shown one.
    fn label_request(
        &self,
        function: &FunctionId,
        address: u64,
        name: &str,
        source: &Source,
        prototype: Option<atlas_api::InternalPrototype>,
        description: Option<String>,
    ) -> Result<Req, Refusal> {
        let c = self.c_of(function)?;
        let callee = format!("fn_{address:x}");
        let line = self.on_edit_shown(function, |wb, shown| {
            Ok(wb
                .decompile(shown)
                .map_err(unread)?
                .lines
                .iter()
                .position(|l| {
                    l.calls.iter().any(|k| {
                        matches!(k.jump,
                    Some(atlas_decomp::listing::Jump::Function { address: target, .. }) if target == address)
                    })
                }))
        })?;
        let from = match line {
            Some(i) => LabelFrom::C(i, address),
            None if address == c.address => LabelFrom::Shown,
            None => {
                return Err(missing(format!(
                    "the C of {} calls no {callee}, and is not at {address:#x}",
                    function.function
                )))
            }
        };
        Ok(Req::Label {
            lib: function.library.clone(),
            nid: function.function.clone(),
            from,
            text: name.to_string(),
            source: source.clone(),
            prototype,
            description,
        })
    }

    /// A constant set's edit.
    fn constant_requests(&self, edit: &Edit, image: Option<&str>) -> Result<Vec<Req>, Refusal> {
        Ok(match edit {
            Edit::ConstantValue {
                library,
                set,
                value,
                name,
                source,
                name_source,
                note,
                was,
            } => {
                let ask = ConstantAsk::Value {
                    value: *value,
                    name: name.clone(),
                    source: source.clone(),
                    name_source: name_source.clone(),
                    note: note.clone(),
                };
                match was {
                    None => vec![self.constant(library, set, ask, None)],
                    Some(was) => self.value_edited(library, set, *was, *value, name, ask)?,
                }
            }
            Edit::ConstantRename { library, set, to } => {
                let freebsd = self.on(library, |wb| {
                    Ok(wb.session.tools().headers().declares_type(set))
                })?;
                if freebsd {
                    return Err(Refusal::Refused {
                        field: Some("to".into()),
                        why: format!(
                            "{set} is the type a pinned FreeBSD header declares: its name is \
                             that header's"
                        ),
                    });
                }
                vec![self.constant(
                    library,
                    set,
                    ConstantAsk::Rename(to.trim().to_string()),
                    Some("to"),
                )]
            }
            Edit::ConstantNew {
                library,
                set,
                kind,
                base,
            } => vec![self.constant(
                library,
                set,
                ConstantAsk::New(set_kind(*kind).into(), base.clone()),
                None,
            )],
            Edit::ConstantKind { library, set, kind } => vec![self.constant(
                library,
                set,
                ConstantAsk::Kind(set_kind(*kind).into()),
                None,
            )],
            Edit::ConstantBase {
                library,
                set,
                base,
                source,
            } => vec![self.constant(
                library,
                set,
                ConstantAsk::Base {
                    base: base.clone(),
                    source: source.clone(),
                },
                Some("base"),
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
            Edit::ConstantOwn {
                library,
                set,
                kind,
                base,
                note,
                rows,
                of,
                bind,
                source,
            } => self.own_requests(
                library, image, set, *kind, base, note, rows, of, bind, source,
            )?,
            // ATL-15: a set made whole, one edit: made, its family, each value, the binding.
            Edit::ConstantMake {
                library,
                set,
                kind,
                base,
                from,
                values,
                bind,
                source,
            } => {
                let mut out = vec![self.constant(
                    library,
                    set,
                    ConstantAsk::New(set_kind(*kind).into(), base.clone()),
                    Some("name"),
                )];
                if let Some(f) = from {
                    out.push(self.constant(
                        library,
                        set,
                        ConstantAsk::From(Some((
                            f.tree.clone(),
                            f.header.clone(),
                            f.prefix.clone(),
                        ))),
                        Some("prefix"),
                    ));
                }
                let needs = !values.is_empty() || bind.is_some();
                let source = match source {
                    Some(s) => s.clone(),
                    None if needs => {
                        return Err(Refusal::Refused {
                            field: Some("source".into()),
                            why: "a value or a binding needs a source: pick one".into(),
                        })
                    }
                    None => return Ok(out),
                };
                for v in values {
                    out.push(self.constant(
                        library,
                        set,
                        ConstantAsk::Value {
                            value: v.value,
                            name: v.name.clone(),
                            source: source.clone(),
                            name_source: None,
                            note: None,
                        },
                        Some("values"),
                    ));
                }
                if let Some(target) = bind {
                    out.push(self.constant(
                        library,
                        set,
                        ConstantAsk::Bind {
                            target: self.bind_target(target),
                            source,
                        },
                        Some("bind"),
                    ));
                }
                out
            }
            _ => return Err(refused("not a constant set's edit")),
        })
    }

    /// ATL-85: a set of one's own made whole from its rows, one edit: every row held to
    /// atlas-choices' rules and its source read as a value's is, each refused at its row and field
    /// (`rows[2].source`) before anything is asked; then the set made with its base and note, each
    /// row a value with its source and note, and the step's type spelled as the set (what the
    /// function returns, or an argument's type) or the binding, on `source`.
    #[allow(clippy::too_many_arguments)]
    fn own_requests(
        &self,
        library: &str,
        image: Option<&str>,
        set: &str,
        kind: atlas_api::SetKind,
        base: &str,
        note: &Option<String>,
        rows: &[atlas_api::ValueRow],
        of: &Option<atlas_api::OwnFor>,
        bind: &Option<BindTarget>,
        source: &Option<Source>,
    ) -> Result<Vec<Req>, Refusal> {
        use atlas_choices::family_rows::{parse_value, Row};
        let at_row = |row: usize, field: &str, why: String| Refusal::Refused {
            field: Some(format!("rows[{row}].{field}")),
            why,
        };
        let typed: Vec<Row> = rows
            .iter()
            .map(|r| Row {
                value: r.value.clone(),
                name: r.name.clone(),
                sourced: r.source.is_some(),
            })
            .collect();
        let refusals = self.on(library, |wb| Ok(wb.session.row_refusals(base, &typed)))?;
        if let Some(r) = refusals.into_iter().next() {
            return Err(at_row(r.row, r.field.key(), r.why));
        }
        // A value may be read where another image uses the field that the set is made for.
        let given = match of {
            Some(atlas_api::OwnFor::Field {
                function,
                layout,
                index,
            }) => {
                let of = layout_subject(layout)?;
                if of != (function.library.as_str(), function.function.as_str()) {
                    return Err(refused(format!(
                        "the layout {layout} is of another function than {}",
                        function.function
                    )));
                }
                let l = self.layout_findings_image(layout, image)?.0;
                let field = l.fields.iter().find(|f| f.index == *index);
                let field = field.filter(|_| l.name.is_some()).ok_or_else(|| {
                    refused(format!("the structure of {layout} has no field {index}"))
                })?;
                let width =
                    atlas_choices::constant_sets::Integer::of(base).map_or(0, |i| i.bits / 8);
                self.on_image(library, image, |wb| {
                    let names = wb.session.names();
                    let entry = wb.session.structure_entry(layout);
                    let entry = entry.map(|i| &wb.session.list("structures")[i]);
                    let field_use = crate::reading::field::field_use;
                    let measured = wb.session.measured();
                    Ok(entry
                        .and_then(|entry| field_use(names, measured, entry, field.offset, width)))
                })?
            }
            _ => None,
        };
        // The rows that say something, each with its value read by the rule the refusals use.
        let mut values = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if r.value.trim().is_empty() && r.name.trim().is_empty() {
                continue;
            }
            let (Some(value), Some(s)) = (parse_value(&r.value), r.source.clone()) else {
                continue;
            };
            let ask = ConstantAsk::Value {
                value,
                name: r.name.trim().to_string(),
                source: s,
                name_source: r.name_source.clone(),
                note: r.note.clone().filter(|n| !n.trim().is_empty()),
            };
            // The source read as the value's is, refused at its row.
            self.on_image(library, image, |wb| {
                constant_edit(wb, set, &ask, given.as_ref()).map(|_| ())
            })
            .map_err(|e| match e {
                Refusal::Refused { why, field } => {
                    at_row(i, field.as_deref().unwrap_or("source"), why)
                }
                other => other,
            })?;
            values.push(ask);
        }
        let needs = of.is_some() || bind.is_some();
        let source = match source {
            Some(s) => Some(s.clone()),
            None if needs => {
                return Err(Refusal::Refused {
                    field: Some("source".into()),
                    why: "the type needs a source: pick one".into(),
                })
            }
            None => None,
        };
        let mut out = vec![self.constant(
            library,
            set,
            ConstantAsk::New(set_kind(kind).into(), Some(base.trim().to_string())),
            Some("name"),
        )];
        if let Some(n) = note.as_ref().filter(|n| !n.trim().is_empty()) {
            out.push(self.constant(
                library,
                set,
                ConstantAsk::Note(Some(n.trim().to_string())),
                Some("note"),
            ));
        }
        // The field first: what a value is read at may rest on it.
        if let (Some(atlas_api::OwnFor::Field { layout, index, .. }), Some(s)) = (of, &source) {
            out.push(self.field_request(layout, *index, Part::Type, set, s, image)?);
        }
        for v in values {
            out.push(self.constant(library, set, v, Some("rows")));
        }
        if let (Some(target), Some(s)) = (bind, &source) {
            out.push(self.constant(
                library,
                set,
                ConstantAsk::Bind {
                    target: self.bind_target(target),
                    source: s.clone(),
                },
                Some("bind"),
            ));
        }
        if let (Some(of), Some(s)) = (of, source) {
            let edit = match of {
                atlas_api::OwnFor::Field { .. } => return Ok(out),
                atlas_api::OwnFor::Returns { function } => Edit::Returns {
                    function: function.clone(),
                    ty: set.to_string(),
                    source: s,
                    also: Vec::new(),
                },
                atlas_api::OwnFor::Param { function, index } => Edit::Param {
                    function: function.clone(),
                    index: *index,
                    part: atlas_api::Part::Type,
                    text: set.to_string(),
                    source: s,
                    also: Vec::new(),
                },
            };
            out.extend(self.function_requests(&edit)?);
        }
        Ok(out)
    }

    /// A value of the person's of `set` edited in place (the family panel): `was` must be one,
    /// the row held to the rules a set's rows are and to the set's other values, each refused at
    /// its field (`value`, `name`); then, the value changed, `was` named no more and `ask` made, in
    /// one edit.
    fn value_edited(
        &self,
        library: &str,
        set: &str,
        was: i64,
        value: i64,
        name: &str,
        ask: ConstantAsk,
    ) -> Result<Vec<Req>, Refusal> {
        use atlas_choices::family_rows::Row;
        let row = [Row {
            value: value.to_string(),
            name: name.to_string(),
            sourced: true,
        }];
        let (yours, refusals) = self.on(library, |wb| {
            let s = &wb.session;
            Ok((
                s.person_value(set, was),
                s.set_row_refusals(set, Some(was), &row),
            ))
        })?;
        if !yours {
            return Err(Refusal::Refused {
                field: Some("value".into()),
                why: crate::constants::not_yours(set, was),
            });
        }
        if let Some(r) = refusals.into_iter().next() {
            return Err(Refusal::Refused {
                field: Some(r.field.key().into()),
                why: r.why,
            });
        }
        let mut out = Vec::new();
        if was != value {
            out.push(self.constant(library, set, ConstantAsk::RemoveValue(was), Some("value")));
        }
        out.push(self.constant(library, set, ask, Some("name")));
        Ok(out)
    }

    pub(crate) fn constant(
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

    /// The name a binding gives `function`: the rows' one, else what names/ calls it, for a
    /// function that only another image of the library exports.
    fn bound_name(&self, function: &FunctionId) -> String {
        let name = self.name_of(function);
        if name != function.function {
            return name;
        }
        let named = self.on(&function.library, |wb| {
            let functions = wb.session.names().get("functions");
            let mut names = functions
                .and_then(|f| f.as_array())
                .into_iter()
                .flatten()
                .filter_map(|e| e["function"].as_str());
            Ok(names
                .find(|n| atlas_shared::nid(n) == function.function)
                .map(String::from))
        });
        named.ok().flatten().unwrap_or(name)
    }

    /// What a binding names, as names/ writes it: a function by its name.
    pub(crate) fn bind_target(&self, t: &BindTarget) -> atlas_choices::constant_sets::Target {
        use atlas_choices::constant_sets::Target as T;
        match t {
            BindTarget::Type { ty } => T::Type(ty.clone()),
            BindTarget::Param { function, param } => T::Param {
                function: self.bound_name(function),
                param: *param,
            },
            BindTarget::Returns { function } => T::Returns {
                function: self.bound_name(function),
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

    pub(crate) fn see_also_listed(&self, f: &FunctionId) -> Result<Vec<String>, Refusal> {
        self.on_edit_function(f, |wb| Ok(wb.parameters(&f.function).0.see_also))
    }
}

/// Hold a value to its set as it is typed ([`crate::Session::set_row_refusals`]), whichever edit
/// brings it: to the set's base, and to its other values.
pub(crate) fn held_value(
    session: &crate::Session,
    edit: &crate::constants::Edit,
) -> Result<(), Refusal> {
    let crate::constants::Edit::Value {
        name: set,
        value,
        value_name,
        ..
    } = edit
    else {
        return Ok(());
    };
    let row = [atlas_choices::family_rows::Row {
        value: value.to_string(),
        name: value_name.clone(),
        sourced: true,
    }];
    // A value that the set names already is named again in its place.
    let was = session.person_value(set, *value).then_some(*value);
    match session.set_row_refusals(set, was, &row).into_iter().next() {
        Some(r) => Err(Refusal::Refused {
            field: Some(r.field.key().into()),
            why: r.why,
        }),
        None => Ok(()),
    }
}

/// The edit of set `name` `ask` is, its source read by the session from its pick as a
/// function's is. `given` is the field that the same edit makes the set the type of.
pub(crate) fn constant_edit(
    workbench: &crate::workbench::Workbench,
    name: &str,
    ask: &ConstantAsk,
    given: Option<&crate::reading::field::FieldUse>,
) -> Result<crate::constants::Edit, Refusal> {
    use crate::constants::Edit as E;
    let set = name;
    let name = name.to_string();
    let (function, about) = match ask {
        ConstantAsk::Bind { target, .. } => crate::reading::binding_subject(target),
        _ => (None, crate::reading::ReadingAbout::Data),
    };
    let shown = function.map(|function| Shown::Export(atlas_shared::nid(function)));
    let source = |part: &str, s: &Source| {
        workbench
            .held_source_of(shown.as_ref(), about, part, &[], &pick_map(s), &|_| None)
            .map(|(s, _)| s)
            .map_err(|r| refused(r.message))
    };
    Ok(match ask {
        ConstantAsk::New(kind, base) => E::New {
            name,
            kind: kind.clone(),
            base: base.clone(),
        },
        ConstantAsk::Kind(kind) => E::Kind {
            name,
            kind: kind.clone(),
        },
        ConstantAsk::Base { base, source: s } => E::Base {
            name,
            base: base.clone(),
            source: source("base", s)?,
        },
        ConstantAsk::From(from) => E::From {
            name,
            from: from.clone(),
        },
        ConstantAsk::Value {
            value,
            name: value_name,
            source: s,
            name_source,
            note,
        } => E::Value {
            name,
            value: *value,
            value_name: value_name.clone(),
            source: {
                let (s, _) = workbench
                    .session
                    .source_of("value", &[], &pick_map(s), &|_| None)
                    .map_err(|r| refused(r.message))?;
                let mut uses = workbench.field_uses(set);
                uses.extend(given.cloned());
                match workbench.value_refusal(&s, None, about, *value, &uses) {
                    Some(r) => return Err(refused(r.message)),
                    None => s,
                }
            },
            name_source: name_source
                .as_ref()
                .map(|s| {
                    let noted = note.as_ref().is_some_and(|n| !n.trim().is_empty());
                    let (session, of) = (&workbench.session, (value_name.as_str(), *value));
                    crate::constant_names::taken(session, &pick_map(s), of, noted).map_err(|r| {
                        Refusal::Refused {
                            field: Some("name_source".into()),
                            why: r.0,
                        }
                    })
                })
                .transpose()?,
            note: note.clone(),
        },
        ConstantAsk::Note(note) => E::Note {
            name,
            note: note.clone(),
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
        ConstantAsk::Rename(to) => E::Rename {
            name,
            to: to.clone(),
        },
    })
}

/// An edit of annotations/ on the code of `function`.
fn annotate(
    function: &FunctionId,
    target: Target,
    text: &str,
    source: &Source,
    field: &'static str,
) -> Req {
    Req::Annotate {
        lib: function.library.clone(),
        nid: function.function.clone(),
        target,
        text: text.to_string(),
        source: source.clone(),
        field: Some(field),
    }
}

/// The identity retained by an ordinary function edit. Copy/navigation edits still refuse images.
fn edit_context(edit: &Edit) -> Option<&FunctionId> {
    match edit {
        Edit::Take { .. } | Edit::TakeThere { .. } | Edit::Batch { .. } => None,
        Edit::Local(c) => Some(&c.local.function),
        Edit::ReadingOpen { function, .. }
        | Edit::ErrorName { function, .. }
        | Edit::Value { function, .. }
        | Edit::SplitLocal { function, .. }
        | Edit::ImageStructure { function, .. }
        | Edit::Label { function, .. }
        | Edit::Global { function, .. }
        | Edit::GlobalScalar { function, .. }
        | Edit::GlobalVariable { function, .. }
        | Edit::GlobalInstance { function, .. }
        | Edit::GlobalField { function, .. }
        | Edit::Object { function, .. }
        | Edit::Restructure { function, .. }
        | Edit::MergeRanges { function, .. } => Some(function),
        _ => edit.function(),
    }
}
