//! The code view's answers (ATL-2.4) in atlas-api's types, from the session's own: decomp's C, the
//! listing, a call's card, a token's menu, where a call leads, what a global proposes.

use atlas_api::type_link;
use atlas_api::{
    Access, Action, Call, CallCard, CodeLine, CustomizeForm, EnumValue, FunctionC, FunctionId,
    GlobalProposal, Listing, ListingLine, LocalId, MenuItem, MenuKind, MergedValue, Param,
    PassedAlong, Said, Signature, Source, SourceLine, Storage, Subject, Token, TokenKind,
    TokenMenu, TypeCard, TypeField, TypeShape, TypeStep,
};
use atlas_decomp::ghidra_facts::{Described, Shape};
use atlas_decomp::listing::{Jump, SpanKind};

mod model_c;
pub(super) use model_c::TYPES as MODEL_C_TYPES;
pub use model_c::{model_c, model_c_line, model_c_type_names};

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

/// The code view's token subjects, shared with review's identity mapping.
fn token_subject(
    l: &crate::code::CLine,
    t: &crate::code::CToken,
    kind: TokenKind,
) -> Option<Subject> {
    if let Some(call) = t.passed.and_then(|_| l.call_of(t)) {
        Some(Subject::Call { call })
    } else if let Some(a) = t.global {
        Some(Subject::Global { address: a })
    } else if let Some((structure, offset)) = &t.field {
        // ATL-23: a field is no local, whatever a local of its name is.
        Some(Subject::Field {
            structure: structure.clone(),
            offset: *offset,
        })
    } else if let Some(s) = crate::code::local_of(l, t) {
        Some(Subject::Local {
            storage: storage(&s),
        })
    } else if t.temporary {
        Some(Subject::Temporary)
    } else if kind == TokenKind::Type && !t.text.trim().is_empty() {
        Some(Subject::Type {
            name: t.text.trim().to_string(),
        })
    } else if kind == TokenKind::Function {
        l.call_of(t).map(|call| Subject::Call { call })
    } else {
        None
    }
}

/// Additional declaration identities kept internally, without adding navigation actions to the API.
#[derive(Clone, Debug)]
pub(crate) enum CodeSubject {
    Action(Subject),
    Local {
        storage: Storage,
        range: Option<(u64, u64)>,
    },
    Function,
    Parameter(usize),
}

/// Resolve through the same token subjects as the code view. Parameters belong to the shown
/// function and are indexed by their order in its declaration, never by a review choice's name.
pub(crate) fn code_subjects(p: &crate::code::Pseudo) -> Vec<Vec<Vec<CodeSubject>>> {
    use atlas_decomp::decomp::TokenKind as K;
    let header: Vec<_> = p
        .lines
        .iter()
        .enumerate()
        .flat_map(|(line, row)| {
            row.tokens
                .iter()
                .enumerate()
                .map(move |(token, t)| ((line, token), t))
        })
        .take_while(|(_, t)| t.text.trim() != "{")
        .collect();
    let declaration = header
        .iter()
        .find(|(_, t)| t.kind == K::Function && t.text == p.name)
        .map(|(at, _)| *at);
    let parameters: std::collections::BTreeMap<_, _> = header
        .iter()
        .filter(|(_, t)| t.kind == K::Parameter)
        .enumerate()
        .map(|(position, (_, t))| (t.text.as_str(), position))
        .collect();
    p.lines
        .iter()
        .enumerate()
        .map(|(line, l)| {
            l.tokens
                .iter()
                .enumerate()
                .map(|(token, t)| {
                    let Ok(kind) = token_kind(t.kind) else {
                        return Vec::new();
                    };
                    let subject = token_subject(l, t, kind);
                    let field_is_action = matches!(subject, Some(Subject::Field { .. }));
                    let mut identities: Vec<_> = subject
                        .map(|subject| match subject {
                            Subject::Local { storage } => CodeSubject::Local {
                                storage,
                                range: t.local_range,
                            },
                            subject => CodeSubject::Action(subject),
                        })
                        .or_else(|| match kind {
                            TokenKind::Parameter => parameters
                                .get(t.text.as_str())
                                .copied()
                                .map(CodeSubject::Parameter),
                            TokenKind::Function if declaration == Some((line, token)) => {
                                Some(CodeSubject::Function)
                            }
                            _ => None,
                        })
                        .into_iter()
                        .collect();
                    // A field of a global still navigates to its address. Keep its resolved
                    // field identity as well, so review can locate either choice.
                    if !field_is_action {
                        if let Some((structure, offset)) = &t.field {
                            identities.push(CodeSubject::Action(Subject::Field {
                                structure: structure.clone(),
                                offset: *offset,
                            }));
                        }
                    }
                    identities
                })
                .collect()
        })
        .collect()
}

/// A line of the C in atlas-api's types.
fn c_line(
    l: &crate::code::CLine,
    callee: &impl Fn(&Jump) -> crate::workbench::Destination,
) -> Result<CodeLine, String> {
    let calls: Vec<Call> = l
        .calls
        .iter()
        .map(|c| {
            let destination = c.jump.as_ref().map(callee).unwrap_or_default();
            let mut evidence = said(&c.said);
            if let Some(why) = destination
                .unavailable
                .filter(|_| destination.function.is_some())
            {
                evidence
                    .words
                    .push_str(&format!("; code unavailable: {why}"));
            }
            Call {
                name: c.name.clone(),
                said: Some(evidence),
                target: destination.function,
                passed: c.passed.is_some(),
            }
        })
        .collect();
    let mut tokens = Vec::new();
    for t in &l.tokens {
        let kind = token_kind(t.kind)?;
        let subject = token_subject(l, t, kind);
        tokens.push(Token {
            text: t.text.clone(),
            kind,
            said: t.said.as_ref().map(said),
            subject,
            value: t.value,
        });
    }
    Ok(CodeLine {
        tokens,
        calls,
        addresses: l.addresses.clone(),
    })
}

/// Pure C projection, without navigation authority. Live views supply the shared jump resolver
/// through `function_c_with`; detached text searches and reading checks need no destinations.
pub fn function_c(function: &FunctionId, p: &crate::code::Pseudo) -> Result<FunctionC, String> {
    function_c_with(function, p, |_| Default::default())
}

pub(crate) fn function_c_with(
    function: &FunctionId,
    p: &crate::code::Pseudo,
    callee: impl Fn(&Jump) -> crate::workbench::Destination,
) -> Result<FunctionC, String> {
    let lines = p
        .lines
        .iter()
        .map(|l| c_line(l, &callee))
        .collect::<Result<Vec<_>, String>>()?;
    let folds = p
        .folds
        .iter()
        .map(|f| {
            Ok(atlas_api::Fold {
                what: f.what.clone(),
                line: c_line(&f.line, &callee)?,
                at: f.at,
                hidden: f.hidden.clone(),
                dedent: f.dedent.clone(),
                by: f.by,
                slot: Some(storage(&f.slot)),
                role: f.role.clone(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(FunctionC {
        function: function.clone(),
        name: p.name.clone(),
        address: p.address,
        said: Some(said(&p.said)),
        lines,
        banner: None,
        image: None,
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
        folds,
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

/// Pure listing projection. Live views supply destinations through the shared jump resolver.
pub fn listing(
    f: &FunctionId,
    lines: &[atlas_decomp::listing::Line],
    banner: Option<String>,
    passed: &[atlas_decomp::listing::Passed],
) -> Listing {
    listing_with(f, lines, banner, passed, |_| Default::default())
}

pub(crate) fn listing_with(
    f: &FunctionId,
    lines: &[atlas_decomp::listing::Line],
    banner: Option<String>,
    passed: &[atlas_decomp::listing::Passed],
    callee: impl Fn(&Jump) -> crate::workbench::Destination,
) -> Listing {
    let lines = lines
        .iter()
        .map(|l| {
            let destination = l.jump.as_ref().map(&callee).unwrap_or_default();
            let mut notes = l.notes.clone();
            // Availability describes a known function, not an unresolved import (which may
            // be a data object). Its navigation refusal belongs to the card and Follow menu.
            if let Some(why) = destination
                .unavailable
                .filter(|_| destination.function.is_some())
            {
                notes.push(format!("code unavailable: {why}"));
            }
            let calls: Vec<Call> = match &l.jump {
                Some(_) => {
                    let name = l
                        .spans
                        .iter()
                        .find(|s| s.kind == SpanKind::Name)
                        .map(|s| s.text.clone())
                        .unwrap_or_default();
                    vec![Call {
                        name,
                        said: None,
                        target: destination.function,
                        passed: false,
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
                // The listing's line carries its address itself.
                line: CodeLine {
                    tokens,
                    calls,
                    addresses: Vec::new(),
                },
                note_at: l.note_at,
                notes,
            }
        })
        .collect();
    let passed_along = passed
        .iter()
        .map(|p| PassedAlong {
            register: atlas_decomp::listing::INT_REGS[p.position].to_string(),
            position: p.position as u32,
            settled: p.settled as u32,
            at: p.at,
            callee: p.callee.clone(),
            callee_position: p.callee_position as u32,
        })
        .collect();
    Listing {
        function: f.clone(),
        exports: Vec::new(),
        lines,
        banner,
        image: None,
        passed_along,
    }
}

/// A call's card.
pub fn card(c: &crate::workbench::Card) -> CallCard {
    CallCard {
        demangled: super::demangle::name(&c.name),
        callee: c.destination.clone(),
        library: c.library.clone(),
        function: c.function.clone(),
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
        passed: c.passed,
        same: None,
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
        "take" => Action::Take,
        "split" => Action::Split,
        "split_here" => Action::SplitHere,
        "field_of" => Action::FieldOf,
        other => {
            return Err(format!(
                "an action the menu has and atlas-api lacks: {other}"
            ))
        }
    })
}

/// `undefined1 [16]` as the element type and the count; a pointer to an array, `undefined1 (*)
/// [16]`, is no array: its type whole.
fn array_of(ty: &str) -> (String, Option<u32>) {
    if let Some((element, n)) = ty.trim().strip_suffix(']').and_then(|t| t.rsplit_once('[')) {
        if let (Ok(n), false) = (n.trim().parse(), element.trim().ends_with(')')) {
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
    // ATL-29: the k-th Take takes the k-th name proposed; ATL-39: a function's, after a
    // global's.
    let mut takes = m.takes.iter();
    let mut named = m.named.iter();
    let items = m
        .items
        .iter()
        .map(|i| {
            let action = action(&i.action)?;
            let edit = match action {
                Action::Take => Some(match takes.next() {
                    Some(n) => take_edit(function, n),
                    None => named
                        .next()
                        .map(|(address, n)| label_take(function, *address, n))
                        .ok_or("a Take with no name proposed")?,
                }),
                // Owner, 2026-10-16: the field the code reads through a pointer, to be named.
                Action::FieldOf => m.field_of.as_ref().map(|f| atlas_api::Edit::Restructure {
                    function: function.clone(),
                    structure: f.structure.clone(),
                    change: atlas_api::StructureChange::Field {
                        offset: f.offset,
                        size: f.width,
                        name: String::new(),
                        ty: None,
                        source: Source::Reading {
                            corpus: None,
                            image: f.image.clone(),
                            at: format!("{:#x}", f.at),
                        },
                    },
                }),
                _ => None,
            };
            Ok(MenuItem {
                action,
                label: i.label.clone(),
                detail: i.detail.clone(),
                edit,
                group: atlas_api::MenuGroup::of(action),
                disabled: i.disabled.clone(),
                count: i.count,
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
                role: None,
            })
        }
    };
    Ok((
        TokenMenu {
            kind,
            head: m.head.clone(),
            items,
            title: m.title.clone(),
            destination: m.destination.map(|d| match d {
                "header" => atlas_api::Destination::Header,
                _ => atlas_api::Destination::Reading,
            }),
            about: m.about.clone(),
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

/// The one edit that takes a name proposed for a global (ATL-29), sourced by a reading of the
/// image at the instruction its fact rests on.
pub fn take_edit(
    function: &FunctionId,
    n: &crate::workbench::global_names::NameProposal,
) -> atlas_api::Edit {
    use crate::workbench::global_names::Takes;
    use atlas_api::Edit;
    let source = Source::Reading {
        corpus: None,
        image: n.image.clone(),
        at: format!("{:#x}", n.at),
    };
    let function = function.clone();
    let name = n.name.clone();
    match &n.takes {
        Takes::Scalar { at, size } => Edit::GlobalScalar {
            function,
            at: *at,
            size: *size,
            part: atlas_api::Part::Name,
            text: name,
            source,
        },
        // ATL-48: the type of a scalar a person named.
        Takes::ScalarType { at, size } => Edit::GlobalScalar {
            function,
            at: *at,
            size: *size,
            part: atlas_api::Part::Type,
            text: name,
            source,
        },
        Takes::Field { at, offset, size } => Edit::GlobalField {
            function,
            at: *at,
            offset: *offset,
            size: *size,
            part: atlas_api::Part::Name,
            text: name,
            source,
        },
        Takes::Object { nid, library, ty } => Edit::Object {
            function,
            nid: nid.clone(),
            library: library.clone(),
            name,
            ty: ty.clone(),
            structure: None,
            source,
        },
        Takes::Structure { at, size } => Edit::Global {
            function,
            at: *at,
            size: *size,
            name,
            source,
        },
        Takes::Instance {
            at,
            structure,
            count,
        } => Edit::GlobalInstance {
            function,
            at: *at,
            structure: structure.clone(),
            name,
            count: *count,
            source,
        },
    }
}

/// The one edit that takes a name proposed for the unexported function at `address` (ATL-39),
/// made from the C of `function`, sourced by a reading of the image where its fact is.
pub fn label_take(
    function: &FunctionId,
    address: u64,
    n: &crate::workbench::internal::InternalName,
) -> atlas_api::Edit {
    atlas_api::Edit::Label {
        description: None,
        function: function.clone(),
        address,
        name: n.name.clone(),
        source: Source::Reading {
            corpus: None,
            image: n.image.clone(),
            at: format!("{:#x}", n.at),
        },
        prototype: None,
    }
}

/// A prototype typed for an unexported function, as annotations/ holds it (ATL-39): `None` for
/// an empty return type, which takes the prototype away; refused where a parameter has no name.
pub fn prototype_of(
    p: &atlas_api::InternalPrototype,
) -> Result<Option<atlas_choices::annotations::Prototype>, String> {
    if p.returns.trim().is_empty() {
        return Ok(None);
    }
    let params = p
        .params
        .iter()
        .enumerate()
        .map(|(k, q)| {
            if q.name.trim().is_empty() || q.ty.trim().is_empty() {
                Err(format!(
                    "parameter {} has no {}: each has a type and a name",
                    k + 1,
                    if q.ty.trim().is_empty() {
                        "type"
                    } else {
                        "name"
                    }
                ))
            } else {
                Ok((q.ty.trim().to_string(), q.name.trim().to_string()))
            }
        })
        .collect::<Result<_, _>>()?;
    Ok(Some(atlas_choices::annotations::Prototype {
        returns: p.returns.trim().to_string(),
        params,
    }))
}

/// An unexported function as its Name dialog shows it (ATL-39), each name proposed taken from its
/// own C.
pub fn internal(
    function: &FunctionId,
    f: &crate::workbench::internal::InternalFunction,
) -> atlas_api::Internal {
    atlas_api::Internal {
        description: f
            .description
            .as_ref()
            .map(|(text, sources)| atlas_api::Description {
                text: text.clone(),
                sources: sources
                    .iter()
                    .map(|s| super::function::cited(&crate::cite::cite(s, &[])))
                    .collect(),
            }),
        function: function.clone(),
        address: f.address,
        name: f.name.clone(),
        prototype: f.prototype.as_ref().map(|p| atlas_api::InternalPrototype {
            returns: p.returns.clone(),
            params: p
                .params
                .iter()
                .map(|(ty, name)| atlas_api::Param {
                    ty: ty.clone(),
                    name: name.clone(),
                })
                .collect(),
        }),
        ceiling: f.ceiling,
        measured: f.measured.clone(),
        callers: f.callers,
        names: f
            .names
            .iter()
            .map(|n| atlas_api::GlobalName {
                name: n.name.clone(),
                fact: n.fact.clone(),
                edit: label_take(function, f.address, n),
            })
            .collect(),
    }
}

/// What a global token proposes, with the source a structure over it is offered first.
pub fn global(
    function: &FunctionId,
    g: &crate::globals::Proposal,
    source: Option<SourceLine>,
) -> GlobalProposal {
    GlobalProposal {
        pointer: g
            .pointer
            .iter()
            .map(|a| atlas_api::GlobalPointerAccess {
                loaded_at: a.loaded_at,
                function: a.function,
                at: a.at,
                offset: a.offset,
                width: a.width,
                kind: match a.direction {
                    crate::pointer_access::Direction::Read => atlas_api::TouchKind::Read,
                    crate::pointer_access::Direction::Write => atlas_api::TouchKind::Write,
                    crate::pointer_access::Direction::ReadWrite => atlas_api::TouchKind::ReadWrite,
                },
            })
            .collect(),
        names: g
            .names
            .iter()
            .map(|n| atlas_api::GlobalName {
                name: n.name.clone(),
                fact: n.fact.clone(),
                edit: take_edit(function, n),
            })
            .collect(),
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
        accesses: g.accesses.iter().take(12).map(access).collect(),
        // The bytes the panel names: an access touches them where it begins before their end and
        // ends after their start (one of no width, an address taken, as one byte).
        here: g
            .accesses
            .iter()
            .filter(|a| {
                a.address < g.address.saturating_add(g.width.max(1))
                    && g.address < a.address.saturating_add(a.width.unwrap_or(1).max(1))
            })
            .map(access)
            .collect(),
        source,
        candidate: g.candidate,
        variable: g.scalar.as_ref().map(|(name, ty)| atlas_api::Variable {
            name: name.clone(),
            ty: ty.clone(),
        }),
        instance: g.instance.as_ref().map(|i| atlas_api::Instance {
            name: i.name.clone(),
            at: i.at,
            count: i.count,
        }),
        structures: g
            .structures
            .iter()
            .map(|(name, size, fields)| atlas_api::StructureType {
                name: name.clone(),
                size: *size,
                fields: *fields,
            })
            .collect(),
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
            header: o.header.clone().map(|h| match h {
                Ok(line) => atlas_api::ObjectHeader::Declared { line },
                Err(why) => atlas_api::ObjectHeader::Out { why },
            }),
        }),
    }
}

pub use atlas_choices::described::undescribed;

/// The card of the type decomp knows as `name`, each type it names described by `lookup` as
/// decomp is told it (ATL-23): [`atlas_choices::described::card`], the one card the site's type
/// pages show too (ATL-35), in atlas-api's types.
pub fn type_card(
    name: &str,
    lookup: impl Fn(&str) -> Result<Option<Described>, String>,
) -> Result<TypeCard, String> {
    let c = atlas_choices::described::card(name, lookup)?;
    let mut card = TypeCard {
        name: c.name,
        shape: TypeShape::Unknown,
        size: c.size,
        fields: Vec::new(),
        chain: c
            .chain
            .into_iter()
            .map(|s| TypeStep {
                name: s.name,
                to: s.to,
                from: s.from,
            })
            .collect(),
        base: c.base,
        values: Vec::new(),
        from: undescribed(name),
        why: None,
        note: None,
    };
    let Some(d) = c.described else {
        return Ok(card);
    };
    card.from = d.from;
    let union = matches!(d.shape, Shape::Union { .. });
    match d.shape {
        Shape::Structure { members, .. } | Shape::Union { members, .. } => {
            card.shape = if union {
                TypeShape::Union
            } else {
                TypeShape::Structure
            };
            card.fields = members
                .into_iter()
                .map(|m| TypeField {
                    link: type_link(&m.ty),
                    name: m.name,
                    offset: m.offset,
                    size: m.size,
                    ty: m.ty,
                    spelled: m.spelled,
                })
                .collect();
        }
        Shape::Enum { values, .. } => {
            card.shape = TypeShape::Enum;
            card.values = values
                .into_iter()
                .map(|(name, value)| EnumValue {
                    name,
                    value,
                    note: None,
                })
                .collect();
        }
        Shape::Opaque { why } => {
            card.shape = TypeShape::Opaque;
            card.why = Some(why);
        }
        Shape::Core { .. } => card.shape = TypeShape::Base,
        Shape::Typedef { .. } => card.shape = TypeShape::Typedef,
    }
    Ok(card)
}

/// A function's summary card in atlas-api's types (ATL-30).
pub fn summary(
    function: &FunctionId,
    s: &crate::workbench::summary::Summary,
    symbol: &str,
) -> atlas_api::Summary {
    summary_with(function, s, symbol, |_| Default::default())
}

pub(crate) fn summary_with(
    function: &FunctionId,
    s: &crate::workbench::summary::Summary,
    symbol: &str,
    callee: impl Fn(&Jump) -> crate::workbench::Destination,
) -> atlas_api::Summary {
    use crate::workbench::summary::Kind;
    use atlas_api::SummaryKind;
    atlas_api::Summary {
        demangled: super::demangle::name(symbol),
        function: function.clone(),
        sections: s
            .sections
            .iter()
            .map(|x| atlas_api::SummarySection {
                kind: match x.kind {
                    Kind::Writes => SummaryKind::Writes,
                    Kind::Reads => SummaryKind::Reads,
                    Kind::Syscalls => SummaryKind::Syscalls,
                    Kind::Ioctls => SummaryKind::Ioctls,
                    Kind::Strings => SummaryKind::Strings,
                    Kind::NoReturn => SummaryKind::NoReturn,
                    Kind::Reached => SummaryKind::Reached,
                },
                title: x.title.clone(),
                entries: x
                    .entries
                    .iter()
                    .map(|e| {
                        let destination = e.leads.as_ref().map(&callee).unwrap_or_default();
                        let mut detail = e.detail.clone();
                        if let Some(why) = destination.unavailable {
                            detail.push_str(&format!("; code unavailable: {why}"));
                        }
                        atlas_api::SummaryEntry {
                            text: e.text.clone(),
                            detail,
                            line: e.line,
                            function: destination.function,
                        }
                    })
                    .collect(),
            })
            .collect(),
        direct: s.direct,
        same: None,
    }
}

/// ATL-45: a local's split panel in atlas-api's types: the definitions with the names a person
/// gave them, or the slot's ranges, a person's (approved bounds) in place of those computed that
/// they overlap; the source and the types its form offers.
pub fn split_panel(
    local: &LocalId,
    p: &atlas_decomp::split::Panel,
    saved: &[atlas_choices::annotations::Local],
    form: Option<&CustomizeForm>,
) -> atlas_api::SplitPanel {
    use atlas_api::{SplitDefinition, SplitRange, SplitUse};
    let uses = |u: &[atlas_decomp::split::Use]| -> Vec<SplitUse> {
        u.iter()
            .map(|u| SplitUse {
                at: u.at,
                what: u.what.clone(),
                line: u.line,
            })
            .collect()
    };
    let definitions = p
        .definitions
        .iter()
        .map(|d| {
            let person = saved
                .iter()
                .find(|l| l.range.is_none() && Some(l.storage) == d.key);
            SplitDefinition {
                at: d.at,
                register: d.register.clone(),
                what: d.what.clone(),
                uses: uses(&d.uses),
                tokens: d.tokens.clone(),
                key: d.key.as_ref().map(storage),
                decomp: d.decomp,
                inferred: d.inferred.clone(),
                name: person.map(|l| l.name.clone()),
                ty: person.and_then(|l| l.ty.clone()),
            }
        })
        .collect();
    let mine: Vec<&atlas_choices::annotations::Local> = saved
        .iter()
        .filter(|l| l.storage == p.storage && l.range.is_some())
        .collect();
    let mut ranges: Vec<SplitRange> = Vec::new();
    for l in &mine {
        let Some((from, to)) = l.range else { continue };
        let inside: Vec<&atlas_decomp::split::SlotRange> = p
            .ranges
            .iter()
            .filter(|r| r.from <= to && from <= r.to)
            .collect();
        ranges.push(SplitRange {
            from,
            to,
            inferred: inside.first().and_then(|r| r.inferred.clone()),
            uses: inside
                .iter()
                .flat_map(|r| uses(&r.uses))
                .filter(|u| (from..=to).contains(&u.at))
                .collect(),
            tokens: inside.iter().flat_map(|r| r.tokens.clone()).collect(),
            name: Some(l.name.clone()),
            ty: l.ty.clone(),
            saved: true,
        });
    }
    for r in &p.ranges {
        let covered = mine
            .iter()
            .filter_map(|l| l.range)
            .any(|(from, to)| r.from <= to && from <= r.to);
        if !covered {
            ranges.push(SplitRange {
                from: r.from,
                to: r.to,
                inferred: r.inferred.clone(),
                uses: uses(&r.uses),
                tokens: r.tokens.clone(),
                name: None,
                ty: None,
                saved: false,
            });
        }
    }
    ranges.sort_by_key(|r| r.from);
    let follows = match p.storage {
        atlas_choices::annotations::Storage::Register { .. } => {
            "A definition decomp keeps in a register is split by decomp itself: a symbol from its \
             first-use address, declared and used from that value on. One it keeps in no register \
             is shown by its name by the display only, marked so on its tokens. Definitions given \
             one name are one variable."
        }
        atlas_choices::annotations::Storage::Stack { .. } => {
            "Its address is taken, so decomp keeps the slot as one variable: each range's name is \
             shown by the display only, on the tokens of the range's instructions, and declared \
             under the slot's. A union type serves it in decomp (ATL-46)."
        }
    };
    atlas_api::SplitPanel {
        local: local.clone(),
        variable: p.variable.clone(),
        definitions,
        ranges,
        taken: uses(&p.taken),
        unplaced: p.unplaced.clone(),
        why: p.why.clone(),
        follows: follows.into(),
        refused_here: match p.storage {
            atlas_choices::annotations::Storage::Stack { .. } => {
                let taken: Vec<String> = p
                    .taken
                    .iter()
                    .map(|u| format!("{} at {:#x}", u.what, u.at))
                    .collect();
                Some(crate::workbench::split::split_refused(&p.variable, &taken))
            }
            atlas_choices::annotations::Storage::Register { .. } => None,
        },
        source: form.map(|f| f.source.clone()),
        types: form.map(|f| f.types.clone()).unwrap_or_default(),
    }
}

/// A measured access to a range of the image's data, in atlas-api's words (ATL-55.9).
pub fn access(a: &crate::globals::Access) -> Access {
    Access {
        address: a.address,
        offset: a.offset,
        width: a.width,
        access: a.access.clone(),
        function: a.name.clone(),
        at: a.at,
        role: a.role.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_decomp::ghidra_facts::Member;

    fn described(name: &str, shape: Shape) -> Option<Described> {
        Some(Described {
            name: name.into(),
            shape,
            from: format!("{name}'s source"),
            source: atlas_choices::described::Source::Annotations,
        })
    }

    /// The types `lookup` knows: a structure, a chain of typedefs down to a core type, and a loop.
    fn lookup(name: &str) -> Result<Option<Described>, String> {
        Ok(match name {
            "timespec" => described(
                "timespec",
                Shape::Structure {
                    size: 16,
                    members: vec![Member {
                        name: "tv_nsec".into(),
                        offset: 8,
                        size: 8,
                        ty: "int64_t".into(),
                        spelled: Some("long".into()),
                    }],
                },
            ),
            "clockid_t" => described(
                "clockid_t",
                Shape::Typedef {
                    to: "int32_t".into(),
                },
            ),
            "int32_t" => described("int32_t", Shape::Typedef { to: "int4".into() }),
            "int4" => described("int4", Shape::Core { size: Some(4) }),
            "a" => described("a", Shape::Typedef { to: "b".into() }),
            "b" => described("b", Shape::Typedef { to: "a".into() }),
            _ => None,
        })
    }

    /// ATL-23: a structure's card lists its fields, each type a link; a typedef's follows its chain
    /// to the base type and its size; a loop ends. The control: a name nothing describes says so,
    /// with no size and no field.
    /// The type a card's typedef leads to (atlas-choices, below the API) is the type a click
    /// opens (atlas-api, above it): one rule written twice, held equal here. The control: a
    /// spelling each names differently would fail it.
    /// A form's type: an array's element and count, a pointer to an array whole. The control:
    /// a scalar has no count.
    #[test]
    fn a_pointer_to_an_array_is_no_array() {
        assert_eq!(("undefined1".into(), Some(16)), array_of("undefined1 [16]"));
        assert_eq!(
            ("xunknown1 (*) [16]".into(), None),
            array_of("xunknown1 (*) [16]")
        );
        assert_eq!(("uint8".into(), None), array_of(" uint8 "));
    }

    #[test]
    fn a_cards_next_type_is_the_type_a_click_opens() {
        for ty in [
            "int",
            "struct stat *",
            "const char *",
            "uint1 [4]",
            "enum clock_ids",
            "void",
            "void *",
            "",
            "  timespec  ",
            "volatile union u",
        ] {
            assert_eq!(type_link(ty), atlas_choices::described::named(ty), "{ty:?}");
        }
        assert_ne!(type_link("struct stat"), Some("struct stat".to_string()));
    }

    /// atl-107.71: the windows, which hold no parser, put a name where the one parser puts it. The
    /// control: beside the type, where a name of any other type goes, is another place.
    #[test]
    fn a_name_stands_where_the_reader_of_function_pointers_puts_it() {
        for ty in [
            "void *(*)(void *)",
            "void (**)(int)",
            "void (* const)(int)",
            "void *( * )(void *)",
            "void (* const )(int)",
            "void (*(*)(Before[2]))(struct Before **)",
            "int32_t (*)(int32_t (*)(void), ...)",
        ] {
            let read = atlas_choices::described::FunctionPointer::read(ty).unwrap();
            assert_eq!(read.declare("name"), atlas_api::declared(ty, "name"));
            assert_ne!(format!("{ty} name"), atlas_api::declared(ty, "name"));
            assert_eq!(None, type_link(ty));
            assert_eq!(None, atlas_choices::described::named(ty));
        }
        assert_eq!(
            "const char *name",
            atlas_api::declared("const char *", "name")
        );
        assert_eq!("int name", atlas_api::declared("int", "name"));
        assert_eq!(
            "xunknown1 (*name) [32]",
            atlas_api::declared("xunknown1 (*) [32]", "name")
        );
        let f = atlas_api::InternalPrototype {
            returns: "void (*)(int)".into(),
            params: vec![atlas_api::Param {
                name: "start".into(),
                ty: "void *(*)(void *)".into(),
            }],
        };
        assert_eq!(
            prototype_of(&f).unwrap().unwrap().declared("f"),
            f.declared("f")
        );
        assert_eq!("void (*f(void *(*start)(void *)))(int)", f.declared("f"));
    }

    #[test]
    fn a_type_card_says_what_decomp_is_told_and_nothing_else() {
        let s = type_card("timespec", lookup).expect("a card");
        assert_eq!(TypeShape::Structure, s.shape);
        assert_eq!(Some(16), s.size);
        let f = s.field(8, "tv_nsec").expect("the field");
        assert_eq!(
            ("int64_t", Some("long"), Some("int64_t")),
            (f.ty.as_str(), f.spelled.as_deref(), f.link.as_deref())
        );
        assert_eq!("timespec's source", s.from);

        let c = type_card("clockid_t", lookup).expect("a card");
        assert_eq!(TypeShape::Typedef, c.shape);
        let chain: Vec<(&str, &str)> = c
            .chain
            .iter()
            .map(|s| (s.name.as_str(), s.to.as_str()))
            .collect();
        assert_eq!(vec![("clockid_t", "int32_t"), ("int32_t", "int4")], chain);
        assert_eq!((Some("int4"), Some(4)), (c.base.as_deref(), c.size));

        let l = type_card("a", lookup).expect("a card");
        assert!(l.chain.len() <= 3, "{:?}", l.chain);

        let u = type_card("timeval", lookup).expect("a card");
        assert_eq!(TypeShape::Unknown, u.shape);
        assert_eq!((None, true), (u.size, u.fields.is_empty()));
        assert_eq!(undescribed("timeval"), u.from);
    }
}
