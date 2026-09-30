//! serve's answers for the views of ATL-2.5 on (layouts, module state), translated into
//! atlas-api's types. Pure functions of serve's JSON: `record-tiny` gives them the committed
//! fixtures (tiny.rs), `record-spike` the answers of a live serve.

use atlas_api::{
    Cited, Evidence, GridCell, GridRow, Layout, LayoutField, LayoutRow, Layouts, NameProposal,
    Open, Proposals, Range, Source, SourceLine, StepItem, StepKind, StepList, StepState,
    TypeProposal,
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
