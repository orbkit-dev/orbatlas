// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-16: the data objects an image exports or imports, named in its C by their NIDs as functions
//! are. Over tiny.c's module built exporting gTinyCounter (an `STT_OBJECT`), and tiny_caller.c's,
//! which imports gTinyExternal from libSceTiny through its GOT slot, both built with the pinned
//! LLVM, so what is named is known by construction. Each check has its control: the module built
//! without the export reads `iRam…`; no name known reads the NID; a person's name in names/ wins
//! over ps4libdoc's; a person's structure over the object keeps it from decomp. ⚠ A missing decomp
//! or toolchain is a failure, never a skip.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_app::code::{Code, Said};
use atlas_app::workbench::{Shown, Workbench};
use atlas_app::{NamesPath, Session};
use atlas_external::known::{Known, List};
use atlas_shared::nid;

struct Scratch(atlas_testkit::temp::TempDir);
impl Scratch {
    fn new(_name: &str) -> Scratch {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        std::fs::create_dir_all(dir.join("names")).expect("mkdir");
        Scratch(dir)
    }
}

const COUNTER: &str = "gTinyCounter";
const EXTERNAL: &str = "gTinyExternal";

fn reading(at: &str) -> String {
    format!(r#"{{"for": ["name"], "kind": "reading", "image": "libSceTiny.sprx", "at": "{at}"}}"#)
}

/// `module` placed in the store under `dir` as `library`, measured, and a workbench over it with
/// `names` (a names file's text) and ps4libdoc's names `known`.
fn wb(
    dir: &Path,
    module: &Path,
    library: &str,
    names: Option<&str>,
    known: &[(&str, &str)],
) -> Workbench {
    let cache = dir.join("ps4/firmware");
    let source = format!("/system/common/lib/{library}.sprx");
    let placed = cache.join(format!("1.00{source}"));
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: library.into(),
        firmware: Some("1.00".into()),
        source_path: Some(source),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let path = NamesPath::new(dir.join(format!("names/{library}.yaml"))).expect("a names path");
    let session = Session::from_parts(path, measured, names)
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_annotations(&dir.join("annotations"))
        .expect("annotations/");
    let known = known
        .iter()
        .map(|(n, name)| (n.to_string(), of(name, List::Ps4libdoc)))
        .collect();
    let code = Code::open(dir, session.measured())
        .with_known(known)
        .with_ghidra(support::settings().decomp);
    Workbench::new(session).with_code(code)
}

fn of(name: &str, list: List) -> Known {
    Known {
        name: name.into(),
        firmware: None,
        file: "known-names.json".into(),
        list,
    }
}

fn tiny(dir: &Path, exporting: bool) -> PathBuf {
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let also: &[&str] = if exporting { &[COUNTER] } else { &[] };
    support::sce_module::build_exporting(&dir.join("build"), &flags, also).expect("tiny.c builds")
}

fn names_with(library: &str, objects: &str) -> String {
    format!("schema: \"orbatlas-names/1\"\nlibrary: \"{library}\"\n\nobjects:\n{objects}")
}

/// The tokens of the C of `nid` that name a datum: their text, address, what they rest on, and
/// whether the name is a person's.
fn globals(wb: &Workbench, nid: &str) -> Vec<(String, u64, Option<Said>, bool)> {
    let c = wb
        .decompile(&Shown::Export(nid.to_string()))
        .expect("the C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .filter_map(|t| Some((t.text.clone(), t.global?, t.said.clone(), t.person)))
        .collect()
}

fn text(wb: &Workbench, nid: &str) -> String {
    let c = wb.decompile(&Shown::Export(nid.to_string())).expect("C");
    c.lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}

/// AC #1, #4: an exported object is given to decomp at its address, named by ps4libdoc's name for
/// its NID, else by its NID, and the C marks it a global of that address. The controls: built
/// without the export, the same word reads `iRam…`, which is nameable as before.
#[test]
fn an_exported_object_is_named_by_its_nid() {
    let s = Scratch::new("export");
    let counter = nid(COUNTER);
    let module = tiny(&s.0, true);
    let wb = wb(&s.0, &module, "libSceTiny", None, &[(&counter, COUNTER)]);
    let g = globals(&wb, &nid("fnBumps"));
    let (_, at, said, person) = g
        .iter()
        .find(|(t, ..)| t == COUNTER)
        .unwrap_or_else(|| panic!("{COUNTER} is not named: {}", text(&wb, &nid("fnBumps"))));
    assert_eq!(0x10018, *at);
    assert!(!person, "ps4libdoc's name is no person's");
    let said = said.as_ref().expect("said");
    assert_eq!("object", said.kind());
    assert!(said.words().contains("ps4libdoc"), "{}", said.words());
    // The rest of the image's data stays an iRam… a person names in annotations/ (decision-38).
    let state = globals(&wb, "daSK3+x2RDQ");
    assert!(
        state
            .iter()
            .any(|(t, a, _, _)| t.starts_with("iRam") && *a == 0x10030),
        "{state:?}"
    );

    // No name known: its NID, which claims nothing.
    let s2 = Scratch::new("export-nid");
    let wb = self::wb(&s2.0, &module, "libSceTiny", None, &[]);
    let g = globals(&wb, &nid("fnBumps"));
    let (_, _, said, _) = g.iter().find(|(t, ..)| *t == counter).expect("by its NID");
    assert_eq!('○', said.as_ref().expect("said").mark());

    // The control: the module built without the export reads the word by its address.
    let s3 = Scratch::new("export-none");
    let plain = tiny(&s3.0, false);
    let wb = self::wb(&s3.0, &plain, "libSceTiny", None, &[(&counter, COUNTER)]);
    let g = globals(&wb, &nid("fnBumps"));
    assert!(g.iter().all(|(t, ..)| t != COUNTER), "{g:?}");
    assert!(g
        .iter()
        .any(|(t, a, s, _)| t == "iRam0000000000010018" && *a == 0x10018 && s.is_none()));
}

/// atl-107.78: the C says which list names an exported object: ps5rs's where the name is its. The
/// control: the same name of ps4libdoc's says ps4libdoc.
#[test]
fn an_exported_objects_name_says_the_list_it_is_from() {
    let s = Scratch::new("export-list");
    let module = tiny(&s.0, true);
    let mut wb = wb(&s.0, &module, "libSceTiny", None, &[]);
    let ps5rs = List::Ps5rs {
        commit: "955".into(),
    };
    for (list, said, other) in [
        (ps5rs, "ps5rs's name", "ps4libdoc"),
        (List::Ps4libdoc, "ps4libdoc's name", "ps5rs"),
    ] {
        let code = Code::open(&s.0, wb.session.measured())
            .with_known(BTreeMap::from([(nid(COUNTER), of(COUNTER, list))]))
            .with_ghidra(support::settings().decomp);
        wb = wb.with_code(code);
        let g = globals(&wb, &nid("fnBumps"));
        let (_, _, words, _) = g.iter().find(|(t, ..)| t == COUNTER).expect("named");
        let words = words.as_ref().expect("said").words();
        assert!(words.contains(said) && !words.contains(other), "{words}");
    }
}

/// An export stays editable without global cross-references; its symbol still gives its size.
#[test]
fn an_exported_object_without_cross_references_keeps_its_proposal() {
    let s = Scratch::new("export-no-refs");
    let module = tiny(&s.0, true);
    let original = wb(&s.0, &module, "libSceTiny", None, &[]);
    let mut measured = original.session.measured().clone();
    measured["globals"]["addresses"] = serde_json::json!([]);
    let session = Session::from_parts(
        NamesPath::new(s.0.join("names/libSceTiny.yaml")).unwrap(),
        measured,
        None,
    )
    .unwrap();
    let code = Code::open(&s.0, session.measured()).with_ghidra(support::settings().decomp);
    // The control: without the object identity, no measured access can supply a proposal.
    assert!(code.global_proposal(&session, 0x10018).is_err());
    let wb = Workbench::new(session).with_code(code);
    let shown = Shown::Export(nid("fnBumps"));
    let c = wb.decompile(&shown).expect("C without cross-references");
    let (line, token) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| Some((i, l.tokens.iter().position(|t| t.global == Some(0x10018))?)))
        .expect("the exported object token");
    let p = wb
        .global_target(&shown, line, token)
        .expect("object proposal");
    let object = p.object.expect("export identity");
    assert_eq!(nid(COUNTER), object.nid);
    assert_eq!(Some(4), object.size);
    assert!(!object.imported);
    assert_eq!(4, p.width);
    assert!(p.pointer.is_empty());
    assert!(p.accesses.is_empty());
}

/// AC #5: a person's name for the object in names/, by its NID, wins over ps4libdoc's and says
/// where it came from; the dialog's proposal is the object's, its width the export's size; a name
/// typed through the workbench is written to names/ and read back in the C. The controls: a name
/// that is no identifier is refused; a person's structure of annotations/ over the object keeps it
/// from decomp, and the C says so.
#[test]
fn a_persons_name_for_an_object_wins_and_says_so() {
    let s = Scratch::new("person");
    let counter = nid(COUNTER);
    let module = tiny(&s.0, true);
    let names = names_with(
        "libSceTiny",
        &format!(
            "- {{\"nid\": \"{counter}\", \"name\": \"atlas_counter\", \"sources\": [{}]}}\n",
            reading("0x10018")
        ),
    );
    let mut wb = wb(
        &s.0,
        &module,
        "libSceTiny",
        Some(&names),
        &[(&counter, COUNTER)],
    );
    let g = globals(&wb, &nid("fnBumps"));
    let (_, at, said, person) = g
        .iter()
        .find(|(t, ..)| t == "atlas_counter")
        .unwrap_or_else(|| panic!("{}", text(&wb, &nid("fnBumps"))));
    assert!(*person);
    assert!(said
        .as_ref()
        .expect("said")
        .words()
        .contains("by a person in names/libSceTiny.yaml"));

    // The proposal a token gives is the object's.
    let shown = Shown::Export(nid("fnBumps"));
    let c = wb.decompile(&shown).expect("C");
    let (line, token) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| Some((i, l.tokens.iter().position(|t| t.global == Some(*at))?)))
        .expect("the token");
    let p = wb.global_target(&shown, line, token).expect("a proposal");
    let o = p.object.as_ref().expect("an object");
    assert_eq!(
        (counter.as_str(), Some(4), false),
        (o.nid.as_str(), o.size, o.imported)
    );
    assert_eq!(4, p.width);
    assert!(o.person);

    // Renamed and typed through the workbench, into names/.
    let mut pick = serde_json::Map::new();
    pick.insert("kind".into(), "reading".into());
    pick.insert("image".into(), "libSceTiny.sprx".into());
    let at = wb
        .code_lines(&shown)
        .unwrap()
        .iter()
        .find_map(|line| line.address)
        .unwrap();
    pick.insert("at".into(), format!("{at:#x}").into());
    let said = wb
        .name_object(
            &shown,
            (&counter, None),
            "atlas_renamed",
            Some("int32_t"),
            None,
            &pick,
        )
        .expect("named");
    assert!(said.contains("atlas_renamed"), "{said}");
    let o = atlas_choices::entries::Names::objects_of(wb.session.names());
    assert_eq!(
        ("atlas_renamed", Some("int32_t")),
        (o[0].name.as_str(), o[0].ty.as_deref())
    );
    assert!(text(&wb, &nid("fnBumps")).contains("atlas_renamed"));
    // The control: a name that is no identifier is refused, and nothing changes.
    assert!(wb
        .name_object(&shown, (&counter, None), "1bad", None, None, &pick)
        .is_err());
    assert!(text(&wb, &nid("fnBumps")).contains("atlas_renamed"));

    // The control: a person's structure over the object keeps it from decomp.
    let s2 = Scratch::new("person-laid");
    let mut wb = self::wb(&s2.0, &module, "libSceTiny", None, &[(&counter, COUNTER)]);
    wb.session
        .set_global(0x10010, 16, "TinyAround")
        .expect("laid");
    let c = text(&wb, &nid("fnBumps"));
    assert!(!c.contains(COUNTER), "{c}");
    let notes = wb
        .decompile(&Shown::Export(nid("fnBumps")))
        .expect("C")
        .annotations
        .join("\n");
    assert!(notes.contains("TinyAround"), "{notes}");
}

/// AC #2: an object imported through its GOT slot is named in the C of the importing library by
/// the name of its NID, a person's in names/ (keyed by the exporting library) first. The control:
/// with no name known it reads its NID.
#[test]
fn an_imported_object_is_named_in_the_importer() {
    let s = Scratch::new("import");
    let caller = support::sce_module::build_caller(&s.0.join("build")).expect("tiny_caller.c");
    let external = nid(EXTERNAL);
    let one = nid("sceTinyCallerOne");
    let wb = wb(
        &s.0,
        &caller,
        "libSceTinyCaller",
        None,
        &[(&external, EXTERNAL)],
    );
    let g = globals(&wb, &one);
    let (_, _, said, _) = g
        .iter()
        .find(|(t, ..)| t == EXTERNAL)
        .unwrap_or_else(|| panic!("{}", text(&wb, &one)));
    assert!(said
        .as_ref()
        .expect("said")
        .words()
        .contains("imported from libSceTiny"));

    // A person's name in the importer's names/, for libSceTiny's object.
    let s2 = Scratch::new("import-person");
    let names = names_with(
        "libSceTinyCaller",
        &format!(
            "- {{\"nid\": \"{external}\", \"library\": \"libSceTiny\", \"name\": \
             \"atlas_external\", \"sources\": [{}]}}\n",
            reading("0x0")
        ),
    );
    let wb = self::wb(
        &s2.0,
        &caller,
        "libSceTinyCaller",
        Some(&names),
        &[(&external, EXTERNAL)],
    );
    let c = text(&wb, &one);
    assert!(c.contains("atlas_external") && !c.contains(EXTERNAL), "{c}");

    // The control: no name known, its NID made an identifier.
    let s3 = Scratch::new("import-nid");
    let wb = self::wb(&s3.0, &caller, "libSceTinyCaller", None, &[]);
    let c = text(&wb, &one);
    assert!(!c.contains(EXTERNAL), "{c}");
    let id = atlas_decomp::objects::identifier(&external);
    assert!(c.contains(&id), "{id} in {c}");
}

/// ATL-59.24, decision-19: gTinyCounter, an int32_t of 4 bytes by the symbol table, typed int32_t
/// in names/, is declared `extern` by its library's header, as the generator writes it. The
/// controls: typed int64_t, whose size is not the object's, or not named at all, it stays out
/// and the reason says so.
#[test]
fn an_exported_object_typed_as_its_measured_size_is_declared_extern() {
    let s = Scratch::new("extern");
    let counter = nid(COUNTER);
    let module = tiny(&s.0, true);
    let typed = |ty: &str| {
        names_with(
            "libSceTiny",
            &format!(
                "- {{\"nid\": \"{counter}\", \"name\": \"gTinyCounter\", \"type\": \"{ty}\", \
                 \"sources\": [{}]}}\n",
                reading("0x10018").replace("[\"name\"]", "[\"name\", \"type\"]")
            ),
        )
    };
    let w = wb(&s.0, &module, "libSceTiny", Some(&typed("int32_t")), &[]);
    assert_eq!(
        Some(4),
        atlas_format::measured::object_size(w.session.measured(), &counter)
    );
    let line = w.session.object_header(&counter).expect("declared");
    assert!(line.starts_with("extern int32_t gTinyCounter;"), "{line}");
    let w = wb(&s.0, &module, "libSceTiny", Some(&typed("int64_t")), &[]);
    let why = w.session.object_header(&counter).expect_err("not its size");
    assert!(why.contains("is 4 bytes and int64_t is 8"), "{why}");
    let w = wb(&s.0, &module, "libSceTiny", None, &[]);
    assert!(w.session.object_header(&counter).is_err());
}
