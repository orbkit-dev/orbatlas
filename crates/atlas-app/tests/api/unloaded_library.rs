// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.60: what is answered with the annotations document of the image shown is answered the
//! same whether the library it asks of is open already or is loaded by the answer itself, which
//! registers that library's documents. Over tiny_caller.c's module, which imports from
//! libSceTiny, both measured here. ⚠ A missing decomp or toolchain is a failure, never a skip.

use super::*;
use crate::settings::Settings;
use crate::tiny::{self, TINY, TINY_CALLER};
use serde_json::json;

const STRUCTURE_ID: &str = "str_a4204edf9fb4f43d8d2220bec5a50c85d2a914f0fe7e22dac7a33614c69ab0fa";

/// Both modules in a store of `root` and measured, `edit` applied to the caller's measurement;
/// the caller has an annotations file, and libSceTiny's names/ gives sceTinyTakesPath a pointer to its structure TinyObject.
fn inputs(root: &Path, edit: impl FnOnce(&mut Value)) -> Inputs {
    let modules = root.join("store/ps4/firmware/11.00/system/common/lib");
    std::fs::create_dir_all(&modules).unwrap();
    let measure = |library: &str, built: PathBuf| {
        let at = modules.join(format!("{library}.sprx"));
        std::fs::copy(built, &at).unwrap();
        let options = atlas_measure::ingest::Options {
            library: library.into(),
            ..Default::default()
        };
        atlas_measure::ingest::ingest(&at, &options).unwrap()
    };
    let write = |library: &str, doc: &Value| {
        let to = root.join("measured/ps4").join(library);
        tiny::write_measured(&to, doc, atlas_format::layout::Family::Library).unwrap();
    };
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let built = atlas_testkit::sce::build(&root.join("tiny"), &flags).unwrap();
    write(TINY, &measure(TINY, built));
    let built = atlas_testkit::sce::build_caller(&root.join("caller")).unwrap();
    let mut caller = measure(TINY_CALLER, built);
    edit(&mut caller);
    write(TINY_CALLER, &caller);
    // The caller's annotations file must exist: only one that does is held while it is read.
    let doc = atlas_choices::annotations::empty(
        TINY_CALLER,
        caller["image"]["source_path"].as_str().unwrap(),
        caller["image"]["sha256"].as_str().unwrap(),
    );
    let annotations = root.join("annotations/ps4/11.00");
    std::fs::create_dir_all(&annotations).unwrap();
    std::fs::write(
        annotations.join(format!("{TINY_CALLER}.yaml")),
        atlas_choices::annotations::write(&doc, ""),
    )
    .unwrap();
    std::fs::create_dir_all(root.join("names")).unwrap();
    std::fs::write(
        root.join("names").join(format!("{TINY}.yaml")),
        tiny::tiny_names().replacen("\"const char *\"", "\"TinyObject *\"", 1),
    )
    .unwrap();
    let mut inputs = Inputs::new(root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    inputs
}

/// The reading of a function that reads a global nobody named, which a function another library
/// exports from the same image (as libkernel's image exports libScePosix's) touches too: the
/// global's proposal names that function, so it opens the other library.
#[test]
fn a_reading_opens_the_library_that_owns_a_function_touching_its_global() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let inputs = inputs(&root, |caller| {
        let owner = format!("{TINY}:{}", atlas_shared::nid("sceTinyTakesPath"));
        for exports in caller["globals"]["functions"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            *exports = json!([owner]);
        }
    });
    let id = FunctionId::base(TINY_CALLER, atlas_shared::nid("sceTinyCallerGated"));
    let read = |opened: bool| {
        let mut wb = crate::launch::open_library(TINY_CALLER, &inputs).unwrap();
        let shown = wb.shown_function(&id).unwrap();
        wb.decompile(&shown).unwrap();
        let has = |wb: &Workbench| wb.session.libraries().iter().any(|l| l == TINY);
        // Controls: the annotations file is read, and the C alone leaves the library unopened,
        // so the reading below opens it.
        let measured = shown.measured(&wb.session).unwrap();
        assert!(wb
            .session
            .read_annotations_file(measured)
            .unwrap()
            .is_some());
        assert!(!has(&wb));
        if opened {
            wb.session.ensure(TINY);
        }
        let reading = reading::reading(&mut wb, &shown, &id).unwrap();
        assert!(has(&wb));
        reading
    };
    let reading = read(false);
    assert!(
        reading.items.iter().any(|i| i.key.starts_with("global:")),
        "{reading:?}"
    );
    assert_eq!(read(true), reading);
}

/// Review's subjects of a C that names a structure of the library it calls into: the structure's
/// identity is read from that library's names/, which opens it.
#[test]
fn review_subjects_open_the_library_that_lays_out_a_type_of_the_c() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let inputs = inputs(&root, |_| ());
    let id = FunctionId::base(TINY_CALLER, atlas_shared::nid("sceTinyCallerOne"));
    let open = || App::opened(inputs.clone(), None, Some(TINY_CALLER), "synthetic").unwrap();
    // The C's cards open the library too, so the C is another application's.
    let asked = open();
    let c = asked.function_c(asked.revision(), &id).unwrap();
    let subjects = |opened: bool| {
        let app = open();
        let has = || {
            app.on(TINY_CALLER, |wb| {
                Ok(wb.session.libraries().iter().any(|l| l == TINY))
            })
            .unwrap()
        };
        // Control: nothing opened the library, so the subjects below do.
        assert!(!has());
        if opened {
            app.on(TINY_CALLER, |wb| {
                wb.session.ensure(TINY);
                Ok(())
            })
            .unwrap();
        }
        let subjects = format!("{:?}", app.review_choice_subjects(&c).unwrap());
        assert!(has());
        subjects
    };
    let found = subjects(false);
    assert!(found.contains(STRUCTURE_ID), "{found}");
    assert_eq!(subjects(true), found);
}
