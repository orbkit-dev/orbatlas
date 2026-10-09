//! ATL-29: the names proposed for a global, in its Name it dialog and its token menu, over
//! atlas-fake's recording of atlas-app over tiny.c (recordings/tiny.json): sceTinyDeviceSize
//! returns tiny_device_size, so `device_size` is proposed for it, with its fact; one click on Take
//! is one edit. Every check is paired with a control: tiny_device_mode, written with a constant
//! in the init sceTinyDeviceSize runs, is offered no name and no Take.

mod support;

use atlas_api::{FunctionC, Subject, TokenAt};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, shot};

const SIZE: (f32, f32) = (1440.0, 1200.0);

fn c_named(pick: impl Fn(&FunctionC) -> bool) -> FunctionC {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| pick(c))
        .cloned()
        .expect("tiny's recording has the C")
}

/// sceTinyDeviceSize's C, and the init it passes to pthread_once.
fn device_size() -> FunctionC {
    c_named(|c| c.name == "sceTinyDeviceSize")
}

fn init() -> FunctionC {
    let target = device_size()
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("the init passed");
    c_named(|c| c.function == target)
}

/// The first global token of a line of `c` holding `text`.
fn global_on(c: &FunctionC, text: &str) -> (TokenAt, String) {
    c.lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.tokens
                .iter()
                .map(|t| t.text.as_str())
                .collect::<String>()
                .contains(text)
        })
        .find_map(|(i, l)| {
            l.tokens.iter().enumerate().find_map(|(j, t)| {
                matches!(t.subject, Some(Subject::Global { .. })).then(|| {
                    (
                        TokenAt {
                            function: c.function.clone(),
                            line: i,
                            token: j,
                        },
                        t.text.clone(),
                    )
                })
            })
        })
        .unwrap_or_else(|| panic!("no global on a line with {text:?}"))
}

fn open(c: &FunctionC) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(c.function.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

/// The token selected and its menu opened with Enter.
fn menu_of(h: &mut Harness<'_, AtlasUi>, at: TokenAt) {
    h.state_mut().sel.token = Some(at);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(h.state().code.menu_open(), "no menu");
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn has_button(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .is_some()
}

fn label_containing(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// The dialog offers `device_size` with its fact; Take is one edit and closes it. The control:
/// tiny_device_mode's dialog offers nothing to take.
#[test]
fn the_dialog_offers_a_name_from_what_the_code_does() {
    let c = device_size();
    let (at, _) = global_on(&c, "return");
    let mut h = open(&c);
    menu_of(&mut h, at);
    button(&mut h, "Name…");
    assert!(h.state().code.customize_open(), "the panel is open");
    // ATL-55.7: the proposal on green, with what it rests on (board `Global`).
    assert!(label_containing(&h, "device_size proposed"));
    assert!(label_containing(&h, "sceTinyDeviceSize returns it"));
    shot(&mut h, "global-names-dialog");
    let before = h.state().atlas.revision();
    button(&mut h, "Take device_size");
    assert!(!h.state().code.customize_open(), "the panel closed");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");

    let c = init();
    let (mode, text) = global_on(&c, "= 7");
    let mut h = open(&c);
    menu_of(&mut h, mode);
    button(&mut h, "Name…");
    assert!(h.state().code.customize_open(), "{text}: the panel is open");
    assert!(!label_containing(&h, "Take "), "{text} is offered a name");
}

/// The token's menu offers Take device_size, its detail the fact; one click is one edit. The
/// control: tiny_device_mode's menu has no Take.
#[test]
fn the_token_menu_takes_a_name_in_one_click() {
    let c = device_size();
    let (at, _) = global_on(&c, "return");
    let mut h = open(&c);
    menu_of(&mut h, at);
    // ATL-55.7: the proposal first, on green, "proposed · Enter" (board `Menus`).
    assert!(has_button(&h, "Accept device_size"));
    assert!(support::described(&h, "sceTinyDeviceSize returns it"));
    shot(&mut h, "global-names-menu");
    let before = h.state().atlas.revision();
    button(&mut h, "Accept device_size");
    assert!(!h.state().code.menu_open(), "the menu closed");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");

    let c = init();
    let (mode, text) = global_on(&c, "= 7");
    let mut h = open(&c);
    menu_of(&mut h, mode);
    assert!(
        !h.query_all_by_label_contains("Accept ").any(|_| true),
        "{text} offers a name"
    );
    assert!(has_button(&h, "Name…"));
}
