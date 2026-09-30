// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-38, ABI-153: a person's names for Sony's code, in annotations/, applied by the
//! decompiler to the one image the file is keyed to. Over tiny.c's module: a local named and typed
//! from the C, an unexported function named from a call, each marked as the person's; the file
//! saved and accepted by the check; the control, the same file with a planted wrong sha256, applied
//! nowhere and said so. ⚠ A missing decomp or tiny's toolchain is a failure, never a skip.

mod support;

use std::path::{Path, PathBuf};

use atlas_app::code::Code;
use atlas_app::workbench::{Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_choices::names::nid;
use atlas_decomp::decomp::TokenKind;

fn root() -> PathBuf {
    support::root().to_path_buf()
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// tiny's module placed in a module cache under `dir`, and its measurement.
fn placed(dir: &Path) -> serde_json::Value {
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let module = support::sce_module::build(&dir.join("build"), &flags).expect("tiny.c builds");
    let placed = dir.join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
        ..Default::default()
    };
    atlas_measure::ingest::ingest(&placed, &options).expect("ingests")
}

/// A workbench over `measured` with annotations/ under `dir`, read as the files are now.
fn workbench(dir: &Path, measured: &serde_json::Value) -> Workbench {
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured.clone(), None)
        .expect("opens")
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let g = support::pins::ghidra(&root().join("pins.toml")).expect("the [ghidra] pin");
    assert!(g.binary.is_file(), "no decomp: run `cargo xtask bootstrap`");
    let code = Code::open(&dir.join("ps4/firmware"), session.measured()).with_ghidra(g);
    Workbench::new(session).with_code(code)
}

fn select(wb: &mut Workbench, nid: &str) {
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == nid)
        .expect("listed");
    wb.select(i);
    wb.unexported = None;
}

/// The first local of an export's C that decomp keeps where a name can be keyed by: the export, the
/// line and the token.
fn a_local(wb: &mut Workbench) -> (String, usize, usize, String) {
    let rows: Vec<String> = wb.marks().rows.iter().map(|r| r.nid.clone()).collect();
    for n in rows {
        select(wb, &n);
        let Ok(p) = wb.decompile_shown() else {
            continue;
        };
        for (i, l) in p.lines.iter().enumerate() {
            if let Some(j) = l
                .tokens
                .iter()
                .position(|t| t.kind == TokenKind::Variable && t.local.is_some())
            {
                return (n, i, j, l.tokens[j].text.clone());
            }
        }
    }
    panic!("no export of tiny has a local decomp keeps in a register or on the stack")
}

fn c(wb: &Workbench) -> String {
    atlas_app::code::c_text(wb.c(), None).join("\n")
}

#[test]
fn a_local_and_an_unexported_function_are_named_applied_marked_and_a_wrong_sha256_applies_nothing()
{
    let dir = std::env::temp_dir().join(format!("ps4-abi-annotations-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _s = Scratch(dir.clone());
    let measured = placed(&dir);
    let mut wb = workbench(&dir, &measured);

    // A local, from the C: its storage is what keys it; its name, then its type, then a source.
    let (export, line, token, _ghidras) = a_local(&mut wb);
    let (function, storage) = wb.local_target(line, token).expect("a local");
    // A type as names/ spells it, told to decomp in its own words; and one no header gives decomp
    // a width for, which is not applied and said so.
    let (fits, decomps, other) = ("int64_t", "int64_t", "NoSuchThing");
    let name = Target::Local {
        function,
        storage,
        part: Part::Name,
    };
    assert_eq!("", wb.current(name));
    let refused = wb.commit(name, "two words").expect_err("not an identifier");
    assert!(refused.contains("bad-name"), "{refused}");
    let committed = wb.commit(name, "the_value").expect("named");
    let (then, offered) = committed.then.expect("a source is asked for");
    wb.commit(then, &offered).expect("sourced");
    let ty = Target::Local {
        function,
        storage,
        part: Part::Type,
    };
    let (then, offered) = wb.commit(ty, other).expect("typed").then.expect("a source");
    wb.commit(then, &offered).expect("sourced");
    assert_eq!("the_value", wb.current(name));
    select(&mut wb, &export);
    wb.decompile_shown().expect("the C again");
    let text = c(&wb);
    // The name stands; a type decomp is given no width for is reported, not applied.
    assert!(text.contains("the_value✎"), "{text}");
    assert!(
        text.contains("not applied: the type of the_value"),
        "{text}"
    );
    let (then, offered) = wb
        .commit(ty, fits)
        .expect("typed again")
        .then
        .expect("a source");
    wb.commit(then, &offered).expect("sourced");

    select(&mut wb, &export);
    let p = wb.decompile_shown().expect("the C again");
    let text = c(&wb);
    assert!(!text.contains("not applied"), "{text}");
    assert!(
        text.contains(&format!("{decomps}✎ the_value✎")),
        "the person's type and mark: {text}"
    );
    assert!(
        p.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .any(|t| t.text == "the_value" && t.person && t.local == Some(storage)),
        "{text}"
    );
    assert!(
        text.contains("annotations/ps4/1.00/libSceTiny.yaml: 1 local(s)"),
        "{text}"
    );

    // An unexported function, from the call in sceTinyErrnoWrapper's C.
    select(&mut wb, &nid("sceTinyErrnoWrapper"));
    let p = wb.decompile_shown().expect("the wrapper's C");
    let call = p
        .lines
        .iter()
        .position(|l| {
            l.calls
                .iter()
                .any(|c| matches!(c.jump, Some(atlas_decomp::listing::Jump::Function { .. })))
        })
        .expect("a call of an unexported function");
    let at = wb.label_target_c(call).expect("labelable");
    let label = Target::Label { address: at };
    let (then, offered) = wb
        .commit(label, "errno_callee")
        .expect("named")
        .then
        .expect("a source");
    wb.commit(then, &offered).expect("sourced");
    wb.decompile_shown().expect("the wrapper's C again");
    let text = c(&wb);
    assert!(
        text.contains("errno_callee●") || text.contains("errno_callee○"),
        "{text}"
    );
    assert!(
        text.contains(&format!("errno_callee{}", "○✎")) || text.contains("errno_callee●✎"),
        "{text}"
    );
    assert!(!text.contains(&format!("fn_{at:x}")), "{text}");

    // Saved to annotations/ only, and accepted by the check against its image.
    let saved = wb.save(&[]);
    let file = dir.join("annotations/ps4/1.00/libSceTiny.yaml");
    assert_eq!(
        vec![file.clone()],
        saved
            .results
            .iter()
            .map(|(p, _)| p.clone())
            .collect::<Vec<_>>(),
        "{}",
        saved.message
    );
    let written =
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}: {}", saved.message));
    let doc = atlas_choices::annotations::read(&written).expect("reads");
    let report = atlas_choices::annotations::check(&doc, Some(&measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert_eq!(
        written,
        atlas_choices::annotations::write(&doc, &atlas_choices::annotations::preamble(&written))
    );

    // A fresh workbench reads the file and applies it.
    let mut again = workbench(&dir, &measured);
    select(&mut again, &export);
    again.decompile_shown().expect("the C");
    assert!(c(&again).contains("the_value✎"), "{}", c(&again));

    // The control: the same file with a planted wrong sha256 is refused, nothing of it applies,
    // and the view says so.
    let sha = measured["image"]["sha256"].as_str().expect("a sha256");
    std::fs::write(&file, written.replace(sha, &"f".repeat(64))).expect("planted");
    let mut planted = workbench(&dir, &measured);
    select(&mut planted, &export);
    planted.decompile_shown().expect("the C");
    let text = c(&planted);
    assert!(!text.contains("the_value"), "{text}");
    assert!(
        text.contains("refused") && text.contains("is not this image's"),
        "{text}"
    );
    select(&mut planted, &nid("sceTinyErrnoWrapper"));
    planted.decompile_shown().expect("the C");
    assert!(!c(&planted).contains("errno_callee"), "{}", c(&planted));
    let refused = planted.commit(name, "again").expect_err("refused file");
    assert!(refused.contains("is not this image's"), "{refused}");
}

/// The first token of the C shown that names an address of the image's data: its line, its
/// index, its text and the address.
fn a_global(wb: &Workbench) -> (usize, usize, String, u64) {
    let p = wb.decompile_shown().expect("the C");
    for (i, l) in p.lines.iter().enumerate() {
        if let Some(j) = l.tokens.iter().position(|t| t.global.is_some()) {
            let t = &l.tokens[j];
            return (i, j, t.text.clone(), t.global.unwrap_or(0));
        }
    }
    panic!("no global in {}", c(wb))
}

/// `text` typed for `target`, and the reading offered for the source it asks for next.
fn named(wb: &mut Workbench, target: Target, text: &str) {
    let (then, offered) = wb
        .commit(target, text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .then
        .expect("a source is asked for");
    wb.commit(then, &offered).expect("sourced");
}

/// ABI-153: a global decomp names by its address (tiny_state, which sceTinyStateSet writes at +0
/// and +8) selected in the C proposes the measured candidate range; the structure and its fields
/// named over it are held to the measured accesses as they are typed, laid over the data by the
/// decompiler so the C reads `TinyState.a`, marked as the person's, shown in the findings, saved
/// and accepted by the check. The control: the same file with a planted wrong sha256 lays nothing,
/// and the C names the address again.
#[test]
fn a_global_structure_is_proposed_named_laid_over_the_data_and_a_wrong_sha256_lays_nothing() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-globals-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _s = Scratch(dir.clone());
    let measured = placed(&dir);
    let mut wb = workbench(&dir, &measured);
    let set = nid("sceTinyStateSet");
    select(&mut wb, &set);

    // decomp names tiny_state by its address; selecting it proposes the candidate range ABI-152
    // measured, which both functions share, and the field the access at +0 begins.
    let (line, token, ghidras, address) = a_global(&wb);
    assert!(ghidras.contains("Ram"), "{ghidras}");
    let p = wb.global_target(line, token).expect("a proposal");
    assert_eq!(
        (address, 16, 0, 4),
        (p.start, p.size, p.offset, p.width),
        "{p:?}"
    );
    assert!(p.from.contains("candidate range"), "{}", p.from);
    // tiny has no ps4libdoc table: an export is named by its NID.
    let get = nid("sceTinyStateGet");
    assert!(
        p.accesses.iter().any(|a| a.name == get) && p.accesses.iter().any(|a| a.name == set),
        "{p:?}"
    );
    // A token that names no data address proposes nothing.
    let other = wb
        .decompile_shown()
        .expect("the C")
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.kind == TokenKind::Parameter)
                .map(|j| (i, j))
        })
        .expect("a parameter");
    assert!(wb.global_target(other.0, other.1).is_err());

    // The structure over the range, then its fields: one where no access began is refused by
    // check's code, as a layout's is (decision-21); a range no access touches is refused.
    let at = p.start;
    let far = Target::Global {
        at: at + 0x1000,
        size: 8,
    };
    let refused = wb.commit(far, "Nowhere").expect_err("no access there");
    assert!(refused.contains("no-access-in-range"), "{refused}");
    named(&mut wb, Target::Global { at, size: p.size }, "TinyState");
    let field = |offset, size| Target::GlobalField {
        at,
        offset,
        size,
        part: Part::Name,
    };
    let refused = wb.commit(field(2, 2), "half").expect_err("no access at +2");
    assert!(
        refused.contains("field-not-at-an-access-start"),
        "{refused}"
    );
    let refused = wb
        .commit(field(0, 2), "narrow")
        .expect_err("the 4-byte write crosses it");
    assert!(refused.contains("access-across-fields"), "{refused}");
    named(&mut wb, field(p.offset, p.width), "a");
    named(&mut wb, field(4, 4), "b");
    named(&mut wb, field(8, 8), "c");
    assert_eq!("TinyState", wb.current(Target::Global { at, size: 16 }));

    // Laid over the data: the C reads the structure and its fields, each the person's.
    select(&mut wb, &set);
    let p = wb.decompile_shown().expect("the C again");
    let text = c(&wb);
    assert!(text.contains("TinyState✎.a✎"), "{text}");
    assert!(text.contains("TinyState✎.c✎"), "{text}");
    assert!(!text.contains(&ghidras), "{text}");
    assert!(text.contains("1 global structure(s)"), "{text}");
    let tokens: Vec<_> = p.lines.iter().flat_map(|l| &l.tokens).collect();
    assert!(
        tokens
            .iter()
            .any(|t| t.text == "c" && t.person && t.global == Some(at + 8)),
        "{text}"
    );
    // Selected again, the person's structure is proposed, and the field under the token.
    let (line, token, shown, _) = a_global(&wb);
    assert_eq!("TinyState", shown);
    let again = wb.global_target(line, token).expect("a proposal");
    assert_eq!(Some("TinyState"), again.structure.as_deref());

    // The findings say which range the function touches, who else does, and whose name it has.
    let findings = wb.findings();
    let global = findings
        .iter()
        .find(|f| f.label == atlas_app::findings::GLOBAL)
        .expect("a line of global state");
    assert!(
        global.text.contains(&format!("[{at:#x}, {:#x})", at + 16))
            && global.text.contains(&get)
            && global.text.contains("✎ TinyState"),
        "{}",
        global.text
    );
    assert!(!global.at.is_empty(), "{global:?}");
    // The control: a function that touches no global state has no such line.
    select(&mut wb, &nid("sceTinyTakesMode"));
    assert!(
        !wb.findings()
            .iter()
            .any(|f| f.label == atlas_app::findings::GLOBAL),
        "{:?}",
        wb.findings()
    );

    // Saved, and accepted by the check against its image's measured accesses.
    let saved = wb.save(&[]);
    let file = dir.join("annotations/ps4/1.00/libSceTiny.yaml");
    let written =
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}: {}", saved.message));
    let doc = atlas_choices::annotations::read(&written).expect("reads");
    let report = atlas_choices::annotations::check(&doc, Some(&measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    assert!(report.pending.is_empty(), "{:?}", report.pending);

    // The control: a planted wrong sha256 lays nothing, and the C names the address again.
    let sha = measured["image"]["sha256"].as_str().expect("a sha256");
    std::fs::write(&file, written.replace(sha, &"f".repeat(64))).expect("planted");
    let mut planted = workbench(&dir, &measured);
    select(&mut planted, &set);
    planted.decompile_shown().expect("the C");
    let text = c(&planted);
    assert!(!text.contains("TinyState"), "{text}");
    assert!(text.contains(&ghidras), "{text}");
    assert!(text.contains("is not this image's"), "{text}");
}
