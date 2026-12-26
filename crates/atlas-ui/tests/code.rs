//! ATL-2.4: the code view over atlas-fake, by accessibility label: the C and the listing, a call
//! followed and the way back, a library nothing measures read-only, the token menu closed by a
//! scroll, Customize variable made whole (a structure of the image, the source form in the
//! dialog, the C after), one value of a merged variable, and
//! text selected across tokens and lines and copied. Every check is paired with a control.

mod support;

use atlas_api::{FunctionId, Subject, TokenAt, View};
use atlas_fake::typed;
use atlas_ui::views::code::{MenuClosing, COPY_FUNCTION, COPY_LINE};
use atlas_ui::AtlasUi;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness, has, into_view, press_at, right_click, shot};

/// The export of tiny's library nothing measures (libSceTinyUnmeasured), its code read only.
fn unmeasured() -> FunctionId {
    support::fake()
        .recording()
        .c
        .iter()
        .find(|c| c.banner.is_some() && atlas_api::CorpusImage::of(&c.function.library).is_none())
        .map(|c| c.function.clone())
        .expect("a library nothing measures recorded")
}

/// sceTinyTakesPath, which the selected function (sceTinyPassesSecond) calls.
fn takes_path() -> FunctionId {
    FunctionId::base("libSceTiny", "MJ0kZzetO8g")
}

/// The call of [`takes_path`] in the selected function's C, by its name, scrolled into view as a
/// person scrolls to it: where it lies in the C (below a summary card or not) is the recording's.
const TAKES_PATH_CALL: &str = "sceTinyTakesPath";

fn open_takes_path_menu(h: &mut Harness<'_, AtlasUi>) {
    assert!(
        into_view(h, TAKES_PATH_CALL),
        "the call of {TAKES_PATH_CALL} is never drawn whole"
    );
    right_click(h, TAKES_PATH_CALL);
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(3);
}

fn type_into(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(3);
}

/// The text ⌘C puts on the clipboard, where it puts any.
fn copy(h: &mut Harness<'_, AtlasUi>) -> Option<String> {
    h.state_mut().code.copied = None;
    h.key_press_modifiers(Modifiers::COMMAND, Key::C);
    h.run_steps(2);
    h.state().code.copied.clone()
}

/// A token of the C that is its text's only one, on a line drawn whole, and the first token of
/// the next line that is too.
fn two_lines(h: &Harness<'_, AtlasUi>) -> ((usize, usize, String), (usize, usize, String)) {
    let app = h.state();
    let f = app.sel.function.clone().expect("a function");
    let c = app
        .atlas
        .function_c(app.atlas.revision(), &f)
        .expect("the C");
    let count = |text: &str| {
        c.lines
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| t.text == text)
            .count()
    };
    let unique = |i: usize| {
        c.lines[i]
            .tokens
            .iter()
            .enumerate()
            .find(|(_, t)| {
                t.kind != atlas_api::TokenKind::Comment
                    && t.text.trim().len() > 2
                    && count(&t.text) == 1
            })
            .map(|(j, t)| (i, j, t.text.clone()))
    };
    for i in 0..20 {
        if let (Some(a), Some(b)) = (unique(i), unique(i + 1)) {
            return (a, b);
        }
    }
    panic!("no two lines with tokens of their own")
}

fn drag(h: &mut Harness<'_, AtlasUi>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    });
    h.run_steps(1);
    for k in 1..=6 {
        let p = from + (to - from) * (k as f32 / 6.0);
        h.event(Event::PointerMoved(p));
        h.run_steps(1);
    }
    h.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    });
    h.run_steps(2);
}

fn line_text(h: &Harness<'_, AtlasUi>, line: usize, from: usize, to: Option<usize>) -> String {
    let app = h.state();
    let f = app.sel.function.clone().expect("a function");
    let c = app
        .atlas
        .function_c(app.atlas.revision(), &f)
        .expect("the C");
    let t = &c.lines[line].tokens;
    let to = to.unwrap_or(t.len() - 1);
    t[from..=to].iter().map(|t| t.text.as_str()).collect()
}

#[test]
fn the_c_and_the_listing_are_two_tabs() {
    let mut h = harness();
    assert_eq!(h.state().code.view, View::C);
    let mnemonic = {
        let app = h.state();
        let f = app.sel.function.clone().expect("a function");
        let l = app
            .atlas
            .listing(app.atlas.revision(), &f)
            .expect("the listing");
        l.lines
            .iter()
            .flat_map(|l| &l.line.tokens)
            .find(|t| t.kind == atlas_api::TokenKind::Keyword && t.text == "push")
            .map(|t| t.text.clone())
            .expect("a push in the listing")
    };
    // Control: the C draws no instruction.
    assert!(!has(&h, &mnemonic));
    click(&mut h, "Assembly");
    assert_eq!(h.state().code.view, View::Listing);
    assert!(
        has(&h, "Assembly") && has(&h, &mnemonic),
        "the listing is not drawn"
    );
    shot(&mut h, "listing");
    button(&mut h, atlas_ui::MATERIAL_C);
    assert!(h.state().code.view == View::C && !has(&h, &mnemonic));
}

#[test]
fn a_call_followed_leads_to_its_function_and_back_returns() {
    let mut h = harness();
    let from = h.state().sel.function.clone();
    // The callee's C by its own signature line: its parameter, named in names/, which the
    // caller's C does not have.
    const CALLEE_PARAMETER: &str = "path";
    // Control: there is nowhere to go back to yet, and the caller's C draws no such parameter.
    assert!(h.state().code.back.is_empty());
    assert!(!has(&h, CALLEE_PARAMETER));
    open_takes_path_menu(&mut h);
    button(&mut h, "Follow it");
    // ATL-55.7: the code shows the callee; the step stays on the function worked on.
    assert_eq!(h.state().code.followed, Some(takes_path()));
    assert_eq!(h.state().sel.function, from);
    assert!(has(&h, CALLEE_PARAMETER), "the callee's C is not drawn");
    assert!(has(&h, atlas_ui::views::code::BACK_TO_STEP));
    shot(&mut h, "followed");
    button(&mut h, atlas_ui::views::code::BACK);
    assert_eq!(h.state().code.followed, None);
    assert_eq!(h.state().sel.function, from);
    assert!(h.state().code.back.is_empty());
    assert!(
        !has(&h, CALLEE_PARAMETER),
        "the caller's C is not drawn again"
    );
}

/// ATL-55.13 (docs/ui/redesign.md 12.8): Back is both ⌘[ and Alt+←, and the shortcut sheet says
/// both. The control: Alt+← while a field takes text is the field's (a word to the left), and
/// nothing goes back.
#[test]
fn back_is_both_cmd_bracket_and_alt_left() {
    for (modifiers, key) in [
        (Modifiers::COMMAND, Key::OpenBracket),
        (Modifiers::ALT, Key::ArrowLeft),
    ] {
        let mut h = harness();
        open_takes_path_menu(&mut h);
        button(&mut h, "Follow it");
        assert_eq!(h.state().code.followed, Some(takes_path()));
        h.key_press_modifiers(modifiers, key);
        h.run_steps(3);
        assert_eq!(h.state().code.followed, None, "{modifiers:?} {key:?}");
        assert!(h.state().code.back.is_empty());
    }
    // The control: typing in the queue's search, Alt+← moves in the field.
    let mut h = harness();
    let words = atlas_ui::keys::KeyMap::default()
        .words(&h.ctx, "go.back")
        .expect("Back has keys");
    assert!(words.contains(" or "), "{words}");
    open_takes_path_menu(&mut h);
    button(&mut h, "Follow it");
    // The queue opened by its button, as a person opens it to search.
    button(
        &mut h,
        &atlas_ui::blocks::shell::show_label("function list"),
    );
    support::input(&h, atlas_ui::views::functions::SEARCH).click();
    h.run_steps(1);
    support::input(&h, atlas_ui::views::functions::SEARCH).type_text("sce");
    h.run_steps(2);
    h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    h.run_steps(3);
    assert_eq!(
        h.state().code.followed,
        Some(takes_path()),
        "Back from a field"
    );
}

/// No function of tiny's measured library calls into the one nothing measures, so its export is
/// followed as a function a fact names is (`sel.follow`): as a call followed, with the way back.
#[test]
fn a_library_nothing_measures_is_read_only_under_its_banner() {
    let mut h = harness();
    let unmeasured = unmeasured();
    h.state_mut().sel.follow = Some(unmeasured.clone());
    h.run_steps(6);
    assert_eq!(h.state().code.followed, Some(unmeasured.clone()));
    let banner = h
        .state()
        .atlas
        .function_c(h.state().atlas.revision(), &unmeasured)
        .expect("its C")
        .banner
        .expect("a banner");
    assert!(has(&h, "Read only · libSceTinyUnmeasured"));
    assert!(has(&h, &atlas_ui::words::plain(&banner)));
    // Nothing of it is named: a local's menu has no Customize variable, and shows its every use.
    let (local, said) = {
        let app = h.state();
        let rev = app.atlas.revision();
        let c = app.atlas.function_c(rev, &unmeasured).expect("the C");
        let (at, of) = c
            .lines
            .iter()
            .enumerate()
            .find_map(|(line, l)| {
                l.tokens.iter().enumerate().find_map(|(token, t)| {
                    let of = t.subject.clone()?;
                    matches!(of, Subject::Local { .. }).then_some((
                        TokenAt {
                            function: unmeasured.clone(),
                            line,
                            token,
                        },
                        of,
                    ))
                })
            })
            .expect("a local of the export");
        let Subject::Local { storage } = &of else {
            unreachable!()
        };
        // It has no form, so its uses are not a form's (atl-107.61).
        assert!(app
            .atlas
            .customize_form(
                rev,
                &atlas_api::LocalId {
                    function: unmeasured.clone(),
                    storage: storage.clone(),
                },
            )
            .is_err());
        let name = c.lines[at.line].tokens[at.token].text.clone();
        let uses = c
            .lines
            .iter()
            .filter(|l| l.tokens.iter().any(|t| t.subject.as_ref() == Some(&of)))
            .count();
        assert!(uses < c.lines.len(), "every line uses {name}");
        (at, format!("{name}: {uses} line(s)"))
    };
    h.state_mut().sel.token = Some(local);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(h.state().code.menu_open());
    assert!(
        !has(&h, "Rename or retype…"),
        "read-only code offers Customize variable"
    );
    assert!(has(&h, atlas_ui::views::code::NAMING_OFF));
    shot(&mut h, "unmeasured");
    assert_ne!(h.state().status.as_deref(), Some(said.as_str()));
    button(&mut h, "Show every use");
    assert_eq!(h.state().status.as_deref(), Some(said.as_str()));
    // Control: the function followed from has no banner.
    button(&mut h, atlas_ui::views::code::BACK);
    assert!(!has(&h, "Read only · libSceTinyUnmeasured"));
}

fn menu_after_scroll(closing: MenuClosing) -> bool {
    let mut h = harness();
    h.state_mut().code.closing = closing;
    open_takes_path_menu(&mut h);
    assert!(h.state().code.menu_open());
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, -3.0),
        modifiers: Modifiers::default(),
        phase: egui::TouchPhase::Move,
    });
    h.run_steps(3);
    h.state().code.menu_open()
}

#[test]
fn a_scroll_closes_the_token_menu() {
    assert!(
        !menu_after_scroll(MenuClosing::default()),
        "a scroll left the menu open"
    );
    // Control: with closing on a scroll taken away, the menu stays.
    assert!(menu_after_scroll(MenuClosing {
        on_scroll: false,
        ..MenuClosing::default()
    }));
}

#[test]
fn customize_variable_types_a_local_as_a_new_structure_of_the_image() {
    let mut h = harness();
    let before = h.state().atlas.revision();
    open_customize_first(&mut h);
    type_into(&mut h, "name", &typed::local(0));
    button(&mut h, atlas_ui::views::customize::NEW_STRUCTURE);
    shot(&mut h, "customize-new");
    type_into(&mut h, "structure", typed::IMAGE_STRUCTURE);
    // Control: a size that is none is refused beside the type, and nothing is written.
    type_into(&mut h, "size", "many");
    button(&mut h, atlas_ui::views::customize::MAKE_IT);
    assert!(has(&h, "\"many\" is not a size in bytes"));
    assert_eq!(h.state().atlas.revision(), before);
    type_into(&mut h, "size", &typed::IMAGE_STRUCTURE_SIZE.to_string());
    button(&mut h, atlas_ui::views::customize::MAKE_IT);
    assert_eq!(
        h.state().atlas.revision().0,
        before.0 + 1,
        "the structure is not made"
    );
    shot(&mut h, "customize-structure");
    button(&mut h, "Apply");
    shot(&mut h, "customize-applied");
    assert!(
        !h.state().code.customize_open(),
        "Apply left the dialog open"
    );
    assert_eq!(h.state().atlas.revision().0, before.0 + 2);
}

/// The first local's Customize variable opened from its menu, as a person does it.
fn open_customize_first(h: &mut Harness<'_, AtlasUi>) {
    let local = customize_first_text(h);
    right_click(h, &local);
    button(h, "Rename or retype…");
    assert!(h.state().code.customize_open(), "the dialog did not open");
}

fn customize_first_text(h: &Harness<'_, AtlasUi>) -> String {
    let app = h.state();
    let rev = app.atlas.revision();
    let f = app.sel.function.clone().expect("a function");
    let form = support::fake()
        .recording()
        .forms
        .iter()
        .find(|x| x.local.function == f)
        .cloned()
        .expect("a form");
    let c = app.atlas.function_c(rev, &f).expect("the C");
    c.lines
        .iter()
        .flat_map(|l| &l.tokens)
        .find(|t| matches!(&t.subject, Some(Subject::Local { storage }) if *storage == form.local.storage))
        .map(|t| t.text.clone())
        .expect("a token of the local")
}

#[test]
fn change_opens_the_source_panel_in_the_dialog_s_place_and_the_c_after_is_shown() {
    let mut h = harness();
    open_customize_first(&mut h);
    // Control: the source is one line until change is clicked.
    assert!(support::floating(&h).is_some(), "the panel is not floating");
    let opened = atlas_ui::words::opened_with(atlas_ui::words::Opened::Change);
    assert!(!support::in_panel(&h, opened));
    support::panel_button(&h, atlas_ui::blocks::edit_panel::CHANGE).click();
    h.run_steps(3);
    // ATL-55.14: the source panel in the dialog's place, the line offered picked in it.
    assert!(
        support::in_panel(&h, opened),
        "change opens no source panel"
    );
    support::fits(&mut h, "the code's source panel");
    assert!(
        h.query_all_by_label_contains("reading libSceTiny.sprx")
            .next()
            .is_some(),
        "the reading the line offered is not what the panel picks first"
    );
    shot(&mut h, "customize-source");
    h.get_by_role_and_label(Role::Button, atlas_ui::blocks::source_panel::USE)
        .click();
    h.run_steps(3);
    assert!(!support::in_panel(&h, opened), "Use leaves the panel open");
    // The code is the preview (ATL-55.7): decomp's C with the pending name tried, its lines
    // marked as what Apply would change.
    type_into(&mut h, "name", &typed::local(0));
    shot(&mut h, "customize-after");
    assert!(
        h.query_all_by_label_contains(&typed::local(0)).count() >= 2,
        "the code does not show the name tried"
    );
    assert!(has(&h, atlas_ui::views::code::PREVIEW_HINT));
    // Control: a name no trial was recorded for is in its field alone, not in the code.
    type_into(&mut h, "name", "atlas_untried");
    assert_eq!(
        support::input(&h, "name").value().as_deref(),
        Some("atlas_untried")
    );
    assert!(!support::plain::drawn(&h)
        .iter()
        .any(|text| text.contains("atlas_untried") && text != "atlas_untried"));
}

#[test]
fn one_value_of_a_merged_variable_is_named_alone() {
    // Pending-value and Apply answers come from the synthetic recording.
    let fake = atlas_fake::Fake::tiny();
    let function = fake
        .recording()
        .c
        .iter()
        .find(|c| c.values.len() >= 2)
        .expect("merged C")
        .function
        .clone();
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(atlas_ui::Tab::Code);
    app.sel.function = Some(function);
    let mut h = support::harness_of(app);
    let (value, other) = {
        let app = h.state();
        let f = app.sel.function.clone().expect("a function");
        let c = app
            .atlas
            .function_c(app.atlas.revision(), &f)
            .expect("the C");
        let find = |k: usize| {
            c.lines.iter().enumerate().find_map(|(i, l)| {
                l.tokens
                    .iter()
                    .position(|t| t.value == Some(k))
                    .map(|j| (i, j))
            })
        };
        (find(1).expect("value 1"), find(0).expect("value 0"))
    };
    let at = TokenAt {
        function: h.state().sel.function.clone().expect("f"),
        line: value.0,
        token: value.1,
    };
    h.state_mut().sel.token = Some(at);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    button(&mut h, "Name only the value used here…");
    type_into(&mut h, "name", &typed::value(1));
    assert!(
        support::plain::drawn(&h)
            .iter()
            .filter(|text| text.contains(&typed::value(1)))
            .count()
            >= 2,
        "the pending value is in the field and C"
    );
    assert!(has(&h, atlas_ui::views::code::PREVIEW_HINT));
    // Control: an unrecorded name is kept in its field alone.
    type_into(&mut h, "name", "atlas_untried_value");
    assert_eq!(
        support::input(&h, "name").value().as_deref(),
        Some("atlas_untried_value")
    );
    assert!(!support::plain::drawn(&h)
        .iter()
        .any(|text| text.contains("atlas_untried_value") && text != "atlas_untried_value"));
    type_into(&mut h, "name", &typed::value(1));
    shot(&mut h, "value");
    // ATL-55.14: its source panel, in the evidence column's place.
    support::source_panel_round_trip(
        &mut h,
        &["change", "say how you know", "change: the source"],
        "source-value",
    );
    button(&mut h, "Apply");
    let app = h.state();
    let f = app.sel.function.clone().expect("f");
    let c = app
        .atlas
        .function_c(app.atlas.revision(), &f)
        .expect("the C");
    assert_eq!(c.lines[value.0].tokens[value.1].text, typed::value(1));
    // Control: another value of the same variable keeps its name.
    assert_ne!(c.lines[other.0].tokens[other.1].text, typed::value(1));
}

#[test]
fn a_drag_over_two_lines_copies_both() {
    let mut h = harness();
    let (a, b) = two_lines(&h);
    let from = h.get_by_label(&a.2).rect().center();
    let to = h.get_by_label(&b.2).rect().center();
    drag(&mut h, from, to);
    let expected = format!(
        "{}\n{}",
        line_text(&h, a.0, a.1, None),
        line_text(&h, b.0, 0, Some(b.1))
    );
    assert_eq!(
        h.state().code.selected_text().as_deref(),
        Some(expected.as_str())
    );
    shot(&mut h, "selection");
    assert_eq!(copy(&mut h).as_deref(), Some(expected.as_str()));
    // A click on a token still selects it, and takes the text selection away.
    click(&mut h, &a.2);
    assert!(h
        .state()
        .sel
        .token
        .as_ref()
        .is_some_and(|t| t.line == a.0 && t.token == a.1));
    // Control: a click alone copies nothing.
    assert_eq!(copy(&mut h), None);
}

#[test]
fn select_all_selects_the_whole_view() {
    let mut h = harness();
    // Control: nothing is selected before.
    assert!(h.state().code.selected_text().is_none());
    let head = h.get_by_label(atlas_ui::views::code::HINT).rect().center();
    press_at(&mut h, head);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    let all = {
        let app = h.state();
        let f = app.sel.function.clone().expect("f");
        let c = app
            .atlas
            .function_c(app.atlas.revision(), &f)
            .expect("the C");
        // As shown: a comment orbatlas writes into the C in plain words (ATL-55.3).
        c.lines
            .iter()
            .map(|l| {
                let mut l = l.clone();
                atlas_ui::views::code::plain_line(&mut l);
                l.tokens.iter().map(|t| t.text.as_str()).collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(h.state().code.selected_text(), Some(all.clone()));
    assert_eq!(copy(&mut h), Some(all));
}

#[test]
fn copy_line_and_copy_function_are_in_the_token_menu_and_the_view_s_menu() {
    let mut h = harness();
    let (a, _) = two_lines(&h);
    right_click(&mut h, &a.2);
    assert!(has(&h, COPY_LINE) && has(&h, COPY_FUNCTION));
    button(&mut h, COPY_LINE);
    assert_eq!(
        h.state().status.as_deref(),
        Some(format!("copied line {}", a.0 + 1).as_str())
    );
    // The view's own menu, on a right click away from any token: right of a short line.
    let brace = h.query_all_by_label("{").next().expect("a brace").rect();
    let away = Pos2::new(brace.right() + 300.0, brace.center().y);
    h.hover_at(away);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos: away,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run_steps(3);
    assert!(h.state().code.view_menu_open(), "no menu of the view");
    assert!(has(&h, atlas_ui::views::code::SELECT_ALL));
    shot(&mut h, "view-menu");
    button(&mut h, COPY_FUNCTION);
    let status = h.state().status.clone().unwrap_or_default();
    assert!(
        status.starts_with("copied ") && status.ends_with(" lines"),
        "{status}"
    );
    // Control: Copy line copied the one line, not the function.
    assert_ne!(status, format!("copied line {}", a.0 + 1));
}
