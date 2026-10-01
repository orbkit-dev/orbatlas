// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11: atlas-cli's check, generate, manuals, libc-report and validate over a project made
//! from ps4-abi's committed data at b2e04c4 reproduce ps4-abi's outputs and verdicts (carried from
//! ps4-abi's probe-cli tests check_command.rs, validate_command.rs and usage.rs at f6c51e4). Each
//! command runs in the project, as ps4-abi's ran in its repository; each check has its control.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;
// decision-11's rename, which the reference's outputs are held to (atlas-testkit's, by its path:
// a front end's tests may not hold atlas-testkit).
#[path = "../../atlas-testkit/src/rename.rs"]
#[allow(dead_code)]
mod rename;
// decision-14's mask, which the reference's runs predate (atlas-testkit's, by its path).
#[path = "../../atlas-testkit/src/mask.rs"]
#[allow(dead_code)]
mod mask;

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

/// Every file under `dir` rewritten by `rename`: ps4-abi's files as orbatlas writes them
/// (decision-11).
fn rename_under(dir: &Path, rename: &dyn Fn(&str) -> String) {
    for entry in std::fs::read_dir(dir).expect("a directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rename_under(&path, rename);
        } else {
            let text = std::fs::read_to_string(&path).expect("text");
            std::fs::write(&path, rename(&text)).expect("written");
        }
    }
}

#[test]
fn generate_manuals_and_libc_report_reproduce_ps4_abis_files() {
    // The reference's outputs as orbatlas writes them: renamed, and nothing else.
    let s = support::Scratch::project("renamed");
    rename_under(&s.join("include"), &rename::renamed_output);
    rename_under(&s.join("man"), &rename::renamed_output);
    for line in [
        &["generate", "--check"][..],
        &["manuals", "--check"],
        &["libc-report", "--check"],
    ] {
        let o = cli(&s.0, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
    // What generate writes into an empty directory is the committed include/orbis renamed, file
    // by file.
    let p = support::project();
    let into = s.join("written");
    let o = cli(p, &["generate", "--out", into.to_str().unwrap()]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let committed = std::fs::read_dir(p.join("include/orbis")).expect("include/orbis");
    let mut n = 0;
    for f in committed.flatten() {
        let written = std::fs::read_to_string(into.join(f.file_name())).expect("written");
        let theirs = std::fs::read_to_string(f.path()).expect("committed");
        assert_eq!(
            written,
            rename::renamed_output(&theirs),
            "{:?}",
            f.file_name()
        );
        n += 1;
    }
    assert!(n > 40, "{n}");
    // Every header names atlas-cli, and still says what the measurement it read names.
    let random = std::fs::read_to_string(into.join("libSceRandom.h")).expect("a header");
    assert!(
        random.contains("GENERATED by atlas-cli generate"),
        "{random}"
    );
    assert!(!random.contains("ps4-abi generate"), "{random}");
    // The control: the committed header, not renamed, is not what generate writes.
    let theirs =
        std::fs::read_to_string(p.join("include/orbis/libSceRandom.h")).expect("committed");
    assert_ne!(random, theirs);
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
        &["measure", "--module", "m"],
        // ATL-11: in a project, the inputs are found, so the per-image flags are refused, and
        // --all is neither one library nor one image.
        &["measure", "--all", "--library", "l"],
        &["measure", "--all", "--image", "x"],
        &["measure", "--all", "--callers", "d"],
        &["measure", "--library", "l", "--other-image", "x"],
        &["measure", "--library", "l", "--kernel-arity-commit", "c"],
        &["measure", "--image", "x", "--library", "l", "--check"],
        &["measure", "--library", "l", "--check", "--stdout"],
        &["measure", "--all", "--stdout"],
        &["measure", "--all", "--firmware", "9.00"],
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
        &["measure", "--library", "l"],
        &["measure", "--all", "--check"],
    ] {
        let o = run(good);
        assert_eq!(Some(1), o.status.code(), "{good:?}: {}", err(&o));
        if good[0] == "measure" && good[1] != "--image" {
            assert!(
                err(&o).contains("is not a project"),
                "{good:?}: {}",
                err(&o)
            );
        }
    }
}

/// `ingest-klog`, `external-freebsd-man` and `external-ps4libdoc` (ATL-7.9): over a project made from
/// the reference, each `--check` passes against the reference's files renamed (decision-11), and
/// writing gives those files. The controls: the files as ps4-abi wrote them, and a planted file,
/// are stale.
#[test]
fn ingest_klog_and_the_external_commands_reproduce_ps4_abis_files_renamed() {
    let s = support::Scratch::project("external");
    // The runs as orbdata holds them, the user id masked (decision-14), and measured/hardware as
    // they give it.
    let masked = s.join("hardware-masked");
    let shas = mask::hardware(&s.join("hardware"), &masked, &|b| {
        use sha2::Digest;
        format!("{:x}", sha2::Sha256::digest(b))
    })
    .expect("masked");
    std::fs::remove_dir_all(s.join("hardware")).expect("removed");
    std::fs::rename(&masked, s.join("hardware")).expect("moved");
    rename_under(&s.join("measured/hardware"), &|t| mask::measured(t, &shas));
    let measured: &dyn Fn(&str) -> String = &rename::renamed;
    let output: &dyn Fn(&str) -> String = &rename::renamed_output;
    for (dir, line, rename) in [
        (
            "measured/hardware",
            &["ingest-klog", "--check"][..],
            measured,
        ),
        (
            "external/freebsd-man",
            &["external-freebsd-man", "--check"],
            output,
        ),
    ] {
        let o = cli(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?}, unrenamed: {}", err(&o));
        rename_under(&s.join(dir), rename);
        let o = cli(&s.0, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
        let planted = s.join(dir).join("planted.json");
        std::fs::write(&planted, "{}").expect("planted");
        let o = cli(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?}, planted: {}", err(&o));
        std::fs::remove_file(&planted).expect("removed");
    }
    // Written, ingest-klog gives the renamed files back unchanged.
    let before = std::fs::read_to_string(s.join("measured/hardware/libkernel.json")).expect("read");
    let o = cli(&s.0, &["ingest-klog"]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let after = std::fs::read_to_string(s.join("measured/hardware/libkernel.json")).expect("read");
    assert_eq!(before, after);
    assert!(after.contains("Generated by `atlas-cli ingest-klog`"));

    // external-ps4libdoc from the pinned clone, into a directory of its own.
    let out = s.join("ps4libdoc");
    let o = cli(
        &s.0,
        &["external-ps4libdoc", "--out", out.to_str().unwrap()],
    );
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let readme = std::fs::read_to_string(out.join("README.md")).expect("README.md");
    let theirs =
        std::fs::read_to_string(s.join("external/ps4libdoc/README.md")).expect("README.md");
    assert_eq!(readme, rename::renamed_output(&theirs));
    assert_ne!(readme, theirs);
    let o = cli(
        &s.0,
        &[
            "external-ps4libdoc",
            "--out",
            out.to_str().unwrap(),
            "--check",
        ],
    );
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    std::fs::write(out.join("README.md"), theirs).expect("ps4-abi's README");
    let o = cli(
        &s.0,
        &[
            "external-ps4libdoc",
            "--out",
            out.to_str().unwrap(),
            "--check",
        ],
    );
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(err(&o).contains("README.md: not what the transposition writes now"));
}

/// Every file below `dir` with its text, relative.
fn texts(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("a directory").flatten() {
        let path = entry.path();
        if path.is_dir() {
            texts(&path, root, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .expect("below")
                .display()
                .to_string();
            out.push((rel, std::fs::read_to_string(&path).unwrap_or_default()));
        }
    }
}

/// `resave` (ATL-9.3): over a project made from the reference, every names file, set and run
/// record is written again under orbatlas's schema name, its schema line the one change, and
/// check's verdict on each names file is what it was. The controls: a second resave changes
/// nothing, and a names file check refuses is not written.
#[test]
fn resave_renames_the_schemas_and_changes_nothing_else() {
    let s = support::Scratch::project("resave");
    let verdicts = |s: &support::Scratch| -> Vec<(Option<i32>, String)> {
        ["libSceIme", "libSceRandom", "libkernel"]
            .iter()
            .map(|lib| {
                let o = cli(
                    &s.0,
                    &[
                        "check",
                        &format!("names/{lib}.yaml"),
                        &format!("measured/{lib}.json"),
                    ],
                );
                (o.status.code(), out(&o))
            })
            .collect()
    };
    let before_verdicts = verdicts(&s);
    let mut before = Vec::new();
    for dir in ["names", "sets", "hardware"] {
        texts(&s.join(dir), &s.0, &mut before);
    }
    let o = cli(&s.0, &["resave"]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let mut changed = 0;
    for (rel, text) in &before {
        let now = std::fs::read_to_string(s.join(rel)).expect("read");
        let want = text
            .replace(
                "schema: \"ps4-abi-names/1\"",
                "schema: \"orbatlas-names/1\"",
            )
            .replace("schema ps4-abi-set/1", "schema orbatlas-set/1")
            .replace(
                "\"schema\": \"ps4-abi-hw-run/1\"",
                "\"schema\": \"orbatlas-hw-run/1\"",
            )
            .replace(
                "\"schema\": \"ps4-abi-hw-run/2\"",
                "\"schema\": \"orbatlas-hw-run-dir/1\"",
            );
        assert_eq!(want, now, "{rel}");
        changed += usize::from(now != *text);
        assert!(
            !now.contains("\"ps4-abi-") && !now.contains(" ps4-abi-set"),
            "{rel}"
        );
    }
    // 3 names files, 3 sets, 16 records.
    assert_eq!(22, changed, "{}", out(&o));
    assert_eq!(before_verdicts, verdicts(&s));
    // The controls.
    let o = cli(&s.0, &["resave"]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains("0 file(s) saved, 0 refused"),
        "{}",
        err(&o)
    );
    let names = s.join("names/libSceIme.yaml");
    let text = std::fs::read_to_string(&names).expect("read");
    let bad = text.replace("sceImeOpen", "sceImeopen").replace(
        "schema: \"orbatlas-names/1\"",
        "schema: \"ps4-abi-names/1\"",
    );
    std::fs::write(&names, &bad).expect("planted");
    let o = cli(&s.0, &["resave"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains("not saved names/libSceIme.yaml"),
        "{}",
        err(&o)
    );
    assert_eq!(bad, std::fs::read_to_string(&names).expect("read"));
}

/// `ingest-klog --cut-from` (decision-14) refuses `--check`, since it writes the klogs.
#[test]
fn cut_from_writes_and_so_refuses_check() {
    let o = cli(
        support::project(),
        &["ingest-klog", "--cut-from", "/nonexistent", "--check"],
    );
    assert_eq!(Some(2), o.status.code(), "{}", err(&o));
}

/// ATL-9.4: an outputs tree laid out as orbabi's (include/orbis, include/libc-report.md, man/,
/// site/) written from a project with `--out` is what the four `--check` lines, pointed at that
/// tree, call current; nothing is written into the project. The controls: a perturbed header, a
/// changed report, a changed page and a planted site file are each stale.
#[test]
fn an_orbabi_tree_is_checked_against_a_fresh_generation_from_the_project() {
    let p = support::project();
    let s = support::Scratch::new("orbabi");
    let tree = s.join("orbabi");
    let at = |rel: &str| tree.join(rel).to_str().expect("utf-8").to_owned();
    let include = at("include");
    let lines = |check: bool| {
        let mut lines: Vec<Vec<String>> = vec![
            vec!["generate".into(), "--out".into(), at("include/orbis")],
            vec![
                "libc-report".into(),
                "--out".into(),
                at("include/libc-report.md"),
            ],
            vec!["manuals".into(), "--out".into(), at("man")],
            vec![
                "site".into(),
                "--out".into(),
                at("site"),
                "--include".into(),
                include.clone(),
            ],
        ];
        if check {
            for l in &mut lines {
                l.push("--check".into());
            }
        }
        lines
    };
    let run = |line: &[String]| {
        let args: Vec<&str> = line.iter().map(String::as_str).collect();
        cli(p, &args)
    };
    // Before anything is written, every check fails: a check that cannot fail is no check.
    for line in lines(true) {
        let o = run(&line);
        assert_eq!(Some(1), o.status.code(), "{line:?} on nothing: {}", err(&o));
    }
    for line in lines(false) {
        let o = run(&line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
    assert!(!p.join("site").exists(), "site written into the project");
    for line in lines(true) {
        let o = run(&line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
    let stale = |line: &[String], why: &str| {
        let o = run(line);
        assert_eq!(Some(1), o.status.code(), "{line:?}: {}", err(&o));
        assert!(err(&o).contains(why), "{line:?}: {}", err(&o));
    };
    let checks = lines(true);
    // A header perturbed by one byte.
    let header = tree.join("include/orbis/libSceRandom.h");
    let text = std::fs::read_to_string(&header).expect("a header");
    std::fs::write(
        &header,
        text.replacen("_Static_assert", "_Static_assert ", 1),
    )
    .expect("w");
    stale(
        &checks[0],
        "libSceRandom.h: not what generate would write now",
    );
    std::fs::write(&header, &text).expect("restored");
    // The report changed.
    let report = tree.join("include/libc-report.md");
    let saved = std::fs::read(&report).expect("the report");
    std::fs::write(&report, b"changed\n").expect("w");
    stale(&checks[1], "not what libc-report would write now");
    std::fs::write(&report, &saved).expect("restored");
    // A manual page changed.
    let page = tree.join("man/man3/sceRandomGetRandomNumber.3");
    let saved = std::fs::read(&page).expect("a page");
    std::fs::write(&page, b"changed\n").expect("w");
    stale(&checks[2], "not what manuals would write now");
    std::fs::write(&page, &saved).expect("restored");
    // A file the site never writes.
    let planted = tree.join("site/planted.html");
    std::fs::write(&planted, b"x").expect("planted");
    stale(&checks[3], "planted.html: site writes no such file");
    std::fs::remove_file(&planted).expect("removed");
    // Restored, the tree is current again.
    for line in checks {
        let o = run(&line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
}
