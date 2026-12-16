//! CI's split test run (atl-108.10). Lists use binary ids, never host-specific paths or hashes.
//! Listings are the oracle; receipts come only from the runners' execution results, without retries.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::tools;
use atlas_testkit::git;

mod artifacts;
mod cache;
pub(crate) mod expressions;
mod mtimes;
mod timings;
mod timings_report;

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

fn linux_excluded_packages() -> Vec<&'static str> {
    GHIDRA_PACKAGES
        .iter()
        .copied()
        .chain(["atlas-ui"])
        .collect()
}

/// Keep the full nextest Cargo graph, selecting only CI's Linux tests after compilation.
/// UI doctests stay on Linux because they do not render; Ghidra consumers stay local.
fn linux_args(args: &[String], docs: bool) -> Vec<String> {
    let mut args = args.to_vec();
    if docs {
        args.push("--workspace".into());
        for package in GHIDRA_PACKAGES {
            args.extend(["--exclude".into(), (*package).into()]);
        }
    } else {
        let selection = linux_excluded_packages()
            .iter()
            .map(|p| format!("package(={p})"))
            .collect::<Vec<_>>()
            .join(" | ");
        args.extend(["-E".into(), format!("!({selection})")]);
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
        Some(("timing", args)) => timings::run(args),
        Some(("timing-summary", [dir, path])) => timings_report::summary(Path::new(dir), Path::new(path), std::env::var_os("GITHUB_STEP_SUMMARY").as_deref().map(Path::new)),
        Some(("artifact", args)) => artifacts::run(args),
        Some(("cache-budget", [])) => cache::check(),
        Some(("cache-size", [name, path])) => cache::size(name, Path::new(path)),
        Some(("pack-build", [path])) => cache::build(Path::new(path)),
        Some(("pack-inputs", [path])) => cache::inputs(Path::new(path)),
        Some(("pack-registry", [path])) => cache::registry(Path::new(path)),
        Some(("pack-tools", [path])) => cache::tool_archive(Path::new(path)),
        Some(("unpack", [path, destination])) => cache::unpack(Path::new(path), Path::new(destination)),
        Some(("restore-mtimes", [key])) => mtimes::restore(&tools::root(), key),
        Some(("restore-keys", [prefix])) => {
            print!("{}", mtimes::restore_keys(&tools::root(), prefix)?);
            Ok(())
        }
        Some(("cache-state", [key])) => mtimes::record(&tools::root(), key),
        Some((verb @ ("run-linux" | "list-linux" | "docs-linux" | "doc-list-linux"), [path, args @ ..])) => {
            let docs = verb.starts_with("doc");
            let mut forwarded = vec![if verb == "doc-list-linux" { "doc-list" } else if verb == "list-linux" { "list" } else if docs { "docs" } else { "run" }.into(), path.clone()];
            forwarded.extend(linux_args(args, docs));
            run(&forwarded)
        }
        Some(("bootstrap", [])) => crate::bootstrap::run_selected(false, false),
        // Archived Linux runners only verify cached inputs: never download, compile or repair.
        Some(("runtime-inputs", [])) => crate::bootstrap::run_selected(true, false),
        Some(("runner", [path])) => {
            tools::require("cargo-nextest")?;
            status(Command::new("tar").current_dir(tools::root()).args([
                "-cf", path, "target/debug/xtask", "-C",
            ]).arg(tools::tools_dir().parent().ok_or("tools directory has no parent")?).arg(".tools/bin/cargo-nextest"))
        }
        Some((verb @ ("archive" | "archive-linux"), [path, args @ ..])) => {
            let mut cmd = nextest("archive")?;
            cmd.args(["--archive-file", path]).args(archive_args(args, verb == "archive-linux"));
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
            let mut args = archive_selection(args, &tools::root());
            let tests = list(&args)?;
            // Listing already extracted the archive. Reuse its metadata/binaries for execution
            // and controls instead of decompressing the multi-gigabyte artifact again.
            args = reuse_archive(&args, &tools::root());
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
        Some(("linux-deps", [])) => linux_deps(false),
        Some(("linux-runtime-deps", [])) => linux_deps(true),
        _ => Err("usage: ci artifact <manifest|download> ... | timing <phase|start|end> ... | timing-summary <records-dir> <json> | archive <file> [cargo selection] | list[-linux] <file> [nextest selection] | run[-linux] <receipt> [nextest selection] | doc-list <file> [cargo selection] | docs[-linux] <receipt> [cargo selection] | compare <expected-dir> <receipt-dir> | results <job>... | reference | linux[-runtime]-deps | bootstrap | runtime-inputs | runner <tar> | restore-mtimes <restored-cache-key> | restore-keys <key-prefix> | cache-state <primary-cache-key> | cache-budget | cache-size <entry> <packed-file> | pack-{build,inputs,registry,tools} <file> | unpack <file> <directory>".into()),
    }
}

fn nextest(verb: &str) -> Result<Command, String> {
    let mut cmd = tools::command(tools::require("cargo-nextest")?);
    cmd.current_dir(tools::root()).args(["nextest", verb]);
    Ok(cmd)
}

/// Several existing tests use env!("CARGO_BIN_EXE_..."). Extract under the checkout so those
/// compile-time absolute paths still name the archived binaries, even with no build cache.
fn archive_selection(args: &[String], workspace: &Path) -> Vec<String> {
    let mut args = args.to_vec();
    if args.iter().any(|arg| arg == "--archive-file") {
        args.extend([
            "--extract-to".into(),
            workspace.display().to_string(),
            "--extract-overwrite".into(),
        ]);
    }
    args
}

fn archive_args(args: &[String], linux: bool) -> Vec<String> {
    let mut args = args.to_vec();
    if linux {
        // Cargo must see the SAME workspace/feature graph as the full inventory build.
        // --exclude changes feature unification and can rebuild the entire dependency chain.
        // A nextest archive filter only selects already-built binaries for transfer.
        args = linux_args(&args, false);
        args.push("--workspace".into());
    }
    args
}

fn reuse_archive(args: &[String], workspace: &Path) -> Vec<String> {
    if !args.iter().any(|arg| arg == "--archive-file") {
        return args.to_vec();
    }
    let mut reused = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--" => {
                reused.push(arg.clone());
                reused.extend(iter.cloned());
                break;
            }
            "--archive-file" | "--extract-to" => {
                iter.next();
            }
            "--extract-overwrite" => {}
            _ => reused.push(arg.clone()),
        }
    }
    let root = workspace;
    let position = reused
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(reused.len());
    reused.splice(
        position..position,
        [
            "--cargo-metadata".into(),
            root.join("target/nextest/cargo-metadata.json")
                .display()
                .to_string(),
            "--binaries-metadata".into(),
            root.join("target/nextest/binaries-metadata.json")
                .display()
                .to_string(),
            "--workspace-remap".into(),
            workspace.display().to_string(),
            "--target-dir-remap".into(),
            root.join("target").display().to_string(),
        ],
    );
    reused
}

fn status(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("{}: {e}", cmd.get_program().to_string_lossy()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{}: {status}", cmd.get_program().to_string_lossy()))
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
        Err(format!(
            "{}: {}",
            cmd.get_program().to_string_lossy(),
            out.status
        ))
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
    let mut cmd = tools::command(tools::cargo());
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

fn linux_deps(runtime: bool) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err("linux-deps requires Linux".into());
    }
    for mut cmd in linux_dependency_commands(
        runtime,
        std::env::var("CI").as_deref() == Ok("true"),
        Path::new("/etc/apt/sources.list.d"),
    )? {
        status(&mut cmd)?;
    }
    Ok(())
}

/// Inspect only apt source files, and remove only those naming Microsoft's exact repository
/// host. Keep the commands separate so the cleanup's scope and order can be tested without sudo.
fn linux_dependency_commands(
    runtime: bool,
    ci: bool,
    sources: &Path,
) -> Result<Vec<Command>, String> {
    let mut commands = Vec::new();
    if ci {
        let mut microsoft = Vec::new();
        for entry in std::fs::read_dir(sources).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if !matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("list" | "sources")
            ) || !path.is_file()
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            if text.lines().any(|line| {
                line.split('#')
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .any(|word| {
                        word.strip_prefix("https://")
                            .or_else(|| word.strip_prefix("http://"))
                            .is_some_and(|uri| {
                                uri == "packages.microsoft.com"
                                    || uri.starts_with("packages.microsoft.com/")
                            })
                    })
            }) {
                microsoft.push(path);
            }
        }
        microsoft.sort();
        if !microsoft.is_empty() {
            let mut remove = Command::new("sudo");
            remove.args(["rm", "-f", "--"]).args(microsoft);
            commands.push(remove);
        }
    }
    let mut update = Command::new("sudo");
    update.args(["apt-get", "update"]);
    commands.push(update);
    let mut install = Command::new("sudo");
    install.args(["apt-get", "install", "--yes", "--no-install-recommends"]);
    install.args(linux_packages(runtime));
    commands.push(install);
    Ok(commands)
}

fn linux_packages(runtime: bool) -> &'static [&'static str] {
    if runtime {
        // Only Linux binaries enter the runtime archive. clang/objdump need shared libraries,
        // not Rust, make, headers or a window system.
        &[
            "git",
            "libstdc++6",
            "libzstd1",
            "libxml2",
            "libtinfo6",
            "zlib1g",
        ]
    } else {
        &[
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
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apt_commands_remove_only_microsoft_sources_in_ci_before_update() {
        let fixture = Fixture::new();
        fixture.put(
            "microsoft-prod.list",
            "deb [arch=amd64] https://packages.microsoft.com/ubuntu/24.04/prod noble main\n",
        );
        fixture.put(
            "azure.sources",
            "Types: deb\nURIs: https://packages.microsoft.com/repos/azure-cli/\nSuites: noble\n",
        );
        fixture.put(
            "ubuntu.sources",
            "URIs: http://archive.ubuntu.com/ubuntu/\n",
        );
        fixture.put("other.list", "deb https://packages.microsoft.com.example.invalid/repo noble main\n# https://packages.microsoft.com/comment\n");
        fixture.put("notes.txt", "https://packages.microsoft.com/not-a-source\n");
        let args = |command: &Command| {
            command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        let commands = linux_dependency_commands(false, true, &fixture.0).unwrap();
        assert!(commands
            .iter()
            .all(|command| command.get_program() == "sudo"));
        let removed = vec![
            "rm".into(),
            "-f".into(),
            "--".into(),
            fixture.0.join("azure.sources").display().to_string(),
            fixture.0.join("microsoft-prod.list").display().to_string(),
        ];
        let check = |commands: &[Command]| {
            commands.len() == 3
                && args(&commands[0]) == removed
                && args(&commands[1]) == ["apt-get", "update"]
                && args(&commands[2])[..4]
                    == ["apt-get", "install", "--yes", "--no-install-recommends"]
        };
        assert!(check(&commands));
        let runtime = linux_dependency_commands(true, true, &fixture.0).unwrap();
        assert!(check(&runtime));
        assert_eq!(&args(&commands[2])[4..], linux_packages(false));
        assert_eq!(&args(&runtime[2])[4..], linux_packages(true));
        // Controls: omitting cleanup or doing it after update cannot satisfy the check.
        assert!(!check(&commands[1..]));
        let mut reordered = linux_dependency_commands(false, true, &fixture.0).unwrap();
        reordered.swap(0, 1);
        assert!(!check(&reordered));
        // Outside CI neither sources nor files are touched, even if the directory is absent.
        let local = linux_dependency_commands(false, false, &fixture.0.join("absent")).unwrap();
        assert_eq!(local.len(), 2);
        assert_eq!(args(&local[0]), ["apt-get", "update"]);
        assert!(!check(&local));
        // Control: without any Microsoft source no removal command is built in CI either.
        std::fs::remove_file(fixture.0.join("azure.sources")).unwrap();
        std::fs::remove_file(fixture.0.join("microsoft-prod.list")).unwrap();
        let clean = linux_dependency_commands(false, true, &fixture.0).unwrap();
        assert_eq!(clean.len(), 2);
        assert_eq!(args(&clean[0]), ["apt-get", "update"]);
        assert!(!check(&clean));
    }

    #[test]
    fn archive_runners_install_only_runtime_dependencies() {
        let runtime = linux_packages(true);
        assert!(runtime.contains(&"libtinfo6"));
        assert!(!runtime.contains(&"libxkbcommon0"));
        // Control: the builder has the development environment that the runner must omit.
        assert!(linux_packages(false).contains(&"build-essential"));
        assert!(linux_packages(false).iter().any(|p| p.ends_with("-dev")));
        assert!(!runtime.contains(&"build-essential"));
        assert!(!runtime.iter().any(|p| p.ends_with("-dev")));
    }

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

    struct Fixture(atlas_testkit::temp::TempDir);

    impl Fixture {
        fn new() -> Self {
            Self(atlas_testkit::temp::TempDir::new().unwrap())
        }

        fn put(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }
    }

    #[test]
    fn linux_archive_reuses_the_full_inventory_feature_graph_without_compiling() {
        let fixture = Fixture::new();
        // Deliberately independent of the production exclusions: removing a package there
        // must admit an extra test here, rather than silently deleting its fixture too.
        let packages = [
            "atlas-app",
            "atlas-cli",
            "atlas-decomp",
            "atlas-image",
            "orbatlas",
            "xtask",
            "atlas-ui",
            "atlas-probe",
        ];
        fixture.put(
            "Cargo.toml",
            &format!("[workspace]\nresolver = \"2\"\nmembers = {packages:?}\n"),
        );
        for package in &packages {
            std::fs::create_dir(fixture.0.join(package)).unwrap();
            let extra = if *package == "atlas-ui" {
                "[dependencies]\natlas-probe = { path = \"../atlas-probe\", features = [\"from-ui\"] }\n"
            } else {
                "[features]\nfrom-ui = []\n"
            };
            fixture.put(&format!("{package}/Cargo.toml"), &format!("[package]\nname = {package:?}\nversion = \"0.0.0\"\nedition = \"2024\"\n[lib]\npath = \"lib.rs\"\n{extra}"));
            fixture.put(&format!("{package}/lib.rs"), "#[test] fn runnable() {}\n");
        }
        fixture.put("atlas-probe/lib.rs", "#[test] fn runnable() {}\n#[cfg(feature = \"from-ui\")] #[test] fn unified_feature() {}\n");
        let args = vec![
            "--manifest-path".into(),
            fixture.0.join("Cargo.toml").display().to_string(),
        ];
        let mut full = args.clone();
        full.extend(["--workspace".into(), "--ignore-default-filter".into()]);
        let expected = list(&full).unwrap();
        assert_eq!(expected.len(), packages.len() + 1);
        let archive = fixture.0.join("linux.tar.zst");
        let archive_build = |selection: &[String]| {
            let mut cmd = nextest("archive").unwrap();
            let bytes = output(
                cmd.arg("--archive-file")
                    .arg(&archive)
                    .args(["--cargo-message-format", "json"])
                    .args(selection),
            )
            .unwrap();
            bytes
                .split(|b| *b == b'\n')
                .filter_map(|line| {
                    let value: serde_json::Value = serde_json::from_slice(line).ok()?;
                    (value["reason"] == "compiler-artifact")
                        .then(|| value["fresh"].as_bool().unwrap())
                })
                .collect::<Vec<_>>()
        };
        let fresh = archive_build(&archive_args(&args, true));
        assert!(!fresh.is_empty(), "Cargo must report its actual artifacts");
        assert!(
            fresh.iter().all(|fresh| *fresh),
            "archive rebuilt an inventory artifact: {fresh:?}"
        );
        let archived = archive_selection(
            &["--archive-file".into(), archive.display().to_string()],
            &fixture.0,
        );
        let linux: Vec<_> = expected
            .into_iter()
            .filter(|id| id.binary == "atlas-probe")
            .collect();
        compare(&linux, &list(&archived).unwrap()).unwrap();
        // Control: the former Cargo package exclusions lose a feature enabled by the UI package,
        // rebuilding Linux's test binary and removing a test from the independent full oracle.
        let mut excluded = args;
        excluded.push("--workspace".into());
        for package in linux_excluded_packages() {
            excluded.extend(["--exclude".into(), package.into()]);
        }
        assert!(archive_build(&excluded).iter().any(|fresh| !fresh));
        assert!(compare(&linux, &list(&archived).unwrap())
            .unwrap_err()
            .contains("ran 0 times"));
    }

    #[test]
    fn nested_tools_clear_ci_profile_target_flags_and_wrappers() {
        let out = tools::command(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "ci::tests::linux_selection_covers_real_runner_results_and_docs_exactly_once",
                "--nocapture",
            ])
            // Deliberately plant settings in the enclosing TEST process. Its children must clear
            // them; never mutate the environment of concurrently running tests.
            .env("NEXTEST_PROFILE", "ci")
            .env("CARGO_BUILD_TARGET", "synthetic-missing-target")
            .env("CARGO_TARGET_DIR", "synthetic-unwanted-target")
            .env("CARGO_ENCODED_RUSTFLAGS", "--synthetic-invalid-flag")
            .env("RUSTFLAGS", "--synthetic-invalid-flag")
            .env("RUSTC_WRAPPER", "/synthetic-missing-wrapper")
            .env("GIT_DIR", "/synthetic-missing-repository")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"));
        let fixture = Fixture::new();
        fixture.put("Cargo.toml", "[package]\nname = \"profile-control\"\nversion = \"0.0.0\"\n[workspace]\n[lib]\npath = \"lib.rs\"\n");
        fixture.put("lib.rs", "#[test] fn runnable() {}\n");
        // Control: reintroducing the removed CI variable into the child's environment reproduces
        // the hosted failure: this standalone fixture has no `ci` profile.
        let out = nextest("list")
            .unwrap()
            .args(["--manifest-path"])
            .arg(fixture.0.join("Cargo.toml"))
            .env("NEXTEST_PROFILE", "ci")
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("profile `ci` not found"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn linux_selection_covers_real_runner_results_and_docs_exactly_once() {
        let fixture = Fixture::new();
        // Deliberately independent of the production exclusions: removing a package there
        // must admit an extra test here, rather than silently deleting its fixture too.
        let packages = [
            "atlas-app",
            "atlas-cli",
            "atlas-decomp",
            "atlas-image",
            "orbatlas",
            "xtask",
            "atlas-ui",
            "atlas-probe",
        ];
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
        let nextest_args = args.clone();
        let mut expected = list(&nextest_args).unwrap();
        let mut doc_args = args.clone();
        doc_args.push("--workspace".into());
        expected.extend(doc_list(&doc_args).unwrap());
        assert_eq!(expected.len(), packages.len() * 2);
        let archive = fixture.0.join("linux.tar.zst");
        let mut cmd = nextest("archive").unwrap();
        status(
            cmd.arg("--archive-file")
                .arg(&archive)
                .args(archive_args(&args, true)),
        )
        .unwrap();
        let archived = archive_selection(
            &[
                "--archive-file".into(),
                archive.display().to_string(),
                "--profile".into(),
                "default".into(),
            ],
            &fixture.0,
        );
        let linux_expected = list(&linux_args(&nextest_args, false)).unwrap();
        compare(&linux_expected, &list(&archived).unwrap()).unwrap();
        let reused = reuse_archive(&archived, &fixture.0);
        compare(&linux_expected, &run_tests(&reused).unwrap()).unwrap();
        // Control: absent archive metadata cannot produce a successful result receipt.
        let mut absent = reused.clone();
        let index = absent
            .iter()
            .position(|arg| arg == "--binaries-metadata")
            .unwrap()
            + 1;
        absent[index] = fixture.0.join("absent.json").display().to_string();
        assert!(run_tests(&absent).is_err());
        let selection = linux_args(&args, true);
        let docs_expected = doc_list(&selection).unwrap();
        let bytes = output(doc_command(&selection).args([
            "--",
            "--format",
            "pretty",
            "--test-threads",
            "1",
        ]))
        .unwrap();
        let docs_ran = parse_doc_results(std::str::from_utf8(&bytes).unwrap()).unwrap();
        let receipts = [run_tests(&reused).unwrap(), docs_ran];
        let mut linux_inventory = linux_expected;
        linux_inventory.extend(docs_expected);
        // Independent fixture facts hold the unchanged Linux allocation: one nextest case,
        // probe and UI doctests, and no Ghidra consumers.
        assert_eq!(
            receipts[0],
            vec![TestId {
                kind: "nextest".into(),
                binary: "atlas-probe".into(),
                name: "runnable".into(),
            }]
        );
        assert_eq!(receipts[1].len(), 2);
        assert!(receipts[1]
            .iter()
            .any(|id| id.name.starts_with("atlas-ui/")));
        assert!(receipts[1]
            .iter()
            .any(|id| id.name.starts_with("atlas-probe/")));
        let ran: Vec<_> = receipts.iter().flatten().cloned().collect();
        compare(&linux_inventory, &ran).unwrap();
        // Control: the former full workspace oracle requires tests now deliberately local.
        assert!(compare(&expected, &ran)
            .unwrap_err()
            .contains("ran 0 times"));
        // Control: removing the Linux filter admits the UI and Ghidra tests.
        assert!(compare(&linux_inventory, &expected)
            .unwrap_err()
            .contains("unexpected test"));
        // Controls: omit or duplicate either Linux receipt, including doctests.
        for index in 0..receipts.len() {
            let missing = &receipts[1 - index];
            assert!(compare(&linux_inventory, missing)
                .unwrap_err()
                .contains("ran 0 times"));
            let mut twice = ran.clone();
            twice.extend(receipts[index].clone());
            assert!(compare(&linux_inventory, &twice)
                .unwrap_err()
                .contains("ran 2 times"));
        }
    }

    #[test]
    fn real_rustdoc_reports_ignored_compile_only_and_executed_examples() {
        let fixture = Fixture::new();
        fixture.put("docs.rs", "//! ```\n//! assert_eq!(2 + 2, 4);\n//! ```\n//! ```ignore\n//! assert_eq!(2 + 2, 4);\n//! ```\n//! ```no_run\n//! panic!(\"must only compile\");\n//! ```\n//! ```compile_fail\n//! let x: u32 = \"wrong\";\n//! ```\n");
        let invoke = |args: &[&str]| {
            let bytes = output(
                tools::command("rustdoc")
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
        let fixture = Fixture::new();
        fixture.put("Cargo.toml", "[package]\nname = \"atlas-ci-fixture\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[workspace]\n[lib]\npath = \"lib.rs\"\n[[bin]]\nname = \"fixture-runner\"\npath = \"main.rs\"\n");
        fixture.put(
            "lib.rs",
            "#[test] fn runnable() {}\n#[test] #[ignore] fn ignored() {}\n",
        );
        fixture.put("main.rs", "fn main() {}\n#[test] fn runnable() {}\n");
        let args = vec![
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
            "linux-build".into(),
            "linux-test".into(),
            "doc-tests".into(),
        ];
        let good = serde_json::json!({"linux-build":{"result":"success"},"linux-test":{"result":"success"},"doc-tests":{"result":"success"}});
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
