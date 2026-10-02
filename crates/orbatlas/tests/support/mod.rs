//! What the tests of the front ends read: the project the reference data commits (orbdata's, at the
//! commit pins.toml's `[reference]` pins, `atlas_app::commands::project::reference`), checked out
//! by atlas-app's own `checkout` (never the clone's working tree) into the temporary directory,
//! and the owner's store, `$ORBATLAS_STORE`, read only. ⚠ A missing input is a failure, never a
//! skip.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The reference data's clone and its pinned commit.
pub fn reference() -> &'static (PathBuf, String) {
    static REFERENCE: OnceLock<(PathBuf, String)> = OnceLock::new();
    REFERENCE.get_or_init(|| {
        let (dir, commit) = atlas_app::commands::project::reference(
            &atlas_app::commands::Cache::from_env().unwrap_or_else(|e| panic!("{e}")),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            dir.join(".git").exists(),
            "{}: no clone of the reference data; set ORBATLAS_REFERENCE to one holding {commit}",
            dir.display()
        );
        (dir, commit)
    })
}

fn import(into: &Path) {
    let (dir, commit) = reference();
    atlas_app::commands::project::checkout(dir, commit, into).unwrap_or_else(|e| panic!("{e}"));
}

/// The project made from the reference, once, shared by every test after. ⚠ Read only: a test that
/// changes it works on [`scratch`] instead.
pub fn project() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let commit = &reference().1;
        let dir = std::env::temp_dir().join(format!("orbatlas-project-{commit}"));
        if dir.join("orbatlas.toml").is_file() {
            return dir;
        }
        let part =
            std::env::temp_dir().join(format!("orbatlas-project-{commit}.{}", std::process::id()));
        std::fs::remove_dir_all(&part).ok();
        import(&part);
        // Another test binary may have finished first: its copy is the same commit's.
        if std::fs::rename(&part, &dir).is_err() {
            std::fs::remove_dir_all(&part).ok();
        }
        assert!(dir.join("orbatlas.toml").is_file(), "{}", dir.display());
        dir
    })
}

/// A project of this test's own, made from the reference under `name`, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("orbatlas-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        Scratch(dir)
    }

    /// With the project checked out into it.
    pub fn project(name: &str) -> Scratch {
        let s = Scratch::new(name);
        import(&s.0);
        s
    }

    pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The file at `path` at the reference's commit, as [`project`] holds it.
pub fn committed(path: &str) -> String {
    let at = project().join(path);
    std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()))
}

/// The owner's store, `$ORBATLAS_STORE` (read only). A test that reads it fails without it.
pub fn store() -> PathBuf {
    let dir = std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .expect("this test reads the store: set ORBATLAS_STORE (cargo xtask store-tests)");
    assert!(
        dir.join("MANIFEST.tsv").is_file(),
        "{}: no store",
        dir.display()
    );
    dir
}
