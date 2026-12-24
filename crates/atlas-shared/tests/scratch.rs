//! atl-108.21: which directories a sweep removes and which it never does. Everything happens under
//! a directory of the test's own in the target directory, never in the real temporary directory.
use atlas_shared::scratch::{Kind, TempDir};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// The test's own parent, emptied on entry, so a killed run leaves one and no more.
struct Root(PathBuf);

impl Root {
    fn new(test: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("scratch-{test}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    fn scope(&self) -> PathBuf {
        self.0.join("orbatlas/decomp")
    }

    fn sweep(&self) -> TempDir {
        TempDir::new_in(&self.0, Kind::Decomp).unwrap()
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn lock_of(dir: &Path) -> PathBuf {
    dir.with_extension("lock")
}

/// What an owner that died leaves: the directory with a file in it, and a lock nobody holds.
fn abandon(scope: &Path, name: &str) -> PathBuf {
    let dir = scope.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keep"), "synthetic contents").unwrap();
    File::create(lock_of(&dir)).unwrap();
    dir
}

#[test]
fn a_free_lock_is_swept_and_a_held_one_never_whatever_the_pid() {
    let root = Root::new("free-and-held");
    let live = root.sweep();
    // Both have this running process's pid: only the lock tells them apart.
    let name = format!("{}-999999", std::process::id());
    let dead = abandon(&root.scope(), &name);
    let held = abandon(&root.scope(), "123-0");
    let holder = File::open(lock_of(&held)).unwrap();
    holder.lock().unwrap();
    let _next = root.sweep();
    assert!(!dead.exists() && !lock_of(&dead).exists());
    assert!(held.join("keep").exists());
    assert!(live.path().exists());
    // Control: the same directory goes once its lock is released.
    drop(holder);
    let _another = root.sweep();
    assert!(!held.exists() && !lock_of(&held).exists());
}

#[test]
fn a_directory_without_a_lock_or_of_another_name_or_kind_is_left_alone() {
    let root = Root::new("unknown-owner");
    let scope = root.scope();
    let no_lock = abandon(&scope, "123-0");
    fs::remove_file(lock_of(&no_lock)).unwrap();
    let kept = [
        no_lock,
        abandon(&scope, "notes"),
        abandon(&scope, "123-x"),
        abandon(&root.0, "atlas-decomp-123"),
        abandon(&root.0.join("orbatlas/fixture"), "123-0"),
    ];
    let dead = abandon(&scope, "123-1");
    let _next = root.sweep();
    for dir in &kept {
        assert!(dir.join("keep").exists(), "{}", dir.display());
    }
    // Controls: an abandoned one beside them goes, and the other kind's goes with its own sweep.
    assert!(!dead.exists());
    let _fixture = TempDir::new_in(&root.0, Kind::Fixture).unwrap();
    assert!(!kept[4].exists());
}

#[test]
fn an_owner_killed_before_it_made_its_directory_leaves_no_lock_behind() {
    let root = Root::new("lock-only");
    let dead = abandon(&root.scope(), "123-0");
    fs::remove_dir_all(&dead).unwrap();
    let _next = root.sweep();
    assert!(!lock_of(&dead).exists());
}

#[test]
fn drop_removes_its_own_directory_and_not_one_renamed_away() {
    let root = Root::new("drop");
    let dir = root.sweep();
    let other = root.sweep();
    let path = dir.path().to_path_buf();
    assert_eq!(fs::read_dir(&path).unwrap().count(), 0);
    fs::write(path.join("output"), "synthetic contents").unwrap();
    drop(dir);
    assert!(!path.exists() && !lock_of(&path).exists());
    assert!(other.path().exists(), "control: a sibling stays");
    let path = other.path().to_path_buf();
    fs::write(path.join("output"), "synthetic contents").unwrap();
    let published = root.0.join("published");
    fs::rename(&path, &published).unwrap();
    drop(other);
    assert!(!lock_of(&path).exists());
    assert!(published.join("output").exists());
}

#[test]
fn a_new_directory_waits_while_another_process_looks_for_free_locks() {
    use std::sync::mpsc::{channel, RecvTimeoutError};
    use std::time::Duration;
    let root = Root::new("gate");
    drop(root.sweep());
    let gate = File::open(root.scope().join(".lock")).unwrap();
    gate.lock().unwrap();
    let (send, receive) = channel();
    let parent = root.0.clone();
    let thread = std::thread::spawn(move || {
        send.send(TempDir::new_in(&parent, Kind::Decomp)).unwrap();
    });
    let waiting = receive.recv_timeout(Duration::from_millis(250));
    gate.unlock().unwrap();
    assert!(matches!(waiting, Err(RecvTimeoutError::Timeout)));
    // Control: with the gate open the same allocation succeeds.
    let made = receive.recv_timeout(Duration::from_secs(30)).unwrap();
    assert!(made.unwrap().path().exists());
    thread.join().unwrap();
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_removed_stops_nobody_and_is_tried_again() {
    use std::os::unix::fs::PermissionsExt;
    let root = Root::new("unremovable");
    let dead = abandon(&root.scope(), "123-0");
    let mode = |mode| fs::set_permissions(&dead, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    // Root may remove it all the same, and then there is nothing to test.
    let refused = fs::remove_file(dead.join("keep")).is_err();
    let next = root.sweep();
    assert!(next.path().exists());
    if refused {
        assert!(dead.join("keep").exists() && lock_of(&dead).exists());
        // Control: it goes when it can.
        mode(0o700);
        let _another = root.sweep();
        assert!(!dead.exists() && !lock_of(&dead).exists());
    }
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_never_followed() {
    use std::os::unix::fs::symlink;
    let root = Root::new("links");
    let outside = root.0.join("outside");
    let target = abandon(&outside.join("decomp"), "123-0");
    let keep = target.join("keep");

    let scope = root.scope();
    let dead = abandon(&scope, "123-0");
    symlink(&target, scope.join("123-1")).unwrap();
    File::create(scope.join("123-1.lock")).unwrap();
    let linked_lock = abandon(&scope, "123-2");
    fs::remove_file(lock_of(&linked_lock)).unwrap();
    symlink(lock_of(&target), lock_of(&linked_lock)).unwrap();
    let _next = root.sweep();
    assert!(keep.exists());
    assert!(scope.join("123-1").symlink_metadata().is_ok());
    assert!(linked_lock.exists());
    assert!(!dead.exists(), "control: a real directory is swept");

    // The namespace, the kind's directory and the gate, each a link: refused.
    let parent = root.0.join("parent");
    let ours = parent.join("orbatlas");
    let refused = || {
        assert!(TempDir::new_in(&parent, Kind::Decomp).is_err());
        assert!(keep.exists());
    };
    fs::create_dir(&parent).unwrap();
    symlink(&outside, &ours).unwrap();
    refused();
    fs::remove_file(&ours).unwrap();
    fs::create_dir(&ours).unwrap();
    symlink(outside.join("decomp"), ours.join("decomp")).unwrap();
    refused();
    fs::remove_file(ours.join("decomp")).unwrap();
    fs::create_dir(ours.join("decomp")).unwrap();
    symlink(&keep, ours.join("decomp/.lock")).unwrap();
    refused();
    // Control: without the links the same parent serves.
    fs::remove_file(ours.join("decomp/.lock")).unwrap();
    assert!(TempDir::new_in(&parent, Kind::Decomp).is_ok());
}
