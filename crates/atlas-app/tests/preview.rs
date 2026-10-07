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

use atlas_api::{Asserts, Atlas, Command, Edit, FunctionId, PageId, Part, Source};
use atlas_app::commands::generate::Generate;
use atlas_app::commands::Io;
use atlas_app::tiny;

/// The project, built once.
fn scratch() -> &'static Path {
    static SCRATCH: OnceLock<PathBuf> = OnceLock::new();
    SCRATCH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("atlas-app-preview-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let out = dir.join("build");
        let (flags, also) = tiny::flags();
        let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
        let apart = out.join("unmeasured");
        let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
        let modules = tiny::Modules {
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
            out: Some(w.include.join("orbis")),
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
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_testkit::nid(name),
    }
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
    let cli_page = file(w.man.join(format!("man3/{}.3", tiny::TINY_PAGE)));
    assert_eq!(manual.markdown, markdown_of(&cli_page));
    assert!(
        manual.from.starts_with("atlas-cli manuals"),
        "{}",
        manual.from
    );
    let other = file(w.man.join("man3/sceTinyTakesMode.3"));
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
            + 1,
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
            source: Source::Reading {
                image: "libSceTiny.sprx".into(),
                at: "0x0".into(),
            },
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
            source: Source::Reading {
                image: "libSceTiny.sprx".into(),
                at: "0x0".into(),
            },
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
