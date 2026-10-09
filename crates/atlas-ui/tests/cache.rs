//! ATL-13: atlas-ui reaches atlas-api through one cache keyed by (query, arguments, revision), and
//! a slow query is asked off the UI thread, its view showing Loading meanwhile. Over atlas-fake's
//! tiny recording behind a probe that counts and delays what reaches it; every check with its
//! control.

mod support;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use atlas_api::Command;
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui_kittest::Harness;
use support::probe::Probe;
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

const SLOW: Duration = Duration::from_millis(400);

/// Frames until no view shows Loading, or the limit.
fn settle(h: &mut Harness<'_, AtlasUi>, limit: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        h.run_steps(1);
        if !has(h, "Loading…") {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_slow_project_is_asked_off_the_ui_thread_and_its_views_show_loading() {
    // What a harness takes to draw its first frames over a fake that answers at once.
    let start = Instant::now();
    // ATL-55.5: the function list open, and the manual page as the material.
    let shown = |mut app: AtlasUi| {
        app.show_tab(Tab::Manual);
        app.show_tab(Tab::Functions);
        app
    };
    let inline = harness_of(shown(AtlasUi::new(Box::new(Fake::tiny()))));
    let at_once = start.elapsed();
    let (probe, asked) = Probe::new(Fake::tiny(), SLOW);
    let start = Instant::now();
    let mut h = harness_of(shown(AtlasUi::in_background(
        Box::new(probe),
        None,
        atlas_ui::cache::BUDGET,
    )));
    let opened = start.elapsed();
    assert!(
        opened < at_once + SLOW / 2,
        "the window took {opened:?} to draw ({at_once:?} at once), a query takes {SLOW:?}"
    );
    assert!(has(&h, "Loading…"), "no view says it is loading");
    assert!(settle(&mut h, Duration::from_secs(60)), "still loading");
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
    edit(&mut h);
    assert_ne!(before, h.state().atlas.revision());
    h.run_steps(1);
    assert!(
        has(&h, atlas_ui::UPDATING),
        "the new revision is asked in the background"
    );
    assert!(!has(&h, "Loading…"), "a view went blank after the edit");
    assert!(settle(&mut h, Duration::from_secs(60)), "still loading");
    let start = Instant::now();
    while has(&h, atlas_ui::UPDATING) && start.elapsed() < Duration::from_secs(60) {
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!has(&h, atlas_ui::UPDATING), "still updating");

    // Control: the same slow project asked on the UI thread holds the first frame for every query
    // it makes, and never shows Loading.
    let (probe, _) = Probe::new(Fake::tiny(), SLOW);
    let start = Instant::now();
    let h = harness_of(AtlasUi::new(Box::new(probe)));
    assert!(start.elapsed() >= SLOW * 3, "{:?}", start.elapsed());
    assert!(!has(&h, "Loading…"));
}

/// ATL-14: a library opened from the project over a slow project is opened once its list has
/// answered in the background: until then the window says so and shows the library it showed;
/// opening is no edit, so the revision stays.
#[test]
fn a_library_opened_over_a_slow_project_is_shown_once_its_list_answers() {
    let (probe, _) = Probe::new(Fake::tiny(), Duration::from_millis(50));
    let mut app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    app.show_tab(atlas_ui::Tab::Project);
    let mut h = harness_of(app);
    assert!(settle(&mut h, Duration::from_secs(60)), "still loading");
    let library =
        |h: &Harness<'_, AtlasUi>| h.state().sel.function.as_ref().map(|f| f.library.clone());
    assert_eq!(library(&h).as_deref(), Some("libSceTiny"));
    let before = h.state().atlas.revision();
    use egui_kittest::kittest::Queryable;
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Open libSceTinyCaller")
        .click();
    h.run_steps(1);
    // Asked, not yet answered: said so, and the library shown is the one before.
    assert_eq!(
        h.state().status.as_deref(),
        Some("opening libSceTinyCaller…")
    );
    assert_eq!(library(&h).as_deref(), Some("libSceTiny"));
    let start = Instant::now();
    while h.state().opening.is_some() && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(20));
        h.run_steps(1);
    }
    assert_eq!(library(&h).as_deref(), Some("libSceTinyCaller"));
    assert_eq!(h.state().status.as_deref(), Some("libSceTinyCaller opened"));
    assert_eq!(h.state().atlas.revision(), before, "opening is no edit");
}

/// ATL-31: the progress, however slow, is answered after every other query waiting for the
/// worker: with the worker busy (a history being answered), the progress and then the function
/// list asked, the list answers within the probe's delays, not the progress's. The control: asked
/// once the progress is being answered, the list waits for it, so the slow progress is real and
/// the order is what kept the list from waiting. (atlas-app's own progress answers at once: it is
/// computed on a thread of its own.)
#[test]
fn a_slow_progress_never_delays_the_function_list_asked_with_it() {
    use atlas_api::{Atlas, ListQuery, Refusal};
    const PROGRESS: Duration = Duration::from_millis(1500);
    const DELAY: Duration = Duration::from_millis(200);
    let worker = || {
        let (mut probe, _) = Probe::new(Fake::tiny(), DELAY);
        probe.progress_delay = PROGRESS;
        atlas_ui::cache::Cached::background(Box::new(probe), None, Duration::ZERO)
    };
    let library = Fake::tiny()
        .recording()
        .function_views
        .lists
        .first()
        .map(|(q, _)| q.library.clone())
        .expect("a list recorded");
    let list = || ListQuery::of(&library);
    // Until `ask` answers, its time.
    fn answered<T>(ask: impl Fn() -> Result<T, Refusal>) -> (Duration, Result<T, Refusal>) {
        let start = Instant::now();
        loop {
            match ask() {
                Err(Refusal::Loading) if start.elapsed() < Duration::from_secs(30) => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                got => return (start.elapsed(), got),
            }
        }
    }

    let c = worker();
    let at = c.revision();
    assert!(matches!(c.history(at), Err(Refusal::Loading)));
    assert!(matches!(c.progress(at), Err(Refusal::Loading)));
    let (took, got) = answered(|| c.function_list(at, &list()));
    got.expect("the list");
    eprintln!("the list asked with a slow progress: {took:?}");
    assert!(
        took < PROGRESS / 2,
        "the list waited {took:?} behind the progress"
    );
    let (_, progress) = answered(|| c.progress(at));
    assert!(progress.expect("the progress").computing.is_empty());

    // Control: the progress already being answered, the list waits for it.
    let c = worker();
    let at = c.revision();
    assert!(matches!(c.progress(at), Err(Refusal::Loading)));
    std::thread::sleep(DELAY * 3);
    let (took, got) = answered(|| c.function_list(at, &list()));
    got.expect("the list");
    assert!(took > PROGRESS / 2, "the list did not wait: {took:?}");
}
