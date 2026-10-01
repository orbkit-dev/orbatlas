//! ATL-13: atlas-ui reaches atlas-api through one cache keyed by (query, arguments, revision), and
//! a slow query is asked off the UI thread, its view showing Loading meanwhile. Over atlas-fake's
//! tiny recording behind a probe that counts and delays what reaches it; every check with its
//! control.

mod support;

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use atlas_api::Command;
use atlas_fake::Fake;
use atlas_ui::AtlasUi;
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
    let inline = harness_of(AtlasUi::new(Box::new(Fake::tiny())));
    let at_once = start.elapsed();
    let (probe, asked) = Probe::new(Fake::tiny(), SLOW);
    let start = Instant::now();
    let mut h = harness_of(AtlasUi::in_background(
        Box::new(probe),
        None,
        atlas_ui::cache::BUDGET,
    ));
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
    assert!(has(&inline, row) && has(&h, row), "the list shows {row}");

    // An edit through the worker: a new revision, asked again in the background.
    let before = h.state().atlas.revision();
    edit(&mut h);
    assert_ne!(before, h.state().atlas.revision());
    h.run_steps(1);
    assert!(
        has(&h, "Loading…"),
        "the new revision is asked in the background"
    );
    assert!(settle(&mut h, Duration::from_secs(60)), "still loading");

    // Control: the same slow project asked on the UI thread holds the first frame for every query
    // it makes, and never shows Loading.
    let (probe, _) = Probe::new(Fake::tiny(), SLOW);
    let start = Instant::now();
    let h = harness_of(AtlasUi::new(Box::new(probe)));
    assert!(start.elapsed() >= SLOW * 3, "{:?}", start.elapsed());
    assert!(!has(&h, "Loading…"));
}
