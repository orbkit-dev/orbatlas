//! ATL-55.7: the code view's blocks from hand-written view models, with no project, no recording
//! and no Atlas: the CodeView returns what the pointer did and acts on nothing, the TokenMenu
//! draws its fixed groups and lists an item it cannot offer with why, the HoverCard returns its
//! click and its links, the EditPanel says a refusal under its field, holds Apply where it is
//! refused and returns the fix chosen. Every check with its control.

use atlas_ui::atoms::Refusal;
use atlas_ui::blocks::code_view::{CodeToken, Ink, Look, Mark, Row, RowKind};
use atlas_ui::blocks::hover_card::CardRow;
use atlas_ui::blocks::token_menu::{MenuGroup, MenuItem};
use atlas_ui::blocks::{
    Chosen, CodeView, EditPanel, HoverAction, HoverCard, PanelAction, PanelField, PanelPart,
    TokenMenu,
};
use atlas_ui::gallery::prepare;
use atlas_ui::theme::Destination;
use egui::accesskit::Role;
use egui::{Id, Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

/// A harness over the boards' tokens, drawing `draw` every frame after the first, which sets them.
fn harness<S: 'static>(
    size: (f32, f32),
    state: S,
    mut draw: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> Harness<'static, S> {
    let mut fresh = true;
    let mut h = Harness::builder().with_size(size).build_ui_state(
        move |ui, s: &mut S| {
            if std::mem::take(&mut fresh) {
                prepare(ui.ctx());
                return;
            }
            draw(ui, s)
        },
        state,
    );
    h.run_steps(3);
    h
}

fn has<S>(h: &Harness<'_, S>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

// ---- CodeView.

/// What the code view returned, frame by frame, in words: what was clicked, right clicked,
/// toggled.
#[derive(Default)]
struct Code {
    did: Vec<String>,
}

const LINE: &[(&str, Ink)] = &[
    ("  iVar1 = ", Ink::Plain),
    ("tiny_copy", Ink::Call),
    ("(", Ink::Plain),
    ("param_2", Ink::Plain),
    (");", Ink::Plain),
];

fn code() -> Harness<'static, Code> {
    harness((600.0, 300.0), Code::default(), |ui, s: &mut Code| {
        let kinds = [RowKind::Line, RowKind::Fold, RowKind::Line];
        let out = CodeView::new(Id::new("test.code"), &kinds, 40).show(ui, |k| match k {
            1 => Row::Fold {
                label: "the compiler's stack protector · 6 lines folded".into(),
                folded: true,
            },
            _ => Row::Line {
                number: if k == 0 { 6 } else { 13 },
                tokens: LINE
                    .iter()
                    .map(|(text, ink)| CodeToken {
                        text,
                        ink: *ink,
                        look: Look::Plain,
                        link: *ink == Ink::Call,
                    })
                    .collect(),
                mark: if k == 0 { Mark::Step } else { Mark::None },
                tag: None,
            },
        });
        if let Some((i, j)) = out.clicked {
            s.did.push(format!("clicked {i} {j}"));
        }
        if let Some((i, j, _)) = out.secondary {
            s.did.push(format!("right {i} {j:?}"));
        }
        if let Some(i) = out.toggled {
            s.did.push(format!("toggled {i}"));
        }
    })
}

/// A click on a token, a right click on one and a click on a fold's line come back as what the
/// pointer did, by row and token; the view itself changes nothing (it has nothing to change: it
/// is given rows). The control: a press on a line's number is no token's.
#[test]
fn the_code_view_returns_what_the_pointer_did() {
    let mut h = code();
    assert!(h.state().did.is_empty(), "the view did something by itself");
    h.query_all_by_label("param_2")
        .next()
        .expect("drawn")
        .click();
    h.run_steps(2);
    h.query_all_by_label("tiny_copy")
        .last()
        .expect("drawn")
        .click_secondary();
    h.run_steps(2);
    h.get_by_label("▸ the compiler's stack protector · 6 lines folded")
        .click();
    h.run_steps(2);
    assert_eq!(
        h.state().did,
        vec!["clicked 0 3", "right 2 Some(1)", "toggled 1"]
    );
    // The control: the gutter's number.
    let mut h = code();
    let token = h
        .query_all_by_label("param_2")
        .next()
        .expect("drawn")
        .rect();
    // The line's number, in the gutter at the box's left.
    let gutter = egui::pos2(24.0, token.center().y);
    h.hover_at(gutter);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: gutter,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run_steps(2);
    assert!(h.state().did.is_empty(), "{:?}", h.state().did);
}

// ---- TokenMenu.

fn menu() -> Harness<'static, Vec<Chosen>> {
    harness((500.0, 600.0), Vec::new(), |ui, did: &mut Vec<Chosen>| {
        let chosen = TokenMenu::new("tiny_jump")
            .groups(vec![
                MenuGroup {
                    title: "Name",
                    items: vec![MenuItem::new("Accept tiny_target")
                        .detail("tiny_jump hands it on")
                        .hint(Some("proposed · Enter"))
                        .proposal(true)],
                },
                MenuGroup {
                    title: "Use",
                    items: vec![],
                },
                MenuGroup {
                    title: "Go",
                    items: vec![
                        MenuItem::new("Follow it")
                            .disabled(Some("it jumps to an address no function starts at")),
                        MenuItem::new("Keep its card open"),
                    ],
                },
            ])
            .show(ui);
        did.extend(chosen);
    })
}

/// The groups are drawn by their headings, an empty one left out; an item is chosen by its group
/// and its place; an item it cannot offer is listed with why and not chosen. The control: the
/// item beside it is.
#[test]
fn a_menu_draws_its_groups_and_lists_what_it_cannot_offer_with_why() {
    let mut h = menu();
    assert!(has(&h, "Name") && has(&h, "Go"));
    assert!(!has(&h, "Use"), "an empty group is drawn");
    let follow = h.get_by_role_and_label(Role::Button, "Follow it");
    assert!(
        follow.accesskit_node().is_disabled(),
        "Follow it is offered"
    );
    assert_eq!(
        follow.value().as_deref(),
        Some("it jumps to an address no function starts at")
    );
    follow.click();
    h.run_steps(2);
    assert!(h.state().is_empty(), "an item it cannot offer was chosen");
    h.get_by_role_and_label(Role::Button, "Keep its card open")
        .click();
    h.run_steps(2);
    assert_eq!(h.state(), &vec![Chosen { group: 1, item: 1 }]);
    h.get_by_role_and_label(Role::Button, "Accept tiny_target")
        .click();
    h.run_steps(2);
    assert_eq!(h.state()[1], Chosen { group: 0, item: 0 });
}

// ---- HoverCard.

fn card() -> Harness<'static, Vec<HoverAction>> {
    harness(
        (500.0, 500.0),
        Vec::new(),
        |ui, did: &mut Vec<HoverAction>| {
            let rows = [
                CardRow {
                    key: "+0x00",
                    value: "uint64_t first",
                    dim: false,
                    link: Some("uint64_t"),
                },
                CardRow {
                    key: "+0x08",
                    value: "8 bytes without a name",
                    dim: true,
                    link: None,
                },
            ];
            let (a, _) = HoverCard::new("libSceTiny · 16 bytes")
                .title(vec![
                    ("struct ", atlas_ui::blocks::hover_card::Ink::Keyword),
                    ("TinyPair", atlas_ui::blocks::hover_card::Ink::Strong),
                ])
                .rows(None, rows.to_vec(), 48.0)
                .footer("click: open it in Structures · move away: close")
                .show(ui);
            did.extend(a);
        },
    )
}

/// A click on the card returns the card's action, a click on a row's link that row; nothing
/// else. The control: a row that is no link returns nothing of its own.
#[test]
fn a_hover_card_returns_its_click_and_its_links() {
    let mut h = card();
    assert!(h.state().is_empty());
    h.get_by_role_and_label(Role::Button, "uint64_t first")
        .click();
    h.run_steps(2);
    assert_eq!(h.state(), &vec![HoverAction::Row(0)]);
    h.get_by_role_and_label(Role::Button, "struct TinyPair")
        .click();
    h.run_steps(2);
    assert_eq!(h.state()[1], HoverAction::Click);
    let gap = h.get_by_label("8 bytes without a name").rect().center();
    h.hover_at(gap);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: gap,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run_steps(2);
    // The row is the card's: a click there is the card's own.
    assert_eq!(h.state().last(), Some(&HoverAction::Click));
    assert!(!h.state().contains(&HoverAction::Row(1)));
}

// ---- EditPanel.

struct Panel {
    refused: bool,
    did: Vec<PanelAction>,
}

fn panel(refused: bool) -> Harness<'static, Panel> {
    harness(
        (420.0, 700.0),
        Panel {
            refused,
            did: Vec::new(),
        },
        |ui, p: &mut Panel| {
            let refusal = p.refused.then_some(Refusal {
                text: "The decompiler cannot put a 24-byte structure into an 8-byte register.",
                fixes: &["Use TinyObject * instead"],
            });
            let a = EditPanel::new(
                Id::new("test.panel"),
                "Rename or retype iVar1",
                Destination::Reading,
            )
            .parts(vec![
                PanelPart::Field(PanelField::new("name", "name", "obj").current(true)),
                PanelPart::Field(PanelField::new("type", "type", "TinyObject").refusal(refusal)),
            ])
            .apply("Apply", p.refused.then_some("pick a type that fits"))
            .changed(Some("3 lines change"))
            .show(ui);
            p.did.extend(a);
        },
    )
}

/// A refusal sits under the field that caused it with its fix, Apply cannot be pressed and says
/// why, and the fix chosen comes back by its field; the panel applies nothing. The control: not
/// refused, Apply is pressed and returned, and Esc cancels.
#[test]
fn an_edit_panel_says_a_refusal_at_its_field_and_holds_apply() {
    let mut h = panel(true);
    let input = h.get_by_role_and_label(Role::TextInput, "type").rect();
    let why = h
        .get_by_label("The decompiler cannot put a 24-byte structure into an 8-byte register.")
        .rect();
    assert!(
        why.top() >= input.bottom(),
        "the refusal is not under its field"
    );
    assert!(has(&h, "pick a type that fits"));
    let apply = h.get_by_role_and_label(Role::Button, "Apply");
    assert!(apply.accesskit_node().is_disabled());
    apply.click();
    h.run_steps(2);
    assert!(h.state().did.is_empty(), "a refused Apply was pressed");
    h.get_by_label("Use TinyObject * instead").click();
    h.run_steps(2);
    assert_eq!(h.state().did, vec![PanelAction::Fix("type".into(), 0)]);

    let mut h = panel(false);
    assert!(!has(&h, "pick a type that fits"));
    h.get_by_role_and_label(Role::Button, "Apply").click();
    h.run_steps(2);
    assert_eq!(h.state().did, vec![PanelAction::Apply]);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().did.last(), Some(&PanelAction::Cancel));
}
