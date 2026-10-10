//! ATL-21: an action clicked while its answer is Loading is not lost, over a slow project (ATL-13's
//! worker, every query answered after 400 ms). A token action (Customize variable, Name it) clicked
//! before its form answers is queued and opens once it does; the queue is dropped when the
//! selection moves. The make-set dialog waits for the family before Make, so the edit never goes
//! out without the family's source. Every check with its control: without the queue nothing
//! opens, and Make enabled early sends an edit with no source, which the fake refuses.

mod support;

use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;

use atlas_api::{Atlas, FunctionId, Subject};
use atlas_fake::Fake;
use atlas_ui::views::constants::MY_OWN;
use atlas_ui::views::family_panel::{FROM_FREEBSD, READING, USE_IT};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::probe::Probe;
use support::{harness_sized, has, right_click};

const SLOW: Duration = Duration::from_millis(400);

struct Slow {
    h: Harness<'static, AtlasUi>,
    asked: Arc<AtomicUsize>,
}

/// `fake` behind the probe, asked on the worker, `tabs` shown, `first` selected; `queue` off for
/// a control.
fn slow(fake: Fake, tabs: Option<Vec<Tab>>, first: FunctionId, queue: bool) -> Slow {
    let (probe, asked) = Probe::new(fake, SLOW);
    let mut app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    // The code as the material, whatever the step (ATL-55.8).
    app.show_tab(Tab::Code);
    for t in tabs.iter().flatten().rev() {
        app.show_tab(*t);
    }
    app.sel.function = Some(first);
    app.code.queue = queue;
    let mut s = Slow {
        h: harness_sized(app, (1440.0, 1200.0)),
        asked,
    };
    s.quiet();
    s
}

impl Slow {
    fn quiet(&mut self) {
        support::probe::quiet(&mut self.h, &self.asked, SLOW);
    }

    /// A control's wait: its Loading… may stay.
    fn settle(&mut self) {
        support::probe::settle(&mut self.h, &self.asked, SLOW);
    }

    fn has_button(&self, label: &str) -> bool {
        self.h
            .query_all_by_role_and_label(Role::Button, label)
            .next()
            .is_some()
    }

    fn button(&mut self, label: &str) {
        self.h
            .query_all_by_role_and_label(Role::Button, label)
            .next()
            .unwrap_or_else(|| panic!("no button {label:?}"))
            .click();
        // The frame that reads the click, and the one after it.
        self.h.run_steps(2);
    }

    /// An option of a panel, picked.
    fn pick(&mut self, label: &str) {
        self.h
            .query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("no option {label:?}"))
            .click();
        self.h.run_steps(2);
    }

    /// The token's menu, opened and waited for.
    fn menu(&mut self, token: &str) {
        right_click(&mut self.h, token);
        self.quiet();
    }
}

/// The function of the spike's first Customize form, and the text of a token of its local.
fn customizable() -> (FunctionId, String) {
    let fake = support::fake();
    let form = fake.recording().forms.first().cloned().expect("a form");
    let f = form.local.function.clone();
    let c = fake.function_c(fake.revision(), &f).expect("the C");
    let text = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(&t.subject, Some(Subject::Local { storage }) if *storage == form.local.storage))
        .map(|t| t.text.clone())
        .expect("a token of the local");
    (f, text)
}

const CUSTOMIZE: &str = "Rename or retype…";

#[test]
fn customize_variable_clicked_while_its_form_is_loading_opens_once_it_answers() {
    let (f, local) = customizable();
    let mut s = slow(support::fake(), None, f.clone(), true);
    s.menu(&local);
    s.button(CUSTOMIZE);
    // Control: the form was Loading when it was clicked, so the click was queued.
    assert!(
        !s.h.state().code.customize_open(),
        "the form answered at once"
    );
    assert_eq!(s.h.state().code.queued(), 1);
    s.quiet();
    assert!(s.h.state().code.customize_open(), "the click was lost");
    assert_eq!(s.h.state().code.queued(), 0);
    assert!(!has(&s.h, "Loading…"), "the status still says Loading");

    // Control: without the queue the same click opens nothing.
    let mut s = slow(support::fake(), None, f, false);
    s.menu(&local);
    s.button(CUSTOMIZE);
    s.settle();
    assert!(!s.h.state().code.customize_open());
    assert_eq!(s.h.state().code.queued(), 0);
    assert!(has(&s.h, "Loading…"), "the lost click still says Loading");
}

#[test]
fn a_queued_action_is_dropped_when_the_selection_moves() {
    let (f, local) = customizable();
    let mut s = slow(support::fake(), None, f, true);
    s.menu(&local);
    s.button(CUSTOMIZE);
    assert_eq!(s.h.state().code.queued(), 1, "nothing was queued");
    // Another token selected before the form answers.
    let token = s.h.state().sel.token.clone().expect("the token");
    s.h.state_mut().sel.token = Some(atlas_api::TokenAt {
        token: token.token + 1,
        ..token
    });
    s.quiet();
    assert!(
        !s.h.state().code.customize_open(),
        "it opened for a token left"
    );
    assert_eq!(s.h.state().code.queued(), 0);
    assert!(
        !has(&s.h, "Loading…"),
        "a dropped action still says Loading"
    );
}

/// tiny's fnBumps, whose C reads gTinyCounter, an object tiny exports (by its NID).
fn bumps() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "-rgrC7sMLYM".into(),
    }
}
const OBJECT: &str = "NssxzaJ25go";

#[test]
fn name_it_clicked_while_its_proposal_is_loading_opens_once_it_answers() {
    let mut s = slow(Fake::tiny(), None, bumps(), true);
    s.menu(OBJECT);
    s.button("Name…");
    // Control: the proposal was Loading when it was clicked.
    assert!(
        !s.h.state().code.customize_open(),
        "the proposal answered at once"
    );
    s.quiet();
    assert!(s.h.state().code.customize_open(), "the click was lost");

    // Control: without the queue nothing opens.
    let mut s = slow(Fake::tiny(), None, bumps(), false);
    s.menu(OBJECT);
    s.button("Name…");
    s.settle();
    assert!(!s.h.state().code.customize_open());
}

const CLOCK: &str = "clock_gettime · argument 1";
const MAKE_AND_BIND: &str = USE_IT;

/// The family panel opened on FreeBSD's header for clock_gettime's argument over a slow
/// project, another header picked whose family has not answered yet; `early` for the control.
fn make_set(early: bool) -> Slow {
    let fake = Fake::tiny();
    let first = fake.recording().arg_values[0].function.clone();
    let mut s = slow(fake, Some(vec![Tab::Constants]), first, true);
    s.h.state_mut().constants.early = early;
    s.h.state_mut().queue.turn(true);
    for _ in 0..400 {
        if s.has_button(CLOCK) {
            break;
        }
        s.h.run_steps(1);
    }
    s.button(CLOCK);
    // The card offers the panel once the argument's details answer, FreeBSD's proposed family
    // read with them.
    for _ in 0..400 {
        if s.has_button(MY_OWN) {
            break;
        }
        s.h.run_steps(1);
    }
    s.button(MY_OWN);
    s.button("From a FreeBSD header");
    s.quiet();
    assert!(has(&s.h, FROM_FREEBSD), "no panel");
    // Another header picked: its family is asked now.
    s.pick(OTHER_HEADER);
    s
}

const OTHER_HEADER: &str = "include/time.h · CLOCK_*";
const PROPOSED_HEADER: &str = "sys/sys/time.h · CLOCK_*";

#[test]
fn make_waits_for_the_family_and_the_edit_carries_its_source() {
    let mut s = make_set(false);
    // Control: the family is Loading once the header is picked, and Use it says why it waits.
    assert!(has(&s.h, READING), "the family answered at once");
    let before = s.h.state().atlas.revision();
    s.button(MAKE_AND_BIND);
    s.quiet();
    assert_eq!(
        s.h.state().atlas.revision(),
        before,
        "a disabled Make was sent"
    );
    assert!(has(&s.h, FROM_FREEBSD));
    assert!(!has(&s.h, READING));
    // The header proposed again, its family read: Use it carries its first #define.
    s.pick(PROPOSED_HEADER);
    s.quiet();
    s.button(MAKE_AND_BIND);
    s.quiet();
    assert_eq!(s.h.state().atlas.revision().0, before.0 + 1, "not made");
    assert!(!has(&s.h, FROM_FREEBSD), "the panel stays open");
}

#[test]
fn make_enabled_early_sends_an_edit_without_the_source_which_is_refused() {
    let mut s = make_set(true);
    assert!(has(&s.h, READING));
    let before = s.h.state().atlas.revision();
    s.button(MAKE_AND_BIND);
    s.quiet();
    // The edit went out with no source: no answer is recorded for it, so it is refused.
    assert_eq!(s.h.state().atlas.revision(), before);
    assert!(has(&s.h, FROM_FREEBSD));
    assert!(
        s.h.query_all_by_label_contains("was not recorded")
            .next()
            .is_some(),
        "the edit without a source was not refused"
    );
}

/// ATL-49: Split… clicked while the local's split answer is Loading is queued and the window opens
/// once it answers. The control: without the queue the same click opens nothing.
#[test]
fn split_clicked_while_its_answer_is_loading_opens_once_it_answers() {
    let fake = Fake::tiny();
    let (local, p) = fake
        .recording()
        .code_views
        .split_panels
        .iter()
        .find_map(|(l, p)| p.as_ref().ok().map(|p| (l.clone(), p.clone())))
        .expect("a recorded split");
    let c = fake
        .function_c(fake.revision(), &local.function)
        .expect("C");
    let text = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(
            |t| matches!(&t.subject, Some(Subject::Local { storage }) if *storage == local.storage),
        )
        .map(|t| t.text.clone())
        .expect("a token of the local");
    let title = format!("Split {}", p.variable);
    for queue in [true, false] {
        let mut s = slow(Fake::tiny(), None, local.function.clone(), queue);
        s.menu(&text);
        s.button("Split…");
        assert!(
            s.h.state().code.split.is_none(),
            "the answer was there at once"
        );
        if queue {
            assert_eq!(s.h.state().code.queued(), 1);
            s.quiet();
            assert!(has(&s.h, &title), "the click was lost");
            assert_eq!(s.h.state().code.queued(), 0);
        } else {
            // The control.
            s.settle();
            assert!(s.h.state().code.split.is_none());
            assert!(!has(&s.h, &title));
        }
    }
}
