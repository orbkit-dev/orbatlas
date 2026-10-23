// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-40, ABI-158: sections of the FreeBSD page matched to a function carried into its manual
//! page. The page is one this test writes (its notice and its prose are ours, not FreeBSD's), in a
//! tree of its own, so its answer is known by construction; the function is sceKernelUnlink of the
//! libkernel written for the tests (tests/kernel, decision-22: no entry of orbdata's), an
//! errno-wrapper over syscall 10, which the errno-wrapper template matches to unlink(2). Each check
//! beside the control that shows it failing.

mod kernel;
mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use atlas_external::freebsd_carry;
use atlas_external::freebsd_doc::Docs;
use atlas_generate::manuals::{self, Library};
use serde_json::{json, Map, Value};

/// The synthetic libkernel as a data repository (tests/kernel: its records written for the tests).
fn root() -> PathBuf {
    kernel::project().to_path_buf()
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-freebsd-carry-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The notice the test's page carries: its own words, in the shape of a BSD notice.
const NOTICE: &str = ".\\\" Copyright (c) 2026 the ps4-abi test of decision-40.
.\\\" Written for this test: redistribute it as the BSD licence lets you.
.\\\"";

/// The page this test writes for unlink, shaped as FreeBSD 11's: a notice, a SYNOPSIS FreeBSD's
/// prototype agrees with, a DESCRIPTION of two paragraphs (unlink's, naming `path`; unlinkat's,
/// naming `fd`), and ERRORS of two paragraphs, each with its list (unlink's; unlinkat's, naming
/// `fd`, a `.Pp` inside its list that splits nothing).
fn page() -> String {
    format!(
        "{NOTICE}
.Dd September 29, 2026
.Dt UNLINK 2
.Os
.Sh NAME
.Nm unlink ,
.Nm unlinkat
.Nd remove the test's entry
.Sh SYNOPSIS
.Ft int
.Fn unlink \"const char *path\"
.Ft int
.Fn unlinkat \"int fd\" \"const char *path\"
.Sh DESCRIPTION
The
.Fn unlink
call of this test takes away the entry at
.Fa path .
.Pp
The
.Fn unlinkat
call takes it away relative to
.Fa fd .
.Sh RETURN VALUES
.Rv -std unlink
.Sh ERRORS
The
.Fn unlink
call fails if:
.Bl -tag -width Er
.It Bq Er ENOENT
Nothing is at
.Fa path .
.Pp
Not even a link.
.El
.Pp
The
.Fn unlinkat
call fails too if:
.Bl -tag -width Er
.It Bq Er EBADF
.Fa fd
is no descriptor.
.El
.Sh SEE ALSO
.Xr rmdir 2
"
    )
}

/// A page with no SYNOPSIS for its name, which only a person can match: its one line comes from
/// the transposition of the pages persons matched (ps4-abi decision-40's amendment).
const INTRO: &str = ".\\\" Permission to redistribute this synthetic text is granted.
.Dd September 29, 2026
.Dt INTRO 2
.Os
.Sh NAME
.Nm intro
.Nd introduction to the test's calls
.Sh DESCRIPTION
The calls of this test.
";

const COMMIT: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";

/// A tree holding `text` as `lib/libc/sys/unlink.2`, and the docs over it alone.
fn tree(scratch: &Scratch, text: &str) -> Docs {
    let dir = scratch.0.join("lib/libc/sys");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("unlink.2"), text).expect("write");
    std::fs::write(dir.join("intro.2"), INTRO).expect("write");
    let mut docs = Docs::default()
        .with_tree(&scratch.0, "test @ c0ffee00c0ff", COMMIT)
        .expect("the tree scans");
    // decision-17: the error numbers are the pinned FreeBSD's, whatever tree the pages are in.
    docs.errnos = Some(std::sync::Arc::new(
        support::pinned().trees[0]
            .errnos()
            .expect("the pinned errno.h"),
    ));
    docs
}

/// The synthetic libkernel's measurement, its names, and ps4libdoc's names, as the manual pages
/// read them.
struct Inputs {
    measured: atlas_generate::generate::Measured,
    names: BTreeMap<String, String>,
    known: BTreeMap<String, atlas_external::ps4libdoc::Known>,
}

fn inputs() -> Inputs {
    let roots = atlas_generate::roots::of_platform(
        &root().join("measured/ps4"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("the roots");
    let external = root().join("external/ps4libdoc");
    let measured =
        atlas_generate::generate::measured_roots(&roots, Some(&external), &["libkernel".into()])
            .expect("measured")
            .remove(0);
    let named = atlas_generate::generate::named(
        &root().join("names"),
        "libkernel",
        &measured.measured,
        &measured.older,
        Some(&external),
    )
    .expect("named");
    let known =
        atlas_external::ps4libdoc::known_names_of("libkernel", &measured.measured, &external)
            .expect("known");
    Inputs {
        names: named.known,
        known,
        measured,
    }
}

/// A names document with sceKernelUnlink's entry as `extra` adds to it.
fn names(extra: Value) -> Map<String, Value> {
    let mut entry = json!({
        "function": "sceKernelUnlink",
        "returns": "int",
        "params": [{"name": "path", "type": "char *", "sources": [
            {"for": ["name", "type"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"}
        ]}],
        "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"}],
    });
    for (k, v) in extra.as_object().expect("an object") {
        entry[k] = v.clone();
    }
    let mut doc = Map::new();
    doc.insert("schema".into(), json!(atlas_choices::names::SCHEMA));
    doc.insert("library".into(), json!("libkernel"));
    doc.insert("functions".into(), json!([entry]));
    doc.insert("structures".into(), json!([]));
    doc
}

fn nid() -> String {
    atlas_shared::nid("sceKernelUnlink")
}

fn library<'a>(i: &'a Inputs, names_doc: &'a Map<String, Value>, docs: &'a Docs) -> Library<'a> {
    Library {
        library: "libkernel",
        measured: &i.measured.measured,
        names_doc,
        names: &i.names,
        known: &i.known,
        names_path: "names/libkernel.yaml",
        measured_path: "measured/libkernel.json",
        docs: Some(docs),
    }
}

/// The text of a page's section `name`, up to the next `.Sh`.
fn section<'p>(page: &'p str, name: &str) -> &'p str {
    let start = page
        .find(&format!(".Sh {name}\n"))
        .unwrap_or_else(|| panic!("no {name} in:\n{page}"));
    let rest = &page[start + 5 + name.len()..];
    &rest[..rest.find("\n.Sh ").map_or(rest.len(), |e| e + 1)]
}

fn joined(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with('.'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn faults(names_doc: &Map<String, Value>, measured: &Value, docs: &Docs) -> Vec<(String, String)> {
    let i = inputs();
    atlas_choices::carry::faults(
        names_doc,
        measured,
        &|n| i.known.get(n).map(|k| k.name.clone()),
        docs,
    )
    .into_iter()
    .map(|f| (f.at, f.code.to_string()))
    .collect()
}

fn mandoc() -> PathBuf {
    let m = support::pinned().mandoc.clone();
    assert!(
        m.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        m.display()
    );
    m
}

/// The ids of `section`'s paragraphs of `text`, in order.
fn ids(text: &str, section: &str) -> Vec<String> {
    freebsd_carry::of_page(text).sections[section]
        .iter()
        .map(|p| p.id.clone())
        .collect()
}

/// `carry` for the paragraphs at `at` of each section of `text`.
fn carry_of(text: &str, at: &[(&str, &[usize])]) -> Value {
    Value::Array(
        at.iter()
            .map(|(s, idx)| {
                let all = ids(text, s);
                json!({"section": s, "paragraphs": idx.iter().map(|i| all[*i].clone()).collect::<Vec<_>>()})
            })
            .collect(),
    )
}

/// The transposition of what `doc` carries and matches, over `docs`, as external-freebsd-man
/// writes it for the one entry.
fn transpose_for(docs: &Docs, doc: &Map<String, Value>, i: &Inputs) -> BTreeMap<String, String> {
    let lib = library(i, doc, docs);
    let entry = &doc["functions"][0];
    let m = freebsd_carry::matched(
        docs,
        &nid(),
        i.measured.measured["functions"].get(nid()),
        Some(entry),
        &|n| i.names.get(n).cloned(),
    )
    .expect("a page is matched");
    let _ = lib;
    let mut wanted = freebsd_carry::Wanted::default();
    if m.by_person {
        wanted
            .persons
            .insert((m.commit.clone(), m.page.clone()), m.clone());
    }
    let mut sections: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let items = freebsd_carry::error_items(
        freebsd_carry::of_page(&docs.page_text(&m).expect("the page"))
            .sections
            .get("ERRORS")
            .map(Vec::as_slice)
            .unwrap_or_default(),
    );
    for c in freebsd_carry::carry(Some(entry)) {
        let ids = sections.entry(c.section.to_string()).or_default();
        ids.extend(c.paragraphs.iter().map(|p| p.to_string()));
        ids.extend(
            items
                .iter()
                .filter(|i| c.errors.contains(&i.key.as_str()))
                .map(|i| i.paragraph.clone()),
        );
    }
    if !sections.is_empty() {
        wanted.sections.insert(m.file(), (m, sections));
    }
    freebsd_carry::wanted_files(docs, &wanted).expect("transposed")
}

/// A page rendered by the pinned mandoc, as lines.
fn rendered(text: &str) -> Vec<String> {
    manuals::render(&mandoc(), text, 78).expect("mandoc renders")
}

/// Section `name` of a rendered page, up to the next heading or the footer.
fn rendered_section(lines: &[String], name: &str) -> String {
    let start = lines
        .iter()
        .position(|l| l == name)
        .unwrap_or_else(|| panic!("no {name}"));
    lines[start..]
        .iter()
        .skip(1)
        .take_while(|l| l.is_empty() || l.starts_with(' '))
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// --- the paragraphs --------------------------------------------------------------------------------

// --- the page ------------------------------------------------------------------------------------

/// decision-17: sceKernelUnlink, a measured errno-wrapper, carrying ERRORS entry by entry: the
/// entry chosen, its error as its constant and the value the function returns, under one sentence
/// naming the header and over one saying whose they are and that which is returned is not
/// measured; orbis/kernel_error.h in SYNOPSIS;
/// the entry not chosen left out; mandoc's lint passes. The controls: the same function no
/// errno-wrapper keeps FreeBSD's name; ERRORS carried by paragraph on the wrapper is written as
/// the values too.
#[test]
fn an_errno_wrappers_errors_are_written_as_the_values_it_returns() {
    let scratch = Scratch::new("kernel");
    let mut docs = tree(&scratch, &page());
    let i = inputs();
    let doc = names(json!({"carry": [{"section": "ERRORS", "errors": ["ENOENT"]}]}));
    docs.carried = transpose_for(&docs, &doc, &i);
    let lib = library(&i, &doc, &docs);
    let text = manuals::page(&lib, &nid()).expect("a page");
    assert!(
        section(&text, "SYNOPSIS").contains(".In orbis/kernel_error.h\n"),
        "{text}"
    );
    let errors = section(&text, "ERRORS");
    assert!(
        errors.contains(".It Er ORBIS_KERNEL_ERROR_ENOENT Pq 0x80020002\n"),
        "{errors}"
    );
    let read = joined(errors);
    // Owner, 2026-10-10: one sentence over the list, one under it: facts, not history.
    assert!(
        read.contains("On failure it returns one of these (orbis/kernel_error.h):"),
        "{read}"
    );
    assert!(
        read.contains(
            "The entry above is Free\\&BSD's, from unlink(2) at c0ffee00c0ff; its notice is in \
             man/LICENSE-Free\\&BSD. Which of them the console returns is not measured."
        ),
        "{read}"
    );
    assert!(!read.contains("As Free\\&BSD lists them"), "{read}");
    assert!(!read.contains("matched to the function"), "{read}");
    assert!(
        !errors.contains("EBADF") && !errors.contains("Bq Er"),
        "{errors}"
    );
    let mut pages = BTreeMap::new();
    pages.insert(
        manuals::file(atlas_generate::platform::ORBIS, "sceKernelUnlink"),
        text.clone(),
    );
    let known = |n: &str, s: &str| docs.has_page(n, s) || (n, s) == ("rmdir", "2");
    assert_eq!(
        Vec::<String>::new(),
        manuals::lint(&mandoc(), &pages, &known).expect("mandoc runs")
    );
    let rendered = rendered_section(&rendered(&text), "ERRORS");
    assert!(
        words(&rendered).contains("ORBIS_KERNEL_ERROR_ENOENT (0x80020002) Nothing is at path."),
        "{rendered}"
    );

    // Control: by paragraph, the wrapper's error is still the value it returns.
    let by_paragraph = names(json!({"carry": carry_of(&page(), &[("ERRORS", &[0])])}));
    docs.carried = transpose_for(&docs, &by_paragraph, &i);
    let lib = library(&i, &by_paragraph, &docs);
    let text = manuals::page(&lib, &nid()).expect("a page");
    assert!(
        section(&text, "ERRORS").contains(".It Er ORBIS_KERNEL_ERROR_ENOENT Pq 0x80020002\n"),
        "{text}"
    );

    // Control: no errno-wrapper, FreeBSD's name as the page has it, and no kernel_error.h.
    let mut plain = i.measured.measured.clone();
    plain["functions"][nid()]
        .as_object_mut()
        .expect("a record")
        .remove("errno_wrapper");
    let lib = Library {
        measured: &plain,
        ..library(&i, &by_paragraph, &docs)
    };
    let text = manuals::page(&lib, &nid()).expect("a page");
    assert!(
        section(&text, "ERRORS").contains(".It Bq Er ENOENT\n"),
        "{text}"
    );
    assert!(!text.contains("kernel_error.h"), "{text}");
}

/// decision-20: PS5 has no kernel error map. The same errno-wrapper measured on PS5 (its image
/// names the platform) carries ERRORS as FreeBSD's names, says that they are not mapped, and names
/// no kernel_error.h; its page is PS5's (`.Os PS5`, `<prospero/libkernel.h>`, its notice in
/// man/LICENSE-FreeBSD), and its page uses no orbis/ header. The control is PS4's page of the
/// same measurement and entry, which names each error by its kernel error.
#[test]
fn on_ps5_an_errno_wrappers_errors_stay_freebsds_and_say_they_are_not_mapped() {
    let scratch = Scratch::new("kernel-ps5");
    let mut docs = tree(&scratch, &page());
    let i = inputs();
    let doc = names(json!({"carry": [{"section": "ERRORS", "errors": ["ENOENT"]}]}));
    docs.carried = transpose_for(&docs, &doc, &i);
    let mut ps5 = i.measured.measured.clone();
    ps5["image"]["platform"] = json!("ps5");
    let lib = Library {
        measured: &ps5,
        ..library(&i, &doc, &docs)
    };
    let text = manuals::page(&lib, &nid()).expect("a page");
    assert!(text.contains("\n.Os PS5\n"), "{text}");
    assert!(
        section(&text, "SYNOPSIS").contains(".In prospero/libkernel.h\n"),
        "{text}"
    );
    assert!(!text.contains("kernel_error.h"), "{text}");
    assert!(
        !text.contains("orbis/") && !text.contains("ORBIS_"),
        "{text}"
    );
    let errors = section(&text, "ERRORS");
    assert!(errors.contains(".It Bq Er ENOENT\n"), "{errors}");
    // As mdoc has it: a BSD's name split so mandoc asks for no macro.
    let said = words(atlas_generate::platform::NO_KERNEL_ERRORS).replace("FreeBSD", "Free\\&BSD");
    let read = words(&joined(errors));
    assert!(read.contains(&said), "{read}");
    assert!(read.contains("man/LICENSE-Free\\&BSD."), "{read}");

    // Control: PS4's page of the same entry names the values, under orbis/kernel_error.h.
    let four = manuals::page(&library(&i, &doc, &docs), &nid()).expect("a page");
    assert!(four.contains(".In orbis/kernel_error.h\n"), "{four}");
    assert!(!words(&joined(section(&four, "ERRORS"))).contains(&said));
}

/// sceKernelUnlink carrying DESCRIPTION's first paragraph and ERRORS' first list, from a page of
/// this test's: each carried section says whose it is, from which page at which commit and how it
/// was matched; only the chosen paragraphs are in it; the page's function name is Sony's; the page's
/// notice is in the source and in LICENSE-FreeBSD; mandoc's lint passes. The control: the same entry
/// carrying nothing has none of it.
#[test]
fn a_carried_paragraph_is_freebsds_marked_named_for_sony_and_under_its_notice() {
    let scratch = Scratch::new("page");
    let mut docs = tree(&scratch, &page());
    let i = inputs();
    let doc =
        names(json!({"carry": carry_of(&page(), &[("DESCRIPTION", &[0]), ("ERRORS", &[0])])}));
    let lib = library(&i, &doc, &docs);

    // Not transposed yet: refused, naming what writes it; the pages read only what is transposed.
    let err = manuals::page(&lib, &nid()).expect_err("not transposed");
    assert!(err.contains("run atlas-cli external-freebsd-man"), "{err}");

    let files = transpose_for(&docs, &doc, &i);
    docs.carried = files.clone();
    let lib = library(&i, &doc, &docs);
    let text = manuals::page(&lib, &nid()).expect("a page");

    for name in ["DESCRIPTION", "ERRORS"] {
        let s = section(&text, name);
        let read = joined(s);
        // sceKernelUnlink is an errno-wrapper: its ERRORS says whose it is shorter (decision-17;
        // owner, 2026-10-10), its notice still named.
        if name == "ERRORS" {
            assert!(
                read.contains(
                    "The paragraph above is Free\\&BSD's, from unlink(2) at c0ffee00c0ff; its \
                     notice is in man/LICENSE-Free\\&BSD. Which of them the console returns is \
                     not measured."
                ),
                "{s}"
            );
            assert!(!read.contains("matched to the function"), "{s}");
            continue;
        }
        assert!(
            read.contains("The paragraph above is Free\\&BSD's, from its page unlink(2)"),
            "{s}"
        );
        // FreeBSD's text first, its origin below it, last in the section.
        let origin = s.find("The paragraph above").expect("the origin");
        assert!(
            s.find(".Fn sceKernelUnlink\n").expect("the text") < origin,
            "{s}"
        );
        assert!(s.trim_end().ends_with("man/LICENSE-Free\\&BSD."), "{s}");
        assert!(read.contains("at c0ffee00c0ff"), "{s}");
        assert!(
            read.contains("matched to the function by measurement"),
            "{s}"
        );
        assert!(s.contains(".Fn sceKernelUnlink\n"), "{s}");
        assert!(!s.contains(".Fn unlink\n"), "{s}");
        assert!(!s.contains("unlinkat"), "the paragraph not chosen: {s}");
    }
    assert!(section(&text, "ERRORS").contains("Not even a link."));
    assert!(!section(&text, "RETURN VALUES").contains("Rv"), "{text}");
    let head = &text[..text.find(".Dd ").expect(".Dd")];
    assert!(
        head.contains(".\\\" Copyright (c) 2026 the ps4-abi test of decision-40."),
        "{head}"
    );
    assert!(
        joined(section(&text, "SEE ALSO")).contains("only the sections marked as its are carried")
    );

    let mut pages = BTreeMap::new();
    pages.insert(
        manuals::file(atlas_generate::platform::ORBIS, "sceKernelUnlink"),
        text.clone(),
    );
    let known = |n: &str, s: &str| docs.has_page(n, s) || (n, s) == ("rmdir", "2");
    assert_eq!(
        Vec::<String>::new(),
        manuals::lint(&mandoc(), &pages, &known).expect("mandoc runs")
    );

    let manual = manuals::Manual {
        library: "libkernel".into(),
        target: atlas_generate::platform::ORBIS,
        nid: nid(),
        name: "sceKernelUnlink".into(),
        header: String::new(),
        see_also: Vec::new(),
        text: text.clone(),
        evidence: Vec::new(),
        carried: manuals::carried(&lib, &nid()).expect("carried"),
    };
    let licence = manuals::notices(&docs, std::slice::from_ref(&manual))
        .unwrap()
        .render();
    assert!(licence.contains("\nCopyright (c) 2026 the ps4-abi test of decision-40.\n"));
    assert!(licence.contains(COMMIT));
    assert!(licence.contains("lib/libc/sys/unlink.2"));
    assert_eq!(
        licence,
        manuals::notices(&docs, std::slice::from_ref(&manual))
            .unwrap()
            .render()
    );
    let path = scratch.0.join("lib/libc/sys/unlink.2");
    std::fs::write(&path, page().replace(NOTICE, "")).unwrap();
    assert!(manuals::notices(&docs, std::slice::from_ref(&manual)).is_err());
    std::fs::write(&path, page()).unwrap();

    // Control: carrying nothing.
    let plain = names(json!({}));
    let lib = library(&i, &plain, &docs);
    let text = manuals::page(&lib, &nid()).expect("a page");
    assert!(!text.contains("paragraph above"), "{text}");
    assert!(!text.contains("Copyright"), "{text}");
    assert!(joined(section(&text, "SEE ALSO")).contains("nothing of it is copied here"));
    let manual = manuals::Manual {
        carried: None,
        ..manual
    };
    assert!(manuals::notices(&docs, &[manual])
        .unwrap()
        .render()
        .is_empty());
}

/// A carried section's text comes first and its origin below it, naming as many paragraphs as are
/// carried and none of Sony's own text before them: DESCRIPTION carries both of unlink's paragraphs
/// under a person's doc, ERRORS one. The controls: the old order (the origin before FreeBSD's
/// lines) is not what the page has, and the person's doc is above both paragraphs, outside the
/// count.
#[test]
fn a_carried_sections_text_comes_first_and_its_origin_below_it_counting_its_paragraphs() {
    let scratch = Scratch::new("order");
    let mut docs = tree(&scratch, &page());
    let i = inputs();
    let doc = names(json!({
        "doc": "Sony's own words of the test.",
        "carry": carry_of(&page(), &[("DESCRIPTION", &[0, 1]), ("ERRORS", &[0])]),
    }));
    docs.carried = transpose_for(&docs, &doc, &i);
    let lib = library(&i, &doc, &docs);
    let text = manuals::page(&lib, &nid()).expect("a page");

    let d = section(&text, "DESCRIPTION");
    let ours = d.find("Sony's own words").expect("the person's doc");
    let first = d.find("takes away the entry").expect("the first paragraph");
    let second = d
        .find("takes it away relative")
        .expect("the second paragraph");
    let origin = d
        .find("The two paragraphs above are Free\\&BSD's")
        .unwrap_or_else(|| panic!("the origin, counting two: {d}"));
    assert!(ours < first && first < second && second < origin, "{d}");
    assert!(
        joined(d).contains("They describe Free\\&BSD's function"),
        "{d}"
    );
    assert!(d.trim_end().ends_with("man/LICENSE-Free\\&BSD."), "{d}");
    // Control: the old order, the origin first and FreeBSD's lines after it, is gone.
    assert!(!d.contains("The rest of this section"), "{d}");
    assert!(
        !d.contains("The three paragraphs"),
        "the person's doc is not counted: {d}"
    );

    let e = section(&text, "ERRORS");
    let origin = e.find("The paragraph above is").expect("one paragraph");
    assert!(e.find("call fails if").expect("the text") < origin, "{e}");
}

/// ps4-abi decision-40's amendment: a person's `freebsd_page` chooses the header's `.Nd` block, marked
/// matched by a person with its source in the provenance, from the one line the transposition
/// reads of the page; `none` removes the block; a carry alone changes nothing. Each against the
/// header of the entry with neither.
#[test]
fn a_persons_page_chooses_the_headers_line_and_none_removes_it() {
    let scratch = Scratch::new("header");
    let mut docs = tree(&scratch, &page());
    let i = inputs();
    let block = |doc: &Map<String, Value>, docs: &Docs| {
        atlas_generate::generate::function_block(
            &i.measured.measured,
            doc,
            support::pinned().headers(),
            &nid(),
            &i.names,
            "names/libkernel.yaml",
            "measured/libkernel.json",
            Some(docs),
        )
        .expect("a block")
        .join("\n")
    };
    let plain = block(&names(json!({})), &docs);
    assert!(
        plain.contains("FreeBSD unlink(2) at c0ffee00c0ff"),
        "{plain}"
    );
    assert!(
        plain.contains("matched by the errno-wrapper template"),
        "{plain}"
    );

    let carried = block(
        &names(json!({"carry": carry_of(&page(), &[("DESCRIPTION", &[0])])})),
        &docs,
    );
    assert_eq!(plain, carried, "a carry alone");

    let none = block(
        &names(json!({
            "freebsd_page": "none",
            "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"},
                        {"for": ["freebsd_page"], "kind": "reading", "image": "libkernel.sprx", "at": "0x0"}],
        })),
        &docs,
    );
    assert!(!none.contains("@brief"), "{none}");
    let none_doc = names(json!({
        "freebsd_page": "none",
        "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"},
                    {"for": ["freebsd_page"], "kind": "reading", "image": "libkernel.sprx", "at": "0x0"}],
    }));
    // The source is the evidence's (ATL-34), which the header links.
    let evidence = atlas_generate::generate::function_provenance_of(
        &i.measured.measured,
        &none_doc,
        &nid(),
        &i.names,
        "names/libkernel.yaml",
        "measured/libkernel.json",
    )
    .expect("provenance")
    .sentences
    .join("\n");
    assert!(
        evidence.contains("source of the freebsd_page: reading libkernel.sprx 0x0"),
        "{evidence}"
    );

    let intro = names(json!({
        "freebsd_page": "intro(2)",
        "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"},
                    {"for": ["freebsd_page"], "kind": "freebsd", "commit": "c0ffee00c0ff", "at": "lib/libc/sys/intro.2"}],
    }));
    // Not transposed: no line of its to take, so no block of FreeBSD's.
    let bare = block(&intro, &docs);
    assert!(!bare.contains("@brief"), "control, not transposed: {bare}");
    let files = transpose_for(&docs, &intro, &i);
    let dir = scratch.0.join("man");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(
        dir.join(freebsd_carry::MATCHED),
        &files[freebsd_carry::MATCHED],
    )
    .expect("w");
    docs.matched = freebsd_carry::read_matched(&dir).expect("read back");
    let theirs = block(&intro, &docs);
    assert!(
        theirs.contains("@brief introduction to the test's calls"),
        "{theirs}"
    );
    assert!(
        theirs.contains(
            "FreeBSD intro(2) at c0ffee00c0ff (lib/libc/sys/intro.2), matched by a person"
        ),
        "{theirs}"
    );
    let evidence = atlas_generate::generate::function_provenance_of(
        &i.measured.measured,
        &intro,
        &nid(),
        &i.names,
        "names/libkernel.yaml",
        "measured/libkernel.json",
    )
    .expect("provenance")
    .sentences
    .join("\n");
    assert!(
        evidence.contains("source of the freebsd_page: freebsd c0ffee00c0ff lib/libc/sys/intro.2"),
        "{evidence}"
    );
}

// --- the owner's example, on the pinned tree -------------------------------------------------------

/// ps4-abi decision-40's amendment, on FreeBSD 11's unlink(2) as pinned: sceKernelUnlink (the
/// synthetic libkernel's errno-wrapper over syscall 10) carries
/// DESCRIPTION's first paragraph and the first list of ERRORS, the paragraphs chosen by default; the
/// page renders with unlink's text as Sony's and nothing of unlinkat's, and passes the lint. The
/// control: unlinkat's paragraph of ERRORS, chosen too, is refused naming `fd`.
#[test]
fn sce_kernel_unlink_carries_the_pinned_unlink_2s_first_paragraphs() {
    // The pinned trees alone, their descriptions transposed from them (tests/kernel).
    let mut docs = kernel::pinned_docs().clone();
    docs.live = true;
    let i = inputs();
    let known = |n: &str| i.names.get(n).cloned();
    let record = i.measured.measured["functions"].get(nid());
    let plain = names(json!({}));
    let m = freebsd_carry::matched(&docs, &nid(), record, plain["functions"].get(0), &known)
        .expect("unlink(2), by measurement");
    assert_eq!("lib/libc/sys/unlink.2", m.page);
    let pinned = docs.page_text(&m).expect("the pinned page");
    let entry = &plain["functions"][0];
    let text = freebsd_carry::of_page(&pinned);
    let d = freebsd_carry::default_paragraphs(entry, &text.sections["DESCRIPTION"]);
    let e = freebsd_carry::default_paragraphs(entry, &text.sections["ERRORS"]);
    assert_eq!(vec![text.sections["DESCRIPTION"][0].id.clone()], d);
    assert_eq!(vec![text.sections["ERRORS"][0].id.clone()], e);
    // The ids docs/names-schema.md's example shows.
    assert_eq!(
        (vec!["eec4537d".to_string()], vec!["2d0101b6".to_string()]),
        (d.clone(), e.clone())
    );

    let doc =
        names(json!({"carry": carry_of(&pinned, &[("DESCRIPTION", &[0]), ("ERRORS", &[0])])}));
    let measured = i.measured.measured.clone();
    assert_eq!(
        Vec::<(String, String)>::new(),
        faults(&doc, &measured, &docs)
    );
    let refused = faults(
        &names(json!({"carry": carry_of(&pinned, &[("ERRORS", &[0, 1])])})),
        &measured,
        &docs,
    );
    assert_eq!(
        vec![(
            "functions.sceKernelUnlink.carry[0]".to_string(),
            "carry-unknown-parameter".to_string()
        )],
        refused,
        "control"
    );

    // Transposed, and read back as `ps4-abi manuals` reads it.
    docs.live = false;
    docs.carried = transpose_for(&docs, &doc, &i);
    let lib = library(&i, &doc, &docs);
    let page = manuals::page(&lib, &nid()).expect("a page");
    let mut pages = BTreeMap::new();
    pages.insert(
        manuals::file(atlas_generate::platform::ORBIS, "sceKernelUnlink"),
        page.clone(),
    );
    let known = |n: &str, s: &str| docs.has_page(n, s);
    assert_eq!(
        Vec::<String>::new(),
        manuals::lint(&mandoc(), &pages, &known).expect("mandoc runs")
    );
    let lines = rendered(&page);
    let description = rendered_section(&lines, "DESCRIPTION");
    let errors = rendered_section(&lines, "ERRORS");
    eprintln!("DESCRIPTION\n{description}\nERRORS\n{errors}");
    let d = words(&description);
    assert!(
        d.contains("The sceKernelUnlink() system call removes the link named by path"),
        "{d}"
    );
    assert!(!d.contains("unlinkat"), "{d}");
    let e = words(&errors);
    assert!(e.contains("The sceKernelUnlink() succeeds unless:"), "{e}");
    // decision-17: an errno-wrapper's error as the value it returns.
    assert!(e.contains("ORBIS_KERNEL_ERROR_ENOTDIR (0x80020014)"), "{e}");
    assert!(!e.contains("EBADF") && !e.contains("unlinkat"), "{e}");
}

// --- the transposition ---------------------------------------------------------------------------

/// A transposed file is the page's notice and the paragraphs chosen, byte for byte, and nothing
/// else of the page; a line edited in it is caught as the gate catches it.
#[test]
fn a_transposed_paragraph_is_the_pages_and_an_edited_line_is_caught() {
    let scratch = Scratch::new("transpose");
    let text = page();
    let docs = tree(&scratch, &text);
    let i = inputs();
    let doc = names(json!({"carry": carry_of(&text, &[("ERRORS", &[0])])}));
    let files = transpose_for(&docs, &doc, &i);
    let (name, file) = files
        .iter()
        .find(|(n, _)| n.starts_with(freebsd_carry::SUBDIR))
        .expect("a transposed page");
    assert_eq!("sections/c0ffee00c0ff/lib/libc/sys/unlink.2", name);
    assert!(file.contains(NOTICE), "{file}");
    let first = &freebsd_carry::of_page(&text).sections["ERRORS"][0];
    assert!(
        file.ends_with(&format!("{}\n", first.lines.join("\n"))),
        "{file}"
    );
    assert!(
        !file.contains("EBADF") && !file.contains(".Sh DESCRIPTION"),
        "{file}"
    );
    // Read back, the paragraph is the page's, its id its own.
    let back = freebsd_carry::of_transposed(file);
    assert_eq!(first, &back.sections["ERRORS"][0]);
    assert_eq!(
        first.id,
        freebsd_carry::paragraph_id(&back.sections["ERRORS"][0].lines)
    );

    let out = Scratch::new("transpose-out");
    for (n, t) in &files {
        let path = out.0.join(n);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, t).expect("write");
    }
    assert_eq!(
        Vec::<String>::new(),
        atlas_external::freebsd_doc::stale(&out.0, &files)
    );
    let path = out.0.join(name);
    let edited = file.replace("Nothing is at", "Nothing at all is at");
    assert_ne!(&edited, file);
    std::fs::write(&path, edited).expect("write");
    let found = atlas_external::freebsd_doc::stale(&out.0, &files);
    assert_eq!(1, found.len(), "{found:?}");
    assert!(found[0].contains("unlink.2"), "{found:?}");
}
