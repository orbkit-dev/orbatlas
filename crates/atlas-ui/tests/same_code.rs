//! ATL-100.7 (decision-31 points 3 and 7) over atlas-fake's recordings of atlas-app over tiny.c,
//! its code copied into libSceTinyCopy (atlas_app::tiny): a function shown as the same code as a
//! known one in the facts line over the C, in the facts under it and in a call's card, each with
//! its level and, below identical, what differs; and an export's code on PS5 in the take across
//! platforms. A match is shown, never a name. Every check with its control.

mod support;

use atlas_api::{Atlas, FunctionId};
use atlas_fake::Fake;
use atlas_ui::views::code;
use atlas_ui::{words, AtlasUi, Tab};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::{harness_of, harness_sized, has, shot};

type H = Harness<'static, AtlasUi>;

const SIZE: (f32, f32) = (1440.0, 1100.0);

fn tiny_fn(name: &str) -> FunctionId {
    Fake::tiny()
        .recording()
        .c
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .unwrap_or_else(|| panic!("tiny has {name}"))
}

fn unexported(address: u64) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: format!("fn_{address:x}"),
    }
}

fn open_with(fake: Fake, f: &FunctionId) -> H {
    let mut app = AtlasUi::new(Box::new(fake));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f.clone());
    let mut h = harness_sized(app, SIZE);
    h.run_steps(3);
    h
}

fn says(h: &H, words: &str) -> bool {
    h.query_all_by_label_contains(words).next().is_some()
}

/// The facts line of each function says the known function with the same code first, with its
/// level: fn_600 the copy's sceTinyErrnoCallee, identical; fn_ba0 its sceTinyDeviceInit, the same
/// references; sceTinyDeviceSize the copy's own, the same instructions. The controls: a function
/// of tiny no export of another image is the code of, and an export no other image exports the
/// code of, say nothing of it.
#[test]
fn the_facts_line_says_the_known_function_with_the_same_code() {
    let fake = Fake::tiny();
    let at = fake.revision();
    let line =
        |f: &FunctionId| code::facts(&fake.summary(at, f).expect("recorded")).unwrap_or_default();
    for (f, words) in [
        (
            unexported(0x600),
            "The same code as sceTinyErrnoCallee (libSceTinyCopy.sprx), identical",
        ),
        (
            unexported(0xba0),
            "The same code as sceTinyDeviceInit (libSceTinyCopy.sprx), same references",
        ),
        (
            tiny_fn("sceTinyDeviceSize"),
            "The same code as sceTinyDeviceSize (libSceTinyCopy.sprx), same instructions",
        ),
    ] {
        let said = line(&f);
        assert!(said.starts_with(words), "{said}");
    }
    for f in [unexported(0xac0), tiny_fn("sceTinyPassesSecond")] {
        let said = line(&f);
        assert!(!said.contains(words::SAME_CODE), "{said}");
    }
    // libSceTinyCaller's exports are libSceTinyOuter's, which import from another library.
    let caller = fake
        .recording()
        .c
        .iter()
        .find(|c| c.function.library == "libSceTinyCaller")
        .map(|c| c.function.clone())
        .expect("a function of libSceTinyCaller");
    let said = line(&caller);
    assert!(
        said.contains("(libSceTinyOuter), same instructions"),
        "{said}"
    );
}

/// The facts the line opens list each match, a click on it reading its code where its library is
/// measured, and below identical each reference that differs: sceTinyDeviceSize hands pthread_once
/// a function nothing exports here, which the copy exports as sceTinyDeviceInit. The control:
/// sceTinyTakesPath's facts list no match.
#[test]
fn the_facts_list_each_match_and_what_differs() {
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyDeviceSize"));
    h.query_all_by_label(atlas_ui::views::evidence::FACTS)
        .next()
        .expect("the facts line")
        .click();
    h.run_steps(4);
    assert!(
        has(&h, "same code: sceTinyDeviceSize (libSceTinyCopy.sprx)"),
        "the match is not listed"
    );
    assert!(says(&h, "same instructions"));
    assert!(
        says(&h, "the function at 0xba0 here, sceTinyDeviceInit there"),
        "what differs is not said"
    );
    shot(&mut h, "same-code-facts");
    // The control.
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyTakesPath"));
    h.query_all_by_label(atlas_ui::views::evidence::FACTS)
        .next()
        .expect("its facts line")
        .click();
    h.run_steps(4);
    assert!(says(&h, "summary: "), "its facts are not listed");
    assert!(!says(&h, "same code: "));
}

/// The pointer rested on the first token labelled `label` of the C, past the delay.
fn rest_on(h: &mut H, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .hover();
    h.run_steps(31);
}

/// The card of fn_600, which sceTinyErrnoWrapper calls, has a box of the known function with the
/// same code, its level as its key; nothing on it names fn_600. The control: the card of fn_ac0,
/// which no export of another image is the code of, has no such box.
#[test]
fn the_card_of_a_call_says_the_same_code() {
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyErrnoWrapper"));
    rest_on(&mut h, "fn_600");
    assert!(h.state().code.card_open(), "no card opened");
    h.run_steps(3);
    assert!(has(&h, words::SAME_CODE_HEADING), "no box of the same code");
    assert!(has(
        &h,
        "identical: sceTinyErrnoCallee (libSceTinyCopy.sprx)"
    ));
    assert!(has(&h, "fn_600(…)"), "the card names it otherwise");
    shot(&mut h, "same-code-card");
    // The control.
    let mut h = open_with(Fake::tiny(), &tiny_fn("sceTinyPassesFunction"));
    rest_on(&mut h, "fn_ac0");
    assert!(h.state().code.card_open(), "no card opened");
    h.run_steps(3);
    assert!(!has(&h, words::SAME_CODE_HEADING));
}

fn id(nid: &str) -> FunctionId {
    FunctionId {
        library: "libSceTiny".into(),
        function: nid.into(),
    }
}

/// The step card of `nid` over tiny measured on both platforms, on PS4.
fn card(nid: &str) -> H {
    let mut app = AtlasUi::new(Box::new(Fake::both()));
    app.show_tab(Tab::Code);
    let mut h = harness_of(app);
    h.run_steps(6);
    h.state_mut().sel.function = Some(id(nid));
    h.run_steps(6);
    h.state_mut().show_tab(Tab::Steps);
    h.run_steps(8);
    h
}

/// decision-31 point 7: PS5's side in the take says its code there against PS4's, read from both
/// images: sceTinyStateSet the same but for the globals it writes, sceTinyTakesMode identical
/// though measured otherwise. The control: sceTinyErrnoWrapper, whose code no `.eh_frame` extent
/// bounds, says nothing of its code there.
#[test]
fn the_take_across_platforms_says_the_code_there() {
    let fake = Fake::both();
    let code_of = |nid: &str| {
        fake.other_sides(fake.revision(), &id(nid))
            .expect("recorded")
            .into_iter()
            .find(|s| s.platform == "ps5")
            .and_then(|s| s.code)
    };
    // atlas_app::tiny's TAKE_FROM_PS5, TAKE_REFUSED and TAKE_CHANGED, by their NIDs.
    let (set, mode, wrapper) = ("daSK3+x2RDQ", "Zvyo9tPRsR8", "Fy0Ob1yWhY8");
    let said = words::code_there(&code_of(set).expect("sceTinyStateSet's code there"));
    assert!(
        said.starts_with("the same code there, same references"),
        "{said}"
    );
    let h = card(set);
    assert!(says(&h, &said), "the side does not say {said:?}");
    let mut h = card(mode);
    assert!(says(&h, "measured there otherwise"));
    assert!(says(&h, "the same code there, identical"));
    shot(&mut h, "same-code-there");
    // The control.
    assert_eq!(None, code_of(wrapper));
    let h = card(wrapper);
    assert!(has(&h, "PS5 7.00"));
    assert!(!says(&h, "code there"));
}
