//! The reference data read at its clone's HEAD (decision-22): the commit read is the one HEAD is,
//! every reader gives the same bytes, and a path or a commit the clone does not hold is refused, not
//! read from somewhere else; the working tree is never read.

use atlas_testkit::reference;

const FILE: &str = "measured/ps4/libSceRandom/core.json";

#[test]
fn the_commit_read_is_the_clones_head_and_every_reader_agrees() {
    let commit = reference::commit();
    assert!(
        commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()),
        "{commit}"
    );
    assert_eq!(reference::head_of(reference::dir()).as_deref(), Ok(commit));
    let resolved = reference::git(&["rev-parse", "--verify", &format!("{commit}^{{commit}}")]);
    assert_eq!(String::from_utf8_lossy(&resolved).trim(), commit);

    let shown = reference::file(FILE).expect("the file");
    assert_eq!(reference::text(FILE).as_bytes(), shown.as_slice());
    assert_eq!(reference::files(&[FILE.to_string()])[FILE], shown);
    let extracted = std::fs::read(reference::root().join(FILE)).expect("extracted");
    assert_eq!(extracted, shown);

    let under = reference::under("measured");
    assert_eq!(under["ps4/libSceRandom/core.json"], shown);
    assert_eq!(under.len(), reference::listed("measured").len());
}

/// The controls: a path the commit lacks is `None`, a commit the clone lacks is refused, and the
/// extraction holds no repository.
#[test]
fn control_what_the_commit_does_not_hold_is_refused() {
    assert_eq!(
        reference::file("measured/ps4/no-such-library/core.json"),
        None
    );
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

/// A scratch directory, removed when dropped.
struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// git in `dir`, no configuration of the person's read (no hook, no signing), every GIT_* cleared.
fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = atlas_testkit::git::git()
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
        ])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// What is read is HEAD's commit, never the working tree: in a repository of its own (a temporary
/// one, never orbdata), a file changed and left uncommitted leaves HEAD and what its commit holds,
/// and a commit made after is the new HEAD. The control: a repository with no commit has no HEAD,
/// and is refused, never read as an empty reference.
#[test]
fn head_is_the_committed_state_never_the_working_tree() {
    let s = Scratch(std::env::temp_dir().join(format!(
        "atlas-testkit-reference-head-{}",
        std::process::id()
    )));
    std::fs::remove_dir_all(&s.0).ok();
    std::fs::create_dir_all(&s.0).expect("mkdir");
    git(&s.0, &["init", "-q"]);
    assert!(reference::head_of(&s.0).is_err(), "no commit, no HEAD");
    std::fs::write(s.0.join("a.json"), "committed\n").expect("written");
    git(&s.0, &["add", "a.json"]);
    let commit_as = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "commit",
        "-q",
        "-m",
        "one",
    ];
    git(&s.0, &commit_as);
    let first = reference::head_of(&s.0).expect("a HEAD");
    std::fs::write(s.0.join("a.json"), "uncommitted\n").expect("written");
    assert_eq!(reference::head_of(&s.0).as_deref(), Ok(first.as_str()));
    assert_eq!(
        git(&s.0, &["show", &format!("{first}:a.json")]),
        "committed\n"
    );
    git(&s.0, &["add", "a.json"]);
    git(&s.0, &commit_as);
    let second = reference::head_of(&s.0).expect("a HEAD");
    assert_ne!(first, second);
    assert_eq!(
        git(&s.0, &["show", &format!("{second}:a.json")]),
        "uncommitted\n"
    );
}
