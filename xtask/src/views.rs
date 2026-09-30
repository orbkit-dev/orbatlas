//! serve's answers for the views of ATL-2.5 on (layouts, module state), translated into
//! atlas-api's types. Pure functions of serve's JSON: `record-tiny` gives them the committed
//! fixtures (tiny.rs), `record-spike` the answers of a live serve.

use atlas_api::{
    Cited, Evidence, FunctionId, GridCell, GridRow, Layout, LayoutField, LayoutRow, Layouts,
    NameProposal, Open, Proposals, Range, Source, SourceLine, StepItem, StepKind, StepList,
    StepState, TypeProposal,
};
use serde_json::Value;

fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("no {key} in {v}"))
}

fn opt_text(v: &Value, key: &str) -> Option<String> {
    v[key].as_str().map(str::to_string)
}

fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    v[key]
        .as_array()
        .ok_or_else(|| format!("no array {key} in {v}"))
}

/// A source as serve writes it in words (`reading libSceTiny.sprx 0x0`, what names/ records),
/// as the pick it is. A line of no kind atlas-api has is refused.
pub fn source_of_words(words: &str) -> Result<Source, String> {
    let words = words.trim();
    let (kind, rest) = words.split_once(' ').unwrap_or((words, ""));
    let mut w = rest.split_whitespace();
    let mut next = |what: &str| {
        w.next()
            .map(str::to_string)
            .ok_or_else(|| format!("{words:?}: no {what}"))
    };
    Ok(match kind {
        "reading" => Source::Reading {
            image: next("image")?,
            at: next("address")?,
        },
        "call-site" => Source::CallSite {
            image: next("image")?,
            at: next("address")?,
        },
        "console-run" => Source::ConsoleRun { run: next("run")? },
        "freebsd" => {
            let commit = next("commit")?;
            let at = next("file:line")?;
            let (file, line) = at
                .rsplit_once(':')
                .ok_or_else(|| format!("{words:?}: no file:line"))?;
            Source::Freebsd {
                commit,
                file: file.into(),
                line: line.parse().map_err(|_| format!("{words:?}: no line"))?,
            }
        }
        "sony-string" => {
            let image = next("image")?;
            let at = next("address")?;
            let text = w.collect::<Vec<_>>().join(" ");
            Source::SonyString { image, at, text }
        }
        "argument-flow" => Source::ArgumentFlow {
            chain: rest.trim().into(),
        },
        "measurement" => Source::Measurement {
            fact: rest.trim().into(),
        },
        other => return Err(format!("a source of a kind atlas-api lacks: {other}")),
    })
}

fn cited(v: &Value) -> Result<Vec<Cited>, String> {
    let Some(list) = v.as_array() else {
        return Ok(Vec::new());
    };
    list.iter()
        .map(|c| {
            Ok(Cited {
                kind: text(c, "kind")?,
                label: text(c, "label")?,
                text: text(c, "text")?,
            })
        })
        .collect()
}

fn state(s: &str) -> Result<StepState, String> {
    Ok(match s {
        "done" => StepState::Done,
        "current" => StepState::Current,
        "todo" => StepState::Todo,
        "waiting" => StepState::Waiting,
        "unsourced" => StepState::Unsourced,
        other => return Err(format!("a step state atlas-api lacks: {other}")),
    })
}

fn step_kind(k: &str) -> Result<StepKind, String> {
    Ok(match k {
        "structure" => StepKind::Structure,
        "size" => StepKind::Size,
        "field" => StepKind::Field,
        "filler" => StepKind::Filler,
        "same" => StepKind::Same,
        "range" => StepKind::Range,
        "bind" => StepKind::Bind,
        "set_name" => StepKind::SetName,
        "set_kind" => StepKind::SetKind,
        "values" => StepKind::Values,
        "gaps" => StepKind::Gaps,
        "ready" => StepKind::Ready,
        "done" => StepKind::Done,
        other => return Err(format!("a step kind atlas-api lacks: {other}")),
    })
}

/// serve's `steps::Steps` of a structure, a range or a set. An `item` of the evidence is a line
/// of `findings` (a layout's), resolved to its text here.
pub fn step_list(
    v: &Value,
    findings: &[String],
    sources: Vec<SourceLine>,
) -> Result<StepList, String> {
    let steps = array(v, "steps")?
        .iter()
        .map(|s| {
            let evidence = s["evidence"]
                .as_array()
                .map(|e| {
                    e.iter()
                        .filter_map(|e| match e["kind"].as_str()? {
                            "item" => Some(Evidence::Finding {
                                text: findings.get(e["index"].as_u64()? as usize)?.clone(),
                            }),
                            "access" => Some(Evidence::Access {
                                index: e["index"].as_u64()? as usize,
                            }),
                            "candidates" => Some(Evidence::Candidates),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let open = s["open"]
                .as_array()
                .map(|o| {
                    o.iter()
                        .map(|o| Open {
                            what: o["what"].as_str().unwrap_or_default().into(),
                            methods: o["methods"].as_str().unwrap_or_default().into(),
                            person: o["person"].as_bool().unwrap_or(false),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(StepItem {
                kind: step_kind(s["kind"].as_str().ok_or("a step with no kind")?)?,
                label: text(s, "label")?,
                text: text(s, "text")?,
                state: state(s["state"].as_str().ok_or("a step with no state")?)?,
                why: s["why"].as_str().unwrap_or_default().into(),
                cited: cited(&s["cited"])?,
                evidence,
                open,
                form: s["form"].as_bool().unwrap_or(false),
                offset: s["offset"].as_u64(),
                size: s["size"].as_u64(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(StepList {
        name: text(v, "name")?,
        group: text(v, "group")?,
        done: v["done"].as_u64().unwrap_or(0) as usize,
        total: v["total"].as_u64().unwrap_or(0) as usize,
        current: v["current"].as_u64().map(|c| c as usize),
        steps,
        sources,
    })
}

/// `GET .../layouts`: the rows in the order serve shows them (`shown`).
pub fn layouts(v: &Value) -> Result<Layouts, String> {
    let l = &v["layouts"];
    let rows = array(l, "rows")?;
    let order: Vec<usize> = match v["shown"].as_array() {
        Some(shown) => shown
            .iter()
            .filter_map(|i| i.as_u64().map(|i| i as usize))
            .collect(),
        None => (0..rows.len()).collect(),
    };
    let rows = order
        .into_iter()
        .filter_map(|i| rows.get(i))
        .map(|r| {
            Ok(LayoutRow {
                key: text(r, "key")?,
                name: opt_text(r, "name"),
                group: text(r, "group")?,
                percent: r["permille"].as_f64().map(|p| (p / 10.0) as f32),
                contradiction: r["contradiction"].as_bool().unwrap_or(false),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Layouts {
        library: text(l, "library")?,
        progress: v["progress"].as_str().unwrap_or_default().into(),
        rows,
    })
}

/// `GET .../layouts/{key}`: the definition, the bytes and the fields; and the findings' text,
/// which the steps' evidence names by index.
pub fn layout(key: &str, name: Option<String>, v: &Value) -> Result<(Layout, Vec<String>), String> {
    let block = array(v, "block")?
        .iter()
        .filter_map(|l| l.as_str().map(String::from))
        .collect();
    let grid = array(v, "grid")?
        .iter()
        .map(|row| {
            let lane = row["lanes"][0].as_array().cloned().unwrap_or_default();
            Ok(GridRow {
                base: row["base"].as_u64().ok_or("a grid row with no base")?,
                cells: lane
                    .iter()
                    .map(|c| GridCell {
                        symbol: c["symbol"].as_str().unwrap_or(" ").into(),
                        boundary: c["boundary"].as_bool().unwrap_or(false),
                    })
                    .collect(),
            })
        })
        .collect::<Result<_, String>>()?;
    let fields = array(v, "fields")?
        .iter()
        .map(|f| {
            Ok(LayoutField {
                index: f["index"].as_u64().ok_or("a field with no index")? as usize,
                offset: f["offset"].as_u64().ok_or("a field with no offset")?,
                name: text(f, "name")?,
                ty: text(f, "ty")?,
                filler: f["filler"].as_bool().unwrap_or(false),
                cited: cited(&f["cited"])?,
                faults: f["faults"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_, String>>()?;
    let findings = v["findings"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|f| f["text"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    Ok((
        Layout {
            key: key.into(),
            name,
            block,
            grid,
            fields,
        },
        findings,
    ))
}

/// `GET .../names` and `GET .../fields/{index}/types`.
pub fn proposals(names: &Value, types: Option<&Value>) -> Result<Proposals, String> {
    let names = names
        .as_array()
        .ok_or("the names proposed are no array")?
        .iter()
        .map(|n| {
            Ok(NameProposal {
                rank: n["rank"].as_u64().ok_or("a name with no rank")? as u32,
                name: text(n, "name")?,
                what: text(n, "what")?,
                source: serde_json::from_value(n["source"].clone())
                    .map_err(|e| format!("a proposal's source: {e}"))?,
            })
        })
        .collect::<Result<_, String>>()?;
    let types = match types {
        Some(t) => t
            .as_array()
            .ok_or("the types proposed are no array")?
            .iter()
            .map(|t| {
                Ok(TypeProposal {
                    rank: t["rank"].as_u64().ok_or("a type with no rank")? as u32,
                    ty: text(t, "ty")?,
                    why: text(t, "why")?,
                })
            })
            .collect::<Result<_, String>>()?,
        None => Vec::new(),
    };
    Ok(Proposals { names, types })
}

/// `GET .../module-state`.
pub fn ranges(v: &Value) -> Result<Vec<Range>, String> {
    v.as_array()
        .ok_or("the module state is no array")?
        .iter()
        .map(|r| {
            Ok(Range {
                start: r["start"].as_u64().ok_or("a range with no start")?,
                end: r["end"].as_u64().ok_or("a range with no end")?,
                addresses: r["addresses"].as_u64().unwrap_or(0) as u32,
                functions: r["functions"].as_u64().unwrap_or(0) as u32,
                structure: opt_text(r, "structure"),
                api: r["api"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// A GET of a live serve: its body as JSON, kept raw beside the recording; a 404 or a 422 is the
/// refusal it is.
fn live(
    serve: &crate::spike::Serve,
    out: &std::path::Path,
    path: &str,
    raw: &str,
) -> Result<Result<Value, atlas_api::Refusal>, String> {
    let (status, body) = serve.get(path)?;
    std::fs::write(out.join("raw").join(format!("{raw}.json")), &body)
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&body).map_err(|e| format!("{path}: {e}"))?;
    let why = v["refused"].as_str().unwrap_or_default().to_string();
    Ok(match status {
        200 => Ok(v),
        404 => Err(atlas_api::Refusal::NotFound { why }),
        422 => Err(atlas_api::Refusal::Refused { field: None, why }),
        _ => return Err(format!("{path}: {status} {body}")),
    })
}

/// ATL-2.5 from a live serve: the library's layouts, each one's layout, steps and proposals for
/// its name, and its module state with each range's steps, into `r`. An edit of them is offered
/// `read`, the reading of the function recorded, as the commands recorded cite it.
pub fn record_live(
    serve: &crate::spike::Serve,
    out: &std::path::Path,
    library: &str,
    read: SourceLine,
    r: &mut atlas_fake::Recording,
) -> Result<(), String> {
    use crate::spike::pct;
    let base = format!("/api/libraries/{library}");
    if let Ok(v) = live(
        serve,
        out,
        &format!("{base}/layouts?view=all&search="),
        "layouts",
    )? {
        let l = layouts(&v)?;
        for row in &l.rows {
            let key = pct(&row.key);
            let raw = row.key.replace([':', '+', '/'], "_");
            let Ok(v) = live(
                serve,
                out,
                &format!("{base}/layouts/{key}"),
                &format!("layout-{raw}"),
            )?
            else {
                continue;
            };
            let (layout, findings) = layout(&row.key, row.name.clone(), &v)?;
            if let Ok(s) = live(
                serve,
                out,
                &format!("{base}/layouts/{key}/steps"),
                &format!("layout-steps-{raw}"),
            )? {
                r.layout_steps.push((
                    row.key.clone(),
                    step_list(&s, &findings, vec![read.clone()])?,
                ));
            }
            if let Ok(n) = live(
                serve,
                out,
                &format!("{base}/layouts/{key}/names"),
                &format!("layout-names-{raw}"),
            )? {
                r.proposals
                    .push(((row.key.clone(), None), proposals(&n, None)?));
            }
            r.layout.push(layout);
        }
        r.layouts.push(l);
    }
    if let Ok(v) = live(serve, out, &format!("{base}/module-state"), "module-state")? {
        let list = ranges(&v)?;
        for g in &list {
            let path = format!("{base}/module-state/{:#x}/{:#x}/steps", g.start, g.end);
            if let Ok(s) = live(serve, out, &path, &format!("range-steps-{:x}", g.start))? {
                r.range_steps.push((
                    (library.to_string(), g.start, g.end),
                    step_list(&s, &[], vec![read.clone()])?,
                ));
            }
        }
        r.module_state.push((library.to_string(), list));
    }
    // ATL-2.6: the constants, each set, and the recorded function's argument values.
    let names: Vec<(FunctionId, String)> = match live(
        serve,
        out,
        &format!("{base}/functions?view=all&search="),
        "functions",
    )? {
        Ok(v) => v["rows"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| {
                        let nid = row["nid"].as_str()?;
                        Some((
                            FunctionId {
                                library: library.into(),
                                function: nid.into(),
                            },
                            row["name"].as_str().unwrap_or(nid).to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let nid_of = |name: &str| {
        names
            .iter()
            .find(|(_, n)| n == name)
            .map(|(f, _)| f.clone())
    };
    if let Ok(v) = live(serve, out, &format!("{base}/constants"), "constants")? {
        let list = constants::list(&v)?;
        for g in list.groups.iter().filter(|g| g.id != "proposed") {
            for row in &g.rows {
                let path = format!("{base}/constants/{}", pct(&row.name));
                if let Ok(s) = live(serve, out, &path, &format!("constant-set-{}", row.name))? {
                    r.constant_sets
                        .push(constants::set(library, &s, &nid_of, vec![read.clone()])?);
                }
            }
        }
        r.constants.push(list);
    }
    subject_forms(serve, out, library, r)?;
    for f in r.c.iter().map(|c| c.function.clone()).collect::<Vec<_>>() {
        let path = format!("{base}/functions/{}/steps", pct(&f.function));
        if let Ok(s) = live(serve, out, &path, "steps-values")? {
            r.arg_values.extend(constants::arg_values(&f, &s)?);
        }
    }
    Ok(())
}

/// ATL-2.9: the source form of each subject the library's layouts, module state and constant
/// sets name with a source, with the checks of what each offers.
fn subject_forms(
    serve: &crate::spike::Serve,
    out: &std::path::Path,
    library: &str,
    r: &mut atlas_fake::Recording,
) -> Result<(), String> {
    use atlas_api::FormFor;
    // A local's form needs the line its token's menu names: code_views records those.
    let wanted: Vec<FormFor> = atlas_fake::source_subjects(r)
        .into_iter()
        .filter(|of| !matches!(of, FormFor::Local { .. }))
        .filter(|of| !r.function_views.source_forms.iter().any(|(k, _)| k == of))
        .collect();
    let image = r
        .functions
        .iter()
        .map(|(f, _)| f.clone())
        .find(|f| f.library == library);
    let Some(image) = image else { return Ok(()) };
    let mut forms: crate::code_views::LocalForms = (vec![], vec![]);
    for of in wanted {
        crate::code_views::form_and_checks(serve, out, &image, of, None, &mut forms)?;
    }
    r.function_views.source_forms.extend(forms.0);
    r.function_views.checks.extend(forms.1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_in_words_is_its_pick() {
        assert_eq!(
            source_of_words("reading libSceTiny.sprx 0x0"),
            Ok(Source::Reading {
                image: "libSceTiny.sprx".into(),
                at: "0x0".into()
            })
        );
        assert_eq!(
            source_of_words("freebsd 5ed7eb0d sys/sys/time.h:401"),
            Ok(Source::Freebsd {
                commit: "5ed7eb0d".into(),
                file: "sys/sys/time.h".into(),
                line: 401
            })
        );
        // Control: a kind names/ does not have is refused, and a reading with no address.
        assert!(source_of_words("hearsay a forum").is_err());
        assert!(source_of_words("reading libSceTiny.sprx").is_err());
    }
}

/// ATL-2.6: serve's constants in atlas-api's types. A function serve names by its name is given
/// by identity here, through `nid_of`.
pub mod constants {
    use atlas_api::{
        ArgValues, BindTarget, Binding, ConstantGroup, ConstantList, ConstantRow, ConstantSet,
        ConstantValue, Family, FamilyYield, FunctionId, Gap, HeaderProposal, SetKind, Source,
        SourceLine, UsedBy,
    };
    use serde_json::Value;

    use super::{array, opt_text, step_list, text};

    pub type NidOf<'a> = &'a dyn Fn(&str) -> Option<FunctionId>;

    fn strings(v: &Value) -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .map(|x| match x {
                        Value::String(s) => s.clone(),
                        x => x.to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn argument(v: &Value, library: &str) -> Option<(FunctionId, usize)> {
        Some((
            FunctionId {
                library: library.into(),
                function: v["nid"].as_str()?.into(),
            },
            v["position"].as_u64()? as usize,
        ))
    }

    pub fn kind(k: &str) -> Result<SetKind, String> {
        match k {
            "enum" => Ok(SetKind::Enum),
            "flags" => Ok(SetKind::Flags),
            other => Err(format!("a set kind atlas-api lacks: {other}")),
        }
    }

    pub fn family(v: &Value) -> Option<Family> {
        Some(Family {
            tree: v["tree"].as_str()?.into(),
            header: v["header"].as_str()?.into(),
            prefix: v["prefix"].as_str()?.into(),
        })
    }

    /// A source as names/ records it for a set: a pick, a FreeBSD one with its `at` as
    /// `file:line`.
    pub fn source(v: &Value) -> Result<Source, String> {
        if v["kind"] == "freebsd" && v["file"].is_null() {
            let at = v["at"].as_str().ok_or("a freebsd source with no at")?;
            let (file, line) = at.rsplit_once(':').ok_or("a freebsd at with no line")?;
            return Ok(Source::Freebsd {
                commit: text(v, "commit")?,
                file: file.into(),
                line: line.parse().map_err(|_| format!("{at}: no line"))?,
            });
        }
        serde_json::from_value(v.clone()).map_err(|e| format!("a source {v}: {e}"))
    }

    /// What a binding or a bind edit names: serve's `type`, `function` and `param` (or
    /// `returns`), `structure` and `field`.
    pub fn target(v: &Value, nid_of: NidOf) -> Result<BindTarget, String> {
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

    pub fn list(v: &Value) -> Result<ConstantList, String> {
        let library = text(v, "library")?;
        let groups = array(v, "groups")?
            .iter()
            .map(|g| {
                Ok(ConstantGroup {
                    id: text(g, "id")?,
                    label: text(g, "label")?,
                    rows: array(g, "rows")?
                        .iter()
                        .map(|r| {
                            Ok(ConstantRow {
                                name: text(r, "name")?,
                                sub: r["sub"].as_str().unwrap_or_default().into(),
                                badge: r["badge"].as_str().unwrap_or_default().into(),
                                values: r["values"].as_u64().unwrap_or(0) as u32,
                                argument: argument(r, &library),
                            })
                        })
                        .collect::<Result<_, String>>()?,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(ConstantList { library, groups })
    }

    pub fn set(
        library: &str,
        v: &Value,
        nid_of: NidOf,
        sources: Vec<SourceLine>,
    ) -> Result<ConstantSet, String> {
        let bindings = array(v, "bindings")?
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
        let values = array(v, "values")?
            .iter()
            .map(|x| {
                Ok(ConstantValue {
                    value: x["value"].as_i64().ok_or("a value with no value")?,
                    words: text(x, "words")?,
                    name: text(x, "name")?,
                    origin: text(x, "origin")?,
                    from: text(x, "from")?,
                    sites: x["sites"].as_u64().unwrap_or(0) as u32,
                    passed_to: strings(&x["passed_to"]),
                })
            })
            .collect::<Result<_, String>>()?;
        let gaps = array(v, "gaps")?
            .iter()
            .map(|g| {
                Ok(Gap {
                    value: g["value"].as_i64().ok_or("a gap with no value")?,
                    words: text(g, "words")?,
                    sites: g["sites"].as_u64().unwrap_or(0) as u32,
                    passed_to: strings(&g["passed_to"]),
                })
            })
            .collect::<Result<_, String>>()?;
        let used_by = array(v, "used_by")?
            .iter()
            .map(|u| {
                Ok(UsedBy {
                    label: text(u, "label")?,
                    via: text(u, "via")?,
                    argument: argument(u, library),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(ConstantSet {
            library: library.into(),
            name: text(v, "name")?,
            kind: kind(v["kind"].as_str().ok_or("a set with no kind")?)?,
            from: family(&v["from"]),
            unread: opt_text(v, "unread"),
            source: v["source"].as_str().unwrap_or_default().into(),
            bindings,
            values,
            gaps,
            used_by,
            preview: strings(&v["preview"]),
            steps: step_list(&v["steps"], &[], sources)?,
        })
    }

    pub fn yields(v: &Value) -> Result<FamilyYield, String> {
        Ok(FamilyYield {
            family: family(v).ok_or("a yield of no family")?,
            members: array(v, "members")?
                .iter()
                .filter_map(|m| Some((m[0].as_i64()?, m[1].as_str()?.to_string(), m[2].as_u64()?)))
                .collect(),
            covers: strings(&v["covers"]),
            misses: strings(&v["misses"]),
            none: opt_text(v, "none"),
        })
    }

    pub fn headers(v: &Value) -> Result<Vec<HeaderProposal>, String> {
        v.as_array()
            .ok_or("the headers are no array")?
            .iter()
            .map(|h| {
                Ok(HeaderProposal {
                    header: text(h, "header")?,
                    prefix: text(h, "prefix")?,
                    defines: h["defines"].as_u64().unwrap_or(0) as u32,
                })
            })
            .collect()
    }

    /// Every argument step's values of a function's steps.
    pub fn arg_values(function: &FunctionId, steps: &Value) -> Result<Vec<ArgValues>, String> {
        array(steps, "steps")?
            .iter()
            .filter(|s| s["values"].is_object())
            .map(|s| {
                let v = &s["values"];
                Ok(ArgValues {
                    function: function.clone(),
                    position: s["position"]
                        .as_u64()
                        .ok_or("a values step with no position")?
                        as usize,
                    set: opt_text(v, "set"),
                    via: opt_text(v, "via"),
                    names: v["names"].as_u64().unwrap_or(0) as u32,
                    passed: strings(&v["passed"]),
                    gaps: strings(&v["gaps"]),
                    proposals: array(v, "proposals")?
                        .iter()
                        .filter_map(|p| {
                            Some((p["set"].as_str()?.to_string(), p["covers"].as_u64()? as u32))
                        })
                        .collect(),
                })
            })
            .collect()
    }
}

/// An mdoc page as the pinned mandoc renders it to Markdown. mandoc's Markdown draws `.Xr` as
/// plain text, so each `.Xr name section` is given to it as `.Lk man:name.section name(section)`,
/// which it renders as a link the manual view follows.
pub fn markdown_of(mandoc: &std::path::Path, mdoc: &str) -> Result<String, String> {
    use std::io::Write;
    let linked: String = mdoc
        .lines()
        .map(|l| match l.strip_prefix(".Xr ") {
            Some(rest) => {
                let mut w = rest.split_whitespace();
                match (w.next(), w.next()) {
                    (Some(name), Some(section)) => {
                        let tail: Vec<&str> = w.collect();
                        format!(
                            ".Lk man:{name}.{section} {name}({section}) {}\n",
                            tail.join(" ")
                        )
                    }
                    _ => format!("{l}\n"),
                }
            }
            None => format!("{l}\n"),
        })
        .collect();
    let mut child = std::process::Command::new(mandoc)
        .args(["-T", "markdown"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| {
            format!(
                "{}: {e} (ps4-abi's scripts/fetch-mandoc.sh)",
                mandoc.display()
            )
        })?;
    child
        .stdin
        .take()
        .ok_or("mandoc's stdin")?
        .write_all(linked.as_bytes())
        .map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("mandoc failed".into());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

/// ATL-2.7: serve's launcher answers as a project.
pub mod project {
    use atlas_api::{Choice, Project, ProjectLibrary, Store, StoreGroup};
    use serde_json::Value;

    use super::{array, text};

    pub fn store(v: &Value) -> Result<Store, String> {
        Ok(Store {
            root: text(v, "root")?,
            groups: array(v, "groups")?
                .iter()
                .map(|g| {
                    Ok(StoreGroup {
                        group: text(g, "group")?,
                        files: g["files"].as_u64().unwrap_or(0),
                        bytes: g["bytes"].as_u64().unwrap_or(0),
                    })
                })
                .collect::<Result<_, String>>()?,
        })
    }

    /// `GET /api/choices`, `GET /api/index` and `GET /api/store` of the project at `root`.
    pub fn project(
        root: &str,
        choices: &Value,
        index: &Value,
        store: Store,
    ) -> Result<Project, String> {
        let platform = text(index, "platform")?;
        let measured = index["libraries"].as_array().cloned().unwrap_or_default();
        let libraries = array(choices, "libraries")?
            .iter()
            .map(|l| {
                let library = text(l, "library")?;
                let m = measured.iter().find(|m| m["library"] == library.as_str());
                Ok(ProjectLibrary {
                    named: l["named"].as_bool().unwrap_or(false),
                    entries: m.and_then(|m| m["entries"].as_u64()).unwrap_or(0) as u32,
                    mean_percent: m.and_then(|m| m["mean_percent"].as_f64()).map(|p| p as f32),
                    library,
                })
            })
            .collect::<Result<_, String>>()?;
        let firmwares = store
            .firmwares()
            .into_iter()
            .filter(|(p, _)| *p == platform)
            .map(|(_, f)| Choice {
                id: f.clone(),
                text: f,
            })
            .collect();
        Ok(Project {
            root: root.into(),
            platform,
            firmware: index["declared"].as_str().map(String::from),
            firmwares,
            libraries,
            sets: choices["sets"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            store: Some(store),
        })
    }
}

/// ATL-2.7 from a live serve: each function recorded, its manual page (the project's
/// man/man3/<name>.3, as `ps4-abi manuals` wrote it) and the FreeBSD page matched for it (its mdoc
/// as serve reads it from the pinned tree), each by the pinned mandoc as Markdown.
pub fn record_pages(
    serve: &crate::spike::Serve,
    out: &std::path::Path,
    project: &std::path::Path,
    pins: &str,
    library: &str,
    r: &mut atlas_fake::Recording,
) -> Result<(), String> {
    use crate::spike::pct;
    use atlas_api::{FunctionPages, ManualPage, PageId};
    let version =
        crate::spike::pin(pins, "mandoc", "version").ok_or("pins.toml has no [mandoc] version")?;
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let mandoc = home.join(format!(".cache/ps4-abi-mandoc/{version}/bin/mandoc"));
    let functions: Vec<(FunctionId, String)> =
        r.c.iter()
            .map(|c| (c.function.clone(), c.name.clone()))
            .collect();
    for (f, name) in functions {
        let mut pages = FunctionPages {
            function: f.clone(),
            manual: None,
            freebsd: None,
        };
        let file = project.join(format!("man/man3/{name}.3"));
        if let Ok(mdoc) = std::fs::read_to_string(&file) {
            let page = PageId {
                name: name.clone(),
                section: "3".into(),
            };
            r.pages.push(ManualPage {
                page: page.clone(),
                from: format!("man/man3/{name}.3, mandoc {version} -T markdown"),
                markdown: markdown_of(&mandoc, &mdoc)?,
            });
            pages.manual = Some(page);
        }
        let base = format!("/api/libraries/{library}/functions/{}", pct(&f.function));
        let matched = match live(serve, out, &format!("{base}/freebsd-page"), "freebsd-page")? {
            Ok(v) => v["matched"].clone(),
            Err(_) => Value::Null,
        };
        if let (Some(n), Some(sec)) = (matched["name"].as_str(), matched["section"].as_str()) {
            let tail = format!("/{n}.{sec}");
            if let Ok(list) = live(serve, out, &format!("{base}/freebsd"), "freebsd")? {
                let found = list
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|p| p["page"].as_str().is_some_and(|x| x.ends_with(&tail)));
                if let Some(p) = found {
                    if let Some(mdoc) = p["source"]["Ok"].as_str() {
                        let page = PageId {
                            name: n.into(),
                            section: sec.into(),
                        };
                        if !r.pages.iter().any(|x| x.page == page) {
                            r.pages.push(ManualPage {
                                page: page.clone(),
                                from: format!(
                                    "{} {}, mandoc {version} -T markdown",
                                    p["trees"][0].as_str().unwrap_or_default(),
                                    p["page"].as_str().unwrap_or_default()
                                ),
                                markdown: markdown_of(&mandoc, mdoc)?,
                            });
                        }
                        pages.freebsd = Some(page);
                    }
                }
            }
        }
        r.function_pages.push(pages);
    }
    Ok(())
}

/// ATL-2.7 from a live serve: the project at `root` as the launcher shows it, and its store.
pub fn record_project(
    serve: &crate::spike::Serve,
    out: &std::path::Path,
    root: &str,
    r: &mut atlas_fake::Recording,
) -> Result<(), String> {
    let get = |path: &str, raw: &str| -> Result<Value, String> {
        live(serve, out, path, raw)?.map_err(|e| format!("{path}: {e}"))
    };
    let store = project::store(&get("/api/store", "store")?)?;
    let p = project::project(
        root,
        &get("/api/choices", "choices")?,
        &get("/api/index", "index")?,
        store.clone(),
    )?;
    r.project = Some(p);
    r.stores.push(store);
    Ok(())
}
