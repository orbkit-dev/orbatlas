// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.65: a program started while another is being started can keep that one's pipes open, so
//! the application starts one at a time, and nowhere but through `program`.

use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

use atlas_external::program::Program;

/// Whether `run` has the answer of a short program while another is still being started.
fn beside(run: fn(&mut Command) -> io::Result<Output>) -> bool {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let (begun, done) = (dir.join("begun"), dir.join("done"));
    let slow = {
        let (begun, done) = (begun.clone(), done.clone());
        std::thread::spawn(move || {
            let mut slow = Command::new("true");
            // SAFETY: the child, a copy of a process whose other thread only looks for a file,
            // writes two files and sleeps.
            unsafe {
                slow.pre_exec(move || {
                    std::fs::write(&begun, "")?;
                    std::thread::sleep(Duration::from_secs(1));
                    std::fs::write(&done, "")
                });
            }
            assert!(slow.ended().expect("it starts").success());
        })
    };
    let since = Instant::now();
    while !begun.exists() {
        assert!(since.elapsed() < Duration::from_secs(60), "not begun");
        std::thread::sleep(Duration::from_millis(1));
    }
    let out = run(Command::new("echo").arg("synthetic")).expect("it runs");
    let beside = !done.exists();
    assert_eq!(out.stdout, b"synthetic\n");
    slow.join().expect("the slow one ends");
    beside
}

#[test]
fn a_program_is_started_once_the_one_being_started_is() {
    assert!(!beside(Command::answered));
    // Control: std's own does not wait for it.
    assert!(beside(Command::output));
}

/// The lines of `source`, its tests aside, that start a program by std's own calls.
fn by_std(source: &str) -> Vec<&str> {
    let mut lines = source.lines().peekable();
    let mut found = Vec::new();
    while let Some(line) = lines.next() {
        // A file's tests are its last module.
        let tests = |l: &&str| l.starts_with("mod ") && l.ends_with('{');
        if line == "#[cfg(test)]" && lines.peek().is_some_and(tests) {
            break;
        }
        let code = line.split("//").next().unwrap_or("");
        if [".spawn()", ".output()", ".status()"]
            .iter()
            .any(|call| code.contains(call))
        {
            found.push(line.trim());
        }
    }
    found
}

#[test]
fn the_application_starts_no_program_another_way() {
    fn sources(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if path.is_dir() && name != "tests" {
                sources(&path, found);
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let lines = by_std(&text).into_iter();
                found.extend(lines.map(|l| format!("{}: {l}", path.display())));
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap() {
        let dir = entry.unwrap().path();
        // Tests' own crates.
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        if !matches!(name.as_str(), "atlas-testkit" | "atlas-elftest") && dir.join("src").is_dir() {
            sources(&dir.join("src"), &mut found);
        }
    }
    // The one place, and the status of an answer over http.
    found.retain(|l| !l.contains("/program.rs: self.spawn()") && !l.contains("response.status()"));
    assert!(found.is_empty(), "{found:#?}");
    // Control: a call of std's is found, a test's own is not.
    let source = "fn f() {\n    c.output()\n}\n#[cfg(test)]\nmod tests {\n    c.spawn()\n}\n";
    assert_eq!(by_std(source), ["c.output()"]);
}

/// atl-107.75: a program that does not end is killed at its limit, and one that closed its output
/// and goes on too. The control: one that ends in time gives its whole answer.
#[test]
fn a_program_past_its_limit_is_ended() {
    let sh = |script: &str, limit| {
        Command::new("sh")
            .args(["-c", script])
            .answered_within(limit)
    };
    for script in ["exec sleep 60", "exec sleep 60 >&- 2>&-"] {
        let since = Instant::now();
        let late = sh(script, Duration::from_millis(200)).expect_err("too late");
        assert_eq!(io::ErrorKind::TimedOut, late.kind());
        assert!(since.elapsed() < Duration::from_secs(30), "{script}");
    }
    let long =
        "i=0; while [ $i -lt 20000 ]; do echo synthetic; i=$((i+1)); done; echo e >&2; exit 3";
    let out = sh(long, Duration::from_secs(60)).expect("in time");
    assert_eq!((20000 * 10, Some(3)), (out.stdout.len(), out.status.code()));
    assert_eq!(b"e\n", out.stderr.as_slice());
}
