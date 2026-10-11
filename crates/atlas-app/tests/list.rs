// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-67, doc-5 §3, §5 and §6: the function list, its search and views, a function's status and
//! suggestions, the contradictions and where they lead, the libraries open, and a call followed and
//! returned from; every status by its mark. Each check has its control. Every test works on a
//! project of its own: the synthetic names document over the libSceIme measured for the tests
//! (support::ime, decision-22).

mod support;

mod bounds;

use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::marks::View;
use atlas_app::workbench::{grouped, Followed, Shown, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_shared::nid;
use serde_json::json;

/// sceImeGetPanelSize: named in the synthetic names file, floor 3, three pointers.
const PANEL_SIZE: &str = "ziPDcIjO0Vk";

/// A scratch directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-list-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// libSceIme with the synthetic names document the tests edit, and ps4libdoc's names when
/// `external`.
fn ime(dir: &Path, external: bool) -> Session {
    std::fs::copy(
        atlas_testkit::synthetic("libSceIme.names.yaml"),
        dir.join("names/libSceIme.yaml"),
    )
    .expect("copy");
    let path = NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path");
    // Bounds a test plants, so the document's fixed lists are exact (ps4-abi ABI-97).
    let measured = bounds::exact_measured(dir);
    let session = Session::open(path, &measured.join("libSceIme.json"))
        .expect("opens")
        .with_tools(support::tools().clone());
    if external {
        session
            .with_external(&support::ime::ps4libdoc(dir, &support::ime::known()))
            .expect("external/ps4libdoc reads")
    } else {
        session
    }
}

/// The rows the function list shows of every row: each row's mark and the name shown, its tag,
/// and `⚠` for a contradiction.
fn rows(wb: &Workbench) -> Vec<String> {
    listed(wb, View::All, "")
}

/// The rows `view` and `search` admit, grouped by progress as the list shows them.
fn listed(wb: &Workbench, view: View, search: &str) -> Vec<String> {
    let marks = wb.marks();
    let admitted = marks
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| view.admits(r) && (search.is_empty() || r.matches(search)))
        .map(|(i, _)| i);
    grouped(admitted, |i| (marks.rows[i].group, marks.rows[i].permille))
        .into_iter()
        .map(|i| {
            let r = &marks.rows[i];
            let mut out = format!("{} {}", r.mark(), r.shown());
            if let Some(tag) = &r.tag {
                out.push_str(&format!(" {tag}"));
            }
            if r.contradiction {
                out.push_str(" ⚠");
            }
            out
        })
        .collect()
}

/// The declaration of `nid` as shown, each part after its status's mark.
fn declared(wb: &Workbench, nid: &str) -> String {
    wb.session
        .declaration(nid)
        .map(|d| d.marked())
        .unwrap_or_else(|why| format!("○ {why}"))
}

// --- AC1: what the selection shows ------------------------------------------------------------------

/// The status after the declaration names the library, the NID, the address and whether it is
/// named, and the findings its facts. The control: another function asked for changes the status,
/// the declaration and the findings, so none of them comes from anything but the function named.
#[test]
fn the_status_the_declaration_and_the_findings_follow_the_function() {
    let dir = Scratch::new("layout");
    let wb = Workbench::new(ime(&dir.0, true));
    assert_eq!(
        vec!["libSceIme", "ziPDcIjO0Vk", "0x18a0", "✓ named"],
        wb.status(PANEL_SIZE)[..4].to_vec()
    );
    assert!(declared(&wb, PANEL_SIZE).contains("sceImeGetPanelSize("));
    let arity = &wb.findings(PANEL_SIZE)[0];
    assert_eq!(
        ("arity", "floor 3 .. ceiling 3 (1 caller(s))"),
        (arity.label.as_str(), arity.text.as_str())
    );

    let status = wb.status(&nid("sceImeOpen")).join(" · ");
    assert!(!status.contains("ziPDcIjO0Vk · 0x18a0"), "{status}");
    let open = declared(&wb, &nid("sceImeOpen"));
    assert!(open.contains("sceImeOpen("), "{open}");
    assert!(!open.contains("sceImeGetPanelSize("), "{open}");
    assert_ne!(
        "floor 3 .. ceiling 3 (1 caller(s))",
        wb.findings(&nid("sceImeOpen"))[0].text
    );
}

/// The parameters: each argument's row, its measurement and its suggestions ranked; the first
/// taken, the declaration names it. The control: parameter 0 has no suggestion, and taking one
/// there changes nothing.
#[test]
fn a_suggestion_under_a_parameter_is_taken_by_its_rank() {
    let dir = Scratch::new("suggest");
    let hints = dir.0.join("hints.json");
    std::fs::write(
        &hints,
        json!({"schema": "ps4-abi-hints/1", "library": "libSceIme", "functions": {
            PANEL_SIZE: {"name": "sceImeGetPanelSize", "strings": [],
            "hints": [{"position": 1, "word": "wide", "string": "panel wide=%d",
                       "image": "npxs/NPXS20001/eboot.bin", "function": "fn_100",
                       "log_at": "0x120", "call_at": "0x140"}]}}})
        .to_string(),
    )
    .expect("write");
    let session = ime(&dir.0, false).with_hints(&hints).expect("hints");
    let mut wb = Workbench::new(session);
    let (head, params) = wb.parameters(PANEL_SIZE);
    assert_eq!(Some("sceImeGetPanelSize"), head.name.as_deref());
    assert_eq!(
        Some("param"),
        params[0].declared.as_ref().and_then(|p| p.name.as_deref())
    );
    assert!(params[0].suggestions.is_empty());
    let s = &params[1].suggestions[0];
    assert_eq!(
        (1, "wide", "Sony's log string"),
        (s.rank, s.name.as_str(), s.backing[0].what.as_str())
    );
    assert!(!params[1].measure.is_empty());
    let before = wb.session.names()["functions"].clone();
    assert!(wb.session.take_suggestion(PANEL_SIZE, 0, 1).is_err());
    assert_eq!(before, wb.session.names()["functions"]);
    wb.session.take_suggestion(PANEL_SIZE, 1, 1).expect("taken");
    let (_, params) = wb.parameters(PANEL_SIZE);
    assert_eq!(
        Some("wide"),
        params[1].declared.as_ref().and_then(|p| p.name.as_deref())
    );
    assert!(
        declared(&wb, PANEL_SIZE).contains("●wide,"),
        "{}",
        declared(&wb, PANEL_SIZE)
    );
}

// --- AC3: the list's search and views narrow the rows ----------------------------------------------

/// The search narrows the list by name or NID. The control: with no search every row is listed.
#[test]
fn the_search_narrows_the_rows() {
    let dir = Scratch::new("search");
    let wb = Workbench::new(ime(&dir.0, true));
    let total = support::ime::functions();
    assert_eq!(total, rows(&wb).len());
    let listed_now = listed(&wb, View::All, "keyboard");
    let expected = wb
        .marks()
        .rows
        .iter()
        .filter(|r| r.shown().to_lowercase().contains("keyboard"))
        .count();
    assert!(expected > 1 && expected < total);
    assert_eq!(expected, listed_now.len(), "{listed_now:?}");
    assert!(listed_now
        .iter()
        .all(|r| r.to_lowercase().contains("keyboard")));
    // By NID.
    let by_nid = listed(&wb, View::All, PANEL_SIZE);
    assert_eq!(1, by_nid.len(), "{by_nid:?}");
    assert!(by_nid[0].contains("sceImeGetPanelSize"), "{by_nid:?}");
    assert_eq!(total, listed(&wb, View::All, "").len());
}

/// The views all, sce, named, unnamed and with a contradiction each narrow the rows to what their
/// name says. The control: the contradiction view is empty until one is planted, and then holds that
/// function alone.
#[test]
fn the_views_narrow_the_rows_to_what_they_name() {
    let dir = Scratch::new("views");
    let mut wb = Workbench::new(ime(&dir.0, true));
    let total = support::ime::functions();
    assert_eq!(View::Sce, View::All.next());
    let sce = listed(&wb, View::Sce, "");
    assert!(sce.len() < total, "{sce:?}");
    assert!(sce.iter().all(|r| r
        .split_whitespace()
        .nth(1)
        .is_some_and(|n| n.starts_with("sce"))));
    assert!(!sce.iter().any(|r| r.contains("InitializeImeModule")));
    let named = listed(&wb, View::Named, "");
    assert_eq!(4, named.len(), "{named:?}");
    assert!(named.iter().all(|r| r.starts_with("✓ ")), "{named:?}");
    let unnamed = listed(&wb, View::Unnamed, "");
    assert_eq!(total - 4, unnamed.len());
    assert!(!unnamed.iter().any(|r| r.starts_with("✓ ")), "{unnamed:?}");
    assert!(listed(&wb, View::Contradiction, "").is_empty());
    wb.session
        .set_returns(&nid("sceImeClose"), "int")
        .expect("set");
    let blamed = listed(&wb, View::Contradiction, "");
    assert_eq!(1, blamed.len(), "{blamed:?}");
    assert!(blamed[0].contains("sceImeClose ⚠"), "{blamed:?}");
    assert_eq!(total, listed(&wb, View::All, "").len());
}

// --- the code: a call followed ----------------------------------------------------------------------

/// tiny.c's module in a module cache, measured from there, the code looked for there.
fn tiny(dir: &Path) -> Workbench {
    let module = support::sce_module::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_tools(support::tools().clone());
    let code = Code::open(&cache, session.measured());
    Workbench::new(session).with_code(code)
}

/// ps4-abi ABI-136.15: in the code of sceTinyPassesSecond, its call of sceTinyTakesPath leads to that
/// function's place, answered and never gone to: the library current is as it was, and asking
/// again answers the same. What the place shows is `shown`, as the place's URL does. The control:
/// a line that calls nothing leads nowhere.
#[test]
fn following_a_call_answers_its_place_and_keeps_no_state() {
    let dir = Scratch::new("follow");
    let mut wb = tiny(&dir.0);
    let passes = nid("sceTinyPassesSecond");
    let takes = nid("sceTinyTakesPath");
    let shown = wb.shown("libSceTiny", &passes).expect("shown");
    let refused = wb.follow(&shown, 0).expect_err("nothing");
    assert!(refused.contains("nothing to follow"), "{refused}");

    let lines = wb.code_lines(&shown).expect("the image was found");
    let call = lines
        .iter()
        .position(|l| {
            matches!(&l.jump, Some(atlas_decomp::listing::Jump::Export { nids, .. })
                     if nids.contains(&takes))
        })
        .expect("a call of sceTinyTakesPath");
    let text = atlas_app::code::text(&lines[call]);
    assert!(text.contains("call") && text.contains('⏎'), "{text}");
    let before = wb.session.library().to_string();
    let place = wb.follow(&shown, call).expect("follows");
    let Followed::Place {
        library,
        function,
        message,
    } = place.clone()
    else {
        panic!("not a function: {place:?}")
    };
    assert_eq!(
        ("libSceTiny", takes.as_str()),
        (library.as_str(), function.as_str())
    );
    assert!(message.contains(&takes), "{message}");
    assert_eq!(before, wb.session.library(), "following changes nothing");
    assert_eq!(place, wb.follow(&shown, call).expect("follows again"));

    let there = wb.shown(&library, &function).expect("the place shows");
    assert_eq!(Shown::Export(takes), there);
}

// --- AC2: every status has a mark -------------------------------------------------------------------

/// Every status reads by its mark alone: a named function, a known name only, a bare NID, FreeBSD's
/// tags, a contradiction, each part of the declaration, an unsourced parameter and an unnamed one.
/// The control: each mark is absent where its status is.
#[test]
fn every_status_has_a_mark() {
    let dir = Scratch::new("marks");
    // A FreeBSD page that agrees with sceImeGetPanelSize, which cannot be copied whole: its `long`
    // is wider than the return measured.
    let man = dir.0.join("freebsd/lib/libc/sys");
    std::fs::create_dir_all(&man).expect("mkdir");
    std::fs::write(
        man.join("sceImeGetPanelSize.2"),
        ".Sh SYNOPSIS\n.Ft long\n.Fn sceImeGetPanelSize \"const void *param\" \"unsigned *width\" \
         \"unsigned *height\"\n",
    )
    .expect("write");
    let session = ime(&dir.0, true)
        .with_freebsd(&dir.0.join("freebsd"), "FreeBSD 11 @ abc123abc123")
        .expect("pages");
    let mut wb = Workbench::new(session);
    let list = rows(&wb);
    let row = |name: &str| {
        list.iter()
            .find(|r| r.contains(&format!(" {name}")))
            .cloned()
            .unwrap_or_else(|| panic!("no row {name}: {list:?}"))
    };
    assert_eq!("✓ sceImeGetPanelSize [FreeBSD]", row("sceImeGetPanelSize"));
    assert_eq!("· sceImeUpdate", row("sceImeUpdate"));
    assert!(!list.iter().any(|r| r.contains('⚠')), "{list:?}");
    // The declaration: its measured name and its sourced parts, each by its mark.
    let bar = declared(&wb, PANEL_SIZE);
    assert!(
        bar.contains("◐sceImeGetPanelSize(●const void *●param,"),
        "{bar}"
    );
    assert!(!bar.contains('○') && !bar.contains('✗'), "{bar}");
    assert!(wb.marks().faults.is_empty());

    // An unnamed parameter is ○arg0 in the declaration, and has no name in names/.
    let open = nid("sceImeKeyboardOpen");
    wb.session
        .name_function(&open, "sceImeKeyboardOpen")
        .expect("named");
    wb.session.add_param(&open).expect("added");
    let shown = declared(&wb, &open);
    assert!(shown.contains("(✗void *○arg0);"), "{shown}");
    let (_, params) = wb.parameters(&open);
    assert_eq!(
        Some("void *"),
        params[0]
            .declared
            .as_ref()
            .and_then(|p| p.spelling.as_deref())
    );
    assert!(params[0]
        .declared
        .as_ref()
        .is_some_and(|p| p.name.is_none()));

    // A name with no source: ✗ in the declaration, ⚠ in the list, and the part named unsourced.
    wb.session
        .set_param(&nid("sceImeOpen"), 0, Part::Name, "other")
        .expect("set");
    assert!(declared(&wb, &nid("sceImeOpen")).contains("✗other);"));
    assert!(rows(&wb).iter().any(|r| r.contains("sceImeOpen ⚠")));
    let (_, params) = wb.parameters(&nid("sceImeOpen"));
    assert_eq!(vec!["reading"], params[0].sources);
    assert_eq!(vec!["name"], params[0].unsourced);
    assert!(!wb.marks().faults.is_empty());

    // Without ps4libdoc, a function nothing names is its bare NID, with no mark.
    let bare = Workbench::new(ime(&Scratch::new("bare").0, false));
    let update = nid("sceImeUpdate");
    let line = rows(&bare)
        .into_iter()
        .find(|r| r.contains(&update))
        .expect("the bare NID");
    assert_eq!(format!("  {update}"), line);

    // `[F …]`: a thin wrapper named for its syscall copies a whole prototype.
    let kernel = Scratch::new("kernel");
    let tree = support::settings().trees.remove(0);
    let wrapper = json!({"nid": nid("sceKernelMunmap"), "library": "libkernel", "address": "0x10",
        "arity": {"floor": {"value": 2, "source": "a test", "assumes": "a test",
                            "method": "a test", "task": "ABI-1"}},
        "wrapper": {"value": true, "syscall": 73}, "not_established": {},
        "returns": [{"by": "instruction", "bits": 32, "at": "0x11", "ret_at": "0x15"}]});
    let measured = json!({"schema": "ps4-abi/4", "library": "libkernel",
        "functions": {nid("sceKernelMunmap"): wrapper}});
    let names = format!(
        "schema: \"{}\"\nlibrary: \"libkernel\"\n\nfunctions:\n- function: \"sceKernelMunmap\"\n",
        atlas_choices::names::SCHEMA
    );
    let session = Session::from_parts(
        NamesPath::new(kernel.0.join("names/libkernel.yaml")).expect("a names path"),
        measured,
        Some(&names),
    )
    .expect("opens")
    .with_tools(support::tools().clone())
    .with_syscalls(
        &tree
            .checkout()
            .expect("HOME")
            .join("sys/kern/syscalls.master"),
        tree.short(),
    )
    .expect("the pinned tree");
    let copies = rows(&Workbench::new(session));
    assert!(
        copies[0].starts_with("✓ sceKernelMunmap [F syscall 73]"),
        "{copies:?}"
    );
}

/// ATL-38: a function's progress assessed alone, what an edit of it shows before the whole list is
/// assessed again, is its entry of the whole library's, for every function, before an edit and
/// after it. The control: assessed alone over the names before the edit, it is not its entry after.
#[test]
fn a_function_assessed_alone_is_its_entry_of_the_whole_library() {
    let dir = Scratch::new("alone");
    let mut wb = Workbench::new(ime(&dir.0, true));
    let alike = |wb: &Workbench| {
        let marks = wb.marks();
        let faults = wb.session.faults();
        assert!(marks.rows.len() > 3, "{} rows", marks.rows.len());
        for r in &marks.rows {
            assert_eq!(
                marks.function_progress(&r.nid),
                wb.session.function_progress(&faults, &r.nid).as_ref(),
                "{}",
                r.nid
            );
        }
    };
    alike(&wb);
    let before = wb.function_progress(PANEL_SIZE);
    assert!(before.is_some());
    wb.toggle_ready(PANEL_SIZE).expect("marked ready");
    let built = wb.marks_built.get();
    let after = wb.function_progress(PANEL_SIZE);
    assert_eq!(built, wb.marks_built.get(), "assessed with the whole list");
    assert_eq!(after.as_ref(), wb.marks().function_progress(PANEL_SIZE));
    alike(&wb);
    assert_ne!(before, after, "the edit changed nothing the entry shows");
}
