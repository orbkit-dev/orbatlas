//! ATL-55.5: the shell over atlas-fake, by accessibility label (docs/ui/redesign.md 4). The queue
//! folds to its rail while a function is worked on, opens by its round button and by Ctrl+L (the
//! platform's Cmd+L), and by itself once the function is ready; while it is open the evidence is
//! not drawn. A panel that edits floats in its window over the columns, which stay as they were
//! (owner, 2026-10-15). Each
//! workspace of the top bar opens in its columns, and the bar says what is looked at and what is
//! unsaved. Every check is paired with a control.

mod support;

use atlas_api::{Command, Edit, FunctionId};
use atlas_fake::Fake;
use atlas_ui::blocks::shell::{hide_label, show_label, unsaved_words, SAVE};
use atlas_ui::workspace::Workspace;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has};

type H = Harness<'static, AtlasUi>;

const LIST: &str = "function list";

/// sceTinyTakesPath: your move, and its Ready is recorded as accepted.
fn takes_path() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "MJ0kZzetO8g".into(),
    }
}

/// The window over tiny, sceTinyTakesPath worked on.
fn window() -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    // The code as the material whatever the step (ATL-55.8: a documentation step's is the
    // manual page).
    app.show_tab(Tab::Code);
    app.sel.function = Some(takes_path());
    let mut h = harness_of(app);
    h.run_steps(3);
    h
}

/// The text of the first local the selected function's C draws.
fn first_local(h: &H) -> String {
    let app = h.state();
    let f = app.sel.function.clone().expect("a function");
    let c = app
        .atlas
        .function_c(app.atlas.revision(), &f)
        .expect("the C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(t.subject, Some(atlas_api::Subject::Local { .. })))
        .map(|t| t.text.clone())
        .expect("a local")
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn has_button(h: &H, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

/// The list drawn, and the evidence drawn: never both.
fn drawn(h: &H) -> (bool, bool) {
    let s = h.state();
    (
        s.tab_rect(Tab::Functions).is_some(),
        s.tab_rect(Tab::Evidence).is_some(),
    )
}

#[test]
fn the_queue_folds_to_its_rail_and_opens_by_its_button_and_by_cmd_l() {
    let mut h = window();
    // Worked on: the rail, with the scope and the person's moves, and the evidence beside.
    assert!(!h.state().queue.open);
    assert_eq!(drawn(&h), (false, true));
    assert!(has_button(&h, &show_label(LIST)));
    // ATL-55.6: the functions the queue lists as the person's move (tiny's tally counts its
    // structures too).
    assert!(has(&h, "libSceTiny · 5 your move"), "no rail text");
    let rail = h
        .get_by_role_and_label(Role::Button, &show_label(LIST))
        .rect();
    let code = h.state().tab_rect(Tab::Code).expect("the C");
    assert!(rail.right() < code.left() && code.left() < 80.0, "no rail");
    button(&mut h, &show_label(LIST));
    assert!(h.state().queue.open);
    assert_eq!(
        drawn(&h),
        (true, false),
        "the queue and the evidence together"
    );
    let list = h.state().tab_rect(Tab::Functions).expect("the list");
    assert!(list.width() > 200.0, "the queue is not open: {list:?}");
    button(&mut h, &hide_label(LIST));
    assert!(!h.state().queue.open);
    assert_eq!(drawn(&h), (false, true));
    // Cmd+L, the key map's, turns it both ways.
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(3);
    assert_eq!(drawn(&h), (true, false));
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(3);
    assert_eq!(drawn(&h), (false, true));
    // Control: Project lists nothing, so it has no rail and the key turns nothing.
    button(&mut h, "Project");
    assert!(!has_button(&h, &show_label(LIST)));
    assert!(!has_button(&h, &hide_label(LIST)));
    let open = h.state().queue.open;
    h.key_press_modifiers(Modifiers::COMMAND, Key::L);
    h.run_steps(3);
    assert_eq!(h.state().queue.open, open);
    assert!(h.state().tab_rect(Tab::Functions).is_none());
}

#[test]
fn the_queue_opens_by_itself_when_the_function_becomes_ready() {
    let mut h = window();
    assert!(!h.state().queue.open);
    let ready = |h: &mut H, f: FunctionId| {
        let against = h.state().atlas.revision();
        let _ = h.state_mut().atlas.command(Command {
            against,
            edit: Edit::Ready {
                function: f,
                ready: true,
            },
        });
        h.run_steps(4);
    };
    ready(&mut h, takes_path());
    assert!(h.state().queue.open, "ready did not open the queue");
    assert_eq!(drawn(&h), (true, false));
    // Folded by hand while it is ready, it stays folded.
    button(&mut h, &hide_label(LIST));
    h.run_steps(3);
    assert!(!h.state().queue.open);
    // Control: a function whose Ready is refused (it has no name) stays worked on, folded.
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    let unnamed = FunctionId {
        library: "libSceTiny".into(),
        function: "1ZoQ5gVVHjk".into(),
    };
    app.sel.function = Some(unnamed.clone());
    let mut h = harness_of(app);
    h.run_steps(3);
    ready(&mut h, unnamed);
    assert!(!h.state().queue.open, "a refused ready opened the queue");
}

#[test]
fn a_panel_that_edits_floats_over_the_columns() {
    // The queue opened, as its button opens it: the evidence not drawn.
    let mut app = support::app();
    app.show_tab(Tab::Functions);
    let mut h = harness_of(app);
    assert!(h.state().queue.open);
    let local = first_local(&h);
    let before = h.state().tab_rect(Tab::Steps).expect("the steps");
    assert!(h.state().panel_rect().is_none());
    assert!(support::floating(&h).is_none(), "control: no window yet");
    support::right_click(&mut h, &local);
    button(&mut h, "Rename or retype…");
    h.run_steps(3);
    assert!(h.state().code.editing(), "no panel opened");
    // Owner, 2026-10-15: the panel floats in its window over the columns, which stay as they
    // were: the queue open, the steps where they were.
    assert!(
        support::in_panel(&h, &format!("Rename or retype {local}")),
        "the panel's title is not in the floating window"
    );
    assert!(h.state().queue.open, "the queue folded for the panel");
    assert_eq!(
        h.state().tab_rect(Tab::Steps),
        Some(before),
        "the columns moved for the panel"
    );
    let panel = support::panel(&h);
    let screen = h.ctx.content_rect();
    assert!(
        screen.contains_rect(panel) && panel.width() >= 260.0,
        "{panel:?} is not a panel's width inside {screen:?}"
    );
    // Its head says what it is and closes it.
    assert!(support::in_panel(&h, atlas_ui::words::FLOATING_EDIT));
    // Control: Esc puts it away, the window with it.
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(!h.state().code.editing(), "Esc left the panel");
    assert!(h.state().panel_rect().is_none());
    assert!(support::floating(&h).is_none(), "Esc left the window");
}

/// The floating window's ×: the panel closed as its Cancel closes it. The control: the panel is
/// open until it is pressed.
#[test]
fn the_floating_window_s_close_closes_the_panel() {
    let mut h = support::harness();
    let local = first_local(&h);
    support::right_click(&mut h, &local);
    button(&mut h, "Rename or retype…");
    h.run_steps(3);
    assert!(h.state().code.editing(), "control: the panel is open");
    support::panel_button(&h, atlas_ui::blocks::floating::CLOSE).click();
    h.run_steps(3);
    assert!(!h.state().code.editing(), "× left the panel open");
    assert!(support::floating(&h).is_none());
}

#[test]
fn every_workspace_opens_in_its_columns() {
    let mut h = window();
    let expect = [
        (Workspace::Structures, Tab::Structures),
        (Workspace::Constants, Tab::Constants),
        (Workspace::ModuleState, Tab::ModuleState),
        (Workspace::Project, Tab::Project),
        (Workspace::Header, Tab::Header),
        (Workspace::Review, Tab::Review),
        (Workspace::Functions, Tab::Steps),
    ];
    for (ws, tab) in expect {
        button(&mut h, ws.title());
        assert_eq!(h.state().workspace, ws);
        let at = h
            .state()
            .tab_rect(tab)
            .unwrap_or_else(|| panic!("{tab:?} is not drawn in {ws:?}"));
        assert!(at.width() > 300.0, "{tab:?} drawn {at:?}");
        // Control: the steps are Functions' alone.
        if ws != Workspace::Functions {
            assert!(
                h.state().tab_rect(Tab::Steps).is_none(),
                "{ws:?} draws the steps"
            );
        }
    }
    // Structures, Constants and Module state lay their list, subject and steps out in the
    // queue, the material and the result: the list left of the subject (ATL-55.9: the queue
    // folded while a structure is worked on, opened by its button).
    button(&mut h, "Structures");
    assert!(has(&h, "Structures"));
    button(&mut h, "Show the structure list");
    let list = h.get_by_label(atlas_ui::views::structures::SCOPE).rect();
    let subject = h.get_by_label("Layout").rect();
    assert!(list.right() < subject.left(), "{list:?}, {subject:?}");
}

#[test]
fn the_top_bar_says_what_is_looked_at_and_what_is_unsaved_and_saves() {
    let mut h = window();
    assert!(
        h.query_by_role_and_label(Role::Button, "libSceTiny · PS4 11.00")
            .is_some(),
        "no context line"
    );
    assert!(has(&h, &unsaved_words(0)));
    let against = h.state().atlas.revision();
    let _ = h.state_mut().atlas.command(Command {
        against,
        edit: Edit::Ready {
            function: takes_path(),
            ready: true,
        },
    });
    h.run_steps(4);
    let n = h
        .state()
        .atlas
        .unsaved(h.state().atlas.revision())
        .expect("unsaved")
        .edits();
    assert!(n > 0);
    assert!(has(&h, &unsaved_words(n)), "the bar does not count {n}");
    button(&mut h, SAVE);
    h.run_steps(3);
    assert!(has(&h, &unsaved_words(0)), "Save did not save");
    // Control: the words count.
    assert_eq!(unsaved_words(1), "1 unsaved edit");
    assert_eq!(unsaved_words(2), "2 unsaved edits");
}
