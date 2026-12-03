//! ATL-58: a returned constant's menu and panel over atlas-fake, with a non-return control.

mod support;

use atlas_api::{CodeLine, Edit, Token, TokenAt, TokenKind};
use atlas_fake::Fake;
use atlas_ui::views::error_name::returned_edit;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

fn token(text: &str, kind: TokenKind) -> Token {
    Token {
        text: text.into(),
        kind,
        said: None,
        subject: None,
        value: None,
    }
}

#[test]
fn only_a_direct_returned_number_with_a_line_can_be_named() {
    let mut c = Fake::tiny().recording().c[0].clone();
    c.image = Some("libSceTiny.sprx".into());
    c.lines = vec![CodeLine {
        tokens: vec![
            token("return", TokenKind::Keyword),
            token("0x80ff002a", TokenKind::Constant),
            token(";", TokenKind::Syntax),
        ],
        calls: vec![],
        addresses: vec![0x1234],
    }];
    let at = TokenAt {
        function: c.function.clone(),
        line: 0,
        token: 1,
    };
    let edit = returned_edit(&c, &at).expect("returned code");
    assert!(
        matches!(edit, Edit::ErrorName { code, source: atlas_api::Source::Reading { at, .. }, .. }
        if code == "0x80FF002A" && at == "0x1234")
    );
    // The same 32-bit code, sign-extended in a 64-bit return; an unrelated 64-bit value is no code.
    c.lines[0].tokens[1].text = "0xffffffff80ff002a".into();
    assert!(
        matches!(returned_edit(&c, &at), Some(Edit::ErrorName { code, .. }) if code == "0x80FF002A")
    );
    c.lines[0].tokens[1].text = "0x100000000".into();
    assert!(returned_edit(&c, &at).is_none());
    c.lines[0].tokens[1].text = "0x80ff002a".into();
    c.lines[0].addresses.clear();
    assert!(returned_edit(&c, &at).is_none());
    c.lines[0].addresses.push(0x1234);
    c.lines[0].tokens[0].text = "value =".into();
    assert!(returned_edit(&c, &at).is_none());
    c.lines[0].tokens[0].text = "return".into();
    c.lines[0]
        .tokens
        .insert(2, token("+ other", TokenKind::Operator));
    assert!(returned_edit(&c, &at).is_none());
}

/// The menu opens the naming panel; Apply sends the recorded reading-backed edit.
#[test]
fn a_returned_constants_menu_names_the_error() {
    let recording = Fake::tiny().recording().clone();
    let (c, at, number) = recording
        .c
        .iter()
        .find_map(|c| {
            c.lines.iter().enumerate().find_map(|(line, l)| {
                l.tokens.iter().enumerate().find_map(|(k, t)| {
                    let at = TokenAt {
                        function: c.function.clone(),
                        line,
                        token: k,
                    };
                    returned_edit(c, &at)
                        .filter(
                            |e| matches!(e, Edit::ErrorName { code, .. } if code != "0x00000000"),
                        )
                        .map(|_| (c.clone(), at, t.text.clone()))
                })
            })
        })
        .expect("a returned number");
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(c.function.clone());
    let mut h = support::harness_of(app);
    h.run_steps(4);
    support::right_click(&mut h, &number);
    h.get_by_role_and_label(Role::Button, "Name this error…")
        .click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "name").click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "name")
        .type_text("ORBIS_TINY_ERROR_CHOSEN");
    h.run_steps(3);
    let before = h.state().atlas.revision();
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(4);
    assert!(h.state().atlas.revision().0 > before.0, "{at:?}");
    // Control: a number that is not returned has no action.
    assert!(!support::has(&h, "Name this error…"));
}

#[test]
fn a_reading_proposal_says_whose_name_it_is() {
    let r = Fake::tiny().recording().clone();
    let mut proposal = r
        .function_views
        .fill_ins
        .iter()
        .filter_map(|(_, fill)| fill.as_ref().ok())
        .flat_map(|fill| &fill.error_names)
        .next()
        .expect("Sony proposal")
        .clone();
    assert!(atlas_ui::words::applied(&proposal.edit, "").contains("Sony's image"));
    let sony = atlas_ui::words::error_name_way(&proposal).1;
    assert!(sony.contains("Sony's image names it"), "{sony}");
    if let Edit::ErrorName { source, .. } = &mut proposal.edit {
        *source = atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x1234".into(),
        };
    }
    assert!(!atlas_ui::words::applied(&proposal.edit, "").contains("Sony's image"));
    let chosen = atlas_ui::words::error_name_way(&proposal).1;
    assert!(
        chosen.contains("0x1234") && chosen.contains("libSceTiny.sprx"),
        "{chosen}"
    );
    assert!(!chosen.contains("Sony's image names it"), "{chosen}");

    if let Edit::ErrorName { source, .. } = &mut proposal.edit {
        *source = atlas_api::Source::ModelReading {
            model: "example/model".into(),
            image: "libSceTiny.sprx".into(),
            at: "0x1234".into(),
            insn: "mov eax, 1".into(),
        };
    }
    let model = atlas_ui::words::error_name_way(&proposal).1;
    for detail in [
        "model example/model",
        "libSceTiny.sprx",
        "0x1234",
        "mov eax, 1",
    ] {
        assert!(model.contains(detail), "{model}");
    }
    assert!(!model.contains("Sony's image names it"), "{model}");
    assert!(
        !chosen.contains("model example/model"),
        "person control: {chosen}"
    );
}

#[test]
fn a_return_shown_by_sonys_name_keeps_sonys_source() {
    let fake = Fake::tiny();
    let r = fake.recording();
    let proposal = r
        .function_views
        .fill_ins
        .iter()
        .filter_map(|(_, fill)| fill.as_ref().ok())
        .flat_map(|fill| &fill.error_names)
        .next()
        .expect("Sony proposal");
    let Edit::ErrorName { function, .. } = &proposal.edit else {
        panic!()
    };
    let mut c =
        r.c.iter()
            .find(|c| &c.function == function)
            .expect("C")
            .clone();
    c.lines = vec![CodeLine {
        tokens: vec![
            token("return", TokenKind::Keyword),
            token(&proposal.name, TokenKind::Constant),
            token(";", TokenKind::Syntax),
        ],
        calls: vec![],
        addresses: vec![0x1234],
    }];
    let at = TokenAt {
        function: function.clone(),
        line: 0,
        token: 1,
    };
    let named = atlas_ui::views::error_name::returned(&fake, &c, &at).expect("Sony name");
    assert_eq!(proposal.edit, named);
    c.lines[0].tokens[0].text = "value =".into();
    assert!(atlas_ui::views::error_name::returned(&fake, &c, &at).is_none());
}
