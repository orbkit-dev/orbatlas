// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The public site (ps4-abi decision-34, ABI-135): that nothing ps4-abi decision-34 keeps out reaches it, planted in
//! every input the generator reads; that a FreeBSD reference links to man.freebsd.org at its section;
//! that every page carries the notice and the attribution; that every link is relative and resolves,
//! with nothing loaded from elsewhere; that a page's address is its identity alone; and that the
//! changelog lists only what both versions measured. Each check beside the control that fails it.
//! `ps4-abi site --check`'s planted-change control is probe-cli's stale test.
//!
//! decision-22: what holds of every page is held over the site of orbdata's HEAD (`committed`);
//! what is asserted of one function, one type or one library is asserted of a data repository
//! written for the tests (`scratch`, `synthetic`: the libkernel of tests/kernel and the libSceIme of
//! tests/ime), never of an entry of orbdata's.

mod ime;
mod kernel;
mod support;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use atlas_generate::reader::{self, Paths, Site};
use atlas_generate::{manuals, site};
use serde_json::{json, Value};

fn root() -> PathBuf {
    support::root().to_path_buf()
}

/// The pinned mandoc. ⚠ Missing, it fails: `pins::mandoc` names it and the render says so.
fn mandoc() -> PathBuf {
    let m = support::pinned().mandoc.clone();
    assert!(m.is_file(), "{}: run `cargo xtask bootstrap`", m.display());
    m
}

fn repository() -> Paths {
    let r = root();
    Paths {
        measured: r.join("measured/ps4"),
        names: r.join("names"),
        external: r.join("external/ps4libdoc"),
        freebsd_man: r.join(atlas_external::freebsd_doc::DIR),
        include: r.join("include"),
    }
}

/// The site of orbdata's HEAD (support::root), and its files, once.
fn committed() -> &'static (Site, BTreeMap<String, Vec<u8>>) {
    static SITE: OnceLock<(Site, BTreeMap<String, Vec<u8>>)> = OnceLock::new();
    SITE.get_or_init(|| {
        let site = reader::site(&repository(), support::pinned())
            .expect("the committed trees give a site");
        let forbidden = site::Forbidden::load(&site, &[]).expect("the FreeBSD pages it references");
        let files = site::build(&site, &mandoc(), Some(&forbidden))
            .expect("the committed trees publish nothing decision-34 keeps out");
        (site, files)
    })
}

fn text(files: &BTreeMap<String, Vec<u8>>, path: &str) -> String {
    String::from_utf8_lossy(&files[path]).into_owned()
}

fn html(files: &BTreeMap<String, Vec<u8>>) -> impl Iterator<Item = (&String, String)> {
    files
        .iter()
        .filter(|(p, _)| p.ends_with(".html"))
        .map(|(p, b)| (p, String::from_utf8_lossy(b).into_owned()))
}

// --- the pages the site has -----------------------------------------------------------------------

/// AC #1: the index, a page per library, one per declared function (its manual page inside the
/// frame), the headers and availability.json, and a search index.
#[test]
fn the_site_has_every_page_it_promises() {
    let (site, files) = committed();
    for path in [
        reader::INDEX,
        reader::CHANGELOG,
        reader::SEARCH,
        site::STYLE,
        site::SCRIPT,
        site::LOGO,
        site::FAVICON,
    ] {
        assert!(files.contains_key(path), "no {path}");
    }
    assert!(files.contains_key("include/orbis/availability.json"));
    // Every header beside the data, published at its path.
    for f in std::fs::read_dir(root().join("include/orbis"))
        .expect("include/orbis")
        .flatten()
    {
        let path = format!("include/orbis/{}", f.file_name().to_string_lossy());
        assert!(files.contains_key(&path), "no {path}");
    }
    // ATL-18: the archive holds include/ whole, each file as include/ holds it.
    let held = atlas_generate::archive::read(&files[reader::ARCHIVE]).expect("the archive");
    let include = root().join("include");
    let mut on_disk = BTreeMap::new();
    on_disk.insert(
        "include/LICENSE-FreeBSD".to_string(),
        std::fs::read(include.join("LICENSE-FreeBSD")).expect("the FreeBSD notices"),
    );
    for f in std::fs::read_dir(include.join("orbis"))
        .expect("include/orbis")
        .flatten()
    {
        let name = f.file_name().to_string_lossy().into_owned();
        on_disk.insert(
            format!("include/orbis/{name}"),
            std::fs::read(f.path()).expect("read"),
        );
    }
    on_disk.insert(
        "include/libc-report.md".to_string(),
        std::fs::read(include.join("libc-report.md")).expect("the libc report"),
    );
    on_disk.insert(
        "UNLICENSE".into(),
        atlas_generate::UNLICENSE.as_bytes().to_vec(),
    );
    assert_eq!(held, on_disk);
    let shown = site.index.archive.as_ref().expect("the archive shown");
    assert_eq!(shown.bytes, files[reader::ARCHIVE].len());
    assert_eq!(shown.sha256, atlas_testkit::sha256(&files[reader::ARCHIVE]));
    assert!(!site.libraries.is_empty() && !site.functions.is_empty());
    for l in &site.libraries {
        assert!(files.contains_key(&reader::library_url(&l.summary.library)));
    }
    let man = root().join(atlas_generate::manuals::DIR).join("orbis/man3");
    let on_disk = std::fs::read_dir(&man).map(|d| d.count()).unwrap_or(0);
    assert_eq!(
        on_disk,
        site.functions.len(),
        "a page per manual page in man/"
    );
    for f in &site.functions {
        let page = text(files, &f.url);
        assert!(
            page.contains("<div class=\"manual\">")
                && page.contains("id=\"HISTORY\"")
                && !page.contains("id=\"EVIDENCE\"")
                && page.contains("id=\"evidence\""),
            "{}: not its manual page in the frame",
            f.url
        );
        assert_eq!(
            files[&f.manual_url],
            f.manual.as_bytes(),
            "{}: its source",
            f.url
        );
    }
    let search: Vec<Value> =
        serde_json::from_slice(&files[reader::SEARCH]).expect("search.json is JSON");
    for f in &site.functions {
        assert!(
            search.iter().any(|e| e["name"] == f.name.as_str()),
            "{} is not in the search",
            f.name
        );
    }
}

/// ATL-18, ATL-105: every page's header links the headers' archive, relative to the page;
/// the READ-ONLY badge is gone; the index says how to use it. The control: the same
/// page with no archive shown carries no link, so the link is the reader's data.
#[test]
fn every_page_links_the_headers_archive() {
    let (site, files) = committed();
    assert!(site.index.archive.is_some());
    let mut pages = 0;
    for (path, page) in html(files) {
        let root = site::root_of(path);
        let link = format!("href=\"{root}{}\" download", reader::ARCHIVE);
        assert!(page.contains(&link), "{path}: no link to the archive");
        assert!(page.contains("Download headers"), "{path}");
        assert!(
            !page.contains("READ-ONLY") && !page.contains("class=\"badge\""),
            "{path}"
        );
        pages += 1;
    }
    assert!(pages > 0, "no page");
    assert!(
        !site::STYLE_CSS.contains("badge"),
        "the badge's style is left"
    );
    let index = text(files, reader::INDEX);
    assert!(
        index.contains(&format!("tar -xzf {}", reader::ARCHIVE)),
        "{index}"
    );
    assert!(index.contains("-I\"$PWD/include\""), "{index}");
    let mut without = site.clone();
    without.index.archive = None;
    let page = site::page(&without, &mandoc(), reader::CHANGELOG)
        .expect("the changelog")
        .expect("rendered");
    assert!(!String::from_utf8_lossy(&page).contains(reader::ARCHIVE));
}

/// ps4-abi ABI-141: a function's page lists the evidence the manual page's facts leave out, each
/// sentence of the reader's, in its own collapsible section; ATL-34: the manual page's EVIDENCE lists
/// each too, and the site renders the page without it. The control: the sections above EVIDENCE
/// carry none of it, so it is the reader's data the site shows, and a page without evidence would
/// show an empty list.
#[test]
fn a_function_page_shows_the_evidence_its_manual_page_leaves_out() {
    let (site, files) = committed();
    let mut shown = 0;
    for f in &site.functions {
        assert!(!f.evidence.is_empty(), "{}: no evidence", f.url);
        let page = text(files, &f.url);
        let at = page
            .find("<details class=\"evidence\" id=\"evidence\">")
            .unwrap_or_else(|| panic!("{}: no evidence section", f.url));
        let section = &page[at..page[at..].find("</details>").map_or(page.len(), |e| at + e)];
        for sentence in &f.evidence {
            assert!(
                section.contains(&format!("<li>{}</li>", site::esc(sentence))),
                "{}: {sentence:?} not in its evidence",
                f.url
            );
            let words: String = sentence
                .split_whitespace()
                .take(6)
                .collect::<Vec<_>>()
                .join(" ");
            let evidence = &f.manual[f.manual.find("\n.Sh EVIDENCE\n").expect("EVIDENCE")..];
            for line in manuals::text_lines(sentence) {
                assert!(
                    evidence.contains(&line),
                    "{}: {line:?} not in EVIDENCE",
                    f.url
                );
            }
            if words.contains("--") || words.contains("NID") {
                continue;
            }
            assert!(
                !manuals::without_evidence(&f.manual).contains(&words),
                "{}: the manual page carries {words:?}",
                f.url
            );
            shown += 1;
        }
    }
    assert!(shown > 0, "no sentence shown");

    let mut bare = site.functions[0].clone();
    bare.evidence.clear();
    let mut one = site.clone();
    one.functions = vec![bare];
    let files = site::render(&one, &mandoc()).expect("renders");
    let page = text(&files, &one.functions[0].url);
    assert!(page.contains("<ul>\n\n</ul>\n</details>"), "{page}");
}

// --- what never leaves ----------------------------------------------------------------------------

/// A data repository written for the tests (decision-22: no entry of orbdata's): the libkernel of
/// tests/kernel, with `getpid` beside its exports (an export without the sce prefix a pinned page
/// makes libc's), and libSceIme's measurement of tests/ime with the test names document as `edit`
/// changes it; include/ generated from it with `plant` appended to libSceIme.h, and the libc report.
struct Scratch(atlas_testkit::temp::TempDir);

fn scratch(
    _name: &str,
    edit: &dyn Fn(&mut serde_json::Map<String, Value>),
    plant: &str,
) -> (Scratch, Paths) {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    kernel::write_project(&dir);
    // getpid, linked by libc: measured beside libkernel's exports, and named by its module table.
    let ps4 = dir.join("measured/ps4");
    let mut kernel: Value = atlas_format::layout::read(&ps4, "libkernel").expect("read");
    let getpid = atlas_shared::nid("getpid");
    kernel["functions"][&getpid] = json!({
        "nid": getpid, "library": "libkernel", "address": "0x1f00",
        "returns": [{"by": "instruction", "bits": 32, "at": "0x1f04", "ret_at": "0x1f08",
                     "import_value": false, "thread_value": false, "task": "ABI-18"}],
        "variadic": {"value": false, "method": "a test", "task": "ABI-6"},
        "assumptions": {"ceiling_from_first_call": null, "import_call_returns": "placeholder"},
        "not_established": {"arity": "written for the tests"}});
    support::write_library(&ps4, &kernel);
    let table = dir.join("external/ps4libdoc/system/common/lib/libkernel.sprx.json");
    let mut doc: Value =
        serde_json::from_str(&std::fs::read_to_string(&table).expect("read")).expect("JSON");
    doc["libraries"][0]["symbols"]
        .as_array_mut()
        .expect("symbols")
        .push(json!([getpid, "1.05-9.00", "getpid"]));
    std::fs::write(&table, doc.to_string()).expect("write");

    let lib = "libSceIme";
    support::write_library(&ps4, &ime::measured());
    let names_text = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
        .expect("the test names document");
    let mut doc = atlas_choices::names::read(&names_text).expect("the names file reads");
    edit(&mut doc);
    std::fs::write(
        dir.join(format!("names/{lib}.yaml")),
        atlas_choices::names::write(&doc, &atlas_choices::names::preamble(&names_text)),
    )
    .expect("write names");
    let paths = Paths {
        measured: dir.join("measured/ps4"),
        names: dir.join("names"),
        external: dir.join("external/ps4libdoc"),
        freebsd_man: dir.join(atlas_external::freebsd_doc::DIR),
        include: dir.join("include"),
    };
    std::fs::create_dir_all(dir.join("include/orbis")).expect("mkdir");
    let headers =
        atlas_generate::outputs::headers(&paths, support::pinned(), atlas_format::firmware::ROWS)
            .unwrap_or_else(|e| panic!("{e}"));
    for (file, mut text) in headers {
        if file == format!("{lib}.h") {
            text.push_str(plant);
        }
        let tree = if file == "LICENSE-FreeBSD" {
            "include"
        } else {
            "include/orbis"
        };
        std::fs::write(dir.join(tree).join(file), text).expect("write a header");
    }
    std::fs::write(
        dir.join("include/libc-report.md"),
        atlas_generate::outputs::libc_report(&paths, support::pinned())
            .unwrap_or_else(|e| panic!("{e}")),
    )
    .expect("write the libc report");
    (Scratch(dir), paths)
}

/// The site of [`scratch`]'s data, as it would be were nothing to hold a text of names/ where it
/// is written (atl-107.97): the generator refuses `texts` before it writes a page, so the data
/// holds a word in the place of each, and the site's pages have the text put back.
fn planted(
    edit: &dyn Fn(&mut serde_json::Map<String, Value>),
    plant: &str,
    texts: &[&str],
) -> (Scratch, Site) {
    let word = |i: usize| format!("planted{i}text");
    let hidden = |doc: &mut serde_json::Map<String, Value>| {
        edit(doc);
        let refused = |doc: &serde_json::Map<String, Value>| {
            atlas_choices::names::document_faults(doc, &Value::Null)
                .iter()
                .any(|f| f.code == atlas_choices::published::NOT_PUBLISHABLE)
        };
        assert_eq!(!texts.is_empty(), refused(doc), "{texts:?}");
        fn hide(value: &mut Value, put: &dyn Fn(&str) -> String) {
            match value {
                Value::String(s) => *s = put(s),
                Value::Array(a) => a.iter_mut().for_each(|v| hide(v, put)),
                Value::Object(o) => o.values_mut().for_each(|v| hide(v, put)),
                _ => {}
            }
        }
        let put = |s: &str| {
            let each = texts.iter().enumerate();
            each.fold(s.to_string(), |s, (i, t)| s.replace(t, &word(i)))
        };
        doc.values_mut().for_each(|v| hide(v, &put));
        assert!(!refused(doc), "a text is left: {texts:?}");
    };
    let (dir, paths) = scratch("planted", &hidden, plant);
    let mut site = reader::site(&paths, support::pinned()).expect("the planted inputs are a site");
    let back = |s: &mut String| {
        for (i, t) in texts.iter().enumerate() {
            *s = s.replace(&word(i), t);
        }
    };
    for f in &mut site.functions {
        back(&mut f.manual);
        f.evidence.iter_mut().for_each(back);
    }
    for t in &mut site.types {
        t.evidence.iter_mut().for_each(back);
    }
    for file in site.downloads.values_mut() {
        if let Ok(mut text) = String::from_utf8(file.clone()) {
            back(&mut text);
            *file = text.into_bytes();
        }
    }
    let left = format!("{:?}{:?}{:?}", site.functions, site.types, site.libraries);
    assert!(!left.contains("planted0text"), "a word is left");
    (dir, site)
}

/// The site of [`scratch`]'s data as it is, and its files, once.
fn synthetic() -> &'static (Site, BTreeMap<String, Vec<u8>>) {
    static SITE: OnceLock<(Site, BTreeMap<String, Vec<u8>>)> = OnceLock::new();
    SITE.get_or_init(|| {
        let (dir, paths) = scratch("synthetic", &|_| {}, "");
        let site = reader::site(&paths, support::pinned()).expect("the synthetic data is a site");
        let forbidden = site::Forbidden::load(&site, &[]).expect("the FreeBSD pages it references");
        let files = site::build(&site, &mandoc(), Some(&forbidden)).expect("published");
        drop(dir);
        (site, files)
    })
}

fn entry<'d>(doc: &'d mut serde_json::Map<String, Value>, name: &str) -> &'d mut Value {
    doc.get_mut("functions")
        .and_then(Value::as_array_mut)
        .and_then(|fs| fs.iter_mut().find(|f| f["function"] == name))
        .unwrap_or_else(|| panic!("no {name}"))
}

/// Twelve words of the DESCRIPTION of FreeBSD's munmap(2), as the pinned tree has it.
fn freebsd_sentence() -> String {
    let docs = kernel::pinned_docs();
    let page = docs
        .trees
        .iter()
        .flat_map(|t| atlas_external::freebsd_doc::page_paths(t, "munmap", "2"))
        .next()
        .expect("munmap(2) in a pinned tree");
    let text = std::fs::read_to_string(page).expect("munmap.2");
    let rendered = atlas_external::mdoc::render(&site::prose(&text))
        .text(200)
        .join(" ");
    let at = rendered.find("DESCRIPTION").expect("a DESCRIPTION");
    rendered[at + "DESCRIPTION".len()..]
        .split_whitespace()
        .take(12)
        .collect::<Vec<_>>()
        .join(" ")
}

const LISTING: &str = "149e0  push  rbp";
const GHIDRA: &str = "undefined8 FUN_00101a20(long param_1) { uVar1 = 0; }";
const BYTES: &str = "48 89 e5 41 57 41 56 53";
const HOST: &str = "/Users/planted/ps4-abi-store/ps4/firmware/11.00/libSceIme.sprx";
const KLOG: &str = "09:41:07.512 <118>run.begin hello abcdef0123456789";
const HEADER_HOST: &str = "\n/* /home/planted/.cache/ps4-abi-modules/11.00 */\n";

/// Model readings publish their identity at every declaration source, with the quotation
/// retained in the input. Controls restore each full source to its evidence page: decision-34
/// must refuse it. Headers retain ATL-34's evidence links instead of duplicating that evidence.
#[test]
fn model_readings_publish_identity_without_disassembly() {
    let source = |part: &[&str], model: &str, at: &str| {
        json!({
            "for": part, "kind": "model-reading", "model": model,
            "image": "libSceIme.sprx", "at": at, "insn": "mov eax, 1"
        })
    };
    let sources = [
        source(&["returns"], "synthetic/function", "0x1010"),
        source(&["name", "type"], "synthetic/parameter", "0x1020"),
        source(&["arity"], "synthetic/arity", "0x1030"),
        source(&["structure"], "synthetic/structure", "0x1040"),
        source(&["name", "type"], "synthetic/field", "0x1050"),
        source(&["returns"], "synthetic/unspecified", "0x1060"),
    ];
    let (scratch, paths) = scratch(
        "model-readings",
        &|doc| {
            let init = entry(doc, "sceImeParamInit");
            init["sources"] = json!([sources[0]]);
            init["params"][0]["sources"] = json!([sources[1]]);
            init["arity"] = json!({"value": 1, "sources": [sources[2]]});
            doc["structures"][0]["sources"] = json!([sources[3]]);
            doc["structures"][0]["fields"][0]["sources"] = json!([sources[4]]);
            entry(doc, "sceImeClose")["sources"] = json!([sources[5]]);
        },
        "",
    );
    let site = reader::site(&paths, support::pinned()).expect("model sources generate");
    let forbidden = site::Forbidden::load(&site, &[]).expect("forbidden");
    let files = site::build(&site, &mandoc(), Some(&forbidden)).expect("the site publishes");
    let header = text(&files, "include/orbis/libSceIme.h");
    assert!(header.contains("libSceIme/sceImeParamInit.html#evidence"));
    assert!(header.contains("types/SceImeParam.html#evidence"));
    for (i, source) in sources.iter().enumerate() {
        let page = if (3..=4).contains(&i) {
            "types/SceImeParam.html"
        } else if i == 5 {
            "libSceIme/sceImeClose.html"
        } else {
            "libSceIme/sceImeParamInit.html"
        };
        let published = atlas_choices::names::describe_published_source(source);
        let html = site::visible(&text(&files, page));
        let details = ["model", "image", "at"].map(|key| source[key].as_str().unwrap());
        let has_identity = |text: &str| details.iter().all(|detail| text.contains(detail));
        assert!(has_identity(&html), "{page}: {html}");
        for detail in details {
            assert!(!has_identity(&html.replace(detail, "")), "{page}: {detail}");
        }
        assert!(html.contains(&published), "{page}: {published}");
        // Function, parameter and arity evidence also appears in the manual's EVIDENCE.
        if i < 3 || i == 5 {
            let name = if i == 5 {
                "sceImeClose"
            } else {
                "sceImeParamInit"
            };
            let man = text(&files, &format!("man/orbis/man3/{name}.3"));
            assert!(
                man.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(&published),
                "{man}"
            );
            assert!(!man.contains("mov eax, 1"));
        }
        // Restore exactly what the old shared formatter wrote, through the real build gate.
        let mut restored = site.clone();
        let evidence = if (3..=4).contains(&i) {
            &mut restored
                .types
                .iter_mut()
                .find(|t| t.name == "SceImeParam")
                .unwrap()
                .evidence
        } else {
            &mut restored
                .functions
                .iter_mut()
                .find(|f| f.url == page)
                .unwrap()
                .evidence
        };
        evidence.push(atlas_choices::names::describe_source(source));
        let refused =
            site::build(&restored, &mandoc(), Some(&forbidden)).expect_err("quotation refused");
        assert!(
            refused.contains(&format!("{page}: disassembly:")),
            "{refused}"
        );
    }
    for (path, bytes) in &files {
        if path.ends_with(".html") || path.ends_with(".h") || path.ends_with(".3") {
            assert!(
                !String::from_utf8_lossy(bytes).contains("mov eax, 1"),
                "{path}"
            );
        }
    }
    let stored = std::fs::read_to_string(scratch.0.join("names/libSceIme.yaml")).unwrap();
    assert_eq!(
        stored.matches("\"insn\": \"mov eax, 1\"").count(),
        sources.len()
    );
}

/// Authored notes are a separate route into published evidence; source projection does not
/// scrub that prose. Control: the same synthetic pages without these notes contain no listing.
#[test]
fn authored_notes_are_separate_publication_inputs() {
    for note in [
        LISTING,
        "149e0  push  rbp;",
        "0x149e0: push rbp.",
        "0X149E0:\tPUSH\tRBP",
        "000149e0\t55\tpush\trbp;",
        "(149e0: push rbp)",
        "`149e0 push rbp`",
        "0x149e0 mov qword ptr fs:[0], rax",
        "0x149e0 mov qword ptr gs:[0], rax",
    ] {
        let (_scratch, site) = planted(
            &|doc| {
                entry(doc, "sceImeParamInit")["params"][0]["note"] = json!(note);
                doc["structures"][0]["fields"][0]["note"] = json!(note);
            },
            "",
            &[note],
        );
        let forbidden = site::Forbidden::load(&site, &[]).unwrap();
        let refused = site::build(&site, &mandoc(), Some(&forbidden)).expect_err("notes refused");
        // Control for each planted shape: removing the filter publishes it through both routes.
        let files = site::build(&site, &mandoc(), None).unwrap();
        let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        for path in ["libSceIme/sceImeParamInit.html", "types/SceImeParam.html"] {
            assert!(
                refused.contains(&format!("{path}: disassembly:")),
                "{note}: {refused}"
            );
            assert!(flat(&site::visible(&text(&files, path))).contains(&flat(note)));
            assert!(!flat(&site::visible(&text(&synthetic().1, path))).contains(&flat(note)));
        }
    }
}

/// Punctuation and whitespace cannot hide a listing. Each shape has controls removing its
/// address or mnemonic, so instruction prose without a listing still passes decision-34.
#[test]
fn listing_shapes_are_refused_with_address_and_mnemonic_removal_controls() {
    let forbidden = site::Forbidden::default();
    let found = |text: &str| {
        site::leaks(
            &[("a.html".into(), text.as_bytes().to_vec())].into(),
            &forbidden,
        )
    };
    for address in [
        "149e0", "149e0:", "0x149e0", "0x149e0:", "0X149E0:", "000149e0", "(149e0:",
    ] {
        for space in [" ", "  ", "\t", " \t "] {
            for punctuation in [
                "", ",", ";", ".", ":", ")", "\"", "'", "`", "]", "}", "!", "?", "”", "’", "…",
                "。",
            ] {
                for (mnemonic, operand) in [
                    ("push", "rbp"),
                    ("'PUSH'", "%RBP"),
                    ("pop", "r8d"),
                    ("movaps", "xmm0"),
                    ("vmovaps", "ymm1"),
                    ("call", "0x1200"),
                    ("push", "0x1200"),
                    ("jmp", "0x1200"),
                    ("je", "0x1200"),
                    ("or", "rax, 0x1200"),
                    ("and", "[rbp], rax"),
                    ("not", "rax"),
                    ("test", "eax, eax"),
                    ("add", "rax, 0x1200"),
                    ("sub", "rax, 0x1200"),
                    ("xor", "eax, eax"),
                    ("mov", "0x1200, %rax"),
                    ("add", "0x1200, %eax"),
                    ("mov", "rax, [0x1200]"),
                    ("add", "eax, [0x1200]"),
                    ("mov", "0x1200, (%rax)"),
                    ("add", "0x1200, (%rax)"),
                    ("mov", "0x1200,%rax"),
                    ("add", "0x1200,%eax"),
                    ("mov", "[rbp]"),
                    ("mov", "["),
                    ("mov", "qword"),
                    ("mov", "qword ptr fs:[0], rax"),
                    ("mov", "qword ptr gs:[0], rax"),
                    ("mov", "fs:[0x28], rax"),
                    ("mov", "gs:[rax + rcx * 4 - 16], rax"),
                    ("mov", "BYTE PTR FS:[rbp+8], 1"),
                    ("mov", "word gs:[rcx*2], ax"),
                    ("mov", "dword ptr fs:[4*rcx+rbp-16], eax"),
                    ("movaps", "xmmword ptr gs:[rax+rcx*8], xmm0"),
                    ("vmovaps", "ymmword ptr fs:[rax+8*rcx], ymm1"),
                    ("vmovaps", "zmmword ptr gs:[rax+rcx*8], zmm0"),
                    ("vmovaps", "zmm0, zmmword ptr fs:[rax+rcx*8]"),
                    ("mov", "fs:[rax*0x4], rax"),
                    ("mov", "qword ptr gs:[0X8*rcx], rax"),
                    ("mov", "[fs:0], rax"),
                    ("mov", "[gs:rax+rcx*4], rax"),
                    ("mov", "qword ptr [fs:0], rax"),
                    ("mov", "fs:0x28, rax"),
                    ("mov", "FS:0X28, rax"),
                    ("mov", "fs:-0x10, rax"),
                    ("mov", "qword ptr gs:0x28, rax"),
                    ("mov", "fs:output_slot, rax"),
                    ("mov", "cs:[0x28], rax"),
                    ("mov", "ds:[rax], rax"),
                    ("mov", "es:[rcx*2], rax"),
                    ("mov", "ss:[rbp-8], rax"),
                    ("mov", "QWORD PTR GS : [ rax + 4 * rcx - 16 ], rax"),
                    ("ret", ""),
                ] {
                    let instruction = if operand.is_empty() {
                        format!("{mnemonic}{punctuation}")
                    } else {
                        format!("{mnemonic}{space}{operand}{punctuation}")
                    };
                    for bytes in ["", "55 "] {
                        let listing = format!("{address}{space}{bytes}{instruction}");
                        let leaks = found(&listing);
                        assert!(
                            leaks.iter().any(|l| l.kind == site::DISASSEMBLY),
                            "{listing:?}: {leaks:?}"
                        );
                        assert!(
                            found(&format!("{bytes}{instruction}")).is_empty(),
                            "address removed: {listing:?}"
                        );
                        assert!(
                            found(&format!(
                                "{address}{space}{bytes}instruction{space}{operand}{punctuation}"
                            ))
                            .is_empty(),
                            "mnemonic removed: {listing:?}"
                        );
                    }
                }
            }
        }
    }
}

/// AC #2: every forbidden kind, planted in the inputs the generator reads — a names file's prose,
/// which the manual page carries, and a header offered to download — is refused, each named. The
/// control is the same generator without the filter: every planted text is in its files.
#[test]
fn nothing_decision_34_keeps_out_reaches_the_site() {
    let freebsd = freebsd_sentence();
    // A reading of the image backs a doc (ps4-abi decision-24): the planted prose is sourced like any other.
    let reading = |parts: &[&str]| json!({"for": parts, "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"});
    let edit = |doc: &mut serde_json::Map<String, Value>| {
        let open = entry(doc, "sceImeOpen");
        open["doc"] = json!(LISTING);
        open["returns_doc"] = json!(BYTES);
        open["see_also"] = json!(["munmap(2)"]);
        open["sources"]
            .as_array_mut()
            .expect("sources")
            .push(reading(&["doc", "returns_doc"]));
        let panel = entry(doc, "sceImeGetPanelSize");
        panel["doc"] = json!(GHIDRA);
        panel["returns_doc"] = json!(freebsd.clone());
        panel["sources"]
            .as_array_mut()
            .expect("sources")
            .push(reading(&["doc", "returns_doc"]));
        let close = entry(doc, "sceImeClose");
        close["doc"] = json!(KLOG);
        close["errors"] = json!([{"code": "EINVAL", "text": HOST}]);
        close["sources"]
            .as_array_mut()
            .expect("sources")
            .push(reading(&["doc", "errors"]));
    };
    let (_scratch, site) = planted(&edit, HEADER_HOST, &[LISTING, BYTES, GHIDRA, KLOG, HOST]);
    let forbidden = site::Forbidden::load(&site, &[]).expect("forbidden");
    assert!(
        !forbidden.freebsd.is_empty(),
        "munmap(2) is referenced, so its text is held"
    );

    let refused = site::build(&site, &mandoc(), Some(&forbidden)).expect_err("refused");
    for (kind, file) in [
        (site::DISASSEMBLY, "libSceIme/sceImeOpen.html"),
        (site::INSTRUCTION_BYTES, "libSceIme/sceImeOpen.html"),
        (site::GHIDRA_C, "libSceIme/sceImeGetPanelSize.html"),
        (site::FREEBSD_TEXT, "libSceIme/sceImeGetPanelSize.html"),
        (site::RAW_KLOG, "libSceIme/sceImeClose.html"),
        (site::HOST_PATH, "libSceIme/sceImeClose.html"),
        (site::HOST_PATH, "include/orbis/libSceIme.h"),
        // ATL-18: and the archive of include/ that holds it.
        (
            site::HOST_PATH,
            "orbis-headers.tar.gz:include/orbis/libSceIme.h",
        ),
        (site::RAW_KLOG, "man/orbis/man3/sceImeClose.3"),
    ] {
        assert!(
            refused.contains(&format!("  {file}: {kind}: ")),
            "{kind} in {file} not refused:\n{refused}"
        );
    }

    // The control: without the filter, every planted text is published.
    let files = site::build(&site, &mandoc(), None).expect("unfiltered");
    let everything: String = files
        .iter()
        .map(|(p, b)| {
            let t = String::from_utf8_lossy(b).into_owned();
            if p.ends_with(".html") {
                site::visible(&t)
            } else {
                t
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    // A function named in prose is an `.Fn` (`<code class="Fn">munmap</code>()`), which
    // `visible` reads as `munmap ()`: the planted sentence's `munmap()` is that text.
    let flat = everything
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" ()", "()");
    let held = atlas_generate::archive::read(&files[reader::ARCHIVE]).expect("the archive");
    assert!(
        String::from_utf8_lossy(&held["include/orbis/libSceIme.h"]).contains(HEADER_HOST.trim()),
        "control: the archive holds the planted header"
    );
    for planted in [
        LISTING,
        GHIDRA,
        BYTES,
        HOST,
        KLOG,
        HEADER_HOST.trim(),
        &freebsd,
    ] {
        let planted = planted.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(&planted),
            "control: {planted:?} is not published unfiltered"
        );
    }
}

/// What a text says that no file may publish, and what no manual page's section says.
const SHAPES: &str = "It does 149e0 push rbp first, FUN_00101a20, then bytes 0x39, 0x80, 0x82, \
                      0x83, 0x84, 0x85, 0x86, 0x87, 0x88 of /Users/planted/dump/tiny.sprx, and \
                      prints 09:41:07.512 <118>tiny begins.";
const LEARNED: &str = "Its method, ABI-43 of decision-24, reads address 0x98 in run \
                       2026-01-02-tiny-1b on firmware 11.00.";
const NEAR: &str = "It does push one of 1490 items first, a variable of offset 0x98, then bytes \
                    0x39, and 0x80 to 0x88 of /system/common/lib/tiny.sprx, for SDK 11.00.";

/// `shapes` in every kind of text that is published and `learned` in every one of a manual page's
/// section: libSceIme's test names with them, and what check says of each text, by where it is.
fn with_texts(doc: &mut serde_json::Map<String, Value>, shapes: &str, learned: &str) {
    let reading = |parts: &[&str]| json!({"for": parts, "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"});
    let both = format!("{shapes} {learned}");
    let open = entry(doc, "sceImeOpen");
    open["doc"] = json!(both);
    open["errors"] = json!([{"code": "EINVAL", "text": both}]);
    open["sources"]
        .as_array_mut()
        .expect("sources")
        .push(reading(&["doc", "errors"]));
    let size = entry(doc, "sceImeGetPanelSize");
    size["returns_doc"] = json!(both);
    size["sources"]
        .as_array_mut()
        .expect("sources")
        .push(reading(&["returns_doc"]));
    let width = &mut size["params"][1];
    width["doc"] = json!(both);
    width["sources"]
        .as_array_mut()
        .expect("sources")
        .push(reading(&["doc"]));
    doc["structures"][0]["fields"][0]["note"] = json!(shapes);
    doc.insert(
        "constants".into(),
        json!([{"set": "SceImeTiny", "kind": "enum", "base": "int32_t", "values": [
            {"value": 1, "name": "SCE_IME_TINY", "sources": [
                {"for": ["name"], "kind": "sony-string", "image": "libSceIme.sprx",
                 "at": "0x1000", "text": shapes}]}]}]),
    );
}

/// atl-107.97: what check refuses of a text is what the generator publishes where nothing holds it:
/// each text planted is refused by check with every kind it shows, is in a file of the site built
/// without the filter, and is refused by the filter and by the rule of the pages. Texts near them
/// are let through by all three.
#[test]
fn a_text_check_refuses_is_published_without_the_rule_and_a_near_text_passes_all() {
    use atlas_choices::published::{learned, NOT_PUBLISHABLE};
    let shapes = [
        site::DISASSEMBLY,
        site::GHIDRA_C,
        site::INSTRUCTION_BYTES,
        site::HOST_PATH,
        site::RAW_KLOG,
    ];
    let learned = [
        learned::TASK,
        learned::DECISION,
        learned::METHOD,
        learned::ADDRESS,
        learned::RUN,
        learned::FIRMWARE,
    ];
    let refused = std::cell::RefCell::new(BTreeMap::<String, usize>::new());
    let header = std::cell::RefCell::new(String::new());
    let site_of = |shapes: &str, learned: &str| {
        refused.borrow_mut().clear();
        let edit = |doc: &mut serde_json::Map<String, Value>| {
            with_texts(doc, shapes, learned);
            for f in atlas_choices::names::document_faults(doc, &Value::Null) {
                assert_eq!(f.code, NOT_PUBLISHABLE, "{f:?}");
                *refused.borrow_mut().entry(f.at).or_default() += 1;
            }
            // What the header writes of the constant, held by nothing.
            let families = atlas_choices::names::FamiliesOf(support::pinned().headers());
            *header.borrow_mut() =
                atlas_generate::generate::set_block(doc, "names", &families, "SceImeTiny", None)
                    .join("\n");
        };
        let texts = [shapes, learned];
        let texts = if shapes == NEAR { &[][..] } else { &texts };
        let (_scratch, site) = planted(&edit, "", texts);
        site
    };
    let of_pages = |files: &BTreeMap<String, Vec<u8>>| -> Vec<atlas_generate::manuals::Learned> {
        ["sceImeOpen", "sceImeGetPanelSize"]
            .iter()
            .flat_map(|f| {
                let page = text(files, &format!("man/orbis/man3/{f}.3"));
                atlas_generate::manuals::how_learned(&page).expect("a page")
            })
            .collect()
    };

    let site = site_of(SHAPES, LEARNED);
    let all = shapes.len() + learned.len();
    let expected: BTreeMap<String, usize> = [
        ("functions.sceImeOpen.doc", all),
        ("functions.sceImeOpen.errors[0].text", all),
        ("functions.sceImeGetPanelSize.returns_doc", all),
        ("functions.sceImeGetPanelSize.params[1].doc", all),
        ("structures.SceImeParam.fields[0].note", shapes.len()),
        ("constants[0].values[0].sources[0]", shapes.len()),
    ]
    .map(|(at, n)| (at.to_string(), n))
    .into();
    assert_eq!(expected, *refused.borrow());
    let files = site::build(&site, &mandoc(), None).expect("unfiltered");
    let flat = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let published = |path: &str, what: &str| {
        let shown = flat(&site::visible(&text(&files, path)));
        shown.matches(&flat(what)).count()
    };
    for page in [
        "libSceIme/sceImeOpen.html",
        "libSceIme/sceImeGetPanelSize.html",
    ] {
        assert!(
            published(page, &format!("{SHAPES} {LEARNED}")) >= 2,
            "{page}"
        );
    }
    let line = flat(&header.borrow());
    assert!(
        line.contains(&format!(
            "sony-string libSceIme.sprx 0x1000 {}",
            flat(SHAPES)
        )),
        "{line}"
    );
    let fields: Vec<_> = files
        .keys()
        .filter(|p| p.ends_with("SceImeParam.html") && published(p, SHAPES) > 0)
        .collect();
    assert_eq!(fields.len(), 1, "the field's note is on its type's page");
    let forbidden = site::Forbidden::load(&site, &[]).expect("forbidden");
    let filtered = site::build(&site, &mandoc(), Some(&forbidden)).expect_err("refused");
    for kind in shapes {
        for path in [
            "libSceIme/sceImeOpen.html",
            "libSceIme/sceImeGetPanelSize.html",
            fields[0],
        ] {
            assert!(
                filtered.contains(&format!("  {path}: {kind}: ")),
                "{kind} in {path}"
            );
        }
    }
    let constant: BTreeMap<String, Vec<u8>> =
        [("include/orbis/a.h".to_string(), line.into_bytes())].into();
    let leaked: Vec<_> = site::leaks(&constant, &forbidden)
        .iter()
        .map(|l| l.kind)
        .collect();
    assert_eq!(shapes.len(), leaked.len(), "{leaked:?}");
    let said = of_pages(&files);
    for (section, texts) in [("DESCRIPTION", 2), ("RETURN VALUES", 1), ("ERRORS", 1)] {
        for what in learned {
            let found = said
                .iter()
                .filter(|l| l.section == section && l.what == what);
            assert_eq!(texts, found.count(), "{what} in {section}: {said:?}");
        }
    }

    let site = site_of(NEAR, NEAR);
    assert_eq!(BTreeMap::new(), *refused.borrow());
    let files = site::build(&site, &mandoc(), Some(&forbidden)).expect("published");
    let open = flat(&site::visible(&text(&files, "libSceIme/sceImeOpen.html")));
    assert!(open.contains(&flat(NEAR)), "{open}");
    assert_eq!(
        Vec::<atlas_generate::manuals::Learned>::new(),
        of_pages(&files)
    );
}

/// Each detector against legitimate text the site does carry: a method that describes instructions
/// in prose, a caller label, a digest, a console path, a firmware's time of a run, FreeBSD's name.
#[test]
fn what_the_site_legitimately_says_is_no_leak() {
    let forbidden = site::Forbidden::new(vec!["/Users/someone".into()], &[]);
    let fine = "the errno-wrapper template: push rbp; mov rbp,rsp; test eax,eax; js to a call of \
                the errno function, lea ecx,[rax-0x7ffe0000]. libSceHttp.sprx:fn_19e30:0x19e89 at \
                0x149e0. sha256 b3e13917da66a8d0c3 /system/common/lib/libkernel.sprx ended at \
                09:41:02.517 with done. FreeBSD's munmap(2), 1024 and 2048 bytes. undefined behaviour. \
                SDK choices (ja 0x05000000 at 0x402 in 0x300; jb 0x04000000 at 0x420 in 0x300)";
    let files: BTreeMap<String, Vec<u8>> =
        [("a.html".to_string(), fine.as_bytes().to_vec())].into();
    assert_eq!(Vec::<site::Leak>::new(), site::leaks(&files, &forbidden));
    // The control: the same file with a listing line in it.
    let planted: BTreeMap<String, Vec<u8>> = [(
        "a.html".to_string(),
        format!("{fine}   149e0  mov  rbp, rsp").into_bytes(),
    )]
    .into();
    let found = site::leaks(&planted, &forbidden);
    assert_eq!(1, found.len(), "{found:?}");
    assert_eq!(site::DISASSEMBLY, found[0].kind);
}

/// English mnemonics between values are prose, not instructions with an immediate destination.
/// Control: replacing that destination with a register makes a planted listing.
#[test]
fn mnemonic_words_between_values_are_not_listing_operands() {
    let forbidden = site::Forbidden::default();
    for mnemonic in [
        "or", "and", "not", "test", "add", "sub", "xor", "neg", "mul", "div", "inc", "dec", "pop",
    ] {
        for punctuation in ["", ".", ";"] {
            let leaks = |operand: &str| {
                site::leaks(
                    &[(
                        "a.html".into(),
                        format!("Returns 0x80020001 {mnemonic} {operand}{punctuation}")
                            .into_bytes(),
                    )]
                    .into(),
                    &forbidden,
                )
            };
            assert!(leaks("0x80020002").is_empty(), "{mnemonic}{punctuation}");
            assert!(
                leaks("rax").iter().any(|l| l.kind == site::DISASSEMBLY),
                "register control: {mnemonic}{punctuation}"
            );
        }
    }
}

/// Only comma-separated operands in one syntax can turn numeric alternatives into a listing.
/// Each passing fragment is paired with a register/memory syntax control that must refuse.
#[test]
fn operand_lists_end_at_prose_with_comma_and_syntax_controls() {
    let forbidden = site::Forbidden::default();
    let found = |operands: &str| {
        site::leaks(
            &[(
                "a.html".into(),
                format!("0x149e0 mov {operands}").into_bytes(),
            )]
            .into(),
            &forbidden,
        )
    };
    for (prose, listing) in [
        ("0x1200 %rax", "0x1200, %rax"),
        ("0x1200 (%rax)", "0x1200, (%rax)"),
        ("0x1200, 100%", "0x1200, %rax"),
        ("0x1200, %output", "0x1200, %rax"),
        ("0x1200. %rax", "0x1200, %rax"),
        ("0x1200; (%rax)", "0x1200, (%rax)"),
        ("0x1200, failures", "0x1200, 16(%rax, %rcx, 4)"),
        ("$4, output", "$4, -16(%rax,%rcx,4)"),
        ("$4, rax", "$4, %rax"),
        ("0x1200, [100%]", "0x1200, [rbp+rcx*4-0x10]"),
        ("0x1200, fs:[100%]", "0x1200, fs:[rax]"),
        ("0x1200, qword ptr gs:100%", "0x1200, qword ptr gs:[output]"),
        ("0x1200, fs:[rax*3]", "0x1200, fs:[rax*4]"),
        ("0x1200, gs:[3*rax]", "0x1200, gs:[4*rax]"),
    ] {
        assert!(found(prose).is_empty(), "{prose}");
        assert!(
            found(listing).iter().any(|l| l.kind == site::DISASSEMBLY),
            "listing control: {listing}"
        );
    }
}

/// A valid operand prefix remains a listing when prose follows it. Address and mnemonic
/// removal controls distinguish the parsed instruction from ordinary instruction prose.
#[test]
fn operand_list_prefixes_refuse_with_address_and_mnemonic_removal_controls() {
    let forbidden = site::Forbidden::default();
    let found = |text: &str| {
        site::leaks(
            &[("a.html".into(), text.as_bytes().to_vec())].into(),
            &forbidden,
        )
    };
    for operands in [
        "rax, 0x1200. 100% of failures leave output unchanged.",
        "%rax, %rcx; 100% of failures leave output unchanged.",
        "qword ptr [rbp + rcx * 4 - 16], rax",
        "QWORD PTR [ rbp + output_slot ], rax",
        "[rbp + 8], 4",
        "[output_slot], 4",
        "$4, 0x1200",
        "$4, (,%rcx,8)",
        "16(%rax, %rcx, 4), %rdx",
        "-16(%rax), %rdx",
        "output_slot(%rax), %rdx",
        "rax, output unchanged",
        "%rax, 100% of failures",
    ] {
        let listing = format!("0x149e0 mov {operands}");
        assert!(
            found(&listing).iter().any(|l| l.kind == site::DISASSEMBLY),
            "{listing}"
        );
        assert!(found(&format!("mov {operands}")).is_empty(), "{listing}");
        assert!(
            found(&format!("0x149e0 instruction {operands}")).is_empty(),
            "{listing}"
        );
    }
}

/// The real returns_doc publication route accepts value alternatives and subsequent percentage
/// prose with either sentence ending.
/// Control: the same documentation containing a listing still refuses through the build gate.
#[test]
fn return_value_alternatives_publish_with_listing_controls() {
    for (punctuation, continuation) in [
        (".", ""),
        (";", ""),
        (".", " 100% of failures leave the output unchanged."),
        (";", " 100% of failures leave the output unchanged."),
    ] {
        let prose = format!("Returns 0x80020001 or 0x80020002{punctuation}{continuation}");
        for doc in [&prose, "0x149e0: or eax, 0x80020002;"] {
            let texts: &[&str] = if doc == prose { &[] } else { &[doc] };
            let (_scratch, site) = planted(
                &|names| {
                    let function = entry(names, "sceImeOpen");
                    function["returns_doc"] = json!(doc);
                    function["sources"].as_array_mut().unwrap().push(json!({
                        "for": ["returns_doc"], "kind": "reading",
                        "image": "libSceIme.sprx", "at": "0x1000"
                    }));
                },
                "",
                texts,
            );
            let forbidden = site::Forbidden::load(&site, &[]).unwrap();
            let result = site::build(&site, &mandoc(), Some(&forbidden));
            let path = "libSceIme/sceImeOpen.html";
            if doc == prose {
                let files = result.expect("return alternatives publish");
                let visible = site::visible(&text(&files, path));
                let flat = visible.split_whitespace().collect::<Vec<_>>().join(" ");
                assert!(flat.contains(&prose), "{flat}");
            } else {
                let refused = result.expect_err("listing control refused");
                assert!(
                    refused.contains(&format!("{path}: disassembly:")),
                    "{refused}"
                );
            }
        }
    }
}

/// Decimal numbers alone do not turn push/call/branch words into listings. Controls supply
/// an explicit hexadecimal target, AT&T immediate syntax or an instruction-byte column.
#[test]
fn decimal_direct_targets_need_listing_evidence_with_controls() {
    let forbidden = site::Forbidden::default();
    let found = |text: &str| {
        site::leaks(
            &[("a.html".into(), text.as_bytes().to_vec())].into(),
            &forbidden,
        )
    };
    for mnemonic in ["push", "call", "jmp", "je", "jne"] {
        for number in ["0", "1", "16", "-1", "+16"] {
            for punctuation in ["", ".", ";"] {
                let instruction = format!("{mnemonic} {number}{punctuation}");
                assert!(
                    found(&format!("1024 {instruction}")).is_empty(),
                    "{instruction}"
                );
                for listing in [
                    format!("1024 {mnemonic} 0x1{punctuation}"),
                    format!("1024 {mnemonic} ${number}{punctuation}"),
                    format!("1024 6a 01 {instruction}"),
                ] {
                    assert!(
                        found(&listing).iter().any(|l| l.kind == site::DISASSEMBLY),
                        "listing control: {listing}"
                    );
                }
            }
        }
    }
}

/// Authored English with numbers around mnemonic words publishes through the actual doc route.
/// Each sentence has a replacement listing that the same build gate must refuse.
#[test]
fn numeric_instruction_words_publish_with_listing_controls() {
    for (prose, listing) in [
        (
            "At depth 1024 push 1 item onto the queue.",
            "0x149e0 push 0x1",
        ),
        (
            "For batches of 2048 push 16 items onto the queue.",
            "0x149e0 push 0x10",
        ),
        (
            "At depth 1024: push 1 item onto the queue.",
            "0x149e0 push $1",
        ),
        (
            "At depth 1024 push +1 as the increment.",
            "0x149e0 push 0x1",
        ),
        (
            "At depth 1024 push 100% of the pending items.",
            "0x149e0 push rax",
        ),
        (
            "At depth 4096 push -1 as the sentinel.",
            "0x149e0 6a ff push -1",
        ),
        (
            "After frame 2026 call 2 handlers in order.",
            "0x149e0 call 0x1200",
        ),
        ("At step 1024 pop 1 item off the queue.", "0x149e0 pop rax"),
        ("At offset 4096 add 1 to the count.", "0x149e0 add eax, 1"),
        (
            "At index 4096 test 2 entries before continuing.",
            "0x149e0 test eax, 2",
        ),
        (
            "For widths of 1024 and 2048 bytes, preserve alignment.",
            "0x149e0 and eax, 2048",
        ),
        (
            "When flags equal 1024 or 2048 preserve the output.",
            "0x149e0 or eax, 2048",
        ),
    ] {
        for doc in [prose, listing] {
            let texts: &[&str] = if doc == prose { &[] } else { &[doc] };
            let (_scratch, site) = planted(
                &|names| {
                    let function = entry(names, "sceImeOpen");
                    function["doc"] = json!(doc);
                    function["sources"].as_array_mut().unwrap().push(json!({
                        "for": ["doc"], "kind": "reading",
                        "image": "libSceIme.sprx", "at": "0x1000"
                    }));
                },
                "",
                texts,
            );
            let forbidden = site::Forbidden::load(&site, &[]).unwrap();
            let result = site::build(&site, &mandoc(), Some(&forbidden));
            let path = "libSceIme/sceImeOpen.html";
            if doc == prose {
                let files = result.expect("numeric instruction prose publishes");
                let visible = site::visible(&text(&files, path));
                let flat = visible.split_whitespace().collect::<Vec<_>>().join(" ");
                assert!(flat.contains(prose), "{flat}");
            } else {
                let refused = result.expect_err("listing control refused");
                assert!(
                    refused.contains(&format!("{path}: disassembly:")),
                    "{refused}"
                );
            }
        }
    }
}

/// decision-29 point 1: a string the kernel summary publishes because it was read from a console
/// image is held to this host's paths alone; the generic needles do not apply to it.
#[test]
fn a_console_string_is_held_to_this_hosts_paths_alone() {
    let mut forbidden = site::Forbidden::new(vec!["/Users/someone".into()], &[]);
    forbidden.console = vec!["/tmp/SceTiny/tiny_shm".into()];
    let file = |text: &str| -> BTreeMap<String, Vec<u8>> {
        [(
            "include/orbis/kernel-devices.csv".to_string(),
            text.as_bytes().to_vec(),
        )]
        .into()
    };
    // A console's /tmp/ passes, written plainly or escaped for HTML.
    let console = "ps4,11.00,/tmp/SceTiny/tiny_shm,true,open,0x2,1,libSceTiny.sprx,0x10,,\n";
    assert_eq!(
        Vec::<site::Leak>::new(),
        site::leaks(&file(console), &forbidden)
    );
    // The control: the same string holding this host's own path is refused.
    let mut own = forbidden.clone();
    own.console = vec!["/Users/someone/tiny_shm".into()];
    let found = site::leaks(&file("ps4,11.00,/Users/someone/tiny_shm,true\n"), &own);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, site::HOST_PATH);
    // And the same text that is no console string is refused by the generic needle.
    let found = site::leaks(&file("ps4,11.00,/tmp/SceTiny/other_shm,true\n"), &forbidden);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, site::HOST_PATH);
    let found = site::leaks(&file(console), &site::Forbidden::default());
    assert_eq!(found.len(), 1, "without the console list: {found:?}");
}

/// Synthetic paths in the forms published by the summary, the site and the header archive.
fn path_files(path: &str) -> BTreeMap<String, Vec<u8>> {
    let header = [(
        "include/orbis/libSceTiny.h".into(),
        format!("/* {path} */").into_bytes(),
    )]
    .into();
    [
        (
            "include/orbis/kernel-devices.csv".into(),
            format!("ps4,11.00,{path}\n").into_bytes(),
        ),
        (
            "include/orbis/kernel-interfaces.json".into(),
            serde_json::to_vec(&json!({"path": path})).unwrap(),
        ),
        (
            "kernel-interfaces.html".into(),
            format!("<code>{}</code>", path.replace('&', "&amp;")).into_bytes(),
        ),
        (
            reader::ARCHIVE.into(),
            atlas_generate::archive::tar_gz(&header).unwrap(),
        ),
    ]
    .into()
}

#[test]
fn console_paths_under_generic_host_roots_pass_on_every_host() {
    for root in ["/tmp", "/tmp/", "/var", "/var/", "/var/tmp", "/var/tmp/"] {
        let console = format!("{}/SceTiny/tiny&shm", root.trim_end_matches('/'));
        let files = path_files(&console);
        let mut forbidden = site::Forbidden::new(vec![root.into()], &[]);
        forbidden.console.push(console);
        assert!(site::leaks(&files, &forbidden).is_empty(), "{root}");
        // Control: take away the console provenance; each published form is now a leak.
        forbidden.console.clear();
        let found = site::leaks(&files, &forbidden);
        assert_eq!(found.len(), files.len(), "{root}: {found:?}");
        assert!(found.iter().all(|l| l.kind == site::HOST_PATH));
    }
}

#[test]
fn linux_scratch_paths_in_header_comments_are_still_refused() {
    let forbidden = site::Forbidden::new(vec!["/tmp".into()], &[]);
    let file = |comment: &str| {
        [(
            "include/orbis/libSceTiny.h".into(),
            format!("/* {comment} */").into_bytes(),
        )]
        .into()
    };
    let found = site::leaks(&file("generated in /tmp/atlas-xyz"), &forbidden);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, site::HOST_PATH);
    // Control: take away the host path from the same non-console text.
    assert!(site::leaks(&file("generated for libSceTiny"), &forbidden).is_empty());
}

#[test]
fn console_strings_holding_the_hosts_home_are_still_refused() {
    for home in ["/home/atlas-builder", "/Users/atlas-builder"] {
        let console = format!("{home}/tiny&shm");
        let files = path_files(&console);
        let mut forbidden = site::Forbidden::new(vec![home.into()], &[]);
        forbidden.console.push(console);
        let found = site::leaks(&files, &forbidden);
        assert_eq!(found.len(), files.len(), "{home}: {found:?}");
        assert!(found.iter().all(|l| l.kind == site::HOST_PATH));
        // Control: take away this host's home; console provenance exempts generic needles.
        forbidden.host.clear();
        assert!(site::leaks(&files, &forbidden).is_empty(), "{home}");
    }
}

#[test]
fn console_strings_holding_specific_host_directories_are_still_refused() {
    for host in [
        "/tmp/atlas-xyz",
        "/var/folders/atlas-builder/T",
        "/srv/atlas-store",
        "/work/atlas-project",
    ] {
        let console = format!("{host}/tiny&shm");
        let files = path_files(&console);
        let mut forbidden = site::Forbidden::new(vec![host.into()], &[]);
        forbidden.console.push(console);
        let found = site::leaks(&files, &forbidden);
        assert_eq!(found.len(), files.len(), "{host}: {found:?}");
        assert!(found.iter().all(|l| l.kind == site::HOST_PATH));
        // Control: remove this host's directory, keeping the console string unchanged.
        forbidden.host.clear();
        assert!(site::leaks(&files, &forbidden).is_empty(), "{host}");
    }
}

// --- FreeBSD, the notice, the links ---------------------------------------------------------------

/// Every FreeBSD reference of `files`: each `<a class="Xr">` whose target is not a page here, as
/// (its text, its target).
fn xr_links(page: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in page.split("<a class=\"Xr\" href=\"").skip(1) {
        let Some((href, rest)) = part.split_once("\">") else {
            continue;
        };
        let text = rest.split("</a>").next().unwrap_or("");
        out.push((text.to_string(), href.replace("&amp;", "&")));
    }
    out
}

/// What is wrong with a page's FreeBSD references: one that links anywhere but FreeBSD's page on
/// man.freebsd.org at the section it names.
fn freebsd_faults(path: &str, page: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (text, href) in xr_links(page) {
        if !href.contains("://") {
            continue;
        }
        let Some((name, section)) = text.strip_suffix(')').and_then(|t| t.split_once('(')) else {
            out.push(format!("{path}: {text}: not name(section)"));
            continue;
        };
        if href != reader::freebsd_url(name, section) {
            out.push(format!("{path}: {text} links {href}"));
        }
    }
    out
}

/// AC #3: FreeBSD references link to man.freebsd.org at the matching section. (No FreeBSD text is
/// copied: the leak test above.) The control plants a reference at the wrong section.
#[test]
fn a_freebsd_reference_links_to_its_page_at_its_section() {
    let (_, files) = committed();
    for (path, page) in html(files) {
        assert_eq!(Vec::<String>::new(), freebsd_faults(path, &page));
    }
    // The synthetic data's errno-wrappers are matched to their pages, so its site has references.
    let (_, synthetic) = synthetic();
    let mut seen = 0;
    for (path, page) in html(synthetic) {
        seen += xr_links(&page)
            .iter()
            .filter(|(_, h)| h.contains("://"))
            .count();
        assert_eq!(Vec::<String>::new(), freebsd_faults(path, &page));
    }
    assert!(seen > 0, "no FreeBSD reference");
    let planted = "<a class=\"Xr\" href=\"https://man.freebsd.org/cgi/man.cgi?query=munmap&amp;sektion=3\">munmap(2)</a>";
    assert_eq!(1, freebsd_faults("x.html", planted).len());
}

const NOTICE: &str = "not affiliated with or endorsed by Sony Interactive Entertainment";

fn notice_faults(path: &str, page: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needed in [
        NOTICE,
        "https://github.com/idc/ps4libdoc",
        "man.freebsd.org",
        "LICENSE-FreeBSD",
    ] {
        if !page.contains(needed) {
            out.push(format!("{path}: no {needed:?}"));
        }
    }
    // ATL-50: OrbKit's own logo (the header's mark, the favicon) is the one image a page shows;
    // ps4-abi ABI-135 keeps any other, a PlayStation logo above all, off the site.
    let mut rest = page.to_string();
    for own in [site::LOGO, site::FAVICON] {
        rest = rest.replace(own, "own-mark");
    }
    for part in rest.split("<img").skip(1) {
        let tag = part.split('>').next().unwrap_or("");
        if !tag.contains("src=\"") || !tag.contains("own-mark\"") {
            out.push(format!("{path}: <img{tag}>"));
        }
    }
    for banned in ["<svg class=\"logo", "logo."] {
        if rest.contains(banned) {
            out.push(format!("{path}: {banned}"));
        }
    }
    out
}

/// AC #4: every page carries the notice and the attribution for ps4libdoc and FreeBSD, and no
/// image but OrbKit's logo (ATL-50). The control strips the notice from one page and plants an
/// image in another.
#[test]
fn every_page_carries_the_notice_and_the_attribution() {
    let (_, files) = committed();
    for (path, page) in html(files) {
        assert_eq!(Vec::<String>::new(), notice_faults(path, &page));
    }
    let index = text(files, reader::INDEX);
    assert_eq!(1, notice_faults("i", &index.replace(NOTICE, "")).len());
    assert_eq!(
        1,
        notice_faults("i", &index.replace("LICENSE-FreeBSD", "removed-notice")).len()
    );
    assert_eq!(
        2,
        notice_faults(
            "i",
            &index.replace("<main>", "<main><img src=\"logo.png\">")
        )
        .len()
    );
}

/// atl-107.78: the footer thanks ps5rs where a name of the site is its, over the synthetic data
/// with getpid's name in ps5rs's list and not in ps4libdoc's. The
/// control: the synthetic site, whose names are ps4libdoc's.
#[test]
fn the_footer_thanks_ps5rs_where_it_names_an_export() {
    let (dir, paths) = scratch("ps5rs", &|_| {}, "");
    let table = dir
        .0
        .join("external/ps4libdoc/system/common/lib/libkernel.sprx.json");
    let mut doc: Value =
        serde_json::from_str(&std::fs::read_to_string(&table).expect("read")).expect("JSON");
    doc["libraries"][0]["symbols"]
        .as_array_mut()
        .expect("symbols")
        .retain(|r| r[2] != "getpid");
    std::fs::write(&table, doc.to_string()).expect("write");
    support::write_ps5rs(&paths.external, &["getpid"]);
    let headers =
        atlas_generate::outputs::headers(&paths, support::pinned(), atlas_format::firmware::ROWS)
            .unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        dir.0.join("include/orbis/availability.json"),
        &headers["availability.json"],
    )
    .expect("write");
    let site = reader::site(&paths, support::pinned()).expect("a site");
    assert!(site.ps5rs);
    let files = site::build(&site, &mandoc(), None).expect("built");
    assert!(text(&files, reader::INDEX).contains(atlas_external::ps5rs::URL));
    let (without, files) = synthetic();
    assert!(!without.ps5rs);
    assert!(!text(files, reader::INDEX).contains("ps5rs"));
}

/// Every attribute value `attr="…"` of `page`.
fn attrs<'p>(page: &'p str, attr: &str) -> Vec<&'p str> {
    page.split(&format!(" {attr}=\""))
        .skip(1)
        .filter_map(|p| p.split('"').next())
        .collect()
}

/// `url` from the page at `from`, as a path under the site's root.
fn resolve(from: &str, url: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for seg in url.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// What stops `files` working from a plain static bucket: a link that is not relative, one that
/// resolves to no file, anything loaded from elsewhere, a link elsewhere but to FreeBSD's pages or
/// ps4libdoc.
fn link_faults(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut out = Vec::new();
    for (path, page) in html(files) {
        for tag in ["<link ", "<script "] {
            for part in page.split(tag).skip(1) {
                let head = part.split('>').next().unwrap_or("");
                if head.contains("://") || head.contains("=\"/") {
                    out.push(format!("{path}: loads from elsewhere: {tag}{head}>"));
                }
            }
        }
        for src in attrs(&page, "src") {
            if src.contains("://") || src.starts_with('/') {
                out.push(format!("{path}: src {src}"));
            } else if !files.contains_key(&resolve(path, src)) {
                // ATL-50: the header's logo, as a link's target, is a file of the site.
                out.push(format!("{path}: src {src} leads nowhere"));
            }
        }
        for href in attrs(&page, "href") {
            let href = href.replace("&amp;", "&");
            if href.starts_with('#') {
                continue;
            }
            if href.contains("://") {
                let allowed = href.starts_with(reader::FREEBSD_MAN)
                    || href == "https://man.freebsd.org/"
                    || href == "https://github.com/idc/ps4libdoc"
                    || href == atlas_external::ps5rs::URL;
                if !allowed {
                    out.push(format!("{path}: links elsewhere: {href}"));
                }
                continue;
            }
            if href.starts_with('/') {
                out.push(format!("{path}: not relative: {href}"));
                continue;
            }
            let target = resolve(path, href.split('#').next().unwrap_or(""));
            if !files.contains_key(&target) {
                out.push(format!("{path}: {href} leads nowhere"));
            }
        }
    }
    for asset in [site::STYLE, site::SCRIPT] {
        let t = String::from_utf8_lossy(&files[asset]).into_owned();
        if t.contains("://") || t.contains("@import") {
            out.push(format!("{asset}: reaches elsewhere"));
        }
    }
    out
}

/// AC #5: relative links only, each to a file of the site; nothing loaded from elsewhere; the
/// templates are the crate's. The control plants an absolute link, a dead one, a script from
/// elsewhere and an image the site lacks.
#[test]
fn the_site_works_from_a_plain_static_bucket() {
    let (_, files) = committed();
    assert_eq!(Vec::<String>::new(), link_faults(files));
    assert_eq!(site::STYLE_CSS.as_bytes(), files[site::STYLE].as_slice());
    assert_eq!(site::SEARCH_JS.as_bytes(), files[site::SCRIPT].as_slice());
    assert_eq!(site::LOGO_SVG, files[site::LOGO].as_slice());
    assert_eq!(site::FAVICON_PNG, files[site::FAVICON].as_slice());
    let mut planted = files.clone();
    let index = text(files, reader::INDEX).replace(
        "<main>",
        "<main><a href=\"/abs.html\">a</a><a href=\"nosuch.html\">b</a><script src=\"https://cdn.example/x.js\"></script><img src=\"nologo.svg\">",
    );
    planted.insert(reader::INDEX.into(), index.into_bytes());
    let found = link_faults(&planted);
    assert_eq!(5, found.len(), "{found:#?}");
}

// --- addresses ------------------------------------------------------------------------------------

/// What breaks the address scheme: a page not at `<library>/<function>.html`, `<library>/index.html`,
/// or a file the site lacks at the address.
fn url_faults(site: &Site, files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut out = Vec::new();
    for f in &site.functions {
        if f.url != format!("{}/{}.html", f.library, f.name) {
            out.push(format!("{}: not {}/{}.html", f.url, f.library, f.name));
        }
        if !files.contains_key(&f.url) {
            out.push(format!("{}: no such file", f.url));
        }
    }
    for l in &site.libraries {
        let url = format!("{}/index.html", l.summary.library);
        if l.summary.url != url || !files.contains_key(&url) {
            out.push(format!("{}: not {url}", l.summary.url));
        }
    }
    out
}

/// The owner's criterion: a page's address is a function of its identity alone, so orbsdk's pages
/// can link to it. The same (library, function) gives the same address whatever the data says —
/// here the synthetic site, its names changed — and the control, a page given another address, is
/// caught.
#[test]
fn a_page_is_at_an_address_its_identity_alone_decides() {
    assert_eq!(
        "libkernel/sceKernelUsleep.html",
        reader::function_url("libkernel", "sceKernelUsleep")
    );
    assert_eq!("libkernel/index.html", reader::library_url("libkernel"));
    assert_eq!("changelog/index.html", reader::CHANGELOG);
    assert_eq!(
        "man/orbis/man3/sceKernelUsleep.3",
        reader::manual_url(atlas_generate::platform::ORBIS, "sceKernelUsleep")
    );
    let (site, files) = committed();
    assert_eq!(Vec::<String>::new(), url_faults(site, files));

    // Other data, the same addresses.
    let edit = |doc: &mut serde_json::Map<String, Value>| {
        entry(doc, "sceImeClose")["note"] = json!("changed");
    };
    let (_scratch, paths) = scratch("urls", &edit, "");
    let other = reader::site(&paths, support::pinned()).expect("a site");
    let ours: Vec<&str> = synthetic()
        .0
        .functions
        .iter()
        .map(|f| f.url.as_str())
        .collect();
    let theirs: Vec<&str> = other.functions.iter().map(|f| f.url.as_str()).collect();
    assert_eq!(ours, theirs);

    let mut moved = site.clone();
    moved.functions[0].url = format!(
        "{}/{}-2.html",
        moved.functions[0].library, moved.functions[0].name
    );
    assert_eq!(2, url_faults(&moved, files).len());
}

// --- the changelog --------------------------------------------------------------------------------

/// AC #6: with one firmware the changelog says there is nothing to compare between firmwares (the
/// synthetic data, measured at 11.00 alone).
#[test]
fn with_one_firmware_there_is_nothing_to_compare() {
    let (site, files) = synthetic();
    assert_eq!(vec!["11.00".to_string()], site.changelog.firmwares);
    assert!(!site.changelog.comparable());
    assert!(site
        .changelog
        .libraries
        .iter()
        .all(|l| l.firmwares.is_empty()));
    assert!(text(files, reader::CHANGELOG).contains(
        "Only firmware 11.00 is measured: there is nothing to compare between firmwares."
    ));
}

/// AC #6: an older root that measured one fact otherwise and left another unmeasured lists the first
/// and not the second: only what both sides measured is a difference. The control is the changed
/// fact, which is listed.
#[test]
fn the_changelog_lists_only_what_both_versions_measured() {
    let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");

    let lib = "libSceIme";
    // libSceIme's measurement written for the tests (tests/ime).
    let newest = ime::measured();
    let text = serde_json::to_string_pretty(&newest).expect("JSON");
    let (changed, dropped) = {
        let mut with: Vec<(&String, &Value)> = newest["functions"]
            .as_object()
            .expect("functions")
            .iter()
            .filter(|(_, r)| {
                r["arity"]["floor"]["value"].is_u64() && r["variadic"]["value"].is_boolean()
            })
            .collect();
        with.sort_by_key(|(n, _)| (*n).clone());
        assert!(with.len() >= 2, "two functions with a floor and a verdict");
        (with[0].0.clone(), with[1].0.clone())
    };
    let mut older = newest.clone();
    older["image"]["firmware"] = json!("9.00");
    let floor = older["functions"][&changed]["arity"]["floor"]["value"]
        .as_u64()
        .expect("floor");
    older["functions"][&changed]["arity"]["floor"]["value"] = json!(floor + 1);
    // Not measured in the older version: the fact absent (a null where the model holds a boolean
    // is a record that does not read, and generates nothing, ATL-7.5).
    older["functions"][&dropped]
        .as_object_mut()
        .expect("a record")
        .remove("variadic");
    older["functions"][&dropped]["arity"]["floor"] = Value::Null;
    std::fs::create_dir_all(dir.join("names")).expect("mkdir");
    support::write_library(&dir.join("measured/ps4"), &support::parsed(&text));
    support::write_library(&dir.join("measured/ps4/firmware/9.00"), &older);
    let roots = atlas_generate::roots::of_platform(
        &dir.join("measured/ps4"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("two roots");
    assert_eq!(2, roots.len());
    let changes = reader::library_changes(
        &roots,
        &dir.join("names"),
        &dir.join("external/ps4libdoc"),
        lib,
        &BTreeMap::new(),
    )
    .expect("changes")
    .expect("measured");
    let nids: Vec<&str> = changes.firmwares.iter().map(|f| f.nid.as_str()).collect();
    assert_eq!(vec![changed.as_str()], nids, "{changes:#?}");
    let what: Vec<&str> = changes.firmwares[0]
        .changes
        .iter()
        .map(|c| c.what.as_str())
        .collect();
    assert_eq!(1, what.len(), "{what:?}");
    assert!(what[0].starts_with("arity floor"), "{what:?}");
}

/// ps4-abi decision-38: annotations/ describes Sony's code from the inside, so the site never reads it. A
/// canary name in an annotations file beside names/ reaches no file of the site, and neither the
/// reader nor the site's generator names the directory. The control: the same canary written into
/// names/, as a function's doc, is published, so the search would find it.
#[test]
fn the_site_never_reads_annotations() {
    const CANARY: &str = "zz_annotation_canary";
    for source in [
        include_str!("../src/site.rs"),
        include_str!("../src/reader.rs"),
    ] {
        assert!(
            !source.contains("annotations"),
            "the site's code names annotations/"
        );
    }
    let published = |edit: &dyn Fn(&mut serde_json::Map<String, Value>)| {
        let (scratch, paths) = scratch("annotations", edit, "");
        let m: Value = serde_json::from_str(
            &serde_json::to_string(
                &atlas_format::layout::read(&scratch.0.join("measured/ps4"), "libSceIme")
                    .expect("measured"),
            )
            .expect("JSON"),
        )
        .expect("JSON");
        let mut doc = atlas_choices::annotations::empty(
            "libSceIme",
            m["image"]["source_path"].as_str().expect("a path"),
            m["image"]["sha256"].as_str().expect("a sha256"),
        );
        let reading = json!([{"for": ["name"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x7ab0"}]);
        doc.insert(
            "functions".into(),
            json!([{"address": "0x7ab0", "name": CANARY, "sources": reading}]),
        );
        doc.insert(
            "locals".into(),
            json!([{"function": "0x7ab0", "stack": "-0x40", "name": format!("{CANARY}_local"), "sources": reading}]),
        );
        let file = scratch.0.join("annotations/ps4/11.00/libSceIme.yaml");
        std::fs::create_dir_all(file.parent().expect("a parent")).expect("mkdir");
        std::fs::write(&file, atlas_choices::annotations::write(&doc, "")).expect("write");
        let site = reader::site(&paths, support::pinned()).expect("a site");
        let files = site::build(&site, &mandoc(), None).expect("built");
        files
            .values()
            .any(|b| String::from_utf8_lossy(b).contains(CANARY))
    };
    assert!(
        !published(&|_| {}),
        "a name of annotations/ reached the site"
    );
    let control = |doc: &mut serde_json::Map<String, Value>| {
        let open = entry(doc, "sceImeOpen");
        open["doc"] = json!(format!("Opens it, {CANARY}."));
        open["sources"].as_array_mut().expect("sources").push(
            json!({"for": ["doc"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"}),
        );
    };
    assert!(
        published(&control),
        "control: the canary in names/ is published"
    );
}

// --- linked by libc (ps4-abi ABI-145) ---------------------------------------------------------------------

/// Every link into the libc report whose anchor the report lacks.
fn libc_anchor_faults(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let report = text(files, reader::LIBC_REPORT);
    let mut out = Vec::new();
    for (path, page) in html(files) {
        for href in attrs(&page, "href") {
            let Some((file, anchor)) = href.split_once('#') else {
                continue;
            };
            if resolve(path, file) == reader::LIBC_REPORT
                && !report.contains(&format!("id=\"{anchor}\""))
            {
                out.push(format!("{path}: {href} has no entry"));
            }
        }
    }
    out
}

/// What is wrong with `library`'s page of `site` as to its exports linked by libc: a row that does
/// not link its libc report entry, or the naming queue counting them; and how many rows there are.
fn linked_faults(
    site: &Site,
    files: &BTreeMap<String, Vec<u8>>,
    library: &str,
) -> (Vec<String>, usize) {
    let page = site
        .libraries
        .iter()
        .find(|l| l.summary.library == library)
        .expect("the library's page");
    let mut out = Vec::new();
    let linked = page
        .groups
        .iter()
        .find(|g| g.group == atlas_generate::progress::Group::Linked.word());
    let rows = linked.map_or(0, |g| g.rows.len());
    for r in linked.iter().flat_map(|g| &g.rows) {
        if Some(reader::libc_url(library, &r.name)) != r.url {
            out.push(format!("{library} {}: links {:?}", r.name, r.url));
        }
        if !r.next.starts_with("linked by libc: FreeBSD 11") {
            out.push(format!("{library} {}: {}", r.name, r.next));
        }
    }
    let queued: usize = page
        .groups
        .iter()
        // Neither linked by libc nor, ps4-abi ABI-154, only a system image's.
        .filter(|g| {
            g.group != atlas_generate::progress::Group::Linked.word()
                && g.group != atlas_generate::progress::Group::System.word()
        })
        .map(|g| g.rows.len())
        .sum();
    if queued != page.summary.entries {
        out.push(format!(
            "{library}: {queued} queued, {} counted",
            page.summary.entries
        ));
    }
    if rows > 0 && !text(files, &reader::library_url(library)).contains("linked by libc") {
        out.push(format!("{library}: no section on the page"));
    }
    (out, rows)
}

/// AC #3: a library's page lists its exports linked by libc in their own section, each linking to
/// its entry in the libc report, out of the counts of the naming queue: every library of orbdata's
/// HEAD, and the synthetic libkernel, whose getpid a pinned page makes libc's. The control takes one
/// entry out of the report and the link to it is caught.
#[test]
fn every_export_linked_by_libc_links_to_its_libc_report_entry() {
    let (site, files) = committed();
    for l in &site.libraries {
        assert_eq!(
            Vec::<String>::new(),
            linked_faults(site, files, &l.summary.library).0
        );
    }
    assert_eq!(Vec::<String>::new(), libc_anchor_faults(files));

    let (site, files) = synthetic();
    let (faults, rows) = linked_faults(site, files, "libkernel");
    assert_eq!(Vec::<String>::new(), faults);
    assert_eq!(1, rows, "getpid is linked by libc");
    assert_eq!(Vec::<String>::new(), libc_anchor_faults(files));
    let mut planted = files.clone();
    let first = "getpid";
    let anchor = atlas_generate::libc_report::anchor("libkernel", first);
    let report =
        text(files, reader::LIBC_REPORT).replace(&format!("id=\"{anchor}\""), "id=\"taken-out\"");
    planted.insert(reader::LIBC_REPORT.into(), report.into_bytes());
    let found = libc_anchor_faults(&planted);
    assert!(
        found.iter().any(|f| f.contains(&format!("#{anchor} "))),
        "{found:#?}"
    );
}

// --- ATL-34: the evidence leaves the headers, nothing of it is lost --------------------------------

/// Each fact the header's comment above a declaration carried before ATL-34 (its versions' lines,
/// its first line and every sentence) that `listed` lacks.
fn lost(old: &[String], listed: &[String]) -> Vec<String> {
    old.iter()
        .filter(|fact| !listed.contains(fact))
        .cloned()
        .collect()
}

/// What the header carried above function `nid` of `library` before ATL-34, a fact each: its
/// versions' lines and its provenance comment's first line and sentences, from the generator's own
/// code over the data `paths` name, as `generate` reads it.
fn old_comment(paths: &Paths, library: &str, nid: &str) -> Vec<String> {
    let roots =
        atlas_generate::roots::of_platform(&paths.measured, atlas_format::conventions::REFERENCE)
            .expect("roots");
    let m = atlas_generate::generate::measured_roots(
        &roots,
        Some(&paths.external),
        &[library.to_string()],
    )
    .expect("measured")
    .remove(0);
    let n = atlas_generate::generate::named(
        &paths.names,
        library,
        &m.measured,
        &m.older,
        Some(&paths.external),
    )
    .expect("named");
    let p = atlas_generate::generate::function_provenance_of(
        &m.measured,
        &n.names_doc,
        nid,
        &n.known,
        &n.shown,
        &m.shown,
    )
    .expect("the provenance");
    let mut out: Vec<String> = atlas_generate::roots::version_lines(&m.measured["functions"][nid])
        .iter()
        .map(|l| {
            l.trim_start_matches("/*")
                .trim_end_matches("*/")
                .trim()
                .to_string()
        })
        .collect();
    out.push(p.head.trim_start_matches("/*").trim().to_string());
    out.extend(p.sentences);
    out
}

/// AC #3: every fact the header's comment carried before ATL-34 is in the declaration's EVIDENCE on
/// the site (and so in the manual page's, which
/// `a_function_page_shows_the_evidence_its_manual_page_leaves_out` holds to the site's), for every
/// function with a page of orbdata's HEAD. The control: the evidence of the synthetic libkernel's
/// sceKernelStat with its wrapper verdict taken away is caught.
#[test]
fn every_fact_the_old_comment_carried_is_in_the_evidence() {
    let (site, files) = committed();
    let mut facts = 0;
    for f in &site.functions {
        let old = old_comment(&repository(), &f.library, &f.nid);
        assert_eq!(Vec::<String>::new(), lost(&old, &f.evidence), "{}", f.url);
        let page = text(files, &f.url);
        for fact in &old {
            assert!(
                page.contains(&format!("<li>{}</li>", site::esc(fact))),
                "{}: {fact:?}",
                f.url
            );
        }
        facts += old.len();
    }
    assert!(facts > 0, "no fact");
    // The control.
    let (_dir, paths) = scratch("old-comment", &|_| {}, "");
    let site = reader::site(&paths, support::pinned()).expect("a site");
    let f = site
        .functions
        .iter()
        .find(|f| f.name == "sceKernelStat")
        .expect("sceKernelStat's page");
    let old = old_comment(&paths, &f.library, &f.nid);
    assert_eq!(Vec::<String>::new(), lost(&old, &f.evidence));
    let mut less = f.evidence.clone();
    let gone = less
        .iter()
        .position(|s| s.starts_with("thin wrapper: YES"))
        .expect("its wrapper verdict");
    let taken = less.remove(gone);
    assert_eq!(vec![taken], lost(&old, &less));
}

/// Every `/* evidence: abi.orbkit.dev/<path>#<id> */` of a text, as (path, id).
fn evidence_links(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let url = l.strip_prefix("/* evidence: ")?.strip_suffix(" */")?;
            let (path, id) = url
                .strip_prefix(&format!("{}/", reader::SITE))?
                .split_once('#')?;
            Some((path.to_string(), id.to_string()))
        })
        .collect()
}

/// The links of `links` the site's `files` do not resolve: no such page, or no such id on it.
fn dead(files: &BTreeMap<String, Vec<u8>>, links: &[(String, String)]) -> Vec<String> {
    links
        .iter()
        .filter(|(path, id)| {
            !files
                .get(path)
                .is_some_and(|b| String::from_utf8_lossy(b).contains(&format!("id=\"{id}\"")))
        })
        .map(|(path, id)| format!("{path}#{id}"))
        .collect()
}

/// AC #2: each declaration and each structure of every header links its evidence on the site, and
/// every link resolves to a page holding that id: a function's page's EVIDENCE, a structure's on its
/// type's page (ATL-35): over the site of orbdata's HEAD, and of the synthetic data, whose
/// SceImeParam links its type's page. The control: a link to a page the site does not have is
/// caught.
#[test]
fn every_evidence_link_of_every_header_resolves_on_the_site() {
    let (_, files) = committed();
    let links = header_links(files);
    assert!(!links.is_empty(), "no link");
    assert_eq!(Vec::<String>::new(), dead(files, &links));
    let (_, synthetic) = synthetic();
    let links = header_links(synthetic);
    assert_eq!(Vec::<String>::new(), dead(synthetic, &links));
    assert!(
        links
            .iter()
            .any(|(p, id)| p.starts_with("types/") && id == "evidence"),
        "no structure's link"
    );
    let planted = vec![(
        "libkernel/sceKernelNoSuch.html".to_string(),
        "evidence".to_string(),
    )];
    assert_eq!(
        vec!["libkernel/sceKernelNoSuch.html#evidence"],
        dead(files, &planted)
    );
}

/// What does not hold of the addresses of this project's domain that `text` names: each is a page of
/// the reference, under [`reader::SITE`], and a file (with that id) that the site's `files` hold.
/// The addresses that hold are counted in `held`.
fn wrong_addresses(files: &BTreeMap<String, Vec<u8>>, text: &str, held: &mut usize) -> Vec<String> {
    let host = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
    let mut out = Vec::new();
    for (at, domain) in text.match_indices("orbkit.dev") {
        let start = text[..at].rfind(|c| !host(c)).map_or(0, |i| {
            i + text[i..].chars().next().map_or(1, char::len_utf8)
        });
        let rest = &text[at + domain.len()..];
        let end = rest
            .find(|c: char| !(host(c) || "/_#".contains(c)))
            .unwrap_or(rest.len());
        let address = text[start..at + domain.len() + end].trim_end_matches('.');
        let page = address
            .strip_prefix(reader::SITE)
            .and_then(|p| p.strip_prefix('/'));
        let holds = page.is_some_and(|page| match page.split_once('#') {
            Some((path, id)) => dead(files, &[(path.into(), id.into())]).is_empty(),
            None => files.contains_key(page),
        });
        match holds {
            true => *held += 1,
            false => out.push(address.to_string()),
        }
    }
    out
}

/// atl-107.113: in everything generated from the reference, include/, man/ and the site, an address
/// of this project's domain is a page of the reference at its own address, and the site has it.
/// The controls: a page under the website's address and one that the site does not have are found.
#[test]
fn every_address_that_the_output_names_is_a_page_of_the_site() {
    // The one site of both platforms, as `atlas-cli site` writes it.
    let both = Paths {
        measured: root().join("measured"),
        ..repository()
    };
    let files = &atlas_generate::outputs::site(&both, support::pinned(), &[])
        .unwrap_or_else(|e| panic!("{e}"));
    let mut wrong = Vec::new();
    let mut check = |under: &str, outputs: &BTreeMap<String, Vec<u8>>| {
        let mut held = 0;
        for (path, bytes) in outputs {
            let text = String::from_utf8_lossy(bytes);
            let found = wrong_addresses(files, &text, &mut held);
            wrong.extend(found.into_iter().map(|a| format!("{under}{path}: {a}")));
        }
        assert!(held > 0, "{under}: no address");
    };
    for dir in ["include", "man"] {
        check(&format!("{dir}/"), &support::files_under(&root().join(dir)));
    }
    check("site/", files);
    assert_eq!(wrong, Vec::<String>::new());

    let page = files
        .keys()
        .find(|p| {
            p.starts_with("types/") && dead(files, &[(p.to_string(), "evidence".into())]).is_empty()
        })
        .expect("a type's page with its evidence");
    let mut held = 0;
    let mut found = |text: String| wrong_addresses(files, &text, &mut held);
    let right = format!("on {}/{page}#evidence.", reader::SITE);
    assert_eq!(found(right.clone()), Vec::<String>::new());
    assert_eq!(
        found(right.replace(reader::SITE, "orbkit.dev")),
        [format!("orbkit.dev/{page}#evidence")]
    );
    assert_eq!(
        found(right.replace("#evidence", "#no-such-id")),
        [format!("{}/{page}#no-such-id", reader::SITE)]
    );
    assert_eq!(
        found(format!("/* {}/types/NoSuch.html */", reader::SITE)),
        [format!("{}/types/NoSuch.html", reader::SITE)]
    );
    assert_eq!(held, 1);
}

/// Every evidence link of every header of `files`, each header's declarations each under one.
fn header_links(files: &BTreeMap<String, Vec<u8>>) -> Vec<(String, String)> {
    let mut links = Vec::new();
    for (path, bytes) in files.iter().filter(|(p, _)| p.ends_with(".h")) {
        let text = String::from_utf8_lossy(bytes);
        let found = evidence_links(&text);
        // Each declaration ends with `);` (its C++ twin too), and each is under a link.
        let declared = text
            .lines()
            .filter(|l| l.ends_with(");") && !l.starts_with(' ') && !l.starts_with('_'))
            .count();
        assert!(
            found.len() * 2 >= declared && (declared == 0) == found.is_empty()
                || path.ends_with(".names.h"),
            "{path}: {} links, {declared} declarations",
            found.len()
        );
        links.extend(found);
    }
    links
}

/// AC #4: on each library's page the functions are listed the most known first (ready, named and
/// typed, named, measured only, nothing), by name within each, each with its state; the side
/// list of its pages the same. The control: a ready flag planted on a function moves it up to the
/// ready ones.
#[test]
fn a_librarys_functions_are_listed_the_most_known_first() {
    let (site, files) = committed();
    let order = |rows: &[reader::RowView]| -> Vec<(atlas_generate::progress::Known, String)> {
        rows.iter().map(|r| (r.known, r.name.clone())).collect()
    };
    let mut kinds = std::collections::BTreeSet::new();
    for l in &site.libraries {
        let shown = order(&l.functions);
        let mut sorted = shown.clone();
        sorted.sort();
        assert_eq!(sorted, shown, "{}", l.summary.library);
        kinds.extend(shown.iter().map(|(k, _)| *k));
        let page = text(files, &reader::library_url(&l.summary.library));
        let mut at = 0;
        for r in &l.functions {
            let row = format!("<tr id=\"{}\">", site::esc(&r.key));
            let here = page[at..].find(&row).unwrap_or_else(|| panic!("{}", r.key)) + at;
            assert!(page[here..].starts_with(&row));
            let end = here + page[here..].find("</tr>").expect("its end");
            assert!(
                page[here..end].contains(&format!("{}</span>", r.known.word())),
                "{}: no state",
                r.key
            );
            at = end;
        }
        let pages: Vec<_> = l
            .pages
            .iter()
            .map(|p| {
                (
                    p.known.unwrap_or(atlas_generate::progress::Known::Nothing),
                    p.known.is_none(),
                    p.name.clone(),
                )
            })
            .collect();
        let mut sorted = pages.clone();
        sorted.sort();
        assert_eq!(sorted, pages, "{}: its pages", l.summary.library);
    }
    assert!(!kinds.is_empty(), "no function listed");

    // The control, over the synthetic libSceIme: a function named and not ready, marked ready.
    let site = &synthetic().0;
    let ime = |s: &Site| {
        s.libraries
            .iter()
            .find(|l| l.summary.library == "libSceIme")
            .expect("libSceIme's page")
            .functions
            .clone()
    };
    let before = ime(site);
    let ready = before
        .iter()
        .filter(|r| r.known == atlas_generate::progress::Known::Ready)
        .count();
    let last = before
        .iter()
        .rposition(|r| {
            matches!(
                r.known,
                atlas_generate::progress::Known::Named | atlas_generate::progress::Known::Typed
            )
        })
        .expect("a named function not ready");
    assert!(last > ready, "{last} > {ready}");
    let name = before[last].name.clone();
    let (_s, paths) = scratch(
        "ready",
        &|doc| {
            entry(doc, &name)["ready"] = json!(true);
        },
        "",
    );
    let after = ime(&reader::site(&paths, support::pinned()).expect("a site"));
    let at = after.iter().position(|r| r.name == name).expect("listed");
    assert_eq!(atlas_generate::progress::Known::Ready, after[at].known);
    assert!(at <= ready, "{name} at {at}, {ready} ready before it");
}

/// AC #5: the index's LIBRARIES table keeps each library's name on one line, its state on the next,
/// and scrolls on a narrow screen. The control: the stylesheet without the rule leaves the name to
/// break anywhere, as `td.name` does.
#[test]
fn the_index_keeps_each_librarys_name_on_one_line() {
    let (site, files) = committed();
    let index = text(files, reader::INDEX);
    for l in &site.index.libraries {
        let row = format!(
            "<tr id=\"{}\"><td class=\"name library\">",
            site::esc(&l.library)
        );
        let at = index.find(&row).unwrap_or_else(|| panic!("{}", l.library));
        let cell = &index[at..at + index[at..].find("</td>").expect("its end")];
        assert!(cell.contains("<div class=\"faint\">"), "{cell}");
    }
    assert!(index.contains("<div class=\"table-wrap\"><table class=\"rows\">"));
    let rule = "table.rows td.name.library { white-space: nowrap; overflow-wrap: normal; }";
    assert!(site::STYLE_CSS.contains(rule));
    assert!(site::STYLE_CSS.contains(".table-wrap { overflow-x: auto;"));
    let without = site::STYLE_CSS.replace(rule, "");
    assert!(!without.contains("td.name.library { white-space: nowrap"));
    assert!(
        without.contains("table.rows td.name { color: var(--strong); overflow-wrap: anywhere; }")
    );
}

// --- the type pages (ATL-35) ----------------------------------------------------------------------

fn type_of<'s>(site: &'s Site, name: &str) -> &'s atlas_generate::type_pages::TypePage {
    site.types
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no page of {name}"))
}

/// ATL-35 AC #1-#3, over the synthetic data: sceKernelStat's prototype links struct stat, whose
/// page lays out its fields in order with their offsets, sizes and types as the pinned clang lays FreeBSD 11's header out,
/// says so, and links each field's type that has a page; a names/ structure's page says it is
/// measured, with its asserts and evidence; every type has a page in the index. The control: a
/// prototype's type with no page is not linked.
#[test]
fn sce_kernel_stat_links_struct_stat_with_its_fields() {
    let (site, files) = synthetic();
    let f = site
        .functions
        .iter()
        .find(|f| f.name == "sceKernelStat")
        .expect("sceKernelStat's page");
    let stat_link = atlas_generate::type_pages::TypeLink {
        name: "stat".into(),
        url: "types/stat.html".into(),
    };
    assert!(f.types.contains(&stat_link), "{:?}", f.types);
    let page = text(files, &f.url);
    assert!(
        page.contains("<a class=\"type\" href=\"../types/stat.html\">stat</a>"),
        "the SYNOPSIS links struct stat"
    );
    assert!(
        !page.contains("href=\"../types/sb.html\""),
        "a parameter's name is no type"
    );

    let stat = type_of(site, "stat");
    assert_eq!(
        ("struct stat", "structure", true, false),
        (
            stat.title.as_str(),
            stat.kind.as_str(),
            stat.described,
            stat.measured
        )
    );
    assert!(
        stat.source.starts_with("FreeBSD 11 sys/sys/stat.h:")
            && stat
                .source
                .ends_with(", laid out by the pinned clang; not measured on the console."),
        "{}",
        stat.source
    );
    let offsets: Vec<u64> = stat.fields.iter().map(|f| f.offset).collect();
    let mut sorted = offsets.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, offsets, "fields in the order of their offsets");
    let dev = &stat.fields[0];
    assert_eq!(("st_dev", 0, 4), (dev.name.as_str(), dev.offset, dev.size));
    let atim = stat
        .fields
        .iter()
        .find(|f| f.name == "st_atim")
        .expect("st_atim");
    assert_eq!("struct timespec", atim.ty);
    assert_eq!(
        Some("types/timespec.html"),
        atim.link.as_ref().map(|l| l.url.as_str())
    );
    assert!(stat
        .size
        .is_some_and(|s| s >= stat.fields.last().map_or(0, |f| f.offset + f.size)));
    assert!(stat.used_by.iter().any(|u| u.what == "sceKernelStat"));
    let html = text(files, &stat.url);
    assert!(html.contains("<tr id=\"st_dev\">") && html.contains("not measured on the console"));
    assert!(type_of(site, "timespec").described);

    // A names/ structure: measured, asserted, with its evidence where its header links.
    let named = site
        .types
        .iter()
        .find(|t| t.measured)
        .expect("a names/ structure's page");
    assert!(
        named.source.starts_with("Measured: names/"),
        "{}",
        named.source
    );
    assert!(!named.asserts.is_empty() && !named.evidence.is_empty());
    assert!(text(files, &named.url).contains("id=\"evidence\""));

    // Every type in the index, and every type's page.
    let index = text(files, atlas_generate::type_pages::INDEX);
    for t in &site.types {
        assert!(files.contains_key(&t.url), "{}", t.url);
        assert!(index.contains(&format!("<tr id=\"{}\">", site::esc(&t.name))));
    }

    // The control: a function whose prototype names no type with a page links none.
    let plain = site
        .functions
        .iter()
        .find(|f| f.types.is_empty())
        .expect("a function of int and pointers to char alone");
    assert!(!text(files, &plain.url).contains("class=\"type\""));
}

/// ATL-35 AC #2: a type nothing describes gets a page that says so, and no layout and no size.
/// The control: a parameter typed with a FreeBSD structure, beside it, is laid out.
#[test]
fn a_type_nothing_describes_gets_no_layout() {
    use atlas_generate::type_pages::{pages, Use};
    let used = |ty: &str| {
        (
            ty.to_string(),
            Use {
                what: "scePlanted".into(),
                url: "libkernel/scePlanted.html".into(),
            },
        )
    };
    let planted = pages(
        &[],
        &[used("SceAtlasNothing *"), used("struct timeval *")],
        &BTreeMap::new(),
        support::pinned(),
    );
    let mut site = committed().0.clone();
    site.types = planted;
    let none = type_of(&site, "SceAtlasNothing");
    assert_eq!(
        (false, "not described", None, true),
        (
            none.described,
            none.kind.as_str(),
            none.size,
            none.fields.is_empty()
        )
    );
    assert!(
        none.source.starts_with("Nothing describes SceAtlasNothing"),
        "{}",
        none.source
    );
    assert!(none.used_by.iter().any(|u| u.what == "scePlanted"));
    let render = |url: &str| {
        String::from_utf8(
            site::page(&site, &mandoc(), url)
                .expect("its page")
                .expect("rendered"),
        )
        .expect("UTF-8")
    };
    let html = render(&none.url);
    assert!(html.contains("Nothing describes SceAtlasNothing"));
    assert!(!html.contains("id=\"fields\""), "no layout");

    let timeval = type_of(&site, "timeval");
    assert!(timeval.described && !timeval.fields.is_empty() && timeval.size.is_some());
    assert!(render(&timeval.url).contains("id=\"fields\""));
}

/// A structure whose size somebody read as the length handed on with its pointer is not called
/// measured whole (atl-107.95). The control is the same structure without that source.
#[test]
fn a_size_read_in_the_code_is_called_no_measurement() {
    use atlas_choices::described::Library;
    use atlas_generate::type_pages::{pages, Measured};
    // The code is read handing the pointer on with 4, and a run may write as much.
    let nid = atlas_shared::nid("scePlanted");
    let measured = |run: Value| {
        let mut doc = json!({"library": "libPlanted", "structures": run,
                             "image": {"name": "p.sprx", "sha256": "0".repeat(64)}});
        let reading = json!({
            "image": "p.sprx", "sha256": "0".repeat(64), "method": "read", "assumes": "nothing",
            "task": "atl-107.95", "counts": {"exports": 1, "read": 1, "no_extent": 0},
            "functions": [{"address": "0x10", "nids": [nid], "arguments": [{
                "arg": 0, "lost": ["stored"],
                "accesses": [{"offset": 0, "width": 4, "access": "read", "at": "0x14",
                              "function": "0x10"}],
                "lengths": [{"offset": 0, "bytes": 4, "parameter": 1, "set": ["0x20"],
                             "at": "0x24", "function": "0x10"}]}]}]});
        atlas_choices::reach::lay(&mut doc, &reading).expect("a reading of the image");
        doc
    };
    let key = format!("libPlanted:{nid}:arg0");
    let planted = |sources: Value, measured: Value| {
        let names = json!({"library": "libPlanted", "structures": [{
            "structure": "ScePlanted", "measured": key, "sources": sources,
            "fields": [{"offset": 0, "name": "state", "type": "uint32_t"}]}]});
        let names = names.as_object().expect("an object");
        let library = Library {
            measured: &measured,
            names,
        };
        let asserts = Measured {
            asserts: vec!["_Static_assert(1, \"planted\");".into()],
            evidence: Vec::new(),
        };
        let asserts = BTreeMap::from([("ScePlanted".to_string(), asserts)]);
        let mut site = synthetic().0.clone();
        site.types = pages(&[library], &[], &asserts, support::pinned());
        let url = type_of(&site, "ScePlanted").url.clone();
        let page = site::page(&site, &mandoc(), &url).expect("its page");
        String::from_utf8(page.expect("rendered")).expect("UTF-8")
    };
    let named = json!({"for": ["structure"], "kind": "reading", "image": "p.sprx", "at": "0x10"});
    let size = json!({"for": ["size"], "kind": "reading", "image": "p.sprx", "at": "0x20"});
    let nothing = || measured(json!({}));
    let html = planted(json!([named, size]), nothing());
    for said in [
        "Its size is no measurement",
        "each but the size a measurement",
    ] {
        assert!(html.contains(said), "{said}: {html}");
    }
    assert!(!html.contains("Every size and offset below"), "{html}");
    // Without the source; and with it, where a run gives the same size: the header says so too.
    let run = json!({"from": {"function_nid": nid, "arg": 0}, "holes": [],
                     "accesses": [{"offset": 0, "width": 4, "access": "write", "at": "0x18"}],
                     "write_extent": {"bytes": 4, "method": "a run", "task": "ABI-1"}});
    let run = measured(json!({&key: run}));
    for html in [
        planted(json!([named]), nothing()),
        planted(json!([named, size]), run),
    ] {
        assert!(html.contains("Every size and offset below is a measurement"));
        assert!(html.contains("each a measurement"), "{html}");
    }
}

/// ATL-88: where a tree of include/ holds its kernel summary, the site has the page of kernel
/// interfaces, the index links it, and a function the summary lists links its rows there, each
/// row on the page linking the function back. The controls: a function the summary lists nothing
/// of has no such card; a site whose include/ holds no summary has no page and no card.
#[test]
fn a_function_that_reaches_a_number_links_its_row_on_the_kernel_page() {
    let (site, files) = synthetic();
    let kernel = site.kernel.as_ref().expect("the tree's kernel summary");
    assert_eq!(kernel.platform, "ps4");
    let page = text(files, reader::KERNEL_INTERFACES);
    let function = |name: &str| {
        site.functions
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let unlink = function("sceKernelUnlink");
    assert!(page.contains("id=\"ps4-nr-10\""), "{page}");
    assert!(page.contains(&format!("href=\"{}\"", unlink.url)), "{page}");
    assert!(text(files, reader::INDEX).contains("href=\"kernel-interfaces.html#ps4\""));
    let own = text(files, &unlink.url);
    assert!(
        own.contains("kernel-interfaces.html#ps4-nr-10\">nr 10 · run</a>"),
        "{own}"
    );
    // Every link resolves, and every anchor on the page a link names is there.
    assert_eq!(Vec::<String>::new(), link_faults(files));
    for (_, html) in html(files) {
        for href in attrs(&html, "href") {
            if let Some((_, anchor)) = href.split_once("kernel-interfaces.html#") {
                assert!(page.contains(&format!("id=\"{anchor}\"")), "no #{anchor}");
            }
        }
    }
    // Control: usleep reaches no number: no card.
    let usleep = function("sceKernelUsleep");
    assert!(!text(files, &usleep.url).contains("kernel-interfaces.html"));
    // Control: no summary in include/, no page and no card.
    let mut without = site.clone();
    without.kernel = None;
    let files = site::render(&without, &mandoc()).expect("rendered");
    assert!(!files.contains_key(reader::KERNEL_INTERFACES));
    assert!(!text(&files, &unlink.url).contains("kernel-interfaces.html"));
    assert!(!text(&files, reader::INDEX).contains("kernel-interfaces.html"));
}

/// Evaluate the tabs' display cascade for both selections, with the radio/label/panel order
/// their sibling selectors match. Only the small CSS contract used by these tabs is needed.
fn download_tabs_work(page: &str, css: &str) -> bool {
    let Some(tabs) = page.split("<div class=\"download-tabs\">").nth(1) else {
        return false;
    };
    let inputs: Vec<_> = tabs.split("<input ").skip(1).collect();
    if inputs.len() != 2 {
        return false;
    }
    for (i, platform) in ["ps4", "ps5"].iter().enumerate() {
        let prefix = format!(
            "type=\"radio\" name=\"download-platform\" id=\"download-{platform}\"{}><label for=\"download-{platform}\">{}</label>\n<section class=\"download-panel\">",
            if i == 0 { " checked" } else { "" },
            platform.to_uppercase()
        );
        if !inputs[i].starts_with(&prefix) {
            return false;
        }
        let panel = inputs[i].split("</section>").next().unwrap();
        let tree = if i == 0 { "orbis" } else { "prospero" };
        if !attrs(panel, "href")
            .iter()
            .all(|url| url.starts_with(&format!("include/{tree}/")))
        {
            return false;
        }
    }
    for selected in 0..2 {
        for panel in 0..2 {
            let mut display = "block";
            let mut specificity = 0;
            for rule in css.split('}') {
                let Some((selector, declarations)) = rule.split_once('{') else {
                    continue;
                };
                let rank = match selector.trim() {
                    ".download-panel" => 1,
                    ".download-tabs > input + label + .download-panel" => 2,
                    ".download-tabs > input:checked + label + .download-panel"
                        if panel == selected =>
                    {
                        3
                    }
                    _ => continue,
                };
                for declaration in declarations.split(';') {
                    if let Some(("display", value)) = declaration.trim().split_once(':') {
                        if rank >= specificity {
                            display = value.trim();
                            specificity = rank;
                        }
                    }
                }
            }
            if display != if panel == selected { "block" } else { "none" } {
                return false;
            }
        }
    }
    true
}

/// ATL-105: synthetic files control the folded groups and platform tabs; a second render is identical.
#[test]
fn downloads_are_short_folded_and_grouped() {
    let mut one = synthetic().0.clone();
    let names = [
        "libExample.h",
        "libExample.names.h",
        "kernel-syscalls.csv",
        "kernel-ioctls.csv",
        "kernel-devices.csv",
        "kernel-sysctls.csv",
        "kernel-not-read.csv",
        "kernel-interfaces.json",
        "availability.json",
        "kernel_error.h",
        "types.h",
        "libExample.unprefixed.h",
    ];
    one.index.downloads = names
        .iter()
        .map(|name| reader::Download {
            url: format!("include/orbis/{name}"),
            name: name.to_string(),
            bytes: 1500,
        })
        .collect();
    for d in &one.index.downloads {
        one.downloads.insert(d.url.clone(), vec![b'x'; d.bytes]);
    }
    let render = |sites: &[Site]| {
        String::from_utf8(
            site::page_of(sites, &mandoc(), reader::INDEX)
                .unwrap()
                .unwrap(),
        )
        .unwrap()
    };
    let page = render(&[one.clone()]);
    let downloads = page.split("<h2>Downloads</h2>").nth(1).unwrap();
    assert!(downloads.contains("1.5 KB"));
    assert!(downloads.contains("<details class=\"single-files\"><summary>"));
    assert!(!downloads.contains(" open") && !downloads.contains("type=\"radio\""));
    assert!(
        downloads.contains("Reproducible")
            && downloads.contains("tar -xzf")
            && downloads.contains("cc -I")
    );
    assert!(
        !downloads.contains("mdoc")
            && !downloads.contains("timestamp")
            && !downloads.contains(" bytes")
    );
    let archive = one.index.archive.as_ref().unwrap();
    assert!(downloads.contains(&format!(
        "title=\"{}\">{}…",
        archive.sha256,
        &archive.sha256[..12]
    )));
    assert!(downloads.find(&archive.url).unwrap() < downloads.find("Single files").unwrap());
    let groups_ok = |page: &str| {
        let group = |name: &str| -> Vec<String> {
            page.split(&format!("<h3>{name}</h3>"))
                .nth(1)
                .unwrap_or("")
                .split("</ul>")
                .next()
                .unwrap_or("")
                .split("<li>")
                .skip(1)
                .map(str::to_string)
                .collect()
        };
        let headers = group("Headers");
        let kernel = group("Kernel");
        let other = group("Other");
        headers.len() == 1
            && headers[0].contains("libExample.h")
            && headers[0].contains("libExample.names.h")
            && kernel.len() == 6
            && names[2..8]
                .iter()
                .all(|name| kernel.iter().any(|row| row.contains(name)))
            && other.len() == 4
            && names[8..]
                .iter()
                .all(|name| other.iter().any(|row| row.contains(name)))
    };
    assert!(groups_ok(downloads));
    for broken in [
        downloads.replace("libExample.names.h", "missing"),
        downloads.replace("kernel-syscalls.csv", "missing"),
        downloads.replace("availability.json", "missing"),
        downloads.replace(" · ", "</li><li>"),
    ] {
        assert!(!groups_ok(&broken));
    }
    let mut two = one.clone();
    two.index.platform = "ps5".into();
    for d in &mut two.index.downloads {
        d.url = d.url.replace("orbis", "prospero");
    }
    two.downloads = one
        .downloads
        .iter()
        .map(|(url, bytes)| (url.replace("orbis", "prospero"), bytes.clone()))
        .collect();
    let both = [one.clone(), two];

    let joined = render(&both);
    assert_eq!(joined, render(&both));
    let files = site::render_all(&both, &mandoc()).unwrap();
    assert_eq!(files, site::render_all(&both, &mandoc()).unwrap());
    let mut changed = both.clone();
    changed[1].index.downloads[0].bytes += 1000;
    assert_ne!(files, site::render_all(&changed, &mandoc()).unwrap());
    assert_eq!(Vec::<String>::new(), link_faults(&files));
    for site in &both {
        for d in &site.index.downloads {
            assert_eq!(files.get(&d.url), site.downloads.get(&d.url));
            let mut missing = files.clone();
            missing.remove(&d.url).expect("the listed file is emitted");
            assert!(link_faults(&missing).iter().any(|f| f.contains(&d.url)));
        }
    }
    let layout_ok = |page: &str| {
        page.contains("<details class=\"single-files\"><summary>")
            && !page.contains("<details class=\"single-files\" open")
            && ["Headers", "Kernel", "Other"]
                .iter()
                .all(|group| page.contains(&format!("<h3>{group}</h3>")))
            && ["tar -xzf", "cc -I", "Reproducible", "1.5 KB"]
                .iter()
                .all(|s| page.contains(s))
            && page.contains(&format!(
                "title=\"{}\">{}…",
                archive.sha256,
                &archive.sha256[..12]
            ))
    };
    assert!(layout_ok(&joined));
    for broken in [
        joined.replace("<summary>", " open><summary>"),
        joined.replace("<h3>Headers</h3>", ""),
        joined.replace("<h3>Kernel</h3>", ""),
        joined.replace("<h3>Other</h3>", ""),
        joined.replace("tar -xzf", ""),
        joined.replace("cc -I", ""),
        joined.replace("Reproducible", ""),
        joined.replace("1.5 KB", "1500 bytes"),
        joined.replace(&archive.sha256, ""),
    ] {
        assert!(!layout_ok(&broken));
    }
    let css = text(&files, site::STYLE);
    assert!(download_tabs_work(&joined, &css));
    for selector in [
        ".download-tabs > input + label + .download-panel",
        ".download-tabs > input:checked + label + .download-panel",
    ] {
        let broken = css.replace(selector, ".removed");
        assert!(!download_tabs_work(&joined, &broken));
    }
    for broken in [
        joined.replace(" checked", ""),
        joined.replace("name=\"download-platform\"", "name=\"separate\""),
        joined.replace("for=\"download-ps5\"", "for=\"missing\""),
        joined.replace("class=\"download-panel\"", "class=\"missing\""),
    ] {
        assert!(!download_tabs_work(&broken, &css));
    }
    let mut empty = one.clone();
    empty.index.downloads.clear();
    let control = render(&[empty]);
    assert!(!control.contains("libExample.names.h") && !control.contains("1.5 KB"));
    assert!(!page.contains("id=\"download-ps5\""));
    for path in [
        reader::INDEX,
        reader::CHANGELOG,
        &one.libraries[0].summary.url,
        &one.functions[0].url,
    ] {
        let html = String::from_utf8(
            site::page_of(&[one.clone()], &mandoc(), path)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        let top = html
            .split("<header class=\"top\">")
            .nth(1)
            .unwrap()
            .split("</header>")
            .next()
            .unwrap();
        let top_ok =
            |top: &str| top.matches(" download").count() == 1 && top.contains("Download headers");
        assert!(top_ok(top));
        assert!(!top_ok(&top.replace(" download", "")));
        assert!(!top_ok(&format!(
            "{top}<a href=\"extra.h\" download>Header</a>"
        )));

        let expected: Vec<&str> = if path == one.libraries[0].summary.url {
            one.libraries[0]
                .summary
                .headers
                .iter()
                .map(|h| h.url.as_str())
                .collect()
        } else if path == one.functions[0].url {
            vec![&one.functions[0].header_url, &one.functions[0].manual_url]
        } else {
            Vec::new()
        };
        let page_buttons_ok = |page: &str| {
            let buttons = page
                .split("<div class=\"page-downloads\">")
                .nth(1)
                .and_then(|p| p.split("</div>").next())
                .unwrap_or("");
            buttons.matches(" download").count() == expected.len()
                && expected.iter().all(|url| {
                    buttons.contains(&format!("href=\"{}{url}\" download", site::root_of(path)))
                })
        };
        assert!(page_buttons_ok(&html), "{path}: missing page downloads");
        let extra = html.replace(
            "<div class=\"page-downloads\">",
            "<div class=\"page-downloads\"><a href=\"extra.h\" download>Extra</a>",
        );
        assert!(!page_buttons_ok(&extra));
        for url in &expected {
            assert!(!page_buttons_ok(&html.replace(
                &format!("href=\"{}{url}\" download", site::root_of(path)),
                ""
            )));
        }
    }
}

/// atl-107.89: the page of a structure declared opaque says that it is not laid out, though the
/// decompiler is told its name. The control: the same structure with a field is laid out.
#[test]
fn an_opaque_structure_has_a_page_without_a_layout_with_a_field_control() {
    use atlas_choices::described::Library;
    use atlas_generate::type_pages::pages;
    let page = |rest: Value| {
        let mut entry = json!({"structure": "ScePlanted"});
        let rest = rest.as_object().expect("an object").clone();
        entry.as_object_mut().expect("an object").extend(rest);
        let names = json!({"library": "libPlanted", "structures": [entry]});
        let library = Library {
            measured: &json!({"library": "libPlanted"}),
            names: names.as_object().expect("an object"),
        };
        let all = pages(&[library], &[], &BTreeMap::new(), support::pinned());
        let of = |p: &&atlas_generate::type_pages::TypePage| p.name == "ScePlanted";
        all.iter().find(of).expect("its page").clone()
    };
    let opaque = page(json!({"opaque": true}));
    assert!(!opaque.described && !opaque.measured, "{opaque:?}");
    assert_eq!("names/, not laid out", opaque.source_word);
    let laid = page(json!({"fields": [{"offset": 0, "name": "state", "type": "uint32_t"}]}));
    assert!(laid.described && laid.fields.len() == 1, "{laid:?}");
}
