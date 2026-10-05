//! `cargo xtask screenshots`: the user's guide's images (docs/guide/img/) drawn again by
//! atlas-ui's tests/guide.rs over atlas-fake's recordings of tiny.c, and written (ATL-33). Every
//! other run of that test holds the committed images to what it draws.

use std::process::Command;

/// The variable tests/guide.rs writes the images under, and its value.
pub const WRITE: (&str, &str) = ("ORBATLAS_SCREENSHOTS", "write");

pub fn run(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("usage: cargo xtask screenshots".into());
    }
    let root = crate::tools::root();
    let status = Command::new(crate::tools::cargo())
        .current_dir(&root)
        .args([
            "test",
            "-p",
            "atlas-ui",
            "--test",
            "guide",
            "--",
            "the_guide_s_images_are_what_the_tests_draw",
        ])
        .env(WRITE.0, WRITE.1)
        .status()
        .map_err(|e| format!("cargo test: {e}"))?;
    if !status.success() {
        return Err("screenshots: atlas-ui's tests/guide.rs failed".into());
    }
    let dir = root.join("docs/guide/img");
    let (mut n, mut bytes) = (0, 0);
    for entry in std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let meta = entry.map_err(|e| e.to_string())?.metadata();
        bytes += meta.map(|m| m.len()).unwrap_or(0);
        n += 1;
    }
    println!(
        "screenshots: {n} image(s), {} KiB, in docs/guide/img/",
        bytes / 1024
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The command and the test name the same variable and the same test. The control: another
    /// name is not in the test's source.
    #[test]
    fn the_command_writes_through_the_guide_s_test() {
        let test =
            std::fs::read_to_string(crate::tools::root().join("crates/atlas-ui/tests/guide.rs"))
                .expect("tests/guide.rs");
        assert!(test.contains(&format!("const WRITE: &str = \"{}\";", super::WRITE.0)));
        assert!(test.contains(&format!("== Ok(\"{}\")", super::WRITE.1)));
        assert!(test.contains("fn the_guide_s_images_are_what_the_tests_draw()"));
        assert!(!test.contains("const WRITE: &str = \"ORBATLAS_SHOTS\";"));
    }
}
