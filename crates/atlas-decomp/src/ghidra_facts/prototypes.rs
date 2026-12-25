// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Which prototype a function gets: a names/ declaration, a proven thin wrapper's FreeBSD row,
//! or libc's.

use super::*;

pub(super) fn hex(v: &Value) -> Option<u64> {
    v.as_str().and_then(address)
}

pub(super) use atlas_format::conventions::address;

pub(super) fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The declaration the first of `libraries` that has one gives one of `nids`, or why none does: the
/// first names/ says something of, whichever of the NIDs of one address it is (atl-107.56), else
/// the first. A later library's names/ describes its own function, not this image's.
pub(super) fn declaration(
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    declarations: &dyn Declarations,
) -> Result<(Declared, From), String> {
    declaration_by(libraries, nids, naming, declarations).map(|(d, from, _)| (d, from))
}

/// [`declaration`], with the NID it is of.
fn declaration_by<'n>(
    libraries: &[Library],
    nids: &'n [String],
    naming: &Naming,
    declarations: &dyn Declarations,
) -> Result<(Declared, From, &'n str), String> {
    let mut why = Vec::new();
    for lib in libraries {
        let mut first = None;
        for nid in nids {
            match declaration_of(lib, nid, naming, declarations) {
                Some(Ok((d, from))) if from != From::Measured && says(&d) => {
                    return Ok((d, from, nid))
                }
                Some(Ok((d, from))) => first = first.or(Some((d, from, nid.as_str()))),
                Some(Err(e)) => why.push(e),
                None => {}
            }
        }
        if let Some(first) = first {
            return Ok(first);
        }
    }
    Err(match why.first() {
        Some(w) => one_line(w),
        None => "no names entry and no measurement".into(),
    })
}

/// Whether `d` gives a return type or a list of parameters.
fn says(d: &Declared) -> bool {
    d.signature
        .as_ref()
        .is_some_and(|s| s.params.is_some() || !s.returns.trim().is_empty())
}

/// What `lib` declares of `nid` itself; `None` where it neither names nor measures it.
fn declaration_of(
    lib: &Library,
    nid: &str,
    naming: &Naming,
    declarations: &dyn Declarations,
) -> Option<Result<(Declared, From), String>> {
    let named = lib
        .names
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .any(|e| {
            e["function"]
                .as_str()
                .is_some_and(|n| atlas_shared::nid(n) == *nid)
        });
    if !named && lib.measured["functions"].get(nid).is_none() {
        return None;
    }
    let known = naming.name(nid);
    let declared = declarations.declaration(lib, nid, known.as_deref());
    Some(declared.map(|(d, pending)| {
        let from = match (named, pending) {
            (true, true) => From::NamesPending,
            (true, false) => From::Names,
            _ => From::Measured,
        };
        (d, from)
    }))
}

/// The prototypes names/ gives the other NIDs of an address told `told`, each by the first of
/// `libraries` that declares it, where they differ: decomp knows one function there, so none of them
/// reaches it (atl-107.56). One is the same where it says what `told` does or what names/ says
/// under the NID told, before a measurement filled it in ([`measured_beneath`]).
pub(super) fn outranked(
    told: &Declared,
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    declarations: &dyn Declarations,
) -> Vec<Declared> {
    let Ok((chosen, _, of)) = declaration_by(libraries, nids, naming, declarations) else {
        return Vec::new();
    };
    nids.iter()
        .filter(|nid| *nid != of)
        .filter_map(|nid| {
            let nid = std::slice::from_ref(nid);
            declaration(libraries, nid, naming, declarations).ok()
        })
        .filter(|(d, from)| {
            *from != From::Measured
                && says(d)
                && d.signature != told.signature
                && d.signature != chosen.signature
        })
        .map(|(d, _)| d)
        .collect()
}

/// FreeBSD's row for syscall `nr` and where it is (`<label>: sys/kern/syscalls.master:<line>`), from
/// the first pinned table that has it, unless the number is one Sony reused or added.
pub(super) fn freebsd_row<'a>(
    naming: &'a Naming,
    nr: u64,
) -> Option<(&'a Syscall, String, &'a str)> {
    let (_, reused) = naming.syscall(nr);
    if reused.is_some() {
        return None;
    }
    naming.syscalls.iter().find_map(|(label, t)| {
        t.get(&nr).map(|s| {
            (
                s,
                format!("{label}: sys/kern/syscalls.master:{}", s.line),
                label.as_str(),
            )
        })
    })
}

/// A syscalls.master prototype read into its return type and its parameters, as FreeBSD spells
/// them.
pub(super) fn row_pieces(prototype: &str) -> Option<(String, Vec<Param>)> {
    let open = prototype.find('(')?;
    let close = prototype.rfind(')')?;
    let head = split_param(&prototype[..open]);
    head.name.as_ref()?;
    let inner = prototype[open + 1..close].trim();
    let mut params = Vec::new();
    if inner != "void" && !inner.is_empty() {
        for p in inner.split(',') {
            let p = split_param(p);
            params.push((p.ty, p.name));
        }
    }
    Some((head.ty, params))
}

/// FreeBSD's prototype for the first of `nids` whose measurement is a thin wrapper (ps4-abi ABI-5 verdict
/// `true`), under `name`, the name decomp knows it by; `None` where none is, and the error where one
/// is but the prototype cannot be sent.
pub(super) fn wrapper(
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    name: &str,
    carrier: &mut Carrier,
) -> Option<Result<(Prototype, Vec<String>), String>> {
    let (nid, record, verdict) = nids.iter().find_map(|nid| {
        libraries.iter().find_map(|lib| {
            let record = lib.measured["functions"].get(nid)?;
            let verdict = model::read::<Wrapper>(&record["wrapper"])?;
            (verdict.value == Some(true)).then_some((nid, record, verdict))
        })
    })?;
    let Some(nr) = verdict.syscall.flatten() else {
        return Some(Err(format!(
            "{nid} is a thin wrapper whose verdict names no syscall"
        )));
    };
    let Some((row, source, tree)) = freebsd_row(naming, nr) else {
        return Some(Err(format!(
            "a thin wrapper of syscall {nr}, which no pinned table prototypes as FreeBSD's"
        )));
    };
    if !names::is_c_identifier(name) {
        return Some(Err(format!(
            "a thin wrapper of syscall {nr}, but decomp knows it as {name}, which its C parser \
             cannot read"
        )));
    }
    let Some((returns, params)) = row_pieces(&row.prototype) else {
        return Some(Err(format!("`{}` could not be read", row.prototype)));
    };
    // ps4-abi ABI-159: its types carried as libc's are, one path; a type with none is a register's.
    let params = carrier.enums.params(name, &params);
    let (line, types, _) = match carrier.line(tree, name, &returns, &params, false, true) {
        Ok(done) => done,
        Err(why) => return Some(Err(why)),
    };
    let floor = model::read::<Floor>(&record["arity"]["floor"]);
    let corroborated_by = floor
        .iter()
        .flat_map(|f| &f.kernel_table)
        .flat_map(|t| &t.syscalls)
        .find(|s| s.nr == nr)
        .and_then(|s| s.corroborated_by.clone().flatten())
        .map(|by| naming.function(&by));
    Some(Ok((
        Prototype::Wrapper {
            nr,
            line,
            source,
            corroborated_by,
        },
        types,
    )))
}

/// `declared` as decomp is told it: a names/ declaration that leaves its arguments unspecified,
/// `sceFoo()`, says nothing of them, so the measurement's declaration (decision-14) gives them,
/// found by the one path that found it before the function was named, under names/'s return
/// where names/ declares one ([`From::NamedMeasured`]). A list names/ specifies is names/'s alone,
/// and any other `declared` is as it is. Where the measurement declares nothing either, a names/
/// entry with a return keeps its own declaration, and one with only a name is as unnamed.
pub(super) fn measured_beneath(
    declared: Result<(Declared, From), String>,
    libraries: &[Library],
    nids: &[String],
    naming: &Naming,
    declarations: &dyn Declarations,
) -> Result<(Declared, From), String> {
    let returns = match &declared {
        Ok((named, From::Names | From::NamesPending)) => match &named.signature {
            Some(s) if s.params.is_none() => s.returns.trim().to_string(),
            _ => return declared,
        },
        _ => return declared,
    };
    let none = serde_json::Map::new();
    let unnamed: Vec<Library> = libraries
        .iter()
        .map(|l| Library {
            measured: l.measured,
            names: &none,
        })
        .collect();
    match declaration(&unnamed, nids, naming, declarations) {
        Ok((measured, From::Measured)) => {
            let Some(mut signature) = measured.signature else {
                return declared;
            };
            let text = if returns.is_empty() {
                measured.text
            } else {
                let rest = measured
                    .text
                    .strip_prefix(signature.returns.as_str())
                    .unwrap_or(&measured.text)
                    .trim_start();
                signature.returns = returns.clone();
                format!("{returns} {rest}")
            };
            Ok((
                Declared {
                    text,
                    signature: Some(signature),
                },
                From::NamedMeasured {
                    returns: !returns.is_empty(),
                },
            ))
        }
        Err(why) if returns.is_empty() => Err(why),
        _ => declared,
    }
}
