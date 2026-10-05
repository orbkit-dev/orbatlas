// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-28: a global the image's own data initialises with a pointer, which nothing writes, shows
//! what it points at beside its token in the C: a string, or a function. Over cells.c's module,
//! measured by the ingest (its globals, ABI-76) and read by the pinned decomp. The controls: a
//! cell a function writes, and a cell in .bss, show nothing; and with no measurement of the
//! globals, nothing shows at all. ⚠ A missing decomp or toolchain is a failure, never a skip.

mod support;

use std::path::Path;

use atlas_app::code::Code;
use atlas_app::workbench::{CodeView, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::json;

/// cells.c's module, measured, its globals' measurement kept unless `forget_globals`.
fn wb(dir: &Path, forget_globals: bool) -> Workbench {
    let _ = std::fs::remove_dir_all(dir);
    let module = support::sce_module::build_cells(&dir.join("build")).expect("cells.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceCells.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceCells".into(),
        ..Default::default()
    };
    let mut measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    if forget_globals {
        measured
            .as_object_mut()
            .expect("an object")
            .remove("globals");
    }
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceCells.yaml")).expect("a names path");
    let names = json!({"schema": atlas_choices::names::SCHEMA, "library": "libSceCells"});
    let text = atlas_choices::names::write(names.as_object().expect("an object"), "");
    let session = Session::from_parts(path, measured, Some(&text))
        .expect("opens")
        .with_tools(support::tools().clone());
    let known = atlas_testkit::sce::CELLS_EXPORTS
        .iter()
        .map(|n| (nid(n), n.to_string()))
        .collect();
    let code = Code::open(&cache, session.measured())
        .with_names(known)
        .with_ghidra(support::settings().decomp);
    Workbench::new(session).with_code(code)
}

/// The C of `function`, as text.
fn c(wb: &mut Workbench, function: &str) -> String {
    let lib = wb.session.library().to_owned();
    let shown = wb.shown(&lib, &nid(function)).expect("listed");
    let p = wb.decompile(&shown).expect("the C");
    p.lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_pointer_nothing_writes_shows_what_it_points_at_and_one_written_or_in_bss_does_not() {
    let dir = std::env::temp_dir().join(format!("atlas-app-cells-{}", std::process::id()));
    let mut w = wb(&dir, false);
    let length = c(&mut w, "sceCellsLength");
    assert!(length.contains(" /* → \"vm.budget\" */"), "{length}");
    assert!(length.contains(" /* → sceCellsTwice */"), "{length}");
    // Its menu says the value and what it rests on.
    let lib = w.session.library().to_owned();
    let shown = w.shown(&lib, &nid("sceCellsLength")).expect("listed");
    let p = w.decompile(&shown).expect("the C");
    let (line, token) = p
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text.contains("\"vm.budget\""))
                .map(|j| (i, j))
        })
        .expect("the comment");
    let menu = w
        .token_menu(&shown, CodeView::C, line, token)
        .expect("a menu");
    assert!(
        menu.head.contains("filled by a relocation") && menu.head.contains("initialised data"),
        "{}",
        menu.head
    );

    // The controls: written by sceCellsSet, and in .bss.
    let read = c(&mut w, "sceCellsRead");
    // Both globals are in the C, each without a comment.
    assert!(read.matches("pcRam").count() >= 2, "{read}");
    assert!(!read.contains("/* →"), "{read}");
    assert!(!read.contains("kern.old"), "{read}");
    std::fs::remove_dir_all(&dir).ok();

    // The control: with the globals unmeasured, nobody knows what writes them: nothing shows.
    let dir = std::env::temp_dir().join(format!("atlas-app-cells-bare-{}", std::process::id()));
    let mut w = wb(&dir, true);
    let length = c(&mut w, "sceCellsLength");
    assert!(!length.contains("/* →"), "{length}");
    std::fs::remove_dir_all(&dir).ok();
}
