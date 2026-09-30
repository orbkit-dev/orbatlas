// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The steps that settle a function (ABI-136.17): name, returns, arity, each argument, doc, errors,
//! see also, ready, each marked done, current, to do or waiting on a measurement, with why, the
//! progress elements it rests on and the evidence that bears on it. The Workbench's right panel is
//! this list and the selected step below it. An API structure's steps ([`of_layout`]) and a range
//! of module state's (`crate::state`) are the same [`Step`]s, finished by the same [`list`]
//! (ABI-136.9): one list, one panel.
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
    // An API structure's (ABI-136.9), and a range of module state's.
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
    /// A function linked by libc (decision-17): its whole declaration is libc's, where libc-report
    /// finds the page agrees with the measurement (ABI-159).
    Libc,
    // A constant set's (ABI-136.21, decision-41).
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
    /// Only a measurement is missing: nothing a person types settles it.
    Waiting,
    /// A person wrote its text, and no source backs it: a save is refused until one does
    /// (ABI-136.19).
    Unsourced,
}

/// What bears on a step, as the panel's Evidence tab shows it: a line of the findings by its index
/// in `GET .../findings` and its section, the callers, FreeBSD's page, the see-also proposals, a
/// parameter's measurement and suggestions, the progress, the header's declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Evidence {
    Finding {
        index: usize,
        section: Section,
    },
    Callers,
    Page,
    SeeAlso,
    Param {
        position: usize,
    },
    Progress,
    Declaration,
    /// A line of an API structure's findings, by its index in `GET .../layouts/{key}` (ABI-136.9).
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
}

/// One step.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub kind: Kind,
    /// The integer position of an argument's step.
    pub position: Option<usize>,
    /// A field's or a filler's offset, and its bytes (ABI-136.9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    pub label: String,
    /// What it holds now, or what it asks for, in a few words.
    pub text: String,
    pub state: State,
    /// Why it stands where it does.
    pub why: String,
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
    /// front end shows beside it (ABI-136.9). Empty where it holds no sourced name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cited: Vec<crate::cite::Cited>,
    /// libc's declaration, on a linked function's one step: its name, return and each argument as
    /// the page writes them, or the page's disagreement (ABI-159).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub libc: Option<atlas_generate::libc_report::LibcDeclared>,
    /// An argument's values (ABI-136.21, decision-41): the set bound to it, or the sets to bind,
    /// where one is bound or callers pass constants.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<crate::constants::ArgValues>,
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
/// (`<key>: size`) is its argument's, or the return's; what nothing else claims is ready's.
pub fn step_of(what: &str) -> (Kind, Option<usize>) {
    if let Some(n) = what
        .strip_prefix("arg ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|n| n.parse().ok())
    {
        return (Kind::Param, Some(n));
    }
    if let Some((key, _)) = what.split_once(": ") {
        if key.contains(':') {
            return match key
                .rsplit(':')
                .next()
                .and_then(|a| a.strip_prefix("arg"))
                .and_then(|n| n.parse().ok())
            {
                Some(n) => (Kind::Param, Some(n)),
                None => (Kind::Returns, None),
            };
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
            "arity" | "float" | "stack" | "variadic" | "wrapper" | "pending" | "unknown" => {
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
/// findings aside showed and the step list must still show (ABI-136.17 AC #4).
pub fn unreached_sections(bears: impl Fn(&Finding) -> Vec<Kind>) -> Vec<Section> {
    let line = |label: &str| Finding {
        label: label.to_string(),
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
        Kind::Returns => vec![Evidence::Page, Evidence::Declaration],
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
        what: e.what.clone(),
        person: e.person,
        methods: e.methods_text(),
    }
}

/// `sceFoo`'s steps, from its progress `entry` (`None` where progress has no row for it) and its
/// `findings` as `GET .../findings` serves them.
pub fn of(session: &Session, nid: &str, entry: Option<&Entry>, findings: &[Finding]) -> Steps {
    let names_entry = session
        .function_entry(nid)
        .map(|i| &session.names()["functions"][i]);
    let known = session.known_name(nid).map(|k| k.name.clone());
    let name = names_entry
        .and_then(|e| e["function"].as_str())
        .map(str::to_string)
        .or(known.clone())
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
    let linked = entry.group == Group::Linked;
    let progress = &entry.row.progress;
    // ABI-159: a function linked by libc is libc's to declare, whole: one step, no choice to make.
    if linked {
        let mut one = libc_step(session, nid, progress);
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
    let sizes = names::structure_sizes(session.names(), session.measured());
    let positions = names::integer_positions(params, &sizes);
    for p in positions.iter().flatten() {
        keys.insert((Kind::Param, Some(*p as usize)));
    }

    let mut steps: Vec<Step> = keys
        .into_iter()
        .map(|(kind, position)| {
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
            let person_open = open.iter().any(|o| o.person);
            let has_person = elements.iter().any(|e| e.person);
            let param = position.and_then(|p| {
                params
                    .iter()
                    .zip(&positions)
                    .find(|(_, at)| **at == Some(p as u64))
                    .map(|(v, _)| v)
            });
            let (state, text, why, form) = match kind {
                Kind::Name => {
                    let written = names_entry.is_some();
                    let text = match (written, &known) {
                        (true, _) => format!("{name} — hashes to {nid}"),
                        (false, Some(k)) => format!("{k} — ps4libdoc's; take it into names/"),
                        (false, None) => "unnamed".to_string(),
                    };
                    // Every other choice hangs on a names entry (Session::function_mut): a name
                    // ps4libdoc knows is not yet the person's until it is taken.
                    if !written && !linked {
                        (
                            State::Todo,
                            text,
                            "no names entry: every other choice hangs on the name, written into \
                             names/ (it must hash to the NID)"
                                .to_string(),
                            true,
                        )
                    } else {
                        from_elements(&open, person_open, has_person || !linked, text)
                    }
                }
                Kind::Returns => {
                    let returns = names_entry.and_then(|e| e["returns"].as_str());
                    let text = returns.map_or_else(|| "not declared".to_string(), str::to_string);
                    from_elements(&open, person_open, has_person, text)
                }
                Kind::Arity => {
                    let choice = session.arity_choice(nid);
                    let text = match &choice {
                        None => "not measured".to_string(),
                        Some(c) => match (c.exact, c.chosen) {
                            (Some(n), _) => format!("measured {n}"),
                            (None, Some(n)) => format!("{n}, chosen within {}", c.bounds),
                            (None, None) => format!("measured {}: choose it", c.bounds),
                        },
                    };
                    from_elements(&open, person_open, has_person, text)
                }
                Kind::Param => {
                    let text = match param {
                        Some(p) => match (p["name"].as_str(), p["type"].as_str()) {
                            (Some(n), Some(t)) => format!("{n}: {t}"),
                            (None, Some(t)) => format!("unnamed: {t}"),
                            (Some(n), None) => format!("{n}: no type"),
                            (None, None) => "not declared".to_string(),
                        },
                        None => "not declared".to_string(),
                    };
                    from_elements(&open, person_open, has_person, text)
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
                | Kind::Gaps => manual(kind, names_entry),
                Kind::Ready => {
                    let missing: Vec<&str> = progress.missing().map(|e| e.what.as_str()).collect();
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
                        )
                    } else if entry.row.ready {
                        (State::Done, "marked ready".to_string(), still, true)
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
                        )
                    }
                }
            };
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
                open,
                notes,
                form,
                elements: elements.iter().map(|e| e.what.clone()).collect(),
                evidence: other_evidence(kind, position),
                cited: Vec::new(),
                libc: None,
                values: match (kind, position) {
                    (Kind::Param, Some(p)) => crate::constants::arg_values(session, nid, p),
                    _ => None,
                },
            }
        })
        .collect();

    // A step whose text a person wrote with no source behind it (ABI-136.19): named for what.
    for s in &mut steps {
        let (holder, parts): (Option<&Value>, &[&str]) = match s.kind {
            Kind::Returns => (names_entry, &["returns"]),
            Kind::Doc => (names_entry, &["doc"]),
            Kind::Errors => (names_entry, &["returns_doc", "errors"]),
            Kind::Param => (
                s.position.and_then(|p| {
                    params
                        .iter()
                        .zip(&positions)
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
            s.why = format!(
                "written, no source: say how you know the {} (decision-18)",
                bare.join(" and the ")
            );
        }
    }

    // Each findings line with the steps it bears on; a line no step of this function reaches is
    // ready's, so that every line is somewhere.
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
    for s in &mut steps {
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

    list(
        name,
        entry.group,
        progress.percent(),
        entry.row.ready,
        steps,
    )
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
        open: Vec::new(),
        notes: Vec::new(),
        form: true,
        elements: Vec::new(),
        evidence: Vec::new(),
        cited: Vec::new(),
        libc: None,
        values: None,
    }
}

/// The one step of a function linked by libc (ABI-159): done with libc's declaration where
/// libc-report finds its page agrees with every fact measured, its source the page; where a page
/// disagrees, what it contradicts, and nothing declared. It holds every progress element, so the
/// list is still the progress entry, and it has no form: names/ takes no entry for a name libc
/// declares (decision-17).
fn libc_step(session: &Session, nid: &str, progress: &atlas_generate::progress::Progress) -> Step {
    let declared = session.libc_declaration(nid);
    let (text, state, why) = match &declared {
        Some(atlas_generate::libc_report::LibcDeclared::Agrees(d)) => (
            d.prototype.clone(),
            State::Done,
            format!(
                "libc's, {} {}, agrees with every fact measured (libc-report): libc declares it, \
                 never in a header here (decision-17)",
                d.tree, d.page
            ),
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
        ),
        None => (
            "linked by libc".to_string(),
            State::Waiting,
            "libc declares it (decision-17); no pinned page gives its declaration".to_string(),
        ),
    };
    let mut s = step(Kind::Libc, "declared by libc", text, state);
    s.why = why;
    s.form = false;
    s.elements = progress.elements.iter().map(|e| e.what.clone()).collect();
    s.notes = progress.not_applicable.clone();
    s.evidence = other_evidence(Kind::Libc, None);
    if let Some(d) = declared.as_ref().and_then(|d| d.agreed()) {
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

/// A step's state from its elements: done with none open, to do with a person's part open, else
/// waiting on a measurement. `form` where a person fills any of it in.
fn from_elements(
    open: &[Open],
    person_open: bool,
    form: bool,
    text: String,
) -> (State, String, String, bool) {
    let why = open
        .iter()
        .map(|o| format!("{} — {}", o.what, o.methods))
        .collect::<Vec<_>>()
        .join("; ");
    if open.is_empty() {
        (State::Done, text, "established".to_string(), form)
    } else if person_open {
        (State::Todo, text, why, form)
    } else {
        (
            State::Waiting,
            text,
            format!("waiting on a measurement: {why}"),
            form,
        )
    }
}

/// Doc, errors or see also, off the names entry: done where it is there, with its source where it
/// needs one (decision-24, decision-33).
fn manual(kind: Kind, entry: Option<&Value>) -> (State, String, String, bool) {
    let backed = entry
        .map(|e| names::backed_parts("function", e))
        .unwrap_or_default();
    let (key, part) = match kind {
        Kind::Doc => ("doc", Some("doc")),
        Kind::Errors => ("errors", Some("errors")),
        _ => ("see_also", None),
    };
    let value = entry.map(|e| &e[key]).filter(|v| !v.is_null());
    // decision-40: a section carried from FreeBSD's page settles the step as a person's choice.
    let section = match kind {
        Kind::Doc => Some("DESCRIPTION"),
        Kind::Errors => Some("ERRORS"),
        _ => None,
    };
    let carried = section.filter(|s| {
        atlas_external::freebsd_carry::carry(entry)
            .iter()
            .any(|c| c.section == *s && !c.paragraphs.is_empty())
    });
    if let (Some(s), None) = (carried, value) {
        let page = entry
            .and_then(|e| e["freebsd_page"].as_str())
            .filter(|p| *p != atlas_external::freebsd_carry::NONE)
            .map_or_else(
                || "the page matched by measurement".to_string(),
                str::to_string,
            );
        return (
            State::Done,
            format!("{s} carried from FreeBSD's {page}"),
            "carried in names/ (decision-40)".to_string(),
            true,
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
        ),
        (Some(_), Some(p)) if !backed.contains(p) => (
            State::Todo,
            text,
            format!("no source backs the {p} (decision-18)"),
            true,
        ),
        _ => (State::Done, text, "written in names/".to_string(), true),
    }
}

// --- an API structure's steps (ABI-136.9) --------------------------------------------------------

/// The field progress element at `offset` of a layout: `field name at +0x…`.
fn field_element(what: &str) -> Option<u64> {
    let hex = what.strip_prefix("field name at +0x")?;
    u64::from_str_radix(hex, 16).ok()
}

/// The findings lines of a layout in `parts`, about a byte of `[start, end)` where given, as the
/// Evidence tab shows them: by their index in `GET .../layouts/{key}`.
fn items_on(
    items: &[crate::layouts::Item],
    parts: &[crate::layouts::Part],
    span: Option<(u64, u64)>,
) -> Vec<Evidence> {
    items
        .iter()
        .enumerate()
        .filter(|(_, i)| parts.contains(&i.part))
        .filter(|(_, i)| match (span, i.offset) {
            (None, _) => true,
            (Some((s, e)), Some(o)) => s <= o && o < e,
            (Some(_), None) => false,
        })
        .map(|(index, _)| Evidence::Item { index })
        .collect()
}

/// The steps of the layout `m` (an argument's structure, named in names/ and reaching the headers):
/// its structure's name, its measured size, each field, each run of filler to split, the same layout
/// elsewhere to bind, ready. Each rests on the layout's progress elements where progress counts it
/// ([`atlas_generate::progress`], as the site reads it); `items` are its findings as `GET
/// .../layouts/{key}` serves them, and `fields` its field rows.
pub fn of_layout(
    session: &Session,
    marks: &crate::marks::Marks,
    m: &crate::layouts::Model,
    items: &[crate::layouts::Item],
    fields: &[crate::layouts::FieldRow],
) -> Steps {
    use crate::layouts::Part as P;
    let key = &m.keys[0];
    let entry = marks.layout_progress(key, m.bound.as_deref());
    let elements: Vec<&Element> = entry
        .map(|e| e.row.progress.elements.iter().collect())
        .unwrap_or_default();
    let names_entry = session
        .structure_entry(key)
        .map(|i| &session.names()["structures"][i]);
    let mut steps = Vec::new();

    // The structure's name: every other choice hangs on it.
    let sourced = names_entry.is_some_and(|e| crate::layouts::structure_status(e) == '●');
    let mut name = step(
        Kind::Structure,
        "structure",
        m.bound.clone().unwrap_or_else(|| "a name for it".into()),
        match (&m.bound, sourced) {
            (Some(_), true) => State::Done,
            _ => State::Todo,
        },
    );
    name.why = match (&m.bound, sourced) {
        (None, _) => {
            "no structure is bound to this layout: every field hangs on its name, written \
                      into names/ with its source"
                .into()
        }
        (Some(_), false) => "no source backs the structure's name (decision-18)".into(),
        (Some(n), true) => format!("{n}, sourced, in names/"),
    };
    name.evidence = items_on(items, &[P::CarriedOn, P::Same], None);
    name.cited = names_entry
        .map(|e| crate::cite::cited(e, session.freebsd_trees()))
        .unwrap_or_default();
    steps.push(name);

    // The size: a measurement settles it, nothing typed does.
    let sizes: Vec<&Element> = elements
        .iter()
        .copied()
        .filter(|e| e.what == "size" || e.what == "console size")
        .collect();
    let open: Vec<Open> = sizes
        .iter()
        .filter(|e| !e.established)
        .map(|e| open_of(e))
        .collect();
    let text = match m.extent {
        Some(b) => format!("{b} B (measured)"),
        None => "no extent measured".into(),
    };
    let (state, _, why, _) = from_elements(&open, false, false, text.clone());
    let mut size = step(Kind::Size, "size", text, state);
    size.why = why;
    size.form = false;
    size.elements = sizes.iter().map(|e| e.what.clone()).collect();
    size.open = open;
    size.evidence = items_on(items, &[P::Extent, P::Callers], None);
    steps.push(size);

    // Each field, and each run of filler, in offset order.
    let points = crate::layouts::split_points(m);
    for row in fields {
        let (offset, end) = m
            .fields
            .get(row.index)
            .and_then(crate::layouts::span)
            .unwrap_or((row.offset, row.offset + 1));
        let inside: Vec<&Element> = elements
            .iter()
            .copied()
            .filter(|e| field_element(&e.what).is_some_and(|o| offset <= o && o < end))
            .collect();
        let open: Vec<Open> = inside
            .iter()
            .filter(|e| !e.established)
            .map(|e| open_of(e))
            .collect();
        let mut s = if row.filler {
            let splits: Vec<String> = points
                .iter()
                .filter(|p| offset < **p && **p < end)
                .map(|p| format!("+{p}"))
                .collect();
            let mut s = step(
                Kind::Filler,
                format!("bytes +{offset}..+{end}"),
                format!("filler {}", row.ty),
                if splits.is_empty() {
                    State::Done
                } else {
                    State::Todo
                },
            );
            s.why = if splits.is_empty() {
                "no access begins or ends inside: nothing to split until evidence appears".into()
            } else {
                format!(
                    "an access begins or ends at {}: split there, and name the field",
                    splits.join(", ")
                )
            };
            s
        } else {
            let named = row.name_status == '●' && row.type_status != '✗';
            let mut s = step(
                Kind::Field,
                format!("field +{offset}"),
                format!("{}: {}", row.name, row.ty),
                if named && open.is_empty() && row.faults.is_empty() {
                    State::Done
                } else {
                    State::Todo
                },
            );
            s.why = if !row.faults.is_empty() {
                format!("check refuses it: {}", row.faults.join(", "))
            } else if named && open.is_empty() {
                "named, typed and sourced".into()
            } else if row.name_status != '●' {
                "a name for it, with its source".into()
            } else {
                "a source for its type".into()
            };
            s
        };
        s.offset = Some(offset);
        s.size = Some(end - offset);
        s.cited = row.cited.clone();
        s.elements = inside.iter().map(|e| e.what.clone()).collect();
        s.open = open;
        s.evidence = items_on(
            items,
            &[P::Accesses, P::Contents, P::Callers, P::Freebsd],
            Some((offset, end)),
        );
        steps.push(s);
    }

    // The same layout elsewhere: one object with it, and not bound to its structure yet.
    let record = &session.measured()["structures"][key];
    let others: Vec<&str> = record["shared_objects"]["with"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| w["key"].as_str())
        .filter(|k| !m.keys.iter().any(|b| b == k))
        .collect();
    if m.keys.len() > 1 || !others.is_empty() {
        let mut s = step(
            Kind::Same,
            "same layout elsewhere",
            if others.is_empty() {
                format!("bound: {}", m.keys[1..].join(", "))
            } else {
                format!("{}: bind them", others.join(", "))
            },
            if others.is_empty() {
                State::Done
            } else {
                State::Todo
            },
        );
        s.why = if others.is_empty() {
            "every layout one object reaches with it is bound to its structure (decision-22)".into()
        } else {
            "one object reaches these layouts too: a structure bound to them all is one name for \
             one memory (decision-22)"
                .into()
        };
        s.evidence = items_on(items, &[P::Same], None);
        steps.push(s);
    }

    // Ready: the person's judgement, when the rest is done.
    let ready = entry.is_some_and(|e| e.row.ready);
    let missing: Vec<String> = entry
        .map(|e| e.row.progress.missing().map(|x| x.what.clone()).collect())
        .unwrap_or_default();
    let mut r = step(
        Kind::Ready,
        "ready",
        if ready {
            "marked ready"
        } else {
            "when the rest is done"
        },
        if ready { State::Done } else { State::Todo },
    );
    r.why = if missing.is_empty() {
        "nothing progress counts is open".into()
    } else {
        format!("still open: {}", missing.join(", "))
    };
    r.evidence = items_on(items, &[P::Progress], None);
    steps.push(r);

    let (group, percent) = entry.map_or((Group::Untouched, 0.0), |e| {
        (e.group, e.row.progress.percent())
    });
    list(
        m.bound.clone().unwrap_or_else(|| key.clone()),
        group,
        percent,
        ready,
        steps,
    )
}

// --- a range of module state's steps (ABI-136.9) -------------------------------------------------

/// The steps of the candidate range `[start, end)` of the image shown's module state (ABI-152):
/// the range as measured, whether it is API (a pointer into it a function returns, with a step to
/// bind it to a names/ structure), the structure a person names over it with decomp's alignment
/// warned about, a field per measured access, and done. Written to annotations/ (decision-38),
/// never a header. Each step's evidence is the measured accesses that bear on it, by their index in
/// the range's `accesses`. `hands_out` names the function where the range is API, else `None`.
pub fn of_range(
    session: &Session,
    measured: &serde_json::Value,
    start: u64,
    end: u64,
    hands_out: Option<String>,
) -> Steps {
    let size = end - start;
    let accesses = session.accesses_in(measured, start, end);
    let laid = session
        .shown_file()
        .and_then(|f| f.annotations().ok())
        .and_then(|a| a.globals.into_iter().find(|g| g.at == start));
    let functions: BTreeSet<String> = accesses.iter().map(|a| a.name.clone()).collect();
    let named = laid.is_some();
    // The person's entry as written, for its sources: the chips beside each name.
    let raw: serde_json::Value = session
        .shown_file()
        .and_then(|f| {
            f.list("globals")
                .iter()
                .find(|g| {
                    g["at"]
                        .as_str()
                        .and_then(atlas_choices::names::parse_address)
                        == Some(start)
                })
                .cloned()
        })
        .unwrap_or_default();
    let trees = session.freebsd_trees();
    let mut steps = Vec::new();

    // The range, as measured: nothing typed settles it.
    let mut range = step(
        Kind::Range,
        "range",
        format!(
            "{start:#x} .. {end:#x}, {} address(es), {} function(s) (measured)",
            accesses
                .iter()
                .map(|a| a.address)
                .collect::<BTreeSet<_>>()
                .len(),
            functions.len()
        ),
        State::Done,
    );
    range.offset = Some(start);
    range.size = Some(size);
    range.form = false;
    range.why =
        "measured (ABI-152): a candidate range, never a structure; a person names it".into();
    range.evidence = vec![Evidence::Candidates];
    range
        .evidence
        .extend((0..accesses.len()).map(|index| Evidence::Access { index }));
    steps.push(range);

    // API: a pointer into it is handed out, so it is one memory that also has a name at the caller.
    if let Some(function) = &hands_out {
        let mut bind = step(
            Kind::Bind,
            "handed out",
            format!("{function} returns a pointer into it: bind it to the names/ structure"),
            if named { State::Done } else { State::Todo },
        );
        bind.offset = Some(start);
        bind.why = "a function returns a pointer into this range (ABI-136.9): it is API too, so \
                    one memory has one name — bind it to the structure a caller's argument binds"
            .into();
        steps.push(bind);
    }

    // The structure over the range: a person's name, with decomp's alignment warned about.
    let mut structure = step(
        Kind::Structure,
        "structure",
        laid.as_ref()
            .map(|g| g.structure.clone())
            .unwrap_or_else(|| "a name for the range".into()),
        if named { State::Done } else { State::Todo },
    );
    structure.offset = Some(start);
    structure.size = Some(size);
    structure.why = match &laid {
        Some(g) => format!("{} laid over the range, in annotations/", g.structure),
        None => format!(
            "\u{26a0} decomp rounds a structure to its alignment: {size} B is laid only where it \
             is a multiple of the fields' alignment (docs/annotations-schema.md). Named in \
             annotations/, this image only \u{2014} never a header"
        ),
    };
    structure.evidence = (0..accesses.len())
        .map(|index| Evidence::Access { index })
        .collect();
    structure.cited = crate::cite::cited(&raw, trees);
    steps.push(structure);

    // A field per measured access-start: its address, and the person's name where they gave one.
    let mut seen = BTreeSet::new();
    for a in &accesses {
        if !seen.insert(a.offset) {
            continue;
        }
        let field = laid.as_ref().and_then(|g| g.field_at(a.address));
        let done = field.is_some();
        let taken = a.access == "address";
        let mut f = step(
            Kind::Field,
            format!("field {:#x}", a.address),
            match field {
                Some(fd) => format!(
                    "{}: {}",
                    fd.name,
                    fd.ty.clone().unwrap_or_else(|| "no type".into())
                ),
                None if taken => "its address is taken: a name for it".into(),
                None => "a name for it, from the accesses".into(),
            },
            if done { State::Done } else { State::Todo },
        );
        f.offset = Some(a.offset);
        f.size = a.width;
        f.cited = raw["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["offset"].as_u64() == Some(a.offset))
            .map(|x| crate::cite::cited(x, trees))
            .unwrap_or_default();
        f.why = match field {
            Some(_) => "named in annotations/".into(),
            None => format!(
                "+{} of the range, {} B, {} by {}",
                a.offset,
                a.width.unwrap_or(0),
                a.access,
                a.name
            ),
        };
        f.evidence = accesses
            .iter()
            .enumerate()
            .filter(|(_, x)| x.offset == a.offset)
            .map(|(i, _)| Evidence::Access { index: i })
            .collect();
        steps.push(f);
    }

    // Done: the person's judgement, when the fields are named.
    let unnamed = accesses
        .iter()
        .map(|a| a.offset)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|o| laid.as_ref().and_then(|g| g.field_at(start + o)).is_none())
        .count();
    let mut done = step(
        Kind::Done,
        "done",
        if named && unnamed == 0 {
            "every field named"
        } else {
            "when the fields are named"
        },
        if named && unnamed == 0 {
            State::Done
        } else {
            State::Todo
        },
    );
    done.form = false;
    done.why = if !named {
        "name the range first".into()
    } else if unnamed == 0 {
        "every measured access is named".into()
    } else {
        format!("{unnamed} access(es) not named yet")
    };
    steps.push(done);

    list(
        laid.map(|g| g.structure)
            .unwrap_or_else(|| format!("{start:#x}..{end:#x}")),
        if named {
            Group::InProgress
        } else {
            Group::Untouched
        },
        0.0,
        false,
        steps,
    )
}
