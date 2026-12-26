// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-136.22: a call into a library nothing measures opens its code, read-only. tiny_caller.c's
//! module is measured and imports tiny.c's exports from libSceTiny, which the store holds and no
//! measured/ file does. Following the import leads to the export the image's own table gives the
//! NID; its listing and its C are shown through the same code view and follow as an export's, its
//! calls followed onward, its name ps4libdoc's where it hashes to the NID, and every edit refused.
//! The controls: a store without the image refuses with what to copy; a NID the image does not
//! export is refused; with no ps4libdoc the name is the NID.

mod support;

use std::path::Path;

use atlas_app::code::Code;
use atlas_app::workbench::{Followed, On, Shown, Target, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_decomp::listing::Jump;
use atlas_shared::nid;

/// tiny's module and the caller's in `<dir>/ps4/firmware/1.00`, tiny's only when `tiny`; the
/// caller's measurement.
fn store(dir: &Path, tiny: bool) -> serde_json::Value {
    let lib = dir.join("ps4/firmware/1.00/system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    if tiny {
        let module = support::sce_module::build(&dir.join("build"), &flags).expect("tiny.c builds");
        std::fs::copy(&module, lib.join("libSceTiny.sprx")).expect("placed");
    }
    let caller = support::sce_module::build_caller(&dir.join("build")).expect("tiny_caller.c");
    let placed = lib.join("libSceTinyCaller.sprx");
    std::fs::copy(&caller, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTinyCaller".into(),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&placed, &options).expect("ingests")
}

/// The workbench over the caller; with `external`, ps4libdoc naming
/// sceTinyPassesSecond, as external/ holds it.
fn wb(dir: &Path, measured: serde_json::Value, external: bool) -> Workbench {
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTinyCaller.yaml")).expect("a names path");
    let mut session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_tools(support::tools().clone());
    let mut code = Code::open(dir, session.measured());
    if external {
        let ext = dir.join("external");
        std::fs::create_dir_all(&ext).expect("mkdir");
        let known =
            serde_json::json!({"names": {nid("sceTinyPassesSecond"): "sceTinyPassesSecond"}});
        std::fs::write(ext.join("known-names.json"), known.to_string()).expect("written");
        session = session.with_external(&ext).expect("external/");
        let names = atlas_external::ps4libdoc::known_names("", "", &ext).expect("known names");
        code = code.with_names(names.into_iter().map(|(n, k)| (n, k.name)).collect());
    }
    let g = support::settings().decomp;
    assert!(
        g.binary.is_file(),
        "no {}: run `cargo xtask bootstrap`",
        g.binary.display()
    );
    Workbench::new(session).with_code(code.with_ghidra(g))
}

/// What the code shows of the caller's sceTinyCallerTwo.
fn two() -> Shown {
    Shown::Export(nid("sceTinyCallerTwo"))
}

/// The line of the listing shown whose jump is the import of `name`.
fn import_line(wb: &Workbench, shown: &Shown, name: &str) -> usize {
    let want = nid(name);
    wb.code_lines(shown)
        .expect("lists")
        .iter()
        .position(|l| matches!(&l.jump, Some(Jump::Import { nid, .. }) if *nid == want))
        .expect("the import is called")
}

#[test]
fn a_call_into_a_library_nothing_measures_opens_its_code_read_only() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let measured = store(&dir, true);
    let mut wb = wb(&dir, measured.clone(), true);
    let second = nid("sceTinyPassesSecond");

    let at = import_line(&wb, &two(), "sceTinyPassesSecond");
    let before = wb.session.library().to_string();
    let followed = wb.follow(&two(), at).expect("follows");
    let Followed::Place {
        library,
        function,
        message,
    } = followed.clone()
    else {
        panic!("{followed:?}")
    };
    assert_eq!(
        ("libSceTiny", second.as_str()),
        (library.as_str(), function.as_str())
    );
    assert!(
        message.contains("sceTinyPassesSecond") && message.contains("not measured"),
        "{message}"
    );
    assert_eq!(before, wb.session.library(), "following changes nothing");

    // Its place: the export by the image's own table, named by ps4libdoc, the current library as
    // it was.
    let shown = wb.shown(&library, &function).expect("its place shows");
    assert_eq!("libSceTinyCaller", wb.session.library());
    let Shown::Unmeasured(u) = &shown else {
        panic!("shown unmeasured: {shown:?}")
    };
    assert_eq!("sceTinyPassesSecond", u.name);
    assert_eq!("/system/common/lib/libSceTiny.sprx", u.source_path);
    assert!(
        u.banner.contains("libSceTiny is not measured"),
        "{}",
        u.banner
    );
    assert!(u.banner.contains("decision-37"), "{}", u.banner);
    let lines = wb.code_lines(&shown).expect("its listing");
    let text: Vec<String> = lines.iter().map(atlas_app::code::text).collect();
    assert_eq!("  sceTinyPassesSecond:", text[0], "{text:?}");
    // No mark of a measurement: nothing measures it.
    assert!(lines.iter().all(|l| l.marks.is_empty()), "{text:?}");

    // Its calls followed onward: sceTinyTakesPath, an export of the same image nothing measures.
    let onward = lines
        .iter()
        .position(|l| matches!(l.jump, Some(Jump::Export { .. })))
        .expect("a call of an export of its own image");
    match wb.follow(&shown, onward).expect("follows onward") {
        Followed::Place {
            library, function, ..
        } => assert_eq!(
            ("libSceTiny", nid("sceTinyTakesPath")),
            (library.as_str(), function)
        ),
        other => panic!("{other:?}"),
    }

    // Ghidra's C, of the same place, its name ps4libdoc's and a call of it followable.
    let c = wb.decompile(&shown).expect("its C");
    assert_eq!("sceTinyPassesSecond", c.name, "{c:?}");
    let (line, call) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.calls
                .iter()
                .position(|k| k.jump.is_some())
                .map(|k| (i, k))
        })
        .expect("a call of the C leads somewhere");
    match wb
        .follow_c(&shown, line, call)
        .expect("the C's call follows")
    {
        Followed::Place { library, .. } => assert_eq!("libSceTiny", library),
        other => panic!("{other:?}"),
    }

    // Read-only: an edit is refused, and nothing is unsaved.
    let start = lines.iter().find_map(|l| l.address).expect("an address");
    let refused = wb
        .commit(
            On::Code(&shown),
            Target::Label { address: start },
            "tiny_label",
        )
        .expect_err("read-only");
    assert!(refused.contains("read-only"), "{refused}");
    assert!(!wb.session.any_dirty());

    // Back to the caller's place: the export of the current library again.
    let back = wb
        .shown("libSceTinyCaller", &nid("sceTinyCallerTwo"))
        .expect("back");
    assert_eq!(two(), back);
    assert_eq!(
        format!("  {}:", nid("sceTinyCallerTwo")),
        atlas_app::code::text(&wb.code_lines(&back).expect("lists")[0])
    );

    // The control: a NID the image does not export is refused.
    let none = wb
        .shown("libSceTiny", &nid("sceTinyNoSuchFunction"))
        .expect_err("not exported");
    assert!(none.contains("exports no function"), "{none}");

    // The control: with no ps4libdoc, the function is its NID.
    let mut bare = self::wb(&dir, measured, false);
    let shown = bare.shown("libSceTiny", &second).expect("its place shows");
    let first = atlas_app::code::text(&bare.code_lines(&shown).expect("lists")[0]);
    assert_eq!(format!("  {second}:"), first);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_store_without_the_image_refuses_the_follow_and_says_what_to_copy() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let measured = store(&dir, false);
    let mut wb = wb(&dir, measured, true);
    let at = import_line(&wb, &two(), "sceTinyPassesSecond");
    let refused = wb.follow(&two(), at).expect_err("no image");
    assert!(
        refused.contains("No libSceTiny.sprx for firmware 1.00")
            && refused.contains("atlas-cli store add-firmware"),
        "{refused}"
    );
    let shown = wb
        .shown("libSceTiny", &nid("sceTinyPassesSecond"))
        .expect_err("no image");
    assert!(shown.contains("No libSceTiny.sprx"), "{shown}");
    assert_eq!("libSceTinyCaller", wb.session.library());
    std::fs::remove_dir_all(&dir).ok();
}

/// atl-107.61: a local of read-only code answers its menu: its uses and its text, and no
/// form. Before, the reading its form offered named the session's own image at the
/// other image's address, and the whole menu was refused. The control: a local of the session's own
/// library is offered Customize, with a reading in its own image.
#[test]
fn a_local_of_read_only_code_has_a_menu_and_no_form() {
    use atlas_app::workbench::CodeView;
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wb = wb(&dir, store(&dir, true), true);
    let local_menu = |wb: &mut Workbench, library: &str, functions: Vec<String>| {
        functions
            .into_iter()
            .find_map(|function| {
                let shown = wb.shown(library, &function).ok()?;
                let c = wb.decompile(&shown).ok()?;
                let (line, token) = c.lines.iter().enumerate().find_map(|(i, l)| {
                    l.tokens
                        .iter()
                        .position(|t| t.local.is_some())
                        .map(|j| (i, j))
                })?;
                let menu = wb
                    .token_menu(&shown, CodeView::C, line, token)
                    .expect("the local's menu");
                let id = atlas_api::FunctionId::base(library, &function);
                let reading = atlas_api::Source::Reading {
                    corpus: None,
                    image: "synthetic.sprx".into(),
                    at: "0x0".into(),
                };
                let said = atlas_app::api::code::menu(&id, &menu, |_| Ok(reading.clone()));
                Some((menu, said))
            })
            .unwrap_or_else(|| panic!("{library}: no function has a local"))
    };
    let customize = |m: &atlas_app::workbench::TokenMenu| {
        m.items
            .iter()
            .any(|i| i.action == "customize" && i.disabled.is_none())
    };
    let exports = support::sce_module::EXPORTS
        .iter()
        .map(|n| nid(n))
        .collect();
    let (menu, said) = local_menu(&mut wb, "libSceTiny", exports);
    assert!(!customize(&menu));
    assert!(menu.local.is_none());
    let (api, form) = said.expect("atlas-api's menu");
    assert!(form.is_none());
    let actions: Vec<_> = api.items.iter().map(|i| i.action).collect();
    use atlas_api::Action;
    assert_eq!(actions, [Action::Uses, Action::Copy]);
    assert!(api.items[0].count > Some(0));

    let own = wb.session.measured()["functions"]
        .as_object()
        .expect("functions")
        .keys()
        .cloned()
        .collect();
    let (menu, said) = local_menu(&mut wb, "libSceTinyCaller", own);
    assert!(customize(&menu));
    assert!(menu.local.expect("its form").source.is_some());
    assert!(said.expect("atlas-api's menu").1.is_some());
}
