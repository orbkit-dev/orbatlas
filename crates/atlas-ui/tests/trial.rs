// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Pending panels at the normal window size, without a GPU. These sequences also hold
//! the guide's typed globals and the field-value controls independently of screenshots.

mod support;

use atlas_api::{Atlas, TokenAt};
use atlas_fake::{typed, Fake};
use atlas_ui::views::split::SplitView;
use atlas_ui::{AtlasUi, Tab};
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn harness(fake: Fake, function: &atlas_api::FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(function.clone());
    let mut h = Harness::builder()
        .with_size(support::SIZE)
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(3);
    h
}

fn type_in(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.key_press(Key::Backspace);
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(3);
}

fn menu(h: &mut Harness<'_, AtlasUi>, token: TokenAt, label: &str) {
    h.state_mut().sel.token = Some(token);
    h.key_press(Key::Enter);
    h.run_steps(5);
    h.get_by_role_and_label(egui::accesskit::Role::Button, label)
        .click();
    h.run_steps(3);
}

fn previewed(h: &Harness<'_, AtlasUi>, name: &str, control: bool) {
    let count = support::plain::drawn(h)
        .iter()
        .filter(|text| text.contains(name))
        .count();
    if control {
        assert_eq!(count, 1, "unrecorded {name} is in the field alone");
    } else {
        assert!(count >= 2, "{name} appears only in its field");
        assert!(support::has(h, atlas_ui::views::code::PREVIEW_HINT));
    }
}

/// Controls remove the recorded trials: each name stays in its field alone. Cancel takes the
/// preview away, and neither a successful trial nor a missing one changes the revision.
#[test]
fn pending_global_value_and_split_names_are_shown_in_the_code() {
    let recording = Fake::tiny().recording().clone();
    for control in [false, true] {
        let mut recording = recording.clone();
        if control {
            recording.code_views.trials.clear();
        }
        let at = Fake::new(recording.clone()).revision();
        let token = recording
            .code_views
            .globals
            .iter()
            .find_map(|(t, g)| {
                (t.function.function == "daSK3+x2RDQ"
                    && g.as_ref().is_ok_and(|g| g.object.is_none()))
                .then_some(t)
            })
            .expect("state's global");
        let mut h = harness(Fake::new(recording.clone()), &token.function);
        menu(&mut h, token.clone(), "Name…");
        h.get_by_label("A variable of its own").click();
        h.run_steps(3);
        type_in(&mut h, "name", typed::VARIABLE);
        previewed(&h, typed::VARIABLE, control);
        type_in(&mut h, "name", "atlas_untried_global");
        assert_eq!(
            support::input(&h, "name").value().as_deref(),
            Some("atlas_untried_global")
        );
        previewed(&h, "atlas_untried_global", true);
        type_in(&mut h, "name", typed::VARIABLE);
        assert_eq!(h.state().atlas.revision(), at);
        support::panel_button(&h, "change").click();
        h.run_steps(3);
        assert_eq!(
            support::plain::drawn(&h)
                .iter()
                .any(|text| text.contains("atlas_variable =")),
            !control,
            "the pending C stays beside the source panel"
        );
        h.get_by_role_and_label(
            egui::accesskit::Role::Button,
            atlas_ui::blocks::source_panel::USE,
        )
        .click();
        h.run_steps(3);
        support::panel_button(&h, "Cancel").click();
        h.run_steps(3);
        assert!(!support::plain::drawn(&h)
            .iter()
            .any(|t| t.contains(typed::VARIABLE)));
        assert_eq!(h.state().atlas.revision(), at);

        menu(&mut h, token.clone(), "Name…");
        type_in(&mut h, "structure", typed::GLOBAL);
        type_in(&mut h, "field", typed::GLOBAL_FIELD);
        previewed(&h, typed::GLOBAL_FIELD, control);
        assert_eq!(h.state().atlas.revision(), at);
        support::panel_button(&h, "Cancel").click();
        h.run_steps(3);

        let c = recording
            .c
            .iter()
            .find(|c| c.values.len() >= 2)
            .expect("merged C");
        let index = 1;
        let token = c
            .lines
            .iter()
            .enumerate()
            .find_map(|(line, l)| {
                l.tokens
                    .iter()
                    .position(|t| t.value == Some(index))
                    .map(|token| TokenAt {
                        function: c.function.clone(),
                        line,
                        token,
                    })
            })
            .expect("merged value token");
        let mut h = harness(Fake::new(recording.clone()), &c.function);
        menu(&mut h, token, "Name only the value used here…");
        type_in(&mut h, "name", &typed::value(index));
        previewed(&h, &typed::value(index), control);
        type_in(&mut h, "name", "atlas_untried_value");
        assert_eq!(
            support::input(&h, "name").value().as_deref(),
            Some("atlas_untried_value")
        );
        previewed(&h, "atlas_untried_value", true);
        type_in(&mut h, "name", &typed::value(index));
        assert_eq!(h.state().atlas.revision(), at);

        if !control {
            support::panel_button(&h, "Apply").click();
            h.run_steps(3);
            assert!(
                !h.state().code.customize_open(),
                "Apply accepts the offered source"
            );
            let after = h
                .state()
                .atlas
                .function_c(h.state().atlas.revision(), &c.function)
                .expect("applied C");
            for (before, after) in c
                .lines
                .iter()
                .flat_map(|l| &l.tokens)
                .zip(after.lines.iter().flat_map(|l| &l.tokens))
            {
                if before.value == Some(index) {
                    assert_eq!(after.text, typed::value(index));
                }
                if before.value == Some(0) {
                    assert_eq!(after.text, before.text, "the other value keeps its name");
                }
            }
        }

        let (local, panel) = recording
            .code_views
            .split_panels
            .iter()
            .find_map(|(l, p)| {
                let p = p.as_ref().ok()?;
                (l.function.function == "usD2xTR+XWw" && p.definitions.len() >= 2).then_some((l, p))
            })
            .expect("register split");
        let mut h = harness(Fake::new(recording.clone()), &local.function);
        h.state_mut().code.split = Some(SplitView::new(local.clone()));
        h.run_steps(3);
        let first = panel
            .definitions
            .iter()
            .find(|d| d.key.is_some())
            .expect("first definition");
        type_in(
            &mut h,
            &format!("name of the definition at {:#x}", first.at),
            &typed::split(0),
        );
        previewed(&h, &typed::split(0), control);
        assert_eq!(h.state().atlas.revision(), at);
    }
}

#[test]
fn guide_unknown_and_pointer_types_preview_without_saving() {
    let recording = support::pointer::recording();
    for (at, ty) in [
        (0x10030, typed::VARIABLE_UNTOLD.to_string()),
        (0x10038, format!("{} *", typed::POINTEE)),
    ] {
        let token = recording
            .code_views
            .globals
            .iter()
            .find(|(t, g)| {
                t.function == support::pointer::state_set()
                    && g.as_ref().is_ok_and(|g| g.address == at)
            })
            .unwrap()
            .0
            .clone();
        let mut h = harness(Fake::new(recording.clone()), &token.function);
        menu(&mut h, token, "Name…");
        h.get_by_label("A variable of its own").click();
        h.run_steps(3);
        type_in(&mut h, "name", typed::VARIABLE);
        type_in(&mut h, "type", &ty);
        let drawn = support::plain::drawn(&h);
        assert!(!drawn
            .iter()
            .any(|t| t.contains("the pending C was not recorded")));
        assert!(
            drawn.iter().any(|t| t.contains("atlas_variable =")),
            "the pending name is in C for {ty}"
        );
        assert_eq!(h.state().atlas.revision(), Fake::tiny().revision());
        // Control: removing the recorded trial restores the original C, while the type
        // guidance still appears. No answer is invented for a missing query.
        let mut missing = recording.clone();
        missing.code_views.trials.clear();
        let mut control = harness(Fake::new(missing), &support::pointer::state_set());
        let token = recording
            .code_views
            .globals
            .iter()
            .find(|(t, g)| {
                t.function == support::pointer::state_set()
                    && g.as_ref().is_ok_and(|g| g.address == at)
            })
            .unwrap()
            .0
            .clone();
        menu(&mut control, token, "Name…");
        control.get_by_label("A variable of its own").click();
        control.run_steps(3);
        type_in(&mut control, "name", typed::VARIABLE);
        type_in(&mut control, "type", &ty);
        assert!(!support::plain::drawn(&control)
            .iter()
            .any(|t| t.contains("atlas_variable =")));
        let guidance = if at == 0x10030 {
            "The decompiler knows no type TinyHandle"
        } else {
            "TinyHandleState does not exist yet"
        };
        assert!(support::has(&h, guidance));
        assert!(support::has(&control, guidance));
    }
}

/// TextInput exposes its contents as a value, not a label. A missing trial keeps it
/// there while restoring the original C; the source round trip keeps the good preview.
#[test]
fn local_source_round_trip_and_unrecorded_name_keep_the_field_and_restore_the_c() {
    let fake = Fake::tiny();
    let form = fake.recording().forms.first().expect("local form").clone();
    let c = fake
        .function_c(fake.revision(), &form.local.function)
        .expect("C");
    let token = c.lines.iter().enumerate().find_map(|(line, l)| {
        l.tokens.iter().position(|t| {
            matches!(&t.subject, Some(atlas_api::Subject::Local { storage }) if *storage == form.local.storage)
        }).map(|token| TokenAt { function: form.local.function.clone(), line, token })
    }).expect("local token");
    let mut h = harness(fake, &form.local.function);
    menu(&mut h, token, "Rename or retype…");
    support::panel_button(&h, "change").click();
    h.run_steps(3);
    h.get_by_role_and_label(
        egui::accesskit::Role::Button,
        atlas_ui::blocks::source_panel::USE,
    )
    .click();
    h.run_steps(3);
    type_in(&mut h, "name", &typed::local(0));
    previewed(&h, &typed::local(0), false);
    let at = h.state().atlas.revision();
    type_in(&mut h, "name", "atlas_untried");
    assert_eq!(
        support::input(&h, "name").value().as_deref(),
        Some("atlas_untried")
    );
    previewed(&h, "atlas_untried", true);
    assert_eq!(h.state().atlas.revision(), at);
}
