// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The manual page's fields (ps4-abi decision-33, ABI-134): the return doc, an error, a see_also with its
//! proposals, each committed through the workbench with the source it asks for, and the page
//! `ps4-abi manuals` would write from the unsaved edits. On a libkernel written for the tests
//! (decision-22, [`KERNEL`]), read back from the file saved.

mod support;

use std::path::PathBuf;

use atlas_app::workbench::{On, Target, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_choices::names;
use atlas_shared::nid;
use serde_json::{json, Value};

const RUN: &str = "2026-09-24-orb93b";

/// The libkernel names file WRITTEN FOR THE TESTS: sceKernelUnlink, declared with one sourced
/// pointer, and sceKernelUsleep, declared with one sourced integer.
const KERNEL: &str = r#"schema: "ps4-abi-names/1"
library: "libkernel"

functions:
- function: "sceKernelUnlink"
  returns: "int32_t"
  params:
  - {"name": "path", "type": "const char *", "sources": [{"for": ["name", "type"], "kind": "reading", "image": "libkernel.sprx", "at": "0x100", "note": "a source written for a test"}]}
  sources:
  - {"for": ["returns"], "kind": "measurement", "fact": "a 32-bit return, written for the tests"}
- function: "sceKernelUsleep"
  returns: "int32_t"
  params:
  - {"name": "microseconds", "type": "uint32_t", "sources": [{"for": ["name", "type"], "kind": "reading", "image": "libkernel.sprx", "at": "0x200", "note": "a source written for a test"}]}
  sources:
  - {"for": ["returns"], "kind": "measurement", "fact": "a 32-bit return, written for the tests"}
"#;

/// The libkernel measured FOR THE TESTS beside [`KERNEL`]: each of its functions one argument
/// exactly (`class` of each), not variadic, returning at 32 bits.
fn measured() -> Value {
    let fact = |v: u64| {
        json!({"value": v, "callers": ["some.sprx:fn_10:0x20"], "source": "written for the tests",
               "assumes": "a test", "method": "written for the tests", "task": "ABI-1"})
    };
    let record = |name: &str, address: &str, class: &str| {
        json!({"nid": nid(name), "library": "libkernel", "address": address,
               "arity": {"floor": fact(1), "ceiling": fact(1)},
               "float_arity": {"ceiling": fact(0)}, "stack_arity": {"ceiling": fact(0)},
               "classes": [{"position": 0, "class": class, "method": "written for the tests",
                            "task": "ABI-1"}],
               "variadic": {"value": false, "method": "written for the tests", "task": "ABI-6"},
               "returns": [{"bits": 32, "by": "instruction", "at": address, "ret_at": address,
                            "method": "written for the tests", "task": "ABI-18"}],
               "not_established": {}})
    };
    json!({"schema": "orbatlas/1", "library": "libkernel", "module": "libkernel",
        "image": {"firmware": "11.00", "name": "libkernel.sprx", "sha256": "3a".repeat(32),
                  "source_path": "/system/common/lib/libkernel.sprx"},
        "functions": {nid("sceKernelUnlink"): record("sceKernelUnlink", "0x100", "pointer"),
                      nid("sceKernelUsleep"): record("sceKernelUsleep", "0x200", "int")}})
}

struct Scratch(atlas_testkit::temp::TempDir);

impl Scratch {
    /// [`KERNEL`] and [`measured`], their ps4libdoc names, and one console run recorded in
    /// hardware/.
    fn new(_name: &str) -> Scratch {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        for sub in ["names", "measured", "hardware"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        std::fs::write(dir.join("names/libkernel.yaml"), KERNEL).expect("write");
        support::ime::write_doc(&dir.join("measured/ps4/libkernel"), &measured());
        support::ime::ps4libdoc(&dir, &["sceKernelUnlink", "sceKernelUsleep"]);
        std::fs::write(
            dir.join(format!("hardware/{RUN}.json")),
            json!({"schema": "ps4-abi-hw-run/1", "run": RUN}).to_string(),
        )
        .expect("write");
        Scratch(dir)
    }

    fn names(&self) -> PathBuf {
        self.0.join("names/libkernel.yaml")
    }
}

fn docs() -> atlas_external::freebsd_doc::Docs {
    static DOCS: std::sync::OnceLock<atlas_external::freebsd_doc::Docs> =
        std::sync::OnceLock::new();
    DOCS.get_or_init(|| {
        atlas_external::freebsd_doc::Docs::load(&support::settings().trees, support::freebsd_man())
            .expect("the pinned trees and external/freebsd-man")
    })
    .clone()
}

/// libkernel from the scratch names and measurement, with ps4libdoc's names and FreeBSD's
/// descriptions; sceKernelUnlink selected.
fn wb(s: &Scratch) -> Workbench {
    let session = Session::open(
        NamesPath::new(s.names()).expect("a names path"),
        &s.0.join("measured/ps4/libkernel"),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_external(&s.0.join("external/ps4libdoc"))
    .expect("external/ps4libdoc reads")
    .with_docs(Ok(docs()));
    let wb = Workbench::new(session).with_mandoc(&support::settings().mandoc);
    assert!(
        wb.marks().rows.iter().any(|r| r.nid == unlink()),
        "measured"
    );
    wb
}

fn unlink() -> String {
    atlas_shared::nid("sceKernelUnlink")
}

/// sceKernelUnlink's entry as the file on disk has it.
fn saved(s: &Scratch) -> Value {
    let doc = names::read(&std::fs::read_to_string(s.names()).expect("saved")).expect("reads");
    doc["functions"]
        .as_array()
        .expect("functions")
        .iter()
        .find(|e| e["function"] == "sceKernelUnlink")
        .expect("the entry")
        .clone()
}

/// `text` set for `target` with its source in one edit (ps4-abi ABI-136.19): the run recorded, as the form
/// for `part` offers it. The control: the text alone is refused.
fn with_source(wb: &mut Workbench, target: Target, text: &str, part: &str) {
    assert!(
        wb.commit(On::Function(&unlink()), target, text).is_err(),
        "{part} alone is refused"
    );
    let form = wb.source_form(&unlink(), part, None).expect("a form");
    // The scratch run's record names no call, so none called the function: the form says how a
    // run is made, and the run in hardware/ is cited by its id.
    let runs = &form
        .kinds
        .iter()
        .find(|k| k.kind == "console-run")
        .expect("a console run is offered")
        .level;
    assert_eq!(Some(atlas_app::source_form::NO_RUN), runs.none.as_deref());
    let pick = json!({"kind": "console-run", "run": RUN})
        .as_object()
        .cloned()
        .expect("a pick");
    let done = wb
        .sourced(&unlink(), target, text, &pick, &[])
        .expect("set with its source");
    assert_eq!(None, done.then, "{}", done.message);
}

/// The return doc, two errors and two see_also are each committed, the prose with its source, a
/// see_also from the proposal and one typed; the file saved holds them and the check agrees.
#[test]
fn each_manual_field_is_committed_and_saved() {
    let s = Scratch::new("edit");
    let mut wb = wb(&s);

    with_source(
        &mut wb,
        Target::ReturnsDoc,
        "Zero once the entry is gone.",
        "returns_doc",
    );
    with_source(
        &mut wb,
        Target::Error,
        "ENOENT The path names nothing.",
        "errors",
    );
    with_source(
        &mut wb,
        Target::Error,
        "0x80020002 The same, as SCE returns it.",
        "errors",
    );

    // The matched FreeBSD page is proposed.
    let proposed = wb.session.see_also_proposals(&unlink());
    assert_eq!(Some("unlink(2)"), proposed.first().map(String::as_str));
    // ATL-59.17: each says why: the page matched, in its tree; a declared name sharing the start
    // of this one's, the start named. ATL-63: the start ends at a word boundary and is longer
    // than the prefix the library shares, so sceKernelUsleep, which shares only sceKernel, is not
    // proposed.
    let why = wb.see_also_why(&unlink());
    assert_eq!(
        proposed,
        why.iter().map(|p| p.page.clone()).collect::<Vec<_>>()
    );
    assert!(
        matches!(&why[0].why, atlas_api::SeeAlsoWhy::Matched { tree, by_person: false }
            if tree.starts_with("FreeBSD ")),
        "{:?}",
        why[0]
    );
    for p in &why[1..] {
        let atlas_api::SeeAlsoWhy::NameStart { start } = &p.why else {
            panic!("{p:?}");
        };
        let name = p.page.split('(').next().unwrap_or("");
        assert!(
            "sceKernelUnlink".starts_with(start.as_str()) && name.starts_with(start.as_str()),
            "{p:?}"
        );
        let boundary = |s: &str| atlas_choices::see_also::word_boundary(s, start.len());
        assert!(boundary("sceKernelUnlink") || boundary(name), "{p:?}");
        assert!(start.len() > "sceKernel".len(), "{p:?}");
    }
    assert!(
        !proposed.iter().any(|p| p == "sceKernelUsleep(3)"),
        "{proposed:?}"
    );
    let added = wb
        .commit(On::Function(&unlink()), Target::SeeAlso, &proposed[0])
        .expect("added");
    assert_eq!(None, added.then, "{}", added.message);
    // A declared function, typed.
    wb.commit(
        On::Function(&unlink()),
        Target::SeeAlso,
        "sceKernelUsleep(3)",
    )
    .expect("added");

    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");

    let entry = saved(&s);
    assert_eq!("Zero once the entry is gone.", entry["returns_doc"]);
    assert_eq!(
        json!([
            {"code": "ENOENT", "text": "The path names nothing."},
            {"code": "0x80020002", "text": "The same, as SCE returns it."}
        ]),
        entry["errors"]
    );
    assert_eq!(
        json!(["unlink(2)", "sceKernelUsleep(3)"]),
        entry["see_also"]
    );
    let sources = entry["sources"].as_array().expect("sources");
    for part in ["returns_doc", "errors"] {
        assert!(
            sources.iter().any(|x| x["for"] == json!([part])
                && x["kind"] == "console-run"
                && x["run"] == RUN),
            "{part}: {sources:?}"
        );
    }

    // An error's code alone removes it, the error left keeping its source; the same see_also
    // again removes it.
    wb.commit(On::Function(&unlink()), Target::Error, "ENOENT")
        .expect("removed");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let removed = wb
        .commit(On::Function(&unlink()), Target::SeeAlso, "unlink(2)")
        .expect("removed");
    assert_eq!("see also removed", removed.message);
    wb.save(&[]);
    let entry = saved(&s);
    assert_eq!(1, entry["errors"].as_array().map_or(0, Vec::len));
    assert_eq!(json!(["sceKernelUsleep(3)"]), entry["see_also"]);
}

/// atl-107.97: a file with a doc that copies a FreeBSD page is refused at its save, with the words,
/// and stays as it is, whether the file names the page or the measurement alone matches a function
/// to it, in every pinned tree. The controls: the same doc where nothing refers to the page, and
/// other words where the file does, are saved.
#[test]
fn a_text_copied_from_the_page_the_file_names_refuses_the_save_with_controls() {
    let trees = docs();
    // Two lines of prose of the page in tree `at`, no eight words of which any other tree's page
    // has in a row.
    let runs = atlas_choices::published::shapes::runs;
    let copy_of = |name: &str, at: usize| {
        let pages: Vec<String> = trees
            .trees
            .iter()
            .map(|t| {
                let paths = atlas_external::freebsd_doc::page_paths(t, name, "2");
                std::fs::read_to_string(paths.first().expect("the page")).expect("reads")
            })
            .collect();
        let others: Vec<_> = (0..pages.len())
            .filter(|i| *i != at)
            .map(|i| runs(&pages[i]))
            .collect();
        let prose: Vec<&str> = pages[at]
            .lines()
            .skip_while(|l| *l != ".Sh DESCRIPTION")
            .collect();
        let two = prose
            .windows(2)
            .filter(|two| two.iter().all(|l| !l.starts_with('.')))
            .map(|two| two.join(" "))
            .find(|two| {
                let said = runs(two);
                !said.is_empty() && others.iter().all(|o| o.is_disjoint(&said))
            });
        two.map(|two| format!("It says {} here.", two.replace(['.', ':', ','], "")))
    };
    let mut cases = vec![
        (
            "Takes the entry away.".to_string(),
            json!(["rename(2)"]),
            false,
        ),
        ("Takes the entry away.".to_string(), json!(null), false),
    ];
    let mut later = 0;
    for at in 0..trees.trees.len() {
        // sceKernelUnlink is matched to unlink(2) by its export name; nothing here to munmap(2).
        let copies = copy_of("unlink", at).map(|copy| (copy, json!(null), true));
        cases.extend(copies.into_iter().inspect(|_| later += at));
        if let Some(copy) = copy_of("munmap", at) {
            later += at;
            cases.push((copy.clone(), json!(["munmap(2)"]), true));
            cases.push((copy, json!(null), false));
        }
    }
    assert!(later > 0, "a page that differs in the later tree");
    for (doc, see_also, refused) in &cases {
        let refused = *refused;
        let s = Scratch::new("copied");
        let mut names = names::read(KERNEL).expect("reads");
        let entry = &mut names["functions"][0];
        entry["doc"] = json!(doc);
        if !see_also.is_null() {
            entry["see_also"] = see_also.clone();
        }
        entry["sources"][0] = json!({"for": ["returns", "doc"], "kind": "reading",
            "image": "libkernel.sprx", "at": "0x100"});
        std::fs::write(s.names(), names::write(&names, "")).expect("write");
        let before = std::fs::read(s.names()).expect("read");
        let mut wb = wb(&s);
        // The session's own list reads no FreeBSD page; what a save is refused by does.
        wb.session
            .set_note(&unlink(), "Another edit.")
            .expect("an edit elsewhere is taken");
        let saved = wb.save(&[]);
        let said: Vec<&str> = saved
            .results
            .iter()
            .filter_map(|(_, r)| r.as_ref().err().map(String::as_str))
            .collect();
        let copied = |why: &&str| {
            why.contains("functions.sceKernelUnlink.doc: ")
                && why.contains("the doc of sceKernelUnlink says `")
                && why.contains("FreeBSD's own words")
        };
        assert_eq!(usize::from(refused), said.len(), "{doc}: {said:?}");
        assert!(said.iter().all(copied), "{said:?}");
        let after = std::fs::read(s.names()).expect("read");
        assert_eq!(refused, before == after, "{doc}");
    }
}

/// The controls: nothing is filled that was not committed (an empty see_also is refused), a
/// see_also naming nothing declared or pinned is refused, and a refusal changes neither the session
/// nor the file.
#[test]
fn nothing_is_filled_that_was_not_committed_and_a_refusal_writes_nothing() {
    let s = Scratch::new("cancel");
    let before = std::fs::read(s.names()).expect("read");
    let mut wb = wb(&s);
    let names = wb.session.names().clone();

    assert!(!wb.session.see_also_proposals(&unlink()).is_empty());
    assert_eq!("", wb.current(On::Function(&unlink()), Target::SeeAlso));
    assert!(
        wb.commit(On::Function(&unlink()), Target::SeeAlso, "")
            .is_err(),
        "an empty see_also was taken"
    );
    let refused = wb
        .commit(On::Function(&unlink()), Target::SeeAlso, "nosuchpage(2)")
        .expect_err("refused");
    assert!(refused.contains("neither"), "{refused}");

    assert_eq!(&names, wb.session.names());
    wb.save(&[]);
    assert_eq!(before, std::fs::read(s.names()).expect("read"));
}

/// The page `atlas-cli manuals` writes: before an edit, the man/ page atlas-generate's manuals give
/// the same data, rendered by the pinned mandoc; after one, the unsaved text is on it.
#[test]
fn the_manual_page_is_the_one_manuals_would_write_from_the_unsaved_edits() {
    let bin = support::settings().mandoc;
    assert!(
        bin.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        bin.display()
    );
    let s = Scratch::new("preview");
    let mut wb = wb(&s);
    let committed = wb.session.manual_page(&unlink()).expect("a page");
    let paths = atlas_generate::reader::Paths {
        measured: s.0.join("measured/ps4"),
        names: s.0.join("names"),
        external: s.0.join("external/ps4libdoc"),
        freebsd_man: support::freebsd_man().to_path_buf(),
        include: s.0.join("include"),
    };
    let (pages, _) = atlas_generate::outputs::manuals(&paths, &support::settings().pinned())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(Some(&committed), pages.get("orbis/man3/sceKernelUnlink.3"));

    let shown = wb.manual_page(&unlink(), 78);
    assert_eq!(
        atlas_generate::manuals::render(&bin, &committed, 78).expect("renders"),
        shown
    );
    assert!(
        shown.iter().any(|l| l.starts_with("SCEKERNELUNLINK(3)")),
        "{shown:?}"
    );

    with_source(
        &mut wb,
        Target::ReturnsDoc,
        "Zero once the entry is gone.",
        "returns_doc",
    );
    let text = wb.manual_page(&unlink(), 78).join("\n");
    assert!(text.contains("Zero once the entry is gone."), "{text}");
    assert_ne!(Ok(committed), wb.session.manual_page(&unlink()));
}

/// ATL-13: what the other libraries declare (their names, measurements, corpora and ps4libdoc's
/// names, read by `declared_beside`) is read once for the library open, not once per query, and an
/// edit, which writes nothing, leaves it; so does a save of the library alone (ATL-38), which
/// writes nothing it reads beside itself. The control: a save that writes another library has it
/// read again.
#[test]
fn what_the_other_libraries_declare_is_read_once_until_a_save() {
    let s = Scratch::new("beside");
    other_library(&s, 1);
    let mut wb = wb(&s);
    let read = |wb: &Workbench| wb.session.beside_read.get();
    // The save's check reads it, for a see_also naming a function another library declares
    // (ATL-63: SEE ALSO's proposals are of the library's own functions and read nothing beside
    // it; ATL-99: nor does the check of a see_also naming one of them).
    wb.session
        .toggle_see_also(&unlink(), "sceOtherFunction0(3)")
        .expect("a function declared beside");
    let probe = |wb: &Workbench| format!("{:?}", wb.session.check_faults());
    let first = probe(&wb);
    let start = read(&wb);
    assert!(start >= 1, "the check reads what the others declare");
    for _ in 0..5 {
        assert_eq!(first, probe(&wb));
    }
    assert_eq!(start, read(&wb), "a query read it again");
    with_source(
        &mut wb,
        Target::ReturnsDoc,
        "Zero once the entry is gone.",
        "returns_doc",
    );
    assert_eq!(first, probe(&wb));
    assert_eq!(start, read(&wb), "an edit read it again");
    wb.save(&[]);
    assert!(!wb.session.is_dirty(), "saved");
    assert_eq!(first, probe(&wb));
    assert_eq!(
        start,
        read(&wb),
        "a save of the library alone read it again"
    );
    // Control: once another library is written, the next query reads it again.
    wb.session.forget_beside(&["libSceTinyCaller".to_string()]);
    assert_eq!(first, probe(&wb));
    assert_eq!(
        start + 1,
        read(&wb),
        "a save of another library is not read past"
    );
}

/// A library beside libkernel in `s`, WRITTEN FOR THE TESTS: libSceOther, declaring `n` functions
/// sceOtherFunction0.. measured as sceKernelUsleep is.
fn other_library(s: &Scratch, n: usize) {
    let mut other =
        String::from("schema: \"ps4-abi-names/1\"\nlibrary: \"libSceOther\"\n\nfunctions:\n");
    for i in 0..n {
        other.push_str(&format!("- function: \"sceOtherFunction{i}\"\n"));
    }
    std::fs::write(s.0.join("names/libSceOther.yaml"), other).expect("write");
    let mut m = measured();
    let one = m["functions"][nid("sceKernelUsleep")].clone();
    m["library"] = json!("libSceOther");
    m["module"] = json!("libSceOther");
    m["image"]["name"] = json!("libSceOther.sprx");
    m["image"]["source_path"] = json!("/system/common/lib/libSceOther.sprx");
    m["functions"] = (0..n)
        .map(|i| {
            let name = format!("sceOtherFunction{i}");
            let mut r = one.clone();
            r["nid"] = json!(nid(&name));
            r["library"] = json!("libSceOther");
            (nid(&name), r)
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    crate::support::ime::write_doc(&s.0.join("measured/ps4/libSceOther"), &m);
}

/// ATL-63: a name-start SEE ALSO is longer than the prefix the library's own names share, however
/// many names the other libraries declare: with a library beside it declaring a dozen sceOther*
/// functions (so that sceKernel is no longer what most sce names share), sceKernelUsleep, which
/// shares only sceKernel with sceKernelUnlink, is still not proposed. The control: the other
/// library's functions are declared, a see_also may name one.
#[test]
fn a_name_start_is_held_to_the_prefix_of_the_library_alone() {
    let s = Scratch::new("prefix");
    other_library(&s, 12);
    let mut wb = wb(&s);
    let proposed = wb.session.see_also_proposals(&unlink());
    assert!(
        !proposed.iter().any(|p| p == "sceKernelUsleep(3)"),
        "{proposed:?}"
    );
    wb.session
        .toggle_see_also(&unlink(), "sceOtherFunction3(3)")
        .expect("declared beside");
}
