// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-5.11: atlas-cli's check, generate, manuals, libc-report, site, validate and resave over the
//! project the reference data commits (orbdata at its clone's HEAD, decision-22), held to rules
//! that hold for any valid data, never to a recording of it: check passes on every names and
//! annotations file, every measured file validates, the outputs are written and each `--check`
//! then passes, and generated again they are the same (carried from ps4-abi's probe-cli tests
//! check_command.rs, validate_command.rs and usage.rs at f6c51e4). What check says of one entry is
//! held over the test names document and a measurement written for the tests (atlas-testkit's
//! synthetic/). Each command runs in the project, as ps4-abi's ran in its repository; each check
//! has its control, a planted broken copy.

#[path = "../../orbatlas/tests/support/mod.rs"]
mod support;

use std::path::{Path, PathBuf};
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

/// The libraries `dir`'s names/ names, by its files, sorted.
fn named(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir.join("names"))
        .expect("names/")
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()
                .and_then(|n| n.strip_suffix(".yaml"))
                .map(str::to_string)
        })
        .collect();
    out.sort();
    out
}

/// Every file below `dir` whose name ends with `suffix`, by its path relative to `root`, sorted.
fn files_ending(dir: &Path, root: &Path, suffix: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(at) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.to_string_lossy().ends_with(suffix) {
                let rel = path.strip_prefix(root).expect("below").display();
                out.push(rel.to_string());
            }
        }
    }
    out.sort();
    out
}

/// Every file of `dir` directly in it (not below), sorted.
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    out.sort();
    out
}

/// The libraries' directories in a platform's root `dir` (decision-26): each holding a core.json.
fn libraries_in(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("core.json").is_file())
        .collect();
    out.sort();
    out
}

/// `names` with its first function renamed to a name nothing measures, and that name.
fn first_function_misnamed(names: &str) -> (String, String) {
    let line = names
        .lines()
        .find(|l| l.starts_with("- function: \""))
        .expect("a names file with a function");
    let function = line
        .trim_start_matches("- function: \"")
        .trim_end_matches('"');
    let misnamed = format!("{function}Planted");
    let text = names.replacen(line, &format!("- function: \"{misnamed}\""), 1);
    (text, misnamed)
}

/// check over every names file of HEAD, each with its measured file: each is consistent, and
/// check reads each corpus beside it that measures the library. The control, a planted broken copy: a names file whose
/// first function is renamed to a name nothing measures is refused, `not-measured`.
#[test]
fn check_exits_zero_on_every_names_file_and_one_on_a_planted_contradiction() {
    let p = support::project();
    let libraries = named(p);
    assert!(!libraries.is_empty(), "no names file at HEAD");
    let mut failures = Vec::new();
    let mut corpora = 0;
    for names in files_ending(&p.join("names"), p, ".yaml") {
        let lib = Path::new(&names).file_stem().unwrap().to_string_lossy();
        let platform = if names.starts_with("names/ps5/") {
            "ps5"
        } else {
            "ps4"
        };
        let measured = format!("measured/{platform}/{lib}");
        let o = cli(p, &["check", &names, &measured]);
        if o.status.code() != Some(0) {
            failures.push(format!("{names}: {}{}", out(&o), err(&o)));
            continue;
        }
        assert!(out(&o).contains("consistent with"), "{lib}: {}", out(&o));
        // A library measured after a corpus was has no directory in it.
        let callers = std::fs::read_dir(p.join(format!("measured/{platform}/callers")));
        for corpus in callers.into_iter().flatten().flatten() {
            if corpus.path().join(&*lib).is_dir() {
                corpora += 1;
                let read = format!(
                    "measured/{platform}/callers/{}/{lib}",
                    corpus.file_name().to_string_lossy()
                );
                assert!(out(&o).contains(&read), "{read} is read: {}", out(&o));
            }
        }
    }
    assert!(corpora > 0, "no corpus measures a named library");

    let s = support::Scratch::new("check");
    std::fs::create_dir_all(&s.0).expect("a scratch directory");
    let lib = &libraries[0];
    let text = std::fs::read_to_string(p.join(format!("names/{lib}.yaml"))).expect("names");
    let (planted, misnamed) = first_function_misnamed(&text);
    let bad = s.join("misnamed.yaml");
    std::fs::write(&bad, planted).expect("write");
    let m = p.join(format!("measured/ps4/{lib}"));
    let done = cli(p, &["check", bad.to_str().unwrap(), m.to_str().unwrap()]);
    assert_eq!(Some(1), done.status.code(), "{}", out(&done));
    assert!(err(&done).contains("not-measured"), "{}", err(&done));
    assert!(err(&done).contains(&misnamed), "{}", err(&done));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The test names document (atlas-testkit's synthetic/libSceIme.names.yaml) and the measurement
/// written for the tests beside it, copied into `dir`: what check says of one entry is held over
/// them, never over an entry of the reference.
fn synthetic_pair(dir: &Path) -> (PathBuf, PathBuf) {
    let synthetic = Path::new(env!("CARGO_MANIFEST_DIR")).join("../atlas-testkit/synthetic");
    let names = dir.join("libSceIme.yaml");
    let measured = dir.join("libSceIme.json");
    std::fs::create_dir_all(dir).expect("a scratch directory");
    std::fs::copy(synthetic.join("libSceIme.names.yaml"), &names).expect("the names document");
    std::fs::copy(synthetic.join("libSceIme.measured.json"), &measured).expect("the measurement");
    (names, measured)
}

/// ps4-abi ABI-97, option D, over the synthetic pair: an entry whose fixed list waits for exact
/// arity is listed pending, exit 0. The controls: a misspelled function is `not-measured`, and a
/// parameter taken away where the floor is higher is `fewer-than-the-floor`, each exit 1.
#[test]
fn check_lists_what_waits_and_refuses_a_planted_contradiction() {
    let s = support::Scratch::new("check-synthetic");
    let (names, measured) = synthetic_pair(&s.0);
    let m = measured.to_str().unwrap();
    let ok = cli(&s.0, &["check", names.to_str().unwrap(), m]);
    assert_eq!(Some(0), ok.status.code(), "{}", err(&ok));
    assert!(
        out(&ok).contains(
            "functions.sceImeOpen.params: pending: waiting for exact arity: no-arity-ceiling"
        ),
        "{}",
        out(&ok)
    );
    assert!(out(&ok).contains("pending, declared sceFoo() until measured"));

    let text = std::fs::read_to_string(&names).expect("the names file");
    let bad = s.join("misspelled.yaml");
    std::fs::write(&bad, text.replace("sceImeOpen", "sceImeopen")).expect("write");
    let done = cli(&s.0, &["check", bad.to_str().unwrap(), m]);
    assert_eq!(Some(1), done.status.code(), "{}", out(&done));
    assert!(err(&done).contains("not-measured"), "{}", err(&done));

    // sceImeGetPanelSize's third parameter gone: two where the floor is three.
    let third: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("\"name\": \"height\""))
        .collect();
    assert_eq!(1, third.len());
    let fewer = s.join("fewer.yaml");
    std::fs::write(&fewer, text.replace(&format!("{}\n", third[0]), "")).expect("write");
    let done = cli(&s.0, &["check", fewer.to_str().unwrap(), m]);
    assert_eq!(Some(1), done.status.code());
    assert!(
        err(&done).contains("fewer-than-the-floor"),
        "{}",
        err(&done)
    );

    // atl-107.75: a line break in a type, and a declaration of its own before one. The control is the
    // file as it is, above.
    let broken = s.join("broken.yaml");
    for (before, said) in [
        ("\\n", "control character"),
        ("int evil; ", "its words and stars"),
    ] {
        let planted = text.replacen("\"type\": \"", &format!("\"type\": \"{before}"), 1);
        assert_ne!(text, planted);
        std::fs::write(&broken, planted).expect("write");
        let done = cli(&s.0, &["check", broken.to_str().unwrap(), m]);
        assert_eq!(Some(1), done.status.code(), "{}", out(&done));
        assert!(err(&done).contains(said), "{}", err(&done));
    }
}

/// Two lines in a row of the DESCRIPTION of FreeBSD's munmap(2), read from a pinned tree.
fn munmap_words() -> String {
    let settings = atlas_app::settings::Settings::located().expect("the pinned tools");
    let page = settings
        .trees
        .iter()
        .find_map(|t| std::fs::read_to_string(t.dir.join("lib/libc/sys/munmap.2")).ok())
        .expect("munmap(2) in a pinned tree");
    let prose: Vec<&str> = page
        .lines()
        .skip_while(|l| *l != ".Sh DESCRIPTION")
        .collect();
    let words = prose
        .windows(2)
        .find(|two| two.iter().all(|l| !l.starts_with('.')))
        .expect("two lines of prose")
        .join(" ");
    assert!(words.split_whitespace().count() >= 8, "{words}");
    words
}

/// atl-107.97: check refuses a doc that copies the FreeBSD page the file names, with the words.
/// The controls: the same doc in a file that names no page, and other words in one that does.
#[test]
fn check_refuses_a_text_copied_from_the_page_the_file_names() {
    let p = support::project();
    let s = support::Scratch::new("copied-text");
    let (pair, measured) = synthetic_pair(&s.0);
    let text = std::fs::read_to_string(&pair).expect("the names file");
    // Under another suffix: a see_also is looked up in every library whose names file is beside
    // this one, and the pair's measurement is one file, not a library's directory.
    std::fs::remove_file(&pair).expect("removed");
    let names = s.join("libSceIme.names");
    let open = "- function: \"sceImeOpen\"\n";
    assert!(text.contains(open));
    let copy = munmap_words();
    let copy = copy.trim_end_matches(',');
    let see = "  see_also: [\"munmap(2)\"]\n";
    for (doc, see_also, refused) in [
        (copy, see, true),
        (copy, "", false),
        ("Opens the keyboard.", see, false),
    ] {
        let (before, entry) = text.split_once(open).unwrap();
        let entry = entry.replacen("[\"returns\"]", "[\"returns\", \"doc\"]", 1);
        let doc = serde_json::json!(doc);
        std::fs::write(
            &names,
            format!("{before}{open}  doc: {doc}\n{see_also}{entry}"),
        )
        .expect("write");
        // In the project, whose external/ holds what the pages are found by.
        let done = cli(
            p,
            &["check", names.to_str().unwrap(), measured.to_str().unwrap()],
        );
        let code = if refused { 1 } else { 0 };
        assert_eq!(
            Some(code),
            done.status.code(),
            "{doc} {see_also}: {}",
            err(&done)
        );
        let said = "functions.sceImeOpen.doc: not-publishable: the doc of sceImeOpen says `";
        assert_eq!(refused, err(&done).contains(said), "{}", err(&done));
    }
}

/// ATL-54 AC7: an entry marked ready that the header declares with unspecified arguments is a
/// fault, exit 1. On HEAD, no names file has one (a rule of the data). The control, over the
/// synthetic pair: sceImeClose, declared unspecified, marked ready, is refused.
#[test]
fn check_fails_ready_on_an_unspecified_declaration() {
    let p = support::project();
    for lib in named(p) {
        let o = cli(
            p,
            &[
                "check",
                &format!("names/{lib}.yaml"),
                &format!("measured/ps4/{lib}"),
            ],
        );
        assert_eq!(Some(0), o.status.code(), "{lib}: {}", err(&o));
        assert!(!err(&o).contains("ready-but-unspecified"), "{}", err(&o));
    }

    let s = support::Scratch::new("ready-unspecified");
    let (names, measured) = synthetic_pair(&s.0);
    let text = std::fs::read_to_string(&names).expect("the names file");
    let close = "- function: \"sceImeClose\"\n";
    assert!(text.contains(close));
    std::fs::write(
        &names,
        text.replace(close, &format!("{close}  ready: true\n")),
    )
    .expect("write");
    let done = cli(
        &s.0,
        &["check", names.to_str().unwrap(), measured.to_str().unwrap()],
    );
    assert_eq!(Some(1), done.status.code(), "{}", out(&done));
    assert!(
        err(&done).contains("functions.sceImeClose.ready: ready-but-unspecified: "),
        "{}",
        err(&done)
    );
}

/// check over every annotations file of HEAD is consistent; one written here, for the image of the
/// first library HEAD measures, at its firmware, is held to its measured file, found beside
/// annotations/ (ps4-abi decision-38). The controls: another image's sha256, and a firmware nothing
/// measured, are refused.
#[test]
fn every_committed_annotations_file_is_consistent() {
    let p = support::project();
    for rel in files_ending(&p.join("annotations"), p, ".yaml") {
        let o = cli(p, &["check", &rel]);
        assert_eq!(Some(0), o.status.code(), "{rel}: {}{}", out(&o), err(&o));
    }
    let s = support::Scratch::project("annotations");
    let first = libraries_in(&s.join("measured/ps4"))
        .into_iter()
        .next()
        .expect("a measured library");
    let library = first.file_name().unwrap().to_string_lossy().into_owned();
    let m = atlas_app::commands::in_project::read_measured(&first).expect("measured");
    let firmware = m["image"]["firmware"].as_str().expect("a firmware");
    let file = |sha: &str| {
        format!(
            "schema: \"orbatlas-annotations/1\"\nlibrary: \"{library}\"\nimage: {}\n",
            serde_json::json!({"path": m["image"]["source_path"], "sha256": sha})
        )
    };
    let rel = format!("annotations/ps4/{firmware}/{library}.yaml");
    let path = s.join(&rel);
    std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
    std::fs::write(
        &path,
        file(m["image"]["sha256"].as_str().expect("a sha256")),
    )
    .expect("write");
    let o = cli(&s.0, &["check", &rel]);
    assert_eq!(Some(0), o.status.code(), "{}{}", out(&o), err(&o));
    assert!(
        out(&o).contains("consistent with") && out(&o).contains(&format!("measured/ps4/{library}")),
        "{}",
        out(&o)
    );
    std::fs::write(&path, file(&"0".repeat(64))).expect("write");
    let o = cli(&s.0, &["check", &rel]);
    assert_eq!(Some(1), o.status.code(), "{}", out(&o));
    let lost = format!("annotations/ps4/0.01/{library}.yaml");
    std::fs::create_dir_all(s.join(&lost).parent().unwrap()).expect("mkdir");
    std::fs::copy(&path, s.join(&lost)).expect("copied");
    let o = cli(&s.0, &["check", &lost]);
    assert_eq!(Some(1), o.status.code(), "{}", out(&o));
    assert!(
        err(&o).contains(&format!("no measurement of {library} at ps4 0.01")),
        "{}",
        err(&o)
    );
}

/// A project of HEAD's cut to the first two libraries its names/ names (ATL-26): measured/, its
/// corpora and hardware files and names/ of those libraries only, the rest of HEAD whole. A test
/// of how a `--check` finds a stale output needs a project, not the whole of the data, and
/// generates from this one in a second instead of minutes; that the whole of HEAD generates is
/// `generate_manuals_and_libc_report_write_outputs_each_check_then_passes`'s to hold.
fn small(name: &str) -> (support::Scratch, Vec<String>) {
    let s = support::Scratch::project(name);
    let libraries: Vec<String> = named(&s.0).into_iter().take(2).collect();
    assert!(!libraries.is_empty(), "no names file at HEAD");
    // A library's measurement is a directory of its kinds' files, a console's runs a file named
    // after it (decision-26): what is of no kept library goes.
    let kept = |file: &Path| {
        let stem = file.file_stem().and_then(|f| f.to_str()).unwrap_or("");
        let dir = file
            .parent()
            .and_then(Path::file_name)
            .and_then(|f| f.to_str())
            .unwrap_or("");
        let of_library = if file.extension().is_some_and(|e| e == "yaml") || dir == "hardware" {
            stem
        } else {
            dir
        };
        libraries.iter().any(|l| l == of_library)
            || !(file.extension().is_some_and(|e| e == "json" || e == "yaml"))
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
    (s, libraries)
}

/// The library headers in `dir`: neither a names header nor types.h nor kernel_error.h.
fn library_headers(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .expect("written")
        .flatten()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            n.ends_with(".h") && !n.ends_with(".names.h") && n != "types.h" && n != "kernel_error.h"
        })
        .collect();
    out.sort();
    out
}

/// The control of [`small`]: its project generates the headers of its libraries and nothing of
/// another, where the whole of HEAD measures more.
#[test]
fn a_small_project_generates_its_libraries_only() {
    let (s, libraries) = small("small");
    let into = s.join("written");
    let o = cli(&s.0, &["generate", "--out", into.to_str().unwrap()]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let wanted: Vec<String> = libraries.iter().map(|l| format!("{l}.h")).collect();
    assert_eq!(library_headers(&into.join("orbis")), wanted);
    let whole = libraries_in(&support::project().join("measured/ps4")).len();
    assert!(whole > libraries.len(), "{whole}");
}

/// `generate`, `manuals` and `libc-report` run in `dir`, writing the outputs into the project.
fn write_outputs(dir: &Path) {
    for line in [&["generate"][..], &["manuals"], &["libc-report"]] {
        let o = cli(dir, line);
        assert_eq!(Some(0), o.status.code(), "{line:?}: {}", err(&o));
    }
}

/// In the project HEAD commits, which holds no outputs (they are orbabi's), `generate`, `manuals`
/// and `libc-report` write include/ and man/, and each `--check` then passes; generated again into
/// an empty directory the headers are the same, file for file. Every header says what it was
/// generated from: the project, which no git holds here, and the orbatlas its orbatlas.toml
/// records (ATL-34). The control: before they are written, each check fails.
#[test]
fn generate_manuals_and_libc_report_write_outputs_each_check_then_passes() {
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
    let headers = library_headers(&s.join("include/orbis"));
    assert!(!headers.is_empty(), "no header written");
    assert!(
        !files_ending(&s.join("man"), &s.0, "").is_empty(),
        "no page"
    );
    let project: String = std::fs::read_to_string(s.join("orbatlas.toml")).expect("orbatlas.toml");
    let commit = project
        .lines()
        .find_map(|l| l.strip_prefix("commit = \""))
        .and_then(|l| l.strip_suffix('"'))
        .expect("orbatlas.toml records an orbatlas commit");
    let first = std::fs::read_to_string(s.join("include/orbis").join(&headers[0])).expect("read");
    assert!(
        first.contains("generated by orbatlas from orbdata at no commit")
            && first.contains(&format!("measured by orbatlas {commit}")),
        "{first}"
    );
    // What generate writes into an empty directory is the same, file by file.
    let into = s.join("written");
    let o = cli(&s.0, &["generate", "--out", into.to_str().unwrap()]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    let written = files_in(&into.join("orbis"));
    assert_eq!(written.len(), files_in(&s.join("include/orbis")).len());
    for f in written {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            std::fs::read(&f).expect("written")
                == std::fs::read(s.join("include/orbis").join(&name)).expect("written"),
            "{name} differs generated again"
        );
    }
}

/// Over [`small`]'s project: its first names file taken away makes its header stale (no longer
/// what generate writes); a file
/// generate never writes, beside the headers, is stale too; and so is a manual page changed by
/// hand.
#[test]
fn control_a_changed_names_file_or_a_stale_header_is_reported() {
    let (s, libraries) = small("stale");
    write_outputs(&s.0);
    let lib = &libraries[0];
    let names = s.join(format!("names/{lib}.yaml"));
    let text = std::fs::read_to_string(&names).expect("the names file");
    std::fs::remove_file(&names).expect("removed");
    let o = cli(&s.0, &["generate", "--check"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains(&format!("include/orbis/{lib}.h: ")),
        "{}",
        err(&o)
    );
    std::fs::write(&names, text).expect("restored");
    std::fs::write(s.join("include/orbis/planted.h"), "x").expect("planted");
    let o = cli(&s.0, &["generate", "--check"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(err(&o).contains("planted.h: generate writes no such file"));
    std::fs::remove_file(s.join("include/orbis/planted.h")).expect("removed");
    let pages = files_ending(&s.join("man/orbis/man3"), &s.0, ".3");
    let page = s.join(&pages[0]);
    std::fs::write(&page, "changed\n").expect("changed");
    let o = cli(&s.0, &["manuals", "--check"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    let name = page.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        err(&o).contains(&format!("{name}: not what manuals would write now")),
        "{}",
        err(&o)
    );
}

#[test]
fn validate_accepts_every_measured_file_and_rejects_a_planted_fault() {
    let p = support::project();
    // Each library's directory, and the first of its kinds' files, which is held with the others.
    let mut files: Vec<String> = libraries_in(&p.join("measured/ps4"))
        .into_iter()
        .map(|f| format!("measured/ps4/{}", f.file_name().unwrap().to_string_lossy()))
        .collect();
    assert!(!files.is_empty());
    files.insert(0, format!("{}/core.json", files[0]));
    let mut args = vec!["validate", "--measured"];
    args.extend(files.iter().map(String::as_str));
    let o = cli(p, &args);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    // The control: the schema changed in one file.
    let s = support::Scratch::new("validate");
    std::fs::create_dir_all(&s.0).expect("mkdir");
    let bad = s.join("planted.json");
    let text = std::fs::read_to_string(p.join(&files[0])).expect("read");
    let planted = text.replace("\"orbatlas/2\"", "\"orbatlas/0\"");
    assert_ne!(planted, text, "the plant took");
    std::fs::write(&bad, planted).expect("write");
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

/// `resave` (ATL-9.3): over the project HEAD commits with every names file, set and run record put
/// back under ps4-abi's schema name, each is written again under orbatlas's, HEAD's file byte for
/// byte, and check's verdict on each names file is what it was. The controls: a second resave
/// changes nothing, and a names file check refuses is not written.
#[test]
fn resave_renames_the_schemas_and_changes_nothing_else() {
    let s = support::Scratch::project("resave");
    let libraries = named(&s.0);
    let verdicts = |s: &support::Scratch| -> Vec<(Option<i32>, String)> {
        libraries
            .iter()
            .map(|lib| {
                let o = cli(
                    &s.0,
                    &[
                        "check",
                        &format!("names/{lib}.yaml"),
                        &format!("measured/ps4/{lib}"),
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
    // At least every names file.
    assert!(planted >= libraries.len(), "{planted}");
    let o = cli(&s.0, &["resave"]);
    assert_eq!(Some(0), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains(&format!("{planted} file(s) saved, 0 refused")),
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
    let lib = &libraries[0];
    let names = s.join(format!("names/{lib}.yaml"));
    let text = std::fs::read_to_string(&names).expect("read");
    let (misnamed, _) = first_function_misnamed(&text);
    let bad = misnamed.replace(
        "schema: \"orbatlas-names/1\"",
        "schema: \"ps4-abi-names/1\"",
    );
    std::fs::write(&names, &bad).expect("planted");
    let o = cli(&s.0, &["resave"]);
    assert_eq!(Some(1), o.status.code(), "{}", err(&o));
    assert!(
        err(&o).contains(&format!("not saved names/{lib}.yaml")),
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

/// ATL-9.4: an outputs tree laid out as orbabi's (include/<tree>, include/libc-report.md, man/,
/// site/) written from a project ([`small`]'s) with `--out` is what the four `--check` lines, pointed
/// at that tree, call current; nothing is written into the project. This is how orbabi's
/// freshness is checked when it is regenerated (decision-22), never by a test of orbabi's tree.
/// The controls: a perturbed header, a changed report, a changed page and a planted site file are
/// each stale; the header also makes the site's archive of include/ stale (ATL-18), as does the
/// archive changed.
#[test]
fn an_orbabi_tree_is_checked_against_a_fresh_generation_from_the_project() {
    let (project, libraries) = small("orbabi-project");
    let p = &project.0;
    let s = support::Scratch::new("orbabi");
    let tree = s.join("orbabi");
    let at = |rel: &str| tree.join(rel).to_str().expect("utf-8").to_owned();
    let include = at("include");
    let lines = |check: bool| {
        let mut lines: Vec<Vec<String>> = vec![
            vec!["generate".into(), "--out".into(), at("include")],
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
    let name = format!("{}.h", libraries[0]);
    let header = tree.join("include/orbis").join(&name);
    let text = std::fs::read_to_string(&header).expect("a header");
    std::fs::write(&header, text.replacen("#endif", "#endif ", 1)).expect("w");
    stale(
        &checks[0],
        &format!("{name}: not what generate would write now"),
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
    let pages = files_ending(&tree.join("man/orbis/man3"), &tree, ".3");
    let page = tree.join(&pages[0]);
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
