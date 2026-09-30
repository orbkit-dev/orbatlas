//! What the tests of the front ends read: a project made from ps4-abi's committed data at
//! [`COMMIT`] by atlas-app's own import (`import_ps4_abi`, from the checkout at `$ORBATLAS_PS4_ABI`,
//! default `$HOME/src/orbis-ports/ps4-abi`, never its working tree) into the temporary directory,
//! and the owner's store, `$ORBATLAS_STORE`, read only. ⚠ A missing input is a failure, never a
//! skip.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// ps4-abi's data commit (2026-09-30) the outputs are held to.
pub const COMMIT: &str = "b2e04c4";

pub fn ps4_abi() -> PathBuf {
    let dir = std::env::var_os("ORBATLAS_PS4_ABI").map_or_else(
        || PathBuf::from(std::env::var("HOME").expect("HOME")).join("src/orbis-ports/ps4-abi"),
        PathBuf::from,
    );
    assert!(
        dir.join(".git").exists(),
        "{}: no ps4-abi checkout; set ORBATLAS_PS4_ABI to one holding {COMMIT}",
        dir.display()
    );
    dir
}

/// The project made from [`COMMIT`], once, shared by every test after. ⚠ Read only: a test that
/// changes it works on [`scratch`] instead.
pub fn project() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("orbatlas-project-{COMMIT}"));
        if dir.join("orbatlas.toml").is_file() {
            return dir;
        }
        let part =
            std::env::temp_dir().join(format!("orbatlas-project-{COMMIT}.{}", std::process::id()));
        std::fs::remove_dir_all(&part).ok();
        atlas_app::commands::project::import_ps4_abi(&ps4_abi(), COMMIT, &part)
            .unwrap_or_else(|e| panic!("{e}"));
        // Another test binary may have finished first: its copy is the same commit's.
        if std::fs::rename(&part, &dir).is_err() {
            std::fs::remove_dir_all(&part).ok();
        }
        assert!(dir.join("orbatlas.toml").is_file(), "{}", dir.display());
        dir
    })
}

/// A project of this test's own, made from [`COMMIT`] under `name`, removed when dropped.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("orbatlas-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        Scratch(dir)
    }

    /// With the project imported into it.
    pub fn project(name: &str) -> Scratch {
        let s = Scratch::new(name);
        atlas_app::commands::project::import_ps4_abi(&ps4_abi(), COMMIT, &s.0)
            .unwrap_or_else(|e| panic!("{e}"));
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

/// The file at `path` at [`COMMIT`], from the checkout.
pub fn committed(path: &str) -> String {
    let mut c = std::process::Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            c.env_remove(&key);
        }
    }
    let out = c
        .arg("-C")
        .arg(ps4_abi())
        .args(["show", &format!("{COMMIT}:{path}")])
        .output()
        .expect("git runs");
    assert!(out.status.success(), "{path} at {COMMIT}");
    String::from_utf8(out.stdout).expect("UTF-8")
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
