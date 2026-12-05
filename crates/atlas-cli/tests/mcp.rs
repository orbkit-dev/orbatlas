//! The executable rejects malformed CLI arguments before opening a project and keeps stdout clean.
use std::process::Command;

#[test]
fn mcp_requires_a_project_and_reports_startup_errors_only_on_stderr() {
    for args in [
        vec!["mcp"],
        vec!["mcp", "--project"],
        vec!["mcp", "--project", ".", "--write"],
        vec!["mcp", "extra"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("atlas-cli mcp --project"));
    }
    // Control: valid flags reach project opening and produce a startup refusal, not usage.
    for rw in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas-cli"));
        command.args(["mcp", "--project", "/nonexistent-orbatlas-mcp-project"]);
        if rw {
            command.arg("--rw");
        }
        let out = command.output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).starts_with("REFUSED"));
    }
}
