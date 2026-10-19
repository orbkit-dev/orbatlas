//! ATL-66.5 (decision-20, one project, both platforms) over tiny's recordings: tiny's project holds
//! PS4 11.00 and PS5 7.00 (tiny.c built as a PS5 module, nothing of it measured). The top bar's
//! context line switches the platform and every view asks again; an edit not saved keeps the
//! session where it is; the queue is narrowed by where a function is exported; the step card
//! shows the function on the other platform; a platform of the store joins the project; the
//! platform chosen last is the viewer's and comes back. Every check with its control.

mod support;

use atlas_api::{FactDiffers, HeldPlatform, OtherIs, OtherSide};
use atlas_fake::{Fake, Recording};
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::firmware::named;
use support::{harness_of, has, shot};

type H = Harness<'static, AtlasUi>;

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

fn window(r: Recording, tab: Tab) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(tab);
    let mut h = harness_of(app);
    h.run_steps(6);
    h
}

fn button(h: &mut H, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(6);
}

/// The top bar's context line, by what it ends with.
fn context(h: &H, ends: &str) -> Option<String> {
    h.query_all_by_role(Role::Button)
        .filter_map(|n| n.accesskit_node().label().map(|l| l.to_string()))
        .find(|l| l.ends_with(ends))
}

fn platform(h: &H) -> String {
    let a = &h.state().atlas;
    a.project(a.revision()).expect("a project").platform
}

/// The context line opened and `label` picked among the platforms.
fn switch(h: &mut H, from: &str, label: &str) {
    let line = context(h, from).unwrap_or_else(|| panic!("no context line ending {from:?}"));
    h.get_by_role_and_label(Role::Button, &line).click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::RadioButton, label).click();
    h.run_steps(6);
}

#[test]
fn the_context_line_switches_the_platform_and_every_view_follows() {
    let mut h = window(tiny(), Tab::Functions);
    assert_eq!(platform(&h), "ps4");
    assert!(!h.state().atlas.functions().is_empty());
    switch(&mut h, "PS4 11.00", "PS5 7.00");
    shot(&mut h, "platform-switched");
    assert_eq!(platform(&h), "ps5", "the session is not on PS5");
    assert!(
        context(&h, "PS5 7.00").is_some(),
        "the context line does not say PS5"
    );
    // Project follows: PS5's library of the store, not measured yet.
    h.state_mut().show_tab(Tab::Project);
    h.run_steps(6);
    assert!(has(&h, &words::held_platform("ps5", Some("7.00"))));
    assert!(
        h.state().atlas.functions().is_empty(),
        "PS4's functions shown"
    );
    // And back: PS4's functions again.
    switch(&mut h, "PS5 7.00", "PS4 11.00");
    assert_eq!(platform(&h), "ps4");
    assert!(!h.state().atlas.functions().is_empty());
    // Control: a project holding one platform offers no platform to switch to.
    let mut one = tiny();
    if let Some(p) = one.project.as_mut() {
        p.platforms.retain(|h| h.platform == "ps4");
    }
    let mut h = window(one, Tab::Functions);
    let line = context(&h, "PS4 11.00").expect("the context line");
    h.get_by_role_and_label(Role::Button, &line).click();
    h.run_steps(3);
    assert!(h
        .query_by_role_and_label(Role::RadioButton, "PS5 7.00")
        .is_none());
}

#[test]
fn an_edit_not_saved_keeps_the_session_on_its_platform() {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named("sceTinyPassesSecond"));
    let mut h = harness_of(app);
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(4);
    button(&mut h, "Accept sceTinyPassesSecond");
    h.state_mut().select_platform("ps5");
    h.run_steps(3);
    assert_eq!(platform(&h), "ps4", "switched over an unsaved edit");
    assert!(
        h.state()
            .refused
            .as_ref()
            .is_some_and(|c| c.text.contains("save first")),
        "the refusal is not said"
    );
    // Control: with nothing unsaved it switches.
    let mut h = window(tiny(), Tab::Functions);
    h.state_mut().select_platform("ps5");
    h.run_steps(3);
    assert_eq!(platform(&h), "ps5");
}

/// The number of rows the functions' queue lists.
fn rows(h: &H) -> usize {
    let a = &h.state().atlas;
    let q = h.state().functions.query("libSceTiny");
    a.function_list(a.revision(), &q)
        .map(|l| l.groups.iter().map(|g| g.rows.len()).sum())
        .unwrap_or(0)
}

#[test]
fn the_queue_is_narrowed_by_where_a_function_is_exported() {
    let mut h = window(tiny(), Tab::Functions);
    let every = rows(&h);
    let pick = |h: &mut H, label: &str| {
        h.get_by_role_and_label(Role::ComboBox, atlas_ui::views::functions::PLATFORMS)
            .click();
        h.run_steps(2);
        h.query_all_by_label(label)
            .last()
            .unwrap_or_else(|| panic!("no {label:?} offered"))
            .click();
        h.run_steps(6);
    };
    pick(
        &mut h,
        &words::on_words(Some(&atlas_api::OnPlatforms::Both)),
    );
    let both = rows(&h);
    pick(
        &mut h,
        &words::on_words(Some(&atlas_api::OnPlatforms::Only {
            platform: "ps4".into(),
        })),
    );
    let ps4 = rows(&h);
    shot(&mut h, "queue-ps4-only");
    assert!(both > 0 && ps4 > 0, "both {both}, PS4 only {ps4}");
    assert_eq!(both + ps4, every, "every row is on both or on PS4 alone");
    // Control: a project holding one platform has no such filter.
    let mut one = tiny();
    if let Some(p) = one.project.as_mut() {
        p.platforms.retain(|h| h.platform == "ps4");
    }
    let h = window(one, Tab::Functions);
    assert!(h
        .query_by_role_and_label(Role::ComboBox, atlas_ui::views::functions::PLATFORMS)
        .is_none());
}

#[test]
fn the_step_card_shows_the_function_on_the_other_platform() {
    let f = named("sceTinyPassesSecond");
    let card = |r: Recording| {
        let mut app = AtlasUi::new(Box::new(Fake::new(r)));
        app.show_tab(Tab::Code);
        app.sel.function = Some(f.clone());
        let mut h = harness_of(app);
        h.run_steps(6);
        h.state_mut().show_tab(Tab::Steps);
        h.run_steps(6);
        h
    };
    let h = card(tiny());
    assert!(has(&h, "PS5 7.00"), "no other platform on the card");
    assert!(has(&h, "exported there too, not measured yet"));
    // A side measured otherwise says each fact that differs.
    let mut r = tiny();
    r.other_sides.retain(|(g, _)| *g != f);
    r.other_sides.push((
        f.clone(),
        Ok(vec![OtherSide {
            platform: "ps5".into(),
            firmware: Some("7.00".into()),
            is: OtherIs::Differs,
            facts: vec![FactDiffers {
                fact: "arity floor".into(),
                here: Some("2".into()),
                there: Some("3".into()),
            }],
            entry: None,
            send: None,
            code: None,
        }]),
    ));
    let mut h = card(r);
    shot(&mut h, "other-side-differs");
    assert!(has(&h, "measured there otherwise"));
    assert!(
        h.query_all_by_label_contains("3 there, here 2")
            .next()
            .is_some(),
        "the fact that differs is not said"
    );
    // Control: a function with no other side recorded shows none.
    let mut r = tiny();
    r.other_sides.retain(|(g, _)| *g != f);
    r.other_sides.push((f.clone(), Ok(vec![])));
    let h = card(r);
    assert!(!has(&h, "exported there too, not measured yet"));
}

#[test]
fn a_platform_of_the_store_joins_the_project_at_its_firmware() {
    let mut r = tiny();
    if let Some(p) = r.project.as_mut() {
        p.platforms.retain(|h| h.platform == "ps4");
    }
    let mut h = window(r, Tab::Project);
    let join = words::join_words("ps5", "7.00");
    assert!(has(&h, &join), "PS5 of the store is not offered");
    button(&mut h, &join);
    let a = &h.state().atlas;
    let p = a.project(a.revision()).expect("a project");
    assert!(
        p.platforms.contains(&HeldPlatform {
            platform: "ps5".into(),
            firmware: Some("7.00".into()),
        }),
        "{:?}",
        p.platforms
    );
    // Control: once held it is offered no more.
    assert!(!has(&h, &join));
}

#[test]
fn the_platform_chosen_last_comes_back_with_the_project() {
    let mut h = window(tiny(), Tab::Functions);
    h.state_mut().select_platform("ps5");
    h.run_steps(4);
    let saved = h.state().chosen.text();
    let reopen = |saved: Option<&str>| {
        let mut app = AtlasUi::new(Box::new(Fake::tiny()));
        if let Some(s) = saved {
            app.chosen = atlas_ui::reopen::Chosen::read(s).expect("reads");
        }
        let mut h = harness_of(app);
        h.run_steps(8);
        h
    };
    assert_eq!(platform(&reopen(Some(&saved))), "ps5");
    // Control: nothing saved, it opens on PS4.
    assert_eq!(platform(&reopen(None)), "ps4");
}
