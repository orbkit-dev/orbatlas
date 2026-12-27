//! Informational call hovers survive an unresolved destination, in C and listing.
//! CPU accessibility harnesses; the resolved function and removed-answer cases are controls.
mod support;

use atlas_api::{CallAt, FunctionId, View};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::{
    kittest::{NodeT, Queryable},
    Harness,
};

fn open(view: View, remove_answer: bool) -> (Harness<'static, AtlasUi>, CallAt) {
    let mut recording = Fake::tiny().recording().clone();
    let (call, _) = match view {
        View::C => &recording.cards,
        View::Listing => &recording.code_views.listing_cards,
    }
    .iter()
    .find(|(_, card)| card.as_ref().is_ok_and(|c| c.name == "sceTinyLogf"))
    .expect("unresolved import's informational card");
    let call = call.clone();
    let cards = match view {
        View::C => &mut recording.cards,
        View::Listing => &mut recording.code_views.listing_cards,
    };
    if remove_answer {
        cards.retain(|(at, _)| at != &call);
    } else {
        cards
            .iter_mut()
            .find(|(at, _)| at == &call)
            .unwrap()
            .1
            .as_mut()
            .unwrap()
            .doc = Some("Synthetic callee note".into());
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(call.function.clone());
    app.code.view = view;
    app.code.hover_delay = 0.0;
    let mut h = Harness::builder()
        .with_size((1440.0, 1800.0))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(5);
    (h, call)
}

fn pin_and_click(h: &mut Harness<'_, AtlasUi>, name: &str) {
    support::right_click(h, name);
    h.query_all_by_role_and_label(Role::Button, "Keep its card open")
        .next()
        .expect("keep card")
        .click();
    h.run_steps(5);
    let title = format!("{name}(");
    let rect = h
        .query_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.contains(&title))
        })
        .expect("call card button")
        .rect();
    // Click the card's padding, away from its source chip and argument rows.
    let pos = rect.right_bottom() - egui::vec2(6.0, 6.0);
    h.hover_at(pos);
    h.run_steps(2);
    support::press_at(h, pos);
    h.run_steps(4);
}

#[test]
fn unresolved_hover_keeps_state_source_and_arguments_without_following_with_controls() {
    for view in [View::C, View::Listing] {
        for remove_answer in [false, true] {
            let (mut h, call) = open(view, remove_answer);
            let rev = h.state().atlas.revision();
            let card = if view == View::C {
                h.state().atlas.call_card(rev, &call)
            } else {
                h.state().atlas.listing_card(rev, &call)
            };
            let token = h
                .query_all_by_label("sceTinyLogf")
                .last()
                .expect("call token")
                .rect();
            h.hover_at(token.center());
            h.run_steps(5);
            assert!(h.state().code.card_open());
            let drawn = support::plain::drawn(&h).join("\n");
            assert_eq!(
                drawn.contains("right click: more · move away: close"),
                !remove_answer
            );
            assert_eq!(drawn.contains("Synthetic callee note"), !remove_answer);
            if remove_answer {
                assert!(card.is_err());
                assert!(!drawn.contains("at this call"));
                continue;
            }
            let card = card.unwrap();
            assert!(card.callee.is_none());
            assert!(!card.followable);
            assert!(
                drawn.contains(&atlas_ui::words::plain(&card.state)),
                "{drawn}"
            );
            assert!(
                drawn.contains(&atlas_ui::words::plain(&card.from)),
                "{drawn}"
            );
            assert!(!drawn.contains("click: follow it"));
            if view == View::C {
                assert!(drawn.contains("at this call"), "{drawn}");
                assert!(drawn.contains("0x21a4"), "{drawn}");
                // The row is drawn twice: once in C and again in the card.
                assert!(h.query_all_by_label("mode").count() >= 2);
            }
            let place = format!("{} · {}", card.library, card.function);
            let card_place = h
                .query_all_by_label(&place)
                .last()
                .expect("card place")
                .rect();
            h.hover_at(card_place.center());
            h.run_steps(50);
            assert!(support::plain::drawn(&h).join("\n").contains(&card.follow));
            // Clicking an informational card must not navigate.
            pin_and_click(&mut h, "sceTinyLogf");
            assert_eq!(h.state().sel.function.as_ref(), Some(&call.function));
            assert!(h.state().code.followed.is_none());
            assert!(h.state().code.back.is_empty());
        }
        // A resolved function retains a real destination and the follow action.
        let (mut h, _) = open(view, false);
        let before = h.state().sel.function.clone();
        let token = h
            .query_all_by_label("sceTinyTakesBuffer")
            .last()
            .expect("resolved call")
            .rect();
        h.hover_at(token.center());
        h.run_steps(5);
        let drawn = support::plain::drawn(&h).join("\n");
        assert!(drawn.contains("click: follow it"), "{drawn}");
        pin_and_click(&mut h, "sceTinyTakesBuffer");
        assert_eq!(h.state().sel.function, before);
        assert_eq!(
            h.state().code.followed,
            Some(FunctionId::base("libSceTiny", "y8KQ-PJxzxI")),
            "{view:?}: status {:?}, refusal {:?}, card {}",
            h.state().status,
            h.state().code.refusal,
            h.state().code.card_open()
        );
    }
}

/// atl-107.71: a call's card declares a function pointer around its name, as a parameter and as what
/// the callee returns. The controls: a plain pointer and a value, beside their names.
#[test]
fn a_calls_card_writes_the_name_inside_a_function_pointer_with_plain_controls() {
    let shown = |returns: &str, ty: &str| {
        let mut recording = Fake::tiny().recording().clone();
        let (call, card) = recording
            .cards
            .iter_mut()
            .find(|(_, card)| card.as_ref().is_ok_and(|c| c.name == "sceTinyTakesBuffer"))
            .expect("a resolved call's card");
        let function = call.function.clone();
        card.as_mut().unwrap().signature = Some(atlas_api::Signature {
            returns: returns.into(),
            params: vec![
                atlas_api::Param {
                    ty: ty.into(),
                    name: "start".into(),
                },
                atlas_api::Param {
                    ty: "int32_t".into(),
                    name: "count".into(),
                },
            ],
            variadic: false,
        });
        let mut app = AtlasUi::new(Box::new(Fake::new(recording)));
        app.show_tab(Tab::Code);
        app.sel.function = Some(function);
        app.code.hover_delay = 0.0;
        let mut h = support::harness_sized(app, (1440.0, 900.0));
        h.run_steps(5);
        let token = h
            .query_all_by_label("sceTinyTakesBuffer")
            .last()
            .expect("the call")
            .rect();
        h.hover_at(token.center());
        h.run_steps(8);
        assert!(h.state().code.card_open());
        support::shot(&mut h, &format!("call-card-{}", ty.matches('(').count()));
        support::plain::drawn(&h).join("\n")
    };
    for (returns, ty, line) in [
        (
            "void (*)(int32_t)",
            "void *(*)(void *)",
            "void (*sceTinyTakesBuffer(void *(*start)(void *), int32_t count))(int32_t)",
        ),
        (
            "int32_t",
            "const void *",
            "int32_t sceTinyTakesBuffer(const void *start, int32_t count)",
        ),
    ] {
        let drawn = shown(returns, ty);
        assert!(support::plain::normal(&drawn).contains(line), "{drawn}");
    }
}
