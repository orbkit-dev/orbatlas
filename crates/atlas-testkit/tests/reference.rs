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
