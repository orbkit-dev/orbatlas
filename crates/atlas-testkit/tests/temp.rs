//! A fixture gets an empty directory of its own, and dropping it removes only its own files.
use atlas_testkit::temp::TempDir;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

// Every child uses its own parent's isolated root, never an environment mutation in this test
// process. A pipe handshake proves the owner exists before the next process sweeps.
struct Owner {
    child: Child,
    path: PathBuf,
}

impl Owner {
    fn spawn(root: &Path, mode: &str) -> Self {
        let mut child = atlas_testkit::process::command(std::env::current_exe().unwrap())
            .args(["--exact", "fixture_owner_process", "--nocapture"])
            .env("TMPDIR", root)
            .env("TMP", root)
            .env("TEMP", root)
            .env("ATLAS_FIXTURE_CHILD", mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                // libtest writes its own "test ... " before the line, without a newline.
                if let Some((_, path)) = line.unwrap().split_once("OWNER:") {
                    let _ = send.send(PathBuf::from(path));
                }
            }
        });
        let mut owner = Self {
            child,
            path: PathBuf::new(),
        };
        owner.path = receive
            .recv_timeout(Duration::from_secs(30))
            .expect("child owner ready");
        owner
    }

    /// The sweeps of many processes at once: started together, waited for afterwards.
    fn spawn_all(root: &Path, count: usize) -> Vec<Self> {
        std::thread::scope(|scope| {
            let started: Vec<_> = (0..count)
                .map(|_| scope.spawn(|| Self::spawn(root, "static")))
                .collect();
            started.into_iter().map(|s| s.join().unwrap()).collect()
        })
    }

    fn finish(&mut self) {
        self.child
            .stdin
            .take()
            .unwrap()
            .write_all(b"exit\n")
            .unwrap();
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn fixture_owner_process() {
    let Ok(mode) = std::env::var("ATLAS_FIXTURE_CHILD") else {
        return;
    };
    static FIXTURE: OnceLock<TempDir> = OnceLock::new();
    static RESULT: OnceLock<Result<TempDir, std::io::Error>> = OnceLock::new();
    let dir = if mode == "result" {
        RESULT.get_or_init(TempDir::new).as_ref().unwrap()
    } else {
        FIXTURE.get_or_init(|| TempDir::new().unwrap())
    };
    std::fs::write(dir.join("marker"), "synthetic fixture").unwrap();
    println!("OWNER:{}", dir.path().display());
    std::io::stdout().flush().unwrap();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    // Both statics survive a normal return from this test and are never dropped by libtest.
}

#[test]
fn an_exited_static_fixture_is_swept_by_the_next_process() {
    let root = TempDir::new().unwrap();
    for mode in ["static", "result"] {
        let mut exited = Owner::spawn(&root, mode);
        exited.finish();
        assert!(
            exited.path.join("marker").exists(),
            "control: static Drop never ran"
        );
        let mut next = Owner::spawn(&root, "static");
        assert!(!exited.path.exists());
        next.finish();
    }
}

#[test]
fn live_processes_survive_sweeps_and_killed_processes_are_reclaimed() {
    let root = TempDir::new().unwrap();
    let mut live = Owner::spawn(&root, "static");
    let mut other = Owner::spawn(&root, "static");
    assert!(
        live.path.join("marker").exists(),
        "another process must not sweep a held lock"
    );
    live.child.kill().unwrap();
    assert!(!live.child.wait().unwrap().success());
    assert!(live.path.exists(), "control: SIGKILL cannot run Drop");
    let mut next = Owner::spawn(&root, "static");
    assert!(!live.path.exists());
    assert!(
        other.path.join("marker").exists(),
        "the surviving process stays protected"
    );
    other.finish();
    next.finish();
}

#[test]
fn processes_that_sweep_at_once_all_succeed_and_keep_each_other() {
    let root = TempDir::new().unwrap();
    let mut dead = Owner::spawn_all(&root, 4);
    for owner in &mut dead {
        owner.child.kill().unwrap();
        owner.child.wait().unwrap();
        // Large enough that the sweeps overlap.
        for n in 0..200 {
            std::fs::write(owner.path.join(n.to_string()), "synthetic fixture").unwrap();
        }
    }
    let mut live = Owner::spawn_all(&root, 4);
    for owner in &live {
        assert!(owner.path.join("marker").exists());
    }
    for owner in &mut live {
        owner.finish();
    }
    // A sweep that found a directory being removed by another left it: only the end is certain.
    for owner in &dead {
        assert!(!owner.path.exists());
    }
}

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
