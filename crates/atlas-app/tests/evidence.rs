// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-70, doc-5 §3.1–§3.4: the function list grouped by every library open, the header block, one
//! findings line in full, and the code's marks and their findings selecting each other. Each check
//! has a control; every one works on a scratch copy of names/.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::{Entry, Pointed, Workbench};
use atlas_app::{NamesPath, Part, Session, Sourced};
use atlas_choices::names::nid;
use serde_json::json;

/// sceImeGetPanelSize: named in the synthetic names file, floor 3, three pointers.
const PANEL_SIZE: &str = "ziPDcIjO0Vk";

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// A scratch directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-evidence-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        // The runs a names entry cites are found beside names/ (ABI-57), so the scratch tree sees
        // the repository's own.
        std::os::unix::fs::symlink(root().join("hardware"), dir.join("hardware")).expect("link");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// libSceIme with the synthetic names document, and ps4libdoc's names when `external`.
fn ime(dir: &Path, external: bool) -> Session {
    std::fs::copy(
        root().join("abi-core/tests/synthetic/libSceIme.names.yaml"),
        dir.join("names/libSceIme.yaml"),
    )
    .expect("copy");
    let path = NamesPath::new(dir.join("names/libSceIme.yaml")).expect("a names path");
    let session = Session::open(path, &root().join("measured/libSceIme.json")).expect("opens");
    if external {
        session
            .with_external(&root().join("external/ps4libdoc"))
            .expect("external/ps4libdoc reads")
    } else {
        session
    }
}

fn select(wb: &mut Workbench, nid: &str) {
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == nid)
        .expect("measured");
    wb.select(i);
}

/// The function list as `(library, what)`: a library's heading as its name, a row as its mark and
/// the name shown, a group's heading left out.
fn list(wb: &Workbench) -> Vec<(String, String)> {
    wb.entries()
        .into_iter()
        .filter_map(|e| match e {
            Entry::Library { library } => Some((library.clone(), format!("── {library}"))),
            Entry::Row { library, row } => {
                let m = wb.library_marks(&library)?;
                let r = &m.rows[row];
                Some((library, format!("{} {}", r.mark(), r.shown())))
            }
            Entry::Group { .. } => None,
        })
        .collect()
}

// --- AC1: the list grouped by library, and moving crosses libraries ---------------------------------

/// With libSceIme and libSceKeyboard open, the list holds each under its heading with its own
/// marks, and a move crosses from one to the other, making it current. The marks of both are built
/// once and read after that. The control: with one library open,
/// there is no heading, and a move down from the last row stays there.
#[test]
fn the_list_groups_every_library_open_and_moving_crosses_them() {
    let dir = Scratch::new("grouped");
    let mut wb = Workbench::new(ime(&dir.0, true));
    wb.set_search("Open");

    // The control first: one library, no heading, and the last row holds.
    let one = list(&wb);
    assert!(one.iter().all(|(_, l)| !l.starts_with("──")), "{one:?}");
    let last = *wb.visible().last().expect("a row matches");
    wb.select(last);
    wb.move_by(1).expect("moves");
    assert_eq!(("libSceIme", last), (wb.session.library(), wb.selected[0]));

    wb.open_library("libSceKeyboard").expect("opens");
    wb.open_library("libSceIme").expect("opens again");
    let drawn = list(&wb);
    let ime = drawn
        .iter()
        .position(|(_, l)| l == "── libSceIme")
        .unwrap_or_else(|| panic!("libSceIme's heading: {drawn:?}"));
    let keyboard = drawn
        .iter()
        .position(|(_, l)| l == "── libSceKeyboard")
        .unwrap_or_else(|| panic!("libSceKeyboard's heading: {drawn:?}"));
    assert!(ime < keyboard, "{drawn:?}");
    // Each library's rows under its own heading, each with its own marks: libSceIme's sceImeOpen
    // is named in names/, libSceKeyboard's sceKeyboardOpen only known to ps4libdoc.
    let named = drawn
        .iter()
        .position(|(l, r)| l == "libSceIme" && r == "✓ sceImeOpen")
        .unwrap_or_else(|| panic!("{drawn:?}"));
    let known = drawn
        .iter()
        .position(|(l, r)| l == "libSceKeyboard" && r == "· sceKeyboardOpen")
        .unwrap_or_else(|| panic!("{drawn:?}"));
    assert!(
        ime < named && named < keyboard && keyboard < known,
        "{drawn:?}"
    );

    // Down from libSceIme's last row lands on libSceKeyboard's first, which becomes current.
    wb.select(last);
    wb.move_by(1).expect("moves");
    assert_eq!("libSceKeyboard", wb.session.library());
    let first = wb.visible()[0];
    assert_eq!(first, wb.selected[0]);
    let row = &wb.marks().rows[wb.selected[0]];
    assert!(row.shown().contains("sceKeyboard"), "{}", row.shown());

    // Up crosses back, to libSceIme's last row.
    wb.move_by(-1).expect("moves");
    assert_eq!(("libSceIme", last), (wb.session.library(), wb.selected[0]));
    list(&wb);
    // Each library open has its marks built once, and then kept for its revision.
    wb.prepare_marks().expect("prepared");
    let built = wb.marks_built.get();
    assert_eq!(wb.session.libraries().len(), built, "once per library");
    for _ in 0..3 {
        wb.move_by(1).expect("moves");
        list(&wb);
        wb.move_by(-1).expect("moves");
        list(&wb);
    }
    assert_eq!(("libSceIme", last), (wb.session.library(), wb.selected[0]));
    assert_eq!(
        built,
        wb.marks_built.get(),
        "crossing and listing built no marks again: each library's are kept for its revision"
    );

    // An edit in one library builds its marks once more, and not the other's.
    wb.session
        .toggle_function_flag(&nid("sceImeOpen"), "unsure")
        .expect("edited");
    list(&wb);
    list(&wb);
    assert_eq!(built + 1, wb.marks_built.get());
    assert!(matches!(
        wb.entries().first(),
        Some(Entry::Library { library }) if library == "libSceIme"
    ));
}

// --- AC2: the block the header carries --------------------------------------------------------------

/// FreeBSD's descriptions as `ps4-abi generate` loads them (decision-24), once.
fn docs() -> atlas_external::freebsd_doc::Docs {
    static DOCS: std::sync::OnceLock<atlas_external::freebsd_doc::Docs> =
        std::sync::OnceLock::new();
    DOCS.get_or_init(|| {
        atlas_external::freebsd_doc::Docs::load(
            &support::settings().trees,
            &root().join(atlas_external::freebsd_doc::DIR),
        )
        .expect("the pinned trees and external/freebsd-man")
    })
    .clone()
}

/// The generated header for `library` from the scratch names directory, as `ps4-abi generate`
/// writes it with ps4libdoc's names and FreeBSD's descriptions.
fn header(dir: &Path, library: &str) -> String {
    let ps4libdoc = root().join("external/ps4libdoc");
    let files = atlas_generate::generate::generate_with(
        &dir.join("names"),
        &root().join("measured"),
        Some(&ps4libdoc),
        Some(&docs()),
        atlas_app::settings::headers(),
        &[library.to_string()],
    )
    .expect("generates");
    files[&format!("{library}.h")].clone()
}

/// The block of sceImeGetPanelSize, named in names/, and of a function declared from measurement
/// alone is the block `ps4-abi generate` writes for it, line for line, provenance first. The control:
/// after an edit, the block is the regenerated header's and the old one is in neither; a function
/// the header does not declare has why and no block.
#[test]
fn the_block_is_exactly_the_one_the_generated_header_carries() {
    let dir = Scratch::new("block");
    let mut wb = Workbench::new(ime(&dir.0, true).with_docs(Ok(docs())));
    // A person's doc (decision-24), so the block carries a /** */ block too.
    wb.session
        .set_doc(PANEL_SIZE, None, "Writes the panel's size.")
        .expect("a doc");
    wb.session
        .set_source(
            PANEL_SIZE,
            Sourced::Function,
            json!({"for": ["doc"], "kind": "console-run", "run": "2026-09-24-orb93b"}),
        )
        .expect("sourced");
    wb.session.save().expect("saves");
    assert!(
        wb.marks().faults.is_empty(),
        "the synthetic file is consistent"
    );
    let generated = header(&dir.0, "libSceIme");

    let block = wb.header_block(PANEL_SIZE);
    assert_eq!(
        Some("/* sceImeGetPanelSize -- NID ziPDcIjO0Vk."),
        block.first().map(String::as_str),
        "{block:?}"
    );
    assert!(
        block.iter().any(|l| l.contains("method")),
        "the provenance comment: {block:?}"
    );
    assert!(
        generated.contains(&format!("\n{}\n", block.join("\n"))),
        "the block is not the header's:\n{}\n--- header:\n{generated}",
        block.join("\n")
    );
    // Its three pointers rest on a floor alone, so it is pending (ABI-97, option D): the block is
    // the header's `()` pair, with the list the names file proposes above it.
    assert_eq!(
        Some("#endif"),
        block.last().map(String::as_str),
        "{block:?}"
    );
    assert!(
        block
            .iter()
            .any(|l| l.starts_with("int32_t sceImeGetPanelSize();")),
        "{block:?}"
    );
    assert!(
        block
            .iter()
            .any(|l| l.contains("PENDING, waiting for exact arity")),
        "{block:?}"
    );
    assert!(
        block
            .iter()
            .any(|l| l == " * @brief Writes the panel's size."),
        "the doc block: {block:?}"
    );

    // FreeBSD's description (decision-24): sceKernelMunmap, with the same descriptions the
    // generator reads. The control: a session without them says so, and its block is not the
    // header's.
    std::fs::copy(
        root().join("names/libkernel.yaml"),
        dir.0.join("names/libkernel.yaml"),
    )
    .expect("copy");
    let kernel_header = header(&dir.0, "libkernel");
    let kernel = |with_docs: bool| {
        let session = Session::open(
            NamesPath::new(dir.0.join("names/libkernel.yaml")).expect("a names path"),
            &root().join("measured/libkernel.json"),
        )
        .expect("opens")
        .with_external(&root().join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads");
        let wb = Workbench::new(if with_docs {
            session.with_docs(Ok(docs()))
        } else {
            session
        });
        wb.header_block(&nid("sceKernelMunmap"))
    };
    let block = kernel(true);
    assert!(
        block
            .iter()
            .any(|l| l.starts_with(" * FreeBSD munmap(2) at 5ed7eb0d97ba")),
        "{block:?}"
    );
    assert!(
        kernel_header.contains(&format!("\n{}\n", block.join("\n"))),
        "the block is not the header's:\n{}",
        block.join("\n")
    );
    let block = kernel(false);
    assert!(block[0].contains("were not loaded"), "{block:?}");
    let from = block
        .iter()
        .position(|l| l.starts_with("/* sceKernelMunmap"))
        .expect("the provenance comment");
    assert!(!block.iter().any(|l| l == "/**"));
    assert!(!kernel_header.contains(&format!("\n{}\n", block[from..].join("\n"))));

    // A function no names entry declares, declared from its measurement alone (decision-14): in
    // libSceKeyboard, which nothing names.
    let keyboard = header(&dir.0, "libSceKeyboard");
    let other = Workbench::new(
        Session::open(
            NamesPath::new(dir.0.join("names/libSceKeyboard.yaml")).expect("a names path"),
            &root().join("measured/libSceKeyboard.json"),
        )
        .expect("opens")
        .with_external(&root().join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads")
        .with_docs(Ok(docs())),
    );
    let alone = keyboard
        .lines()
        .find_map(|l| {
            let rest = l.strip_prefix("/* ")?;
            let (_, tail) = rest.split_once(" -- NID ")?;
            let (nid, tail) = tail.split_once(". ")?;
            tail.starts_with("DECLARED FROM MEASUREMENT ALONE")
                .then(|| nid.to_string())
        })
        .expect("the header declares one function from measurement alone");
    let block = other.header_block(&alone);
    assert!(
        block[0].contains("DECLARED FROM MEASUREMENT ALONE"),
        "{block:?}"
    );
    assert!(keyboard.contains(&format!("\n{}\n", block.join("\n"))));

    // Control: an edit changes the block, which is then the regenerated header's, and the old
    // block is in neither.
    let before = wb.header_block(&nid("sceImeOpen"));
    let open = nid("sceImeOpen");
    wb.session
        .set_param(&open, 0, Part::Name, "param")
        .expect("named");
    wb.session
        .set_source(
            &open,
            Sourced::Param(0),
            json!({"for": ["name"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"}),
        )
        .expect("sourced");
    let after = wb.header_block(&open);
    assert_ne!(before, after);
    wb.session.save().expect("saves");
    let regenerated = header(&dir.0, "libSceIme");
    assert!(regenerated.contains(&format!("\n{}\n", after.join("\n"))));
    assert!(!regenerated.contains(&format!("\n{}\n", before.join("\n"))));
    assert!(generated.contains(&format!("\n{}\n", before.join("\n"))));

    // Control: a function the header does not declare — libc's, with no sce prefix.
    let undeclared = wb
        .marks()
        .rows
        .iter()
        .find(|r| r.name.is_none() && wb.session.declaration(&r.nid).is_err())
        .map(|r| r.nid.clone())
        .expect("a function the header does not declare");
    let why = wb.header_block(&undeclared);
    assert!(
        why[0].starts_with("○ the header carries no block"),
        "{why:?}"
    );
    assert!(!regenerated.contains(&format!("NID {undeclared}.")));
}

// --- AC3: one findings line in full; a code mark and its finding select each other -----------------

/// One findings line in full: its fact, assumption, method and task. The control: the arity line's
/// text has no variadic method and not the whole evidence's first line; the next line's has the
/// variadic method and not the arity's; the whole evidence has the NID and the address.
#[test]
fn a_findings_line_in_full_has_its_assumption_method_and_task() {
    let dir = Scratch::new("one");
    let mut wb = Workbench::new(ime(&dir.0, false));
    select(&mut wb, PANEL_SIZE);
    let findings = wb.findings();
    assert_eq!("arity", findings[0].label);
    assert_eq!("floor 3 .. no ceiling", findings[0].text);
    let text = findings[0].detail().join("\n");
    assert!(text.starts_with("arity — floor 3"), "{text}");
    assert!(text.contains("arity floor 3 — the callee itself"), "{text}");
    assert!(
        text.contains("assumes: the run followed one path"),
        "{text}"
    );
    assert!(
        text.contains("method: sigprobe run of the callee: the highest integer argument"),
        "{text}"
    );
    assert!(text.contains("task: ABI-1"), "{text}");
    assert!(!text.contains("prologue read"), "{text}");
    assert!(!text.contains("NID ziPDcIjO0Vk at 0x18a0"), "{text}");

    assert_eq!(
        ("variadic", "no (prologue)"),
        (findings[1].label.as_str(), findings[1].text.as_str())
    );
    let variadic = findings[1].detail().join("\n");
    assert!(variadic.contains("method: prologue read"), "{variadic}");
    assert!(variadic.contains("task: ABI-6"), "{variadic}");
    assert!(!variadic.contains("highest integer argument"), "{variadic}");

    let whole = wb.session.function_evidence(PANEL_SIZE).join("\n");
    assert!(whole.contains("NID ziPDcIjO0Vk at 0x18a0"), "{whole}");
}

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
    let session = Session::from_parts(path, measured, None).expect("opens");
    let code = Code::open(&cache, session.measured());
    Workbench::new(session).with_code(code)
}

/// In sceTinyPassesSecond's code, the call that passes its second argument on is marked; the cursor
/// on it links the finding of that flow, whose detail has the flows' method. The other way, pointing
/// at that finding puts the code cursor on the call. The control: a line with no mark links no
/// finding, and a finding with no address leaves the code cursor where it was.
#[test]
fn a_code_mark_and_its_finding_select_each_other() {
    let dir = Scratch::new("link");
    let mut wb = tiny(&dir.0);
    select(&mut wb, &nid("sceTinyPassesSecond"));
    let lines = wb.code_lines().expect("the image was found");
    let findings = wb.findings();
    let flow = findings
        .iter()
        .position(|f| {
            f.label == "flow"
                && f.text
                    .contains(&format!("#1 → {}#0", nid("sceTinyTakesPath")))
        })
        .unwrap_or_else(|| panic!("a flow of the second argument: {findings:?}"));
    let at = findings[flow].at[0];
    let call = lines
        .iter()
        .position(|l| l.address == Some(at))
        .expect("the call is listed");

    // The code selects the finding.
    let unmarked = atlas_app::findings::addresses(&lines)
        .iter()
        .position(|a| a.is_none_or(|a| findings.iter().all(|f| !f.at.contains(&a))))
        .expect("a line no finding was seen at");
    assert!(unmarked < call, "the label comes first");
    wb.code_cursor = unmarked;
    assert!(
        wb.linked_findings().is_empty(),
        "the control: nothing linked"
    );
    wb.code_cursor = call;
    let linked = wb.linked_findings();
    assert!(linked.contains(&flow), "{linked:?}");
    assert!(linked.iter().all(|i| findings[*i].at.contains(&at)));
    assert!(findings[flow].text.contains(&nid("sceTinyTakesPath")));
    let text = findings[flow].detail().join("\n");
    assert!(text.contains(&format!("seen at {at:#x}")), "{text}");
    assert!(text.contains("task: ABI-53"), "{text}");

    // The finding selects the code: the arity line first, which has no address, then the flow.
    wb.code_cursor = 0;
    assert!(findings[0].at.is_empty());
    let refused = wb.point(0).expect_err("no address");
    assert!(refused.contains("seen at no instruction"), "{refused}");
    assert_eq!(0, wb.code_cursor, "a finding with no address moves nothing");
    let Pointed::Line { line } = wb.point(flow).expect("points") else {
        panic!("not a line")
    };
    assert_eq!(call, line);
    assert_eq!(
        call, wb.code_cursor,
        "the finding put the code cursor on its call"
    );
    assert!(
        lines[call].text().contains("call"),
        "{}",
        lines[call].text()
    );
}
