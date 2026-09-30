//! ATL-2.3: the function view's answers, read from serve for each function recorded whole and
//! translated into atlas-api's types: the list, the declaration, each step's Fill in and
//! Evidence, the source forms with their checks, and FreeBSD's page carried.

use std::path::Path;

use atlas_api::{
    ArityChoice, Back, CarriedSection, CarrySection, CarryView, CheckAsk, Checked, Cited, DeclPart,
    Declaration, EvidenceBlock, EvidenceLine, FieldOf, FillField, FillIn, FormFor, FunctionId,
    FunctionList, Level, LevelChoice, ListGroup, ListQuery, ListRow, ListView, Mark, Paragraph,
    Part, Pick, PickRefused, Refusal, Reuse, SeeAlsoChoice, SourceForm, SourceKind, StepAt,
    TextAsk, Typed,
};
use atlas_fake::{FunctionViews, Recording};
use serde_json::{json, Value};

use crate::spike::{pct, route_of, Serve};

/// A GET's answer: its JSON, or serve's 404 and 422 as the refusal they are.
pub fn get(
    serve: &Serve,
    out: &Path,
    path: &str,
    raw: &str,
) -> Result<Result<Value, Refusal>, String> {
    let (status, body) = serve.get(path)?;
    std::fs::write(out.join("raw").join(format!("{raw}.json")), &body)
        .map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&body).map_err(|e| format!("{path}: {e}"))?;
    let why = v["refused"].as_str().unwrap_or_default().to_string();
    match status {
        200 => Ok(Ok(v)),
        404 => Ok(Err(Refusal::NotFound { why })),
        422 => Ok(Err(Refusal::Refused { field: None, why })),
        _ => Err(format!("{path}: {status} {body}")),
    }
}

pub fn raw_name(f: &FunctionId, what: &str) -> String {
    let nid: String = f
        .function
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{}-{nid}-{what}", f.library)
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

pub fn cited(v: &Value) -> Option<Cited> {
    Some(Cited {
        kind: v["kind"].as_str().unwrap_or_default().into(),
        label: v["label"].as_str()?.into(),
        text: v["text"].as_str()?.into(),
    })
}

/// A pick's fields as serve's `set` holds them, a number as its digits.
fn pick_of(v: &Value) -> Pick {
    v.as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| {
                    let text = match v {
                        Value::String(t) => t.clone(),
                        Value::Number(n) => n.to_string(),
                        _ => return None,
                    };
                    Some((k.clone(), text))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The searches and sets the functions list is recorded with, beside every library's whole list.
const SEARCHES: &[(&str, &str)] = &[("libkernel", "Rename")];
const SETS: &[(&str, &str)] = &[("libkernel", "orbsdk")];

pub fn record(serve: &Serve, out: &Path, r: &Recording) -> Result<FunctionViews, String> {
    let mut v = FunctionViews::default();
    let (_, choices) = serve.get("/api/choices")?;
    let choices: Value = serde_json::from_str(&choices).map_err(|e| format!("choices: {e}"))?;
    let sets = strings(&choices["sets"]);
    let mut libraries: Vec<&str> = r
        .functions
        .iter()
        .map(|(f, _)| f.library.as_str())
        .collect();
    libraries.dedup();
    for library in libraries {
        let mut queries = vec![
            ListQuery::of(library),
            ListQuery {
                view: ListView::Named,
                ..ListQuery::of(library)
            },
        ];
        for (l, search) in SEARCHES.iter().filter(|(l, _)| *l == library) {
            queries.push(ListQuery {
                search: (*search).into(),
                ..ListQuery::of(l)
            });
        }
        for (l, set) in SETS.iter().filter(|(l, _)| *l == library) {
            queries.push(ListQuery {
                set: Some((*set).into()),
                ..ListQuery::of(l)
            });
        }
        for q in queries {
            let answer = list(serve, out, &q, &sets)?;
            v.lists.push((q, answer));
        }
    }
    for (f, _) in &r.functions {
        function(serve, out, f, &mut v)?;
    }
    Ok(v)
}

fn list(
    serve: &Serve,
    out: &Path,
    q: &ListQuery,
    sets: &[String],
) -> Result<Result<FunctionList, Refusal>, String> {
    let path = format!(
        "/api/libraries/{}/functions?view={}&search={}",
        q.library,
        q.view.words(),
        pct(&q.search)
    );
    let raw = format!("list-{}-{}-{}", q.library, q.view.words(), q.search);
    let body = match get(serve, out, &path, &raw)? {
        Ok(b) => b,
        Err(r) => return Ok(Err(r)),
    };
    // A set narrows the list to its members, as serve's page narrows it.
    let members: Option<Vec<String>> = match &q.set {
        None => None,
        Some(set) => {
            let answer = get(
                serve,
                out,
                &format!("/api/sets/{}", pct(set)),
                &format!("set-{set}"),
            )?;
            match answer {
                Ok(s) => Some(
                    s["members"]
                        .as_array()
                        .map(|m| {
                            m.iter()
                                .filter(|m| m[0].as_str() == Some(q.library.as_str()))
                                .filter_map(|m| m[1].as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                ),
                Err(r) => return Ok(Err(r)),
            }
        }
    };
    let rows = body["rows"].as_array().cloned().unwrap_or_default();
    let mut groups: Vec<ListGroup> = Vec::new();
    for e in body["entries"].as_array().cloned().unwrap_or_default() {
        match e["kind"].as_str() {
            Some("group") => {
                let g = s(&e["group"]);
                groups.push(ListGroup {
                    label: g.replace('_', " "),
                    group: g,
                    rows: vec![],
                });
            }
            Some("row") => {
                let Some(row) = e["row"].as_u64().and_then(|i| rows.get(i as usize)) else {
                    continue;
                };
                let nid = s(&row["nid"]);
                if members.as_ref().is_some_and(|m| !m.contains(&nid)) {
                    continue;
                }
                let name = row["name"]
                    .as_str()
                    .or(row["known"].as_str())
                    .unwrap_or(&nid)
                    .to_string();
                if let Some(g) = groups.last_mut() {
                    g.rows.push(ListRow {
                        function: FunctionId {
                            library: q.library.clone(),
                            function: nid,
                        },
                        name,
                        named: row["name"].is_string(),
                        tag: row["tag"].as_str().map(String::from),
                        permille: row["permille"].as_u64().unwrap_or(0) as u32,
                        contradiction: row["contradiction"].as_bool().unwrap_or(false),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(Ok(FunctionList {
        library: q.library.clone(),
        progress: s(&body["progress"]),
        sets: sets.to_vec(),
        groups,
    }))
}

/// What serve answers of one function, read once.
struct Reads {
    steps: Result<Value, Refusal>,
    parameters: Result<Value, Refusal>,
    declaration: Result<Value, Refusal>,
    findings: Result<Value, Refusal>,
    callers: Result<Value, Refusal>,
    progress: Result<Value, Refusal>,
    see_also: Result<Value, Refusal>,
    freebsd: Result<Value, Refusal>,
    arity: Result<Value, Refusal>,
    carry: Result<Value, Refusal>,
}

fn function(
    serve: &Serve,
    out: &Path,
    f: &FunctionId,
    v: &mut FunctionViews,
) -> Result<(), String> {
    let read = |route: &str| get(serve, out, &route_of(f, route), &raw_name(f, route));
    let reads = Reads {
        steps: read("steps")?,
        parameters: read("parameters")?,
        declaration: read("declaration")?,
        findings: read("findings")?,
        callers: read("callers")?,
        progress: read("progress")?,
        see_also: read("see-also")?,
        freebsd: read("freebsd")?,
        arity: read("arity")?,
        carry: read("freebsd-page")?,
    };
    v.declarations.push((f.clone(), declaration(f, &reads)));
    let carry = reads.carry.clone().map(|c| carry_view(f, &c));
    v.carries.push((f.clone(), carry.clone()));
    let steps = match &reads.steps {
        Ok(s) => s["steps"].as_array().cloned().unwrap_or_default(),
        Err(_) => vec![],
    };
    for (i, step) in steps.iter().enumerate() {
        let at = StepAt {
            function: f.clone(),
            step: i,
        };
        v.evidence.push((at.clone(), Ok(evidence(step, &reads))));
        let fill = fill_in(&at, step, &reads, carry.as_ref().ok());
        if let Ok(fill) = &fill {
            for field in fill.fields.iter().filter(|x| x.of.sourced()) {
                let of = FormFor::Part {
                    function: f.clone(),
                    part: field.of.part(),
                };
                if v.source_forms.iter().any(|(k, _)| *k == of) {
                    continue;
                }
                let form = source_form(serve, out, f, &of, None)?;
                if let Ok(form) = &form {
                    for ask in asks(form) {
                        let checked = check(serve, out, f, &ask, None)?;
                        v.checks.push((ask, checked));
                    }
                }
                v.source_forms.push((of, form));
            }
        }
        v.fill_ins.push((at, fill));
    }
    Ok(())
}

fn mark(mark: &str, word: &str) -> Option<Mark> {
    Some(Mark {
        word: word.into(),
        mark: mark.into(),
    })
}

fn part(text: impl Into<String>, m: Option<Mark>) -> DeclPart {
    DeclPart {
        text: text.into(),
        mark: m,
    }
}

/// The declaration line as serve's page marks it (workbench.js's declLine, or libc's), its
/// status lines, the header block and every source as a chip.
fn declaration(f: &FunctionId, r: &Reads) -> Result<Declaration, Refusal> {
    let d = r.declaration.clone()?;
    let p = r.parameters.clone()?;
    let head = &p["head"];
    let mut parts = Vec::new();
    let mut none = None;
    let libc = &d["libc"];
    if libc.is_object() {
        if libc["verdict"] == "agrees" {
            if let Some(ret) = libc["returns"].as_str() {
                parts.push(part(format!("{ret} "), mark("●", "sourced")));
            }
            parts.push(part(s(&libc["name"]), mark("●", "sourced")));
            parts.push(part("(", None));
            let ps = libc["params"].as_array().cloned().unwrap_or_default();
            for (i, x) in ps.iter().enumerate() {
                if i > 0 {
                    parts.push(part(", ", None));
                }
                parts.push(part(s(&x["text"]), mark("●", "sourced")));
            }
            parts.push(part(");", None));
        } else {
            none = Some(format!(
                "libc's page {} {} disagrees with the measurement: {}. Nothing is declared; libc declares it (decision-17).",
                s(&libc["tree"]),
                s(&libc["page"]),
                strings(&libc["wrong"]).join("; ")
            ));
        }
    } else {
        match head["returns"].as_str() {
            Some(ret) => {
                let m = if head["returns_sourced"].as_bool().unwrap_or(false) {
                    mark("●", "sourced")
                } else {
                    mark("×", "unsourced")
                };
                parts.push(part(format!("{ret} "), m));
            }
            None => parts.push(part("? ", mark("○", "unknown"))),
        }
        match head["name"].as_str() {
            Some(name) => parts.push(part(name, mark("●", "sourced"))),
            None => parts.push(part(f.function.clone(), mark("○", "unknown"))),
        }
        parts.push(part("(", None));
        let ps = p["params"].as_array().cloned().unwrap_or_default();
        for (i, x) in ps.iter().enumerate() {
            if i > 0 {
                parts.push(part(", ", None));
            }
            let d = &x["declared"];
            let unsourced = strings(&x["unsourced"]);
            let position = x["position"].as_u64().unwrap_or(i as u64);
            match d["type"].as_str() {
                Some(ty) => {
                    let measured = d["sources"].as_array().is_some_and(|ss| {
                        ss.iter().any(|s| {
                            s["kind"] == "measurement"
                                && strings(&s["for"]).iter().any(|w| w == "type")
                        })
                    });
                    let m = if unsourced.iter().any(|u| u == "type") {
                        mark("×", "unsourced")
                    } else if measured {
                        mark("◐", "measured")
                    } else {
                        mark("●", "sourced")
                    };
                    parts.push(part(ty, m));
                }
                None => {
                    let m = if x["measure"].is_string() {
                        mark("◐", "measured")
                    } else {
                        mark("○", "unknown")
                    };
                    parts.push(part(format!("arg{position}"), m));
                }
            }
            if let Some(name) = d["name"].as_str() {
                parts.push(part(" ", None));
                let m = if unsourced.iter().any(|u| u == "name") {
                    mark("×", "unsourced")
                } else {
                    mark("●", "sourced")
                };
                parts.push(part(name, m));
            }
        }
        if head["variadic"].as_bool().unwrap_or(false) {
            parts.push(part(if ps.is_empty() { "..." } else { ", ..." }, None));
        }
        parts.push(part(");", None));
    }
    let mut sources: Vec<Cited> = Vec::new();
    let mut add = |v: &Value| {
        for c in v.as_array().cloned().unwrap_or_default() {
            if let Some(c) = cited(&c) {
                if !sources.iter().any(|x| x.label == c.label) {
                    sources.push(c);
                }
            }
        }
    };
    add(&head["cited"]);
    for x in p["params"].as_array().cloned().unwrap_or_default() {
        add(&x["cited"]);
    }
    Ok(Declaration {
        function: f.clone(),
        parts,
        none,
        header: strings(&d["header"]),
        status: strings(&d["status"]),
        sources,
    })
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

/// Only what the step's `evidence` names, each as serve's panel draws it (steps.js).
fn evidence(step: &Value, r: &Reads) -> Vec<EvidenceBlock> {
    let mut out = Vec::new();
    let items = step["evidence"].as_array().cloned().unwrap_or_default();
    let findings: Vec<EvidenceLine> = items
        .iter()
        .filter(|e| e["kind"] == "finding")
        .filter_map(|e| {
            let f = r
                .findings
                .as_ref()
                .ok()?
                .get(e["index"].as_u64()? as usize)?
                .clone();
            let detail = f["basis"]
                .as_array()
                .map(|b| {
                    b.iter()
                        .map(|b| {
                            let mut t = s(&b["what"]);
                            for (k, label) in [
                                ("source", " — "),
                                ("method", "\nmethod: "),
                                ("assumes", "\nassumes: "),
                                ("task", "\n"),
                            ] {
                                if let Some(x) = b[k].as_str() {
                                    t.push_str(label);
                                    t.push_str(x);
                                }
                            }
                            t
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n")
                })
                .unwrap_or_default();
            let mut text = s(&f["text"]);
            if let Some(scope) = f["scope"].as_str() {
                text.push(' ');
                text.push_str(scope);
            }
            Some(line(s(&f["label"]), text, detail))
        })
        .collect();
    if !findings.is_empty() {
        out.push(block("Findings", "what was measured, and how", findings));
    } else if let (true, Err(e)) = (items.iter().any(|e| e["kind"] == "finding"), &r.findings) {
        out.push(refused_block("Findings", e));
    }
    for e in &items {
        match e["kind"].as_str() {
            Some("callers") => out.push(match &r.callers {
                Ok(c) => block(
                    "Callers",
                    "every site across the system modules and the corpora",
                    c["rows"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .map(|row| {
                            line(
                                s(&row["class"]),
                                s(&row["text"]),
                                format!(
                                    "{} · {} · {}",
                                    s(&row["corpus"]),
                                    s(&row["image"]),
                                    s(&row["function"])
                                ),
                            )
                        })
                        .collect(),
                ),
                Err(e) => refused_block("Callers", e),
            }),
            Some("page") => out.push(match &r.freebsd {
                Ok(pages) => {
                    let pages = pages.as_array().cloned().unwrap_or_default();
                    let lines = if pages.is_empty() {
                        vec![line("", "no page agrees with the measurement", "")]
                    } else {
                        pages
                            .iter()
                            .map(|p| {
                                line(
                                    s(&p["page"]),
                                    format!(
                                        "at {} — agrees in shape",
                                        strings(&p["trees"]).join(", ")
                                    ),
                                    s(&p["agrees"]),
                                )
                            })
                            .collect()
                    };
                    block("FreeBSD's page", "a reference, never copied", lines)
                }
                Err(e) => refused_block("FreeBSD's page", e),
            }),
            Some("see_also") => out.push(match &r.see_also {
                Ok(sa) => {
                    let all = strings(sa);
                    block(
                        "See also, proposed",
                        "",
                        vec![line(
                            "",
                            if all.is_empty() {
                                "none".into()
                            } else {
                                all.join(", ")
                            },
                            "",
                        )],
                    )
                }
                Err(e) => refused_block("See also, proposed", e),
            }),
            Some("param") => {
                let position = e["position"].as_u64();
                let title = format!("Argument {}", position.unwrap_or(0));
                out.push(match &r.parameters {
                    Ok(p) => {
                        let found = p["params"].as_array().and_then(|ps| {
                            ps.iter()
                                .find(|x| x["position"].as_u64() == position)
                                .cloned()
                        });
                        match found {
                            None => block(
                                &title,
                                "",
                                vec![line(
                                    "",
                                    format!(
                                        "nothing is measured of argument {}",
                                        position.unwrap_or(0)
                                    ),
                                    "",
                                )],
                            ),
                            Some(x) => {
                                let mut lines =
                                    vec![line("measured", format!("← {}", s(&x["measure"])), "")];
                                for sg in x["suggestions"].as_array().cloned().unwrap_or_default() {
                                    let backing: Vec<String> = sg["backing"]
                                        .as_array()
                                        .cloned()
                                        .unwrap_or_default()
                                        .iter()
                                        .filter_map(|b| {
                                            b["cited"]["label"].as_str().map(String::from)
                                        })
                                        .collect();
                                    let ty = sg["ty"]
                                        .as_str()
                                        .map(|t| format!(" · {t}"))
                                        .unwrap_or_default();
                                    lines.push(line(
                                        format!("{}.", sg["rank"]),
                                        format!("{}{ty}", s(&sg["name"])),
                                        backing.join("\n"),
                                    ));
                                }
                                block(&title, "what was measured, and what is suggested", lines)
                            }
                        }
                    }
                    Err(e) => refused_block(&title, e),
                });
            }
            Some("progress") => out.push(match &r.progress {
                Ok(p) if p.is_null() => block(
                    "Progress",
                    "",
                    vec![line("", "progress has no row for this function", "")],
                ),
                Ok(p) => {
                    let mut lines = vec![line(
                        format!("{}%", p["percent"].as_f64().unwrap_or(0.0).round()),
                        format!(
                            "{} · {}/{} established{}",
                            s(&p["group"]).replace('_', " "),
                            p["established"],
                            p["applicable"],
                            if p["exhausted"].as_bool().unwrap_or(false) {
                                " · exhausted"
                            } else {
                                ""
                            }
                        ),
                        "",
                    )];
                    if let Some(next) = p["next"].as_str() {
                        lines.push(line("", next, ""));
                    }
                    for o in p["open"].as_array().cloned().unwrap_or_default() {
                        let m = if o["person"].as_bool().unwrap_or(false) {
                            "✎"
                        } else {
                            "○"
                        };
                        lines.push(line(
                            m,
                            format!("{} — {}", s(&o["what"]), s(&o["methods"])),
                            "",
                        ));
                    }
                    block("Progress", "", lines)
                }
                Err(e) => refused_block("Progress", e),
            }),
            Some("declaration") => out.push(match &r.declaration {
                Ok(d) => block(
                    "The header's declaration",
                    "",
                    strings(&d["header"])
                        .into_iter()
                        .map(|h| line("", h, ""))
                        .collect(),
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

fn opt(v: &Value) -> Vec<String> {
    v.as_str().map(|t| vec![t.to_string()]).unwrap_or_default()
}

/// A step's form, from the part of the names entry it settles (editor.js's drawStepForm).
fn fill_in(
    at: &StepAt,
    step: &Value,
    r: &Reads,
    carry: Option<&CarryView>,
) -> Result<FillIn, Refusal> {
    let mut fill = FillIn {
        at: at.clone(),
        form: step["form"].as_bool().unwrap_or(false),
        fields: vec![],
        locked: vec![],
        notes: vec![],
        arity: None,
        carry: vec![],
        see_also: None,
        ready: None,
    };
    if !fill.form {
        return Ok(fill);
    }
    let p = r.parameters.clone()?;
    let head = &p["head"];
    let sourced = |v: &Value, part: &str| cited(&v["sourced"][part]);
    let unsourced = |v: &Value, part: &str| strings(&v["unsourced"]).iter().any(|u| u == part);
    match step["kind"].as_str().unwrap_or_default() {
        "name" => fill.fields.push(field(
            FieldOf::Name,
            "name",
            opt(&head["name"]),
            None,
            false,
        )),
        "returns" => fill.fields.push(field(
            FieldOf::Returns,
            "returns",
            opt(&head["returns"]),
            sourced(head, "returns"),
            unsourced(head, "returns"),
        )),
        "arity" => {
            let a = r.arity.clone()?;
            let values: Vec<u32> = a["values"]
                .as_array()
                .map(|v| {
                    v.iter()
                        .filter_map(|x| x.as_u64().map(|x| x as u32))
                        .collect()
                })
                .unwrap_or_default();
            let bounds = s(&a["bounds"]);
            let bound = |word: &str| -> Option<u32> {
                let mut w = bounds.split_whitespace();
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
            let chosen = a["chosen"].as_u64().map(|c| c as u32);
            fill.arity = Some(ArityChoice {
                values,
                says,
                bounds,
                exact: a["exact"].as_u64().map(|x| x as u32),
                open: a["open"].as_str().map(String::from),
                chosen,
                source: cited(&a["sourced"]["arity"]),
                settled: a["settled"].as_bool().unwrap_or(false),
            });
            fill.fields.push(field(
                FieldOf::Arity,
                "arity",
                chosen.map(|c| vec![c.to_string()]).unwrap_or_default(),
                cited(&a["sourced"]["arity"]),
                unsourced(&a, "arity"),
            ));
        }
        "param" => {
            let position = step["position"].as_u64();
            let x = p["params"].as_array().and_then(|ps| {
                ps.iter()
                    .find(|x| x["position"].as_u64() == position)
                    .cloned()
            });
            let index = position.unwrap_or(0) as usize;
            match x {
                None => fill.notes.push("no parameter at this position yet".into()),
                Some(x) => {
                    let d = &x["declared"];
                    fill.notes.push(format!("← {}", s(&x["measure"])));
                    for (part, word) in [(Part::Name, "name"), (Part::Type, "type")] {
                        fill.fields.push(field(
                            FieldOf::Param { index, part },
                            word,
                            opt(&d[word]),
                            sourced(&x, word),
                            unsourced(&x, word),
                        ));
                    }
                }
            }
        }
        "doc" => {
            fill.fields.push(field(
                FieldOf::Doc { param: None },
                "doc",
                opt(&head["doc"]),
                sourced(head, "doc"),
                unsourced(head, "doc"),
            ));
            fill.carry = sections_of(carry, &[CarrySection::Description]);
        }
        "errors" => {
            fill.locked = strings(&head["returns_measured"]);
            for e in head["errors"].as_array().cloned().unwrap_or_default() {
                fill.fields.push(field(
                    FieldOf::Error,
                    &s(&e["code"]),
                    vec![s(&e["code"]), s(&e["text"])],
                    sourced(head, "errors"),
                    unsourced(head, "errors"),
                ));
            }
            fill.fields
                .push(field(FieldOf::Error, "+ error", vec![], None, false));
            fill.carry = sections_of(carry, &[CarrySection::ReturnValues, CarrySection::Errors]);
        }
        "see_also" => {
            let listed = strings(&head["see_also"]);
            let proposed = match &r.see_also {
                Ok(v) => strings(v)
                    .into_iter()
                    .filter(|p| !listed.contains(p))
                    .collect(),
                Err(_) => vec![],
            };
            fill.see_also = Some(SeeAlsoChoice { listed, proposed });
        }
        "ready" => fill.ready = Some(head["ready"].as_bool().unwrap_or(false)),
        other => fill
            .notes
            .push(format!("a step of kind {other}: nothing to fill in here")),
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

fn carry_view(f: &FunctionId, c: &Value) -> CarryView {
    let m = &c["matched"];
    let matched = if m.is_object() {
        Some(if m["by_person"].as_bool().unwrap_or(false) {
            format!(
                "{}({}), matched by a person (freebsd_page) · {}",
                s(&m["name"]),
                s(&m["section"]),
                s(&m["label"])
            )
        } else {
            format!(
                "{}({}), matched by measurement: {} · {}",
                s(&m["name"]),
                s(&m["section"]),
                s(&m["how"]),
                s(&m["label"])
            )
        })
    } else {
        None
    };
    let lines = |v: &Value| -> Vec<String> {
        if v["Ok"].is_array() {
            strings(&v["Ok"])
        } else {
            vec![s(&v["Err"])]
        }
    };
    let refusal = |r: &Value| format!("{}: {}", s(&r["code"]), s(&r["message"]));
    let sections = c["sections"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|x| {
            let section = match x["slug"].as_str()? {
                "description" => CarrySection::Description,
                "return-values" => CarrySection::ReturnValues,
                "errors" => CarrySection::Errors,
                _ => return None,
            };
            Some(CarriedSection {
                section,
                title: s(&x["section"]),
                carried: x["carried"].as_bool().unwrap_or(false),
                paragraphs: x["paragraphs"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|p| Paragraph {
                        id: s(&p["id"]),
                        rendered: if p["rendered"]["Ok"].is_array() {
                            strings(&p["rendered"]["Ok"])
                        } else {
                            strings(&p["lines"])
                        },
                        ticked: p["ticked"].as_bool().unwrap_or(false),
                        default: p["default"].as_bool().unwrap_or(false),
                        lacking: strings(&p["lacking"]),
                        refused: if p["refused"].is_object() {
                            Some(refusal(&p["refused"]))
                        } else {
                            None
                        },
                    })
                    .collect(),
                preview: lines(&x["preview"]),
                refused: x["refused"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(refusal)
                    .collect(),
            })
        })
        .collect();
    CarryView {
        function: f.clone(),
        matched,
        missing: c["missing"].as_str().map(String::from),
        sections,
    }
}

fn level(v: &Value) -> Option<Level> {
    if !v.is_object() {
        return None;
    }
    Some(Level {
        label: s(&v["label"]),
        choices: v["choices"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|c| LevelChoice {
                label: s(&c["label"]),
                detail: c["detail"].as_str().map(String::from),
                set: pick_of(&c["set"]),
                next: level(&c["next"]).map(Box::new),
            })
            .collect(),
        picked: v["picked"].as_u64().unwrap_or(0) as usize,
        typed: if v["typed"].is_object() {
            Some(Typed {
                key: s(&v["typed"]["key"]),
                label: s(&v["typed"]["label"]),
                cursor: v["typed"]["cursor"].as_bool().unwrap_or(false),
            })
        } else {
            None
        },
        none: v["none"].as_str().map(String::from),
    })
}

/// The line of annotations/ serve's annotation form asks the source of, for the subjects that
/// are one; a local's is the one its token's menu names.
pub fn annotation_target(of: &FormFor, target: Option<&Value>) -> Option<Value> {
    let word = |p: &Part| match p {
        Part::Name => "name",
        Part::Type => "type",
    };
    Some(match of {
        FormFor::Local { .. } => target?.clone(),
        FormFor::Label { address, .. } => json!({"kind": "label_source", "address": address}),
        FormFor::Global {
            at,
            part: Part::Name,
            ..
        } => json!({"kind": "global_source", "at": at}),
        FormFor::Global { at, part, .. } => {
            json!({"kind": "global_scalar_source", "at": at, "part": word(part)})
        }
        FormFor::GlobalField {
            at, offset, part, ..
        } => json!({"kind": "global_field_source", "at": at, "offset": offset, "part": word(part)}),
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

/// Where serve answers the source form of `of` and its check (the check's query begun), and the
/// name of its raw answer. serve has no form of an API structure's own: its name and a field's
/// name are asked as the structure of the function it is an argument of, a field's type as a
/// type, which accept the same kinds (abi-session's `accepts`).
fn form_route(
    f: &FunctionId,
    of: &FormFor,
    target: Option<&Value>,
) -> Result<(String, String, String), String> {
    if let Some(t) = annotation_target(of, target) {
        let on = match of {
            FormFor::Label { function, .. }
            | FormFor::Global { function, .. }
            | FormFor::GlobalField { function, .. } => function,
            _ => f,
        };
        let t = pct(&t.to_string());
        return Ok((
            route_of(on, &format!("annotation-source-form?target={t}")),
            route_of(on, &format!("annotation-source-form/check?target={t}")),
            format!("annotation-source-form-{}", of.words()),
        ));
    }
    let part = |p: &str| {
        (
            format!("source-form?part={}", pct(p)),
            format!("source-form/check?part={}", pct(p)),
        )
    };
    let (on, (form, check)) = match of {
        FormFor::Part { part: p, .. } => (f.clone(), part(p)),
        FormFor::Structure { layout }
        | FormFor::Field {
            layout,
            part: Part::Name,
            ..
        } => (
            layout_function(layout).ok_or("a layout key names no function")?,
            part("structure"),
        ),
        FormFor::Field { layout, .. } => (
            layout_function(layout).ok_or("a layout key names no function")?,
            part("type"),
        ),
        FormFor::ConstantValue { library, set } | FormFor::Binding { library, set } => {
            let p = if matches!(of, FormFor::Binding { .. }) {
                "binding"
            } else {
                "value"
            };
            let base = format!("/api/libraries/{library}/constants/{}", pct(set));
            return Ok((
                format!("{base}/source-form?part={p}"),
                format!("{base}/source-form/check?part={p}"),
                format!("constant-source-form-{set}-{p}"),
            ));
        }
        FormFor::Local { .. } => return Err("a local's form needs its target".into()),
        _ => return Err(format!("no route of serve's asks {}", of.words())),
    };
    Ok((
        route_of(&on, &form),
        route_of(&on, &check),
        format!("source-form-{}", of.words()),
    ))
}

/// serve's source form as atlas-api's, for `of`. A form serve answers for another subject (an
/// API structure's) is titled for `of`, and backs nothing else: those edits carry no `also`.
pub fn form_of(of: &FormFor, v: &Value) -> SourceForm {
    let other = matches!(of, FormFor::Structure { .. } | FormFor::Field { .. });
    SourceForm {
        of: of.clone(),
        title: if other { of.words() } else { s(&v["title"]) },
        text: if v["text"].is_object() {
            Some(TextAsk {
                label: s(&v["text"]["label"]),
                pair: v["text"]["pair"].as_array().map(|p| (s(&p[0]), s(&p[1]))),
            })
        } else {
            None
        },
        reuse: v["reuse"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter_map(|r| {
                Some(Reuse {
                    cited: cited(&r["cited"])?,
                    backs: strings(&r["backs"]),
                    pick: pick_of(&r["set"]),
                })
            })
            .collect(),
        kinds: v["kinds"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|k| SourceKind {
                kind: s(&k["kind"]),
                label: s(&k["label"]),
                says: s(&k["says"]),
                level: level(&k["level"]),
            })
            .collect(),
        backs: if other {
            Vec::new()
        } else {
            v["backs"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|b| Back {
                    id: s(&b["id"]),
                    label: s(&b["label"]),
                    kinds: strings(&b["kinds"]),
                })
                .collect()
        },
    }
}

/// The source form of `of` as serve answers it; a local's with the line of annotations/ serve
/// names as its `target`.
pub fn source_form(
    serve: &Serve,
    out: &Path,
    f: &FunctionId,
    of: &FormFor,
    target: Option<&Value>,
) -> Result<Result<SourceForm, Refusal>, String> {
    let (path, _, raw) = form_route(f, of, target)?;
    let raw: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok(get(serve, out, &path, &raw_name(f, &raw))?.map(|v| form_of(of, &v)))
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

pub fn check(
    serve: &Serve,
    _out: &Path,
    f: &FunctionId,
    ask: &CheckAsk,
    target: Option<&Value>,
) -> Result<Result<Checked, Refusal>, String> {
    let (_, mut path, _) = form_route(f, &ask.of, target)?;
    if !ask.also.is_empty() {
        path.push_str(&format!("&also={}", pct(&ask.also.join(","))));
    }
    for (k, v) in &ask.pick {
        path.push_str(&format!("&{k}={}", pct(v)));
    }
    let (status, body) = serve.get(&path)?;
    let v: Value = serde_json::from_str(&body).map_err(|e| format!("{path}: {e}"))?;
    checked_of(status, &v).ok_or_else(|| format!("{path}: {status} {body}"))
}

/// serve's check as atlas-api's: what the pick would write, or the field refused; `None` for a
/// status serve does not answer a check with.
pub fn checked_of(status: u16, v: &Value) -> Option<Result<Checked, Refusal>> {
    Some(match status {
        200 => Ok(Checked {
            cited: cited(&v["cited"]),
            line: v["line"].as_str().map(String::from),
            quote: v["quote"].as_str().map(String::from),
            refused: if v["refused"].is_object() {
                Some(PickRefused {
                    field: s(&v["refused"]["field"]),
                    message: s(&v["refused"]["message"]),
                })
            } else {
                None
            },
        }),
        404 => Err(Refusal::NotFound {
            why: s(&v["refused"]),
        }),
        422 => Err(Refusal::Refused {
            field: None,
            why: s(&v["refused"]),
        }),
        _ => return None,
    })
}
