// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One function's declaration part by part, as the TUI's bar shows it (ps4-abi doc-5 §3.2, ABI-63): the
//! same text the header carries, from the same code, with each part's status.

mod ime;
mod kernel;
mod support;

use std::collections::BTreeSet;
use std::path::PathBuf;

use atlas_choices::names;
use atlas_generate::generate::{
    function_declaration, generate_with, header_text, image_for, libraries, measured_for,
    measured_libraries, Declaration, Status,
};
use serde_json::{json, Map, Value};

fn root() -> PathBuf {
    support::root().to_path_buf()
}

fn external() -> PathBuf {
    root().join("external/ps4libdoc")
}

/// Every line of `header` that declares `name`, its trailing comment dropped.
fn declared(header: &str, name: &str) -> Vec<String> {
    let call = format!(" {name}(");
    header
        .lines()
        .filter(|l| !l.starts_with("/*") && !l.starts_with(" *") && !l.starts_with('#'))
        .filter(|l| l.contains(&call))
        .map(|l| match l.find("  /*") {
            Some(i) => l[..i].trim_end().to_string(),
            None => l.to_string(),
        })
        .collect()
}

fn names_doc(library: &str) -> Map<String, Value> {
    let text = std::fs::read_to_string(root().join(format!("names/{library}.yaml")))
        .expect("the names file");
    names::read(&text).expect("the names file reads")
}

fn statuses(d: &Declaration) -> Vec<(String, Status)> {
    d.parts
        .iter()
        .filter_map(|p| {
            p.status
                .map(|s| (p.shown.clone().unwrap_or(p.text.clone()), s))
        })
        .collect()
}

/// decision-22, a rule over orbdata's HEAD: for every library in names/ and measured/, every
/// function the header declares is declared with exactly the bar's text, and every function the bar
/// says is not declared is absent from it. The control is
/// `a_perturbed_names_entry_changes_the_bar_and_the_header_alike`.
#[test]
fn the_bar_is_the_declaration_the_header_carries_for_every_function() {
    let mut wanted = libraries(&root().join("names"));
    wanted.extend(measured_libraries(&root().join("measured")));
    wanted.sort();
    wanted.dedup();
    let files = generate_with(
        &root().join("names"),
        &root().join("measured"),
        Some(&external()),
        None,
        support::pinned().headers(),
        &wanted,
    )
    .expect("the trees generate");
    let (mut named, mut alone, mut absent) = (0, 0, 0);
    for library in &wanted {
        // A declaration without the sce prefix lives in <lib>.unprefixed.h (ps4-abi ABI-57), so the bar is
        // held to both headers of the library.
        let measured = measured_for(&root().join("measured"), library).expect("measured");
        // And a function only a system image exports lives in that image's header (ps4-abi ABI-154).
        let mut headers = vec![format!("{library}.h"), format!("{library}.unprefixed.h")];
        for image in atlas_generate::generate::system_images(&measured) {
            headers.push(format!("{}.h", atlas_generate::roots::stem(image)));
        }
        let header = headers
            .iter()
            .filter_map(|f| files.get(f).cloned())
            .collect::<Vec<_>>()
            .join("\n");
        let doc = if root().join(format!("names/{library}.yaml")).is_file() {
            names_doc(library)
        } else {
            Map::new()
        };
        let known = atlas_external::ps4libdoc::known_names_of(library, &measured, &external())
            .expect("known names");
        let mut seen = BTreeSet::new();
        for entry in doc
            .get("functions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = entry["function"].as_str().expect("a name");
            let nid = atlas_shared::nid(name);
            let d = function_declaration(&measured, &doc, &nid, None).expect("declared");
            let lines = declared(&header, name);
            assert!(
                lines.contains(&d.text()),
                "{library}: {name}: the bar says {:?}, the header {lines:?}",
                d.text()
            );
            seen.insert(nid);
            named += 1;
        }
        for (nid, _) in measured["functions"].as_object().expect("functions") {
            if seen.contains(nid) {
                continue;
            }
            let Some(k) = known.get(nid) else { continue };
            let lines = declared(&header, &k.name);
            match function_declaration(&measured, &doc, nid, Some(&k.name)) {
                Ok(d) => {
                    assert_eq!(vec![d.text()], lines, "{library}: {}", k.name);
                    alone += 1;
                }
                Err(why) => {
                    assert!(lines.is_empty(), "{library}: {} ({why}): {lines:?}", k.name);
                    absent += 1;
                }
            }
        }
    }
    // Over whatever HEAD holds: some function was held to the header, by any of the three ways.
    assert!(named + alone + absent > 0, "{named} {alone} {absent}");
}

/// The statuses: a FreeBSD-sourced prototype over a measured NID, an unnamed parameter shown as
/// `arg0` and absent from the text, and unspecified arguments. Over the synthetic libkernel
/// (tests/kernel) and libSceIme's measurement written for the tests (tests/ime).
#[test]
fn each_part_carries_its_status() {
    let kernel = kernel::measured();
    let doc = kernel::names();
    let d = function_declaration(&kernel, &doc, &atlas_shared::nid("sceKernelMunmap"), None)
        .expect("declared");
    assert_eq!("int sceKernelMunmap(void *addr, size_t len);", d.text());
    assert_eq!(d.text(), d.shown());
    let expected: Vec<(String, Status)> = [
        ("int", Status::Sourced),
        ("sceKernelMunmap", Status::Measured),
        ("void *", Status::Sourced),
        ("addr", Status::Sourced),
        ("size_t", Status::Sourced),
        ("len", Status::Sourced),
    ]
    .map(|(t, s)| (t.to_string(), s))
    .to_vec();
    assert_eq!(expected, statuses(&d));

    let ime = ime::measured();
    let reading = json!([{"for": ["type"], "kind": "reading", "image": "libSceIme.sprx",
                          "at": "0x0"}]);
    let returns = json!([{"for": ["returns"], "kind": "reading", "image": "libSceIme.sprx",
                          "at": "0x0"}]);
    let doc: Map<String, Value> = json!({
    "schema": names::SCHEMA, "library": "libSceIme",
    "functions": [
        {"function": "sceImeOpen", "returns": "int32_t", "sources": returns,
         "params": [{"type": "void *", "sources": reading}]},
        {"function": "sceImeClose", "returns": "int32_t", "sources": returns},
    ]})
    .as_object()
    .expect("an object")
    .clone();
    // Pending (ps4-abi ABI-97, option D): its floor of 1 has no ceiling, so it claims nothing yet.
    let open =
        function_declaration(&ime, &doc, &atlas_shared::nid("sceImeOpen"), None).expect("open");
    assert_eq!("int32_t sceImeOpen();", open.text());
    assert_eq!("●int32_t ◐sceImeOpen(○);", open.marked());
    // Over bounds a test plants, the same entry is its fixed list, with no edit to names/.
    let mut exact = ime.clone();
    let record = &mut exact["functions"][atlas_shared::nid("sceImeOpen")];
    let bound = |v: u64| {
        serde_json::json!({"value": v, "callers": ["test.sprx:fn_0:0x0"], "source": "a test",
                           "assumes": "a test wrote it", "method": "by hand", "task": "ABI-97"})
    };
    record["arity"]["ceiling"] = bound(1);
    record["float_arity"] = serde_json::json!({"ceiling": bound(0)});
    record["stack_arity"] = serde_json::json!({"ceiling": bound(0)});
    let open =
        function_declaration(&exact, &doc, &atlas_shared::nid("sceImeOpen"), None).expect("open");
    assert_eq!("int32_t sceImeOpen(void *);", open.text());
    assert_eq!("int32_t sceImeOpen(void *arg0);", open.shown());
    assert_eq!("●int32_t ◐sceImeOpen(●void *○arg0);", open.marked());
    let close =
        function_declaration(&ime, &doc, &atlas_shared::nid("sceImeClose"), None).expect("close");
    assert_eq!("int32_t sceImeClose();", close.text());
    assert_eq!("●int32_t ◐sceImeClose(○);", close.marked());
}

/// The control: a perturbed names entry changes the bar and the header alike, and a part left
/// without a source is `unsourced` in the bar while the header refuses it. Over the synthetic
/// libkernel (tests/kernel).
#[test]
fn a_perturbed_names_entry_changes_the_bar_and_the_header_alike() {
    let measured = kernel::measured();
    let nid = atlas_shared::nid("sceKernelMunmap");
    let header = |doc: &Map<String, Value>| {
        header_text(
            "libkernel",
            &measured,
            doc,
            "names/libkernel.yaml",
            "measured/libkernel.json",
            &Default::default(),
            support::pinned().headers(),
        )
    };
    let before_doc = kernel::names();
    let before = function_declaration(&measured, &before_doc, &nid, None).expect("declared");
    let before_header = header(&before_doc).expect("generates");

    let mut doc = before_doc.clone();
    let entry = doc["functions"]
        .as_array_mut()
        .and_then(|f| f.iter_mut().find(|e| e["function"] == "sceKernelMunmap"))
        .expect("the entry");
    entry["params"][1]["type"] = json!("uint64_t");
    entry["params"][1]["name"] = json!("length");
    let after = function_declaration(&measured, &doc, &nid, None).expect("declared");
    let after_header = header(&doc).expect("generates");
    assert_eq!(
        "int sceKernelMunmap(void *addr, uint64_t length);",
        after.text()
    );
    assert_ne!(before.text(), after.text());
    assert!(declared(&before_header, "sceKernelMunmap").contains(&before.text()));
    assert!(!declared(&after_header, "sceKernelMunmap").contains(&before.text()));
    assert!(declared(&after_header, "sceKernelMunmap").contains(&after.text()));

    let entry = doc["functions"]
        .as_array_mut()
        .and_then(|f| f.iter_mut().find(|e| e["function"] == "sceKernelMunmap"))
        .expect("the entry");
    entry.as_object_mut().expect("an object").remove("sources");
    let unsourced = function_declaration(&measured, &doc, &nid, None).expect("declared");
    assert_eq!(Some(Status::Unsourced), unsourced.parts[0].status);
    assert!(
        header(&doc).is_err(),
        "a returns no source backs is refused"
    );
}

/// Nothing written ever carries `argN`: the header text of a declaration from measurement alone has
/// unnamed parameters, and the screen shows them. Over the synthetic libkernel (tests/kernel), its
/// names file left out and each export known by its name.
#[test]
fn a_declaration_from_measurement_alone_is_measured_with_unnamed_parameters() {
    let measured = kernel::measured();
    let known = kernel::known();
    let d = measured["functions"]
        .as_object()
        .expect("functions")
        .keys()
        .filter_map(|nid| {
            let name = known.get(nid)?;
            function_declaration(&measured, &Map::new(), nid, Some(name)).ok()
        })
        .find(|d| d.parts.iter().any(|p| p.shown.is_some()))
        .expect("a declaration from measurement alone with a parameter");
    assert!(d
        .parts
        .iter()
        .filter(|p| p.shown.is_none())
        .all(|p| p.status.is_none_or(|s| s == Status::Measured)));
    assert!(d.shown().contains("arg0"), "{}", d.shown());
    assert!(!d.text().contains("arg"), "{}", d.text());
}

/// ATL-7.5: a measured record that does not read as its model generates nothing, and the refusal
/// names it; it is never read as an empty record. The control: the record well typed is read.
#[test]
fn a_measured_record_that_does_not_read_as_its_model_is_refused() {
    let dir =
        std::env::temp_dir().join(format!("atlas-generate-unreadable-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let good = json!({"library": "libX", "functions": {"AAAA": {"widths": [
        {"position": 0, "bits": 64, "method": "m"}]}}});
    std::fs::write(dir.join("libX.json"), good.to_string()).expect("write");
    assert_eq!(
        image_for(&dir, "libX").expect("a well-typed record reads"),
        good
    );
    let mut bad = good.clone();
    bad["functions"]["AAAA"]["widths"][0]["bits"] = json!("wide");
    std::fs::write(dir.join("libX.json"), bad.to_string()).expect("write");
    let refused = image_for(&dir, "libX").expect_err("an ill-typed record is refused");
    assert!(refused.0.contains("functions.AAAA"), "{}", refused.0);
    std::fs::remove_dir_all(&dir).ok();
}
