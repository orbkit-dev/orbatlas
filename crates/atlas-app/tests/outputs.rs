// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-22: the outputs held file for file to a recording are synthetic data's only. include/,
//! man/ and the site, generated from the synthetic project of atlas_app::tiny (tiny.c's modules,
//! built by the pinned LLVM and measured by this code) as `atlas-cli generate`, `manuals`,
//! `libc-report` and `site` generate them (atlas-generate's outputs, with the pinned tools), are
//! the sha256 recorded in tests/recorded/tiny-outputs.sha256. Nothing of orbdata's is recorded: what
//! orbdata's HEAD generates is held to rules (atlas-generate's tests/parity.rs). The recording
//! changes only with the code; an output changed on purpose is recorded again with
//! `cargo xtask record`; the ordinary test only compares it.
//!
//! ⚠ tiny's build makes its repository the working directory: this binary builds it once.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_app::tiny;
use atlas_generate::reader::Paths;

/// The project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<atlas_testkit::temp::TempDir> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
            copy: None,
            shells: Vec::new(),
            ps5: None,
            tiny: sce(support::sce_module::build_exporting(&out, &flags, &also)),
            caller: sce(support::sce_module::build_caller(&out)),
            unmeasured: sce(support::sce_module::build_exporting_as(
                &apart,
                &[],
                &[],
                tiny::TINY_UNMEASURED,
            )),
            outer: sce(support::sce_module::build_caller_as(
                &apart,
                tiny::TINY_OUTER,
                tiny::TINY_UNMEASURED,
            )),
        };
        tiny::build(&dir, &modules, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
        dir
    })
}

/// A copy of tiny's repository, removed when dropped.
struct Copy(atlas_testkit::temp::TempDir);

impl Copy {
    fn new(_name: &str) -> Copy {
        let to = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        copy_tree(&scratch().join(tiny::REPO), &to);
        Copy(to)
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("a directory").flatten() {
        let path = entry.path();
        let dest = to.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).expect("copied");
        }
    }
}

fn paths(repo: &Path) -> Paths {
    Paths {
        measured: repo.join("measured"),
        names: repo.join("names"),
        external: repo.join("external/ps4libdoc"),
        freebsd_man: repo.join(atlas_external::freebsd_doc::DIR),
        include: repo.join("include"),
    }
}

/// include/ (each platform's headers and availability.json under include/<tree>, include/libc-report.md), man/
/// and the site over those headers, generated from `repo` with the pinned tools, each by its path
/// with its sha256. The headers are written into `repo`'s include/ for the site to offer.
fn outputs(repo: &Path) -> BTreeMap<String, String> {
    let paths = paths(repo);
    let pinned = support::settings().pinned();
    let mut out = BTreeMap::new();
    let headers = atlas_generate::outputs::trees(&paths, &pinned, atlas_format::firmware::ROWS)
        .unwrap_or_else(|e| panic!("{e}"));
    for (name, text) in &headers {
        let to = repo.join("include").join(name);
        std::fs::create_dir_all(to.parent().expect("a tree")).expect("mkdir");
        std::fs::write(to, text).expect("written");
        out.insert(
            format!("include/{name}"),
            atlas_testkit::sha256(text.as_bytes()),
        );
    }
    let report =
        atlas_generate::outputs::libc_report(&paths, &pinned).unwrap_or_else(|e| panic!("{e}"));
    out.insert(
        "include/libc-report.md".into(),
        atlas_testkit::sha256(report.as_bytes()),
    );
    let (pages, lint) =
        atlas_generate::outputs::manual_trees(&paths, &pinned).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lint, Vec::<String>::new());
    for (path, text) in &pages {
        out.insert(
            format!("man/{path}"),
            atlas_testkit::sha256(text.as_bytes()),
        );
    }
    let site =
        atlas_generate::outputs::site(&paths, &pinned, &[]).unwrap_or_else(|e| panic!("{e}"));
    let complete = |headers: &BTreeMap<String, String>,
                    pages: &BTreeMap<String, String>,
                    site: &BTreeMap<String, Vec<u8>>| {
        headers.contains_key("LICENSE-FreeBSD")
            && pages.contains_key("LICENSE-FreeBSD")
            && site.contains_key("LICENSE-FreeBSD")
    };
    assert!(complete(&headers, &pages, &site));
    let mut missing = headers.clone();
    missing.remove("LICENSE-FreeBSD");
    assert!(!complete(&missing, &pages, &site));
    let mut missing = pages.clone();
    missing.remove("LICENSE-FreeBSD");
    assert!(!complete(&headers, &missing, &site));
    let mut missing = site.clone();
    missing.remove("LICENSE-FreeBSD");
    assert!(!complete(&headers, &pages, &missing));
    let archive = atlas_generate::archive::read(&site[atlas_generate::reader::ARCHIVE])
        .expect("headers archive");
    assert_eq!(
        archive["include/LICENSE-FreeBSD"],
        headers["LICENSE-FreeBSD"].as_bytes()
    );
    let mut missing = archive.clone();
    missing.remove("include/LICENSE-FreeBSD");
    assert!(!missing.contains_key("include/LICENSE-FreeBSD"));
    let index = String::from_utf8_lossy(&site["index.html"]);
    let identifies = |text: &str| {
        text.contains("sections marked FreeBSD") && text.contains("href=\"LICENSE-FreeBSD\"")
    };
    assert!(identifies(&index));
    assert!(!identifies(
        &index.replace("LICENSE-FreeBSD", "removed-notice")
    ));
    for (path, bytes) in site {
        out.insert(format!("site/{path}"), atlas_testkit::sha256(&bytes));
    }
    out
}

const RECORDING: &str = "tests/recorded/tiny-outputs.sha256";

/// The recording, by path.
fn recorded() -> BTreeMap<String, String> {
    include_str!("recorded/tiny-outputs.sha256")
        .lines()
        .map(|l| {
            let (sha, path) = l.split_once("  ").expect("sha256  path");
            (path.to_string(), sha.to_string())
        })
        .collect()
}

/// The paths where `ours` and the recording differ.
fn differing(ours: &BTreeMap<String, String>, theirs: &BTreeMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = ours
        .iter()
        .filter(|(p, v)| theirs.get(*p) != Some(v))
        .map(|(p, _)| format!("{p}: not the recorded one"))
        .collect();
    out.extend(
        theirs
            .keys()
            .filter(|p| !ours.contains_key(*p))
            .map(|p| format!("{p}: recorded only")),
    );
    out
}

#[test]
fn tinys_outputs_are_the_recorded_ones() {
    let copy = Copy::new("recorded");
    let ours = outputs(&copy.0);
    let theirs = recorded();
    let count = |prefix: &str| theirs.keys().filter(|p| p.starts_with(prefix)).count();
    assert!(count("include/orbis/") > 0, "{theirs:?}");
    assert!(count("man/") > 0, "{theirs:?}");
    assert!(count("site/") > 0, "{theirs:?}");
    assert!(theirs.contains_key(&format!("include/orbis/{}.h", tiny::TINY)));
    assert_eq!(differing(&ours, &theirs), Vec::<String>::new());
    let mut files = Vec::new();
    let mut pending = vec![copy.0.join("names"), copy.0.join("annotations")];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "yaml") {
                files.push(path);
            }
        }
    }
    // The source fixture is already migrated. Plant legacy copies to exercise the command's
    // insertion guarantee while holding all generated bytes to the same committed recording.
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        let image = text.lines().any(|line| line.starts_with("image: "));
        let mut doc = if image {
            atlas_choices::annotations::read(&text).unwrap()
        } else {
            atlas_choices::names::read(&text).unwrap()
        };
        if let Some(entries) = doc
            .get_mut("structures")
            .and_then(serde_json::Value::as_array_mut)
        {
            for entry in entries {
                entry.as_object_mut().unwrap().remove("id");
            }
        }
        let text = if image {
            atlas_choices::annotations::write(&doc, "")
        } else {
            atlas_choices::names::write(&doc, "")
        };
        std::fs::write(path, text).unwrap();
    }
    let before: Vec<_> = files.iter().map(|p| std::fs::read(p).unwrap()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        atlas_app::commands::structure_ids::migrate(
            &files,
            &mut atlas_app::commands::Io {
                out: &mut out,
                err: &mut err
            }
        ),
        0,
        "{}",
        String::from_utf8_lossy(&err)
    );
    assert!(
        files
            .iter()
            .zip(before)
            .any(|(path, old)| std::fs::read(path).unwrap() != old),
        "control: IDs were actually added"
    );
    assert_eq!(differing(&outputs(&copy.0), &theirs), Vec::<String>::new());
    let mut transitioned = 0;
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        let image = text.lines().any(|line| line.starts_with("image: "));
        let mut doc = if image {
            atlas_choices::annotations::read(&text).unwrap()
        } else {
            atlas_choices::names::read(&text).unwrap()
        };
        let Some(entries) = doc
            .get_mut("structures")
            .and_then(serde_json::Value::as_array_mut)
        else {
            continue;
        };
        let original = entries.clone();
        for entry in entries.iter_mut() {
            let mut prior = entry.clone();
            prior["id"] = serde_json::Value::String(atlas_choices::structure_id::allocate(
                &original,
                &serde_json::json!({"synthetic_predecessor":entry["id"]}),
            ));
            atlas_choices::structure_id::record_transition(&prior, &prior["id"], entry);
            assert!(entry.get("previous_ids").is_some());
            transitioned += 1;
        }
        let text = if image {
            atlas_choices::annotations::write(&doc, "")
        } else {
            atlas_choices::names::write(&doc, "")
        };
        std::fs::write(path, text).unwrap();
    }
    assert!(
        transitioned > 0,
        "control: predecessor metadata was actually added"
    );
    assert_eq!(differing(&outputs(&copy.0), &theirs), Vec::<String>::new());
}

/// The writer called by xtask, over the same synthetic outputs as the comparison above.
#[test]
#[ignore = "writes the synthetic recording: cargo xtask record"]
fn record_tiny_outputs() {
    assert_eq!(
        std::env::var("ORBATLAS_RECORD").as_deref(),
        Ok("tiny-outputs"),
        "run cargo xtask record"
    );
    let copy = Copy::new("record");
    let ours = outputs(&copy.0);
    let text: String = ours.iter().map(|(p, s)| format!("{s}  {p}\n")).collect();
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join(RECORDING);
    std::fs::write(&at, text).expect("the recording written");
}

/// The control: a parameter renamed in tiny's names file (a choice, which reaches the header and
/// nothing else of include/orbis's headers) makes that header not the recorded one, and the
/// comparison says so.
#[test]
fn control_a_changed_names_file_changes_its_header() {
    let copy = Copy::new("changed");
    let names = copy.0.join(format!("names/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&names).expect("tiny's names file");
    let renamed = text.replacen(r#""name": "path""#, r#""name": "file""#, 1);
    assert_ne!(renamed, text, "tiny's names file names a parameter path");
    std::fs::write(&names, renamed).expect("written");
    let differing = differing(&outputs(&copy.0), &recorded());
    let headers: Vec<&String> = differing
        .iter()
        .filter(|p| p.starts_with("include/orbis/") && p.contains(".h:"))
        .collect();
    assert_eq!(
        headers,
        [&format!(
            "include/orbis/{}.h: not the recorded one",
            tiny::TINY
        )]
    );
}

/// ATL-91: tiny's return prose precedes its typed values; an ordinary return is the control.
#[test]
fn tinys_return_type_lists_its_values_after_the_written_prose() {
    let copy = Copy::new("return-doc");
    let file = copy.0.join(format!("names/{}.yaml", tiny::TINY));
    let mut names = atlas_choices::names::read(&std::fs::read_to_string(&file).expect("names"))
        .expect("read names");
    let source = serde_json::json!([{"for": ["value", "name"], "kind": "reading",
        "image": "libSceTiny.sprx", "at": "0x0"}]);
    names["constants"]
        .as_array_mut()
        .expect("sets")
        .push(serde_json::json!({
            "set": "SceTinyStatus", "base": "int32_t", "kind": "enum", "values": [
                {"value": 2, "name": "SCE_TINY_STATUS_FINISHED", "sources": source},
                {"value": 0, "name": "SCE_TINY_STATUS_NONE", "sources": source},
                {"value": 1, "name": "SCE_TINY_STATUS_RUNNING", "sources": source}
            ]
        }));
    let entry = names["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|e| e["function"] == "sceTinyTakesMode")
        .expect("function");
    entry["returns"] = serde_json::json!("SceTinyStatus");
    entry["doc"] = serde_json::json!("Reads the status. Processes pending events.");
    entry["returns_doc"] = serde_json::json!("The current status.");
    entry["sources"]
        .as_array_mut()
        .expect("sources")
        .push(serde_json::json!({
            "for": ["returns", "doc", "returns_doc"], "kind": "reading",
            "image": "libSceTiny.sprx", "at": "0x0"
        }));
    let generate = |names: &serde_json::Map<String, serde_json::Value>| {
        std::fs::write(&file, atlas_choices::names::write(names, "")).expect("write names");
        atlas_generate::outputs::trees(
            &paths(&copy.0),
            &support::settings().pinned(),
            atlas_format::firmware::ROWS,
        )
        .expect("headers")["orbis/libSceTiny.h"]
            .clone()
    };
    let text = generate(&names);
    assert!(text.contains(" * @brief Reads the status.\n *\n * Processes pending events."));
    assert!(text.contains(" * @return The current status.\n *\n *         One of SCE_TINY_STATUS_NONE, SCE_TINY_STATUS_RUNNING, or SCE_TINY_STATUS_FINISHED."), "{text}");
    let entry = names["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|e| e["function"] == "sceTinyTakesMode")
        .expect("function");
    entry["returns"] = serde_json::json!("int32_t");
    entry["doc"] = serde_json::json!("Reads the status.");
    let control = generate(&names);
    assert!(!control.contains("One of SCE_TINY_STATUS"));
    assert!(control.contains(" * @brief Reads the status.\n *\n * @return"));
    let entry = names["functions"]
        .as_array_mut()
        .expect("functions")
        .iter_mut()
        .find(|e| e["function"] == "sceTinyTakesMode")
        .expect("function");
    entry["returns"] = serde_json::json!(tiny::CONSTANTS);
    let inherited = generate(&names);
    let returns = inherited
        .split("@return The current status.")
        .nth(1)
        .expect("return docs")
        .split(" */")
        .next()
        .expect("end of block");
    assert!(
        returns.contains("CLOCK_REALTIME") && returns.contains("SCE_CLOCK_EXAMPLE"),
        "{returns}"
    );
}

/// Every output root and the headers archive carries the licence, with third-party terms
/// excepted by the footer. Removing any part is detected, and generation is the same twice.
#[test]
fn generated_outputs_carry_the_unlicense() {
    let copy = Copy::new("licences");
    let once = outputs(&copy.0);
    assert_eq!(once, outputs(&copy.0), "the same bytes twice");
    let licence = atlas_testkit::sha256(atlas_generate::UNLICENSE.as_bytes());
    let licensed = |files: &BTreeMap<String, String>| {
        ["include/UNLICENSE", "man/UNLICENSE", "site/UNLICENSE"]
            .iter()
            .all(|p| files.get(*p) == Some(&licence))
    };
    assert!(licensed(&once));
    for path in ["include/UNLICENSE", "man/UNLICENSE", "site/UNLICENSE"] {
        let mut planted = once.clone();
        planted.remove(path).expect("the plant took");
        assert!(!licensed(&planted), "control: {path} missing");
    }
    let site = atlas_generate::outputs::site(&paths(&copy.0), &support::settings().pinned(), &[])
        .expect("site");
    let archive =
        atlas_generate::archive::read(&site[atlas_generate::reader::ARCHIVE]).expect("archive");
    let holds_licence = |files: &BTreeMap<String, Vec<u8>>| {
        files.get("UNLICENSE").map(Vec::as_slice) == Some(atlas_generate::UNLICENSE.as_bytes())
    };
    assert!(holds_licence(&archive));
    let mut planted = archive.clone();
    planted.remove("UNLICENSE").expect("the plant took");
    assert!(!holds_licence(&planted), "control: archive licence missing");
    let footer = |page: &str| {
        page.contains("href=\"UNLICENSE\">Unlicense</a>")
            && page.contains("except third-party material such as FreeBSD manual text")
    };
    let index = std::str::from_utf8(&site["index.html"]).expect("HTML");
    assert!(footer(index));
    assert!(!footer(&index.replace("Unlicense</a>", "</a>")));
    assert!(!footer(
        &index.replace("except third-party material", "material")
    ));
}
