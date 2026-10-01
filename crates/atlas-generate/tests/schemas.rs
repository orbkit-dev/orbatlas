// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-11 (ATL-7.9): one list of ps4-abi's schema names and orbatlas's, atlas-format's
//! `schema::RENAMED`, is the list the parity tests rename by (atlas_testkit::rename::SCHEMAS), and
//! every schema a crate writes is a new name in it. atlas-probe's is held in atlas-measure's tests.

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
    // The schema pairs are among the phrases the parity tests rename, where a file writes them.
    for (old, new) in RENAMED.iter().filter(|(o, _)| {
        !o.contains("hw-run")
            && !o.contains("names")
            && !o.contains("annotations")
            && !o.contains("set/")
    }) {
        let pair = (format!("\"{old}\""), format!("\"{new}\""));
        assert!(
            atlas_testkit::rename::MEASURED
                .iter()
                .chain(atlas_testkit::rename::OUTPUTS)
                .any(|(o, n)| o.contains(&pair.0) && n.contains(&pair.1)),
            "{old}"
        );
    }
    // The control: a name no pair holds is not read as any of them.
    assert!(!written.iter().any(|s| accepts("ps4-abi-names/2", s)));
}
