//! ATL-66.7 (decision-20, an entry taken across platforms in one step) over the recording of
//! tiny's project measured on PS4 and PS5 (atlas_fake::Fake::both): where the other platform's
//! entry of a function is offered, the step card says what it holds beside that side, and one
//! button takes it; taken, the side says so and offers it no more; a take PS5's measurement
//! refuses is said in place, nothing taken. Every check with its control.

mod support;

use atlas_api::FunctionId;
use atlas_fake::Fake;
use atlas_ui::{words, AtlasUi, Tab};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, has, shot};

type H = Harness<'static, AtlasUi>;

/// The functions the recording is about, by their NIDs (atlas_app::tiny's TAKE_FROM_PS5,
/// sceTinyStateSet; TAKE_REFUSED, sceTinyTakesMode; TINY_PAGE, sceTinyTakesPath; and
/// sceTinyTakesBuffer, which both platforms name otherwise). atlas-ui hashes no name.
const FROM_PS5: &str = "daSK3+x2RDQ";
const REFUSED: &str = "Zvyo9tPRsR8";
const PAGE: &str = "MJ0kZzetO8g";
const BUFFER: &str = "y8KQ-PJxzxI";
/// ATL-70: TAKE_CHANGED, sceTinyErrnoWrapper, which PS5 took from PS4 before PS4's entry changed.
const CHANGED: &str = "Fy0Ob1yWhY8";

fn id(nid: &str) -> FunctionId {
    FunctionId::base("libSceTiny", nid)
}

/// The step card of `name`, on `platform`.
fn card(name: &str, platform: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::both()));
    if platform != "ps4" {
        app.select_platform(platform);
    }
    let mut h = harness_of(app);
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Code);
    h.state_mut().sel.function = Some(id(name));
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(8);
    h
}

fn take_button(h: &H, platform: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, &words::take_button(platform))
        .next()
        .is_some()
}

fn press(h: &mut H, platform: &str) {
    h.query_all_by_role_and_label(Role::Button, &words::take_button(platform))
        .next()
        .unwrap_or_else(|| panic!("no {platform:?} take offered"))
        .click();
    h.run_steps(8);
}

fn says(h: &H, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

fn here(h: &H, name: &str) -> Option<atlas_api::HereHolds> {
    let a = &h.state().atlas;
    a.other_sides(a.revision(), &id(name))
        .ok()?
        .into_iter()
        .find_map(|s| s.entry)
        .map(|e| e.here)
}

/// AC #1, PS5 to PS4: the entry PS5 settled for sceTinyStateSet, which PS4 has none of, is offered
/// on PS4's card and taken by its one button; taken, the side says so and offers no button. The
/// control: sceTinyTakesMode, which PS5 has no entry of, offers nothing.
#[test]
fn the_other_platform_s_entry_is_taken_from_the_step_card_in_one_click() {
    let mut h = card(FROM_PS5, "ps4");
    assert!(has(&h, "PS5 7.00"), "no other platform on the card");
    assert!(
        says(&h, "its entry there: the return type, 1 parameter"),
        "what the entry holds is not said"
    );
    assert!(take_button(&h, "ps5"), "the take is not offered");
    // atl-107.68: the entry is not ready there, so its reading here is not checked yet.
    assert!(
        says(&h, &atlas_api::words::take_not_checked("PS5", "PS4")),
        "the offer does not say its reading is not checked"
    );
    assert!(!says(&h, "Needs a reading in this platform's image"));
    shot(&mut h, "take-offered");
    press(&mut h, "ps5");
    shot(&mut h, "take-taken");
    assert_eq!(here(&h, FROM_PS5), Some(atlas_api::HereHolds::Taken));
    assert!(!take_button(&h, "ps5"), "offered again once taken");
    assert!(!says(&h, "has not been checked yet"));
    assert!(says(&h, words::TAKEN_READING));
    assert!(
        says(&h, "This platform's entry is PS5's, taken"),
        "the side does not say it is taken"
    );
    assert!(
        says(&h, "PS5's entry taken:"),
        "the strip does not say what the take did"
    );
    assert!(
        says(&h, "Needs a reading in this platform's image"),
        "the take hides what stays open"
    );
    // Control: no entry there, nothing offered.
    let h = card(REFUSED, "ps4");
    assert!(has(&h, "PS5 7.00"));
    assert!(!take_button(&h, "ps5"));
    assert!(!says(&h, "Needs a reading in this platform's image"));
    assert!(!says(&h, "has not been checked yet"));
}

/// atl-107.68: the card of each direction's offer says that its reading is not checked yet, whose
/// entry is to be marked ready and where the reading is; checked, what it leaves to read; and where
/// the C could not be read, that. The control: checked with nothing left to read, it says none.
#[test]
fn an_offer_not_checked_yet_says_so_and_a_checked_one_what_is_left() {
    use atlas_api::TakeReading;
    let left = TakeReading::Checked {
        open: vec![atlas_api::ReadingItem {
            key: "taken:function:returns".into(),
            label: "Function \u{b7} returns".into(),
            needs: vec![atlas_api::ReadingNeed::ImageReading],
            left_open: None,
            stale: None,
        }],
    };
    let clean = TakeReading::Checked { open: vec![] };
    let unread = TakeReading::Unread { open: vec![] };
    for (function, of, on) in [(FROM_PS5, "PS5", "PS4"), (PAGE, "PS4", "PS5")] {
        for (reading, not_yet, open, no_c) in [
            (TakeReading::NotChecked, true, false, false),
            (left.clone(), false, true, false),
            (unread.clone(), false, false, true),
            (clean.clone(), false, false, false),
        ] {
            let mut r = Fake::both().recording().clone();
            for (f, sides) in &mut r.other_sides {
                for s in sides
                    .iter_mut()
                    .flatten()
                    .filter(|_| f.function == function)
                {
                    assert!(s.entry.is_some() != s.send.is_some(), "one offer each");
                    if let Some(e) = s.entry.as_mut() {
                        e.reading = reading.clone();
                    }
                    if let Some(e) = s.send.as_mut() {
                        e.reading = reading.clone();
                    }
                }
            }
            let mut app = AtlasUi::new(Box::new(Fake::new(r)));
            app.show_tab(Tab::Code);
            app.sel.function = Some(id(function));
            let mut h = harness_of(app);
            h.run_steps(6);
            h.state_mut().show_tab(Tab::Steps);
            h.run_steps(8);
            assert!(take_button(&h, "ps5") || send_button(&h, "ps5"));
            let words = atlas_api::words::take_not_checked(of, on);
            assert_eq!(says(&h, &words), not_yet);
            assert_eq!(says(&h, "has not been checked yet"), not_yet);
            assert_eq!(says(&h, &atlas_api::words::take_unread(on)), no_c);
            assert_eq!(says(&h, "Left open: Function \u{b7} returns"), open);
        }
    }
}

/// Where this platform has an entry of its own, the take says it replaces it. The control is the
/// card above, whose take adds to nothing.
#[test]
fn a_take_over_this_platform_s_own_entry_says_it_replaces_it() {
    let mut h = card(BUFFER, "ps4");
    assert!(take_button(&h, "ps5"));
    shot(&mut h, "take-replaces");
    assert!(says(&h, "Replaces this platform's own entry with PS5's"));
    let h = card(FROM_PS5, "ps4");
    assert!(!says(&h, "Replaces this platform's own entry"));
}

/// AC #1, PS4 to PS5, refused: PS5 measures sceTinyTakesMode with a floor of two arguments, so
/// PS4's entry of one is refused, in place beside the side, naming the measurement, and nothing
/// is taken. The control: PS4's sceTinyTakesPath is taken on PS5.
#[test]
fn a_take_the_measurement_refuses_is_said_in_place_and_nothing_is_taken() {
    let mut h = card(REFUSED, "ps5");
    assert!(has(&h, "PS4 11.00"), "no other platform on the PS5 card");
    let at = h.state().atlas.revision();
    press(&mut h, "ps4");
    shot(&mut h, "take-refused");
    assert!(
        says(&h, "measured integer lower bound is 2"),
        "the refusal does not name the measurement"
    );
    assert!(has(&h, "Nothing was taken."));
    assert_eq!(h.state().atlas.revision(), at, "a refused take moved");
    assert_eq!(here(&h, REFUSED), Some(atlas_api::HereHolds::Nothing));
    // Control: an entry PS5's measurement holds is taken.
    let mut h = card(PAGE, "ps5");
    press(&mut h, "ps4");
    assert_eq!(here(&h, PAGE), Some(atlas_api::HereHolds::Taken));
    assert!(!says(&h, "measured integer lower bound"));
}

/// ATL-70 (decision-20, a take is a copy): PS5's entry of sceTinyErrnoWrapper was taken from PS4
/// before PS4's entry changed; PS5's card says so, marks PS4's entry not ready there, and offers
/// Take it again; taken again it is PS4's as it is now, one unsaved edit. The control: an entry
/// taken and unchanged since says it is taken and offers nothing.
#[test]
fn an_entry_changed_since_it_was_taken_is_offered_again_as_one_edit() {
    let mut h = card(CHANGED, "ps5");
    assert_eq!(here(&h, CHANGED), Some(atlas_api::HereHolds::Changed));
    assert!(
        says(&h, "PS4's entry changed since it was taken"),
        "the change is not said"
    );
    assert!(says(&h, "not ready on PS4"), "not marked not ready");
    let again = |h: &H| {
        h.query_all_by_role_and_label(Role::Button, words::take_again_button())
            .next()
            .is_some()
    };
    assert!(again(&h), "Take it again is not offered");
    shot(&mut h, "take-changed");
    h.query_all_by_role_and_label(Role::Button, words::take_again_button())
        .next()
        .expect("the button")
        .click();
    h.run_steps(8);
    assert_eq!(here(&h, CHANGED), Some(atlas_api::HereHolds::Taken));
    assert!(!again(&h), "offered again once taken");
    let a = &h.state().atlas;
    let edits = a.unsaved(a.revision()).expect("unsaved").edits();
    assert_eq!(edits, 1, "a take is one unsaved edit");
    // Control: taken and unchanged, nothing is offered.
    let mut h = card(PAGE, "ps5");
    press(&mut h, "ps4");
    assert!(!again(&h) && !take_button(&h, "ps4"));
    assert!(!says(&h, "changed since it was taken"));
}

fn send_button(h: &H, platform: &str) -> bool {
    h.query_all_by_role_and_label(Role::Button, &words::send_button(platform))
        .next()
        .is_some()
}

/// ATL-73 (decision-20, a take sent from this side): PS4's sceTinyTakesPath, which PS5 measures
/// the same and holds no entry of, is offered to take there from PS4's card; one click writes it
/// into PS5's names without switching, one unsaved edit of PS5's file, and it is offered no more;
/// the other way, PS5's sceTinyStateSet is taken to PS4 from PS5's card. The control: PS4's
/// sceTinyTakesMode, which PS5 measures otherwise, is not offered there.
#[test]
fn this_entry_is_taken_to_the_other_platform_from_its_card() {
    let mut h = card(PAGE, "ps4");
    assert!(send_button(&h, "ps5"), "the take there is not offered");
    assert!(says(&h, "Written into PS5's names without switching"));
    shot(&mut h, "take-there-offered");
    h.query_all_by_role_and_label(Role::Button, &words::send_button("ps5"))
        .next()
        .expect("the button")
        .click();
    h.run_steps(8);
    assert!(!send_button(&h, "ps5"), "offered again once taken there");
    let a = &h.state().atlas;
    let u = a.unsaved(a.revision()).expect("unsaved");
    assert_eq!(u.edits(), 1, "{u:?}");
    assert_eq!(u.files[0].platform.as_deref(), Some("ps5"));
    assert_eq!(a.project(a.revision()).expect("project").platform, "ps4");
    shot(&mut h, "take-there-taken");
    let h = card(FROM_PS5, "ps5");
    assert!(send_button(&h, "ps4"), "not offered from PS5");
    // Control: a fact differs on PS5, nothing is offered there.
    let h = card(REFUSED, "ps4");
    assert!(!send_button(&h, "ps5"));
}

/// ATL-73 (decision-20, owner 2026-10-12): a take that waits on a function its see also names,
/// which PS5 does not declare yet, says so on its button before the click, cannot be pressed, and
/// opens that function from its card. The control: the same offer waiting on nothing takes.
#[test]
fn a_take_there_that_waits_on_a_function_says_which_and_opens_it() {
    let needs = vec![atlas_api::Needed {
        page: "sceTinyTakesBuffer(3)".into(),
        name: "sceTinyTakesBuffer".into(),
        function: Some(id(BUFFER)),
    }];
    let mut r = Fake::both().recording().clone();
    for (f, sides) in &mut r.other_sides {
        if f.function == PAGE {
            for s in sides.iter_mut().flatten() {
                if let Some(e) = s.send.as_mut() {
                    e.needs = needs.clone();
                }
            }
        }
    }
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(id(PAGE));
    let mut h = harness_of(app);
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(8);
    let waiting = format!(
        "{} \u{2014} needs sceTinyTakesBuffer there first",
        words::send_button("ps5")
    );
    assert!(
        h.query_all_by_role_and_label(Role::Button, &waiting)
            .next()
            .is_some(),
        "the button does not say what it waits on"
    );
    assert!(says(&h, "which PS5 does not declare yet"));
    shot(&mut h, "take-there-waits");
    let at = h.state().atlas.revision();
    h.query_all_by_role_and_label(Role::Button, &waiting)
        .next()
        .expect("the button")
        .click();
    h.run_steps(6);
    assert_eq!(h.state().atlas.revision(), at, "a waiting take was made");
    h.query_all_by_role_and_label(Role::Button, &words::open_needed("sceTinyTakesBuffer"))
        .next()
        .expect("no button opens the function it waits on")
        .click();
    h.run_steps(6);
    assert_eq!(h.state().sel.function, Some(id(BUFFER)));
    // Control: waiting on nothing, the same offer takes.
    let mut h = card(PAGE, "ps4");
    assert!(send_button(&h, "ps5"));
    let at = h.state().atlas.revision();
    h.query_all_by_role_and_label(Role::Button, &words::send_button("ps5"))
        .next()
        .expect("the button")
        .click();
    h.run_steps(8);
    assert_ne!(h.state().atlas.revision(), at);
}
