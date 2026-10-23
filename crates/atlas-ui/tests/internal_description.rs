//! ATL-81: internal prose edited and read over synthetic atlas-fake answers, with missing-answer
//! and missing-description controls. These accessibility checks need no renderer.
mod support;

use atlas_api::{
    Cited, Description, Edit, FormFor, FunctionId, ListQuery, ListView, Pick, Reuse, Source,
    SourceForm,
};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::{kittest::Queryable, Harness};

const DOC: &str = "Initialises the synthetic device state";
const CHANGED: &str = "Opens the synthetic device once";
const SOURCE: &str = "reading libSceTiny.sprx 0xba0";
fn function() -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: "fn_ba0".into(),
    }
}
fn source() -> Source {
    Source::Reading {
        corpus: None,
        image: "libSceTiny.sprx".into(),
        at: "0xba0".into(),
    }
}
fn description(text: &str) -> Description {
    Description {
        text: text.into(),
        sources: vec![Cited {
            kind: "reading".into(),
            label: SOURCE.into(),
            text: SOURCE.into(),
        }],
    }
}
fn edit(text: &str) -> Edit {
    Edit::Label {
        function: function(),
        address: 0xba0,
        name: String::new(),
        source: source(),
        prototype: None,
        description: Some(text.into()),
    }
}
fn recording(described: bool) -> Recording {
    let mut r = Fake::tiny().recording().clone();
    for (f, i) in &mut r.code_views.internals {
        if *f == function() {
            i.as_mut().expect("internal").description = described.then(|| description(DOC));
        }
    }
    for (_, card) in &mut r.cards {
        if let Ok(c) = card {
            if c.callee == function() {
                c.doc = described.then(|| DOC.into());
                c.from = SOURCE.into();
            }
        }
    }
    for (_, list) in &mut r.function_views.lists {
        if let Ok(list) = list {
            for row in list.groups.iter_mut().flat_map(|g| &mut g.rows) {
                if row.function == function() {
                    row.description = described.then(|| DOC.into());
                }
            }
        }
    }
    let of = FormFor::Label {
        function: function(),
        address: 0xba0,
    };
    let mut pick = Pick::new();
    pick.insert("kind".into(), "reading".into());
    pick.insert("image".into(), "libSceTiny.sprx".into());
    pick.insert("at".into(), "0xba0".into());
    r.function_views.source_forms.retain(|(f, _)| *f != of);
    r.function_views.source_forms.push((
        of.clone(),
        Ok(SourceForm {
            of,
            title: "description".into(),
            text: None,
            reuse: vec![Reuse {
                cited: description(DOC).sources[0].clone(),
                backs: vec![],
                pick,
            }],
            kinds: vec![],
            backs: vec![],
        }),
    ));
    for text in [DOC, CHANGED, ""] {
        let e = edit(text);
        r.commands.push((e.clone(), Ok("Description saved".into())));
        r.code_views
            .descriptions
            .push((e.clone(), (!text.is_empty()).then(|| description(text))));
        r.unsaved.push((e, Default::default()));
    }
    r
}
fn open(r: Recording, f: FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f);
    app.code.hover_delay = 0.0;
    let mut h = Harness::builder()
        .with_size((1440.0, 1500.0))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(5);
    h
}
fn button(h: &mut Harness<'_, AtlasUi>, name: &str) {
    h.query_all_by_role_and_label(Role::Button, name)
        .next()
        .unwrap_or_else(|| panic!("no {name}"))
        .click();
    h.run_steps(5);
}
fn field(h: &mut Harness<'_, AtlasUi>, text: &str) {
    let n = support::input(h, "description");
    n.click();
    h.run_steps(1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.key_press(Key::Backspace);
    support::input(h, "description").type_text(text);
    h.run_steps(2);
}
fn palette(h: &mut Harness<'_, AtlasUi>) {
    h.key_press_modifiers(Modifiers::COMMAND, Key::K);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, atlas_ui::blocks::palette::FIELD_NAME)
        .type_text("Name…");
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(5);
}
#[test]
fn the_panel_and_palette_write_change_and_remove_a_description_in_one_edit() {
    for through_palette in [false, true] {
        let mut h = open(recording(false), function());
        if through_palette {
            palette(&mut h);
        } else {
            h.key_press(Key::F2);
            h.run_steps(4);
        }
        field(&mut h, DOC);
        let revision = h.state().atlas.revision();
        button(&mut h, "Apply");
        assert_eq!(revision.0 + 1, h.state().atlas.revision().0);
        assert_eq!(
            1,
            h.state()
                .atlas
                .history(h.state().atlas.revision())
                .expect("history")
                .undo
                .len()
        );
        assert!(support::has(&h, DOC));
        h.key_press(Key::F2);
        h.run_steps(4);
        assert_eq!(Some(DOC.to_string()), support::value_of(&h, "description"));
        field(&mut h, CHANGED);
        button(&mut h, "Apply");
        assert!(support::has(&h, CHANGED));
        assert!(!support::has(&h, DOC));
        h.key_press(Key::F2);
        h.run_steps(4);
        field(&mut h, "");
        button(&mut h, "Apply");
        assert!(h
            .state()
            .atlas
            .internal(h.state().atlas.revision(), &function())
            .expect("internal")
            .description
            .is_none());
    }
    for missing_command in [true, false] {
        let mut r = recording(false);
        if missing_command {
            r.commands.retain(|(e, _)| *e != edit(DOC));
        } else {
            r.code_views.descriptions.clear();
        }
        let mut h = open(r, function());
        h.key_press(Key::F2);
        h.run_steps(4);
        field(&mut h, DOC);
        let revision = h.state().atlas.revision();
        button(&mut h, "Apply");
        assert_eq!(revision, h.state().atlas.revision());
        assert!(h.state().code.customize_open());
    }
}
#[test]
fn the_description_is_over_its_c_in_the_summary_and_in_the_list() {
    for described in [true, false] {
        let mut h = open(recording(described), function());
        assert_eq!(described, support::has(&h, DOC));
        button(&mut h, atlas_ui::views::evidence::FACTS);
        assert_eq!(
            if described { 2 } else { 0 },
            h.query_all_by_label(DOC).count()
        );
        let q = ListQuery {
            view: ListView::Internal,
            ..ListQuery::of("libSceTiny")
        };
        let list = h
            .state()
            .atlas
            .function_list(h.state().atlas.revision(), &q)
            .expect("list");
        let rows = atlas_ui::views::functions::groups(&list, None);
        let row = rows
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.key.ends_with("/fn_ba0"))
            .expect("row");
        assert_eq!(described, row.note.contains(DOC));
        let r = recording(described);
        let caller =
            r.c.iter()
                .find(|c| c.name == "sceTinyDeviceSize")
                .expect("caller")
                .function
                .clone();
        let mut followed = open(r, caller.clone());
        followed.state_mut().sel.follow = Some(function());
        followed.run_steps(5);
        assert_eq!(Some(caller), followed.state().sel.function);
        button(&mut followed, atlas_ui::views::evidence::FACTS);
        assert_eq!(if described {2} else {0}, followed.query_all_by_label(DOC).count(),
            "the summary is of the internal function followed, while the worked-on function stays selected");
    }
}
#[test]
fn hovering_its_own_name_a_call_and_its_passed_address_shows_the_description_and_source() {
    for described in [true, false] {
        for own in [true, false] {
            for passed in [true, false] {
                if own && !passed {
                    continue;
                }
                let mut r = recording(described);
                let f = if own {
                    function()
                } else {
                    let c =
                        r.c.iter_mut()
                            .find(|c| c.name == "sceTinyDeviceSize")
                            .expect("caller");
                    for call in c.lines.iter_mut().flat_map(|l| &mut l.calls) {
                        if call.target.as_ref() == Some(&function()) {
                            call.passed = passed;
                        }
                    }
                    c.function.clone()
                };
                for (_, card) in &mut r.cards {
                    if let Ok(c) = card {
                        if c.callee == function() {
                            c.passed = passed;
                        }
                    }
                }
                let mut h = open(r, f);
                let rect = h.query_all_by_label("fn_ba0").last().expect("name").rect();
                h.hover_at(rect.center());
                h.run_steps(5);
                assert_eq!(
                    h.state().code.card_open(),
                    !own || described,
                    "own={own} passed={passed}"
                );
                assert_eq!(
                    described,
                    h.query_all_by_label(DOC).count() >= if own { 2 } else { 1 }
                );
                assert_eq!(
                    described,
                    h.query_all_by_label(SOURCE).count() >= if own { 2 } else { 1 }
                );
            }
        }
    }
}
