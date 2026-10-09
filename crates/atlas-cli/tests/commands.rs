// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11: atlas-cli's check, generate, manuals, libc-report and validate over the project the
//! reference data commits (orbdata, ATL-9.6) give the recorded outputs and ps4-abi's verdicts (carried from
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

/// ATL-54 AC7: an entry marked ready that the header declares with unspecified arguments is a
/// fault, exit 1; what a ready entry still misses is listed, exit 0. The control is the committed
/// libkernel, whose ready entries are declared and miss something still.
#[test]
fn check_fails_ready_on_an_unspecified_declaration_and_lists_what_ready_still_misses() {
    let p = support::project();
    let o = cli(
        p,
        &["check", "names/libkernel.yaml", "measured/libkernel.json"],
    );
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    assert!(
        out(&o).contains(".ready: ready-but-missing: "),
        "{}",
        out(&o)
    );
    assert!(!err(&o).contains("ready-but-unspecified"), "{}", err(&o));

    let s = support::Scratch::new("ready-unspecified");
    std::fs::create_dir_all(&s.0).expect("a scratch directory");
    let text = std::fs::read_to_string(p.join("names/libSceIme.yaml")).expect("the names file");
    let close = "- function: \"sceImeClose\"\n";
    assert!(text.contains(close));
    let marked = s.join("ready.yaml");
    std::fs::write(
        &marked,
        text.replace(close, &format!("{close}  ready: true\n")),
    )
    .expect("write");
    let m = p.join("measured/libSceIme.json");
    let done = cli(p, &["check", marked.to_str().unwrap(), m.to_str().unwrap()]);
    assert_eq!(Some(1), done.status.code(), "{}", out(&done));
    assert!(
        err(&done).contains("functions.sceImeClose.ready: ready-but-unspecified: "),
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
    // The reference holds no annotations file: one written here, for libSceRandom's image at 11.00, is
    // held to measured/libSceRandom.json, found beside annotations/ (ps4-abi decision-38).
    let s = support::Scratch::project("annotations");
    let m: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(s.join("measured/libSceRandom.json")).expect("measured"),
    )
    .expect("JSON");
    let file = |sha: &str| {
        format!(
            "schema: \"orbatlas-annotations/1\"\nlibrary: \"libSceRandom\"\nimage: {}\n",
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

/// The sha256 of every output atlas-generate's tests hold the generator to, by path
/// (atlas-generate's tests/recorded/outputs.sha256: include/, man/ and the site from the reference).
fn recorded() -> std::collections::BTreeMap<String, String> {
    include_str!("../../atlas-generate/tests/recorded/outputs.sha256")
        .lines()
        .map(|l| {
            let (sha, path) = l.split_once("  ").expect("sha256  path");
            (path.to_string(), sha.to_string())
        })
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

/// The libraries of [`small`]'s project: each has a names file in the reference.
const SMALL: &[&str] = &["libSceIme", "libSceRandom"];

/// A project of the reference's cut to [`SMALL`] (ATL-26): measured/, its corpora and hardware
/// files and names/ of those libraries only, the rest of the reference whole. A test of how a
/// `--check` finds a stale output needs a project, not the whole of the data, and generates from
/// this one in a second instead of minutes; that the whole reference gives the recorded outputs is
/// `generate_manuals_and_libc_report_write_the_recorded_outputs`'s to hold.
fn small(name: &str) -> support::Scratch {
    let s = support::Scratch::project(name);
    let kept = |file: &Path| {
        let stem = file.file_stem().and_then(|f| f.to_str()).unwrap_or("");
        SMALL.contains(&stem) || !(file.extension().is_some_and(|e| e == "json" || e == "yaml"))
    };
    let mut pending = vec![s.join("measured"), s.join("names")];
    while let Some(dir) = pending.pop() {
        for f in std::fs::read_dir(&dir).expect("a directory").flatten() {
            let path = f.path();
            if path.is_dir() {
                pending.push(path);
            } else if !kept(&path) {
                std::fs::remove_file(&path).expect("removed");
            }
        }
    }
    s
}

/// The control of [`small`]: its project generates the headers of [`SMALL`] and nothing of another
/// library, where the whole reference's has more.
#[test]
fn a_small_project_generates_its_libraries_only() {
    let headers = |dir: &Path| -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(dir)
            .expect("written")
            .flatten()
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                n.ends_with(".h")
                    && !n.ends_with(".names.h")
                    && n != "types.h"
                    && n != "kernel_error.h"
            })
            .collect();
        out.sort();
        out
    };
    let s = small("small");
    let into = s.join("written");
    let o = cli(&s.0, &["generate", "--out", into.to_str().unwrap()]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    assert_eq!(headers(&into), ["libSceIme.h", "libSceRandom.h"]);
    let whole = recorded()
        .keys()
        .filter(|p| p.starts_with("include/orbis/lib") && !p.ends_with(".names.h"))
        .count();
    assert!(whole > 10, "{whole}");
}

/// `generate`, `manuals` and `libc-report` run in `dir`, writing the outputs into the project.
fn write_outputs(dir: &Path) {
    for line in [&["generate"][..], &["manuals"], &["libc-report"]] {
        let o = cli(dir, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
}

/// In a project the reference commits, which holds no outputs (they are orbabi's), `generate`,
/// `manuals` and `libc-report` write include/ and man/, each file what atlas-generate's tests
/// recorded, and each `--check` then passes. The control: before they are written, each check
/// fails.
#[test]
fn generate_manuals_and_libc_report_write_the_recorded_outputs() {
    let s = support::Scratch::project("outputs");
    assert!(!s.join("include").exists() && !s.join("man").exists());
    let checks = [
        &["generate", "--check"][..],
        &["manuals", "--check"],
        &["libc-report", "--check"],
    ];
    for line in checks {
        let o = cli(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?} on nothing: {}", err(&o));
    }
    write_outputs(&s.0);
    for line in checks {
        let o = cli(&s.0, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
    let recorded = recorded();
    let mut n = 0;
    for (path, sha) in recorded
        .iter()
        .filter(|(p, _)| p.starts_with("include/") || p.starts_with("man/"))
    {
        let bytes = std::fs::read(s.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(*sha, sha256(&bytes), "{path} is not the recorded one");
        n += 1;
    }
    assert!(n > 160, "{n}");
    // Every header says what it was generated from: the project, which no git holds here, and the
    // orbatlas its orbatlas.toml records (ATL-34).
    let random = std::fs::read_to_string(s.join("include/orbis/libSceRandom.h")).expect("a header");
    assert!(
        random.contains("generated by orbatlas from orbdata at no commit")
            && random.contains("measured by orbatlas 0dce9b460dcf982d1a4c046d1f1ae05bdc905759"),
        "{random}"
    );
    // What generate writes into an empty directory is the same, file by file.
    let into = s.join("written");
    let o = cli(&s.0, &["generate", "--out", into.to_str().unwrap()]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    for f in std::fs::read_dir(&into).expect("written").flatten() {
        let path = format!("include/orbis/{}", f.file_name().to_string_lossy());
        assert_eq!(
            recorded.get(&path),
            Some(&sha256(&std::fs::read(f.path()).expect("written"))),
            "{path}"
        );
    }
}

/// Over [`small`]'s project.
#[test]
fn control_a_changed_names_file_or_a_stale_header_is_reported() {
    let s = small("stale");
    write_outputs(&s.0);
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
    std::fs::write(&bad, text.replace("\"orbatlas/1\"", "\"orbatlas/0\"")).expect("write");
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

/// `ingest-klog`, `external-freebsd-man` and `external-ps4libdoc` (ATL-7.9): over the project the
/// reference commits, each `--check` passes against the reference's files, and writing gives those
/// files. The controls: a file changed by a byte, and a planted file, are stale.
#[test]
fn ingest_klog_and_the_external_commands_reproduce_the_references_files() {
    let s = support::Scratch::project("external");
    for (dir, line, file) in [
        (
            "measured/hardware",
            &["ingest-klog", "--check"][..],
            "libkernel.json",
        ),
        (
            "external/freebsd-man",
            &["external-freebsd-man", "--check"],
            "README.md",
        ),
    ] {
        let o = cli(&s.0, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
        let path = s.join(dir).join(file);
        let text = std::fs::read_to_string(&path).expect("read");
        std::fs::write(&path, format!("{text} ")).expect("changed");
        let o = cli(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?}, changed: {}", err(&o));
        std::fs::write(&path, text).expect("restored");
        let planted = s.join(dir).join("planted.json");
        std::fs::write(&planted, "{}").expect("planted");
        let o = cli(&s.0, line);
        assert_eq!(Some(1), o.status.code(), "{line:?}, planted: {}", err(&o));
        std::fs::remove_file(&planted).expect("removed");
    }
    // Written, ingest-klog gives the files back unchanged.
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
    assert_eq!(readme, theirs);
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
    std::fs::write(out.join("README.md"), format!("{theirs} ")).expect("changed");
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

/// The schema lines resave rewrites, `(ps4-abi's, orbatlas's)`, as a names file, a set and a run
/// record write them.
const SCHEMA_LINES: &[(&str, &str)] = &[
    (
        "schema: \"ps4-abi-names/1\"",
        "schema: \"orbatlas-names/1\"",
    ),
    ("schema ps4-abi-set/1", "schema orbatlas-set/1"),
    (
        "\"schema\": \"ps4-abi-hw-run/1\"",
        "\"schema\": \"orbatlas-hw-run/1\"",
    ),
    (
        "\"schema\": \"ps4-abi-hw-run/2\"",
        "\"schema\": \"orbatlas-hw-run-dir/1\"",
    ),
];

/// `resave` (ATL-9.3): over the project the reference commits with every names file, set and run
/// record put back under ps4-abi's schema name, each is written again under orbatlas's, the
/// reference's file byte for byte, and check's verdict on each names file is what it was. The
/// controls: a second resave changes nothing, and a names file check refuses is not written.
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
    let mut reference = Vec::new();
    for dir in ["names", "sets", "hardware"] {
        texts(&s.join(dir), &s.0, &mut reference);
    }
    let mut planted = 0;
    for (rel, text) in &reference {
        let old = SCHEMA_LINES
            .iter()
            .fold(text.clone(), |t, (old, new)| t.replace(new, old));
        if old != *text {
            std::fs::write(s.join(rel), old).expect("planted");
            planted += 1;
        }
    }
    // 3 names files, 3 sets, 16 records.
    assert_eq!(22, planted);
    let o = cli(&s.0, &["resave"]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains("22 file(s) saved, 0 refused"),
        "{}",
        err(&o)
    );
    for (rel, text) in &reference {
        let now = std::fs::read_to_string(s.join(rel)).expect("read");
        assert_eq!(*text, now, "{rel}");
    }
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
/// site/) written from a project ([`small`]'s) with `--out` is what the four `--check` lines, pointed
/// at that tree, call current; nothing is written into the project. The controls: a perturbed header, a
/// changed report, a changed page and a planted site file are each stale; the header also makes
/// the site's archive of include/ stale (ATL-18), as does the archive changed.
#[test]
fn an_orbabi_tree_is_checked_against_a_fresh_generation_from_the_project() {
    let project = small("orbabi-project");
    let p = &project.0;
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
    std::fs::write(&header, text.replacen("#endif", "#endif ", 1)).expect("w");
    stale(
        &checks[0],
        "libSceRandom.h: not what generate would write now",
    );
    stale(
        &checks[3],
        "orbis-headers.tar.gz: not what site would write now",
    );
    std::fs::write(&header, &text).expect("restored");
    // The report changed.
    let report = tree.join("include/libc-report.md");
    let saved = std::fs::read(&report).expect("the report");
    std::fs::write(&report, b"changed\n").expect("w");
    stale(&checks[1], "not what libc-report would write now");
    std::fs::write(&report, &saved).expect("restored");
    // The archive itself changed by one byte.
    let archive = tree.join("site/orbis-headers.tar.gz");
    let saved = std::fs::read(&archive).expect("the archive");
    let mut changed = saved.clone();
    changed[9] ^= 1;
    std::fs::write(&archive, &changed).expect("w");
    stale(
        &checks[3],
        "orbis-headers.tar.gz: not what site would write now",
    );
    std::fs::write(&archive, &saved).expect("restored");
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
