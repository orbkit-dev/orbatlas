//! CI's split test run (atl-108.10). Lists use binary ids, never host-specific paths or hashes.
//! Listings are the oracle; receipts come only from the runners' execution results, without retries.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::tools;

// Whole crates move together, including tests which locate Settings before using a backend.
// atlas-image's ghidra_image tests run decomp; xtask verifies/recompiles the pinned SLA.
const GHIDRA_PACKAGES: &[&str] = &[
    "atlas-app",
    "atlas-cli",
    "atlas-decomp",
    "atlas-image",
    "orbatlas",
    "xtask",
];

fn ghidra_on_macos() -> Result<bool, String> {
    match std::env::var("ATLAS_CI_GHIDRA_OS").as_deref() {
        Ok("macos") => Ok(true),
        Ok("linux") | Err(std::env::VarError::NotPresent) => Ok(false),
        other => Err(format!(
            "ATLAS_CI_GHIDRA_OS must be linux or macos: {other:?}"
        )),
    }
}

fn macos_packages(fallback: bool) -> Vec<&'static str> {
    let mut packages = vec!["atlas-ui"];
    if fallback {
        packages.extend(GHIDRA_PACKAGES);
    }
    packages
}

/// Both lanes are complementary selections of the independent full inventory. The final compare
/// still consumes runner results; moving a package never changes the oracle or waives a test.
fn lane_args(args: &[String], macos: bool, docs: bool, fallback: bool) -> Vec<String> {
    let packages = macos_packages(fallback);
    let mut args = args.to_vec();
    if docs {
        if !macos {
            args.push("--workspace".into());
        }
        for package in packages {
            args.extend([
                if macos { "-p" } else { "--exclude" }.into(),
                package.into(),
            ]);
        }
    } else {
        // Restrict compilation on macOS too: a filter alone still builds the whole workspace.
        if macos {
            for package in &packages {
                args.extend(["-p".into(), (*package).into()]);
            }
        }
        let selection = packages
            .iter()
            .map(|p| format!("package(={p})"))
            .collect::<Vec<_>>()
            .join(" | ");
        args.extend([
            "-E".into(),
            if macos {
                selection
            } else {
                format!("!({selection})")
            },
        ]);
    }
    args
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct TestId {
    kind: String,
    binary: String,
    name: String,
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args.split_first().map(|(s, a)| (s.as_str(), a)) {
        Some((verb @ ("run-linux" | "run-macos" | "docs-linux" | "docs-macos"), [path, args @ ..])) => {
            let docs = verb.starts_with("docs");
            let macos = verb.ends_with("macos");
            let fallback = ghidra_on_macos()?;
            // In normal mode all doctests run on Linux, including atlas-ui's.
            let selected = if docs && !fallback {
                if macos { return write(path, &[]); }
                let mut selected = args.to_vec();
                selected.push("--workspace".into());
                selected
            } else {
                lane_args(args, macos, docs, fallback)
            };
            let mut forwarded = vec![if docs { "docs" } else { "run" }.into(), path.clone()];
            forwarded.extend(selected);
            run(&forwarded)
        }
        Some(("bootstrap", [])) => {
            let with_ghidra = !cfg!(target_os = "linux") || !ghidra_on_macos()?;
            if !with_ghidra {
                println!("CI fallback: Ghidra and all its consumer tests run on macOS");
            }
            crate::bootstrap::run_selected(false, with_ghidra)
        }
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
            // Listing validates selection arguments and chooses control targets. It never supplies
            // a receipt: even a successful runner can have skipped a listed test.
            let mut args = archive_selection(args);
            let tests = list(&args)?;
            if control == "omit-test" {
                let name = &tests.first().ok_or("control needs a test")?.name;
                args = controlled_selection(&args, name, true)?;
            }
            let mut ran = run_tests(&args)?;
            if control == "duplicate-test" {
                let name = &tests.first().ok_or("control needs a test")?.name;
                let repeated_args = controlled_selection(&args, name, false)?;
                ran.extend(run_tests(&repeated_args)?);
            }
            write(path, &ran)
        }
        Some(("doc-list", [path, args @ ..])) => write(path, &doc_list(args)?),
        Some(("docs", [path, args @ ..])) => {
            let bytes = output(doc_command(args).args(["--", "--format", "pretty", "--color", "never", "--test-threads", "1"]))?;
            let tests = parse_doc_results(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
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
        _ => Err("usage: ci archive <file> [cargo selection] | list <file> [nextest selection] | run[-linux|-macos] <receipt> [nextest selection] | doc-list <file> [cargo selection] | docs[-linux|-macos] <receipt> [cargo selection] | compare <expected-dir> <receipt-dir> | results <job>... | reference | linux-deps | bootstrap".into()),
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

/// Rustdoc's ordinary listing does not mark ignored examples. Its ignored-only listing does:
/// join the two before choosing the runnable oracle, without executing any example.
fn runnable_docs(all: &[TestId], ignored: &[TestId]) -> Result<Vec<TestId>, String> {
    let all_set: BTreeSet<_> = all.iter().collect();
    let ignored_set: BTreeSet<_> = ignored.iter().collect();
    if all_set.len() != all.len()
        || ignored_set.len() != ignored.len()
        || !ignored_set.is_subset(&all_set)
    {
        return Err(
            "rustdoc list: duplicate identity or ignored identity absent from full list".into(),
        );
    }
    Ok(all
        .iter()
        .filter(|id| !ignored_set.contains(id))
        .cloned()
        .collect())
}

fn doc_list(args: &[String]) -> Result<Vec<TestId>, String> {
    let listed = |ignored: bool| {
        let mut cmd = doc_command(args);
        cmd.args(["--", "--list", "--format", "pretty", "--color", "never"]);
        if ignored {
            cmd.arg("--ignored");
        }
        let bytes = output(&mut cmd)?;
        parse_docs(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)
    };
    runnable_docs(&listed(false)?, &listed(true)?)
}

/// Pinned rustdoc/libtest pretty results. no_run and compile_fail have execution-only suffixes;
/// both count as checked by rustdoc. An ignored result never counts as executed.
fn parse_doc_results(stdout: &str) -> Result<Vec<TestId>, String> {
    let mut tests = Vec::new();
    let mut passed = 0;
    let mut summaries = 0;
    for line in stdout.lines() {
        if let Some(result) = line.strip_prefix("test result: ") {
            let result = result.strip_prefix("ok. ").ok_or("rustdoc failed")?;
            let count = result
                .split_once(" passed;")
                .ok_or("rustdoc result: missing passed count")?
                .0;
            passed += count.parse::<usize>().map_err(|e| e.to_string())?;
            summaries += 1;
        } else if let Some(result) = line.strip_prefix("test ") {
            let (name, outcome) = result
                .rsplit_once(" ... ")
                .ok_or("rustdoc result: missing outcome")?;
            match outcome {
                "ok" => tests.push(TestId {
                    kind: "doctest".into(),
                    binary: "rustdoc".into(),
                    name: name
                        .strip_suffix(" - compile fail")
                        .or_else(|| name.strip_suffix(" - compile"))
                        .unwrap_or(name)
                        .into(),
                }),
                outcome if outcome == "ignored" || outcome.starts_with("ignored, ") => (),
                _ => return Err(format!("rustdoc result: unexpected outcome {outcome}")),
            }
        }
    }
    if summaries == 0 || tests.len() != passed {
        return Err(format!(
            "rustdoc results: parsed {} passes, summaries report {passed} ({summaries} summaries)",
            tests.len()
        ));
    }
    Ok(tests)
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

/// Read libtest-json-plus 0.1, emitted by the pinned nextest. Suite metadata supplies stable
/// binary identity; only terminal `ok` events supply executions. Never consult a test listing.
fn parse_nextest_results(bytes: &[u8]) -> Result<Vec<TestId>, String> {
    let mut binaries = BTreeMap::new();
    let mut started = BTreeMap::new();
    let mut reported = BTreeMap::new();
    let mut tests = Vec::new();
    for line in bytes.split(|b| *b == b'\n').filter(|line| !line.is_empty()) {
        let event: serde_json::Value =
            serde_json::from_slice(line).map_err(|e| format!("nextest result: {e}"))?;
        let string = |key| {
            event[key]
                .as_str()
                .ok_or_else(|| format!("nextest result: no {key}"))
        };
        match (string("type")?, string("event")?) {
            ("suite", state @ ("started" | "ok")) => {
                let meta = &event["nextest"];
                let package = meta["crate"].as_str().ok_or("nextest result: no crate")?;
                let target = meta["test_binary"]
                    .as_str()
                    .ok_or("nextest result: no test_binary")?;
                let kind = meta["kind"].as_str().ok_or("nextest result: no kind")?;
                // nextest-metadata's stable RustBinaryId::from_parts convention.
                let binary = match kind {
                    "lib" | "proc-macro" => package.into(),
                    "test" => format!("{package}::{target}"),
                    _ => format!("{package}::{kind}/{target}"),
                };
                let prefix = format!("{package}::{target}");
                if state == "started" {
                    if binaries
                        .insert(prefix, binary.clone())
                        .is_some_and(|old| old != binary)
                    {
                        return Err("nextest result: ambiguous suite".into());
                    }
                    *started.entry(binary).or_insert(0usize) += 1;
                } else {
                    let count = event["passed"]
                        .as_u64()
                        .ok_or("nextest result: no passed count")?;
                    if event["failed"].as_u64() != Some(0) || binaries.get(&prefix) != Some(&binary)
                    {
                        return Err("nextest result: failed or unknown suite".into());
                    }
                    // The pinned reporter can finish an ignored-only segment, then start the
                    // same suite again for runnable cases. Sum its segment totals, not its lists.
                    let (segments, passes) =
                        reported.entry(binary.clone()).or_insert((0usize, 0u64));
                    *segments += 1;
                    *passes += count;
                    if *segments > started[&binary] {
                        return Err("nextest result: repeated completion".into());
                    }
                }
            }
            ("test", "ok") => {
                let (prefix, name) = string("name")?
                    .split_once('$')
                    .ok_or("nextest result: no binary prefix")?;
                tests.push(TestId {
                    kind: "nextest".into(),
                    binary: binaries
                        .get(prefix)
                        .ok_or("nextest result: unknown binary")?
                        .clone(),
                    name: name.into(),
                });
            }
            ("test", "started" | "ignored") => (),
            _ => {
                return Err(format!(
                    "nextest result: unsupported or failed event: {event}"
                ))
            }
        }
    }
    if binaries.is_empty() || binaries.len() != reported.len() {
        return Err("nextest result: absent or incomplete suite results".into());
    }
    for (binary, (segments, passed)) in reported {
        if started[&binary] != segments {
            return Err(format!("nextest result: incomplete suite {binary}"));
        }
        if tests.iter().filter(|test| test.binary == binary).count() as u64 != passed {
            return Err(format!("nextest result: pass count disagrees for {binary}"));
        }
    }
    Ok(tests)
}

fn run_tests(args: &[String]) -> Result<Vec<TestId>, String> {
    let mut cmd = nextest("run")?;
    // Runner options precede any libtest arguments after `--`. Pin the experimental format too.
    cmd.env("NEXTEST_EXPERIMENTAL_LIBTEST_JSON", "1")
        .args([
            "--retries",
            "0",
            "--no-fail-fast",
            "--message-format",
            "libtest-json-plus",
            "--message-format-version",
            "0.1",
        ])
        .args(args);
    parse_nextest_results(&output(&mut cmd)?)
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
    fn doc_discovery_marks_ignored_and_receipts_follow_results() {
        let all = parse_docs(
            "file.rs - (line 1): test\nfile.rs - (line 4): test\n2 tests, 0 benchmarks\n",
        )
        .unwrap();
        let ignored = vec![all[1].clone()];
        let expected = runnable_docs(&all, &ignored).unwrap();
        let ran = parse_doc_results("running 2 tests\ntest file.rs - (line 1) - compile ... ok\ntest file.rs - (line 4) ... ignored\ntest result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0s\n").unwrap();
        compare(&expected, &ran).unwrap();
        // Controls: copying the full list, including ignored tests in execution, or omitting
        // the runnable test must all fail. A listing is never an execution receipt.
        assert!(compare(&expected, &all).is_err());
        let included = parse_doc_results("test file.rs - (line 1) ... ok\ntest file.rs - (line 4) ... ok\ntest result: ok. 2 passed; 0 failed;\n").unwrap();
        assert!(compare(&expected, &included)
            .unwrap_err()
            .contains("unexpected test"));
        let omitted = parse_doc_results(
            "test file.rs - (line 4) ... ignored\ntest result: ok. 0 passed; 0 failed;\n",
        )
        .unwrap();
        assert!(compare(&expected, &omitted)
            .unwrap_err()
            .contains("ran 0 times"));
        assert!(runnable_docs(&all, &[id("doctest", "absent")]).is_err());
        assert!(runnable_docs(&all, &[all[1].clone(), all[1].clone()]).is_err());
        assert!(
            parse_doc_results("test file.rs - (line 1) ... ok\ntest result: ok. 2 passed;\n")
                .is_err()
        );
        assert!(parse_doc_results("test file.rs - (line 1) ... FAILED\n").is_err());
        assert!(parse_doc_results("changed format").is_err());
    }

    #[test]
    fn nextest_receipts_require_terminal_results_and_stable_binary_ids() {
        for (kind, binary) in [
            ("lib", "fixture"),
            ("proc-macro", "fixture"),
            ("test", "fixture::runner"),
            ("bin", "fixture::bin/runner"),
        ] {
            let meta = serde_json::json!({"crate":"fixture", "test_binary":"runner", "kind":kind});
            let started = serde_json::json!({"type":"suite", "event":"started", "nextest":meta});
            let passed = serde_json::json!({"type":"suite", "event":"ok", "passed":1,"failed":0,"nextest":meta});
            let ok =
                serde_json::json!({"type":"test","event":"ok","name":"fixture::runner$runnable"});
            let ignored = serde_json::json!({"type":"test","event":"ignored","name":"fixture::runner$ignored"});
            let stream = |events: &[serde_json::Value]| {
                events
                    .iter()
                    .map(|event| format!("{event}\n"))
                    .collect::<String>()
                    .into_bytes()
            };
            let expected = vec![TestId {
                kind: "nextest".into(),
                binary: binary.into(),
                name: "runnable".into(),
            }];
            let ran = parse_nextest_results(&stream(&[
                started.clone(),
                ok.clone(),
                ignored.clone(),
                passed.clone(),
            ]))
            .unwrap();
            compare(&expected, &ran).unwrap();
            // Controls: started is not executed; an ignored test reported ok is an extra run.
            let zero = serde_json::json!({"type":"suite","event":"ok","passed":0,"failed":0,"nextest":meta});
            let pending = serde_json::json!({"type":"test","event":"started","name":"fixture::runner$runnable"});
            let omitted =
                parse_nextest_results(&stream(&[started.clone(), pending, ignored.clone(), zero]))
                    .unwrap();
            assert!(compare(&expected, &omitted)
                .unwrap_err()
                .contains("ran 0 times"));
            let extra =
                serde_json::json!({"type":"test","event":"ok","name":"fixture::runner$ignored"});
            let two = serde_json::json!({"type":"suite","event":"ok","passed":2,"failed":0,"nextest":meta});
            let included =
                parse_nextest_results(&stream(&[started.clone(), ok.clone(), extra, two])).unwrap();
            assert!(compare(&expected, &included)
                .unwrap_err()
                .contains("unexpected test"));
            assert!(
                parse_nextest_results(&stream(&[started.clone(), ignored, passed.clone()]))
                    .is_err()
            );
            assert!(parse_nextest_results(&stream(&[started, ok])).is_err());
            assert!(parse_nextest_results(&stream(&[passed])).is_err());
        }
        assert!(parse_nextest_results(b"").is_err());
        assert!(parse_nextest_results(b"{}").is_err());
    }

    struct Fixture(std::path::PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("atlas-ci-{name}-{}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn put(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn both_ghidra_lanes_cover_real_runner_results_and_docs_exactly_once() {
        let fixture = Fixture::new("lanes");
        let packages: Vec<_> = macos_packages(true)
            .into_iter()
            .chain(["atlas-probe"])
            .collect();
        fixture.put(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"3\"\nmembers = {packages:?}\n"),
        );
        for package in &packages {
            std::fs::create_dir(fixture.0.join(package)).unwrap();
            fixture.put(&format!("{package}/Cargo.toml"), &format!("[package]\nname = {package:?}\nversion = \"0.0.0\"\nedition = \"2024\"\n[lib]\npath = \"lib.rs\"\n"));
            fixture.put(
                &format!("{package}/lib.rs"),
                "//! ```\n//! assert_eq!(2 + 2, 4);\n//! ```\n#[test] fn runnable() {}\n",
            );
        }
        let args = vec![
            "--manifest-path".into(),
            fixture.0.join("Cargo.toml").display().to_string(),
        ];
        let mut nextest_args = args.clone();
        nextest_args.extend(["--profile".into(), "default".into()]);
        let mut expected = list(&nextest_args).unwrap();
        let mut doc_args = args.clone();
        doc_args.push("--workspace".into());
        expected.extend(doc_list(&doc_args).unwrap());
        assert_eq!(expected.len(), packages.len() * 2);
        for fallback in [false, true] {
            let mut linux = run_tests(&lane_args(&nextest_args, false, false, fallback)).unwrap();
            let mut macos = run_tests(&lane_args(&nextest_args, true, false, fallback)).unwrap();
            for host_macos in [false, true] {
                if host_macos && !fallback {
                    continue;
                }
                let selection = if fallback {
                    lane_args(&args, host_macos, true, true)
                } else {
                    doc_args.clone()
                };
                let bytes = output(doc_command(&selection).args([
                    "--",
                    "--format",
                    "pretty",
                    "--test-threads",
                    "1",
                ]))
                .unwrap();
                let ran = parse_doc_results(std::str::from_utf8(&bytes).unwrap()).unwrap();
                if host_macos {
                    macos.extend(ran);
                } else {
                    linux.extend(ran);
                }
            }
            let mut ran = linux.clone();
            ran.extend(macos.clone());
            compare(&expected, &ran).unwrap();
            // Controls: drop the macOS lane, or also execute it on Linux. Both must fail.
            assert!(compare(&expected, &linux)
                .unwrap_err()
                .contains("ran 0 times"));
            ran.extend(macos);
            assert!(compare(&expected, &ran)
                .unwrap_err()
                .contains("ran 2 times"));
            for package in GHIDRA_PACKAGES {
                assert_eq!(
                    linux
                        .iter()
                        .any(|id| id.kind == "nextest" && id.binary == *package),
                    !fallback,
                    "{package}"
                );
            }
        }
    }

    #[test]
    fn real_rustdoc_reports_ignored_compile_only_and_executed_examples() {
        let fixture = Fixture::new("rustdoc");
        fixture.put("docs.rs", "//! ```\n//! assert_eq!(2 + 2, 4);\n//! ```\n//! ```ignore\n//! assert_eq!(2 + 2, 4);\n//! ```\n//! ```no_run\n//! panic!(\"must only compile\");\n//! ```\n//! ```compile_fail\n//! let x: u32 = \"wrong\";\n//! ```\n");
        let invoke = |args: &[&str]| {
            let bytes = output(
                Command::new("rustdoc")
                    .current_dir(&fixture.0)
                    .args(["--edition", "2024", "--test", "docs.rs", "--test-args"])
                    .arg(args.join(" ")),
            )
            .unwrap();
            String::from_utf8(bytes).unwrap()
        };
        let all = parse_docs(&invoke(&["--list", "--format", "pretty"])).unwrap();
        let ignored = parse_docs(&invoke(&["--list", "--ignored", "--format", "pretty"])).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(ignored.len(), 1);
        let expected = runnable_docs(&all, &ignored).unwrap();
        let ran =
            parse_doc_results(&invoke(&["--format", "pretty", "--test-threads", "1"])).unwrap();
        compare(&expected, &ran).unwrap();
        // Real runner controls: run the ignored example; skip a runnable example.
        let included = parse_doc_results(&invoke(&[
            "--format",
            "pretty",
            "--test-threads",
            "1",
            "--include-ignored",
        ]))
        .unwrap();
        assert!(compare(&expected, &included)
            .unwrap_err()
            .contains("unexpected test"));
        let omitted = parse_doc_results(&invoke(&[
            "--format",
            "pretty",
            "--test-threads",
            "1",
            "--skip",
            "(line 1)",
        ]))
        .unwrap();
        assert!(compare(&expected, &omitted)
            .unwrap_err()
            .contains("ran 0 times"));
    }

    #[test]
    fn real_nextest_receipts_follow_execution_including_ignored_controls() {
        let fixture = Fixture::new("nextest");
        fixture.put("Cargo.toml", "[package]\nname = \"atlas-ci-fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[lib]\npath = \"lib.rs\"\n[[bin]]\nname = \"fixture-runner\"\npath = \"main.rs\"\n");
        fixture.put(
            "lib.rs",
            "#[test] fn runnable() {}\n#[test] #[ignore] fn ignored() {}\n",
        );
        fixture.put("main.rs", "fn main() {}\n#[test] fn runnable() {}\n");
        let args = vec![
            // The outer CI runner exports NEXTEST_PROFILE=ci; this standalone fixture has only
            // nextest's built-in profiles. Keep its configuration independent of the caller.
            "--profile".into(),
            "default".into(),
            "--manifest-path".into(),
            fixture.0.join("Cargo.toml").display().to_string(),
        ];
        let expected = list(&args).unwrap();
        assert_eq!(expected.len(), 2);
        let ran = run_tests(&args).unwrap();
        compare(&expected, &ran).unwrap();
        let mut include = args.clone();
        include.extend(["--run-ignored".into(), "all".into()]);
        let included = run_tests(&include).unwrap();
        assert!(compare(&expected, &included)
            .unwrap_err()
            .contains("unexpected test"));
        let omitted =
            run_tests(&controlled_selection(&include, "runnable", true).unwrap()).unwrap();
        assert!(compare(&expected, &omitted)
            .unwrap_err()
            .contains("ran 0 times"));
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
