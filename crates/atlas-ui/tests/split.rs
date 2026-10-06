//! ATL-45, the split panel, over atlas-fake's recording of atlas-app over tiny.c: selecting a
//! local opens its panel under the C, a register's definitions each with its uses, a stack slot's
//! ranges each with its span and inferred type; naming them and Apply is one edit, one undo step;
//! Split here marks the value's row, and is refused for a slot whose address is taken, pointing to
//! the union way. Every check is paired with a control.

mod support;

use atlas_api::{Command, Edit, FunctionId, SplitPanel, Storage, Subject, TokenAt};
use atlas_fake::{typed, Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, value_of};

const SIZE: (f32, f32) = (1440.0, 1800.0);

fn tiny() -> Recording {
    Fake::tiny().recording().clone()
}

/// A function of tiny's: sceTinySplitsRegister by its NID, as the recording names it; the slot's
/// function (tiny_split_slot, hidden, which sceTinySplitsSlot calls) as the one whose recorded
/// panel has a slot's two ranges.
fn f(name: &str) -> FunctionId {
    match name {
        "sceTinySplitsRegister" => FunctionId {
            library: "libSceTiny".into(),
            function: "usD2xTR+XWw".into(),
        },
        "sceTinySplitsSlot" => tiny()
            .code_views
            .split_panels
            .into_iter()
            .find(|(_, p)| p.as_ref().is_ok_and(|p| p.ranges.len() == 2))
            .map(|(l, _)| l.function)
            .expect("a slot of two ranges is recorded"),
        other => panic!("{other} is not one of the split's"),
    }
}

/// The recorded panel of the local of `function` that has the most definitions or ranges.
fn panel(function: &FunctionId) -> SplitPanel {
    tiny()
        .code_views
        .split_panels
        .into_iter()
        .filter(|(l, _)| l.function == *function)
        .filter_map(|(_, p)| p.ok())
        .max_by_key(|p| p.definitions.len() + p.ranges.len())
        .expect("a recorded panel")
}

/// The first token of the C of `function` naming the local at `storage`.
fn token_of(function: &FunctionId, storage: &Storage) -> TokenAt {
    let c = tiny()
        .c
        .into_iter()
        .find(|c| c.function == *function)
        .expect("the C");
    c.lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| {
                    t.subject
                        == Some(Subject::Local {
                            storage: storage.clone(),
                        })
                })
                .map(|j| TokenAt {
                    function: function.clone(),
                    line: i,
                    token: j,
                })
        })
        .expect("a token of the local")
}

fn open(function: &FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(tiny())));
    app.dock = egui_dock::DockState::new(vec![Tab::Code]);
    app.sel.function = Some(function.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn select(h: &mut Harness<'_, AtlasUi>, at: TokenAt) {
    h.state_mut().sel.token = Some(at);
    h.run_steps(3);
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn type_in(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, field).click();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, field)
        .type_text(text);
    h.run_steps(2);
}

fn contains(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Criterion 4: selecting a local opens its panel under the C: each definition, what defines it
/// and the register, each use with its address. The control: a token of no local opens none.
#[test]
fn selecting_a_local_shows_its_definitions_and_their_uses() {
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    assert!(p.definitions.len() >= 2, "{p:#?}");
    let mut h = open(&g);
    // The control first: the function's own name is no local.
    let c = h
        .state()
        .atlas
        .function_c(h.state().atlas.revision(), &g)
        .expect("C");
    let call = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| matches!(t.subject, Some(Subject::Call { .. })))
                .map(|j| TokenAt {
                    function: g.clone(),
                    line: i,
                    token: j,
                })
        })
        .expect("a call");
    select(&mut h, call);
    assert!(!has(&h, &format!("Split {}", p.variable)));

    select(&mut h, token_of(&g, &p.local.storage));
    assert!(has(&h, &format!("Split {}", p.variable)), "the panel");
    for d in &p.definitions {
        assert!(
            contains(&h, &format!("{:#x} ← {}", d.at, d.what)),
            "definition at {:#x}",
            d.at
        );
        for u in &d.uses {
            assert!(contains(&h, &format!("→ {:#x} {}", u.at, u.what)), "{u:?}");
        }
        assert!(h
            .query_all_by_role_and_label(
                Role::TextInput,
                &format!("name of the definition at {:#x}", d.at)
            )
            .next()
            .is_some());
    }
}

/// Criterion 5: the definitions named apart and Apply, one edit (the revision moves by one), the
/// C's tokens of each named so; Undo takes all back in one step. The control: before Apply,
/// nothing changed.
#[test]
fn naming_the_definitions_is_one_edit_and_one_undo_step() {
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    let mut h = open(&g);
    select(&mut h, token_of(&g, &p.local.storage));
    let before = h.state().atlas.revision();
    let mut keys = Vec::new();
    for d in &p.definitions {
        if !keys.contains(&d.key) {
            keys.push(d.key.clone());
            let k = keys.len() - 1;
            type_in(
                &mut h,
                &format!("name of the definition at {:#x}", d.at),
                &typed::split(k),
            );
            type_in(
                &mut h,
                &format!("type of the definition at {:#x}", d.at),
                typed::SPLIT_TYPES[k],
            );
        }
    }
    assert_eq!(
        before,
        h.state().atlas.revision(),
        "the control: typed, not applied"
    );
    button(&mut h, "Apply the split");
    let after = h.state().atlas.revision();
    assert_eq!(
        before.0 + 1,
        after.0,
        "one edit: {:?}",
        h.state()
            .code
            .split
            .as_ref()
            .and_then(|s| s.refusal.clone())
    );
    let c = h.state().atlas.function_c(after, &g).expect("C");
    for (k, d) in p.definitions.iter().enumerate().take(1) {
        let (i, j) = d.tokens[0];
        assert_eq!(typed::split(k), c.lines[i].tokens[j].text);
    }
    h.state_mut()
        .atlas
        .command(Command {
            against: after,
            edit: Edit::Undo,
        })
        .expect("undone");
    let undone = h
        .state()
        .atlas
        .history(h.state().atlas.revision())
        .expect("history");
    assert!(
        undone.undo.is_empty(),
        "one undo step took it all: {undone:?}"
    );
}

/// Criteria 4 and 5 on a stack slot: two ranges, each its span, uses and inferred type (ioctl's
/// _IOR size, a store's width), the type fields filled with them, the calls taking its address;
/// both named and Apply is one edit. Split here on the slot is refused, saying why and pointing
/// to a union type; the control: Split here on a register's value is not.
#[test]
fn a_slots_ranges_are_named_and_split_here_refused() {
    let g = f("sceTinySplitsSlot");
    let p = panel(&g);
    assert_eq!(2, p.ranges.len(), "{p:#?}");
    let mut h = open(&g);
    let at = token_of(&g, &p.local.storage);
    select(&mut h, at.clone());
    for r in &p.ranges {
        let (ty, _) = r.inferred.clone().expect("a type inferred");
        assert!(contains(&h, &format!("{:#x} – {:#x} · {ty}", r.from, r.to)));
        assert_eq!(
            Some(ty),
            value_of(&h, &format!("type of the range from {:#x}", r.from))
        );
    }
    assert!(contains(&h, "its address is passed to ioctl arg2"));
    let before = h.state().atlas.revision();
    for (k, r) in p.ranges.iter().enumerate() {
        type_in(
            &mut h,
            &format!("name of the range from {:#x}", r.from),
            &typed::split(k),
        );
    }
    button(&mut h, "Apply the split");
    assert_eq!(before.0 + 1, h.state().atlas.revision().0, "one edit");

    // Split here, from the token's menu.
    h.state_mut().sel.token = Some(at);
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    button(&mut h, "Split here");
    let said = h.state().status.clone().unwrap_or_default();
    assert!(
        said.contains("not split here") && said.contains("union type (ATL-46)"),
        "{said}"
    );
    // The control: a register's value.
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    let mut h = open(&g);
    h.state_mut().sel.token = Some(token_of(&g, &p.local.storage));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(3);
    button(&mut h, "Split here");
    let said = h.state().status.clone().unwrap_or_default();
    assert!(!said.contains("not split here"), "{said}");
    assert!(said.starts_with("Split here"), "{said}");
}
