//! `cargo xtask ps4-abi-project [--out <dir>]`: a scratch project made from ps4-abi's committed
//! data at [`COMMIT`] (atlas_app::commands::project::import_ps4_abi, from the checkout at
//! `$ORBATLAS_PS4_ABI`, default `$HOME/src/orbis-ports/ps4-abi`), by default under the temporary
//! directory, for `orbatlas` to open over the store (ATL-5.11). Never ps4-abi's working tree.
//!
//! `cargo xtask store-tests`: the tests that read the owner's store (`$ORBATLAS_STORE`, required),
//! each a crate's `tests/store.rs`, ignored by `cargo test` and run here with `--ignored`.

use std::path::PathBuf;
use std::process::Command;

/// ps4-abi's data commit (2026-09-30) the parity tests are held to.
pub const COMMIT: &str = "b2e04c4";

/// The crates whose tests/store.rs read the store, in the order they are run (a test holds it to
/// the workspace).
pub const STORE_TESTS: &[&str] = &[
    "atlas-image",
    "atlas-measure",
    "atlas-decomp",
    "atlas-app",
    "atlas-cli",
    "orbatlas",
];

pub fn ps4_abi() -> Result<PathBuf, String> {
    match std::env::var_os("ORBATLAS_PS4_ABI") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("src/orbis-ports/ps4-abi"))
            .ok_or_else(|| "HOME is not set".to_string()),
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let out = match args {
        [] => std::env::temp_dir().join(format!("orbatlas-ps4-abi-{COMMIT}")),
        [flag, dir] if flag == "--out" => PathBuf::from(dir),
        _ => return Err("usage: cargo xtask ps4-abi-project [--out <dir>]".into()),
    };
    if out
        .join(atlas_app::commands::project::PROJECT_FILE)
        .is_file()
    {
        println!("{}", out.display());
        eprintln!(
            "ps4-abi-project: {} is a project already; kept",
            out.display()
        );
        return Ok(());
    }
    atlas_app::commands::project::import_ps4_abi(&ps4_abi()?, COMMIT, &out)?;
    println!("{}", out.display());
    Ok(())
}

pub fn store_tests(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("usage: cargo xtask store-tests".into());
    }
    let store = std::env::var_os("ORBATLAS_STORE")
        .filter(|s| !s.is_empty())
        .ok_or("store-tests reads the store: set ORBATLAS_STORE to it (read only)")?;
    // A crate's tests/store.rs that the list leaves out would never run: refused.
    let found = with_store_tests(&crate::tools::root().join("crates"))?;
    let mut named: Vec<String> = STORE_TESTS.iter().map(|s| s.to_string()).collect();
    named.sort();
    if found != named {
        return Err(format!(
            "store-tests: the crates with a tests/store.rs are {found:?}, STORE_TESTS names {named:?}"
        ));
    }
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    for krate in STORE_TESTS {
        let status = Command::new(&cargo)
            .current_dir(crate::tools::root())
            .args([
                "test",
                "--release",
                "-p",
                krate,
                "--test",
                "store",
                "--",
                "--ignored",
            ])
            .env("ORBATLAS_STORE", &store)
            .status()
            .map_err(|e| format!("{cargo}: {e}"))?;
        if !status.success() {
            return Err(format!("store-tests: {krate}'s tests/store.rs failed"));
        }
    }
    println!("store-tests: every store test passed");
    Ok(())
}

/// How a test that reads the store is ignored by `cargo test`.
const IGNORED: &str = "#[ignore = \"reads the store: cargo xtask store-tests\"]";

/// The crates of the workspace whose tests/store.rs holds a test ignored for this runner.
fn with_store_tests(crates: &std::path::Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(crates).map_err(|e| format!("{}: {e}", crates.display()))? {
        let dir = entry.map_err(|e| e.to_string())?.path();
        // A tests/store.rs of the store's own code (atlas-project's) reads no store: only a file
        // with a test ignored for this runner is one.
        let file = dir.join("tests/store.rs");
        if std::fs::read_to_string(&file).is_ok_and(|t| t.contains(IGNORED)) {
            found.push(
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// store-tests runs every crate's tests/store.rs: none is left out, none named is missing. The
    /// control: the list without one crate is not what the workspace holds.
    #[test]
    fn store_tests_names_every_crate_with_a_store_test() {
        let found = with_store_tests(&crate::tools::root().join("crates")).expect("crates/");
        let mut named: Vec<String> = STORE_TESTS.iter().map(|s| s.to_string()).collect();
        named.sort();
        assert_eq!(found, named);
        named.pop();
        assert_ne!(found, named);
    }
}
