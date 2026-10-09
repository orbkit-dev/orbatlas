//! ATL-47: a line of the C with a brace selected shows its match, over atlas-fake's recording of
//! atlas-app over tiny.c (recordings/tiny.json), by accessibility label: an if block's `{` and `}`
//! match; a brace in a string literal or a comment matches nothing (a recording built from tiny's
//! with one of each); a line with no brace shows nothing; a match scrolled away is named in the
//! gutter and a click scrolls to it. Every check is paired with a control.

mod support;

use atlas_api::{FunctionId, Token, TokenAt, TokenKind, View};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, shot};

fn of(r: &Recording, name: &str) -> FunctionId {
    r.c.iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .unwrap_or_else(|| panic!("tiny's recording has {name}'s C"))
}

fn open(fake: Fake, name: &str, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let f = of(fake.recording(), name);
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f);
    let mut h = harness_sized(app, size);
    h.run_steps(3);
    h
}

/// Token `token` of line `line` of the C shown selected, as a click or an arrow selects it.
fn select(h: &mut Harness<'_, AtlasUi>, line: usize, token: usize) {
    let function = h.state().sel.function.clone().expect("a function");
    h.state_mut().sel.token = Some(TokenAt {
        function,
        line,
        token,
    });
    h.run_steps(3);
}

/// The line the selected line's brace matches, where it has one.
fn matched(h: &Harness<'_, AtlasUi>) -> Option<usize> {
    let app = h.state();
    app.code.brace(&app.sel).map(|m| m.there.line)
}

/// tiny's fn_600:
///  2 `{`, 8 `  if (-1 < param_1) {`, 9 `    iVar1 = param_1;`, 10 `  }`, 12 `}`.
const TALL: (f32, f32) = (1440.0, 1200.0);

/// A click on the if selects its line: its `{` matches line 10's `}` and the `}` the `{`; the
/// function's own braces match each other. The controls: a line with no brace matches nothing, nor
/// does the listing.
#[test]
fn an_if_blocks_braces_match() {
    let mut h = open(Fake::tiny(), "fn_600", TALL);
    h.query_all_by_label("if")
        .next()
        .expect("fn_600's if is drawn")
        .click();
    h.run_steps(3);
    assert_eq!(Some(8), h.state().sel.token.as_ref().map(|t| t.line));
    assert_eq!(Some(10), matched(&h), "the if's brace closes on line 10");
    shot(&mut h, "brace-if");
    select(&mut h, 10, 1);
    assert_eq!(
        Some(8),
        matched(&h),
        "and its closing brace opens on line 8"
    );
    select(&mut h, 2, 0);
    assert_eq!(Some(12), matched(&h));
    // The `{` says where it closes (board `CodePanel`).
    assert!(has(&h, "closes on line 13"));

    // The controls: no brace on line 9, nothing; the listing has no braces to match.
    select(&mut h, 9, 1);
    assert_eq!(None, matched(&h));
    select(&mut h, 8, 1);
    h.state_mut().code.view = View::Listing;
    h.run_steps(3);
    assert_eq!(None, matched(&h));
}

/// tiny's recording with fn_600 given `/* } */` after line 4's tokens and `"{"` after line 9's,
/// each as `kind`: a comment and a string as the C draws them, or syntax for the control.
fn with_literals(kind: Option<TokenKind>) -> Fake {
    let mut r = Fake::tiny().recording().clone();
    let c = r.c.iter_mut().find(|c| c.name == "fn_600").expect("fn_600");
    let tok = |text: &str, k: TokenKind| Token {
        text: text.into(),
        kind: kind.unwrap_or(k),
        said: None,
        subject: None,
        value: None,
    };
    c.lines[4].tokens.push(tok("/* } */", TokenKind::Comment));
    c.lines[9].tokens.push(tok("\"{\"", TokenKind::Constant));
    Fake::new(r)
}

/// A brace in a comment or a string literal matches nothing and is nothing's match: the function's
/// `{` still matches its last line. The control: the same braces drawn as syntax would match.
#[test]
fn a_brace_in_a_string_or_comment_is_not_matched() {
    let mut h = open(with_literals(None), "fn_600", TALL);
    assert!(has(&h, "/* } */"));
    select(&mut h, 4, 1);
    assert_eq!(None, matched(&h), "the comment's brace");
    select(&mut h, 9, 7);
    assert_eq!(None, matched(&h), "the string's brace");
    select(&mut h, 2, 0);
    assert_eq!(Some(12), matched(&h));
    select(&mut h, 8, 1);
    assert_eq!(Some(10), matched(&h));

    let mut h = open(with_literals(Some(TokenKind::Syntax)), "fn_600", TALL);
    select(&mut h, 2, 0);
    assert_eq!(
        Some(4),
        matched(&h),
        "counted, the comment's brace closes it"
    );
    select(&mut h, 9, 7);
    assert_eq!(
        Some(10),
        matched(&h),
        "counted, the string's brace takes the if's close"
    );
}

/// fn_ba0's `{` (line 3) closes on line 42, out of a short view: beside the brace a tag says
/// "closes on line 43" (board `CodePanel`) and a click scrolls to it, the closing brace then in
/// view; on the `}` the tag says where it opens. The control: a line with no brace has no tag.
#[test]
fn a_match_out_of_view_is_named_and_a_click_jumps_to_it() {
    let hint = "closes on line 43";
    let mut h = open(Fake::tiny(), "fn_ba0", (1440.0, 760.0));
    select(&mut h, 3, 0);
    assert_eq!(Some(42), matched(&h));
    assert!(has(&h, hint), "the match is named");
    // The `}` is out of view: its line's number is not drawn.
    assert!(
        !h.query_all_by_label("}").any(|_| true),
        "the close is in view"
    );
    shot(&mut h, "brace-hint");
    h.query_all_by_label(hint).next().expect("the hint").click();
    h.run_steps(4);
    assert!(
        h.query_all_by_label("}").any(|_| true),
        "the match is not in view"
    );
    assert_eq!(Some(42), matched(&h), "the selection is kept");
    select(&mut h, 42, 0);
    assert!(has(&h, "opens on line 4"), "the close says where it opens");

    // The control: no brace on the line, no tag.
    let mut h = open(Fake::tiny(), "fn_ba0", (1440.0, 2000.0));
    select(&mut h, 3, 0);
    assert!(has(&h, hint));
    select(&mut h, 5, 0);
    assert_eq!(None, matched(&h));
    assert!(!h.query_all_by_label_contains("on line ").any(|_| true));
}
