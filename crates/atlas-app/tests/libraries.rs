// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ABI-64, doc-5 §3.6: several libraries open in one session, each held to its own measurement,
//! saved file by file, with a history of jumps.
//!
//! Every test works on a scratch copy of names/ and measured/; the committed files are never
//! opened for writing.

mod support;

use std::path::PathBuf;

use atlas_app::workbench::{Tab, Workbench};
use atlas_app::{NamesPath, Session};
use serde_json::Value;

/// sceImeKeyboardOpen, in libSceIme; the name hashes to it.
const KEYBOARD_OPEN: &str = "eaFXjfJv3xs";
const PANEL_SIZE: &str = "ziPDcIjO0Vk";

fn root() -> PathBuf {
    support::root().to_path_buf()
}

struct Tree {
    dir: PathBuf,
}

impl Tree {
    /// libSceIme with the pre-ABI-52 names document the tests edit, and `others` measured with no
    /// names file. `hardware` copies each library's console measurement too, where there is one.
    fn new(name: &str, others: &[&str], hardware: bool) -> Tree {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ps4-abi-libraries-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        for sub in ["names", "measured/hardware"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        std::fs::copy(
            root().join("abi-core/tests/synthetic/libSceIme.names.yaml"),
            dir.join("names/libSceIme.yaml"),
        )
        .expect("copy");
        for lib in std::iter::once(&"libSceIme").chain(others) {
            let file = format!("{lib}.json");
            std::fs::copy(
                root().join("measured").join(&file),
                dir.join("measured").join(&file),
            )
            .expect("copy");
            let console = root().join("measured/hardware").join(&file);
            if hardware && console.is_file() {
                std::fs::copy(console, dir.join("measured/hardware").join(&file)).expect("copy");
            }
        }
        Tree { dir }
    }

    fn names(&self, lib: &str) -> PathBuf {
        self.dir.join(format!("names/{lib}.yaml"))
    }

    fn wb(&self) -> Workbench {
        let path = NamesPath::new(self.names("libSceIme")).expect("a names path");
        let session = Session::open(path, &self.dir.join("measured/libSceIme.json"))
            .expect("opens")
            .with_external(&root().join("external/ps4libdoc"))
            .expect("external/ps4libdoc reads");
        Workbench::new(session)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// The first function of the current library whose ps4libdoc name is Sony's API, and that name.
fn a_named_function(wb: &Workbench) -> (String, String) {
    wb.session
        .functions()
        .into_iter()
        .find_map(|r| {
            let k = wb.session.known_name(&r.nid)?;
            atlas_choices::names::is_sony_api(&k.name).then(|| (r.nid.clone(), k.name.clone()))
        })
        .expect("a function ps4libdoc names")
}

/// Name the function at `nid` and give it a sourced return type: an entry check accepts.
fn name_sourced(session: &mut Session, nid: &str, name: &str) {
    session.name_function(nid, name).expect("names");
    session.set_returns(nid, "int32_t").expect("returns");
    session
        .set_source(
            nid,
            atlas_app::Sourced::Function,
            serde_json::json!({"for": ["returns"], "kind": "measurement", "fact": "a test"}),
        )
        .expect("sourced");
}

fn selected(wb: &Workbench) -> Option<String> {
    wb.selected_nid()
}

/// AC1: a library opened by a jump carries the measurement the generator reads — the image's with
/// the console's laid over it (generate::measured_for) — not the raw file. The control: without the
/// console's file the two are the same, so the comparison can tell them apart.
#[test]
fn a_library_opened_on_demand_is_held_to_its_measurement_as_the_generator_reads_it() {
    let lib = "libSceKeyboard";
    let raw = |tree: &Tree| -> Value {
        let text =
            std::fs::read_to_string(tree.dir.join(format!("measured/{lib}.json"))).expect("read");
        serde_json::from_str(&text).expect("json")
    };
    let tree = Tree::new("overlay", &[lib], true);
    let mut wb = tree.wb();
    wb.open_library(lib).expect("opens");
    assert_eq!(lib, wb.session.library());
    let overlaid = atlas_generate::generate::measured_for(&tree.dir.join("measured"), lib)
        .expect("the generator reads it");
    assert_eq!(&overlaid, wb.session.measured());
    assert_ne!(
        &raw(&tree),
        wb.session.measured(),
        "the console's file changes nothing: this test cannot tell the overlay from the raw file"
    );
    assert_eq!(
        wb.session.faults(),
        atlas_choices::names::check_all(
            wb.session.names(),
            Some(&overlaid),
            None,
            &[],
            atlas_app::settings::headers(),
        )
    );

    let control = Tree::new("overlay-control", &[lib], false);
    let mut wb = control.wb();
    wb.open_library(lib).expect("opens");
    assert_eq!(&raw(&control), wb.session.measured());
}

/// AC2: two libraries changed, one of them left contradicting its measurement: a save writes the other
/// and names the refused file, which is not written. The control: once the contradiction is
/// removed, the same key writes it too.
#[test]
fn save_writes_each_changed_file_that_check_accepts_and_names_each_refused() {
    let other = "libSceKeyboard";
    let tree = Tree::new("save", &[other], true);
    let mut wb = tree.wb();
    let ime_before = std::fs::read(tree.names("libSceIme")).expect("read");
    name_sourced(&mut wb.session, KEYBOARD_OPEN, "sceImeKeyboardOpen");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());

    wb.open_library(other).expect("opens");
    let (nid, name) = a_named_function(&wb);
    name_sourced(&mut wb.session, &nid, &name);
    // A parameter with a type and no source: check refuses it (decision-18).
    wb.session.add_param(&nid).expect("a parameter");
    assert!(
        !wb.session.faults().is_empty(),
        "an unsourced type is accepted: this test cannot see a refusal"
    );
    assert!(wb.session.any_dirty());

    let saved = wb.save(&[]);
    let ime = std::fs::read_to_string(tree.names("libSceIme")).expect("libSceIme written");
    assert_ne!(ime_before, ime.as_bytes());
    assert!(ime.contains("sceImeKeyboardOpen"), "{ime}");
    assert!(
        !tree.names(other).exists(),
        "a file check refuses was written"
    );
    let refused = tree.names(other).display().to_string();
    assert!(
        saved.message.contains(&format!("not saved {refused}")),
        "{}",
        saved.message
    );
    assert!(
        saved
            .message
            .contains(&format!("saved {}", tree.names("libSceIme").display())),
        "{}",
        saved.message
    );
    // Each held to its own measurement: libSceIme's file is sound, libSceKeyboard's is not.
    assert!(wb.session.is_dirty());

    // The control: the contradiction removed, `s` writes the second file and only it.
    wb.session.remove_param(&nid, 0).expect("removed");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    assert_eq!(format!("saved {refused}"), wb.save(&[]).message);
    let written = std::fs::read_to_string(tree.names(other)).expect("written");
    assert!(written.contains(&name), "{written}");
    assert!(!wb.session.any_dirty());
    let again = wb.save(&[]).message;
    assert!(again.contains("nothing"), "{again}");
}

/// AC3, since ABI-136.15 (the way back is the browser's history, not the workbench's): libSceIme →
/// libSceKeyboard → libScePad by jumps, each landing on the function asked for with the code at its
/// top, and a library opened again shows its list where the person left it. The control: a jump to a
/// NID the library does not measure is refused and leaves the place alone.
#[test]
fn jumps_land_where_asked_and_a_library_opened_again_is_where_it_was_left() {
    let tree = Tree::new("history", &["libSceKeyboard", "libScePad"], true);
    let mut wb = tree.wb();
    let start = wb
        .session
        .functions()
        .iter()
        .position(|r| r.nid == PANEL_SIZE)
        .expect("measured");
    wb.select(start);
    wb.selected[1] = 3;
    wb.code_cursor = 7;

    wb.open_library("libSceKeyboard").expect("opens");
    let (keyboard, _) = a_named_function(&wb);
    wb.open_library("libSceIme").expect("opens again");
    assert_eq!(Some(PANEL_SIZE.to_string()), selected(&wb));
    assert_eq!([start, 3], wb.selected);

    wb.jump_to("libSceKeyboard", &keyboard).expect("jumps");
    assert_eq!("libSceKeyboard", wb.session.library());
    assert_eq!(Some(keyboard.clone()), selected(&wb));
    assert_eq!(Tab::Functions, wb.tab);
    assert_eq!(0, wb.code_cursor);

    // The control: a NID libScePad does not measure.
    let refused = wb.jump_to("libScePad", KEYBOARD_OPEN);
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!("libSceKeyboard", wb.session.library());
    assert_eq!(Some(keyboard.clone()), selected(&wb));

    wb.open_library("libScePad").expect("opens");
    let (pad, _) = a_named_function(&wb);
    wb.open_library("libSceKeyboard").expect("opens again");
    wb.jump_to("libScePad", &pad).expect("jumps");
    assert_eq!(Some(pad), selected(&wb));

    wb.open_library("libSceIme").expect("opens again");
    assert_eq!(Some(PANEL_SIZE.to_string()), selected(&wb));
    assert_eq!([start, 3], wb.selected);
}

/// Edits made in a library survive a jump away and back: the session keeps each library's state.
/// The control: in the library opened, the edit is not there.
#[test]
fn a_library_left_keeps_its_edits() {
    let tree = Tree::new("keeps", &["libSceKeyboard"], true);
    let mut wb = tree.wb();
    wb.session
        .name_function(KEYBOARD_OPEN, "sceImeKeyboardOpen")
        .expect("names");
    wb.open_library("libSceKeyboard").expect("opens");
    assert!(wb.session.function_entry(KEYBOARD_OPEN).is_none());
    assert!(!wb.session.is_dirty());
    assert!(wb.session.any_dirty());
    assert_eq!(
        vec!["libSceIme".to_string(), "libSceKeyboard".to_string()],
        wb.session.libraries()
    );

    wb.open_library("libSceIme").expect("opens again");
    assert_eq!("libSceIme", wb.session.library());
    assert!(wb.session.function_entry(KEYBOARD_OPEN).is_some());
    assert!(wb.session.is_dirty());
}

/// A library that cannot be opened is refused by name, and the person stays where they were.
#[test]
fn a_library_that_cannot_be_opened_is_refused_and_nothing_moves() {
    let tree = Tree::new("missing", &[], false);
    let mut wb = tree.wb();
    let e = wb.open_library("libSceNothing").expect_err("refused");
    assert!(e.contains("libSceNothing"), "{e}");
    assert_eq!("libSceIme", wb.session.library());
}
