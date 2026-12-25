//! atl-108.21: which directories a sweep removes and which it never does. Everything happens under
//! a directory of the test's own in the target directory, never in the real temporary directory.
use atlas_shared::scratch::{Host, Kind, TempDir};
use std::cell::RefCell;
use std::fs::{self, File, TryLockError};
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;

/// The same source compiled again, as in a test that has both atlas-testkit and atlas-shared: its
/// serials start at 0 too, so the two contend for one process's names.
#[allow(dead_code)]
#[path = "../src/scratch.rs"]
mod again;

/// The test's own parent, emptied on entry, so a killed run leaves one and no more.
struct Root(PathBuf);

impl Root {
    fn new(test: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("scratch-{test}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    fn namespace(&self) -> PathBuf {
        namespace(&self.0)
    }

    fn scope(&self) -> PathBuf {
        self.namespace().join("decomp")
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

fn namespace(parent: &Path) -> PathBuf {
    parent.join(format!("orbatlas-{}", fs::metadata(parent).unwrap().uid()))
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
        abandon(&root.namespace().join("fixture"), "123-0"),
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
fn a_held_lock_delays_nobody() {
    let root = Root::new("held");
    let held = abandon(&root.scope(), "123-0");
    // As a process holds it that is suspended while it uses, makes or sweeps the directory.
    let holder = File::open(lock_of(&held)).unwrap();
    holder.lock().unwrap();
    let (send, receive) = channel();
    let parent = root.0.clone();
    std::thread::spawn(move || send.send(TempDir::new_in(&parent, Kind::Decomp)));
    let made = receive.recv_timeout(Duration::from_secs(10));
    let kept = held.exists();
    // Released before the assertions, so that a waiting thread ends.
    drop(holder);
    assert!(made.expect("no wait").unwrap().path().exists());
    assert!(kept);
    // Control: it goes once it is free.
    let _next = root.sweep();
    assert!(!held.exists());
}

thread_local! {
    static MEANWHILE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// The real host, on which `other` happens between the next open of a lock file and its locking.
fn meanwhile(other: impl FnOnce() + 'static) -> Host {
    MEANWHILE.set(Some(Box::new(other)));
    Host {
        try_lock: |file| {
            if let Some(other) = MEANWHILE.take() {
                other();
            }
            file.try_lock()
        },
        ..Host::REAL
    }
}

#[test]
fn a_maker_whose_new_lock_is_swept_first_takes_another_name() {
    let root = Root::new("swept-while-made");
    let parent = root.0.clone();
    let host = meanwhile(move || drop(TempDir::new_in(&parent, Kind::Decomp).unwrap()));
    let made = TempDir::new_on(host, &root.0, Kind::Decomp).unwrap();
    assert!(MEANWHILE.take().is_none(), "control: the sweep happened");
    // The lock it holds is the file's that a sweep finds, so the directory is protected by it.
    let there = File::open(lock_of(made.path())).expect("its lock file");
    assert!(matches!(there.try_lock(), Err(TryLockError::WouldBlock)));
    let _next = root.sweep();
    assert!(made.path().exists());
}

#[test]
fn a_sweep_leaves_a_name_that_was_taken_again_meanwhile() {
    let root = Root::new("name-reused");
    let dir = abandon(&root.scope(), "123-0");
    let (send, receive) = channel();
    let (scope, path) = (root.scope(), dir.clone());
    // The sweep has opened the old lock file. Another one removes it, and a new owner of the same
    // name locks a file of its own.
    let host = meanwhile(move || {
        let old = File::open(lock_of(&path)).unwrap();
        fs::remove_dir_all(&path).unwrap();
        fs::remove_file(lock_of(&path)).unwrap();
        abandon(&scope, "123-0");
        let holder = File::open(lock_of(&path)).unwrap();
        holder.lock().unwrap();
        send.send((old, holder)).unwrap();
    });
    let _next = TempDir::new_on(host, &root.0, Kind::Decomp).unwrap();
    let files = receive.try_recv().expect("control: the name was reused");
    assert!(dir.join("keep").exists());
    // Control: it goes once its new owner is dead.
    drop(files);
    let _another = root.sweep();
    assert!(!dir.exists());
}

#[test]
fn many_makers_and_sweeps_at_once_keep_every_directory() {
    let root = Root::new("made-while-swept");
    let (ours, theirs) = (
        || root.sweep(),
        || again::TempDir::new_in(&root.0, again::Kind::Decomp).unwrap(),
    );
    fn check<T>(make: impl Fn() -> T, path: impl Fn(&T) -> &Path) {
        for _ in 0..500 {
            let dir = make();
            fs::write(path(&dir).join("keep"), "synthetic contents").expect("not swept");
            assert!(path(&dir).join("keep").exists() && lock_of(path(&dir)).exists());
        }
    }
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| check(ours, TempDir::path));
            scope.spawn(|| check(theirs, again::TempDir::path));
        }
    });
    assert_eq!(fs::read_dir(root.scope()).unwrap().count(), 0);
}

#[test]
fn where_files_cannot_be_locked_a_directory_is_made_and_never_swept() {
    let root = Root::new("no-locks");
    let host = Host {
        try_lock: |_| Err(TryLockError::Error(std::io::ErrorKind::Unsupported.into())),
        ..Host::REAL
    };
    let dead = abandon(&root.scope(), "123-0");
    let make = || TempDir::new_on(host, &root.0, Kind::Decomp).unwrap();
    let (first, second) = (make(), make());
    assert_ne!(first.path(), second.path());
    assert!(dead.exists(), "nobody can tell that its owner is dead");
    // Control: a sweep that can lock takes the one with a lock file, and neither of these, not
    // even beside a free lock of the same name.
    let beside = lock_of(first.path());
    File::create(&beside).unwrap();
    let locked = root.sweep();
    assert!(!dead.exists());
    assert!(first.path().exists() && second.path().exists());
    fs::remove_file(beside).unwrap();
    drop((first, second, locked));
    assert_eq!(fs::read_dir(root.scope()).unwrap().count(), 0);
}

#[test]
fn a_namespace_is_one_users_alone() {
    let root = Root::new("user");
    let dir = root.sweep();
    assert_eq!(dir.path().parent(), Some(&*root.scope()));
    for made in [root.namespace(), root.scope()] {
        let mode = fs::metadata(made).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    // Another user of the same parent has another namespace. This one is made by us, so it is as
    // one that somebody else made first under that user's name: refused.
    let host = Host {
        user: |parent| Ok(fs::metadata(parent)?.uid() + 1),
        ..Host::REAL
    };
    let error = TempDir::new_on(host, &root.0, Kind::Decomp).unwrap_err();
    assert!(error.to_string().contains("belongs to user"), "{error}");
    // Control: with the real user the same parent serves, and only namespaces are left in it.
    let _next = root.sweep();
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 2);
}

#[test]
fn a_directory_that_cannot_be_removed_stops_nobody_and_is_tried_again() {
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

#[test]
fn symbolic_links_are_never_followed() {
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

    // The namespace and the kind's directory, each a link: refused.
    let parent = root.0.join("parent");
    let refused = || {
        assert!(TempDir::new_in(&parent, Kind::Decomp).is_err());
        assert!(keep.exists());
    };
    fs::create_dir(&parent).unwrap();
    let ours = namespace(&parent);
    symlink(&outside, &ours).unwrap();
    refused();
    fs::remove_file(&ours).unwrap();
    fs::create_dir(&ours).unwrap();
    symlink(outside.join("decomp"), ours.join("decomp")).unwrap();
    refused();
    fs::remove_file(ours.join("decomp")).unwrap();
    // Control: without the links the same parent serves.
    assert!(TempDir::new_in(&parent, Kind::Decomp).is_ok());
}
