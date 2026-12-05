//! ATL-13: atlas-ui reaches atlas-api through one cache keyed by (query, arguments, revision), and
//! a slow query is asked off the UI thread, its view showing Loading meanwhile. Over atlas-fake's
//! tiny recording behind a probe that counts requests and gates completion; every check with its
//! control.

mod support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use atlas_api::Command;
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui_kittest::Harness;
use support::probe::Probe;
use support::time::{drain, wait_for, Driver};
use support::{harness_of, has};

/// A command the tiny recording applies: an edit, so a new revision.
fn an_edit() -> atlas_api::Edit {
    Fake::tiny()
        .recording()
        .commands
        .iter()
        .find(|(_, a)| a.is_ok())
        .map(|(e, _)| e.clone())
        .expect("the recording applies a command")
}

fn edit(h: &mut Harness<'_, AtlasUi>) {
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(Command {
            against,
            edit: an_edit(),
        })
        .expect("applied");
}

#[test]
fn frames_ask_the_project_once_per_revision_and_an_edit_asks_again() {
    let (probe, asked) = Probe::new(Fake::tiny(), Duration::ZERO);
    let mut h = harness_of(AtlasUi::new(Box::new(probe)));
    h.run_steps(3);
    let first = asked.load(Ordering::SeqCst);
    assert!(first > 0, "the views asked");
    h.run_steps(20);
    assert_eq!(first, asked.load(Ordering::SeqCst), "20 frames asked again");

    // An edit is a new revision: the views ask again, once.
    let before = h.state().atlas.revision();
    edit(&mut h);
    assert_ne!(before, h.state().atlas.revision());
    h.run_steps(3);
    let after = asked.load(Ordering::SeqCst);
    assert!(after > first, "the new revision was not asked");
    h.run_steps(20);
    assert_eq!(after, asked.load(Ordering::SeqCst));

    // Control: the same views with the layer taken away ask on every frame.
    let (bare, asked) = Probe::new(Fake::tiny(), Duration::ZERO);
    h.state_mut().atlas = Box::new(bare);
    h.run_steps(3);
    let three = asked.load(Ordering::SeqCst);
    h.run_steps(20);
    assert!(
        asked.load(Ordering::SeqCst) >= three + 20,
        "without the layer, 20 frames asked {} times",
        asked.load(Ordering::SeqCst) - three
    );
}

/// Completion, not a period with no observed requests, determines when the UI has settled.
fn settle(h: &mut Harness<'_, AtlasUi>) {
    wait_for(|| {
        h.run_steps(1);
        !has(h, "Loading…") && !has(h, atlas_ui::UPDATING) && !h.state().views().unwrap().pending()
    });
}

#[test]
fn a_slow_project_is_asked_off_the_ui_thread_and_its_views_show_loading() {
    // ATL-55.5: the function list open, and the manual page as the material.
    let shown = |mut app: AtlasUi| {
        app.show_tab(Tab::Manual);
        app.show_tab(Tab::Functions);
        app
    };
    let inline = harness_of(shown(AtlasUi::new(Box::new(Fake::tiny()))));
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let asked = probe.asked.clone();
    driver.hold();
    let mut h = harness_of(shown(AtlasUi::in_background(
        Box::new(probe),
        None,
        Duration::ZERO,
    )));
    assert!(has(&h, "Loading…"), "no view says it is loading");
    driver.release();
    settle(&mut h);
    assert!(asked.load(Ordering::SeqCst) > 0);
    // Answered, the first function is selected and drawn, as the window does in line.
    assert!(h.state().sel.function.is_some());
    assert_eq!(inline.state().sel.function, h.state().sel.function);
    let rows = inline.state().atlas.functions();
    let row = &rows.first().expect("a function").1;
    // ATL-55.3: an unnamed NID is listed as `<NID> · no name yet`.
    let shows = |h: &Harness<'_, AtlasUi>| {
        use egui_kittest::kittest::Queryable;
        h.query_all_by_label_contains(row).next().is_some()
    };
    assert!(shows(&inline) && shows(&h), "the list shows {row}");

    // An edit through the worker: a new revision, asked again in the background, each view showing
    // what it showed before, marked updating, meanwhile (ATL-38).
    let before = h.state().atlas.revision();
    driver.hold();
    edit(&mut h);
    assert_ne!(before, h.state().atlas.revision());
    h.run_steps(1);
    assert!(
        has(&h, atlas_ui::UPDATING),
        "the new revision is asked in the background"
    );
    assert!(!has(&h, "Loading…"), "a view went blank after the edit");
    driver.release();
    settle(&mut h);
    // Control: asking on the UI thread cannot finish its first frame until the same gate is
    // released; after completion it has no Loading view.
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    driver.hold();
    let h = std::thread::scope(|scope| {
        scope.spawn(|| {
            driver.wait_started("functions", 1);
            driver.release();
        });
        harness_of(AtlasUi::new(Box::new(probe)))
    });
    assert!(!has(&h, "Loading…"));
}

/// ATL-14: a library opened from the project over a slow project is opened once its list has
/// answered in the background: until then the window says so and shows the library it showed;
/// opening is no edit, so the revision stays.
#[test]
fn a_library_opened_over_a_slow_project_is_shown_once_its_list_answers() {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let mut app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    app.show_tab(atlas_ui::Tab::Project);
    let mut h = harness_of(app);
    driver.release();
    settle(&mut h);
    let library =
        |h: &Harness<'_, AtlasUi>| h.state().sel.function.as_ref().map(|f| f.library.clone());
    assert_eq!(library(&h).as_deref(), Some("libSceTiny"));
    let before = h.state().atlas.revision();
    use egui_kittest::kittest::Queryable;
    driver.hold();
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Open libSceTinyCaller")
        .click();
    h.run_steps(1);
    // Asked, not yet answered: said so, and the library shown is the one before.
    assert_eq!(
        h.state().status.as_deref(),
        Some("opening libSceTinyCaller…")
    );
    assert_eq!(library(&h).as_deref(), Some("libSceTiny"));
    driver.release();
    wait_for(|| {
        h.run_steps(1);
        h.state().opening.is_none()
    });
    assert_eq!(library(&h).as_deref(), Some("libSceTinyCaller"));
    assert_eq!(h.state().status.as_deref(), Some("libSceTinyCaller opened"));
    assert_eq!(h.state().atlas.revision(), before, "opening is no edit");
}

/// ATL-31: a queued progress must follow the list; progress already running holds it.
#[test]
fn a_slow_progress_never_delays_the_function_list_asked_with_it() {
    use atlas_api::{Atlas, ListQuery, Refusal};
    let library = Fake::tiny()
        .recording()
        .function_views
        .lists
        .first()
        .map(|(q, _)| q.library.clone())
        .expect("a list recorded");
    let list = ListQuery::of(&library);
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    driver.hold();
    let c = driver.cached(probe);
    let at = c.revision();
    assert!(matches!(c.history(at), Err(Refusal::Loading)));
    driver.wait_started("history", 1);
    assert!(matches!(c.progress(at), Err(Refusal::Loading)));
    assert!(matches!(c.function_list(at, &list), Err(Refusal::Loading)));
    driver.step(); // Finish history; the worker must choose the list before progress.
    wait_for(|| driver.started("function_list") + driver.started("progress") > 0);
    assert_eq!(driver.started("function_list"), 1);
    assert_eq!(driver.started("progress"), 0);
    driver.step();
    wait_for(|| c.function_list(at, &list).is_ok());
    driver.wait_started("progress", 1);
    driver.release();
    drain(&c.views());
    assert!(c.progress(at).expect("the progress").computing.is_empty());

    // Control: progress already being answered holds the list until explicitly released.
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    driver.hold();
    let c = driver.cached(probe);
    let at = c.revision();
    assert!(matches!(c.progress(at), Err(Refusal::Loading)));
    driver.wait_started("progress", 1);
    assert!(matches!(c.function_list(at, &list), Err(Refusal::Loading)));
    assert_eq!(driver.started("function_list"), 0);
    driver.release();
    drain(&c.views());
    c.function_list(at, &list).expect("the list after progress");
}
