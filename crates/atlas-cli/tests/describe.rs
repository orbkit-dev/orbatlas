//! CLI controls reach only argument/key/project validation, never HTTP.
use std::process::Command;

#[test]
fn describe_requires_valid_run_or_dry_run_arguments_with_startup_control() {
    for args in [
        vec!["describe", "libInvented", "nid"],
        vec!["describe", "--dry-run", "libInvented", "nid"],
        vec![
            "describe",
            "--model",
            "invented/model",
            "libInvented",
            "nid",
        ],
        vec![
            "describe",
            "--dry-run",
            "--model",
            "invented/model",
            "libInvented",
        ],
        vec![
            "describe",
            "--dry-run",
            "--model",
            "invented/model",
            "libInvented",
            "nid",
            "--key",
            "invented-secret",
        ],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(args)
            .env_remove("OPENROUTER_API_KEY")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
    for key in [None, Some("invented-test-secret")] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas-cli"));
        command.args([
            "describe",
            "--dry-run",
            "--model",
            "invented/model",
            "--project",
            "/nonexistent-atlas-describe-project",
            "libInvented",
            "nid",
        ]);
        if let Some(key) = key {
            command.env("OPENROUTER_API_KEY", key);
        } else {
            command.env_remove("OPENROUTER_API_KEY");
        }
        let out = command.output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.starts_with("REFUSED"));
        assert!(!err.contains("invented-test-secret"));
        if key.is_none() {
            assert!(err.contains("OPENROUTER_API_KEY"));
        }
    }
}

#[test]
fn run_flags_validate_before_any_network_with_repaired_control() {
    let valid = [
        "describe",
        "libInvented",
        "--model",
        "invented/model",
        "--branch",
        "models/invented",
        "--worktree",
        "/nonexistent-atlas-models",
        "--author-email",
        "model@example.invalid",
        "--remote",
        "origin",
    ];
    for (flag, value) in [
        ("--limit", "0"),
        ("--limit", "bad"),
        ("--timeout-seconds", "0"),
        ("--timeout-seconds", "bad"),
        ("--confidence-threshold", "bad"),
        ("--confidence-threshold", "NaN"),
        ("--confidence-threshold", "inf"),
        ("--confidence-threshold", "-0.1"),
        ("--confidence-threshold", "1.1"),
        ("--escalate-through", "invented/next"),
        ("--functions-per-batch", "0"),
        ("--escalate-with", " "),
        ("--max-tool-calls", "2"),
        ("--escalation-max-refusals", "3"),
        ("--max-refusals", "0"),
        ("--max-refusals", "-1"),
        ("--max-refusals", "bad"),
        ("--max-refusals", "99999999999999999999999999999999999999"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(valid)
            .args([flag, value])
            .env_remove("OPENROUTER_API_KEY")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
    for flag in ["--max-tool-calls", "--escalation-max-refusals"] {
        for value in ["0", "bad", "99999999999999999999999999999999999"] {
            let out = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
                .args(valid)
                .args(["--escalate-with", "invented/escalation"])
                .args([flag, value])
                .env_remove("OPENROUTER_API_KEY")
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2));
        }
    }
    let out = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(valid)
        .args(["--limit", "2"])
        .args(["--max-refusals", "3"])
        .args(["--timeout-seconds", "900"])
        .args(["--escalate-with", "invented/escalation"])
        .args(["--max-tool-calls", "16"])
        .args(["--escalation-max-refusals", "3"])
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("OPENROUTER_API_KEY"));

    let out = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args([
            "describe",
            "--dry-run",
            "libInvented",
            "nid",
            "--model",
            "invented/model",
            "--max-refusals",
            "3",
        ])
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "dry-run remains a single request"
    );
}

#[test]
fn configuration_supplies_model_before_key_validation_with_invalid_file_control() {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let path = dir.path().join("describe.json");
    for valid in [false, true] {
        std::fs::write(&path, if valid {
            r#"{"model":"invented/default","escalation_models":["invented/next"],"tool_model":"invented/tools","confidence_threshold":0.7}"#
        } else {
            r#"{"model":"invented/default","tool_model":"invented/tools","confidence_threshold":0.7,"api_key":"invented-secret"}"#
        }).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(["describe", "libInvented", "--describe-config"])
            .arg(&path)
            .args([
                "--branch",
                "models/invented",
                "--worktree",
                "/nonexistent-atlas-models",
                "--author-email",
                "model@example.invalid",
                "--remote",
                "origin",
            ])
            .env_remove("OPENROUTER_API_KEY")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(if valid { 1 } else { 2 }));
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(!error.contains("invented-secret"));
        if valid {
            assert!(error.starts_with("REFUSED"));
            assert!(error.contains("OPENROUTER_API_KEY"));
        } else {
            assert!(error.contains("invalid describe configuration"));
        }
    }
}

#[test]
fn documentation_pass_is_explicit_and_uses_main_with_argument_controls() {
    let run = [
        "describe",
        "libInvented",
        "--model",
        "invented/model",
        "--branch",
        "models/doc",
        "--worktree",
        "/nonexistent-atlas-doc",
        "--author-email",
        "model@example.invalid",
        "--remote",
        "origin",
    ];
    for (flags, code) in [
        (vec![], 1),
        (vec!["--pass", "first"], 1),
        (vec!["--pass", "doc"], 1),
        (vec!["--pass", "doc", "--base", "main"], 1),
        (vec!["--pass", "other"], 2),
        (vec!["--pass", "doc", "--base", "models/unmerged"], 2),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(run)
            .args(flags)
            .env_remove("OPENROUTER_API_KEY")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(code));
        if code == 1 {
            assert!(String::from_utf8_lossy(&output.stderr).contains("OPENROUTER_API_KEY"));
        }
    }
    let output = Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args([
            "describe",
            "--dry-run",
            "libInvented",
            "AAAAAAAAAAA",
            "--model",
            "invented/model",
            "--pass",
            "doc",
        ])
        .env_remove("OPENROUTER_API_KEY")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}
