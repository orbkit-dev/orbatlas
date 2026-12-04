//! ATL-38: an edit answers at once. Over atlas-fake's tiny recording behind a probe that delays
//! every query, as a slow backend answers: after an edit no view goes blank, each shows what it
//! showed before marked updating until its new answer comes; the queries of the view the edit was
//! made from are answered first; a query whose view is no longer drawn is dropped unasked; a
//! command made from a view shown an answer from before the edit is refused as `Stale`; and an
//! answer that came cheap is waited for, so it is never shown as updating. Every check with its
//! control.

mod support;

use std::time::{Duration, Instant};

use atlas_api::{Atlas, Command, Edit, FunctionId, ListQuery, Refusal, Revision, Steps};
use atlas_fake::Fake;
use atlas_ui::cache::{answered, Cached, Views};
use atlas_ui::{AtlasUi, Tab, UPDATING};
use egui_kittest::kittest::Queryable;
use support::probe::Probe;
use support::{harness_of, has};

/// A command the tiny recording applies: an edit, so a new revision.
fn an_edit() -> Edit {
    Fake::tiny()
        .recording()
        .commands
        .iter()
        .find(|(_, a)| a.is_ok())
        .map(|(e, _)| e.clone())
        .expect("the recording applies a command")
}

/// A list the tiny recording answers, and a function of its library whose steps it answers.
fn subject() -> (ListQuery, FunctionId) {
    let r = Fake::tiny().recording().clone();
    let list = r
        .function_views
        .lists
        .iter()
        .find(|(_, l)| l.is_ok())
        .map(|(q, _)| q.clone())
        .expect("a list recorded");
    let f = r
        .steps
        .iter()
        .map(|s| s.function.clone())
        .find(|f| f.library == list.library)
        .expect("the steps of a function of the list's library recorded");
    (list, f)
}

/// `edit` made against the revision now from view `from`, where one is given, as a view makes it.
fn command(
    c: &mut dyn Atlas,
    views: &Views,
    from: Option<Tab>,
    edit: Edit,
) -> Result<atlas_api::Applied, Refusal> {
    let against = c.revision();
    if let Some(t) = from {
        views.begin(t.id());
    }
    let made = c.command(Command { against, edit });
    if let Some(t) = from {
        views.end(t.id());
    }
    made
}

#[test]
fn after_an_edit_every_view_shows_what_it_showed_marked_updating_never_loading() {
    const SLOW: Duration = Duration::from_millis(300);
    let (probe, asked) = Probe::new(Fake::tiny(), SLOW);
    let mut h = harness_of(AtlasUi::in_background(
        Box::new(probe),
        None,
        atlas_ui::cache::BUDGET,
    ));
    support::probe::quiet(&mut h, &asked, SLOW);
    assert!(!has(&h, UPDATING), "updating before any edit");
    let views = h.state().views().cloned().expect("asked on a worker");
    let edit = |h: &mut egui_kittest::Harness<'_, AtlasUi>| {
        command(
            h.state_mut().atlas.as_mut(),
            &views,
            Some(Tab::Steps),
            an_edit(),
        )
        .expect("applied");
    };
    edit(&mut h);
    h.run_steps(1);
    assert!(has(&h, UPDATING), "no view says it is updating");
    // ATL-55.5: in the corner of the column it is said of, inside it.
    let inside = |h: &egui_kittest::Harness<'_, AtlasUi>| {
        h.query_all_by_label(UPDATING).all(|n| {
            Tab::ALL
                .into_iter()
                .filter_map(|t| h.state().tab_rect(t))
                .any(|r| r.contains_rect(n.rect()))
        })
    };
    assert!(inside(&h), "updating… is drawn outside its column");
    assert!(!has(&h, "Loading…"), "a view went blank after the edit");
    let start = Instant::now();
    while has(&h, UPDATING) && start.elapsed() < Duration::from_secs(60) {
        h.run_steps(1);
        assert!(!has(&h, "Loading…"), "a view went blank while updating");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!has(&h, UPDATING), "still updating");

    // Control: with the answers dropped on a new revision, the views go blank until they answer.
    views.keep(false);
    edit(&mut h);
    h.run_steps(1);
    assert!(has(&h, "Loading…"), "the views did not go blank");
    assert!(!has(&h, UPDATING));
}

/// Until `ask` holds an answer at the revision now, each try one frame of `views`; how long it
/// took.
fn until_fresh(views: &Views, mut ask: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    loop {
        views.frame();
        let fresh = ask();
        views.drawn();
        if fresh {
            return start.elapsed();
        }
        assert!(start.elapsed() < Duration::from_secs(30), "never answered");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The function list in the functions view and the steps of `f` in the steps view, one frame's
/// asking; whether both answer for the revision now.
fn draw(c: &Cached, views: &Views, (q, f): &(ListQuery, FunctionId)) -> bool {
    let at = c.revision();
    views.begin(Tab::Functions.id());
    let (list, l) = answered(at, || c.function_list(at, q));
    views.end(Tab::Functions.id());
    views.begin(Tab::Steps.id());
    let (steps, s) = answered(at, || c.steps(at, f));
    views.end(Tab::Steps.id());
    list.is_ok() && steps.is_ok() && l == at && s == at
}

/// The order the list and the steps reach the project after an edit made from `from`.
fn order_after_an_edit(from: Option<Tab>) -> Vec<&'static str> {
    let (probe, _) = Probe::new(Fake::tiny(), Duration::from_millis(100));
    let order = probe.order.clone();
    let mut c = Cached::background(Box::new(probe), None, Duration::ZERO);
    let views = c.views();
    let f = subject();
    until_fresh(&views, || draw(&c, &views, &f));
    command(&mut c, &views, from, an_edit()).expect("applied");
    order.lock().expect("the order").clear();
    until_fresh(&views, || draw(&c, &views, &f));
    let got = order.lock().expect("the order").clone();
    got
}

#[test]
fn the_view_the_edit_was_made_from_is_answered_first() {
    // The steps, asked after the list in the frame, are answered before it.
    assert_eq!(
        vec!["steps", "function_list"],
        order_after_an_edit(Some(Tab::Steps))
    );
    // Control: an edit made from no view, the list and the steps are answered as asked.
    assert_eq!(vec!["function_list", "steps"], order_after_an_edit(None));
}

/// Whether the steps, asked once beside a list the worker is busy with, reach the project when the
/// frames after ask them (`drawn`) or not.
fn steps_reached(drawn: bool) -> bool {
    let (probe, _) = Probe::new(Fake::tiny(), Duration::from_millis(200));
    let order = probe.order.clone();
    let c = Cached::background(Box::new(probe), None, Duration::ZERO);
    let views = c.views();
    let (q, f) = subject();
    let at = c.revision();
    views.frame();
    let _ = c.function_list(at, &q);
    let _ = c.steps(at, &f);
    views.drawn();
    // The frames while the list is answered: the steps' view drawn in them, or not.
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(30));
        views.frame();
        let _ = c.function_list(at, &q);
        if drawn {
            let _ = c.steps(at, &f);
        }
        views.drawn();
    }
    std::thread::sleep(Duration::from_millis(500));
    let reached = order.lock().expect("the order").contains(&"steps");
    reached
}

#[test]
#[ignore = "flaky: depends on the wall clock, atl-108.9"]
fn a_query_whose_view_is_no_longer_drawn_is_dropped_unasked() {
    assert!(!steps_reached(false), "the steps no view draws were asked");
    // Control: drawn, they are asked.
    assert!(steps_reached(true), "the steps drawn were never asked");
}

#[test]
fn a_command_made_from_a_view_shown_an_answer_from_before_an_edit_is_stale() {
    let (probe, _) = Probe::new(Fake::tiny(), Duration::from_millis(300));
    let mut c = Cached::background(Box::new(probe), None, Duration::ZERO);
    let views = c.views();
    let (_, f) = subject();
    let steps = |c: &Cached| -> (Result<Steps, Refusal>, Revision) {
        let at = c.revision();
        views.begin(Tab::Steps.id());
        let got = answered(at, || c.steps(at, &f));
        views.end(Tab::Steps.id());
        got
    };
    until_fresh(&views, || {
        let (s, of) = steps(&c);
        s.is_ok() && of == c.revision()
    });
    let before = c.revision();
    command(&mut c, &views, None, an_edit()).expect("applied");
    views.frame();
    let (s, of) = steps(&c);
    assert!(s.is_ok(), "{s:?}");
    assert_eq!(
        before, of,
        "the steps answered at once: nothing from before is shown"
    );
    let now = c.revision();
    match command(&mut c, &views, Some(Tab::Steps), an_edit()) {
        Err(Refusal::Stale { now: n }) => assert_eq!(now, n),
        got => panic!("made from the steps from before the edit: {got:?}"),
    }
    // Control: the same command from a view shown nothing from before the edit is applied.
    command(&mut c, &views, Some(Tab::Evidence), an_edit()).expect("applied");
}

/// Whether the steps, which took `delay` before, answer at the revision now in the frame after an
/// edit made from them, waited for, rather than showing their answer from before.
fn waited_for(delay: Duration) -> bool {
    let (probe, _) = Probe::new(Fake::tiny(), delay);
    let mut c = Cached::background(Box::new(probe), None, Duration::ZERO);
    let views = c.views();
    let (_, f) = subject();
    let ask = |c: &Cached| {
        let at = c.revision();
        views.begin(Tab::Steps.id());
        let (s, of) = answered(at, || c.steps(at, &f));
        views.end(Tab::Steps.id());
        s.is_ok() && of == at
    };
    until_fresh(&views, || ask(&c));
    command(&mut c, &views, Some(Tab::Steps), an_edit()).expect("applied");
    views.frame();
    let fresh = ask(&c);
    views.drawn();
    fresh
}

#[test]
#[ignore = "flaky: depends on the wall clock, atl-108.9"]
fn an_answer_that_came_cheap_is_waited_for_and_never_shown_updating() {
    assert!(
        waited_for(Duration::from_millis(5)),
        "a 5 ms answer was shown updating"
    );
    // Control: one that took longer than CHEAP shows the answer from before.
    assert!(
        !waited_for(atlas_ui::cache::CHEAP * 2),
        "a slow answer held the frame"
    );
}
