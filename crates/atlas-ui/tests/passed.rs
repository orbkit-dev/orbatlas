//! ATL-25: a function passed by its address in the C is followed, named and shown as a call is,
//! over atlas-fake's recording of atlas-app over tiny.c (recordings/tiny.json), by accessibility
//! label: tiny's sceTinyPassesFunction gives its hidden tiny_passed (fn_<addr>) to tiny_runs,
//! `fn_ae0(fn_ac0,param_2)`. Its token's menu offers Follow it, Name it and Copy; Follow lands on
//! it and Back returns; a rest on it shows the call card marked passed, not called here. Every
//! check is paired with a control: the same address stored where decomp prints it as a number is a
//! constant, a plain variable has no Follow, and the card of the call on the same line is not
//! marked.

mod support;

use atlas_api::{FunctionC, FunctionId, Subject, TokenAt};
use atlas_fake::Fake;
use atlas_ui::views::code::PASSED;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, shot};

const SIZE: (f32, f32) = (1440.0, 1200.0);

/// sceTinyPassesFunction's C, as recorded.
fn passes() -> FunctionC {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == "sceTinyPassesFunction")
        .cloned()
        .expect("tiny's recording has sceTinyPassesFunction's C")
}

/// The first token of the C whose subject `pick` takes, and its text and subject.
fn token(c: &FunctionC, pick: impl Fn(&FunctionC, usize, &Subject) -> bool) -> (TokenAt, String) {
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens.iter().enumerate().find_map(|(j, t)| {
                t.subject.as_ref().filter(|s| pick(c, i, s)).map(|_| {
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
        .expect("a token")
}

/// Whether `s` is a call of line `line` that is passed (`passed`) or called.
fn call(passed: bool) -> impl Fn(&FunctionC, usize, &Subject) -> bool {
    move |c, line, s| match s {
        Subject::Call { call } => c.lines[line].calls[*call].passed == passed,
        _ => false,
    }
}

fn open() -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(passes().function);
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

/// The pointer rested on the first token labelled `label`, past the delay.
fn rest_on(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .hover();
    h.run_steps(31);
}

/// The passed function's menu offers Follow it, Name it and Copy; Follow lands on it, and Back
/// returns. The control: a plain variable of the same C has no Follow.
#[test]
fn a_passed_function_is_followed_and_back_returns() {
    let c = passes();
    let (at, text) = token(&c, call(true));
    let Some(Subject::Call { call: k }) = &c.lines[at.line].tokens[at.token].subject else {
        unreachable!()
    };
    let target: FunctionId = c.lines[at.line].calls[*k]
        .target
        .clone()
        .expect("the passed function's place");
    assert!(target.function.starts_with("fn_"), "{target:?}");
    // The control: the same address stored where decomp prints it as a number, `*param_1 =
    // 0xac0`, is a constant; it is decided by decomp's op, not by a value that matches.
    let number = format!("0x{}", &target.function["fn_".len()..]);
    let stored = c
        .lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| t.text == number)
        .expect("the address stored as a number");
    assert_eq!(
        (atlas_api::TokenKind::Constant, None),
        (stored.kind, stored.subject.clone())
    );
    let mut h = open();
    menu_of(&mut h, at);
    for item in ["Follow it", "Name…", "Copy the name"] {
        assert!(
            h.query_all_by_role_and_label(Role::Button, item)
                .next()
                .is_some(),
            "{text}: no {item}"
        );
    }
    shot(&mut h, "passed-menu");
    button(&mut h, "Follow it");
    // ATL-55.7: the code shows it; the step stays on the function worked on.
    assert_eq!(Some(target.clone()), h.state().code.followed);
    assert_eq!(Some(c.function.clone()), h.state().sel.function);
    assert!(
        has(&h, &target.function),
        "{} is not drawn",
        target.function
    );
    button(&mut h, atlas_ui::views::code::BACK);
    assert_eq!(None, h.state().code.followed);
    assert!(h.state().code.back.is_empty());

    // The control: a local of the same C, whose menu has no Follow.
    let (local, name) = token(&c, |_, _, s| matches!(s, Subject::Local { .. }));
    let mut h = open();
    menu_of(&mut h, local);
    assert!(
        h.query_all_by_role_and_label(Role::Button, "Follow it")
            .next()
            .is_none(),
        "{name} offers Follow"
    );
}

/// A rest on the passed function shows its call card marked passed, not called here. The
/// control: a rest on the call on the same line shows its card unmarked.
#[test]
fn a_rest_on_a_passed_function_shows_its_card_marked_passed() {
    let c = passes();
    let (_, passed) = token(&c, call(true));
    let (_, called) = token(&c, call(false));
    let mut h = open();
    assert!(!has(&h, PASSED), "control: before the rest, no card");
    rest_on(&mut h, &passed);
    assert!(h.state().code.card_open(), "no card opened");
    assert!(has(&h, PASSED), "{passed}'s card is not marked");
    shot(&mut h, "passed-card");

    let mut h = open();
    rest_on(&mut h, &called);
    assert!(h.state().code.card_open(), "no card opened");
    assert!(!has(&h, PASSED), "{called}'s card is marked passed");
}
