//! ATL-38: an edit answers at once. Over atlas-fake's tiny recording behind a probe whose answers
//! the test releases explicitly: after an edit no view goes blank, each shows what it
//! showed before marked updating until its new answer comes; the queries of the view the edit was
//! made from are answered first; a query whose view is no longer drawn is dropped unasked; a
//! command made from a view shown an answer from before the edit is refused as `Stale`; and an
//! answer that came cheap is waited for, so it is never shown as updating. Every check with its
//! control.

mod support;

use std::time::Duration;

use atlas_api::{Atlas, Command, Edit, FunctionId, ListQuery, Refusal, Revision, Steps};
use atlas_fake::Fake;
use atlas_ui::cache::{answered, Cached, Views};
use atlas_ui::{AtlasUi, Tab, UPDATING};
use egui_kittest::kittest::Queryable;
use support::time::{drain, wait_for, Driver};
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
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let mut h = harness_of(AtlasUi::in_background(
        Box::new(probe),
        None,
        atlas_ui::cache::BUDGET,
    ));
    settle(&mut h);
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
    driver.hold();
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
    driver.release();
    wait_for(|| {
        h.run_steps(1);
        assert!(!has(&h, "Loading…"), "a view went blank while updating");
        !has(&h, UPDATING)
    });
    settle(&mut h);

    // Control: with the answers dropped on a new revision, the views go blank until they answer.
    views.keep(false);
    driver.hold();
    edit(&mut h);
    h.run_steps(1);
    assert!(has(&h, "Loading…"), "the views did not go blank");
    assert!(!has(&h, UPDATING));
    driver.release();
}

/// Draw until all queries the UI discovered have completed, without guessing their duration.
fn settle(h: &mut egui_kittest::Harness<'_, AtlasUi>) {
    wait_for(|| {
        h.run_steps(1);
        !has(h, "Loading…") && !has(h, UPDATING) && !h.state().views().unwrap().pending()
    });
}

/// Each try is a frame; wait for its actual completions before trying again.
fn until_fresh(views: &Views, mut ask: impl FnMut() -> bool) {
    wait_for(|| {
        views.frame();
        let fresh = ask();
        views.drawn();
        drain(views);
        fresh
    });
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
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let order = probe.order.clone();
    let mut c = driver.cached(probe);
    let views = c.views();
    let f = subject();
    until_fresh(&views, || draw(&c, &views, &f));
    command(&mut c, &views, from, an_edit()).expect("applied");
    // Occupy the worker explicitly so both views are queued before it chooses one.
    driver.hold();
    let _ = c.history(c.revision());
    views.drawn();
    driver.wait_started("history", 1);
    order.lock().expect("the order").clear();
    views.frame();
    draw(&c, &views, &f);
    views.drawn();
    driver.release();
    drain(&views);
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

/// The order what a view shows after an edit reaches the project: its steps and its code, both slow
/// with an answer from before to show, and a step's fill-in, asked once the steps have answered
/// (the edit moved the view to it) with none. `from` is the view the edit was made from; the code's
/// answers took `code` before that edit.
fn order_of_the_step_moved_to(from: Option<Tab>, code: Duration) -> Vec<&'static str> {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    driver.costs_of("function_c", code);
    let order = probe.order.clone();
    let mut c = driver.cached(probe);
    let views = c.views();
    let (_, f) = subject();
    // One frame of the view; whether its steps answer for the revision now.
    let draw = |c: &Cached, moved: bool| {
        let at = c.revision();
        views.frame();
        views.begin(Tab::Steps.id());
        let (_, steps) = answered(at, || c.steps(at, &f));
        let (_, code) = answered(at, || c.function_c(at, &f));
        if moved {
            let step = atlas_api::StepAt {
                function: f.clone(),
                step: 0,
            };
            let _ = c.fill_in(at, &step);
        }
        views.end(Tab::Steps.id());
        views.drawn();
        (steps == at, code == at)
    };
    let settled = |c: &Cached| {
        wait_for(|| {
            let fresh = draw(c, false);
            // Not [`drain`], which counts frames that were never begun: the worker waits for one.
            wait_for(|| !views.pending());
            fresh == (true, true)
        });
        // The edit is made against what the frame before showed: that frame is fresh too.
        draw(c, false);
    };
    settled(&c);
    driver.costs_of("function_c", atlas_ui::cache::CHEAP * 2);
    command(&mut c, &views, from, an_edit()).expect("applied");
    order.lock().expect("the order").clear();
    draw(&c, false);
    let at = c.revision();
    wait_for(|| answered(at, || c.steps(at, &f)).1 == at);
    if from.is_none() {
        driver.wait_started("function_c", 2);
    }
    draw(&c, true);
    drain(&views);
    let got = order.lock().expect("the order").clone();
    got
}

#[test]
fn a_slow_answer_of_the_edited_view_waits_for_the_step_the_edit_moved_to() {
    let slow = atlas_ui::cache::CHEAP * 2;
    // What never took long may now: its answers before say too little.
    for code in [slow, Duration::ZERO] {
        assert_eq!(
            vec!["steps", "fill_in", "function_c"],
            order_of_the_step_moved_to(Some(Tab::Steps), code),
            "the code took {code:?}"
        );
    }
    // Control: an edit made from no view waits for no frame of one, and the code comes first.
    assert_eq!(
        vec!["steps", "function_c", "fill_in"],
        order_of_the_step_moved_to(None, slow)
    );
}

/// Whether the code, cheap and asked after the steps of the view the edit was made from, answers for
/// the edit in the first frame after it, where the steps take `steps`.
fn code_fresh_in_the_first_frame(steps: Duration) -> bool {
    let (probe, driver) = Driver::new(Fake::tiny(), Duration::from_millis(5));
    driver.costs_of("steps", steps);
    let mut c = driver.cached(probe);
    let views = c.views();
    let (_, f) = subject();
    let draw = |c: &Cached| {
        let at = c.revision();
        views.frame();
        views.begin(Tab::Steps.id());
        let (_, steps) = answered(at, || c.steps(at, &f));
        let (_, code) = answered(at, || c.function_c(at, &f));
        views.end(Tab::Steps.id());
        views.drawn();
        (steps == at, code == at)
    };
    wait_for(|| draw(&c) == (true, true) && !views.pending());
    draw(&c);
    command(&mut c, &views, Some(Tab::Steps), an_edit()).expect("applied");
    draw(&c).1
}

#[test]
fn a_cheap_answer_of_the_edited_view_is_shown_in_the_frame_that_asks_it() {
    assert!(code_fresh_in_the_first_frame(Duration::from_millis(5)));
    // Control: behind steps that take long it is held, so the frame shows the code from before.
    assert!(!code_fresh_in_the_first_frame(atlas_ui::cache::CHEAP * 2));
}

/// The order what the steps' view asks after an edit reaches the project: its steps, which take
/// 90 ms, then their other sides, which took `opened` when the view opened and 1 ms after the edit
/// before, and take long after this one. `from` is the view the edit was made from; with `busy`, the
/// window asks them so late that the worker is on another view's list by then, and they queue.
fn order_of_the_other_sides(from: Tab, opened: Duration, busy: bool) -> Vec<&'static str> {
    let (probe, driver) = Driver::new(Fake::tiny(), Duration::ZERO);
    driver.costs_of("steps", Duration::from_millis(90));
    driver.costs_of("other_sides", opened);
    let order = probe.order.clone();
    let mut c = driver.cached(probe);
    let views = c.views();
    let (_, f) = subject();
    let draw = |c: &Cached| {
        let at = c.revision();
        views.frame();
        views.begin(Tab::Steps.id());
        // As views/function.rs asks them.
        let (_, steps) = answered(at, || c.steps(at, &f));
        let (_, sides) = answered(at, || c.other_sides(at, &f));
        views.end(Tab::Steps.id());
        views.drawn();
        steps == at && sides == at && !views.pending()
    };
    let settled = |c: &Cached| {
        // Frame after frame, as the window draws: the worker holds the sides until the next one.
        wait_for(|| draw(c));
        draw(c);
    };
    settled(&c);
    driver.costs_of("other_sides", Duration::from_millis(1));
    command(&mut c, &views, Some(Tab::Steps), an_edit()).expect("applied");
    settled(&c);
    driver.costs_of("other_sides", Duration::from_millis(1743));
    command(&mut c, &views, Some(from), an_edit()).expect("applied");
    if busy {
        driver.hold_query("function_list");
        views.frame();
        views.drawn();
        let _ = c.function_list(c.revision(), &ListQuery::of(&f.library));
        driver.wait_started("function_list", 1);
        draw(&c);
        driver.release();
    }
    order.lock().expect("the order").clear();
    settled(&c);
    let got = order.lock().expect("the order").clone();
    got
}

#[test]
fn the_steps_never_wait_behind_their_other_sides() {
    for (opened, busy) in [(1, false), (200, false), (1, true)] {
        let opened = Duration::from_millis(opened);
        assert_eq!(
            vec!["steps", "other_sides"],
            order_of_the_other_sides(Tab::Steps, opened, busy),
            "opened in {opened:?}, busy: {busy}"
        );
        if busy {
            continue;
        }
        // Control: made from another view, the edit leaves the two to what each last took. (Not
        // where they queue: the frame would wait for the cheap one on a worker held here.)
        assert_eq!(
            vec!["other_sides", "steps"],
            order_of_the_other_sides(Tab::Functions, opened, false),
            "opened in {opened:?}"
        );
    }
}

/// The order the steps, with an answer to show, and their other sides, never answered yet, reach the
/// project where the window asks them after an edit made from `from`, so late that the worker is on
/// another view's list and they queue.
fn order_with_sides_never_answered(from: Tab) -> Vec<&'static str> {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let order = probe.order.clone();
    let mut c = driver.cached(probe);
    let views = c.views();
    let (q, f) = subject();
    let draw = |c: &Cached, sides: bool| {
        let at = c.revision();
        views.frame();
        views.begin(Tab::Steps.id());
        let _ = c.steps(at, &f);
        if sides {
            let _ = c.other_sides(at, &f);
        }
        views.end(Tab::Steps.id());
        views.drawn();
    };
    draw(&c, false);
    wait_for(|| !views.pending());
    draw(&c, false);
    command(&mut c, &views, Some(from), an_edit()).expect("applied");
    driver.hold_query("function_list");
    views.frame();
    views.drawn();
    let _ = c.function_list(c.revision(), &q);
    driver.wait_started("function_list", 1);
    order.lock().expect("the order").clear();
    draw(&c, true);
    driver.release();
    drain(&views);
    let got = order.lock().expect("the order").clone();
    got
}

#[test]
fn the_steps_come_before_other_sides_never_answered() {
    assert_eq!(
        vec!["steps", "other_sides"],
        order_with_sides_never_answered(Tab::Steps)
    );
    // Control: made from another view, the edit leaves what shows Loading first.
    assert_eq!(
        vec!["other_sides", "steps"],
        order_with_sides_never_answered(Tab::Functions)
    );
}

/// The order what the steps' view asks reaches the project where `edits` commands are made while it
/// is drawn, by its card's button: the steps and their other sides are asked before them, and the
/// reading, slow, after, so it is the first the view asks at the new revision. With `after`, the
/// command is made between two frames instead. The sides took 1 ms before and take long now.
fn order_of_a_click(edits: usize, after: bool) -> Vec<&'static str> {
    let (probe, driver) = Driver::new(Fake::tiny(), Duration::ZERO);
    driver.costs_of("steps", Duration::from_millis(90));
    driver.costs_of("reading", Duration::from_millis(196));
    driver.costs_of("other_sides", Duration::from_millis(1));
    let order = probe.order.clone();
    let mut c = driver.cached(probe);
    let views = c.views();
    let (_, f) = subject();
    let draw = |c: &mut Cached, edits: usize| {
        let at = c.revision();
        views.frame();
        views.begin(Tab::Steps.id());
        let (_, steps) = answered(at, || c.steps(at, &f));
        let (_, sides) = answered(at, || c.other_sides(at, &f));
        for _ in 0..edits {
            let against = c.revision();
            let edit = an_edit();
            c.command(Command { against, edit }).expect("applied");
        }
        let now = c.revision();
        let (_, reading) = answered(now, || c.reading(now, &f));
        views.end(Tab::Steps.id());
        views.drawn();
        // What is Loading has no answer older than now, so nothing may be asked still.
        [steps, sides, reading] == [now; 3] && !views.pending()
    };
    wait_for(|| draw(&mut c, 0));
    draw(&mut c, 0);
    driver.costs_of("other_sides", Duration::from_millis(1743));
    order.lock().expect("the order").clear();
    if after {
        command(&mut c, &views, Some(Tab::Steps), an_edit()).expect("applied");
    } else {
        draw(&mut c, edits);
    }
    wait_for(|| draw(&mut c, 0));
    let got = order.lock().expect("the order").clone();
    got
}

#[test]
fn a_click_in_the_view_leaves_the_steps_before_their_other_sides() {
    for edits in [1, 3] {
        assert_eq!(
            vec!["reading", "steps", "other_sides"],
            order_of_a_click(edits, false),
            "{edits} edits"
        );
    }
    // Control: between two frames the steps are the first asked, and wait for nothing.
    assert_eq!(
        vec!["steps", "other_sides", "reading"],
        order_of_a_click(1, true)
    );
}

/// How long, in ticks of a clock that moves at each reading of it, the function list, cheap and
/// with an answer to show, holds a frame where the worker has answered the steps' view's command
/// and does nothing more yet; `frames`: the window counts its frames, so the list waits its turn.
fn held_by_the_list(frames: bool) -> u64 {
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    let (mut probe, _) = support::probe::Probe::new(Fake::tiny());
    let (go, on) = mpsc::channel();
    let reads = Arc::new(AtomicUsize::new(0));
    probe.answered = Some((reads.clone(), Mutex::new(on)));
    let ticks = Arc::new(AtomicU64::new(0));
    let (clock, start) = (ticks.clone(), std::time::Instant::now());
    let mut c = Cached::background_with_clock(
        Box::new(probe),
        None,
        Duration::ZERO,
        Arc::new(move || start + Duration::from_millis(clock.fetch_add(1, Ordering::SeqCst))),
    );
    let views = c.views();
    let (q, _) = subject();
    let list = |c: &Cached| {
        let at = c.revision();
        if frames {
            views.frame();
        }
        views.begin(Tab::Functions.id());
        let (_, of) = answered(at, || c.function_list(at, &q));
        views.end(Tab::Functions.id());
        of == at
    };
    // Asked once, and waited for without reading the clock, so its answer cost a tick or two.
    list(&c);
    views.drawn();
    wait_for(|| !views.pending());
    assert!(list(&c));
    views.drawn();
    // The worker reads the revision before the command, for its answer, and after that.
    reads.store(3, Ordering::SeqCst);
    command(&mut c, &views, Some(Tab::Steps), an_edit()).expect("applied");
    let before = ticks.load(Ordering::SeqCst);
    assert!(!list(&c), "the list answered on a worker that is stopped");
    let held = ticks.load(Ordering::SeqCst) - before;
    go.send(()).expect("the worker goes on");
    drain(&views);
    held
}

#[test]
fn a_frame_drawn_as_an_edit_answers_waits_for_no_other_view() {
    assert!(held_by_the_list(true) < 5);
    // Control: a window that counts no frames holds no query, so the cheap list is waited for.
    assert!(held_by_the_list(false) >= 5);
}

/// Whether the steps, asked once beside a list the worker is busy with, reach the project when the
/// frames after ask them (`drawn`) or not.
fn steps_reached(drawn: bool) -> bool {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    driver.hold();
    let order = probe.order.clone();
    let c = driver.cached(probe);
    let views = c.views();
    let (q, f) = subject();
    let at = c.revision();
    views.frame();
    let _ = c.function_list(at, &q);
    driver.wait_started("function_list", 1);
    let _ = c.steps(at, &f);
    views.drawn();
    // The frames while the list is answered: the steps' view drawn in them, or not.
    for _ in 0..10 {
        views.frame();
        let _ = c.function_list(at, &q);
        if drawn {
            let _ = c.steps(at, &f);
        }
        views.drawn();
    }
    driver.release();
    drain(&views);
    let reached = order.lock().expect("the order").contains(&"steps");
    reached
}

#[test]
fn a_query_whose_view_is_no_longer_drawn_is_dropped_unasked() {
    assert!(!steps_reached(false), "the steps no view draws were asked");
    // Control: drawn, they are asked.
    assert!(steps_reached(true), "the steps drawn were never asked");
}

#[test]
fn a_command_made_from_a_view_shown_an_answer_from_before_an_edit_is_stale() {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    let mut c = driver.cached(probe);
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
    driver.hold();
    command(&mut c, &views, None, an_edit()).expect("applied");
    views.frame();
    let (s, of) = steps(&c);
    assert!(s.is_ok(), "{s:?}");
    assert_eq!(
        before, of,
        "the steps answered at once: nothing from before is shown"
    );
    let now = c.revision();
    driver.release();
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
    let (probe, driver) = Driver::new(Fake::tiny(), delay);
    let mut c = driver.cached(probe);
    let views = c.views();
    let (_, f) = subject();
    let ask = |c: &Cached| {
        let at = c.revision();
        views.begin(Tab::Steps.id());
        let (s, of) = answered(at, || c.steps(at, &f));
        let updating = views.end(Tab::Steps.id());
        s.is_ok() && of == at && updating.is_none()
    };
    until_fresh(&views, || ask(&c));
    command(&mut c, &views, Some(Tab::Steps), an_edit()).expect("applied");
    views.frame();
    driver.hold();
    let fresh = std::thread::scope(|scope| {
        // Release only after the second request reaches the backend. Without the cheap wait,
        // the frame returns its older answer before the worker can acquire the slot.
        scope.spawn(|| {
            driver.wait_started("steps", 2);
            driver.step();
        });
        ask(&c)
    });
    assert_eq!(views.updating(Tab::Steps.id()).is_some(), !fresh);
    views.drawn();
    driver.release();
    drain(&views);
    fresh
}

#[test]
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
