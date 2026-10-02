//! ATL-19: a view that follows the selection over a slow project (ATL-13's worker, every query
//! answered after 400 ms, so its first answer is Loading) records what it followed only once that
//! answer is in, and asks again meanwhile: picking another function ends on its page. The manual
//! view and FreeBSD's page view, the constants view's draft for the set picked and the source
//! form's first answer. Every check with its control: the old order (recorded before the answer)
//! leaves the view on the old page, and the moment after a pick the answer was still Loading.

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use atlas_api::{FunctionId, PageId};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_dock::{DockState, NodeIndex};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::probe::Probe;
use support::{harness_sized, has};

const SLOW: Duration = Duration::from_millis(400);

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn tiny_fn(nid: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: nid.into(),
    }
}

/// sceTinyTakesPath: a manual page and a FreeBSD page.
fn takes_path() -> FunctionId {
    tiny_fn("MJ0kZzetO8g")
}

/// sceTinyTakesMode: a manual page, no FreeBSD page.
fn takes_mode() -> FunctionId {
    tiny_fn("Zvyo9tPRsR8")
}

/// A function of tiny.c with neither page.
fn no_pages() -> FunctionId {
    tiny_fn("1ZoQ5gVVHjk")
}

fn page(name: &str, section: &str) -> PageId {
    PageId {
        name: name.into(),
        section: section.into(),
    }
}

struct Slow {
    h: Harness<'static, AtlasUi>,
    asked: Arc<AtomicUsize>,
}

/// `fake` behind the probe, asked on the worker, `dock` shown, `first` selected.
fn slow(fake: Fake, dock: DockState<Tab>, first: FunctionId, record_first: bool) -> Slow {
    let (probe, asked) = Probe::new(fake, SLOW);
    let mut app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    app.dock = dock;
    app.sel.function = Some(first);
    app.manual.record_first = record_first;
    app.freebsd.record_first = record_first;
    let mut s = Slow {
        h: harness_sized(app, (1440.0, 2200.0)),
        asked,
    };
    s.quiet();
    s
}

impl Slow {
    /// Frames until nothing shows Loading and nothing reached the project for three delays.
    fn quiet(&mut self) {
        let start = Instant::now();
        let mut last = (self.asked.load(Ordering::SeqCst), Instant::now());
        while start.elapsed() < Duration::from_secs(90) {
            self.h.run_steps(1);
            std::thread::sleep(Duration::from_millis(20));
            let now = self.asked.load(Ordering::SeqCst);
            if now != last.0 {
                last = (now, Instant::now());
            } else if last.1.elapsed() > SLOW * 3 && !has(&self.h, "Loading…") {
                return;
            }
        }
        panic!("still asking after 90 s");
    }

    fn pick(&mut self, f: FunctionId) {
        self.h.state_mut().sel.function = Some(f);
        self.h.run_steps(1);
    }

    fn button(&mut self, label: &str) {
        self.h
            .query_all_by_role_and_label(Role::Button, label)
            .next()
            .unwrap_or_else(|| panic!("no button {label:?}"))
            .click();
        // The frame that reads the click, and the one that asks for what it picked.
        self.h.run_steps(2);
    }
}

fn one(tab: Tab) -> DockState<Tab> {
    DockState::new(vec![tab])
}

#[test]
fn the_manual_view_ends_on_the_page_of_the_function_picked_over_a_slow_project() {
    let mut s = slow(Fake::tiny(), one(Tab::Manual), takes_mode(), false);
    assert_eq!(s.h.state().manual.page, page("sceTinyTakesMode", "3"));
    s.pick(takes_path());
    // Control: the pick's pages are Loading the frame after it.
    assert_eq!(s.h.state().manual.page, page("sceTinyTakesMode", "3"));
    s.quiet();
    assert_eq!(s.h.state().manual.page, page("sceTinyTakesPath", "3"));
    assert!(has(&s.h, "sceTinyTakesPath(3)"));

    // Control: the old order, the function recorded before its pages answer, never moves.
    let mut s = slow(Fake::tiny(), one(Tab::Manual), takes_mode(), true);
    let before = s.h.state().manual.page.clone();
    assert_eq!(before, page("unlink", "2"), "the first pick moved it");
    s.pick(takes_path());
    s.quiet();
    assert_eq!(s.h.state().manual.page, before);
}

#[test]
fn freebsd_s_page_view_ends_on_the_page_of_the_function_picked_over_a_slow_project() {
    let mut s = slow(Fake::tiny(), one(Tab::Freebsd), no_pages(), false);
    assert!(has(&s.h, "no FreeBSD page is matched for this function"));
    s.pick(takes_path());
    // Control: the pick's pages are Loading the frame after it.
    assert_eq!(s.h.state().freebsd.page, page("unlink", "2"));
    s.quiet();
    assert_eq!(s.h.state().freebsd.page, page("sceTinyTakesPath", "2"));
    assert!(!has(&s.h, "no FreeBSD page is matched for this function"));

    // Control: the old order leaves it on the page it showed, saying nothing.
    let mut s = slow(Fake::tiny(), one(Tab::Freebsd), no_pages(), true);
    assert!(!has(&s.h, "no FreeBSD page is matched for this function"));
    s.pick(takes_path());
    s.quiet();
    assert_eq!(s.h.state().freebsd.page, page("unlink", "2"));
}

fn prefix(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.query_all_by_role_and_label(Role::TextInput, "prefix")
        .next()
        .and_then(|n| n.value())
}

#[test]
fn the_constants_view_s_draft_is_made_from_the_set_picked_once_it_answers() {
    let mut s = slow(Fake::tiny(), one(Tab::Constants), takes_mode(), false);
    s.button("clockid");
    // Control: the set picked is Loading the frame after the pick.
    assert!(has(&s.h, "Loading…"), "the set answered at once");
    s.quiet();
    s.h.query_all_by_label("values")
        .next()
        .expect("the values step")
        .click();
    s.h.run_steps(3);
    // The family the set's values came from, as the draft took it from the set.
    assert_eq!(prefix(&s.h).as_deref(), Some("CLOCK_"));
    // Control: over a project that answers at once the same draft is made: the check reads it.
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.dock = one(Tab::Constants);
    app.sel.function = Some(takes_mode());
    let mut h = harness_sized(app, (1440.0, 2200.0));
    h.query_all_by_role_and_label(Role::Button, "clockid")
        .next()
        .expect("the set's row")
        .click();
    h.run_steps(3);
    h.query_all_by_label("values")
        .next()
        .expect("values")
        .click();
    h.run_steps(3);
    assert_eq!(prefix(&h).as_deref(), Some("CLOCK_"));
}

fn rename() -> FunctionId {
    FunctionId {
        library: "libkernel".into(),
        function: "52NcYU9+lEo".into(),
    }
}

#[test]
fn the_source_form_s_first_answer_chooses_the_source_reused_over_a_slow_project() {
    let mut dock = DockState::new(vec![Tab::Steps]);
    dock.main_surface_mut()
        .split_left(NodeIndex::root(), 0.26, vec![Tab::Functions]);
    let fake = Fake::load_spike().unwrap_or_else(|e| panic!("{e}"));
    let mut s = slow(fake, dock, rename(), false);
    s.h.query_all_by_label("step doc")
        .next()
        .expect("the doc step")
        .click();
    s.h.run_steps(1);
    s.quiet();
    s.button("Fill in");
    s.quiet();
    s.button("change doc");
    // Control: the form is Loading the frame after it opens.
    assert!(has(&s.h, "Loading…"), "the form answered at once");
    s.quiet();
    assert!(has(&s.h, "How do you know?"));
    assert!(
        has(&s.h, "✓ cites FreeBSD 11 syscalls.master:270"),
        "the source reused is not chosen once the form answers"
    );
}
