//! ATL-2.4: the code view's answers, read from serve for each function recorded whole: the
//! listing with its cards and menus, where each call of the C and each line of the listing
//! leads, the C after each pending name and type the recorded edits make, what each global
//! proposes, and each local's source form in annotations/ with its checks.

use std::path::Path;

use atlas_api::{
    Access, Call, CallAt, CheckAsk, Checked, CodeLine, Followed, FormFor, FunctionId,
    GlobalProposal, Listing, ListingLine, LocalId, Part, Refusal, SourceForm, SourceLine, Subject,
    Token, TokenAt, TokenKind, TrialAsk, View,
};
use atlas_fake::{CodeViews, Recording};
use serde_json::{json, Value};

use crate::function_views::{asks, check, get, raw_name, source_form};
use crate::spike::{card, function_c, menu, pct, route_of, Serve};

/// A local's source forms in annotations/ and their checks, for the function views.
pub type LocalForms = (
    Vec<(FormFor, Result<SourceForm, Refusal>)>,
    Vec<(CheckAsk, Result<Checked, Refusal>)>,
);

use atlas_fake::typed::{local as local_name, IMAGE_STRUCTURE};

fn span_kind(k: &str) -> TokenKind {
    match k {
        "mnemonic" => TokenKind::Keyword,
        "register" => TokenKind::Variable,
        "immediate" => TokenKind::Constant,
        "name" | "label" => TokenKind::Function,
        "comment" | "address" => TokenKind::Comment,
        _ => TokenKind::Syntax,
    }
}

fn listing(f: &FunctionId, v: &Value, banner: Option<String>) -> Listing {
    let lines = v
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|l| {
            let jump = &l["jump"];
            let spans = l["spans"].as_array().cloned().unwrap_or_default();
            let calls: Vec<Call> = if jump.is_object() {
                let name = spans
                    .iter()
                    .find(|s| s["kind"] == "name")
                    .and_then(|s| s["text"].as_str())
                    .unwrap_or_default()
                    .to_string();
                let target = match (jump["library"].as_str(), jump["nid"].as_str()) {
                    (Some(library), Some(nid)) => Some(FunctionId {
                        library: library.into(),
                        function: nid.into(),
                    }),
                    _ => jump["address"]
                        .as_u64()
                        .filter(|_| jump["kind"] != "local")
                        .map(|a| FunctionId {
                            library: f.library.clone(),
                            function: format!("fn_{a:x}"),
                        }),
                };
                vec![Call {
                    name,
                    said: None,
                    target,
                }]
            } else {
                vec![]
            };
            let tokens = spans
                .iter()
                .map(|s| Token {
                    text: s["text"].as_str().unwrap_or_default().into(),
                    kind: span_kind(s["kind"].as_str().unwrap_or_default()),
                    said: None,
                    subject: (s["kind"] == "name" && !calls.is_empty())
                        .then_some(Subject::Call { call: 0 }),
                    value: None,
                })
                .collect();
            ListingLine {
                address: l["address"].as_u64(),
                line: CodeLine { tokens, calls },
            }
        })
        .collect();
    Listing {
        function: f.clone(),
        lines,
        banner,
    }
}

fn followed(status: u16, v: &Value) -> Result<Followed, Refusal> {
    let why = v["refused"].as_str().unwrap_or_default().to_string();
    match (status, v["kind"].as_str()) {
        (200, Some("line")) => Ok(Followed::Line {
            line: v["line"].as_u64().unwrap_or(0) as usize,
        }),
        (200, _) => Ok(Followed::Place {
            function: FunctionId {
                library: v["library"].as_str().unwrap_or_default().into(),
                function: v["function"].as_str().unwrap_or_default().into(),
            },
            message: v["message"].as_str().unwrap_or_default().into(),
        }),
        (404, _) => Err(Refusal::NotFound { why }),
        _ => Err(Refusal::Refused { field: None, why }),
    }
}

fn follow(serve: &Serve, f: &FunctionId, body: Value) -> Result<Result<Followed, Refusal>, String> {
    let path = route_of(f, "follow");
    let (status, text) = serve.post(&path, &body)?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if ![200, 404, 422].contains(&status) {
        return Err(format!("{path}: {status} {text}"));
    }
    Ok(followed(status, &v))
}

/// The first token of the C that is the local, and its text.
fn token_of(c: &atlas_api::FunctionC, local: &LocalId) -> Option<(usize, usize, String)> {
    c.lines.iter().enumerate().find_map(|(i, l)| {
        l.tokens
            .iter()
            .enumerate()
            .find_map(|(j, t)| match &t.subject {
                Some(Subject::Local { storage }) if *storage == local.storage => {
                    Some((i, j, t.text.clone()))
                }
                _ => None,
            })
    })
}

pub fn record(serve: &Serve, out: &Path, r: &Recording) -> Result<(CodeViews, LocalForms), String> {
    let mut v = CodeViews::default();
    let mut forms: LocalForms = (vec![], vec![]);
    for c in &r.c {
        let f = &c.function;
        let listed = get(serve, out, &route_of(f, "code"), &raw_name(f, "code"))?
            .map(|l| listing(f, &l, c.banner.clone()));
        if let Ok(l) = &listed {
            for (i, line) in l.lines.iter().enumerate() {
                if !line.line.calls.is_empty() {
                    let at = CallAt {
                        function: f.clone(),
                        line: i,
                        call: 0,
                    };
                    let answer = get(
                        serve,
                        out,
                        &route_of(f, &format!("card?view=asm&line={i}")),
                        &raw_name(f, &format!("asm-card-{i}")),
                    )?;
                    v.listing_cards.push((
                        at.clone(),
                        answer.and_then(|a| card(&a).map_err(|why| Refusal::NotFound { why })),
                    ));
                    v.follows
                        .push(((View::Listing, at), follow(serve, f, json!({ "line": i }))?));
                }
                for (j, t) in line.line.tokens.iter().enumerate() {
                    if t.text.trim().is_empty() {
                        continue;
                    }
                    let answer = get(
                        serve,
                        out,
                        &route_of(f, &format!("token?view=asm&line={i}&token={j}")),
                        &raw_name(f, &format!("asm-token-{i}-{j}")),
                    )?;
                    let m = match answer {
                        Ok(a) => Ok(menu(f, &a, |target| serve.reading_pick(f, target))?.0),
                        Err(r) => Err(r),
                    };
                    v.listing_menus.push((
                        TokenAt {
                            function: f.clone(),
                            line: i,
                            token: j,
                        },
                        m,
                    ));
                }
            }
        }
        v.listings.push((f.clone(), listed));
        for (i, line) in c.lines.iter().enumerate() {
            for k in 0..line.calls.len() {
                let at = CallAt {
                    function: f.clone(),
                    line: i,
                    call: k,
                };
                v.follows
                    .push(((View::C, at), follow(serve, f, json!({ "c": [i, k] }))?));
            }
            for (j, t) in line.tokens.iter().enumerate() {
                if !matches!(t.subject, Some(Subject::Global { .. })) {
                    continue;
                }
                let at = TokenAt {
                    function: f.clone(),
                    line: i,
                    token: j,
                };
                let answer = get(
                    serve,
                    out,
                    &route_of(f, &format!("c/global?line={i}&index={j}")),
                    &raw_name(f, &format!("global-{i}-{j}")),
                )?;
                let proposal = match answer {
                    Ok(g) => Ok(global(serve, f, &g)?),
                    Err(r) => Err(r),
                };
                // ATL-2.9: the source forms of the structure over it and of its field.
                if let Ok(g) = &proposal {
                    for of in [
                        FormFor::Global {
                            function: f.clone(),
                            at: g.start,
                            part: Part::Name,
                        },
                        FormFor::GlobalField {
                            function: f.clone(),
                            at: g.start,
                            offset: g.offset,
                            part: Part::Name,
                        },
                    ] {
                        form_and_checks(serve, out, f, of, None, &mut forms)?;
                    }
                }
                v.globals.push((at, proposal));
            }
        }
        // ATL-2.9: each value of a merged variable, a local of its own register and usepoint.
        // Code read-only (a library nothing measures) names nothing.
        for value in c.values.iter().filter(|_| c.banner.is_none()) {
            let Some(storage) = &value.storage else {
                continue;
            };
            let target = json!({"kind": "local_source", "function": c.address,
                                "storage": crate::commands::storage_json(storage), "part": "name"});
            let of = FormFor::Local {
                local: LocalId {
                    function: f.clone(),
                    storage: storage.clone(),
                },
                part: Part::Name,
            };
            form_and_checks(serve, out, f, of, Some(&target), &mut forms)?;
        }
        // A label of the first unexported start the C calls, else of the function shown.
        let unexported = c.lines.iter().find_map(|l| {
            l.calls.iter().find_map(|call| {
                let t = call.target.as_ref()?;
                u64::from_str_radix(t.function.strip_prefix("fn_")?, 16).ok()
            })
        });
        if c.banner.is_none() {
            let of = FormFor::Label {
                function: f.clone(),
                address: unexported.unwrap_or(c.address),
            };
            form_and_checks(serve, out, f, of, None, &mut forms)?;
        }
        // Each local: its source forms in annotations/, and the C after the edits recorded.
        let locals: Vec<_> = r.forms.iter().filter(|x| x.local.function == *f).collect();
        let first_array = locals.iter().position(|x| x.array.is_some());
        for (k, form) in locals.iter().enumerate() {
            let Some((i, j, text)) = token_of(c, &form.local) else {
                continue;
            };
            let declared = |ty: &str, array: Option<u32>| match array {
                Some(n) => format!("{ty} [{n}]"),
                None => ty.to_string(),
            };
            let mut tries = vec![
                (form.name.clone(), declared(&form.ty, form.array)),
                (local_name(k), declared(&form.ty, form.array)),
            ];
            if Some(k) == first_array {
                tries.push(("atlas_bytes".into(), declared("uint8_t", form.array)));
            }
            if k == 0 {
                tries.push((local_name(0), format!("struct {IMAGE_STRUCTURE}")));
            }
            for (name, ty) in tries {
                let path = route_of(
                    f,
                    &format!(
                        "c/trial?line={i}&token={j}&name={}&type={}&expect={}",
                        pct(&name),
                        pct(&ty),
                        pct(&text)
                    ),
                );
                let answer = get(
                    serve,
                    out,
                    &path,
                    &raw_name(f, &format!("trial-{i}-{j}-{name}")),
                )?
                .and_then(|p| {
                    function_c(f, &p)
                        .map(|c| c.lines)
                        .map_err(|why| Refusal::NotFound { why })
                });
                v.trials.push((
                    TrialAsk {
                        local: form.local.clone(),
                        name,
                        ty,
                    },
                    answer,
                ));
            }
            let menu = get(
                serve,
                out,
                &route_of(
                    f,
                    &format!("token?view=c&line={i}&token={j}&expect={}", pct(&text)),
                ),
                &raw_name(f, &format!("local-token-{i}-{j}")),
            )?;
            let Ok(menu) = menu else { continue };
            let target = &menu["local"]["source"]["target"];
            if !target.is_object() {
                continue;
            }
            for (part, word) in [(Part::Name, "name"), (Part::Type, "type")] {
                let mut t = target.clone();
                t["part"] = json!(word);
                let of = FormFor::Local {
                    local: form.local.clone(),
                    part,
                };
                let sf = source_form(serve, out, f, &of, Some(&t))?;
                if let Ok(sf) = &sf {
                    for ask in asks(sf) {
                        let checked = check(serve, out, f, &ask, Some(&t))?;
                        forms.1.push((ask, checked));
                    }
                }
                forms.0.push((of, sf));
            }
        }
    }
    Ok((v, forms))
}

/// The source form of `of` and the checks of what it offers, once each.
pub fn form_and_checks(
    serve: &Serve,
    out: &Path,
    f: &FunctionId,
    of: FormFor,
    target: Option<&Value>,
    forms: &mut LocalForms,
) -> Result<(), String> {
    if forms.0.iter().any(|(k, _)| *k == of) {
        return Ok(());
    }
    let sf = source_form(serve, out, f, &of, target)?;
    if let Ok(sf) = &sf {
        for ask in asks(sf) {
            let checked = check(serve, out, f, &ask, target)?;
            forms.1.push((ask, checked));
        }
    }
    forms.0.push((of, sf));
    Ok(())
}

fn global(serve: &Serve, f: &FunctionId, g: &Value) -> Result<GlobalProposal, String> {
    let start = g["start"].as_u64().unwrap_or(0);
    let accesses: Vec<Value> = g["accesses"].as_array().cloned().unwrap_or_default();
    let source = serve
        .reading_pick(f, &json!({"kind": "global_source", "at": start}))
        .ok()
        .map(|pick| SourceLine {
            label: pick.words(),
            pick,
        });
    Ok(GlobalProposal {
        address: g["address"].as_u64().unwrap_or(0),
        start,
        size: g["size"].as_u64().unwrap_or(0),
        from: g["from"].as_str().unwrap_or_default().into(),
        structure: g["structure"].as_str().map(String::from),
        offset: g["offset"].as_u64().unwrap_or(0),
        width: g["width"].as_u64(),
        field: g["field"].as_str().map(String::from),
        field_type: g["field_type"].as_str().map(String::from),
        access_count: accesses.len(),
        accesses: accesses
            .iter()
            .take(12)
            .map(|a| Access {
                address: a["address"].as_u64().unwrap_or(0),
                offset: a["offset"].as_u64().unwrap_or(0),
                width: a["width"].as_u64(),
                access: a["access"].as_str().unwrap_or_default().into(),
                function: a["name"].as_str().unwrap_or_default().into(),
                at: a["at"].as_u64().unwrap_or(0),
            })
            .collect(),
        source,
    })
}
