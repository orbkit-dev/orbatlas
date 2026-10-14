//! ATL-23: a rest on a type or a field in the C opens its card, over atlas-fake's recording of
//! atlas-app over tiny.c (recordings/tiny.json), by accessibility label: tiny's annotations/ lay
//! the structure TinyPair over sceTinyStoresPair's stack local, whose fields the C writes. A rest
//! on TinyPair shows its fields with their types and where the layout comes from; a rest on the
//! field `second` shows its type, offset and size; a type of the card is a link to its own card;
//! a type nothing describes says so. Every check is paired with a control: a token that is no type
//! opens nothing; and over a slow project, a rest while the card is Loading opens it once answered.

mod support;

use std::time::Duration;

use atlas_api::{FunctionId, TypeShape};
use atlas_fake::Fake;
use atlas_ui::components::type_card::{field_head, from_line};
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use support::probe::Probe;
use support::{harness_sized, has};

/// sceTinyStoresPair, by its NID: the function of tiny's recording whose C names TinyPair.
fn stores_pair() -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| {
            c.lines
                .iter()
                .flat_map(|l| &l.tokens)
                .any(|t| t.text == "TinyPair")
        })
        .map(|c| c.function.clone())
        .expect("tiny's recording has a C naming TinyPair")
}

const SIZE: (f32, f32) = (1440.0, 1200.0);

fn open(app: AtlasUi) -> Harness<'static, AtlasUi> {
    let mut app = app;
    app.show_tab(Tab::Code);
    app.sel.function = Some(stores_pair());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn tiny() -> Harness<'static, AtlasUi> {
    open(AtlasUi::new(Box::new(Fake::tiny())))
}

/// A field's row on a type card (ATL-55.7, board `Menus`): its type and its name.
fn field_row(name: &str) -> String {
    format!("uint64_t {name}")
}

fn contains(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// The pointer rested on the first token labelled `label`, past the delay.
fn rest_on(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .hover();
    h.run_steps(1);
    // The delay is 0.4 s; a step is 1/60 s.
    h.run_steps(30);
}

/// The last token labelled `label`: a field after `.`, not the declaration's.
fn rest_on_last(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .last()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .hover();
    h.run_steps(31);
}

#[test]
fn a_rest_on_a_structure_shows_its_fields_their_types_and_its_source() {
    let mut h = tiny();
    // Control: before the rest, no card.
    assert!(!has(&h, &field_row("first")));
    rest_on(&mut h, "TinyPair");
    assert!(h.state().code.card_open(), "no card opened");
    for row in ["first", "second"] {
        assert!(has(&h, &field_row(row)), "no row {row}");
    }
    assert!(
        h.query_all_by_role(Role::Button)
            .filter(|n| n
                .accesskit_node()
                .label()
                .is_some_and(|l| l.starts_with("uint64_t ")))
            .count()
            >= 2,
        "the fields' types are not links"
    );
    assert!(contains(&h, "16 bytes"));
    assert!(contains(
        &h,
        &atlas_ui::words::plain(&from_line(
            "annotations/ps4/11.00/libSceTiny.yaml (decision-38)"
        ))
    ));
    let (card, field) = h.state().code.type_card_shown().expect("a type card");
    assert_eq!(None, field);
    let card = card.as_ref().expect("answered");
    assert_eq!(TypeShape::Structure, card.shape);
    assert_eq!(
        vec![(0, "first", "uint64_t"), (8, "second", "uint64_t")],
        card.fields
            .iter()
            .map(|f| (f.offset, f.name.as_str(), f.ty.as_str()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_rest_on_a_field_shows_its_type_offset_size_and_structure() {
    let mut h = tiny();
    rest_on_last(&mut h, "second");
    assert!(
        contains(&h, &field_head("second", "TinyPair")),
        "no field's line"
    );
    assert!(contains(&h, "uint64_t at +0x8, 8 bytes"));
    let (card, field) = h.state().code.type_card_shown().expect("a type card");
    assert_eq!(Some(&("second".to_string(), 8)), field);
    let card = card.as_ref().expect("answered");
    assert_eq!("uint64_t", card.field(8, "second").expect("the field").ty);
    // Control: the other field's line is not drawn.
    assert!(!contains(&h, &field_head("first", "TinyPair")));
}

#[test]
fn a_type_of_the_card_is_a_link_to_its_own_card() {
    let mut h = tiny();
    rest_on(&mut h, "TinyPair");
    let link = h
        .query_all_by_role_and_label(Role::Button, "uint64_t first")
        .next()
        .expect("a link to uint64_t")
        .rect()
        .center();
    // The pointer onto the card first, as a person moves it: the card stays.
    h.hover_at(link);
    h.run_steps(2);
    h.query_all_by_role_and_label(Role::Button, "uint64_t first")
        .next()
        .expect("the link")
        .click();
    h.run_steps(3);
    let (card, _) = h.state().code.type_card_shown().expect("a type card");
    let card = card.as_ref().expect("answered");
    assert_eq!("uint64_t", card.name);
    assert_eq!(TypeShape::Typedef, card.shape);
    assert_eq!(Some("uint8"), card.base.as_deref());
    assert!(contains(&h, "base type uint8"));
    // Control: the structure's rows are gone with its card.
    assert!(!has(&h, &field_row("first")));
}

#[test]
fn a_type_of_the_decompilers_own_is_said_to_be_its_own() {
    let mut h = tiny();
    rest_on(&mut h, "unkbyte7");
    let (card, _) = h.state().code.type_card_shown().expect("a type card");
    let card = card.as_ref().expect("answered");
    assert_eq!(TypeShape::Base, card.shape);
    // unkbyte7 is decomp's own: sized by its name, and never laid out.
    assert_eq!(Some(7), card.size);
    assert!(card.fields.is_empty());
    assert!(contains(&h, &from_line(&card.from)));
}

/// What atlas-app answers for a name nothing describes (ATL-23), planted for the one type of the
/// recording, so the card is seen to say it rather than guess.
#[test]
fn a_type_nothing_describes_says_so() {
    let says = "nothing the decompiler was told describes `unkbyte7`";
    let mut r = Fake::tiny().recording().clone();
    for (at, card) in &mut r.code_views.types {
        if at.name == "unkbyte7" {
            *card = Ok(atlas_api::TypeCard {
                name: at.name.clone(),
                shape: TypeShape::Unknown,
                size: None,
                fields: vec![],
                chain: vec![],
                base: None,
                values: vec![],
                from: says.into(),
                why: None,
                note: None,
            });
        }
    }
    let mut h = open(AtlasUi::new(Box::new(Fake::new(r))));
    rest_on(&mut h, "unkbyte7");
    assert!(contains(&h, &from_line(says)), "the card does not say so");
    assert!(has(&h, "not described"));
    // Control: the recording's own answer for it says something else.
    let mut h = tiny();
    rest_on(&mut h, "unkbyte7");
    assert!(!contains(&h, &from_line(says)));
}

#[test]
fn control_a_token_that_is_no_type_opens_nothing() {
    let mut h = tiny();
    // `pair`, the local: a local opens no card.
    rest_on(&mut h, "pair");
    assert!(!h.state().code.card_open(), "a local opened a card");
    assert!(h.state().code.type_card_shown().is_none());
}

#[test]
fn a_rest_while_the_card_is_loading_opens_it_once_answered() {
    let slow = Duration::from_millis(400);
    let (probe, asked) = Probe::new(Fake::tiny(), slow);
    let app = AtlasUi::in_background(Box::new(probe), None, atlas_ui::cache::BUDGET);
    let mut h = open(app);
    support::probe::quiet(&mut h, &asked, slow);
    h.query_all_by_label("TinyPair")
        .next()
        .expect("drawn")
        .hover();
    h.run_steps(31);
    // Control: the card was Loading when it opened.
    let (card, _) = h.state().code.type_card_shown().expect("a type card");
    assert!(
        atlas_ui::cache::loading(card),
        "the card answered at once: {card:?}"
    );
    support::probe::quiet(&mut h, &asked, slow);
    assert!(has(&h, &field_row("second")), "the card never answered");
}
