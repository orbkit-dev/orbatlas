//! Constants (ATL-2.6) in atlas-api's types, from the session's own. A function the session names
//! by its name is given by identity here, through `nid_of`.

use atlas_api::{
    ArgValues, ArgumentDetails, ArgumentRow, BindTarget, Binding, ConstantGroup, ConstantList,
    ConstantRow, ConstantSet, ConstantValue, Family, FamilyProposal, FamilyYield, FunctionId, Gap,
    HeaderProposal, MakeProposal, PassedValue, SetKind, SetProposal, Source, SourceLine, UsedBy,
};
use atlas_choices::constant_sets::Target;
use serde_json::Value;

pub type NidOf<'a> = &'a dyn Fn(&str) -> Option<FunctionId>;

fn argument(
    library: &str,
    nid: &Option<String>,
    position: Option<usize>,
) -> Option<(FunctionId, usize)> {
    Some((FunctionId::base(library, nid.clone()?), position?))
}

pub fn kind(k: &str) -> Result<SetKind, String> {
    match k {
        "enum" => Ok(SetKind::Enum),
        "flags" => Ok(SetKind::Flags),
        other => Err(format!("a set kind atlas-api lacks: {other}")),
    }
}

/// A family as names/ records it: `{tree, header, prefix}`.
fn family(v: &Value) -> Option<Family> {
    Some(Family {
        tree: v["tree"].as_str()?.into(),
        header: v["header"].as_str()?.into(),
        prefix: v["prefix"].as_str()?.into(),
    })
}

/// A source as names/ records it for a set: a pick, a FreeBSD one with its `at` as `file:line`.
pub(crate) fn source(v: &Value) -> Result<Source, String> {
    if v["kind"] == "freebsd" && v["file"].is_null() {
        let at = v["at"].as_str().ok_or("a freebsd source with no at")?;
        let (file, line) = at.rsplit_once(':').ok_or("a freebsd at with no line")?;
        return Ok(Source::Freebsd {
            commit: v["commit"]
                .as_str()
                .ok_or("a freebsd source with no commit")?
                .into(),
            file: file.into(),
            line: line.parse().map_err(|_| format!("{at}: no line"))?,
        });
    }
    super::layouts::source(v)
}

/// What a binding of names/ names: a type, a function's parameter (a libc function's by its
/// page's name) or its return, a structure's field.
fn target(v: &Value, nid_of: NidOf) -> Result<BindTarget, String> {
    if let Some(ty) = v["type"].as_str() {
        return Ok(BindTarget::Type { ty: ty.into() });
    }
    if let Some(structure) = v["structure"].as_str() {
        return Ok(BindTarget::Field {
            structure: structure.into(),
            offset: v["field"]
                .as_u64()
                .ok_or("a field binding with no offset")?,
        });
    }
    let name = v["function"]
        .as_str()
        .ok_or_else(|| format!("a binding of nothing: {v}"))?;
    if v["returns"].as_bool() == Some(true) {
        let function = nid_of(name).ok_or_else(|| format!("no function {name}"))?;
        return Ok(BindTarget::Returns { function });
    }
    match &v["param"] {
        Value::String(p) => Ok(BindTarget::LibcParam {
            function: name.into(),
            param: p.clone(),
        }),
        p => Ok(BindTarget::Param {
            function: nid_of(name).ok_or_else(|| format!("no function {name}"))?,
            param: p.as_u64().ok_or("a binding with no param")? as usize,
        }),
    }
}

pub fn list(l: &crate::constants::List) -> ConstantList {
    ConstantList {
        library: l.library.clone(),
        groups: l
            .groups
            .iter()
            .map(|g| ConstantGroup {
                id: g.id.clone(),
                label: g.label.clone(),
                rows: g
                    .rows
                    .iter()
                    .map(|r| ConstantRow {
                        name: r.name.clone(),
                        sub: r.sub.clone(),
                        badge: r.badge.clone(),
                        values: r.values as u32,
                        argument: argument(&l.library, &r.nid, r.position),
                    })
                    .collect(),
            })
            .collect(),
        arguments: l
            .arguments
            .iter()
            .map(|r| argument_row(&l.library, r))
            .collect(),
    }
}

fn argument_row(library: &str, r: &crate::constants::ArgumentRow) -> ArgumentRow {
    ArgumentRow {
        argument: (FunctionId::base(library, r.nid.clone()), r.position),
        function: r.function.clone(),
        param: r.param.clone(),
        ty: r.ty.clone(),
        passed: r.passed as u32,
        set: r.set.clone(),
        via: r.via.clone(),
        proposal: r.proposal.clone(),
        values: r.values.clone(),
        gaps: r.gaps.clone(),
    }
}

/// A family's first `#define`, as the source a binding made from it cites.
fn first_source(first: &Option<(String, String, usize)>) -> Option<Source> {
    first.as_ref().map(|(commit, file, line)| Source::Freebsd {
        commit: commit.clone(),
        file: file.clone(),
        line: *line as u64,
    })
}

fn family_of((tree, header, prefix): &crate::constants::Family3) -> Family {
    Family {
        tree: tree.clone(),
        header: header.clone(),
        prefix: prefix.clone(),
    }
}

/// What a binding of the argument `function` names in atlas-api's words: its own function by
/// identity.
fn bind_target(function: &FunctionId, t: &Target) -> Option<BindTarget> {
    Some(match t {
        Target::Type(ty) => BindTarget::Type { ty: ty.clone() },
        Target::Param { param, .. } => BindTarget::Param {
            function: function.clone(),
            param: *param,
        },
        Target::LibcParam { function, param } => BindTarget::LibcParam {
            function: function.clone(),
            param: param.clone(),
        },
        Target::Returns { .. } => BindTarget::Returns {
            function: function.clone(),
        },
        Target::Field { .. } => return None,
    })
}

/// An argument whole; `source_of` gives the source each proposed set's binding is offered first.
pub fn details(
    library: &str,
    a: &crate::constants::Argument,
    source_of: &dyn Fn(&str) -> Option<Source>,
) -> ArgumentDetails {
    let row = argument_row(library, &a.row);
    let function = row.argument.0.clone();
    let targets: Vec<(BindTarget, String)> = a
        .make
        .targets
        .iter()
        .filter_map(|t| Some((bind_target(&function, t)?, t.words())))
        .collect();
    ArgumentDetails {
        passed: a
            .passed
            .iter()
            .map(|p| PassedValue {
                value: p.value,
                words: p.words.clone(),
                sites: p.sites as u32,
                name: p.name.clone(),
                by_base: p.by_base.clone(),
            })
            .collect(),
        gaps: a.gaps.clone(),
        sets: a
            .sets
            .iter()
            .map(|(set, covers)| SetProposal {
                set: set.clone(),
                covers: *covers as u32,
                source: source_of(set),
            })
            .collect(),
        families: a
            .families
            .iter()
            .map(|f| FamilyProposal {
                family: family_of(&f.family),
                why: f.why.clone(),
                defines: f.defines as u32,
                covers: f.covers.clone(),
                misses: f.misses.clone(),
                source: first_source(&f.first),
                none: f.none.clone(),
            })
            .collect(),
        make: MakeProposal {
            existing: a.make.existing.clone(),
            name: a.make.name.clone(),
            kind: SetKind::Enum,
            base: a.make.base.clone(),
            from: a.make.from.as_ref().map(family_of),
            source: first_source(&a.make.first),
            target: targets.first().map(|(t, _)| t.clone()),
            targets,
        },
        row,
    }
}

pub fn set(
    library: &str,
    v: &crate::constants::SetView,
    nid_of: NidOf,
    sources: Vec<SourceLine>,
) -> Result<ConstantSet, String> {
    let bindings = v
        .bindings
        .iter()
        .map(|b| {
            let target = target(b, nid_of)?;
            let label = match &target {
                BindTarget::Type { ty } => format!("the type {ty}"),
                BindTarget::Param { param, .. } => {
                    format!("{} arg {param}", b["function"].as_str().unwrap_or_default())
                }
                BindTarget::Returns { .. } => format!(
                    "what {} returns",
                    b["function"].as_str().unwrap_or_default()
                ),
                BindTarget::Field { structure, offset } => {
                    format!("{structure} field {offset:#x}")
                }
                BindTarget::LibcParam { function, param } => format!("{function} · {param}"),
            };
            Ok(Binding {
                target,
                label,
                sources: b["sources"]
                    .as_array()
                    .map(|a| a.iter().map(source).collect::<Result<_, String>>())
                    .transpose()?
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(ConstantSet {
        library: library.into(),
        name: v.name.clone(),
        kind: kind(&v.kind)?,
        from: v.from.as_ref().and_then(family),
        unread: v.unread.clone(),
        source: v.source.clone(),
        bindings,
        values: v
            .values
            .iter()
            .map(|x| ConstantValue {
                value: x.value,
                words: x.words.clone(),
                name: x.name.clone(),
                origin: x.origin.clone(),
                from: x.from.clone(),
                sites: x.sites as u32,
                passed_to: x.passed_to.clone(),
                note: x.note.clone(),
                sources: {
                    let number = |s: &&Value| !atlas_choices::names::is_name_source(s);
                    let sources = x.sources.iter().filter(number);
                    sources.filter_map(|s| source(s).ok()).collect()
                },
                name_source: x
                    .sources
                    .iter()
                    .find(|s| atlas_choices::names::is_name_source(s))
                    .and_then(|s| source(s).ok()),
            })
            .collect(),
        gaps: v
            .gaps
            .iter()
            .map(|g| Gap {
                value: g.value,
                words: g.words.clone(),
                sites: g.sites as u32,
                passed_to: g.passed_to.clone(),
            })
            .collect(),
        used_by: v
            .used_by
            .iter()
            .map(|u| UsedBy {
                label: u.label.clone(),
                via: u.via.clone(),
                argument: argument(library, &u.nid, u.position),
            })
            .collect(),
        preview: v.preview.clone(),
        steps: super::layouts::step_list(&v.steps, &[], sources)?,
        header: v.header.clone(),
        include: v.include.clone(),
        base: v.base.clone(),
        freebsd_type: v.freebsd_type,
        note: v.note.clone(),
    })
}

pub fn yields(y: &crate::constants::Yield) -> FamilyYield {
    FamilyYield {
        family: Family {
            tree: y.tree.clone(),
            header: y.header.clone(),
            prefix: y.prefix.clone(),
        },
        members: y
            .members
            .iter()
            .map(|(v, n, l)| (*v, n.clone(), *l as u64))
            .collect(),
        covers: y.covers.clone(),
        misses: y.misses.clone(),
        none: y.none.clone(),
        source: first_source(&y.first),
        include: atlas_generate::generate::include_of(&y.header),
    }
}

pub fn headers(h: &[crate::constants::HeaderProposal]) -> Vec<HeaderProposal> {
    h.iter()
        .map(|h| HeaderProposal {
            header: h.header.clone(),
            prefix: h.prefix.clone(),
            defines: h.defines as u32,
        })
        .collect()
}

/// Every argument step's values of a function's steps.
pub fn arg_values(
    function: &FunctionId,
    steps: &crate::steps::Steps,
) -> Result<Vec<ArgValues>, String> {
    steps
        .steps
        .iter()
        .filter_map(|s| s.values.as_ref().map(|v| (s, v)))
        .map(|(s, v)| {
            Ok(ArgValues {
                function: function.clone(),
                position: s.position.ok_or("a values step with no position")?,
                set: v.set.clone(),
                via: v.via.clone(),
                names: v.names as u32,
                passed: v.passed.clone(),
                gaps: v.gaps.clone(),
                proposals: v
                    .proposals
                    .iter()
                    .map(|p| (p.set.clone(), p.covers as u32))
                    .collect(),
            })
        })
        .collect()
}
