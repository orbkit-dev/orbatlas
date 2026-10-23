//! ATL-5.11's first criterion, on the owner's store: orbatlas opens a project made from the
//! reference at its HEAD (decision-22) over the store and shows sceRandomGetRandomNumber
//! (libSceRandom, 11.00), from the spike's own starting point (atlas_fake::spike::start), as
//! atlas-fake's spike recording shows it (`cargo xtask record-spike`, atlas-app over the same data
//! and store since ATL-6): every question that recording answers of that function, asked of
//! atlas-app, is answered alike.
//!
//! ⚠ Ignored by `cargo test`: they read the store. `cargo xtask store-tests` runs them with
//! `$ORBATLAS_STORE` set; without it they fail, never skip.

mod support;

use std::process::Command;

use atlas_api::{Atlas, FormFor, FunctionId};
use atlas_fake::replay::{self, Questions};
use atlas_fake::Fake;

fn random() -> FunctionId {
    FunctionId {
        library: "libSceRandom".into(),
        function: "PI7jIZj4pcE".into(),
    }
}

/// The recording's questions about `f` alone: its C, the cards, menus, forms and steps of its
/// code, its trials and listing, and its function views.
fn about(q: &Questions, f: &FunctionId) -> Questions {
    let of = |g: &FunctionId| g == f;
    Questions {
        recorded_from: q.recorded_from.clone(),
        c: q.c.iter().filter(|g| of(g)).cloned().collect(),
        cards: q
            .cards
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        menus: q
            .menus
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        forms: q
            .forms
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        steps: q.steps.iter().filter(|g| of(g)).cloned().collect(),
        lists: q
            .lists
            .iter()
            .filter(|l| l.library == f.library)
            .cloned()
            .collect(),
        declarations: q.declarations.iter().filter(|g| of(g)).cloned().collect(),
        evidence: q
            .evidence
            .iter()
            .filter(|s| of(&s.function))
            .cloned()
            .collect(),
        fill_ins: q
            .fill_ins
            .iter()
            .filter(|s| of(&s.function))
            .cloned()
            .collect(),
        carries: q.carries.iter().filter(|g| of(g)).cloned().collect(),
        source_forms: q
            .source_forms
            .iter()
            .filter(|s| match s {
                FormFor::Part { function, .. } => of(function),
                FormFor::Local { local, .. } => of(&local.function),
                _ => false,
            })
            .cloned()
            .collect(),
        arg_values: q.arg_values.iter().filter(|g| of(g)).cloned().collect(),
        function_pages: q.function_pages.iter().filter(|g| of(g)).cloned().collect(),
        listings: q.listings.iter().filter(|g| of(g)).cloned().collect(),
        listing_cards: q
            .listing_cards
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        listing_menus: q
            .listing_menus
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        follows: q
            .follows
            .iter()
            .filter(|(_, k)| of(&k.function))
            .cloned()
            .collect(),
        trials: q
            .trials
            .iter()
            .filter(|t| of(&t.local.function))
            .cloned()
            .collect(),
        globals: q
            .globals
            .iter()
            .filter(|k| of(&k.function))
            .cloned()
            .collect(),
        ..Questions::default()
    }
}

/// How many questions `q` asks.
fn count(q: &Questions) -> usize {
    q.c.len()
        + q.cards.len()
        + q.menus.len()
        + q.forms.len()
        + q.steps.len()
        + q.lists.len()
        + q.declarations.len()
        + q.evidence.len()
        + q.fill_ins.len()
        + q.carries.len()
        + q.source_forms.len()
        + q.arg_values.len()
        + q.function_pages.len()
        + q.listings.len()
        + q.listing_cards.len()
        + q.listing_menus.len()
        + q.follows.len()
        + q.trials.len()
        + q.globals.len()
}

/// `a`'s answers to `q`, the function list left out (the recording lists every function it holds,
/// the application those of the library open), and the sets a list offers taken out, which are
/// returned: the recording's are those of ps4-abi's working tree, which holds an uncommitted one.
fn answers(q: &Questions, a: &dyn Atlas) -> (atlas_fake::Recording, Vec<Vec<String>>) {
    let mut r = replay::ask_queries(q, a);
    r.functions.clear();
    let mut sets = Vec::new();
    for (_, list) in &mut r.function_views.lists {
        if let Ok(list) = list {
            sets.push(std::mem::take(&mut list.sets));
        }
    }
    (r, sets)
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn orbatlas_shows_sce_random_get_random_number_as_the_fake_did() {
    let store = support::store();
    // The recording's starting point: the reference with the spike's own judgements put
    // (atlas_fake::spike::start, as record-spike puts them), in a copy of this test's own.
    let scratch = support::Scratch::project("spike-start");
    let project = scratch.0.as_path();
    let back = std::env::current_dir().expect("the working directory");
    // As the desktop opens it: the project the working directory, so nothing names where it lies.
    std::env::set_current_dir(project).expect("cd into the project");
    let locator = atlas_app::commands::Locator {
        home: std::env::var_os("HOME").map(Into::into),
        store_var: Some(store.clone().into_os_string()),
    };
    let open = || {
        atlas_app::commands::project::open(
            std::path::Path::new("."),
            Some(atlas_fake::spike::LIBRARY),
            &locator,
            atlas_app::settings::Settings::located(),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    };
    atlas_fake::spike::start(&mut open().app).unwrap_or_else(|e| panic!("{e}"));
    let opened = open();
    let app = &opened.app;
    // The first function shown, which the window selects.
    assert_eq!(
        app.functions().first(),
        Some(&(random(), "sceRandomGetRandomNumber".to_string()))
    );
    let fake = Fake::load_spike().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        fake.functions().first(),
        app.functions().first(),
        "the fake showed it first too"
    );
    let q = about(&Questions::of(fake.recording()), &random());
    assert!(!q.c.is_empty() && !q.cards.is_empty() && !q.menus.is_empty() && !q.steps.is_empty());
    assert!(count(&q) > 50, "{} questions", count(&q));
    let (theirs, their_sets) = answers(&q, &fake);
    let (ours, our_sets) = answers(&q, app);
    assert_eq!(replay::differences(&theirs, &ours), Vec::<String>::new());
    // The sets offered are the project's sets/, as ps4-abi's were its working tree's.
    let mut listed: Vec<String> = std::fs::read_dir(project.join("sets"))
        .expect("sets/")
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".list")
                .map(str::to_string)
        })
        .collect();
    listed.sort();
    assert!(
        !our_sets.is_empty() && our_sets.iter().all(|s| *s == listed),
        "{our_sets:?}"
    );
    assert_eq!(their_sets.len(), our_sets.len());

    // The control: one token of the recording's C changed is a difference the comparison names.
    let mut changed = fake.recording().clone();
    let c = changed
        .c
        .iter_mut()
        .find(|c| c.function == random())
        .expect("its C is recorded");
    let token = c
        .lines
        .iter_mut()
        .flat_map(|l| l.tokens.iter_mut())
        .find(|t| t.text == "sceRandomGetRandomNumber")
        .expect("the C names the function");
    token.text = "sceRandomGetRandomNumbers".into();
    let changed = Fake::new(changed);
    let found = replay::differences(&answers(&q, &changed).0, &ours);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("c[0]"), "{found:?}");
    // Out of the copy before it is removed.
    std::env::set_current_dir(back).expect("cd back");
}

/// The binary itself, without a window: it opens the project over the store and names what the
/// window would show first. The control: the same project with no store located is refused.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn the_binary_opens_the_project_over_the_store() {
    let store = support::store();
    let home = support::Scratch::new("binary-home");
    std::fs::create_dir_all(&home.0).expect("a home");
    let run = |store: Option<&std::path::Path>| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orbatlas"));
        c.arg(support::project())
            .args(["--library", "libSceRandom", "--no-window"])
            .env_remove("ORBATLAS_STORE");
        match store {
            Some(s) => {
                c.env("ORBATLAS_STORE", s);
            }
            // A home with no configuration: no store is located.
            None => {
                c.env("HOME", &home.0);
            }
        }
        c.output().expect("orbatlas runs")
    };
    let ok = run(Some(&store));
    let out = String::from_utf8_lossy(&ok.stdout);
    assert_eq!(
        ok.status.code(),
        Some(0),
        "{out}{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(
        out.starts_with("libSceRandom: sceRandomGetRandomNumber (PI7jIZj4pcE), "),
        "{out}"
    );
    let refused = run(None);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("no store configured"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
}

// --- ATL-38: an edit answers at once --------------------------------------------------------------
//
// The window (atlas-ui in its default layout, the steps shown, its project asked on the worker as
// the desktop asks it) over the reference project on the store, libkernel open: after a name, a
// return type, a doc and a save made from the steps, how long until the steps show the new state,
// and until every view does, and whether any view went blank meanwhile.

/// The longest the steps may take to show an edit: about 100 ms alone; `cargo xtask store-tests`
/// runs this binary's tests at once.
const STEPS_FRESH: Duration = Duration::from_millis(500);

/// The longest every view may take: the C of a name or a return type is read again by decomp,
/// about 0.7 s alone.
const EVERY_VIEW: Duration = Duration::from_secs(4);

use std::time::{Duration, Instant};

use atlas_api::{Edit, ListQuery, Source};
use atlas_ui::{AtlasUi, Tab};

/// Every text a frame paints, where it is painted.
fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Pos2)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
        match s {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.pos)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

struct Window {
    ctx: egui::Context,
    app: AtlasUi,
}

impl Window {
    /// One frame: the texts each tab paints.
    fn frame(&mut self) -> Vec<(Tab, String)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            ..Default::default()
        };
        let app = &mut self.app;
        let out = self.ctx.run_ui(input, |ui| app.ui(ui));
        let painted = texts(&out.shapes);
        let mut by_tab = Vec::new();
        for tab in Tab::ALL {
            let Some(rect) = self.app.tab_rect(tab) else {
                continue;
            };
            for (text, pos) in &painted {
                if rect.contains(*pos) {
                    by_tab.push((tab, text.clone()));
                }
            }
        }
        by_tab
    }

    /// Frames until `done` holds of what they paint, or `limit`; how long it took.
    fn until(
        &mut self,
        limit: Duration,
        mut done: impl FnMut(&[(Tab, String)]) -> bool,
    ) -> Option<Duration> {
        let start = Instant::now();
        while start.elapsed() < limit {
            let painted = self.frame();
            if done(&painted) {
                return Some(start.elapsed());
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        None
    }
}

fn loading(painted: &[(Tab, String)], tab: Option<Tab>) -> bool {
    painted
        .iter()
        .any(|(t, s)| tab.is_none_or(|x| x == *t) && s.contains("Loading…"))
}

fn updating(painted: &[(Tab, String)], tab: Option<Tab>) -> bool {
    painted
        .iter()
        .any(|(t, s)| tab.is_none_or(|x| x == *t) && s.contains("updating…"))
}

/// The edit applied as a view applies it, and the frames after it timed: until the steps (the view
/// the edit is made from) show no Loading and no updating, and until no view does.
fn timed(w: &mut Window, name: &str, edit: Edit) -> (Duration, Duration, Duration, Vec<Tab>) {
    timed_from(w, Tab::Steps, name, edit)
}

/// As [`timed`], the edit made from `from`, whose freshness is timed.
fn timed_from(
    w: &mut Window,
    from: Tab,
    name: &str,
    edit: Edit,
) -> (Duration, Duration, Duration, Vec<Tab>) {
    // Made from the view, as the person makes it.
    let views = w.app.views().cloned().expect("asked on a worker");
    let start = Instant::now();
    let against = w.app.atlas.revision();
    views.begin(from.id());
    let made = w.app.atlas.command(atlas_api::Command { against, edit });
    views.end(from.id());
    made.unwrap_or_else(|r| panic!("{name}: {r}"));
    let applied = start.elapsed();
    let limit = Duration::from_secs(60);
    let mut blank = Vec::new();
    let mut seen = |p: &[(Tab, String)]| {
        for (t, s) in p {
            if s.contains("Loading…") && !blank.contains(t) {
                blank.push(*t);
            }
        }
    };
    let steps = w
        .until(limit, |p| {
            seen(p);
            !loading(p, Some(from)) && !updating(p, Some(from))
        })
        .map(|d| d + applied)
        .unwrap_or(limit);
    let all = w
        .until(limit, |p| {
            seen(p);
            !loading(p, None) && !updating(p, None)
        })
        .map(|d| d + steps)
        .unwrap_or(limit);
    eprintln!(
        "{name:>12}: applied {:>7.1} ms, {from:?} fresh {:>7.1} ms, every view {:>7.1} ms, \
         Loading… shown in {blank:?}",
        applied.as_secs_f64() * 1e3,
        steps.as_secs_f64() * 1e3,
        all.as_secs_f64() * 1e3
    );
    (applied, steps, all, blank)
}

#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn an_edit_of_libkernel_answers_its_view_at_once() {
    let store = support::store();
    let project = support::Scratch::project("edits");
    let locator = atlas_app::commands::Locator {
        home: None,
        store_var: Some(store.into_os_string()),
    };
    let opened = atlas_app::commands::project::open(
        &project.0,
        Some("libkernel"),
        &locator,
        atlas_app::settings::Settings::located(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let app = opened.app;
    let rows: Vec<_> = app
        .function_list(app.revision(), &ListQuery::of("libkernel"))
        .expect("libkernel's list")
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .filter(|r| !r.named && r.name != r.function.function)
        .take(1)
        .collect();
    let row = rows.first().expect("a function to name").clone();
    let f: FunctionId = row.function.clone();
    let form = app
        .source_form(
            app.revision(),
            &FormFor::Part {
                function: f.clone(),
                part: "returns".into(),
            },
        )
        .unwrap_or_else(|r| panic!("{r}"));
    let pick = form
        .kinds
        .iter()
        .find(|k| k.kind == "reading")
        .map(atlas_app::api::function::default_pick)
        .expect("a reading offered");
    let source = Source::from_pick(&pick).unwrap_or_else(|e| panic!("{e:?}"));

    let mut ui = AtlasUi::in_background(Box::new(app), None, atlas_ui::cache::BUDGET);
    ui.sel.function = Some(f.clone());
    ui.show_tab(Tab::Steps);
    // ATL-55.5: the function list open beside them, so its row is drawn as the edit changes it.
    ui.show_tab(Tab::Functions);
    let mut w = Window {
        ctx: egui::Context::default(),
        app: ui,
    };
    let opened = w
        .until(Duration::from_secs(120), |p| {
            !loading(p, None) && !updating(p, None)
        })
        .expect("the window settles");
    eprintln!("opened: every view in {opened:?}");
    // The progress computed on its thread is settled too, so it is not timed with the first edit.
    std::thread::sleep(Duration::from_secs(5));
    w.until(Duration::from_secs(60), |p| !loading(p, None))
        .expect("settled");

    let held = |name: &str, (_, steps, every, blank): (Duration, Duration, Duration, Vec<Tab>)| {
        assert!(blank.is_empty(), "{name}: Loading… shown in {blank:?}");
        assert!(steps < STEPS_FRESH, "{name}: the steps took {steps:?}");
        assert!(every < EVERY_VIEW, "{name}: every view took {every:?}");
    };
    let t = timed(
        &mut w,
        "name",
        Edit::FunctionName {
            function: f.clone(),
            name: row.name.clone(),
        },
    );
    held("name", t);
    // Its row of the list is named.
    let at = w.app.atlas.revision();
    let named = w
        .app
        .atlas
        .function_list(at, &ListQuery::of("libkernel"))
        .expect("the list")
        .groups
        .into_iter()
        .flat_map(|g| g.rows)
        .any(|r| r.function == f && r.named);
    assert!(named, "the list does not show {} named", row.name);
    let t = timed(
        &mut w,
        "return type",
        Edit::Returns {
            function: f.clone(),
            ty: "int".into(),
            source: source.clone(),
            also: vec![],
        },
    );
    held("return type", t);
    let doc = |text: &str| Edit::Doc {
        function: f.clone(),
        param: None,
        text: text.into(),
        source: source.clone(),
        also: vec![],
    };
    let t = timed(&mut w, "doc", doc("Does what it does."));
    held("doc", t);
    let t = timed(&mut w, "save", Edit::Save { confirmed: vec![] });
    held("save", t);

    // Control: with the answers dropped on a new revision, as before ATL-38, the views go blank.
    w.app.views().expect("asked on a worker").keep(false);
    let (_, _, _, blank) = timed(&mut w, "control", doc("Does what it does, and more."));
    assert!(blank.contains(&Tab::Steps), "{blank:?}");
}

/// ATL-39: an internal function of libkernel renamed from its own C, and typed, in the window as
/// ATL-38 times an edit: fn_16ff0's C shows the name once decomp has read the image again (it is
/// told a new symbol), the C from before shown meanwhile, marked updating, never Loading. The
/// times are printed; the control is ATL-38's, the same window with answers dropped.
#[test]
#[ignore = "reads the store: cargo xtask store-tests"]
fn an_internal_rename_of_libkernel_answers_its_c_at_once() {
    let store = support::store();
    let project = support::Scratch::project("internal-edits");
    let locator = atlas_app::commands::Locator {
        home: None,
        store_var: Some(store.into_os_string()),
    };
    let opened = atlas_app::commands::project::open(
        &project.0,
        Some("libkernel"),
        &locator,
        atlas_app::settings::Settings::located(),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let app = opened.app;
    let f = atlas_api::FunctionId {
        library: "libkernel".into(),
        function: "fn_16ff0".into(),
    };
    let reading = Source::Reading {
        corpus: None,
        image: "libkernel.sprx".into(),
        at: "0x16ff0".into(),
    };
    let mut ui = AtlasUi::in_background(Box::new(app), None, atlas_ui::cache::BUDGET);
    ui.sel.function = Some(f.clone());
    ui.show_tab(Tab::Code);
    let mut w = Window {
        ctx: egui::Context::default(),
        app: ui,
    };
    w.until(Duration::from_secs(120), |p| {
        !loading(p, None) && !updating(p, None)
    })
    .expect("the window settles");
    std::thread::sleep(Duration::from_secs(5));
    w.until(Duration::from_secs(60), |p| !loading(p, None))
        .expect("settled");
    let label = |prototype| Edit::Label {
        description: None,
        function: f.clone(),
        address: 0x16ff0,
        name: "dmem_init".into(),
        source: reading.clone(),
        prototype,
    };
    for (name, edit) in [
        ("rename", label(None)),
        (
            "prototype",
            label(Some(atlas_api::InternalPrototype {
                returns: "void".into(),
                params: vec![],
            })),
        ),
    ] {
        let (_, code, every, blank) = timed_from(&mut w, Tab::Code, name, edit);
        assert!(blank.is_empty(), "{name}: Loading… shown in {blank:?}");
        assert!(code < EVERY_VIEW, "{name}: the C took {code:?}");
        assert!(every < EVERY_VIEW, "{name}: every view took {every:?}");
    }
    let at = w.app.atlas.revision();
    let c = w.app.atlas.function_c(at, &f).expect("its C");
    assert_eq!("dmem_init", c.name);
    assert_eq!(
        Some("annotations"),
        c.said.as_ref().map(|s| s.kind.as_str())
    );
}
