//! The session's serialised answers (serve's JSON) of the code and the steps, in atlas-api's
//! types: the C, a call's card, a token's menu, the version bar, a function's steps. Moved from
//! xtask's spike recorder (ATL-5.10b), which translated a live serve's answers the same way.

use atlas_api::{
    Action, Call, CallCard, Choice, CodeLine, CustomizeForm, FunctionC, FunctionId, LocalId,
    MenuItem, MenuKind, MergedValue, Open, Param, Said, Signature, Source, SourceLine, Step,
    StepState, Steps, Storage, Subject, Token, TokenKind, TokenMenu, Versions,
};
use serde_json::Value;

/// `s` percent-encoded, as a query of serve's took it.
pub fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("no {key} in {v}"))
}

fn said(v: &Value) -> Option<Said> {
    Some(Said {
        kind: v["kind"].as_str()?.into(),
        mark: v["mark"].as_str()?.into(),
        words: v["words"].as_str()?.into(),
    })
}

pub fn storage(v: &Value) -> Option<Storage> {
    if let Some(offset) = v["stack"].as_str() {
        return Some(Storage::Stack {
            offset: offset.into(),
        });
    }
    Some(Storage::Register {
        register: v["register"].as_str()?.into(),
        at: v["at"].as_str()?.into(),
    })
}

fn token_kind(k: &str) -> Result<TokenKind, String> {
    Ok(match k {
        "type" => TokenKind::Type,
        "function" => TokenKind::Function,
        "keyword" => TokenKind::Keyword,
        "constant" => TokenKind::Constant,
        "comment" => TokenKind::Comment,
        "variable" => TokenKind::Variable,
        "parameter" => TokenKind::Parameter,
        "global" => TokenKind::Global,
        "operator" => TokenKind::Operator,
        "syntax" | "plain" => TokenKind::Syntax,
        other => {
            return Err(format!(
                "a token kind serve has and atlas-api lacks: {other}"
            ))
        }
    })
}

/// The function a call of `function`'s C leads to: an import by its library and NID, an export of
/// the same image by its first NID, an unexported start as `fn_<address>`; `None` for a target
/// nothing names.
fn callee(function: &FunctionId, j: &Value) -> Option<FunctionId> {
    let here = |f: String| FunctionId {
        library: function.library.clone(),
        function: f,
    };
    match j["kind"].as_str()? {
        "import" => Some(FunctionId {
            library: j["library"].as_str()?.into(),
            function: j["nid"].as_str()?.into(),
        }),
        "export" => Some(here(j["nids"][0].as_str()?.into())),
        "function" => Some(here(format!("fn_{:x}", j["address"].as_u64()?))),
        _ => None,
    }
}

pub fn function_c(function: &FunctionId, v: &Value) -> Result<FunctionC, String> {
    let mut lines = Vec::new();
    for l in v["lines"].as_array().ok_or("no lines")? {
        let calls: Vec<Call> = l["calls"]
            .as_array()
            .ok_or("no calls")?
            .iter()
            .map(|c| {
                let j = &c["jump"];
                Ok(Call {
                    name: text(c, "name")?,
                    said: said(&c["said"]),
                    target: callee(function, j),
                })
            })
            .collect::<Result<_, String>>()?;
        let mut tokens = Vec::new();
        for t in l["tokens"].as_array().ok_or("no tokens")? {
            let kind = token_kind(t["kind"].as_str().ok_or("no kind")?)?;
            let text = text(t, "text")?;
            // A call's token is the call of the same name, as serve's page finds it.
            let subject = if let Some(s) = storage(&t["local"]) {
                Some(Subject::Local { storage: s })
            } else if let Some(a) = t["global"].as_u64() {
                Some(Subject::Global { address: a })
            } else if kind == TokenKind::Function {
                calls
                    .iter()
                    .position(|c| c.name == text)
                    .map(|call| Subject::Call { call })
            } else {
                None
            };
            tokens.push(Token {
                text,
                kind,
                said: said(&t["said"]),
                subject,
                value: t["value"].as_u64().map(|v| v as usize),
            });
        }
        lines.push(CodeLine { tokens, calls });
    }
    Ok(FunctionC {
        function: function.clone(),
        name: text(v, "name")?,
        address: v["address"].as_u64().ok_or("no address")?,
        said: said(&v["said"]),
        lines,
        banner: None,
        values: v["values"]
            .as_array()
            .map(|vs| {
                vs.iter()
                    .map(|x| MergedValue {
                        variable: x["variable"].as_str().unwrap_or_default().into(),
                        storage: storage(&x["storage"]),
                        writes: x["writes"]
                            .as_array()
                            .map(|w| {
                                w.iter()
                                    .filter_map(|w| w.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        line: x["line"].as_u64().unwrap_or(0) as usize,
                    })
                    .collect()
            })
            .unwrap_or_default(),
        warnings: v["warnings"]
            .as_array()
            .map(|w| {
                w.iter()
                    .filter_map(|w| w.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn card(v: &Value) -> Result<CallCard, String> {
    let signature = if v["signature"].is_null() {
        None
    } else {
        let s = &v["signature"];
        Some(Signature {
            returns: text(s, "returns")?,
            // An unspecified list (`sceFoo()`) has no parameters to show.
            params: s["params"]
                .as_array()
                .map(|ps| {
                    ps.iter()
                        .map(|p| Param {
                            ty: p[0].as_str().unwrap_or_default().into(),
                            name: p[1].as_str().unwrap_or_default().into(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            variadic: s["variadic"].as_bool().unwrap_or(false),
        })
    };
    Ok(CallCard {
        callee: FunctionId {
            library: text(v, "library")?,
            function: text(v, "function")?,
        },
        name: text(v, "name")?,
        state: text(v, "state")?,
        said: said(&v["said"]),
        signature,
        doc: v["doc"].as_str().map(String::from),
        from: v["from"].as_str().unwrap_or_default().into(),
        follow: v["follow"].as_str().unwrap_or_default().into(),
        followable: v["followable"].as_bool().unwrap_or(false),
    })
}

fn action(a: &str) -> Result<Action, String> {
    Ok(match a {
        "customize" => Action::Customize,
        "value" => Action::Value,
        "uses" => Action::Uses,
        "copy" => Action::Copy,
        "card" => Action::Card,
        "follow" => Action::Follow,
        "name" => Action::Name,
        "global" => Action::Global,
        other => return Err(format!("an action serve has and atlas-api lacks: {other}")),
    })
}

/// `undefined1 [16]` as the element type and the count.
fn array_of(ty: &str) -> (String, Option<u32>) {
    if let Some((element, n)) = ty.trim().strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
        if let Ok(n) = n.trim().parse() {
            return (element.trim().into(), Some(n));
        }
    }
    (ty.trim().into(), None)
}

pub fn menu(
    function: &FunctionId,
    v: &Value,
    pick: impl Fn(&Value) -> Result<Source, String>,
) -> Result<(TokenMenu, Option<CustomizeForm>), String> {
    let kind = match v["kind"].as_str().ok_or("no kind")? {
        "local" => MenuKind::Local,
        "call" => MenuKind::Call,
        "global" => MenuKind::Global,
        "constant" => MenuKind::Constant,
        "none" => MenuKind::None,
        other => {
            return Err(format!(
                "a menu kind serve has and atlas-api lacks: {other}"
            ))
        }
    };
    let items = v["items"]
        .as_array()
        .ok_or("no items")?
        .iter()
        .map(|i| {
            Ok(MenuItem {
                action: action(i["action"].as_str().ok_or("no action")?)?,
                label: text(i, "label")?,
                detail: i["detail"].as_str().unwrap_or_default().into(),
            })
        })
        .collect::<Result<_, String>>()?;
    let l = &v["local"];
    let form = if l.is_null() {
        None
    } else {
        let (ty, array) = array_of(&text(l, "ty")?);
        Some(CustomizeForm {
            local: LocalId {
                function: function.clone(),
                storage: storage(&l["storage"]).ok_or("a local with no storage")?,
            },
            name: text(l, "name")?,
            ty,
            array,
            types: l["types"]
                .as_array()
                .map(|t| {
                    t.iter()
                        .filter_map(|t| t.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            uses: l["uses"]
                .as_array()
                .map(|u| {
                    u.iter()
                        .filter_map(|u| u.as_u64().map(|u| u as usize))
                        .collect()
                })
                .unwrap_or_default(),
            source: SourceLine {
                label: l["source"]["cited"]["label"]
                    .as_str()
                    .unwrap_or("no source offered")
                    .into(),
                pick: pick(&l["source"]["target"])?,
            },
        })
    };
    Ok((
        TokenMenu {
            kind,
            head: text(v, "head")?,
            items,
        },
        form,
    ))
}

/// serve's version bar: platforms are names, firmwares and arms `{firmware|arm, text}`.
pub fn versions(library: &str, v: &Value) -> Result<Versions, String> {
    let choices = |key: &str, id: &str| -> Vec<Choice> {
        v[key]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| match c {
                        Value::String(s) => Some(Choice {
                            id: s.clone(),
                            text: s.to_uppercase(),
                        }),
                        c => Some(Choice {
                            id: c[id].as_str().or(c["id"].as_str())?.into(),
                            text: c["text"].as_str()?.into(),
                        }),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Versions {
        library: library.into(),
        bar: text(v, "bar")?,
        platforms: choices("platforms", "platform"),
        firmwares: choices("firmwares", "firmware"),
        arms: choices("arms", "arm"),
    })
}

pub fn steps(function: &FunctionId, v: &Value) -> Result<Steps, String> {
    let steps = v["steps"]
        .as_array()
        .ok_or("no steps")?
        .iter()
        .map(|s| {
            Ok(Step {
                label: text(s, "label")?,
                text: text(s, "text")?,
                state: match s["state"].as_str().ok_or("no state")? {
                    "done" => StepState::Done,
                    "current" => StepState::Current,
                    "todo" => StepState::Todo,
                    "waiting" => StepState::Waiting,
                    "unsourced" => StepState::Unsourced,
                    other => return Err(format!("a step state atlas-api lacks: {other}")),
                },
                why: s["why"].as_str().unwrap_or_default().into(),
                kind: s["kind"].as_str().unwrap_or_default().into(),
                position: s["position"].as_u64().map(|p| p as usize),
                form: s["form"].as_bool().unwrap_or(false),
                open: s["open"]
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
                    .unwrap_or_default(),
                notes: s["notes"]
                    .as_array()
                    .map(|n| {
                        n.iter()
                            .filter_map(|n| n.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(Steps {
        function: function.clone(),
        steps,
        done: v["done"].as_u64().unwrap_or(0) as usize,
        total: v["total"].as_u64().unwrap_or(0) as usize,
        name: v["name"].as_str().unwrap_or_default().into(),
        group: v["group"].as_str().unwrap_or_default().into(),
        percent: v["percent"].as_f64().unwrap_or(0.0).round() as u32,
        current: v["current"].as_u64().map(|c| c as usize),
    })
}
