// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The facts: every command that tells decomp what is known about an image.

use super::*;

/// The commands that tell decomp what we know about `image`, written as `written` by
/// [`atlas_image::ghidra_image::binary_image`] under `naming`, from `libraries`: the image's own
/// first, then those it imports from, each declaration as `declarations` gives it, each constant
/// set's family read from `families`. No libc declaration is given: [`facts_with`] gives them.
pub fn facts(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    declarations: &dyn Declarations,
    families: &dyn Families,
) -> Facts {
    facts_with(
        image,
        naming,
        libraries,
        written,
        declarations,
        &Libc {
            pages: None,
            types: &NoHeaders,
            families,
        },
    )
}

/// As [`facts`], with libc's declaration of each function linked by libc whose page libc-report
/// finds agrees (ps4-abi ABI-159), after names/ and a proven thin wrapper's.
pub fn facts_with(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    declarations: &dyn Declarations,
    libc: &Libc,
) -> Facts {
    facts_annotated(
        image,
        naming,
        libraries,
        written,
        declarations,
        libc,
        &atlas_choices::annotations::Annotations::default(),
    )
}

/// As [`facts_with`], with a person's prototypes and structure types from `annotations`, from
/// the image's annotations/ (ATL-39, decision-38): what decomp is told of it, as of an export by
/// its names/ declaration, so its own C and its callers' show its parameters' names and types.
pub fn facts_annotated(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    declarations: &dyn Declarations,
    libc: &Libc,
    annotations: &atlas_choices::annotations::Annotations,
) -> Facts {
    let symbols = written_names(image, naming, written);
    let mut out = Facts::default();
    // ps4-abi ABI-166: C's fixed-width and size typedefs first, so every type names one by its name;
    // ps4-abi decision-41: every constant set names/ binds, an enum decomp knows before anything
    // names it; then the structures, in names/ order, each after those it holds. One path with
    // the site's type pages (ATL-35).
    let image_names = told_names(annotations);
    let own = image_names.values().map(String::as_str).collect();
    let told = Told::of_image(libraries, libc.families, &own);
    out.commands.extend(told.commands.iter().cloned());
    out.described = told.described.clone();
    out.enums = told
        .enums
        .commands
        .iter()
        .map(|(name, (_, words))| (name.clone(), words.clone()))
        .collect();
    for (name, values) in &told.enums.values {
        if !told.enums.flags.contains(name) {
            for (member, value) in values {
                out.unflagged.insert(member.clone(), (name.clone(), *value));
            }
        }
    }
    out.structures = told.structures.clone();
    out.sized = told.sized.clone();
    out.opaque = told.opaque.clone();
    // Image types are laid before function commands by the decompiler session, including
    // types introduced later in the same edit batch. Recognize only layouts we can send.
    let mut structs = told.structs.clone();
    for structure in &annotations.structures {
        if image_structure_command(structure, &image_names, &out).is_ok() {
            structs.insert(image_names[&structure.name].clone());
        }
    }

    // Prototypes, for every function the XML names.
    let Addressed {
        nids_at,
        code,
        ambiguous,
        elsewhere,
    } = addressed(image, written, &symbols, libraries);
    let mut sent = BTreeSet::new();
    // libc's declarations, and every type they name resolved in one reading of each tree's headers.
    let nids_of = |at: &u64| -> Vec<String> {
        nids_at
            .get(at)
            .into_iter()
            .flatten()
            .flat_map(|n| {
                // tiny.c's imports keep their plain names; a console image's are NIDs.
                let hashed = atlas_shared::nid(n);
                [n.clone(), hashed]
            })
            .collect()
    };
    let (libc_decls, unchecked) =
        libc_declarations(image, written, libraries, naming, &symbols, libc, &nids_of);
    let mut carrier = told.carrier(libc.types, symbols.values().cloned().collect());
    let checked = libc_decls.values().filter_map(LibcDeclared::agreed);
    for d in checked.chain(unchecked.values().map(|(d, _)| d)) {
        let spellings: Vec<&str> = d
            .returns
            .iter()
            .map(String::as_str)
            .chain(d.params.iter().map(|(ty, _)| ty.as_str()))
            .collect();
        carrier.prefetch(&d.tree, spellings);
    }
    for (at, name) in &symbols {
        if ambiguous.contains(name) {
            let why = format!(
                "{name} names several addresses, and decomp attaches a prototype by name, to one \
                 of them at most"
            );
            if let Ok((d, From::Names | From::NamesPending)) =
                declaration(libraries, &nids_of(at), naming, declarations)
            {
                out.unsent.insert(*at, vec![unsent(&d, &why)]);
            }
            out.functions.insert(
                *at,
                Function {
                    name: name.clone(),
                    prototype: Prototype::Guess { why },
                    chosen: None,
                    noreturn: None,
                },
            );
            continue;
        }
        // ATL-39: an unexported function a person gave a prototype in annotations/.
        if let Some(p) = annotations
            .prototypes
            .get(at)
            .filter(|_| !image.exports().contains_key(at))
        {
            let (prototype, chosen) = annotated_prototype(
                p,
                name,
                (&structs, &image_names),
                (&mut carrier, naming),
                &mut sent,
                &mut out,
            );
            match &prototype {
                Prototype::Guess { why } => {
                    let said = format!("the prototype `{}`: {why}", one_line(&p.declared(name)));
                    out.unsent.insert(*at, vec![said]);
                }
                _ => untold_types(&mut out, *at, chosen.as_ref()),
            }
            out.functions.insert(
                *at,
                Function {
                    name: name.clone(),
                    prototype,
                    chosen,
                    noreturn: None,
                },
            );
            continue;
        }
        let nids = nids_of(at);
        // A names/ declaration first (measured/ beneath it where it leaves the arguments
        // unspecified), then FreeBSD's through a proven wrapper, then libc's where
        // libc-report finds its page agrees (ps4-abi ABI-159), then ps4-abi decision-14's.
        let declared = declaration(libraries, &nids, naming, declarations);
        let declared = measured_beneath(declared, libraries, &nids, naming, declarations);
        let wrapped = match &declared {
            Ok((_, From::Names | From::NamesPending | From::NamedMeasured { returns: true })) => {
                None
            }
            _ => wrapper(libraries, &nids, naming, name, &mut carrier),
        };
        let mut libc_or = |otherwise: String, sent: &mut BTreeSet<String>, out: &mut Facts| {
            let found = (libc_decls.get(at), unchecked.get(at));
            libc_prototype(found, name, &mut carrier, sent, out, otherwise)
        };
        let mut chosen = None;
        let prototype = match (wrapped, declared) {
            (Some(Ok((p, types))), _) => {
                send(&mut sent, &mut out, types);
                if let Prototype::Wrapper { line, .. } = &p {
                    send(&mut sent, &mut out, [line.clone()]);
                }
                p
            }
            (Some(Err(why)), Err(_)) => libc_or(why, &mut sent, &mut out),
            (_, declared) => match declared {
                Ok((declaration, from)) => {
                    let resolved =
                        resolve_prototype(&declaration, name, &structs, &mut carrier, naming);
                    let said = declaration.clone();
                    let (prototype, mapping) =
                        chosen_prototype(declaration, from, resolved, &mut sent, &mut out);
                    if from != From::Measured {
                        match &prototype {
                            Prototype::Guess { why } => {
                                out.unsent.insert(*at, vec![unsent(&said, why)]);
                            }
                            _ => untold_types(&mut out, *at, mapping.as_ref()),
                        }
                        let others = outranked(&said, libraries, &nids, naming, declarations);
                        let why = format!(
                            "the function has several names, and decomp is told `{}`, another's",
                            one_line(&said.text)
                        );
                        for other in &others {
                            out.unsent.entry(*at).or_default().push(unsent(other, &why));
                        }
                    }
                    chosen = mapping;
                    prototype
                }
                // atl-107.56: another library's export of a NID described at another address.
                Err(_) if nids.is_empty() && elsewhere.contains_key(at) => Prototype::Guess {
                    why: elsewhere[at].clone(),
                },
                // ATL-39: a start the image does not export has no NID to declare it by: a
                // person's prototype in annotations/ is what tells decomp of it.
                Err(_) if nids.is_empty() && image.unexported(*at).is_some() => Prototype::Guess {
                    why: "not exported: annotations/ gives it no prototype yet".into(),
                },
                Err(why) => libc_or(why, &mut sent, &mut out),
            },
        };
        out.functions.insert(
            *at,
            Function {
                name: name.clone(),
                prototype,
                chosen,
                noreturn: None,
            },
        );
    }

    // ATL-27: how a constant passed to each parameter reads, display only.
    let disagree: BTreeSet<u64> = libc_decls
        .iter()
        .filter(|(_, d)| matches!(d, LibcDeclared::Disagrees { .. }))
        .map(|(at, _)| *at)
        .collect();
    out.readings = readings(&out, libraries, libc.families, libc.pages, &disagree);
    // ATL-28: what the relocations write into the image's data, as decomp is given it.
    out.relocated = crate::cells::relocated(image, written);

    out.types = carrier.names();
    for (name, d) in carrier.described.clone() {
        out.described.entry(name).or_insert(d);
    }
    syscalls(image, naming, libraries, written, &mut out);
    noreturn(image, libraries, &nids_at, &ambiguous, &mut out);

    prototype_comments(&mut out, &code, &ambiguous);
    out
}

/// A person's prototype of an unexported function (annotations/, ATL-39), as decomp is told a
/// names/ declaration, under `name`, the name decomp knows it by; Ghidra's guess where it cannot
/// be sent, saying why.
fn annotated_prototype(
    p: &Annotated,
    name: &str,
    (structs, image_names): (&BTreeSet<String>, &BTreeMap<String, String>),
    (carrier, naming): (&mut Carrier<'_>, &Naming<'_>),
    sent: &mut BTreeSet<String>,
    out: &mut Facts,
) -> (Prototype, Option<ChosenPrototype>) {
    let declaration = Declared {
        text: p.declared(name),
        signature: Some(Signature {
            returns: p.returns.clone(),
            params: Some(
                p.params
                    .iter()
                    .map(|(ty, n)| (ty.clone(), Some(n.clone())))
                    .collect(),
            ),
            variadic: false,
        }),
    };
    // Keep the source declaration for provenance; only the command uses decomp's type names.
    let mut mapped = declaration.clone();
    if let Some(signature) = &mut mapped.signature {
        signature.returns = told_spelling(&signature.returns, image_names);
        for (ty, _) in signature.params.iter_mut().flatten() {
            *ty = told_spelling(ty, image_names);
        }
    }
    let resolved = resolve_prototype(&mapped, name, structs, carrier, naming);
    chosen_prototype(declaration, From::Annotations, resolved, sent, out)
}

/// Keep a choice's mapping even when unspecified arity prevents sending its command.
fn chosen_prototype(
    declaration: Declared,
    from: From,
    resolved: Result<(ResolvedPrototype, Vec<String>), String>,
    sent: &mut BTreeSet<String>,
    out: &mut Facts,
) -> (Prototype, Option<ChosenPrototype>) {
    let guess = |why| Prototype::Guess {
        why: match from {
            From::Annotations => format!("annotations/'s prototype is not sent: {why}"),
            _ => format!("{}'s declaration is not sent: {why}", from.word()),
        },
    };
    match resolved {
        Ok((resolved, commands)) => {
            let chosen = declaration
                .signature
                .clone()
                .map(|signature| ChosenPrototype {
                    signature,
                    types: resolved.types,
                });
            let prototype = match resolved.line {
                Ok(line) => {
                    send(sent, out, commands);
                    send(sent, out, [line.clone()]);
                    Prototype::Ours {
                        from,
                        line,
                        declaration,
                        substituted: resolved.substituted,
                    }
                }
                Err(why) => guess(why),
            };
            (prototype, chosen)
        }
        Err(why) => (guess(why), None),
    }
}

/// What [`Facts::unsent`] says of `declaration`, not sent for `why`.
fn unsent(declaration: &Declared, why: &str) -> String {
    format!("the prototype `{}`: {why}", one_line(&declaration.text))
}

/// Each type of the prototype `chosen` at `at` that decomp was given in another form, since nothing
/// it is told lays it out, and each parameter's name that is no C identifier, into `out`'s
/// [`Facts::unsent`].
fn untold_types(out: &mut Facts, at: u64, chosen: Option<&ChosenPrototype>) {
    let Some(ChosenPrototype { signature, types }) = chosen else {
        return;
    };
    let named = signature.params.iter().flatten().map(|(_, n)| n.as_deref());
    let params = named.zip(&types.params).enumerate().map(|(i, (name, m))| {
        let name = name.map_or_else(|| format!("argument {}", i + 1), str::to_string);
        (name, m)
    });
    let misnamed = signature.params.iter().flatten().enumerate();
    let misnamed = misnamed.filter_map(|(i, (_, name))| {
        let name = name.as_deref().filter(|n| !names::is_c_identifier(n))?;
        let i = i + 1;
        Some(format!(
            "the name of argument {i} in the prototype: {name:?} is not a C identifier"
        ))
    });
    let untold: Vec<String> = std::iter::once(("the return".to_string(), &types.returns))
        .chain(params)
        .filter_map(|(what, m)| {
            let unknown = m.unknown.as_ref()?;
            let as_told = m.substituted.as_ref()?;
            // A function pointer whose types are all known is told in decomp's form for one.
            Some(if as_told.starts_with(&format!("{unknown} → ")) {
                format!(
                    "the type of {what} in the prototype: {as_told}, as decomp knows no such type"
                )
            } else {
                format!(
                    "the type of {what} in the prototype: {as_told}, as decomp knows no type \
                     `{unknown}` its signature names"
                )
            })
        })
        .chain(misnamed)
        .collect();
    if !untold.is_empty() {
        out.unsent.entry(at).or_default().extend(untold);
    }
}

/// Each of `commands` into `out` in order, once: a command sent already is not sent again.
fn send(sent: &mut BTreeSet<String>, out: &mut Facts, commands: impl IntoIterator<Item = String>) {
    for c in commands {
        if sent.insert(c.clone()) {
            out.commands.push(c);
        }
    }
}

/// The prototype libc gives `name`, from its declaration libc-report checked (`found.0`) or, with
/// none, FreeBSD's page's unchecked one (`found.1`), each line and type it names sent into `out`;
/// with neither, a guess, `otherwise`.
fn libc_prototype(
    found: (Option<&LibcDeclared>, Option<&(LibcDeclaration, String)>),
    name: &str,
    carrier: &mut Carrier,
    sent: &mut BTreeSet<String>,
    out: &mut Facts,
    otherwise: String,
) -> Prototype {
    match found {
        (Some(LibcDeclared::Agrees(d)), _) => match libc_line(d, name, carrier) {
            Ok((line, types, substituted)) => {
                send(sent, out, types.iter().cloned());
                send(sent, out, [line.clone()]);
                Prototype::Libc {
                    line,
                    declaration: d.clone(),
                    types,
                    substituted,
                }
            }
            Err(why) => Prototype::Guess {
                why: format!("libc's declaration is not sent: {why}"),
            },
        },
        (Some(LibcDeclared::Disagrees { tree, page, .. }), _) => Prototype::Guess {
            why: format!(
                "linked by libc, and libc-report finds {tree} {page} disagrees with the \
                 measurement: nothing is declared (decision-17)"
            ),
        },
        (None, Some((d, library))) => match libc_line(d, name, carrier) {
            Ok((line, types, substituted)) => {
                send(sent, out, types.iter().cloned());
                send(sent, out, [line.clone()]);
                Prototype::LibcUnchecked {
                    line,
                    declaration: d.clone(),
                    library: library.clone(),
                    types,
                    substituted,
                }
            }
            Err(why) => Prototype::Guess {
                why: format!("FreeBSD's page's declaration is not sent: {why}"),
            },
        },
        (None, None) => Prototype::Guess { why: otherwise },
    }
}

/// Each address's NIDs.
pub(super) type NidsAt = BTreeMap<u64, Vec<String>>;

/// An import from libc itself, by address: its page's declaration, unchecked, and its library.
pub(super) type Unchecked = BTreeMap<u64, (LibcDeclaration, String)>;

/// What [`addressed`] says of an image's addresses.
pub(super) struct Addressed {
    /// Each address's NIDs: its exports, PLT entries and synthetic import addresses. An export of a
    /// NID described at another address ([`described_at`]) is not among them.
    pub(super) nids_at: NidsAt,
    /// The addresses of code.
    pub(super) code: BTreeSet<u64>,
    /// The names at several addresses of code: decomp attaches a prototype, a noreturn and a comment
    /// by name, so such a name reaches one of them at most. None once [`distinct_names`] wrote the
    /// image.
    pub(super) ambiguous: BTreeSet<String>,
    /// Each export of a NID described at another address: why nothing describes this one.
    pub(super) elsewhere: BTreeMap<u64, String>,
}

/// `image`'s addresses, by what names/ and measured/ of `libraries` describe there.
pub(super) fn addressed(
    image: &Image,
    written: &BinaryImage,
    symbols: &BTreeMap<u64, String>,
    libraries: &[Library],
) -> Addressed {
    let mut nids_at: NidsAt = image.exports().clone();
    let code = code(image);
    let ambiguous: BTreeSet<String> = shared_names(symbols, &code).into_keys().collect();
    let described = described_at(image, libraries);
    let mut elsewhere = BTreeMap::new();
    for (at, nids) in &mut nids_at {
        // A name still shared is refused for that reason, whichever function it is.
        if symbols.get(at).is_some_and(|n| ambiguous.contains(n)) {
            continue;
        }
        nids.retain(|nid| match described.get(nid) {
            Some(home) if home != at => {
                elsewhere.insert(
                    *at,
                    format!(
                        "the image exports {nid} at {home:#x} too, and names/ and measured/ \
                         describe the function there, not this one"
                    ),
                );
                false
            }
            _ => true,
        });
    }
    for (entry, (nid, _)) in image.plt() {
        nids_at.entry(*entry).or_default().push(nid.clone());
    }
    for (i, import) in image.imports().iter().enumerate() {
        nids_at
            .entry(written.extern_base + 8 * i as u64)
            .or_default()
            .push(import.nid.clone());
    }
    Addressed {
        nids_at,
        code,
        ambiguous,
        elsewhere,
    }
}

/// libc's declaration of each symbol linked by libc whose page libc-report finds agrees (ps4-abi ABI-159),
/// and the page's declaration, unchecked, of an import from libc itself, which nothing measures,
/// where ps4libdoc's name hashes to the import's NID (ps4-abi ABI-162, decision-8).
pub(super) fn libc_declarations(
    image: &Image,
    written: &BinaryImage,
    libraries: &[Library],
    naming: &Naming,
    symbols: &BTreeMap<u64, String>,
    libc: &Libc,
    nids_of: &dyn Fn(&u64) -> Vec<String>,
) -> (BTreeMap<u64, LibcDeclared>, Unchecked) {
    let mut libc_decls: BTreeMap<u64, LibcDeclared> = BTreeMap::new();
    if let Some(pages) = libc.pages {
        for (at, name) in symbols {
            if let Some(d) = libc_of(libraries, &nids_of(at), naming, name, pages) {
                libc_decls.insert(*at, d);
            }
        }
    }
    // ps4-abi ABI-162: an import from libc itself, which nothing measures: its page's declaration, unchecked,
    // where ps4libdoc's name hashes to the import's NID (ps4-abi decision-8).
    let mut unchecked: BTreeMap<u64, (LibcDeclaration, String)> = BTreeMap::new();
    if let Some(pages) = libc.pages {
        let mut imported: Vec<(u64, &String, &Option<String>)> = image
            .plt()
            .iter()
            .map(|(at, (nid, library))| (*at, nid, library))
            .collect();
        for (i, import) in image.imports().iter().enumerate() {
            imported.push((
                written.extern_base + 8 * i as u64,
                &import.nid,
                &import.library,
            ));
        }
        for (at, nid, library) in imported {
            let Some(library) = library.as_deref() else {
                continue;
            };
            if libc_decls.contains_key(&at) {
                continue;
            }
            let Some(name) = naming.name(nid).filter(|n| atlas_shared::nid(n) == *nid) else {
                continue;
            };
            if let Some(d) = pages.unchecked(library, &name) {
                unchecked.insert(at, (d, library.to_string()));
            }
        }
    }
    (libc_decls, unchecked)
}

/// Say in the printed C which prototypes are ours, for every function with code whose name is its
/// own. They are written without the `warning` type: decomp deletes a function's warning comments
/// whenever its analysis restarts, as it does in unlink's (ps4-abi ABI-131), and a comment command gives a
/// comment every type then printed in the body. A session sends each function's when it is first
/// read, not when the image is loaded ([`crate::decomp::Decompiler`]).
pub(super) fn prototype_comments(
    out: &mut Facts,
    code: &BTreeSet<u64>,
    ambiguous: &BTreeSet<String>,
) {
    // The comment is the rest of its command's line, whatever it holds: a page's words, a person's
    // source, a type as it is spelled (atl-107.75).
    let comment = |at: &u64, text: &str| {
        let text = crate::decomp::on_one_line(text);
        format!("comment instruction r{at:#x} {text}")
    };
    let mut comments = vec![crate::decomp::COMMENTS_OPEN.to_string()];
    for (at, f) in &out.functions {
        if !code.contains(at) || ambiguous.contains(&f.name) {
            continue;
        }
        comments.push(format!("lo fu {}", f.name));
        comments.push(comment(at, &f.prototype.said()));
        // ps4-abi decision-41: each enum its prototype names, with the set it is and its source.
        for (enum_name, words) in &out.enums {
            let named = f.prototype.line().is_some_and(|l| {
                l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .any(|w| w == enum_name)
            });
            if named {
                comments.push(comment(at, &format!("values: {enum_name} is {words}")));
            }
        }
        // atl-107.56: what of a person's prototype is not applied. A guess has said its own.
        let unsent = out.unsent.get(at).into_iter().flatten();
        for u in unsent.skip(usize::from(f.is_guess())) {
            comments.push(comment(at, &format!("not applied: {u}")));
        }
        if let Some(why) = &f.noreturn {
            comments.push(comment(at, &format!("noreturn: {why}")));
        }
        if f.is_guess() {
            out.recoverable.insert(f.name.clone());
        }
    }
    comments.push(crate::decomp::COMMENTS_CLOSE.into());
    out.commands.extend(comments);
}
