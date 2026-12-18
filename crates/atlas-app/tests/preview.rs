// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The live preview (ATL-17), over the synthetic project of atlas_app::tiny: with no edit, the
//! header, the manual page and the site page atlas-app generates in memory are what `atlas-cli
//! generate`, `manuals` and `site` write, byte for byte; a parameter renamed and not saved changes
//! the header and the page, and only its library is generated again; a name contradicting the
//! measurement is the generator's refusal. Every check with its control.
//!
//! ⚠ The project is the working directory while it is open: every test of this binary opens the
//! same one, and none saves.

mod support;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use atlas_api::{Asserts, Atlas, Command, Edit, FunctionId, PageId, Part};
use atlas_app::commands::generate::Generate;
use atlas_app::commands::Io;
use atlas_app::tiny;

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

fn open() -> atlas_app::api::App {
    tiny::open(scratch(), &support::settings()).unwrap_or_else(|e| panic!("{e}"))
}

/// What atlas-cli writes, run in the project into directories beside it, never into it: the
/// headers (`include/orbis`), the manual pages and the site over those headers.
struct Written {
    include: PathBuf,
    man: PathBuf,
    site: PathBuf,
}

fn written() -> &'static Written {
    static WRITTEN: OnceLock<Written> = OnceLock::new();
    WRITTEN.get_or_init(|| {
        let _project = open(); // the working directory is the project's
        let out = scratch().join("written");
        let w = Written {
            include: out.join("include"),
            man: out.join("man"),
            site: out.join("site"),
        };
        let settings = support::settings();
        let g = Generate {
            out: Some(w.include.clone()),
            ..Generate::default()
        };
        cli("generate", |io| {
            atlas_app::commands::generate::generate(&g, &settings, io)
        });
        let g = Generate {
            out: Some(w.include.join("libc-report.md")),
            ..Generate::default()
        };
        cli("libc-report", |io| {
            atlas_app::commands::generate::libc_report(&g, &settings, io)
        });
        let g = Generate {
            out: Some(w.man.clone()),
            ..Generate::default()
        };
        cli("manuals", |io| {
            atlas_app::commands::generate::manuals(&g, &settings, io)
        });
        let g = Generate {
            out: Some(w.site.clone()),
            include: Some(w.include.clone()),
            ..Generate::default()
        };
        cli("site", |io| {
            atlas_app::commands::generate::site(&g, &settings, &[], io)
        });
        w
    })
}

const ARCHIVE: &str = "orbis-headers.tar.gz";

/// The files a `.tar.gz` holds.
fn atlas_generate_archive(gz: &[u8]) -> std::collections::BTreeMap<String, Vec<u8>> {
    atlas_generate::archive::read(gz).unwrap_or_else(|e| panic!("{e}"))
}

/// An atlas-cli command run, which must succeed.
fn cli(what: &str, run: impl FnOnce(&mut Io) -> i32) {
    let (mut o, mut e) = (Vec::new(), Vec::new());
    let code = run(&mut Io {
        out: &mut o,
        err: &mut e,
    });
    assert_eq!(code, 0, "{what}: {}", String::from_utf8_lossy(&e));
}

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_testkit::nid(name))
}

fn page(name: &str) -> PageId {
    PageId {
        name: name.into(),
        section: "3".into(),
    }
}

fn header_text(a: &dyn Atlas) -> String {
    let h = a.header(a.revision(), tiny::TINY).expect("the headers");
    assert_eq!(h.refused, None);
    let own = format!("{}.h", tiny::TINY);
    assert_eq!(h.files.first().map(|f| f.name.as_str()), Some(own.as_str()));
    h.files[0].text.clone()
}

fn markdown_of(mdoc: &str) -> String {
    atlas_app::api::project::markdown_of(&support::settings().mandoc, mdoc).expect("mandoc")
}

/// With no edit, each output is atlas-cli's, byte for byte; the control, another library's file
/// or another page, is not.
#[test]
fn with_no_edit_the_preview_is_what_atlas_cli_writes() {
    let w = written();
    let a = open();
    let header = header_text(&a);
    let file =
        |p: PathBuf| std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let bytes = |p: PathBuf| std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let cli_header = file(w.include.join(format!("orbis/{}.h", tiny::TINY)));
    assert_eq!(header, cli_header);
    let caller = file(w.include.join(format!("orbis/{}.names.h", tiny::TINY)));
    assert_ne!(header, caller, "control: another file differs");

    let manual = a
        .manual(a.revision(), &page(tiny::TINY_PAGE))
        .expect("the page");
    let cli_page = file(w.man.join(format!("orbis/man3/{}.3", tiny::TINY_PAGE)));
    assert_eq!(manual.markdown, markdown_of(&cli_page));
    assert!(
        manual.from.starts_with("atlas-cli manuals"),
        "{}",
        manual.from
    );
    let other = file(w.man.join("orbis/man3/sceTinyTakesMode.3"));
    assert_ne!(
        manual.markdown,
        markdown_of(&other),
        "control: another page differs"
    );

    let url = a
        .preview_url(a.revision(), &f(tiny::TINY_PAGE))
        .expect("an address");
    assert_eq!(url, format!("{}/{}.html", tiny::TINY, tiny::TINY_PAGE));
    let served = a.preview_page(a.revision(), &url).expect("the page");
    assert_eq!(served.content_type, "text/html; charset=utf-8");
    assert_eq!(served.body, bytes(w.site.join(&url)));
    let index = a
        .preview_page(a.revision(), "index.html")
        .expect("the index");
    assert_eq!(index.body, bytes(w.site.join("index.html")));
    assert_ne!(served.body, index.body, "control: another page differs");
    // ATL-50: OrbKit's logo and the favicon, served as atlas-cli writes them, as images.
    for (path, kind) in [
        ("assets/orbkit-logo.svg", "image/svg+xml"),
        ("assets/orbkit-32.png", "image/png"),
    ] {
        let served = a.preview_page(a.revision(), path).expect("an asset");
        assert_eq!(
            (kind, bytes(w.site.join(path))),
            (served.content_type.as_str(), served.body)
        );
    }
    assert!(
        a.preview_page(a.revision(), "assets/orbkit-1024.png")
            .is_err(),
        "control: a size the site lacks"
    );
    // ATL-35: every type's page, and their index, served as atlas-cli writes them.
    let types: Vec<String> = std::fs::read_dir(w.site.join("types"))
        .expect("the type pages")
        .flatten()
        .map(|e| format!("types/{}", e.file_name().to_string_lossy()))
        .collect();
    assert!(types.len() > 1, "{types:?}");
    for path in &types {
        let served = a.preview_page(a.revision(), path).expect("a type's page");
        assert_eq!(served.body, bytes(w.site.join(path)), "{path}");
    }
    // ATL-18: the headers' archive, served from the session, is the one atlas-cli writes, and holds
    // include/ as atlas-cli generate and libc-report write it.
    let archive = a.preview_page(a.revision(), ARCHIVE).expect("the archive");
    assert_eq!(archive.content_type, "application/gzip");
    assert_eq!(archive.body, bytes(w.site.join(ARCHIVE)));
    let held = atlas_generate_archive(&archive.body);
    assert_eq!(held["UNLICENSE"], atlas_generate::UNLICENSE.as_bytes());
    let own = format!("include/orbis/{}.h", tiny::TINY);
    assert_eq!(held[&own], cli_header.as_bytes());
    assert_eq!(
        held["include/libc-report.md"],
        bytes(w.include.join("libc-report.md"))
    );
    assert_eq!(
        held.len(),
        std::fs::read_dir(w.include.join("orbis"))
            .expect("include")
            .count()
            + 3,
        "every file of include/"
    );
    // A path the site has no file at is not found.
    assert!(matches!(
        a.preview_page(a.revision(), "nothing.html"),
        Err(atlas_api::Refusal::NotFound { .. })
    ));
    // The header's asserts hold, compiled alone for the console.
    match a
        .header(a.revision(), tiny::TINY)
        .expect("the headers")
        .asserts
    {
        Asserts::Hold { count, .. } => assert!(count > 0, "the header asserts nothing"),
        other => panic!("{other:?}"),
    }
}

fn rename(a: &mut dyn Atlas, to: &str) {
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::Param {
            function: f(tiny::TINY_PAGE),
            index: 0,
            part: Part::Name,
            text: to.into(),
            source: support::reading(a, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("the rename: {r}"));
}

/// A parameter renamed and not saved changes the header, the manual page and the site page, and
/// only its library is read again; the control, the same queries before the rename, name the
/// parameter as names/ does.
#[test]
fn a_rename_not_saved_changes_the_header_and_the_page() {
    let mut a = open();
    let before = header_text(&a);
    let page_before = a
        .manual(a.revision(), &page(tiny::TINY_PAGE))
        .expect("page");
    let url = a
        .preview_url(a.revision(), &f(tiny::TINY_PAGE))
        .expect("url");
    let site_before = a.preview_page(a.revision(), &url).expect("site page").body;
    let archive_before = a.preview_page(a.revision(), ARCHIVE).expect("archive").body;
    assert!(before.contains("const char *path"), "{before}");
    assert!(!before.contains("renamedpath"));
    let read = a.previews_generated();
    assert!(read.contains(&tiny::TINY.to_string()), "{read:?}");

    rename(&mut a, "renamedpath");
    let after = header_text(&a);
    assert!(after.contains("const char *renamedpath"), "{after}");
    assert!(!after.contains("const char *path)"), "{after}");
    let page_after = a
        .manual(a.revision(), &page(tiny::TINY_PAGE))
        .expect("page");
    assert_ne!(page_after.markdown, page_before.markdown);
    assert!(
        page_after.markdown.contains("renamedpath"),
        "{}",
        page_after.markdown
    );
    let site_after = a.preview_page(a.revision(), &url).expect("site page").body;
    assert_ne!(site_after, site_before);
    assert!(String::from_utf8_lossy(&site_after).contains("renamedpath"));
    // ATL-18: the archive holds the header as it is now; the control, before the rename, did not.
    let archive_after = a.preview_page(a.revision(), ARCHIVE).expect("archive").body;
    assert_ne!(archive_after, archive_before);
    let own = format!("include/orbis/{}.h", tiny::TINY);
    let held = atlas_generate_archive(&archive_after);
    assert_eq!(held[&own], after.as_bytes());
    assert!(
        !String::from_utf8_lossy(&atlas_generate_archive(&archive_before)[&own])
            .contains("renamedpath")
    );
    // Only the library renamed in was read again.
    let again: Vec<String> = a.previews_generated()[read.len()..].to_vec();
    assert_eq!(again, vec![tiny::TINY.to_string()]);
    // Nothing was written: names/ is as it was.
    let names = std::fs::read_to_string(format!("names/{}.yaml", tiny::TINY)).expect("names");
    assert!(!names.contains("renamedpath"));
}

/// A name whose type contradicts the measurement is the generator's refusal, beside which the
/// asserts are not run; the control, the name the file has, generates.
#[test]
fn a_contradiction_is_the_generators_refusal() {
    let mut a = open();
    assert_eq!(
        a.header(a.revision(), tiny::TINY).expect("headers").refused,
        None
    );
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::Param {
            function: f(tiny::TINY_PAGE),
            index: 0,
            part: Part::Type,
            text: "char".into(),
            source: support::reading(&a, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("the type: {r}"));
    let h = a.header(a.revision(), tiny::TINY).expect("headers");
    let why = h.refused.expect("refused");
    assert!(why.contains("contradicts"), "{why}");
    assert!(h.files.is_empty());
    assert!(
        matches!(h.asserts, Asserts::NotRun { .. }),
        "{:?}",
        h.asserts
    );
    let refused = a.manual(a.revision(), &page(tiny::TINY_PAGE));
    assert!(
        matches!(&refused, Err(atlas_api::Refusal::Refused { why, .. }) if why.contains("atlas-cli manuals refuses")),
        "{refused:?}"
    );
}

/// How many times `block`, a header's block, is a slice of `text`, a header: its lines, from a
/// line after a blank one to a line before a blank one.
fn slices(text: &str, block: &[String]) -> usize {
    format!("\n{text}")
        .matches(&format!("\n\n{}\n\n", block.join("\n")))
        .count()
}

/// Every header atlas-cli writes, by file name.
fn cli_headers() -> Vec<(String, String)> {
    let dir = written().include.join("orbis");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .expect("include/orbis")
        .flatten()
        .map(|e| {
            let text = std::fs::read_to_string(e.path()).expect("a header");
            (e.file_name().to_string_lossy().into_owned(), text)
        })
        .collect();
    out.sort();
    out
}

/// The header block a view shows for `function`, where the header carries one.
fn shown_block(a: &dyn Atlas, function: &FunctionId) -> Option<Vec<String>> {
    let d = a
        .declaration(a.revision(), function)
        .unwrap_or_else(|r| panic!("{function:?}: {r}"));
    let none = d.header.iter().any(|l| l.starts_with('○'));
    assert!(!d.header.iter().any(|l| l.starts_with('⚠')), "{d:?}");
    (!none).then_some(d.header)
}

/// ATL-56.1: every page atlas-cli writes is the page a view asks for its function alone, and
/// every block a view shows is once in the header atlas-cli writes for it; the control, a
/// parameter renamed and not saved, gives a page and a block atlas-cli's do not hold, and that the
/// preview's header does.
#[test]
fn every_page_and_block_asked_alone_is_what_atlas_cli_writes() {
    let w = written();
    let mut a = open();
    let mut pages = 0;
    for e in std::fs::read_dir(w.man.join("orbis/man3"))
        .expect("orbis/man3")
        .flatten()
    {
        let file = e.file_name().to_string_lossy().into_owned();
        let name = file.strip_suffix(".3").expect("a page of section 3");
        let text = std::fs::read_to_string(e.path()).expect("a page");
        let manual = a
            .manual(a.revision(), &page(name))
            .unwrap_or_else(|r| panic!("{name}: {r}"));
        assert_eq!(manual.markdown, markdown_of(&text), "{name}");
        pages += 1;
    }
    assert!(pages > 2, "{pages} pages");

    let headers = cli_headers();
    let mut blocks = 0;
    for (function, name) in a.functions() {
        let Some(block) = shown_block(&a, &function) else {
            continue;
        };
        let held: usize = headers.iter().map(|(_, t)| slices(t, &block)).sum();
        assert_eq!(
            held, 1,
            "{name}: its block is not once in the headers:\n{block:?}"
        );
        blocks += 1;
    }
    assert!(blocks > 2, "{blocks} blocks");

    // Control: renamed and not saved, the page and the block are not atlas-cli's; the block is
    // the header's as the preview generates it now.
    let cli_page = std::fs::read_to_string(w.man.join(format!("orbis/man3/{}.3", tiny::TINY_PAGE)))
        .expect("the page");
    rename(&mut a, "renamedalone");
    let manual = a
        .manual(a.revision(), &page(tiny::TINY_PAGE))
        .expect("the page");
    assert_ne!(manual.markdown, markdown_of(&cli_page));
    assert!(
        manual.markdown.contains("renamedalone"),
        "{}",
        manual.markdown
    );
    let block = shown_block(&a, &f(tiny::TINY_PAGE)).expect("a block");
    assert!(block.join("\n").contains("renamedalone"), "{block:?}");
    let held: usize = headers.iter().map(|(_, t)| slices(t, &block)).sum();
    assert_eq!(held, 0);
    assert_eq!(slices(&header_text(&a), &block), 1);
}

/// ATL-56.1: the library's refusal of its pages is asked once for every page asked at a revision,
/// and again after an edit, which a page asked then answers; the control, a name contradicting
/// the measurement made after pages were generated, is refused, not answered from before.
#[test]
fn the_pages_refusal_is_asked_once_per_revision() {
    let mut a = open();
    let asked = |a: &atlas_app::api::App| {
        a.preview_refusals()
            .iter()
            .filter(|l| *l == tiny::TINY)
            .count()
    };
    let before = asked(&a);
    for name in [tiny::TINY_PAGE, "sceTinyTakesMode", tiny::TINY_PAGE] {
        a.manual(a.revision(), &page(name))
            .unwrap_or_else(|r| panic!("{name}: {r}"));
    }
    assert_eq!(asked(&a), before + 1, "once for every page at a revision");

    rename(&mut a, "askedagain");
    let manual = a
        .manual(a.revision(), &page(tiny::TINY_PAGE))
        .expect("the page");
    assert!(manual.markdown.contains("askedagain"));
    a.manual(a.revision(), &page("sceTinyTakesMode"))
        .expect("the page");
    assert_eq!(asked(&a), before + 2, "again after the edit, once");

    // Control: a contradiction is the refusal at its revision, whatever was answered before it.
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::Param {
            function: f(tiny::TINY_PAGE),
            index: 0,
            part: Part::Type,
            text: "char".into(),
            source: support::reading(&a, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("the type: {r}"));
    for name in [tiny::TINY_PAGE, "sceTinyTakesMode"] {
        let refused = a.manual(a.revision(), &page(name));
        assert!(
            matches!(&refused, Err(atlas_api::Refusal::Refused { why, .. }) if why.contains("contradicts")),
            "{name}: {refused:?}"
        );
    }
    assert_eq!(asked(&a), before + 3);
}

/// ATL-56.1: a function's result says its library is not written now where the library's check
/// refuses, from the check made once for the revision; an edit tried says what the check says now
/// and that it is checked when applied. The control: with no contradiction, no such status.
#[test]
fn the_result_says_when_its_library_is_not_written() {
    let mut a = open();
    let tiny = f(tiny::TINY_PAGE);
    let clean = a.result(a.revision(), &tiny).expect("the result");
    assert_eq!(clean.written, atlas_api::Written::default(), "control");
    let asked = a.preview_refusals().len();
    let tried = a
        .preview_edit(
            a.revision(),
            &Edit::Doc {
                function: tiny.clone(),
                param: None,
                text: "Tried.".into(),
                source: support::reading(&a, &f(tiny::TINY_PAGE)),
                also: vec![],
            },
        )
        .expect("a preview");
    assert!(tried.after.written.when_applied);
    assert_eq!(tried.after.written.header, None);
    assert_eq!(a.preview_refusals().len(), asked, "a trial runs no check");

    // A contradiction planted in the names: the library is not written, and the result says why
    // while it still shows the function's lines.
    let against = a.revision();
    a.command(Command {
        against,
        edit: Edit::Param {
            function: tiny.clone(),
            index: 0,
            part: Part::Type,
            text: "char".into(),
            source: support::reading(&a, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("the type: {r}"));
    let refused = a.result(a.revision(), &tiny).expect("the result");
    let why = refused.written.header.clone().expect("not written");
    assert!(why.contains("contradicts"), "{why}");
    assert_eq!(refused.written.manual.as_deref(), Some(why.as_str()));
    assert!(!refused.header.is_empty(), "its block is still shown");
    // Another function of the library: not written either.
    let other = a
        .result(a.revision(), &f("sceTinyTakesMode"))
        .expect("the result");
    assert!(other.written.header.is_some());
}

/// ATL-55.10 (board `Header`): every declaration of the library's own header is its own lines of
/// the file: a function's are the block the header carries for it, a structure's its definition
/// under the link to its evidence, with its fields, its filler and its size; a function whose
/// line says less than its entry says so. The control: a library the generator refuses has no
/// declarations.
#[test]
fn the_header_s_declarations_are_its_own_lines() {
    use atlas_api::DeclarationKind;
    let a = open();
    let h = a.header(a.revision(), tiny::TINY).expect("the headers");
    let own = &h.files[0];
    let lines: Vec<&str> = own.text.lines().collect();
    assert!(!h.declarations.is_empty());
    let mut last = 0;
    for d in &h.declarations {
        assert!(
            d.first >= last && d.end > d.first && d.end <= lines.len(),
            "{d:?}"
        );
        last = d.end;
        if let Some(f) = &d.function {
            let block = shown_block(&a, f).expect("a declared function's block");
            let span: Vec<String> = lines[d.first..d.end]
                .iter()
                .map(|l| l.to_string())
                .collect();
            assert_eq!(span, block, "{}", d.name);
        }
    }
    let path = h
        .declarations
        .iter()
        .find(|d| d.name == tiny::TINY_PAGE)
        .expect("sceTinyTakesPath is declared");
    assert!(!path.says_less, "its whole prototype is declared");
    let mode = h
        .declarations
        .iter()
        .find(|d| d.name == "sceTinyTakesMode")
        .expect("sceTinyTakesMode is declared");
    assert!(mode.says_less, "its argument list is left out");
    let s = h
        .declarations
        .iter()
        .find(|d| d.kind == DeclarationKind::Structure)
        .expect("TinyObject");
    assert_eq!(
        (s.name.as_str(), s.fields, s.filler, s.size),
        ("TinyObject", 3, 2, Some(24))
    );
    assert!(lines[s.first].contains("evidence"), "{}", lines[s.first]);
    assert!(s.layout.is_some(), "its layout, to open in Structures");
    // Control: a contradiction refuses the library, and nothing is declared.
    let mut c = open();
    let against = c.revision();
    c.command(Command {
        against,
        edit: Edit::Param {
            function: f(tiny::TINY_PAGE),
            index: 0,
            part: Part::Type,
            text: "char".into(),
            source: support::reading(&a, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .unwrap_or_else(|r| panic!("the type: {r}"));
    let refused = c.header(c.revision(), tiny::TINY).expect("the headers");
    assert!(refused.refused.is_some());
    assert!(refused.declarations.is_empty());
}

/// A page whose `.Os` is empty is footed FreeBSD, never the host's system; a page that names its
/// system keeps it (the control).
#[test]
fn a_page_with_no_os_is_footed_freebsd_not_the_host() {
    let page = |os: &str| {
        format!(
            ".Dd July 28, 2015\n.Dt UNLINK 2\n.Os{os}\n.Sh NAME\n.Nm unlink\n.Nd remove a link\n"
        )
    };
    let bare = markdown_of(&page(""));
    assert!(bare.contains("FreeBSD"), "{bare}");
    let host = String::from_utf8(
        std::process::Command::new("uname")
            .arg("-s")
            .output()
            .expect("uname")
            .stdout,
    )
    .expect("utf8");
    let host = host.trim();
    if host != "FreeBSD" {
        assert!(!bare.contains(host), "{bare}");
    }
    let named = markdown_of(&page(" PS4"));
    assert!(
        named.contains("PS4") && !named.contains("FreeBSD"),
        "{named}"
    );
}

/// Evidence travels with HeaderPreview and changes with an unsaved edit. The control keeps
/// the old preview: it still carries the old type, never the newly chosen spelling.
#[test]
fn a_headers_evidence_changes_with_its_entry() {
    use atlas_api::{ArgPart, Element, HeaderFact};
    let mut a = open();
    let facts = |a: &dyn Atlas| {
        a.header(a.revision(), tiny::TINY)
            .expect("headers")
            .declarations
            .into_iter()
            .find(|d| d.name == "sceTinyTakesMode")
            .expect("mode declaration")
            .evidence
    };
    let before = facts(&a);
    let cached = facts(&a);
    assert!(std::sync::Arc::ptr_eq(&before, &cached));
    assert!(!std::sync::Arc::ptr_eq(
        &before,
        &std::sync::Arc::new((*before).clone())
    ));
    let has_type = |e: &[atlas_api::HeaderEvidence], ty: &str| {
        e.iter().any(|e| matches!(&e.fact,
        HeaderFact::Chosen { element: Element::Argument { position: 0, part: ArgPart::Type }, value } if value == ty))
    };
    assert!(has_type(&before, "int32_t"));
    a.command(Command {
        against: a.revision(),
        edit: Edit::Param {
            function: f("sceTinyTakesMode"),
            index: 0,
            part: Part::Type,
            text: "uint32_t".into(),
            source: support::reading(&a, &f(tiny::TINY_PAGE)),
            also: vec![],
        },
    })
    .expect("a same-width type choice");
    let after = facts(&a);
    assert!(has_type(&after, "uint32_t"));
    assert!(!has_type(&after, "int32_t"));
    assert!(!has_type(&before, "uint32_t"));
}

/// The app matches the generated header while local citations and header evidence retain
/// the model's quotation. Control: the same edit with a person's reading keeps the header
/// identical and removes the model quotation from local evidence.
#[test]
fn model_citations_keep_quotes_while_header_spans_match_published_text() {
    let mut app = open();
    let function = f(tiny::TINY_PAGE);
    let listing = app.listing(app.revision(), &function).unwrap();
    let line = listing.lines.iter().find(|l| l.address.is_some()).unwrap();
    let insn: String = line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    let image = listing.image.unwrap();
    let at = format!("{:#x}", line.address.unwrap());
    let edit = |source| Edit::Param {
        function: function.clone(),
        index: 0,
        part: Part::Name,
        text: "model_path".into(),
        source,
        also: vec![],
    };
    app.command(Command {
        against: app.revision(),
        edit: edit(atlas_api::Source::ModelReading {
            model: "synthetic/header-reader".into(),
            image: image.clone(),
            at: at.clone(),
            insn: insn.clone(),
        }),
    })
    .unwrap();
    let local = app.declaration(app.revision(), &function).unwrap();
    let cited = local
        .sources
        .iter()
        .find(|s| s.kind == "model-reading")
        .unwrap();
    assert!(cited.text.contains(&insn) && cited.label.contains(&insn));
    let header = app.header(app.revision(), tiny::TINY).unwrap();
    let declaration = header
        .declarations
        .iter()
        .find(|d| d.function.as_ref() == Some(&function))
        .unwrap();
    assert!(declaration.evidence.iter().any(|e| e.precise.contains(&insn)
        && matches!(&e.source, Some(atlas_api::By::ModelReading { insn: quote, .. }) if quote == &insn)));
    let lines: Vec<_> = header.files[0].text.lines().map(str::to_string).collect();
    let block = shown_block(&app, &function).unwrap();
    assert_eq!(lines[declaration.first..declaration.end], block);
    let mut missing = lines.clone();
    missing.remove(declaration.first);
    assert_ne!(
        missing.get(declaration.first..declaration.end),
        Some(block.as_slice())
    );
    let result = app.result(app.revision(), &function).unwrap();
    assert!(result.manual.join("\n").contains("synthetic/header-reader"));
    assert!(!result.manual.join("\n").contains(&insn));
    app.command(Command {
        against: app.revision(),
        edit: edit(atlas_api::Source::Reading {
            corpus: None,
            image,
            at,
        }),
    })
    .unwrap();
    let person = app.declaration(app.revision(), &function).unwrap();
    assert!(person
        .sources
        .iter()
        .all(|s| s.kind != "model-reading" && !s.text.contains(&insn)));
    assert_eq!(
        app.header(app.revision(), tiny::TINY).unwrap().files,
        header.files
    );
}
