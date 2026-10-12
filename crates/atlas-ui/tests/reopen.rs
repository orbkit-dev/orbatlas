//! ATL-41: the window reopens where the viewer left the project, over atlas-fake's tiny
//! recording. The place (the function, C or listing, the list's view and set, the way back, the
//! step) is saved on exit in eframe's storage under the project's root, and a window opened over
//! the same storage shows it again: an unexported function too (ATL-39), and whatever the set
//! leaves in the list. Controls: a window over no saved place, a saved library the project lacks,
//! another project's root and another library named on the command line all show the default, and
//! say nothing; a saved function its library lacks opens that library at its first function.

mod support;

use std::collections::HashMap;
use std::time::Duration;

use atlas_api::{Atlas, FunctionId, ListQuery, ListView, View};
use atlas_fake::{Fake, Recording};
use atlas_ui::reopen::{Back, Left, Places, PLACES_KEY};
use atlas_ui::views::code::Place;
use atlas_ui::{AtlasUi, RECENT_KEY};
use egui_kittest::Harness;
use support::harness_of;
use support::probe::Probe;

/// eframe's storage as a map, as app.ron holds it.
#[derive(Default, Clone)]
struct Mem(HashMap<String, String>);

impl eframe::Storage for Mem {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

fn tiny(f: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: f.into(),
    }
}

/// sceTinyTakesMode, not the function a window opens at.
fn mode() -> FunctionId {
    tiny("Zvyo9tPRsR8")
}

/// The tiny recording as the project at `root`.
fn at(root: &str) -> Recording {
    let mut r = Fake::tiny().recording().clone();
    if let Some(p) = r.project.as_mut() {
        p.root = root.into();
    }
    r
}

/// The function a window over tiny opens at, with nothing saved.
fn default_function() -> FunctionId {
    Fake::tiny()
        .functions()
        .first()
        .expect("tiny lists a function")
        .0
        .clone()
}

/// A window over tiny left at sceTinyTakesMode's listing, the list narrowed to the set tiny, one
/// place to go back to and its second step selected, then closed: what it saved.
fn left_and_saved() -> Mem {
    let mut h = harness_of(AtlasUi::new(Box::new(Fake::tiny())));
    {
        let app = h.state_mut();
        app.sel.function = Some(mode());
        app.sel.step = Some(1);
        app.code.view = View::Listing;
        app.code.back = vec![Place {
            function: default_function(),
            view: View::C,
            line: Some(2),
        }];
        app.functions.set = Some("tiny".into());
    }
    h.run_steps(2);
    let mut mem = Mem::default();
    eframe::App::save(h.state_mut(), &mut mem);
    mem
}

/// A window over `r`, restored from `mem` as the desktop's is, `library` named on the command
/// line.
fn reopened(r: Recording, mem: &Mem, library: Option<&str>) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.library_given = library.map(str::to_string);
    app.restore_from(mem);
    let mut h = harness_of(app);
    h.run_steps(2);
    h
}

fn assert_left(h: &Harness<'_, AtlasUi>) {
    let app = h.state();
    assert_eq!(app.sel.function, Some(mode()), "not the function left");
    assert_eq!(app.sel.step, Some(1), "not the step left");
    assert_eq!(app.code.view, View::Listing, "not the listing");
    assert_eq!(app.functions.view, ListView::All);
    assert_eq!(app.functions.set.as_deref(), Some("tiny"), "not the set");
    assert_eq!(
        app.code.back,
        vec![Place {
            function: default_function(),
            view: View::C,
            line: Some(2),
        }],
        "not the way back"
    );
}

fn assert_default(h: &Harness<'_, AtlasUi>) {
    let app = h.state();
    assert_eq!(app.sel.function, Some(default_function()));
    assert_eq!(app.sel.step, None);
    assert_eq!(app.code.view, View::C);
    assert_eq!(app.functions.set, None);
    assert!(app.code.back.is_empty());
    assert_eq!(app.status, None, "a fallback says nothing");
}

#[test]
fn the_window_reopens_where_the_project_was_left() {
    let mem = left_and_saved();
    let mut h = reopened(at("tiny"), &mem, None);
    assert_left(&h);
    // Kept as it is until the viewer moves: saved again at once, the same place is saved.
    let mut again = Mem::default();
    eframe::App::save(h.state_mut(), &mut again);
    assert_eq!(again.0.get(PLACES_KEY), mem.0.get(PLACES_KEY));
    // Control: the same window over no saved place opens at the default.
    let h = reopened(at("tiny"), &Mem::default(), None);
    assert_default(&h);
}

/// eframe's storage holding only `left`, as tiny's place.
fn saved(left: Left) -> Mem {
    let mut mem = Mem::default();
    mem.0.insert(
        PLACES_KEY.into(),
        Places(vec![("tiny".into(), left)]).text(),
    );
    mem
}

/// `function` left in C, the whole list, nothing else.
fn left_at(function: FunctionId) -> Left {
    Left {
        function,
        view: View::C,
        list: ListView::All,
        set: None,
        back: Vec::new(),
        step: None,
    }
}

/// The functions `query` lists in tiny.
fn listed(query: &ListQuery) -> Vec<FunctionId> {
    let fake = Fake::tiny();
    fake.function_list(fake.revision(), query)
        .expect("tiny lists it")
        .groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.function.clone())
        .collect()
}

/// The function opening `library` shows: the first its list holds.
fn first_of(library: &str) -> FunctionId {
    listed(&ListQuery::of(library))
        .first()
        .expect("the library lists a function")
        .clone()
}

/// The owner's case: an unexported function (ATL-39), in C, the list narrowed to a set that does
/// not hold it, an unexported function to go back to. Neither is among the library's exports, the
/// list the place was checked against before: the window opened at the default.
#[test]
fn an_unexported_function_is_restored_whatever_the_set() {
    // A set's list names no library (ATL-74).
    let set = ListQuery {
        set: Some("tiny".into()),
        ..ListQuery::default()
    };
    for f in [tiny("fn_600"), tiny("fn_ac0")] {
        assert!(
            !listed(&ListQuery::of("libSceTiny")).contains(&f),
            "{f:?} is an export"
        );
        assert!(!listed(&set).contains(&f), "{f:?} is in the set");
    }
    let left = Left {
        set: Some("tiny".into()),
        back: vec![Back {
            function: tiny("fn_ac0"),
            view: View::C,
            line: Some(5),
        }],
        ..left_at(tiny("fn_600"))
    };
    let h = reopened(at("tiny"), &saved(left.clone()), None);
    let app = h.state();
    assert_eq!(
        app.sel.function,
        Some(tiny("fn_600")),
        "not the function left"
    );
    assert_eq!(app.functions.set.as_deref(), Some("tiny"), "not the set");
    assert_eq!(
        app.code.back,
        vec![Place {
            function: tiny("fn_ac0"),
            view: View::C,
            line: Some(5),
        }],
        "not the way back"
    );
    // Control: an address no unexported function starts at is no place; its library opens.
    let gone = Left {
        function: tiny("fn_601"),
        back: vec![Back {
            function: tiny("fn_ad1"),
            view: View::C,
            line: None,
        }],
        ..left
    };
    let h = reopened(at("tiny"), &saved(gone), None);
    assert_eq!(h.state().sel.function, Some(first_of("libSceTiny")));
    assert!(h.state().code.back.is_empty(), "a way back that is gone");
}

/// An export the set leaves out of the list is still there: the set narrows the list, it does not
/// decide whether the place exists.
#[test]
fn a_set_that_leaves_the_function_out_does_not_lose_the_place() {
    // A set's list names no library (ATL-74).
    let set = ListQuery {
        set: Some("tiny".into()),
        ..ListQuery::default()
    };
    assert!(!listed(&set).contains(&mode()), "the set holds it");
    assert!(listed(&ListQuery::of("libSceTiny")).contains(&mode()));
    let left = Left {
        set: Some("tiny".into()),
        ..left_at(mode())
    };
    let h = reopened(at("tiny"), &saved(left), None);
    assert_eq!(h.state().sel.function, Some(mode()));
    assert_eq!(h.state().functions.set.as_deref(), Some("tiny"));
    // Control: without the place, the default.
    assert_default(&reopened(at("tiny"), &Mem::default(), None));
}

/// A function its library no longer lists opens that library at its first function, the list's
/// view and set kept; a library the project no longer lists opens the default.
#[test]
fn a_function_gone_opens_its_library_a_library_gone_the_default() {
    let caller = first_of("libSceTinyCaller");
    assert_ne!(caller, default_function(), "the library is the default's");
    let gone = Left {
        function: FunctionId {
            library: "libSceTinyCaller".into(),
            function: "nOsUcHfUnc0".into(),
        },
        view: View::Listing,
        step: Some(1),
        ..left_at(mode())
    };
    let h = reopened(at("tiny"), &saved(gone.clone()), None);
    let app = h.state();
    assert_eq!(
        app.sel.function,
        Some(caller),
        "not its library's first function"
    );
    assert_eq!(app.sel.step, None);
    assert_eq!(app.code.view, View::C);
    assert_eq!(app.status, None, "a fallback says nothing");
    // Control: its library gone too, the default.
    let mut library_gone = gone;
    library_gone.function.library = "libSceGone".into();
    assert_default(&reopened(at("tiny"), &saved(library_gone), None));
}

#[test]
fn a_function_or_library_the_project_lacks_is_not_restored() {
    let mem = left_and_saved();
    let places = mem.0.get(PLACES_KEY).expect("the places are saved").clone();
    assert!(places.contains("Zvyo9tPRsR8"), "{places}");
    let mut lacking = mem.clone();
    lacking.0.insert(
        PLACES_KEY.into(),
        places.replace("Zvyo9tPRsR8", "nOsUcHfUnc0"),
    );
    let h = reopened(at("tiny"), &lacking, None);
    assert_eq!(h.state().sel.function, Some(first_of("libSceTiny")));
    assert_eq!(h.state().code.view, View::C);
    let mut lacking = mem.clone();
    lacking.0.insert(
        PLACES_KEY.into(),
        places.replace("libSceTiny", "libSceGone"),
    );
    assert_default(&reopened(at("tiny"), &lacking, None));
    // An app.ron from before ATL-41 (the layout and the recent projects, no places) reads, and
    // opens at the default; its layout is read by nothing since ATL-55.5.
    let mut old = Mem::default();
    old.0.insert("atlas-layout".into(), "(surfaces: [])".into());
    old.0.insert(RECENT_KEY.into(), "[\"tiny\"]".into());
    let h = reopened(at("tiny"), &old, None);
    assert_default(&h);
    assert_eq!(h.state().recent, vec![atlas_ui::Recent::at("tiny")]);
    // Control: the place as saved is restored.
    assert_left(&reopened(at("tiny"), &mem, None));
}

#[test]
fn another_projects_place_is_not_applied() {
    let mem = left_and_saved();
    assert_default(&reopened(at("other"), &mem, None));
    // Control: the project the place was saved for.
    assert_left(&reopened(at("tiny"), &mem, None));
}

#[test]
fn a_library_named_on_the_command_line_wins_over_the_place() {
    let mem = left_and_saved();
    assert_default(&reopened(at("tiny"), &mem, Some("libSceTinyCaller")));
    // Control: the library left named, the place is restored.
    assert_left(&reopened(at("tiny"), &mem, Some("libSceTiny")));
}

/// tiny's project behind the probe, asked on the worker, every query answered after `SLOW`;
/// restored from `mem`, `choose` chosen in the frames before anything has answered.
fn slow(mem: &Mem, choose: Option<FunctionId>) -> Harness<'static, AtlasUi> {
    const SLOW: Duration = Duration::from_millis(150);
    let (probe, asked) = Probe::new(Fake::new(at("tiny")), SLOW);
    let mut app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    app.restore_from(mem);
    let mut h = harness_of(app);
    if let Some(f) = choose {
        h.state_mut().sel.function = Some(f);
    }
    support::probe::quiet(&mut h, &asked, SLOW);
    h
}

/// ATL-19's rule: over a project that answers late the place waits for the root and the list,
/// Loading, and is restored once they answer.
#[test]
fn over_a_slow_project_the_place_is_restored_once_it_answers() {
    let mem = left_and_saved();
    assert_left(&slow(&mem, None));
    // Control: a function chosen while the place is still asked for wins over it.
    let chosen = tiny("MJ0kZzetO8g");
    let h = slow(&mem, Some(chosen.clone()));
    assert_eq!(h.state().sel.function, Some(chosen));
    assert_eq!(h.state().code.view, View::C);
    assert!(h.state().code.back.is_empty());
}
