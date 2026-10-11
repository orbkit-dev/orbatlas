//! ATL-30: a function's summary card above its C, over atlas-fake's recording of atlas-app over
//! tiny.c (recordings/tiny.json): tiny_device_init's card lists the string it loads, exit among
//! the calls that may not return, and sceTinyDeviceSize passing it to pthread_once; a click on an
//! entry goes to its line, or follows to the function it names, the way back kept. Every check is
//! paired with a control: sceTinyDeviceSize's card lists no call that may not return, and the
//! listing draws no card.

mod support;

use atlas_api::{Atlas, FunctionC, SummaryKind, View};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_sized, has, shot};

const SIZE: (f32, f32) = (1440.0, 1200.0);
/// ATL-55.7: the card above the C became one line; ATL-55.12b: a click on it lists every fact
/// under it (the evidence column keeps to the step).
const CARD: &str = atlas_ui::views::evidence::FACTS;

fn c_named(pick: impl Fn(&FunctionC) -> bool) -> FunctionC {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| pick(c))
        .cloned()
        .expect("tiny's recording has the C")
}

fn device_size() -> FunctionC {
    c_named(|c| c.name == "sceTinyDeviceSize")
}

fn init() -> FunctionC {
    let target = device_size()
        .lines
        .iter()
        .flat_map(|l| &l.calls)
        .find(|k| k.passed)
        .and_then(|k| k.target.clone())
        .expect("the init passed");
    c_named(|c| c.function == target)
}

fn open(c: &FunctionC) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::tiny()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(c.function.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn button(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?}"))
        .click();
    h.run_steps(3);
}

/// The card lists the facts; the string's entry selects its line, the passer's follows to it and
/// back returns.
#[test]
fn the_card_lists_facts_and_each_entry_leads_somewhere() {
    let c = init();
    let fake = Fake::tiny();
    let card = fake
        .summary(fake.revision(), &c.function)
        .expect("its card");
    let string = card
        .sections
        .iter()
        .find(|s| s.kind == SummaryKind::Strings)
        .and_then(|s| s.entries.first())
        .cloned()
        .expect("a string");
    let mut h = open(&c);
    assert!(has(&h, CARD), "no facts' line over the C");
    // Control: folded, the list is not drawn.
    assert!(!has(&h, "summary: exit"));
    button(&mut h, CARD);
    for label in [
        "summary: \"/dev/tiny%d\"",
        "summary: exit",
        "summary: sceTinyDeviceSize passes it to pthread_once",
    ] {
        assert!(
            h.query_all_by_role_and_label(Role::Button, label)
                .next()
                .is_some(),
            "no entry {label}"
        );
    }
    shot(&mut h, "summary-card");
    button(&mut h, "summary: \"/dev/tiny%d\"");
    assert_eq!(
        string.line,
        h.state().sel.token.as_ref().map(|t| t.line),
        "the string's line selected"
    );
    assert_eq!(Some(c.function.clone()), h.state().sel.function);
    button(
        &mut h,
        "summary: sceTinyDeviceSize passes it to pthread_once",
    );
    // ATL-55.7: read as a call followed is; the step stays on the function worked on.
    assert_eq!(Some(device_size().function), h.state().code.followed);
    assert_eq!(Some(c.function.clone()), h.state().sel.function);
    button(&mut h, atlas_ui::views::code::BACK);
    assert_eq!(None, h.state().code.followed);
}

/// The controls: sceTinyDeviceSize's card names nothing that may not return, and the listing
/// draws no card.
#[test]
fn a_card_lists_only_what_its_code_does() {
    let mut h = open(&device_size());
    assert!(has(&h, CARD));
    button(&mut h, CARD);
    assert!(
        h.query_all_by_role_and_label(Role::Button, "summary: exit")
            .next()
            .is_none(),
        "sceTinyDeviceSize may not return?"
    );
    // The facts' one line over the C (board `Main`); the listing draws none.
    let fake = Fake::tiny();
    let line = atlas_ui::views::code::facts(
        &fake
            .summary(fake.revision(), &device_size().function)
            .expect("its facts"),
    )
    .expect("a line of facts");
    let drawn = |h: &Harness<'_, AtlasUi>| support::plain::drawn(h).contains(&line);
    assert!(drawn(&h), "no facts over the C");
    h.state_mut().code.view = View::Listing;
    h.run_steps(3);
    assert!(!drawn(&h), "the listing draws the facts");
    assert!(!has(&h, CARD));
}

/// ATL-55.13: each section of the facts is worded by its kind, by atlas-ui, never by the backend's
/// title ("reached by (this image)", "syscalls (measured/, ABI-5)"). The control: the backend's
/// titles are there in the answer, so a list that drew them would be found.
#[test]
fn the_facts_are_worded_by_their_kind_not_by_the_backend_s_title() {
    let c = init();
    let fake = Fake::tiny();
    let card = fake
        .summary(fake.revision(), &c.function)
        .expect("its card");
    let reached = card
        .sections
        .iter()
        .find(|s| s.kind == SummaryKind::Reached)
        .expect("who reaches it");
    assert!(reached.title.contains("this image"), "{}", reached.title);
    let mut h = open(&c);
    button(&mut h, CARD);
    for s in &card.sections {
        let words = atlas_ui::words::summary_section(s.kind);
        assert!(has(&h, words), "no {words:?}");
        if s.title != words {
            assert!(
                !has(&h, &s.title),
                "the backend's title {:?} is drawn",
                s.title
            );
        }
    }
    assert_ne!(
        reached.title,
        atlas_ui::words::summary_section(reached.kind)
    );
}
