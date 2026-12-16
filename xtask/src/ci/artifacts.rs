//! Same-run artifact integrity and bounded transport/extraction retries, including the runner.
//! std-only so the checked-out helper can verify the downloaded runner before executing it.
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

fn status(cmd: &mut Command) -> Result<(), String> {
    let status = cmd.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?}: {status}"))
    }
}

fn digest(path: &Path) -> Result<String, String> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut cmd = Command::new("shasum");
        cmd.args(["-a", "256"]);
        cmd
    } else {
        Command::new("sha256sum")
    };
    let out = cmd.arg(path).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "sha256 {}: {}",
            path.display(),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let text = String::from_utf8(out.stdout).map_err(|e| e.to_string())?;
    text.split_whitespace()
        .next()
        .map(str::to_owned)
        .ok_or("missing sha256".into())
}

fn filename(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains(['/', '\\', '\n', '\r', ' ']) || matches!(name, "." | "..")
    {
        return Err(format!("artifact requires a plain filename: {name:?}"));
    }
    Ok(())
}

pub fn manifest(path: &Path, files: &[String]) -> Result<(), String> {
    if files.is_empty() {
        return Err("manifest requires files".into());
    }
    let mut text = String::new();
    for file in files {
        let path = Path::new(file);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("invalid filename")?;
        filename(name)?;
        text.push_str(&format!("{}  {name}\n", digest(path)?));
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

fn verify(dir: &Path, artifact: &str, files: &[String]) -> Result<String, String> {
    let manifest = fs::read_to_string(dir.join(format!("{artifact}.sha256")))
        .map_err(|e| format!("{artifact} manifest: {e}"))?;
    let mut report = String::new();
    let mut valid = true;
    for file in files {
        filename(file)?;
        let expected = manifest
            .lines()
            .find_map(|line| {
                let (hash, name) = line.split_once("  ")?;
                (name == file).then_some(hash)
            })
            .ok_or_else(|| format!("{artifact}: manifest omits {file}"))?;
        let actual = digest(&dir.join(file))?;
        report.push_str(&format!(
            "{file}: expected sha256={expected}, actual sha256={actual}; "
        ));
        valid &= expected.len() == 64 && expected == actual;
    }
    if valid {
        Ok(report)
    } else {
        Err(format!("{artifact}: {report}"))
    }
}

fn retry(mut attempt: impl FnMut(usize) -> Result<(), String>) -> Result<(), String> {
    let mut failures = Vec::new();
    for n in 1..=3 {
        match attempt(n) {
            Ok(()) => return Ok(()),
            Err(e) => {
                eprintln!("artifact attempt {n}/3: {e}");
                failures.push(format!("attempt {n}: {e}"));
            }
        }
    }
    Err(format!(
        "artifact failed after 3 attempts:\n{}",
        failures.join("\n")
    ))
}

fn receive(
    dir: &Path,
    artifact: &str,
    files: &[String],
    mut fetch: impl FnMut(usize, &Path) -> Result<(), String>,
    mut extract: impl FnMut(&Path) -> Result<(), String>,
) -> Result<(), String> {
    retry(|n| {
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        fetch(n, dir).map_err(|e| format!("{artifact}: download: {e}"))?;
        let digests = verify(dir, artifact, files)?;
        extract(dir).map_err(|e| format!("{artifact}: extraction: {e}; {digests}"))?;
        println!("artifact {artifact} verified on attempt {n}: {digests}");
        Ok(())
    })
}

fn extract_tar(path: &Path, destination: &Path) -> Result<(), String> {
    if path.extension().is_none_or(|ext| ext != "zst") {
        return status(
            Command::new("tar")
                .arg("-xf")
                .arg(path)
                .arg("-C")
                .arg(destination),
        );
    }
    // Explicit decompression works on GNU and BSD tar; both children must succeed.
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
        return Err(format!(
            "unpacking {} failed (zstd: {decompressed})",
            path.display()
        ));
    }
    Ok(())
}

pub fn download(artifact: &str, destination: &Path, files: &[String]) -> Result<(), String> {
    filename(artifact)?;
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    let destination = if destination == Path::new("home") {
        home.as_deref().ok_or("HOME missing")?
    } else {
        destination
    };
    if files.is_empty() {
        return Err("artifact requires files".into());
    }
    for file in files {
        filename(file)?;
    }
    let run = std::env::var("GITHUB_RUN_ID").map_err(|e| e.to_string())?;
    let repo = std::env::var("GITHUB_REPOSITORY").map_err(|e| e.to_string())?;
    let dir = std::env::current_dir()
        .map_err(|e| e.to_string())?
        .join("target/ci-download")
        .join(artifact);
    receive(
        &dir,
        artifact,
        files,
        |_, dir| {
            status(
                Command::new("gh")
                    .args([
                        "run", "download", &run, "--repo", &repo, "--name", artifact, "--dir",
                    ])
                    .arg(dir),
            )
        },
        |dir| {
            for file in files {
                let path = dir.join(file);
                if artifact == "linux-test-archive" {
                    // nextest owns its format and verifies/extracts it before test execution.
                    let out = Command::new(".tools/bin/cargo-nextest")
                        .args(["nextest", "list", "--archive-file"])
                        .arg(&path)
                        .args([
                            "--extract-to",
                            ".",
                            "--extract-overwrite",
                            "--message-format",
                            "json",
                        ])
                        .stdout(Stdio::null())
                        .status()
                        .map_err(|e| e.to_string())?;
                    if !out.success() {
                        return Err(format!("nextest extraction: {out}"));
                    }
                } else if file.ends_with(".tar.zst") {
                    let destination = if file == "ci-registry.tar.zst" {
                        home.as_deref().ok_or("HOME missing")?
                    } else {
                        destination
                    };
                    extract_tar(&path, destination)?;
                } else if file.ends_with(".tar") {
                    extract_tar(&path, destination)?;
                } else {
                    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
                    fs::copy(path, destination.join(file)).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        },
    )
}

pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [verb, path, files @ ..] if verb == "manifest" => manifest(Path::new(path), files),
        [verb, name, destination, files @ ..] if verb == "download" => download(name, Path::new(destination), files),
        _ => Err("usage: artifact manifest <manifest> <files>... | download <artifact> <destination> <filenames>...".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_testkit::temp::TempDir;

    #[test]
    fn truncated_archive_refetches_and_intact_control_downloads_once() {
        let f = TempDir::new().unwrap();
        fs::write(f.join("input"), "synthetic payload").unwrap();
        status(
            Command::new("tar")
                .arg("-cf")
                .arg(f.join("payload.tar"))
                .arg("-C")
                .arg(&*f)
                .arg("input"),
        )
        .unwrap();
        status(
            Command::new("zstd")
                .args(["-q", "--force"])
                .arg(f.join("payload.tar")),
        )
        .unwrap();
        manifest(
            &f.join("fixture.sha256"),
            &[f.join("payload.tar.zst").display().to_string()],
        )
        .unwrap();
        let bytes = fs::read(f.join("payload.tar.zst")).unwrap();
        for truncated in [false, true] {
            let mut calls = 0;
            let dest = f.join(if truncated { "retry" } else { "once" });
            fs::create_dir(&dest).unwrap();
            receive(
                &f.join("download"),
                "fixture",
                &["payload.tar.zst".into()],
                |n, dir| {
                    calls += 1;
                    fs::copy(f.join("fixture.sha256"), dir.join("fixture.sha256")).unwrap();
                    fs::write(
                        dir.join("payload.tar.zst"),
                        if truncated && n == 1 {
                            &bytes[..bytes.len() / 2]
                        } else {
                            &bytes
                        },
                    )
                    .unwrap();
                    Ok(())
                },
                |dir| extract_tar(&dir.join("payload.tar.zst"), &dest),
            )
            .unwrap();
            assert_eq!(calls, if truncated { 2 } else { 1 });
            assert_eq!(
                fs::read_to_string(dest.join("input")).unwrap(),
                "synthetic payload"
            );
        }
    }

    #[test]
    fn a_matching_digest_with_failed_extraction_refetches_the_archive() {
        let f = TempDir::new().unwrap();
        fs::write(f.join("input"), "synthetic payload").unwrap();
        status(
            Command::new("tar")
                .arg("-cf")
                .arg(f.join("payload.tar"))
                .arg("-C")
                .arg(&*f)
                .arg("input"),
        )
        .unwrap();
        let good = fs::read(f.join("payload.tar")).unwrap();
        let destination = f.join("extracted");
        fs::create_dir(&destination).unwrap();
        let mut calls = 0;
        receive(
            &f.join("download"),
            "fixture",
            &["payload.tar".into()],
            |n, dir| {
                calls += 1;
                fs::write(
                    dir.join("payload.tar"),
                    if n == 1 {
                        b"invalid tar".as_slice()
                    } else {
                        &good
                    },
                )
                .unwrap();
                // Correct digest deliberately reaches extraction; the error must still trigger refetch.
                manifest(
                    &dir.join("fixture.sha256"),
                    &[dir.join("payload.tar").display().to_string()],
                )
            },
            |dir| extract_tar(&dir.join("payload.tar"), &destination),
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(
            fs::read_to_string(destination.join("input")).unwrap(),
            "synthetic payload"
        );
    }

    #[test]
    fn persistent_mismatch_is_bounded_and_reports_names_and_both_digests() {
        let f = TempDir::new().unwrap();
        fs::write(f.join("payload"), "expected").unwrap();
        let expected = digest(&f.join("payload")).unwrap();
        manifest(
            &f.join("fixture.sha256"),
            &[f.join("payload").display().to_string()],
        )
        .unwrap();
        let mut calls = 0;
        let err = receive(
            &f.join("download"),
            "fixture",
            &["payload".into()],
            |_, dir| {
                calls += 1;
                fs::copy(f.join("fixture.sha256"), dir.join("fixture.sha256")).unwrap();
                fs::write(dir.join("payload"), "corrupt").unwrap();
                Ok(())
            },
            |_| panic!("mismatch must never reach extraction"),
        )
        .unwrap_err();
        assert_eq!(calls, 3);
        assert!(err.contains("after 3 attempts"));
        assert!(err.contains(&format!(
            "payload: expected sha256={expected}, actual sha256={}",
            digest(&f.join("download/payload")).unwrap()
        )));
    }

    #[test]
    fn extraction_and_download_failures_refetch_but_persistent_extraction_stays_red() {
        let f = TempDir::new().unwrap();
        fs::write(f.join("payload"), "synthetic").unwrap();
        manifest(
            &f.join("fixture.sha256"),
            &[f.join("payload").display().to_string()],
        )
        .unwrap();
        for persistent in [false, true] {
            let calls = std::cell::Cell::new(0);
            let result = receive(
                &f.join("download"),
                "fixture",
                &["payload".into()],
                |n, dir| {
                    calls.set(calls.get() + 1);
                    if n == 1 {
                        return Err("transport unavailable".into());
                    }
                    fs::copy(f.join("fixture.sha256"), dir.join("fixture.sha256")).unwrap();
                    fs::copy(f.join("payload"), dir.join("payload")).unwrap();
                    Ok(())
                },
                |_| {
                    if persistent || calls.get() == 2 {
                        Err("synthetic extraction failure".into())
                    } else {
                        Ok(())
                    }
                },
            );
            // Control: a recovered extraction succeeds; exhausted failures retain digest evidence.
            if persistent {
                let e = result.unwrap_err();
                assert!(e.contains("extraction failure"));
                assert!(e.contains("actual sha256="));
            } else {
                result.unwrap();
            }
        }
    }
}
