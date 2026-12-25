//! atl-108.22: which shared copies a sweep removes and which it never does. Everything happens
//! under a directory of the test's own, over invented commits, never on the real copies.
use std::cell::RefCell;
use std::fs::{self, File, TryLockError};
use std::io::{BufRead, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, SystemTime};

use atlas_testkit::temp::TempDir;
use copies::{Of, SharedCopy};
use scratch::Host;

// The sources themselves, for `Host`, which atlas_testkit::temp keeps to itself.
#[allow(dead_code)]
#[path = "../src/copies.rs"]
mod copies;
#[allow(dead_code)]
#[path = "../../atlas-decomp/src/scratch.rs"]
mod scratch;

const FILES: usize = 20;

fn commit(digit: char) -> String {
    digit.to_string().repeat(40)
}

fn fill(dir: &Path) {
    assert_eq!(fs::read_dir(dir).unwrap().count(), 0, "made from nothing");
    for n in 0..FILES {
        fs::write(dir.join(n.to_string()), "synthetic contents").unwrap();
    }
}

fn whole(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| entries.count() == FILES)
}

fn open_on(host: Host, root: &Path, digit: char) -> SharedCopy {
    SharedCopy::open_on(host, root, Of::Reference, &commit(digit), fill).unwrap()
}

fn open(root: &Path, digit: char) -> SharedCopy {
    open_on(Host::REAL, root, digit)
}

fn namespace(root: &Path) -> PathBuf {
    root.join(format!("orbatlas-{}", fs::metadata(root).unwrap().uid()))
}

fn copy(root: &Path, digit: char) -> PathBuf {
    namespace(root).join("reference").join(commit(digit))
}

fn lock_of(copy: &Path) -> PathBuf {
    copy.with_extension("lock")
}

/// Say that `copy` was made `hours` ago.
fn age(copy: &Path, hours: u64) {
    let at = SystemTime::now() - Duration::from_secs(hours * 3600);
    File::open(copy).unwrap().set_modified(at).unwrap();
}

/// A copy made `hours` ago that nobody uses.
fn unused(root: &Path, digit: char, hours: u64) -> PathBuf {
    let made = open(root, digit);
    age(made.path(), hours);
    made.path().to_path_buf()
}

/// Where the copies being made and removed are.
fn staged(root: &Path) -> usize {
    fs::read_dir(namespace(root).join("fixture")).map_or(0, |entries| entries.count())
}

#[test]
fn an_unused_old_copy_goes_and_a_used_one_and_the_newest_stay() {
    let root = TempDir::new().unwrap();
    // The newest is made first, so that only its age keeps it.
    let newest = open(&root, 'a');
    let used = open(&root, 'b');
    age(used.path(), 3);
    let old = open(&root, 'c');
    age(old.path(), 2);
    let old_path = old.path().to_path_buf();
    age(newest.path(), 1);
    let newest = {
        let path = newest.path().to_path_buf();
        drop(newest);
        path
    };

    // Each sweep below is by a user of the oldest one.
    let current = open(&root, 'b');
    assert!(whole(&old_path), "control: it stays while it is used");
    drop(old);
    let again = open(&root, 'b');
    assert!(!old_path.exists() && !lock_of(&old_path).exists());
    assert!(whole(&newest), "nobody uses it, and it is the newest");
    assert!(whole(used.path()));
    assert_eq!(staged(&root), 0, "the removed copy is deleted, not moved");

    // Controls: the used one goes once its last user has, the newest once a newer one is made.
    let path = used.path().to_path_buf();
    drop((used, current));
    let _d = open(&root, 'd');
    assert!(whole(&path) && !newest.exists());
    drop(again);
    let _d = open(&root, 'd');
    assert!(!path.exists());
}

#[test]
fn a_copy_is_made_once_and_kept_between_its_users() {
    let root = TempDir::new().unwrap();
    let first = unused(&root, 'a', 1);
    let second = SharedCopy::open_on(Host::REAL, &root, Of::Reference, &commit('a'), |_| {
        panic!("made again")
    });
    assert_eq!(second.unwrap().path(), first);
    // Control: another commit is made, and what is not a commit is refused.
    assert!(whole(open(&root, 'b').path()));
    for name in ["", "..", "main", &"g".repeat(40)] {
        assert!(SharedCopy::open_on(Host::REAL, &root, Of::Reference, name, fill).is_err());
    }
}

#[test]
fn a_copy_whose_use_cannot_be_told_is_left_alone() {
    let root = TempDir::new().unwrap();
    let no_lock = unused(&root, 'a', 9);
    fs::remove_file(lock_of(&no_lock)).unwrap();
    let plant = |dir: PathBuf| {
        fs::create_dir_all(&dir).unwrap();
        fill(&dir);
        File::create(lock_of(&dir)).unwrap();
        age(&dir, 9);
        dir
    };
    let kept = [
        no_lock,
        // As the code before atl-108.22 names them.
        plant(root.join(format!("orbatlas-reference-{}", commit('a')))),
        plant(root.join(format!("orbatlas-project-{}", commit('a')))),
        plant(copy(&root, 'a').with_file_name("notes")),
        plant(namespace(&root).join("project").join(commit('a'))),
    ];
    let old = unused(&root, 'b', 8);
    let _c = open(&root, 'c');
    for dir in &kept {
        assert!(whole(dir), "{}", dir.display());
    }
    // Controls: one with a free lock goes, the project's with its own sweep, and the one without
    // a lock file once a user has made it one.
    assert!(!old.exists());
    let project =
        |digit| SharedCopy::open_on(Host::REAL, &root, Of::Project, &commit(digit), fill).unwrap();
    let _project = project('c');
    assert!(!kept[4].exists());
    drop(open(&root, 'a'));
    let _c = open(&root, 'c');
    assert!(!kept[0].exists());
}

#[test]
fn a_lock_file_without_a_copy_goes() {
    let root = TempDir::new().unwrap();
    let old = unused(&root, 'a', 1);
    // As a process killed before it made its copy, or after it moved one away.
    fs::remove_dir_all(&old).unwrap();
    let held = File::open(lock_of(&old)).unwrap();
    held.lock_shared().unwrap();
    let _b = open(&root, 'b');
    assert!(lock_of(&old).exists(), "control: its maker lives");
    drop(held);
    let _b = open(&root, 'b');
    assert!(!lock_of(&old).exists());
}

thread_local! {
    static MEANWHILE: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

fn meanwhile() {
    // Taken out first: `other` opens copies too.
    let other = MEANWHILE.take();
    if let Some(other) = other {
        other();
    }
}

#[test]
fn a_copy_made_anew_before_the_sweep_has_its_lock_stays() {
    let root = TempDir::new().unwrap();
    let a = open(&root, 'a');
    let b = open(&root, 'b');
    age(a.path(), 2);
    age(b.path(), 1);
    let old = a.path().to_path_buf();
    drop(a);
    let path = old.clone();
    MEANWHILE.set(Some(Box::new(move || age(&path, 0))));
    let host = Host {
        try_lock: |file| {
            meanwhile();
            file.try_lock()
        },
        ..Host::REAL
    };
    let _b = open_on(host, &root, 'b');
    assert!(MEANWHILE.take().is_none(), "control: the sweep got there");
    assert!(whole(&old), "it is the newest now");
    // Control: it goes when it is old again.
    age(&old, 2);
    let _b = open(&root, 'b');
    assert!(!old.exists());
}

#[test]
fn a_user_whose_lock_file_is_swept_first_makes_the_copy_again() {
    let root = TempDir::new().unwrap();
    unused(&root, 'a', 2);
    let parent = root.path().to_path_buf();
    MEANWHILE.set(Some(Box::new(move || drop(open(&parent, 'b')))));
    let host = Host {
        try_lock_shared: |file| {
            meanwhile();
            file.try_lock_shared()
        },
        ..Host::REAL
    };
    let a = open_on(host, &root, 'a');
    assert!(whole(a.path()));
    // The lock it holds is the file's that a sweep finds, so the copy is protected by it.
    let there = File::open(lock_of(a.path())).expect("its lock file");
    assert!(matches!(there.try_lock(), Err(TryLockError::WouldBlock)));
}

#[test]
fn where_files_cannot_be_locked_a_copy_is_shared_and_never_swept() {
    let root = TempDir::new().unwrap();
    let old = unused(&root, 'a', 3);
    let refuse = |_: &File| Err(TryLockError::Error(std::io::ErrorKind::Unsupported.into()));
    let host = Host {
        try_lock: refuse,
        try_lock_shared: refuse,
        ..Host::REAL
    };
    let b = open_on(host, &root, 'b');
    assert_eq!(b.path(), open_on(host, &root, 'b').path());
    age(b.path(), 3);
    assert!(whole(&old), "nobody can tell that it is unused");
    // Control: a sweep that can lock takes the one with a lock file and not the other.
    let _c = open(&root, 'c');
    assert!(!old.exists());
    assert!(whole(b.path()));
}

#[test]
fn many_users_makers_and_sweeps_at_once_only_see_whole_copies() {
    let root = TempDir::new().unwrap();
    std::thread::scope(|scope| {
        for thread in 0..6 {
            let root = &root;
            scope.spawn(move || {
                for n in 0..60 {
                    let digit = ['a', 'b', 'c'][(n + thread) % 3];
                    let copy = open(root, digit);
                    for _ in 0..5 {
                        assert!(whole(copy.path()), "swept, or half made");
                        std::thread::yield_now();
                    }
                }
            });
        }
    });
    let _d = open(&root, 'd');
    let left = fs::read_dir(copy(&root, 'd').parent().unwrap()).unwrap();
    assert_eq!(left.count(), 2, "control: all but the last are swept");
    assert_eq!(staged(&root), 0);
}

/// Another process, which opens the copy `a` of `root` and is then killed.
struct Other(Child);

impl Other {
    /// Returns when it uses the copy (`use`) or has made half of it (`make`).
    fn spawn(root: &Path, mode: &str) -> Self {
        let mut child = atlas_testkit::process::command(std::env::current_exe().unwrap())
            .args(["--exact", "copy_user_process", "--nocapture"])
            .env("ATLAS_COPY_ROOT", root)
            .env("ATLAS_COPY_CHILD", mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let other = Self(child);
        let (send, receive) = channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                if line.unwrap().contains("READY") {
                    let _ = send.send(());
                }
            }
        });
        receive
            .recv_timeout(Duration::from_secs(30))
            .expect("the other process is ready");
        other
    }

    fn kill(&mut self) {
        self.0.kill().unwrap();
        assert!(!self.0.wait().unwrap().success());
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn copy_user_process() {
    let Ok(mode) = std::env::var("ATLAS_COPY_CHILD") else {
        return;
    };
    let root = PathBuf::from(std::env::var_os("ATLAS_COPY_ROOT").unwrap());
    let wait = || {
        println!("READY");
        std::io::stdout().flush().unwrap();
        let _ = std::io::stdin().read_line(&mut String::new());
    };
    let make = |part: &Path| {
        fs::write(part.join("0"), "synthetic contents").unwrap();
        if mode == "make" {
            wait();
        }
        fs::remove_file(part.join("0")).unwrap();
        fill(part);
    };
    let _copy = SharedCopy::open_on(Host::REAL, &root, Of::Reference, &commit('a'), make).unwrap();
    wait();
}

#[test]
fn a_copy_another_process_uses_stays_until_that_process_is_killed() {
    let root = TempDir::new().unwrap();
    let mut other = Other::spawn(&root, "use");
    let used = copy(&root, 'a');
    age(&used, 1);
    let _b = open(&root, 'b');
    assert!(whole(&used));
    other.kill();
    let _b = open(&root, 'b');
    assert!(!used.exists());
}

#[test]
fn half_a_copy_is_never_used_nor_kept_when_its_maker_is_killed() {
    let root = TempDir::new().unwrap();
    let mut other = Other::spawn(&root, "make");
    assert_eq!(
        staged(&root),
        2,
        "control: half of it is there, and its lock"
    );
    assert!(!copy(&root, 'a').exists());
    // Another process that needs the same copy does not wait for it.
    assert!(whole(open(&root, 'a').path()));
    fs::remove_dir_all(copy(&root, 'a')).unwrap();
    other.kill();
    assert_eq!(staged(&root), 2, "control: the kill left it");
    assert!(whole(open(&root, 'a').path()));
    assert_eq!(staged(&root), 0);
}
