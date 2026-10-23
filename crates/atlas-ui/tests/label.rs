//! ATL-5.10.2: a name for an unexported function start a call leads to (`fn_<address>`), from
//! the code view's token menu: the dialog, its source form, the command sent, over atlas-fake
//! with a recording built here. Every check is paired with a control.

mod support;

use atlas_api::{
    Action, Call, Cited, CodeLine, Edit, FormFor, FunctionC, FunctionId, MenuItem, MenuKind, Pick,
    Refusal, Reuse, Source, SourceForm, Subject, Token, TokenAt, TokenKind, TokenMenu,
};
use atlas_fake::{Fake, Recording};
use atlas_ui::AtlasUi;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::{harness_of, has, right_click};

const ADDRESS: u64 = 0x1234;
const NAME: &str = "atlas_label";
const MESSAGE: &str = "fn_1234 named atlas_label";

fn shown() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "daSK3+x2RDQ".into(),
    }
}

fn tok(text: &str, kind: TokenKind, subject: Option<Subject>) -> Token {
    Token {
        text: text.into(),
        kind,
        said: None,
        subject,
        value: None,
    }
}

fn reading() -> Source {
    Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: "0x40".into(),
    }
}

fn label_edit(name: &str) -> Edit {
    Edit::Label {
        description: None,
        function: shown(),
        address: ADDRESS,
        name: name.into(),
        source: reading(),
        prototype: None,
    }
}

/// `  fn_1234(); exported();`: a call to an unexported start and one to an export, each with a
/// menu offering Name, the source form of the label, and the label's answer.
fn recording() -> Recording {
    let line = CodeLine {
        tokens: vec![
            tok("  ", TokenKind::Syntax, None),
            tok(
                "fn_1234",
                TokenKind::Function,
                Some(Subject::Call { call: 0 }),
            ),
            tok("();", TokenKind::Syntax, None),
            tok(" ", TokenKind::Syntax, None),
            tok(
                "sceTinyExported",
                TokenKind::Function,
                Some(Subject::Call { call: 1 }),
            ),
            tok("();", TokenKind::Syntax, None),
        ],
        calls: vec![
            Call {
                name: "fn_1234".into(),
                said: None,
                target: Some(FunctionId {
                    library: "libSceTiny".into(),
                    function: "fn_1234".into(),
                }),
                passed: false,
            },
            Call {
                name: "sceTinyExported".into(),
                said: None,
                target: Some(FunctionId {
                    library: "libSceTiny".into(),
                    function: "pl1SObUN+Jg".into(),
                }),
                passed: false,
            },
        ],
        addresses: vec![],
    };
    let menu = |token: usize, head: &str| {
        (
            TokenAt {
                function: shown(),
                line: 0,
                token,
            },
            Ok(TokenMenu {
                kind: MenuKind::Call,
                head: head.into(),
                items: vec![MenuItem {
                    action: Action::Name,
                    label: "Name this function…".into(),
                    detail: "annotations/".into(),
                    edit: None,
                    group: atlas_api::MenuGroup::Name,
                    disabled: None,
                    count: None,
                }],
                title: String::new(),
                destination: None,
                about: String::new(),
            }),
        )
    };
    let mut pick = Pick::new();
    pick.insert("kind".into(), "reading".into());
    pick.insert("image".into(), "libSceTiny.sprx".into());
    pick.insert("at".into(), "0x40".into());
    let of = FormFor::Label {
        function: shown(),
        address: ADDRESS,
    };
    let form = SourceForm {
        of: of.clone(),
        title: of.words(),
        text: None,
        reuse: vec![Reuse {
            cited: Cited {
                kind: "reading".into(),
                label: "reading libSceTiny.sprx 0x40".into(),
                text: "reading libSceTiny.sprx 0x40".into(),
            },
            backs: vec![],
            pick,
        }],
        kinds: vec![],
        backs: vec![],
    };
    let mut r = Recording {
        functions: vec![(shown(), "sceTinyPassesSecond".into())],
        c: vec![FunctionC {
            function: shown(),
            name: "sceTinyPassesSecond".into(),
            address: 0x40,
            said: None,
            lines: vec![line],
            warnings: vec![],
            banner: None,
            image: None,
            values: vec![],
            folds: vec![],
        }],
        menus: vec![menu(1, "fn_1234"), menu(4, "sceTinyExported")],
        commands: vec![(label_edit(NAME), Ok(MESSAGE.into()))],
        ..Recording::default()
    };
    r.function_views.source_forms.push((of, Ok(form)));
    r
}

fn harness(r: Recording) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.sel.function = Some(shown());
    let mut h = harness_of(app);
    h.run_steps(3);
    h
}

fn click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click();
    h.run_steps(3);
}

/// The dialog opened from the call token `token`'s menu, `name` typed, Apply pressed.
fn name_it(h: &mut Harness<'_, AtlasUi>, token: &str, name: &str) {
    right_click(h, token);
    assert!(h.state().code.menu_open(), "no menu on {token}");
    click(h, "Name…");
    assert!(has(h, "Name this function"), "no dialog");
    support::fits(h, "Name this function");
    support::input(h, "name").click();
    h.run_steps(1);
    support::input(h, "name").type_text(name);
    h.run_steps(3);
    h.query_all_by_role_and_label(Role::Button, "Apply")
        .next()
        .expect("Apply")
        .click();
    h.run_steps(3);
}

#[test]
fn a_call_to_an_unexported_start_is_named_from_its_menu() {
    let mut h = harness(recording());
    let before = h.state().atlas.revision();
    name_it(&mut h, "fn_1234", NAME);
    // ATL-55.3: said in the confirmation strip, never in the status bar.
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some("fn_1234 is named atlas_label")
    );
    assert_eq!(h.state().status, None);
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    let history = h
        .state()
        .atlas
        .history(h.state().atlas.revision())
        .expect("history");
    assert_eq!(history.undo, vec![MESSAGE.to_string()]);
    assert!(!h.state().code.customize_open(), "the dialog stayed open");
    // Control: a name the application has no answer for is refused, the dialog stays open with
    // the refusal, and the revision is unchanged.
    let mut h = harness(recording());
    let before = h.state().atlas.revision();
    name_it(&mut h, "fn_1234", "atlas_other");
    assert_eq!(h.state().atlas.revision(), before);
    assert!(
        h.state().code.customize_open(),
        "a refusal closed the dialog"
    );
    assert!(
        h.query_all_by_label_contains("was not recorded")
            .next()
            .is_some(),
        "the refusal is not shown"
    );
}

#[test]
fn control_the_label_command_taken_away_is_refused() {
    let mut r = recording();
    r.commands.clear();
    let mut h = harness(r);
    let before = h.state().atlas.revision();
    name_it(&mut h, "fn_1234", NAME);
    assert_eq!(h.state().atlas.revision(), before);
    assert_eq!(support::confirmed(&h), None);
}

#[test]
fn a_refusal_naming_the_name_is_shown_at_it() {
    let mut r = recording();
    r.commands = vec![(
        label_edit("1bad"),
        Err(Refusal::Refused {
            field: Some("name".into()),
            why: "\"1bad\" is not a C identifier".into(),
        }),
    )];
    let mut h = harness(r);
    name_it(&mut h, "fn_1234", "1bad");
    assert!(has(&h, "\"1bad\" is not a C identifier"));
    // Control: the name accepted shows no refusal.
    let mut h = harness(recording());
    name_it(&mut h, "fn_1234", NAME);
    assert!(!has(&h, "\"1bad\" is not a C identifier"));
}

#[test]
fn control_a_call_to_an_export_opens_no_naming_dialog() {
    let mut h = harness(recording());
    right_click(&mut h, "sceTinyExported");
    click(&mut h, "Name…");
    assert!(!h.state().code.customize_open(), "an export got the dialog");
    // ATL-55.3: said under the token it was asked of, never in the status bar.
    let refusal = h
        .state()
        .code
        .refusal
        .clone()
        .expect("a refusal under the token");
    assert!(
        refusal.why.contains("named in its steps"),
        "{}",
        refusal.why
    );
    assert_eq!(refusal.token, h.state().sel.token);
    assert!(support::has(
        &h,
        &atlas_ui::blocks::refused::label(&refusal.why)
    ));
    assert_eq!(h.state().status, None);
    // And the unexported one does open it.
    right_click(&mut h, "fn_1234");
    click(&mut h, "Name…");
    assert!(h.state().code.customize_open());
}

#[test]
fn with_no_source_form_the_label_cannot_be_applied() {
    let mut r = recording();
    r.function_views.source_forms.clear();
    let mut h = harness(r);
    let before = h.state().atlas.revision();
    name_it(&mut h, "fn_1234", NAME);
    assert_eq!(h.state().atlas.revision(), before, "applied with no source");
    assert!(h.state().code.customize_open());
    assert!(has(&h, atlas_ui::blocks::edit_panel::SAY_HOW));
    assert!(h
        .get_by_role_and_label(Role::Button, "Apply")
        .accesskit_node()
        .is_disabled());

    // The same label with its source applies.
    let mut h = harness(recording());
    let before = h.state().atlas.revision();
    name_it(&mut h, "fn_1234", NAME);
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    assert!(!h.state().code.customize_open());
}

/// Over the committed recording, made from atlas-app over tiny.c: a function recorded whole calls
/// the unexported start fn_600, and the application's answer to naming it is recorded.
#[test]
fn over_the_tiny_recording_fn_600_is_named_with_code_i_read() {
    let tiny = Fake::tiny().recording().clone();
    let (edit, answer) = tiny
        .commands
        .iter()
        .find(|(e, _)| matches!(e, Edit::Label { .. }))
        .cloned()
        .expect("tiny records a label");
    let Edit::Label {
        function, address, ..
    } = &edit
    else {
        unreachable!()
    };
    assert_eq!(*address, 0x600);
    let open = |r: Recording| {
        let mut app = AtlasUi::new(Box::new(Fake::new(r)));
        app.sel.function = Some(function.clone());
        let mut h = support::harness_sized(app, (1440.0, 1900.0));
        h.run_steps(3);
        h
    };
    let name = |h: &mut Harness<'_, AtlasUi>, text: &str| {
        right_click(h, "fn_600");
        click(h, "Name…");
        assert!(has(h, "Name this function"), "no dialog");
        support::input(h, "name").click();
        h.run_steps(1);
        support::input(h, "name").type_text(text);
        h.run_steps(2);
        // ATL-55.14: "change" opens the source panel in the dialog's place; code read there.
        h.query_all_by_role_and_label(Role::Button, atlas_ui::blocks::edit_panel::CHANGE)
            .next()
            .expect("change: the source")
            .click();
        h.run_steps(3);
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
        // The address asked typed: the start named, as the form offers it.
        support::input(h, "address").click();
        h.run_steps(1);
        // The line selected is taken first: the address typed over it.
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        support::input(h, "address").type_text("0x600");
        h.run_steps(2);
        support::shot(h, "source-label");
        h.get_by_role_and_label(Role::Button, atlas_ui::blocks::source_panel::USE)
            .click();
        h.run_steps(3);
        h.query_all_by_role_and_label(Role::Button, "Apply")
            .next()
            .expect("Apply")
            .click();
        h.run_steps(3);
    };
    let mut h = open(tiny.clone());
    let before = h.state().atlas.revision();
    name(&mut h, atlas_fake::typed::LABEL);
    assert_eq!(
        support::confirmed(&h).as_deref(),
        Some(format!("fn_600 is named {}", atlas_fake::typed::LABEL).as_str())
    );
    let _ = answer;
    assert_eq!(h.state().atlas.revision().0, before.0 + 1);
    // Control: with the application's answer taken away, the same edit is refused and nothing
    // changes.
    let mut r = tiny;
    r.commands.retain(|(e, _)| *e != edit);
    let mut h = open(r);
    name(&mut h, atlas_fake::typed::LABEL);
    assert_eq!(h.state().atlas.revision(), before);
}
