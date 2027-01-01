// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi's ABI-80, decision-25: what we know, as decomp's commands (ps4-abi's
//! tests/ghidra_facts.rs, ATL-5.8). Each fact is shown changing what the pinned decompiler prints,
//! beside a control without it: a prototype (and a wrong one), a structure laid out at its offsets,
//! a measured noreturn, the syscall fixup, a thin wrapper's FreeBSD prototype and its carried types,
//! libc's page, and a bound constant set. A function nothing declares gets no prototype, and the
//! output says so. ⚠ A missing decomp, FreeBSD tree or LLVM is a failure, never a skip.
//!
//! What the generator declares and what libc-report finds are atlas-generate's, which this crate
//! may not hold: the tests give them through [`Declarations`] and [`LibcPages`] written here, a
//! names entry read as the generator writes it, a page's verdict chosen by the test. The
//! measurement is written by hand in measured/'s shape (the ingest is atlas-measure's, ATL-5.7).
//! The ones that read the console's libkernel from the store are tests/store.rs (ATL-5.11); the two
//! that need the generator's declarations of the committed names/ are atlas-app's tests/store.rs.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{
    distinct_names, facts, facts_with, names_prototype, Declarations, Declared, Facts, From, Libc,
    LibcDeclaration, LibcDeclared, LibcPages, Library, NoHeaders, Prototype, Signature,
};
use atlas_decomp::listing::Naming;
use atlas_external::constants::Pinned;
use atlas_external::freebsd::Syscall;
use atlas_external::freebsd_layout::PinnedTypes;
use atlas_external::Tree;
use atlas_image::ghidra_image::binary_image;
use atlas_image::image::{self, Image};
use atlas_testkit::nid;
use serde_json::{json, Map, Value};

fn ghidra() -> Decomp {
    Decomp::at(&atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}")))
}

fn scratch(_name: &str) -> atlas_testkit::temp::TempDir {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Every FreeBSD tree pins.toml pins, in its order, where bootstrap fetched it.
fn trees() -> &'static Vec<Tree> {
    static T: OnceLock<Vec<Tree>> = OnceLock::new();
    T.get_or_init(atlas_testkit::pins::trees)
}

fn bin() -> &'static PathBuf {
    static B: OnceLock<PathBuf> = OnceLock::new();
    B.get_or_init(|| atlas_testkit::pins::llvm_bin().unwrap_or_else(|e| panic!("{e}")))
}

/// Where a constant set's FreeBSD family is read: the pinned trees.
fn families() -> Pinned {
    Pinned::new(trees().clone(), bin().clone())
}

fn pinned_types() -> PinnedTypes {
    PinnedTypes::new(trees().clone(), bin().clone())
}

type Tables = Vec<(String, BTreeMap<u64, Syscall>)>;

/// syscalls.master of every pinned FreeBSD tree, labelled as the trees are.
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        trees()
            .iter()
            .map(|t| {
                let path = t.dir.join("sys/kern/syscalls.master");
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                (t.label(), atlas_external::freebsd::parse(&text))
            })
            .collect()
    })
}

struct Tiny {
    raw: Vec<u8>,
    measured: Value,
}

/// A measurement of every export of `raw`, as the ingest keys it: by NID, with its address.
fn measured_of(raw: &[u8]) -> Value {
    let image = Image::read(raw.to_vec()).expect("an image");
    let mut functions = Map::new();
    for (at, nids) in image.exports() {
        for n in nids {
            functions.insert(n.clone(), json!({"address": format!("{at:#x}")}));
        }
    }
    json!({"library": "libSceTiny", "functions": functions})
}

fn build(name: &str, flags: &[&str], also: &[&str]) -> Vec<u8> {
    let dir = scratch(name);
    let module = atlas_testkit::sce::build_exporting(&dir.join("build"), flags, also)
        .unwrap_or_else(|e| panic!("{e}"));
    let raw = std::fs::read(module).expect("tiny.oelf");
    let _ = std::fs::remove_dir_all(dir);
    raw
}

/// tiny.c's module with its hidden functions listed, and a measurement of its exports.
fn tiny() -> &'static Tiny {
    static T: OnceLock<Tiny> = OnceLock::new();
    T.get_or_init(|| {
        let raw = build(
            "tiny",
            &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
            &[],
        );
        Tiny {
            measured: measured_of(&raw),
            raw,
        }
    })
}

fn naming_of(also: &[&str]) -> Naming<'static> {
    Naming {
        image: image::Naming {
            names: atlas_testkit::sce::EXPORTS
                .iter()
                .chain(also)
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        syscalls: tables(),
        ..Default::default()
    }
}

fn naming() -> Naming<'static> {
    naming_of(&[])
}

/// The generator's declaration of a names/ entry, as far as these tests write them: the entry's
/// return and parameters, and nothing for a function names/ does not declare. atlas-generate's
/// declarations (ps4-abi decision-14's from the measurement alone included) are held to theirs there.
struct NamesEntries;

impl Declarations for NamesEntries {
    fn declaration(
        &self,
        library: &Library,
        nid_: &str,
        known: Option<&str>,
    ) -> Result<(Declared, bool), String> {
        let entry = library
            .names
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|e| e["function"].as_str().is_some_and(|n| nid(n) == nid_));
        let Some(e) = entry else {
            return Err(format!(
                "{} has no names entry, and the test declares nothing from the measurement \
                 alone (decision-14, decision-17)",
                known.unwrap_or(nid_)
            ));
        };
        let name = e["function"].as_str().unwrap_or("");
        let returns = e["returns"].as_str().unwrap_or("int").to_string();
        let params: Vec<(String, Option<String>)> = e["params"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| {
                (
                    p["type"].as_str().unwrap_or("").to_string(),
                    p["name"].as_str().map(str::to_string),
                )
            })
            .collect();
        let list: Vec<String> = params
            .iter()
            .map(|(t, n)| format!("{t} {}", n.as_deref().unwrap_or("")))
            .collect();
        Ok((
            Declared {
                text: format!("{returns} {name}({});", list.join(", ")),
                signature: Some(Signature {
                    returns,
                    params: Some(params),
                    variadic: false,
                }),
            },
            false,
        ))
    }
}

fn src(for_: &[&str]) -> Value {
    json!([{"for": for_, "kind": "measurement", "fact": "tiny.c, by construction"}])
}

/// A names document for tiny: fnTwoArgs over WithGap, whose second argument is `o_type`.
fn names_for_tiny(o_type: &str, more: Vec<Value>) -> Map<String, Value> {
    let mut functions = vec![json!({
        "function": "fnTwoArgs", "returns": "int32_t",
        "params": [
            {"type": "const char *", "name": "p", "sources": src(&["type", "name"])},
            {"type": o_type, "name": "o", "sources": src(&["type", "name"])},
        ],
        "sources": src(&["returns"]),
    })];
    functions.extend(more);
    let doc = json!({
        "schema": "ps4-abi-names/1",
        "library": "libSceTiny",
        "functions": functions,
        "structures": [{"id":"str_d42ee223b79b6c445fcb5ef7f7cfd6f41bcd6d75defe855a219d5d9e4acdd7bc",
            "structure": "WithGap",
            "fields": [
                {"offset": 0, "name": "a", "type": "uint64_t", "sources": src(&["name", "type"])},
                {"offset": 8, "name": "b", "type": "uint32_t", "sources": src(&["name", "type"])},
                {"offset": 16, "name": "c", "type": "uint64_t", "sources": src(&["name", "type"])},
            ],
            "sources": src(&["structure"]),
        }],
    });
    doc.as_object().expect("an object").clone()
}

/// decomp over `xml`: `commands` after the load, then each of `functions` decompiled; its output.
fn decomp(g: &Decomp, dir: &Path, xml: &str, commands: &[String], functions: &[&str]) -> String {
    let path = dir.join("image.xml");
    // ATL-90: as the driver loads it, the types the commands give in its saved state.
    std::fs::write(&path, atlas_decomp::decomp::savefile(xml, commands)).expect("the XML");
    let mut script = atlas_decomp::decomp::load_commands(&path.display().to_string()).join("\n");
    script.push_str("\noption readonly on\n");
    for c in commands {
        script.push_str(c);
        script.push('\n');
    }
    for f in functions {
        script.push_str(&format!("lo fu {f}\ndecompile\nprint C\n"));
    }
    script.push_str("quit\n");
    let mut child = Command::new(&g.binary)
        .env("SLEIGHHOME", &g.sleighhome)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("decomp runs");
    // Written from a thread: decomp answers every command, and a full pipe would stop both sides.
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = std::thread::spawn(move || stdin.write_all(script.as_bytes()));
    let out = child.wait_with_output().expect("decomp exits");
    writer.join().expect("the writer").expect("the script");
    assert!(out.status.success(), "decomp: {out:?}");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("successfully loaded"), "{text}");
    text
}

/// Each line in which the console reports a command it refused (ifacedecomp.cc's `execute`, and the
/// commands that print their own).
fn refused(text: &str) -> Vec<&str> {
    let refusals = [
        "Command parsing error",
        "Execution error",
        "ERROR:",
        "Parse ERROR",
        "Function ERROR",
        "Low-level ERROR",
        "Decoding ERROR",
        "Error in C syntax",
        "Error compiling pcode",
        "Unable to proceed",
        "Skipping ",
    ];
    text.lines()
        .filter(|l| refusals.iter().any(|r| l.starts_with(r)) || l.contains("overlaps"))
        .collect()
}

/// [`decomp`]'s output by function, every command accepted.
fn run(
    g: &Decomp,
    dir: &Path,
    xml: &str,
    commands: &[String],
    functions: &[&str],
) -> BTreeMap<String, String> {
    let text = decomp(g, dir, xml, commands, functions);
    let no = refused(&text);
    assert!(no.is_empty(), "decomp refused: {no:?}\n{text}");
    let mut c = BTreeMap::new();
    for part in text.split("[decomp]> lo fu ").skip(1) {
        // The commands' own `lo fu`, before a comment, print nothing.
        let name = part.lines().next().unwrap_or("").trim().to_string();
        let Some(printed) = part.split("[decomp]> print C").nth(1) else {
            continue;
        };
        let printed = printed.split("[decomp]>").next().unwrap_or("").trim();
        if functions.contains(&name.as_str()) {
            c.insert(name, printed.to_string());
        }
    }
    assert_eq!(functions.len(), c.len(), "{text}");
    c
}

fn tiny_facts(libraries: &[Library]) -> (String, Facts) {
    let image = Image::read(tiny().raw.clone()).expect("tiny's image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let f = facts(
        &image,
        &naming,
        libraries,
        &written,
        &NamesEntries,
        &families(),
    );
    (written.xml, f)
}

fn address_of(f: &Facts, name: &str) -> u64 {
    f.functions
        .iter()
        .find(|(_, v)| v.name == name)
        .map(|(a, _)| *a)
        .unwrap_or_else(|| panic!("{name} is no function of the XML"))
}

/// Criterion 1, the prototype and the structure: fnTwoArgs from names/ prints as tiny.c writes it,
/// its stores as fields of WithGap, the four bytes nobody named an `field_0xc` member. The controls:
/// with no names/ it prints Ghidra's guess, and a wrong prototype (the second argument a
/// `uint64_t *`) prints something else again.
#[test]
fn a_prototype_and_a_structure_from_names_change_the_output_and_a_wrong_one_changes_it_again() {
    let g = ghidra();
    let dir = scratch("prototype");
    let measured = &tiny().measured;
    let doc = names_for_tiny("struct WithGap *", vec![]);
    let lib = [Library {
        measured,
        names: &doc,
    }];
    let (xml, f) = tiny_facts(&lib);
    let line =
        "parse line struct WithGap { uint64_t a; uint32_t b; uint1 field_0xc[4]; uint64_t c; };";
    assert_eq!(Some(&Ok(line.to_string())), f.structures.get("WithGap"));
    assert!(f.commands.iter().all(|c| !c.contains("padding")));
    assert!(f.commands.contains(&line.to_string()));
    let two = &f.functions[&address_of(&f, "fnTwoArgs")];
    match &two.prototype {
        Prototype::Ours {
            from: From::Names,
            line,
            ..
        } => assert_eq!(
            "parse line extern int32_t fnTwoArgs(char *p, WithGap *o);",
            line
        ),
        other => panic!("{other:?}"),
    }
    let typed = run(&g, &dir, &xml, &f.commands, &["fnTwoArgs"]).remove("fnTwoArgs");
    let typed = typed.expect("fnTwoArgs");
    assert!(
        typed.contains("int32_t fnTwoArgs(char *p,WithGap *o)"),
        "{typed}"
    );
    assert!(typed.contains("o->b = 0x99aabbcc;"), "{typed}");
    assert!(typed.contains("prototype: ours, from names/"), "{typed}");

    // The control: nothing from names/.
    let (xml, bare) = tiny_facts(&[Library {
        measured,
        names: &Map::new(),
    }]);
    assert!(bare.functions[&address_of(&bare, "fnTwoArgs")].is_guess());
    assert!(bare.commands.iter().all(|c| !c.starts_with("parse line")
        || !c.contains("fnTwoArgs")
        || c.contains("syscall")));
    let guessed = run(&g, &dir, &xml, &bare.commands, &["fnTwoArgs"]).remove("fnTwoArgs");
    let guessed = guessed.expect("fnTwoArgs");
    assert_ne!(typed, guessed);
    assert!(
        !guessed.contains("WithGap") && !guessed.contains("->b"),
        "{guessed}"
    );
    assert!(guessed.contains("prototype: Ghidra's guess"), "{guessed}");

    // The control on the fact itself: a wrong type is shown as faithfully as a right one.
    let wrong = names_for_tiny("uint64_t *", vec![]);
    let (xml, w) = tiny_facts(&[Library {
        measured,
        names: &wrong,
    }]);
    let wrong_c = run(&g, &dir, &xml, &w.commands, &["fnTwoArgs"]).remove("fnTwoArgs");
    let wrong_c = wrong_c.expect("fnTwoArgs");
    assert!(
        wrong_c.contains("fnTwoArgs(char *p,uint64_t *o)"),
        "{wrong_c}"
    );
    assert!(!wrong_c.contains("->b"), "{wrong_c}");
    assert_ne!(wrong_c, guessed);
    let _ = std::fs::remove_dir_all(dir);
}

/// atl-107.89: a structure declared opaque is an incomplete type, `void` by its own name. The C
/// declares a pointer to it, and a pointer to that, by the name; every access through it is cast
/// as through a `void *`, so nothing reads as if a layout were known. Given fields later, the same
/// function's entry shows them. The controls: nothing declares the name, and it is given by value
/// or as an array, neither of which C has of an incomplete type.
#[test]
fn an_opaque_structure_is_an_incomplete_type_until_it_has_fields() {
    let g = ghidra();
    let dir = scratch("opaque");
    let other = json!({
        "function": "fnNoGapArg", "returns": "int32_t",
        "params": [{"type": "uint64_t *", "name": "o", "sources": src(&["type", "name"])}],
        "sources": src(&["returns"]),
    });
    let opaque = json!({"structure": "SceTinyDevice", "opaque": true});
    let of = |ty: &str, more: Option<Value>| {
        let mut doc = names_for_tiny(ty, vec![other.clone()]);
        let list = doc["structures"].as_array_mut().expect("structures");
        list.extend(more);
        let measured = &tiny().measured;
        let names = &doc;
        let (xml, f) = tiny_facts(&[Library { measured, names }]);
        let c = run(&g, &dir, &xml, &f.commands, &["fnTwoArgs", "fnNoGapArg"]);
        (f, c)
    };
    let two = "fnTwoArgs";
    let chosen = |f: &Facts| f.functions[&address_of(f, two)].clone();
    let (void, plain) = of("void *", None);
    let line = "parse line typedef void SceTinyDevice;".to_string();
    assert!(!void.commands.contains(&line));
    for ty in [
        "SceTinyDevice *",
        "struct SceTinyDevice *",
        "SceTinyDevice **",
    ] {
        let (f, c) = of(ty, Some(opaque.clone()));
        assert_eq!(1, f.commands.iter().filter(|c| **c == line).count());
        let shown = ty.strip_prefix("struct ").unwrap_or(ty).to_string();
        let types = chosen(&f).chosen.expect("chosen").types;
        assert_eq!(
            (&shown, &None),
            (&types.params[1].text, &types.params[1].unknown)
        );
        assert!(!f.unsent.contains_key(&address_of(&f, two)));
        assert!(
            c[two].contains(&format!("{two}(char *p,{shown}o)")),
            "{}",
            c[two]
        );
        assert!(!c[two].contains("->"), "{}", c[two]);
        if !ty.ends_with("**") {
            assert_eq!(plain[two], c[two].replace(&shown, "void *"));
        }
        // A function that does not name it is told and shown the same.
        assert_eq!(plain["fnNoGapArg"], c["fnNoGapArg"]);
        let rest = |f: &Facts| {
            let of_two = |c: &String| *c != line && !c.contains(two);
            f.commands
                .iter()
                .filter(|c| of_two(c))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(rest(&void), rest(&f));
    }
    // Nothing declares it: `void *`, and the facts say so.
    let (f, c) = of("SceTinyDevice *", None);
    assert!(chosen(&f).chosen.expect("chosen").types.params[1]
        .unknown
        .is_some());
    assert!(c[two].contains("(char *p,void *o)"), "{}", c[two]);
    assert!(
        c[two].contains("not applied: the type of o in the prototype"),
        "{}",
        c[two]
    );
    // By value, and an array of it.
    let (f, _) = of("SceTinyDevice", Some(opaque.clone()));
    match chosen(&f).prototype {
        Prototype::Guess { why } => assert!(why.contains("is an incomplete type"), "{why}"),
        other => panic!("{other:?}"),
    }
    let (f, _) = of("SceTinyDevice [2]", Some(opaque));
    assert!(chosen(&f).chosen.expect("chosen").types.params[1]
        .unknown
        .is_some());
    // Its fields, given later.
    let field = |offset, name: &str, ty: &str| json!({"offset": offset, "name": name, "type": ty, "sources": src(&["name", "type"])});
    let laid = json!({"structure": "SceTinyDevice", "sources": src(&["structure"]),
        "fields": [field(0, "first", "uint64_t"), field(8, "second", "uint32_t"),
            field(16, "third", "uint64_t")]});
    let (_, c) = of("SceTinyDevice *", Some(laid));
    assert!(c[two].contains("o->second = 0x99aabbcc;"), "{}", c[two]);
}

/// atl-107.89: a person's local, global and structure of annotations/ point to an opaque structure
/// by its name too. The controls: each by value is not applied, and the notes say why.
#[test]
fn annotations_point_to_an_opaque_structure_with_by_value_controls() {
    use atlas_choices::annotations::{
        Annotations, Global, GlobalField, ImageStructure, Local, Storage,
    };
    let mut doc = names_for_tiny("SceTinyDevice *", vec![]);
    let opaque = json!({"structure": "SceTinyDevice", "opaque": true});
    let list = doc["structures"].as_array_mut().expect("structures");
    list.push(opaque);
    let (_, f) = tiny_facts(&[Library {
        measured: &tiny().measured,
        names: &doc,
    }]);
    let given = |ty: &str| {
        let ty = Some(ty.to_string());
        let a = Annotations {
            locals: vec![Local {
                function: address_of(&f, "fnTwoArgs"),
                storage: Storage::Stack { offset: -0x40 },
                name: "device".into(),
                ty: ty.clone(),
                range: None,
            }],
            globals: vec![Global::scalar("g_device", 0x8000, 8, ty.clone())],
            structures: vec![ImageStructure {
                id: "written for the test".into(),
                union: false,
                name: "tiny_holder".into(),
                size: 8,
                sized: true,
                fields: vec![GlobalField {
                    offset: 0,
                    size: 8,
                    name: "held".into(),
                    ty,
                }],
            }],
            ..Annotations::default()
        };
        atlas_decomp::c::given(Some(Ok(a)), None, &f)
    };
    let pointer = given("SceTinyDevice *");
    let renames: Vec<_> = pointer.decomp.renames.values().flatten().collect();
    assert_eq!(Some("SceTinyDevice *"), renames[0].ty.as_deref());
    let laid: Vec<_> = pointer
        .decomp
        .laid
        .iter()
        .flat_map(|l| &l.commands)
        .collect();
    for typed in ["SceTinyDevice *held;", "SceTinyDevice *g_device"] {
        assert!(laid.iter().any(|c| c.contains(typed)), "{typed}: {laid:?}");
    }
    let refused = |notes: &[String]| notes.iter().filter(|n| n.contains("incomplete")).count();
    assert_eq!(0, refused(&pointer.notes), "{:?}", pointer.notes);
    let value = given("SceTinyDevice");
    let renames: Vec<_> = value.decomp.renames.values().flatten().collect();
    assert_eq!(None, renames[0].ty);
    assert_eq!(3, refused(&value.notes), "{:?}", value.notes);
}

/// Where `raw` exports `name`, in address order.
fn exported(raw: &[u8], name: &str) -> Vec<u64> {
    let image = Image::read(raw.to_vec()).expect("an image");
    let of = |(at, nids): (&u64, &Vec<String>)| nids.contains(&nid(name)).then_some(*at);
    image.exports().iter().filter_map(of).collect()
}

/// `raw`'s facts under `libraries`, as the app makes them (`distinct`) or without a name of its own
/// for each function.
fn facts_of(raw: &[u8], libraries: &[Library], distinct: bool) -> (String, Facts) {
    let image = Image::read(raw.to_vec()).expect("an image");
    let naming = naming();
    let mut written = binary_image(&image, &naming);
    if distinct {
        distinct_names(&image, &naming, libraries, &mut written);
    }
    let families = families();
    let f = facts(
        &image,
        &naming,
        libraries,
        &written,
        &NamesEntries,
        &families,
    );
    (written.xml, f)
}

/// atl-107.56: a NID exported at two addresses, as two libraries of one module export it. The
/// function names/ and measured/ describe is told its prototype under the export's name, whichever
/// address is the lower, and the other has a name of its own and says why it is told nothing. The
/// control: written with the one name twice, neither is told anything, and the facts say what
/// names/ gave and why it is not applied.
#[test]
fn an_export_at_two_addresses_is_told_its_prototype_where_it_is_measured() {
    let g = ghidra();
    let dir = scratch("twice");
    let raw = atlas_testkit::sce::export_under(&tiny().raw, "fnNoGapArg", "fnTwoArgs")
        .unwrap_or_else(|e| panic!("{e}"));
    let two = exported(&raw, "fnTwoArgs");
    assert_eq!(2, two.len(), "{two:x?}");
    assert_eq!(1, exported(&tiny().raw, "fnTwoArgs").len());
    let names = names_for_tiny("struct WithGap *", vec![]);
    for (home, other) in [(two[0], two[1]), (two[1], two[0])] {
        let mut measured = measured_of(&raw);
        measured["functions"][nid("fnTwoArgs")]["address"] = json!(format!("{home:#x}"));
        let lib = [Library {
            measured: &measured,
            names: &names,
        }];
        let (xml, f) = facts_of(&raw, &lib, true);
        assert_eq!("fnTwoArgs", f.functions[&home].name);
        let own = format!("fnTwoArgs_{other:x}");
        assert_eq!(own, f.functions[&other].name);
        assert!(matches!(
            &f.functions[&home].prototype,
            Prototype::Ours {
                from: From::Names,
                ..
            }
        ));
        match &f.functions[&other].prototype {
            Prototype::Guess { why } => assert!(
                why.contains(&format!("at {home:#x} too")) && why.contains("not this one"),
                "{why}"
            ),
            other => panic!("{other:?}"),
        }
        assert!(f.unsent.is_empty(), "{:?}", f.unsent);
        let c = run(&g, &dir, &xml, &f.commands, &["fnTwoArgs", &own]);
        let told = "int32_t fnTwoArgs(char *p,WithGap *o)";
        assert!(c["fnTwoArgs"].contains(told), "{}", c["fnTwoArgs"]);
        assert!(!c[&own].contains("WithGap"), "{}", c[&own]);

        let (_, shared) = facts_of(&raw, &lib, false);
        for at in [home, other] {
            assert_eq!("fnTwoArgs", shared.functions[&at].name);
            assert!(shared.functions[&at].is_guess());
            let [said] = &shared.unsent[&at][..] else {
                panic!("{:?}", shared.unsent);
            };
            assert!(
                said.contains("int32_t fnTwoArgs(") && said.contains("names several addresses"),
                "{said}"
            );
        }
    }
}

/// An image that exports nothing twice is written as it was, byte for byte: the control is the same
/// image with one export under another's NID.
#[test]
fn only_a_shared_name_changes_the_image_written() {
    let raw = &tiny().raw;
    let twice = atlas_testkit::sce::export_under(raw, "fnNoGapArg", "fnTwoArgs")
        .unwrap_or_else(|e| panic!("{e}"));
    let changed = |raw: &[u8]| -> Vec<(String, String)> {
        let (was, now) = (facts_of(raw, &[], false).0, facts_of(raw, &[], true).0);
        assert_eq!(was.lines().count(), now.lines().count());
        let lines = was.lines().zip(now.lines()).filter(|(a, b)| a != b);
        lines.map(|(a, b)| (a.into(), b.into())).collect()
    };
    assert!(changed(raw).is_empty());
    let [(was, now)] = &changed(&twice)[..] else {
        panic!("one symbol");
    };
    // Nothing measured: the lowest address keeps the name.
    let other = exported(&twice, "fnTwoArgs")[1];
    assert!(was.contains(&format!("offset=\"{other:#x}\" name=\"fnTwoArgs\"/>")));
    assert!(now.contains(&format!(
        "offset=\"{other:#x}\" name=\"fnTwoArgs_{other:x}\"/>"
    )));
}

/// atl-107.56: a function exported under two names is told the prototype names/ gives either. Where
/// names/ gives both one and they differ, decomp takes one and the facts say the other is not
/// applied. The control: the same prototype under both leaves nothing to say.
#[test]
fn a_prototype_under_any_name_of_a_function_is_told_and_one_that_loses_is_said() {
    let raw = &tiny().raw;
    let (kept, moved) = (
        exported(raw, "fnTwoArgs")[0],
        exported(raw, "fnNoGapArg")[0],
    );
    let raw = atlas_testkit::sce::move_symbols(raw, moved, kept).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(exported(&raw, "fnTwoArgs"), exported(&raw, "fnNoGapArg"));
    let measured = measured_of(&raw);
    let entry = |name: &str, returns: &str| {
        json!({"function": name, "returns": returns,
            "params": [{"type": "size_t", "name": "count", "sources": src(&["type", "name"])}],
            "sources": src(&["returns"])})
    };
    let told = |entries: Vec<Value>| {
        let names = json!({"functions": entries})
            .as_object()
            .expect("an object")
            .clone();
        let lib = [Library {
            measured: &measured,
            names: &names,
        }];
        let (_, f) = facts_of(&raw, &lib, true);
        let line = f.functions[&kept].prototype.line().map(str::to_string);
        (line, f.unsent.get(&kept).cloned().unwrap_or_default())
    };
    for name in ["fnTwoArgs", "fnNoGapArg"] {
        let (line, unsent) = told(vec![entry(name, "uint32_t")]);
        let line = line.unwrap_or_else(|| panic!("{name}: no prototype"));
        assert!(line.starts_with("parse line extern uint32_t "), "{line}");
        assert!(line.contains("(size_t count)"), "{line}");
        assert!(unsent.is_empty(), "{unsent:?}");
    }
    let both = |second| vec![entry("fnTwoArgs", "uint32_t"), entry("fnNoGapArg", second)];
    let (_, unsent) = told(both("int64_t"));
    let [said] = &unsent[..] else {
        panic!("{unsent:?}");
    };
    assert!(said.contains("the function has several names"), "{said}");
    let (_, unsent) = told(both("uint32_t"));
    assert!(unsent.is_empty(), "{unsent:?}");
    assert_eq!(None, told(vec![]).0, "the control: nothing in names/");
}

/// atl-107.56: a type of a person's prototype that decomp is told in another form is said, by the
/// parameter's name. The control: the type it knows is not.
#[test]
fn a_type_decomp_does_not_know_in_a_persons_prototype_is_said() {
    let at = exported(&tiny().raw, "fnTwoArgs")[0];
    let measured = &tiny().measured;
    let unsent = |o_type: &str| {
        let names = names_for_tiny(o_type, vec![]);
        let lib = [Library {
            measured,
            names: &names,
        }];
        let (_, f) = facts_of(&tiny().raw, &lib, true);
        assert!(!f.functions[&at].is_guess(), "{o_type}");
        f.unsent.get(&at).cloned().unwrap_or_default()
    };
    let said = unsent("struct tiny_missing *");
    assert_eq!(1, said.len(), "{said:?}");
    assert!(
        said[0].starts_with("the type of o in the prototype: ") && said[0].contains("→ void *"),
        "{said:?}"
    );
    assert!(unsent("struct WithGap *").is_empty());
}

/// Each POSIX spelling survives the native parser, not just command generation.
/// Removing the signature command leaves the same image and typedefs but loses the types.
#[test]
fn posix_prototypes_reach_native_c_with_signature_command_removed_controls() {
    let g = ghidra();
    let dir = scratch("posix-prototypes");
    for (name, returns, params, expected) in [
        ("fnNoArgs", "pid_t", json!([]), "pid_t fnNoArgs(void)"),
        (
            "fnFixedTwoNoVa",
            "off_t",
            json!([
                {"type":"off_t", "name":"offset"},
                {"type":"mode_t", "name":"mode"}
            ]),
            "off_t fnFixedTwoNoVa(off_t offset,mode_t mode)",
        ),
    ] {
        let doc = json!({"functions":[{"function":name,"returns":returns,"params":params}]});
        let (xml, facts) = tiny_facts(&[Library {
            measured: &tiny().measured,
            names: doc.as_object().unwrap(),
        }]);
        let c = run(&g, &dir, &xml, &facts.commands, &[name]);
        assert!(c[name].contains(expected), "{}", c[name]);
        let control: Vec<_> = facts
            .commands
            .iter()
            .filter(|command| {
                !(command.starts_with("parse line extern ")
                    && command.contains(&format!("{name}(")))
            })
            .cloned()
            .collect();
        let without = run(&g, &dir, &xml, &control, &[name]);
        assert!(!without[name].contains(expected), "{}", without[name]);
    }
}

/// A layout decomp's natural alignment would move is not sent, and one without a size or a field is
/// not either: the controls on the structure's own checks.
#[test]
fn a_structure_decomp_would_lay_out_differently_is_not_sent() {
    let measured = &tiny().measured;
    let mut doc = names_for_tiny("struct WithGap *", vec![]);
    doc["structures"][0]["fields"][1]["offset"] = json!(10);
    let (_, f) = tiny_facts(&[Library {
        measured,
        names: &doc,
    }]);
    let why = f.structures["WithGap"].clone().expect_err("not sent");
    assert!(why.contains("would move it"), "{why}");
    // The comment beside a prototype that names it says so, and tells decomp no layout.
    let mut told = f.commands.iter().filter(|c| !c.starts_with("comment "));
    assert!(told.all(|c| !c.contains("struct WithGap")));
    // Its pointer is then a pointer to something decomp is not told, and says so.
    let two = &f.functions[&address_of(&f, "fnTwoArgs")];
    match &two.prototype {
        Prototype::Ours {
            line, substituted, ..
        } => {
            assert!(line.contains("void *o"), "{line}");
            assert_eq!(vec!["struct WithGap * → void *".to_string()], *substituted);
        }
        other => panic!("{other:?}"),
    }
    let mut empty = names_for_tiny("struct WithGap *", vec![]);
    empty["structures"][0]["fields"] = json!([]);
    let (_, f) = tiny_facts(&[Library {
        measured,
        names: &empty,
    }]);
    let why = f.structures["WithGap"].clone().expect_err("not sent");
    assert!(why.contains("no field and no measured size"), "{why}");
}

/// Criterion 2: fnThreeArgs has no declaration, so no command gives it a prototype, the facts call
/// it Ghidra's guess and so does the printed C. The control: a names entry for it gives it ours,
/// and the argument decomp dropped is back.
#[test]
fn a_function_nothing_declares_gets_no_prototype_and_the_output_says_it_is_ghidras_guess() {
    let g = ghidra();
    let dir = scratch("guess");
    let measured = &tiny().measured;
    let doc = names_for_tiny("struct WithGap *", vec![]);
    let (xml, f) = tiny_facts(&[Library {
        measured,
        names: &doc,
    }]);
    let three = &f.functions[&address_of(&f, "fnThreeArgs")];
    match &three.prototype {
        Prototype::Guess { why } => assert!(why.contains("decision-17"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(f
        .commands
        .iter()
        .filter(|c| c.contains("fnThreeArgs"))
        .all(|c| c.starts_with("lo fu ") || c.starts_with("comment instruction")));
    // Every function of the XML is one or the other, and only ours are prototyped.
    let ours: BTreeSet<&str> = f
        .functions
        .values()
        .filter(|v| !v.is_guess())
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(BTreeSet::from(["fnTwoArgs"]), ours);
    assert!(f.recoverable.contains("fnThreeArgs"));
    let c = run(&g, &dir, &xml, &f.commands, &["fnThreeArgs"]);
    let guessed = &c["fnThreeArgs"];
    assert!(guessed.contains("prototype: Ghidra's guess"), "{guessed}");
    assert!(guessed.contains("sceTinyHelper()"), "{guessed}");

    let entry = json!({
        "function": "fnThreeArgs", "returns": "int32_t",
        "params": [
            {"type": "int32_t", "name": "a", "sources": src(&["type", "name"])},
            {"type": "int32_t", "name": "b", "sources": src(&["type", "name"])},
            {"type": "int32_t *", "name": "out", "sources": src(&["type", "name"])},
        ],
        "sources": src(&["returns"]),
    });
    let named = names_for_tiny("struct WithGap *", vec![entry]);
    let (xml, n) = tiny_facts(&[Library {
        measured,
        names: &named,
    }]);
    assert!(!n.functions[&address_of(&n, "fnThreeArgs")].is_guess());
    assert!(n.commands.contains(
        &"parse line extern int32_t fnThreeArgs(int32_t a, int32_t b, int32_t *out);".to_string()
    ));
    let c = run(&g, &dir, &xml, &n.commands, &["fnThreeArgs"]);
    let ours = &c["fnThreeArgs"];
    assert!(
        ours.contains("int32_t fnThreeArgs(int32_t a,int32_t b,int32_t *out)"),
        "{ours}"
    );
    assert!(ours.contains("prototype: ours, from names/"), "{ours}");
    assert_ne!(guessed, ours);
    let _ = std::fs::remove_dir_all(dir);
}

fn hex(v: &Value) -> u64 {
    v.as_str()
        .and_then(|a| a.strip_prefix("0x"))
        .and_then(|h| u64::from_str_radix(h, 16).ok())
        .expect("an address")
}

/// Criterion 1, noreturn: sceTinyErrnoWrapper's measurement with a planted forwarder record of
/// shape call-ud2, its callee tiny_errno_callee. Both are marked noreturn, and the wrapper's failure
/// path is gone. The control: the measurement with no forwarder record.
#[test]
fn a_measured_noreturn_changes_the_output() {
    let g = ghidra();
    let dir = scratch("noreturn");
    let image = Image::read(tiny().raw.clone()).expect("tiny's image");
    let wrapper = nid("sceTinyErrnoWrapper");
    let at = hex(&tiny().measured["functions"][&wrapper]["address"]);
    // The errno template's first call: the function every argument is passed on to.
    let callee = image
        .decode(at, 16)
        .expect("its instructions")
        .iter()
        .find(|i| i.is_call_near())
        .map(|i| i.near_branch_target())
        .expect("a call");
    let mut planted = tiny().measured.clone();
    planted["functions"][&wrapper]["forwarder"] = json!({
        "callee": format!("{callee:#x}"), "callee_nid": null, "shape": "call-ud2",
    });
    let empty = Map::new();
    let (xml, f) = tiny_facts(&[Library {
        measured: &planted,
        names: &empty,
    }]);
    let callee_name = format!("fn_{callee:x}");
    for name in ["sceTinyErrnoWrapper", callee_name.as_str()] {
        assert!(
            f.commands.contains(&format!("option noreturn {name}")),
            "{name}"
        );
        assert!(f.functions[&address_of(&f, name)].noreturn.is_some());
    }
    let c = run(&g, &dir, &xml, &f.commands, &["sceTinyErrnoWrapper"]);
    let cut = &c["sceTinyErrnoWrapper"];
    assert!(cut.contains("does not return"), "{cut}");
    assert!(!cut.contains("0x80020000"), "{cut}");
    assert!(cut.contains("noreturn: measured"), "{cut}");

    let (xml, plain) = tiny_facts(&[Library {
        measured: &tiny().measured,
        names: &empty,
    }]);
    assert!(plain
        .commands
        .iter()
        .all(|c| !c.starts_with("option noreturn")));
    let c = run(&g, &dir, &xml, &plain.commands, &["sceTinyErrnoWrapper"]);
    let whole = &c["sceTinyErrnoWrapper"];
    assert!(!whole.contains("does not return"), "{whole}");
    assert!(whole.contains("0x80020000"), "{whole}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Criterion 1, syscalls: sceTinySyscalls calls 73 (munmap in both pinned tables), 99 (a
/// compatibility entry: a number Sony reused) and 600 (in neither). With the fixup each is a call,
/// munmap with FreeBSD's prototype. The control: without the fixup decomp folds rax through all three
/// and returns 73 + 99 + 600 = 0x304 (ps4-abi ABI-73).
#[test]
fn the_syscall_fixup_changes_the_output_and_without_it_the_numbers_are_summed() {
    let g = ghidra();
    let dir = scratch("syscalls");
    let empty = Map::new();
    // Read from the instruction stream as the listing reads it: sceTinySyscalls's three.
    let (_, statically) = tiny_facts(&[Library {
        measured: &tiny().measured,
        names: &empty,
    }]);
    assert_eq!(
        vec![73, 99, 600],
        statically.syscalls.keys().copied().collect::<Vec<_>>()
    );
    // And every number the run recorded of an export of this image: 592 and 659, which ps4-abi's
    // ingest records of the ps4-abi ABI-85 stub callers (sceTinyStub*), and 54, of sceTinyIoctlPair's
    // ioctl stub (ps4-abi ABI-144). The control: a record of another image's function adds none.
    let mut ran = tiny().measured.clone();
    ran["functions"][nid("sceTinyStubRestores")]["syscalls"] = json!([{"nr": 592}, {"nr": 659}]);
    ran["functions"][nid("sceTinyTakesPath")]["syscalls"] = json!([{"nr": 54}]);
    ran["functions"]["elsewhere"] = json!({"address": "0x10", "syscalls": [{"nr": 7}]});
    let (xml, f) = tiny_facts(&[Library {
        measured: &ran,
        names: &empty,
    }]);
    assert_eq!(
        vec![54, 73, 99, 592, 600, 659],
        f.syscalls.keys().copied().collect::<Vec<_>>()
    );
    let munmap = &f.syscalls[&73];
    assert_eq!("sys_munmap", munmap.name);
    assert_eq!(
        Some("parse line extern int4 syscall sys_munmap(void *addr, size_t len);"),
        munmap.prototype.as_deref()
    );
    assert!(munmap.reused.is_none() && munmap.source.is_some());
    for nr in [99, 600] {
        let s = &f.syscalls[&nr];
        assert_eq!(format!("sys_{nr}"), s.name);
        assert!(s.prototype.is_none() && s.reused.is_some(), "{s:?}");
    }
    let c = run(&g, &dir, &xml, &f.commands, &["sceTinySyscalls"]);
    let calls = &c["sceTinySyscalls"];
    for call in ["sys_munmap(", "sys_99(", "sys_600("] {
        assert!(calls.contains(call), "{calls}");
    }
    assert!(!calls.contains("0x304"), "{calls}");

    let without: Vec<String> = f
        .commands
        .iter()
        .filter(|c| !c.starts_with("fixup callother"))
        .cloned()
        .collect();
    let c = run(&g, &dir, &xml, &without, &["sceTinySyscalls"]);
    let summed = &c["sceTinySyscalls"];
    assert!(summed.contains("return 0x304;"), "{summed}");

    // The control on the check every run makes: commands decomp cannot take are reported.
    let mut bad = f.commands.clone();
    bad.push("option noreturn sceTinyNotThere".into());
    bad.push("parse line extern int4 sceTinySyscalls(synthetic_missing_t x);".into());
    bad.push("fixup callother void syscall() { tgt:8 = RAX +; }".into());
    let text = decomp(&g, &dir, &xml, &bad, &["sceTinySyscalls"]);
    let no = refused(&text);
    for why in ["Bad option", "Bad C syntax", "Cannot fixup userop"] {
        assert!(no.iter().any(|l| l.contains(why)), "{why}: {no:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// The two halves meet: the facts' commands through the decompiler driver, which accepts every one
/// of them, and fnTwoArgs comes back with WithGap's fields. The control: the same image opened with
/// no commands prints Ghidra's guess.
#[test]
fn the_commands_go_through_the_decompiler_driver() {
    let measured = &tiny().measured;
    let doc = names_for_tiny("struct WithGap *", vec![]);
    let image = Image::read(tiny().raw.clone()).expect("tiny's image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let f = facts(
        &image,
        &naming,
        &[Library {
            measured,
            names: &doc,
        }],
        &written,
        &NamesEntries,
        &families(),
    );
    let at = address_of(&f, "fnTwoArgs");
    let mut d = Decompiler::new(ghidra());
    d.open("tiny-facts", written.clone(), f.commands.clone());
    let typed = d
        .decompile("tiny-facts", at)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!typed.by_address, "fnTwoArgs is loaded by its name");
    assert!(
        typed.c.contains("fnTwoArgs(char *p,WithGap *o)"),
        "{}",
        typed.c
    );
    for field in ["o->a = ", "o->b = ", "o->c = "] {
        assert!(typed.c.contains(field), "{}", typed.c);
    }
    assert!(
        typed.c.contains("prototype: ours, from names/"),
        "{}",
        typed.c
    );

    d.open("tiny-bare", written, Vec::new());
    let bare = d
        .decompile("tiny-bare", at)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        !bare.c.contains("WithGap") && !bare.c.contains("->b"),
        "{}",
        bare.c
    );
}

/// A thin-wrapper verdict, as the ingest writes it, over syscall `nr`.
fn wrapper_verdict(nr: u64) -> Value {
    json!({"value": true, "syscall": nr, "one_syscall": true, "passthrough": true,
           "floor_equals_arity": true, "failing": []})
}

/// ps4-abi ABI-131, criterion 4: tiny's fnTwoArgs with a planted thin-wrapper verdict over syscall 73
/// (munmap). A names/ entry for it still wins. The controls: with no names/ it gets munmap's
/// prototype under its own name, marked FreeBSD's with no export corroborating the number, and the
/// printed C says so; over syscall 99, which FreeBSD has only as a compatibility entry, it gets none.
#[test]
fn a_names_declaration_wins_over_a_wrapper_prototype() {
    let g = ghidra();
    let dir = scratch("wrapper-rank");
    let measured = &tiny().measured;
    let two = nid("fnTwoArgs");
    let mut planted = measured.clone();
    planted["functions"][&two]["wrapper"] = wrapper_verdict(73);
    let named = names_for_tiny("struct WithGap *", vec![]);
    let (_, f) = tiny_facts(&[Library {
        measured: &planted,
        names: &named,
    }]);
    match &f.functions[&address_of(&f, "fnTwoArgs")].prototype {
        Prototype::Ours {
            from: From::Names,
            line,
            ..
        } => assert_eq!(
            "parse line extern int32_t fnTwoArgs(char *p, WithGap *o);",
            line
        ),
        other => panic!("{other:?}"),
    }
    assert!(!f
        .commands
        .iter()
        .any(|c| c.contains("fnTwoArgs(void *addr")));

    // The control: no names/, and the verdict gives FreeBSD's prototype.
    let empty = Map::new();
    let (xml, w) = tiny_facts(&[Library {
        measured: &planted,
        names: &empty,
    }]);
    match &w.functions[&address_of(&w, "fnTwoArgs")].prototype {
        Prototype::Wrapper {
            nr: 73,
            line,
            source,
            corroborated_by: None,
        } => {
            assert_eq!(
                "parse line extern int4 fnTwoArgs(void *addr, size_t len);",
                line
            );
            assert!(source.contains("sys/kern/syscalls.master:"), "{source}");
        }
        other => panic!("{other:?}"),
    }
    let c = run(&g, &dir, &xml, &w.commands, &["fnTwoArgs"]);
    let wrapped = &c["fnTwoArgs"];
    assert!(
        wrapped.contains("fnTwoArgs(void *addr,size_t len)"),
        "{wrapped}"
    );
    assert!(
        wrapped.contains("prototype: FreeBSD's, of syscall 73"),
        "{wrapped}"
    );
    assert!(wrapped.contains("Sony may have reused it"), "{wrapped}");

    // A number FreeBSD has only as a compatibility entry: Sony's, and no prototype.
    planted["functions"][&two]["wrapper"]["syscall"] = json!(99);
    let (_, r) = tiny_facts(&[Library {
        measured: &planted,
        names: &empty,
    }]);
    match &r.functions[&address_of(&r, "fnTwoArgs")].prototype {
        Prototype::Guess { why } => assert!(why.contains("syscall 99"), "{why}"),
        other => panic!("{other:?}"),
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// ps4-abi ABI-159, on the thin-wrapper path (ps4-abi ABI-131): clock_gettime's syscalls.master row (232), planted
/// as tiny's fnTwoArgs's verdict, reaches decomp with its types carried as libc's are, one path:
/// `clockid_t` a typedef of the pinned headers' `int`, `struct timespec` laid out from them. The
/// control: with no headers given, the same row loses them (`clockid_t` read as a register,
/// `timespec` a named opaque type). ps4-abi's case was libkernel's own clock_gettime (ATL-5.11).
#[test]
fn a_thin_wrappers_prototype_carries_freebsds_types_from_the_pinned_headers() {
    let g = ghidra();
    let dir = scratch("wrapper-types");
    let mut planted = tiny().measured.clone();
    planted["functions"][nid("fnTwoArgs")]["wrapper"] = wrapper_verdict(232);
    let image = Image::read(tiny().raw.clone()).expect("tiny's image");
    let naming = naming();
    let written = binary_image(&image, &naming);
    let empty = Map::new();
    let lib = [Library {
        measured: &planted,
        names: &empty,
    }];
    let types = pinned_types();
    let fam = families();
    let f = facts_with(
        &image,
        &naming,
        &lib,
        &written,
        &NamesEntries,
        &Libc {
            pages: None,
            types: &types,
            families: &fam,
        },
    );
    let at = address_of(&f, "fnTwoArgs");
    match &f.functions[&at].prototype {
        Prototype::Wrapper { line, .. } => assert_eq!(
            "parse line extern int4 fnTwoArgs(clockid_t clock_id, timespec *tp);",
            line
        ),
        other => panic!("{other:?}"),
    }
    for c in [
        "parse line typedef int4 clockid_t;",
        "parse line struct timespec { int64_t tv_sec; int64_t tv_nsec; };",
    ] {
        assert!(f.commands.contains(&c.to_string()), "{c}");
    }
    let c = run(&g, &dir, &written.xml, &f.commands, &["fnTwoArgs"]);
    let text = &c["fnTwoArgs"];
    assert!(
        text.contains("int4 fnTwoArgs(clockid_t clock_id,timespec *tp)"),
        "{text}"
    );

    // The control: the same row with no headers to carry its types from.
    let bare = facts_with(
        &image,
        &naming,
        &lib,
        &written,
        &NamesEntries,
        &Libc {
            pages: None,
            types: &NoHeaders,
            families: &fam,
        },
    );
    match &bare.functions[&at].prototype {
        Prototype::Wrapper { line, .. } => assert_eq!(
            "parse line extern int4 fnTwoArgs(xunknown8 clock_id, timespec *tp);",
            line
        ),
        other => panic!("{other:?}"),
    }
    assert!(bare
        .commands
        .contains(&"parse line typedef xunknown1 timespec;".to_string()));
    assert!(!bare
        .commands
        .iter()
        .any(|c| c.contains("struct timespec {")));
    let _ = std::fs::remove_dir_all(dir);
}

/// What tiny.c exports under -DTINY_LIBC beside [`atlas_testkit::sce::EXPORTS`].
const LIBC_EXPORTS: &[&str] = &["pthread_once", "sceTinyCallsOnce", "getpid"];

/// libc's pages as the test chooses libc-report's verdict: each page read from the first pinned
/// tree at run time (no text of FreeBSD's is carried here), agreeing unless `disagrees` names it.
struct Pages {
    tree: String,
    pages: BTreeMap<String, atlas_external::freebsd_man::Prototype>,
    disagrees: BTreeSet<String>,
}

impl Pages {
    fn read(pages: &[&str], disagrees: &[&str]) -> Pages {
        let t = &trees()[0];
        let mut out = BTreeMap::new();
        for page in pages {
            let text =
                std::fs::read_to_string(t.dir.join(page)).unwrap_or_else(|e| panic!("{page}: {e}"));
            for p in atlas_external::freebsd_man::parse_page(&text, page) {
                out.entry(p.name.clone()).or_insert(p);
            }
        }
        Pages {
            tree: t.label(),
            pages: out,
            disagrees: disagrees.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn declaration(&self, name: &str) -> Option<LibcDeclaration> {
        let p = self.pages.get(name)?;
        Some(LibcDeclaration {
            tree: self.tree.clone(),
            page: format!("{}:{}", p.page, p.line),
            returns: p.returns.clone(),
            params: p
                .params
                .iter()
                .map(|q| (q.ty.clone(), q.name.clone()))
                .collect(),
            variadic: p.variadic,
            prototype: format!("{} {name}(…)", p.returns.as_deref().unwrap_or("")),
        })
    }
}

impl LibcPages for Pages {
    fn declared(&self, export: &str, _: &Value) -> Option<LibcDeclared> {
        let d = self.declaration(export)?;
        Some(if self.disagrees.contains(export) {
            LibcDeclared::Disagrees {
                tree: d.tree,
                page: d.page,
            }
        } else {
            LibcDeclared::Agrees(d)
        })
    }

    fn unchecked(&self, _: &str, _: &str) -> Option<LibcDeclaration> {
        None
    }
}

/// ps4-abi ABI-159, criterion 3: a function linked by libc whose page libc-report finds agrees gets the
/// page's prototype, its types from the pinned headers where they can be carried (`pid_t`, an
/// `int` there) and a structure laid out from them (`pthread_once_t`), and the C says it is
/// libc's. The control: the same image under a page libc-report finds disagrees keeps Ghidra's
/// guess.
#[test]
fn a_libc_export_whose_page_agrees_gets_libcs_prototype_and_one_that_disagrees_keeps_the_guess() {
    let g = ghidra();
    let dir = scratch("libc");
    let raw = build(
        "libc-build",
        &[
            "-DTINY_LIBC",
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
        ],
        LIBC_EXPORTS,
    );
    let measured = measured_of(&raw);
    let image = Image::read(raw).expect("tiny's image");
    let naming = naming_of(LIBC_EXPORTS);
    let written = binary_image(&image, &naming);
    let empty = Map::new();
    let lib = [Library {
        measured: &measured,
        names: &empty,
    }];
    let pages = ["share/man/man3/pthread_once.3", "lib/libc/sys/getpid.2"];
    let agree = Pages::read(&pages, &[]);
    let types = pinned_types();
    let fam = families();
    let f = facts_with(
        &image,
        &naming,
        &lib,
        &written,
        &NamesEntries,
        &Libc {
            pages: Some(&agree),
            types: &types,
            families: &fam,
        },
    );
    let once = &f.functions[&address_of(&f, "pthread_once")];
    let Prototype::Libc { line, .. } = &once.prototype else {
        panic!("{:?}", once.prototype)
    };
    assert_eq!(
        "parse line extern int4 pthread_once(pthread_once_t *once_control, code *init_routine);",
        line
    );
    // struct pthread_once as FreeBSD 11's headers lay it out, under the page's typedef name.
    assert!(f.commands.contains(
        &"parse line struct pthread_once_t { int32_t state; uint1 field_0x4[4]; void *mutex; };"
            .to_string()
    ));
    let pid = &f.functions[&address_of(&f, "getpid")];
    match &pid.prototype {
        Prototype::Libc { line, .. } => assert_eq!("parse line extern pid_t getpid(void);", line),
        other => panic!("{other:?}"),
    }
    assert!(f
        .commands
        .contains(&"parse line typedef int4 pid_t;".to_string()));
    assert!(
        once.prototype.said().contains("libc's"),
        "{}",
        once.prototype.said()
    );
    assert!(!f.recoverable.contains("pthread_once"));

    let xml = written.xml.clone();
    let c = run(
        &g,
        &dir,
        &xml,
        &f.commands,
        &["pthread_once", "sceTinyCallsOnce", "getpid"],
    );
    let callee = &c["pthread_once"];
    assert!(
        callee.contains("pthread_once(pthread_once_t *once_control,code *init_routine)"),
        "{callee}"
    );
    assert!(callee.contains("prototype: libc's"), "{callee}");
    assert!(
        c["getpid"].contains("pid_t getpid(void)"),
        "{}",
        c["getpid"]
    );
    assert!(c["sceTinyCallsOnce"].contains("pthread_once("));

    // The control: a page libc-report finds disagrees declares nothing.
    let disagree = Pages::read(&pages, &["pthread_once"]);
    let f = facts_with(
        &image,
        &naming,
        &lib,
        &written,
        &NamesEntries,
        &Libc {
            pages: Some(&disagree),
            types: &types,
            families: &fam,
        },
    );
    let once = &f.functions[&address_of(&f, "pthread_once")];
    match &once.prototype {
        Prototype::Guess { why } => assert!(why.contains("disagrees"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(f.recoverable.contains("pthread_once"));
    let c = run(&g, &dir, &xml, &f.commands, &["pthread_once"]);
    let guessed = &c["pthread_once"];
    assert!(!guessed.contains("once_control"), "{guessed}");
    assert!(guessed.contains("prototype: Ghidra's guess"), "{guessed}");
    let _ = std::fs::remove_dir_all(dir);
}

const CLOCK_EXPORTS: &[&str] = &["sceTinyClockGet", "sceTinyProcessTime", "sceTinyClockAfter"];

/// sceTinyClockGet declared with a `clockid_t` first parameter, and, with `bound`, CLOCK_* of
/// FreeBSD 11's sys/sys/time.h bound to clockid_t.
fn clock_names(bound: bool) -> Map<String, Value> {
    let mut doc = json!({
        "schema": "ps4-abi-names/1",
        "library": "libSceTiny",
        "functions": [{
            "function": "sceTinyClockGet", "returns": "int32_t",
            "params": [
                {"type": "clockid_t", "name": "clock_id", "sources": src(&["type", "name"])},
                {"type": "void *", "name": "ts", "sources": src(&["type", "name"])},
            ],
            "sources": src(&["returns"]),
        }],
    });
    if bound {
        doc["constants"] = json!([{"set": "clockid", "kind": "enum",
            "from": {"tree": "11", "header": "sys/sys/time.h", "prefix": "CLOCK_"}}]);
        doc["bindings"] = json!([{"set": "clockid", "type": "clockid_t",
            "sources": [{"for": ["binding"], "kind": "freebsd",
                         "commit": "5ed7eb0d97ba4436218e810f61bd059acba984c2",
                         "at": "sys/sys/time.h:401"}]}]);
    }
    doc.as_object().expect("an object").clone()
}

/// ps4-abi ABI-161, criterion 4: a set bound to clockid_t reaches decomp as an enum on the parameter, so
/// the caller passing 15 reads CLOCK_PROCESS_CPUTIME_ID, and the comment names the set and its
/// source. The control: the same names with no binding read the number, 0xf.
#[test]
fn a_bound_set_names_the_constant_a_caller_passes_and_without_it_the_number_stays() {
    let g = ghidra();
    let dir = scratch("enums");
    let flags = [
        "-DTINY_CONSTANT_CALLER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        format!("-DTINY_CLOCK_SYM=\"{}#A#A\"", nid("sceTinyClockGet")),
    ];
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let raw = build("enums-build", &flags, CLOCK_EXPORTS);
    let measured = measured_of(&raw);
    let image = Image::read(raw).expect("tiny's image");
    let naming = naming_of(CLOCK_EXPORTS);
    let written = binary_image(&image, &naming);
    let c_of = |names: &Map<String, Value>| {
        let lib = [Library {
            measured: &measured,
            names,
        }];
        let f = facts(&image, &naming, &lib, &written, &NamesEntries, &families());
        let c = run(
            &g,
            &dir,
            &written.xml,
            &f.commands,
            &["sceTinyProcessTime", "sceTinyClockGet"],
        );
        (f, c)
    };
    let (f, c) = c_of(&clock_names(true));
    let enum_line = f
        .commands
        .iter()
        .find(|c| c.starts_with("# type <type name=\"clockid_t\""))
        .unwrap_or_else(|| panic!("{:#?}", f.commands));
    assert!(
        enum_line.contains("<val name=\"CLOCK_PROCESS_CPUTIME_ID\" value=\"15\"/>"),
        "{enum_line}"
    );
    let caller = &c["sceTinyProcessTime"];
    assert!(caller.contains("CLOCK_PROCESS_CPUTIME_ID"), "{caller}");
    assert!(!caller.contains("0xf,"), "{caller}");
    let callee = &c["sceTinyClockGet"];
    assert!(callee.contains("clockid_t clock_id"), "{callee}");
    assert!(
        callee.contains("values: clockid_t is the set clockid")
            && callee.contains("sys/sys/time.h"),
        "{callee}"
    );

    // The control: no binding, no enum, the number.
    let (f, c) = c_of(&clock_names(false));
    assert!(!f
        .commands
        .iter()
        .any(|c| c.starts_with(atlas_choices::described::TYPE_COMMAND)));
    let caller = &c["sceTinyProcessTime"];
    assert!(!caller.contains("CLOCK_"), "{caller}");
    assert!(caller.contains("0xf"), "{caller}");
    let _ = std::fs::remove_dir_all(dir);
}

/// ps4-abi ABI-166: a typedef reads by its name; the control, the mapping before, reads decomp's core type;
/// and a spelling only a header could give takes the old fallback either way, listed as
/// substituted.
#[test]
fn a_kept_typedef_reads_by_its_name_and_the_old_mapping_by_its_core_type() {
    let d = Declared {
        text: "int32_t fnTwoArgs(size_t len, SceFooParam *p);".into(),
        signature: Some(Signature {
            returns: "int32_t".into(),
            params: Some(vec![
                ("size_t".into(), Some("len".into())),
                ("SceFooParam *".into(), Some("p".into())),
            ]),
            variadic: false,
        }),
    };
    let none = BTreeSet::new();
    let (now, subs) = names_prototype(&d, "fnTwoArgs", &none, true).expect("sent");
    assert!(
        now.contains("size_t len") && now.contains("void *p"),
        "{now}"
    );
    assert!(subs.iter().any(|s| s.contains("SceFooParam *")), "{subs:?}");
    let (before, _) = names_prototype(&d, "fnTwoArgs", &none, false).expect("sent");
    assert!(
        before.contains("uint8 len") && before.contains("void *p"),
        "{before}"
    );
    // The control on reading back: a declaration that could not be read back is not sent.
    let unread = Declared {
        signature: None,
        ..d
    };
    let why = names_prototype(&unread, "fnTwoArgs", &none, true).expect_err("not sent");
    assert!(why.contains("could not be read back"), "{why}");
}

#[test]
fn chosen_header_types_reach_native_c_with_missing_catalog_controls() {
    let g = ghidra();
    let dir = scratch("chosen-header-types");
    let image = Image::read(tiny().raw.clone()).unwrap();
    let naming = naming();
    let written = binary_image(&image, &naming);
    let types = pinned_types();
    let families = families();
    for spelling in [
        "sigset_t *",
        "struct sigaction *",
        "const timespec *",
        "timeval *",
        "struct stat *",
    ] {
        let doc = json!({"functions": [{"function": "fnFixedTwoNoVa", "returns": "int64_t", "params": [
            {"type": spelling, "name": "input"}, {"type": "int64_t", "name": "count"}
        ]}]});
        let libraries = [Library {
            measured: &tiny().measured,
            names: doc.as_object().unwrap(),
        }];
        let build = |headers| {
            facts_with(
                &image,
                &naming,
                &libraries,
                &written,
                &NamesEntries,
                &Libc {
                    pages: None,
                    types: headers,
                    families: &families,
                },
            )
        };
        let facts = build(&types as &dyn atlas_choices::described::HeaderTypes);
        let c = run(&g, &dir, &written.xml, &facts.commands, &["fnFixedTwoNoVa"]);
        let base = spelling
            .trim_start_matches("const ")
            .trim_start_matches("struct ");
        assert!(
            c["fnFixedTwoNoVa"].contains(&format!("{base}input")),
            "{spelling}: {}",
            c["fnFixedTwoNoVa"]
        );
        assert!(
            facts.described.contains_key(base.trim_end_matches(" *")),
            "{facts:?}"
        );
        let control = build(&NoHeaders);
        let c = run(
            &g,
            &dir,
            &written.xml,
            &control.commands,
            &["fnFixedTwoNoVa"],
        );
        assert!(
            !c["fnFixedTwoNoVa"].contains(&format!("{base}input")),
            "without headers: {}",
            c["fnFixedTwoNoVa"]
        );
    }
}

#[test]
fn array_returns_are_not_prototypes_with_parameter_decay_control() {
    let declaration = |returns: &str| Declared {
        text: format!("{returns} synthetic_array(uint8_t bytes[4]);"),
        signature: Some(Signature {
            returns: returns.into(),
            params: Some(vec![("uint8_t [4]".into(), Some("bytes".into()))]),
            variadic: false,
        }),
    };
    let structs = BTreeSet::new();
    let why = names_prototype(
        &declaration("uint8_t [4]"),
        "synthetic_array",
        &structs,
        true,
    )
    .unwrap_err();
    assert!(
        why.contains("uint8_t [4]") && why.contains("return type"),
        "{why}"
    );
    let (line, _) =
        names_prototype(&declaration("uint8_t *"), "synthetic_array", &structs, true).unwrap();
    assert!(
        line.contains("uint8_t *synthetic_array(uint8_t *bytes)"),
        "{line}"
    );
}
