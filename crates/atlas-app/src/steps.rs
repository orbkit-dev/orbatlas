// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The steps that settle a function (ps4-abi ABI-136.17): name, returns, arity, each argument, doc, errors,
//! see also, ready, each marked done, current, to do or waiting on a measurement, with why, the
//! progress elements it rests on and the evidence that bears on it. The Workbench's right panel is
//! this list and the selected step below it. An API structure's steps ([`of_layout`]) and a range
//! of module state's (`crate::state`) are the same [`Step`]s, finished by the same [`list`]
//! (ps4-abi ABI-136.9): one list, one panel.
//!
//! ⚠ Nothing here decides what is established: every step is its progress elements
//! ([`atlas_generate::progress`], the one computation the site and `ps4-abi progress --set` read too),
//! grouped by [`step_of`]. Only doc, errors and see also, which progress does not count, are read
//! off the names entry, and ready off its mark.

use std::collections::BTreeSet;

use atlas_choices::names;
use atlas_generate::progress::{Element, Entry, Group};
use serde::Serialize;
use serde_json::Value;

use crate::findings::{Finding, Section};
use crate::Session;

/// What a step settles, in the order the list shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Name,
    Returns,
    Arity,
    Param,
    Doc,
    Errors,
    SeeAlso,
    Ready,
    // An API structure's (ps4-abi ABI-136.9), and a range of module state's.
    /// The structure's name.
    Structure,
    /// Its size: measured for an API structure, the range's for module state.
    Size,
    /// A field, at `offset`.
    Field,
    /// Filler bytes at `offset`, `size` long, to split where evidence appears.
    Filler,
    /// The same layout measured elsewhere, to bind.
    Same,
    /// A range of module state, as measured, and how a person reshapes it.
    Range,
    /// A range a function hands out: bound to the names/ structure, so one memory has one name.
    Bind,
    /// A scalar global's type.
    Type,
    /// Module state named: when the rest is done. A constant set's last step too.
    Done,
    /// A function linked by libc (ps4-abi decision-17): its whole declaration is libc's, where libc-report
    /// finds the page agrees with the measurement (ps4-abi ABI-159).
    Libc,
    // A constant set's (ps4-abi ABI-136.21, decision-41).
    /// Its name.
    SetName,
    /// Enum or flags.
    SetKind,
    /// Its values: a FreeBSD family, a person's, or both.
    Values,
    /// The values callers pass that it does not name.
    Gaps,
}

/// Where a step stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Done,
    /// The first step a person has something to do in: where to go next.
    Current,
    /// A person has something to do here.
    Todo,
    /// Only a measurement is missing, and a tool or a console run can still give it: nothing a
    /// person types settles it (ATL-54: a step nothing known can settle is to do, not waiting).
    Waiting,
    /// A person wrote its text, and no source backs it: a save is refused until one does
    /// (ps4-abi ABI-136.19).
    Unsourced,
}

/// What bears on a step, as the panel's Evidence tab shows it: a line of the findings by its index
/// in `GET .../findings` and its section, the callers, how they use the result, FreeBSD's page, the see-also proposals, a
/// parameter's measurement and suggestions, the progress, the header's declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Evidence {
    Finding {
        index: usize,
        section: Section,
    },
    Callers,
    /// How the callers use the result (ps4-abi ABI-28), counted per set of programs.
    ResultUse,
    /// The values the result takes, read from the code (ATL-86).
    ResultValues,
    Page,
    SeeAlso,
    Param {
        position: usize,
    },
    Progress,
    Declaration,
    /// A line of an API structure's findings, by its index in `GET .../layouts/{key}` (ps4-abi ABI-136.9).
    Item {
        index: usize,
    },
    /// A measured access of a range of module state, by its index in the range's `accesses`.
    Access {
        index: usize,
    },
    /// A way the range reaches a caller, by its index in the range's `api`.
    Api {
        index: usize,
    },
    /// The measured candidate ranges a range of module state holds.
    Candidates,
}

/// An element a step still misses, and what could establish it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Open {
    pub what: String,
    pub person: bool,
    pub methods: String,
    /// Whether a tool or a console run could still establish it
    /// ([`atlas_generate::progress::Method::available`]): what makes its step wait (ATL-54).
    #[serde(skip)]
    pub available: bool,
    /// Whether a person's sourced choice stands where no measurement does
    /// ([`atlas_generate::progress::Method::Sourced`]): nothing left for a person to do.
    #[serde(skip)]
    pub sourced: bool,
    /// Whether what could still establish it is a console run (ATL-55.6: the queue's tag).
    #[serde(skip)]
    pub console: bool,
    /// What is open, and what could settle it, as facts a front end words (ATL-55.12).
    pub element: atlas_api::Element,
    pub ways: Vec<atlas_api::Way>,
}

/// One step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub kind: Kind,
    /// The integer position of an argument's step.
    pub position: Option<usize>,
    /// A field's or a filler's offset, and its bytes (ps4-abi ABI-136.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    pub label: String,
    /// What it holds now, or what it asks for, in a few words.
    pub text: String,
    pub state: State,
    /// Why it stands where it does: the precise wording.
    pub why: String,
    /// Why it stands where it does, as a fact a front end words (ATL-55.12).
    pub reason: atlas_api::Reason,
    /// What it holds now, as its row says it (ATL-55.12b).
    pub held: Option<atlas_api::Held>,
    /// What it still misses, each with what would settle it.
    pub open: Vec<Open>,
    /// What progress leaves out of it as not applicable, and why.
    pub notes: Vec<String>,
    /// Whether a person fills it in: a waiting step a measurement alone settles has no form.
    pub form: bool,
    /// The progress elements it rests on.
    pub elements: Vec<String>,
    pub evidence: Vec<Evidence>,
    /// The sources of the name it holds, as serve labels each ([`crate::cite::cite`]): the chip a
    /// front end shows beside it (ps4-abi ABI-136.9). Empty where it holds no sourced name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cited: Vec<crate::cite::Cited>,
    /// libc's declaration, on a linked function's one step: its name, return and each argument as
    /// the page writes them, or the page's disagreement (ps4-abi ABI-159).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libc: Option<atlas_generate::libc_report::LibcDeclared>,
    /// An argument's values (ps4-abi ABI-136.21, decision-41): the set bound to it, or the sets to bind,
    /// where one is bound or callers pass constants.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<crate::constants::ArgValues>,
    /// Its value's best proposal, where one is and the step is still to do (ATL-22).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub take: Option<Take>,
}

/// A step's best proposal (ATL-22): the value, where it comes from in words, and what takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Take {
    pub value: String,
    pub from: Vec<String>,
    pub taking: Taking,
    /// Who proposes it, as facts (ATL-55.12): what `from` says.
    pub by: Vec<atlas_api::By>,
    /// The kind of source its best origin is (`measurement`, `freebsd`, `argument-flow`, …): who
    /// proposes it (ATL-55.4).
    pub kind: String,
}

/// What takes a [`Take`]: the function's name, or suggestion `rank` of an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taking {
    Name,
    /// `index` is the parameter's place in the list, not the argument's number.
    Suggestion {
        index: usize,
        rank: usize,
    },
}

/// A function's steps, and where it stands as progress says.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Steps {
    pub name: String,
    pub group: Group,
    pub percent: f64,
    pub ready: bool,
    pub done: usize,
    pub total: usize,
    /// The index of the current step, where one is.
    pub current: Option<usize>,
    pub steps: Vec<Step>,
}

/// The step progress element `what` belongs to, and an argument's position. A layout's element
/// (`<key>: size`) is ready's, never its argument's or the return's: those steps settle a name and a
/// type, and the structure's size and fields are settled in Structures; what nothing else claims
/// is ready's too.
pub fn step_of(what: &str) -> (Kind, Option<usize>) {
    if let Some(n) = what
        .strip_prefix("arg ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
    {
        return (Kind::Param, Some(n));
    }
    // A layout's element (`<library>:<nid>:arg<n>: size`, a field's name) is the structure's, not
    // its argument's: the argument's step is its name and type, done once they are; what the
    // structure it points to still waits on is ready's, said there, and the structure's own steps.
    if let Some((key, _)) = what.split_once(": ") {
        if key.contains(':') {
            return (Kind::Ready, None);
        }
    }
    match what {
        "name" => (Kind::Name, None),
        "return width" | "return type" => (Kind::Returns, None),
        "measurement"
        | "integer ceiling"
        | "exact integer arity"
        | "float ceiling"
        | "stack ceiling"
        | "variadic verdict" => (Kind::Arity, None),
        _ => (Kind::Ready, None),
    }
}

/// The steps a findings line bears on, by its section and, for a fact, its label.
pub fn bears_on(f: &Finding) -> Vec<Kind> {
    match f.section() {
        Section::Fact => match f.label.as_str() {
            "arity" | "float" | "stack" | "variadic" | "wrapper" | "syscall" | "pending"
            | "unknown" => {
                vec![Kind::Arity]
            }
            "classes" | "callers" | "widths" => vec![Kind::Param],
            "returns" => vec![Kind::Returns],
            // What FreeBSD's whole prototype would copy: the return type and every parameter.
            "F" => vec![Kind::Returns, Kind::Param],
            "absent" | "sdk arm" => vec![Kind::Name, Kind::Ready],
            _ => vec![Kind::Ready],
        },
        // What a console printed shows what the function does and what it fails with.
        Section::Run => vec![Kind::Doc, Kind::Errors],
        Section::InCode => vec![Kind::Param],
        Section::Global => vec![Kind::Doc],
        // What its callers call around it: what it is for, and the pages beside it.
        Section::Usage => vec![Kind::Doc, Kind::SeeAlso],
    }
}

/// The sections of the findings no step of `bears` reaches, one sample line of each asked: what the
/// findings aside showed and the step list must still show (ps4-abi ABI-136.17 AC #4).
pub fn unreached_sections(bears: impl Fn(&Finding) -> Vec<Kind>) -> Vec<Section> {
    let line = |label: &str| Finding {
        label: label.to_string(),
        facts: Vec::new(),
        module: None,
        text: String::new(),
        basis: Vec::new(),
        at: Vec::new(),
        in_code: false,
        sample: None,
        scope: None,
    };
    let samples = [
        line("arity"),
        line(crate::findings::RUN),
        Finding {
            in_code: true,
            ..line("use")
        },
        line(crate::findings::GLOBAL),
        Finding {
            sample: Some(("system".into(), "0".into())),
            ..line("before")
        },
    ];
    Section::ALL
        .into_iter()
        .filter(|s| {
            !samples
                .iter()
                .any(|f| f.section() == *s && bears(f).iter().any(|k| *k != Kind::Ready))
        })
        .collect()
}

/// The findings lines, by index, that no step of `steps` shows.
pub fn unreached_findings(steps: &Steps, findings: usize) -> Vec<usize> {
    let shown: BTreeSet<usize> = steps
        .steps
        .iter()
        .flat_map(|s| &s.evidence)
        .filter_map(|e| match e {
            Evidence::Finding { index, .. } => Some(*index),
            _ => None,
        })
        .collect();
    (0..findings).filter(|i| !shown.contains(i)).collect()
}

/// What bears on a step besides the findings.
fn other_evidence(kind: Kind, position: Option<usize>) -> Vec<Evidence> {
    match kind {
        Kind::Name => vec![Evidence::Page],
        Kind::Returns => vec![
            Evidence::ResultUse,
            Evidence::ResultValues,
            Evidence::Page,
            Evidence::Declaration,
        ],
        Kind::Arity => vec![Evidence::Callers],
        Kind::Param => vec![
            Evidence::Param {
                position: position.unwrap_or(0),
            },
            Evidence::Callers,
            Evidence::Page,
        ],
        Kind::Doc | Kind::Errors => vec![Evidence::Page],
        Kind::SeeAlso => vec![Evidence::SeeAlso, Evidence::Page],
        Kind::Ready => vec![Evidence::Progress, Evidence::Declaration],
        Kind::Libc => vec![
            Evidence::Page,
            Evidence::Callers,
            Evidence::Progress,
            Evidence::Declaration,
        ],
        _ => Vec::new(),
    }
}

fn open_of(e: &Element) -> Open {
    Open {
        element: element_of(&e.what),
        ways: e.methods.iter().map(way_of).collect(),
        what: e.what.clone(),
        person: e.person,
        methods: e.methods_text(),
        available: e
            .methods
            .iter()
            .any(atlas_generate::progress::Method::available),
        sourced: e
            .methods
            .iter()
            .any(|m| matches!(m, atlas_generate::progress::Method::Sourced(_))),
        console: e.methods.iter().any(|m| {
            use atlas_generate::progress::Method;
            matches!(
                m,
                Method::ConsoleTwoFills | Method::ConsoleReadExtent | Method::CorpusOrConsole
            )
        }),
    }
}

/// A progress element's `what` as a fact (ATL-55.12): the strings [`step_of`] reads too, each to
/// its element; a layout's (`<library>:<nid>:arg<n>: size`) by its argument and part.
pub fn element_of(what: &str) -> atlas_api::Element {
    use atlas_api::{ArgPart, Element, StructurePart};
    if let Some(rest) = what.strip_prefix("arg ") {
        if let Some((n, part)) = rest.split_once(' ') {
            if let Ok(position) = n.parse() {
                let part = match part {
                    "class" => Some(ArgPart::Class),
                    "width" => Some(ArgPart::Width),
                    "values" => Some(ArgPart::Values),
                    "name" => Some(ArgPart::Name),
                    "type" => Some(ArgPart::Type),
                    _ => None,
                };
                if let Some(part) = part {
                    return Element::Argument { position, part };
                }
            }
        }
    }
    if let Some((key, part)) = what.split_once(": ") {
        if key.matches(':').count() == 2 {
            let argument = key
                .rsplit(':')
                .next()
                .and_then(|a| a.strip_prefix("arg"))
                .and_then(|n| n.parse().ok());
            let part = match part {
                "size" => Some(StructurePart::Size),
                "console size" => Some(StructurePart::ConsoleSize),
                p => p
                    .strip_prefix("field name at +0x")
                    .and_then(|o| u64::from_str_radix(o, 16).ok())
                    .map(|offset| StructurePart::Field { offset }),
            };
            if let Some(part) = part {
                return Element::Structure { argument, part };
            }
        }
    }
    match what {
        "name" => Element::Name,
        "measurement" => Element::Measurement,
        "integer ceiling" => Element::MostArguments,
        "exact integer arity" => Element::ExactCount,
        "float ceiling" => Element::MostFloat,
        "stack ceiling" => Element::MostStack,
        "variadic verdict" => Element::Variadic,
        "return width" => Element::ReturnWidth,
        "return type" => Element::ReturnType,
        "exact declaration" => Element::Declaration,
        other => Element::Other {
            what: other.to_string(),
        },
    }
}

/// A progress method as a fact (ATL-55.12).
pub fn way_of(m: &atlas_generate::progress::Method) -> atlas_api::Way {
    use atlas_api::Way;
    use atlas_generate::progress::Method;
    match m {
        Method::ConsoleTwoFills => Way::ConsoleTwoFills,
        Method::ConsoleReadExtent => Way::ConsoleReadExtent,
        Method::CorpusOrConsole => Way::NewCallers,
        Method::FreeBsdPage(at) => {
            let (page, line) = match at.rsplit_once(':') {
                Some((p, l)) if l.parse::<u64>().is_ok() => (p.to_string(), l.parse().ok()),
                _ => (at.clone(), None),
            };
            Way::Page { page, line }
        }
        Method::Person(_) => Way::You,
        Method::NoneKnown(_) => Way::NoneKnown,
        Method::Sourced(kind) => Way::Sourced { kind: kind.clone() },
        Method::Derived(_) => Way::Derived,
        Method::IoctlField(_) => Way::IoctlField,
        Method::Follows(what) => Way::Follows {
            elements: what.split(", ").map(element_of).collect(),
        },
    }
}

/// `sceFoo`'s steps, from its progress `entry` (`None` where progress has no row for it) and its
/// `findings` as `GET .../findings` serves them.
pub fn of(session: &Session, nid: &str, entry: Option<&Entry>, findings: &[Finding]) -> Steps {
    build(session, nid, entry, findings, Full::Yes)
}

/// A step of a function not done (ATL-55.6): its kind, its position, its state, and whether what
/// it waits on is a console run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Left {
    pub kind: Kind,
    pub position: Option<usize>,
    pub state: State,
    pub console: bool,
}

/// What is left of `sceFoo` (ATL-55.6, the queue's "left: …"): the steps [`of`] gives it that are
/// not done, in their order, by the one path that makes them; only what a step's card alone shows
/// (its proposal, the values callers pass, the findings it rests on) is not read. `sizes` is
/// [`names::structure_sizes`] of the session, read once for a whole list.
pub fn left(
    session: &Session,
    nid: &str,
    entry: Option<&Entry>,
    sizes: &atlas_shared::types::Sizes,
) -> Vec<Left> {
    build(session, nid, entry, &[], Full::No(sizes))
        .steps
        .iter()
        .filter(|s| s.state != State::Done)
        .map(|s| Left {
            kind: s.kind,
            position: s.position,
            state: s.state,
            console: s.state == State::Waiting && s.open.iter().any(|o| o.console),
        })
        .collect()
}

/// The kind and the position of every step [`of`] gives `sceFoo` with its progress `entry`, done or
/// not, by the one path that makes them.
pub fn kinds(session: &Session, nid: &str, entry: &Entry) -> Vec<(Kind, Option<usize>)> {
    let sizes = names::structure_sizes(session.names(), session.measured());
    build(session, nid, Some(entry), &[], Full::No(&sizes))
        .steps
        .iter()
        .map(|s| (s.kind, s.position))
        .collect()
}

/// Whether a function's steps are read whole, or only as far as their states (ATL-55.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Full<'a> {
    Yes,
    /// Their states alone, the structures' sizes read before.
    No(&'a atlas_shared::types::Sizes),
}

fn build(
    session: &Session,
    nid: &str,
    entry: Option<&Entry>,
    findings: &[Finding],
    full: Full<'_>,
) -> Steps {
    let names_entry = session
        .function_entry(nid)
        .map(|i| &session.names()["functions"][i]);
    let known = session.known_name(nid);
    let name = names_entry
        .and_then(|e| e["function"].as_str())
        .map(str::to_string)
        .or_else(|| known.map(|k| k.name.clone()))
        .unwrap_or_else(|| nid.to_string());
    let Some(entry) = entry else {
        return Steps {
            name,
            group: Group::Untouched,
            percent: 0.0,
            ready: false,
            done: 0,
            total: 0,
            current: None,
            steps: Vec::new(),
        };
    };
    // Not its group: a libc function only a system image exports is `System` in the queue's rows and
    // `Linked` in its own image's, and its steps are the same in both (atl-107.61).
    let linked = entry.is_libcs();
    let progress = &entry.row.progress;
    // ps4-abi ABI-159: a function linked by libc is libc's to declare, whole: one step, no choice to make.
    if linked {
        let mut one = libc_step(session, nid, progress, full);
        one.evidence.splice(
            0..0,
            findings
                .iter()
                .enumerate()
                .map(|(index, f)| Evidence::Finding {
                    index,
                    section: f.section(),
                }),
        );
        return list(
            name,
            entry.group,
            progress.percent(),
            entry.row.ready,
            vec![one],
        );
    }

    // Every element in its step, in the list's order: the arguments by position.
    let mut keys: BTreeSet<(Kind, Option<usize>)> = [
        (Kind::Name, None),
        (Kind::Returns, None),
        (Kind::Arity, None),
        (Kind::Ready, None),
    ]
    .into_iter()
    .collect();
    if !linked {
        keys.extend([
            (Kind::Doc, None),
            (Kind::Errors, None),
            (Kind::SeeAlso, None),
        ]);
    }
    for e in &progress.elements {
        keys.insert(step_of(&e.what));
    }
    let params: &[Value] = names_entry
        .and_then(|e| e["params"].as_array())
        .map_or(&[], Vec::as_slice);
    let read;
    let sizes = match full {
        Full::No(sizes) => sizes,
        Full::Yes => {
            read = names::structure_sizes(session.names(), session.measured());
            &read
        }
    };
    let positions = names::integer_positions(params, sizes);
    for p in positions.iter().flatten() {
        keys.insert((Kind::Param, Some(*p as usize)));
    }
    // The first parameter whose type the check cannot size, and the integer register it would
    // take: from it on, no parameter has a place (integer_positions).
    let unsized_at = params
        .iter()
        .position(|p| names::passing(p["type"].as_str().unwrap_or(""), sizes).is_none())
        .map(|k| {
            let before = params[..k]
                .iter()
                .filter(|p| {
                    names::passing(p["type"].as_str().unwrap_or(""), sizes)
                        == Some(names::Passing::Integer)
                })
                .count();
            (k, before)
        });
    let of = FunctionSteps {
        session,
        nid,
        entry,
        names_entry,
        params,
        positions: &positions,
        unsized_at,
        name: &name,
        known,
        linked,
        full,
    };
    let mut steps: Vec<Step> = keys
        .into_iter()
        .map(|(kind, position)| of.step(kind, position))
        .collect();

    mark_unsourced(&mut steps, names_entry, params, &positions);
    place_findings(&mut steps, findings);
    list(
        name,
        entry.group,
        progress.percent(),
        entry.row.ready,
        steps,
    )
}

/// Whether a count of `n` integer arguments puts some on the stack, past the registers.
pub fn reaches_the_stack(n: u64) -> bool {
    names::stack_arguments(n, 0) > 0
}

/// What every step of one function's list is made from.
struct FunctionSteps<'a> {
    session: &'a Session,
    nid: &'a str,
    entry: &'a Entry,
    /// Its names entry as written: the checker's readers take it so (decision-8's lenient model).
    names_entry: Option<&'a Value>,
    params: &'a [Value],
    /// Each parameter's integer position, as [`names::integer_positions`] counts them.
    positions: &'a [Option<u64>],
    /// The first parameter whose type the check cannot size, by its index in the list, and the
    /// integer register it would take.
    unsized_at: Option<(usize, usize)>,
    name: &'a str,
    known: Option<&'a atlas_external::known::Known>,
    linked: bool,
    /// Whether what only a step's card shows is read: its proposal and the values callers pass.
    full: Full<'a>,
}

impl FunctionSteps<'_> {
    /// The step of `kind` at `position`, from the elements of the progress row it holds.
    fn step(&self, kind: Kind, position: Option<usize>) -> Step {
        let progress = &self.entry.row.progress;
        let elements: Vec<&Element> = progress
            .elements
            .iter()
            .filter(|e| step_of(&e.what) == (kind, position))
            .collect();
        let notes: Vec<String> = progress
            .not_applicable
            .iter()
            .filter(|n| step_of(n) == (kind, position))
            .cloned()
            .collect();
        let open: Vec<Open> = elements
            .iter()
            .filter(|e| !e.established)
            .map(|e| open_of(e))
            .collect();
        let has_person = elements.iter().any(|e| e.person);
        let (state, text, why, form, reason) = self.state(kind, position, &open, has_person);
        let label = match (kind, position) {
            (Kind::Param, Some(p)) => format!("arg {p}"),
            (Kind::SeeAlso, _) => "see also".to_string(),
            (k, _) => serde_json::to_value(k)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
        };
        Step {
            kind,
            position,
            offset: None,
            size: None,
            label,
            text,
            state,
            why,
            reason,
            held: self.held(kind, position, open.is_empty()),
            open,
            notes,
            form,
            elements: elements.iter().map(|e| e.what.clone()).collect(),
            evidence: other_evidence(kind, position),
            cited: Vec::new(),
            libc: None,
            values: match (kind, position, self.full) {
                (Kind::Param, Some(p), Full::Yes) => {
                    crate::constants::arg_values(self.session, self.nid, p)
                }
                _ => None,
            },
            take: match self.full {
                Full::Yes => self.take(kind, position),
                Full::No(_) => None,
            },
        }
    }

    /// What the step of `kind` holds now, as its row says it (ATL-55.12b): the names entry's
    /// value, a known name not taken yet, the count measured or chosen, a section pulled.
    /// `settled`: nothing of the step is open.
    fn held(&self, kind: Kind, position: Option<usize>, settled: bool) -> Option<atlas_api::Held> {
        use atlas_api::{CarrySection, Held};
        let entry = self.names_entry;
        let text = |v: &Value| {
            v.as_str()
                .filter(|t| !t.trim().is_empty())
                .map(str::to_string)
        };
        let pulled = |section: &str, as_: CarrySection| {
            atlas_external::freebsd_carry::carry(entry)
                .iter()
                .find(|c| c.section == section && c.chosen() > 0)
                .map(|c| Held::Pulled {
                    section: as_,
                    page: entry
                        .and_then(|e| e["freebsd_page"].as_str())
                        .filter(|p| *p != atlas_external::freebsd_carry::NONE)
                        .map(str::to_string),
                    paragraphs: c.chosen(),
                    by_entry: !c.errors.is_empty(),
                })
        };
        let listed = |key: &str, field: Option<&str>| {
            let items: Vec<String> = entry?[key]
                .as_array()?
                .iter()
                .filter_map(|v| match field {
                    Some(f) => text(&v[f]),
                    None => text(v),
                })
                .collect();
            (!items.is_empty()).then_some(Held::Listed { items })
        };
        match kind {
            Kind::Name => match (entry.and_then(|e| text(&e["function"])), self.known) {
                (Some(name), _) => Some(Held::Name { name, yours: true }),
                (None, Some(k)) => Some(Held::Name {
                    name: k.name.clone(),
                    yours: false,
                }),
                _ => None,
            },
            Kind::Returns => entry
                .and_then(|e| text(&e["returns"]))
                .map(|ty| Held::Type { ty }),
            // A choice made is the person's; a measured count is held only where nothing of the
            // step is open (`settled`), so the row never reads a count to choose as settled.
            Kind::Arity => {
                if let Some(fixed) = self.session.fixed_before_ellipsis(self.nid) {
                    return Some(Held::Variadic { fixed });
                }
                let c = self.session.arity_choice(self.nid)?;
                match (c.chosen, c.exact) {
                    (Some(n), _) => Some(Held::Count {
                        count: n,
                        measured: false,
                    }),
                    (None, Some(n)) if settled => Some(Held::Count {
                        count: n,
                        measured: true,
                    }),
                    _ => None,
                }
            }
            Kind::Param => {
                let p = position?;
                let param = self
                    .params
                    .iter()
                    .zip(self.positions)
                    .find(|(_, at)| **at == Some(p as u64))
                    .map(|(v, _)| v)?;
                let (name, ty) = (text(&param["name"]), text(&param["type"]));
                (name.is_some() || ty.is_some()).then_some(Held::Param { name, ty })
            }
            Kind::Doc => pulled("DESCRIPTION", CarrySection::Description).or_else(|| {
                entry
                    .and_then(|e| text(&e["doc"]))
                    .map(|text| Held::Text { text })
            }),
            Kind::Errors => {
                pulled("ERRORS", CarrySection::Errors).or_else(|| listed("errors", Some("code")))
            }
            Kind::SeeAlso => listed("see_also", None),
            Kind::Ready => self.entry.row.ready.then_some(Held::Ready),
            _ => None,
        }
    }

    /// The best proposal of a step still to do (ATL-22): the name a list gives a function with no
    /// names entry, which hashes to its NID ([`Session::proposed_name`]: ps4libdoc's, else
    /// ps5rs's, else sce_symbols', decision-20, else a string of its image, ATL-59.5); the first
    /// suggestion for a parameter the names entry does not name, held or added up to (ATL-37).
    fn take(&self, kind: Kind, position: Option<usize>) -> Option<Take> {
        match (kind, position) {
            (Kind::Name, _) if self.names_entry.is_none() && !self.linked => {
                let p = self.session.proposed_name(self.nid)?;
                let (from, by) = match &p.list {
                    crate::NameList::Ps4libdoc { file, firmware } => {
                        let at = match firmware {
                            Some(f) => format!("firmware {f}"),
                            None => "its list of known names; no firmware dump lists it".into(),
                        };
                        (
                            format!(
                                "ps4libdoc: external/ps4libdoc/{file}, {at}; it hashes to {}",
                                self.nid
                            ),
                            atlas_api::By::KnownName {
                                firmware: firmware.clone(),
                            },
                        )
                    }
                    crate::NameList::Ps5rs { file, commit } => (
                        format!(
                            "{} at {commit}: external/ps5rs/{file}; it hashes to {}",
                            atlas_external::ps5rs::NAME,
                            self.nid
                        ),
                        atlas_api::By::Ps5rs {
                            commit: commit.clone(),
                        },
                    ),
                    crate::NameList::SceSymbols { file, commit } => (
                        format!(
                            "{} at {commit}: {file}; its hash is this NID, {}",
                            atlas_external::sce_symbols::NAME,
                            self.nid
                        ),
                        atlas_api::By::SceSymbols {
                            commit: commit.clone(),
                        },
                    ),
                    crate::NameList::ImageString { image, at } => (
                        format!(
                            "a string in {image} at {at:#x}, \u{201c}{}\u{201d}: the tool tried every string in the image, and this one hashes to {}",
                            p.name, self.nid
                        ),
                        atlas_api::By::SonyString {
                            text: p.name.clone(),
                            image: image.clone(),
                        },
                    ),
                };
                Some(Take {
                    value: p.name,
                    from: vec![from],
                    taking: Taking::Name,
                    by: vec![by],
                    // The hash is the proof: what the code exports checks it.
                    kind: "measurement".into(),
                })
            }
            (Kind::Param, Some(p)) => {
                // The edit names a place in the list, which a float before `p` moves.
                let place = self.session.place_of(self.nid, p);
                // A parameter the entry holds and does not name, or one it lacks that the take
                // adds up to (Session::params_missing, ATL-37): never a take that is refused.
                match self.params.get(place) {
                    Some(param) if param["name"].is_string() => return None,
                    Some(_) => {}
                    None => {
                        self.session.params_missing(self.nid, place).ok()?;
                    }
                }
                let best = self.session.suggestions(self.nid, p).into_iter().next()?;
                Some(Take {
                    kind: best
                        .backing
                        .first()
                        .map_or_else(|| "measurement".to_string(), |b| b.cited.kind.clone()),
                    from: best.backing.iter().map(|b| b.cited.label.clone()).collect(),
                    by: best
                        .backing
                        .iter()
                        .map(|b| crate::cite::by(&b.source, self.session.freebsd_trees()))
                        .collect(),
                    value: best.name,
                    taking: Taking::Suggestion {
                        index: place,
                        rank: best.rank,
                    },
                })
            }
            _ => None,
        }
    }

    /// The step's state, its text, why, and whether it takes a form.
    fn state(&self, kind: Kind, position: Option<usize>, open: &[Open], has_person: bool) -> Stood {
        let person_open = open.iter().any(|o| o.person);
        match kind {
            Kind::Name => {
                let written = self.names_entry.is_some();
                let text = match (written, self.known) {
                    (true, _) => format!("{} — hashes to {}", self.name, self.nid),
                    (false, Some(k)) => {
                        format!("{} — {}'s; take it into names/", k.name, k.list.name())
                    }
                    (false, None) => "unnamed".to_string(),
                };
                // Every other choice hangs on a names entry (Session::function_mut): a name
                // a list gives is not yet the person's until it is taken.
                if !written && !self.linked {
                    (
                        State::Todo,
                        text,
                        "no names entry: every other choice hangs on the name, written into \
                         names/ (it must hash to the NID)"
                            .to_string(),
                        true,
                        atlas_api::Reason::NoEntry,
                    )
                } else {
                    from_elements(
                        open,
                        person_open,
                        has_person || !self.linked,
                        text,
                        can(kind, has_person || !self.linked),
                    )
                }
            }
            Kind::Returns => {
                let returns = self.names_entry.and_then(|e| e["returns"].as_str());
                let text = returns.map_or_else(|| "not declared".to_string(), str::to_string);
                from_elements(open, person_open, has_person, text, can(kind, has_person))
            }
            Kind::Arity => {
                let choice = self.session.arity_choice(self.nid);
                let variadic = self.session.fixed_before_ellipsis(self.nid);
                let variadic = variadic.map(atlas_api::words::variadic);
                let text = variadic.unwrap_or_else(|| match &choice {
                    None => "not measured".to_string(),
                    // A choice made is the person's, the integer count measured or not; a
                    // measured integer count with the float or stack count still open is a count
                    // to choose (ATL-78 follow-up), never "measured" as if settled.
                    Some(c) => match (c.chosen, c.exact) {
                        (Some(n), _) => {
                            match c.stack.as_ref().filter(|_| n > names::MAX_INTEGER_ARITY) {
                                Some(stack) => format!(
                                    "{n}, {} on the stack, chosen within {} in registers; \
                                     {stack}, and the number rests on its source",
                                    names::stack_arguments(n, 0),
                                    c.bounds
                                ),
                                None => format!("{n}, chosen within {}", c.bounds),
                            }
                        }
                        (None, Some(n)) if open.is_empty() => format!("measured {n}"),
                        (None, _) => format!("measured {}: choose it", c.bounds),
                    },
                });
                from_elements(open, person_open, has_person, text, can(kind, has_person))
            }
            Kind::Param => {
                let param = position.and_then(|p| {
                    self.params
                        .iter()
                        .zip(self.positions)
                        .find(|(_, at)| **at == Some(p as u64))
                        .map(|(v, _)| v)
                });
                let text = match param {
                    Some(p) => match (p["name"].as_str(), p["type"].as_str()) {
                        (Some(n), Some(t)) => format!("{n}: {t}"),
                        (None, Some(t)) => format!("unnamed: {t}"),
                        (Some(n), None) => format!("{n}: no type"),
                        (None, None) => "not declared".to_string(),
                    },
                    // Declared, but after a type the check cannot size: not placed, and why,
                    // never "not declared" of a parameter the list holds.
                    None => match (self.unsized_at, position) {
                        (Some((k, at)), Some(p)) if at <= p => {
                            let q = &self.params[k];
                            let ty = q["type"]
                                .as_str()
                                .filter(|t| !t.trim().is_empty())
                                .unwrap_or("no type");
                            match (at == p, q["name"].as_str()) {
                                (true, Some(n)) => {
                                    format!("{n}: {ty}, a type this tool cannot size: no place")
                                }
                                (true, None) => {
                                    format!("unnamed: {ty}, a type this tool cannot size: no place")
                                }
                                (false, _) => format!(
                                    "not placed: parameter {k}'s type {ty:?} cannot be sized"
                                ),
                            }
                        }
                        _ => "not declared".to_string(),
                    },
                };
                from_elements(open, person_open, has_person, text, can(kind, has_person))
            }
            // An API structure's or module state's kind never reaches a function's list.
            Kind::Doc
            | Kind::Errors
            | Kind::SeeAlso
            | Kind::Structure
            | Kind::Size
            | Kind::Field
            | Kind::Filler
            | Kind::Same
            | Kind::Range
            | Kind::Bind
            | Kind::Type
            | Kind::Done
            | Kind::Libc
            | Kind::SetName
            | Kind::SetKind
            | Kind::Values
            | Kind::Gaps => manual(kind, self.names_entry),
            Kind::Ready => {
                // ATL-61: what the header would write less of refuses the mark; read where the
                // card is, not for a list's states.
                let less = (self.full == Full::Yes && !self.linked && !self.entry.row.ready)
                    .then(|| {
                        let open = self
                            .entry
                            .row
                            .progress
                            .missing()
                            .map(|x| element_of(&x.what))
                            .collect();
                        crate::api::result::writes_less(self.session, self.nid, open)
                    })
                    .flatten();
                ready_state(self.entry, self.linked, less)
            }
        }
    }
}

/// Where a step stands: its state, its text, why (the precise wording), whether a person fills it
/// in, and why as a fact (ATL-55.12).
type Stood = (State, String, String, bool, atlas_api::Reason);

/// The Ready step of a function: linked by libc, marked ready, or what is still open.
fn ready_state(entry: &Entry, linked: bool, writes_less: Option<atlas_api::WritesLess>) -> Stood {
    let progress = &entry.row.progress;
    let missing: Vec<&str> = progress.missing().map(|e| e.what.as_str()).collect();
    let open: Vec<atlas_api::Element> = missing.iter().map(|w| element_of(w)).collect();
    let still = if missing.is_empty() {
        "nothing progress counts is open".to_string()
    } else {
        format!("still open: {}", missing.join(", "))
    };
    if linked {
        (
            State::Waiting,
            "linked by libc".to_string(),
            atlas_generate::progress::next_text(entry),
            false,
            atlas_api::Reason::Libc,
        )
    } else if entry.row.ready {
        (
            State::Done,
            "marked ready".to_string(),
            still,
            true,
            atlas_api::Reason::Ready { open },
        )
    } else {
        let exhausted = if progress.exhausted() {
            " · exhausted: nothing but a person's choice is left"
        } else {
            ""
        };
        (
            State::Todo,
            "when the rest is done".to_string(),
            format!("{still}{exhausted}"),
            true,
            atlas_api::Reason::NotReady {
                open,
                exhausted: progress.exhausted(),
                writes_less,
            },
        )
    }
}

/// A step whose text a person wrote with no source behind it (ps4-abi ABI-136.19), named for what.
fn mark_unsourced(
    steps: &mut [Step],
    names_entry: Option<&Value>,
    params: &[Value],
    positions: &[Option<u64>],
) {
    for s in steps.iter_mut() {
        let (holder, parts): (Option<&Value>, &[&str]) = match s.kind {
            Kind::Returns => (names_entry, &["returns"]),
            Kind::Doc => (names_entry, &["doc"]),
            Kind::Errors => (names_entry, &["returns_doc", "errors"]),
            Kind::Param => (
                s.position.and_then(|p| {
                    params
                        .iter()
                        .zip(positions)
                        .find(|(_, at)| **at == Some(p as u64))
                        .map(|(v, _)| v)
                }),
                &["name", "type", "doc"],
            ),
            _ => (None, &[]),
        };
        let Some(holder) = holder else { continue };
        let what = if s.kind == Kind::Param {
            "param"
        } else {
            "function"
        };
        let backed = names::backed_parts(what, holder);
        let bare: Vec<&str> = parts
            .iter()
            .copied()
            .filter(|p| holder.get(*p).is_some() && !backed.contains(*p))
            .collect();
        if !bare.is_empty() && s.state != State::Waiting {
            s.state = State::Unsourced;
            s.reason = atlas_api::Reason::Unsourced {
                parts: bare.iter().map(|p| p.to_string()).collect(),
            };
            s.why = format!(
                "written, no source: say how you know the {} (decision-18)",
                bare.join(" and the ")
            );
        }
    }
}

/// Each findings line with the steps it bears on; a line no step of this function reaches is
/// ready's, so that every line is somewhere. The findings come first, in their own order.
fn place_findings(steps: &mut [Step], findings: &[Finding]) {
    for (index, f) in findings.iter().enumerate() {
        let section = f.section();
        let kinds = bears_on(f);
        let mut placed = false;
        for s in steps.iter_mut().filter(|s| kinds.contains(&s.kind)) {
            s.evidence.insert(0, Evidence::Finding { index, section });
            placed = true;
        }
        if !placed {
            if let Some(s) = steps.iter_mut().find(|s| s.kind == Kind::Ready) {
                s.evidence.insert(0, Evidence::Finding { index, section });
            }
        }
    }
    for s in steps.iter_mut() {
        // The findings in their own order, before the rest.
        let (mut lines, rest): (Vec<Evidence>, Vec<Evidence>) = s
            .evidence
            .drain(..)
            .partition(|e| matches!(e, Evidence::Finding { .. }));
        lines.sort_by_key(|e| match e {
            Evidence::Finding { index, .. } => *index,
            _ => 0,
        });
        lines.extend(rest);
        s.evidence = lines;
    }
}

/// The steps in order, finished: the first to do is the current one, and the done ones counted.
/// Every list of steps is finished here: a function's, an API structure's, module state's.
pub fn list(name: String, group: Group, percent: f64, ready: bool, mut steps: Vec<Step>) -> Steps {
    // An unsourced step is a step to do, and keeps its mark (×) where it is the current one.
    let current = steps
        .iter()
        .position(|s| matches!(s.state, State::Todo | State::Unsourced));
    if let Some(i) = current.filter(|i| steps[*i].state == State::Todo) {
        steps[i].state = State::Current;
    }
    Steps {
        name,
        group,
        percent,
        ready,
        done: steps.iter().filter(|s| s.state == State::Done).count(),
        total: steps.len(),
        current,
        steps,
    }
}

/// A step of `kind` with no progress elements, notes or evidence yet.
pub fn step(kind: Kind, label: impl Into<String>, text: impl Into<String>, state: State) -> Step {
    Step {
        kind,
        position: None,
        offset: None,
        size: None,
        label: label.into(),
        text: text.into(),
        state,
        why: String::new(),
        reason: atlas_api::Reason::Other,
        held: None,
        open: Vec::new(),
        notes: Vec::new(),
        form: true,
        elements: Vec::new(),
        evidence: Vec::new(),
        cited: Vec::new(),
        libc: None,
        values: None,
        take: None,
    }
}

/// The one step of a function linked by libc (ps4-abi ABI-159): done with libc's declaration where
/// libc-report finds its page agrees with every fact measured, its source the page; where a page
/// disagrees, what it contradicts, and nothing declared. It holds every progress element, so the
/// list is still the progress entry, and it has no form: names/ takes no entry for a name libc
/// declares (ps4-abi decision-17).
fn libc_step(
    session: &Session,
    nid: &str,
    progress: &atlas_generate::progress::Progress,
    full: Full<'_>,
) -> Step {
    let declared = session.libc_declaration(nid);
    let (text, state, why, reason) = match &declared {
        Some(atlas_generate::libc_report::LibcDeclared::Agrees(d)) => (
            d.prototype.clone(),
            State::Done,
            format!(
                "libc's, {} {}, agrees with every fact measured (libc-report): libc declares it, \
                 never in a header here (decision-17)",
                d.tree, d.page
            ),
            atlas_api::Reason::LibcAgrees {
                page: d.page.clone(),
            },
        ),
        Some(atlas_generate::libc_report::LibcDeclared::Disagrees {
            tree,
            page,
            prototype,
            wrong,
        }) => (
            "libc's page disagrees: nothing is declared".to_string(),
            State::Waiting,
            format!(
                "{tree} {page}: `{prototype}` DISAGREES with the measurement (libc-report): {}. \
                 libc declares it (decision-17), and nothing here does",
                wrong.join("; ")
            ),
            atlas_api::Reason::LibcDisagrees { page: page.clone() },
        ),
        None => (
            "linked by libc".to_string(),
            State::Waiting,
            "libc declares it (decision-17); no pinned page gives its declaration".to_string(),
            atlas_api::Reason::Libc,
        ),
    };
    let mut s = step(Kind::Libc, "declared by libc", text, state);
    s.held = declared
        .as_ref()
        .and_then(|d| d.agreed())
        .map(|d| atlas_api::Held::Libc {
            prototype: d.prototype.clone(),
        });
    s.why = why;
    s.reason = reason;
    s.form = false;
    s.elements = progress.elements.iter().map(|e| e.what.clone()).collect();
    s.notes = progress.not_applicable.clone();
    s.evidence = other_evidence(Kind::Libc, None);
    if let Some(d) = declared
        .as_ref()
        .and_then(|d| d.agreed())
        .filter(|_| full == Full::Yes)
    {
        let commit = session
            .freebsd_trees()
            .iter()
            .find(|t| t.label() == d.tree)
            .map(|t| t.commit.clone())
            .unwrap_or_else(|| d.tree.rsplit(" @ ").next().unwrap_or("").to_string());
        let source = serde_json::json!({
            "for": ["function", "returns", "params"],
            "kind": "freebsd",
            "commit": commit,
            "at": d.page,
        });
        s.cited = vec![crate::cite::cite(&source, session.freebsd_trees())];
    }
    s.libc = declared;
    s
}

/// What a person can do about a function's step of `kind` that nothing known can establish
/// (ATL-54): `form` where a person fills any of it in.
fn can(kind: Kind, form: bool) -> &'static str {
    if !form {
        return "Nothing a person types settles it: the entry is declared without it";
    }
    match kind {
        Kind::Arity => {
            "A person may choose the arity, with a source, and type every parameter as an integer \
             or a pointer, with a source, or choose 0 where it takes none (decision-39, orbatlas \
             decision-15)"
        }
        Kind::Returns => "A person writes the return type, with its source",
        Kind::Param => "A person names and types it, with a source, from a reading of the code",
        _ => "A person decides what the entry says without it",
    }
}

/// A step's state from its elements: done with none open, to do with a person's part open,
/// waiting on a measurement where a tool or a console run could still establish what is open,
/// done where what is open is a person's sourced choice no measurement can check, and otherwise to
/// do, with `can`, what a person can do about it (ATL-54): a step waits only on what can come.
/// `form` where a person fills any of it in.
fn from_elements(open: &[Open], person_open: bool, form: bool, text: String, can: &str) -> Stood {
    use atlas_api::Reason;
    let why = open
        .iter()
        .map(|o| format!("{} — {}", o.what, o.methods))
        .collect::<Vec<_>>()
        .join("; ");
    if open.is_empty() {
        (
            State::Done,
            text,
            "established".to_string(),
            form,
            Reason::Settled,
        )
    } else if person_open {
        (State::Todo, text, why, form, Reason::Yours)
    } else if open.iter().any(|o| o.available) {
        (
            State::Waiting,
            text,
            format!("waiting on a measurement: {why}"),
            form,
            Reason::Waiting,
        )
    } else if open.iter().all(|o| o.sourced) {
        // Nothing can come and a person's sourced choice stands: nothing is left to do.
        (
            State::Done,
            text,
            format!("a person's sourced choice, not measured: {why}"),
            form,
            Reason::SourcedChoice,
        )
    } else {
        (
            State::Todo,
            text,
            format!("no method known can establish it: {why}. {can}"),
            form,
            Reason::NothingKnown,
        )
    }
}

/// Doc, errors or see also, off the names entry: done where it is there, with its source where it
/// needs one (ps4-abi decision-24, decision-33).
fn manual(kind: Kind, entry: Option<&Value>) -> Stood {
    use atlas_api::{CarrySection, Reason};
    let backed = entry
        .map(|e| names::backed_parts("function", e))
        .unwrap_or_default();
    let (key, part) = match kind {
        Kind::Doc => ("doc", Some("doc")),
        Kind::Errors => ("errors", Some("errors")),
        _ => ("see_also", None),
    };
    let value = entry.map(|e| &e[key]).filter(|v| !v.is_null());
    // ps4-abi decision-40: a section carried from FreeBSD's page settles the step as a person's choice.
    let section = match kind {
        Kind::Doc => Some("DESCRIPTION"),
        Kind::Errors => Some("ERRORS"),
        _ => None,
    };
    let carried = section.filter(|s| {
        atlas_external::freebsd_carry::carry(entry)
            .iter()
            .any(|c| c.section == *s && c.chosen() > 0)
    });
    if let (Some(s), None) = (carried, value) {
        let page = entry
            .and_then(|e| e["freebsd_page"].as_str())
            .filter(|p| *p != atlas_external::freebsd_carry::NONE)
            .map(str::to_string);
        let section = if kind == Kind::Doc {
            CarrySection::Description
        } else {
            CarrySection::Errors
        };
        let shown = page
            .clone()
            .unwrap_or_else(|| "the page matched by measurement".to_string());
        return (
            State::Done,
            format!("{s} carried from FreeBSD's {shown}"),
            "carried in names/ (decision-40)".to_string(),
            true,
            Reason::Pulled { section, page },
        );
    }
    let text = match (kind, value) {
        (Kind::Doc, Some(v)) => v.as_str().unwrap_or("").to_string(),
        (Kind::Doc, None) => "what it does".to_string(),
        (_, Some(Value::Array(list))) if !list.is_empty() => match kind {
            Kind::Errors => list
                .iter()
                .filter_map(|e| e["code"].as_str())
                .collect::<Vec<_>>()
                .join(", "),
            _ => list
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
        },
        _ => "none listed".to_string(),
    };
    match (value, part) {
        (None, _) => (
            State::Todo,
            text,
            "none written in names/ yet".to_string(),
            true,
            Reason::NotWritten,
        ),
        (Some(_), Some(p)) if !backed.contains(p) => (
            State::Todo,
            text,
            format!("no source backs the {p} (decision-18)"),
            true,
            Reason::Unsourced {
                parts: vec![p.to_string()],
            },
        ),
        _ => (
            State::Done,
            text,
            "written in names/".to_string(),
            true,
            Reason::Written,
        ),
    }
}

mod range;
mod structure;

pub use range::*;
pub use structure::*;
