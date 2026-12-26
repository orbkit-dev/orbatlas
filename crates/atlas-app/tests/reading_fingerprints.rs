// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `fill-reading-fingerprints` over atlas_app::tiny: the reasons of its functions are saved as the
//! desktop saves them, then their fingerprints are taken out by hand, as files from before
//! fingerprints are. What the ordinary save had written is the control each filled file is held to.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{Atlas, Command, Edit, FunctionId, NextFunctionSelection, Source};
use atlas_app::api::App;
use atlas_app::commands::reading_fingerprints::{self as command, Fill, Report};
use atlas_app::commands::Io;
use atlas_app::tiny;
use atlas_choices::annotations::{preamble, read, write};
use serde_json::{json, Map, Value};

const REASON: &str = "Needs a synthetic caller";
const GONE: &str = "variable:vanished_synthetic_variable";
const KEY: &str = "variable:param_1";

fn project() -> atlas_testkit::temp::TempDir {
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
}

fn open(platform: &str, firmware: &str) -> Result<App, String> {
    let mut inputs = tiny::inputs(&support::settings());
    inputs.platform = Some(platform.into());
    inputs.firmware = Some(firmware.into());
    App::opened(inputs, Some(PathBuf::from(tiny::STORE)), None, "synthetic")
}

/// The two functions with reasons: an export and an internal one.
fn functions() -> [FunctionId; 2] {
    [
        FunctionId::base(tiny::TINY, atlas_shared::nid(tiny::TINY_FUNCTION)),
        FunctionId::base(tiny::TINY, "fn_600"),
    ]
}

/// The project with every open item of both functions left open by the ordinary edit and save: the
/// annotations file, relative to the working directory, and its text.
fn saved() -> (atlas_testkit::temp::TempDir, PathBuf, String) {
    let dir = project();
    let mut app = open("ps4", "11.00").unwrap();
    for function in functions() {
        let listing = app.listing(app.revision(), &function).unwrap();
        let line = listing.lines.iter().find(|l| l.address.is_some()).unwrap();
        let source = Source::Reading {
            corpus: None,
            image: listing.image.clone().unwrap(),
            at: format!("{:#x}", line.address.unwrap()),
        };
        let edits = app
            .reading(app.revision(), &function)
            .unwrap()
            .items
            .iter()
            .filter(|i| !i.settled())
            .map(|i| Edit::ReadingOpen {
                function: function.clone(),
                item: i.key.clone(),
                reason: Some(REASON.into()),
                source: source.clone(),
            })
            .collect();
        for edit in [Edit::Batch { edits }, Edit::Save { confirmed: vec![] }] {
            app.command(Command {
                against: app.revision(),
                edit,
            })
            .unwrap();
        }
    }
    let path = PathBuf::from(format!("annotations/ps4/11.00/{}.yaml", tiny::TINY));
    let text = std::fs::read_to_string(&path).unwrap();
    (dir, path, text)
}

fn is_variable(entry: &Value) -> bool {
    entry["item"].as_str().unwrap().starts_with("variable:")
}

/// `text` with its reasons edited, as the writer writes it.
fn edited(text: &str, edit: impl FnOnce(&mut Vec<Value>)) -> String {
    let mut doc: Map<String, Value> = read(text).unwrap();
    edit(doc["reading_open"].as_array_mut().unwrap());
    write(&doc, &preamble(text))
}

/// `text` as it was before fingerprints were kept.
fn legacy(text: &str) -> String {
    let old = edited(text, |entries| {
        for entry in entries {
            entry.as_object_mut().unwrap().remove("fingerprint");
        }
    });
    assert!(!old.contains("fingerprint") && text.contains("fingerprint"));
    old
}

fn count(text: &str, of: impl Fn(&Value) -> bool) -> usize {
    let doc = read(text).unwrap();
    let entries = doc["reading_open"].as_array().unwrap();
    entries.iter().filter(|e| is_variable(e) && of(e)).count()
}

fn run(asked: &Fill) -> (i32, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = command::fill(
        Path::new("."),
        asked,
        &mut open,
        &mut Io {
            out: &mut out,
            err: &mut err,
        },
    );
    let text = |b| String::from_utf8(b).unwrap();
    (code, text(out), text(err))
}

fn pending(path: &Path, open: &mut command::Open<'_>) -> command::Pending {
    let file = (path.to_path_buf(), "ps4".to_string(), "11.00".to_string());
    command::read(Path::new("."), &file, None, open)
        .unwrap()
        .expect("the file is taken")
}

fn queued(function: &FunctionId) -> bool {
    let app = open("ps4", "11.00").unwrap();
    let selection = NextFunctionSelection::Functions(vec![function.clone()]);
    let next = app
        .next_function_selected(app.revision(), &selection, &[])
        .unwrap();
    next.functions.iter().any(|i| i.id.function == *function)
}

/// Every rule in one file: filled; an orphan, a moved fingerprint and one that holds left as they
/// are; a function that cannot be read reported beside those that can.
#[test]
fn only_missing_fingerprints_of_variables_in_the_c_are_filled() {
    let (_dir, path, good) = saved();
    let [export, internal] = functions();
    assert!(!queued(&export) && !queued(&internal));
    let app = open("ps4", "11.00").unwrap();
    let at = format!(
        "{:#x}",
        app.reading(app.revision(), &export).unwrap().address
    );
    let inside = format!(
        "{:#x}",
        atlas_format::conventions::address(&at).unwrap() + 1
    );
    drop(app);
    let is = |e: &Value, function: &str, key: &str| e["function"] == *function && e["item"] == *key;
    let mut moved = None;
    let old = edited(&legacy(&good), |entries| {
        // The export: an orphan beside its variables. The internal function: one moved fingerprint.
        let like = |function: &str, key: &str, from: &Value| {
            let mut entry = from.clone();
            entry["function"] = json!(function);
            entry["item"] = json!(key);
            entry
        };
        let template = entries.iter().find(|e| is_variable(e)).unwrap().clone();
        let last = entries
            .iter_mut()
            .rfind(|e| is_variable(e) && e["function"] != *at)
            .expect("the internal function has a variable");
        last["fingerprint"] = json!({"type":"struct AnotherSynthetic *","first_use":"0xfffffff0"});
        moved = Some(last.clone());
        entries.push(like(&at, GONE, &template));
        // A local's reason has no fingerprint, orphan or not: neither counted nor written.
        entries.push(like(&at, "local:stack:-0x7f8", &template));
        // No function lies at the one, none starts at the other.
        entries.push(like("0x1", KEY, &template));
        entries.push(like(&inside, KEY, &template));
    });
    let moved = moved.unwrap();
    std::fs::write(&path, &old).unwrap();
    assert!(queued(&export) && queued(&internal));
    let missing = count(&old, |e| e.get("fingerprint").is_none());
    let filled = missing - 3;
    assert!(filled >= 1);

    // The dry run says the same and writes nothing.
    let dry = Fill {
        dry_run: true,
        ..Fill::default()
    };
    let (code, out, err) = run(&dry);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
    assert_eq!(code, 1, "two functions could not be read");
    let total = format!(
        "{filled} would be filled, 1 left as orphans, 1 already had one, 2 functions not read, \
         0 files refused"
    );
    assert_eq!(out.lines().last(), Some(total.as_str()), "{out}{err}");

    let (code, out, err) = run(&Fill::default());
    assert_eq!(code, 1);
    let total = total.replace("would be filled", "filled");
    assert_eq!(out.lines().last(), Some(total.as_str()), "{out}{err}");
    let orphan = out.lines().find(|l| l.starts_with("orphan")).unwrap();
    assert!(
        orphan.contains(&export.function) && orphan.contains(&at) && orphan.contains(GONE),
        "{orphan}"
    );
    for unread in ["0x1:", &format!("{inside}:")] {
        assert!(err.lines().any(|l| l.contains(unread)), "{unread} {err}");
    }

    // Line by line: only a filled reason differs, by the fingerprint the ordinary save had given.
    let new = std::fs::read_to_string(&path).unwrap();
    assert_eq!(new.lines().count(), old.lines().count());
    let good_doc = read(&good).unwrap();
    let mut changed = 0;
    for (before, after) in old.lines().zip(new.lines()) {
        if before == after {
            continue;
        }
        changed += 1;
        let mut entry: Value = serde_json::from_str(after.strip_prefix("- ").unwrap()).unwrap();
        let expected = good_doc["reading_open"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["function"] == entry["function"] && e["item"] == entry["item"])
            .unwrap();
        assert_eq!(&entry, expected);
        entry.as_object_mut().unwrap().remove("fingerprint");
        let before: Value = serde_json::from_str(before.strip_prefix("- ").unwrap()).unwrap();
        assert_eq!(entry, before);
    }
    assert_eq!(changed, filled);
    let doc = read(&new).unwrap();
    let entries = doc["reading_open"].as_array().unwrap();
    assert!(entries.contains(&moved), "a moved fingerprint is kept");
    let orphan = entries.iter().find(|e| is(e, &at, GONE)).unwrap();
    assert!(orphan.get("fingerprint").is_none());
    assert!(queued(&export), "its orphan brings the function back");
    assert!(queued(&internal), "its moved reason brings it back");

    // A second run finds nothing to fill.
    let (_, out, _) = run(&Fill::default());
    assert!(out.lines().last().unwrap().starts_with("0 filled, 1 left"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), new);
}

/// With nothing in the way the filled file is the one the ordinary save wrote, and both functions
/// leave the queue; before, the same reasons returned them.
#[test]
fn a_filled_file_is_the_one_the_ordinary_save_writes_within_the_limits_asked() {
    let (_dir, path, good) = saved();
    let old = legacy(&good);
    std::fs::write(&path, &old).unwrap();
    // A file of another library on this platform and one of another platform, neither measured.
    let others = [
        PathBuf::from("annotations/ps4/11.00/libSceSynthetic.yaml"),
        PathBuf::from(format!("annotations/ps5/13.60/{}.yaml", tiny::TINY)),
    ];
    let foreign = old.replace(
        &format!("library: \"{}\"", tiny::TINY),
        "library: \"libSceSynthetic\"",
    );
    assert_ne!(foreign, old);
    std::fs::create_dir_all(others[1].parent().unwrap()).unwrap();
    std::fs::write(&others[0], &foreign).unwrap();
    std::fs::write(&others[1], &old).unwrap();
    let asked = |platform: Option<&str>, library: Option<&str>| Fill {
        platform: platform.map(str::to_string),
        library: library.map(str::to_string),
        dry_run: false,
    };
    // A library or a platform without a file is refused, and nothing is written.
    for none in [
        asked(None, Some("libSceNowhere")),
        asked(Some("ps5"), Some("libSceSynthetic")),
    ] {
        let (code, out, err) = run(&none);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert!(err.contains("no annotations file"));
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
    let (code, out, err) = run(&asked(Some("ps4"), Some(tiny::TINY)));
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), good);
    assert_eq!(out.lines().count(), 2, "one file and the total: {out}");
    for function in functions() {
        assert!(!queued(&function));
    }
    // Without limits every file is taken: those that cannot be read do not stop the one that can.
    std::fs::write(&path, &old).unwrap();
    let (code, out, _) = run(&Fill::default());
    assert_eq!(code, 1);
    assert_eq!(out.lines().count(), 4, "{out}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), good);
    assert_eq!(std::fs::read_to_string(&others[0]).unwrap(), foreign);
    assert_eq!(std::fs::read_to_string(&others[1]).unwrap(), old);
}

/// A file changed after it was read is left as it was changed, whether before the session read it
/// or after; so is one the writer would write otherwise. The same file untouched is the control.
#[test]
fn a_changed_file_and_one_a_save_would_rewrite_are_not_written() {
    let (_dir, path, good) = saved();
    let old = legacy(&good);
    let other = old.replacen(REASON, "Another synthetic reason", 1);
    assert_ne!(other, old);
    let refused = |report: &Report, why: &str| {
        assert_eq!(report.filled, 0);
        let said = report.not_saved.as_deref().unwrap();
        assert!(said.contains(why), "{said}");
    };
    let on_disk = || std::fs::read_to_string(&path).unwrap();

    std::fs::write(&path, &old).unwrap();
    let read_before = pending(&path, &mut open);
    std::fs::write(&path, &other).unwrap();
    refused(&read_before.finish(false), "changed on disk");
    assert_eq!(on_disk(), other);

    std::fs::write(&path, &old).unwrap();
    let between = pending(&path, &mut |platform, firmware| {
        std::fs::write(&path, &other).unwrap();
        open(platform, firmware)
    });
    refused(&between.finish(false), "changed on disk");
    assert_eq!(on_disk(), other);

    // The same document with its reasons in another order, as a person may have left it.
    let mut lines: Vec<&str> = old.lines().collect();
    let section = lines.iter().position(|l| *l == "reading_open:").unwrap();
    lines.swap(section + 1, section + 2);
    let by_hand = lines.join("\n") + "\n";
    std::fs::write(&path, &by_hand).unwrap();
    for dry_run in [true, false] {
        let report = pending(&path, &mut open).finish(dry_run);
        refused(&report, "more than the fingerprints");
        assert_eq!(on_disk(), by_hand);
    }

    std::fs::write(&path, &old).unwrap();
    let report = pending(&path, &mut open).finish(false);
    assert_eq!(report.not_saved, None);
    assert_eq!(report.filled, count(&good, |_| true));
    assert_eq!(on_disk(), good);
}
