// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-56.1: a function's manual page and header block, each generated for that function alone by
//! the code that writes its library's ([`manuals::function_manual`],
//! [`atlas_generate::generate::function_block`]), are byte for byte that function's part of what
//! the generator writes from the whole reference (man/ and include/, made once per run by
//! support::root), for every function the reference declares: rules over orbdata's HEAD
//! (decision-22), naming no entry of it. The control, the doc of the first entry a names file
//! declares planted otherwise, is caught by both.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_generate::manuals::{self, Read};

fn root() -> &'static Path {
    support::root()
}

/// FreeBSD's pinned trees and external/freebsd-man, once, as the outputs read them.
fn docs() -> &'static atlas_external::freebsd_doc::Docs {
    static DOCS: OnceLock<atlas_external::freebsd_doc::Docs> = OnceLock::new();
    DOCS.get_or_init(|| {
        atlas_external::freebsd_doc::Docs::load(
            &support::pinned().trees,
            &root().join(atlas_external::freebsd_doc::DIR),
        )
        .expect("the pinned trees and external/freebsd-man")
    })
}

fn external() -> PathBuf {
    root().join("external/ps4libdoc")
}

/// Every library of the reference, each read as its pages and headers are generated from it.
fn reads() -> &'static Vec<Read> {
    static READS: OnceLock<Vec<Read>> = OnceLock::new();
    READS.get_or_init(|| {
        let roots = atlas_generate::roots::of_platform(
            &root().join("measured/ps4"),
            atlas_format::conventions::REFERENCE,
        )
        .expect("the roots");
        let newest = &roots.last().expect("a root").dir;
        manuals::libraries(&root().join("names"), newest)
            .iter()
            .map(|library| {
                manuals::read_library(&root().join("names"), &roots, &external(), library)
                    .unwrap_or_else(|e| panic!("{library}: {e}"))
            })
            .collect()
    })
}

/// `r` with the doc of its entry `name` replaced by `doc`.
fn planted(r: &Read, name: &str, doc: &str) -> Read {
    let mut n = r.n.clone();
    let entry = n
        .names_doc
        .get_mut("functions")
        .and_then(|f| f.as_array_mut())
        .and_then(|f| f.iter_mut().find(|e| e["function"] == name))
        .unwrap_or_else(|| panic!("no entry {name}"));
    entry["doc"] = doc.into();
    Read {
        m: r.m.clone(),
        n,
        known: r.known.clone(),
    }
}

/// How many times `block`, a header's block, is a slice of `text`, a header: its lines, from a
/// line after a blank one to a line before a blank one.
fn slices(text: &str, block: &[String]) -> usize {
    format!("\n{text}")
        .matches(&format!("\n\n{}\n\n", block.join("\n")))
        .count()
}

fn header_block(r: &Read, nid: &str) -> Result<Vec<String>, String> {
    atlas_generate::generate::function_block(
        &r.m.measured,
        &r.n.names_doc,
        support::pinned().headers(),
        nid,
        &r.n.known,
        &r.n.shown,
        &r.m.shown,
        Some(docs()),
    )
}

const PLANTED: &str = "Planted otherwise.";

/// The first library of the reference with a names entry it declares, and that entry's name: what
/// the controls plant, whichever it is.
fn first_entry() -> (&'static Read, String) {
    reads()
        .iter()
        .find_map(|r| {
            let entries: BTreeSet<String> =
                r.n.names_doc
                    .get("functions")
                    .and_then(|f| f.as_array())
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e["function"].as_str().map(str::to_string))
                    .collect();
            manuals::declared_in(r)
                .into_iter()
                .find(|(name, _)| entries.contains(name))
                .map(|(name, _)| (r, name))
        })
        .expect("a names entry the reference declares")
}

/// Every page of man/orbis/man3, each the page [`manuals::function_manual`] writes for its function alone
/// once its library's refusal is held; the control, a doc planted otherwise, writes another page.
#[test]
fn every_page_written_alone_is_the_librarys_page() {
    let reads = reads();
    let declared = manuals::declared_of(reads).expect("declared");
    let mut written = BTreeSet::new();
    let (names, external) = (root().join("names"), external());
    for r in reads {
        let pages = manuals::Pages {
            names: atlas_generate::generate::NamesDir::from(names.as_path()),
            external: &external,
            docs: docs(),
            headers: support::pinned().headers(),
            declared: &declared,
        };
        manuals::library_refusal(&pages, r).unwrap_or_else(|e| panic!("{e}"));
        for (name, nid) in manuals::declared_in(r) {
            let file = manuals::file(atlas_generate::platform::ORBIS, &name);
            let alone = manuals::function_manual(r, docs(), name.clone(), nid)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let whole = std::fs::read_to_string(root().join(manuals::DIR).join(&file))
                .unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(alone.text == whole, "{file}: not the library's page");
            written.insert(file);
        }
    }
    let on_disk: BTreeSet<String> = std::fs::read_dir(root().join(manuals::DIR).join("orbis/man3"))
        .expect("man/orbis/man3")
        .flatten()
        .map(|e| format!("orbis/man3/{}", e.file_name().to_string_lossy()))
        .collect();
    assert_eq!(written, on_disk, "every page, each once");

    // Control: the doc of one entry planted otherwise writes a page that is not the library's.
    let (r, name) = first_entry();
    let whole = std::fs::read_to_string(
        root()
            .join(manuals::DIR)
            .join(manuals::file(atlas_generate::platform::ORBIS, &name)),
    )
    .expect("its page");
    let planted = manuals::function_manual(
        &planted(r, &name, PLANTED),
        docs(),
        name.clone(),
        atlas_shared::nid(&name),
    )
    .expect("a page");
    assert_ne!(planted.text, whole);
    assert!(planted.text.contains(PLANTED), "{}", planted.text);
}

/// Every function the headers declare has its block, generated alone, once in the header that
/// declares it, from a blank line to a blank line; the control, a doc planted otherwise, is in no
/// header.
#[test]
fn every_block_generated_alone_is_the_headers_block() {
    let mut checked = 0;
    for r in reads() {
        for (name, nid) in manuals::declared_in(r) {
            let header = manuals::header_of(&r.m.measured, &r.m.library, &nid, &name);
            let text = std::fs::read_to_string(root().join("include").join(&header))
                .unwrap_or_else(|e| panic!("{header}: {e}"));
            let block = header_block(r, &nid).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                slices(&text, &block),
                1,
                "{name}: its block is not once in {header}:\n{}",
                block.join("\n")
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no function declared");

    // Control: the doc of one entry planted otherwise gives a block no header holds.
    let (r, name) = first_entry();
    let nid = atlas_shared::nid(&name);
    let header = manuals::header_of(&r.m.measured, &r.m.library, &nid, &name);
    let text = std::fs::read_to_string(root().join("include").join(&header)).expect("header");
    assert_eq!(slices(&text, &header_block(r, &nid).expect("a block")), 1);
    let planted = header_block(&planted(r, &name, PLANTED), &nid).expect("a block");
    assert!(planted.join("\n").contains(PLANTED), "{planted:?}");
    assert_eq!(slices(&text, &planted), 0);
}

/// The name one function is declared under ([`manuals::declared_as`]) is the one the whole list
/// ([`manuals::declared_in`]) gives, for every export and entry of every library of the
/// reference; the control, an entry planted under another name, is declared under that name, and
/// its NID as the whole list says.
#[test]
fn a_functions_declared_name_is_the_lists() {
    let mut checked = 0;
    for r in reads() {
        let listed = manuals::declared_in(r);
        // Every function declared, every entry and every export.
        let mut nids: BTreeSet<String> = listed.iter().map(|(_, n)| n.clone()).collect();
        nids.extend(
            r.n.names_doc
                .get("functions")
                .and_then(|f| f.as_array())
                .into_iter()
                .flatten()
                .filter_map(|e| e["function"].as_str())
                .map(atlas_shared::nid),
        );
        let declared = nids.clone();
        nids.extend(
            r.m.measured["functions"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.keys())
                .filter(|n| !declared.contains(*n))
                .cloned(),
        );
        for nid in nids {
            let whole = listed
                .iter()
                .find(|(_, n)| *n == nid)
                .map(|(m, _)| m.clone());
            assert_eq!(
                manuals::declared_as(r, &nid),
                whole,
                "{} {nid}",
                r.m.library
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no function");

    // Control: the entry renamed, its function is declared under the name planted.
    let (r, name) = first_entry();
    let nid = atlas_shared::nid(&name);
    let mut n = r.n.clone();
    for e in n
        .names_doc
        .get_mut("functions")
        .and_then(|f| f.as_array_mut())
        .expect("functions")
    {
        if e["function"] == name.as_str() {
            e["function"] = "sceKernelPlanted".into();
        }
    }
    let planted = Read {
        m: r.m.clone(),
        n,
        known: r.known.clone(),
    };
    assert_eq!(
        manuals::declared_as(r, &nid).as_deref(),
        Some(name.as_str())
    );
    let listed = manuals::declared_in(&planted);
    let whole = listed
        .iter()
        .find(|(_, n)| *n == nid)
        .map(|(m, _)| m.clone());
    assert_eq!(manuals::declared_as(&planted, &nid), whole);
    assert_eq!(
        manuals::declared_as(&planted, &atlas_shared::nid("sceKernelPlanted")).as_deref(),
        Some("sceKernelPlanted")
    );
}
