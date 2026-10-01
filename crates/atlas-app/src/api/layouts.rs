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
