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
    Followed, FormFor, FunctionId, LocalId, NotReached, SiteKind, SiteRecord, SiteSource, Source,
    Subject, TokenAt, View,
};
use atlas_app::api::App;
use atlas_app::tiny;

/// The project, built in a directory of this test's own.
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

fn f(name: &str) -> FunctionId {
    FunctionId::base(tiny::TINY, atlas_shared::nid(name))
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
                corpus: CorpusImage::of(&c.function.library).map(|origin| origin.corpus),
                image: CorpusImage::of(&c.function.library)
                    .map(|origin| origin.image)
                    .or_else(|| c.image.clone())
                    .expect("the source image"),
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
        .join(format!("measured/ps4/{}", tiny::TINY));
    let mut doc: serde_json::Value = crate::support::ime::read_doc(&measured);
    let original = doc.clone();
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
    crate::support::ime::write_doc(&measured, &doc);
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
    crate::support::ime::write_doc(&measured, &doc);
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
    crate::support::ime::write_doc(&measured, &original);
}

#[test]
fn export_callers_use_names_for_internal_xrefs_and_queue_with_removal_control() {
    let dir = project();
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY));
    let mut doc = atlas_choices::names::read(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let named = atlas_choices::entries::Names::functions_of(&doc);
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let mut query = atlas_api::ListQuery::of(tiny::TINY);
    query.view = atlas_api::ListView::Internal;
    let list = app.function_list(app.revision(), &query).unwrap();
    let (function, site) = list
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .find_map(|r| {
            let sites = app.call_sites(app.revision(), &r.function).ok()?;
            sites
                .groups
                .iter()
                .flat_map(|g| &g.sites)
                .find(|s| {
                    s.caller
                        .as_ref()
                        .is_some_and(|(name, _)| named.iter().any(|entry| &entry.function == name))
                })
                .cloned()
                .map(|site| (r.function.clone(), site))
        })
        .expect("a named export calls an internal function");
    let (name, start) = site.caller.clone().unwrap();
    assert_eq!(
        site.caller_nid.as_deref(),
        Some(atlas_shared::nid(&name).as_str())
    );
    let mut attempted = Vec::new();
    loop {
        let next = app
            .next_function_after(app.revision(), &[tiny::TINY.into()], &attempted)
            .unwrap();
        assert!(!next.functions.is_empty(), "the internal callee is queued");
        if let Some(item) = next.functions.iter().find(|f| f.id.function == function) {
            assert_eq!(
                item.callers,
                app.call_sites(app.revision(), &function)
                    .unwrap()
                    .caller_summary()
            );
            assert!(item
                .callers
                .groups
                .iter()
                .flat_map(|g| &g.sites)
                .any(|s| s.caller == site.caller));
            break;
        }
        attempted.extend(next.functions.into_iter().map(|f| f.id));
    }
    let entries = doc["functions"].as_array_mut().unwrap();
    let count = entries.len();
    entries.retain(|entry| entry["function"] != name);
    assert!(
        entries.len() < count,
        "control removes the actual names entry"
    );
    std::fs::write(&path, atlas_choices::names::write(&doc, "")).unwrap();
    // This export can also have the GUI's existing known name. Remove that fallback in this
    // synthetic project too, so the control is genuinely an unnamed export.
    let known_path = dir
        .join(tiny::REPO)
        .join("external/ps4libdoc/known-names.json");
    let mut known: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&known_path).unwrap()).unwrap();
    known["names"]
        .as_object_mut()
        .unwrap()
        .remove(site.caller_nid.as_ref().unwrap());
    std::fs::write(&known_path, serde_json::to_string_pretty(&known).unwrap()).unwrap();
    drop(app);
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let removed = app.call_sites(app.revision(), &function).unwrap();
    let caller = removed
        .groups
        .iter()
        .flat_map(|g| &g.sites)
        .find(|s| s.at == site.at && s.image == site.image)
        .unwrap();
    assert_eq!(
        caller.caller,
        Some((site.caller_nid.clone().unwrap(), start))
    );
    assert_eq!(
        caller.caller_nid, site.caller_nid,
        "removing the choice preserves export identity"
    );
}

#[test]
fn indexed_project_export_callers_keep_names_or_nids_with_name_removal_control() {
    let dir = project();
    let path = dir
        .join(tiny::REPO)
        .join(format!("names/{}.yaml", tiny::TINY_CALLER));
    let mut doc = serde_json::json!({
        "schema": atlas_choices::names::SCHEMA,
        "library": tiny::TINY_CALLER,
        "functions": [{"function": tiny::SET_CALLER}],
    })
    .as_object()
    .unwrap()
    .clone();
    std::fs::write(&path, atlas_choices::names::write(&doc, "")).unwrap();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let sites = sites(&app, tiny::TINY_PAGE);
    let summary = sites.caller_summary();
    let named_nid = atlas_shared::nid(tiny::SET_CALLER);
    for (source, expected) in [
        (SiteSource::Own, tiny::TINY_FUNCTION),
        (SiteSource::Libraries, tiny::SET_CALLER),
        (SiteSource::Libraries, "B93woHfYt+A"),
    ] {
        let nid = if expected == "B93woHfYt+A" {
            expected.to_string()
        } else {
            atlas_shared::nid(expected)
        };
        let site = of(&sites, &source)
            .iter()
            .find(|s| s.caller_nid.as_ref() == Some(&nid))
            .expect("a project export calls the public function");
        assert_eq!(site.caller.as_ref().unwrap().0, expected);
        let projected = summary
            .groups
            .iter()
            .find(|g| g.source == source)
            .unwrap()
            .sites
            .iter()
            .find(|s| s.nid.as_ref() == Some(&nid))
            .unwrap();
        assert_eq!(projected.caller, site.caller);
    }
    // Control: remove the chosen name from this synthetic project's caller library.
    // The export must fall back to its NID, never the fn_<start> regression.
    drop(app);
    doc["functions"] = serde_json::json!([]);
    std::fs::write(&path, atlas_choices::names::write(&doc, "")).unwrap();
    let app = tiny::open(&dir, &support::settings()).unwrap();
    let removed = self::sites(&app, tiny::TINY_PAGE);
    let caller = of(&removed, &SiteSource::Libraries)
        .iter()
        .find(|s| s.caller_nid.as_ref() == Some(&named_nid))
        .unwrap();
    assert_eq!(caller.caller.as_ref().unwrap().0, named_nid);
    assert_ne!(caller.caller.as_ref().unwrap().0, tiny::SET_CALLER);
}

#[test]
fn the_call_sites_of_a_function() {
    let dir = project();
    let mut app = tiny::open(&dir, &support::settings()).unwrap_or_else(|e| panic!("{e}"));
    the_list_is_read_by_source_and_decompiles_nothing(&app);
    a_titles_caller_is_decompiled_when_asked_and_read_only(&mut app);
    a_call_of_the_titles_own_function_is_followed_in_its_image(&app);
    a_call_of_an_import_is_followed_into_the_projects_library(&app);
    the_source_form_offers_the_titles_sites_in_their_corpus(&app);
    a_source_in_the_title_is_held_to_the_store(&app);
    let at = titles_site(&app).at;
    drop(app);
    check_holds_a_corpus_source_to_the_store(&dir, at);
    a_site_left_out_is_listed_with_why(&dir);
    std::fs::remove_dir_all(&dir).ok();
}

/// The form of sceTinyTakesPath's return type, which takes a call site.
fn returns_form() -> FormFor {
    FormFor::Part {
        function: f(tiny::TINY_PAGE),
        part: "returns".into(),
    }
}

/// A site of the title's that a run reached.
fn titles_site(app: &App) -> atlas_api::CallSite {
    of(&sites(app, tiny::TINY_PAGE), &title())
        .iter()
        .find(|x| matches!(x.record, SiteRecord::Reached { .. }))
        .expect("a site of the title reached")
        .clone()
}

/// ATL-84: the source form offers each site of the title as a ready call site with its corpus,
/// its image and the call's address. The control: a site of a library of the store names no
/// corpus.
fn the_source_form_offers_the_titles_sites_in_their_corpus(app: &App) {
    let form = app
        .source_form(app.revision(), &returns_form())
        .unwrap_or_else(|r| panic!("{r}"));
    let sites = form
        .kinds
        .iter()
        .find(|k| k.kind == "call-site")
        .and_then(|k| k.level.as_ref())
        .expect("the call sites offered");
    let site = titles_site(app);
    let titled = sites
        .choices
        .iter()
        .find(|c| {
            c.set.get("at") == Some(&format!("{:#x}", site.at))
                && c.set.get("image").map(String::as_str) == Some("eboot.bin")
        })
        .unwrap_or_else(|| panic!("the title's site {:#x} offered: {sites:?}", site.at));
    assert_eq!(
        Some(&tiny::TINY_TITLE.to_string()),
        titled.set.get("corpus")
    );
    assert_eq!(Some(&"eboot.bin".to_string()), titled.set.get("image"));
    // The control: a library's site names its image and no corpus.
    let library = sites
        .choices
        .iter()
        .find(|c| {
            c.set
                .get("image")
                .is_some_and(|i| i.starts_with(tiny::TINY_CALLER))
        })
        .expect("a site of libSceTinyCaller offered");
    assert_eq!(None, library.set.get("corpus"));
}

/// The check of a pick of the returns step's form.
fn checked(app: &App, pick: &[(&str, &str)]) -> atlas_api::Checked {
    let ask = atlas_api::CheckAsk {
        of: returns_form(),
        pick: pick
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        also: Vec::new(),
    };
    app.check_source(app.revision(), &ask)
        .unwrap_or_else(|r| panic!("{r}"))
}

/// ATL-84: a reading in the title's eboot.bin at a call's address is accepted, labelled with its
/// title, its names/ line naming the corpus; the store's refusals, each on its field: a corpus it
/// does not hold, an image not in the title, an address in no code of the image. The control is
/// the accepted one.
fn a_source_in_the_title_is_held_to_the_store(app: &App) {
    let at = format!("{:#x}", titles_site(app).at);
    let good = checked(
        app,
        &[
            ("kind", "reading"),
            ("corpus", tiny::TINY_TITLE),
            ("image", "eboot.bin"),
            ("at", &at),
        ],
    );
    assert_eq!(None, good.refused, "{good:?}");
    let cited = good.cited.expect("cited");
    assert_eq!(format!("reading CUSA99999 eboot.bin {at}"), cited.label);
    assert!(
        good.line
            .as_deref()
            .is_some_and(|l| l.contains("\"corpus\": \"cusa-99999\"")),
        "{:?}",
        good.line
    );
    for (corpus, image, address, field) in [
        ("cusa-00000", "eboot.bin", at.as_str(), "corpus"),
        (
            tiny::TINY_TITLE,
            "sce_module/libc.prx",
            at.as_str(),
            "image",
        ),
        (tiny::TINY_TITLE, "eboot.bin", "0xfffffff0", "at"),
    ] {
        let bad = checked(
            app,
            &[
                ("kind", "reading"),
                ("corpus", corpus),
                ("image", image),
                ("at", address),
            ],
        );
        let refused = bad
            .refused
            .unwrap_or_else(|| panic!("{corpus} {image} {address} accepted"));
        assert_eq!(field, refused.field, "{refused:?}");
    }
}

/// tiny's names file with `source` added to sceTinyTakesPath's, written beside the project and
/// checked against the store (or with none): the exit code and what it says.
fn check_with(dir: &Path, source: serde_json::Value, store: bool) -> (i32, String) {
    let repo = dir.join(tiny::REPO);
    let text = std::fs::read_to_string(repo.join(format!("names/{}.yaml", tiny::TINY)))
        .expect("tiny's names");
    let mut doc = atlas_choices::names::read(&text).expect("reads");
    let entry = doc["functions"]
        .as_array_mut()
        .and_then(|l| l.iter_mut().find(|e| e["function"] == tiny::TINY_PAGE))
        .expect("sceTinyTakesPath named");
    if entry.get("sources").is_none() {
        entry["sources"] = serde_json::json!([]);
    }
    entry["sources"]
        .as_array_mut()
        .expect("its sources")
        .push(source);
    let path = dir.join("corpus-source.yaml");
    std::fs::write(&path, atlas_choices::names::write(&doc, "")).expect("written");
    let check = atlas_app::commands::check::Check {
        positional: vec![
            path.display().to_string(),
            repo.join(format!("measured/ps4/{}", tiny::TINY))
                .display()
                .to_string(),
        ],
        store: Some(dir.join("store")),
        no_store: !store,
        ..Default::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = atlas_app::commands::check::check(
        &check,
        &support::settings(),
        &mut atlas_app::commands::Io {
            out: &mut out,
            err: &mut err,
        },
    );
    (
        code,
        format!(
            "{}{}",
            String::from_utf8_lossy(&out),
            String::from_utf8_lossy(&err)
        ),
    )
}

/// ATL-84: `check` holds a source read in the title to the store: at a call's address `at` in its
/// eboot.bin it passes (the control); a corpus the store does not hold is `unknown-corpus`, an
/// image not in it `image-not-in-corpus`, an address in no code of it `address-not-in-code`.
/// Without the store the same unknown corpus is said not verified, pending, and passes: neither
/// passed unsaid nor refused for want of a store.
fn check_holds_a_corpus_source_to_the_store(dir: &Path, at: u64) {
    let at = format!("{at:#x}");
    let site = |corpus: &str, image: &str, at: &str| {
        serde_json::json!({"for": ["function"], "kind": "call-site", "corpus": corpus,
                           "image": image, "at": at})
    };
    let (code, said) = check_with(dir, site(tiny::TINY_TITLE, "eboot.bin", &at), true);
    assert_eq!(0, code, "{said}");
    assert!(!said.contains("corpus-source-not-verified"), "{said}");
    for (corpus, image, address, refusal) in [
        ("cusa-00000", "eboot.bin", at.as_str(), "unknown-corpus"),
        (
            tiny::TINY_TITLE,
            "sce_module/libc.prx",
            at.as_str(),
            "image-not-in-corpus",
        ),
        (
            tiny::TINY_TITLE,
            "eboot.bin",
            "0xfffffff0",
            "address-not-in-code",
        ),
    ] {
        let (code, said) = check_with(dir, site(corpus, image, address), true);
        assert_eq!(1, code, "{said}");
        assert!(said.contains(&format!(": {refusal}: ")), "{said}");
    }
    let (code, said) = check_with(dir, site("cusa-00000", "eboot.bin", &at), false);
    assert_eq!(0, code, "{said}");
    assert!(
        said.contains("pending: corpus-source-not-verified: cusa-00000 eboot.bin"),
        "{said}"
    );
    assert!(!said.contains("unknown-corpus"), "{said}");
}
