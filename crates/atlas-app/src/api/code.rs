//! The code view's answers (ATL-2.4) in atlas-api's types, from the session's own: decomp's C, the
//! listing, a call's card, a token's menu, where a call leads, what a global proposes.

use atlas_api::{
    Access, Action, Call, CallCard, CodeLine, CustomizeForm, Followed, FunctionC, FunctionId,
    GlobalProposal, Listing, ListingLine, LocalId, MenuItem, MenuKind, MergedValue, Param, Said,
    Signature, Source, SourceLine, Storage, Subject, Token, TokenKind, TokenMenu,
};
use atlas_decomp::listing::{Jump, SpanKind};

/// A local's storage as atlas-api names it: the register and the address that writes it, or the
/// stack offset.
pub fn storage(s: &atlas_choices::annotations::Storage) -> Storage {
    use atlas_choices::annotations::{signed_hex, Storage as S};
    match s {
        S::Register { register, at } => Storage::Register {
            register: register.name().to_string(),
            at: format!("{at:#x}"),
        },
        S::Stack { offset } => Storage::Stack {
            offset: signed_hex(*offset),
        },
    }
}

/// atlas-api's storage as annotations/ keys it, or why it names none.
pub fn storage_of(s: &Storage) -> Result<atlas_choices::annotations::Storage, String> {
    let mut keys = serde_json::Map::new();
    match s {
        Storage::Register { register, at } => {
            keys.insert("register".into(), register.clone().into());
            keys.insert("at".into(), at.clone().into());
        }
        Storage::Stack { offset } => {
            keys.insert("stack".into(), offset.clone().into());
        }
    }
    atlas_choices::annotations::Storage::of(&keys)
}

pub fn said(s: &crate::code::Said) -> Said {
    Said {
        kind: s.kind().into(),
        mark: s.mark().to_string(),
        words: s.words(),
    }
}

fn token_kind(k: atlas_decomp::decomp::TokenKind) -> Result<TokenKind, String> {
    use atlas_decomp::decomp::TokenKind as K;
    Ok(match k {
        K::Type => TokenKind::Type,
        K::Function => TokenKind::Function,
        K::Keyword => TokenKind::Keyword,
        K::Constant => TokenKind::Constant,
        K::Comment => TokenKind::Comment,
        K::Variable => TokenKind::Variable,
        K::Parameter => TokenKind::Parameter,
        K::Global => TokenKind::Global,
        K::Operator => TokenKind::Operator,
        K::Syntax | K::Plain => TokenKind::Syntax,
        other => {
            return Err(format!(
                "a token kind the C has and atlas-api lacks: {other:?}"
            ))
        }
    })
}

/// The function a call of `function`'s C leads to: an import by its library and NID, an export of
/// the same image by its first NID, an unexported start as `fn_<address>`; `None` for a target
/// nothing names.
fn callee(function: &FunctionId, j: &Jump) -> Option<FunctionId> {
    let here = |f: String| FunctionId {
        library: function.library.clone(),
        function: f,
    };
    match j {
        Jump::Import { nid, library } => Some(FunctionId {
            library: library.clone()?,
            function: nid.clone(),
        }),
        Jump::Export { nids, .. } => Some(here(nids.first()?.clone())),
        Jump::Function { address, .. } => Some(here(format!("fn_{address:x}"))),
        Jump::Local(_) | Jump::Address(_) => None,
    }
}

/// `function`'s C as decomp read it.
pub fn function_c(function: &FunctionId, p: &crate::code::Pseudo) -> Result<FunctionC, String> {
    let mut lines = Vec::new();
    for l in &p.lines {
        let calls: Vec<Call> = l
            .calls
            .iter()
            .map(|c| Call {
                name: c.name.clone(),
                said: Some(said(&c.said)),
                target: c.jump.as_ref().and_then(|j| callee(function, j)),
            })
            .collect();
        let mut tokens = Vec::new();
        for t in &l.tokens {
            let kind = token_kind(t.kind)?;
            // A call's token is the call of the same name.
            let subject = if let Some(s) = &t.local {
                Some(Subject::Local {
                    storage: storage(s),
                })
            } else if let Some(a) = t.global {
                Some(Subject::Global { address: a })
            } else if kind == TokenKind::Function {
                calls
                    .iter()
                    .position(|c| c.name == t.text)
                    .map(|call| Subject::Call { call })
            } else {
                None
            };
            tokens.push(Token {
                text: t.text.clone(),
                kind,
                said: t.said.as_ref().map(said),
                subject,
                value: t.value,
            });
        }
        lines.push(CodeLine { tokens, calls });
    }
    Ok(FunctionC {
        function: function.clone(),
        name: p.name.clone(),
        address: p.address,
        said: Some(said(&p.said)),
        lines,
        banner: None,
        values: p
            .values
            .iter()
            .map(|v| MergedValue {
                variable: v.variable.clone(),
                storage: v.storage.as_ref().map(storage),
                writes: v.writes.clone(),
                line: v.line.unwrap_or(0),
            })
            .collect(),
        warnings: p.warnings.clone(),
    })
}

fn span_kind(k: SpanKind) -> TokenKind {
    match k {
        SpanKind::Mnemonic => TokenKind::Keyword,
        SpanKind::Register => TokenKind::Variable,
        SpanKind::Immediate => TokenKind::Constant,
        SpanKind::Name | SpanKind::Label => TokenKind::Function,
        SpanKind::Comment | SpanKind::Address => TokenKind::Comment,
        SpanKind::Text => TokenKind::Syntax,
    }
}

/// The listing's lines: a line that jumps anywhere calls, its callee an import by its library
/// and NID or a place of the same image as `fn_<address>`.
pub fn listing(
    f: &FunctionId,
    lines: &[atlas_decomp::listing::Line],
    banner: Option<String>,
) -> Listing {
    let lines = lines
        .iter()
        .map(|l| {
            let calls: Vec<Call> = match &l.jump {
                Some(jump) => {
                    let name = l
                        .spans
                        .iter()
                        .find(|s| s.kind == SpanKind::Name)
                        .map(|s| s.text.clone())
                        .unwrap_or_default();
                    let target = match jump {
                        Jump::Import {
                            nid,
                            library: Some(library),
                        } => Some(FunctionId {
                            library: library.clone(),
                            function: nid.clone(),
                        }),
                        Jump::Import { library: None, .. } | Jump::Local(_) => None,
                        Jump::Export { address, .. }
                        | Jump::Function { address, .. }
                        | Jump::Address(address) => Some(FunctionId {
                            library: f.library.clone(),
                            function: format!("fn_{address:x}"),
                        }),
                    };
                    vec![Call {
                        name,
                        said: None,
                        target,
                    }]
                }
                None => vec![],
            };
            let tokens = l
                .spans
                .iter()
                .map(|s| Token {
                    text: s.text.clone(),
                    kind: span_kind(s.kind),
                    said: None,
                    subject: (s.kind == SpanKind::Name && !calls.is_empty())
                        .then_some(Subject::Call { call: 0 }),
                    value: None,
                })
                .collect();
            ListingLine {
                address: l.address,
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

/// Where a call or a branch leads.
pub fn followed(f: crate::workbench::Followed) -> Followed {
    match f {
        crate::workbench::Followed::Line { line } => Followed::Line { line },
        crate::workbench::Followed::Place {
            library,
            function,
            message,
        } => Followed::Place {
            function: FunctionId { library, function },
            message,
        },
    }
}

/// A call's card.
pub fn card(c: &crate::workbench::Card) -> CallCard {
    CallCard {
        callee: FunctionId {
            library: c.library.clone(),
            function: c.function.clone(),
        },
        name: c.name.clone(),
        state: c.state.clone(),
        said: Some(said(&c.said)),
        // An unspecified list (`sceFoo()`) has no parameters to show.
        signature: c.signature.as_ref().map(|s| Signature {
            returns: s.returns.clone(),
            params: s
                .params
                .iter()
                .flatten()
                .map(|(ty, name)| Param {
                    ty: ty.clone(),
                    name: name.clone().unwrap_or_default(),
                })
                .collect(),
            variadic: s.variadic,
        }),
        doc: c.doc.clone(),
        from: c.from.clone(),
        follow: c.follow.clone(),
        followable: c.followable,
    }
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
        other => {
            return Err(format!(
                "an action the menu has and atlas-api lacks: {other}"
            ))
        }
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

/// A token's menu, and for a local the form Customize variable shows, its source the pick
/// `reading` makes of the line of annotations/ the menu offers it with.
pub fn menu(
    function: &FunctionId,
    m: &crate::workbench::TokenMenu,
    reading: impl Fn(&crate::workbench::Target) -> Result<Source, String>,
) -> Result<(TokenMenu, Option<CustomizeForm>), String> {
    let kind = match m.kind.as_str() {
        "local" => MenuKind::Local,
        "call" => MenuKind::Call,
        "global" => MenuKind::Global,
        "constant" => MenuKind::Constant,
        "none" => MenuKind::None,
        other => {
            return Err(format!(
                "a menu kind the session has and atlas-api lacks: {other}"
            ))
        }
    };
    let items = m
        .items
        .iter()
        .map(|i| {
            Ok(MenuItem {
                action: action(&i.action)?,
                label: i.label.clone(),
                detail: i.detail.clone(),
            })
        })
        .collect::<Result<_, String>>()?;
    let form = match &m.local {
        None => None,
        Some(l) => {
            let (ty, array) = array_of(l.ty.as_deref().ok_or("a local with no type")?);
            let source = l
                .source
                .as_ref()
                .ok_or("a local whose source names no line of annotations/")?;
            Some(CustomizeForm {
                local: LocalId {
                    function: function.clone(),
                    storage: storage(&l.storage),
                },
                name: l.name.clone(),
                ty,
                array,
                types: l.types.clone(),
                uses: l.uses.clone(),
                source: SourceLine {
                    label: source.cited.label.clone(),
                    pick: reading(&source.target)?,
                },
            })
        }
    };
    Ok((
        TokenMenu {
            kind,
            head: m.head.clone(),
            items,
        },
        form,
    ))
}

/// The first token of the C that is the local, and its text.
pub fn token_of(c: &FunctionC, local: &LocalId) -> Option<(usize, usize, String)> {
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

/// What a global token proposes, with the source a structure over it is offered first.
pub fn global(g: &crate::globals::Proposal, source: Option<SourceLine>) -> GlobalProposal {
    GlobalProposal {
        address: g.address,
        start: g.start,
        size: g.size,
        from: g.from.clone(),
        structure: g.structure.clone(),
        offset: g.offset,
        width: Some(g.width),
        field: g.field.clone(),
        field_type: g.field_type.clone(),
        access_count: g.accesses.len(),
        accesses: g
            .accesses
            .iter()
            .take(12)
            .map(|a| Access {
                address: a.address,
                offset: a.offset,
                width: a.width,
                access: a.access.clone(),
                function: a.name.clone(),
                at: a.at,
            })
            .collect(),
        source,
        candidate: g.candidate,
        variable: g.scalar.as_ref().map(|(name, ty)| atlas_api::Variable {
            name: name.clone(),
            ty: ty.clone(),
        }),
        object: g.object.as_ref().map(|o| atlas_api::DataObject {
            nid: o.nid.clone(),
            imported: o.imported,
            imported_from: o.imported_from.clone(),
            size: o.size,
            name: o.name.clone(),
            ty: o.ty.clone(),
            person: o.person,
            from: o.from.clone(),
            reading_at: o.reading_at,
        }),
    }
}
