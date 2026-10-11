//! ATL-55.11, board `Firmware`, over tiny's recordings with 9.00 planted beside 11.00 (tiny and
//! the owner's store hold one firmware): the context line opens what is looked at; another
//! firmware read takes Functions' columns, its functions marked and nothing to name, with the way
//! back; another compared marks the queue, the result and the code, until Stop comparing. Every
//! check with its control.

mod support;

use atlas_fake::Fake;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::firmware::{named, two_firmwares, OTHER};
use support::has;

type H = Harness<'static, AtlasUi>;

fn window(fake: Fake) -> H {
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(named("sceTinyPassesSecond"));
    let mut h = support::harness_of(app);
    h.run_steps(6);
    h
}

fn click(h: &mut H, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?}"))
        .click();
    h.run_steps(5);
}

fn pick(h: &mut H, label: &str) {
    click(h, "libSceTiny · PS4 11.00");
    click(h, label);
    h.key_press(Key::Escape);
    h.run_steps(5);
}

#[test]
fn another_firmware_read_lists_its_functions_marked_and_names_nothing() {
    let mut h = window(two_firmwares());
    pick(&mut h, &format!("{OTHER} {}", words::OTHER_FIRMWARE));
    assert!(has(&h, &words::looking_at(OTHER)));
    assert!(has(&h, &words::functions_in(OTHER)));
    for (name, mark) in [
        (
            "sceTinyTakesPath",
            words::compared(atlas_api::Compared::Same, "11.00", OTHER).0,
        ),
        ("sceTinyTakesMode", format!("not in {OTHER}")),
    ] {
        assert!(
            has(&h, &format!("{name}: {mark}")),
            "{name} is not marked {mark}"
        );
    }
    // Nothing can be named: no step card, no button to accept.
    assert!(
        h.query_all_by_role_and_label(Role::Button, "Accept sceTinyPassesSecond")
            .next()
            .is_none(),
        "a step can be taken while another firmware is read"
    );
    click(&mut h, &words::back_to("11.00"));
    assert!(!has(&h, &words::looking_at(OTHER)));
    // Control: the step card is back with the project's firmware.
    assert!(h
        .query_all_by_role_and_label(Role::Button, "Accept sceTinyPassesSecond")
        .next()
        .is_some());
}

#[test]
fn another_firmware_compared_marks_the_queue_the_result_and_the_code() {
    let mut h = window(two_firmwares());
    pick(&mut h, &format!("{OTHER} {}", words::MARKS_DIFFERS));
    assert_eq!(
        h.state()
            .version
            .as_ref()
            .and_then(|v| v.compare.as_deref()),
        Some(OTHER)
    );
    assert!(
        has(&h, &words::code_differs(OTHER, 2)),
        "the code says nothing compared"
    );
    assert!(
        h.query_all_by_label_contains(&format!("At {OTHER} the code measures otherwise"))
            .next()
            .is_some(),
        "the result says nothing compared"
    );
    assert_eq!(
        h.state().functions.marks.len(),
        4,
        "the queue's functions are not marked"
    );
    click(&mut h, words::STOP_COMPARING);
    assert_eq!(
        h.state().version.as_ref().and_then(|v| v.compare.clone()),
        None
    );
    // Control: compared with nothing, nothing is marked.
    assert!(!has(&h, &words::code_differs(OTHER, 2)));
    assert!(h.state().functions.marks.is_empty());
}

#[test]
fn control_one_firmware_offers_nothing_to_read_or_compare() {
    let mut h = window(Fake::tiny());
    click(&mut h, "libSceTiny · PS4 11.00");
    assert!(has(&h, &format!("11.00 {}", words::OWN_FIRMWARE)));
    assert!(
        h.query_all_by_label_contains(words::OTHER_FIRMWARE)
            .next()
            .is_none(),
        "another firmware offered with one in the store"
    );
    assert!(h
        .query_all_by_label_contains(words::MARKS_DIFFERS)
        .next()
        .is_none());
}
