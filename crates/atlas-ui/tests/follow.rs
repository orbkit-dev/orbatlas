//! ATL-19: a view that follows the selection over a slow project (ATL-13's worker, every query
//! held by a completion gate, so its first answer is Loading) records what it followed only once that
//! answer is in, and asks again meanwhile: picking another function ends on its page. The page
//! reader in the evidence column's place, the manual page as the material (ATL-55.8), the constants
//! view's draft for the set picked and the source form's first answer. Every check with its
//! control: the old order (recorded before the answer) leaves the view on the old page, and the
//! moment after a pick the answer was still Loading.

mod support;

/// The description's own text, typed on the manual page (ATL-55.8).
const DOC_OWN: &str = "DESCRIPTION or write your own";

use atlas_api::{FunctionId, PageId};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::time::{settle, wait_for, Driver};
use support::{harness_sized, has};

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn tiny_fn(nid: &str) -> FunctionId {
    FunctionId::base("libSceTiny", nid)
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
    driver: Driver,
}

/// `fake` behind the probe, asked on the worker, `tabs` shown (the first last), `first` selected.
fn slow(fake: Fake, tabs: Vec<Tab>, first: FunctionId, record_first: bool) -> Slow {
    let (probe, driver) = Driver::new(fake, atlas_ui::cache::CHEAP * 2);
    // The WGPU harness may take longer than the query watchdog to initialize. Initial
    // answers are settled below; only selection changes need held replies.
    let mut app = driver.ui(probe);
    for t in tabs.iter().rev() {
        app.show_tab(*t);
        // The reader: FreeBSD's page read in the evidence column's place (ATL-55.8).
        if *t == Tab::Freebsd {
            app.aside = atlas_ui::workspace::Aside::Page;
        }
    }
    app.sel.function = Some(first);
    app.freebsd.record_first = record_first;
    let mut s = Slow {
        h: harness_sized(app, (1440.0, 2200.0)),
        driver,
    };
    s.quiet();
    s
}

impl Slow {
    /// Release the selected answer and draw every completed query.
    fn quiet(&mut self) {
        self.driver.release();
        settle(&mut self.h, &self.driver);
    }

    fn pick(&mut self, f: FunctionId) {
        self.driver.hold();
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

fn one(tab: Tab) -> Vec<Tab> {
    vec![tab]
}

#[test]
fn the_manual_page_ends_on_the_function_picked_over_a_slow_project() {
    let mut s = slow(Fake::tiny(), one(Tab::Manual), takes_mode(), false);
    assert!(has(&s.h, "manual page NAME"));
    let names = |h: &Harness<'_, AtlasUi>, n: &str| {
        h.query_all_by_label_contains(&format!("{n} - not described"))
            .count()
    };
    assert!(names(&s.h, "sceTinyTakesMode") > 0);
    s.pick(takes_path());
    // Control: the pick's page is Loading the frame after it: the old one is still drawn.
    assert!(names(&s.h, "sceTinyTakesPath") == 0);
    s.quiet();
    assert!(names(&s.h, "sceTinyTakesPath") > 0);
    assert_eq!(0, names(&s.h, "sceTinyTakesMode"));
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

fn drafted(h: &Harness<'_, AtlasUi>) -> bool {
    h.query_all_by_label_contains("Each row becomes a name of clockid")
        .next()
        .is_some()
}

/// ATL-55.9: a family's own values are drafted in the panel from the family picked, once it
/// answers.
#[test]
fn the_constants_view_s_draft_is_made_from_the_set_picked_once_it_answers() {
    let mut s = slow(Fake::tiny(), one(Tab::Constants), takes_mode(), false);
    s.h.state_mut().queue.turn(true);
    s.h.run_steps(2);
    s.quiet();
    s.driver.hold();
    s.button("clockid");
    // Control: the set picked is Loading the frame after the pick.
    assert!(has(&s.h, "Loading…"), "the set answered at once");
    s.quiet();
    s.button(ADD_OWN);
    s.h.run_steps(3);
    // The family the values go to, as the draft took it from the set.
    assert!(drafted(&s.h));
    // Control: over a project that answers at once the same draft is made: the check reads it.
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.show_tab(Tab::Constants);
    app.sel.function = Some(takes_mode());
    app.queue.turn(true);
    let mut h = harness_sized(app, (1440.0, 2200.0));
    h.run_steps(2);
    h.query_all_by_role_and_label(Role::Button, "clockid")
        .next()
        .expect("the set's row")
        .click();
    h.run_steps(3);
    assert!(!drafted(&h), "drafted before it was asked");
    h.query_all_by_role_and_label(Role::Button, ADD_OWN)
        .next()
        .expect("Add a value of my own…")
        .click();
    h.run_steps(3);
    assert!(drafted(&h));
}

const ADD_OWN: &str = "Add a value of my own…";

#[test]
fn the_source_form_s_first_answer_chooses_the_source_reused_over_a_slow_project() {
    let (probe, driver) = Driver::new(Fake::tiny(), atlas_ui::cache::CHEAP * 2);
    // The form is first read as the step opens, before the source panel itself is opened.
    driver.hold_query("source_form");
    let mut app = driver.ui(probe);
    app.show_tab(Tab::Functions);
    app.show_tab(Tab::Steps);
    app.sel.function = Some(takes_path());
    let mut s = Slow {
        h: harness_sized(app, (1440.0, 2200.0)),
        driver,
    };
    wait_for(|| {
        s.h.run_steps(1);
        s.h.query_all_by_label("step description").next().is_some()
    });
    s.h.query_all_by_label("step description")
        .next()
        .expect("the doc step")
        .click();
    s.h.run_steps(2);
    s.h.get_by_role_and_label(egui::accesskit::Role::TextInput, DOC_OWN)
        .click();
    s.h.run_steps(1);
    s.h.get_by_role_and_label(egui::accesskit::Role::TextInput, DOC_OWN)
        .type_text(atlas_fake::typed::DOC);
    // Control: before change, no panel is drawn (ATL-55.14).
    let opened = atlas_ui::words::opened_with(atlas_ui::words::Opened::Change);
    assert!(!has(&s.h, opened), "a panel before change");
    s.h.run_steps(2);
    s.driver.wait_started("source_form", 1);
    let atlas = &s.h.state().atlas;
    assert!(
        matches!(
            atlas.source_form(
                atlas.revision(),
                &atlas_api::FormFor::Part {
                    function: takes_path(),
                    part: "doc".into(),
                },
            ),
            Err(atlas_api::Refusal::Loading)
        ),
        "the source form answered at once"
    );
    s.quiet();
    s.button("change");
    s.quiet();
    assert!(has(&s.h, opened));
    assert!(
        has(
            &s.h,
            &atlas_ui::words::recorded(
                &support::reading_label("sceTinyTakesPath"),
                &["doc".into()]
            )
        ),
        "the source reused is not chosen once the form answers"
    );
}
