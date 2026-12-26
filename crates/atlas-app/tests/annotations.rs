// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-38, ABI-153: a person's names for Sony's code, in annotations/, applied by the
//! decompiler to the one image the file is keyed to. Over tiny.c's module: a local named and typed
//! from the C, an unexported function named from a call, each marked as the person's; the file
//! saved and accepted by the check; the control, the same file with a planted wrong sha256, applied
//! nowhere and said so. ⚠ A missing decomp or tiny's toolchain is a failure, never a skip.

mod support;

use std::path::Path;

use atlas_app::code::Code;
use atlas_app::workbench::{On, Shown, Target, Workbench};
use atlas_app::{NamesPath, Part, Session};
use atlas_decomp::decomp::TokenKind;
use atlas_shared::nid;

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
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let g = support::settings().decomp;
    assert!(g.binary.is_file(), "no decomp: run `cargo xtask bootstrap`");
    let code = Code::open(dir, session.measured()).with_ghidra(g);
    Workbench::new(session).with_code(code)
}

/// The code of export `nid` of tiny, as the code views show it.
fn select(wb: &mut Workbench, nid: &str) -> Shown {
    wb.shown("libSceTiny", nid).expect("listed")
}

/// The first local of an export's C that decomp keeps where a name can be keyed by: the export, the
/// line and the token.
fn a_local(wb: &mut Workbench) -> (String, usize, usize, String) {
    let rows: Vec<String> = wb.marks().rows.iter().map(|r| r.nid.clone()).collect();
    for n in rows {
        let shown = select(wb, &n);
        let Ok(p) = wb.decompile(&shown) else {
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

fn c(wb: &Workbench, shown: &Shown) -> String {
    atlas_app::code::c_text(wb.c(shown), None).join("\n")
}

#[test]
fn a_local_and_an_unexported_function_are_named_applied_marked_and_a_wrong_sha256_applies_nothing()
{
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let measured = placed(&dir);
    let mut wb = workbench(&dir, &measured);

    // A local, from the C: its storage is what keys it; its name, then its type, then a source.
    let (export, line, token, _ghidras) = a_local(&mut wb);
    let shown = select(&mut wb, &export);
    let on = On::Code(&shown);
    let (function, storage) = wb.local_target(&shown, line, token).expect("a local");
    // A type as names/ spells it, told to decomp in its own words; and one no header gives decomp
    // a width for, which is not applied and said so. The value is the 4 bytes its callee returns.
    let (fits, decomps, other) = ("int32_t", "int32_t", "NoSuchThing");
    let name = Target::Local {
        function,
        storage,
        part: Part::Name,
    };
    assert_eq!("", wb.current(on, name));
    let refused = wb
        .commit(on, name, "two words")
        .expect_err("not an identifier");
    assert!(refused.contains("bad-name"), "{refused}");
    let committed = wb.commit(on, name, "the_value").expect("named");
    let (then, offered) = committed.then.expect("a source is asked for");
    wb.commit(on, then, &offered).expect("sourced");
    let ty = Target::Local {
        function,
        storage,
        part: Part::Type,
    };
    let (then, offered) = wb
        .commit(on, ty, other)
        .expect("typed")
        .then
        .expect("a source");
    wb.commit(on, then, &offered).expect("sourced");
    assert_eq!("the_value", wb.current(on, name));
    wb.decompile(&shown).expect("the C again");
    let text = c(&wb, &shown);
    // The name stands; a type decomp is given no width for is reported, not applied.
    assert!(text.contains("the_value✎"), "{text}");
    assert!(
        text.contains("not applied: the type of the_value"),
        "{text}"
    );
    let (then, offered) = wb
        .commit(on, ty, fits)
        .expect("typed again")
        .then
        .expect("a source");
    wb.commit(on, then, &offered).expect("sourced");

    let p = wb.decompile(&shown).expect("the C again");
    let text = c(&wb, &shown);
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
    let wrapper = select(&mut wb, &nid("sceTinyErrnoWrapper"));
    let p = wb.decompile(&wrapper).expect("the wrapper's C");
    let call = p
        .lines
        .iter()
        .position(|l| {
            l.calls
                .iter()
                .any(|c| matches!(c.jump, Some(atlas_decomp::listing::Jump::Function { .. })))
        })
        .expect("a call of an unexported function");
    let at = wb.label_target_c(&wrapper, call).expect("labelable");
    let label = Target::Label { address: at };
    let (then, offered) = wb
        .commit(On::Code(&wrapper), label, "errno_callee")
        .expect("named")
        .then
        .expect("a source");
    wb.commit(On::Code(&wrapper), then, &offered)
        .expect("sourced");
    wb.decompile(&wrapper).expect("the wrapper's C again");
    let text = c(&wb, &wrapper);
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
    let shown = select(&mut again, &export);
    again.decompile(&shown).expect("the C");
    assert!(
        c(&again, &shown).contains("the_value✎"),
        "{}",
        c(&again, &shown)
    );

    // The control: the same file with a planted wrong sha256 is refused, nothing of it applies,
    // and the view says so.
    let sha = measured["image"]["sha256"].as_str().expect("a sha256");
    std::fs::write(&file, written.replace(sha, &"f".repeat(64))).expect("planted");
    let mut planted = workbench(&dir, &measured);
    let shown = select(&mut planted, &export);
    planted.decompile(&shown).expect("the C");
    let text = c(&planted, &shown);
    assert!(!text.contains("the_value"), "{text}");
    assert!(
        text.contains("refused") && text.contains("is not this image's"),
        "{text}"
    );
    let wrapper = select(&mut planted, &nid("sceTinyErrnoWrapper"));
    planted.decompile(&wrapper).expect("the C");
    assert!(
        !c(&planted, &wrapper).contains("errno_callee"),
        "{}",
        c(&planted, &wrapper)
    );
    let refused = planted
        .commit(On::Code(&shown), name, "again")
        .expect_err("refused file");
    assert!(refused.contains("is not this image's"), "{refused}");
}

/// The first token of the C shown that names an address of the image's data: its line, its
/// index, its text and the address.
fn a_global(wb: &Workbench, shown: &Shown) -> (usize, usize, String, u64) {
    let p = wb.decompile(shown).expect("the C");
    for (i, l) in p.lines.iter().enumerate() {
        if let Some(j) = l.tokens.iter().position(|t| t.global.is_some()) {
            let t = &l.tokens[j];
            return (i, j, t.text.clone(), t.global.unwrap_or(0));
        }
    }
    panic!("no global in {}", c(wb, shown))
}

/// `text` typed for `target`, and the reading offered for the source it asks for next.
fn named(wb: &mut Workbench, shown: &Shown, target: Target, text: &str) {
    let on = On::Code(shown);
    let (then, offered) = wb
        .commit(on, target, text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .then
        .expect("a source is asked for");
    wb.commit(on, then, &offered).expect("sourced");
}

/// ps4-abi ABI-153: a global decomp names by its address (tiny_state, which sceTinyStateSet writes at +0
/// and +8) selected in the C proposes the measured candidate range; the structure and its fields
/// named over it are held to the measured accesses as they are typed, laid over the data by the
/// decompiler so the C reads `TinyState.a`, marked as the person's, shown in the findings, saved
/// and accepted by the check. The control: the same file with a planted wrong sha256 lays nothing,
/// and the C names the address again.
#[test]
fn a_global_structure_is_proposed_named_laid_over_the_data_and_a_wrong_sha256_lays_nothing() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let measured = placed(&dir);
    let mut wb = workbench(&dir, &measured);
    let set = nid("sceTinyStateSet");
    let shown = select(&mut wb, &set);
    let on = On::Code(&shown);

    // decomp names tiny_state by its address; selecting it proposes the candidate range ps4-abi ABI-152
    // measured, which both functions share, and the field the access at +0 begins.
    let (line, token, ghidras, address) = a_global(&wb, &shown);
    assert!(ghidras.contains("Ram"), "{ghidras}");
    let p = wb.global_target(&shown, line, token).expect("a proposal");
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
        .decompile(&shown)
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
    assert!(wb.global_target(&shown, other.0, other.1).is_err());

    // The structure over the range, then its fields: one where no access began is refused by
    // check's code, as a layout's is (ps4-abi decision-21); a range no access touches is refused.
    let at = p.start;
    let far = Target::Global {
        at: at + 0x1000,
        size: 8,
    };
    let refused = wb.commit(on, far, "Nowhere").expect_err("no access there");
    assert!(refused.contains("no-access-in-range"), "{refused}");
    named(
        &mut wb,
        &shown,
        Target::Global { at, size: p.size },
        "TinyState",
    );
    let field = |offset, size| Target::GlobalField {
        at,
        offset,
        size,
        part: Part::Name,
    };
    let refused = wb
        .commit(on, field(2, 2), "half")
        .expect_err("no access at +2");
    assert!(
        refused.contains("field-not-at-an-access-start"),
        "{refused}"
    );
    let refused = wb
        .commit(on, field(0, 2), "narrow")
        .expect_err("the 4-byte write crosses it");
    assert!(refused.contains("access-across-fields"), "{refused}");
    named(&mut wb, &shown, field(p.offset, p.width), "a");
    named(&mut wb, &shown, field(4, 4), "b");
    named(&mut wb, &shown, field(8, 8), "c");
    assert_eq!("TinyState", wb.current(on, Target::Global { at, size: 16 }));

    // Laid over the data: the C reads the structure and its fields, each the person's.
    let p = wb.decompile(&shown).expect("the C again");
    let text = c(&wb, &shown);
    assert!(text.contains("TinyState✎.a✎"), "{text}");
    assert!(text.contains("TinyState✎.c✎"), "{text}");
    assert!(!text.contains(&ghidras), "{text}");
    assert!(text.contains("1 structure(s) and 1 global(s)"), "{text}");
    let tokens: Vec<_> = p.lines.iter().flat_map(|l| &l.tokens).collect();
    assert!(
        tokens
            .iter()
            .any(|t| t.text == "c" && t.person && t.global == Some(at + 8)),
        "{text}"
    );
    // Selected again, the person's structure is proposed, and the field under the token.
    let (line, token, named_as, _) = a_global(&wb, &shown);
    assert_eq!("TinyState", named_as);
    let again = wb.global_target(&shown, line, token).expect("a proposal");
    assert_eq!(Some("TinyState"), again.structure.as_deref());

    // The findings say which range the function touches, who else does, and whose name it has.
    let findings = wb.findings(&set);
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
    let mode = nid("sceTinyTakesMode");
    assert!(
        !wb.findings(&mode)
            .iter()
            .any(|f| f.label == atlas_app::findings::GLOBAL),
        "{:?}",
        wb.findings(&mode)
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
    let shown = select(&mut planted, &set);
    planted.decompile(&shown).expect("the C");
    let text = c(&planted, &shown);
    assert!(!text.contains("TinyState"), "{text}");
    assert!(text.contains(&ghidras), "{text}");
    assert!(text.contains("is not this image's"), "{text}");
}

/// ATL-40: a file in today's inline form (a structure laid at its address with its own fields, its
/// name the variable's) opens as a structure and an instance of it with the same name: the C reads
/// `TinyState.a`, and the file is not touched until it is saved with an edit, which writes the new
/// form, which the check accepts. The control: opened and saved with no edit of it, the file is as
/// it was.
#[test]
fn a_file_in_todays_inline_form_reads_and_migrates_on_the_next_save() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let measured = placed(&dir);
    let mut wb = workbench(&dir, &measured);
    let set = nid("sceTinyStateSet");
    let shown = select(&mut wb, &set);
    let (_, _, ghidras, at) = a_global(&wb, &shown);
    let reading = |parts: &str| {
        format!(r#"[{{"at":"0x0","for":[{parts}],"image":"libSceTiny.sprx","kind":"reading"}}]"#)
    };
    let field = |offset: u64, size: u64, name: &str| {
        format!(
            r#"{{"name":"{name}","offset":{offset},"size":{size},"sources":{}}}"#,
            reading(r#""name""#)
        )
    };
    let inline = format!(
        "# A person's names.\nschema: \"orbatlas-annotations/1\"\nlibrary: \"libSceTiny\"\n\
         image: {{\"path\":\"/system/common/lib/libSceTiny.sprx\",\"sha256\":\"{}\"}}\n\n\
         globals:\n- {{\"at\":\"{at:#x}\",\"fields\":[{},{},{}],\"size\":16,\"sources\":{},\
         \"structure\":\"TinyState\"}}\n",
        measured["image"]["sha256"].as_str().expect("a sha256"),
        field(0, 4, "a"),
        field(4, 4, "b"),
        field(8, 8, "c"),
        reading(r#""structure""#),
    );
    let file = dir.join("annotations/ps4/1.00/libSceTiny.yaml");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
    std::fs::write(&file, &inline).expect("written");

    let mut wb = workbench(&dir, &measured);
    let shown = select(&mut wb, &set);
    wb.decompile(&shown).expect("the C");
    let text = c(&wb, &shown);
    assert!(text.contains("TinyState✎.a✎"), "{text}");
    assert!(!text.contains(&ghidras), "{text}");
    // The control: saved with no edit of it, it is as it was.
    wb.save(&[]);
    assert_eq!(inline, std::fs::read_to_string(&file).expect("read"));

    // An edit, then a save: the new form, the preamble kept, accepted by the check.
    named(
        &mut wb,
        &shown,
        Target::GlobalField {
            at,
            offset: 4,
            size: 4,
            part: Part::Name,
        },
        "bb",
    );
    let saved = wb.save(&[]);
    let written = std::fs::read_to_string(&file).expect("read");
    assert!(written.starts_with("# A person's names.\n"), "{written}");
    assert!(
        written.contains("\nstructures:\n") && !written.contains("\"structure\":"),
        "{}: {written}",
        saved.message
    );
    assert!(
        written.contains(r#""name":"TinyState","sources""#)
            && written.contains(r#""type":"TinyState""#)
            && written.contains(r#""name":"bb""#),
        "{written}"
    );
    let doc = atlas_choices::annotations::read(&written).expect("reads");
    let report = atlas_choices::annotations::check(&doc, Some(&measured));
    assert!(report.faults.is_empty(), "{:?}", report.faults);
}

/// The owner's case on tiny: an image structure whose untyped 8 bytes would have decomp round it
/// past its size (TinyOdd, 20 bytes, `c` at +8 of 8 bytes and no type) is still laid over the
/// data, at its size, and an instance of it reads `gOdd.a` and `gOdd.c` in the C, not the
/// addresses. Two controls: a scalar global over the same bytes shows by name (the path the
/// instance takes is the same), and the same structure with `c` typed `uint64_t`, whose alignment
/// is the type's, is refused and the C names the addresses again.
#[test]
fn an_instance_of_an_image_structure_of_an_odd_size_reads_by_its_fields() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let measured = placed(&dir);
    let set = nid("sceTinyStateSet");
    let mut wb = workbench(&dir, &measured);
    let shown = select(&mut wb, &set);
    let (_, _, ghidras, at) = a_global(&wb, &shown);
    let sha = measured["image"]["sha256"].as_str().expect("a sha256");
    let reading = |parts: &str| {
        format!(r#"[{{"at":"0x0","for":[{parts}],"image":"libSceTiny.sprx","kind":"reading"}}]"#)
    };
    let file = dir.join("annotations/ps4/1.00/libSceTiny.yaml");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
    let head = format!(
        "schema: \"orbatlas-annotations/1\"\nlibrary: \"libSceTiny\"\n\
         image: {{\"path\":\"/system/common/lib/libSceTiny.sprx\",\"sha256\":\"{sha}\"}}\n\n"
    );
    let c_of = |body: String| {
        std::fs::write(&file, format!("{head}{body}")).expect("written");
        let mut wb = workbench(&dir, &measured);
        let shown = select(&mut wb, &set);
        wb.decompile(&shown).expect("the C");
        c(&wb, &shown)
    };

    // The control: a scalar global of 8 bytes at +8 shows by name.
    let text = c_of(format!(
        "globals:\n- {{\"at\":\"{:#x}\",\"name\":\"gScalarC\",\"size\":8,\"sources\":{}}}\n",
        at + 8,
        reading(r#""name""#)
    ));
    assert!(text.contains("gScalarC✎"), "{text}");

    // The structure of 20 bytes, its fields untyped: laid at its size, its fields by name.
    let odd = |a: bool, c_type: &str| {
        let a = if a {
            format!(
                r#"{{"name":"a","offset":0,"size":4,"sources":{}}},"#,
                reading(r#""name""#)
            )
        } else {
            String::new()
        };
        format!(
            "globals:\n- {{\"at\":\"{at:#x}\",\"name\":\"gOdd\",\"sources\":{},\"type\":\"TinyOdd\"}}\n\n\
             structures:\n- {{\"id\":\"str_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"fields\":[{a}\
             {{\"name\":\"c\",\"offset\":8,\"size\":8,\"sources\":{}{c_type}}}],\"name\":\"TinyOdd\",\
             \"size\":20,\"sources\":{}}}\n",
            reading(r#""name","type""#),
            reading(r#""name""#),
            reading(r#""structure""#),
        )
    };
    let text = c_of(odd(true, ""));
    assert!(
        text.contains("gOdd✎.a✎") && text.contains("gOdd✎.c✎"),
        "{text}"
    );
    assert!(
        !text.contains(&ghidras) && !text.contains("not applied"),
        "{text}"
    );

    // With no field at +0, the write there is into the bytes before `c`, a piece of them as decomp
    // prints it (`gOdd.field_0x0._0_4_`): the value there, never `(char *)&gOdd + 0x0` before it.
    let text = c_of(odd(false, ""));
    assert!(text.contains("gOdd✎.c✎"), "{text}");
    assert!(text.contains("gOdd✎.field_0x0._0_4_"), "{text}");
    assert!(!text.contains("(char *)&gOdd"), "{text}");

    // The control: `c` typed uint64_t aligns the structure to 8, which 20 bytes are not.
    let text = c_of(odd(true, r#","type":"uint64_t""#));
    assert!(
        text.contains("not applied: the structure TinyOdd") && text.contains("round up"),
        "{text}"
    );
    assert!(
        !text.contains("gOdd✎.") && text.contains(&ghidras),
        "{text}"
    );
}

/// atl-107.61: Show every use counts the lines the UI marks, those with the local as atlas-api names
/// it. A field that has the name of a local is a field (ATL-23): its line is no use of the local.
/// The control: the same field under another name, the same count, and that line held to carry the
/// local's name.
#[test]
fn a_field_with_a_locals_name_is_no_use_of_the_local() {
    use atlas_api::{FunctionId, Subject};
    use atlas_app::{tiny, workbench::CodeView};
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let measured = placed(&dir);
    let export = nid(tiny::TINY_STRUCTURE_LOCAL);
    let file = dir.join("annotations/ps4/1.00/libSceTiny.yaml");
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
    let given = tiny::tiny_annotations(&measured).expect("tiny's annotations");
    // Of the local `name`: the menu's count, its form's lines, the lines atlas-api names it on, and
    // the lines its name is on.
    let uses = |field: &str, name: &str| {
        let text = given.replace("\"second\"", &format!("\"{field}\""));
        std::fs::write(&file, text).expect("written");
        let mut wb = workbench(&dir, &measured);
        let shown = select(&mut wb, &export);
        let p = wb.decompile(&shown).expect("the C");
        let id = FunctionId::base("libSceTiny", &export);
        let c = atlas_app::api::code::function_c(&id, &p).expect("atlas-api's C");
        let (line, token, of) = c
            .lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| {
                let is = |t: &atlas_api::Token| {
                    t.text == name && matches!(t.subject, Some(Subject::Local { .. }))
                };
                let j = l.tokens.iter().position(is)?;
                Some((i, j, l.tokens[j].subject.clone()))
            })
            .expect("the local");
        let lines = |of: &dyn Fn(&atlas_api::Token) -> bool| -> Vec<usize> {
            let on = |i: &usize| c.lines[*i].tokens.iter().any(of);
            (0..c.lines.len()).filter(on).collect()
        };
        let menu = wb
            .token_menu(&shown, CodeView::C, line, token)
            .expect("its menu");
        let count = menu.items.iter().find(|i| i.action == "uses");
        (
            count.expect("Show every use").count,
            menu.local.expect("its form").uses,
            lines(&|t| t.subject == of),
            lines(&|t| t.text == name),
        )
    };
    let (count, form, marked, named) = uses("bVar1", "bVar1");
    assert_eq!(Some(marked.len()), count);
    assert_eq!(marked, form);
    assert_eq!(marked.len() + 1, named.len(), "no field has its name");
    // The control.
    let (count, _, same, named) = uses("second", "bVar1");
    assert_eq!((Some(marked.len()), &marked), (count, &same));
    assert_eq!(same, named);
}
