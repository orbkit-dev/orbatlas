//! A person's note on a function (`Edit::Note`), over tiny's recording: written at the foot of the
//! steps as one edit and taken back by one Undo; marked on the function's queue row, its first line
//! on the mark's hover; listed with every other in the palette's "Functions with a note", ready
//! ones included, each opening its function. Every check with its control: a function without a
//! note carries no mark and is not listed.

mod support;

use atlas_api::{Command, Edit, FunctionId};
use atlas_fake::{typed, Fake};
use atlas_ui::blocks::queue::note_words;
use atlas_ui::words::notes as w;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::firmware::named;
use support::{harness_sized, has};

type H = Harness<'static, AtlasUi>;

/// Tall enough that the card, the note and the step list are drawn whole.
const TALL: (f32, f32) = (1200.0, 2000.0);

/// The note's first line, as a list shows it.
fn first_line() -> &'static str {
    typed::NOTE.lines().next().unwrap()
}

fn steps_of(f: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Steps);
    app.sel.function = Some(named(f));
    let mut h = harness_sized(app, TALL);
    h.run_steps(8);
    h
}

fn apply(h: &mut H, edit: Edit) {
    let against = h.state().atlas.revision();
    h.state_mut()
        .atlas
        .command(Command { against, edit })
        .expect("applied");
    h.run_steps(6);
}

fn note_on(f: &FunctionId) -> Edit {
    Edit::Note {
        function: f.clone(),
        text: typed::NOTE.into(),
    }
}

fn notes(h: &H) -> Vec<atlas_api::FunctionNote> {
    let a = &h.state().atlas;
    a.notes(a.revision(), None).expect("the notes")
}

#[test]
fn a_note_is_written_under_the_step_and_undone_whole() {
    let mut h = steps_of("sceTinyTakesPath");
    assert!(has(&h, w::NONE), "no note said");
    h.get_by_role_and_label(Role::Button, w::WRITE).click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::TextInput, w::FIELD).click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, w::FIELD)
        .type_text(typed::NOTE);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, w::KEEP).click();
    h.run_steps(8);
    let listed = notes(&h);
    assert_eq!(
        listed.len(),
        1,
        "{listed:?}, refused: {:?}, typed: {:?}",
        h.state().function.note_refused,
        h.state().function.note
    );
    assert_eq!(listed[0].note, typed::NOTE);
    assert_eq!(listed[0].function, named("sceTinyTakesPath"));
    assert!(has(&h, typed::NOTE), "the note is not on the page");
    assert!(has(&h, w::EDIT));
    // Control: one Undo takes it away whole, and the page says there is none.
    support::command(&mut h, "Undo the last edit");
    h.run_steps(6);
    assert!(notes(&h).is_empty());
    assert!(has(&h, w::NONE) && !has(&h, typed::NOTE));
}

#[test]
fn a_function_with_a_note_is_marked_in_the_queue() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Functions);
    let mut h = harness_sized(app, TALL);
    h.run_steps(6);
    apply(&mut h, note_on(&named("sceTinyTakesPath")));
    support::reveal(&mut h, "sceTinyTakesPath");
    let mark = note_words(first_line());
    assert_eq!(
        h.query_all_by_label(&mark).count(),
        1,
        "one row carries the mark"
    );
    // Control: Undo, and no row carries it.
    support::command(&mut h, "Undo the last edit");
    h.run_steps(6);
    assert!(!has(&h, &mark));
}

#[test]
fn every_function_with_a_note_is_listed_in_the_palette_and_opens() {
    let mut h = steps_of("sceTinyPassesSecond");
    support::command(&mut h, w::LIST);
    assert!(has(&h, w::NO_NOTES), "an empty list says so");
    h.state_mut().palette.open = false;
    h.run_steps(2);
    // sceTinyTakesPath judged ready, then noted; sceTinyTakesMode noted, not ready.
    let path = named("sceTinyTakesPath");
    apply(
        &mut h,
        Edit::Ready {
            function: path.clone(),
            ready: true,
        },
    );
    apply(&mut h, note_on(&path));
    apply(&mut h, note_on(&named("sceTinyTakesMode")));
    support::command(&mut h, w::LIST);
    let under = w::under("libSceTiny", first_line());
    let content = h.state().palette_content(&h.ctx);
    let rows: Vec<(String, Option<String>, Option<String>)> = content
        .sections
        .iter()
        .flat_map(|s| &s.rows)
        .map(|r| {
            (
                r.title.clone(),
                r.under.clone(),
                r.tag.clone().map(|(t, _)| t),
            )
        })
        .collect();
    let row =
        |name: &str, tag: &str| (name.to_string(), Some(under.clone()), Some(tag.to_string()));
    assert_eq!(
        rows,
        [
            row("sceTinyTakesPath", w::READY),
            row("sceTinyTakesMode", w::NOT_READY)
        ]
    );
    // Control: sceTinyPassesSecond, worked on and without a note, is not listed.
    assert!(!rows.iter().any(|r| r.0 == "sceTinyPassesSecond"));
    // Enter on the first row opens it.
    h.state_mut().palette.row = 0;
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(8);
    assert_eq!(h.state().sel.function, Some(path));
    assert!(has(&h, typed::NOTE), "the function opened shows its note");
}
