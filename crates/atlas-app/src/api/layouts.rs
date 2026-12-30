//! Layouts and module state (ATL-2.5) in atlas-api's types, from the session's own: the API
//! structures, one structure's bytes and fields, what is proposed for its names and types, the
//! image's candidate ranges, and the steps of a structure, a range or a set.

use atlas_api::{
    Evidence, FreebsdField, FreebsdLayout, GridCell, GridRow, Layout, LayoutField, LayoutRow,
    Layouts, NameProposal, Proposals, Range, Source, SourceLine, StepItem, StepKind, StepList,
    StructureCandidate, TypeProposal,
};

use super::function::{cited, group_id, open, state};

/// A source as names/ records it, as atlas-api's pick.
pub fn source(v: &serde_json::Value) -> Result<Source, String> {
    serde_json::from_value(v.clone()).map_err(|e| format!("a source {v}: {e}"))
}

fn step_kind(k: crate::steps::Kind) -> Result<StepKind, String> {
    use crate::steps::Kind;
    Ok(match k {
        Kind::Structure => StepKind::Structure,
        Kind::Size => StepKind::Size,
        Kind::Field => StepKind::Field,
        Kind::Filler => StepKind::Filler,
        Kind::Same => StepKind::Same,
        Kind::Range => StepKind::Range,
        Kind::Bind => StepKind::Bind,
        Kind::SetName => StepKind::SetName,
        Kind::SetKind => StepKind::SetKind,
        Kind::Values => StepKind::Values,
        Kind::Gaps => StepKind::Gaps,
        Kind::Ready => StepKind::Ready,
        Kind::Done => StepKind::Done,
        other => {
            return Err(format!(
                "a step kind atlas-api lacks: {}",
                super::function::kind_word(other)
            ))
        }
    })
}

/// The steps of a structure, a range or a set. An item of the evidence is a line of `findings`
/// (a layout's), resolved to its text here.
pub fn step_list(
    s: &crate::steps::Steps,
    findings: &[String],
    sources: Vec<SourceLine>,
) -> Result<StepList, String> {
    use crate::steps::Evidence as E;
    let steps = s
        .steps
        .iter()
        .map(|x| {
            Ok(StepItem {
                kind: step_kind(x.kind)?,
                label: x.label.clone(),
                text: x.text.clone(),
                state: state(x.state),
                why: x.why.clone(),
                cited: x.cited.iter().map(cited).collect(),
                evidence: x
                    .evidence
                    .iter()
                    .filter_map(|e| match e {
                        E::Item { index } => Some(Evidence::Finding {
                            text: findings.get(*index)?.clone(),
                        }),
                        E::Access { index } => Some(Evidence::Access { index: *index }),
                        E::Candidates => Some(Evidence::Candidates),
                        _ => None,
                    })
                    .collect(),
                open: x.open.iter().map(open).collect(),
                form: x.form,
                offset: x.offset,
                size: x.size,
                proposal: None,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(StepList {
        name: s.name.clone(),
        group: group_id(s.group).into(),
        done: s.done,
        total: s.total,
        current: s.current,
        steps,
        sources,
    })
}

/// What is left of an API structure (ATL-55.9, the queue's "left: …"), from its progress `entry`
/// alone: its name where none is `bound`, its size where a measurement is still to come (a
/// console's where only a console run gives it), each field progress counts unnamed by its
/// offset, then ready while it is not marked so. Nothing of its steps is read: they read its
/// findings, too slow for every row of a list.
pub fn left(entry: Option<&atlas_generate::progress::Entry>, bound: bool) -> Vec<atlas_api::Left> {
    use atlas_api::{Left, StepState};
    use atlas_generate::progress::Method;
    let mut out = Vec::new();
    if !bound {
        out.push(Left {
            kind: "name".into(),
            position: None,
            state: StepState::Todo,
            console: false,
        });
    }
    let Some(entry) = entry else {
        return out;
    };
    let mut sized = false;
    for e in entry.row.progress.missing() {
        if e.what == "size" || e.what == "console size" {
            if sized {
                continue;
            }
            sized = true;
            out.push(Left {
                kind: "size".into(),
                position: None,
                state: StepState::Waiting,
                console: e
                    .methods
                    .iter()
                    .any(|m| matches!(m, Method::ConsoleTwoFills | Method::ConsoleReadExtent)),
            });
        } else if let Some(offset) = crate::steps::field_element(&e.what) {
            out.push(Left {
                kind: "field".into(),
                position: Some(offset as usize),
                state: StepState::Todo,
                console: false,
            });
        }
    }
    if !entry.row.ready {
        out.push(Left {
            kind: "ready".into(),
            position: None,
            state: StepState::Todo,
            console: false,
        });
    }
    out
}

/// The layout rows in `order`, and the progress line above them.
pub fn layouts(l: &crate::layouts::Layouts, order: &[usize], progress: String) -> Layouts {
    Layouts {
        library: l.library.clone(),
        progress,
        rows: order
            .iter()
            .filter_map(|i| l.rows.get(*i))
            .map(|r| LayoutRow {
                key: r.key.clone(),
                name: r.name.clone(),
                group: group_id(r.group).into(),
                percent: Some((f64::from(r.permille) / 10.0) as f32),
                contradiction: r.contradiction,
                left: Vec::new(),
            })
            .collect(),
    }
}

/// One layout: its definition, its bytes and its fields; and its findings' text, which the steps'
/// evidence names by index.
pub fn layout(
    key: &str,
    name: Option<String>,
    (block, opaque): (Vec<String>, bool),
    grid: &[crate::layouts::GridRow],
    fields: &[crate::layouts::FieldRow],
    findings: &[crate::layouts::Item],
    candidates: &[crate::Candidate],
) -> (Layout, Vec<String>) {
    let grid = grid
        .iter()
        .map(|row| GridRow {
            base: row.base,
            cells: row
                .lanes
                .first()
                .into_iter()
                .flatten()
                .map(|c| GridCell {
                    symbol: c.symbol.to_string(),
                    boundary: c.boundary,
                })
                .collect(),
        })
        .collect();
    let fields = fields
        .iter()
        .map(|f| LayoutField {
            index: f.index,
            offset: f.offset,
            name: f.name.clone(),
            ty: f.ty.clone(),
            filler: f.filler,
            cited: f.cited.iter().map(cited).collect(),
            faults: f.faults.clone(),
        })
        .collect();
    (
        Layout {
            key: key.into(),
            name,
            block,
            grid,
            fields,
            opaque,
            candidates: candidates
                .iter()
                .map(|c| StructureCandidate {
                    rank: c.rank as u32,
                    structure: c.structure.clone(),
                    evidence: c.evidence.iter().map(|e| e.what.clone()).collect(),
                    contradictions: c.contradictions.clone(),
                })
                .collect(),
            ready: false,
            unsure: false,
            freebsd: None,
            accesses: Vec::new(),
            uses: Vec::new(),
            of: None,
            image: String::new(),
        },
        findings.iter().map(|f| f.text.clone()).collect(),
    )
}

/// What FreeBSD proposes for a layout, where every access agrees with it (ps4-abi decision-20).
pub fn freebsd(proposal: &crate::layouts::Proposal) -> Option<FreebsdLayout> {
    let (layout, fields) = proposal.as_ref().ok()?;
    Some(FreebsdLayout {
        structure: format!("struct {}", layout.tag),
        at: format!("{} at {}", layout.at(layout.line), layout.tree),
        fields: fields
            .iter()
            .map(|f| FreebsdField {
                offset: f["offset"].as_u64().unwrap_or(0),
                name: f["name"].as_str().unwrap_or("").into(),
                ty: f["type"].as_str().unwrap_or("").into(),
            })
            .collect(),
    })
}

/// What is proposed for a structure's name or a field's, and a field's types.
pub fn proposals(
    names: &[crate::layouts::NameProposal],
    types: &[crate::layouts::TypeSuggestion],
) -> Result<Proposals, String> {
    Ok(Proposals {
        names: names
            .iter()
            .map(|n| {
                Ok(NameProposal {
                    rank: n.rank as u32,
                    name: n.name.clone(),
                    what: n.what.clone(),
                    source: source(&n.source).map_err(|e| format!("a proposal's source: {e}"))?,
                })
            })
            .collect::<Result<_, String>>()?,
        types: types
            .iter()
            .map(|t| TypeProposal {
                rank: t.rank as u32,
                ty: t.ty.clone(),
                why: t.why.clone(),
            })
            .collect(),
    })
}

/// The image's measured candidate ranges.
pub fn ranges(rows: &[crate::globals::RangeRow]) -> Vec<Range> {
    rows.iter()
        .map(|r| Range {
            start: r.start,
            end: r.end,
            addresses: r.addresses as u32,
            functions: r.functions as u32,
            structure: r.structure.clone(),
            api: r.api,
        })
        .collect()
}

/// An address as a measurement writes it (`0x64a`).
fn address(at: &str) -> Option<u64> {
    u64::from_str_radix(at.strip_prefix("0x")?, 16).ok()
}

/// A layout's measured accesses, by offset (ATL-55.9).
pub fn accesses(m: &crate::layouts::Model) -> Vec<atlas_api::LayoutAccess> {
    use crate::layouts::Kind;
    m.accesses
        .iter()
        .map(|a| atlas_api::LayoutAccess {
            offset: a.offset,
            width: a.width,
            access: if a.clear {
                "clear"
            } else {
                match a.kind {
                    Kind::Read => "read",
                    Kind::Write => "write",
                    Kind::Zero => "zero",
                }
            }
            .into(),
            at: address(&a.at),
            read: a.said.clone(),
        })
        .collect()
}

/// Where a layout's fields' values go (ATL-55.9): each flow to a callee's argument and each log
/// string printing one, as its findings' contents list them (ps4-abi ABI-77).
pub fn uses(session: &crate::Session, m: &crate::layouts::Model) -> Vec<atlas_api::FieldUse> {
    use atlas_api::{FieldGoes, FieldUse};
    let measured = session.measured();
    let mut out = Vec::new();
    for key in &m.keys {
        let record = &measured["structures"][key];
        for e in record["field_flows"]["edges"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let to = e["to"].as_str().unwrap_or("");
            let callee = match to {
                "internal" => e["nids"][0].as_str(),
                "import" => e["nid"].as_str(),
                _ => None,
            }
            .unwrap_or("");
            let function = match to {
                "syscall" => format!("syscall {}", e["nr"]),
                _ if !callee.is_empty() => crate::layouts::function_name(session, callee),
                _ => e["target"].as_str().unwrap_or("?").to_string(),
            };
            let (Some(offset), Some(width), Some(argument)) = (
                e["offset"].as_u64(),
                e["width"].as_u64(),
                e["callee_position"].as_u64(),
            ) else {
                continue;
            };
            out.push(FieldUse {
                offset,
                width,
                at: e["at"].as_str().and_then(address),
                goes: FieldGoes::Passed {
                    function,
                    argument: argument as usize,
                },
            });
        }
        for l in record["field_logs"]["logs"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let (Some(offset), Some(width)) = (l["offset"].as_u64(), l["width"].as_u64()) else {
                continue;
            };
            out.push(FieldUse {
                offset,
                width,
                at: l["at"].as_str().and_then(address),
                goes: FieldGoes::Printed {
                    word: l["word"].as_str().unwrap_or("").to_string(),
                    text: l["string"].as_str().unwrap_or("").to_string(),
                },
            });
        }
    }
    out.sort_by_key(|u| (u.offset, u.at));
    out
}

/// What the steps of layout `key` propose (ATL-55.9), each taken in one click: the structure's
/// name its argument's flow proposes; a field's name its contents propose and the type its
/// accesses do; a filler split where the first access inside it begins or ends; ready while it is
/// not marked so. A step done, or one nothing proposes for, has none.
pub fn propose(
    session: &crate::Session,
    m: &crate::layouts::Model,
    key: &str,
    list: &mut StepList,
) {
    use crate::layouts::Named;
    use atlas_api::{Edit, Origin, Part, StepProposal, StepState};
    let name_of = |p: &crate::layouts::NameProposal| source(&p.source).ok();
    let open = |s: &StepItem| s.state != StepState::Done;
    let points = crate::layouts::split_points(m);
    for step in &mut list.steps {
        // decision-18: filler nothing more splits, where the image structure a return layout
        // moved from names a field of its size: that field, as read, with its source.
        if step.kind == StepKind::Filler && !points.iter().any(|p| inside(step, *p)) {
            if let Some(p) = reading_field(session, m, key, step) {
                step.state = StepState::Todo;
                step.why = format!("your reading in Module state names it {}", p.value);
                step.proposal = Some(p);
                continue;
            }
        }
        if !open(step) {
            continue;
        }
        step.proposal = match step.kind {
            StepKind::Structure => crate::layouts::name_proposals(session, m, Named::Structure)
                .first()
                .and_then(|p| {
                    let s = name_of(p)?;
                    Some(StepProposal {
                        value: p.name.clone(),
                        edits: vec![Edit::Structure {
                            layout: key.into(),
                            name: p.name.clone(),
                            source: s.clone(),
                        }],
                        origin: Origin::of(&s),
                        source: Some(s),
                        what: p.what.clone(),
                        also: Vec::new(),
                    })
                }),
            StepKind::Field => {
                let Some(i) = m
                    .fields
                    .iter()
                    .position(|f| f["offset"].as_u64() == step.offset)
                else {
                    continue;
                };
                let names = crate::layouts::name_proposals(session, m, Named::Field(i));
                let types = crate::layouts::all_type_suggestions(session, m, i);
                let (Some(n), Some(source)) = (names.first(), names.first().and_then(name_of))
                else {
                    continue;
                };
                let now = m.fields[i]["type"].as_str().unwrap_or("");
                let mut edits = vec![Edit::Field {
                    layout: key.into(),
                    index: i,
                    part: Part::Name,
                    text: n.name.clone(),
                    source: source.clone(),
                }];
                // decision-18: a name read in Module state comes with the type read with it, and
                // that reading's source.
                let read = step.offset.and_then(|offset| {
                    session
                        .reading_proposals(key, offset)
                        .into_iter()
                        .find(|(name, _, s)| *name == n.name && *s == n.source)
                        .and_then(|(_, ty, _)| ty)
                });
                let ty = types.first();
                if let Some(t) = read.as_ref().filter(|t| t.as_str() != now) {
                    edits.push(Edit::Field {
                        layout: key.into(),
                        index: i,
                        part: Part::Type,
                        text: t.clone(),
                        source: source.clone(),
                    });
                } else if let Some(t) = ty.filter(|t| t.ty != now && read.is_none()) {
                    edits.push(Edit::Field {
                        layout: key.into(),
                        index: i,
                        part: Part::Type,
                        text: t.ty.clone(),
                        source: atlas_api::Source::Measurement {
                            fact: t.why.clone(),
                        },
                    });
                }
                let value = match (&read, ty) {
                    (Some(t), _) => format!("{t} {}", n.name),
                    (None, Some(t)) => format!("{} {}", t.ty, n.name),
                    (None, None) => n.name.clone(),
                };
                Some(StepProposal {
                    value,
                    edits,
                    origin: Origin::of(&source),
                    source: Some(source),
                    what: n.what.clone(),
                    also: types.iter().skip(1).map(|t| t.ty.clone()).collect(),
                })
            }
            StepKind::Filler => {
                let (Some(offset), Some(size)) = (step.offset, step.size) else {
                    continue;
                };
                points
                    .iter()
                    .find(|p| offset < **p && **p < offset + size)
                    .map(|p| StepProposal {
                        value: format!("+{p}"),
                        edits: vec![Edit::Split {
                            layout: key.into(),
                            at: *p,
                        }],
                        origin: Origin::Measured,
                        source: None,
                        what: format!("an access begins or ends at +{p}"),
                        also: Vec::new(),
                    })
            }
            // Ready is the person's judgement (ATL-8): offered whenever it is not marked.
            StepKind::Ready => Some(StepProposal {
                value: "ready".into(),
                edits: vec![Edit::StructureReady {
                    layout: key.into(),
                    ready: true,
                }],
                origin: Origin::Person,
                source: None,
                what: String::new(),
                also: Vec::new(),
            }),
            _ => None,
        };
    }
}

/// Whether `p` lies strictly inside the bytes of `step`.
fn inside(step: &StepItem, p: u64) -> bool {
    matches!((step.offset, step.size), (Some(o), Some(s)) if o < p && p < o + s)
}

/// The field the image structure a return layout `key` moved from gives the filler of `step`
/// (decision-18): its name and type, where the type is the filler's size, each with the source it
/// was read with, as one proposal of the edits that write them.
fn reading_field(
    session: &crate::Session,
    m: &crate::layouts::Model,
    key: &str,
    step: &StepItem,
) -> Option<atlas_api::StepProposal> {
    use atlas_api::{Edit, Origin, Part, StepProposal};
    let (offset, size) = (step.offset?, step.size?);
    let i = m
        .fields
        .iter()
        .position(|f| f["offset"].as_u64() == Some(offset))?;
    let (name, ty, s) = session
        .reading_proposals(key, offset)
        .into_iter()
        .find(|(_, ty, _)| {
            ty.as_deref()
                .and_then(|t| {
                    atlas_shared::types::type_size(
                        t,
                        &std::collections::BTreeMap::<String, u64>::new(),
                    )
                })
                .is_some_and(|n| n == size)
        })?;
    let (ty, source) = (ty?, source(&s).ok()?);
    let edits = vec![
        Edit::Field {
            layout: key.into(),
            index: i,
            part: Part::Type,
            text: ty.clone(),
            source: source.clone(),
        },
        Edit::Field {
            layout: key.into(),
            index: i,
            part: Part::Name,
            text: name.clone(),
            source: source.clone(),
        },
    ];
    Some(StepProposal {
        value: format!("{ty} {name}"),
        edits,
        origin: Origin::of(&source),
        source: Some(source),
        what: "your reading in Module state".into(),
        also: Vec::new(),
    })
}
