// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's findings, each line with what it rests on and where in the code it was seen
//! (ps4-abi doc-5 §3.3, §3.4; ABI-70): a line's detail is its assumption, method and task; a line with an
//! address points into the listing, and a listing line selects the findings seen at its address.

use atlas_decomp::listing::{Line, SpanKind};
use atlas_format::measured::{FunctionRecord as _, StructureRecord as _};
use serde::Serialize;
use serde_json::Value;

use crate::Session;

/// One fact of the measurement a line rests on, as measured/ records it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Basis {
    /// Which fact: `arity floor`, `#0 pointer`, `uses`.
    pub what: String,
    pub source: Option<String>,
    pub assumes: Option<String>,
    pub method: Option<String>,
    pub task: Option<String>,
}

/// Where a findings line belongs: a fact of the function, what a console run logged, what was seen
/// at an instruction, or the usage protocol (ps4-abi doc-5 §3.4). The findings are shown in this order, each
/// section under its heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Fact,
    Run,
    InCode,
    /// The global state the function touches (ps4-abi ABI-152): each candidate range, or lone address,
    /// and who accesses it.
    Global,
    Usage,
}

impl Section {
    /// Every section, in the order the findings are shown.
    pub const ALL: [Section; 5] = [
        Section::Fact,
        Section::Run,
        Section::InCode,
        Section::Global,
        Section::Usage,
    ];
}

/// The label of a line of global state.
pub const GLOBAL: &str = "global";

/// One line of the findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub label: String,
    pub text: String,
    pub basis: Vec<Basis>,
    /// The instructions it was seen at, in address order.
    pub at: Vec<u64>,
    /// The line is about one instruction of the code, not about the function.
    pub in_code: bool,
    /// A line of the usage protocol (ps4-abi ABI-54): the corpus it is from, as `x` names it, and its
    /// sample call site's id, which Enter opens.
    pub sample: Option<(String, String)>,
    /// The version its facts were measured at (ps4-abi decision-29 §7): `[ps4 11.00]`, or with the arm a
    /// gated function's run planted. `None` for a line no measured fact backs.
    pub scope: Option<String>,
    /// What the line says, as facts a front end words (ATL-55.12), each argument counted from 0.
    #[serde(skip)]
    pub facts: Vec<atlas_api::Fact>,
    /// The module its addresses are of: the measured image's name, where one is.
    #[serde(skip)]
    pub module: Option<String>,
}

impl Finding {
    /// The section the line is shown in.
    pub fn section(&self) -> Section {
        if self.in_code {
            Section::InCode
        } else if self.label == RUN {
            Section::Run
        } else if self.label == GLOBAL {
            Section::Global
        } else if self.sample.is_some() {
            Section::Usage
        } else {
            Section::Fact
        }
    }

    /// The address the code goes to from this line when it is at `now`: the next one the line was
    /// seen at, round to its first; `None` for a line seen at no instruction.
    pub fn next_address(&self, now: Option<u64>) -> Option<u64> {
        let first = *self.at.first()?;
        Some(
            match now.and_then(|a| self.at.iter().position(|x| *x == a)) {
                Some(i) => self.at[(i + 1) % self.at.len()],
                None => first,
            },
        )
    }

    /// The full text of the line: the line, then each fact under it with its assumption, method and
    /// task, each named even where measured/ records none.
    pub fn detail(&self) -> Vec<String> {
        let mut out = vec![format!("{} — {}", self.label, self.text)];
        if !self.at.is_empty() {
            let at: Vec<String> = self.at.iter().map(|a| format!("{a:#x}")).collect();
            out.push(format!("seen at {}", at.join(", ")));
        }
        if self.basis.is_empty() {
            out.push(
                "nothing in measured/ backs this line: it says what was not measured, or what a \
                 key would do"
                    .into(),
            );
        }
        let or_none = |v: &Option<String>| v.clone().unwrap_or_else(|| "(none recorded)".into());
        for b in &self.basis {
            out.push(String::new());
            out.push(match &b.source {
                Some(s) => format!("{} — {s}", b.what),
                None => b.what.clone(),
            });
            out.push(format!("  assumes: {}", or_none(&b.assumes)));
            out.push(format!("  method: {}", or_none(&b.method)));
            out.push(format!("  task: {}", or_none(&b.task)));
        }
        out
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// `what`, with the assumption, method and task of `fact`, or of `parent` where `fact` records
/// none: a list's entries share the list's.
fn basis(what: String, fact: &Value, parent: Option<&Value>) -> Basis {
    let get = |k: &str| text(&fact[k]).or_else(|| parent.and_then(|p| text(&p[k])));
    Basis {
        what,
        source: get("source"),
        assumes: get("assumes"),
        method: get("method"),
        task: get("task"),
    }
}

/// The floor of `key` a choice is held to ([`names::floor_of`]), and the higher one only FreeBSD's
/// syscall table gives ([`names::table_floor`]): what a count says as a fact.
pub(crate) fn floors(record: &Value, key: &str) -> (Option<u64>, Option<u64>) {
    use atlas_choices::names;
    let record = record.function();
    (
        names::floor_of(&record, key),
        names::table_floor(&record).filter(|_| key == "arity"),
    )
}

/// The facts a line of the function's own facts says (ATL-55.12): read off its record, as
/// [`of`]'s bases are; `short` is [`Session::function_findings`]' line, read only where it names
/// what the record holds by its NID alone (a callee, a page).
fn facts(record: &Value, label: &str, short: &str) -> Vec<atlas_api::Fact> {
    use atlas_api::{Fact, Registers};
    let count = |key: &str, of: Registers| {
        let (floor, table) = floors(record, key);
        let ceiling = record[key]["ceiling"]["value"].as_u64();
        let callers = record[key]["ceiling"]["callers"]
            .as_array()
            .map_or(0, Vec::len);
        vec![Fact::Count {
            of,
            floor,
            table,
            ceiling,
            callers,
        }]
    };
    let by_position = |key: &str, callers: bool| -> Vec<Fact> {
        record[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let position = c["position"].as_u64()? as usize;
                Some(if key == "widths" {
                    Fact::Width {
                        position,
                        bits: c["bits"].as_u64()?,
                    }
                } else {
                    Fact::Class {
                        position,
                        class: text(&c["class"])?,
                        callers,
                    }
                })
            })
            .collect()
    };
    // What a line names after an arrow: `errno template → <callee>; failure …`.
    let after_arrow = || {
        short
            .split_once("→ ")
            .map(|(_, r)| r.split(';').next().unwrap_or(r).trim().to_string())
            .unwrap_or_default()
    };
    match label {
        "absent" => vec![Fact::Absent],
        "sdk arm" => vec![Fact::OtherFirmware],
        "arity" => count("arity", Registers::Integer),
        "float" => count("float_arity", Registers::Float),
        "stack" => count("stack_arity", Registers::Stack),
        "variadic" => vec![Fact::Variadic {
            verdict: record["variadic"]["value"].as_bool(),
        }],
        "classes" => by_position("classes", false),
        "callers" => by_position("caller_classes", true),
        "widths" => by_position("widths", false),
        "returns" => {
            let mut bits = Vec::new();
            let mut by_call = false;
            for r in record["returns"].as_array().into_iter().flatten() {
                if r["by"] == "call" {
                    by_call = true;
                }
                if let Some(b) = r["bits"].as_u64() {
                    if !bits.contains(&b) {
                        bits.push(b);
                    }
                }
            }
            vec![Fact::Returns { bits, by_call }]
        }
        "wrapper" if short.starts_with("thin wrapper") => vec![Fact::Wrapper {
            syscall: record["wrapper"]["syscall"].as_u64().unwrap_or(0),
            name: short
                .rsplit_once(" (")
                .map(|(_, n)| n.trim_end_matches(')').to_string()),
        }],
        "syscall" => record["syscall_stub"]["nr"]
            .as_u64()
            .map(|syscall| Fact::SyscallStub { syscall })
            .into_iter()
            .collect(),
        "wrapper" if short.starts_with("errno template") => vec![Fact::ErrnoWrapper {
            callee: after_arrow(),
        }],
        "wrapper" => vec![Fact::Forwarder {
            callee: after_arrow(),
        }],
        "F" if short.starts_with("copies ") => vec![Fact::Copies {
            page: short
                .rsplit_once('(')
                .map(|(_, p)| p.split(')').next().unwrap_or(p).to_string())
                .unwrap_or_else(|| short.trim_start_matches("copies ").to_string()),
        }],
        "F" => vec![Fact::CannotCopy],
        "unknown" => vec![Fact::Unsettled {
            what: record["not_established"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, _)| k.clone())
                .collect(),
        }],
        "pending" => vec![Fact::Pending],
        _ => Vec::new(),
    }
}

/// The module the shown measurement is of: its image's name.
fn module(session: &Session) -> Option<String> {
    session
        .shown_measured()
        .ok()
        .and_then(|m| m["image"]["name"].as_str())
        .map(str::to_string)
}

fn hex(v: &Value) -> Option<u64> {
    u64::from_str_radix(v.as_str()?.trim_start_matches("0x"), 16).ok()
}

/// A floor and a ceiling, each its own fact.
fn bounds(record: &Value, key: &str, what: &str) -> Vec<Basis> {
    ["floor", "ceiling"]
        .into_iter()
        .filter(|side| record[key][side].is_object())
        .map(|side| {
            let fact = &record[key][side];
            basis(
                format!("{what} {side} {}", text(&fact["value"]).unwrap_or_default()),
                fact,
                None,
            )
        })
        .collect()
}

/// One fact per position of a list such as `classes`.
fn per_position(record: &Value, key: &str, value: &str, unit: &str) -> Vec<Basis> {
    record[key]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            basis(
                format!(
                    "{key} #{} {}{unit}",
                    text(&c["position"]).unwrap_or_default(),
                    text(&c[value]).unwrap_or_default()
                ),
                c,
                None,
            )
        })
        .collect()
}

/// Every line of `nid`'s findings: the facts of [`Session::function_findings`], each with what it
/// rests on, then one line per instruction the run tied to an argument and per call an argument
/// reached, in address order.
pub fn of(session: &Session, nid: &str) -> Vec<Finding> {
    let record = session.record(nid);
    let tag = session.fact_tag(nid);
    let mut out = Vec::new();
    for (label, short) in session.function_findings(nid) {
        let mut at = Vec::new();
        let basis = match label {
            "arity" => bounds(record, "arity", "arity"),
            "variadic" => record
                .get("variadic")
                .map(|v| vec![basis("variadic".into(), v, None)])
                .unwrap_or_default(),
            "float" => bounds(record, "float_arity", "float arguments"),
            "stack" => bounds(record, "stack_arity", "stack arguments"),
            "classes" => per_position(record, "classes", "class", ""),
            "callers" => per_position(record, "caller_classes", "class", ""),
            "widths" => per_position(record, "widths", "bits", " bits"),
            "returns" => record["returns"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| {
                    at.extend(hex(&r["at"]));
                    basis(
                        format!(
                            "rax last written by {} at {}",
                            text(&r["by"]).unwrap_or_default(),
                            text(&r["at"]).unwrap_or_default()
                        ),
                        r,
                        None,
                    )
                })
                .collect(),
            "wrapper" if short.starts_with("thin wrapper") => {
                for s in record["syscalls"].as_array().into_iter().flatten() {
                    at.extend(hex(&s["at"]));
                }
                let mut b = vec![basis(
                    "thin-wrapper verdict".into(),
                    &record["wrapper"],
                    None,
                )];
                b.extend(
                    record["syscalls"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|s| {
                            basis(
                                format!(
                                    "syscall {} at {}",
                                    text(&s["nr"]).unwrap_or_default(),
                                    text(&s["at"]).unwrap_or_default()
                                ),
                                s,
                                None,
                            )
                        }),
                );
                b
            }
            "syscall" => vec![basis("syscall stub".into(), &record["syscall_stub"], None)],
            "wrapper" => vec![basis(
                "errno template".into(),
                &record["errno_wrapper"],
                None,
            )],
            "unknown" => record["not_established"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| Basis {
                    what: format!("not established — {k}"),
                    source: text(v),
                    assumes: None,
                    method: None,
                    task: None,
                })
                .collect(),
            // `F` says what a key would copy: nothing measured backs it.
            _ => Vec::new(),
        };
        at.sort_unstable();
        at.dedup();
        let scope = match label {
            "F" | "pending" => None,
            "absent" => Some(session.selection().tag()),
            "sdk arm" => session.arm_line(nid).map(|(t, _)| t),
            _ => Some(tag.clone()),
        };
        out.push(Finding {
            label: label.to_string(),
            facts: facts(record, label, &short),
            module: module(session),
            text: short,
            basis,
            at,
            in_code: false,
            sample: None,
            scope,
        });
    }
    out.extend(runs(session, nid));
    out.extend(in_code(session, nid));
    out.extend(globals(session, nid));
    out.extend(usage(session, nid));
    out
}

/// The global state the function touches (ps4-abi ABI-152, ABI-153): a line per measured candidate range
/// holding an address it accesses, or per such address no candidate holds, with who else accesses
/// it and the structure a person laid there; seen at the function's own accessing instructions.
fn globals(session: &Session, nid: &str) -> Vec<Finding> {
    let Ok(measured) = session.shown_measured() else {
        return Vec::new();
    };
    let g = &measured["globals"];
    let Some(own) = hex(&session.record(nid)["address"]) else {
        return Vec::new();
    };
    let candidates: Vec<(u64, u64, &Value)> = g["candidates"]["ranges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Some((hex(&r["start"])?, hex(&r["end"])?, r)))
        .collect();
    // Each range the function touches, by its first byte: a candidate, or a lone address.
    let mut ranges: std::collections::BTreeMap<u64, (u64, Option<&Value>)> = Default::default();
    for a in g["addresses"].as_array().into_iter().flatten() {
        let Some(address) = hex(&a["address"]) else {
            continue;
        };
        let touches = a["accesses"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|x| hex(&x["function"]) == Some(own));
        if !touches {
            continue;
        }
        match candidates
            .iter()
            .find(|(s, e, _)| *s <= address && address < *e)
        {
            Some((s, e, r)) => ranges.insert(*s, (*e, Some(*r))),
            None => {
                let width = a["accesses"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x["width"].as_u64())
                    .max()
                    .unwrap_or(1);
                ranges.insert(address, (address + width, None))
            }
        };
    }
    let laid = session.annotations_for(measured).and_then(Result::ok);
    let tag = session.fact_tag(nid);
    ranges
        .into_iter()
        .map(|(start, (end, candidate))| {
            let accesses = session.accesses_in(measured, start, end);
            let mut others: Vec<String> = Vec::new();
            for a in accesses.iter().filter(|a| a.function != own) {
                if !others.contains(&a.name) {
                    others.push(a.name.clone());
                }
            }
            let mut basis_lines = vec![match candidate {
                Some(_) => basis(
                    format!("candidate range [{start:#x}, {end:#x})"),
                    &g["candidates"],
                    Some(g),
                ),
                None => basis(
                    format!("{start:#x}: an address no candidate range holds"),
                    g,
                    None,
                ),
            }];
            let mut at = Vec::new();
            for a in &accesses {
                if a.function == own {
                    at.push(a.at);
                }
                basis_lines.push(basis(
                    format!(
                        "{} {} at {:#x} (+{}) by {} at {:#x}",
                        a.access,
                        a.width
                            .map_or("an address".into(), |w| format!("{w} byte(s)")),
                        a.address,
                        a.offset,
                        a.name,
                        a.at
                    ),
                    g,
                    None,
                ));
            }
            at.sort_unstable();
            at.dedup();
            let structure = laid
                .as_ref()
                .and_then(|l| l.global_at(start))
                .map(|s| format!(" · ✎ {}", s.name))
                .unwrap_or_default();
            let whose = if others.is_empty() {
                "this function alone".to_string()
            } else {
                format!("also {}", others.join(", "))
            };
            Finding {
                label: GLOBAL.to_string(),
                facts: vec![atlas_api::Fact::Global {
                    start,
                    end,
                    accesses: accesses.len(),
                    others: others.clone(),
                    candidate: candidate.is_some(),
                    laid: laid
                        .as_ref()
                        .and_then(|l| l.global_at(start))
                        .map(|s| s.name.clone()),
                }],
                module: module(session),
                text: format!(
                    "[{start:#x}, {end:#x}) {} · {} access(es) · {whose}{structure}",
                    if candidate.is_some() {
                        "candidate"
                    } else {
                        "lone address"
                    },
                    accesses.len()
                ),
                basis: basis_lines,
                at,
                in_code: false,
                sample: None,
                scope: Some(tag.clone()),
            }
        })
        .collect()
}

/// A function of any library as a line names it: the name names/ writes, which hashes to the NID,
/// else ps4libdoc's, else the NID.
pub(crate) fn function_name(session: &Session, nid: &str) -> String {
    session
        .function_entry_of(nid)
        .map(|e| e.function)
        .or_else(|| session.known_name(nid).map(|k| k.name.clone()))
        .unwrap_or_else(|| nid.to_string())
}

/// The usage protocol (ps4-abi ABI-54): per corpus, the system modules' first and then each other corpus
/// strongest first, a line per import its callers called before and after the function.
fn usage(session: &Session, nid: &str) -> Vec<Finding> {
    let record = session.record(nid);
    let mut corpora: Vec<(String, String, &Value)> = Vec::new();
    if record["usage"].is_object() {
        corpora.push((
            atlas_measure::xrefs::SYSTEM.to_string(),
            "system modules".into(),
            &record["usage"],
        ));
    }
    for c in record["usage_by_corpus"].as_array().into_iter().flatten() {
        let id = text(&c["corpus"]).unwrap_or_default();
        corpora.push((id.clone(), id, &c["usage"]));
    }
    let mut out = Vec::new();
    for (corpus, shown, usage) in corpora {
        for side in ["before", "after"] {
            for e in usage[side].as_array().into_iter().flatten() {
                let other = text(&e["nid"]).unwrap_or_default();
                let sample = text(&e["sample"]).unwrap_or_default();
                let count = e["count"].as_u64().unwrap_or(0);
                let sites = usage["sites"].as_u64().unwrap_or(0);
                let what = format!(
                    "{} {side}: {count} of {sites} site(s) in {shown}, e.g. {sample}",
                    function_name(session, &other)
                );
                out.push(Finding {
                    label: side.to_string(),
                    facts: vec![atlas_api::Fact::Around {
                        other: function_name(session, &other),
                        before: side == "before",
                        count,
                        sites,
                        corpus: corpus.clone(),
                    }],
                    module: module(session),
                    text: format!(
                        "{} ×{count}/{sites} · {shown} · e.g. {sample}",
                        function_name(session, &other)
                    ),
                    basis: vec![basis(what, e, Some(usage))],
                    at: Vec::new(),
                    in_code: false,
                    sample: Some((corpus.clone(), sample)),
                    scope: Some(session.fact_tag(nid)),
                });
            }
        }
    }
    out
}

/// The label of a console run's lines, which the panel draws under their own heading.
pub const RUN: &str = "run";

/// One line per line a console run logged under a tag that called `nid` (ps4-abi decision-26): what the
/// console printed, never a number the ingest took from it, which is measured/hardware/'s. A tag with
/// no line says so.
fn runs(session: &Session, nid: &str) -> Vec<Finding> {
    let mut out = Vec::new();
    for call in session.runs_calling(nid) {
        let head = format!("{} {} ({})", call.run, call.tag, call.method);
        let fact = |what: String| Basis {
            what,
            source: Some(format!(
                "console run {}: {} under tag {}, {}",
                call.run, call.function, call.tag, call.log
            )),
            assumes: None,
            method: Some(call.method.clone()),
            task: call.task.clone(),
        };
        if call.lines.is_empty() {
            out.push(Finding {
                label: RUN.into(),
                facts: vec![atlas_api::Fact::Run {
                    run: call.run.clone(),
                    printed: String::new(),
                }],
                module: None,
                text: format!("{head}: the log has no line with this tag"),
                basis: vec![fact(format!("{}: no line", call.log))],
                at: Vec::new(),
                in_code: false,
                sample: None,
                // A run's record names no firmware row yet (ps4-abi decision-29 §6): no tag is claimed.
                scope: None,
            });
        }
        for (n, data) in &call.lines {
            out.push(Finding {
                label: RUN.into(),
                facts: vec![atlas_api::Fact::Run {
                    run: call.run.clone(),
                    printed: data.clone(),
                }],
                module: None,
                text: format!("{head}: {data}"),
                basis: vec![fact(format!("{}:{n}  {data}", call.log))],
                at: Vec::new(),
                in_code: false,
                sample: None,
                scope: None,
            });
        }
    }
    out
}

/// The instructions the run tied to an argument (`uses`, and a layout's accesses) and the calls an
/// argument reached (`flows`), one line per instruction and kind, as the code panel marks them.
fn in_code(session: &Session, nid: &str) -> Vec<Finding> {
    let Ok(measured) = session.shown_measured() else {
        return Vec::new();
    };
    let record = &measured["functions"][nid];
    // address → (kind, texts, bases, facts)
    type Slot = (Vec<String>, Vec<Basis>, Vec<atlas_api::Fact>);
    let mut lines: std::collections::BTreeMap<(u64, u8), Slot> = Default::default();
    let mut add = |at: u64, kind: u8, shown: String, b: Basis, fact: Option<atlas_api::Fact>| {
        let slot = lines.entry((at, kind)).or_default();
        if !slot.0.contains(&shown) {
            slot.0.push(shown);
            slot.1.push(b);
            slot.2.extend(fact);
        }
    };
    let use_kind = |how: &str| {
        use atlas_api::UseKind;
        match how {
            "read through" => UseKind::ReadThrough,
            "written through" => UseKind::WrittenThrough,
            "moved to a call" => UseKind::MovedToCall,
            "reached a syscall" => UseKind::ReachedSyscall,
            "read before written" => UseKind::ReadBeforeWritten,
            "read as an operand" => UseKind::ReadAsOperand,
            other => UseKind::Other(other.to_string()),
        }
    };
    let uses = &record["uses"];
    for s in uses["sites"].as_array().into_iter().flatten() {
        if let Some(at) = hex(&s["at"]) {
            let how = text(&s["how"]).unwrap_or_default();
            let register = text(&s["register"]).unwrap_or_default();
            let shown = format!("{register} {how}");
            let fact = s["position"].as_u64().map(|p| atlas_api::Fact::Use {
                position: p as usize,
                float: register.starts_with("xmm"),
                how: use_kind(&how),
            });
            add(at, 0, shown.clone(), basis(shown, s, Some(uses)), fact);
        }
    }
    use atlas_decomp::listing::INT_REGS;
    for layout in measured["structures"].as_object().into_iter().flatten() {
        let layout = layout.1;
        if layout["from"]["function_nid"] != nid {
            continue;
        }
        let Some((position, register)) = layout["from"]["arg"]
            .as_u64()
            .and_then(|a| Some((a as usize, INT_REGS.get(a as usize)?)))
        else {
            continue;
        };
        // What only the code was read making beside the runs', and through which calls
        // (atl-107.87).
        let read = atlas_choices::reach::accesses(&layout.structure(), None)
            .into_iter()
            .filter_map(|a| Some((atlas_choices::reach::said(&a)?, serde_json::json!(a))));
        let own = layout["accesses"].as_array().into_iter().flatten();
        let all = own.map(|a| (None, a.clone()));
        for (said, a) in all.chain(read.map(|(said, a)| (Some(said), a))) {
            let a = &a;
            if let Some(at) = hex(&a["at"]) {
                let how = if a["access"] == "write" {
                    "written through"
                } else {
                    "read through"
                };
                let fact = atlas_api::Fact::Use {
                    position,
                    float: false,
                    how: use_kind(how),
                };
                let shown = match said {
                    Some(_) => format!("{register} {how}, read in the code"),
                    None => format!("{register} {how}"),
                };
                let what = format!(
                    "{shown} at +{:#x}, {} byte(s){}",
                    a["offset"].as_u64().unwrap_or(0),
                    a["width"].as_u64().unwrap_or(0),
                    said.map_or_else(String::new, |s| format!(": {s}"))
                );
                add(at, 0, shown, basis(what, a, Some(layout)), Some(fact));
            }
        }
    }
    // The listing's rule: an unmoved value is shown only below the arity, since above it a
    // register the function never touched reaches every callee.
    let listed = session
        .function_entry_of(nid)
        .map_or(0, |e| e.params().len());
    let declared = session
        .arguments_of(nid)
        .iter()
        .take(listed)
        .flatten()
        .count() as u64;
    let arity = crate::bounds(record, "arity");
    let positions = [
        arity.floor.map(|f| f.value),
        arity.ceiling.map(|c| c.value),
        Some(declared),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(0)
    .min(INT_REGS.len() as u64);
    let flows = &record["flows"];
    let labels = session.labels_of(session.shown_measured().unwrap_or(session.measured()));
    for e in flows["edges"].as_array().into_iter().flatten() {
        let Some(at) = hex(&e["at"]) else {
            continue;
        };
        if e["moved"] != true && e["position"].as_u64().is_none_or(|p| p >= positions) {
            continue;
        }
        let callee = match e["to"].as_str() {
            Some("syscall") => format!("syscall {}", text(&e["nr"]).unwrap_or_default()),
            Some("import") => format!("import {}", text(&e["nid"]).unwrap_or_default()),
            _ => e["nids"]
                .as_array()
                .and_then(|n| n.first())
                .and_then(Value::as_str)
                .map(|n| function_name(session, n))
                // An unexported callee by the label names/ gives it (ps4-abi ABI-76).
                .or_else(|| hex(&e["target"]).and_then(|t| labels.get(&t).cloned()))
                .or_else(|| text(&e["target"]))
                .unwrap_or_else(|| "an address".into()),
        };
        let unmoved = if e["moved"] == true { "" } else { " (unmoved)" };
        let fact = match (e["position"].as_u64(), e["callee_position"].as_u64()) {
            (Some(position), Some(callee_position)) => Some(atlas_api::Fact::Flow {
                position: position as usize,
                callee: callee.clone(),
                callee_position: callee_position as usize,
                moved: e["moved"] == true,
            }),
            _ => None,
        };
        let shown = format!(
            "#{} → {callee}#{}{unmoved}",
            text(&e["position"]).unwrap_or_default(),
            text(&e["callee_position"]).unwrap_or_default()
        );
        add(at, 1, shown.clone(), basis(shown, e, Some(flows)), fact);
    }
    let module = module(session);
    lines
        .into_iter()
        .map(|((at, kind), (texts, basis, facts))| Finding {
            facts,
            module: module.clone(),
            label: if kind == 0 { "use" } else { "flow" }.into(),
            text: format!("{at:#x} {}", texts.join(" · ")),
            basis,
            at: vec![at],
            in_code: true,
            sample: None,
            scope: Some(session.fact_tag(nid)),
        })
        .collect()
}

/// The address each code line stands for: an instruction's own, and for a comment under it — the
/// flows of a call — that instruction's. A label stands for none.
pub fn addresses(lines: &[Line]) -> Vec<Option<u64>> {
    let mut last = None;
    lines
        .iter()
        .map(|l| {
            if l.address.is_some() {
                last = l.address;
                return l.address;
            }
            let comment =
                !l.spans.is_empty() && l.spans.iter().all(|s| s.kind == SpanKind::Comment);
            if comment {
                last
            } else {
                last = None;
                None
            }
        })
        .collect()
}

/// The findings seen at listing line `cursor` of `lines`, as indexes of `findings`: what a mark in
/// the code selects (ps4-abi doc-5 §3.3).
pub fn linked(lines: &[Line], cursor: usize, findings: &[Finding]) -> Vec<usize> {
    let Some(Some(at)) = addresses(lines).get(cursor).copied() else {
        return Vec::new();
    };
    findings
        .iter()
        .enumerate()
        .filter(|(_, f)| f.at.contains(&at))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ATL-68: the line of a PS5 export's syscall stub says the number its record holds, as the
    /// one fact the card words; the control: a record with no stub says no stub, whatever the line.
    #[test]
    fn a_syscall_stub_line_is_its_number() {
        let record =
            serde_json::json!({"syscall_stub": {"nr": 20, "method": "m", "task": "ATL-68"}});
        assert_eq!(
            vec![atlas_api::Fact::SyscallStub { syscall: 20 }],
            facts(&record, "syscall", "syscall stub 20")
        );
        assert_eq!(
            Vec::<atlas_api::Fact>::new(),
            facts(&serde_json::json!({}), "syscall", "syscall stub 20")
        );
    }
}
