// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi ABI-54: the usage protocol beside the function, per corpus with a sample call site, over tiny.c
//! built with `TINY_ORDER_CALLER` — a caller calling three of tiny's own exports through imports, A,
//! B, C — and its control, `TINY_ORDER_REVERSED`, calling C, B, A. A usage line points at its sample
//! call through the cross-references.

mod support;

use std::path::Path;

use atlas_app::findings::Section;
use atlas_app::workbench::Workbench;
use atlas_app::xrefs::{Config, Xrefs};
use atlas_app::{NamesPath, Session};
use atlas_shared::nid;

const A: &str = "fnTwoArgs";
const B: &str = "fnThreeArgs";
const C: &str = "fnSixArgs";

/// The ordered tiny in a module cache under `dir`, measured with itself as the system modules'
/// caller, and the workbench over it with the cross-references looking there.
fn wb(dir: &Path, reversed: bool) -> Workbench {
    let sym = |macro_: &str, name: &str| format!("-DTINY_{macro_}_SYM=\"{}#A#A\"", nid(name));
    let mut flags = vec![
        "-DTINY_ORDER_CALLER".to_string(),
        "-fasynchronous-unwind-tables".into(),
        "-Wl,--eh-frame-hdr".into(),
        sym("A", A),
        sym("B", B),
        sym("C", C),
    ];
    if reversed {
        flags.push("-DTINY_ORDER_REVERSED".into());
    }
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let tiny = support::sce_module::build(&dir.join("build"), &flags).expect("tiny.c builds");
    let modules = dir.join("ps4/firmware");
    let lib = modules.join("1.00/system/common/lib");
    std::fs::create_dir_all(&lib).expect("mkdir");
    std::fs::copy(&tiny, lib.join("libSceTiny.sprx")).expect("placed");
    let options = atlas_measure::ingest::Options {
        library: "libSceTiny".into(),
        callers: Some(atlas_measure::ceilings::Corpus::scan(&lib, "test system").expect("scans")),
        ..Default::default()
    };
    let measured =
        atlas_measure::ingest::ingest(&lib.join("libSceTiny.sprx"), &options).expect("ingests");
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    let path = NamesPath::new(dir.join("names/libSceTiny.yaml")).expect("a names path");
    let session = Session::from_parts(path, measured, None)
        .expect("opens")
        .with_tools(support::tools().clone());
    Workbench::new(session).with_xrefs(Xrefs::new(Config {
        modules: dir.to_path_buf(),
        corpora: None,
        cache: Some(dir.join("ps4-abi-xrefs")),
        measured_dir: None,
    }))
}

/// Function `function`'s usage lines, label and text.
fn usage_lines(wb: &Workbench, function: &str) -> Vec<String> {
    wb.findings(function)
        .iter()
        .filter(|f| f.section() == Section::Usage)
        .map(|f| format!("{} {}", f.label, f.text))
        .collect()
}

#[test]
fn the_protocol_is_given_with_its_corpus_and_points_at_a_sample_call() {
    let dir = std::env::temp_dir().join(format!("ps4-abi-session-usage-{}", std::process::id()));
    let mut wb = wb(&dir.join("ordered"), false);
    let lines = usage_lines(&wb, &nid(B));
    assert_eq!(2, lines.len(), "{lines:#?}");
    let site = wb.session.measured()["functions"][nid(B)]["callers"][0]["id"]
        .as_str()
        .expect("a caller id")
        .to_string();
    assert!(
        lines[0].contains("before") && lines[0].contains(&nid(A)),
        "{lines:#?}"
    );
    assert!(
        lines[1].contains("after") && lines[1].contains(&nid(C)),
        "{lines:#?}"
    );
    for l in &lines {
        assert!(
            l.contains("system modules") && l.contains(&site) && l.contains("×1/1"),
            "{l}"
        );
    }

    // A line's detail says what it rests on: ps4-abi ABI-54's method and the window.
    let findings = wb.findings(&nid(B));
    let i = findings
        .iter()
        .position(|f| f.sample.is_some())
        .expect("a usage finding");
    let detail = findings[i].detail().join("\n");
    assert!(detail.contains("task: ABI-54"), "{detail}");

    // The line points at the sample call in the caller's code, with the imports around it.
    let (corpus, id) = findings[i].sample.clone().expect("a sample");
    let nid_b = nid(B);
    let sites = wb.sites(&nid_b).expect("the sites");
    let xrefs = wb.xrefs.as_mut().expect("cross-references");
    let row = xrefs
        .find(&sites, &corpus, &id)
        .expect("the sample is among the sites");
    let shown = xrefs
        .caller(&wb.session, &nid_b, &sites.rows[row])
        .expect("a caller")
        .text()
        .join("\n");
    assert!(
        shown.contains(&format!(
            "imports the run called before it: {} · after it: {}",
            nid(A),
            nid(C)
        )),
        "{shown}"
    );
    assert!(shown.contains("the call at"), "{shown}");

    // The control: called C, B, A, the lines say it.
    let wb = self::wb(&dir.join("reversed"), true);
    let lines = usage_lines(&wb, &nid(B));
    assert!(
        lines[0].contains("before") && lines[0].contains(&nid(C)),
        "{lines:#?}"
    );
    assert!(
        lines[1].contains("after") && lines[1].contains(&nid(A)),
        "{lines:#?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// A corpus beyond the system modules keeps its own protocol, listed under its id beside the
/// system modules'; the control, a corpus without one, adds no line.
#[test]
fn another_corpus_is_listed_under_its_own_id() {
    let usage = serde_json::json!({
        "window": 3, "sites": 2, "distinct": {"before": 1, "after": 0},
        "before": [{"nid": "N", "count": 2, "sample": "NPXS1/eboot.bin:fn_10:0x20"}],
        "after": [], "source": "s", "method": "m", "assumes": "a", "task": "ABI-54",
    });
    let measured = serde_json::json!({
        "schema": "ps4-abi/4", "library": "libSceX", "module": "libSceX",
        "image": {"name": "x", "sha256": "0".repeat(64), "firmware": "1.00"},
        "functions": {"F": {"nid": "F", "library": "libSceX", "address": "0x10",
                            "not_established": {"arity": "x"}, "assumptions": {}}},
    });
    let corpus = serde_json::json!({
        "schema": "ps4-abi-callers/2", "library": "libSceX",
        "corpus": {"id": "npxs", "name": "n", "images": 1, "unreadable": []},
        "callee": {"image_sha256": "0".repeat(64)},
        "functions": {"F": {"usage": usage}},
    });
    let with = atlas_choices::measured::corpus_overlay(&measured, std::slice::from_ref(&corpus));
    let dir = std::env::temp_dir();
    let open = |doc| {
        let path = NamesPath::new(dir.join("names/libSceX.yaml")).expect("a names path");
        let wb = Workbench::new(
            Session::from_parts(path, doc, None)
                .expect("opens")
                .with_tools(support::tools().clone()),
        );
        usage_lines(&wb, "F")
    };
    let lines = open(with);
    assert_eq!(1, lines.len(), "{lines:#?}");
    assert!(
        lines[0].contains("npxs") && lines[0].contains("NPXS1/eboot.bin:fn_10:0x20"),
        "{lines:#?}"
    );
    let mut bare = corpus;
    bare["functions"]["F"]
        .as_object_mut()
        .expect("a record")
        .remove("usage");
    assert!(open(atlas_choices::measured::corpus_overlay(&measured, &[bare])).is_empty());
}
