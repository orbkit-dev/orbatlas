// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-11 (ATL-7.9): one list of ps4-abi's schema names and orbatlas's, atlas-format's
//! `schema::RENAMED`, which the readers accept and the recorded measurements are renamed by
//! (atlas_testkit::rename::SCHEMAS); every schema a crate writes is a new name in it, and the
//! reference data (orbdata at its HEAD, decision-22) names no old one. atlas-probe's is held in atlas-measure's
//! tests.

use atlas_format::schema::{accepts, RENAMED};

#[test]
fn every_schema_written_is_an_orbatlas_name_the_one_list_holds() {
    assert_eq!(RENAMED, atlas_testkit::rename::SCHEMAS);
    let written = [
        atlas_format::schema::MEASURED,
        atlas_format::schema::CALLERS,
        atlas_format::schema::HARDWARE,
        atlas_format::runs::RUN_SCHEMA,
        atlas_format::runs::RUN_DIR_SCHEMA,
        atlas_choices::names::SCHEMA,
        atlas_choices::annotations::SCHEMA,
        atlas_choices::sets::SCHEMA,
        atlas_external::ps4libdoc::SCHEMA,
        atlas_generate::availability::SCHEMA,
    ];
    for schema in written {
        assert!(
            RENAMED.iter().any(|(_, new)| *new == schema),
            "{schema} is in no pair"
        );
    }
    // The measured/ schemas are among the phrases the recorded measurements are renamed by.
    for (old, new) in RENAMED
        .iter()
        .filter(|(o, _)| ["ps4-abi/4", "ps4-abi-callers/2", "ps4-abi-hw/1"].contains(o))
    {
        let pair = (format!("\"{old}\""), format!("\"{new}\""));
        assert!(
            atlas_testkit::rename::MEASURED
                .iter()
                .any(|(o, n)| o.contains(&pair.0) && n.contains(&pair.1)),
            "{old}"
        );
    }
    // The control: a name no pair holds is not read as any of them.
    assert!(!written.iter().any(|s| accepts("ps4-abi-names/2", s)));
}

/// The old names in `text`: each of RENAMED's that it names as a schema.
fn old_schemas(text: &str) -> Vec<&'static str> {
    RENAMED
        .iter()
        .map(|(old, _)| *old)
        .filter(|old| {
            text.contains(&format!("\"{old}\""))
                || text.contains(&format!("schema {old}"))
                || text.contains(&format!("schema: {old}"))
        })
        .collect()
}

/// Every file of the reference (HEAD, decision-22) names orbatlas's schemas: none of ps4-abi's is
/// left. The control: a measured file of HEAD with its schema put back under ps4-abi's name is
/// found.
#[test]
fn the_reference_names_no_old_schema() {
    let mut paths = Vec::new();
    for dir in atlas_testkit::reference::DATA {
        paths.extend(atlas_testkit::reference::listed(dir));
    }
    assert!(paths.len() > 20, "{}", paths.len());
    let texts = atlas_testkit::reference::files(&paths);
    let mut old = Vec::new();
    for (path, bytes) in &texts {
        let found = old_schemas(&String::from_utf8_lossy(bytes));
        if !found.is_empty() {
            old.push(format!("{path}: {found:?}"));
        }
    }
    assert_eq!(old, Vec::<String>::new());
    let (_, first) = texts
        .iter()
        .find(|(p, _)| {
            p.starts_with("measured/") && !p.contains("/callers/") && p.ends_with("/core.json")
        })
        .expect("a measured file");
    let first = String::from_utf8_lossy(first).into_owned();
    let planted = first.replace(
        &format!("\"{}\"", atlas_format::schema::MEASURED_FILES),
        "\"ps4-abi/4\"",
    );
    assert_ne!(planted, first);
    assert_eq!(old_schemas(&planted), ["ps4-abi/4"]);
}
