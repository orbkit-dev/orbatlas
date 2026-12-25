// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-46: a function's code over tiny.c's module placed in a module cache, and the rule that
//! nothing of the module is written anywhere: the names file saved after reading the code holds no
//! instruction of it, and nothing else appears on disk. ps4-abi ABI-74, ABI-76: unexported functions are
//! followed into and labelled.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::{Followed, On, Shown, Target, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_decomp::listing::Jump;
use atlas_shared::nid;

fn files(dir: &Path, into: &mut BTreeSet<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, into);
        } else {
            into.insert(path);
        }
    }
}

/// The code shown as plain text, each line with its marks, or why there is none.
fn code_text(wb: &Workbench, shown: &Shown) -> Vec<String> {
    match wb.code_lines(shown) {
        Ok(lines) => lines.iter().map(atlas_app::code::text).collect(),
        Err(why) => why.lines().map(str::to_string).collect(),
    }
}

/// The workbench over tiny's module, measured from where it lies in `<dir>/ps4/firmware`, with the
/// code looked for there.
fn wb(dir: &Path) -> Workbench {
    wb_with(dir, &[])
}

/// [`wb`] over tiny built with `flags`.
fn wb_with(dir: &Path, flags: &[&str]) -> Workbench {
    let module = support::sce_module::build(&dir.join("build"), flags).expect("tiny.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let code = Code::open(dir, session.measured());
    Workbench::new(session).with_code(code)
}

/// What the code views show of export `nid` of libSceTiny.
fn export(wb: &mut Workbench, nid: &str) -> Shown {
    wb.shown("libSceTiny", nid).expect("listed")
}

#[test]
fn the_code_writes_nothing_and_the_saved_names_file_holds_none_of_it() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wb = wb(&dir);
    let passes_shown = export(&mut wb, &nid("sceTinyPassesSecond"));
    let mut before = BTreeSet::new();
    files(&dir, &mut before);

    let shown = code_text(&wb, &passes_shown);
    let instructions: Vec<String> = wb
        .code_lines(&passes_shown)
        .expect("the image was found")
        .iter()
        .filter(|l| l.address.is_some())
        // Address and instruction: an instruction alone can be a word of English (`ret`).
        .map(|l| l.text().trim().to_string())
        .collect();
    assert!(instructions.len() > 5, "{shown:?}");
    assert!(
        shown
            .iter()
            .any(|l| l.contains("call") && l.contains(&nid("sceTinyTakesPath"))),
        "{shown:?}"
    );

    // Read the code, then name the function and save.
    let passes = nid("sceTinyPassesSecond");
    wb.session
        .name_function(&passes, "sceTinyPassesSecond")
        .expect("named");
    wb.session.set_returns(&passes, "int32_t").expect("returns");
    wb.session
        .set_source(
            &passes,
            atlas_app::Sourced::Function,
            serde_json::json!({"for": ["returns"], "kind": "measurement", "fact": "a test"}),
        )
        .expect("sourced");
    // The listing takes the name names/ now holds.
    assert_eq!("  sceTinyPassesSecond:", code_text(&wb, &passes_shown)[0]);
    let message = wb.save(&[]).message;
    let saved = std::fs::read_to_string(dir.join("names/libSceTiny.yaml"))
        .unwrap_or_else(|e| panic!("{e}: {message}"));

    let mut after = BTreeSet::new();
    files(&dir, &mut after);
    std::fs::remove_dir_all(&dir).ok();

    // The control: the check finds an instruction in text that holds one.
    let listing_text = shown.join("\n");
    assert!(instructions
        .iter()
        .all(|i| listing_text.contains(i.as_str())));
    for i in &instructions {
        assert!(
            !saved.contains(i.as_str()),
            "{i:?} is in the names file:\n{saved}"
        );
    }
    assert!(saved.contains("sceTinyPassesSecond"), "{saved}");
    let new: Vec<&PathBuf> = after.difference(&before).collect();
    assert_eq!(
        vec![&dir.join("names/libSceTiny.yaml")],
        new,
        "the only file written is the names file"
    );
}

/// ps4-abi doc-5 §4: with no image in the cache the code says what to copy, and the findings still come.
#[test]
fn a_missing_image_says_what_to_copy_in_place_of_the_code() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wb = wb(&dir);
    let passes = nid("sceTinyPassesSecond");
    let passes_shown = export(&mut wb, &passes);
    std::fs::remove_file(dir.join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx"))
        .expect("removed");
    wb.code = Some(Code::open(&dir, wb.session.measured()));
    std::fs::remove_dir_all(&dir).ok();
    let shown = code_text(&wb, &passes_shown).join("\n");
    assert!(
        shown.contains("No libSceTiny.sprx for firmware 1.00"),
        "{shown}"
    );
    assert!(shown.contains("atlas-cli store add-firmware"), "{shown}");
    // The findings do not need the image.
    assert!(!wb.session.function_evidence(&passes).is_empty());
}

/// The line of the code whose jump `pick` accepts.
fn call_line(wb: &Workbench, shown: &Shown, pick: impl Fn(&Jump) -> bool) -> Option<usize> {
    wb.code_lines(shown)
        .expect("the image was found")
        .iter()
        .position(|l| l.jump.as_ref().is_some_and(&pick))
}

/// ps4-abi ABI-74: in the code of sceTinyErrnoWrapper, the call of the hidden tiny_errno_callee is
/// `fn_<addr>` with its one caller and followable; it leads to `fn_<addr>` of the same library
/// (ps4-abi ABI-136.15: answered, never gone to), whose place lists that function, and the caller's place
/// lists the caller again. The control: in tiny built without `.eh_frame_hdr` the same call stays
/// an address, and leads nowhere.
#[test]
fn following_an_unexported_function_answers_its_place_which_lists_it() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let mut wb = wb_with(&dir, &flags);
    let wrapper = nid("sceTinyErrnoWrapper");
    let caller = export(&mut wb, &wrapper);
    let call =
        call_line(&wb, &caller, |j| matches!(j, Jump::Function { .. })).expect("fn_ is a jump");
    let lines = wb.code_lines(&caller).expect("lists");
    let Some(Jump::Function { address, .. }) = lines[call].jump else {
        unreachable!()
    };
    let label = format!("fn_{address:x}");
    let drawn = code_text(&wb, &caller)[call].clone();
    assert!(
        drawn.contains(&label) && drawn.contains("1 site(s)") && drawn.contains('⏎'),
        "{drawn}"
    );

    let followed = wb.follow(&caller, call).expect("follows");
    let Followed::Place {
        library,
        function,
        message,
    } = followed.clone()
    else {
        panic!("{followed:?}")
    };
    assert_eq!(
        ("libSceTiny", label.as_str()),
        (library.as_str(), function.as_str())
    );
    let place = wb.shown(&library, &function).expect("its place shows");
    assert!(
        matches!(place, Shown::Unexported { start, .. } if start == address),
        "{place:?}"
    );
    assert_eq!("libSceTiny", wb.session.library());
    let shown = code_text(&wb, &place);
    assert_eq!(format!("  {label}:"), shown[0], "{shown:?}");
    assert!(message.contains(&label), "{message}");

    let again = wb
        .shown("libSceTiny", &wrapper)
        .expect("the caller's place");
    assert_eq!(Shown::Export(wrapper.clone()), again);
    let back = code_text(&wb, &again);
    assert_eq!(format!("  {wrapper}:"), back[0], "{back:?}");
    std::fs::remove_dir_all(&dir).ok();

    // The control: without .eh_frame_hdr the call is a bare address, and leads nowhere.
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wb = wb_with(&dir, &[]);
    let caller = export(&mut wb, &wrapper);
    assert_eq!(
        None,
        call_line(&wb, &caller, |j| matches!(j, Jump::Function { .. }))
    );
    let bare = call_line(&wb, &caller, |j| matches!(j, Jump::Address(_))).expect("an address");
    let refused = wb.follow(&caller, bare).expect_err("nowhere");
    assert!(refused.contains("nowhere to go"), "{refused}");
    std::fs::remove_dir_all(&dir).ok();
}

/// ps4-abi ABI-76: a label for the call of tiny_errno_callee in sceTinyErrnoWrapper's code. The name is
/// committed, then the source, which offers a reading of the image at the address; the label
/// replaces `fn_<addr>` on the call and in the listing followed into, and the file saved holds it on
/// one line. The control: tiny_errno_location, the other unexported callee, keeps its `fn_`.
#[test]
fn a_label_names_an_unexported_function_across_the_code_and_is_saved() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let mut wb = wb_with(&dir, &flags);
    let wrapper = nid("sceTinyErrnoWrapper");
    let caller = export(&mut wb, &wrapper);
    let on = On::Code(&caller);
    let lines = wb.code_lines(&caller).expect("lists");
    let calls: Vec<(usize, u64)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| match l.jump {
            Some(Jump::Function { address, .. }) => Some((i, address)),
            _ => None,
        })
        .collect();
    let [(callee_line, callee), (location_line, location)] = calls[..] else {
        panic!("two unexported callees: {calls:?}")
    };
    let (old, other) = (format!("fn_{callee:x}"), format!("fn_{location:x}"));

    // A line that calls no unexported function, while an export is listed: nothing to name.
    assert!(wb.label_target(&caller, 0).is_err());

    let target = wb.label_target(&caller, callee_line).expect("labelable");
    assert_eq!(callee, target);
    let label = Target::Label { address: callee };
    assert_eq!("", wb.current(on, label));
    // A name that is not a C identifier is refused.
    let refused = wb.commit(on, label, "bad name").expect_err("refused");
    assert!(refused.contains("not a C identifier"), "{refused}");
    let committed = wb.commit(on, label, "tiny_callee").expect("labelled");
    let offered = format!("reading libSceTiny.sprx {callee:#x}");
    assert_eq!(
        Some((Target::LabelSource { address: callee }, offered.clone())),
        committed.then,
        "{}",
        committed.message
    );
    let done = wb
        .commit(on, Target::LabelSource { address: callee }, &offered)
        .expect("sourced");
    assert_eq!(None, done.then, "{}", done.message);

    let shown = code_text(&wb, &caller);
    assert!(
        shown[callee_line].contains("tiny_callee") && !shown[callee_line].contains(&old),
        "{shown:?}"
    );
    assert!(shown[location_line].contains(&other), "{shown:?}");

    // Followed, it lists under its label; a label there, with no call on the line, renames it.
    let Followed::Place {
        library,
        function,
        message,
    } = wb.follow(&caller, callee_line).expect("follows")
    else {
        panic!("not a function")
    };
    let place = wb.shown(&library, &function).expect("its place shows");
    assert_eq!("  tiny_callee:", code_text(&wb, &place)[0]);
    assert!(message.contains("tiny_callee"), "{message}");
    assert_eq!(Ok(callee), wb.label_target(&place, 0));
    assert_eq!(
        "tiny_callee",
        wb.current(On::Code(&place), Target::Label { address: callee })
    );

    // ps4-abi decision-38: the name is saved to the image's annotations, and names/ is not written.
    let message = wb.save(&[]).message;
    let saved = std::fs::read_to_string(dir.join("annotations/ps4/1.00/libSceTiny.yaml"))
        .unwrap_or_else(|e| panic!("{e}: {message}"));
    assert!(!dir.join("names/libSceTiny.yaml").exists(), "{message}");
    std::fs::remove_dir_all(&dir).ok();
    let line = format!(
        "- {{\"address\":\"{callee:#x}\",\"name\":\"tiny_callee\",\"sources\":[{{\"at\":\
         \"{callee:#x}\",\"for\":[\"name\"],\"image\":\"libSceTiny.sprx\",\"kind\":\"reading\"}}]}}"
    );
    assert!(
        saved.contains(&format!("\nfunctions:\n{line}\n")),
        "{saved}"
    );
    let doc = atlas_choices::annotations::read(&saved).expect("reads");
    assert_eq!(
        std::collections::BTreeMap::from([(callee, "tiny_callee".to_string())]),
        atlas_choices::annotations::Annotations::of(&doc).labels
    );
    assert!(!saved.contains(&other), "{saved}");
}

/// ps4-abi ABI-76: the session refuses a label at an export's address and one whose name labels another
/// address, as `check` would; an empty name removes the label. The control: the same name at a
/// fresh address, and a label at an address no export has, are taken.
#[test]
fn a_label_is_refused_at_an_export_and_twice_under_one_name() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wb = wb(&dir);
    std::fs::remove_dir_all(&dir).ok();
    let export = wb
        .session
        .functions()
        .iter()
        .find(|r| r.nid == nid("sceTinyPassesSecond"))
        .map(|r| atlas_choices::names::parse_address(&r.address).expect("an address"))
        .expect("listed");
    let refused = wb
        .session
        .set_label(export, "passes")
        .expect_err("an export");
    assert!(refused.0.contains("is the export"), "{refused}");
    // The workbench refuses to label an export too, before anything is typed.
    let listed = Shown::Unexported {
        start: export,
        end: export + 1,
    };
    let not = wb.label_target(&listed, usize::MAX).expect_err("an export");
    assert!(not.contains("nothing to label"), "{not}");
    assert_eq!(Ok(true), wb.session.set_label(0x77770, "helper"));
    let twice = wb.session.set_label(0x88880, "helper").expect_err("taken");
    assert!(twice.0.contains("already names 0x77770"), "{twice}");
    assert_eq!(Ok(false), wb.session.set_label(0x77770, ""));
    assert_eq!(Ok(true), wb.session.set_label(0x88880, "helper"));
    assert_eq!(None, wb.session.label(0x77770));
}

/// atl-107.57: the listing names a register by the integer argument in it: a float in the list has
/// none of them. The control: an integer in the float's place moves the names on by one.
#[test]
fn the_listing_names_registers_past_a_float() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut wb = wb(&dir);
    let n = nid("sceTinyPassesSecond");
    wb.session
        .name_function(&n, "sceTinyPassesSecond")
        .expect("names");
    for (i, name) in ["scale", "first", "second"].into_iter().enumerate() {
        wb.session.add_param(&n).expect("a parameter");
        wb.session
            .set_param(&n, i, atlas_app::Part::Name, name)
            .expect("named");
    }
    let shown = export(&mut wb, &n);
    let mut text = |first: &str| {
        wb.session
            .set_param(&n, 0, atlas_app::Part::Type, first)
            .expect("typed");
        code_text(&wb, &shown).join("\n")
    };
    let float = text("double");
    assert!(float.contains("arg1/second"), "{float}");
    let integer = text("long");
    assert!(integer.contains("arg1/first"), "{integer}");
}
