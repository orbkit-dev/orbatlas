//! The reference data read at its pinned commit: every reader gives the same bytes, and a path or
//! a commit the clone does not hold is refused, not read from somewhere else.

use atlas_testkit::reference;

const FILE: &str = "measured/libSceRandom.json";

#[test]
fn the_pinned_commit_is_in_the_clone_and_every_reader_agrees() {
    let commit = reference::commit();
    assert!(
        commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "{commit}"
    );
    let resolved = reference::git(&["rev-parse", "--verify", &format!("{commit}^{{commit}}")]);
    assert_eq!(String::from_utf8_lossy(&resolved).trim(), commit);

    let shown = reference::file(FILE).expect("the file");
    assert_eq!(reference::text(FILE).as_bytes(), shown.as_slice());
    assert_eq!(reference::files(&[FILE.to_string()])[FILE], shown);
    let extracted = std::fs::read(reference::root().join(FILE)).expect("extracted");
    assert_eq!(extracted, shown);
    assert_eq!(reference::json(FILE)["library"], "libSceRandom");

    let under = reference::under("measured");
    assert_eq!(under["libSceRandom.json"], shown);
    assert_eq!(under.len(), reference::listed("measured").len());
}

/// The controls: a path the commit lacks is `None`, a commit the clone lacks is refused, and the
/// working tree is never read (a file only there is not the commit's).
#[test]
fn control_what_the_commit_does_not_hold_is_refused() {
    assert_eq!(reference::file("measured/no-such-library.json"), None);
    let commit = reference::commit();
    let other = format!(
        "{}{}",
        &commit[..39],
        if commit.ends_with('0') { '1' } else { '0' }
    );
    assert_eq!(
        reference::try_git(&["cat-file", "-e", &format!("{other}^{{commit}}")]),
        None
    );
    assert!(reference::try_git(&["cat-file", "-e", &format!("{commit}^{{commit}}")]).is_some());
    assert!(!reference::root().join(".git").exists());
}

/// What is wrong with `commit` as the reference: each measured/ file directly under measured/ that
/// does not name orbatlas's schema and the measuring digest pins.toml pins.
fn not_the_pinned_data(commit: &str) -> Vec<String> {
    let pins: toml::Table =
        std::fs::read_to_string(atlas_testkit::pins::workspace_root().join("pins.toml"))
            .expect("pins.toml")
            .parse()
            .expect("TOML");
    let digest = pins["orbatlas"]["measuring_digest"]
        .as_str()
        .expect("[orbatlas] measuring_digest");
    let listed = String::from_utf8(reference::git(&[
        "ls-tree",
        "--name-only",
        commit,
        "measured/",
    ]))
    .expect("UTF-8");
    let mut wrong = Vec::new();
    let mut seen = 0;
    for path in listed.lines().filter(|p| p.ends_with(".json")) {
        let text = reference::git(&["show", &format!("{commit}:{path}")]);
        let doc: serde_json::Value = serde_json::from_slice(&text).expect("JSON");
        seen += 1;
        let revisions: Vec<&str> = doc["tools"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["revision"].as_str())
            .collect();
        if doc["schema"] != "orbatlas/1"
            || !revisions.contains(&format!("sha256:{digest}").as_str())
        {
            wrong.push(format!("{path}: {} {revisions:?}", doc["schema"]));
        }
    }
    if seen < 20 {
        wrong.push(format!("{seen} measured file(s)"));
    }
    wrong
}

/// ATL-9.6: the pinned commit is orbdata's data in orbatlas's schemas at this orbatlas's measuring
/// digest. The control, a wrong pin: the first commit of its history (ps4-abi's data, before the
/// conversion) is refused, file by file.
#[test]
fn the_pin_names_the_data_in_this_orbatlass_schemas_and_digest() {
    assert_eq!(
        not_the_pinned_data(reference::commit()),
        Vec::<String>::new()
    );
    let first = String::from_utf8(reference::git(&[
        "rev-list",
        "--max-parents=0",
        reference::commit(),
    ]))
    .expect("UTF-8");
    let first = first.lines().next().expect("a first commit").to_string();
    assert_ne!(first, reference::commit());
    let wrong = not_the_pinned_data(&first);
    let refused = wrong.iter().filter(|w| w.starts_with("measured/")).count();
    assert!(refused >= 9, "{wrong:#?}");
}
