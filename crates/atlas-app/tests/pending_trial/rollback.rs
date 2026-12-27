//! A caught panic must leave the pending-edit transaction at its original state.
use super::*;
use crate::tiny;
use atlas_api::{Atlas, Command, Source};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[test]
fn pending_trial_restores_after_panic_with_changed_c_control() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let flags = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let base = atlas_testkit::sce::build_copy_as(
        &root.join("base"),
        &[
            flags[0],
            flags[1],
            "-DTINY_VERSIONS",
            "-DTINY_VERSIONS_NEWER",
        ],
        &["fnNoArgs"],
        tiny::TINY,
    )
    .unwrap();
    let alternate = atlas_testkit::sce::build_copy_as(
        &root.join("alternate"),
        &flags,
        &["fnBumps", "fnNoArgs", "sceTinyStoresPair"],
        tiny::TINY,
    )
    .unwrap();
    let settings = crate::settings::Settings::located().unwrap();
    let fixture = tiny::image_reads(&root, &base, &alternate, &settings).unwrap();
    let mut app = fixture.app;
    let function = fixture.internal;
    let listing = app.listing(app.revision(), &function).unwrap();
    let at = listing.lines.iter().find_map(|line| line.address).unwrap();
    let address = app.function_c(app.revision(), &function).unwrap().address;
    let label = |name: &str| Edit::Label {
        function: function.clone(),
        address,
        name: name.into(),
        source: Source::Reading {
            corpus: None,
            image: listing.image.clone().unwrap(),
            at: format!("{at:#x}"),
        },
        prototype: None,
        description: None,
    };
    // Keep an owner's unsaved edit across the panic, rather than only testing a clean session.
    app.command(Command {
        against: app.revision(),
        edit: label("owner_worker"),
    })
    .unwrap();
    let revision = app.revision();
    let before = app.edits_of(&function.library).unwrap();
    let library_revision = app
        .on(&function.library, |wb| Ok(wb.session.lib.revision))
        .unwrap();
    let c = app.function_c(revision, &function).unwrap();
    let reading = app.reading(revision, &function).unwrap();
    let pending = app.unsaved(revision).unwrap();
    assert!(!pending.is_empty(), "the owner edit must be pending");
    let history = app.history(revision).unwrap();

    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _: Result<(), Refusal> = app.with_pending_trial(&function.library, |app| {
            let batch = Edit::Batch {
                edits: vec![label("preview_worker")],
            };
            for request in app.requests(&batch)? {
                app.run(&request)?;
            }
            // Control: the trial really changes the choices and live reader before panicking.
            let trial = app.function_c(revision, &function)?;
            assert_ne!(trial, c);
            assert!(trial
                .lines
                .iter()
                .flat_map(|line| &line.tokens)
                .any(|token| token.text.contains("preview_worker")));
            app.reading(revision, &function)?;
            panic!("synthetic render panic");
        });
    }))
    .expect_err("the trial must unwind");
    assert_eq!(
        panic.downcast_ref::<&str>(),
        Some(&"synthetic render panic")
    );

    let after = app.edits_of(&function.library).unwrap();
    assert_eq!(after.names, before.names);
    assert_eq!(after.dirty, before.dirty);
    let documents = |edits: &crate::Edits| {
        edits
            .annotations
            .iter()
            .map(|(path, file)| (path.clone(), (file.doc.clone(), file.dirty)))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(documents(&after), documents(&before));
    assert_eq!(app.revision(), revision);
    assert_eq!(
        app.on(&function.library, |wb| Ok(wb.session.lib.revision))
            .unwrap(),
        library_revision
    );
    assert_eq!(app.unsaved(revision).unwrap(), pending);
    assert_eq!(app.history(revision).unwrap(), history);
    let decompiled = app.built().1;
    assert_eq!(app.function_c(revision, &function).unwrap(), c);
    assert_eq!(app.reading(revision, &function).unwrap(), reading);
    assert_eq!(
        app.built().1,
        decompiled,
        "the original reader must stay cached"
    );

    app.command(Command {
        against: revision,
        edit: Edit::Save { confirmed: vec![] },
    })
    .unwrap();
    assert!(app.unsaved(app.revision()).unwrap().is_empty());
    for (path, file) in before.annotations.iter().filter(|(_, file)| file.dirty) {
        let saved = std::fs::read_to_string(path).unwrap();
        assert_eq!(atlas_choices::annotations::read(&saved).unwrap(), *file.doc);
    }
}
