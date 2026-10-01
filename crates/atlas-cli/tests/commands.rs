// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11: atlas-cli's check, generate, manuals, libc-report and validate over a project made
//! from ps4-abi's committed data at b2e04c4 reproduce ps4-abi's outputs and verdicts (carried from
//! ps4-abi's probe-cli tests check_command.rs, validate_command.rs and usage.rs at f6c51e4). Each
//! command runs in the project, as ps4-abi's ran in its repository; each check has its control.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::process::{Command, Output};

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
        .args(args)
        .current_dir(dir)
        .env_remove("ORBATLAS_STORE")
        .output()
        .expect("the binary runs")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn check_exits_zero_on_the_committed_pair_and_one_on_a_planted_contradiction() {
    let p = support::project();
    let ok = cli(
        p,
        &["check", "names/libSceIme.yaml", "measured/libSceIme.json"],
    );
    assert_eq!(Some(0), ok.status.code(), "{}", err(&ok));
    // ps4-abi ABI-97, option D: sceImeOpen's (void *) waits for exact arity, listed, exit 0.
    assert!(
        out(&ok).contains(
            "functions.sceImeOpen.params: pending: waiting for exact arity: no-arity-ceiling"
        ),
        "{}",
        out(&ok)
    );
    assert!(out(&ok).contains("pending, declared sceFoo() until measured"));
    // What check reads beside the measured file: the corpora and the console's run.
    assert!(
        out(&ok).contains("measured/callers/"),
        "the corpora are read: {}",
        out(&ok)
    );

    let s = support::Scratch::new("check");
    std::fs::create_dir_all(&s.0).expect("a scratch directory");
    let text = std::fs::read_to_string(p.join("names/libSceIme.yaml")).expect("the names file");
    let bad = s.join("misspelled.yaml");
    std::fs::write(&bad, text.replace("sceImeOpen", "sceImeopen")).expect("write");
    let m = p.join("measured/libSceIme.json");
    let done = cli(p, &["check", bad.to_str().unwrap(), m.to_str().unwrap()]);
    assert_eq!(Some(1), done.status.code(), "{}", out(&done));
    assert!(err(&done).contains("not-measured"), "{}", err(&done));

    // sceImeGetPanelSize's third parameter gone: two where the floor is three.
    let third: Vec<&str> = text.lines().filter(|l| l.contains("classes[2]")).collect();
    assert_eq!(1, third.len());
    let fewer = s.join("fewer.yaml");
    std::fs::write(&fewer, text.replace(&format!("{}\n", third[0]), "")).expect("write");
    let done = cli(p, &["check", fewer.to_str().unwrap(), m.to_str().unwrap()]);
    assert_eq!(Some(1), done.status.code());
    assert!(
        err(&done).contains("fewer-than-the-floor"),
        "{}",
        err(&done)
    );
}

#[test]
fn every_committed_names_and_annotations_file_is_consistent() {
    let p = support::project();
    for lib in ["libSceIme", "libSceRandom", "libkernel"] {
        let names = format!("names/{lib}.yaml");
        let measured = format!("measured/{lib}.json");
        let o = cli(p, &["check", &names, &measured]);
        assert_eq!(Some(0), o.status.code(), "{lib}: {}", err(&o));
        assert!(out(&o).contains("consistent with"), "{lib}: {}", out(&o));
    }
    // b2e04c4 holds no annotations file: one written here, for libSceRandom's image at 11.00, is
    // held to measured/libSceRandom.json, found beside annotations/ (ps4-abi decision-38).
    let s = support::Scratch::project("annotations");
    let m: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(s.join("measured/libSceRandom.json")).expect("measured"),
    )
    .expect("JSON");
    let file = |sha: &str| {
        format!(
            "schema: \"ps4-abi-annotations/1\"\nlibrary: \"libSceRandom\"\nimage: {}\n",
            serde_json::json!({"path": m["image"]["source_path"], "sha256": sha})
        )
    };
    let path = s.join("annotations/ps4/11.00/libSceRandom.yaml");
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    std::fs::write(
        &path,
        file(m["image"]["sha256"].as_str().expect("a sha256")),
    )
    .expect("write");
    let rel = "annotations/ps4/11.00/libSceRandom.yaml";
    let o = cli(&s.0, &["check", rel]);
    assert_eq!(Some(0), o.status.code(), "{}{}", out(&o), err(&o));
    assert!(
        out(&o).contains("consistent with") && out(&o).contains("measured/libSceRandom.json"),
        "{}",
        out(&o)
    );
    // The controls: another image's sha256, and a firmware nothing measured, are refused.
    std::fs::write(&path, file(&"0".repeat(64))).expect("write");
    let o = cli(&s.0, &["check", rel]);
    assert_eq!(Some(1), o.status.code(), "{}", out(&o));
    let lost = s.join("annotations/ps4/0.01/libSceRandom.yaml");
    std::fs::create_dir_all(lost.parent().unwrap()).expect("mkdir");
    std::fs::copy(&path, &lost).expect("copied");
    let o = cli(&s.0, &["check", "annotations/ps4/0.01/libSceRandom.yaml"]);
    assert_eq!(Some(1), o.status.code(), "{}", out(&o));
    assert!(
        err(&o).contains("no measurement of libSceRandom at ps4 0.01"),
        "{}",
        err(&o)
    );
}

#[test]
fn generate_manuals_and_libc_report_reproduce_ps4_abis_files() {
    let p = support::project();
    for line in [
        &["generate", "--check"][..],
        &["manuals", "--check"],
        &["libc-report", "--check"],
    ] {
        let o = cli(p, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
    // What generate writes into an empty directory is the committed include/orbis, file by file.
    let s = support::Scratch::new("generate");
    let into = s.join("include");
    let o = cli(p, &["generate", "--out", into.to_str().unwrap()]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let committed = std::fs::read_dir(p.join("include/orbis")).expect("include/orbis");
    let mut n = 0;
    for f in committed.flatten() {
        let written = std::fs::read(into.join(f.file_name())).expect("written");
        assert_eq!(written, std::fs::read(f.path()).expect("committed"));
        n += 1;
    }
    assert!(n > 40, "{n}");
    // Every header keeps what ps4-abi wrote in it: renaming is the owner's decision.
    let random = std::fs::read_to_string(into.join("libSceRandom.h")).expect("a header");
    assert!(random.contains("GENERATED by ps4-abi generate"), "{random}");
}

#[test]
fn control_a_changed_names_file_or_a_stale_header_is_reported() {
    let s = support::Scratch::project("stale");
    let names = s.join("names/libSceRandom.yaml");
    let text = std::fs::read_to_string(&names).expect("the names file");
    let renamed = text.replacen(r#""name": "buf""#, r#""name": "bytes""#, 1);
    assert_ne!(renamed, text);
    std::fs::write(&names, renamed).expect("written");
    let o = cli(&s.0, &["generate", "--check"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains("libSceRandom.h: not what generate would write now"),
        "{}",
        err(&o)
    );
    // A file generate never writes, beside the headers, is stale too.
    std::fs::write(&names, text).expect("restored");
    std::fs::write(s.join("include/orbis/planted.h"), "x").expect("planted");
    let o = cli(&s.0, &["generate", "--check"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(err(&o).contains("planted.h: generate writes no such file"));
    // And a manual page changed by hand.
    std::fs::remove_file(s.join("include/orbis/planted.h")).expect("removed");
    let page = s.join("man/man3/sceRandomGetRandomNumber.3");
    std::fs::write(&page, "changed\n").expect("changed");
    let o = cli(&s.0, &["manuals", "--check"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(err(&o).contains("sceRandomGetRandomNumber.3: not what manuals would write now"));
}

#[test]
fn validate_accepts_every_measured_file_and_rejects_a_planted_fault() {
    let p = support::project();
    let mut files: Vec<String> = std::fs::read_dir(p.join("measured"))
        .expect("measured/")
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|e| e == "json"))
        .map(|f| format!("measured/{}", f.file_name().unwrap().to_string_lossy()))
        .collect();
    files.sort();
    assert!(files.len() > 20);
    let mut args = vec!["validate", "--measured"];
    args.extend(files.iter().map(String::as_str));
    let o = cli(p, &args);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    // The control: the schema changed in one file.
    let s = support::Scratch::new("validate");
    std::fs::create_dir_all(&s.0).expect("mkdir");
    let bad = s.join("libSceRandom.json");
    let text = std::fs::read_to_string(p.join("measured/libSceRandom.json")).expect("read");
    std::fs::write(&bad, text.replace("\"ps4-abi/4\"", "\"ps4-abi/0\"")).expect("write");
    let o = cli(p, &["validate", "--measured", bad.to_str().unwrap()]);
    assert_eq!(Some(1), o.status.code(), "{}", out(&o));
    assert!(err(&o).contains("1 file(s) rejected"), "{}", err(&o));
}

/// Every subcommand exits 2 on a flag it does not take, a flag given twice, or two flags that
/// contradict each other, and so does an unknown subcommand. The control: each line without its
/// fault is not a usage error.
#[test]
fn a_malformed_line_exits_two_and_the_same_line_without_the_fault_does_not() {
    let s = support::Scratch::new("usage");
    std::fs::create_dir_all(s.join("home")).expect("a home");
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_atlas-cli"))
            .args(args)
            .current_dir(&s.0)
            .env("HOME", s.join("home"))
            .env_remove("ORBATLAS_STORE")
            .output()
            .expect("the binary runs")
    };
    for bad in [
        &[][..],
        &["nosuch"],
        &["check", "a.yaml", "b.json", "--nope"],
        &["check", "a.yaml", "b.json", "--no-corpora", "--corpus", "c"],
        &["generate", "--out", "a", "--out", "b"],
        &[
            "measure",
            "--image",
            "x",
            "--library",
            "l",
            "--out",
            "o",
            "--stdout",
        ],
        &["measure", "--library", "l"],
        &[
            "measure",
            "--image",
            "x",
            "--library",
            "l",
            "--callers",
            "d",
        ],
        &[
            "measure",
            "--image",
            "x",
            "--library",
            "l",
            "--import-return",
            "one",
        ],
        &["store", "nosuch"],
        &["store", "list", "extra"],
        &["validate"],
    ] {
        let o = run(bad);
        assert_eq!(Some(2), o.status.code(), "{bad:?}: {}", err(&o));
        assert!(err(&o).contains("usage:"), "{bad:?}");
    }
    for good in [
        &["check", "a.yaml", "b.json"][..],
        &[
            "measure",
            "--image",
            "nosuch.sprx",
            "--library",
            "l",
            "--stdout",
        ],
        &["validate", "nosuch.json"],
    ] {
        let o = run(good);
        assert_eq!(Some(1), o.status.code(), "{good:?}: {}", err(&o));
    }
}
