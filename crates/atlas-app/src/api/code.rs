//! The session's serialised answers of the code view (ATL-2.4), in atlas-api's types: the
//! listing, where a call leads. Moved from xtask's code_views.rs (ATL-5.10b).

use atlas_api::{
    Access, Call, CodeLine, Followed, FunctionId, GlobalProposal, Listing, ListingLine, LocalId,
    Refusal, SourceLine, Subject, Token, TokenKind,
};
use serde_json::Value;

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

pub fn listing(f: &FunctionId, v: &Value, banner: Option<String>) -> Listing {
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

pub fn followed(status: u16, v: &Value) -> Result<Followed, Refusal> {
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

/// The first token of the C that is the local, and its text.
pub fn token_of(c: &atlas_api::FunctionC, local: &LocalId) -> Option<(usize, usize, String)> {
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

/// What a global token proposes, as serve answers it, with the source a structure over it is
/// offered first.
pub fn global(g: &Value, source: Option<SourceLine>) -> GlobalProposal {
    let accesses: Vec<Value> = g["accesses"].as_array().cloned().unwrap_or_default();
    GlobalProposal {
        address: g["address"].as_u64().unwrap_or(0),
        start: g["start"].as_u64().unwrap_or(0),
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
    }
}
