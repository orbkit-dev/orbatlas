//! ATL-39: internal functions named, typed and listed, over atlas-fake's recording of atlas-app
//! over tiny.c (recordings/tiny.json): tiny_device_init (fn_ba0), which sceTinyDeviceSize passes
//! to pthread_once, shown as `void fn_ba0(void)`. Its own name's menu offers Name it and the names
//! its facts propose; F2 and the palette's Rename open the Name dialog on the function shown; a
//! prototype typed there is one edit with the name; the functions list's internal view lists it
//! with its callers and opens its C. Every check is paired with a control.

mod support;

use atlas_api::{Edit, FunctionC, FunctionId, TokenAt, TokenKind};
use atlas_fake::{typed, Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has};

const SIZE: (f32, f32) = (1440.0, 1900.0);

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn init_id() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "fn_ba0".into(),
    }
}

fn c_of(f: &FunctionId) -> FunctionC {
    tiny()
        .c
        .into_iter()
        .find(|c| c.function == *f)
        .expect("tiny's recording has the C")
}

/// The token of `c` naming the function itself.
fn own_name(c: &FunctionC) -> TokenAt {
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| {
                    t.kind == TokenKind::Function && t.text == c.name && t.subject.is_none()
                })
                .map(|j| TokenAt {
                    function: c.function.clone(),
                    line: i,
                    token: j,
                })
        })
        .expect("its own name")
}

fn open(r: Recording, f: &FunctionId, tabs: Vec<Tab>) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    for t in tabs.iter().rev() {
        app.show_tab(*t);
    }
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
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

fn type_in(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(2);
}

fn dialog_open(h: &Harness<'_, AtlasUi>) -> bool {
    has(h, "Name this function")
}

/// The function's own name, right-clicked: Name it, and a Take for each name its facts propose,
/// each saying its fact; Take is one edit. The control: a call's name in the same C offers no
/// Take of fn_ba0's.
#[test]
fn its_own_name_offers_name_it_and_the_names_proposed() {
    let c = c_of(&init_id());
    let at = own_name(&c);
    assert_eq!("fn_ba0", c.name);
    let mut h = open(tiny(), &init_id(), vec![Tab::Code]);
    h.state_mut().sel.token = Some(at);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(h.state().code.menu_open(), "no menu");
    assert!(has_button(&h, "Name…"));
    assert!(has_button(&h, "Accept device_size_init"));
    assert!(support::described(
        &h,
        "sceTinyDeviceSize passes it to pthread_once"
    ));
    let before = h.state().atlas.revision();
    button(&mut h, "Accept device_size_init");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");

    // The control: snprintf's call in the same C proposes nothing of fn_ba0's.
    let (line, token) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.text == "snprintf")
                .map(|j| (i, j))
        })
        .expect("snprintf's call");
    let mut h = open(tiny(), &init_id(), vec![Tab::Code]);
    h.state_mut().sel.token = Some(TokenAt {
        function: init_id(),
        line,
        token,
    });
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(h.state().code.menu_open(), "no menu");
    assert!(!has_button(&h, "Accept device_size_init"));
    assert!(!has_button(&h, "Name…"));
}

/// F2 renames the function shown with no token selected, and the palette's Rename does too; the
/// dialog offers the names proposed, with their facts. The control: F2 on an export's C opens no
/// dialog, and says where an export is named.
#[test]
fn f2_and_the_palette_rename_the_function_shown() {
    let mut h = open(tiny(), &init_id(), vec![Tab::Code]);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert!(dialog_open(&h), "F2 opened no dialog");
    assert!(has_button(&h, "Take device_size_init"));
    support::shot(&mut h, "name-this-function");
    assert!(label_containing(&h, "no upper bound of its parameters"));

    let mut h = open(tiny(), &init_id(), vec![Tab::Code]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, atlas_ui::blocks::palette::FIELD_NAME)
        // ATL-55.11: the function's is Name… (F2), a local's Rename or retype….
        .type_text("Name…");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
    assert!(!h.state().palette.open);
    assert!(dialog_open(&h), "the palette's Rename opened no dialog");

    // The control: an export.
    let size = tiny()
        .c
        .iter()
        .find(|c| c.name == "sceTinyDeviceSize")
        .map(|c| c.function.clone())
        .expect("sceTinyDeviceSize");
    let mut h = open(tiny(), &size, vec![Tab::Code]);
    h.key_press(Key::F2);
    h.run_steps(3);
    assert!(!dialog_open(&h), "an export got the dialog");
}

/// The name and a prototype typed in the dialog, Code I read at its start as the source: one
/// edit, the application's answer the status. The control: the answer taken away, nothing
/// changes and the dialog stays open.
#[test]
fn a_prototype_is_typed_with_the_name_in_one_edit() {
    let r = tiny();
    let edit = Edit::Label {
        description: None,
        function: init_id(),
        address: 0xba0,
        name: typed::LABEL.into(),
        source: atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0xba0".into(),
        },
        prototype: Some(typed::prototype()),
    };
    let answer = r
        .commands
        .iter()
        .find(|(e, _)| *e == edit)
        .map(|(_, a)| a.clone())
        .expect("tiny records the prototype typed");
    let fill = |h: &mut Harness<'_, AtlasUi>| {
        h.key_press(Key::F2);
        h.run_steps(3);
        type_in(h, "name", typed::LABEL);
        type_in(h, "returns", typed::PROTOTYPE_RETURNS);
        button(h, "+ parameter");
        type_in(h, "parameter 1 type", typed::PROTOTYPE_PARAM.0);
        type_in(h, "parameter 1 name", typed::PROTOTYPE_PARAM.1);
        // ATL-55.14: the source panel in the dialog's place, the code read there.
        button(h, atlas_ui::blocks::edit_panel::CHANGE);
        h.get_by_role_and_label(
            Role::RadioButton,
            &atlas_ui::blocks::source_panel::option_label("The line selected in the code"),
        )
        .click();
        h.run_steps(2);
        let another = h
            .query_all_by_role_and_label(Role::RadioButton, atlas_ui::words::another_of("reading"))
            .next()
            .map(|n| n.click())
            .is_some();
        if another {
            h.run_steps(2);
        }
        support::input(h, "address").click();
        h.run_steps(1);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        support::input(h, "address").type_text("0xba0");
        h.run_steps(2);
        button(h, atlas_ui::blocks::source_panel::USE);
        button(h, "Apply");
    };
    let mut h = open(r.clone(), &init_id(), vec![Tab::Code]);
    let before = h.state().atlas.revision();
    fill(&mut h);
    // ATL-55.3: said in the confirmation strip, plain, never in the status bar.
    let said = atlas_ui::words::applied(&edit, answer.as_ref().expect("applied"));
    assert_eq!(support::confirmed(&h).as_deref(), Some(said.as_str()));
    assert!(support::confirmed(&h)
        .is_some_and(|s| s.contains("int32_t atlas_label(int32_t atlas_param)")));
    assert_eq!(h.state().status, None);
    assert_eq!(before.0 + 1, h.state().atlas.revision().0);
    assert!(!dialog_open(&h), "the dialog stayed open");

    let mut r = r;
    r.commands.retain(|(e, _)| *e != edit);
    let mut h = open(r, &init_id(), vec![Tab::Code]);
    fill(&mut h);
    assert_eq!(before, h.state().atlas.revision());
    assert!(dialog_open(&h), "a refusal closed the dialog");
}

/// The functions list's internal view lists the unexported starts with their callers, and a
/// click selects it for every view. The control: the view `all` lists none of them.
#[test]
fn the_internal_view_lists_them_and_opens_one() {
    let size = tiny()
        .c
        .iter()
        .find(|c| c.name == "sceTinyDeviceSize")
        .map(|c| c.function.clone())
        .expect("sceTinyDeviceSize");
    let mut h = open(tiny(), &size, vec![Tab::Functions]);
    // The list, not the C beside it (ATL-55.5), which may call it.
    let list = h.state().tab_rect(Tab::Functions).expect("the list");
    assert!(
        !support::has_in(&h, list, "fn_ba0 · no name yet"),
        "the view all lists fn_ba0"
    );
    h.get_by_role_and_label(Role::ComboBox, "view").click();
    h.run_steps(2);
    h.query_all_by_label("not exported")
        .next()
        .expect("the internal view")
        .click();
    h.run_steps(3);
    assert!(label_containing(&h, "not exported, no name yet"));
    // ATL-55.3: an unnamed start is listed by its address, with no name yet.
    support::reveal(&mut h, "fn_ba0 · no name yet");
    assert!(has(&h, "fn_ba0 · no name yet"), "fn_ba0 is not listed");
    assert!(has(&h, "called from 0 places"), "no callers drawn");
    h.query_all_by_role_and_label(Role::Button, "fn_ba0 · no name yet")
        .next()
        .expect("fn_ba0's row")
        .click();
    h.run_steps(4);
    assert_eq!(Some(init_id()), h.state().sel.function);
    // Its C, as the code view asks it.
    let rev = h.state().atlas.revision();
    let c = h.state().atlas.function_c(rev, &init_id()).expect("its C");
    assert_eq!("fn_ba0", c.name);
}
