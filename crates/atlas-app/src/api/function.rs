//! The function view's answers (ATL-2.3) in atlas-api's types, from the session's own: the
//! declaration, each step and its Fill in and Evidence, a source form and its check, FreeBSD's page
//! carried.

use atlas_api::{
    ArityChoice, Back, CarriedSection, CarrySection, CarryView, CheckAsk, Checked, Cited, DeclPart,
    Declaration, Edit, EvidenceEntry, Fact, FieldOf, FillField, FillIn, FormFor, FunctionId,
    InHeader, Level, LevelChoice, Mark, Open, Origin, Paragraph, Part, Pick, PickRefused, Refusal,
    Reuse, SeeAlsoChoice, Source, SourceForm, SourceKind, Step, StepAt, StepState, StepTake, Steps,
    Suggested, TextAsk, Typed, Where,
};
use atlas_choices::described;
use atlas_choices::entries::Entry;
use atlas_generate::libc_report::LibcDeclared;
use serde_json::{Map, Value};

use crate::steps::{Evidence, Kind};
use crate::workbench::{Head, Target};

/// The integer arity of a signature containing built-in scalar types and pointers, using the
/// same ABI classification as the names check. By-value aggregates and types needing project
/// definitions are refused rather than assigned an argument count without that context.
pub fn integer_arity(types: &[String]) -> Result<u32, String> {
    use atlas_choices::names::{passing, Passing};

    let sizes = std::collections::BTreeMap::<String, u64>::new();
    let mut count = 0usize;
    for (index, ty) in types.iter().enumerate() {
        match passing(ty, &sizes) {
            Some(Passing::Integer) => count += 1,
            Some(Passing::Vector) => {}
            Some(Passing::Aggregate) | None => {
                return Err(format!(
                    "cannot determine integer arity: parameter {index} ({ty:?}) needs ABI classification with project type definitions"
                ));
            }
        }
    }
    count
        .try_into()
        .map_err(|_| "too many integer parameters".into())
}

/// A source as the session labels it.
pub fn cited(c: &crate::cite::Cited) -> Cited {
    Cited {
        kind: c.kind.clone(),
        label: c.label.clone(),
        text: c.text.clone(),
    }
}

/// A pick of the session's source form: each field's text, a number as its digits.
pub fn pick_of(set: &Map<String, Value>) -> Pick {
    set.iter()
        .filter_map(|(k, v)| {
            let text = match v {
                Value::String(t) => t.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            Some((k.clone(), text))
        })
        .collect()
}

/// The session's part: a name or a type.
pub fn part(p: Part) -> crate::Part {
    match p {
        Part::Name => crate::Part::Name,
        Part::Type => crate::Part::Type,
    }
}

/// A progress group's id: its variant in snake case.
pub fn group_id(g: atlas_generate::progress::Group) -> &'static str {
    use atlas_generate::progress::Group;
    match g {
        Group::Ready => "ready",
        Group::Exhausted => "exhausted",
        Group::InProgress => "in_progress",
        Group::Untouched => "untouched",
        Group::Contradicts => "contradicts",
        Group::Linked => "linked",
        Group::System => "system",
    }
}

/// The tally of what `groups` list (ATL-74: a set's members in a library, and in all of them):
/// each group's id with its rows, those in the naming queue, and their mean progress.
pub fn tally_of(groups: &[atlas_api::ListGroup]) -> atlas_api::Tally {
    tally_by(|g| {
        groups
            .iter()
            .filter(|l| l.group == group_id(g))
            .flat_map(|l| &l.rows)
            .map(|r| r.permille)
            .collect()
    })
}

/// The tally of a library's queue from its marks, every row of it as its list groups them
/// (ATL-78: what the project's library row counts), as [`tally_of`] counts the list.
pub fn tally_of_marks(marks: &crate::marks::Marks) -> atlas_api::Tally {
    tally_by(|g| {
        marks
            .rows
            .iter()
            .filter(|r| r.group == g)
            .map(|r| r.permille)
            .collect()
    })
}

/// Each group's id with how many rows `rows` gives it, those in the naming queue, and their mean
/// permille.
fn tally_by(rows: impl Fn(atlas_generate::progress::Group) -> Vec<u32>) -> atlas_api::Tally {
    use atlas_generate::progress::Group;
    let queued: Vec<u32> = Group::ALL
        .into_iter()
        .filter(|g| g.queued())
        .flat_map(&rows)
        .collect();
    let sum: u64 = queued.iter().map(|p| u64::from(*p)).sum();
    atlas_api::Tally {
        groups: Group::ALL
            .into_iter()
            .map(|g| (group_id(g).to_string(), rows(g).len()))
            .collect(),
        queued: queued.len(),
        permille: if queued.is_empty() {
            0
        } else {
            (sum as f64 / queued.len() as f64).round() as u32
        },
    }
}

/// A library's progress by its groups' ids (ATL-55.3): the numbers of its progress line.
pub fn tally(p: &atlas_generate::progress::Library) -> atlas_api::Tally {
    use atlas_generate::progress::Group;
    atlas_api::Tally {
        groups: Group::ALL
            .into_iter()
            .map(|g| (group_id(g).to_string(), p.count(g)))
            .collect(),
        queued: p.queued(),
        permille: (p.mean_percent() * 10.0).round() as u32,
    }
}

/// A step's kind: its variant in snake case.
pub fn kind_word(k: Kind) -> &'static str {
    match k {
        Kind::Name => "name",
        Kind::Returns => "returns",
        Kind::Arity => "arity",
        Kind::Param => "param",
        Kind::Doc => "doc",
        Kind::Errors => "errors",
        Kind::SeeAlso => "see_also",
        Kind::Ready => "ready",
        Kind::Structure => "structure",
        Kind::Size => "size",
        Kind::Field => "field",
        Kind::Filler => "filler",
        Kind::Same => "same",
        Kind::Range => "range",
        Kind::Bind => "bind",
        Kind::Type => "type",
        Kind::Done => "done",
        Kind::Libc => "libc",
        Kind::SetName => "set_name",
        Kind::SetKind => "set_kind",
        Kind::Values => "values",
        Kind::Gaps => "gaps",
    }
}

/// What is left of a function (ATL-55.6), as atlas-api carries it: each step's kind and position
/// as [`steps`] words them, and its state.
pub fn lefts(left: &[crate::steps::Left]) -> Vec<atlas_api::Left> {
    left.iter()
        .map(|l| atlas_api::Left {
            kind: kind_word(l.kind).into(),
            position: l.position,
            state: state(l.state),
            console: l.console,
        })
        .collect()
}

pub fn state(s: crate::steps::State) -> StepState {
    use crate::steps::State;
    match s {
        State::Done => StepState::Done,
        State::Current => StepState::Current,
        State::Todo => StepState::Todo,
        State::Waiting => StepState::Waiting,
        State::Unsourced => StepState::Unsourced,
    }
}

pub fn open(o: &crate::steps::Open) -> Open {
    Open {
        what: o.what.clone(),
        methods: o.methods.clone(),
        person: o.person,
        element: o.element.clone(),
        ways: o.ways.clone(),
    }
}

/// A function's steps, each with its best proposal and, done, who says what it holds.
pub fn steps(function: &FunctionId, s: &crate::steps::Steps, r: &Reads) -> Steps {
    Steps {
        function: function.clone(),
        steps: s
            .steps
            .iter()
            .map(|x| Step {
                label: x.label.clone(),
                text: x.text.clone(),
                state: state(x.state),
                why: x.why.clone(),
                reason: x.reason.clone(),
                held: x.held.clone(),
                kind: kind_word(x.kind).into(),
                position: x.position,
                form: x.form,
                open: x.open.iter().map(open).collect(),
                notes: x.notes.clone(),
                take: take_of(function, x, s, r),
                origin: origin_of(x, r),
            })
            .collect(),
        done: s.done,
        total: s.total,
        name: s.name.clone(),
        group: group_id(s.group).into(),
        percent: s.percent.round() as u32,
        current: s.current,
    }
}

/// A step's best proposal as atlas-api carries it: the one edit that takes it (ATL-22).
pub fn take(function: &FunctionId, t: &crate::steps::Take) -> StepTake {
    let edit = match t.taking {
        crate::steps::Taking::Name => Edit::FunctionName {
            function: function.clone(),
            name: t.value.clone(),
        },
        crate::steps::Taking::Suggestion { index, rank } => Edit::TakeSuggestion {
            function: function.clone(),
            index,
            rank: rank as u32,
        },
    };
    StepTake {
        value: t.value.clone(),
        from: t.from.clone(),
        by: t.by.clone(),
        edit,
        origin: Origin::of_kind(&t.kind),
    }
}

/// The prototype steps: what the header's declaration is made of. A skipped one blocks ready, a
/// skipped description, errors or see also do not (docs/ui/redesign.md 6).
pub fn prototype_kind(k: Kind) -> bool {
    matches!(k, Kind::Name | Kind::Returns | Kind::Arity | Kind::Param)
}

/// The step's best proposal, for a step a person still has to do (ATL-22, ATL-55.4): the name
/// that hashes to the NID and an argument's first suggestion ([`crate::steps::Take`]); FreeBSD's
/// prototype's return type and argument count, where its page agrees with the measurement; its
/// DESCRIPTION and ERRORS carried; the first page proposed under SEE ALSO; and ready, once every
/// part of the prototype is done. Never one that would be refused: a section carrying refuses is
/// not proposed.
pub fn take_of(
    function: &FunctionId,
    x: &crate::steps::Step,
    all: &crate::steps::Steps,
    r: &Reads,
) -> Option<StepTake> {
    if let Some(t) = &x.take {
        return Some(take(function, t));
    }
    if x.state == crate::steps::State::Done || !x.form {
        return None;
    }
    // Every other choice hangs on a names entry: until the name is taken nothing else is proposed.
    let named = all
        .steps
        .iter()
        .any(|s| s.kind == Kind::Name && s.state == crate::steps::State::Done);
    if !named {
        return None;
    }
    let proposed = |value: String, from: String, edit: Edit, origin: Origin| StepTake {
        value,
        from: vec![from],
        by: Vec::new(),
        edit,
        origin,
    };
    let trees = r.trees.as_slice();
    let by_page = |source: &Source| {
        vec![crate::cite::by(
            &serde_json::to_value(source).unwrap_or(Value::Null),
            trees,
        )]
    };
    let carry = r.carry.as_ref().ok();
    // FreeBSD's prototype, where a page agrees with the measurement, with the line it is on.
    let prototype = || {
        let m = carry?.matched.as_ref()?;
        r.prototypes.iter().find_map(|(_, p)| {
            let (proto, described) = p.as_ref().ok()?;
            (proto.page == m.page).then(|| {
                let source = Source::Freebsd {
                    commit: m.commit.clone(),
                    file: proto.page.clone(),
                    line: proto.line as u64,
                };
                (proto, described.clone(), source)
            })
        })
    };
    let section = |slug: &str| {
        let c = carry?;
        let m = c.matched.as_ref()?;
        c.sections
            .iter()
            .find(|s| s.slug == slug && !s.carried && s.refused.is_empty())
            .map(|s| (s, m))
    };
    match x.kind {
        Kind::Returns => {
            let (proto, described, source) = prototype()?;
            let ty = atlas_shared::types::without_restrict(proto.returns.as_deref()?);
            let by = by_page(&source);
            Some(StepTake {
                by,
                ..proposed(
                    ty.clone(),
                    described,
                    Edit::Returns {
                        function: function.clone(),
                        ty,
                        source,
                        also: vec![],
                    },
                    Origin::Freebsd,
                )
            })
        }
        Kind::Arity => {
            let a = r.arity.as_ref().ok()?;
            // Six measured are the registers full: a page may put more on the stack, which its own
            // bounds then hold.
            let full = atlas_choices::names::MAX_INTEGER_ARITY;
            // Nor a count for a function measured variadic, which check would refuse.
            if a.settled || a.variadic || a.exact.is_some_and(|n| n < full) {
                return None;
            }
            let (proto, described, source) = prototype()?;
            let types: Vec<&str> = proto.params.iter().map(|p| p.ty.as_str()).collect();
            let n = (0..)
                .take_while(|k| {
                    atlas_external::freebsd_compare::integer_index(types.iter().copied(), *k)
                        .is_some()
                })
                .count() as u64;
            (a.values.contains(&n) && a.exact.is_none_or(|exact| n > exact)).then(|| {
                let by = by_page(&source);
                StepTake {
                    by,
                    ..proposed(
                        n.to_string(),
                        described,
                        Edit::Arity {
                            function: function.clone(),
                            arity: n as u32,
                            source,
                            also: vec![],
                        },
                        Origin::Freebsd,
                    )
                }
            })
        }
        Kind::Doc | Kind::Errors => {
            let (slug, carry_section) = match x.kind {
                Kind::Doc => ("description", CarrySection::Description),
                _ => ("errors", CarrySection::Errors),
            };
            let (s, m) = section(slug)?;
            // decision-17: a measured errno-wrapper's ERRORS is proposed entry by entry, each error
            // as the value it returns; another function matched to a page is proposed the page's
            // ERRORS as written, paragraph by paragraph, as before ATL-57 (owner, 2026-10-10).
            let value = if s.by_entry {
                let n = s.paragraphs.iter().filter(|p| p.paragraph.default).count();
                format!(
                    "{n} {} of {}({}), as the values it returns",
                    if n == 1 { "error" } else { "errors" },
                    m.name,
                    m.section
                )
            } else {
                format!("{} of {}({})", s.section, m.name, m.section)
            };
            Some(StepTake {
                by: vec![atlas_api::By::Page {
                    page: format!("{}({})", m.name, m.section),
                    tree: tree_of(&m.label),
                }],
                ..proposed(
                    value,
                    m.label.clone(),
                    Edit::Carry {
                        function: function.clone(),
                        section: carry_section,
                        carried: true,
                        chosen: None,
                    },
                    Origin::Freebsd,
                )
            })
        }
        Kind::SeeAlso => {
            let (head, _) = r.parameters.as_ref().ok()?;
            let p = r
                .see_also
                .as_ref()
                .ok()?
                .iter()
                .find(|p| !head.see_also.contains(&p.page))?
                .clone();
            let page = p.page.clone();
            Some(StepTake {
                by: vec![atlas_api::By::Shares {
                    why: Some(p.why.clone()),
                }],
                ..proposed(
                    page.clone(),
                    see_also_said(&p.why),
                    Edit::SeeAlso {
                        function: function.clone(),
                        page,
                        listed: true,
                    },
                    Origin::Measured,
                )
            })
        }
        Kind::Ready => {
            let prototype_done = all
                .steps
                .iter()
                .filter(|s| prototype_kind(s.kind))
                .all(|s| s.state == crate::steps::State::Done);
            let less = match &x.reason {
                atlas_api::Reason::NotReady { writes_less, .. } => writes_less.as_ref(),
                _ => None,
            };
            // ATL-76: the count is 0 and the empty list is all the header waits for: (void)
            // first, resting on what settled the count. Never the mark while it would be refused.
            if let Some(w) = less {
                if !w.takes_none {
                    return None;
                }
                let measured = all.steps.iter().any(|s| {
                    s.kind == Kind::Arity
                        && matches!(s.held, Some(atlas_api::Held::Count { measured: true, .. }))
                });
                return Some(StepTake {
                    by: vec![if measured {
                        atlas_api::By::Measured
                    } else {
                        atlas_api::By::Judgement
                    }],
                    ..proposed(
                        "(void)".into(),
                        if measured {
                            "measured: no caller passes an argument, floor and ceiling 0".into()
                        } else {
                            "the argument count you chose, 0, with its source".into()
                        },
                        Edit::NoArguments {
                            function: function.clone(),
                        },
                        if measured {
                            Origin::Measured
                        } else {
                            Origin::Person
                        },
                    )
                });
            }
            prototype_done.then(|| StepTake {
                by: vec![atlas_api::By::Judgement],
                ..proposed(
                    "ready".into(),
                    "your judgement: the entry says what it can".into(),
                    Edit::Ready {
                        function: function.clone(),
                        ready: true,
                    },
                    Origin::Person,
                )
            })
        }
        _ => None,
    }
}

/// Who says what a step done holds (ATL-55.4): the source backing it, by its kind; the name and
/// what the measurement fixes are measured; a section carried is FreeBSD's; SEE ALSO and ready are
/// the person's. `None` for a step not done.
pub fn origin_of(x: &crate::steps::Step, r: &Reads) -> Option<Origin> {
    if x.state != crate::steps::State::Done {
        return None;
    }
    let by = |c: Option<&crate::cite::Cited>| c.map(|c| Origin::of_kind(&c.kind));
    let (head, params) = r.parameters.as_ref().ok()?;
    let carried = |slug: &str| {
        r.carry
            .as_ref()
            .ok()
            .is_some_and(|c| c.sections.iter().any(|s| s.slug == slug && s.carried))
    };
    match x.kind {
        Kind::Name => Some(Origin::Measured),
        Kind::Returns => by(head.sourced.get("returns")).or(Some(Origin::Measured)),
        Kind::Arity if head.variadic => by(head.sourced.get("variadic")).or(Some(Origin::Measured)),
        Kind::Arity => match r.arity.as_ref().ok() {
            // A chosen count's source says who, the integer count measured or not (ATL-78).
            Some(a) if a.exact.is_none() || a.chosen.is_some() => {
                by(a.sourced.get("arity")).or(Some(Origin::Measured))
            }
            _ => Some(Origin::Measured),
        },
        Kind::Param => {
            let p = params
                .iter()
                .find(|p| x.position.is_some() && p.argument == x.position)?;
            by(p.sourced.get("name"))
                .or(by(p.sourced.get("type")))
                .or(Some(Origin::Measured))
        }
        Kind::Doc => {
            by(head.sourced.get("doc")).or(carried("description").then_some(Origin::Freebsd))
        }
        Kind::Errors => by(head.sourced.get("errors"))
            .or(by(head.sourced.get("returns_doc")))
            .or(carried("errors").then_some(Origin::Freebsd)),
        Kind::SeeAlso | Kind::Ready => Some(Origin::Person),
        Kind::Libc => Some(Origin::Freebsd),
        _ => None,
    }
}

/// What the header block and the status say of a function, and libc's declaration of it.
pub struct Said {
    pub header: Vec<String>,
    /// The declaration the header carries beside the names entry's as written (ATL-54).
    pub carried: Option<atlas_generate::generate::Carried>,
    pub status: Vec<String>,
    pub libc: Option<LibcDeclared>,
}

/// Everything one function's views are drawn from, read once.
pub struct Reads {
    pub steps: Result<crate::steps::Steps, Refusal>,
    pub parameters: Result<(Head, Vec<crate::workbench::Param>), Refusal>,
    pub declaration: Result<Said, Refusal>,
    pub findings: Result<Vec<crate::findings::Finding>, Refusal>,
    pub callers: Result<crate::xrefs::Sites, Refusal>,
    /// How the callers use the result (ps4-abi ABI-28).
    pub result_use: Result<crate::result_use::Uses, Refusal>,
    /// The values the result takes (ATL-86).
    pub result_values: Result<crate::result_values::Values, Refusal>,
    pub progress: Result<Option<atlas_generate::reader::EntryView>, Refusal>,
    pub see_also: Result<Vec<atlas_api::SeeAlsoProposal>, Refusal>,
    pub freebsd: Result<Vec<crate::workbench::FreeBsdPage>, Refusal>,
    pub arity: Result<crate::ArityChoice, Refusal>,
    pub carry: Result<crate::workbench::CarryView, Refusal>,
    /// The first name each parameter's argument flow proposes, by position, where one does.
    pub flows: Vec<Option<String>>,
    /// Each pinned tree's prototype of the function, where its page agrees with the measurement
    /// ([`crate::Session::freebsd_proposals`]): what returns and the argument count are proposed
    /// from (ATL-55.4).
    pub prototypes: Vec<(String, crate::Proposal)>,
    /// The pinned FreeBSD trees, as a source names them by commit.
    pub trees: Vec<atlas_external::Tree>,
    /// The function's library, and every library opened with the file name of its image: where a
    /// call site's code can be shown.
    pub library: String,
    pub libraries: Vec<(String, String)>,
    /// The library's constant sets, each a type a return may spell (decision-24).
    pub set_types: Vec<atlas_api::SetType>,
    /// The width the return is established at (decision-24: what a set of one's own made from the
    /// return type step is a typedef of), where the measurement establishes one (ATL-85), and what
    /// it rests on; none where the entry's own reading of the code gives it (atl-107.81).
    pub return_bits: Option<(u64, Option<String>)>,
    /// decision-25: the names Sony's image gives the error codes the function returns or lists.
    pub error_names: Vec<atlas_api::ErrorNameProposal>,
}

fn mark(mark: &str, word: &str) -> Option<Mark> {
    Some(Mark {
        word: word.into(),
        mark: mark.into(),
    })
}

fn decl(text: impl Into<String>, m: Option<Mark>) -> DeclPart {
    DeclPart {
        text: text.into(),
        mark: m,
    }
}

/// What C writes before and after the name declared with `ty`, a function pointer; `None` for any
/// other type, and for one that cannot be read, which is shown as it is.
fn around(ty: &str) -> Option<(String, String)> {
    let f = described::has_signature(ty)
        .then(|| described::FunctionPointer::read(ty).ok())
        .flatten()?;
    let (before, after) = f.around();
    Some((format!("{before}{}", f.gap()), after.to_string()))
}

/// The declaration line marked part by part (serve's page's declLine, or libc's), its status
/// lines, the header block and every source as a chip.
pub fn declaration(f: &FunctionId, r: &Reads) -> Result<Declaration, Refusal> {
    let d = r.declaration.as_ref().map_err(Clone::clone)?;
    let (head, params) = r.parameters.as_ref().map_err(Clone::clone)?;
    let mut parts = Vec::new();
    let mut none = None;
    match &d.libc {
        Some(LibcDeclared::Agrees(libc)) => {
            if let Some(ret) = &libc.returns {
                parts.push(decl(format!("{ret} "), mark("●", "sourced")));
            }
            parts.push(decl(libc.name.clone(), mark("●", "sourced")));
            parts.push(decl("(", None));
            for (i, x) in libc.params.iter().enumerate() {
                if i > 0 {
                    parts.push(decl(", ", None));
                }
                parts.push(decl(x.text.clone(), mark("●", "sourced")));
            }
            parts.push(decl(");", None));
        }
        Some(LibcDeclared::Disagrees {
            tree, page, wrong, ..
        }) => {
            none = Some(format!(
                "libc's page {tree} {page} disagrees with the measurement: {}. Nothing is declared; libc declares it (decision-17).",
                wrong.join("; ")
            ));
        }
        None => {
            // What a returned function pointer writes after the function's list.
            let mut after = None;
            match &head.returns {
                Some(ret) => {
                    let m = if head.returns_sourced.unwrap_or(false) {
                        mark("●", "sourced")
                    } else {
                        mark("×", "unsourced")
                    };
                    match around(ret) {
                        Some((before, rest)) => {
                            parts.push(decl(before, m.clone()));
                            after = Some(decl(rest, m));
                        }
                        None => parts.push(decl(format!("{ret} "), m)),
                    }
                }
                None => parts.push(decl("? ", mark("○", "unknown"))),
            }
            match &head.name {
                Some(name) => parts.push(decl(name.clone(), mark("●", "sourced"))),
                None => parts.push(decl(f.function.clone(), mark("○", "unknown"))),
            }
            parts.push(decl("(", None));
            for (i, x) in params.iter().enumerate() {
                if i > 0 {
                    parts.push(decl(", ", None));
                }
                // What a function pointer writes after the name, marked as its type is.
                let mut after = None;
                let d = x.declared.clone().unwrap_or_default();
                let unsourced = |part: &str| x.unsourced.iter().any(|u| u == part);
                match d.spelling.as_deref() {
                    Some(ty) => {
                        let measured = d
                            .sources()
                            .iter()
                            .any(|s| s.kind.as_deref() == Some("measurement") && s.backs("type"));
                        let m = if unsourced("type") {
                            mark("×", "unsourced")
                        } else if measured {
                            mark("◐", "measured")
                        } else {
                            mark("●", "sourced")
                        };
                        match around(ty) {
                            Some((before, rest)) => {
                                parts.push(decl(before, m.clone()));
                                after = Some(decl(rest, m));
                            }
                            None => parts.push(decl(ty, m)),
                        }
                    }
                    // An argument measured or counted is always said.
                    None => parts.push(decl(
                        format!("arg{}", x.argument.unwrap_or(x.position)),
                        if x.seen {
                            mark("◐", "measured")
                        } else {
                            // Counted by the chosen arity alone.
                            mark("○", "unknown")
                        },
                    )),
                }
                if let Some(name) = d.name.as_deref() {
                    if after.is_none() {
                        parts.push(decl(" ", None));
                    }
                    let m = if unsourced("name") {
                        mark("×", "unsourced")
                    } else {
                        mark("●", "sourced")
                    };
                    parts.push(decl(name, m));
                }
                parts.extend(after);
            }
            if head.variadic {
                parts.push(decl(if params.is_empty() { "..." } else { ", ..." }, None));
            }
            match after {
                Some(rest) => parts.extend([decl(")", None), rest, decl(";", None)]),
                None => parts.push(decl(");", None)),
            }
        }
    }
    let mut sources: Vec<Cited> = Vec::new();
    for c in head
        .cited
        .iter()
        .chain(params.iter().flat_map(|p| &p.cited))
    {
        if !sources.iter().any(|x| x.label == c.label) {
            sources.push(cited(c));
        }
    }
    // ATL-54: the header's own declaration, by the generator's code, and why it is not the
    // entry's as written where it is not. libc declares a linked function, never a header here.
    let in_header = d
        .carried
        .as_ref()
        .filter(|_| d.libc.is_none())
        .map(in_header);
    Ok(Declaration {
        function: f.clone(),
        parts,
        none,
        header: d.header.clone(),
        in_header,
        status: d.status.clone(),
        sources,
    })
}

/// The declaration the header carries, by the generator's code, and why it is not the entry's as
/// written where it is not (ATL-54): the declaration's line, and the result's status (ATL-55.4).
pub fn in_header(c: &atlas_generate::generate::Carried) -> InHeader {
    InHeader {
        c: c.header.text(),
        cxx: c.header.cxx(),
        differs: c.differs().then(|| {
            c.unspecified.clone().map_or_else(
                || "the header declares otherwise".to_string(),
                |why| format!("the header claims nothing of its arguments: {why}"),
            )
        }),
    }
}

/// A tree's label as [`atlas_external::freebsd_carry::Match`] has it (`FreeBSD 11 @ 5ed7eb0d97ba`),
/// as a source names it: `FreeBSD 11`.
fn tree_of(label: &str) -> String {
    label.split(" @ ").next().unwrap_or(label).to_string()
}

/// A page of a tree by its path (`lib/libc/sys/rename.2`), as a manual page is asked:
/// `rename(2)`; a path that is no page, as it is, section empty.
fn page_id(path: &str) -> atlas_api::PageId {
    let file = path.rsplit('/').next().unwrap_or(path);
    match file.rsplit_once('.') {
        Some((name, section)) if section.chars().all(|c| c.is_ascii_digit()) => atlas_api::PageId {
            name: name.into(),
            section: section.into(),
        },
        _ => atlas_api::PageId {
            name: file.into(),
            section: String::new(),
        },
    }
}

/// A prototype as its page declares it: `int rename(const char *from, const char *to);`.
fn prototype_text(p: &atlas_external::freebsd_man::Prototype) -> String {
    let params: Vec<String> = p
        .params
        .iter()
        .map(|q| match &q.name {
            Some(n) if described::has_signature(&q.ty) => described::declare(&q.ty, Some(n)),
            Some(n) if q.ty.ends_with('*') => format!("{}{n}", q.ty),
            Some(n) => format!("{} {n}", q.ty),
            None => q.ty.clone(),
        })
        .chain(p.variadic.then(|| "...".to_string()))
        .collect();
    let returns = p.returns.as_deref().unwrap_or("int");
    if described::has_signature(returns) {
        let function = format!("{}({})", p.name, params.join(", "));
        return format!("{};", described::declare(returns, Some(&function)));
    }
    let sep = if returns.ends_with('*') { "" } else { " " };
    format!("{returns}{sep}{}({});", p.name, params.join(", "))
}

/// An entry the measurement says.
fn measured(fact: Fact, at: Vec<Where>, precise: String) -> EvidenceEntry {
    EvidenceEntry {
        fact,
        origin: Some(Origin::Measured),
        at,
        precise,
    }
}

/// An entry for what could not be read, why on hover.
fn unread(r: &Refusal) -> EvidenceEntry {
    EvidenceEntry {
        fact: Fact::Unread,
        origin: None,
        at: Vec::new(),
        precise: r.to_string(),
    }
}

/// A sample call site as the usage protocol names it (`libSceTiny.sprx:fn_6e0:0x6ee`).
fn site_of(sample: &str) -> Option<Where> {
    let mut parts = sample.rsplitn(3, ':');
    let address = u64::from_str_radix(parts.next()?.trim_start_matches("0x"), 16).ok()?;
    let function = parts.next()?.to_string();
    let module = parts.next()?.to_string();
    Some(Where::Site {
        module,
        function,
        address,
        corpus: None,
        opens: None,
    })
}

/// The corpus a site's image is of, as a place names it: none for the system modules.
fn corpus_of(corpus: &str) -> Option<String> {
    (corpus != atlas_measure::xrefs::SYSTEM).then(|| corpus.to_string())
}

/// The function a call site lies in, where the project can show its code (ATL-55.12b): one of
/// the function's own image (`own`), or of a library opened (read only there, as any other
/// library's), by its label: an unexported start `fn_<address>` as it is, a name by the NID it
/// hashes to. A corpus's image is no library opened.
fn opens(
    library: &str,
    libraries: &[(String, String)],
    (corpus, image, own, label): (&str, &str, bool, &str),
) -> Option<FunctionId> {
    let of = if own {
        library.to_string()
    } else if corpus == atlas_measure::xrefs::SYSTEM {
        // The library measured from that image, whatever its name; the one named as the image is,
        // where two are.
        let file = image.rsplit('/').next()?;
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let of = |named: bool| {
            libraries
                .iter()
                .find(|(library, image)| image == file && (!named || library == stem))
        };
        of(true).or_else(|| of(false))?.0.clone()
    } else {
        return None;
    };
    let function = if label.starts_with("fn_") {
        label.to_string()
    } else if label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        atlas_shared::nid(label)
    } else {
        return None;
    };
    Some(FunctionId::base(of, function))
}

/// How the callers use the result (ps4-abi ABI-28), one entry: atlas-measure's counts of each set
/// of programs summed, every call site counted where it is seen, and on hover each set's source,
/// each site's first use, and the method and assumptions (a read bounds the width from below and
/// never gives the type).
fn result_use(uses: &crate::result_use::Uses, r: &Reads) -> EvidenceEntry {
    let mut at = Vec::new();
    let mut precise = Vec::new();
    for g in &uses.groups {
        let s = &g.summary;
        precise.push(format!(
            "{} — {}",
            g.corpus,
            s["source"].as_str().unwrap_or("(no source recorded)")
        ));
        for (id, image, used) in &g.sites {
            let Some(Where::Site {
                module,
                function,
                address,
                ..
            }) = site_of(id)
            else {
                continue;
            };
            let own = !uses.own_image.is_empty() && *image == uses.own_image;
            let opens = opens(
                &r.library,
                &r.libraries,
                (&g.corpus, &module, own, &function),
            );
            precise.push(format!("  {id}: {}", first_use(used)));
            at.push(Where::Site {
                module,
                function,
                address,
                corpus: corpus_of(&g.corpus),
                opens,
            });
        }
    }
    // The method and the assumptions are one for every set: atlas-measure's.
    if let Some(s) = uses.groups.first().map(|g| &g.summary) {
        for k in ["assumes", "method", "task"] {
            precise.push(format!(
                "{k}: {}",
                s[k].as_str().unwrap_or("(none recorded)")
            ));
        }
    }
    measured(uses.fact(), at, precise.join("\n"))
}

/// The values the result takes (ATL-86) as one fact, each compare's place a site of its caller (a
/// site in the function's own image, or a library opened, a link, as the call sites are): what
/// the returns step's evidence shows and the family panel proposes, one reading.
fn values_fact(values: &crate::result_values::Values, r: &Reads) -> Fact {
    let site = |corpus: &str, id: &str, image: &str, address: u64| {
        let Some(Where::Site {
            module, function, ..
        }) = site_of(id)
        else {
            return None;
        };
        let own = !values.own_image.is_empty() && image == values.own_image;
        let opens = opens(&r.library, &r.libraries, (corpus, &module, own, &function));
        Some(Where::Site {
            module,
            function,
            address,
            corpus: corpus_of(corpus),
            opens,
        })
    };
    values.fact(&site)
}

/// A value of `bits` bits as a signed integer of `width` bits: its low `width` bits, sign
/// extended, where it is wider; as it is where it is not (a value compared at fewer bits is that
/// value), or where no width is measured.
pub fn at_width(value: i64, bits: u64, width: Option<u64>) -> i64 {
    match width {
        Some(w @ 1..=63) if bits > w => {
            let shift = 64 - w as u32;
            (value << shift) >> shift
        }
        _ => value,
    }
}

/// ATL-86: what the family panel proposes for a type of its own of a return, from the values its
/// result takes ([`Fact::ResultValues`]): every value returned or compared, one value once at
/// `width` (the base's bits), in order of value, each with every place it is seen and the source
/// a row takes there, a reading of that instruction in its image (a caller corpus's with its
/// corpus, as citing the line writes it); and the ways out that leave no constant.
pub fn own_values(
    fact: &Fact,
    width: Option<u64>,
) -> (Vec<atlas_api::OwnValue>, Vec<(atlas_api::NoValue, u64)>) {
    let Fact::ResultValues {
        returned,
        unsettled,
        compared,
        ..
    } = fact
    else {
        return (Vec::new(), Vec::new());
    };
    let mut by_value: std::collections::BTreeMap<i64, Vec<(Where, Source)>> =
        std::collections::BTreeMap::new();
    for v in returned.iter().chain(compared) {
        let seen = by_value
            .entry(at_width(v.value, v.bits, width))
            .or_default();
        for w in &v.at {
            let source = match w {
                Where::Code { module, address } => Source::Reading {
                    corpus: None,
                    image: module.clone(),
                    at: format!("{address:#x}"),
                },
                Where::Site {
                    module,
                    address,
                    corpus,
                    ..
                } => Source::Reading {
                    corpus: corpus.clone(),
                    image: module.clone(),
                    at: format!("{address:#x}"),
                },
                _ => continue,
            };
            if !seen.iter().any(|(x, _)| x == w) {
                seen.push((w.clone(), source));
            }
        }
    }
    let values = by_value
        .into_iter()
        .map(|(value, seen)| atlas_api::OwnValue { value, seen })
        .collect();
    (values, unsettled.clone())
}

/// The values the result takes (ATL-86), one entry: each constant a way out of the function's code
/// leaves, seen where the code sets it, and each constant a caller compares the result with, seen
/// at the compare (a site in the function's own image a link, as the call sites are); on hover
/// every way out with what it leaves or why nothing, each set of programs' source, each site's
/// compares with their jumps and where its reading stopped, and the methods and assumptions.
fn result_values(values: &crate::result_values::Values, r: &Reads) -> EvidenceEntry {
    let mut precise = Vec::new();
    match (&values.returned, &values.not_read) {
        (Some(rv), _) => {
            for e in &rv.exits {
                let what = match (&e.none, &e.value) {
                    (None, Some(v)) => format!(
                        "{v} ({}, {} bits), set at {}",
                        e.signed.unwrap_or_default(),
                        e.bits.unwrap_or_default(),
                        e.set_at.as_deref().unwrap_or("?")
                    ),
                    (Some(why), _) => format!(
                        "no constant: {why}{}{}",
                        e.set_at
                            .as_deref()
                            .map(|a| format!(" at {a}"))
                            .unwrap_or_default(),
                        e.to.as_deref()
                            .map(|a| format!(" to {a}"))
                            .unwrap_or_default()
                    ),
                    _ => "(nothing recorded)".to_string(),
                };
                precise.push(format!(
                    "way out at {} (code of {}): {what}",
                    e.at, e.function
                ));
            }
            for (k, v) in [("method", &rv.method), ("assumes", &rv.assumes)] {
                precise.push(format!(
                    "{k}: {}",
                    v.as_deref().unwrap_or("(none recorded)")
                ));
            }
        }
        (None, Some(why)) => precise.push(format!("the function's code was not read: {why}")),
        (None, None) => precise.push("no way out of the function is measured".to_string()),
    }
    for g in &values.groups {
        precise.push(format!(
            "{} — {}",
            g.corpus,
            g.summary["source"]
                .as_str()
                .unwrap_or("(no source recorded)")
        ));
        for (id, _, read) in &g.sites {
            let compares: Vec<String> = read
                .compared
                .iter()
                .map(|c| {
                    format!(
                        "{} ({}) at {}{}",
                        c.value,
                        c.signed,
                        c.at,
                        match &c.jump {
                            Some(Some(j)) => format!(", {} to {}", j.condition, j.target),
                            _ => String::new(),
                        }
                    )
                })
                .collect();
            let ends: Vec<String> = read
                .ends
                .iter()
                .map(|e| match e["at"].as_str() {
                    Some(at) => format!("{} at {at}", e["end"].as_str().unwrap_or("?")),
                    None => e["end"].as_str().unwrap_or("?").to_string(),
                })
                .collect();
            precise.push(format!(
                "  {id}: {}; ends: {}{}",
                if compares.is_empty() {
                    "compared with no constant".to_string()
                } else {
                    format!("compared with {}", compares.join(", "))
                },
                ends.join(", "),
                if read.complete {
                    ""
                } else {
                    " (not every path read)"
                }
            ));
        }
    }
    if let Some(s) = values.groups.first().map(|g| &g.summary) {
        for k in ["method", "assumes"] {
            precise.push(format!(
                "callers' {k}: {}",
                s[k].as_str().unwrap_or("(none recorded)")
            ));
        }
    }
    let fact = values_fact(values, r);
    let mut at = Vec::new();
    if let Fact::ResultValues {
        returned, compared, ..
    } = &fact
    {
        for p in returned.iter().chain(compared).flat_map(|v| &v.at) {
            if !at.contains(p) {
                at.push(p.clone());
            }
        }
    }
    measured(fact, at, precise.join("\n"))
}

/// A call site's first use of the result, as measured/ records it, in the backend's words.
fn first_use(used: &serde_json::Value) -> String {
    let at = used["at"].as_str().unwrap_or("?");
    match used["by"].as_str() {
        Some("read") => format!(
            "read {} bits at {at}{}{}",
            used["bits"],
            match used["extend"].as_str() {
                Some(e) => format!(", {e}-extended"),
                None => String::new(),
            },
            if used["address"] == true {
                ", as an address"
            } else {
                ""
            }
        ),
        Some("overwritten") => format!("written over at {at} before any read"),
        Some("returned") => format!("returned unread at {at}"),
        Some("call_before") => format!(
            "another call first, at {}",
            used["call_at"].as_str().unwrap_or("?")
        ),
        _ => used.to_string(),
    }
}

/// The argument a fact is of, where it is of one.
fn position_of(f: &Fact) -> Option<usize> {
    match f {
        Fact::Class { position, .. }
        | Fact::Width { position, .. }
        | Fact::Use { position, .. }
        | Fact::Flow { position, .. } => Some(*position),
        _ => None,
    }
}

/// What bears on the step, each entry a fact with who says so and where it is seen (ATL-55.12):
/// the findings the step names, its argument's alone on an argument's step; the call sites as
/// one entry; FreeBSD's pages with the prototype each declares; the pages proposed; an argument's
/// suggestions; what progress counts settled and what is still open, each with what could
/// settle it. The header's own lines are the result's, never repeated here.
pub fn evidence(step: &crate::steps::Step, r: &Reads) -> Vec<EvidenceEntry> {
    let mut out = Vec::new();
    let position = step.position.filter(|_| step.kind == Kind::Param);
    let names_finding = step
        .evidence
        .iter()
        .any(|e| matches!(e, Evidence::Finding { .. }));
    match &r.findings {
        Err(e) if names_finding => out.push(unread(e)),
        Err(_) => {}
        Ok(findings) => {
            for i in step.evidence.iter().filter_map(|e| match e {
                Evidence::Finding { index, .. } => Some(*index),
                _ => None,
            }) {
                let Some(f) = findings.get(i) else { continue };
                let precise = f.detail().join("\n");
                let mut at: Vec<Where> = match &f.module {
                    Some(module) => {
                        f.at.iter()
                            .map(|a| Where::Code {
                                module: module.clone(),
                                address: *a,
                            })
                            .collect()
                    }
                    None => Vec::new(),
                };
                at.extend(f.sample.as_ref().and_then(|(_, s)| site_of(s)));
                for fact in &f.facts {
                    if let (Some(p), Some(q)) = (position, position_of(fact)) {
                        if p != q {
                            continue;
                        }
                    }
                    let at = match fact {
                        Fact::Run { run, .. } => vec![Where::Run { run: run.clone() }],
                        _ => at.clone(),
                    };
                    out.push(measured(fact.clone(), at, precise.clone()));
                }
            }
        }
    }
    for e in &step.evidence {
        match e {
            Evidence::Callers => out.push(match &r.callers {
                Ok(c) => {
                    let mut corpora: Vec<String> = Vec::new();
                    for row in &c.rows {
                        if !corpora.contains(&row.corpus) {
                            corpora.push(row.corpus.clone());
                        }
                    }
                    measured(
                        Fact::CallSites {
                            count: c.rows.len(),
                            corpora,
                        },
                        c.rows
                            .iter()
                            .map(|row| Where::Site {
                                module: row.image.clone(),
                                function: row.function.clone(),
                                address: row.at,
                                corpus: corpus_of(&row.corpus),
                                opens: opens(
                                    &r.library,
                                    &r.libraries,
                                    (&row.corpus, &row.image, row.measured_image, &row.function),
                                ),
                            })
                            .collect(),
                        c.rows
                            .iter()
                            .map(|row| row.text.clone())
                            .collect::<Vec<_>>()
                            .join("\n"),
                    )
                }
                Err(e) => unread(e),
            }),
            Evidence::ResultUse => out.push(match &r.result_use {
                Ok(uses) => result_use(uses, r),
                Err(e) => unread(e),
            }),
            Evidence::ResultValues => out.push(match &r.result_values {
                Ok(values) => result_values(values, r),
                Err(e) => unread(e),
            }),
            Evidence::Page => match &r.freebsd {
                Ok(pages) if pages.is_empty() => out.push(EvidenceEntry {
                    fact: Fact::NoPage,
                    origin: Some(Origin::Freebsd),
                    at: Vec::new(),
                    precise: String::new(),
                }),
                Ok(pages) => {
                    for p in pages {
                        let prototype = r.prototypes.iter().find_map(|(_, x)| {
                            let (proto, _) = x.as_ref().ok()?;
                            (proto.page == p.manual.page).then(|| prototype_text(proto))
                        });
                        let line = r.prototypes.iter().find_map(|(_, x)| {
                            let (proto, _) = x.as_ref().ok()?;
                            (proto.page == p.manual.page).then_some(proto.line as u64)
                        });
                        out.push(EvidenceEntry {
                            fact: Fact::PageAgrees {
                                page: p.manual.page.clone(),
                                prototype,
                            },
                            origin: Some(Origin::Freebsd),
                            at: vec![Where::Page {
                                page: page_id(&p.manual.page),
                                tree: p
                                    .manual
                                    .trees
                                    .iter()
                                    .map(|t| tree_of(t))
                                    .collect::<Vec<_>>()
                                    .join(", "),
                                line,
                            }],
                            precise: p.manual.agrees.to_string(),
                        });
                    }
                }
                Err(e) => out.push(unread(e)),
            },
            Evidence::SeeAlso => out.push(match &r.see_also {
                Ok(all) => measured(
                    Fact::SeeAlso {
                        pages: all.iter().map(|p| p.page.clone()).collect(),
                        why: all.clone(),
                    },
                    Vec::new(),
                    String::new(),
                ),
                Err(e) => unread(e),
            }),
            Evidence::Param { position } => match &r.parameters {
                Ok((_, params)) => {
                    // What was measured of it is the findings' (its use, its width): only what
                    // is proposed is added.
                    if let Some(x) = params.iter().find(|x| x.argument == Some(*position)) {
                        for sg in &x.suggestions {
                            let origin = sg
                                .backing
                                .first()
                                .map_or(Origin::Measured, |b| Origin::of_kind(&b.cited.kind));
                            out.push(EvidenceEntry {
                                fact: Fact::Suggestion {
                                    rank: sg.rank as u32,
                                    name: sg.name.clone(),
                                    ty: sg.ty.clone(),
                                    by: sg
                                        .backing
                                        .iter()
                                        .map(|b| crate::cite::by(&b.source, &r.trees))
                                        .collect(),
                                    chosen: x
                                        .declared
                                        .as_ref()
                                        .and_then(|d| d.name.as_deref())
                                        .map(|n| n == sg.name),
                                },
                                origin: Some(origin),
                                at: Vec::new(),
                                precise: sg
                                    .backing
                                    .iter()
                                    .map(|b| match &b.note {
                                        Some(n) => format!("{}: {n}", b.cited.label),
                                        None => b.cited.label.clone(),
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n"),
                            });
                        }
                    }
                }
                Err(e) => out.push(unread(e)),
            },
            Evidence::Progress => match &r.progress {
                Ok(None) => {}
                Ok(Some(p)) => {
                    // Board Main: ready is a judgement, its evidence the checklist: how many
                    // values each kind of source gives, then what is still pending.
                    out.push(EvidenceEntry {
                        fact: Fact::Judgement,
                        origin: Some(Origin::Person),
                        at: Vec::new(),
                        precise: String::new(),
                    });
                    if let Ok(steps) = &r.steps {
                        for origin in [
                            Origin::Freebsd,
                            Origin::Measured,
                            Origin::Person,
                            Origin::Model,
                        ] {
                            let of: Vec<atlas_api::StepRef> = steps
                                .steps
                                .iter()
                                .filter(|x| x.kind != Kind::Ready)
                                .filter(|x| origin_of(x, r) == Some(origin))
                                .map(|x| atlas_api::StepRef {
                                    kind: kind_word(x.kind).into(),
                                    position: x.position,
                                })
                                .collect();
                            if !of.is_empty() {
                                out.push(EvidenceEntry {
                                    fact: Fact::Sourced {
                                        count: of.len(),
                                        steps: of,
                                    },
                                    origin: Some(origin),
                                    at: Vec::new(),
                                    precise: String::new(),
                                });
                            }
                        }
                    }
                    let open = r
                        .steps
                        .as_ref()
                        .map(|s| s.steps.iter().any(|x| !x.open.is_empty()))
                        .unwrap_or(true);
                    if !open && p.faults.is_empty() {
                        out.push(measured(Fact::NothingPending, Vec::new(), p.next.clone()));
                        continue;
                    }
                    out.push(measured(
                        Fact::Progress {
                            established: p.established,
                            applicable: p.applicable,
                        },
                        Vec::new(),
                        p.next.clone(),
                    ));
                    // Each element still open, with what could settle it: the steps' own.
                    if let Ok(steps) = &r.steps {
                        for o in steps.steps.iter().flat_map(|s| &s.open) {
                            out.push(measured(
                                Fact::Open {
                                    element: o.element.clone(),
                                    ways: o.ways.clone(),
                                },
                                Vec::new(),
                                format!("{} — {}", o.what, o.methods),
                            ));
                        }
                    }
                }
                Err(e) => out.push(unread(e)),
            },
            _ => {}
        }
    }
    out
}

fn field(
    of: FieldOf,
    label: &str,
    value: Vec<String>,
    source: Option<Cited>,
    unsourced: bool,
) -> FillField {
    FillField {
        of,
        label: label.into(),
        value,
        source,
        unsourced,
    }
}

fn opt(v: &Option<String>) -> Vec<String> {
    v.iter().cloned().collect()
}

/// ATL-85: the base a set of one's own of `bits` bits proposes: the fixed-width signed integer of
/// that width (the panel makes it unsigned for flags), where it is one of decision-24's.
/// ATL-85: the source the type of its own is offered to rest on: the width it is measured at,
/// a measurement's fact.
fn measured_width(fact: String) -> atlas_api::SourceLine {
    let pick = atlas_api::Source::Measurement { fact };
    atlas_api::SourceLine {
        label: pick.words(),
        pick,
    }
}

/// A step's form, from the part of the names entry it settles (serve's editor.js drawStepForm).
pub fn fill_in(
    at: &StepAt,
    step: &crate::steps::Step,
    all: &crate::steps::Steps,
    r: &Reads,
    carry: Option<&CarryView>,
) -> Result<FillIn, Refusal> {
    let mut fill = FillIn {
        at: at.clone(),
        form: step.form,
        fields: vec![],
        locked: vec![],
        notes: vec![],
        arity: None,
        carry: vec![],
        see_also: None,
        ready: None,
        suggestions: vec![],
        flow: None,
        take: None,
        measure: None,
        untakeable: None,
        types: vec![],
        own: None,
        error_names: vec![],
    };
    fill.take = take_of(&at.function, step, all, r);
    // decision-25: the errors step and the return type step propose Sony's name of each error
    // code the function returns or lists, each taken on its own.
    if matches!(step.kind, Kind::Errors | Kind::Returns) {
        fill.error_names.clone_from(&r.error_names);
    }
    if !fill.form {
        return Ok(fill);
    }
    let (head, params) = r.parameters.as_ref().map_err(Clone::clone)?;
    let sourced = |s: &std::collections::BTreeMap<String, crate::cite::Cited>, part: &str| {
        s.get(part).map(cited)
    };
    let unsourced = |u: &[String], part: &str| u.iter().any(|x| x == part);
    match step.kind {
        Kind::Name => fill
            .fields
            .push(field(FieldOf::Name, "name", opt(&head.name), None, false)),
        Kind::Returns => {
            fill.fields.push(field(
                FieldOf::Returns,
                "returns",
                opt(&head.returns),
                sourced(&head.sourced, "returns"),
                unsourced(&head.unsourced, "returns"),
            ));
            // decision-24: the library's sets, each a type it may return.
            fill.types.clone_from(&r.set_types);
            // ATL-85: a type of its own, a typedef of the width the return is established at.
            // ATL-86: the values its result is seen to take, proposed as its rows.
            let base = r
                .return_bits
                .as_ref()
                .and_then(|(b, _)| atlas_choices::constant_sets::base_like(*b, None));
            let (values, unsettled) = match &r.result_values {
                Ok(v) => own_values(
                    &values_fact(v, r),
                    base.as_ref().and(r.return_bits.as_ref().map(|(b, _)| *b)),
                ),
                Err(_) => (Vec::new(), Vec::new()),
            };
            fill.own = Some(atlas_api::OwnType {
                of: atlas_api::OwnFor::Returns {
                    function: at.function.clone(),
                },
                base,
                source: r.return_bits.as_ref().and_then(|(b, rests)| {
                    let rests = rests.as_ref()?;
                    Some(measured_width(format!(
                        "it returns a {b}-bit value: {rests}"
                    )))
                }),
                values,
                unsettled,
            });
        }
        // No count to choose: the parameters the entry lists are the fixed ones.
        Kind::Arity if head.variadic => fill.notes.push(format!(
            "it takes a variable list after its parameters{}",
            head.sourced
                .get("variadic")
                .map_or_else(String::new, |c| format!(", by {}", c.label))
        )),
        Kind::Arity => {
            let a = r.arity.as_ref().map_err(Clone::clone)?;
            let values: Vec<u32> = a.values.iter().map(|x| *x as u32).collect();
            let bound = |word: &str| -> Option<u32> {
                let mut w = a.bounds.split_whitespace();
                while let Some(x) = w.next() {
                    if x == word {
                        return w.next()?.parse().ok();
                    }
                }
                None
            };
            let (floor, ceiling) = (bound("floor"), bound("ceiling"));
            let says = values
                .iter()
                .map(|v| {
                    if Some(*v) == floor {
                        "= floor".to_string()
                    } else if Some(*v) == ceiling {
                        "= ceiling".to_string()
                    } else {
                        String::new()
                    }
                })
                .collect();
            let chosen = a.chosen.map(|c| c as u32);
            if let (Some(n), Some(stack)) = (
                a.chosen
                    .filter(|n| *n > atlas_choices::names::MAX_INTEGER_ARITY),
                &a.stack,
            ) {
                fill.notes.push(format!(
                    "{} of the {n} on the stack, by the source of the count: {stack}",
                    atlas_choices::names::stack_arguments(n, 0)
                ));
            }
            fill.arity = Some(ArityChoice {
                values,
                says,
                bounds: a.bounds.clone(),
                floor,
                table: a.table.map(|t| t as u32),
                ceiling,
                stack: a.stack.clone(),
                exact: a.exact.map(|x| x as u32),
                open: a.open.clone(),
                chosen,
                source: sourced(&a.sourced, "arity"),
                settled: a.settled,
            });
            fill.fields.push(field(
                FieldOf::Arity,
                "arity",
                chosen.map(|c| vec![c.to_string()]).unwrap_or_default(),
                sourced(&a.sourced, "arity"),
                unsourced(&a.unsourced, "arity"),
            ));
        }
        Kind::Param => {
            let position = step.position;
            let row = params
                .iter()
                .find(|x| position.is_some() && x.argument == position);
            // The edit names the parameter's place in the list, its step the argument it is.
            let index = row.map_or(position.unwrap_or(0), |x| x.position);
            match row {
                None => fill.notes.push("no parameter at this position yet".into()),
                Some(x) => {
                    let d = x.declared.clone().unwrap_or_default();
                    fill.measure = Some(x.measured.clone());
                    fill.suggestions = x
                        .suggestions
                        .iter()
                        .map(|s| Suggested {
                            rank: s.rank as u32,
                            name: s.name.clone(),
                            ty: s.ty.clone(),
                            from: s.backing.iter().map(|b| b.cited.label.clone()).collect(),
                            by: s
                                .backing
                                .iter()
                                .map(|b| crate::cite::by(&b.source, &r.trees))
                                .collect(),
                            conflict: s.conflict,
                            origin: s
                                .backing
                                .first()
                                .map_or(Origin::Measured, |b| Origin::of_kind(&b.cited.kind)),
                        })
                        .collect();
                    // The flows are by argument, as the measurement counts them.
                    fill.flow = x.argument.and_then(|a| r.flows.get(a).cloned().flatten());
                    // Each is a Take: none offered that would be refused (ATL-37).
                    if let Some(why) = &x.untakeable {
                        if !fill.suggestions.is_empty() || fill.flow.is_some() {
                            fill.untakeable = Some(why.clone());
                        }
                        fill.suggestions.clear();
                        fill.flow = None;
                    }
                    for (part, word, text) in [
                        (Part::Name, "name", &d.name),
                        (Part::Type, "type", &d.spelling),
                    ] {
                        fill.fields.push(field(
                            FieldOf::Param { index, part },
                            word,
                            text.iter().cloned().collect(),
                            sourced(&x.sourced, word),
                            unsourced(&x.unsourced, word),
                        ));
                    }
                    // ATL-85: a type of its own for an argument the code uses as an integer, a
                    // typedef of the width its register is used at.
                    if x.measured.class.as_deref() != Some("pointer") {
                        fill.own = Some(atlas_api::OwnType {
                            of: atlas_api::OwnFor::Param {
                                function: at.function.clone(),
                                index,
                            },
                            base: x.measured.bits.and_then(|b| {
                                atlas_choices::constant_sets::base_like(b, d.spelling.as_deref())
                            }),
                            source: x.measured.bits.map(|b| {
                                measured_width(format!(
                                    "the code uses argument {}'s register at {b} bits",
                                    position.unwrap_or(index)
                                ))
                            }),
                            // ATL-86 measures results only: an argument's step proposes none.
                            values: Vec::new(),
                            unsettled: Vec::new(),
                        });
                    }
                }
            }
        }
        Kind::Doc => {
            fill.fields.push(field(
                FieldOf::Doc { param: None },
                "doc",
                opt(&head.doc),
                sourced(&head.sourced, "doc"),
                unsourced(&head.unsourced, "doc"),
            ));
            fill.carry = sections_of(carry, &[CarrySection::Description]);
        }
        Kind::Errors => {
            fill.locked = head.returns_measured.clone();
            // ATL-55.4: what RETURN VALUES says beyond the lines the code gives.
            fill.fields.push(field(
                FieldOf::ReturnsDoc,
                "return values",
                opt(&head.returns_doc),
                sourced(&head.sourced, "returns_doc"),
                unsourced(&head.unsourced, "returns_doc"),
            ));
            let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
            for e in &head.errors {
                fill.fields.push(field(
                    FieldOf::Error,
                    &s(&e["code"]),
                    vec![s(&e["code"]), s(&e["text"])],
                    sourced(&head.sourced, "errors"),
                    unsourced(&head.unsourced, "errors"),
                ));
            }
            fill.fields
                .push(field(FieldOf::Error, "+ error", vec![], None, false));
            fill.carry = sections_of(carry, &[CarrySection::ReturnValues, CarrySection::Errors]);
        }
        Kind::SeeAlso => {
            let listed = head.see_also.clone();
            let why: Vec<atlas_api::SeeAlsoProposal> = match &r.see_also {
                Ok(v) => v
                    .iter()
                    .filter(|p| !listed.contains(&p.page))
                    .cloned()
                    .collect(),
                Err(_) => vec![],
            };
            let proposed = why.iter().map(|p| p.page.clone()).collect();
            fill.see_also = Some(SeeAlsoChoice {
                listed,
                proposed,
                why,
            });
        }
        Kind::Ready => fill.ready = Some(head.ready),
        other => fill.notes.push(format!(
            "a step of kind {}: nothing to fill in here",
            kind_word(other)
        )),
    }
    Ok(fill)
}

/// Those of `wanted` the page has.
fn sections_of(carry: Option<&CarryView>, wanted: &[CarrySection]) -> Vec<CarrySection> {
    carry
        .map(|c| {
            c.sections
                .iter()
                .map(|s| s.section)
                .filter(|s| wanted.contains(s))
                .collect()
        })
        .unwrap_or_default()
}

/// A section of the carry by its slug.
pub fn section_of(slug: &str) -> Option<CarrySection> {
    Some(match slug {
        "description" => CarrySection::Description,
        "return-values" => CarrySection::ReturnValues,
        "errors" => CarrySection::Errors,
        _ => return None,
    })
}

/// A section's slug, as the session names it.
pub fn slug(s: CarrySection) -> &'static str {
    match s {
        CarrySection::Description => "description",
        CarrySection::ReturnValues => "return-values",
        CarrySection::Errors => "errors",
    }
}

/// The page matched to a function and each section as the Sony page would carry it.
pub fn carry_view(f: &FunctionId, c: &crate::workbench::CarryView) -> CarryView {
    let matched = c.matched.as_ref().map(|m| {
        if m.by_person {
            format!(
                "{}({}), matched by a person (freebsd_page) · {}",
                m.name, m.section, m.label
            )
        } else {
            format!(
                "{}({}), matched by measurement: {} · {}",
                m.name, m.section, m.how, m.label
            )
        }
    });
    let refusal = |r: &crate::carry::CarryRefusal| format!("{}: {}", r.code, r.message);
    let sections = c
        .sections
        .iter()
        .filter_map(|x| {
            Some(CarriedSection {
                section: section_of(&x.slug)?,
                title: x.section.clone(),
                carried: x.carried,
                paragraphs: x
                    .paragraphs
                    .iter()
                    .map(|p| Paragraph {
                        id: p.paragraph.id.clone(),
                        rendered: match &p.rendered {
                            Ok(lines) => lines.clone(),
                            Err(_) => p.paragraph.lines.clone(),
                        },
                        markdown: p.markdown.clone().unwrap_or_default(),
                        ticked: p.paragraph.ticked,
                        default: p.paragraph.default,
                        lacking: p.paragraph.lacking.clone(),
                        refused: p.paragraph.refused.as_ref().map(refusal),
                        error: p.paragraph.error.as_ref().map(|e| atlas_api::KernelError {
                            code: e.code.clone(),
                            constant: e.constant.clone(),
                            value: e.value,
                        }),
                    })
                    .collect(),
                by_entry: x.by_entry,
                preview: match &x.preview {
                    Ok(lines) => lines.clone(),
                    Err(why) => vec![why.clone()],
                },
                refused: x.refused.iter().map(refusal).collect(),
            })
        })
        .collect();
    CarryView {
        function: f.clone(),
        matched,
        missing: c.missing.clone(),
        sections,
    }
}

fn level(l: &crate::source_form::Level) -> Level {
    Level {
        label: l.label.clone(),
        choices: l
            .choices
            .iter()
            .map(|c| LevelChoice {
                label: c.label.clone(),
                detail: c.detail.clone(),
                set: pick_of(&c.set),
                next: c.next.as_ref().map(|n| Box::new(level(n))),
            })
            .collect(),
        picked: l.picked,
        typed: l.typed.as_ref().map(|t| Typed {
            key: t.key.clone(),
            label: t.label.clone(),
            cursor: t.cursor,
        }),
        none: l.none.clone(),
    }
}

/// The line of annotations/ whose source a form or a check of `of` asks, for the subjects that
/// are one but a local (whose line names the function's address).
pub fn annotation_target(of: &FormFor) -> Option<Target> {
    Some(match of {
        FormFor::Label { address, .. } => Target::LabelSource { address: *address },
        FormFor::Global {
            at,
            part: Part::Name,
            ..
        } => Target::GlobalSource { at: *at },
        FormFor::Global { at, part: p, .. } => Target::GlobalScalarSource {
            at: *at,
            part: part(*p),
        },
        FormFor::GlobalField {
            at,
            offset,
            part: p,
            ..
        } => Target::GlobalFieldSource {
            at: *at,
            offset: *offset,
            part: part(*p),
        },
        _ => return None,
    })
}

/// The library and NID an API structure's layout key names (no image identity) (`<library>:<nid>:arg<n>`).
pub fn layout_subject(layout: &str) -> Option<(&str, &str)> {
    let mut it = layout.split(':');
    Some((it.next()?, it.next()?))
}

/// The session's source form as atlas-api's, for `of`. A form asked for another subject (an API
/// structure's) is titled for `of`, and backs nothing else: those edits carry no `also`.
pub fn form_of(of: &FormFor, f: &crate::source_form::Form) -> SourceForm {
    let other = matches!(of, FormFor::Structure { .. } | FormFor::Field { .. });
    SourceForm {
        of: of.clone(),
        title: if other { of.words() } else { f.title.clone() },
        text: f.text.as_ref().map(|t| TextAsk {
            label: t.label.clone(),
            pair: t.pair.as_ref().map(|[a, b]| (a.clone(), b.clone())),
        }),
        reuse: f
            .reuse
            .iter()
            .map(|r| Reuse {
                cited: cited(&r.cited),
                backs: r.backs.clone(),
                pick: pick_of(&r.set),
            })
            .collect(),
        kinds: f
            .kinds
            .iter()
            .map(|k| SourceKind {
                kind: k.kind.clone(),
                label: k.label.clone(),
                says: k.says.clone(),
                level: Some(level(&k.level)),
            })
            .collect(),
        backs: if other {
            Vec::new()
        } else {
            f.backs
                .iter()
                .map(|b| Back {
                    id: b.id.clone(),
                    label: b.label.clone(),
                    kinds: b.kinds.clone(),
                })
                .collect()
        },
    }
}

/// The session's check as atlas-api's: what the pick would write, or the field refused.
pub fn checked(c: &crate::source_form::Checked) -> Checked {
    Checked {
        cited: c.cited.as_ref().map(cited),
        line: c.line.clone(),
        quote: c.quote.clone(),
        refused: c.refused.as_ref().map(|r| PickRefused {
            field: r.field.clone().unwrap_or_default(),
            message: r.message.clone(),
        }),
    }
}

/// The pick a kind makes as the form first shows it: each level's choice picked, and nothing
/// typed (editor.js's pickOf).
pub fn default_pick(kind: &SourceKind) -> Pick {
    let mut pick = Pick::new();
    pick.insert("kind".into(), kind.kind.clone());
    let mut level = kind.level.as_ref();
    while let Some(l) = level {
        let Some(choice) = l.choices.get(l.picked).or(l.choices.first()) else {
            break;
        };
        pick.extend(choice.set.clone());
        level = choice.next.as_deref();
    }
    pick
}

/// The pick the form offers first: the first source reused, else the first kind's.
pub fn first_pick(form: &SourceForm) -> Option<Pick> {
    form.reuse
        .first()
        .map(|r| r.pick.clone())
        .or_else(|| form.kinds.first().map(default_pick))
}

/// The checks recorded of a form: each source reused, each kind as first shown, the first with
/// the first part it may back too, and a reading at no address.
pub fn asks(form: &SourceForm) -> Vec<CheckAsk> {
    let ask = |pick: Pick, also: Vec<String>| CheckAsk {
        of: form.of.clone(),
        pick,
        also,
    };
    let mut out: Vec<CheckAsk> = form
        .reuse
        .iter()
        .map(|r| ask(r.pick.clone(), vec![]))
        .collect();
    out.extend(form.kinds.iter().map(|k| ask(default_pick(k), vec![])));
    if let Some(first) = first_pick(form) {
        let kind = first.get("kind").cloned().unwrap_or_default();
        if let Some(b) = form.backs.iter().find(|b| b.kinds.contains(&kind)) {
            out.push(ask(first, vec![b.id.clone()]));
        }
    }
    if let Some(k) = form.kinds.iter().find(|k| k.kind == "reading") {
        let mut bad = default_pick(k);
        bad.insert("at".into(), "zz".into());
        out.push(ask(bad, vec![]));
    }
    out.dedup();
    out
}

/// Why a page is proposed for SEE ALSO, as the backend says it precisely (ATL-59.17).
fn see_also_said(why: &atlas_api::SeeAlsoWhy) -> String {
    match why {
        atlas_api::SeeAlsoWhy::Matched {
            tree,
            by_person: false,
        } => format!("the FreeBSD page matched to it, in {tree}"),
        atlas_api::SeeAlsoWhy::Matched { tree, .. } => {
            format!("the FreeBSD page a person pointed at for it, in {tree}")
        }
        atlas_api::SeeAlsoWhy::NameStart { start } => {
            format!("a declared function whose name starts as its own does: {start}")
        }
        atlas_api::SeeAlsoWhy::Caller { caller } => {
            format!("a declared function that {caller} calls with it")
        }
    }
}

#[cfg(test)]
mod prototype_text_tests {
    use atlas_external::freebsd_man::{split_param, Prototype};

    /// atl-107.71: libc's page declares a function pointer around its name, as a parameter and as
    /// what the function returns. The controls: a plain pointer and a value, beside the name.
    #[test]
    fn a_call_site_opens_the_library_measured_from_its_image() {
        let opened = |library: &str, image: &str| (library.to_string(), image.to_string());
        let libraries = [
            opened("libSceInvented", "libSceInvented.native.sprx"),
            // The library named as the image is, second: it is taken for its name, not its place.
            opened("libSceOther_tools", "libSceOther.sprx"),
            opened("libSceOther", "libSceOther.sprx"),
            opened("libSceOwn_native", "libSceOwn.native.sprx"),
        ];
        let of = |image: &str| {
            let site = (atlas_measure::xrefs::SYSTEM, image, false, "fn_40");
            super::opens("libSceMine", &libraries, site).map(|f| f.library)
        };
        let is = |library: &str| Some(library.to_string());
        assert_eq!(is("libSceInvented"), of("lib/libSceInvented.native.sprx"));
        assert_eq!(is("libSceOwn_native"), of("libSceOwn.native.sprx"));
        assert_eq!(is("libSceOther"), of("libSceOther.sprx"));
        // The controls: the plain file of a library measured from its native one, whose addresses
        // are others, and an image that no opened library is measured from.
        assert_eq!(None, of("libSceInvented.sprx"));
        assert_eq!(None, of("libSceAbsent.sprx"));
    }

    #[test]
    fn a_page_s_function_pointers_stand_around_their_names() {
        let shown = |returns: &str, params: &[&str]| {
            super::prototype_text(&Prototype {
                name: "f".into(),
                returns: Some(returns.into()),
                params: params.iter().map(|p| split_param(p)).collect(),
                variadic: false,
                page: String::new(),
                line: 1,
            })
        };
        assert_eq!(
            "int f(void *(*start)(void *), const char *path, int flags);",
            shown(
                "int",
                &["void *(*start)(void *)", "const char *path", "int flags"]
            )
        );
        assert_eq!(
            "void (*f(int sig))(int);",
            shown("void (*)(int)", &["int sig"])
        );
        assert_eq!("char *f(int sig);", shown("char *", &["int sig"]));
    }
}
