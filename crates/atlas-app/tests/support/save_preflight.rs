// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

use super::*;

#[test]
fn writer_disk_refusals_keep_confirmation_with_unconfirmed_write_controls() {
    let temp = atlas_testkit::temp::TempDir::new().unwrap();
    let measured = json!({"library": "libSyntheticWriter", "functions": {}, "image": {
        "source_path": "/system/common/lib/libSyntheticWriter.sprx", "sha256": "0".repeat(64),
        "platform": "ps4", "firmware": "11.00"
    }});
    let mut names = Library::new(
        NamesPath::new(temp.join("names/libSyntheticWriter.yaml")).unwrap(),
        measured.clone(),
        None,
    )
    .unwrap();
    let mut annotation =
        annotations::File::open(&temp.join("annotations"), "ps4", "11.00", &measured).unwrap();
    assert!(annotation.faults().is_empty(), "{:?}", annotation.faults());
    std::fs::create_dir_all(names.path.as_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(annotation.path.as_path().parent().unwrap()).unwrap();
    for path in [names.path.as_path(), annotation.path.as_path()] {
        std::fs::write(path, "# Synthetic owner change after preflight\n").unwrap();
    }
    // Control: an overwrite cannot be confirmed until this exact change was reported.
    assert!(matches!(
        names.save_checked(true, Ok(vec![])),
        Err(SaveRefusal::ChangedOnDisk { .. })
    ));
    assert!(matches!(
        annotation.save_checked(true, vec![]),
        Err(SaveRefusal::ChangedOnDisk { .. })
    ));
    assert!(matches!(
        names.save_checked(false, Ok(vec![])),
        Err(SaveRefusal::ChangedOnDisk { .. })
    ));
    assert!(matches!(
        annotation.save_checked(false, vec![]),
        Err(SaveRefusal::ChangedOnDisk { .. })
    ));
    names.save_checked(true, Ok(vec![])).unwrap();
    annotation.save_checked(true, vec![]).unwrap();
}

#[test]
fn preflight_borrows_candidate_measurements_with_clean_and_dirty_library_controls() {
    let temp = atlas_testkit::temp::TempDir::new().unwrap();
    let library = |name: &str| {
        Library::new(
            NamesPath::new(temp.join("names").join(format!("{name}.yaml"))).unwrap(),
            json!({"library": name, "functions": {}}),
            None,
        )
        .unwrap()
    };
    let mut session = Session::from_parts(
        NamesPath::new(temp.join("names/libSyntheticFirst.yaml")).unwrap(),
        json!({"library": "libSyntheticFirst", "functions": {}}),
        None,
    )
    .unwrap();
    session
        .others
        .get_mut()
        .insert("libSyntheticOther".into(), Ok(library("libSyntheticOther")));
    assert!(session.preflight_save(&[]).refused.is_empty());
    assert!(
        session.lib.read.get().is_none(),
        "a clean library is never checked"
    );
    session.lib.dirty = true;
    assert!(session.preflight_save(&[]).refused.is_empty());
    let read = session
        .lib
        .read
        .get()
        .expect("preflight reuses the candidate's measurement cache") as *const _;
    assert!(session.others.borrow()["libSyntheticOther"]
        .as_ref()
        .unwrap()
        .read
        .get()
        .is_none());
    assert!(session.preflight_save(&[]).refused.is_empty());
    assert_eq!(session.lib.read.get().unwrap() as *const _, read);
    // Control: making the other library a write candidate checks its measurement too.
    session
        .others
        .get_mut()
        .get_mut("libSyntheticOther")
        .unwrap()
        .as_mut()
        .unwrap()
        .dirty = true;
    assert!(session.preflight_save(&[]).refused.is_empty());
    assert!(session.others.borrow()["libSyntheticOther"]
        .as_ref()
        .unwrap()
        .read
        .get()
        .is_some());
}
