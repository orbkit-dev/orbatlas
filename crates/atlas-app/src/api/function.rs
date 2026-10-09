//! The function view's answers (ATL-2.3) in atlas-api's types, from the session's own: the
//! declaration, each step and its Fill in and Evidence, a source form and its check, FreeBSD's page
//! carried.

use atlas_api::{
    ArityChoice, Back, CarriedSection, CarrySection, CarryView, CheckAsk, Checked, Cited, DeclPart,
    Declaration, Edit, EvidenceBlock, EvidenceLine, FieldOf, FillField, FillIn, FormFor,
    FunctionId, InHeader, Level, LevelChoice, Mark, Open, Origin, Paragraph, Part, Pick,
    PickRefused, Refusal, Reuse, SeeAlsoChoice, Source, SourceForm, SourceKind, Step, StepAt,
    StepState, StepTake, Steps, Suggested, TextAsk, Typed,
};
use atlas_choices::entries::Entry;
use atlas_generate::libc_report::LibcDeclared;
use serde_json::{Map, Value};

use crate::steps::{Evidence, Kind};
use crate::workbench::{Head, Target};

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
        crate::steps::Taking::Suggestion { position, rank } => Edit::TakeSuggestion {
            function: function.clone(),
            index: position,
            rank: rank as u32,
        },
    };
    StepTake {
        value: t.value.clone(),
        from: t.from.clone(),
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
        edit,
        origin,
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
            Some(proposed(
                ty.clone(),
                described,
                Edit::Returns {
                    function: function.clone(),
                    ty,
                    source,
                    also: vec![],
                },
                Origin::Freebsd,
            ))
        }
        Kind::Arity => {
            let a = r.arity.as_ref().ok()?;
            if a.settled || a.exact.is_some() {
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
            a.values.contains(&n).then(|| {
                proposed(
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
            })
        }
        Kind::Doc | Kind::Errors => {
            let (slug, carry_section) = match x.kind {
                Kind::Doc => ("description", CarrySection::Description),
                _ => ("errors", CarrySection::Errors),
            };
            let (s, m) = section(slug)?;
            Some(proposed(
                format!("{} of {}({})", s.section, m.name, m.section),
                m.label.clone(),
                Edit::Carry {
                    function: function.clone(),
                    section: carry_section,
                    carried: true,
                },
                Origin::Freebsd,
            ))
        }
        Kind::SeeAlso => {
            let (head, _) = r.parameters.as_ref().ok()?;
            let page = r
                .see_also
                .as_ref()
                .ok()?
                .iter()
                .find(|p| !head.see_also.contains(p))?
                .clone();
            Some(proposed(
                page.clone(),
                "it shares a structure, a family of names or a caller with it".into(),
                Edit::SeeAlso {
                    function: function.clone(),
                    page,
                    listed: true,
                },
                Origin::Measured,
            ))
        }
        Kind::Ready => {
            let prototype_done = all
                .steps
                .iter()
                .filter(|s| prototype_kind(s.kind))
                .all(|s| s.state == crate::steps::State::Done);
            prototype_done.then(|| {
                proposed(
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
        Kind::Arity => match r.arity.as_ref().ok() {
            Some(a) if a.exact.is_none() => by(a.sourced.get("arity")).or(Some(Origin::Measured)),
            _ => Some(Origin::Measured),
        },
        Kind::Param => {
            let p = params.iter().find(|p| Some(p.position) == x.position)?;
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
    pub progress: Result<Option<atlas_generate::reader::EntryView>, Refusal>,
    pub see_also: Result<Vec<String>, Refusal>,
    pub freebsd: Result<Vec<crate::workbench::FreeBsdPage>, Refusal>,
    pub arity: Result<crate::ArityChoice, Refusal>,
    pub carry: Result<crate::workbench::CarryView, Refusal>,
    /// The first name each parameter's argument flow proposes, by position, where one does.
    pub flows: Vec<Option<String>>,
    /// Each pinned tree's prototype of the function, where its page agrees with the measurement
    /// ([`crate::Session::freebsd_proposals`]): what returns and the argument count are proposed
    /// from (ATL-55.4).
    pub prototypes: Vec<(String, crate::Proposal)>,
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
            match &head.returns {
                Some(ret) => {
                    let m = if head.returns_sourced.unwrap_or(false) {
                        mark("●", "sourced")
                    } else {
                        mark("×", "unsourced")
                    };
                    parts.push(decl(format!("{ret} "), m));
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
                        parts.push(decl(ty, m));
                    }
                    // What was measured at the position is always said.
                    None => parts.push(decl(format!("arg{}", x.position), mark("◐", "measured"))),
                }
                if let Some(name) = d.name.as_deref() {
                    parts.push(decl(" ", None));
                    let m = if unsourced("name") {
                        mark("×", "unsourced")
                    } else {
                        mark("●", "sourced")
                    };
                    parts.push(decl(name, m));
                }
            }
            if head.variadic {
                parts.push(decl(if params.is_empty() { "..." } else { ", ..." }, None));
            }
            parts.push(decl(");", None));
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

fn line(
    label: impl Into<String>,
    text: impl Into<String>,
    detail: impl Into<String>,
) -> EvidenceLine {
    EvidenceLine {
        label: label.into(),
        text: text.into(),
        detail: detail.into(),
        origin: None,
    }
}

/// A line of evidence `origin` says (ATL-55.4).
fn said(origin: Origin, l: EvidenceLine) -> EvidenceLine {
    EvidenceLine {
        origin: Some(origin),
        ..l
    }
}

fn block(title: &str, about: &str, lines: Vec<EvidenceLine>) -> EvidenceBlock {
    EvidenceBlock {
        title: title.into(),
        about: about.into(),
        lines,
    }
}

fn refused_block(title: &str, r: &Refusal) -> EvidenceBlock {
    block(title, "", vec![line("", r.to_string(), "")])
}

/// Only what the step's evidence names, each as serve's panel drew it (steps.js).
pub fn evidence(step: &crate::steps::Step, r: &Reads) -> Vec<EvidenceBlock> {
    let mut out = Vec::new();
    let findings: Vec<EvidenceLine> = step
        .evidence
        .iter()
        .filter_map(|e| match e {
            Evidence::Finding { index, .. } => Some(*index),
            _ => None,
        })
        .filter_map(|i| {
            let f = r.findings.as_ref().ok()?.get(i)?;
            let detail = f
                .basis
                .iter()
                .map(|b| {
                    let mut t = b.what.clone();
                    for (x, label) in [
                        (&b.source, " — "),
                        (&b.method, "\nmethod: "),
                        (&b.assumes, "\nassumes: "),
                        (&b.task, "\n"),
                    ] {
                        if let Some(x) = x {
                            t.push_str(label);
                            t.push_str(x);
                        }
                    }
                    t
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            let mut text = f.text.clone();
            if let Some(scope) = &f.scope {
                text.push(' ');
                text.push_str(scope);
            }
            Some(said(Origin::Measured, line(f.label.clone(), text, detail)))
        })
        .collect();
    let names_finding = step
        .evidence
        .iter()
        .any(|e| matches!(e, Evidence::Finding { .. }));
    if !findings.is_empty() {
        out.push(block("Findings", "what was measured, and how", findings));
    } else if let (true, Err(e)) = (names_finding, &r.findings) {
        out.push(refused_block("Findings", e));
    }
    for e in &step.evidence {
        match e {
            Evidence::Callers => out.push(match &r.callers {
                Ok(c) => block(
                    "Callers",
                    "every site across the system modules and the corpora",
                    c.rows
                        .iter()
                        .map(|row| {
                            said(
                                Origin::Measured,
                                line(
                                    row.class.clone(),
                                    row.text.clone(),
                                    format!("{} · {} · {}", row.corpus, row.image, row.function),
                                ),
                            )
                        })
                        .collect(),
                ),
                Err(e) => refused_block("Callers", e),
            }),
            Evidence::Page => out.push(match &r.freebsd {
                Ok(pages) => {
                    let lines = if pages.is_empty() {
                        vec![line("", "no page agrees with the measurement", "")]
                    } else {
                        pages
                            .iter()
                            .map(|p| {
                                said(
                                    Origin::Freebsd,
                                    line(
                                        p.manual.page.clone(),
                                        format!(
                                            "at {} — agrees in shape",
                                            p.manual.trees.join(", ")
                                        ),
                                        p.manual.agrees,
                                    ),
                                )
                            })
                            .collect()
                    };
                    block("FreeBSD's page", "a reference, never copied", lines)
                }
                Err(e) => refused_block("FreeBSD's page", e),
            }),
            Evidence::SeeAlso => out.push(match &r.see_also {
                Ok(all) => block(
                    "See also, proposed",
                    "",
                    vec![if all.is_empty() {
                        line("", "none", "")
                    } else {
                        said(Origin::Measured, line("", all.join(", "), ""))
                    }],
                ),
                Err(e) => refused_block("See also, proposed", e),
            }),
            Evidence::Param { position } => {
                let title = format!("Argument {position}");
                out.push(match &r.parameters {
                    Ok((_, params)) => match params.iter().find(|x| x.position == *position) {
                        None => block(
                            &title,
                            "",
                            vec![line(
                                "",
                                format!("nothing is measured of argument {position}"),
                                "",
                            )],
                        ),
                        Some(x) => {
                            let mut lines = vec![said(
                                Origin::Measured,
                                line("measured", format!("← {}", x.measure), ""),
                            )];
                            for sg in &x.suggestions {
                                let backing: Vec<String> =
                                    sg.backing.iter().map(|b| b.cited.label.clone()).collect();
                                let ty = sg
                                    .ty
                                    .as_ref()
                                    .map(|t| format!(" · {t}"))
                                    .unwrap_or_default();
                                let origin = sg
                                    .backing
                                    .first()
                                    .map_or(Origin::Measured, |b| Origin::of_kind(&b.cited.kind));
                                lines.push(said(
                                    origin,
                                    line(
                                        format!("{}.", sg.rank),
                                        format!("{}{ty}", sg.name),
                                        backing.join("\n"),
                                    ),
                                ));
                            }
                            block(&title, "what was measured, and what is suggested", lines)
                        }
                    },
                    Err(e) => refused_block(&title, e),
                });
            }
            Evidence::Progress => out.push(match &r.progress {
                Ok(None) => block(
                    "Progress",
                    "",
                    vec![line("", "progress has no row for this function", "")],
                ),
                Ok(Some(p)) => {
                    let mut lines = vec![said(
                        Origin::Measured,
                        line(
                            format!("{}%", p.percent.round()),
                            format!(
                                "{} · {}/{} established{}",
                                p.group.replace('_', " "),
                                p.established,
                                p.applicable,
                                if p.exhausted { " · exhausted" } else { "" }
                            ),
                            "",
                        ),
                    )];
                    lines.push(line("", p.next.clone(), ""));
                    for o in &p.open {
                        let m = if o.person { "✎" } else { "○" };
                        lines.push(line(m, format!("{} — {}", o.what, o.methods), ""));
                    }
                    block("Progress", "", lines)
                }
                Err(e) => refused_block("Progress", e),
            }),
            Evidence::Declaration => out.push(match &r.declaration {
                Ok(d) => block(
                    "The header's declaration",
                    "",
                    d.header.iter().map(|h| line("", h.clone(), "")).collect(),
                ),
                Err(e) => refused_block("The header's declaration", e),
            }),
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
    };
    fill.take = take_of(&at.function, step, all, r);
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
        Kind::Returns => fill.fields.push(field(
            FieldOf::Returns,
            "returns",
            opt(&head.returns),
            sourced(&head.sourced, "returns"),
            unsourced(&head.unsourced, "returns"),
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
            fill.arity = Some(ArityChoice {
                values,
                says,
                bounds: a.bounds.clone(),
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
            let index = position.unwrap_or(0);
            match params.iter().find(|x| Some(x.position) == position) {
                None => fill.notes.push("no parameter at this position yet".into()),
                Some(x) => {
                    let d = x.declared.clone().unwrap_or_default();
                    fill.notes.push(format!("← {}", x.measure));
                    fill.suggestions = x
                        .suggestions
                        .iter()
                        .map(|s| Suggested {
                            rank: s.rank as u32,
                            name: s.name.clone(),
                            ty: s.ty.clone(),
                            from: s.backing.iter().map(|b| b.cited.label.clone()).collect(),
                            conflict: s.conflict,
                            origin: s
                                .backing
                                .first()
                                .map_or(Origin::Measured, |b| Origin::of_kind(&b.cited.kind)),
                        })
                        .collect();
                    fill.flow = r.flows.get(x.position).cloned().flatten();
                    // Each is a Take: none offered that would be refused (ATL-37).
                    if let Some(why) = &x.untakeable {
                        if !fill.suggestions.is_empty() || fill.flow.is_some() {
                            fill.notes.push(format!("nothing to take: {why}"));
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
            let proposed = match &r.see_also {
                Ok(v) => v.iter().filter(|p| !listed.contains(p)).cloned().collect(),
                Err(_) => vec![],
            };
            fill.see_also = Some(SeeAlsoChoice { listed, proposed });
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
                        ticked: p.paragraph.ticked,
                        default: p.paragraph.default,
                        lacking: p.paragraph.lacking.clone(),
                        refused: p.paragraph.refused.as_ref().map(refusal),
                    })
                    .collect(),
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

/// The function an API structure's layout key names (`<library>:<nid>:arg<n>`).
pub fn layout_function(layout: &str) -> Option<FunctionId> {
    let mut it = layout.split(':');
    Some(FunctionId {
        library: it.next()?.into(),
        function: it.next()?.into(),
    })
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
