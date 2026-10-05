// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library shipped as more than one image (ps4-abi ABI-149, ABI-154), as the generator, the manual pages
//! and progress declare it. The measurements are recorded (tests/recorded/images-*.json): ps4-abi's
//! ingest (e17b6af, measuring digest 559afa7d) over atlas-testkit's tiny.c built twice
//! (`-DTINY_VERSIONS`, and with `-DTINY_VERSIONS_NEWER` one argument more in sceTinyGrows and an
//! export of its own, sceTinyAddedLater), laid out as the store lays out
//! /system/common/lib, cut to those two functions and their layouts:
//!
//! - images-variant.json: the base with the other beside it as libSceTinyForNeoMode.sprx
//!   (`--other-image`);
//! - images-system.json: the same pair, the other as libSceTiny_sys.sprx (`--system-image`);
//! - images-elsewhere.json: libSceTinySys, which the base does not export, measured from
//!   libSceTiny_sys.sprx built exporting it (`--library libSceTinySys --system-image`).
//!
//! Measuring and recording the images, and refusing a role, are the ingest's (atlas-measure,
//! ATL-5.7). Every behaviour is paired with its control.

mod support;

use std::collections::BTreeMap;
use std::path::Path;

use atlas_shared::nid;
use serde_json::{json, Value};
use support::Scratch;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const LATER: &str = "sceTinyAddedLater";
const NEO: &str = "libSceTinyForNeoMode.sprx";
const SYS: &str = "libSceTiny_sys.sprx";

fn recorded(text: &str) -> Value {
    serde_json::from_str(text).expect("recorded JSON")
}

fn variant() -> Value {
    recorded(include_str!("recorded/images-variant.json"))
}

fn system() -> Value {
    recorded(include_str!("recorded/images-system.json"))
}

fn elsewhere() -> Value {
    recorded(include_str!("recorded/images-elsewhere.json"))
}

/// The base image measured alone: atlas-choices' recorded older build (its tests/recorded/), the
/// same tiny.c with `-DTINY_VERSIONS`.
fn alone() -> Value {
    recorded(include_str!(
        "../../atlas-choices/tests/recorded/tiny-9.00.json"
    ))
}

fn names_file(dir: &Path) {
    names_file_of(dir, &[GROWS, LATER]);
}

/// A names file declaring `functions`, each returning a 32-bit integer.
fn names_file_of(dir: &Path, functions: &[&str]) {
    let returns = "  returns: \"int32_t\"\n  sources:\n  - {\"for\": [\"returns\"], \"kind\": \
                   \"measurement\", \"fact\": \"returns: a 32-bit write to eax\"}\n";
    let entries: String = functions
        .iter()
        .map(|f| format!("- function: \"{f}\"\n{returns}"))
        .collect();
    let text =
        format!("schema: \"ps4-abi-names/1\"\nlibrary: \"{LIBRARY}\"\n\nfunctions:\n{entries}");
    std::fs::create_dir_all(dir).expect("mkdir");
    std::fs::write(dir.join(format!("{LIBRARY}.yaml")), text).expect("write");
}

/// libSceTiny's header from `doc`, the names file declaring `functions`.
fn header_of(doc: &Value, functions: &[&str]) -> String {
    let dir = Scratch::new("header");
    let measured = dir.join("measured");
    std::fs::create_dir_all(&measured).expect("mkdir");
    std::fs::write(measured.join(format!("{LIBRARY}.json")), doc.to_string()).expect("write");
    names_file_of(&dir.join("names"), functions);
    atlas_generate::generate::generate_with(
        &dir.join("names"),
        &measured,
        None,
        None,
        support::pinned().headers(),
        &[LIBRARY.into()],
    )
    .expect("generates")[&format!("{LIBRARY}.h")]
        .clone()
}

/// Function `name`'s evidence (ATL-34: what its header's comment carried) over `doc`, the names
/// file declaring `functions`.
fn evidence_of(doc: &Value, functions: &[&str], name: &str) -> String {
    let dir = Scratch::new("evidence");
    names_file_of(&dir.join("names"), functions);
    let names_doc = atlas_choices::names::read(
        &std::fs::read_to_string(dir.join(&format!("names/{LIBRARY}.yaml"))).expect("names"),
    )
    .expect("names");
    let (empty, known) = (Default::default(), Default::default());
    let lib = atlas_generate::manuals::Library {
        library: LIBRARY,
        measured: doc,
        names_doc: &names_doc,
        names: &empty,
        known: &known,
        names_path: "names",
        measured_path: "measured",
        docs: None,
    };
    atlas_generate::manuals::evidence(&lib, &nid(name))
        .expect("evidence")
        .join("\n")
}

/// AC2, AC3, AC5: the header speaks for the base image and names what differs in the other one,
/// and declares the export only the other image has with a comment naming it. The control: the
/// base image alone gives no such comment.
#[test]
fn the_header_speaks_for_the_base_image_and_names_the_other() {
    let text = header_of(&variant(), &[GROWS, LATER]);
    assert!(text.contains(&format!(" {GROWS}(")), "{text}");
    assert!(text.contains(&format!(" {LATER}(")), "{text}");
    let block = |name: &str| evidence_of(&variant(), &[GROWS, LATER], name);
    let grows = block(GROWS);
    assert!(
        grows.contains(&format!("differs in {NEO}: arity floor 4 (declared: 3)")),
        "{grows}"
    );
    assert!(
        grows.contains("arity floor 3"),
        "the base image is declared: {grows}"
    );
    let later = block(LATER);
    assert!(later.contains(&format!("only in {NEO}")), "{later}");
    // Only the function that differs says so; every other declared one is the same in both.
    assert_eq!(1, grows.matches("differs in").count(), "{grows}");
    assert!(later.contains("only in") && !later.contains("differs in"));
    // The control: the base image measured alone.
    let mut single = alone();
    single["image"]["firmware"] = json!("11.00");
    assert!(single.get("other_images").is_none());
    let text = evidence_of(&single, &[GROWS], GROWS);
    assert!(
        !text.contains("differs in") && !text.contains("only in"),
        "{text}"
    );
}

/// Every header generated for `doc` with the names file declaring both functions, and with
/// `external` naming them from each image's own module table.
fn headers(dir: &Scratch, doc: &Value) -> BTreeMap<String, String> {
    let measured = dir.join("measured");
    std::fs::create_dir_all(&measured).expect("mkdir");
    std::fs::write(measured.join(format!("{LIBRARY}.json")), doc.to_string()).expect("write");
    names_file(&dir.join("names"));
    let external = dir.join("external");
    let table = |image: &str, names: &[&str]| {
        let symbols: Vec<Value> = names.iter().map(|n| json!([nid(n), "9.00", n])).collect();
        let path = external.join(format!("system/common/lib/{image}.json"));
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        let doc = json!({"libraries": [{"library": LIBRARY, "export": true, "symbols": symbols}]});
        std::fs::write(path, doc.to_string()).expect("write");
    };
    table("libSceTiny.sprx", &[GROWS]);
    for image in [SYS, NEO] {
        table(image, &[GROWS, LATER]);
    }
    atlas_generate::generate::generate_with(
        &dir.join("names"),
        &measured,
        Some(&external),
        None,
        support::pinned().headers(),
        &[LIBRARY.into()],
    )
    .expect("generates")
}

/// AC4, AC2: an export only a system image has is declared in that image's own header and names.h,
/// never in the base image's, whose first lines say whom it resolves for. The control: the same pair
/// with the other image a variant declares the export in the base header, and writes no other.
#[test]
fn an_export_only_a_system_image_has_is_declared_in_its_own_header_and_never_the_base_one() {
    let doc = system();
    assert_eq!("system", doc["other_images"][SYS]["role"]);
    assert_eq!(SYS, doc["functions"][nid(LATER)]["only_in"]);
    let dir = Scratch::new("system");
    let files = headers(&dir, &doc);
    let (own, sys) = (&files["libSceTiny.h"], &files["libSceTiny_sys.h"]);
    let declares = |text: &str, name: &str| text.contains(&format!(" {name}("));
    assert!(!declares(own, LATER), "{own}");
    assert!(declares(sys, LATER), "{sys}");
    assert!(declares(own, GROWS) && !declares(sys, GROWS));
    let first: Vec<&str> = sys.lines().take(16).collect();
    assert!(
        first.iter().any(|l| l.contains("SYSTEM PROCESSES ONLY"))
            && first.iter().any(|l| l.contains(SYS)),
        "{first:#?}"
    );
    assert!(sys.contains("#include <orbis/libSceTiny.h>"));
    assert!(
        own.contains("<orbis/libSceTiny_sys.h> declares those"),
        "{own}"
    );
    // The facts of the export are the system image's, and its header and evidence say so.
    let sha = doc["other_images"][SYS]["sha256"].as_str().expect("sha256");
    assert!(sys.replace("\n * ", " ").contains(sha), "{sys}");
    assert!(evidence_of(&doc, &[GROWS, LATER], LATER).contains(&format!(
        "image {SYS}, firmware 11.00, sha256 {}",
        &sha[..12]
    )));
    // names.h the same way.
    let (own_names, sys_names) = (
        &files["libSceTiny.names.h"],
        &files["libSceTiny_sys.names.h"],
    );
    assert!(!own_names.contains(&format!("ORBIS_NID_{LATER} ")));
    assert!(sys_names.contains(&format!("ORBIS_NID_{LATER} ")));
    assert!(own_names.contains(&format!("ORBIS_NID_{GROWS} ")));
    // AC3: the manual page includes the system header and says whom the function resolves for.
    let page = |doc: &Value, name: &str| {
        let names_doc = atlas_choices::names::read(
            &std::fs::read_to_string(dir.join(&format!("names/{LIBRARY}.yaml"))).expect("names"),
        )
        .expect("names");
        let empty = Default::default();
        let known = Default::default();
        let lib = atlas_generate::manuals::Library {
            library: LIBRARY,
            measured: doc,
            names_doc: &names_doc,
            names: &empty,
            known: &known,
            names_path: "names",
            measured_path: "measured",
            docs: None,
        };
        atlas_generate::manuals::page(&lib, &nid(name)).expect("a page")
    };
    let later = page(&doc, LATER);
    assert!(later.contains(".In orbis/libSceTiny_sys.h"), "{later}");
    assert!(later.contains("System processes only"), "{later}");
    assert!(
        later.contains(&format!(".Pa \"/system/common/lib/{SYS}\"")),
        "{later}"
    );
    let grows = page(&doc, GROWS);
    assert!(grows.contains(".In orbis/libSceTiny.h") && !grows.contains("System processes"));
    // The control: a variant's export is the base header's, and no other header is written.
    let doc = variant();
    assert_eq!("variant", doc["other_images"][NEO]["role"]);
    let dir = Scratch::new("variant");
    let files = headers(&dir, &doc);
    assert!(declares(&files["libSceTiny.h"], LATER));
    assert!(!files.keys().any(|f| f.starts_with("libSceTinyForNeoMode")));
}

/// AC3: progress keeps an export only a system image has out of the naming queue. The control: the
/// variant's export is in the queue.
#[test]
fn a_system_only_export_is_out_of_the_queue() {
    use atlas_generate::progress::Group;
    for (doc, name, system) in [(system(), SYS, true), (variant(), NEO, false)] {
        let dir = Scratch::new("progress");
        let measured = dir.join("measured");
        std::fs::create_dir_all(&measured).expect("mkdir");
        std::fs::write(measured.join(format!("{LIBRARY}.json")), doc.to_string()).expect("write");
        names_file(&dir.join("names"));
        let lib = atlas_generate::progress::load(
            &measured,
            &dir.join("names"),
            &dir.join("external"),
            &[],
            support::pinned().headers(),
            LIBRARY,
        )
        .expect("loads");
        let later = lib
            .entries
            .iter()
            .find(|e| e.row.key == nid(LATER))
            .expect("a row");
        assert_eq!(system, later.group == Group::System, "{name}");
        assert_eq!(!system, lib.queue().any(|e| e.row.key == nid(LATER)));
        let grows = lib.entries.iter().find(|e| e.row.key == nid(GROWS));
        assert!(grows.is_some_and(|e| e.group.queued()));
        if system {
            let summary = atlas_generate::progress::render(&lib, true);
            assert!(summary.contains("; system processes only "), "{summary}");
        }
    }
}

/// A library the base image does not export, and a system image does (libkernel_devtoollog): its
/// section joins the system image's header another library began, which holds both, closed once.
/// The control: the other library alone begins the header with its own section only.
#[test]
fn a_library_only_a_system_image_ships_joins_the_system_images_header() {
    let doc = elsewhere();
    assert_eq!("libSceTiny.sprx", doc["image"]["name"]);
    assert_eq!("system", doc["other_images"][SYS]["role"]);
    let functions = doc["functions"].as_object().expect("functions");
    assert!(functions.contains_key(&nid(LATER)));
    assert!(functions.values().all(|r| r["only_in"] == SYS));
    let generated = |libraries: &[&str]| {
        let dir = Scratch::new("elsewhere");
        let measured = dir.join("measured");
        std::fs::create_dir_all(&measured).expect("mkdir");
        std::fs::write(measured.join("libSceTiny.json"), system().to_string()).expect("write");
        std::fs::write(measured.join("libSceTinySys.json"), doc.to_string()).expect("write");
        names_file(&dir.join("names"));
        let wanted: Vec<String> = libraries.iter().map(|l| l.to_string()).collect();
        atlas_generate::generate::generate_with(
            &dir.join("names"),
            &measured,
            None,
            None,
            support::pinned().headers(),
            &wanted,
        )
        .expect("generates")
    };
    let files = generated(&["libSceTiny", "libSceTinySys"]);
    let sys = &files["libSceTiny_sys.h"];
    assert!(sys.contains("/* === libSceTiny ---") && sys.contains("/* === libSceTinySys ---"));
    assert_eq!(1, sys.matches("#ifdef __cplusplus\n}").count(), "{sys}");
    let files = generated(&["libSceTiny"]);
    let sys = &files["libSceTiny_sys.h"];
    assert!(sys.contains("/* === libSceTiny ---") && !sys.contains("/* === libSceTinySys ---"));
}
