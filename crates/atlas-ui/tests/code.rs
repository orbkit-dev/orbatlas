//! ATL-2.4: the code view over atlas-fake, by accessibility label: the C and the listing, a call
//! followed and the way back, a library nothing measures read-only, the token menu closed by a
//! scroll, Customize variable made whole (a structure of the image, the source form in the
//! dialog, the C after), one value of a merged variable, a global's structure and field, and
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
use support::{app, harness, harness_of, has, press_at, right_click, shot};

fn memcpy() -> FunctionId {
    FunctionId {
        library: "libSceLibcInternal".into(),
        function: "Q3VBxCXhUHs".into(),
    }
}

fn sdk_version() -> FunctionId {
    FunctionId {
        library: "libkernel".into(),
        function: "WB66evu8bsU".into(),
    }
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
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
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
            .find(|(_, t)| t.text.trim().len() > 2 && count(&t.text) == 1)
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
    assert!(has(&h, "Ghidra's C"));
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
    click(&mut h, "the listing");
    assert_eq!(h.state().code.view, View::Listing);
    assert!(
        has(&h, "Listing") && has(&h, &mnemonic),
        "the listing is not drawn"
    );
    shot(&mut h, "listing");
    click(&mut h, "the C");
    assert!(has(&h, "Ghidra's C") && !has(&h, &mnemonic));
}

#[test]
fn a_call_followed_leads_to_its_function_and_back_returns() {
    let mut h = harness();
    let from = h.state().sel.function.clone();
    // Control: there is nowhere to go back to yet.
    assert!(h.state().code.back.is_empty());
    right_click(&mut h, "sceKernelGetCompiledSdkVersion");
    button(&mut h, "Follow it");
    assert_eq!(h.state().sel.function, Some(sdk_version()));
    assert!(
        has(&h, "iRam0000000000061410"),
        "the callee's C is not drawn"
    );
    shot(&mut h, "followed");
    button(&mut h, "← back to PI7jIZj4pcE");
    assert_eq!(h.state().sel.function, from);
    assert!(h.state().code.back.is_empty());
}

#[test]
fn a_library_nothing_measures_is_read_only_under_its_banner() {
    let mut h = harness();
    let call = {
        let app = h.state();
        let f = app.sel.function.clone().expect("f");
        let c = app
            .atlas
            .function_c(app.atlas.revision(), &f)
            .expect("the C");
        c.lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| {
                l.tokens
                    .iter()
                    .position(|t| t.text == "memcpy")
                    .map(|j| TokenAt {
                        function: f.clone(),
                        line: i,
                        token: j,
                    })
            })
            .expect("a call of memcpy")
    };
    h.state_mut().sel.token = Some(call);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    button(&mut h, "Follow it");
    assert_eq!(h.state().sel.function, Some(memcpy()));
    let banner = h
        .state()
        .atlas
        .function_c(h.state().atlas.revision(), &memcpy())
        .expect("memcpy's C")
        .banner
        .expect("a banner");
    assert!(has(&h, &format!("read-only · {banner}")));
    // Nothing of it is named: a local the application offers Customize variable for is drawn
    // with no such item in its menu.
    let local = {
        let app = h.state();
        let rev = app.atlas.revision();
        let c = app.atlas.function_c(rev, &memcpy()).expect("the C");
        c.lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| {
                l.tokens.iter().enumerate().find_map(|(j, _)| {
                    let at = TokenAt {
                        function: memcpy(),
                        line: i,
                        token: j,
                    };
                    app.atlas
                        .token_menu(rev, &at)
                        .is_ok_and(|m| {
                            m.items
                                .iter()
                                .any(|x| x.action == atlas_api::Action::Customize)
                        })
                        .then_some(at)
                })
            })
            .expect("a local of memcpy")
    };
    h.state_mut().sel.token = Some(local);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert!(h.state().code.menu_open());
    assert!(
        !has(&h, "Customize variable…"),
        "read-only code offers Customize variable"
    );
    shot(&mut h, "unmeasured");
    // Control: the function followed from has no banner.
    button(&mut h, "← back to PI7jIZj4pcE");
    assert!(!has(&h, &format!("read-only · {banner}")));
}

fn menu_after_scroll(closing: MenuClosing) -> bool {
    let mut h = harness();
    h.state_mut().code.closing = closing;
    right_click(&mut h, "sceKernelGetCompiledSdkVersion");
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
    button(&mut h, "a new structure…");
    shot(&mut h, "customize-new");
    type_into(&mut h, "structure", typed::IMAGE_STRUCTURE);
    // Control: a size that is none is refused beside the type, and nothing is written.
    type_into(&mut h, "bytes", "many");
    button(&mut h, "Make the structure");
    assert!(has(&h, "\"many\" is not a size in bytes"));
    assert_eq!(h.state().atlas.revision(), before);
    type_into(&mut h, "bytes", &typed::IMAGE_STRUCTURE_SIZE.to_string());
    button(&mut h, "Make the structure");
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
    button(h, "Customize variable…");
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
fn change_opens_the_source_form_in_the_dialog_and_the_c_after_is_shown() {
    let mut h = harness();
    open_customize_first(&mut h);
    // Control: the source is one line until change is clicked.
    assert!(!has(&h, "How do you know?"));
    h.get_by_role_and_label(Role::Button, "change: the source")
        .click();
    h.run_steps(3);
    assert!(has(&h, "How do you know?"), "change opens no source form");
    assert!(
        h.query_all_by_label_contains("✓ cites reading libSceRandom.sprx")
            .next()
            .is_some(),
        "the reading the line offered is not what the form picks first"
    );
    shot(&mut h, "customize-source");
    // The C after: decomp's, with the pending name tried.
    type_into(&mut h, "name", &typed::local(0));
    shot(&mut h, "customize-after");
    assert!(
        h.query_all_by_label_contains(&typed::local(0)).count() >= 2,
        "the C after does not show the name tried"
    );
    // Control: a name no trial was recorded for says so, and shows no C.
    type_into(&mut h, "name", "atlas_untried");
    assert!(h
        .query_all_by_label_contains("the C after: not found")
        .next()
        .is_some());
}

#[test]
fn one_value_of_a_merged_variable_is_named_alone() {
    let mut h = harness();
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
    h.run_steps(3);
    button(&mut h, "Name this value only");
    type_into(&mut h, "name", &typed::value(1));
    shot(&mut h, "value");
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
fn a_global_is_given_its_structure_and_field() {
    let mut a = app();
    a.sel.function = Some(sdk_version());
    let mut h = harness_of(a);
    right_click(&mut h, "iRam0000000000061410");
    button(&mut h, "Its structure or range");
    assert!(has(&h, "A global's structure"));
    type_into(&mut h, "structure", typed::GLOBAL);
    type_into(&mut h, "field", typed::GLOBAL_FIELD);
    shot(&mut h, "global");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(!h.state().code.customize_open());
    assert_eq!(
        h.state().atlas.revision().0,
        before.0 + 2,
        "not both written"
    );
    // Control: a structure name nothing records an answer to is refused, and nothing written.
    let mut a = app();
    a.sel.function = Some(sdk_version());
    let mut h = harness_of(a);
    right_click(&mut h, "iRam0000000000061410");
    button(&mut h, "Its structure or range");
    type_into(&mut h, "structure", "atlas_other");
    let before = h.state().atlas.revision();
    button(&mut h, "Apply");
    assert!(
        h.state().code.customize_open(),
        "a refusal closed the dialog"
    );
    assert_eq!(h.state().atlas.revision(), before);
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
    let head = h.get_by_label("Ghidra's C").rect().center();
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
        c.lines
            .iter()
            .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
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
    assert!(has(&h, "Select all"));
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
