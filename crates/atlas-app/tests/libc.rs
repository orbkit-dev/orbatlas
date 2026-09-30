// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-159: a function linked by libc (decision-17) is shown with libc's declaration where
//! libc-report finds its page agrees with every fact measured: one done step, "declared by libc",
//! with the page as its source, and a caller's C naming the page's prototype at the call. Nothing of
//! it is declared here. The control is the same module under a page that disagrees: the step shows
//! the disagreement, nothing is declared, and the call is Ghidra's guess. ⚠ A missing decomp, tiny's
//! toolchain, the pinned FreeBSD tree or LLVM is a failure, never a skip.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::code::{c_text, Code};
use atlas_app::steps::{self, Kind, State};
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_choices::names::nid;
use atlas_generate::libc_report::LibcDeclared;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// What tiny.c exports under -DTINY_LIBC beside [`support::sce_module::EXPORTS`].
const LIBC_EXPORTS: &[&str] = &["pthread_once", "sceTinyCallsOnce", "getpid"];
const PAGE: &str = "share/man/man3/pthread_once.3";

/// A scratch directory of its own, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-session-libc-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// tiny.c's module with its libc-named exports, over `page`'s text as the tree's pthread_once page:
/// a workbench with the pinned FreeBSD 11's label, headers and LLVM, and the decompiler.
fn tiny(dir: &Path, page: &str) -> Workbench {
    let flags = [
        "-DTINY_LIBC",
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
    ];
    let module = support::sce_module::build_exporting(&dir.join("build"), &flags, LIBC_EXPORTS)
        .expect("tiny.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
        ..Default::default()
    };
    let mut measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    // Nothing calls pthread_once from outside tiny: its bounds are tiny.c's, by construction.
    let bound = |v: u64| {
        serde_json::json!({"value": v, "callers": ["tiny.c"], "source": "tiny.c, by construction",
                           "assumes": "tiny.c declares it", "method": "written by the test",
                           "task": "ABI-159"})
    };
    let r = &mut measured["functions"][nid("pthread_once")];
    r["arity"]["ceiling"] = bound(2);
    r["float_arity"] = serde_json::json!({"ceiling": bound(0)});
    r["stack_arity"] = serde_json::json!({"ceiling": bound(0)});

    // The names ps4libdoc would give, and one page of the tree.
    let external = dir.join("external/ps4libdoc");
    std::fs::create_dir_all(&external).expect("mkdir");
    let names: serde_json::Map<String, serde_json::Value> = LIBC_EXPORTS
        .iter()
        .map(|n| (nid(n), serde_json::json!(n)))
        .collect();
    let known = serde_json::json!({
        "schema": "ps4-abi-external/1",
        "source": "none: written for a test",
        "path": "none",
        "names": names,
    });
    std::fs::write(external.join("known-names.json"), known.to_string()).expect("write");
    let pages = dir.join("freebsd");
    std::fs::create_dir_all(pages.join("share/man/man3")).expect("mkdir");
    std::fs::write(pages.join(PAGE), page).expect("write");

    let pins = root().join("pins.toml");
    let trees = support::pins::read_freebsd(&pins).expect("the trees");
    let label = trees[0].label();
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_external(&external)
        .expect("external/ps4libdoc")
        .with_freebsd(&pages, &label)
        .expect("the page")
        .with_freebsd_headers(trees, support::pins::llvm_bin(&pins).expect("LLVM"));
    let code = Code::open(&cache, session.measured())
        .with_ghidra(support::pins::ghidra(&pins).expect("the [ghidra] pin"));
    Workbench::new(session).with_code(code)
}

/// FreeBSD 11's own pthread_once page, read from the pinned tree at run time.
fn pinned_page() -> String {
    let trees = support::pins::read_freebsd(&root().join("pins.toml")).expect("the trees");
    let file = trees[0].checkout().expect("a tree").join(PAGE);
    std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", file.display()))
}

fn select(wb: &mut Workbench, name: &str) {
    let n = nid(name);
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == n)
        .expect("listed");
    wb.select(i);
    wb.code_cursor = 0;
    wb.unexported = None;
}

fn steps_of(wb: &Workbench, name: &str) -> (steps::Steps, usize) {
    let n = nid(name);
    let marks = wb.marks();
    let findings = wb.findings();
    (
        steps::of(&wb.session, &n, marks.function_progress(&n), &findings),
        findings.len(),
    )
}

/// The C of sceTinyCallsOnce with the cursor on its call of pthread_once.
fn at_the_call(wb: &mut Workbench) -> String {
    select(wb, "sceTinyCallsOnce");
    wb.decompile_shown().expect("the C");
    let pseudo = wb.c().expect("read").unwrap_or_else(|e| panic!("{e}"));
    wb.code_cursor = pseudo
        .lines
        .iter()
        .position(|l| l.text().contains("pthread_once("))
        .expect("the call");
    c_text(wb.c(), Some(wb.code_cursor)).join("\n")
}

/// Criteria 1 to 3 and 5: libc's declaration, the one step, the caller's C; nothing declared here.
#[test]
fn a_function_linked_by_libc_is_shown_with_libcs_declaration_where_its_page_agrees() {
    let s = Scratch::new("agrees");
    let mut wb = tiny(&s.0, &pinned_page());
    select(&mut wb, "pthread_once");
    let n = nid("pthread_once");
    let prototype = "int pthread_once(pthread_once_t *once_control, void (*init_routine)(void))";

    // One reading, the session's: libc-report's verdict over the session's pages.
    let Some(LibcDeclared::Agrees(d)) = wb.session.libc_declaration(&n) else {
        panic!("{:?}", wb.session.libc_declaration(&n))
    };
    assert_eq!(prototype, d.prototype);
    assert_eq!(format!("{PAGE}:48"), d.page);
    assert!(d.tree.starts_with("FreeBSD 11 @ "), "{}", d.tree);
    let params: Vec<(Option<&str>, &str)> = d
        .params
        .iter()
        .map(|p| (p.name.as_deref(), p.ty.as_str()))
        .collect();
    assert_eq!(
        vec![
            (Some("once_control"), "pthread_once_t *"),
            (Some("init_routine"), "void (*)(void)")
        ],
        params
    );

    // Criterion 2: one done step, no arity to choose and nothing waiting.
    let (st, findings) = steps_of(&wb, "pthread_once");
    assert_eq!(1, st.steps.len(), "{:?}", st.steps);
    let one = &st.steps[0];
    assert_eq!(
        (Kind::Libc, "declared by libc", State::Done),
        (one.kind, one.label.as_str(), one.state)
    );
    assert_eq!(prototype, one.text);
    assert!(!one.form);
    assert!(
        one.why.contains("agrees with every fact measured"),
        "{}",
        one.why
    );
    assert_eq!(Some(&LibcDeclared::Agrees(d.clone())), one.libc.as_ref());
    assert_eq!(
        vec!["FreeBSD 11 pthread_once(3)"],
        one.cited
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>()
    );
    assert_eq!(None, st.current);
    assert_eq!(
        Vec::<usize>::new(),
        steps::unreached_findings(&st, findings)
    );
    // Every progress element is the one step's.
    let marks = wb.marks();
    let entry = marks.function_progress(&n).expect("a row");
    assert_eq!(entry.row.progress.elements.len(), one.elements.len());

    // Criterion 5: nothing of it is declared here.
    assert!(wb.session.declaration(&n).is_err());
    assert!(wb.session.header_block(&n).is_err());

    // Criterion 3: the caller's C names libc's prototype at the call.
    let c = at_the_call(&mut wb);
    assert!(
        c.contains(&format!("▶ calls: ● pthread_once libc's `{prototype}`")),
        "{c}"
    );
    eprintln!("{c}");
}

/// The control: a page that contradicts the measurement (one parameter where two are read)
/// declares nothing: the step shows the disagreement, and the call is Ghidra's guess.
#[test]
fn a_page_that_disagrees_declares_nothing() {
    let s = Scratch::new("disagrees");
    let page = pinned_page().replace(
        ".Fn pthread_once \"pthread_once_t *once_control\" \"void (*init_routine)(void)\"",
        ".Fn pthread_once \"pthread_once_t *once_control\"",
    );
    assert_ne!(pinned_page(), page, "the page's SYNOPSIS changed");
    let mut wb = tiny(&s.0, &page);
    let n = nid("pthread_once");
    assert!(matches!(
        wb.session.libc_declaration(&n),
        Some(LibcDeclared::Disagrees { .. })
    ));
    let (st, _) = steps_of(&wb, "pthread_once");
    assert_eq!(1, st.steps.len());
    let one = &st.steps[0];
    assert_eq!(
        ("libc's page disagrees: nothing is declared", State::Waiting),
        (one.text.as_str(), one.state)
    );
    assert!(one.why.contains("DISAGREES"), "{}", one.why);
    assert!(one.cited.is_empty());
    assert!(wb.session.declaration(&n).is_err());
    let c = at_the_call(&mut wb);
    assert!(c.contains("▶ calls: ○ pthread_once Ghidra's guess"), "{c}");
    assert!(!c.contains("once_control"), "{c}");
}
