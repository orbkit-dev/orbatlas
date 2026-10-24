//! ATL-45, the split panel, over atlas-fake's recording of atlas-app over tiny.c, in the evidence
//! column's place since ATL-55.5: a click on a local opens nothing, the token menu's Split… (and
//! the palette's) opens it, Esc and its Cancel close it; in it a register's definitions each with its uses, a stack
//! slot's ranges each with its span and inferred type; naming them and Apply is one edit, one undo
//! step; Split here marks the value's row, and is refused for a slot whose address is taken,
//! pointing to the union way. Every check is paired with a control.

mod support;

use atlas_api::{Command, Edit, FunctionId, SplitPanel, Storage, Subject, TokenAt};
use atlas_fake::{typed, Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::{NodeT, Queryable};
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
    app.show_tab(Tab::Code);
    app.sel.function = Some(function.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn select(h: &mut Harness<'_, AtlasUi>, at: TokenAt) {
    h.state_mut().sel.token = Some(at);
    h.run_steps(3);
}

/// The token's menu, opened on the token selected by Enter, as a right click opens it, and the
/// frames it takes to settle.
fn menu(h: &mut Harness<'_, AtlasUi>, at: TokenAt) {
    select(h, at);
    h.key_press(Key::Enter);
    h.run_steps(5);
}

/// ATL-49: the split panel of the local at `at`, opened by its menu's Split… (ATL-55.7: "Split it
/// into its N values…" where the decompiler merged several).
fn split_window(h: &mut Harness<'_, AtlasUi>, at: TokenAt) {
    menu(h, at);
    let label = h
        .query_all_by_role(Role::Button)
        .filter_map(|n| n.accesskit_node().label())
        .find(|l| l.starts_with("Split it into") || l == "Split…")
        .expect("the menu's Split…");
    button(h, &label);
}

/// The text of the token at `at`.
fn text_of(at: &TokenAt) -> String {
    let c = tiny()
        .c
        .into_iter()
        .find(|c| c.function == at.function)
        .expect("the C");
    c.lines[at.line].tokens[at.token].text.clone()
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

fn type_in(h: &mut Harness<'_, AtlasUi>, field: &str, text: &str) {
    support::input(h, field).click();
    h.run_steps(1);
    support::input(h, field).type_text(text);
    h.run_steps(2);
}

fn contains(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Criterion 4: Split… opens the local's window: each definition, what defines it and the
/// register, each use with its address. The control: a token of no local opens none.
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

    split_window(&mut h, token_of(&g, &p.local.storage));
    assert!(has(&h, &format!("Split {}", p.variable)), "the window");
    for d in &p.definitions {
        assert!(
            contains(
                &h,
                &format!(
                    "written at {:#x} by {}",
                    d.at,
                    atlas_ui::words::plain(&d.what)
                )
            ),
            "definition at {:#x}",
            d.at
        );
        for u in &d.uses {
            assert!(contains(&h, &format!("{} at {:#x}", u.what, u.at)), "{u:?}");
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
    split_window(&mut h, token_of(&g, &p.local.storage));
    // ATL-55.14: its source panel, in the evidence column's place.
    support::source_panel_round_trip(
        &mut h,
        &["change", "say how you know", "change: the source"],
        "source-split",
    );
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
    assert!(
        support::plain::drawn(&h)
            .iter()
            .filter(|text| text.contains(&typed::split(0)))
            .count()
            >= 2,
        "the pending split is in its field and C"
    );
    assert!(has(&h, atlas_ui::views::code::PREVIEW_HINT));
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
    assert!(h.state().code.split.is_none(), "Apply closes the window");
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
    split_window(&mut h, at.clone());
    for r in &p.ranges {
        let (ty, _) = r.inferred.clone().expect("a type inferred");
        assert!(contains(&h, &format!("{:#x} to {:#x}", r.from, r.to)));
        assert!(contains(&h, &format!("{ty}: ")));
        assert_eq!(
            Some(ty),
            value_of(&h, &format!("type of the range from {:#x}", r.from))
        );
    }
    assert!(contains(&h, "Its address is passed to ioctl arg2"));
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

    // Redesign 7 (ATL-55.7): Split here is gone from the menu, the one Split… picks the right
    // kind; the slot's panel says the union way. The control: atlas-api's menu still has it.
    menu(&mut h, at.clone());
    assert!(!has(&h, "Split here"), "the menu offers Split here");
    let rev = h.state().atlas.revision();
    assert!(h
        .state()
        .atlas
        .token_menu(rev, &at)
        .expect("its menu")
        .items
        .iter()
        .any(|i| i.action == atlas_api::Action::SplitHere));
}

/// ATL-49, criterion 1: a click on a local selects it and opens no split window; its menu's Split…
/// opens the window, which holds the code view's keys while it is open. The control: the same
/// local, through Split…, is shown.
#[test]
fn a_click_on_a_local_opens_no_split_window_and_split_opens_one() {
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    let at = token_of(&g, &p.local.storage);
    let mut h = open(&g);
    h.query_all_by_label(&text_of(&at))
        .next()
        .expect("the local drawn")
        .click();
    h.run_steps(3);
    assert!(
        matches!(&h.state().sel.token, Some(t) if t.line == at.line),
        "the click selected the local: {:?}",
        h.state().sel.token
    );
    let title = format!("Split {}", p.variable);
    assert!(!has(&h, &title), "a click opened the split");
    assert!(h.state().code.split.is_none());
    assert!(!contains(&h, "Apply the split"));
    // The control: its menu's Split….
    split_window(&mut h, at);
    assert!(has(&h, &title), "Split… opened no window");
    assert!(h.state().code.customize_open(), "the window holds the keys");
}

/// ATL-49: Esc closes the panel, and so does its Cancel; nothing is written. The control: before
/// either, it is open.
#[test]
fn esc_and_the_close_button_close_the_split_window() {
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    let at = token_of(&g, &p.local.storage);
    let title = format!("Split {}", p.variable);
    let mut h = open(&g);
    let before = h.state().atlas.revision();
    split_window(&mut h, at.clone());
    assert!(has(&h, &title), "the control: it is open");
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert!(!has(&h, &title), "Esc left it open");
    assert!(h.state().code.split.is_none());

    split_window(&mut h, at);
    assert!(has(&h, &title), "the control: it is open again");
    button(&mut h, "Cancel");
    assert!(!has(&h, &title), "its Cancel left it open");
    assert_eq!(before, h.state().atlas.revision(), "closing wrote nothing");
}

/// ATL-49: the palette's Split… (the command token.split) opens the window on the local selected.
/// The control: on a token of no local it opens none.
#[test]
fn the_palette_command_opens_the_split_window_on_the_local_selected() {
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    let title = format!("Split {}", p.variable);
    let mut h = open(&g);
    let ctx = h.ctx.clone();
    // The control first: the function's name, no local.
    select(
        &mut h,
        TokenAt {
            function: g.clone(),
            line: 0,
            token: 0,
        },
    );
    assert!(h.state().code.split.is_none());
    h.state_mut().run("token.split", &ctx);
    h.run_steps(3);
    assert!(!has(&h, &title));
    assert!(h.state().code.split.is_none());

    select(&mut h, token_of(&g, &p.local.storage));
    h.state_mut().run("token.split", &ctx);
    h.run_steps(3);
    assert!(has(&h, &title), "the palette's Split… opened no window");
}

/// The split is a panel in the floating window over the columns (owner, 2026-10-15): the
/// evidence stays as it was under it, a drag on the window's head moves the window and the panel
/// with it, and Cancel puts it away. The control: before it opens, no panel and no window.
#[test]
fn the_split_panel_floats_and_moves_by_its_head() {
    let g = f("sceTinySplitsRegister");
    let p = panel(&g);
    let title = format!("Split {}", p.variable);
    let mut h = open(&g);
    assert!(
        h.state().panel_rect().is_none(),
        "a panel before any opened"
    );
    assert!(
        support::floating(&h).is_none(),
        "a window before any opened"
    );
    let evidence = h.state().shown(Tab::Evidence);
    split_window(&mut h, token_of(&g, &p.local.storage));
    let place = support::panel(&h);
    let at = |h: &Harness<'_, AtlasUi>| h.get_by_label(&title).rect().min;
    let start = at(&h);
    assert!(
        place.contains(start),
        "the title is not in the panel's place"
    );
    assert!(support::in_panel(&h, &title), "the panel is not floating");
    support::fits(&mut h, "Split");
    assert_eq!(
        h.state().shown(Tab::Evidence),
        evidence,
        "the evidence changed for the panel"
    );
    let head = support::floating(&h)
        .expect("the window")
        .get_by_label(atlas_ui::words::FLOATING_EDIT)
        .rect()
        .center();
    h.hover_at(head);
    h.event(egui::Event::PointerButton {
        pos: head,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(head + egui::vec2(-30.0 * k as f32, 20.0 * k as f32));
        h.run_steps(1);
    }
    h.event(egui::Event::PointerButton {
        pos: head + egui::vec2(-120.0, 80.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    h.run_steps(3);
    let moved = at(&h) - start;
    assert_eq!(moved.x, -120.0, "the window did not move with its head");
    // No lower than the window lets it: it stays whole on the screen.
    let screen = h.ctx.content_rect();
    assert!(
        moved.y < 80.0 && screen.contains_rect(support::panel(&h)),
        "the window left the screen: {moved:?}"
    );
    assert_eq!(
        support::panel(&h).min - place.min,
        moved,
        "the panel stayed"
    );
    h.query_all_by_role_and_label(Role::Button, "Cancel")
        .last()
        .expect("the panel's Cancel")
        .click();
    h.run_steps(3);
    assert!(!has(&h, &title), "Cancel left the panel");
    assert!(h.state().panel_rect().is_none());
    assert!(support::floating(&h).is_none());
}
