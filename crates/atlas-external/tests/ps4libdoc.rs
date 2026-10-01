// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The transposed tables read back through their model: a row's name is taken where it hashes to
//! its NID and is text. The controls: a cell that is not text names nothing, and a file that is not
//! the model's shape is refused, not read as empty.

mod support;

use atlas_external::ps4libdoc;

fn external(name: &str, table: &str) -> support::Scratch {
    let dir = support::Scratch::new(name);
    let lib = dir.0.join("system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::create_dir_all(dir.0.join("system_ex")).expect("mkdir");
    std::fs::write(lib.join("libX.sprx.json"), table).expect("written");
    std::fs::write(dir.0.join("known-names.json"), "{\"names\": {}}").expect("written");
    dir
}

fn table(row: &str) -> String {
    format!(
        "{{\"libraries\": [{{\"module\": \"libX\", \"library\": \"libX\", \"export\": true, \
         \"symbols\": [{row}]}}]}}"
    )
}

#[test]
fn a_row_names_its_nid_and_a_cell_that_is_not_text_names_nothing() {
    let nid = atlas_shared::nid("sceX");
    let named = external(
        "model-named",
        &table(&format!("[\"{nid}\", \"1.05-9.00\", \"sceX\"]")),
    );
    let known =
        ps4libdoc::known_names("libX", "/system/common/lib/libX.sprx", &named.0).expect("reads");
    assert_eq!(known[&nid].name, "sceX");
    assert_eq!(known[&nid].firmware.as_deref(), Some("1.05-9.00"));
    let index = ps4libdoc::ExportIndex::load(&named.0).expect("loads");
    assert!(index.knows_library("libX"));
    // The control: the same row with its name a number names nothing.
    let unnamed = external(
        "model-unnamed",
        &table(&format!("[\"{nid}\", \"1.05-9.00\", 7]")),
    );
    let known =
        ps4libdoc::known_names("libX", "/system/common/lib/libX.sprx", &unnamed.0).expect("reads");
    assert!(known.is_empty());
}

/// The control: a table whose libraries are not a list is refused, naming its file.
#[test]
fn control_a_table_of_another_shape_is_refused() {
    let bad = external("model-bad", "{\"libraries\": 3}");
    let e = ps4libdoc::known_names("libX", "/system/common/lib/libX.sprx", &bad.0)
        .expect_err("refused");
    assert!(e.contains("libX.sprx.json"), "{e}");
    assert!(ps4libdoc::ExportIndex::load(&bad.0).is_err());
}
