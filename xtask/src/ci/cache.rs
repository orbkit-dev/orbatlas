//! Bounded reusable library caches and non-evictable, same-run input handoffs.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

use super::tools;
use atlas_testkit::pins::{self, Cache, Pins};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Budget {
    budget_mb: u64,
    entries: BTreeMap<String, Entry>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    measured_bytes: u64,
    ceiling_mb: u64,
    generations: u64,
}

fn budget(text: &str) -> Result<Budget, String> {
    let b: Budget = toml::from_str(text).map_err(|e| e.to_string())?;
    if b.budget_mb == 0 || b.budget_mb > 8000 || b.entries.is_empty() {
        return Err("cache budget must be nonempty and at most 8000 MB".into());
    }
    let mut total = 0u64;
    for (name, entry) in &b.entries {
        if entry.ceiling_mb == 0 || entry.generations == 0 {
            return Err(format!("empty cache allowance: {name}"));
        }
        let measured_ceiling = entry
            .measured_bytes
            .checked_mul(5)
            .ok_or("cache measurement overflow")?
            .div_ceil(4_000_000);
        if entry.measured_bytes == 0 || entry.ceiling_mb != measured_ceiling {
            return Err(format!(
                "{name} ceiling must be measured bytes + 25%, rounded up to MB ({measured_ceiling})"
            ));
        }
        let overlap = if name.starts_with("build-") { 2 } else { 1 };
        if entry.generations != overlap {
            return Err(format!("{name} must account for {overlap} generations"));
        }
        total = entry
            .ceiling_mb
            .checked_mul(entry.generations)
            .and_then(|n| total.checked_add(n))
            .ok_or("cache budget overflow")?;
    }
    if total > b.budget_mb {
        return Err(format!(
            "cache ceilings total {total} MB, budget {} MB",
            b.budget_mb
        ));
    }
    println!(
        "cache budget: {total}/{} MB (including overlapping builds)",
        b.budget_mb
    );
    Ok(b)
}

pub fn check() -> Result<(), String> {
    budget(include_str!("../../../.github/cache-budget.toml"))?;
    wiring(
        include_str!("../../../.github/workflows/test.yml"),
        include_str!("../../../.github/actions/test-runtime/action.yml"),
        include_str!("../../../.github/actions/test-setup/action.yml"),
    )?;
    restore_wiring(
        include_str!("../../../.github/workflows/test.yml"),
        include_str!("../../../.github/actions/test-setup/action.yml"),
        include_str!("../../../.github/actions/build-cache/action.yml"),
    )?;
    timing_wiring(
        include_str!("../../../.github/workflows/test.yml"),
        include_str!("../../../.github/actions/test-setup/action.yml"),
        include_str!("../../../.github/actions/build-cache/action.yml"),
    )?;
    // Every raw cache writer must go through the size guard. This also catches new actions.
    let actions = tools::root().join(".github/actions");
    for action in fs::read_dir(actions).map_err(|e| e.to_string())? {
        let action = action.map_err(|e| e.to_string())?;
        if action.file_name() == "save-cache" {
            continue;
        }
        let source =
            fs::read_to_string(action.path().join("action.yml")).map_err(|e| e.to_string())?;
        if source.contains("uses: actions/cache/")
            && !source.contains("uses: actions/cache/restore@")
        {
            return Err("cache writers must use the bounded save-cache action".into());
        }
        if source.contains("uses: actions/cache/save@") {
            return Err("cache writers must use the bounded save-cache action".into());
        }
    }
    Ok(())
}

fn job<'a>(workflow: &'a str, name: &str) -> Result<&'a str, String> {
    let header = format!("\n  {name}:\n");
    let tail = workflow
        .split_once(&header)
        .ok_or_else(|| format!("missing job {name}"))?
        .1;
    let end = tail
        .lines()
        .scan(0, |offset, line| {
            let here = *offset;
            *offset += line.len() + 1;
            Some((here, line))
        })
        .find(|(_, line)| line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':'))
        .map_or(tail.len(), |(offset, _)| offset);
    Ok(&tail[..end])
}

fn restore_wiring(workflow: &str, setup: &str, action: &str) -> Result<(), String> {
    let build = job(workflow, "linux-build")?;
    let before_setup = build.split("- id: setup").next().unwrap();
    let before_cargo = setup.split("run: cargo ").next().unwrap();
    let before_restore = action.split("- id: restore\n").next().unwrap();
    let prefix = "libs-v1-${{ runner.os }}-${{ runner.arch }}-${{ hashFiles('Cargo.lock', '**/Cargo.toml', 'rust-toolchain.toml', '.cargo/config.toml') }}-";
    if !before_setup.contains("fetch-depth: 0\n")
        || !before_cargo.contains("uses: ./.github/actions/build-cache\n")
        || !before_restore.contains("- id: ancestors\n")
        || !before_restore.contains(&format!("CACHE_PREFIX: {prefix}\n"))
        || !before_restore.contains("rustc --edition=2024 -D warnings xtask/restore-mtimes.rs")
        || !before_restore
            .contains("\"$RUNNER_TEMP/atlas-restore-mtimes\" restore-keys \"$CACHE_PREFIX\"")
        || !before_restore.contains("echo 'restore-keys<<ATLAS_CACHE_KEYS'")
        || !before_restore.contains("cat \"$RUNNER_TEMP/atlas-cache-keys\"")
        || !before_restore.contains("echo 'ATLAS_CACHE_KEYS'")
        || !before_restore.contains(">> \"$GITHUB_OUTPUT\"")
        || !action.contains(&format!("key: {prefix}${{{{ github.sha }}}}\n"))
        || !action.contains("restore-keys: ${{ steps.ancestors.outputs.restore-keys }}\n")
        || !action.contains("CACHE_KEY: ${{ steps.restore.outputs.cache-matched-key }}\n")
        || !action.contains("\"$RUNNER_TEMP/atlas-restore-mtimes\" restore \"$CACHE_KEY\"")
        || action.contains("cargo ")
    {
        return Err("library lookup requires full history and ancestor keys before restore, then provenance restoration before Cargo".into());
    }
    Ok(())
}

fn wiring(workflow: &str, runtime: &str, setup: &str) -> Result<(), String> {
    if workflow.contains("uses: actions/cache/")
        || runtime.contains("cache/")
        || runtime.contains("uses: ./.github/actions/test-inputs")
        || workflow.contains("fail-on-cache-miss")
        || setup.contains("fail-on-cache-miss")
    {
        return Err("runners must not depend on evictable caches; saves must be bounded".into());
    }
    let build = job(workflow, "linux-build")?;
    for artifact in ["linux-test-inputs", "linux-test-runner", "linux-doc-build"] {
        if !build.contains(&format!("name: {artifact}\n")) {
            return Err(format!(
                "builder must upload {artifact} before consumers start"
            ));
        }
    }
    for consumer in ["linux-test", "doc-tests"] {
        let body = job(workflow, consumer)?;
        if !body.contains("needs: linux-build")
            || !body.contains("uses: ./.github/actions/test-runtime")
            || body.contains("uses: ./.github/actions/test-setup")
            || body.contains("uses: ./.github/actions/build-cache")
        {
            return Err(format!("{consumer} must use this run's builder handoff"));
        }
    }
    for artifact in ["linux-test-inputs", "linux-test-runner"] {
        if !runtime.contains(&format!("name: {artifact}\n")) {
            return Err(format!("runtime must download {artifact}"));
        }
    }
    for (artifact, producer, consumer) in [
        ("linux-test-runner", "ci-runner.tar", runtime),
        ("linux-test-inputs", "ci-inputs.tar.zst", runtime),
        (
            "linux-doc-build",
            "ci-build-cache.tar.zst ci-registry.tar.zst",
            job(workflow, "doc-tests")?,
        ),
        (
            "linux-test-archive",
            "ci-tests.tar.zst",
            job(workflow, "linux-test")?,
        ),
        (
            "test-expected",
            "nextest.json docs.json",
            job(workflow, "test")?,
        ),
    ] {
        if !build.contains(&format!("{artifact}.sha256"))
            || !consumer.contains("uses: ./.github/actions/download-verified")
            || !consumer.contains(&format!("files: {producer}\n"))
        {
            return Err(format!(
                "{artifact} requires a manifest and verified consumer"
            ));
        }
    }
    let docs = job(workflow, "doc-tests")?;
    if !docs.contains("name: linux-doc-build\n")
        || !docs.contains("ci docs-linux target/ci-ran/docs.json --offline")
    {
        return Err("doctests must use the builder's offline library/registry handoff".into());
    }
    // Linux has one library writer and one tools writer; inputs use artifacts only.
    if workflow.matches("uses: ./.github/actions/save-cache").count() != 1
        || !build.contains("entry: build-Linux\n")
        || !build.contains("- if: success() && steps.setup.outputs.build-cache-hit != 'true'")
        || !setup.contains("Cache inputs-Linux not saved or restored: retired")
        || !setup.contains(">> \"$GITHUB_STEP_SUMMARY\"")
        || !setup.contains("run: target/debug/xtask ci timing phase input-packing target/debug/xtask ci pack-inputs target/ci-inputs.tar.zst")
        || setup.contains("actions/test-inputs")
        || setup.contains("entry: inputs-")
        || setup.matches("uses: ./.github/actions/save-cache").count() != 1
        || !setup.contains("entry: tools-${{ runner.os }}\n")
        || !setup.contains("- if: steps.tools.outputs.cache-hit != 'true'\n      uses: ./.github/actions/save-cache")
    {
        return Err("cache entries must have one declared Linux writer; inputs use artifacts".into());
    }
    let jobs: Vec<_> = workflow
        .split_once("\njobs:\n")
        .ok_or("missing jobs")?
        .1
        .lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':'))
        .collect();
    let gate = job(workflow, "test")?;
    if jobs != ["  linux-build:", "  linux-test:", "  doc-tests:", "  test:"]
        || workflow.lines().filter(|line| line.contains("runs-on:")).any(|line| !line.contains("ubuntu-24.04"))
        || !gate.contains("always() &&")
        || !gate.contains("needs: [linux-build, linux-test, doc-tests]\n")
        || !gate.contains("length == 3 and all(.[]; .result == \"success\")")
        || !gate.contains("ci results linux-build linux-test doc-tests\n")
        || !gate.contains("ci compare target/ci-expected target/ci-ran")
        || !build.contains("ci list-linux target/ci-expected/nextest.json --workspace --profile ci --ignore-default-filter")
        || !build.contains("ci doc-list-linux target/ci-expected/docs.json\n")
        || !docs.contains("if: inputs.control != 'skip-docs'")
        || !workflow.contains("          - skip-docs\n")
    {
        return Err("workflow must gate the Linux selection and all three prerequisites".into());
    }
    Ok(())
}

fn timing_wiring(workflow: &str, setup: &str, restore: &str) -> Result<(), String> {
    for (source, phases) in [
        (
            workflow,
            &[
                "runner-packing",
                "test-inventory",
                "test-packing",
                "doc-inventory",
                "build-packing",
                "registry-packing",
            ][..],
        ),
        (
            setup,
            &[
                "deps",
                "native-input-bootstrap",
                "input-packing",
                "orbdata-clone",
            ][..],
        ),
    ] {
        for phase in phases {
            if !source.contains(&format!("timing phase {phase} ")) {
                return Err(format!("missing measured phase {phase}"));
            }
        }
    }
    for (source, phase, start) in [
        (setup, "tools", "tools-start"),
        (restore, "cache-restore", "ancestors"),
    ] {
        if !source.contains(&format!("timing start {phase}")) {
            return Err(format!("missing phase boundary start {phase}"));
        }
        // Status functions belong only in `if:`. Both paths require a completed start;
        // neither may mask a failing phase or overwrite its failure with success.
        for (outcome, condition) in [
            (
                "failure",
                format!("always() && steps.{start}.outcome == 'success' && failure()"),
            ),
            (
                "success",
                format!("success() && steps.{start}.outcome == 'success'"),
            ),
        ] {
            let step = format!(
                "    - if: {condition}\n      shell: bash\n      run: '\"$RUNNER_TEMP/atlas-restore-mtimes\" timing end {phase} {outcome}'\n"
            );
            if !source.contains(&step) || source.contains("continue-on-error:") {
                return Err(format!(
                    "{phase} must retain {outcome} outcome and job failure"
                ));
            }
        }
    }
    if !workflow.contains("ATLAS_CI_TIMINGS_DIR:")
        || !workflow.contains("if: always()\n        run: cargo xtask ci timing-summary")
        || !workflow.contains("target/ci-timings.json")
        || !workflow.contains("target/cargo-timings/*.html")
        || !workflow.contains("target/linux-build-timings.sha256")
        || !workflow.contains("sha256sum \"${files[@]}\" > linux-build-timings.sha256")
        || !workflow.contains("if: always()\n        uses: actions/upload-artifact@v4")
    {
        return Err("timing summary, JSON and Cargo report must survive failure".into());
    }
    Ok(())
}

/// The saved value is this packed file, so its on-disk length bounds the actual cache payload.
/// Oversize entries simply aren't saved. They must never turn a cold run red.
pub fn size(name: &str, path: &Path) -> Result<(), String> {
    report(
        name,
        path,
        std::env::var_os("GITHUB_OUTPUT").as_deref().map(Path::new),
        std::env::var_os("GITHUB_STEP_SUMMARY")
            .as_deref()
            .map(Path::new),
    )
}

fn report(
    name: &str,
    path: &Path,
    output: Option<&Path>,
    summary: Option<&Path>,
) -> Result<(), String> {
    let (bytes, ceiling, save) = decision(name, path)?;
    println!("cache {name}: {bytes} bytes, ceiling {ceiling} MB; save={save}");
    if let Some(output) = output {
        writeln!(
            fs::OpenOptions::new()
                .append(true)
                .open(output)
                .map_err(|e| e.to_string())?,
            "save={save}"
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(summary) = summary.filter(|_| !save) {
        writeln!(
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(summary)
                .map_err(|e| e.to_string())?,
            "Cache `{name}` **not saved**: packed payload {bytes} bytes exceeds ceiling {ceiling} MB. The next run may be cold."
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn decision(name: &str, path: &Path) -> Result<(u64, u64, bool), String> {
    let b = budget(include_str!("../../../.github/cache-budget.toml"))?;
    let ceiling = b
        .entries
        .get(name)
        .ok_or_else(|| format!("undeclared cache: {name}"))?
        .ceiling_mb;
    let bytes = fs::metadata(path).map_err(|e| e.to_string())?.len();
    let save = fits(bytes, ceiling);
    Ok((bytes, ceiling, save))
}

fn fits(bytes: u64, ceiling_mb: u64) -> bool {
    bytes <= ceiling_mb * 1_000_000
}

fn pack(base: &Path, paths: &[PathBuf], destination: &Path) -> Result<(), String> {
    if paths.is_empty() {
        return Err("cannot pack an empty handoff".into());
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut tar = Command::new("tar")
        .arg("-cf")
        .arg("-")
        .arg("-C")
        .arg(base)
        .args(paths)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let compressed = Command::new("zstd")
        .args(["-T2", "-3", "-q", "-c"])
        .stdin(tar.stdout.take().ok_or("tar has no stdout")?)
        .stdout(File::create(destination).map_err(|e| e.to_string())?)
        .status()
        .map_err(|e| e.to_string());
    let archived = tar.wait().map_err(|e| e.to_string())?;
    if !archived.success() || !compressed?.success() {
        return Err("packing handoff failed".into());
    }
    println!(
        "handoff {}: {} bytes",
        destination.display(),
        fs::metadata(destination).map_err(|e| e.to_string())?.len()
    );
    Ok(())
}

fn library_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for dir in ["target/debug", "target/debug/deps"] {
        for entry in fs::read_dir(root.join(dir)).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            // No linked test/app executables, incremental objects or stale .rcgu.o files.
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("rlib" | "rmeta" | "so" | "dylib" | "d")
            ) {
                paths.push(path.strip_prefix(root).unwrap().to_path_buf());
            }
        }
    }
    for dir in [
        "target/debug/build",
        "target/debug/.fingerprint",
        "target/debug/ci-source-state",
    ] {
        if root.join(dir).exists() {
            paths.push(dir.into());
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn build(path: &Path) -> Result<(), String> {
    let root = tools::root();
    pack(&root, &library_paths(&root)?, path)
}

pub fn inputs(path: &Path) -> Result<(), String> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?);
    let pins = Pins::workspace()?;
    let cache = Cache::from_env()?;
    let mut paths = vec![
        cache.llvm(&pins.llvm, pins::host().ok_or("unknown LLVM host")?),
        cache.mandoc(&pins.mandoc),
        cache.ps4libdoc(),
        cache.sce_symbols(&pins.sce_symbols),
    ];
    paths.extend(pins.freebsd.iter().map(|tree| cache.freebsd(tree)));
    let paths = paths
        .iter()
        .map(|p| {
            p.strip_prefix(&home)
                .map(Path::to_path_buf)
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    pack(&home, &paths, path)
}

pub fn registry(path: &Path) -> Result<(), String> {
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME is not set")?);
    let paths: Vec<_> = [".cargo/registry", ".cargo/git"]
        .iter()
        .map(PathBuf::from)
        .filter(|p| home.join(p).exists())
        .collect();
    pack(&home, &paths, path)
}

pub fn tool_archive(path: &Path) -> Result<(), String> {
    let dir = tools::tools_dir();
    pack(
        dir.parent().ok_or("tools has no parent")?,
        &[".tools".into()],
        path,
    )
}

pub fn unpack(path: &Path, destination: &Path) -> Result<(), String> {
    // Only workflow-produced archives are accepted here. zstd runs on the Linux image.
    // Explicit decompression also supports local BSD tar.
    let mut decompressor = Command::new("zstd")
        .args(["-d", "-q", "-c"])
        .arg(path)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let extracted = Command::new("tar")
        .args(["-xf", "-", "-C"])
        .arg(destination)
        .stdin(decompressor.stdout.take().ok_or("zstd has no stdout")?)
        .status()
        .map_err(|e| e.to_string());
    let decompressed = decompressor.wait().map_err(|e| e.to_string())?;
    if !decompressed.success() || !extracted?.success() {
        return Err("unpacking handoff failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_testkit::temp::TempDir;

    #[test]
    fn ceilings_include_overlap_and_refuse_over_budget_or_undeclared_caches() {
        let source = include_str!("../../../.github/cache-budget.toml");
        let b = budget(source).unwrap();
        assert_eq!(
            b.entries
                .values()
                .map(|e| e.ceiling_mb * e.generations)
                .sum::<u64>(),
            1493
        );
        for (name, entry) in &b.entries {
            assert!(fits(entry.measured_bytes, entry.ceiling_mb), "{name}");
        }
        // Control: an oversized measured input allowance exceeds 8 GB.
        let restored = format!("{source}\n[entries.inputs-Linux]\nmeasured_bytes = 6000000000\nceiling_mb = 7500\ngenerations = 1\n");
        assert!(budget(&restored).err().unwrap().contains("8993 MB"));
        // Controls: the old Linux ceiling and one MB less than measured headroom are refused.
        for ceiling in [550, 733] {
            assert!(budget(&source.replacen(
                "ceiling_mb = 734",
                &format!("ceiling_mb = {ceiling}"),
                1
            ))
            .is_err());
        }
        assert!(
            budget(&source.replacen("measured_bytes = 587197312", "measured_bytes = 0", 1))
                .is_err()
        );
        assert!(budget(&source.replace("budget_mb = 8000", "budget_mb = 10000")).is_err());
        assert!(budget(&source.replacen("generations = 2", "generations = 1", 1)).is_err());
        assert!(size("undeclared", Path::new("unused")).is_err());
        assert!(size("inputs-Linux", Path::new("unused")).is_err());
        for retired in ["build-macOS", "inputs-macOS", "tools-macOS"] {
            assert!(size(retired, Path::new("unused")).is_err());
        }
        assert!(fits(734_000_000, 734));
        // Control: an entry one byte over its declaration is not saved.
        assert!(!fits(734_000_001, 734));
        let root = TempDir::new().unwrap();
        let path = root.join("payload");
        let payload = File::create(&path).unwrap();
        // Regression: the exact round-7 Linux payload is admitted, unlike the old ceiling.
        payload.set_len(587_197_312).unwrap();
        assert!(decision("build-Linux", &path).unwrap().2);
        assert!(!fits(587_197_312, 550));
        payload.set_len(734_000_000).unwrap();
        assert!(decision("build-Linux", &path).unwrap().2);
        // A real oversized packed payload is a successful decision to omit the save.
        payload.set_len(734_000_001).unwrap();
        assert!(!decision("build-Linux", &path).unwrap().2);
    }

    #[test]
    fn oversized_payload_reports_omission_and_reason_in_run_summary() {
        let root = TempDir::new().unwrap();
        let path = root.join("payload");
        let output = root.join("output");
        let summary = root.join("summary");
        let payload = File::create(&path).unwrap();
        File::create(&output).unwrap();
        fs::write(&summary, "Earlier step summary\n").unwrap();
        payload.set_len(734_000_001).unwrap();
        report("build-Linux", &path, Some(&output), Some(&summary)).unwrap();
        assert_eq!(fs::read_to_string(&output).unwrap(), "save=false\n");
        assert_eq!(fs::read_to_string(&summary).unwrap(), "Earlier step summary\nCache `build-Linux` **not saved**: packed payload 734000001 bytes exceeds ceiling 734 MB. The next run may be cold.\n");
        // Control: an admitted payload enables saving and adds no false omission report.
        let previous = fs::read(&summary).unwrap();
        payload.set_len(587_197_312).unwrap();
        report("build-Linux", &path, Some(&output), Some(&summary)).unwrap();
        assert_eq!(
            fs::read_to_string(&output).unwrap(),
            "save=false\nsave=true\n"
        );
        assert_eq!(fs::read(&summary).unwrap(), previous);
        // Control: without the summary destination there can be no omission report.
        fs::remove_file(&summary).unwrap();
        payload.set_len(734_000_001).unwrap();
        report("build-Linux", &path, None, None).unwrap();
        assert!(!summary.exists());
    }

    #[test]
    fn phase_measurements_require_all_boundaries_outcomes_and_reports() {
        let workflow = include_str!("../../../.github/workflows/test.yml");
        let setup = include_str!("../../../.github/actions/test-setup/action.yml");
        let restore = include_str!("../../../.github/actions/build-cache/action.yml");
        timing_wiring(workflow, setup, restore).unwrap();
        for needle in [
            "runner-packing",
            "test-inventory",
            "test-packing",
            "doc-inventory",
            "build-packing",
            "registry-packing",
            "ATLAS_CI_TIMINGS_DIR:",
            "timing-summary",
            "target/cargo-timings/*.html",
            "target/linux-build-timings.sha256",
            "sha256sum",
            "if: always()",
        ] {
            assert!(
                timing_wiring(&workflow.replace(needle, "removed"), setup, restore).is_err(),
                "{needle}"
            );
        }
        for needle in [
            "timing phase deps",
            "native-input-bootstrap",
            "input-packing",
            "orbdata-clone",
            "timing start tools",
            "timing end tools",
        ] {
            assert!(
                timing_wiring(workflow, &setup.replace(needle, "removed"), restore).is_err(),
                "{needle}"
            );
        }
        for needle in [
            "timing start cache-restore",
            "timing end cache-restore",
            "if: always()",
        ] {
            assert!(
                timing_wiring(workflow, setup, &restore.replace(needle, "removed")).is_err(),
                "{needle}"
            );
        }
        for (source, phase, start) in [
            (setup, "tools", "tools-start"),
            (restore, "cache-restore", "ancestors"),
        ] {
            for needle in [
                format!("if: always() && steps.{start}.outcome == 'success' && failure()"),
                format!("if: success() && steps.{start}.outcome == 'success'"),
                format!("timing end {phase} failure"),
                format!("timing end {phase} success"),
            ] {
                let changed = source.replace(&needle, "removed");
                let result = if phase == "tools" {
                    timing_wiring(workflow, &changed, restore)
                } else {
                    timing_wiring(workflow, setup, &changed)
                };
                assert!(result.is_err(), "{phase}: {needle}");
            }
            let masked =
                source.replace("shell: bash", "continue-on-error: true\n      shell: bash");
            let result = if phase == "tools" {
                timing_wiring(workflow, &masked, restore)
            } else {
                timing_wiring(workflow, setup, &masked)
            };
            assert!(result.is_err(), "{phase}: masked failure");
        }
    }

    #[test]
    fn handoff_integrity_wiring_rejects_missing_manifests_or_unverified_consumers() {
        let workflow = include_str!("../../../.github/workflows/test.yml");
        let runtime = include_str!("../../../.github/actions/test-runtime/action.yml");
        let setup = include_str!("../../../.github/actions/test-setup/action.yml");
        wiring(workflow, runtime, setup).unwrap();
        for artifact in [
            "linux-test-runner",
            "linux-test-inputs",
            "linux-doc-build",
            "linux-test-archive",
            "test-expected",
        ] {
            assert!(wiring(
                &workflow.replace(&format!("{artifact}.sha256"), "missing-manifest"),
                runtime,
                setup
            )
            .is_err());
        }
        for files in [
            "ci-tests.tar.zst",
            "ci-build-cache.tar.zst ci-registry.tar.zst",
            "nextest.json docs.json",
        ] {
            assert!(wiring(
                &workflow.replace(&format!("files: {files}"), "files: absent"),
                runtime,
                setup
            )
            .is_err());
        }
        assert!(wiring(
            workflow,
            &runtime.replace("download-verified", "download-unchecked"),
            setup
        )
        .is_err());
    }

    #[test]
    fn workflow_requires_same_run_handoffs_and_single_bounded_writers() {
        let workflow = include_str!("../../../.github/workflows/test.yml");
        let runtime = include_str!("../../../.github/actions/test-runtime/action.yml");
        let setup = include_str!("../../../.github/actions/test-setup/action.yml");
        check().unwrap();
        for artifact in ["linux-test-inputs", "linux-test-runner", "linux-doc-build"] {
            // Controls: each missing producer is refused before a cache can hide it.
            assert!(wiring(
                &workflow.replacen(&format!("name: {artifact}\n"), "name: missing\n", 1),
                runtime,
                setup
            )
            .is_err());
        }
        assert!(wiring(
            workflow,
            &format!("{runtime}\n    - uses: actions/cache/restore@v4"),
            setup
        )
        .is_err());
        assert!(wiring(
            &workflow.replace("needs: linux-build", "needs: macos-ghidra"),
            runtime,
            setup
        )
        .is_err());
        assert!(wiring(
            &format!("{workflow}\n      - uses: actions/cache/save@v4"),
            runtime,
            setup
        )
        .is_err());
        // Controls: extra input caching, absent retirement evidence, missing packing,
        // a second tools writer or an unguarded save are all refused.
        for changed_setup in [
            format!("{setup}\n    - uses: ./.github/actions/test-inputs"),
            format!("{setup}\n        entry: inputs-Linux"),
            setup.replace(
                "Cache inputs-Linux not saved or restored: retired",
                "Cache retired",
            ),
            setup.replace(">> \"$GITHUB_STEP_SUMMARY\"", ""),
            setup.replace(
                "ci pack-inputs target/ci-inputs.tar.zst",
                "ci pack-inputs missing.tar.zst",
            ),
            format!("{setup}\n    - uses: ./.github/actions/save-cache"),
            setup.replace(
                "- if: steps.tools.outputs.cache-hit != 'true'",
                "- if: success()",
            ),
        ] {
            assert_ne!(changed_setup, setup);
            assert!(wiring(workflow, runtime, &changed_setup).is_err());
        }
        // Each shape check must reject removal of the behavior it protects.
        for changed in [
            format!("{workflow}\n  macos-ui:\n    runs-on: macos-15\n"),
            workflow.replace("ubuntu-24.04", "macos-15"),
            workflow.replace("always() && ", ""),
            workflow.replace(
                "needs: [linux-build, linux-test, doc-tests]",
                "needs: [linux-build, linux-test]",
            ),
            workflow.replace("length == 3", "length == 2"),
            workflow.replace(
                "ci results linux-build linux-test doc-tests",
                "ci results linux-build linux-test",
            ),
            workflow.replace(
                "ci compare target/ci-expected target/ci-ran",
                "ci cache-budget",
            ),
            workflow.replace(
                "ci list-linux target/ci-expected",
                "ci list target/ci-expected",
            ),
            workflow.replace(
                "ci doc-list-linux target/ci-expected",
                "ci doc-list target/ci-expected",
            ),
            workflow.replace("if: inputs.control != 'skip-docs'", "if: true"),
            workflow.replace("          - skip-docs\n", ""),
            workflow.replace(
                "- if: success() && steps.setup.outputs.build-cache-hit != 'true'",
                "- if: success()",
            ),
        ] {
            assert_ne!(changed, workflow);
            assert!(wiring(&changed, runtime, setup).is_err());
        }
    }

    #[test]
    fn library_restore_requires_ancestor_output_before_lookup_and_cargo() {
        let workflow = include_str!("../../../.github/workflows/test.yml");
        let setup = include_str!("../../../.github/actions/test-setup/action.yml");
        let action = include_str!("../../../.github/actions/build-cache/action.yml");
        restore_wiring(workflow, setup, action).unwrap();
        // Controls: each removed link in the pre-Cargo lookup/restoration pipeline is red.
        for token in [
            "- id: ancestors\n",
            "CACHE_PREFIX: libs-v1-",
            "rustc --edition=2024 -D warnings xtask/restore-mtimes.rs",
            "\"$RUNNER_TEMP/atlas-restore-mtimes\" restore-keys \"$CACHE_PREFIX\"",
            "echo 'restore-keys<<ATLAS_CACHE_KEYS'",
            "cat \"$RUNNER_TEMP/atlas-cache-keys\"",
            "echo 'ATLAS_CACHE_KEYS'",
            ">> \"$GITHUB_OUTPUT\"",
            "-${{ github.sha }}",
            "restore-keys: ${{ steps.ancestors.outputs.restore-keys }}",
            "CACHE_KEY: ${{ steps.restore.outputs.cache-matched-key }}",
            "\"$RUNNER_TEMP/atlas-restore-mtimes\" restore \"$CACHE_KEY\"",
        ] {
            let changed = action.replace(token, "removed");
            assert_ne!(changed, action, "{token}");
            assert!(
                restore_wiring(workflow, setup, &changed).is_err(),
                "{token}"
            );
        }
        // The old dependency-only fallback must not replace the generated keys.
        let broad = action.replace(
            "restore-keys: ${{ steps.ancestors.outputs.restore-keys }}",
            "restore-keys: libs-v1-Linux-X64-deps-",
        );
        assert!(restore_wiring(workflow, setup, &broad).is_err());
        let reordered = action.replacen("  steps:\n", "  steps:\n    - id: restore\n", 1);
        assert!(restore_wiring(workflow, setup, &reordered).is_err());
        let cargo_first = format!("    run: cargo xtask ci cache-budget\n{setup}");
        assert!(restore_wiring(workflow, &cargo_first, action).is_err());
        assert!(restore_wiring(
            workflow,
            setup,
            &format!("{action}\nrun: cargo xtask ci restore-keys")
        )
        .is_err());
        assert!(restore_wiring(
            &workflow.replace("fetch-depth: 0", "fetch-depth: 1"),
            setup,
            action
        )
        .is_err());
    }

    #[test]
    fn library_handoff_keeps_build_inputs_and_drops_linked_tests() {
        let root = TempDir::new().unwrap();
        fs::create_dir_all(root.join("target/debug/deps")).unwrap();
        fs::create_dir_all(root.join("target/debug/.fingerprint")).unwrap();
        for name in [
            "libdomain.rlib",
            "libderive.dylib",
            "unit.rmeta",
            "suite",
            "old.rcgu.o",
        ] {
            fs::write(root.join("target/debug/deps").join(name), name).unwrap();
        }
        let paths = library_paths(&root).unwrap();
        assert!(paths.iter().any(|p| p.ends_with("libdomain.rlib")));
        assert!(paths.iter().any(|p| p.ends_with("libderive.dylib")));
        assert!(paths.iter().any(|p| p.ends_with("unit.rmeta")));
        assert!(paths.iter().any(|p| p.ends_with(".fingerprint")));
        // Controls: a linked test and an incremental object must not enter the cache.
        assert!(!paths
            .iter()
            .any(|p| p.ends_with("suite") || p.ends_with("old.rcgu.o")));
    }

    #[test]
    fn offline_doctests_reuse_handed_off_libraries_even_without_any_cache() {
        let root = TempDir::new().unwrap();
        fs::create_dir_all(root.join("dep")).unwrap();
        fs::write(root.join("Cargo.toml"), "[workspace]\n[package]\nname='handoff'\nversion='0.0.0'\nedition='2024'\n[lib]\npath='lib.rs'\n[dependencies]\ndep={path='dep'}\n").unwrap();
        fs::write(root.join("lib.rs"), "/// ```\n/// assert_eq!(handoff::answer(), 42);\n/// ```\npub fn answer() -> u8 { dep::answer() }\n").unwrap();
        fs::write(
            root.join("dep/Cargo.toml"),
            "[package]\nname='dep'\nversion='0.0.0'\nedition='2024'\n[lib]\npath='lib.rs'\n",
        )
        .unwrap();
        fs::write(root.join("dep/lib.rs"), "pub fn answer() -> u8 { 42 }\n").unwrap();
        fs::write(
            root.join(".gitignore"),
            "/target\nCargo.lock\n*.tar.zst\n/synthetic-inputs\n",
        )
        .unwrap();
        let git = |args: &[&str]| {
            let out = atlas_testkit::git::git()
                .current_dir(&root)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        let tree = git(&["write-tree"]);
        // commit-tree exercises provenance without running the host's commit hooks.
        let commit = git(&[
            "-c",
            "user.name=CI fixture",
            "-c",
            "user.email=ci@example.invalid",
            "commit-tree",
            &tree,
            "-m",
            "synthetic handoff",
        ]);
        git(&["update-ref", "HEAD", &commit]);
        let docs = || {
            let out = tools::command(tools::cargo())
                .current_dir(&root)
                .args(["test", "--doc", "--offline", "--message-format=json"])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let artifacts: Vec<_> = String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
                .filter(|v| v["reason"] == "compiler-artifact")
                .collect();
            assert!(!artifacts.is_empty());
            artifacts
        };
        assert!(docs().iter().any(|v| v["fresh"] == false));
        super::super::mtimes::record(&root, "synthetic-run").unwrap();
        let archive = root.join("libraries.tar.zst");
        pack(&root, &library_paths(&root).unwrap(), &archive).unwrap();
        // Simulate a fresh consumer with no Actions cache at all. Artifacts alone suffice.
        fs::remove_dir_all(root.join("target")).unwrap();
        unpack(&archive, &root).unwrap();
        // Just like doc-tests, normalize checkout times against the builder's provenance.
        // Tar timestamps may have lower precision than the original checkout's mtimes.
        super::super::mtimes::restore(&root, "synthetic-run").unwrap();
        assert!(docs().iter().all(|v| v["fresh"] == true));
        // Control: take a required library out of the handoff; Cargo must rebuild it.
        let dep = fs::read_dir(root.join("target/debug/deps"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("libdep-")
                    && p.extension().is_some_and(|s| s == "rlib")
            })
            .unwrap();
        fs::remove_file(dep).unwrap();
        assert!(docs().iter().any(|v| v["fresh"] == false));
        // The input handoff is independent of reusable cache files too, and preserves modes.
        let input = root.join("synthetic-inputs");
        fs::create_dir(&input).unwrap();
        fs::write(input.join("pin"), "invented pinned input").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(input.join("pin"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let inputs = root.join("inputs.tar.zst");
        pack(&root, &["synthetic-inputs".into()], &inputs).unwrap();
        fs::remove_dir_all(&input).unwrap();
        assert!(fs::read(input.join("pin")).is_err());
        unpack(&inputs, &root).unwrap();
        assert_eq!(
            fs::read_to_string(input.join("pin")).unwrap(),
            "invented pinned input"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(input.join("pin"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o755
            );
        }
    }
}
