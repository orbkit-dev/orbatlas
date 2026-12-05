//! CI's split test run (atl-108.10). Lists use binary ids, never host-specific paths or hashes.
//! A receipt is written only after the same selection has successfully run, without retries.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::tools;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct TestId {
    kind: String,
    binary: String,
    name: String,
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args.split_first().map(|(s, a)| (s.as_str(), a)) {
        Some(("archive", [path, args @ ..])) => {
            let mut cmd = nextest("archive")?;
            cmd.args(["--archive-file", path]).args(args);
            status(&mut cmd)
        }
        Some(("list", [path, args @ ..])) => write(path, &list(args)?),
        Some(("run", [path, args @ ..])) => {
            // Fail before running anything; the coordinator uses this to prove the required check.
            let control = std::env::var("ATLAS_CI_CONTROL").unwrap_or_default();
            if control == "fail-partition" {
                return Err("control: intentionally failed a Linux partition".into());
            }
            if !matches!(control.as_str(), "" | "none" | "omit-test" | "duplicate-test") {
                return Err(format!("unknown CI control: {control}"));
            }
            // Selection-only arguments are shared verbatim by list and run. Runner options which
            // could turn a successful exit into a false receipt are deliberately unavailable.
            let mut args = archive_selection(args);
            let mut tests = list(&args)?;
            if control == "omit-test" {
                let name = &tests.first().ok_or("control needs a test")?.name;
                args = controlled_selection(&args, name, true)?;
                tests = list(&args)?;
            }
            run_tests(&args)?;
            if control == "duplicate-test" {
                let name = &tests.first().ok_or("control needs a test")?.name;
                let repeated_args = controlled_selection(&args, name, false)?;
                let repeated = list(&repeated_args)?;
                run_tests(&repeated_args)?;
                tests.extend(repeated);
            }
            write(path, &tests)
        }
        Some(("doc-list", [path, args @ ..])) => write(path, &doc_list(args)?),
        Some(("docs", [path, args @ ..])) => {
            let tests = doc_list(args)?;
            status(&mut doc_command(args))?;
            write(path, &tests)
        }
        Some(("compare", [expected, actual])) => {
            let expected = read_lists(Path::new(expected))?;
            let actual = read_lists(Path::new(actual))?;
            compare(&expected, &actual)?;
            println!("coverage: {} tests, each exactly once (including doctests)", expected.len());
            Ok(())
        }
        Some(("results", names)) if !names.is_empty() => {
            let json = std::env::var("ATLAS_CI_NEEDS").map_err(|e| e.to_string())?;
            results(&json, names)
        }
        Some(("reference", [])) => reference(),
        Some(("linux-deps", [])) => linux_deps(),
        _ => Err("usage: ci archive <file> [cargo selection] | list <file> [nextest selection] | run <receipt> [nextest selection] | doc-list <file> [cargo selection] | docs <receipt> [cargo selection] | compare <expected-dir> <receipt-dir> | results <job>... | reference | linux-deps".into()),
    }
}

fn nextest(verb: &str) -> Result<Command, String> {
    let mut cmd = Command::new(tools::require("cargo-nextest")?);
    cmd.current_dir(tools::root()).args(["nextest", verb]);
    Ok(cmd)
}

/// Several existing tests use env!("CARGO_BIN_EXE_..."). Extract under the checkout so those
/// compile-time absolute paths still name the archived binaries, even with no build cache.
fn archive_selection(args: &[String]) -> Vec<String> {
    let mut args = args.to_vec();
    if args.iter().any(|arg| arg == "--archive-file") {
        args.extend([
            "--extract-to".into(),
            tools::root().display().to_string(),
            "--extract-overwrite".into(),
        ]);
    }
    args
}

fn status(cmd: &mut Command) -> Result<(), String> {
    let status = cmd.status().map_err(|e| format!("{cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?}: {status}"))
    }
}

fn output(cmd: &mut Command) -> Result<Vec<u8>, String> {
    let out = cmd
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!("{cmd:?}: {}", out.status))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct NextestList {
    rust_suites: BTreeMap<String, Suite>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Suite {
    binary_id: String,
    testcases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Case {
    ignored: bool,
    filter_match: FilterMatch,
}

#[derive(Deserialize)]
struct FilterMatch {
    status: String,
}

fn parse_nextest(json: &[u8]) -> Result<Vec<TestId>, String> {
    let list: NextestList =
        serde_json::from_slice(json).map_err(|e| format!("nextest list: {e}"))?;
    let mut tests = Vec::new();
    for suite in list.rust_suites.into_values() {
        for (name, case) in suite.testcases {
            // Store tests, the recording writer and explicitly ignored flaky tests stay local.
            if !case.ignored && case.filter_match.status == "matches" {
                tests.push(TestId {
                    kind: "nextest".into(),
                    binary: suite.binary_id.clone(),
                    name,
                });
            }
        }
    }
    tests.sort();
    Ok(tests)
}

fn list(args: &[String]) -> Result<Vec<TestId>, String> {
    let mut cmd = nextest("list")?;
    cmd.args(["--message-format", "json"]).args(args);
    parse_nextest(&output(&mut cmd)?)
}

fn doc_command(args: &[String]) -> Command {
    let mut cmd = Command::new(tools::cargo());
    cmd.current_dir(tools::root())
        .args(["test", "--doc"])
        .args(args);
    cmd
}

fn parse_docs(stdout: &str) -> Result<Vec<TestId>, String> {
    let mut tests = Vec::new();
    let mut listed = 0;
    let mut summaries = 0;
    for line in stdout.lines() {
        if let Some(name) = line.strip_suffix(": test") {
            tests.push(TestId {
                kind: "doctest".into(),
                binary: "rustdoc".into(),
                name: name.into(),
            });
        } else if let Some((count, _)) = line
            .split_once(" tests, ")
            .or_else(|| line.split_once(" test, "))
        {
            listed += count
                .parse::<usize>()
                .map_err(|e| format!("rustdoc list summary: {e}"))?;
            summaries += 1;
        }
    }
    if summaries == 0 || tests.len() != listed {
        return Err(format!(
            "rustdoc list: parsed {} identities, summaries report {listed} ({summaries} summaries)",
            tests.len()
        ));
    }
    Ok(tests)
}

fn doc_list(args: &[String]) -> Result<Vec<TestId>, String> {
    let bytes = output(doc_command(args).args(["--", "--list"]))?;
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    parse_docs(text)
}

fn write(path: &str, tests: &[TestId]) -> Result<(), String> {
    let path = Path::new(path);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(tests).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_lists(dir: &Path) -> Result<Vec<TestId>, String> {
    let mut tests = Vec::new();
    let mut files = 0;
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let list: Vec<TestId> =
                serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            tests.extend(list);
            files += 1;
        } else {
            return Err(format!("unexpected coverage artifact: {}", path.display()));
        }
    }
    if files == 0 {
        return Err(format!("{} contains no test lists", dir.display()));
    }
    Ok(tests)
}

fn compare(expected: &[TestId], actual: &[TestId]) -> Result<(), String> {
    let counts = |tests: &[TestId]| {
        let mut counts = BTreeMap::new();
        for test in tests {
            *counts.entry(test.clone()).or_insert(0usize) += 1;
        }
        counts
    };
    let expected_counts = counts(expected);
    let actual_counts = counts(actual);
    let mut wrong = Vec::new();
    if expected.is_empty() {
        wrong.push("the full inventory is empty".into());
    }
    for (test, count) in &expected_counts {
        if *count != 1 {
            wrong.push(format!("duplicate in full inventory: {test:?}"));
        }
        let got = actual_counts.get(test).copied().unwrap_or(0);
        if got != 1 {
            wrong.push(format!("expected once, ran {got} times: {test:?}"));
        }
    }
    for test in actual_counts.keys() {
        if !expected_counts.contains_key(test) {
            wrong.push(format!("unexpected test: {test:?}"));
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n"))
    }
}

#[derive(Deserialize)]
struct Job {
    result: String,
}

fn results(json: &str, names: &[String]) -> Result<(), String> {
    let jobs: BTreeMap<String, Job> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut wrong = Vec::new();
    // Every required job is checked explicitly: no vacuously successful empty needs map.
    for name in names {
        match jobs.get(name) {
            Some(job) if job.result == "success" => (),
            Some(job) => wrong.push(format!("{name}: {}", job.result)),
            None => wrong.push(format!("{name}: missing result")),
        }
    }
    for name in jobs.keys() {
        if !names.contains(name) {
            wrong.push(format!("{name}: result has no explicit check"));
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n"))
    }
}

fn run_tests(args: &[String]) -> Result<(), String> {
    let mut cmd = nextest("run")?;
    // Runner options precede any libtest arguments after `--`.
    cmd.args(["--retries", "0", "--no-fail-fast"]).args(args);
    status(&mut cmd)
}

/// The controls change actual execution: omit at least one test, or execute it a second time.
/// Both nextest list and run accept these libtest selection arguments after `--`.
fn controlled_selection(args: &[String], name: &str, omit: bool) -> Result<Vec<String>, String> {
    if args.iter().any(|arg| arg == "--") {
        return Err("CI controls require a selection without existing libtest arguments".into());
    }
    let mut args = args.to_vec();
    args.extend([
        "--".into(),
        if omit { "--skip" } else { "--exact" }.into(),
        name.into(),
    ]);
    Ok(args)
}

fn retry(mut attempt: impl FnMut(usize) -> Result<(), String>) -> Result<(), String> {
    let mut errors = Vec::new();
    for number in 1..=3 {
        match attempt(number) {
            Ok(()) => return Ok(()),
            Err(e) => {
                eprintln!("attempt {number}/3: {e}");
                errors.push(e);
            }
        }
    }
    Err(format!("all three attempts failed: {}", errors.join("; ")))
}

fn reference() -> Result<(), String> {
    let pins = atlas_testkit::pins::Pins::workspace()?;
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let destination = Path::new(&home).join(&pins.reference.path);
    if destination.exists() {
        return Err(format!(
            "{} already exists; left untouched",
            destination.display()
        ));
    }
    let parent = destination.parent().ok_or("reference path has no parent")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    retry(|number| {
        if number > 1 {
            std::thread::sleep(std::time::Duration::from_secs(2 * number as u64));
        }
        // A failed clone may leave files. Each retry gets a fresh path; no cache is removed.
        let stage = parent.join(format!(".orbdata-{}-{number}", std::process::id()));
        let mut cmd = atlas_testkit::git::git();
        cmd.args(["clone", "--depth", "1"])
            .arg(&pins.reference.source)
            .arg(&stage)
            .env("GIT_TERMINAL_PROMPT", "0");
        status(&mut cmd)?;
        std::fs::rename(stage, &destination).map_err(|e| e.to_string())
    })
}

fn linux_deps() -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("linux-deps requires Linux".into());
    }
    status(Command::new("sudo").args(["apt-get", "update"]))?;
    // LLVM linux-x64 needs the host C/C++ runtime; Ghidra links zlib. mandoc needs make.
    // The full nextest inventory also compiles eframe/winit (but never renders on Linux).
    status(Command::new("sudo").args([
        "apt-get",
        "install",
        "--yes",
        "--no-install-recommends",
        "build-essential",
        "curl",
        "git",
        "xz-utils",
        "pkg-config",
        "zlib1g-dev",
        "libzstd-dev",
        "libxml2-dev",
        "libtinfo6",
        "libxkbcommon-dev",
        "libwayland-dev",
        "libx11-dev",
        "libudev-dev",
        "libgl1-mesa-dev",
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(kind: &str, name: &str) -> TestId {
        TestId {
            kind: kind.into(),
            binary: "synthetic".into(),
            name: name.into(),
        }
    }

    #[test]
    fn coverage_accepts_exactly_once_and_refuses_missing_duplicate_and_extra_tests() {
        let expected = vec![id("nextest", "a"), id("nextest", "b"), id("doctest", "c")];
        compare(&expected, &expected).unwrap();
        // Controls: leave out an ordinary test, leave out a doctest, repeat either kind, add one.
        for index in 0..expected.len() {
            let mut missing = expected.clone();
            missing.remove(index);
            assert!(compare(&expected, &missing)
                .unwrap_err()
                .contains("ran 0 times"));
            let mut twice = expected.clone();
            twice.push(expected[index].clone());
            assert!(compare(&expected, &twice)
                .unwrap_err()
                .contains("ran 2 times"));
        }
        let mut extra = expected.clone();
        extra.push(id("nextest", "unexpected"));
        assert!(compare(&expected, &extra)
            .unwrap_err()
            .contains("unexpected test"));
        assert!(compare(&[], &[]).is_err());
        assert!(compare(
            &extra.iter().chain(&extra).cloned().collect::<Vec<_>>(),
            &extra
        )
        .is_err());
    }

    #[test]
    fn list_excludes_ignored_and_partition_mismatches_and_keeps_binary_identity() {
        let json = br#"{"rust-suites":{"one":{"binary-id":"crate::one","testcases":{
            "same":{"ignored":false,"filter-match":{"status":"matches"}},
            "store":{"ignored":true,"filter-match":{"status":"matches"}},
            "elsewhere":{"ignored":false,"filter-match":{"status":"mismatch"}}
        }},"two":{"binary-id":"crate::two","testcases":{
            "same":{"ignored":false,"filter-match":{"status":"matches"}}
        }}}}"#;
        let tests = parse_nextest(json).unwrap();
        assert_eq!(tests.len(), 2);
        assert_ne!(tests[0], tests[1]);
        // Control: an ignored test made runnable appears, as does a removed partition filter.
        let text = std::str::from_utf8(json).unwrap();
        assert_eq!(
            parse_nextest(
                text.replace("\"ignored\":true", "\"ignored\":false")
                    .as_bytes()
            )
            .unwrap()
            .len(),
            3
        );
        assert_eq!(
            parse_nextest(text.replace("mismatch", "matches").as_bytes())
                .unwrap()
                .len(),
            3
        );
        assert!(parse_nextest(b"{}").is_err());
    }

    #[test]
    fn docs_keep_names_and_lines_and_missing_or_duplicate_docs_fail() {
        let docs = parse_docs("\nrunning 2 tests\ncrates/example/src/lib.rs - (line 12): test\ncrates/example/src/lib.rs - f (line 30): test\n2 tests, 0 benchmarks\n").unwrap();
        assert_eq!(docs.len(), 2);
        assert!(parse_docs("unrecognized output").is_err());
        assert!(parse_docs("file.rs - (line 1): changed format\n1 test, 0 benchmarks\n").is_err());
        compare(&docs, &docs).unwrap();
        let mut missing = docs.clone();
        missing.pop();
        assert!(compare(&docs, &missing).is_err());
        let mut repeated = docs.clone();
        repeated.push(docs[0].clone());
        assert!(compare(&docs, &repeated).is_err());
    }

    #[test]
    fn required_jobs_refuse_failure_skipped_cancelled_and_absent_results() {
        let names = vec![
            "build".into(),
            "partitions".into(),
            "ui".into(),
            "docs".into(),
        ];
        let good = serde_json::json!({"build":{"result":"success"},"partitions":{"result":"success"},"ui":{"result":"success"},"docs":{"result":"success"}});
        results(&good.to_string(), &names).unwrap();
        let mut unchecked = good.clone();
        unchecked["new-job"] = serde_json::json!({"result":"skipped"});
        assert!(results(&unchecked.to_string(), &names)
            .unwrap_err()
            .contains("no explicit check"));
        for name in &names {
            for result in ["failure", "skipped", "cancelled"] {
                let mut planted = good.clone();
                planted[name]["result"] = result.into();
                assert!(results(&planted.to_string(), &names)
                    .unwrap_err()
                    .contains(result));
            }
            let mut planted = good.clone();
            planted.as_object_mut().unwrap().remove(name);
            assert!(results(&planted.to_string(), &names).is_err());
        }
    }

    #[test]
    fn clone_retries_transient_failures_but_exhaustion_is_red() {
        let mut calls = 0;
        retry(|_| {
            calls += 1;
            if calls < 3 {
                Err("temporary failure".into())
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(calls, 3);
        // Control: a persistent failure is not turned into success.
        assert!(retry(|_| Err("still unavailable".into())).is_err());
    }
}
