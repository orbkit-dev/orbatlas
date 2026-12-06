//! `cargo xtask screenshots`: the user's guide's images (docs/guide/img/) drawn again by
//! atlas-ui's tests/guide.rs over atlas-fake's recordings of tiny.c, and written (ATL-33); and the
//! gallery's snapshots of the redesign's atoms (crates/atlas-ui/tests/snapshots/), drawn by
//! tests/gallery.rs from hand-written view models (ATL-55.2). Every other run of those tests holds
//! the committed images to what they draw.

use std::process::Command;

/// The variable the tests write the images under, and its value.
pub const WRITE: (&str, &str) = ("ORBATLAS_SCREENSHOTS", "write");

/// The tests that write them: atlas-ui's test file, and the test in it.
const TESTS: [(&str, &str); 2] = [
    ("guide", "the_guide_s_images_are_what_the_tests_draw"),
    ("gallery", "the_gallery_s_snapshots_are_what_it_draws"),
];
const REVIEW_MODEL: (&str, &str) = (
    "review",
    "committed_model_and_escalation_are_shown_with_model_only_control_and_snapshots",
);

/// The function-review snapshots have a separate recorder so API recording needs no GPU.
pub fn review_model_run() -> Result<(), String> {
    let status = Command::new(crate::tools::cargo())
        .current_dir(crate::tools::root())
        .args([
            "test",
            "-p",
            "atlas-ui",
            "--test",
            REVIEW_MODEL.0,
            "--",
            REVIEW_MODEL.1,
        ])
        .env(WRITE.0, WRITE.1)
        .status()
        .map_err(|e| format!("review model snapshot: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("review model snapshot failed".into())
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("usage: cargo xtask screenshots".into());
    }
    let root = crate::tools::root();
    for (test, name) in TESTS {
        let status = Command::new(crate::tools::cargo())
            .current_dir(&root)
            .args(["test", "-p", "atlas-ui", "--test", test, "--", name])
            .env(WRITE.0, WRITE.1)
            .status()
            .map_err(|e| format!("cargo test: {e}"))?;
        if !status.success() {
            return Err(format!("screenshots: atlas-ui's tests/{test}.rs failed"));
        }
    }
    for dir in ["docs/guide/img", "crates/atlas-ui/tests/snapshots"] {
        let (mut n, mut bytes) = (0, 0);
        let path = root.join(dir);
        for entry in std::fs::read_dir(&path).map_err(|e| format!("{}: {e}", path.display()))? {
            let meta = entry.map_err(|e| e.to_string())?.metadata();
            bytes += meta.map(|m| m.len()).unwrap_or(0);
            n += 1;
        }
        println!("screenshots: {n} image(s), {} KiB, in {dir}/", bytes / 1024);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// The command and each test name the same variable and the same test. The control: another
    /// name is not in the test's source.
    #[test]
    fn the_command_writes_through_the_guide_s_and_the_gallery_s_tests() {
        for (file, name) in super::TESTS.into_iter().chain([super::REVIEW_MODEL]) {
            let test = std::fs::read_to_string(
                crate::tools::root().join(format!("crates/atlas-ui/tests/{file}.rs")),
            )
            .unwrap_or_else(|e| panic!("tests/{file}.rs: {e}"));
            assert!(test.contains(&format!("const WRITE: &str = \"{}\";", super::WRITE.0)));
            assert!(test.contains(&format!("== Ok(\"{}\")", super::WRITE.1)));
            assert!(test.contains(&format!("fn {name}()")), "{file}: {name}");
            assert!(!test.contains("const WRITE: &str = \"ORBATLAS_SHOTS\";"));
        }
    }
}
