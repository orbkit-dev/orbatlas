//! atl-108.21: an image's XML is removed with its session, and after a kill by the next session.
//! The sessions are made in child processes whose temporary directory is the test's own, so no
//! sweep of these tests reaches the real one.

use super::*;
use std::io::BufRead;
use std::path::Path;

const CHILD: &str = "ATLAS_DECOMP_SCRATCH_CHILD";

/// A session that has written its XML. It is written before the decompiler is started, so a
/// missing one takes the production path without Ghidra.
fn session(root: &Path) -> (Session, PathBuf) {
    let image = BinaryImage {
        xml: "<binaryimage/>".into(),
        extern_base: 0,
        data_imports: BTreeMap::new(),
        unapplied: Vec::new(),
    };
    let mut session = Session::new(image, Vec::new(), BTreeSet::new());
    let decomp = Decomp::at(&root.join("absent-decompiler"));
    assert!(matches!(
        session.start(&decomp, Deadline::new(Duration::from_secs(1))),
        Err(Failure::Start(_))
    ));
    let xml = session.scratch.as_ref().unwrap().path().join("image.xml");
    assert_eq!(
        std::fs::read_to_string(&xml).unwrap(),
        savefile(&session.xml, &[])
    );
    assert!(xml.starts_with(root.canonicalize().unwrap()));
    (session, xml)
}

struct Owner {
    child: Child,
    xml: PathBuf,
}

impl Owner {
    fn spawn(root: &Path) -> Self {
        let mut child = atlas_testkit::process::command(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "decomp::session::scratch_tests::scratch_owner_process",
                "--nocapture",
            ])
            .env("TMPDIR", root)
            .env("TMP", root)
            .env("TEMP", root)
            .env(CHILD, root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let mut owner = Self {
            child,
            xml: PathBuf::new(),
        };
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                // libtest writes its own "test ... " before the line, without a newline.
                if let Some((_, path)) = line.unwrap().split_once("XML:") {
                    let _ = send.send(PathBuf::from(path));
                }
            }
        });
        owner.xml = receive
            .recv_timeout(Duration::from_secs(30))
            .expect("the child's scratch");
        owner
    }

    fn finish(&mut self) {
        drop(self.child.stdin.take());
        assert!(self.child.wait().unwrap().success());
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The child of the test below, nothing on its own.
#[test]
fn scratch_owner_process() {
    let Some(root) = std::env::var_os(CHILD) else {
        return;
    };
    let (kept, xml) = session(Path::new(&root));
    let (dropped, other) = session(Path::new(&root));
    drop(dropped);
    assert!(
        !other.parent().unwrap().exists(),
        "a session's end removes its scratch"
    );
    assert!(
        xml.exists(),
        "control: the scratch of a session still open stays"
    );
    println!("XML:{}", xml.display());
    // Until the parent closes the pipe, or kills this process.
    std::io::stdin().read_to_end(&mut Vec::new()).unwrap();
    drop(kept);
}

#[test]
fn scratch_is_removed_on_exit_and_after_a_kill_while_live_sessions_keep_theirs() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let mut killed = Owner::spawn(&root);
    let mut ended = Owner::spawn(&root);
    assert!(killed.xml.exists(), "a live process's scratch is not swept");
    ended.finish();
    assert!(!ended.xml.parent().unwrap().exists());
    killed.child.kill().unwrap();
    assert!(!killed.child.wait().unwrap().success());
    assert!(killed.xml.exists(), "control: a kill runs no Drop");
    let mut next = Owner::spawn(&root);
    assert!(!killed.xml.parent().unwrap().exists());
    assert!(next.xml.exists());
    next.finish();
    let scope = next.xml.parent().unwrap().parent().unwrap();
    assert_eq!(std::fs::read_dir(scope).unwrap().count(), 0);
}

#[test]
fn a_session_makes_the_temporary_directory_when_it_is_missing() {
    let root = atlas_testkit::temp::TempDir::new().unwrap();
    let missing = root.join("not/made/yet");
    assert!(!root.join("not").exists(), "control: it is missing");
    let mut owner = Owner::spawn(&missing);
    assert!(owner.xml.starts_with(&missing) && owner.xml.exists());
    owner.finish();
}
