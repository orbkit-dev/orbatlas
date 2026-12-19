// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Naming through the workbench (ps4-abi ABI-16): each value committed as a person types it, each asking
//! for its source, the measurement beside every parameter and field, and only names/ written.
//!
//! Every test works on a project of its own: atlas-testkit's synthetic names document over a
//! libSceIme measured for the tests (support::ime, decision-22), and one test checks the measured
//! file is byte-identical after a save.

mod support;

use std::path::PathBuf;

use atlas_app::workbench::{Committed, On, Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_choices::names;
use serde_json::{json, Value};

/// sceImeKeyboardOpen: unnamed in the committed names file, floor 2, argument 1 used as a
/// pointer at 64 bits. The name is a test input, not a suggestion: it hashes to that NID.
const KEYBOARD_OPEN: &str = "eaFXjfJv3xs";
const PANEL_SIZE: &str = "ziPDcIjO0Vk";
const PARAM: &str = "libSceIme:WmYDzdC4EHI:arg0";
const NO_EXTENT: &str = "libSceIme:evjOsE18yuI:arg4";

struct Tree {
    dir: atlas_testkit::temp::TempDir,
}

impl Tree {
    /// names/ and measured/ copied into a scratch directory of their own.
    fn new(_name: &str) -> Tree {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        // The pre-ABI-52 document, whose names the tests edit (ps4-abi decision-18), over the
        // measurement written for the tests (support::ime), and its ps4libdoc names.
        support::ime::project(&dir);
        Tree { dir }
    }

    fn names(&self) -> PathBuf {
        self.dir.join("names/libSceIme.yaml")
    }

    fn measured(&self) -> PathBuf {
        self.dir.join("measured/ps4/libSceIme")
    }

    fn session(&self) -> Session {
        let path = NamesPath::new(self.names()).expect("a names path");
        Session::open(path, &self.measured())
            .expect("opens")
            .with_tools(support::tools().clone())
    }

    fn wb(&self) -> Workbench {
        Workbench::new(self.session())
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// Answer the source a committed name or type asks for (ps4-abi decision-18) with a source of the right
/// shape for its part, and require nothing more to be asked.
fn cite(wb: &mut Workbench, on: On, committed: Committed) {
    let Some((then @ Target::Source { part, .. }, _)) = committed.then else {
        panic!("no source asked for: {}", committed.message);
    };
    let text = if matches!(part, "name" | "structure") {
        "reading libSceIme.sprx 0x1000"
    } else {
        "measurement a test"
    };
    let done = wb.commit(on, then, text).expect("sourced");
    assert_eq!(None, done.then, "{}", done.message);
}

/// `text` committed for `target`, then its source.
fn set(wb: &mut Workbench, on: On, target: Target, text: &str) {
    let committed = wb.commit(on, target, text).expect("set");
    cite(wb, on, committed);
}

/// Edits of function `nid`, which is measured.
fn function<'a>(wb: &Workbench, nid: &'a str) -> On<'a> {
    assert!(
        wb.marks().rows.iter().any(|r| r.nid == nid),
        "the function is measured"
    );
    On::Function(nid)
}

/// Edits of layout `key`, which is measured.
fn structure<'a>(wb: &Workbench, key: &'a str) -> On<'a> {
    assert!(
        wb.session.structures().iter().any(|r| r.key == key),
        "the layout is measured"
    );
    On::Layout(key)
}

fn param(index: usize, part: Part) -> Target {
    Target::Param { index, part }
}

fn field(index: usize, part: Part) -> Target {
    Target::Field { index, part }
}

fn generate_header(tree: &Tree) -> String {
    let files = atlas_generate::generate::generate(
        &tree.dir.join("names"),
        &tree.dir.join("measured/ps4"),
        &["libSceIme".to_string()],
        support::tools().headers(),
    )
    .expect("the saved names file generates");
    files["libSceIme.h"].clone()
}

// --- AC1: a person names parameters, fields and types, and only names/ is written -----------------

#[test]
fn a_function_is_named_and_typed_and_saved_to_names_only() {
    let tree = Tree::new("name");
    let measured_before = support::ime::dir_bytes(&tree.measured());
    let mut wb = tree.wb();
    let on = function(&wb, KEYBOARD_OPEN);
    // The name its hash backs needs no source.
    let named = wb
        .commit(on, Target::FunctionName, "sceImeKeyboardOpen")
        .expect("named");
    assert_eq!(None, named.then, "{}", named.message);
    set(&mut wb, on, Target::Returns, "int32_t");
    // Two parameters, the second an address as measured.
    wb.session.add_param(KEYBOARD_OPEN).expect("added");
    wb.session.add_param(KEYBOARD_OPEN).expect("added");
    set(&mut wb, on, param(0, Part::Name), "userId");
    set(&mut wb, on, param(0, Part::Type), "int32_t");
    set(&mut wb, on, param(1, Part::Name), "param");
    // The new parameter's type, void * as measured, is kept, and given its source.
    let kept = wb.current(on, param(1, Part::Type));
    assert_eq!("void *", kept);
    set(&mut wb, on, param(1, Part::Type), &kept);
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");

    // The names file has it, the check agrees, and the header declares it.
    let text = std::fs::read_to_string(tree.names()).expect("saved");
    let doc = names::read(&text).expect("reads");
    let measured: Value = support::ime::read_doc(&tree.measured());
    assert!(
        names::check_all(&doc, Some(&measured), None, &[], support::tools().headers()).is_empty()
    );
    // Its floor of 2 has no ceiling measured, so the list is pending (ps4-abi ABI-97, option D): the header
    // declares it () and names the list the file proposes.
    let header = generate_header(&tree);
    assert!(header.contains("int32_t sceImeKeyboardOpen();"), "{header}");
    // ATL-34: the proposal is the evidence's, on the manual page, not the header's.
    let manual = wb
        .session
        .manual_page(KEYBOARD_OPEN)
        .expect("a page")
        .replace('\n', " ");
    assert!(
        manual.contains("proposes sceImeKeyboardOpen(int32_t userId, void *param)"),
        "{manual}"
    );
    // ⚠ And the measurement is exactly what it was.
    assert_eq!(measured_before, support::ime::dir_bytes(&tree.measured()));
}

#[test]
fn a_structure_is_named_and_its_fields_divided() {
    let tree = Tree::new("struct");
    // Unbind the committed SceImeParam by starting from a names file without it.
    let mut doc = tree.session().names().clone();
    doc["structures"] = json!([]);
    std::fs::write(tree.names(), names::write(&doc, "")).expect("write");
    let mut wb = tree.wb();
    let on = structure(&wb, PARAM);
    set(&mut wb, on, Target::StructureName, "SceImeParam");
    // It starts as one run of filler over the measured 96 bytes.
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    assert_eq!("uint8_t[96]", wb.current(on, field(0, Part::Type)));
    // Divide it: a 4-byte field at 0 where the non-zero store was, then 92 bytes of filler.
    set(&mut wb, on, field(0, Part::Type), "uint32_t");
    assert_eq!("unmeasured0", wb.current(on, field(0, Part::Name)));
    set(&mut wb, on, field(0, Part::Name), "size");
    wb.session.toggle_field_unsure(PARAM, 0).expect("unsure");
    wb.session.add_field(PARAM).expect("added");
    assert_eq!("uint8_t[1]", wb.current(on, field(1, Part::Type)));
    set(&mut wb, on, field(1, Part::Type), "uint8_t[92]");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");
    let header = generate_header(&tree);
    assert!(header.contains("uint32_t size;"));
    assert!(header.contains("uint8_t field4[92];"));
}

// --- AC2: every field carries its measurement beside it --------------------------------------------

#[test]
fn every_parameter_carries_its_width_its_use_and_the_floor() {
    let tree = Tree::new("evidence");
    let wb = tree.wb();
    function(&wb, PANEL_SIZE);
    let (_, params) = wb.parameters(PANEL_SIZE);
    for (i, name) in ["param", "width", "height"].iter().enumerate() {
        assert_eq!(
            Some(*name),
            params[i].declared.as_ref().and_then(|p| p.name.as_deref())
        );
        assert_eq!(
            "width 64 bits · used as pointer · within floor 3",
            params[i].measure
        );
    }
    // The facts in short: a floor and no ceiling, never one number.
    let arity = &wb.findings(PANEL_SIZE)[0];
    assert_eq!("floor 3 .. no ceiling", arity.text);
    // And each in full, with how it was learned.
    let whole = wb.session.function_evidence(PANEL_SIZE).join("\n");
    for fact in [
        "floor 3 — the callee itself at 0x18a0",
        "assumes: the run followed one path",
        "ceiling: none measured",
        "variadic: no (prologue)",
        "not established — ceiling",
    ] {
        assert!(whole.contains(fact), "missing {fact:?}:\n{whole}");
    }
}

#[test]
fn every_field_carries_the_accesses_under_it_and_the_extent() {
    let tree = Tree::new("fields");
    let wb = tree.wb();
    structure(&wb, PARAM);
    let m = wb.layout_model(PARAM).expect("a layout");
    let rows = atlas_app::layouts::field_rows(&wb.session, &wb.marks().faults, &m);
    let size = &rows[0];
    assert_eq!(
        ("size", '●', "uint32_t", '●'),
        (
            size.name.as_str(),
            size.name_status,
            size.ty.as_str(),
            size.type_status
        )
    );
    assert_eq!("write +0/4, write +0/32 · extent 96", size.evidence);
    assert!(size.unsure);
    // And every fact in full, with how it was learned.
    let whole = wb.session.structure_evidence(PARAM).join("\n");
    for fact in [
        "extent 96 bytes",
        "access +32 width 32 write",
        "not established — fields_complete",
    ] {
        assert!(whole.contains(fact), "missing {fact:?}:\n{whole}");
    }
}

/// A ceiling shows how many callers agree and its own assumption, apart from the floor's.
#[test]
fn a_ceiling_shows_its_agreeing_callers_and_its_assumption_apart_from_the_floor() {
    let tree = Tree::new("ceiling");
    let mut measured: Value = support::ime::read_doc(&tree.measured());
    let record = &mut measured["functions"][PANEL_SIZE];
    record["arity"]["ceiling"] = json!({
        "value": 3, "callers": ["a.sprx:fn_1:0x10", "b.sprx:fn_2:0x20"],
        "source": "two callers", "method": "calls[]", "task": "ABI-7",
        "assumes": "each caller was type-checked against Sony's prototype"});
    support::ime::write_doc(&tree.measured(), &measured);
    let wb = tree.wb();
    function(&wb, PANEL_SIZE);
    // In short: both numbers, the callers counted, and the call sites the ceiling rests on.
    assert_eq!(
        "floor 3 .. ceiling 3 (2 caller(s))",
        wb.findings(PANEL_SIZE)[0].text
    );
    assert_eq!(
        vec!["a.sprx:fn_1:0x10", "b.sprx:fn_2:0x20"],
        wb.session.ceiling_callers(PANEL_SIZE)
    );
    let whole = wb.session.function_evidence(PANEL_SIZE).join("\n");
    assert!(
        whole.contains("ceiling 3 — from two callers; 2 caller(s) agree"),
        "{whole}"
    );
    assert!(
        whole.contains("assumes: each caller was type-checked"),
        "{whole}"
    );
    assert!(
        whole.contains("assumes: the run followed one path"),
        "{whole}"
    );
}

// --- AC3: a name that does not hash is refused -----------------------------------------------------

#[test]
fn a_misspelled_name_is_refused_and_nothing_is_set() {
    let tree = Tree::new("misspell");
    let mut wb = tree.wb();
    let on = function(&wb, KEYBOARD_OPEN);
    // What a front end shows as it is typed: the hash, and whether it is this function's.
    assert_ne!(KEYBOARD_OPEN, atlas_shared::nid("sceImeKeyboardOpn"));
    let refused = wb
        .commit(on, Target::FunctionName, "sceImeKeyboardOpn")
        .expect_err("refused");
    assert!(refused.contains("not this function's name"), "{refused}");
    assert!(wb.session.function_entry(KEYBOARD_OPEN).is_none());
    // Fixed.
    assert_eq!(KEYBOARD_OPEN, atlas_shared::nid("sceImeKeyboardOpen"));
    wb.commit(on, Target::FunctionName, "sceImeKeyboardOpen")
        .expect("named");
    assert!(wb.session.function_entry(KEYBOARD_OPEN).is_some());
}

/// The name of another measured function is as wrong here as a misspelling: it hashes, but not to
/// the function being named.
#[test]
fn another_functions_name_is_refused_too() {
    let tree = Tree::new("other");
    let mut wb = tree.wb();
    let on = function(&wb, KEYBOARD_OPEN);
    assert!(wb.commit(on, Target::FunctionName, "sceImeClose").is_err());
    assert!(wb.session.function_entry(KEYBOARD_OPEN).is_none());
}

// --- AC4: unsure and opaque survive into the generated header --------------------------------------

#[test]
fn unsure_and_opaque_set_here_survive_into_the_header() {
    let tree = Tree::new("flags");
    let mut wb = tree.wb();
    // A parameter marked unsure.
    function(&wb, PANEL_SIZE);
    wb.session
        .toggle_param_unsure(PANEL_SIZE, 1)
        .expect("unsure");
    // A layout with no extent, named and therefore opaque.
    let on = structure(&wb, NO_EXTENT);
    set(
        &mut wb,
        on,
        Target::StructureName,
        "SceImeTextFilterScratch",
    );
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");
    let header = generate_header(&tree);
    // ATL-34: what the header's comments said is the evidence's: the manual page's, and the
    // library page's for a structure.
    let manual = wb
        .session
        .manual_page(PANEL_SIZE)
        .expect("a page")
        .replace('\n', " ");
    assert!(
        manual.contains("param 1 (width): Warning: UNSURE"),
        "{manual}"
    );
    let doc = names::read(&std::fs::read_to_string(tree.names()).expect("saved")).expect("reads");
    let measured: Value = support::ime::read_doc(&tree.measured());
    let entry = doc["structures"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|e| e["structure"] == "SceImeTextFilterScratch")
        .expect("the structure");
    let evidence =
        atlas_generate::generate::structure_evidence(entry, &measured, "names/libSceIme.yaml")
            .expect("its evidence");
    assert_eq!(
        "SceImeTextFilterScratch: no measured extent, so this is an opaque declaration on purpose.",
        evidence[0]
    );
    assert!(
        header.contains("/* evidence: orbkit.dev/types/SceImeTextFilterScratch.html#evidence */")
    );
    assert!(header.contains("typedef struct SceImeTextFilterScratch SceImeTextFilterScratch;"));
}

/// Opaque over a layout with an extent drops the fields, and over a layout with no extent it cannot
/// be turned off at all.
#[test]
fn opaque_is_the_only_state_a_layout_without_an_extent_can_have() {
    let tree = Tree::new("opaque");
    let mut wb = tree.wb();
    let on = structure(&wb, NO_EXTENT);
    set(&mut wb, on, Target::StructureName, "Scratch");
    let refused = wb.session.toggle_opaque(NO_EXTENT).expect_err("no extent");
    assert!(refused.0.contains("only honest declaration"), "{refused}");
    wb.session.toggle_opaque(PARAM).expect("opaque");
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let i = wb.session.structure_entry(PARAM).expect("bound");
    assert_eq!(true, wb.session.names()["structures"][i]["opaque"]);
    assert!(wb.session.names()["structures"][i].get("fields").is_none());
}

/// A save that would contradict the measurement is refused, and nothing is written.
#[test]
fn a_contradiction_is_not_saved() {
    let tree = Tree::new("refuse");
    let before = std::fs::read(tree.names()).expect("read");
    let mut wb = tree.wb();
    function(&wb, PANEL_SIZE);
    wb.session.remove_param(PANEL_SIZE, 0).expect("removed");
    assert!(
        !wb.session.faults().is_empty(),
        "two parameters under a floor of 3"
    );
    let message = wb.save(&[]).message;
    assert!(message.starts_with("not saved"), "{message}");
    assert_eq!(before, std::fs::read(tree.names()).expect("read"));
}

// --- AC5: no code path writes measured/ ------------------------------------------------------------

#[test]
fn a_names_path_cannot_be_made_for_anything_but_names_yaml() {
    assert!(NamesPath::new("names/libSceIme.yaml").is_ok());
    assert!(NamesPath::new("/somewhere/orbdata/names/libSceIme.yaml").is_ok());
    for bad in [
        "measured/ps4/libSceIme",
        "measured/names/libSceIme.yaml",
        "names/libSceIme.json",
        "libSceIme.yaml",
        "include/orbis/names/libSceIme.h",
        "names/../measured/libSceIme.yaml",
    ] {
        assert!(NamesPath::new(bad).is_err(), "{bad} was accepted");
    }
}

/// The session's sources, every file under src/ (the Atlas trait over it in api/, ATL-5.10b; the
/// session's, the workbench's and the views' modules) but commands/ (the front ends' commands,
/// which write what they generate where they are told) and tiny.rs (the synthetic
/// project the recording is asked of, laid out in a scratch directory its caller gives, never by a
/// front end): the editing model, and its one write (ps4-abi decision-35, ABI-136.2).
fn sources() -> Vec<(PathBuf, String)> {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    let mut dirs = vec![src];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !path.ends_with("src/commands") {
                    dirs.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("src/tiny.rs")
            {
                let text = std::fs::read_to_string(&path).expect("read");
                out.push((path, text));
            }
        }
    }
    assert!(out.len() >= 3, "found the crate's sources");
    // Not vacuous over the modules in directories: the session's and the workbench's are read.
    for nested in ["src/session/libraries.rs", "src/workbench/saving.rs"] {
        assert!(out.iter().any(|(p, _)| p.ends_with(nested)), "{nested}");
    }
    out
}

fn count(needle: &str) -> usize {
    sources()
        .iter()
        .map(|(_, t)| t.matches(needle).count())
        .sum()
}

/// ⚠ ps4-abi decision-1, by construction rather than by care: one filesystem write in this crate, through a
/// `NamesPath` or an `AnnotationsPath` (ps4-abi decision-38),
/// atomic (ps4-abi ABI-98): `write_atomically` creates a temporary file beside
/// the names file, renames it over it, and removes it when that fails; nothing else in the crate
/// creates, renames or copies a file. Submission rollback uses the same typed authority
/// to restore a document, or remove a new document when a later file refuses.
#[test]
fn the_crate_writes_one_file_and_it_is_the_names_file() {
    assert_eq!(0, count("fs::write("), "no write but the atomic one");
    // Ordinary names/annotations writes and rollback all retain typed choice paths.
    assert_eq!(
        4,
        count("write_atomically("),
        "defined once, called three times"
    );
    let annotations = sources()
        .into_iter()
        .find(|(p, _)| p.ends_with("atlas-app/src/annotations.rs"))
        .expect("annotations.rs")
        .1;
    assert!(annotations.contains("crate::write_atomically(self.path.as_path(), &text)"));
    assert!(annotations.contains("pub path: AnnotationsPath,"));
    // The directories made: the annotations file's own, under annotations/, and (ATL-66.7) the
    // names file's own, names/<platform>/ before a platform's first save, each where the save
    // writes, each by its file's parent.
    assert_eq!(2, count("create_dir_all("), "two directories made");
    assert!(annotations.contains("std::fs::create_dir_all(dir)"));
    let lib = sources()
        .into_iter()
        .find(|(p, _)| p.ends_with("atlas-app/src/lib.rs"))
        .expect("lib.rs")
        .1;
    assert!(lib.contains("if let Some(dir) = self.path.as_path().parent() {\n            std::fs::create_dir_all(dir)"));
    let (path, text) = sources()
        .into_iter()
        .find(|(_, t)| t.contains("fn write_atomically("))
        .expect("the write");
    assert!(path.ends_with("atlas-app/src/lib.rs"), "{}", path.display());
    assert!(text.contains("write_atomically(self.path.as_path(), &text)"));
    assert!(text.contains("model_batch::transaction::writing(path, Some(text.as_bytes()), true)?;"));
    assert!(text.contains("write_atomically_unjournaled(path, text)"));
    let body = text
        .split("fn write_atomically_unjournaled(")
        .nth(1)
        .and_then(|b| b.split("\n}\n").next())
        .expect("its body");
    for (once, what) in [
        ("File::create(&temp)", "the temporary file"),
        ("fs::rename(&temp, path)", "the rename over the names file"),
        ("fs::remove_file(&temp)", "the temporary file removed"),
    ] {
        assert!(body.contains(once), "{what}");
        assert_eq!(1, count(once), "{once} appears elsewhere in atlas-app/src");
    }
    assert!(lib.contains("Names(NamesPath)"));
    assert!(lib.contains("Annotations(annotations::AnnotationsPath)"));
    assert!(lib.contains("fn restore_choice(path: &ChoicePath, original: Option<&str>)"));
    assert!(lib.contains("std::fs::remove_file(path.as_path())"));
    for (anywhere, times) in [("File::create", 1), ("fs::rename", 1), ("fs::remove", 2)] {
        assert_eq!(
            times,
            count(anywhere),
            "{anywhere} appears outside the save"
        );
    }
    for forbidden in [
        "OpenOptions",
        "fs::copy",
        "create_dir(",
        "&mut self.measured",
        "self.measured =",
    ] {
        assert_eq!(
            0,
            count(forbidden),
            "{forbidden} appears in abi-session/src"
        );
    }
}

/// The control for the scan above: it finds what it looks for, so a zero means absence.
#[test]
fn the_source_scan_can_see_what_it_counts() {
    assert!(count("fn save(") == 2, "Library's and Workbench's");
    assert!(count("NamesPath") > 1);
}

// --- AC6: nothing is suggested from a header ----------------------------------------------------------

/// No autocomplete and no suggestion from a header: the crate reads the files it is given — the
/// measurement, the names file, when there is one the hints `ps4-abi hints` wrote (ps4-abi ABI-42), and the
/// pinned tree's syscalls.master (ps4-abi ABI-53), whose every proposal carries its source, and the pinned
/// tree's manual page for a function, shown and never saved (ps4-abi ABI-66) — and never looks at a header
/// or lists a directory. The console runs a doc's source offers (ps4-abi decision-24) are listed by
/// atlas_format::runs::run_ids, from hardware/ and nowhere else, and the sets by atlas_choices::sets.
#[test]
fn nothing_is_read_from_any_header_and_no_directory_is_searched() {
    // "glob(" and "glob::": a directory searched by pattern; the word in `globals` is data (ps4-abi ABI-152).
    for forbidden in [
        ".h\"",
        "include/",
        "read_dir",
        "glob(",
        "glob::",
        "autocomplet",
    ] {
        assert_eq!(
            0,
            count(forbidden),
            "{forbidden} appears in abi-session/src"
        );
    }
    // The measurement is read by atlas_generate::generate::measured_for, as the generator reads it
    // (ps4-abi ABI-64), and the image's as read by generate::image_for (ps4-abi ABI-111), so neither is among these.
    // ps4-abi ABI-136.19: and the file of a pinned tree a source form offers and quotes, a page or
    // syscalls.master. ATL-5.10b: and the manual view's FreeBSD page (api/), which the session
    // lists by name, by the path the page names; ATL-17: its own pages are generated, not read.
    // atl-107.7: an annotations check also reads its library's exact names/ path, so a model's
    // instruction quotation uses the same exported names as the code view.
    assert_eq!(
        7,
        count("read_to_string("),
        "the names file, the annotation check's names file, the hints file, syscalls.master, \
         a FreeBSD page and a pinned tree's file a source cites, and the manual view's \
         FreeBSD page, nothing else"
    );
    // ATL-66.5: and a library's measurement on another platform the project holds, read the
    // same way.
    assert_eq!(
        2,
        count("generate::measured_for("),
        "the measurement, and another platform's"
    );
}

// --- ps4-abi decision-8: a function's name from ps4libdoc ------------------------------------------------

/// The verified name is offered for a function — the hash leaves no choice in it — and given with
/// the dumps that list it. It is still committed through the same check, so nothing is written
/// unseen.
#[test]
fn a_known_function_name_is_offered_and_still_checked() {
    let tree = Tree::new("known");
    let session = tree
        .session()
        .with_external(&tree.dir.join("external/ps4libdoc"))
        .expect("external/ps4libdoc reads");
    let mut wb = Workbench::new(session);
    let on = function(&wb, KEYBOARD_OPEN);
    assert!(wb
        .status(KEYBOARD_OPEN)
        .contains(&"· known name only".to_string()));
    assert!(wb
        .session
        .function_evidence(KEYBOARD_OPEN)
        .iter()
        .any(|l| l.contains("ps4libdoc name: sceImeKeyboardOpen")));
    let offered = wb.current(on, Target::FunctionName);
    assert_eq!("sceImeKeyboardOpen", offered);
    assert_eq!(KEYBOARD_OPEN, atlas_shared::nid(&offered));
    wb.commit(on, Target::FunctionName, &offered)
        .expect("named");
    assert!(wb.session.function_entry(KEYBOARD_OPEN).is_some());
    // ⚠ And a parameter gets nothing offered: it starts unnamed, since a name needs a source.
    wb.session.add_param(KEYBOARD_OPEN).expect("added");
    assert_eq!("", wb.current(on, param(0, Part::Name)));
}

// --- ps4-abi ABI-42: a parameter name proposed from Sony's log strings, with its source ------------------

/// The hint names parameter 1 of PANEL_SIZE "width" from a log string: it is suggested for the
/// parameter, accepted, and the note says where it came from. The control: parameter 0 has no hint,
/// and accepting one there changes nothing.
#[test]
fn a_hint_is_proposed_with_its_source_and_accepted_only_when_taken() {
    let tree = Tree::new("hints");
    let hints = tree.dir.join("hints.json");
    std::fs::write(
        &hints,
        json!({"schema": "ps4-abi-hints/1", "library": "libSceIme", "functions": {
            PANEL_SIZE: {"name": "sceImeGetPanelSize", "strings": [
                {"image": "npxs/NPXS20001/eboot.bin", "offset": "0x10",
                 "string": "sceImeGetPanelSize failed width=%d", "words": ["width"]}],
            "hints": [{"position": 1, "word": "width", "string": "sceImeGetPanelSize failed width=%d",
                       "image": "npxs/NPXS20001/eboot.bin", "function": "fn_100",
                       "log_at": "0x120", "call_at": "0x140"}]}}})
        .to_string(),
    )
    .expect("write");
    let session = tree.session().with_hints(&hints).expect("hints");
    let mut wb = Workbench::new(session);
    function(&wb, PANEL_SIZE);
    let (_, params) = wb.parameters(PANEL_SIZE);
    let s = &params[1].suggestions[0];
    assert_eq!(
        (1, "width", "Sony's log string"),
        (s.rank, s.name.as_str(), s.backing[0].what.as_str())
    );
    assert!(!params[0]
        .suggestions
        .iter()
        .any(|s| s.backing.iter().any(|b| b.what == "Sony's log string")));
    assert!(wb
        .session
        .function_evidence(PANEL_SIZE)
        .iter()
        .any(|l| l.contains("named in a string (ABI-42)")));
    // The control: parameter 0 has none, and accepting there leaves it as it was.
    let before = wb.session.names()["functions"].clone();
    assert!(wb.session.accept_hint(PANEL_SIZE, 0).is_err());
    assert_eq!(before, wb.session.names()["functions"]);
    // Parameter 1: named, and the note carries the source.
    wb.session.accept_hint(PANEL_SIZE, 1).expect("accepted");
    let i = wb.session.function_entry(PANEL_SIZE).expect("an entry");
    let param = &wb.session.names()["functions"][i]["params"][1];
    assert_eq!(param["name"], "width");
    let note = param["note"].as_str().expect("a note");
    assert!(
        note.contains("sceImeGetPanelSize failed width=%d"),
        "{note}"
    );
    assert!(
        note.contains("NPXS20001") && note.contains("ABI-42"),
        "{note}"
    );
    // ps4-abi decision-18: the name's source is the string, at its address, and the check accepts it.
    let source = param["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .find(|s| s["for"] == json!(["name"]))
        .expect("a source for the name");
    assert_eq!(source["kind"], "sony-string");
    assert!(
        source["at"].as_str().is_some_and(|a| a.starts_with("0x")),
        "{source}"
    );
    assert_eq!(source["text"], "sceImeGetPanelSize failed width=%d");
    assert!(
        !wb.session
            .faults()
            .iter()
            .any(|f| f.at.starts_with("functions.sceImeGetPanelSize.params[1]")),
        "{:?}",
        wb.session.faults()
    );
}

// --- ps4-abi decision-15: FreeBSD's manual page proposes names and types where it agrees -----------------

/// A page for sceImeGetPanelSize, built for this test, agrees with its measurement (floor 3, three
/// pointers): its parameter is suggested for each one and accepted, name and type, with the page in
/// the note. The control: a page with two parameters contradicts the floor of 3, is a disagreement,
/// and accepting it changes nothing.
#[test]
fn a_freebsd_page_proposes_only_where_it_agrees() {
    let tree = Tree::new("freebsd");
    let man = |params: &str| {
        let root = tree.dir.join(format!("freebsd-{}", params.len()));
        let dir = root.join("lib/libc/sys");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("sceImeGetPanelSize.2"),
            format!(".Sh SYNOPSIS\n.Ft int\n.Fn sceImeGetPanelSize {params}\n.Sh DESCRIPTION\n"),
        )
        .expect("write");
        root
    };
    let agreeing = man(r#""const void *param" "unsigned *width" "unsigned *height""#);
    let session = tree
        .session()
        .with_freebsd(&agreeing, "FreeBSD 11 @ abc123abc123")
        .expect("pages");
    let mut wb = Workbench::new(session);
    function(&wb, PANEL_SIZE);
    let (_, params) = wb.parameters(PANEL_SIZE);
    let s = &params[1].suggestions[0];
    assert_eq!(
        (1, Some("unsigned *"), "width", "FreeBSD 11 @ abc123abc123"),
        (
            s.rank,
            s.ty.as_deref(),
            s.name.as_str(),
            s.backing[0].what.as_str()
        )
    );
    wb.session.accept_freebsd(PANEL_SIZE, 1).expect("accepted");
    let i = wb.session.function_entry(PANEL_SIZE).expect("an entry");
    let param = &wb.session.names()["functions"][i]["params"][1];
    assert_eq!(param["type"], "unsigned *");
    let note = param["note"].as_str().expect("a note");
    assert!(
        note.contains("sceImeGetPanelSize.2:3 at FreeBSD 11 @ abc123abc123"),
        "{note}"
    );
    // ps4-abi decision-18: the name and type's source is the page at its line, in the tree's commit.
    assert_eq!(
        json!([{"for": ["name", "type"], "kind": "freebsd", "commit": "abc123abc123",
                "at": "lib/libc/sys/sceImeGetPanelSize.2:3"}]),
        param["sources"]
    );

    let disagreeing = man(r#""const void *param" "unsigned *width""#);
    let session = tree
        .session()
        .with_freebsd(&disagreeing, "FreeBSD 11 @ abc123abc123")
        .expect("pages");
    assert!(session
        .function_evidence(PANEL_SIZE)
        .iter()
        .any(|l| l.contains("disagrees") && l.contains("below the measured floor of 3")));
    let mut wb = Workbench::new(session);
    function(&wb, PANEL_SIZE);
    let before = wb.session.names()["functions"].clone();
    assert!(wb.session.accept_freebsd(PANEL_SIZE, 1).is_err());
    assert_eq!(before, wb.session.names()["functions"]);
}

/// ps4-abi ABI-49: two pinned trees whose pages agree with the measurement but name a parameter differently
/// are both suggested, each with its tree; accepting FreeBSD's takes the first in pins.toml's order
/// and its note names that tree. The control: where both trees name it alike, it is suggested once.
#[test]
fn two_trees_that_differ_are_both_suggested_and_the_first_is_taken() {
    let tree = Tree::new("two-trees");
    let man = |name: &str, params: &str| {
        let root = tree.dir.join(name);
        let dir = root.join("lib/libc/sys");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("sceImeGetPanelSize.2"),
            format!(".Sh SYNOPSIS\n.Ft int\n.Fn sceImeGetPanelSize {params}\n"),
        )
        .expect("write");
        root
    };
    let nine = man(
        "nine",
        r#""const void *param" "unsigned *w" "unsigned *height""#,
    );
    let eleven = man(
        "eleven",
        r#""const void *param" "unsigned *width" "unsigned *height""#,
    );
    let session = tree
        .session()
        .with_freebsd(&nine, "FreeBSD 9 @ 9")
        .and_then(|s| s.with_freebsd(&eleven, "FreeBSD 11 @ 11"))
        .expect("pages");
    let mut wb = Workbench::new(session);
    function(&wb, PANEL_SIZE);
    let (_, params) = wb.parameters(PANEL_SIZE);
    let shown = |s: &atlas_app::Suggestion| {
        format!(
            "{} {} {} ({}){}",
            s.rank,
            s.ty.as_deref().unwrap_or(""),
            s.name,
            s.backing[0].what,
            if s.conflict { " ⚠ they differ" } else { "" }
        )
    };
    let width: Vec<String> = params[1].suggestions.iter().map(shown).collect();
    assert_eq!(
        vec![
            "1 unsigned * w (FreeBSD 9 @ 9) ⚠ they differ",
            "2 unsigned * width (FreeBSD 11 @ 11) ⚠ they differ"
        ],
        width
    );
    let height: Vec<String> = params[2].suggestions.iter().map(shown).collect();
    assert_eq!(1, height.len(), "{height:?}");
    assert!(!height[0].contains("they differ"), "{height:?}");
    wb.session.accept_freebsd(PANEL_SIZE, 1).expect("accepted");
    let i = wb.session.function_entry(PANEL_SIZE).expect("an entry");
    let param = &wb.session.names()["functions"][i]["params"][1];
    assert_eq!(param["name"], "w");
    assert!(param["note"]
        .as_str()
        .is_some_and(|n| n.contains("FreeBSD 9 @ 9")));
    // ps4-abi ABI-62: the second suggestion, FreeBSD 11's, with its tree in the note; a third, which is no
    // suggestion, changes nothing.
    wb.session.take_suggestion(PANEL_SIZE, 1, 2).expect("taken");
    let param = wb.session.names()["functions"][i]["params"][1].clone();
    assert_eq!(param["name"], "width");
    assert!(param["note"]
        .as_str()
        .is_some_and(|n| n.contains("FreeBSD 11 @ 11") && !n.contains("FreeBSD 9 @ 9")));
    let before = wb.session.names()["functions"].clone();
    assert!(wb.session.take_suggestion(PANEL_SIZE, 1, 3).is_err());
    assert_eq!(before, wb.session.names()["functions"]);
}

// --- ps4-abi decision-18: a typed name needs a clean source ------------------------------------------------

/// A committed parameter name asks for its source; a measurement is refused there, because nothing
/// measured gives a name. The control: an address is accepted, and the check has nothing left to
/// refuse.
#[test]
fn a_typed_name_needs_an_address_or_a_run() {
    let tree = Tree::new("typed-source");
    let mut wb = tree.wb();
    let on = function(&wb, PANEL_SIZE);
    assert_eq!("param", wb.current(on, param(0, Part::Name)));
    let committed = wb
        .commit(on, param(0, Part::Name), "buffer")
        .expect("named");
    let Some((then @ Target::Source { part: "name", .. }, _)) = committed.then else {
        panic!("no source for the name: {}", committed.message)
    };
    let refused = wb
        .commit(on, then, "measurement a pointer")
        .expect_err("a measurement was taken for a name");
    assert!(refused.contains("address, a run or a commit"), "{refused}");
    wb.commit(on, then, "reading libSceIme.sprx 0x2a40")
        .expect("sourced");
    let i = wb.session.function_entry(PANEL_SIZE).expect("an entry");
    let param = &wb.session.names()["functions"][i]["params"][0];
    assert_eq!(param["name"], "buffer");
    assert!(param["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .any(|s| s["kind"] == "reading" && s["at"] == "0x2a40" && s["for"] == json!(["name"])));
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
}

/// A name committed with its source left unanswered stands unsourced, and the file will not save.
/// The control is the test above: with its source, nothing is refused.
#[test]
fn a_name_left_without_its_source_is_not_saved() {
    let tree = Tree::new("unsourced");
    let before = std::fs::read(tree.names()).expect("read");
    let mut wb = tree.wb();
    let on = function(&wb, PANEL_SIZE);
    let committed = wb
        .commit(on, param(0, Part::Name), "param2")
        .expect("named");
    assert!(committed.then.is_some());
    assert!(wb
        .session
        .faults()
        .iter()
        .any(|f| f.code == "missing-source"));
    let message = wb.save(&[]).message;
    assert!(message.contains("not saved"), "{message}");
    assert_eq!(before, std::fs::read(tree.names()).expect("read"));
}

// --- ps4-abi ABI-66: FreeBSD's whole page -------------------------------------------------------------------

/// A page for sceImeGetPanelSize built for this test, long enough to scroll: its prototype takes
/// `params`, and `marker` tells one tree's page from another's.
fn long_page(params: &str, marker: &str) -> String {
    let mut s = format!(
        ".Dd September 25, 2026\n.Dt SCEIMEGETPANELSIZE 2\n.Os\n.Sh NAME\n.Nm sceImeGetPanelSize\n\
         .Nd measure the panel for {marker}\n.Sh SYNOPSIS\n.Ft int\n.Fn sceImeGetPanelSize {params}\n\
         .Sh DESCRIPTION\nThe first paragraph of the description.\n.Sh ERRORS\n.Bl -tag -width Er\n"
    );
    for i in 0..80 {
        s.push_str(&format!(".It Bq Er E{i:03}\nError number {i}.\n"));
    }
    s.push_str(".El\n.Sh SEE ALSO\n.Xr sceImeOpen 2\n");
    s
}

const AGREEING: &str = r#""const void *param" "unsigned *width" "unsigned *height""#;

/// One tree per `(name, page)`, each with sceImeGetPanelSize's page.
fn trees_with(tree: &Tree, pages: &[(&str, String)]) -> Vec<PathBuf> {
    pages
        .iter()
        .map(|(name, text)| {
            let root = tree.dir.join(name);
            let dir = root.join("lib/libc/sys");
            std::fs::create_dir_all(&dir).expect("mkdir");
            std::fs::write(dir.join("sceImeGetPanelSize.2"), text).expect("write");
            root
        })
        .collect()
}

/// The page, whole, from the tree whose page agrees in shape; rendered, it holds its name line, its
/// description, its prototype, every error and its SEE ALSO.
#[test]
fn freebsds_page_is_given_whole_where_it_agrees() {
    let tree = Tree::new("manual");
    let roots = trees_with(&tree, &[("eleven", long_page(AGREEING, "eleven"))]);
    let session = tree
        .session()
        .with_freebsd(&roots[0], "FreeBSD 11 @ abc123abc123")
        .expect("pages");
    let manuals = session.freebsd_manuals(PANEL_SIZE);
    assert_eq!(1, manuals.len());
    assert_eq!("lib/libc/sys/sceImeGetPanelSize.2", manuals[0].page);
    assert_eq!(vec!["FreeBSD 11 @ abc123abc123"], manuals[0].trees);
    let page = atlas_external::mdoc::render(manuals[0].source.as_ref().expect("the page"));
    let text = page.text(78).join("\n");
    for line in [
        "measure the panel for eleven",
        "The first paragraph of the description.",
        "sceImeGetPanelSize(const void *param, unsigned *width, unsigned *height);",
        "[E000]",
        "[E079]",
        "sceImeOpen(2)",
    ] {
        assert!(text.contains(line), "{line:?}:\n{text}");
    }
}

/// A page that contradicts the measurement is not offered. The control is the test above, where
/// the same page with three parameters is.
#[test]
fn a_disagreeing_page_is_not_offered() {
    let tree = Tree::new("manual-disagrees");
    let two = r#""const void *param" "unsigned *width""#;
    let roots = trees_with(&tree, &[("eleven", long_page(two, "eleven"))]);
    let session = tree
        .session()
        .with_freebsd(&roots[0], "FreeBSD 11 @ abc123abc123")
        .expect("pages");
    assert!(session.freebsd_manuals(PANEL_SIZE).is_empty());
}

/// Where the trees' pages differ both are offered, the first in pins.toml's order. The control:
/// pages alike in both trees are one, naming both.
#[test]
fn trees_whose_pages_differ_offer_both() {
    let tree = Tree::new("manual-two");
    let roots = trees_with(
        &tree,
        &[
            ("nine", long_page(AGREEING, "nine")),
            ("eleven", long_page(AGREEING, "eleven")),
        ],
    );
    let session = tree
        .session()
        .with_freebsd(&roots[0], "FreeBSD 9 @ 9")
        .and_then(|s| s.with_freebsd(&roots[1], "FreeBSD 11 @ 11"))
        .expect("pages");
    let manuals = session.freebsd_manuals(PANEL_SIZE);
    assert_eq!(2, manuals.len());
    assert_eq!(vec!["FreeBSD 9 @ 9"], manuals[0].trees);
    assert_eq!(vec!["FreeBSD 11 @ 11"], manuals[1].trees);
    let text = |i: usize| {
        atlas_external::mdoc::render(manuals[i].source.as_ref().expect("the page"))
            .text(78)
            .join("\n")
    };
    assert!(text(0).contains("measure the panel for nine"));
    assert!(text(1).contains("measure the panel for eleven"));
    assert!(!text(1).contains("measure the panel for nine"));

    let alike = Tree::new("manual-alike");
    let roots = trees_with(
        &alike,
        &[
            ("nine", long_page(AGREEING, "both")),
            ("eleven", long_page(AGREEING, "both")),
        ],
    );
    let session = alike
        .session()
        .with_freebsd(&roots[0], "FreeBSD 9 @ 9")
        .and_then(|s| s.with_freebsd(&roots[1], "FreeBSD 11 @ 11"))
        .expect("pages");
    let manuals = session.freebsd_manuals(PANEL_SIZE);
    assert_eq!(1, manuals.len());
    assert_eq!(vec!["FreeBSD 9 @ 9", "FreeBSD 11 @ 11"], manuals[0].trees);
}

// --- ps4-abi decision-24: a doc, sourced by a console run (ps4-abi ABI-45) ------------------------------------------

/// Console runs recorded in the scratch tree's hardware/, as `hardware/<run>.json`.
fn with_runs(tree: &Tree, runs: &[&str]) {
    let dir = tree.dir.join("hardware");
    std::fs::create_dir_all(&dir).expect("mkdir");
    for run in runs {
        std::fs::write(
            dir.join(format!("{run}.json")),
            json!({"schema": "ps4-abi-hw-run/1", "run": run}).to_string(),
        )
        .expect("write");
    }
}

/// A console run's pick, as the form sends it (ps4-abi ABI-136.19).
fn run_pick(run: &str) -> serde_json::Map<String, Value> {
    json!({"kind": "console-run", "run": run})
        .as_object()
        .cloned()
        .expect("a pick")
}

/// A doc for the function and one for a parameter, each set with a console run in one edit
/// (ps4-abi ABI-136.19); the file saves, the check agrees, and the header carries the block.
#[test]
fn a_doc_is_set_with_a_console_run_in_one_edit() {
    let tree = Tree::new("doc");
    with_runs(&tree, &["2026-09-24-orb93b", "2026-09-23-orb88a"]);
    let mut wb = tree.wb();
    assert_eq!(
        vec!["2026-09-23-orb88a", "2026-09-24-orb93b"],
        wb.session.console_runs()
    );
    function(&wb, PANEL_SIZE);
    wb.sourced(
        PANEL_SIZE,
        Target::Doc { param: None },
        "Writes the panel's size.",
        &run_pick("2026-09-24-orb93b"),
        &[],
    )
    .expect("set");
    // Parameter 1, `width`.
    wb.sourced(
        PANEL_SIZE,
        Target::Doc { param: Some(1) },
        "where the width goes",
        &run_pick("2026-09-24-orb93b"),
        &[],
    )
    .expect("set");
    let (_, params) = wb.parameters(PANEL_SIZE);
    assert_eq!(
        Some("where the width goes"),
        params[1]
            .declared
            .as_ref()
            .and_then(|p| p.rest.get("doc").and_then(|d| d.as_str()))
    );
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let message = wb.save(&[]).message;
    assert!(message.starts_with("saved"), "{message}");

    let doc = names::read(&std::fs::read_to_string(tree.names()).expect("saved")).expect("reads");
    let i = wb.session.function_entry(PANEL_SIZE).expect("an entry");
    let entry = &doc["functions"][i];
    assert_eq!("Writes the panel's size.", entry["doc"]);
    assert!(entry["sources"]
        .as_array()
        .expect("sources")
        .iter()
        .any(|s| s["for"] == json!(["doc"])
            && s["kind"] == "console-run"
            && s["run"] == "2026-09-24-orb93b"));
    assert_eq!("where the width goes", entry["params"][1]["doc"]);
    let header = generate_header(&tree);
    assert!(
        header.contains(
            "/**\n * @brief Writes the panel's size.\n *\n * @param width where the width goes\n */\n\
             int32_t sceImeGetPanelSize("
        ),
        "{header}"
    );
}

/// The controls: a doc alone is refused, and with a measurement for its source, and with a run
/// hardware/ does not hold: nothing of it is kept (ps4-abi ABI-136.19). An empty doc removes the doc and its
/// source.
#[test]
fn a_doc_without_a_run_address_or_page_is_not_kept() {
    let tree = Tree::new("doc-unsourced");
    let before = std::fs::read(tree.names()).expect("read");
    let mut wb = tree.wb();
    assert!(wb.session.console_runs().is_empty());
    let on = function(&wb, PANEL_SIZE);
    let doc = "Writes the panel's size.";
    let alone = wb
        .commit(on, Target::Doc { param: None }, doc)
        .expect_err("a doc alone");
    assert!(alone.contains("with its source"), "{alone}");
    let measurement = json!({"kind": "measurement", "fact": "three pointers"});
    let refused = wb
        .sourced(
            PANEL_SIZE,
            Target::Doc { param: None },
            doc,
            measurement.as_object().expect("a pick"),
            &[],
        )
        .expect_err("a measurement was taken for a doc");
    assert_eq!(Some("kind"), refused.field.as_deref(), "{refused:?}");
    let refused = wb
        .sourced(
            PANEL_SIZE,
            Target::Doc { param: None },
            doc,
            &run_pick("2026-01-01-none"),
            &[],
        )
        .expect_err("a run hardware/ does not hold");
    assert_eq!(Some("run"), refused.field.as_deref(), "{refused:?}");
    assert_eq!("", wb.current(on, Target::Doc { param: None }));
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    assert_eq!(0, wb.session.unsaved().edits);
    assert_eq!(before, std::fs::read(tree.names()).expect("read"));

    // An empty doc removes it and its source. This fixture has no image; cite its own
    // synthetic string here. Image-backed readings are exercised in reading.rs.
    let reading = json!({"kind": "sony-string", "image": "libSceIme.sprx", "at": "0x0", "text": "A string written for this test."});
    wb.sourced(
        PANEL_SIZE,
        Target::Doc { param: None },
        doc,
        reading.as_object().expect("a pick"),
        &[],
    )
    .expect("set");
    assert_eq!(doc, wb.current(on, Target::Doc { param: None }));
    let removed = wb
        .commit(on, Target::Doc { param: None }, "")
        .expect("removed");
    assert_eq!(None, removed.then, "{}", removed.message);
    assert!(wb.session.faults().is_empty(), "{:?}", wb.session.faults());
    let i = wb.session.function_entry(PANEL_SIZE).expect("an entry");
    assert!(wb.session.names()["functions"][i].get("doc").is_none());
}

// --- ps4-abi decision-26: the console runs that called a function (ps4-abi ABI-83) --------------------------------

/// A run recorded by `ps4-abi record` in the scratch tree's hardware/, as `hardware/<run>/`: its
/// record names `function` under `tag`, and its log carries `lines` under that tag.
fn with_dir_run(tree: &Tree, run: &str, tag: &str, function: &str, lines: &[&str]) {
    let dir = tree.dir.join("hardware").join(run);
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut klog = vec![
        "12:00:00.000 <118>run.begin panel".to_string(),
        format!("12:00:00.001 <118>run.call {tag} {function}"),
    ];
    klog.extend(
        lines
            .iter()
            .map(|l| format!("12:00:00.002 <118>sce.{tag} {l}")),
    );
    klog.push("12:00:00.003 <118>run.end panel".into());
    std::fs::write(dir.join("run.klog"), klog.join("\n") + "\n").expect("write");
    std::fs::write(
        dir.join("run.json"),
        json!({
            "schema": "ps4-abi-hw-run/2", "run": run, "log": "run.klog",
            "targets": {}, "calls": {tag: {"function": function}},
        })
        .to_string(),
    )
    .expect("write");
}

/// A function has a finding for every line a run that called it logged under the tag, in their own
/// section; one's detail names the klog and the line. The control: a function no run called has
/// none, though runs are recorded.
#[test]
fn a_function_has_the_console_runs_that_called_it_with_their_lines() {
    let tree = Tree::new("runs");
    assert_eq!(PANEL_SIZE, atlas_shared::nid("sceImeGetPanelSize"));
    with_runs(&tree, &["2026-09-26-later"]);
    with_dir_run(
        &tree,
        "2026-09-25-panel",
        "panel",
        "sceImeGetPanelSize",
        &[
            "sceImeGetPanelSize rc 0x00000000   <- the author's prose",
            "0000: 80 07 00 00",
        ],
    );
    let wb = tree.wb();
    function(&wb, PANEL_SIZE);
    let findings = wb.findings(PANEL_SIZE);
    let runs: Vec<&atlas_app::findings::Finding> = findings
        .iter()
        .filter(|f| f.section() == atlas_app::findings::Section::Run)
        .collect();
    let texts: Vec<&str> = runs.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(2, runs.len(), "{texts:?}");
    assert!(runs.iter().all(|f| f.label == "run"));
    assert!(
        texts[0].starts_with("2026-09-25-panel panel (call): sceImeGetPanelSize rc 0x00000000"),
        "{texts:?}"
    );
    assert_eq!("2026-09-25-panel panel (call): 0000: 80 07 00 00", texts[1]);
    assert!(
        !texts.iter().any(|t| t.contains("the author's prose")),
        "prose is not data: {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t.contains("2026-09-26-later")),
        "a run that did not call it: {texts:?}"
    );
    let detail = runs[1].detail().join("\n");
    assert!(
        detail.contains("hardware/2026-09-25-panel/run.klog:4  0000: 80 07 00 00"),
        "{detail}"
    );
    assert!(detail.contains("method: call"), "{detail}");

    let other = tree.wb();
    function(&other, KEYBOARD_OPEN);
    assert!(!other
        .findings(KEYBOARD_OPEN)
        .iter()
        .any(|f| f.label == "run" || f.text.contains("2026-09-25-panel")));
}

/// A doc's form offers the runs that called the function, not a later run that did not
/// (ps4-abi ABI-136.19). The control: a function no run called is offered none, and told how one is made.
#[test]
fn a_run_that_called_the_function_is_offered_as_its_console_run_source() {
    let tree = Tree::new("runs-source");
    with_runs(&tree, &["2026-09-26-later"]);
    with_dir_run(
        &tree,
        "2026-09-25-panel",
        "panel",
        "sceImeGetPanelSize",
        &["sceImeGetPanelSize rc 0x00000000"],
    );
    let runs = |nid: &str| {
        let mut wb = tree.wb();
        function(&wb, nid);
        let form = wb.source_form(nid, "doc", None).expect("a form");
        form.kinds
            .into_iter()
            .find(|k| k.kind == "console-run")
            .expect("a console run is offered")
            .level
    };
    let offered = runs(PANEL_SIZE);
    let labels: Vec<&str> = offered.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(vec!["2026-09-25-panel"], labels);
    assert_eq!(json!("2026-09-25-panel"), offered.choices[0].set["run"]);
    let none = runs(&atlas_shared::nid("sceImeClose"));
    assert!(none.choices.is_empty());
    assert_eq!(Some(atlas_app::source_form::NO_RUN), none.none.as_deref());

    // A type committed for the function is offered the run too, and nothing is filled for the
    // person.
    let returns = |nid: &str| {
        let mut wb = tree.wb();
        let on = function(&wb, nid);
        let current = wb.current(on, Target::Returns);
        let committed = wb.commit(on, Target::Returns, &current).expect("set");
        match committed.then {
            Some((
                Target::Source {
                    part: "returns", ..
                },
                prefill,
            )) => (prefill, committed.message),
            other => panic!("no source asked for: {other:?} {}", committed.message),
        }
    };
    let (prefill, message) = returns(PANEL_SIZE);
    assert!(prefill.is_empty());
    assert!(
        message.contains("runs that called it: 2026-09-25-panel (console-run 2026-09-25-panel)"),
        "{message}"
    );
    // The control: a function no run called is offered none.
    let (_, message) = returns(&atlas_shared::nid("sceImeClose"));
    assert!(!message.contains("runs that called it"), "{message}");
}
