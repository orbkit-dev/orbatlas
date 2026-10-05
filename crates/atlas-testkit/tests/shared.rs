//! ATL-26: what one test binary makes for every other is keyed by the code that made it, so it is
//! never stale. The generating code's digest moves with any byte of the generator or of a crate it
//! depends on, and not with a test of theirs; a directory is made once per key and made again for
//! a new key.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use atlas_testkit::shared;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "atlas-testkit-shared-{name}-{}",
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("a directory").flatten() {
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == "target") {
            continue;
        }
        if path.is_dir() {
            copy_tree(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).expect("copied");
        }
    }
}

fn append(path: &Path, text: &str) {
    let mut bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(path, bytes).expect("written");
}

/// A copy of this workspace's crates and its locked, pinned files: atlas-generate's digest there is
/// the same as here, and moves with a byte of atlas-generate's code, of a crate it depends on
/// (atlas-format), of the pins or of the tests' support named beside; it does not move with a test
/// of atlas-generate's or a crate it does not depend on (atlas-measure). The controls are the
/// changes that move it.
#[test]
fn the_generators_digest_moves_with_its_code_and_nothing_else() {
    let workspace = atlas_testkit::pins::workspace_root();
    let copy = scratch("workspace");
    copy_tree(&workspace.join("crates"), &copy.join("crates"));
    for f in shared::WORKSPACE_FILES {
        std::fs::copy(workspace.join(f), copy.join(f)).expect("copied");
    }
    let generate = copy.join("crates/atlas-generate");
    let support = generate.join("tests/support/mod.rs");
    let digest = || shared::code_digest(&copy, &generate, &[&support]);
    let here = shared::code_digest(
        &workspace,
        &workspace.join("crates/atlas-generate"),
        &[&workspace.join("crates/atlas-generate/tests/support/mod.rs")],
    );
    let before = digest();
    assert_eq!(before, here, "the copy is the same code");

    // Not the generating code: a test of the generator's, a crate it does not depend on.
    append(&generate.join("tests/parity.rs"), "\n// a test changed\n");
    append(
        &copy.join("crates/atlas-measure/src/lib.rs"),
        "\n// not a dependency\n",
    );
    assert_eq!(digest(), before);

    // The generating code: each change is another digest, each different from the last.
    let mut seen = vec![before];
    for file in [
        generate.join("src/generate.rs"),
        copy.join("crates/atlas-format/src/lib.rs"),
        copy.join("crates/atlas-shared/src/lib.rs"),
        copy.join("pins.toml"),
        copy.join("Cargo.lock"),
        support.clone(),
    ] {
        append(&file, "\n// changed\n");
        let now = digest();
        assert!(
            !seen.contains(&now),
            "{}: the digest did not move",
            file.display()
        );
        seen.push(now);
    }
    std::fs::remove_dir_all(&copy).ok();
}

/// A directory is made once for a key, by one of the binaries that ask at once, and read after; a
/// new key is made again. The control: had the key not moved, the old directory would be read.
#[test]
fn a_shared_directory_is_made_once_per_key_and_again_for_a_new_one() {
    let parent = scratch("dir");
    let built = AtomicUsize::new(0);
    let make = |key: &str, text: &str| {
        shared::dir(&parent, "outputs", key, |part| {
            built.fetch_add(1, Ordering::SeqCst);
            std::fs::write(part.join("out"), text).expect("written");
        })
    };
    let key = atlas_testkit::sha256(b"code one");
    let threads: Vec<PathBuf> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..4).map(|_| s.spawn(|| make(&key, "one"))).collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("joined"))
            .collect()
    });
    assert_eq!(built.load(Ordering::SeqCst), 1, "made once");
    assert!(threads.iter().all(|d| *d == threads[0]));
    assert_eq!(
        std::fs::read_to_string(threads[0].join("out")).unwrap(),
        "one"
    );

    // The same key again: read, not made, even by a build that would write otherwise.
    let again = make(&key, "two");
    assert_eq!(
        (again.clone(), built.load(Ordering::SeqCst)),
        (threads[0].clone(), 1)
    );
    assert_eq!(std::fs::read_to_string(again.join("out")).unwrap(), "one");

    // A new key: made again, in a directory of its own.
    let other = atlas_testkit::sha256(b"code two");
    let new = make(&other, "two");
    assert_eq!(built.load(Ordering::SeqCst), 2);
    assert_ne!(new, again);
    assert_eq!(std::fs::read_to_string(new.join("out")).unwrap(), "two");

    // A build that fails leaves nothing complete: the next one makes it.
    let failing = atlas_testkit::sha256(b"code three");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        shared::dir(&parent, "outputs", &failing, |_| {
            panic!("the generator failed")
        })
    }));
    assert!(failed.is_err());
    let made = make(&failing, "three");
    assert_eq!(std::fs::read_to_string(made.join("out")).unwrap(), "three");
    std::fs::remove_dir_all(&parent).ok();
}
