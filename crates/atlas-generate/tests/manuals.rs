// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The manual pages (ps4-abi decision-33, ABI-133): that man/ is what the generator writes now, that every page
//! has its sections from their sources, that prose comes only from names/, that RETURN VALUES says
//! what is measured and nothing more, that a `see_also` is held to what exists, and that every page
//! passes the pinned mandoc's lint. Each check beside the control that shows it failing.
//!
//! decision-22: what holds of every page is held over the pages generated from orbdata's HEAD
//! (support::root); what is asserted of one function is asserted of the libkernel written for the
//! tests (tests/kernel), over the pinned FreeBSD alone.

mod kernel;
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_generate::manuals::{self, Library};
use serde_json::{json, Map, Value};

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// FreeBSD's pinned trees and external/freebsd-man, once. ⚠ Missing either fails, never skips.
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

/// Every function the committed headers declare, once.
fn declared() -> &'static BTreeMap<String, manuals::Declared> {
    static DECLARED: OnceLock<BTreeMap<String, manuals::Declared>> = OnceLock::new();
    DECLARED.get_or_init(|| {
        manuals::declared(&root().join("names"), &roots(), &external(), &all()).expect("declared")
    })
}

fn roots() -> Vec<atlas_generate::roots::Root> {
    roots_of(&root())
}

fn roots_of(data: &Path) -> Vec<atlas_generate::roots::Root> {
    atlas_generate::roots::of_platform(
        &data.join("measured/ps4"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("the roots")
}

fn external() -> PathBuf {
    root().join("external/ps4libdoc")
}

/// Every library, as `ps4-abi manuals` reads them.
fn all() -> Vec<String> {
    let mut all = atlas_generate::generate::libraries(&root().join("names"));
    all.extend(atlas_generate::generate::measured_libraries(
        &root().join("measured/ps4"),
    ));
    all.sort();
    all.dedup();
    all
}

/// Every page from the committed trees, once.
fn pages() -> &'static BTreeMap<String, String> {
    static PAGES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    PAGES.get_or_init(|| {
        manuals::manuals(
            &root().join("names"),
            &roots(),
            &external(),
            docs(),
            support::pinned().headers(),
            &all(),
            &all(),
        )
        .expect("the committed trees give pages")
    })
}

/// The manual pages of [`pages`], orbis/man3/'s, without the notice file beside them
/// ([`manuals::LICENCE_FILE`], there once a page carries FreeBSD's text).
fn man3() -> impl Iterator<Item = (&'static String, &'static String)> {
    pages().iter().filter(|(k, _)| k.starts_with("orbis/man3/"))
}

/// One library's inputs, with `names_doc` in place of its names file when given.
struct Inputs {
    measured: atlas_generate::generate::Measured,
    names_doc: Map<String, Value>,
    names: BTreeMap<String, String>,
    known: BTreeMap<String, atlas_external::known::Known>,
    names_path: String,
}

impl Inputs {
    /// `library` of orbdata's HEAD.
    fn of(library: &str, names_doc: Option<Map<String, Value>>) -> Inputs {
        Inputs::at(&root(), library, names_doc)
    }

    /// The libkernel written for the tests (tests/kernel).
    fn kernel(names_doc: Option<Map<String, Value>>) -> Inputs {
        Inputs::at(kernel::project(), "libkernel", names_doc)
    }

    /// `library` of the data repository at `data`.
    fn at(data: &Path, library: &str, names_doc: Option<Map<String, Value>>) -> Inputs {
        let external = data.join("external/ps4libdoc");
        let measured = atlas_generate::generate::measured_roots(
            &roots_of(data),
            Some(&external),
            &[library.into()],
        )
        .expect("measured")
        .remove(0);
        let named = atlas_generate::generate::named(
            &data.join("names"),
            library,
            &measured.measured,
            &measured.older,
            Some(&external),
        )
        .expect("named");
        let known = atlas_external::known::known_names(
            library,
            measured.measured["image"]["source_path"]
                .as_str()
                .unwrap_or(""),
            &external,
        )
        .expect("known names");
        Inputs {
            names_doc: names_doc.unwrap_or(named.names_doc),
            names: named.known,
            known,
            names_path: named.shown,
            measured,
        }
    }

    fn library<'a>(&'a self, docs: &'a atlas_external::freebsd_doc::Docs) -> Library<'a> {
        Library {
            library: &self.measured.library,
            measured: &self.measured.measured,
            names_doc: &self.names_doc,
            names: &self.names,
            known: &self.known,
            names_path: &self.names_path,
            measured_path: &self.measured.shown,
            docs: Some(docs),
        }
    }
}

fn nid(name: &str) -> String {
    atlas_shared::nid(name)
}

/// A names document with one entry, `sceKernelUsleep`'s, as `entry` spells it.
fn usleep_names(entry: Value) -> Map<String, Value> {
    let mut doc = Map::new();
    doc.insert("schema".into(), json!(atlas_choices::names::SCHEMA));
    doc.insert("library".into(), json!("libkernel"));
    doc.insert("functions".into(), json!([entry]));
    doc.insert("structures".into(), json!([]));
    doc
}

/// The text of a page's section `name`, up to the next `.Sh`.
fn section<'p>(page: &'p str, name: &str) -> &'p str {
    let start = page
        .find(&format!(".Sh {name}\n"))
        .unwrap_or_else(|| panic!("no {name} in:\n{page}"));
    let rest = &page[start + 5 + name.len()..];
    &rest[..rest.find("\n.Sh ").map_or(rest.len(), |e| e + 1)]
}

/// A page's text lines joined, as a reader reads a sentence the generator broke.
fn prose(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with('.'))
        .collect::<Vec<_>>()
        .join(" ")
}

const SECTIONS: &[&str] = &[
    "NAME",
    "LIBRARY",
    "SYNOPSIS",
    "DESCRIPTION",
    "RETURN VALUES",
    "ERRORS",
    "SEE ALSO",
    "HISTORY",
    "EVIDENCE",
];

// --- what is on disk ------------------------------------------------------------------------------

/// ⚠ man/ is generated. A hand edit there, or a page left behind by a change to its inputs, is
/// caught here; `ps4-abi manuals --check` is the gate's, and probe-cli's stale test is its control.
#[test]
fn man_is_exactly_what_the_generator_writes_now() {
    let pages = pages();
    let dir = root().join(manuals::DIR);
    let mut on_disk: Vec<String> = std::fs::read_dir(dir.join("orbis/man3"))
        .expect("man/orbis/man3")
        .flatten()
        .map(|e| format!("orbis/man3/{}", e.file_name().to_string_lossy()))
        .collect();
    on_disk.sort();
    // ps4-abi decision-40: LICENSE-FreeBSD beside man3/, where a page carries FreeBSD's text.
    let listed: Vec<String> = pages
        .keys()
        .filter(|k| k.starts_with("orbis/man3/"))
        .cloned()
        .collect();
    assert_eq!(listed, on_disk);
    assert_eq!(
        pages.contains_key(&manuals::licence_file(atlas_generate::platform::ORBIS)),
        dir.join(manuals::licence_file(atlas_generate::platform::ORBIS))
            .is_file()
    );
    for (name, text) in pages {
        // The committed page, generated beside the reference (support::root).
        let current = std::fs::read_to_string(dir.join(name)).expect("readable");
        assert!(
            current == *text,
            "man/{name} is not what the generator writes now"
        );
    }
}

/// A page for every function a header declares, and none for one it does not: each declaration in
/// include/orbis names a page.
#[test]
fn every_declared_function_has_a_page_and_each_page_every_section_in_order() {
    let declared = declared();
    assert!(!declared.is_empty(), "nothing declared");
    let names: Vec<String> = declared
        .keys()
        .map(|n| manuals::file(atlas_generate::platform::ORBIS, n))
        .collect();
    assert_eq!(man3().map(|(k, _)| k.clone()).collect::<Vec<_>>(), names);
    for name in declared.keys() {
        let (library, header) = (
            &declared[name].library,
            if name.starts_with("sce") {
                ""
            } else {
                ".unprefixed"
            },
        );
        let text =
            std::fs::read_to_string(root().join(format!("include/orbis/{library}{header}.h")))
                .expect("the header");
        assert!(
            text.lines()
                .any(|l| l.contains(&format!(" {name}(")) && !l.starts_with(' ')),
            "{name} has a page and no declaration in {library}{header}.h"
        );
    }
    for (name, page) in man3() {
        let at: Vec<usize> = SECTIONS
            .iter()
            .map(|s| {
                page.find(&format!("\n.Sh {s}\n"))
                    .unwrap_or_else(|| panic!("{name}: no {s}"))
            })
            .collect();
        assert!(
            at.windows(2).all(|w| w[0] < w[1]),
            "{name}: sections out of order"
        );
    }
}

/// Each section from the source ps4-abi decision-33 names: SYNOPSIS is the header's declaration, LIBRARY
/// the NID, HISTORY ps4libdoc's first dump, EVIDENCE the evidence, which the header's comment
/// carried before ATL-34 ([`manuals::evidence`], ps4-abi ABI-141). Over the synthetic libkernel.
#[test]
fn each_section_is_from_its_source() {
    let docs = kernel::pinned_docs();
    let inputs = Inputs::kernel(None);
    let lib = inputs.library(docs);
    let page = manuals::page(&lib, &nid("sceKernelUsleep")).expect("a page");
    let synopsis = section(&page, "SYNOPSIS");
    assert!(synopsis.contains(".In orbis/libkernel.h"), "{synopsis}");
    assert!(
        synopsis.contains(".Ft \"int32_t\"\n.Fn sceKernelUsleep \"int64_t\""),
        "{synopsis}"
    );
    assert!(section(&page, "LIBRARY").contains("1jfXLRVzisc"));
    let history = prose(section(&page, "HISTORY"));
    assert!(
        history.contains("first list the export in 1.05"),
        "{history}"
    );
    // atl-107.78: a name of ps5rs's says nothing of ps4libdoc; the control, ps4libdoc's own with no
    // dump, says it names the export.
    let mut listed = Inputs::kernel(None);
    let usleep = nid("sceKernelUsleep");
    let mut history_of = |list: atlas_external::known::List| {
        let k = listed.known.get_mut(&usleep).expect("a known name");
        (k.firmware, k.list) = (None, list);
        let page = manuals::page(&listed.library(docs), &usleep).expect("a page");
        prose(section(&page, "HISTORY"))
    };
    let theirs = history_of(atlas_external::known::List::Ps5rs {
        commit: "955".into(),
    });
    assert!(theirs.contains("do not list the export"), "{theirs}");
    assert!(!theirs.contains("names the export"), "{theirs}");
    let own = history_of(atlas_external::known::List::Ps4libdoc);
    assert!(own.contains("ps4libdoc names the export"), "{own}");
    // EVIDENCE lists the evidence, which the site's page lists too and the header links.
    let listed = prose(section(&page, "EVIDENCE"));
    assert!(
        listed.starts_with(
            "How each fact above was learned: the image, the firmware, the method and the task. \
             The same list is on the function's page of the site, \
             orbkit.dev/libkernel/sceKernelUsleep.html#evidence, which orbis/libkernel.h links."
        ),
        "{listed}"
    );
    let provenance = manuals::evidence(&lib, &nid("sceKernelUsleep"))
        .expect("the evidence")
        .join(" ");
    assert!(
        provenance.contains("0x80020000 | errno on failure"),
        "{provenance}"
    );
    let comment = atlas_generate::generate::function_provenance_of(
        lib.measured,
        lib.names_doc,
        &nid("sceKernelUsleep"),
        lib.names,
        lib.names_path,
        lib.measured_path,
    )
    .expect("the provenance");
    for sentence in &comment.sentences {
        let first: String = sentence
            .split_whitespace()
            .take(4)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            provenance.contains(&first),
            "{first:?} missing from {provenance}"
        );
        let spelled = atlas_generate::ascii::mdoc(&first);
        assert!(
            listed.contains(&spelled),
            "{spelled:?} missing from {listed}"
        );
    }
    // A named function with parameters: the names file's spelling.
    let unlink = manuals::page(&lib, &nid("sceKernelUnlink")).expect("a page");
    assert!(section(&unlink, "SYNOPSIS")
        .contains(".Ft \"int\"\n.Fn sceKernelUnlink \"const char *path\""));
}

// --- prose comes only from names/ -----------------------------------------------------------------

/// No sentence of FreeBSD's reaches a page: only its `.Xr`, over every page generated from orbdata's
/// HEAD, and over the synthetic libkernel's sceKernelMunmap, which munmap(2) describes. The control:
/// the same sentence in a names doc does reach it, so the check can see it.
#[test]
fn no_freebsd_sentence_reaches_a_page_and_a_names_doc_does() {
    let docs = docs();
    let pages = pages();
    let declared = declared();
    let mut by_library: BTreeMap<String, Inputs> = BTreeMap::new();
    for (name, d) in declared {
        let inputs = by_library
            .entry(d.library.clone())
            .or_insert_with(|| Inputs::of(&d.library, None));
        let lib = inputs.library(docs);
        let Some(record) = lib.measured["functions"].get(&d.nid) else {
            continue;
        };
        let Some(f) = docs.describe(&d.nid, record, Some(name), &|n| lib.names.get(n).cloned())
        else {
            continue;
        };
        let page = &pages[&manuals::file(atlas_generate::platform::ORBIS, name)];
        assert!(
            !prose(page).contains(&f.description.text),
            "{name}: FreeBSD's {:?} reached its page",
            f.description.text
        );
        assert!(
            page.contains(&format!(
                ".Xr {} {}",
                f.description.name, f.description.section
            )),
            "{name}: no .Xr to {}",
            f.description.name
        );
    }
    let docs = kernel::pinned_docs();
    let inputs = Inputs::kernel(None);
    let lib = inputs.library(docs);
    let munmap = nid("sceKernelMunmap");
    let f = docs
        .describe(
            &munmap,
            &lib.measured["functions"][&munmap],
            Some("sceKernelMunmap"),
            &|n| lib.names.get(n).cloned(),
        )
        .expect("munmap(2) describes it");
    let page = manuals::page(&lib, &munmap).expect("a page");
    assert!(!prose(&page).contains(&f.description.text), "{page}");
    assert!(page.contains(".Xr munmap 2"), "{page}");

    // The control: a person's doc carrying FreeBSD's very words is on the page.
    let words = "suspend process execution for an interval measured in microseconds";
    let inputs = Inputs::kernel(Some(usleep_names(
        json!({"function": "sceKernelUsleep", "doc": words}),
    )));
    let page = manuals::page(&inputs.library(docs), &nid("sceKernelUsleep")).expect("a page");
    assert!(prose(&page).contains(words), "{page}");
    assert!(!prose(section(&page, "DESCRIPTION")).contains(manuals::NOT_DESCRIBED));
}

#[test]
fn name_keeps_abbreviations_and_sentence_closers() {
    let docs = kernel::pinned_docs();
    for first in [
        "Accepts CLOCK_REALTIME, CLOCK_MONOTONIC, etc.",
        "Accepts clock IDs, e.g. CLOCK_REALTIME.",
        "Accepts clock IDs, i.e. clock constants.",
        "Reads clocks etc. from the cache.",
        "Compares cached vs. current state.",
        "Reads the status (including cached state.)",
        "Reads the status (including cached. state).",
        "Reads version 1.2 of the state.",
        "Reads the status \"including cached state.\"",
    ] {
        for rest in [" Processes pending events.", ""] {
            let input = Inputs::kernel(Some(usleep_names(json!({
                "function": "sceKernelUsleep",
                "doc": format!("{first}{rest}"),
            }))));
            let page =
                manuals::page(&input.library(docs), &nid("sceKernelUsleep")).expect("a page");
            let name = section(&page, "NAME");
            let expected = format!(
                ".Nd \"{}\"",
                first.trim_end_matches('.').replace('"', "\\(dq")
            );
            assert!(name.contains(&expected), "{name}");
            assert!(!name.contains("Processes pending events."), "{name}");
        }
    }
}

/// A function nobody described gets a page that says so, and a person's parameter and return docs
/// and errors are the page's. Over the synthetic libkernel.
#[test]
fn an_undescribed_function_says_so_and_a_described_one_carries_its_text() {
    let docs = kernel::pinned_docs();
    let bare = Inputs::kernel(Some(usleep_names(json!({"function": "sceKernelUsleep"}))));
    let page = manuals::page(&bare.library(docs), &nid("sceKernelUsleep")).expect("a page");
    assert!(prose(section(&page, "DESCRIPTION")).contains(manuals::NOT_DESCRIBED));
    assert!(page.contains(".Nd \"not described\""));
    assert!(prose(section(&page, "ERRORS")).contains(manuals::NO_ERRORS));
    // Measured facts, and nothing about how they were learned: the conversion where it is measured,
    // and the width.
    let rv = prose(section(&page, "RETURN VALUES"));
    assert_eq!(
        "The return value is 32 bits wide.",
        rv.replace(atlas_external::freebsd_doc::ERRNO, "").trim(),
        "{rv}"
    );

    let described = Inputs::kernel(Some(usleep_names(json!({
            "function": "sceKernelUsleep",
            "returns": "int32_t",
            "params": [{"name": "usec", "type": "int64_t", "doc": "how long, in microseconds"}],
            "doc": "Sleeps. It wakes early on nothing.",
            "returns_doc": "Zero once the time has passed.",
            "errors": [{"code": "EINVAL", "text": "The time is out of range."}],
            "see_also": ["sceKernelNanosleep(3)", "nanosleep(2)"],
    }))));
    let page = manuals::page(&described.library(docs), &nid("sceKernelUsleep")).expect("a page");
    let description = section(&page, "DESCRIPTION");
    assert!(
        description.contains("Sleeps.\nIt wakes early on nothing."),
        "{description}"
    );
    assert!(description.contains(".It Fa \"usec\"\nhow long, in microseconds"));
    assert!(page.contains(".Nd \"Sleeps\""));
    assert!(!page.contains(".Nd \"Sleeps. It wakes early on nothing\""));
    assert!(section(&page, "RETURN VALUES").contains("Zero once the time has passed."));
    assert!(section(&page, "ERRORS").contains(".It Bq Er \"EINVAL\"\nThe time is out of range."));
    let see = section(&page, "SEE ALSO");
    assert!(
        see.contains(".Xr nanosleep 2 ,\n.Xr sceKernelNanosleep 3 ,\n.Xr usleep 3\n"),
        "{see}"
    );
}

/// atl-107.71: SYNOPSIS declares a function pointer with its signature, a parameter's and the
/// returned one's, as mandoc renders it and without a word from its lint; the types the site links
/// are those the signatures name. The control: a plain `void *` is spelled as before.
#[test]
fn a_function_pointer_is_whole_in_synopsis_with_a_plain_pointer_control() {
    let docs = kernel::pinned_docs();
    let page = |returns: &str, params: Value| {
        let mut entry = json!({"function": "sceKernelUsleep", "returns": returns});
        if !params.is_null() {
            entry["params"] = params;
        }
        let inputs = Inputs::kernel(Some(usleep_names(entry)));
        manuals::page(&inputs.library(docs), &nid("sceKernelUsleep")).expect("a page")
    };
    for (returns, params, rendered, types) in [
        (
            "int32_t",
            json!([{"name": "start", "type": "void *(*)(void *)"}]),
            "int32_t sceKernelUsleep(void *(*start)(void *));",
            vec!["int32_t", "void *", "void *"],
        ),
        (
            "void (*)(int32_t)",
            json!([{"name": "start", "type": "uint32_t (*)(char *)"}]),
            "void (*sceKernelUsleep(uint32_t (*start)(char *)))(int32_t);",
            vec!["int32_t", "void", "char *", "uint32_t"],
        ),
        (
            "void (*)(int32_t)",
            Value::Null,
            "void (*sceKernelUsleep())(int32_t);",
            vec!["int32_t", "void"],
        ),
        (
            "void *",
            json!([{"name": "start", "type": "void *"}]),
            "void * sceKernelUsleep(void *start);",
            vec!["void *", "void *"],
        ),
    ] {
        let page = page(returns, params);
        let text = manuals::render(&mandoc(), &page, 200)
            .expect("mandoc renders")
            .join(" ");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(text.contains(rendered), "{rendered} in {text}");
        assert_eq!(types, atlas_generate::type_pages::manual_types(&page));
        let one = BTreeMap::from([("orbis/man3/sceKernelUsleep.3".to_string(), page)]);
        assert_eq!(
            Vec::<String>::new(),
            manuals::lint(&mandoc(), &one, &|_, _| true).expect("mandoc runs")
        );
    }
}

// --- RETURN VALUES --------------------------------------------------------------------------------

/// atl-107.55: RETURN VALUES of a `void` that stands on a reading says that nothing is returned, and
/// no width. The controls: the same record under the measured width's type, and a `void` with no
/// reading behind it, state the width.
#[test]
fn return_values_of_a_void_read_in_the_code_state_no_width() {
    let record = json!({"returns": [
        {"by": "instruction", "bits": 64, "ret_at": "0x51", "at": "0x37"}]});
    let facts = |returns: &str, kind: &str| {
        let entry = json!({"function": "sceSynthetic", "returns": returns, "sources": [
            {"for": ["returns"], "kind": kind, "image": "synthetic.sprx", "at": "0x37",
             "fact": "f"}]});
        let sizes = BTreeMap::<String, u64>::new();
        manuals::return_facts(Some(&entry), Some(&record), &sizes)
    };
    assert_eq!(vec![manuals::RETURNS_NOTHING], facts("void", "reading"));
    for (returns, kind) in [("int64_t", "reading"), ("void", "measurement")] {
        let said = facts(returns, kind).join(" ");
        assert!(said.contains("64 bits wide"), "{returns} {kind}: {said}");
    }
}

/// atl-107.81: of a type read wider than the write of rax the page states no width: neither the
/// measured one, which is not the return's, nor the read one, which nothing measured. The controls:
/// the same type with another source, and the written width, state the measured one.
#[test]
fn return_values_of_a_type_read_wider_state_no_width() {
    let record = json!({"returns": [
        {"by": "instruction", "bits": 32, "ret_at": "0x51", "at": "0x37"}]});
    let facts = |returns: &str, kind: &str| {
        let entry = json!({"function": "sceSynthetic", "returns": returns, "sources": [
            {"for": ["returns"], "kind": kind, "image": "synthetic.sprx", "at": "0x37",
             "fact": "f"}]});
        let sizes = BTreeMap::<String, u64>::new();
        manuals::return_facts(Some(&entry), Some(&record), &sizes)
    };
    assert_eq!(Vec::<String>::new(), facts("void *", "reading"));
    for (returns, kind) in [("void *", "measurement"), ("int32_t", "reading")] {
        let said = facts(returns, kind).join(" ");
        assert!(said.contains("32 bits wide"), "{returns} {kind}: {said}");
    }
}

/// SCE's errno conversion is stated exactly where converts_errno holds. The control: the same record
/// with the conversion removed says nothing of it, and with the return width removed too, says
/// that nothing is measured. Over the synthetic libkernel.
#[test]
fn return_values_state_the_errno_conversion_exactly_where_it_is_measured() {
    let docs = kernel::pinned_docs();
    let inputs = Inputs::kernel(None);
    let lib = inputs.library(docs);
    for name in ["sceKernelUsleep", "sceKernelUnlink"] {
        let record = &lib.measured["functions"][nid(name)];
        assert!(
            atlas_external::freebsd_man::converts_errno(record),
            "{name}"
        );
        let page = manuals::page(&lib, &nid(name)).expect("a page");
        let rv = prose(section(&page, "RETURN VALUES"));
        assert!(rv.contains("0x80020000 | errno"), "{name}: {rv}");
        assert!(!rv.contains(manuals::RETURN_NOT_KNOWN), "{name}: {rv}");
    }
    let mut stripped = inputs.measured.clone();
    let record = &mut stripped.measured["functions"][nid("sceKernelUsleep")];
    let obj = record.as_object_mut().expect("a record");
    for key in ["errno_wrapper", "forwarder", "errno_conversion"] {
        obj.remove(key);
    }
    assert!(!atlas_external::freebsd_man::converts_errno(record));
    let control = Inputs {
        measured: stripped,
        names_doc: inputs.names_doc.clone(),
        names: inputs.names.clone(),
        known: inputs.known.clone(),
        names_path: inputs.names_path.clone(),
    };
    let page = manuals::page(&control.library(docs), &nid("sceKernelUsleep")).expect("a page");
    let rv = prose(section(&page, "RETURN VALUES"));
    assert!(!rv.contains("0x80020000"), "{rv}");
    assert!(rv.contains("32 bits wide"), "{rv}");

    let mut bare = control.measured.clone();
    let obj = bare.measured["functions"][nid("sceKernelUsleep")]
        .as_object_mut()
        .expect("a record");
    obj.remove("return_use");
    obj.remove("returns");
    let bare = Inputs {
        measured: bare,
        ..control
    };
    let page = manuals::page(&bare.library(docs), &nid("sceKernelUsleep"));
    // With no return type measured, the header declares nothing from the measurement alone.
    assert!(page.is_err(), "declared with no return measured: {page:?}");
    let named = Inputs {
        names_doc: usleep_names(json!({"function": "sceKernelUsleep"})),
        ..bare
    };
    let page = manuals::page(&named.library(docs), &nid("sceKernelUsleep")).expect("a page");
    let rv = prose(section(&page, "RETURN VALUES"));
    assert!(rv.contains(manuals::RETURN_NOT_KNOWN), "{rv}");
    assert!(
        !rv.contains("0x80020000") && !rv.contains("bits wide"),
        "{rv}"
    );
}

/// Every page generated from orbdata's HEAD says the conversion exactly where its record has it.
/// The control is `return_values_state_the_errno_conversion_exactly_where_it_is_measured`.
#[test]
fn every_page_states_the_conversion_where_its_record_converts() {
    let pages = pages();
    let declared = declared();
    let mut by_library: BTreeMap<String, Inputs> = BTreeMap::new();
    let (mut yes, mut no) = (0, 0);
    for (name, d) in declared {
        let inputs = by_library
            .entry(d.library.clone())
            .or_insert_with(|| Inputs::of(&d.library, None));
        let converts = inputs.measured.measured["functions"]
            .get(&d.nid)
            .is_some_and(atlas_external::freebsd_man::converts_errno);
        let rv = prose(section(
            &pages[&manuals::file(atlas_generate::platform::ORBIS, name)],
            "RETURN VALUES",
        ));
        assert_eq!(converts, rv.contains("0x80020000 | errno"), "{name}: {rv}");
        if converts {
            yes += 1;
        } else {
            no += 1;
        }
    }
    assert!(yes + no > 0, "no page");
}

// --- see_also -------------------------------------------------------------------------------------

/// A see_also names a declared function or a page in a pinned FreeBSD tree; anything else is
/// refused, and so is a page that would carry it. Over the synthetic libkernel's declarations.
#[test]
fn a_see_also_naming_nothing_declared_or_pinned_is_refused() {
    let docs = kernel::pinned_docs();
    let data = kernel::project();
    let declared = manuals::declared(
        &data.join("names"),
        &roots_of(data),
        &data.join("external/ps4libdoc"),
        &["libkernel".to_string()],
    )
    .expect("declared");
    let is = |n: &str| declared.contains_key(n);
    let good = usleep_names(json!({"function": "sceKernelUsleep",
        "see_also": ["sceKernelUnlink(3)", "nanosleep(2)", "fstat(2)", "intro(2)"]}));
    assert!(atlas_choices::see_also::see_also_faults(&good, &is, docs).is_empty());
    let bad = usleep_names(json!({"function": "sceKernelUsleep",
        "see_also": ["sceKernelNoSuch(3)", "nosuchpage(2)", "sceKernelUnlink(2)"]}));
    let faults = atlas_choices::see_also::see_also_faults(&bad, &is, docs);
    let at: Vec<&str> = faults.iter().map(|f| f.at.as_str()).collect();
    assert_eq!(
        vec![
            "functions.sceKernelUsleep.see_also[0]",
            "functions.sceKernelUsleep.see_also[1]",
            "functions.sceKernelUsleep.see_also[2]",
        ],
        at
    );
    assert!(faults.iter().all(|f| f.code == "bad-see-also"));
}

// --- mandoc ---------------------------------------------------------------------------------------

fn mandoc() -> PathBuf {
    let m = support::pinned().mandoc.clone();
    assert!(
        m.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        m.display()
    );
    m
}

/// Every page generated from orbdata's HEAD passes `mandoc -T lint -W style` from the pin. The
/// control: a planted malformed macro, and a cross reference to a page nothing has, each fail.
#[test]
fn every_page_passes_the_pinned_mandoc_lint_and_a_planted_fault_fails() {
    let docs = docs();
    let pages = pages();
    let declared = declared();
    let known = |n: &str, s: &str| {
        (s == atlas_choices::see_also::SECTION && declared.contains_key(n)) || docs.has_page(n, s)
    };
    let messages = manuals::lint(&mandoc(), pages, &known).expect("mandoc runs");
    assert_eq!(Vec::<String>::new(), messages);

    let (name, page) = man3().next().expect("a page");
    let mut planted = BTreeMap::new();
    planted.insert(
        name.clone(),
        page.replace(".Sh ERRORS\n", ".Sh ERRORS\n.Bl -tag\n"),
    );
    let messages = manuals::lint(&mandoc(), &planted, &known).expect("mandoc runs");
    assert!(
        messages.iter().any(|m| m.contains(&format!("man/{name}"))),
        "{messages:?}"
    );
    let mut dangling = BTreeMap::new();
    dangling.insert(
        name.clone(),
        page.replace(".Sh SEE ALSO\n", ".Sh SEE ALSO\n.Xr nosuchpage 3 ,\n"),
    );
    let messages = manuals::lint(&mandoc(), &dangling, &known).expect("mandoc runs");
    assert!(
        messages.iter().any(|m| m.contains("nosuchpage")),
        "{messages:?}"
    );
}

/// A missing mandoc is an error, never a lint that passes.
#[test]
fn control_no_mandoc_is_an_error() {
    let pages = BTreeMap::new();
    assert!(manuals::lint(Path::new("/nonexistent/mandoc"), &pages, &|_, _| true).is_err());
}

// --- the names fields -----------------------------------------------------------------------------

const FIELDS: &str = r#"schema: "ps4-abi-names/1"
library: "libkernel"

functions:
- function: "sceKernelUsleep"
  returns: "int32_t"
  returns_doc: "Zero once the time has passed."
  errors:
  - {"code": "EINVAL", "text": "The time is out of range."}
  - {"code": "0x80020016", "text": "The same, as SCE returns it."}
  see_also: ["nanosleep(2)", "sceKernelUnlink(3)"]
  sources:
  - {"for": ["returns", "returns_doc", "errors"], "kind": "console-run", "run": "2026-09-24-orb93b"}
"#;

/// The faults `names::check` gives `text` at the entry's manual fields and sources.
fn manual_faults(text: &str) -> Vec<(String, &'static str)> {
    let doc = atlas_choices::names::read(text).expect("reads");
    let inputs = Inputs::kernel(None);
    support::check(&doc, &inputs.measured.measured)
        .into_iter()
        .filter(|f| {
            ["returns_doc", "errors", "see_also", "sources"]
                .iter()
                .any(|k| f.at.contains(k))
        })
        .map(|f| (f.at, f.code))
        .collect()
}

/// returns_doc, errors and see_also are read, written back byte for byte, and pass the check. The
/// controls: each malformed, or its source missing or of a kind that backs no prose, is refused.
#[test]
fn the_manual_fields_round_trip_and_a_malformed_one_is_refused() {
    let doc = atlas_choices::names::read(FIELDS).expect("reads");
    assert_eq!(FIELDS, atlas_choices::names::write(&doc, ""));
    assert_eq!(Vec::<(String, &str)>::new(), manual_faults(FIELDS));

    let no_source = FIELDS.replace(r#""returns", "returns_doc", "errors""#, r#""returns""#);
    let faults = manual_faults(&no_source);
    assert_eq!(
        2,
        faults.iter().filter(|f| f.1 == "missing-source").count(),
        "{faults:?}"
    );

    let measurement = FIELDS.replace(
        r#"{"for": ["returns", "returns_doc", "errors"], "kind": "console-run", "run": "2026-09-24-orb93b"}"#,
        r#"{"for": ["returns", "errors"], "kind": "console-run", "run": "2026-09-24-orb93b"}
  - {"for": ["returns_doc"], "kind": "measurement", "fact": "x"}"#,
    );
    let faults = manual_faults(&measurement);
    assert!(faults.iter().any(|f| f.1 == "bad-source"), "{faults:?}");

    for (from, to, code) in [
        (r#""code": "EINVAL""#, r#""code": "not a code""#, "bad-doc"),
        (r#""code": "0x80020016""#, r#""code": "EINVAL""#, "bad-doc"),
        ("\"The time is out of range.\"", "\"\"", "bad-doc"),
        (
            "\"Zero once the time has passed.\"",
            "\"two\\nlines\"",
            "bad-doc",
        ),
        ("\"nanosleep(2)\"", "\"nanosleep\"", "bad-see-also"),
        ("\"sceKernelUnlink(3)\"", "\"nanosleep(2)\"", "bad-see-also"),
    ] {
        let text = FIELDS.replace(from, to);
        assert_ne!(FIELDS, text, "{from} is in the fixture");
        let faults = manual_faults(&text);
        assert!(faults.iter().any(|f| f.1 == code), "{to}: {faults:?}");
    }
}

// --- ASCII (ps4-abi ABI-140) ------------------------------------------------------------------------------

/// Every file under `dir`, recursively, with its bytes.
fn files_under(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            out.extend(files_under(&path));
        } else {
            let bytes = std::fs::read(&path).expect("readable");
            out.push((path, bytes));
        }
    }
    out
}

/// Every file `ps4-abi generate`, `ps4-abi libc-report` and `ps4-abi manuals` write now, and every file
/// under include/ and man/, is ASCII: measured/'s sentences carry `⚠`, `—` and `…`, and the writers
/// spell them (atlas_generate::ascii): over orbdata's HEAD. The control is the next test's.
#[test]
fn every_header_and_page_written_is_ascii() {
    let names = root().join("names");
    let mut written: BTreeMap<String, String> = atlas_generate::generate::generate_roots(
        &names,
        &roots(),
        Some(&external()),
        Some(docs()),
        support::pinned().headers(),
        &all(),
    )
    .expect("the headers");
    written.insert(
        "libc-report.md".into(),
        atlas_generate::libc_report::current(
            &root().join("measured/ps4"),
            &root().join("external/ps4libdoc"),
            support::pinned(),
        )
        .expect("the libc report"),
    );
    written.extend(pages().iter().map(|(k, v)| (k.clone(), v.clone())));
    assert!(!written.is_empty(), "nothing written");
    for (name, text) in &written {
        let at = text.find(|c: char| !c.is_ascii());
        assert!(at.is_none(), "{name}: not ASCII at byte {at:?}");
    }
    for dir in ["include", manuals::DIR] {
        let files = files_under(&root().join(dir));
        assert!(!files.is_empty(), "nothing under {dir}");
        for (path, bytes) in files {
            assert!(bytes.is_ascii(), "{}: not ASCII", path.display());
        }
    }
}

/// A sentence planted in a measured fact reaches the header's provenance, and one planted in a
/// person's doc reaches the page's DESCRIPTION, each spelled in ASCII as its writer spells it. The
/// control: each reaches its writer's input as planted, so without the transliteration it would be
/// in the output. (A measured sentence reaches no page since ps4-abi ABI-141: only the site's evidence.)
#[test]
fn a_planted_sentence_reaches_both_writers_in_ascii_and_their_input_as_planted() {
    const PLANTED: &str = "planted ⚠ one — two … three → four ≠ five";
    let docs = kernel::pinned_docs();
    let usleep = nid("sceKernelUsleep");
    let mut inputs = Inputs::kernel(Some(usleep_names(
        json!({"function": "sceKernelUsleep", "returns": "int32_t", "doc": PLANTED,
                "sources": [{"for": ["returns", "doc"], "kind": "reading",
                             "image": "libkernel.sprx", "at": "0x0"}]}),
    )));
    let ceiling = &mut inputs.measured.measured["functions"][&usleep]["arity"]["ceiling"];
    assert!(ceiling["method"].is_string(), "{ceiling}");
    ceiling["method"] = json!(PLANTED);

    let provenance = atlas_generate::generate::function_provenance_of(
        &inputs.measured.measured,
        &inputs.names_doc,
        &usleep,
        &inputs.names,
        &inputs.names_path,
        &inputs.measured.shown,
    )
    .expect("provenance");
    assert!(
        provenance.sentences.iter().any(|s| s.contains(PLANTED)),
        "{:?}",
        provenance.sentences
    );

    let evidence = manuals::evidence(&inputs.library(docs), &usleep).expect("the evidence");
    assert!(evidence.iter().any(|s| s.contains(PLANTED)), "{evidence:?}");

    assert_eq!(
        Some(PLANTED),
        inputs.names_doc["functions"][0]["doc"].as_str()
    );
    let page = manuals::page(&inputs.library(docs), &usleep).expect("a page");
    assert!(page.is_ascii(), "{page}");
    assert!(
        prose(section(&page, "DESCRIPTION")).contains(&atlas_generate::ascii::mdoc(PLANTED)),
        "{page}"
    );

    let header = atlas_generate::generate::header_text(
        "libkernel",
        &inputs.measured.measured,
        &inputs.names_doc,
        &inputs.names_path,
        &inputs.measured.shown,
        &inputs.names,
        support::pinned().headers(),
    )
    .expect("a header");
    assert!(header.is_ascii());
    let comment: String = header
        .lines()
        .map(|l| l.trim_start_matches(" * "))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        comment.contains(&atlas_generate::ascii::plain(PLANTED)),
        "{header}"
    );
}

/// The mdoc spellings render as the characters they stand for, by the pinned mandoc, and pass its
/// lint. The control: the page with the escapes left out renders none of them.
#[test]
fn the_mdoc_spellings_render_as_their_characters() {
    const PLANTED: &str = "one — two → three ≠ four … five ⚠ six";
    let page = format!(
        ".Dd {}\n.Dt X 3\n.Os PS4\n.Sh NAME\n.Nm x\n.Nd x\n.Sh DESCRIPTION\n{}\n",
        manuals::DATE,
        manuals::text_lines(PLANTED).join("\n")
    );
    assert!(page.is_ascii(), "{page}");
    let text = manuals::render(&mandoc(), &page, 80)
        .expect("mandoc renders")
        .join(" ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        text.contains("one — two → three ≠ four ... five Warning: six"),
        "{text}"
    );
    let known = |_: &str, _: &str| true;
    let mut one = BTreeMap::new();
    one.insert("man3/x.3".to_string(), page.clone());
    assert_eq!(
        Vec::<String>::new(),
        manuals::lint(&mandoc(), &one, &known).expect("mandoc runs")
    );

    let bare = page
        .replace("\\(em", "--")
        .replace("\\(->", "->")
        .replace("\\(!=", "!=");
    let text = manuals::render(&mandoc(), &bare, 80)
        .expect("mandoc renders")
        .join(" ");
    assert!(!text.contains(['—', '→', '≠']), "{text}");
}

// --- facts, not how they were learned (ps4-abi ABI-141) -----------------------------------------------------

/// Whether `word` holds a run of `n` ASCII digits starting at byte `at`.
fn digits(word: &[u8], at: usize, n: usize) -> bool {
    word.len() >= at + n && word[at..at + n].iter().all(u8::is_ascii_digit)
}

/// Whether `w`, in section `name`, is a value an errno-wrapper returns, `0x80020016`: ERRORS writes
/// each of its errors so (decision-17), a value, not an address.
fn sce_error(name: &str, w: &str) -> bool {
    name == "ERRORS"
        && w.len() == 10
        && (w.starts_with("0x8") || w.starts_with("0X8"))
        && w[3..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Each way a page's section says how a fact was learned, as (section, what, word): a task, a
/// decision, a method, an address, the NID outside LIBRARY, a run, a firmware outside HISTORY.
/// `0x80020000`, SCE's error base, and an SCE error code (`0x8` and seven hex digits, a kernel
/// error or another facility's, such as `0x80B80002`) in ERRORS are values the function returns,
/// not addresses. A hexadecimal number is an address where the words before it place something
/// there (`at 0x690`, `address 0x690`); elsewhere it is a value a description may give, such as a
/// size (`0x28 bytes`). A version is a firmware after that word; elsewhere it is behaviour a
/// description may state, such as what a function does for a program of SDK 3.00. On a page of
/// an HTTP library a method is the request's, such as GET, and an input method is how a person
/// types a text. A date alone is
/// behaviour, such as the first day a clock counts from; a run's name goes on after its date.
fn how_learned(page: &str) -> Vec<(String, &'static str, String)> {
    let library = section(page, "LIBRARY");
    let http = library.contains("libSceHttp");
    let nid = library
        .lines()
        .last()
        .and_then(|l| l.strip_prefix(".Sy \""))
        .and_then(|l| l.split('"').next())
        .unwrap_or_default()
        .to_string();
    assert!(!nid.is_empty(), "no NID in LIBRARY:\n{page}");
    let mut out = Vec::new();
    for part in page.split("\n.Sh ").skip(1) {
        let (name, body) = part.split_once('\n').unwrap_or((part, ""));
        // EVIDENCE is how each fact was learned, on purpose (ATL-34).
        if name == "EVIDENCE" {
            continue;
        }
        let mut before = "";
        for word in body
            .split(|c: char| c.is_whitespace() || "\"(),;:".contains(c))
            .filter(|w| !w.is_empty())
        {
            let w = word.trim_end_matches('.');
            let b = w.as_bytes();
            let lower = w.to_ascii_lowercase();
            let what = if w.starts_with("ABI-") && digits(b, 4, 1) {
                Some("a task")
            } else if w.starts_with("decision-") && digits(b, 9, 1) {
                Some("a decision")
            } else if lower.starts_with("method") && !http && !before.eq_ignore_ascii_case("input")
            {
                Some("a method")
            } else if lower.starts_with("0x")
                && ["at", "address"]
                    .iter()
                    .any(|p| before.eq_ignore_ascii_case(p))
                && w != "0x80020000"
                && !sce_error(name, w)
            {
                Some("an address")
            } else if name != "LIBRARY" && w == nid {
                Some("the NID")
            } else if digits(b, 0, 4)
                && b.get(4) == Some(&b'-')
                && digits(b, 5, 2)
                && w.matches('-').count() > 2
            {
                Some("a run")
            } else if name != "HISTORY"
                && before.eq_ignore_ascii_case("firmware")
                && b.iter().position(|&c| c == b'.').is_some_and(|dot| {
                    (1..=2).contains(&dot) && digits(b, 0, dot) && digits(b, dot + 1, 2)
                })
            {
                Some("a firmware")
            } else {
                None
            };
            if let Some(what) = what {
                out.push((name.to_string(), what, word.to_string()));
            }
            before = word;
        }
    }
    out
}

/// No section of any page generated from orbdata's HEAD says how a fact was learned. The control:
/// each kind planted in the synthetic libkernel's sceKernelUnlink page is caught, in the section it
/// is planted in.
#[test]
fn no_page_says_how_a_fact_was_learned_and_a_planted_task_is_caught() {
    assert!(man3().next().is_some());
    let wrong: Vec<_> = man3()
        .map(|(name, page)| (name, how_learned(page)))
        .filter(|(_, found)| !found.is_empty())
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let inputs = Inputs::kernel(None);
    let page = &manuals::page(
        &inputs.library(kernel::pinned_docs()),
        &nid("sceKernelUnlink"),
    )
    .expect("a page");
    assert_eq!(Vec::<(String, &str, String)>::new(), how_learned(page));
    let rv = "On failure it returns 0x80020000 | errno.\n";
    assert!(page.contains(rv), "{page}");
    // A size or a limit is no address, in either spelling of the number, and an SDK no firmware.
    let sized = page.replace(
        rv,
        &format!(
            "{rv}It writes 0x28 bytes, at most 0X30, and before SDK 3.00 none, from 0001-01-01.\n"
        ),
    );
    assert_ne!(*page, sized);
    assert_eq!(Vec::<(String, &str, String)>::new(), how_learned(&sized));
    // In an HTTP library a method is the request's: the same words are caught in another library.
    let request = page.replace(rv, &format!("{rv}The method of the request is HEAD.\n"));
    assert_eq!(1, how_learned(&request).len(), "control");
    let http = request.replace("libkernel", "libSceHttp");
    assert_eq!(Vec::<(String, &str, String)>::new(), how_learned(&http));
    // An input method is no way to learn a fact; the plant "its method" below is the control.
    let typed = page.replace(
        rv,
        &format!("{rv}The input method starts with the dialog.\n"),
    );
    assert_ne!(*page, typed);
    assert_eq!(Vec::<(String, &str, String)>::new(), how_learned(&typed));
    for (plant, what) in [
        ("(ABI-43)", "a task"),
        ("(decision-24)", "a decision"),
        ("its method", "a method"),
        ("at 0x690", "an address"),
        ("address 0x690", "an address"),
        // A kernel error's value outside ERRORS is an address as any other (decision-17).
        ("at 0x80020016", "an address"),
        (nid("sceKernelUnlink").as_str(), "the NID"),
        ("run 2026-09-24-orb93b", "a run"),
        ("firmware 11.00", "a firmware"),
    ] {
        let planted = page.replace(
            rv,
            &format!("{} {plant}.\n", rv.trim_end().trim_end_matches('.')),
        );
        assert_ne!(*page, planted);
        let found = how_learned(&planted);
        assert!(
            found.iter().any(|f| f.0 == "RETURN VALUES" && f.1 == what),
            "{plant}: {found:?}"
        );
    }
}
