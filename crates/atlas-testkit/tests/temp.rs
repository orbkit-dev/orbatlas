//! A fixture gets an empty directory of its own, and dropping it removes only its own files.
use atlas_testkit::temp::TempDir;

#[test]
fn directories_are_fresh_unique_and_removed_on_drop_with_a_live_sibling_control() {
    let first = TempDir::new().unwrap();
    let first_path = first.path().to_path_buf();
    assert_eq!(std::fs::read_dir(&first_path).unwrap().count(), 0);
    let file = first_path.join("planted");
    std::fs::write(&file, "synthetic contents").unwrap();
    let second = TempDir::new().unwrap();
    let second_path = second.path().to_path_buf();
    assert_ne!(first_path, second_path);
    assert_eq!(std::fs::read_dir(&second_path).unwrap().count(), 0);
    // Control: reusing the first directory would see this file, and creating the second leaves it.
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "synthetic contents"
    );
    std::fs::create_dir(second_path.join("nested")).unwrap();
    std::fs::write(second_path.join("nested/file"), "synthetic contents").unwrap();
    drop(second);
    assert!(!second_path.exists());
    assert!(file.exists());
    drop(first);
    assert!(!first_path.exists());
}
