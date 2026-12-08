//! Structure migration is exercised only on invented data, never the reference clone.
use std::process::Command;

#[test]
fn cli_migrates_both_formats_and_leaves_existing_ids_and_other_bytes_unchanged() {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let names = dir.join("names.yaml");
    let annotations = dir.join("annotations.yaml");
    let before_names = "# Synthetic comment\nschema: \"orbatlas-names/1\"\nlibrary: \"Synthetic\"\nstructures:\n- structure: \"Example\"\n  opaque: true\n";
    let before_annotations = "schema: \"orbatlas-annotations/1\"\nimage: {\"path\":\"synthetic\",\"sha256\":\"invented\"}\nstructures:\n- { \"name\": \"Example\", \"size\":4 }\n";
    std::fs::write(&names, before_names).unwrap();
    std::fs::write(&annotations, before_annotations).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .current_dir(&dir)
            .arg("migrate-structure-ids")
            .args([&names, &annotations])
            .output()
            .unwrap()
    };
    let first = run();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let migrated: Vec<_> = [&names, &annotations]
        .map(|p| std::fs::read_to_string(p).unwrap())
        .into();
    let names_id: String = serde_json::from_str(
        migrated[0]
            .lines()
            .find_map(|line| line.strip_prefix("  id: "))
            .unwrap(),
    )
    .unwrap();
    let annotation: serde_json::Value = serde_json::from_str(
        migrated[1]
            .lines()
            .find_map(|line| line.strip_prefix("- "))
            .unwrap(),
    )
    .unwrap();
    let image_id = annotation["id"].as_str().unwrap();
    for id in [&names_id, image_id] {
        assert!(id.starts_with("str_") && id.len() == 68);
    }
    assert_eq!(
        migrated[0].replace(&format!("  id: \"{names_id}\"\n"), ""),
        before_names
    );
    assert_eq!(
        migrated[1].replace(&format!("\"id\":\"{image_id}\","), ""),
        before_annotations
    );
    let second = run();
    assert!(second.status.success());
    assert!(second.stdout.is_empty());
    for (p, bytes) in [&names, &annotations].into_iter().zip(&migrated) {
        assert_eq!(std::fs::read_to_string(p).unwrap(), *bytes);
    }
    // Control: a duplicate ID is refused and its file remains untouched.
    let duplicate = format!(
        "{}- structure: \"Other\"\n  id: \"{}\"\n  opaque: true\n",
        migrated[0], names_id
    );
    std::fs::write(&names, &duplicate).unwrap();
    assert!(!run().status.success());
    assert_eq!(std::fs::read_to_string(names).unwrap(), duplicate);
}
