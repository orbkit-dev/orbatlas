// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-84: the code view's Call sites, over a project of atlas_app::tiny of this test's own: tiny's
//! own image, libSceTinyCaller beside it in the store, and a synthetic retail title whose
//! eboot.bin is tiny_caller.c's module. The list is read from the index and the measurement,
//! nothing decompiled; one caller's code is decompiled when it is asked for, the title's read only.
//! Every check with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_api::{
    Action, Atlas, CallAt, CallSites, Command, CorpusImage, CorpusKind, CustomizeLocal, Edit,
    Followed, FunctionId, LocalId, NotReached, SiteKind, SiteRecord, SiteSource, Source, Subject,
    TokenAt, View,
};
use atlas_app::api::App;
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
fn project() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("atlas-app-call-sites-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let out = dir.join("build");
    let (flags, also) = tiny::flags();
    let flags: Vec<&str> = flags.iter().map(String::as_str).collect();
    let apart = out.join("unmeasured");
    let sce = |r: Result<PathBuf, String>| r.unwrap_or_else(|e| panic!("{e}"));
    let modules = tiny::Modules {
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

fn f(name: &str) -> FunctionId {
    FunctionId {
        library: tiny::TINY.into(),
        function: atlas_shared::nid(name),
    }
}

fn sites(app: &App, name: &str) -> CallSites {
    app.call_sites(app.revision(), &f(name))
        .unwrap_or_else(|r| panic!("{r}"))
}

/// The sites of `source`.
fn of<'a>(s: &'a CallSites, source: &SiteSource) -> &'a [atlas_api::CallSite] {
    s.groups
        .iter()
        .find(|g| &g.source == source)
        .map_or(&[], |g| g.sites.as_slice())
}

fn title() -> SiteSource {
    SiteSource::Corpus {
        corpus: tiny::TINY_TITLE.into(),
        kind: CorpusKind::Title {
            title: "CUSA99999".into(),
        },
    }
}

/// Every source is listed, the sites of each with what the measurement records there: tiny's own
/// calls, libSceTinyCaller's, which a run reached, each argument the caller set and how it used
/// the result; and the title's, which its own measurement reached. Nothing is decompiled for it.
/// The control: a function nothing calls lists every source with no site.
fn the_list_is_read_by_source_and_decompiles_nothing(app: &App) {
    let before = app.built().1;
    let s = sites(app, tiny::TINY_PAGE);
    assert_eq!(before, app.built().1, "the list decompiles nothing");
    let sources: Vec<&SiteSource> = s.groups.iter().map(|g| &g.source).collect();
    assert_eq!(
        vec![&SiteSource::Own, &SiteSource::Libraries, &title()],
        sources
    );
    let own = of(&s, &SiteSource::Own);
    assert!(!own.is_empty(), "{s:?}");
    for site in own {
        assert_eq!(
            Some(tiny::TINY),
            site.library.as_ref().map(|l| l.0.as_str())
        );
        assert_eq!(
            Some(tiny::TINY),
            site.opens.as_ref().map(|o| o.library.as_str())
        );
    }
    let libraries = of(&s, &SiteSource::Libraries);
    let reached: Vec<_> = libraries
        .iter()
        .filter(|x| matches!(x.record, SiteRecord::Reached { .. }))
        .collect();
    assert!(!reached.is_empty(), "{libraries:?}");
    for site in &reached {
        assert_eq!(
            Some((tiny::TINY_CALLER.to_string(), true)),
            site.library,
            "{site:?}"
        );
        assert_eq!(SiteKind::Call, site.kind);
        let SiteRecord::Reached { result, .. } = &site.record else {
            unreachable!()
        };
        assert!(
            matches!(result, Some(atlas_api::ResultAt::Read { bits: 32, .. })),
            "the caller reads the result as an int: {site:?}"
        );
        // A caller in a library of the project opens as that library's function.
        let opens = site.opens.as_ref().expect("in a function");
        assert_eq!(tiny::TINY_CALLER, opens.library);
    }
    let titled = of(&s, &title());
    assert!(!titled.is_empty(), "{s:?}");
    for site in titled {
        assert_eq!(Some("CUSA99999"), site.title.as_deref());
        assert_eq!("eboot.bin", site.image);
        assert_eq!(None, site.library);
        let opens = site.opens.as_ref().expect("in a function");
        assert_eq!(
            Some(CorpusImage {
                corpus: tiny::TINY_TITLE.into(),
                image: "eboot.bin".into(),
            }),
            CorpusImage::of(&opens.library),
            "{opens:?}"
        );
    }
    assert!(
        titled
            .iter()
            .any(|x| matches!(x.record, SiteRecord::Reached { .. })),
        "the title's measurement reached a site: {titled:?}"
    );

    // The control: a function nothing calls.
    let none = sites(app, "fnNoArgs");
    assert_eq!(0, none.count());
    assert_eq!(3, none.groups.len(), "{none:?}");
}

/// A caller of the title is decompiled when asked for, once: its C holds the call; it is a
/// title's, read only, and an edit of it is refused. The control: the same edit of a local of a
/// library's function is applied.
fn a_titles_caller_is_decompiled_when_asked_and_read_only(app: &mut App) {
    let s = sites(app, tiny::TINY_PAGE);
    let site = of(&s, &title())
        .iter()
        .find(|x| matches!(x.record, SiteRecord::Reached { .. }))
        .expect("a site reached")
        .clone();
    let opens = site.opens.clone().expect("in a function");
    let at = app.revision();
    let before = app.built().1;
    let c = app.function_c(at, &opens).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(before + 1, app.built().1, "one function decompiled");
    assert!(
        c.lines.iter().any(|l| l.addresses.contains(&site.at)),
        "the call's line: {:#x}",
        site.at
    );
    let banner = c.banner.clone().expect("a read-only banner");
    assert!(banner.contains("retail title CUSA99999"), "{banner}");
    assert!(banner.contains("read only"), "{banner}");
    // Cached: asked again, nothing is decompiled.
    app.function_c(at, &opens).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(before + 1, app.built().1);
    let listing = app.listing(at, &opens).unwrap_or_else(|r| panic!("{r}"));
    assert!(listing.lines.iter().any(|l| l.address == Some(site.at)));

    let rename = |c: &atlas_api::FunctionC| {
        let storage = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .find_map(|t| match &t.subject {
                Some(Subject::Local { storage }) => Some(storage.clone()),
                _ => None,
            })
            .expect("a local");
        Edit::Local(CustomizeLocal {
            local: LocalId {
                function: c.function.clone(),
                storage,
            },
            name: "renamed".into(),
            ty: "int".into(),
            array: None,
            source: Source::Reading {
                image: "eboot.bin".into(),
                at: format!("{:#x}", c.address),
            },
        })
    };
    let refused = app.command(Command {
        against: at,
        edit: rename(&c),
    });
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(at, app.revision(), "nothing changed");
    // The control: a library's function's local is renamed.
    let lib = app
        .function_c(at, &f(tiny::TINY_FUNCTION))
        .unwrap_or_else(|r| panic!("{r}"));
    let applied = app.command(Command {
        against: at,
        edit: rename(&lib),
    });
    assert!(applied.is_ok(), "{applied:?}");
}

/// The title's caller whose C calls a function of its own image: sceTinyCallerTwo, which calls
/// tinyCallerCounter, a function tiny_caller.c does not export; and that C.
fn titles_caller_two(app: &App) -> (FunctionId, atlas_api::FunctionC) {
    let s = sites(app, tiny::TINY_PAGE);
    of(&s, &title())
        .iter()
        .filter_map(|x| x.opens.clone())
        .find_map(|opens| {
            let c = app.function_c(app.revision(), &opens).ok()?;
            c.lines
                .iter()
                .flat_map(|l| &l.calls)
                .any(|k| {
                    k.target
                        .as_ref()
                        .is_some_and(|t| t.library == opens.library)
                })
                .then_some((opens, c))
        })
        .expect("a caller of the title that calls a function of its own image")
}

/// Where call `k` (token `j`) of line `i` of the C of `f` leads, as its menu, its card and
/// Follow say: each offers it.
fn followed(app: &App, f: &FunctionId, i: usize, j: usize, k: usize) -> FunctionId {
    let at = app.revision();
    let call = CallAt {
        function: f.clone(),
        line: i,
        call: k,
    };
    let token = TokenAt {
        function: f.clone(),
        line: i,
        token: j,
    };
    let menu = app.token_menu(at, &token).unwrap_or_else(|r| panic!("{r}"));
    let item = menu
        .items
        .iter()
        .find(|x| x.action == Action::Follow)
        .expect("Follow it in the menu");
    assert_eq!(None, item.disabled, "{item:?}");
    let card = app.call_card(at, &call).unwrap_or_else(|r| panic!("{r}"));
    assert!(card.followable, "{card:?}");
    match app
        .follow(at, View::C, &call)
        .unwrap_or_else(|r| panic!("{r}"))
    {
        Followed::Place { function, .. } => function,
        other => panic!("not a function: {other:?}"),
    }
}

/// The line, token and call of the first call of `c` leading into `library`.
fn call_into(c: &atlas_api::FunctionC, library: &str) -> (usize, usize, usize) {
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            let k = l
                .calls
                .iter()
                .position(|k| k.target.as_ref().is_some_and(|t| t.library == library))?;
            let j = l
                .tokens
                .iter()
                .position(|t| t.subject == Some(Subject::Call { call: k }))?;
            Some((i, j, k))
        })
        .unwrap_or_else(|| panic!("no call into {library}"))
}

/// ATL-84, the owner's 2026-10-14: in a title's caller, a call of a function of the same image is
/// followed (its menu, its card, Follow) to that function of the same read-only image, its C
/// decompiled when asked and kept, its assembly read. The control: following decompiles nothing,
/// and the function followed to is not the caller.
fn a_call_of_the_titles_own_function_is_followed_in_its_image(app: &App) {
    let (caller, c) = titles_caller_two(app);
    let (i, j, k) = call_into(&c, &caller.library);
    let before = app.built().1;
    let to = followed(app, &caller, i, j, k);
    assert_eq!(before, app.built().1, "following decompiles nothing");
    assert_eq!(caller.library, to.library, "the same image");
    assert_ne!(caller, to, "the control: another function of it");
    assert!(to.function.starts_with("fn_"), "{to:?}");
    let at = app.revision();
    let its = app.function_c(at, &to).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(before + 1, app.built().1, "its C decompiled when asked");
    let banner = its.banner.expect("read only");
    assert!(banner.contains("retail title CUSA99999"), "{banner}");
    app.function_c(at, &to).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(before + 1, app.built().1, "and kept");
    let listing = app.listing(at, &to).unwrap_or_else(|r| panic!("{r}"));
    assert!(!listing.lines.is_empty());
    assert!(listing.banner.is_some(), "its assembly read only too");
}

/// ATL-84: in a title's caller, a call of an import from a library of the project is followed to
/// that library's function, which is not read only. The control: the title's own function,
/// followed from the same C, is.
fn a_call_of_an_import_is_followed_into_the_projects_library(app: &App) {
    let (caller, c) = titles_caller_two(app);
    let (i, j, k) = call_into(&c, tiny::TINY);
    let to = followed(app, &caller, i, j, k);
    assert_eq!(tiny::TINY, to.library);
    let at = app.revision();
    let its = app.function_c(at, &to).unwrap_or_else(|r| panic!("{r}"));
    assert_eq!(None, its.banner, "a library of the project: not read only");
    // The control: the title's own function is read only.
    let (i, j, k) = call_into(&c, &caller.library);
    let own = followed(app, &caller, i, j, k);
    let own = app.function_c(at, &own).unwrap_or_else(|r| panic!("{r}"));
    assert!(own.banner.is_some());
}

/// A site the sweep left out is listed with the words it read that a relocation left unwritten,
/// and an image it did not run is listed with how many relocations land nowhere. The control: the
/// same site, its record taken away and nothing planted, is one the measurement records nothing at.
fn a_site_left_out_is_listed_with_why(dir: &Path) {
    let measured = dir
        .join(tiny::REPO)
        .join(format!("measured/{}.json", tiny::TINY));
    let text = std::fs::read_to_string(&measured).expect("tiny's measurement");
    let mut doc: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let nid = atlas_shared::nid(tiny::TINY_PAGE);
    let callers = doc["functions"][&nid]["callers"]
        .as_array_mut()
        .expect("its callers");
    let taken = callers.remove(0);
    let id = taken["id"].as_str().expect("an id").to_string();
    let image = id.split(':').next().expect("its image").to_string();
    let sha = taken["image_sha256"]
        .as_str()
        .expect("a sha256")
        .to_string();
    // The control first: the record taken away, nothing planted.
    std::fs::write(&measured, serde_json::to_string_pretty(&doc).expect("JSON")).expect("written");
    let site_of = |s: &CallSites| {
        of(s, &SiteSource::Libraries)
            .iter()
            .find(|x| {
                x.caller
                    .as_ref()
                    .is_some_and(|(_, start)| id.contains(&format!("fn_{start:x}:{:#x}", x.at)))
            })
            .cloned()
            .expect("the site")
    };
    let app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let control = site_of(&sites(&app, tiny::TINY_PAGE));
    assert_eq!(
        SiteRecord::NotReached(NotReached::NotRecorded),
        control.record
    );
    drop(app);
    // Planted: the sweep left it out for a word at 0x1008 it read, and did not run another image.
    doc["caller_relocations"] = serde_json::json!({
        "task": "ABI-95", "method": "written by the test", "rule": "written by the test",
        "images": [
            {"image": image, "image_sha256": sha, "not_applied_by_type": {"16": 1},
             "applied_nowhere": 0, "refused": false,
             "excluded_sites": [{"site": id, "nid": nid, "read": ["0x1008"]}]},
            {"image": "libSceTinyOther.sprx", "image_sha256": "a".repeat(64),
             "not_applied_by_type": {}, "applied_nowhere": 2, "refused": true,
             "excluded_sites": []},
        ],
    });
    std::fs::write(&measured, serde_json::to_string_pretty(&doc).expect("JSON")).expect("written");
    let app = tiny::open(dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    let s = sites(&app, tiny::TINY_PAGE);
    assert_eq!(
        SiteRecord::NotReached(NotReached::Excluded { read: vec![0x1008] }),
        site_of(&s).record
    );
    let libraries = s
        .groups
        .iter()
        .find(|g| g.source == SiteSource::Libraries)
        .expect("the libraries");
    assert_eq!(1, libraries.not_run.len(), "{:?}", libraries.not_run);
    assert_eq!("libSceTinyOther.sprx", libraries.not_run[0].image);
    assert_eq!(2, libraries.not_run[0].nowhere);
    std::fs::write(&measured, text).expect("put back");
}

#[test]
fn the_call_sites_of_a_function() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    the_list_is_read_by_source_and_decompiles_nothing(&app);
    a_titles_caller_is_decompiled_when_asked_and_read_only(&mut app);
    a_call_of_the_titles_own_function_is_followed_in_its_image(&app);
    a_call_of_an_import_is_followed_into_the_projects_library(&app);
    drop(app);
    a_site_left_out_is_listed_with_why(&dir);
    std::fs::remove_dir_all(&dir).ok();
}
