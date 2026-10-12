//! ATL-66.8 (decision-20, PS4 and PS5 compared) over the recording of tiny's project measured on
//! PS4 and PS5 (atlas_fake::Fake::both: PS5's measurement planted with sceTinyTakesMode's floor of
//! two, a function on PS5 alone, and without the exports PS4's build alone adds): the context
//! line's Compare with puts the library on both platforms in Functions' columns, counted, each
//! row with how it compares and what each platform measures of it; a function picked shows what
//! the code measures otherwise on each, naming the fact, its C on both side by side, and the other
//! platform's entry taken in one step. Every check with its control.

mod support;

use atlas_api::{Compared, FunctionId, PlatformComparison};
use atlas_fake::Fake;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui::Key;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{has, shot};

type H = Harness<'static, AtlasUi>;

/// tiny's functions by their NIDs (atlas_app::tiny's TAKE_REFUSED, sceTinyTakesMode, and
/// TAKE_FROM_PS5, sceTinyStateSet). atlas-ui hashes no name.
const REFUSED: &str = "Zvyo9tPRsR8";
const FROM_PS5: &str = "daSK3+x2RDQ";
/// ATL-70: TAKE_CHANGED, sceTinyErrnoWrapper, taken by PS5 before PS4's entry changed.
const CHANGED: &str = "Fy0Ob1yWhY8";
/// ATL-73: TINY_PAGE, sceTinyTakesPath, named on PS4 alone and measured the same on PS5.
const PAGE: &str = "MJ0kZzetO8g";

fn id(nid: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: nid.into(),
    }
}

/// The window on `platform`, Functions open on `nid`, compared with `other` where given.
fn window(platform: &str, nid: &str, other: Option<&str>) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::both()));
    if platform != "ps4" {
        app.select_platform(platform);
    }
    app.show_tab(Tab::Code);
    app.sel.function = Some(id(nid));
    app.platform_compare = other.map(str::to_string);
    let mut h = support::harness_of(app);
    h.run_steps(8);
    h
}

fn comparison(h: &H, other: &str) -> PlatformComparison {
    let a = &h.state().atlas;
    a.platform_comparison(a.revision(), "libSceTiny", other)
        .expect("compared")
}

/// A row of the list as it is labelled: its name, how it compares, what each side measures.
fn row_label(c: &PlatformComparison, nid: &str) -> String {
    let f = c
        .functions
        .iter()
        .find(|f| f.function.function == nid)
        .expect("compared");
    let (mark, _) = words::platform_compared(f.compared, &f.facts, &c.platform, &c.other);
    let detail = words::row_facts(f.compared, &f.facts, &c.platform, &c.other);
    format!(
        "{}: {mark}; {detail}",
        words::entry(&f.name, &f.function, f.named)
    )
}

fn click(h: &mut H, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?}"))
        .click();
    h.run_steps(8);
}

fn says(h: &H, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

/// AC #1: the context line's Compare with opens the library on PS4 beside PS5: the counts on both,
/// on PS4 only and on PS5 only, each function marked, its facts on each platform beside it, the
/// one that differs naming its fact. Controls: before it is compared (and after Stop comparing)
/// Functions shows no comparison.
#[test]
fn the_library_opens_on_both_platforms_counted_and_each_row_marked() {
    let mut h = window("ps4", REFUSED, None);
    let c = comparison(&h, "ps5");
    let title = words::beside(&c);
    assert!(!has(&h, &title), "compared before it was asked");
    click(&mut h, "libSceTiny · PS4 11.00");
    click(&mut h, &format!("PS5 7.00 {}", words::SIDE_BY_SIDE));
    h.key_press(Key::Escape);
    h.run_steps(8);
    assert!(has(&h, &title), "the comparison is not open");
    assert!(says(&h, &words::platform_counts(&c)), "not counted");
    let count = |k: Compared| c.functions.iter().filter(|f| f.compared == k).count();
    assert!(count(Compared::Absent) > 0 && count(Compared::Only) > 0);
    assert!(count(Compared::Same) > 0 && count(Compared::Differs) > 0);
    for f in &c.functions {
        assert!(
            has(&h, &row_label(&c, &f.function.function)),
            "{} is not listed as it compares",
            f.name
        );
    }
    let mode = row_label(&c, REFUSED);
    assert!(
        mode.contains("differs: the least argument count"),
        "the fact that differs is not named: {mode}"
    );
    assert!(mode.contains("PS4 ") && mode.contains(" · PS5 "), "{mode}");
    assert!(says(&h, "· beside PS5"), "the context line does not say it");
    shot(&mut h, "platforms-list");
    click(&mut h, words::STOP_COMPARING);
    // Control: stopped, the comparison is gone and the step card is back.
    assert!(!has(&h, &title));
    assert!(h.state().platform_compare.is_none());
}

/// AC #2: the function picked on both shows what the code measures otherwise on each, the fact
/// named with each platform's value, what both measure alike, and its C on both side by side,
/// aligned. Control: a function measured alike has nothing measured otherwise; one on PS4 alone
/// has no C to compare.
#[test]
fn a_function_on_both_shows_its_facts_and_its_c_side_by_side() {
    let mut h = window("ps4", REFUSED, Some("ps5"));
    let c = comparison(&h, "ps5");
    assert!(has(&h, words::MEASURED_OTHERWISE));
    let floor = c
        .functions
        .iter()
        .find(|f| f.function.function == REFUSED)
        .and_then(|f| f.facts.iter().find(|x| x.fact == "arity floor"))
        .expect("the floor on both");
    assert!(floor.differs);
    assert!(
        says(
            &h,
            &format!(
                "PS4: {}   PS5: {}",
                words::fact_value("arity floor", &floor.here),
                words::fact_value("arity floor", &floor.there)
            )
        ),
        "each platform's value of the fact is not said"
    );
    assert!(says(&h, "the least argument count"));
    assert!(has(&h, words::MEASURED_ALIKE));
    // The C on both, side by side: the button folds it to one column.
    assert!(
        h.query_all_by_role_and_label(Role::Button, &words::side_by_side("PS5", true))
            .next()
            .is_some(),
        "the C is not side by side"
    );
    shot(&mut h, "platforms-differs");
    // Control: one measured alike.
    let same = c
        .functions
        .iter()
        .find(|f| f.compared == Compared::Same)
        .expect("one the same");
    click(&mut h, &row_label(&c, &same.function.function));
    assert!(!has(&h, words::MEASURED_OTHERWISE));
    // Control: one on PS4 alone has no C on PS5.
    let alone = c
        .functions
        .iter()
        .find(|f| f.compared == Compared::Absent)
        .expect("one on PS4 alone");
    click(&mut h, &row_label(&c, &alone.function.function));
    assert!(says(&h, &words::no_c_on("ps5")));
    assert!(has(&h, &words::measured_on("ps4")));
}

/// decision-20 from the view: PS5's entry of a function on both, which PS4 has none of, taken by
/// its one button, said done; offered no more. Control: on PS5 compared with PS4, PS4's entry of
/// sceTinyTakesMode is refused by PS5's measurement, in place, nothing taken.
#[test]
fn the_other_platform_s_entry_is_taken_from_the_comparison_in_one_step() {
    let mut h = window("ps4", FROM_PS5, Some("ps5"));
    let button = words::take_button("ps5");
    assert!(has(&h, &words::entry_on("ps5")));
    let before = h.state().atlas.revision();
    click(&mut h, &button);
    assert!(h.state().atlas.revision() != before, "nothing was taken");
    assert!(
        says(&h, "PS5's entry taken, its sources kept"),
        "the take is not said"
    );
    assert!(
        h.query_all_by_role_and_label(Role::Button, &button)
            .next()
            .is_none(),
        "offered again once taken"
    );
    shot(&mut h, "platforms-taken");
    let mut h = window("ps5", REFUSED, Some("ps4"));
    let at = h.state().atlas.revision();
    click(&mut h, &words::take_button("ps4"));
    assert!(
        says(&h, "measured integer lower bound is 2"),
        "not refused in place"
    );
    assert!(has(&h, "Nothing was taken."));
    assert_eq!(h.state().atlas.revision(), at);
    shot(&mut h, "platforms-refused");
}

/// ATL-70: the comparison says the same as the step card of an entry PS4 changed since PS5 took
/// it, and takes it again in one step. The control: once taken, Take it again is gone.
#[test]
fn an_entry_changed_since_it_was_taken_is_taken_again_from_the_comparison() {
    let mut h = window("ps5", CHANGED, Some("ps4"));
    assert!(says(&h, "PS4's entry changed since it was taken"));
    shot(&mut h, "platforms-changed");
    click(&mut h, words::take_again_button());
    assert!(says(&h, "PS4's entry taken"), "the take is not said");
    assert!(
        h.query_all_by_role_and_label(Role::Button, words::take_again_button())
            .next()
            .is_none(),
        "offered again once taken"
    );
}

/// `query` typed into the palette of `h` and Enter pressed.
fn palette(h: &mut H, query: &str) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::K);
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, atlas_ui::blocks::palette::FIELD_NAME)
        .type_text(query);
    h.run_steps(4);
    h.key_press(Key::Enter);
    h.run_steps(8);
}

/// ATL-71: the palette's Compare with PS5 opens the comparison the context line's pick opens, and
/// on PS5 Compare with PS4 does. The controls: the session's own platform is not offered, and a
/// project of one platform offers neither.
#[test]
fn the_palette_opens_the_comparison_with_the_other_platform() {
    let mut h = window("ps4", FROM_PS5, None);
    assert!(!h.state().enabled("view.compare-ps4"), "its own platform");
    palette(&mut h, "Compare with PS5");
    assert_eq!(h.state().platform_compare.as_deref(), Some("ps5"));
    assert!(
        has(&h, "PS4 11.00 beside PS5 7.00"),
        "the comparison is not open"
    );
    shot(&mut h, "palette-compare");
    let mut h = window("ps5", FROM_PS5, None);
    palette(&mut h, "Compare with PS4");
    assert_eq!(h.state().platform_compare.as_deref(), Some("ps4"));
    // Control: a project of PS4 alone (atlas_fake::Fake::stale), nothing to compare with.
    let mut app = AtlasUi::new(Box::new(Fake::stale()));
    app.show_tab(Tab::Code);
    let mut h = support::harness_of(app);
    h.run_steps(6);
    assert!(!h.state().enabled("view.compare-ps5"));
    palette(&mut h, "Compare with PS5");
    assert_eq!(h.state().platform_compare, None);
}

/// ATL-73: the comparison offers PS4's entry to take to PS5 as the step card does, and takes it
/// in one step. The control: once taken there, it is offered no more.
#[test]
fn this_entry_is_taken_to_the_other_platform_from_the_comparison() {
    let mut h = window("ps4", PAGE, Some("ps5"));
    let button = words::send_button("ps5");
    assert!(has(&h, &button), "not offered");
    click(&mut h, &button);
    assert!(says(&h, "This entry taken to PS5"), "the take is not said");
    let a = &h.state().atlas;
    assert_eq!(a.unsaved(a.revision()).expect("unsaved").edits(), 1);
    assert!(
        h.query_all_by_role_and_label(Role::Button, &button)
            .next()
            .is_none(),
        "offered again once taken"
    );
    shot(&mut h, "platforms-taken-there");
}
