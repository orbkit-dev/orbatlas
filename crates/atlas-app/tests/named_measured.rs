// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What decomp is told of a function a person named but did not declare: a names/ entry that
//! leaves the arguments unspecified says nothing of them, so the measurement's declaration
//! (decision-14) still gives them, as before the function was named, under names/'s name and its
//! return where it declares one. With the generator's declarations (atlas-app's [`Generated`]),
//! over tiny.c's module built and measured by the test; nothing of the store or the reference.

mod support;

use atlas_app::generator::Generated;
use atlas_decomp::ghidra_facts::{facts, Facts, From, Library, Prototype};
use atlas_shared::nid;
use serde_json::{Map, Value};

/// A tiny export ps4-abi decision-14 declares from the measurement alone, its arity bounded as
/// [`atlas_app::tiny`] bounds it.
const MEASURED: &str = atlas_app::tiny::TINY_PAGE;

/// One it declares nothing of: no ceiling bounds its arity.
const UNBOUNDED: &str = atlas_app::tiny::TINY_FUNCTION;

struct Tiny {
    raw: Vec<u8>,
    image: atlas_image::image::Image,
    measured: Value,
}

/// tiny.c's module and its measurement, built once for the binary.
fn tiny() -> &'static Tiny {
    static T: std::sync::OnceLock<Tiny> = std::sync::OnceLock::new();
    T.get_or_init(built)
}

fn built() -> Tiny {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let module = support::sce_module::build(&dir.join("build"), &[]).expect("tiny.c builds");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        firmware: Some("1.00".into()),
        source_path: Some("/system/common/lib/libSceTiny.sprx".into()),
        ..Default::default()
    };
    let mut measured = atlas_measure::ingest::ingest(&module, &options).expect("ingests");
    // No caller of tiny's bounds its arguments from above; tiny.c gives them by construction.
    let bound = |v: u64| {
        serde_json::json!({"value": v, "callers": ["tiny.c"], "source": "tiny.c, by construction",
                           "assumes": "tiny.c declares it", "method": "written by the test",
                           "task": "ABI-97"})
    };
    let r = &mut measured["functions"][nid(MEASURED)];
    r["arity"]["ceiling"] = bound(1);
    r["float_arity"] = serde_json::json!({"ceiling": bound(0)});
    r["stack_arity"] = serde_json::json!({"ceiling": bound(0)});
    let raw = std::fs::read(&module).expect("the module");
    std::fs::remove_dir_all(&dir).ok();
    Tiny {
        image: atlas_image::image::Image::read(raw.clone()).expect("tiny's image"),
        raw,
        measured,
    }
}

/// decomp's facts of tiny under `names`, a names/ document's text (`None`: no names/ file).
fn facts_under(t: &Tiny, names: Option<&str>) -> Facts {
    facts_beside(t, names, None)
}

/// [`facts_under`], with `imported`, another library's measurement and its names/ document's text,
/// after tiny's.
fn facts_beside(t: &Tiny, names: Option<&str>, imported: Option<(&Value, &str)>) -> Facts {
    let doc = names.map_or_else(Map::new, |text| {
        atlas_choices::names::read(text).expect("the names document reads")
    });
    let settings = support::settings();
    let tables: Vec<_> = settings
        .trees
        .iter()
        .map(|tree| (tree.label(), tree.syscalls().expect("the tree's table")))
        .collect();
    let naming = atlas_decomp::listing::Naming {
        image: atlas_image::image::Naming {
            names: atlas_testkit::sce::EXPORTS
                .iter()
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        syscalls: &tables,
        ..Default::default()
    };
    let written = atlas_image::ghidra_image::binary_image(&t.image, &naming);
    let pinned = settings.pinned();
    let families = pinned.families();
    let imported = imported.map(|(measured, text)| {
        let names = atlas_choices::names::read(text).expect("the names document reads");
        (measured, names)
    });
    let mut lib = vec![Library {
        measured: &t.measured,
        names: &doc,
    }];
    lib.extend(
        imported
            .iter()
            .map(|(measured, names)| Library { measured, names }),
    );
    facts(&t.image, &naming, &lib, &written, &Generated, &families)
}

fn of<'f>(f: &'f Facts, name: &str) -> &'f Prototype {
    &f.functions
        .values()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("{name} is no function of the XML"))
        .prototype
}

fn names(entry: &str) -> String {
    format!("schema: \"ps4-abi-names/1\"\nlibrary: \"libSceTiny\"\n\nfunctions:\n{entry}")
}

/// ATL fix (2026-10-16): a measured function named but not declared keeps the measurement's
/// prototype, line for line, under names/'s name, and the C says whose each part is. The
/// controls: a names/ entry that lists its parameters is decomp's prototype alone, and a function
/// the measurement declares nothing of is Ghidra's guess when named so too.
#[test]
fn a_function_named_but_not_declared_keeps_its_measured_prototype() {
    let t = tiny();
    let before = facts_under(t, None);
    let Prototype::Ours {
        from: From::Measured,
        line: measured,
        ..
    } = of(&before, MEASURED)
    else {
        panic!("{:?}", of(&before, MEASURED));
    };
    let named = facts_under(
        t,
        Some(&names(&format!(
            "- function: \"{MEASURED}\"\n- function: \"{UNBOUNDED}\"\n"
        ))),
    );
    match of(&named, MEASURED) {
        Prototype::Ours {
            from: From::NamedMeasured { returns: false },
            line,
            ..
        } => assert_eq!(measured, line),
        other => panic!("{other:?}"),
    }
    let said = of(&named, MEASURED).said();
    assert!(
        said.contains("names/ for its name, measured/ (decision-14) for the rest"),
        "{said}"
    );
    assert!(named.commands.contains(measured), "{:?}", named.commands);

    // The control: a names/ entry with its list is decomp's prototype, the measurement's no more.
    let declared = facts_under(
        t,
        Some(&names(&format!(
            "- function: \"{MEASURED}\"\n  returns: \"int32_t\"\n  params:\n  - {{\"name\": \"path\", \"type\": \"const char *\"}}\n"
        ))),
    );
    match of(&declared, MEASURED) {
        Prototype::Ours {
            from: From::Names,
            line,
            ..
        } => {
            assert_ne!(measured, line);
            assert!(line.contains("path"), "{line}");
        }
        other => panic!("{other:?}"),
    }
    // The control: what the measurement does not declare, a name alone does not either.
    assert!(
        matches!(of(&before, UNBOUNDED), Prototype::Guess { .. }),
        "{:?}",
        of(&before, UNBOUNDED)
    );
    assert!(
        matches!(of(&named, UNBOUNDED), Prototype::Guess { .. }),
        "{:?}",
        of(&named, UNBOUNDED)
    );
}

/// A names/ entry that declares a return and leaves the arguments unspecified gives decomp its
/// return, the measurement the parameters. The control: without the return, the measured one.
#[test]
fn a_names_return_over_unspecified_arguments_is_the_persons_the_parameters_measured() {
    let t = tiny();
    let Prototype::Ours { line: measured, .. } = of(&facts_under(t, None), MEASURED).clone() else {
        panic!("{MEASURED} is not declared from the measurement");
    };
    let f = facts_under(
        t,
        Some(&names(&format!(
            "- function: \"{MEASURED}\"\n  returns: \"uint32_t\"\n"
        ))),
    );
    match of(&f, MEASURED) {
        Prototype::Ours {
            from: From::NamedMeasured { returns: true },
            line,
            ..
        } => {
            let params = |l: &str| l[l.find('(').expect("a list")..].to_string();
            assert_eq!(params(&measured), params(line));
            assert!(
                line.starts_with(&format!("parse line extern uint32_t {MEASURED}(")),
                "{line}"
            );
            assert!(!measured.contains("uint32_t"), "{measured}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        of(&f, MEASURED)
            .said()
            .contains("names/ for its name and return, measured/ (decision-14) for the parameters"),
        "{}",
        of(&f, MEASURED).said()
    );
}

/// atl-107.56: the names/ entry whose arguments the measurement fills in is applied, so nothing says
/// it is not. The control: the same function exported under a second name, names/ giving that one
/// another prototype, is said once, and it is the second name's.
#[test]
fn a_names_return_over_measured_parameters_is_not_said_to_be_unapplied() {
    let t = tiny();
    let returns_only = format!("- function: \"{MEASURED}\"\n  returns: \"uint32_t\"\n");
    let f = facts_under(t, Some(&names(&returns_only)));
    assert!(
        matches!(
            of(&f, MEASURED),
            Prototype::Ours {
                from: From::NamedMeasured { returns: true },
                ..
            }
        ),
        "{:?}",
        of(&f, MEASURED)
    );
    assert!(f.unsent.is_empty(), "{:?}", f.unsent);

    const SECOND: &str = "fnNoGapArg";
    let at = |name| t.image.export_address(&nid(name)).expect("an export");
    let raw = atlas_testkit::sce::move_symbols(&t.raw, at(SECOND), at(MEASURED)).unwrap();
    let aliased = Tiny {
        image: atlas_image::image::Image::read(raw.clone()).expect("tiny's image"),
        raw,
        measured: t.measured.clone(),
    };
    let both = |returns: &str| {
        let second = format!("- function: \"{SECOND}\"\n  returns: \"{returns}\"\n");
        let f = facts_under(&aliased, Some(&names(&format!("{returns_only}{second}"))));
        let line = f.functions[&at(MEASURED)]
            .prototype
            .line()
            .expect("told")
            .to_string();
        (
            line,
            f.unsent.get(&at(MEASURED)).cloned().unwrap_or_default(),
        )
    };
    let (line, unsent) = both("int64_t");
    let [said] = &unsent[..] else {
        panic!("{unsent:?}");
    };
    assert!(said.contains("the function has several names"), "{said}");
    // Whichever NID comes first is told, and the other's is the one said.
    let (told, lost) = if line.contains("extern uint32_t ") {
        ("uint32_t", SECOND)
    } else {
        ("int64_t", MEASURED)
    };
    assert!(line.contains(told), "{line}");
    assert!(said.contains(&format!("{lost}(")), "{said}");
    let (_, unsent) = both("uint32_t");
    assert!(unsent.is_empty(), "the same under both: {unsent:?}");
}

/// atl-107.56: what another library's names/ says of a NID is of its own function: the image's own
/// export keeps the prototype its measurement gives. The control: the same entry in the image's
/// own names/ is told.
#[test]
fn another_librarys_names_do_not_beat_the_images_own_measurement() {
    let t = tiny();
    let Prototype::Ours { line: measured, .. } = of(&facts_under(t, None), MEASURED).clone() else {
        panic!("{MEASURED} is not declared from the measurement");
    };
    let entry = names(&format!(
        "- function: \"{MEASURED}\"\n  returns: \"int64_t\"\n  params:\n  - {{\"name\": \"other\", \
         \"type\": \"const char *\"}}\n"
    ));
    let f = facts_beside(t, None, Some((&t.measured, &entry)));
    match of(&f, MEASURED) {
        Prototype::Ours {
            from: From::Measured,
            line,
            ..
        } => assert_eq!(&measured, line),
        other => panic!("{other:?}"),
    }
    assert!(f.unsent.is_empty(), "{:?}", f.unsent);
    match of(&facts_under(t, Some(&entry)), MEASURED) {
        Prototype::Ours {
            from: From::Names,
            line,
            ..
        } => assert!(line.contains("int64_t") && line.contains("other"), "{line}"),
        other => panic!("{other:?}"),
    }
}
