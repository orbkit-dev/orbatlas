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
    let symbols = ghidra_image::symbols(image, naming);
    let mut out = Facts::default();
    // ps4-abi ABI-166: C's fixed-width and size typedefs first, so every type names one by its name.
    out.commands.extend(kept_typedefs());
    for d in kept_described() {
        out.described.insert(d.name.clone(), d);
    }

    // ps4-abi decision-41: every constant set names/ binds, an enum decomp knows before anything names it.
    let enums = Enums::of(libraries, libc.families);
    let mut structs = BTreeSet::new();
    let mut aligns = BTreeMap::new();
    let mut sizes = BTreeMap::new();
    for (name, (command, words)) in &enums.commands {
        out.commands.push(command.clone());
        out.enums.insert(name.clone(), words.clone());
        out.described.insert(
            name.clone(),
            Described {
                name: name.clone(),
                shape: Shape::Enum {
                    size: 4,
                    values: enums.values.get(name).cloned().unwrap_or_default(),
                },
                from: words.clone(),
            },
        );
        structs.insert(name.clone());
        aligns.insert(name.clone(), 4);
        sizes.insert(name.clone(), 4);
    }

    // Structures, in names/ order, each after those it holds.
    structure_lines(
        libraries,
        &enums,
        &mut out,
        &mut structs,
        &mut aligns,
        &mut sizes,
    );

    // Prototypes, for every function the XML names.
    let (nids_at, code, ambiguous) = addressed(image, written, &symbols);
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
    let mut carrier = Carrier::new(
        libc.types,
        (structs.clone(), aligns.clone(), sizes.clone()),
        symbols.values().cloned().collect(),
    );
    carrier.enums = enums;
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
            out.functions.insert(
                *at,
                Function {
                    name: name.clone(),
                    prototype: Prototype::Guess {
                        why: format!(
                            "{name} names several addresses, and decomp attaches a prototype by \
                             name, to one of them at most"
                        ),
                    },
                    noreturn: None,
                },
            );
            continue;
        }
        let nids = nids_of(at);
        // A names/ declaration first, then FreeBSD's through a proven wrapper, then libc's where
        // libc-report finds its page agrees (ps4-abi ABI-159), then ps4-abi decision-14's.
        let declared = declaration(libraries, &nids, naming, declarations);
        let wrapped = match &declared {
            Ok((_, From::Names | From::NamesPending)) => None,
            _ => wrapper(libraries, &nids, naming, name, &mut carrier),
        };
        let mut libc_or = |otherwise: String, sent: &mut BTreeSet<String>, out: &mut Facts| {
            let found = (libc_decls.get(at), unchecked.get(at));
            libc_prototype(found, name, &mut carrier, sent, out, otherwise)
        };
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
                    match prototype_line(&declaration, name, &structs, &carrier.enums) {
                        Ok((line, substituted)) => {
                            send(&mut sent, &mut out, [line.clone()]);
                            Prototype::Ours {
                                from,
                                line,
                                declaration,
                                substituted,
                            }
                        }
                        Err(why) => Prototype::Guess {
                            why: format!("{}'s declaration is not sent: {why}", from.word()),
                        },
                    }
                }
                Err(why) => libc_or(why, &mut sent, &mut out),
            },
        };
        out.functions.insert(
            *at,
            Function {
                name: name.clone(),
                prototype,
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

/// Every structure of `libraries`' names/, each after those it holds, as decomp's commands into
/// `out`; those it could not send, with why. `structs`, `aligns` and `sizes` gain each one sent.
pub(super) fn structure_lines(
    libraries: &[Library],
    enums: &Enums,
    out: &mut Facts,
    structs: &mut BTreeSet<String>,
    aligns: &mut BTreeMap<String, u64>,
    sizes: &mut BTreeMap<String, u64>,
) {
    let mut pending: Vec<(Value, &Value)> = libraries
        .iter()
        .flat_map(|l| {
            l.names
                .get("structures")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(move |e| (e.clone(), l.measured))
        })
        .map(|(e, m)| (enums.structure(&e), m))
        .collect();
    loop {
        let before = pending.len();
        let mut later = Vec::new();
        for (entry, measured) in pending {
            let name = entry["structure"].as_str().unwrap_or("").to_string();
            match structure_line(&entry, measured, structs, aligns, sizes) {
                Ok((line, align, size, members)) => {
                    let library = measured["library"].as_str().unwrap_or("?");
                    out.described.insert(
                        name.clone(),
                        Described {
                            name: name.clone(),
                            shape: Shape::Structure { size, members },
                            from: format!("names/{library}.yaml"),
                        },
                    );
                    out.commands.push(line.clone());
                    structs.insert(name.clone());
                    aligns.insert(name.clone(), align);
                    sizes.insert(name.clone(), size);
                    out.sized.insert(name.clone(), (align, size));
                    out.structures.insert(name, Ok(line));
                }
                Err(why) => {
                    out.structures.insert(name, Err(why));
                    later.push((entry, measured));
                }
            }
        }
        pending = later;
        if pending.is_empty() || pending.len() == before {
            break;
        }
    }
}

/// Each address's NIDs.
pub(super) type NidsAt = BTreeMap<u64, Vec<String>>;

/// An import from libc itself, by address: its page's declaration, unchecked, and its library.
pub(super) type Unchecked = BTreeMap<u64, (LibcDeclaration, String)>;

/// Each address's NIDs (its exports, PLT entries and synthetic import addresses), the addresses of
/// code, and the names at several addresses of code: decomp attaches a prototype, a noreturn and a
/// comment by name, so such a name reaches one of them at most.
pub(super) fn addressed(
    image: &Image,
    written: &BinaryImage,
    symbols: &BTreeMap<u64, String>,
) -> (NidsAt, BTreeSet<u64>, BTreeSet<String>) {
    let mut nids_at: BTreeMap<u64, Vec<String>> = image.exports().clone();
    for (entry, (nid, _)) in image.plt() {
        nids_at.entry(*entry).or_default().push(nid.clone());
    }
    for (i, import) in image.imports().iter().enumerate() {
        nids_at
            .entry(written.extern_base + 8 * i as u64)
            .or_default()
            .push(import.nid.clone());
    }
    // decomp attaches a prototype, a noreturn and a comment by name. A name at several addresses of
    // code reaches one of them at most, and a driver loads each by address, which drops it.
    let code: BTreeSet<u64> = image
        .exports()
        .keys()
        .copied()
        .chain(image.unexported_starts())
        .collect();
    let mut at_code: BTreeMap<&str, usize> = BTreeMap::new();
    for (at, name) in symbols {
        if code.contains(at) {
            *at_code.entry(name.as_str()).or_default() += 1;
        }
    }
    let ambiguous: BTreeSet<String> = at_code
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(name, _)| name.to_string())
        .collect();
    (nids_at, code, ambiguous)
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
/// comment every type then printed in the body.
pub(super) fn prototype_comments(
    out: &mut Facts,
    code: &BTreeSet<u64>,
    ambiguous: &BTreeSet<String>,
) {
    let mut comments = vec!["option commentinstruction warning off".to_string()];
    for (at, f) in &out.functions {
        if !code.contains(at) || ambiguous.contains(&f.name) {
            continue;
        }
        comments.push(format!("lo fu {}", f.name));
        comments.push(format!(
            "comment instruction r{at:#x} {}",
            f.prototype.said()
        ));
        // ps4-abi decision-41: each enum its prototype names, with the set it is and its source.
        for (enum_name, words) in &out.enums {
            let named = f.prototype.line().is_some_and(|l| {
                l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .any(|w| w == enum_name)
            });
            if named {
                comments.push(format!(
                    "comment instruction r{at:#x} values: {enum_name} is {words}"
                ));
            }
        }
        if let Some(why) = &f.noreturn {
            comments.push(format!("comment instruction r{at:#x} noreturn: {why}"));
        }
        if f.is_guess() {
            out.recoverable.insert(f.name.clone());
        }
    }
    comments.push("option commentinstruction warning on".into());
    out.commands.extend(comments);
}
