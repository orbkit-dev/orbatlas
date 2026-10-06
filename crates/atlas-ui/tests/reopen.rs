//! ATL-41: the window reopens where the viewer left the project, over atlas-fake's tiny
//! recording. The place (the function, C or listing, the list's view and set, the way back, the
//! step) is saved on exit in eframe's storage under the project's root, and a window opened over
//! the same storage shows it again. Controls: a window over no saved place, a saved function or
//! library the project lacks, another project's root and another library named on the command
//! line all show the default, and say nothing.

mod support;

use std::collections::HashMap;
use std::time::Duration;

use atlas_api::{Atlas, FunctionId, ListView, View};
use atlas_fake::{Fake, Recording};
use atlas_ui::reopen::PLACES_KEY;
use atlas_ui::views::code::Place;
use atlas_ui::{AtlasUi, LAYOUT_KEY, RECENT_KEY};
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

#[test]
fn a_function_or_library_the_project_lacks_falls_back_to_the_default() {
    let mem = left_and_saved();
    let places = mem.0.get(PLACES_KEY).expect("the places are saved").clone();
    assert!(places.contains("Zvyo9tPRsR8"), "{places}");
    for (from, to) in [("Zvyo9tPRsR8", "nOsUcHfUnc0"), ("libSceTiny", "libSceGone")] {
        let mut lacking = mem.clone();
        lacking
            .0
            .insert(PLACES_KEY.into(), places.replace(from, to));
        assert_default(&reopened(at("tiny"), &lacking, None));
    }
    // An app.ron from before ATL-41 (the layout and the recent projects, no places) reads, and
    // opens at the default.
    let mut old = Mem::default();
    old.0.insert(LAYOUT_KEY.into(), mem.0[LAYOUT_KEY].clone());
    old.0.insert(RECENT_KEY.into(), "[\"tiny\"]".into());
    let h = reopened(at("tiny"), &old, None);
    assert_default(&h);
    assert_eq!(h.state().recent, vec!["tiny".to_string()]);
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
