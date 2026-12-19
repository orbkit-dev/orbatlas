// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-165: a constant set bound to what a function returns, and to a libc function's parameter by
//! the name its page gives it, reaches Ghidra's C as an enum: `return SCE_TINY_ERROR`, and
//! `open(path,TINY_OPEN_READ)`, flags OR'd; an ioctl call's command is decoded by FreeBSD's
//! sys/sys/ioccom.h as a comment. Each with its control: the same names unbound read the numbers,
//! and the same constant passed to another import is not decoded. ps4-abi check refuses a binding
//! to nothing. ⚠ A missing decomp, toolchain or pinned tree is a failure, never a skip.

mod support;

use std::collections::BTreeMap;
use std::path::Path;

use atlas_app::code::Code;
use atlas_app::workbench::Workbench;
use atlas_app::{NamesPath, Session};
use atlas_shared::nid;
use serde_json::json;

const PAGES: &[&str] = &["lib/libc/sys/open.2", "lib/libc/sys/ioctl.2"];

fn reading() -> serde_json::Value {
    json!([{"for": ["binding"], "kind": "reading", "image": "libSceLibcCalls.sprx", "at": "0x0"}])
}

/// The names file: sceLibcCallsStatus declared, two sets, and with `bound` their bindings.
fn names(bound: bool) -> String {
    let named = json!([{"for": ["value", "name"], "kind": "reading",
                        "image": "libSceLibcCalls.sprx", "at": "0x0"}]);
    let typed = json!([{"for": ["name", "type"], "kind": "reading",
                        "image": "libSceLibcCalls.sprx", "at": "0x0"}]);
    let mut doc = json!({
        "schema": atlas_choices::names::SCHEMA,
        "library": "libSceLibcCalls",
        "functions": [{
            "function": "sceLibcCallsStatus",
            "returns": "int32_t",
            "params": [{"name": "x", "type": "int32_t", "sources": typed}],
            "sources": [{"for": ["returns"], "kind": "reading",
                         "image": "libSceLibcCalls.sprx", "at": "0x0"}],
        }],
        "constants": [
            {"set": "oflags", "kind": "flags", "base": "int32_t", "values": [
                {"value": 0, "name": "TINY_OPEN_READ", "sources": named},
                {"value": 1, "name": "TINY_OPEN_WRITE", "sources": named},
                {"value": 512, "name": "TINY_OPEN_CREATE", "sources": named},
            ]},
            {"set": "tiny_status", "kind": "enum", "base": "int32_t", "values": [
                {"value": -0x7e83ffea_i64, "name": "SCE_TINY_ERROR", "sources": named},
                {"value": 22, "name": "TINY_EINVAL", "sources": named},
            ]},
        ],
    });
    if bound {
        doc["bindings"] = json!([
            {"set": "oflags", "function": "open", "param": "flags", "sources": reading()},
            {"set": "tiny_status", "function": "sceLibcCallsStatus", "returns": true,
             "sources": reading()},
        ]);
    }
    atlas_choices::names::write(doc.as_object().expect("an object"), "")
}

/// decision-24: the names file with a set of one's own, SceCommonDialogStatus (0 none, 1 running,
/// 2 finished, and an error, its base int32_t), sceLibcCallsStatus's return and argument spelled
/// `ty`.
fn status_names(ty: &str) -> String {
    let named = json!([{"for": ["value", "name"], "kind": "reading",
                        "image": "libSceLibcCalls.sprx", "at": "0x0"}]);
    let typed = json!([{"for": ["name", "type"], "kind": "reading",
                        "image": "libSceLibcCalls.sprx", "at": "0x0"}]);
    let doc = json!({
        "schema": atlas_choices::names::SCHEMA,
        "library": "libSceLibcCalls",
        "functions": [{
            "function": "sceLibcCallsStatus",
            "returns": ty,
            "params": [{"name": "x", "type": ty, "sources": typed}],
            "sources": [{"for": ["returns"], "kind": "reading",
                         "image": "libSceLibcCalls.sprx", "at": "0x0"}],
        }],
        "constants": [
            {"set": "SceCommonDialogStatus", "kind": "enum", "base": "int32_t", "values": [
                {"value": 0, "name": "SCE_COMMON_DIALOG_STATUS_NONE", "sources": named},
                {"value": 1, "name": "SCE_COMMON_DIALOG_STATUS_RUNNING", "sources": named},
                {"value": 2, "name": "SCE_COMMON_DIALOG_STATUS_FINISHED", "sources": named},
                // An invented value of the shape a console error has, which the function returns.
                {"value": -0x7e83ffea_i64, "name": "SCE_COMMON_DIALOG_STATUS_ERROR",
                 "sources": named},
            ]},
        ],
    });
    atlas_choices::names::write(doc.as_object().expect("an object"), "")
}

/// libc_calls.c's module importing from libSceLibcInternal, measured, with the names file and the
/// pinned pages of open and ioctl.
fn wb(dir: &Path, bound: bool) -> Workbench {
    wb_with(dir, &names(bound))
}

fn wb_with(dir: &Path, text: &str) -> Workbench {
    let _ = std::fs::remove_dir_all(dir);
    let module = support::sce_module::build_libc_calls(&dir.join("build"), "libSceLibcInternal")
        .expect("libc_calls.c builds");
    let cache = dir.join("ps4/firmware");
    let placed = cache.join("1.00/system/common/lib/libSceLibcCalls.sprx");
    std::fs::create_dir_all(placed.parent().expect("a parent")).expect("mkdir");
    std::fs::copy(&module, &placed).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceLibcCalls".into(),
        ..Default::default()
    };
    let measured = atlas_measure::ingest::ingest(&placed, &options).expect("ingests");
    let trees = support::settings().trees;
    let pages = dir.join("freebsd");
    for page in PAGES {
        let from = trees[0].checkout().expect("a tree").join(page);
        let text = std::fs::read_to_string(&from)
            .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", from.display()));
        let to = pages.join(page);
        std::fs::create_dir_all(to.parent().expect("a parent")).expect("mkdir");
        std::fs::write(to, text).expect("write");
    }
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceLibcCalls.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, Some(text))
        .expect("opens")
        .with_tools(support::tools().clone())
        .with_freebsd(&pages, &trees[0].label())
        .expect("the pages")
        .with_freebsd_headers(trees, support::settings().bin);
    let known: BTreeMap<String, String> = ["open", "ioctl"]
        .iter()
        .map(|n| (nid(n), n.to_string()))
        .collect();
    let code = Code::open(dir, session.measured())
        .with_names(known)
        .with_ghidra(support::settings().decomp);
    Workbench::new(session).with_code(code)
}

/// The C of `function`, as text.
fn c(wb: &mut Workbench, function: &str) -> String {
    let n = nid(function);
    let lib = wb.session.library().to_owned();
    let shown = wb.shown(&lib, &n).expect("listed");
    let p = wb.decompile(&shown).expect("the C");
    p.lines
        .iter()
        .map(|l| l.text())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_set_bound_to_a_return_and_to_a_libc_parameter_names_the_constants() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut w = wb(&dir, true);
    let open = c(&mut w, "sceLibcCallsOpen");
    assert!(
        open.contains("open(path,TINY_OPEN_READ)") || open.contains(",TINY_OPEN_READ)"),
        "{open}"
    );
    let or = c(&mut w, "sceLibcCallsOpenOr");
    assert!(
        or.contains("TINY_OPEN_WRITE") && or.contains("TINY_OPEN_CREATE"),
        "{or}"
    );
    let status = c(&mut w, "sceLibcCallsStatus");
    assert!(
        status.contains("SCE_TINY_ERROR") && status.contains("tiny_status sceLibcCallsStatus"),
        "{status}"
    );
    let ioctl = c(&mut w, "sceLibcCallsIoctl");
    let decoded: Vec<&str> = ioctl
        .lines()
        .filter(|l| l.contains("_IOR('S', 2, 68)"))
        .collect();
    assert_eq!(1, decoded.len(), "{ioctl}");
    assert!(decoded[0].contains("ioctl("), "{ioctl}");
    // The control: the same constant passed to another import is not decoded.
    assert!(
        ioctl
            .lines()
            .any(|l| l.contains("0x40445302") && !l.contains("ioctl(") && !l.contains("_IOR")),
        "{ioctl}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // The control: unbound, the numbers stay.
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut w = wb(&dir, false);
    let open = c(&mut w, "sceLibcCallsOpen");
    assert!(!open.contains("TINY_OPEN_READ"), "{open}");
    let status = c(&mut w, "sceLibcCallsStatus");
    assert!(!status.contains("SCE_TINY_ERROR"), "{status}");
    std::fs::remove_dir_all(&dir).ok();
}

/// decision-24: a set is a type. A function whose return and argument spell the set's name has
/// its names in its C, with no binding names/ holds: the prototype spells it and what it returns
/// reads by its names. The control: the same function spelled int32_t reads the numbers.
#[test]
fn a_return_and_an_argument_spelling_a_set_read_its_names() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut w = wb_with(&dir, &status_names("SceCommonDialogStatus"));
    let status = c(&mut w, "sceLibcCallsStatus");
    assert!(
        status.contains("SceCommonDialogStatus sceLibcCallsStatus(SceCommonDialogStatus x)"),
        "{status}"
    );
    assert!(
        status.contains("= SCE_COMMON_DIALOG_STATUS_ERROR;")
            && status.contains("bound to the type SceCommonDialogStatus"),
        "{status}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // The control: spelled int32_t, the numbers stay.
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let mut w = wb_with(&dir, &status_names("int32_t"));
    let status = c(&mut w, "sceLibcCallsStatus");
    assert!(!status.contains("SCE_COMMON_DIALOG_STATUS"), "{status}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_binding_to_a_return_or_a_libc_parameter_that_does_not_exist_is_refused() {
    let doc = |bindings: serde_json::Value| {
        let mut d =
            serde_json::Value::Object(atlas_choices::names::read(&names(false)).expect("reads"));
        d["bindings"] = bindings;
        d.as_object().expect("an object").clone()
    };
    let page = |f: &str| {
        (f == "open").then(|| vec![Some("path".to_string()), Some("flags".to_string()), None])
    };
    let refused = |d: &serde_json::Map<String, serde_json::Value>| -> Vec<String> {
        atlas_choices::constant_sets::check(
            d,
            None,
            &support::tools().families(),
            &|_| false,
            &page,
            &|_| None,
        )
        .into_iter()
        .map(|(at, code, why)| format!("{at}: {code}: {why}"))
        .collect()
    };
    let good = doc(json!([
        {"set": "oflags", "function": "open", "param": "flags", "sources": reading()},
        {"set": "tiny_status", "function": "sceLibcCallsStatus", "returns": true,
         "sources": reading()},
        {"set": "tiny_status", "function": "open", "returns": true, "sources": reading()},
    ]));
    assert_eq!(Vec::<String>::new(), refused(&good));
    for bad in [
        json!({"set": "oflags", "function": "open", "param": "mode", "sources": reading()}),
        json!({"set": "oflags", "function": "sceLibcCallsNone", "param": "flags",
               "sources": reading()}),
        json!({"set": "tiny_status", "function": "sceLibcCallsNone", "returns": true,
               "sources": reading()}),
    ] {
        let found = refused(&doc(json!([bad])));
        assert!(
            found.iter().any(|f| f.contains("binding-to-nothing")),
            "{bad}: {found:?}"
        );
    }
}

/// The ioctl decoding's constants are the pinned tree's sys/sys/ioccom.h.
#[test]
fn the_ioctl_rule_is_the_pinned_headers() {
    let trees = support::settings().trees;
    let header = trees[0]
        .checkout()
        .expect("a tree")
        .join(atlas_shared::ioccom::HEADER);
    let text = std::fs::read_to_string(&header)
        .unwrap_or_else(|e| panic!("{}: {e}: run `cargo xtask bootstrap`", header.display()));
    assert_eq!(None, atlas_shared::ioccom::disagreement(&text));
    assert_eq!(
        Some("IOC_IN"),
        atlas_shared::ioccom::disagreement(&text.replace("0x80000000", "0x80000008"))
    );
}

#[test]
fn bound_sets_return_prototype_passes_submission_with_unbound_control() {
    use atlas_api::{Atlas, Command, Edit, FunctionId, Source, SubmitFunction};
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let w = wb(&dir, true);
    atlas_format::layout::write(
        &dir.join("measured/ps4/libSceLibcCalls"),
        w.session.measured(),
        atlas_format::layout::Family::Library,
        &|_| "0".repeat(64),
        None,
    )
    .unwrap();
    drop(w);
    std::fs::write(dir.join("names/libSceLibcCalls.yaml"), names(true)).unwrap();
    let inputs =
        atlas_app::launch::Inputs::new(dir.to_path_buf(), dir.to_path_buf(), support::settings());
    let mut app = atlas_app::api::App::open(
        inputs,
        Some(dir.to_path_buf()),
        "libSceLibcCalls",
        "bound sets",
    )
    .unwrap();
    let function = FunctionId::base("libSceLibcCalls", nid("sceLibcCallsStatus"));
    let listing = app.listing(app.revision(), &function).unwrap();
    let line = listing.lines.iter().find(|l| l.address.is_some()).unwrap();
    let source = Source::ModelReading {
        model: "synthetic/model".into(),
        image: listing.image.unwrap(),
        at: format!("{:#x}", line.address.unwrap()),
        insn: atlas_app::reading::instruction_text(
            line.address,
            line.note_at,
            line.line.tokens.iter().map(|t| t.text.as_str()),
        ),
    };
    let mut keys: Vec<String> = app
        .reading(app.revision(), &function)
        .unwrap()
        .items
        .into_iter()
        .filter(|i| !i.settled())
        .map(|i| i.key)
        .collect();
    keys.extend(
        app.steps(app.revision(), &function)
            .unwrap()
            .steps
            .into_iter()
            .filter(|s| {
                s.form
                    && s.state != atlas_api::StepState::Done
                    && s.state != atlas_api::StepState::Waiting
                    && s.kind != "ready"
            })
            .map(|s| atlas_api::words::step_key(&s)),
    );
    let mut edits: Vec<_> = keys
        .into_iter()
        .map(|item| Edit::ReadingOpen {
            function: function.clone(),
            item,
            reason: Some("Needs a synthetic caller".into()),
            source: source.clone(),
        })
        .collect();
    edits.push(Edit::Returns {
        function: function.clone(),
        ty: "int".into(),
        source,
        also: vec![],
    });
    app.submit_function(SubmitFunction {
        against: app.revision(),
        function: function.clone(),
        model: "synthetic/model".into(),
        batch: Edit::Batch { edits },
    })
    .unwrap();
    let c = app.function_c(app.revision(), &function).unwrap();
    let text = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .map(|t| t.text.as_str())
        .collect::<String>();
    assert!(text.contains("tiny_status sceLibcCallsStatus"), "{text}");
    let saved = app.save_submission(app.revision()).unwrap();
    assert!(saved.save.refused.is_empty(), "{saved:?}");
    assert!(!saved.written.is_empty());
    app.command(Command {
        against: app.revision(),
        edit: Edit::ConstantUnbind {
            library: "libSceLibcCalls".into(),
            set: "tiny_status".into(),
            target: atlas_api::BindTarget::Returns {
                function: function.clone(),
            },
        },
    })
    .unwrap();
    let c = app.function_c(app.revision(), &function).unwrap();
    let text = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .map(|t| t.text.as_str())
        .collect::<String>();
    assert!(!text.contains("tiny_status sceLibcCallsStatus"), "{text}");
}
